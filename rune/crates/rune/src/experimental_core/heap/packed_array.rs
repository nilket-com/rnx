//! Each conversion advances at a charged Call. Its partially filled destination
//! lives in a private executor slot and unwinds like any other owned temporary.
use super::super::code::*;
use super::*;
use crate::experimental_core::error::{Detail, TypeName};
use crate::packed_array::{Array, Element, Kind, SetError};

const FILL_ELEMENTS: usize = 4096;

fn element(value: Value) -> Option<Element> {
	match value {
		Value::I64(x) => Some(Element::I64(x)),
		Value::F64(x) => Some(Element::F64(x)),
		Value::Bool(x) => Some(Element::Bool(x)),
		_ => None,
	}
}

fn handle(v: Value) -> Result<Handle> {
	match v {
		Value::Heap(h) => Ok(h),
		_ => Err(err(ErrorKind::Type)),
	}
}

fn scalar(e: Element) -> Value {
	match e {
		Element::I64(x) => Value::I64(x),
		Element::F64(x) => Value::F64(x),
		Element::Bool(x) => Value::Bool(x),
	}
}

impl Store {
	fn array_source_vec(&self, v: Value) -> Result<&[Value]> {
		match self.payload(handle(v)?)? {
			Payload::List {
				tag: Type::Vec,
				values,
			} => Ok(values),
			_ => Err(err(ErrorKind::Type)),
		}
	}
	fn array_owner(&self, v: Value) -> Result<&Array> {
		match self.payload(handle(v)?)? {
			Payload::Host { value, .. } => value.array(),
			_ => Err(err(ErrorKind::Type)),
		}
	}
	#[cfg(feature = "native-code")]
	pub(crate) fn numeric_array(
		&self,
		value: Value,
	) -> Option<crate::packed_array::NumericSlice<'_>> {
		self.array_owner(value).ok()?.numeric_slice()
	}
	#[cfg(all(test, feature = "native-code"))]
	pub(crate) fn packed_array_for_test(&mut self, kind: Kind, values: &[Value]) -> Value {
		let src = self.list(Type::Vec, values).unwrap();
		let owner = self.start_pack(src, kind).unwrap();
		while self.array_operation(PACK_CHUNK, &[src, owner]).unwrap() == Value::Bool(false) {}
		self.release(src).unwrap();
		owner
	}

	#[cfg(all(test, feature = "native-code"))]
	pub(crate) fn i64_array_for_test(&mut self, value: i64) -> (Value, *const i64) {
		let owner = self.packed_array_for_test(Kind::I64, &[Value::I64(value)]);
		let crate::packed_array::NumericSlice::I64(slice) =
			self.array_owner(owner).unwrap().numeric_slice().unwrap()
		else {
			unreachable!()
		};
		(owner, slice.as_ptr())
	}

	fn start_pack(&mut self, v: Value, kind: Kind) -> Result<Value> {
		let n = self
			.array_source_vec(v)
			.map_err(|error| match (error.kind, self.diagnostic_type(v)) {
				(ErrorKind::Type, Some(found)) => error.with_detail(Detail::ExpectedType {
					expected: TypeName::Vec,
					found,
				}),
				_ => error,
			})?
			.len();
		let bytes = kind.bytes(n).ok_or_else(|| err(ErrorKind::Overflow))?;
		self.reserve_array(kind, n, bytes)
	}

	fn reserve_array(&mut self, kind: Kind, n: usize, bytes: usize) -> Result<Value> {
		let bytes = bytes
			.checked_add(host_value::HostValue::array_overhead())
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		self.host_room(bytes, 1)?;
		let array = Array::reserve(kind, n).map_err(|_| err(ErrorKind::Allocation))?;
		let host = host_value::HostValue::from_array(array)?;
		let nominal = super::super::nominal::intern(
			crate::hash_in!(crate, ::std::num::Array).into_inner(),
			"std::num::Array",
		)?;
		self.admit(Payload::Host {
			tag: Type::Host(nominal),
			value: Box::try_new(host).map_err(crate::alloc::Error::from)?,
		})
	}

	fn start_fill(&mut self, len: Value, fill: Value) -> Result<Value> {
		let len = self.usize_argument(len, 0)?;
		let Some(fill_element) = element(fill) else {
			let found = self
				.diagnostic_type(fill)
				.ok_or_else(|| err(ErrorKind::InvalidCode))?;
			return Err(err(ErrorKind::Type).with_detail(Detail::ExpectedArrayFill { found }));
		};
		let kind = fill_element.kind();
		let bytes = kind
			.fill_bytes(len)
			.map_err(|_| err(ErrorKind::Allocation).with_detail(Detail::CapacityOverflow))?;
		self.reserve_array(kind, len, bytes)
	}

	fn fill_chunk(&mut self, len: Value, fill: Value, dst: Value) -> Result<Value> {
		let len = self.usize_argument(len, 0)?;
		let fill = element(fill).ok_or_else(|| err(ErrorKind::InvalidCode))?;
		let Payload::Host { value, .. } = self.mutable(handle(dst)?)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let array = value.array_mut()?;
		let end = len.min(array.len().saturating_add(FILL_ELEMENTS));
		array
			.fill_to(end, fill)
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		Ok(Value::Bool(end == len))
	}

	#[cfg(feature = "native-code")]
	pub(crate) fn fill_packed_f64<const N: usize>(
		&mut self,
		owners: [Value; N],
		end: usize,
	) -> Option<[&mut [f64]; N]> {
		if self.closed || end == 0 {
			return None;
		}
		let mut indices = [0; N];
		for (index, owner) in indices.iter_mut().zip(owners) {
			*index = handle(owner).ok()?.slot as usize;
		}
		// Repeated owners are refused before any mutable array view is returned.
		let slots = self.slots.get_disjoint_mut(indices).ok()?;
		let mut views = core::array::from_fn(|_| &mut [][..]);
		for ((slot, owner), view) in slots.into_iter().zip(owners).zip(&mut views) {
			if slot.generation != handle(owner).ok()?.generation {
				return None;
			}
			let entry = slot.entry.as_mut()?;
			if entry.readers != 0 {
				return None;
			}
			let Payload::Host { value, .. } = entry.payload.as_mut()? else {
				return None;
			};
			*view = value.array_mut().ok()?.f64_slice_mut()?.get_mut(..end)?;
		}
		Some(views)
	}

	/// The live destination remains shared during staging and native execution.
	#[cfg(feature = "native-code")]
	pub(crate) fn stage_packed_f64(
		&self,
		destination: Value,
		source: Value,
		len: usize,
	) -> Option<(&[f64], &[f64])> {
		use crate::packed_array::NumericSlice;
		if destination == source
			|| len == 0
			|| self.entry(handle(destination).ok()?).ok()?.readers != 0
		{
			return None;
		}
		let NumericSlice::F64(destination) = self.numeric_array(destination)? else {
			return None;
		};
		let NumericSlice::F64(source) = self.numeric_array(source)? else {
			return None;
		};
		source.get(..len)?;
		Some((destination.get(..len)?, source))
	}

	/// Shares both read-only inputs while the sole writable interval is privately staged.
	#[cfg(feature = "native-code")]
	pub(crate) fn stage_packed_f64_three(
		&self,
		destination: Value,
		first: Value,
		second: Value,
		len: usize,
	) -> Option<(&[f64], [&[f64]; 2])> {
		use crate::packed_array::NumericSlice;
		if destination == second {
			return None;
		}
		let (original, first) = self.stage_packed_f64(destination, first, len)?;
		let NumericSlice::F64(second) = self.numeric_array(second)? else {
			return None;
		};
		second.get(..len)?;
		Some((original, [first, second]))
	}

	/// Borrows a destination exclusively and all read-only sources for one
	/// synchronous native call. Sources may refer to the same owner.
	#[cfg(feature = "native-code")]
	pub(crate) fn in_place_packed_f64<const N: usize>(
		&mut self,
		destination: Value,
		sources: [Value; N],
		len: usize,
	) -> Option<(&mut [f64], [&[f64]; N])> {
		use crate::packed_array::NumericSlice;
		let destination = handle(destination).ok()?;
		let dst_slot = destination.slot as usize;
		if self.closed || len == 0 || dst_slot >= self.slots.len() {
			return None;
		}
		let (left, rest) = self.slots.split_at_mut(dst_slot);
		let (dst, right) = rest.split_first_mut()?;
		if dst.generation != destination.generation {
			return None;
		}
		let entry = dst.entry.as_mut()?;
		if entry.readers != 0 {
			return None;
		}
		let Payload::Host { value: dst, .. } = entry.payload.as_mut()? else {
			return None;
		};
		let mut inputs = [&[][..]; N];
		for (view, value) in inputs.iter_mut().zip(sources) {
			let source = handle(value).ok()?;
			let slot = source.slot as usize;
			let src = if slot < dst_slot {
				left.get(slot)?
			} else {
				right.get(slot.checked_sub(dst_slot + 1)?)?
			};
			if src.generation != source.generation {
				return None;
			}
			let Payload::Host { value, .. } = src.entry.as_ref()?.payload.as_ref()? else {
				return None;
			};
			let NumericSlice::F64(source) = value.array().ok()?.numeric_slice()? else {
				return None;
			};
			*view = source.get(..len)?;
		}
		let dst = dst.array_mut().ok()?.f64_slice_mut()?.get_mut(..len)?;
		Some((dst, inputs))
	}

	#[cfg(feature = "native-code")]
	pub(crate) fn commit_packed_f64(&mut self, value: Value, prefix: &[f64]) -> Option<()> {
		let Payload::Host { value, .. } = self.mutable(handle(value).ok()?).ok()? else {
			return None;
		};
		value.array_mut().ok()?.publish_f64_prefix(prefix)
	}

	#[cfg(feature = "native-code")]
	pub(crate) fn commit_packed_f64_range(
		&mut self,
		owner: Value,
		start: usize,
		prefix: &[f64],
	) -> Option<()> {
		let Payload::Host { value, .. } = self.mutable(handle(owner).ok()?).ok()? else {
			return None;
		};
		value.array_mut().ok()?.publish_f64_range(start, prefix)
	}

	pub(crate) fn array_set(&mut self, receiver: Value, index: Value, value: Value) -> Result<()> {
		let handle = handle(receiver)?;
		self.mutable(handle)?;
		let index = super::super::execute::index_value(index).map_err(|error| {
			if error.detail == Detail::None {
				if let Some(found) = self.diagnostic_type(index) {
					return error.with_detail(Detail::ExpectedNumber { found });
				}
			}
			error
		})?;
		let element = match value {
			Value::I64(x) => Some(Element::I64(x)),
			Value::F64(x) => Some(Element::F64(x)),
			Value::Bool(x) => Some(Element::Bool(x)),
			_ => None,
		};

		let Payload::Host { value: owner, .. } = self.mutable(handle)? else {
			return Err(err(ErrorKind::Type));
		};
		let failure = match owner.array_mut()?.set_element(index, element) {
			Ok(()) => return Ok(()),
			Err(failure) => failure,
		};
		Err(match failure {
			SetError::OutOfRange { length } => {
				err(ErrorKind::IndexOutOfBounds).with_detail(Detail::OutOfRange { index, length })
			}
			SetError::WrongKind(kind) => {
				let expected = match kind {
					Kind::I64 => TypeName::I64,
					Kind::F64 => TypeName::F64,
					Kind::Bool => TypeName::Bool,
				};
				let found = self
					.diagnostic_type(value)
					.ok_or_else(|| err(ErrorKind::InvalidCode))?;
				err(ErrorKind::Type).with_detail(Detail::ExpectedType { expected, found })
			}
		})
	}

	pub(crate) fn array_operation(&mut self, id: u32, args: &[Value]) -> Result<Value> {
		// Bound the noninterruptible work between loop back edges.
		const CHUNK: usize = 64;
		match (id, args) {
			(PACK_I64, [src]) => self.start_pack(*src, Kind::I64),
			(PACK_F64, [src]) => self.start_pack(*src, Kind::F64),
			(PACK_BOOL, [src]) => self.start_pack(*src, Kind::Bool),
			(FILLED_ARRAY, [len, fill]) => self.start_fill(*len, *fill),
			(FILL_CHUNK, [len, fill, dst]) => self.fill_chunk(*len, *fill, *dst),
			(ARRAY_LEN, [src]) => Ok(Value::U64(self.array_owner(*src)?.len() as u64)),
			(ARRAY_INDEX, [src, index]) => {
				let i = super::super::execute::index_value(*index).map_err(|error| {
					if error.detail == Detail::None {
						if let Some(found) = self.diagnostic_type(*index) {
							return error.with_detail(Detail::ExpectedNumber { found });
						}
					}
					error
				})?;
				let array = self.array_owner(*src)?;
				array.element(i).map(scalar).ok_or_else(|| {
					err(ErrorKind::IndexOutOfBounds).with_detail(Detail::OutOfRange {
						index: i,
						length: array.len(),
					})
				})
			}
			(UNPACK_ARRAY, [src]) => {
				let n = self.array_owner(*src)?.len();
				self.host_room(
					n.checked_mul(size_of::<Value>())
						.ok_or_else(|| err(ErrorKind::Overflow))?,
					1,
				)?;
				self.admit(Payload::List {
					tag: Type::Vec,
					values: Vec::try_with_capacity(n)?,
				})
			}
			(PACK_CHUNK, [src, dst]) => {
				let start = self.array_owner(*dst)?.len();
				let input = self.array_source_vec(*src)?;
				let n = input.len();
				let end = n.min(start.saturating_add(CHUNK));
				for i in start..end {
					let item = match self.array_source_vec(*src)?[i] {
						Value::I64(x) => Some(Element::I64(x)),
						Value::F64(x) => Some(Element::F64(x)),
						Value::Bool(x) => Some(Element::Bool(x)),
						_ => None,
					};
					let Payload::Host { value, .. } = self.mutable(handle(*dst)?)? else {
						return Err(err(ErrorKind::InvalidCode));
					};
					value.array_mut()?.append(item).map_err(|index| {
						err(ErrorKind::Panic).with_detail(Detail::ArrayElement { index })
					})?;
				}
				#[cfg(test)]
				if end < n {
					tests::observe(self, id, *src);
				} else {
					tests::observe_completed_array(self, *dst);
				}
				Ok(Value::Bool(end == n))
			}
			(UNPACK_CHUNK, [src, dst]) => {
				let start = self.array_source_vec(*dst)?.len();
				let n = self.array_owner(*src)?.len();
				let end = n.min(start.saturating_add(CHUNK));
				for i in start..end {
					let v = scalar(
						self.array_owner(*src)?
							.element(i)
							.ok_or_else(|| err(ErrorKind::InvalidCode))?,
					);
					let Payload::List {
						tag: Type::Vec,
						values,
					} = self.mutable(handle(*dst)?)?
					else {
						return Err(err(ErrorKind::InvalidCode));
					};
					if values.len() == values.capacity() {
						return Err(err(ErrorKind::InvalidCode));
					}
					values.try_push(v)?;
				}
				#[cfg(test)]
				if end < n {
					tests::observe(self, id, *src);
				}
				Ok(Value::Bool(end == n))
			}
			_ => Err(err(ErrorKind::InvalidCode)),
		}
	}
}

#[cfg(test)]
mod tests;

impl Store {
	pub(crate) fn reduce_array(
		&self,
		id: u32,
		args: &[Value],
		fuel: &mut usize,
		eligible: bool,
	) -> Result<Value> {
		let (receiver, rhs) = match (id, args) {
			(ARRAY_SUM, [x]) => (*x, None),
			(ARRAY_DOT, [x, y]) => (*x, Some(*y)),
			_ => return Err(err(ErrorKind::InvalidCode)),
		};
		let failure = |reason| err(ErrorKind::Panic).with_detail(Detail::Reduction(reason));
		let x = self
			.array_owner(receiver)?
			.reduction_input(rhs.is_some())
			.map_err(failure)?;
		let y = match rhs {
			Some(other) => Some(
				self.array_owner(other)
					.map_err(|e| {
						if e.kind == ErrorKind::Type {
							failure(crate::packed_array::reduce::DOT_ARGUMENT)
						} else {
							e
						}
					})?
					.dot_input(x.len())
					.map_err(failure)?,
			),
			None => None,
		};
		crate::packed_array::reduce::dispatch(x, y, fuel, eligible)
			.map_err(failure)?
			.map(Value::F64)
			.ok_or_else(|| err(ErrorKind::FuelExhausted))
	}
}
