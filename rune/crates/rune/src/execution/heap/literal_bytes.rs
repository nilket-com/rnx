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
