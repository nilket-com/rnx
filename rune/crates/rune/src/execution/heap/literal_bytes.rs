//! Literal Bytes leaves, owned by proven locals or discarded immediately.
use super::*;

impl Store {
	#[cold]
	#[inline(never)]
	pub(crate) fn materialize_literal_bytes(
		&mut self,
		words: &[u32],
		length: usize,
	) -> Result<Value> {
		// The checked code descriptor bounds the copy by the sealed code budget.
		self.admission_room(length)?;
		let mut bytes = Vec::try_with_capacity(length)?;
		for word in words {
			let take = (length - bytes.len()).min(4);
			bytes.try_extend_from_slice(&word.to_le_bytes()[..take])?;
		}
		let value = self.admit(Payload::Bytes(bytes))?;
		#[cfg(test)]
		tests::observe(self, value);
		Ok(value)
	}

	/// Transfer ownership to a fresh handle so every alias of the source sees
	/// the same moved String. The backing allocation and its charge stay paired.
	pub(crate) fn string_into_local_bytes(&mut self, source: Value) -> Result<Value> {
		use super::super::error::MovedAccess;
		self.argument(source, 0, MovedAccess::Take)?;
		if self.tag(source)? != Type::String {
			return Err(err(ErrorKind::InvalidCode));
		}
		let dest = self.take_capture(source)?;
		let Value::Heap(handle) = dest else {
			unreachable!()
		};
		let payload = self.mutable(handle)?;
		let Payload::String(text) = payload else {
			unreachable!()
		};
		*payload = Payload::Bytes(core::mem::take(text).into_bytes());
		#[cfg(test)]
		tests::observe(self, dest);
		Ok(dest)
	}

	fn local_bytes_mut(&mut self, receiver: Value) -> Result<&mut Vec<u8>> {
		let Value::Heap(handle) = receiver else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::Bytes(bytes) = self.mutable(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		Ok(bytes)
	}

	pub(crate) fn clear_local_bytes(&mut self, receiver: Value) -> Result<()> {
		// Charge follows capacity, which clear preserves even for an empty leaf.
		self.local_bytes_mut(receiver)?.clear();
		#[cfg(test)]
		tests::observe_mutation(self, receiver, None);
		Ok(())
	}

	pub(crate) fn set_local_byte(&mut self, receiver: Value, index: usize, byte: u8) -> Result<()> {
		let bytes = self.local_bytes_mut(receiver)?;
		let length = bytes.len();
		let dest = bytes.get_mut(index).ok_or_else(|| {
			err(ErrorKind::IndexOutOfBounds)
				.with_detail(super::super::error::Detail::OutOfRange { index, length })
		})?;
		*dest = byte;
		#[cfg(test)]
		tests::observe_mutation(self, receiver, Some(index));
		Ok(())
	}

	pub(crate) fn push_local_byte(&mut self, receiver: Value, argument: Value) -> Result<()> {
		use super::super::error::{Detail, HostCause, IntTarget, IntValue};
		let Some(integer) = IntValue::of(argument) else {
			let found = self
				.diagnostic_type(argument)
				.ok_or_else(|| err(ErrorKind::InvalidCode))?;
			#[cfg(test)]
			tests::observe_rejection(self, receiver, argument);
			return Err(
				err(ErrorKind::Type).with_detail(Detail::NumericArgumentNumber {
					cause: HostCause::ExpectedNumber,
					arg: 1,
					found,
				}),
			);
		};
		let byte = u8::try_from(integer.wide()).map_err(|_| {
			err(ErrorKind::IntegerCoercion).with_detail(Detail::NumericArgumentCoerce {
				cause: HostCause::IntegerCoercion,
				arg: 1,
				value: integer,
				to: IntTarget::U8,
			})
		})?;
		let Value::Heap(handle) = receiver else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::Bytes(bytes) = self.mutable(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		if bytes.len() < bytes.capacity() {
			bytes.try_push(byte)?;
			#[cfg(test)]
			tests::observe_push(self, receiver, true);
			return Ok(());
		}
		// Reserve the charged capacity explicitly so a failed check cannot change the leaf.
		let capacity = bytes
			.len()
			.checked_mul(2)
			.ok_or_else(|| err(ErrorKind::Overflow))?
			.max(8); // Rune Vec<u8> minimum nonzero capacity.
		let total = self.replacement_bytes(handle, capacity);
		#[cfg(test)]
		if total.is_err() {
			// The drivers release all owners while unwinding the failure.
			tests::observe_push(self, receiver, false);
		}
		let total = total?;
		let Payload::Bytes(bytes) = self.mutable(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		bytes.try_reserve_exact(capacity - bytes.len())?;
		bytes.try_push(byte)?;
		self.entry_mut(handle)?.set_charged_bytes(capacity);
		self.bytes = total;
		#[cfg(test)]
		tests::observe_push(self, receiver, true);
		Ok(())
	}

	/// Stock copies the live slice, even if the source has spare capacity.
	pub(crate) fn clone_local_bytes(&mut self, source: Value) -> Result<Value> {
		let length = self.local_bytes(source)?.len();
		self.admission_room(length)?;
		let mut copy = Vec::try_with_capacity(length)?;
		copy.try_extend_from_slice(self.local_bytes(source)?)?;
		let result = self.admit(Payload::Bytes(copy))?;
		#[cfg(test)]
		tests::observe(self, result);
		Ok(result)
	}

	pub(crate) fn local_bytes(&self, value: Value) -> Result<&Vec<u8>> {
		let Value::Heap(handle) = value else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::Bytes(bytes) = self.payload(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		#[cfg(test)]
		tests::observe_read(self, handle, bytes.len());
		Ok(bytes)
	}
}

#[cfg(test)]
mod tests;

impl Store {
	/// Native argument conversion checks the receiver before explicit arguments.
	#[cold]
	#[inline(never)]
	pub(crate) fn byte_method(
		&mut self,
		method: crate::function::methods::ByteMethod,
		args: &[Value],
	) -> Result<Value> {
		use super::super::error::{Detail, HostCause, MovedAccess, TypeName};
		use crate::function::methods::ByteMethod as M;
		if args.len() != method.arity() as usize || self.tag(args[0])? != Type::Bytes {
			return Err(err(ErrorKind::InvalidCode));
		}
		let receiver = args[0];
		let access = match method {
			M::FromVec => {
				return Err(
					err(ErrorKind::Type).with_detail(Detail::NumericArgumentType {
						cause: HostCause::ExpectedType,
						arg: 0,
						expected: TypeName::Vec,
						found: TypeName::Bytes,
					}),
				)
			}
			M::First | M::Last | M::AsVec => MovedAccess::Read,
			M::IntoVec => MovedAccess::Take,
			M::ExtendStr | M::Reserve | M::ReserveExact | M::ShrinkToFit => MovedAccess::Write,
			_ => return Err(err(ErrorKind::InvalidCode)),
		};
		self.argument(receiver, 0, access)?;
		match method {
			M::First | M::Last => {
				let bytes = self.local_bytes(receiver)?;
				let byte = if method == M::First {
					bytes.first()
				} else {
					bytes.last()
				}
				.copied();
				self.variant(
					Type::Option,
					byte.is_some(),
					byte.map(|b| Value::U64(u64::from(b))),
				)
			}
			M::AsVec | M::IntoVec => {
				let bytes = self.local_bytes(receiver)?;
				let charge = bytes
					.len()
					.checked_mul(size_of::<Value>())
					.filter(|&n| n <= isize::MAX as usize)
					.ok_or_else(|| {
						err(ErrorKind::Allocation).with_detail(Detail::CapacityOverflow)
					})?;
				self.admission_room(charge)?;
				let mut values = Vec::try_with_capacity(bytes.len())?;
				for &byte in bytes {
					values.try_push(Value::U64(u64::from(byte)))?;
				}
				let value = self.admit(Payload::List {
					tag: Type::Vec,
					values,
				})?;
				if method == M::IntoVec {
					if let Err(error) = self.invalidate(receiver) {
						self.release(value)?;
						return Err(error);
					}
				}
				Ok(value)
			}
			M::ExtendStr => {
				self.string_argument(args[1], MovedAccess::Read)?;
				self.resize_bytes(receiver, method, 0, Some(args[1]))
			}
			M::Reserve | M::ReserveExact => {
				self.resize_bytes(receiver, method, self.usize_argument(args[1], 1)?, None)
			}
			M::ShrinkToFit => self.resize_bytes(receiver, method, 0, None),
			_ => Err(err(ErrorKind::InvalidCode)),
		}
	}

	fn resize_bytes(
		&mut self,
		receiver: Value,
		method: crate::function::methods::ByteMethod,
		extra: usize,
		text: Option<Value>,
	) -> Result<Value> {
		use super::super::error::Detail;
		use crate::function::methods::ByteMethod as M;
		let Value::Heap(handle) = receiver else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let bytes = self.local_bytes(receiver)?;
		let suffix = match text {
			Some(value) => self.text(value)?.as_bytes(),
			None => &[],
		};
		let overflow = || err(ErrorKind::Allocation).with_detail(Detail::CapacityOverflow);
		let need = bytes
			.len()
			.checked_add(extra)
			.and_then(|n| n.checked_add(suffix.len()))
			.filter(|&n| n <= isize::MAX as usize)
			.ok_or_else(overflow)?;
		let capacity = match method {
			M::ShrinkToFit => need,
			_ if need <= bytes.capacity() => bytes.capacity(),
			M::ReserveExact => need,
			_ => need.max(bytes.capacity() * 2).max(8),
		};
		if capacity > isize::MAX as usize {
			return Err(overflow());
		}
		if capacity == bytes.capacity() {
			if !suffix.is_empty() {
				// Both handles and access modes are checked above. Bytes and String
				// occupy distinct slots, and the suffix fits without growing the buffer.
				let Some(Value::Heap(source)) = text else {
					return Err(err(ErrorKind::InvalidCode));
				};
				let [dst, src] = self
					.slots
					.get_disjoint_mut([handle.slot as usize, source.slot as usize])
					.map_err(|_| err(ErrorKind::InvalidCode))?;
				let Some(Payload::Bytes(bytes)) =
					dst.entry.as_mut().and_then(|e| e.payload.as_mut())
				else {
					return Err(err(ErrorKind::InvalidCode));
				};
				let Some(Payload::String(text)) =
					src.entry.as_ref().and_then(|e| e.payload.as_ref())
				else {
					return Err(err(ErrorKind::InvalidCode));
				};
				bytes.try_extend_from_slice(text.as_bytes())?;
			}
			return Ok(Value::Unit);
		}
		// Stage the new backing before changing any shared handle or its charge.
		let total = self.replacement_bytes(handle, capacity)?;
		let mut replacement = Vec::try_with_capacity(capacity)?;
		replacement.try_extend_from_slice(bytes)?;
		replacement.try_extend_from_slice(suffix)?;
		*self.local_bytes_mut(receiver)? = replacement;
		self.entry_mut(handle)?.set_charged_bytes(capacity);
		self.bytes = total;
		Ok(Value::Unit)
	}
}
