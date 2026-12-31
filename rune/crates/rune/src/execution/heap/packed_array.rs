//! Each conversion advances at a charged Call. Its partially filled destination
//! lives in a private executor slot and unwinds like any other owned temporary.
use super::super::code::*;
use super::*;
use crate::execution::error::{Detail, TypeName};
use crate::packed_array::{Array, Element, Kind, SetError};

// Count entry into a generated reduction body separately from entry
// into the kernel after the owner, kind and length checks. Direct calls
// bypass the generated body. Each test drains its own thread's counts.
#[cfg(test)]
pub(crate) mod probes {
	use core::cell::Cell;
	std::thread_local! {
		pub(crate) static CHECKED: Cell<usize> = const { Cell::new(0) };
		static KERNEL: Cell<usize> = const { Cell::new(0) };
	}
	pub(super) fn kernel() {
		KERNEL.set(KERNEL.get() + 1);
	}
	pub(crate) fn take() -> (usize, usize) {
		(CHECKED.take(), KERNEL.take())
	}
}

const FILL_ELEMENTS: usize = 4096;

/// The library converts these receivers and inputs as its first argument.
#[cold]
pub(super) fn moved_receiver(error: Error) -> Error {
	match error.detail {
		Detail::Moved { access } => error.with_detail(Detail::MovedArgument { arg: 0, access }),
		_ => error,
	}
}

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
	pub(crate) fn array_owner(&self, v: Value) -> Result<&Array> {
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

	pub(super) fn reserve_array(&mut self, kind: Kind, n: usize, bytes: usize) -> Result<Value> {
		let bytes = bytes
			.checked_add(host_value::HostValue::array_overhead())
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		self.host_room(bytes, 1)?;
		let array = Array::reserve(kind, n).map_err(|_| err(ErrorKind::Allocation))?;
		self.publish_array(array)
	}
	pub(crate) fn publish_array(&mut self, array: Array) -> Result<Value> {
		let host = host_value::HostValue::from_array(array)?;
		self.admit(Payload::Host {
			tag: Type::Array,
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
		self.mutable(handle).map_err(moved_receiver)?;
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
			(PACK_I64, [src]) => self.start_pack(*src, Kind::I64).map_err(moved_receiver),
			(PACK_F64, [src]) => self.start_pack(*src, Kind::F64).map_err(moved_receiver),
			(PACK_BOOL, [src]) => self.start_pack(*src, Kind::Bool).map_err(moved_receiver),
			(FILLED_ARRAY, [len, fill]) => self.start_fill(*len, *fill),
			(FILL_CHUNK, [len, fill, dst]) => self.fill_chunk(*len, *fill, *dst),
			(ARRAY_LEN, [src]) => {
				let array = self.array_owner(*src).map_err(moved_receiver)?;
				Ok(Value::U64(array.len() as u64))
			}
			(ARRAY_INDEX, [src, index]) => {
				let i = super::super::execute::index_value(*index).map_err(|error| {
					if error.detail == Detail::None {
						if let Some(found) = self.diagnostic_type(*index) {
							return error.with_detail(Detail::ExpectedNumber { found });
						}
					}
					error
				})?;
				let array = self.array_owner(*src).map_err(moved_receiver)?;
				array.element(i).map(scalar).ok_or_else(|| {
					err(ErrorKind::IndexOutOfBounds).with_detail(Detail::OutOfRange {
						index: i,
						length: array.len(),
					})
				})
			}
			(UNPACK_ARRAY, [src]) => {
				let n = self.array_owner(*src).map_err(moved_receiver)?.len();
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
			.array_owner(receiver)
			.map_err(moved_receiver)?
			.reduction_input(rhs.is_some())
			.map_err(failure)?;
		let y = match rhs {
			Some(other) => Some(
				self.array_owner(other)
					.map_err(|e| {
						// The library gives one message for every failed borrow.
						if matches!(e.kind, ErrorKind::Type | ErrorKind::AccessConflict) {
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
		#[cfg(test)]
		probes::kernel();
		crate::packed_array::reduce::dispatch(x, y, fuel, eligible)
			.map_err(failure)?
			.map(Value::F64)
			.ok_or_else(|| err(ErrorKind::FuelExhausted))
	}
}

use crate::execution::array_iter::{Node, Site};
use crate::modules::num::array::iterator::{ARGUMENT, LENGTH, RECEIVER, RESULT};
use crate::packed_array::reduce;

fn failure(reason: &'static str) -> Error {
	err(ErrorKind::Panic).with_detail(Detail::Reduction(reason))
}
mod sum_if;
impl Store {
	pub(crate) fn iter_guard(&self, values: &[Value]) -> Result<()> {
		let x = self
			.array_owner(values[0])?
			.reduction_input(false)
			.map_err(|_| failure(RECEIVER))?;
		if let [_, right] = values {
			let y = self
				.array_owner(*right)?
				.reduction_input(false)
				.map_err(|_| failure(ARGUMENT))?;
			if x.len() != y.len() {
				return Err(failure(LENGTH));
			}
		}
		Ok(())
	}
	pub(crate) fn iter_run(
		&mut self,
		site: &Site,
		args: &[Value],
		fuel: &mut usize,
		_eligible: bool,
		#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
		native: Option<crate::execution::region::cache::IterRoute<'_>>,
	) -> Result<Value> {
		let inputs = 1 + usize::from(site.zip);
		if args.len() != inputs + site.captures {
			return Err(err(ErrorKind::InvalidCode));
		}
		self.iter_guard(&args[..inputs])?;
		let x = self
			.array_owner(args[0])?
			.reduction_input(false)
			.map_err(failure)?;
		#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
		use crate::execution::region::cache::IterRoute;
		if let Some((op, rev, threshold, at)) = site.predicate() {
			let t = match threshold {
				Node::Constant(v) => Value::F64(v),
				Node::Capture(0) => args[1],
				_ => return Err(err(ErrorKind::InvalidCode)),
			};
			#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
			match native {
				Some(IterRoute::Generated(_)) => return Err(err(ErrorKind::InvalidCode)),
				Some(IterRoute::Filtered) if !x.is_empty() => {
					if let Value::F64(t) = t {
						return sum_if::native(x, op, rev, t, _eligible, fuel).map(Value::F64);
					}
				}
				_ => {}
			}
			return sum_if::checked(self, x, op, rev, t, at, fuel).map(Value::F64);
		}
		#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
		let native = match native {
			Some(IterRoute::Generated(k)) => Some(k),
			None => None,
			_ => return Err(err(ErrorKind::InvalidCode)),
		};
		let y = if site.zip {
			self.array_owner(args[1])?
				.reduction_input(false)
				.map_err(failure)?
		} else {
			x
		};
		let mut output =
			if site.collect {
				let room = |bytes: usize| {
					self.host_room(
						bytes
							.checked_add(host_value::HostValue::array_overhead())
							.ok_or_else(|| err(ErrorKind::Overflow))?,
						1,
					)
				};
				room(Kind::F64.fill_bytes(x.len()).map_err(|_| {
					err(ErrorKind::Allocation).with_detail(Detail::CapacityOverflow)
				})?)?;
				if *fuel < x.len().min(reduce::CHUNK) {
					return Err(err(ErrorKind::FuelExhausted));
				}
				#[cfg(test)]
				if FAIL_ITER_ALLOC.replace(false) {
					return Err(err(ErrorKind::Allocation));
				}
				let array =
					Array::reserve(Kind::F64, x.len()).map_err(|_| err(ErrorKind::Allocation))?;
				room(array.capacity_bytes())?;
				Some(array)
			} else {
				None
			};
		#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
		if let Some(kernel) = native
			.filter(|_| !x.is_empty() && args[inputs..].iter().all(|v| matches!(v, Value::F64(_))))
		{
			let mut c = [0.0; 8];
			for (dst, v) in c.iter_mut().zip(&args[inputs..]) {
				if let Value::F64(n) = *v {
					*dst = n
				}
			}
			let parallel = _eligible && *fuel >= x.len();
			if let Some(mut array) = output {
				let cap = self
					.native_snapshot_room()
					.saturating_sub(
						array.capacity_bytes() + host_value::HostValue::array_overhead(),
					)
					.min(8 << 20);
				native_collect(&mut array, kernel, x, y, &c, parallel, cap, fuel)?;
				return self.publish_array(array);
			}
			return native_sum(kernel, x, y, &c, parallel, fuel).map(Value::F64);
		}
		if args[inputs..].iter().any(|v| !matches!(v, Value::F64(_))) {
			let n = x.len();
			let reservation = output
				.as_ref()
				.map(|a| a.capacity_bytes() + host_value::HostValue::array_overhead());
			let mut tree = reduce::Tree::new();
			let mut scratch = [Value::Unit; 74];
			for start in (0..n).step_by(reduce::CHUNK) {
				let count = (n - start).min(reduce::CHUNK);
				debit_chunk(fuel, count)?;
				let mut lanes = [-0.0; 8];
				for j in 0..count {
					let read = |v| {
						Ok::<_, Error>(
							self.array_owner(v)?
								.reduction_input(false)
								.map_err(failure)?[start + j],
						)
					};
					let a = read(args[0])?;
					let b = if site.zip { read(args[1])? } else { a };
					let v = site.row(
						a,
						b,
						&args[inputs..],
						&mut scratch,
						Some((self, reservation)),
					)?;
					if let Some(dst) = &mut output {
						dst.append(Some(Element::F64(v)))
							.map_err(|_| err(ErrorKind::InvalidCode))?;
					} else {
						lanes[j % 8] += v
					}
				}
				if !site.collect {
					tree.push(reduce::finish(lanes))
				}
			}
			return match output {
				Some(a) => self.publish_array(a),
				None => Ok(Value::F64(tree.result())),
			};
		}
		let mut tree = reduce::Tree::new();
		let mut scratch = [Value::Unit; 74];
		for (xs, ys) in x.chunks(reduce::CHUNK).zip(y.chunks(reduce::CHUNK)) {
			debit_chunk(fuel, xs.len())?;
			let mut lanes = [-0.0; 8];
			for (j, (&a, &b)) in xs.iter().zip(ys).enumerate() {
				let v = site.row(a, b, &args[inputs..], &mut scratch, None)?;
				if let Some(dst) = &mut output {
					dst.append(Some(Element::F64(v)))
						.map_err(|_| err(ErrorKind::InvalidCode))?;
				} else {
					lanes[j % 8] += v;
				}
			}
			if !site.collect {
				tree.push(reduce::finish(lanes))
			}
		}
		match output {
			Some(array) => self.publish_array(array),
			None => Ok(Value::F64(tree.result())),
		}
	}
}

impl Site {
	fn row(
		&self,
		x: f64,
		y: f64,
		captures: &[Value],
		scratch: &mut [Value; 74],
		mut dynamic: Option<(&mut Store, Option<usize>)>,
	) -> Result<f64> {
		use crate::execution::arithmetic::{self, Unary};
		let mut owned = [Value::Unit; 32];
		let mut used = 0;
		let result = (|| {
			let mut last = Value::Unit;
			for (i, &(node, at)) in self.nodes.iter().enumerate() {
				last = match node {
					Node::X => Value::F64(x),
					Node::Y => Value::F64(y),
					Node::Constant(c) => Value::F64(c),
					Node::Capture(n) => captures[n as usize],
					Node::Neg(n) => {
						arithmetic::unary(Unary::Neg, scratch[n as usize]).map_err(|e| e.at(at))?
					}
					Node::Binary(op, a, b) => if let Some((store, reservation)) = &mut dynamic {
						let (a, b) = (scratch[a as usize], scratch[b as usize]);
						if let (Some(room), Value::Heap(ha), Value::Heap(hb)) = (*reservation, a, b)
						{
							if store.binary_heap_tag(ha)? == Type::String
								&& store.binary_heap_tag(hb)? == Type::String
								&& op == arithmetic::Binary::Add
							{
								let extra = store
									.text(a)?
									.len()
									.checked_add(store.text(b)?.len())
									.ok_or_else(|| err(ErrorKind::Overflow))?;
								store.host_room(
									room.checked_add(extra)
										.ok_or_else(|| err(ErrorKind::Overflow))?,
									2,
								)?;
							}
						}
						let value =
							super::super::execute::binary(store, op, a, b).map_err(|e| e.at(at))?;
						if matches!(value, Value::Heap(_)) {
							owned[used] = value;
							used += 1
						}
						Ok(value)
					} else {
						arithmetic::binary(op, scratch[a as usize], scratch[b as usize])
					}
					.map_err(|e| e.at(at))?,
					Node::Stage(n) => match scratch[n as usize] {
						v @ Value::F64(_) => v,
						_ => return Err(failure(RESULT).at(at)),
					},
				};
				scratch[i] = last;
			}
			match last {
				Value::F64(v) => Ok(v),
				_ => Err(err(ErrorKind::InvalidCode)),
			}
		})();
		if let Some((store, _)) = dynamic {
			for &v in &owned[..used] {
				store.release(v)?
			}
		}
		result
	}
}

#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
fn native_sum(
	k: crate::native_backend::boundary::IterCode<'_>,
	x: &[f64],
	y: &[f64],
	c: &[f64; 8],
	parallel: bool,
	fuel: &mut usize,
) -> Result<f64> {
	use reduce::parallel;
	let bad = || failure("Array reduction participant panicked");
	if parallel && parallel::large(x.len()) {
		let group = |lo: usize, hi: usize| {
			let mut tree = reduce::Tree::new();
			for (a, b) in x[lo..hi]
				.chunks(reduce::CHUNK)
				.zip(y[lo..hi].chunks(reduce::CHUNK))
			{
				tree.push(k.sum(a, b, c).expect("complete chunk"))
			}
			tree.result()
		};
		if let Some(v) = parallel::mapped(x, None, Some(&group)).map_err(failure)? {
			*fuel -= x.len();
			return Ok(v);
		}
	}
	let mut tree = reduce::Tree::new();
	for (a, b) in x.chunks(reduce::CHUNK).zip(y.chunks(reduce::CHUNK)) {
		debit_chunk(fuel, a.len())?;
		tree.push(k.sum(a, b, c).map_err(|_| bad())?);
	}
	Ok(tree.result())
}
#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
fn native_collect(
	dst: &mut Array,
	k: crate::native_backend::boundary::IterCode<'_>,
	x: &[f64],
	y: &[f64],
	c: &[f64; 8],
	parallel: bool,
	cap: usize,
	fuel: &mut usize,
) -> Result<()> {
	let bad = |_| failure("Array collect participant panicked");
	let width = crate::execution::region::commit::staged_tiles::writer_width::<true>(x.len(), cap);
	let large = x.len() >= 1_000_000;
	#[cfg(test)]
	let large = large || reduce::parallel::testing::settings().force;
	if parallel && large && width <= cap / 8 {
		if let Some(mut lease) = reduce::parallel::acquire(x.len().div_ceil(width)) {
			dst.iter_write(k, x, y, c, width, Some(&mut lease))
				.map_err(bad)?;
			*fuel -= x.len();
			return Ok(());
		}
	}
	for (a, b) in x.chunks(reduce::CHUNK).zip(y.chunks(reduce::CHUNK)) {
		debit_chunk(fuel, a.len())?;
		dst.iter_write(k, a, b, c, a.len(), None).map_err(bad)?;
	}
	Ok(())
}

#[cfg(test)]
std::thread_local! {static FAIL_ITER_ALLOC:core::cell::Cell<bool>=const{core::cell::Cell::new(false)};}

fn debit_chunk(fuel: &mut usize, width: usize) -> Result<()> {
	*fuel = fuel
		.checked_sub(width)
		.ok_or_else(|| err(ErrorKind::FuelExhausted))?;
	Ok(())
}
