//! A private Call descriptor stored as a length and packed little-endian words.
use super::*;

impl Function {
	pub(crate) fn pack_literal_bytes(&mut self, bytes: &[u8]) -> Result<u32> {
		let start = u32::try_from(self.args.len()).map_err(|_| invalid())?;
		let len = u32::try_from(bytes.len()).map_err(|_| invalid())?;
		let words = bytes.len().div_ceil(4) + 1;
		if self
			.args
			.len()
			.checked_add(words)
			.is_none_or(|end| end > MAX_CODE_BYTES / 4)
		{
			return Err(Error::refused(Refusal::CodeLimit));
		}
		self.args.try_reserve(words)?;
		self.args.try_push(len)?;
		for part in bytes.chunks(4) {
			let mut word = [0; 4];
			word[..part.len()].copy_from_slice(part);
			self.args.try_push(u32::from_le_bytes(word))?;
		}
		Ok(start)
	}
}

/// For literal producers the empty operand list starts at the packed length.
pub(in crate::experimental_core) fn literal_bytes_descriptor(
	pool: &[u32],
	start: u32,
	count: u32,
) -> Result<(&[u32], usize)> {
	if count != 0 {
		return Err(invalid());
	}
	let (&len, words) = pool
		.get(start as usize..)
		.and_then(<[u32]>::split_first)
		.ok_or_else(invalid)?;
	let len = len as usize;
	let words = words.get(..len.div_ceil(4)).ok_or_else(invalid)?;
	Ok((words, len))
}

/// The only slot operand precedes the inline pattern. The seal checks the slot
/// through the ordinary Call arguments and the descriptor against the pool prefix.
pub(in crate::experimental_core) fn byte_pattern_descriptor(
	pool: &[u32],
	start: u32,
	count: u32,
) -> Result<(&[u32], usize)> {
	if count != 1 {
		return Err(invalid());
	}
	literal_bytes_descriptor(pool, start.checked_add(1).ok_or_else(invalid)?, 0)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn pattern_operand_precedes_the_packed_bytes() {
		let pool = [7, 5, u32::from_le_bytes(*b"abcd"), 0xff];
		assert_eq!(
			byte_pattern_descriptor(&pool, 0, 1).unwrap(),
			(&pool[2..], 5)
		);
		for (pool, start, count) in [
			(&pool[..3], 0, 1),
			(&pool[..], 0, 0),
			(&pool[..], 0, 2),
			(&pool[..1], 0, 1),
			(&pool[..], u32::MAX, 1),
		] {
			assert!(byte_pattern_descriptor(pool, start, count).is_err());
		}
	}

	#[test]
	fn raw_builder_cannot_return_a_bytes_leaf() {
		let mut f = Function::new(1, 0).unwrap();
		let start = f.pack_literal_bytes(b"x").unwrap();
		let at = Location {
			source: 0,
			revision: 0,
			start: 0,
			end: 1,
		};
		f.push(
			Op::Call {
				out: 0,
				function: BIND_LITERAL_BYTES,
				args_start: start,
				args_len: 0,
			},
			at,
		)
		.unwrap();
		f.push(Op::Return { value: 0 }, at).unwrap();
		let mut builder = Builder::default();
		builder.push(f).unwrap();
		assert!(matches!(builder.finish(),Err(e) if e.kind==ErrorKind::InvalidCode));
	}

	#[test]
	fn seal_checks_byte_descriptor_and_its_destination() {
		let build = |pool: &[u32], out, start, count| -> Result<Code> {
			let mut f = Function::new(1, 0)?;
			f.arguments(pool)?;
			let at = Location {
				revision: 0,
				source: 0,
				start: 0,
				end: 1,
			};
			f.push(
				Op::Call {
					out,
					function: DISCARD_LITERAL_BYTES,
					args_start: start,
					args_len: count,
				},
				at,
			)?;
			f.push(Op::Return { value: 0 }, at)?;
			let mut builder = Builder::default();
			builder.push(f)?;
			builder.finish()
		};
		assert!(build(&[0], 0, 0, 0).is_ok());
		assert!(build(&[3, 0x00ff8001], 0, 0, 0).is_ok());
		for (pool, out, start, count) in [
			(&[][..], 0, 0, 0),
			(&[3][..], 0, 0, 0),
			(&[0][..], 1, 0, 0),
			(&[0][..], 0, 1, 0),
			(&[0][..], 0, 0, 1),
			(&[u32::MAX, 0][..], 0, 0, 0),
		] {
			assert!(
				matches!(build(pool, out, start, count), Err(e) if e.kind == ErrorKind::InvalidCode)
			);
		}
	}
}
