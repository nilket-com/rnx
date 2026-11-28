//! A discarded literal never enters a script slot, even for hand-built code.
use super::*;

impl Store {
	#[cold]
	#[inline(never)]
	pub(crate) fn discard_literal_bytes(&mut self, words: &[u32], length: usize) -> Result<()> {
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
		self.release(value)
	}
}

#[cfg(test)]
mod tests;
