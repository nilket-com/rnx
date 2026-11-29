//! Literal Bytes leaves, owned by one proven local or discarded immediately.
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

	pub(crate) fn push_local_byte(&mut self, receiver: Value, argument: Value) -> Result<()> {
		use super::super::error::{Detail, HostCause, IntTarget, IntValue};
		let Some(integer) = IntValue::of(argument) else {
			let found = self
				.diagnostic_type(argument)
				.ok_or_else(|| err(ErrorKind::InvalidCode))?;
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
			return Ok(());
		}
		// Reserve the charged capacity explicitly so a failed check cannot change the leaf.
		let capacity = bytes
			.len()
			.checked_mul(2)
			.ok_or_else(|| err(ErrorKind::Overflow))?
			.max(1);
		let total = self.replacement_bytes(handle, capacity)?;
		let Payload::Bytes(bytes) = self.mutable(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		bytes.try_reserve_exact(capacity - bytes.len())?;
		bytes.try_push(byte)?;
		self.entry_mut(handle)?.set_charged_bytes(capacity);
		self.bytes = total;
		Ok(())
	}

	pub(crate) fn local_bytes(&self, value: Value) -> Result<&[u8]> {
		let Value::Heap(handle) = value else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::Bytes(bytes) = self.payload(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		Ok(bytes)
	}
}

#[cfg(test)]
mod tests;
