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

	pub(crate) fn local_bytes_len(&self, value: Value) -> Result<Value> {
		let Value::Heap(handle) = value else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::Bytes(bytes) = self.payload(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		Ok(Value::U64(bytes.len() as u64))
	}
}

#[cfg(test)]
mod tests;
