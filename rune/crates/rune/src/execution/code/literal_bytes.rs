//! Private byte calls store packed literals or an operation tag in the argument pool.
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
pub(in crate::execution) fn literal_bytes_descriptor(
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
pub(in crate::execution) fn byte_pattern_descriptor(
	pool: &[u32],
	start: u32,
	count: u32,
) -> Result<(&[u32], usize)> {
	if count != 1 {
		return Err(invalid());
	}
	literal_bytes_descriptor(pool, start.checked_add(1).ok_or_else(invalid)?, 0)
}

// No pattern this long fits in the code budget. Only the word after
// the slot is a discriminator, so all packed payloads remain legal.
pub(in crate::execution) const FIRST_BYTE_TAG: u32 = u32::MAX - 1;
pub(in crate::execution) const LAST_BYTE_TAG: u32 = u32::MAX - 2;
// With two operands the tag follows both slots, never a pattern payload.
pub(in crate::execution) const INDEX_TAG: u32 = u32::MAX - 3;
pub(in crate::execution) const CLEAR_TAG: u32 = u32::MAX - 4;
pub(in crate::execution) const SET_TAG: u32 = u32::MAX - 5;
const _: () = assert!(CLEAR_TAG as usize > MAX_CODE_BYTES && SET_TAG as usize > MAX_CODE_BYTES);
const _: () = assert!(INDEX_TAG as usize > MAX_CODE_BYTES);
const _: () =
	assert!(FIRST_BYTE_TAG as usize > MAX_CODE_BYTES && LAST_BYTE_TAG as usize > MAX_CODE_BYTES);

pub(in crate::execution) enum ByteRead<'a> {
	Pattern(&'a [u32], usize),
	First,
	Last,
	Index(u32),
	Clear,
	Set { key: u32, value: u32 },
}
impl ByteRead<'_> {
	// Only mutations require a separate unit destination. The two
	// scalar operands may refer to the same local.
	pub(in crate::execution) fn check_output(&self, receiver: u32, out: u32) -> Result<()> {
		match *self {
			Self::Clear if receiver == out => Err(invalid()),
			Self::Set { key, value }
				if receiver == out || [key, value].iter().any(|&n| n == receiver || n == out) =>
			{
				Err(invalid())
			}
			_ => Ok(()),
		}
	}
}

pub(in crate::execution) fn byte_read_descriptor(
	pool: &[u32],
	start: u32,
	count: u32,
) -> Result<ByteRead<'_>> {
	if count == 3 {
		let [_, key, value, SET_TAG] = *pool
			.get(start as usize..)
			.and_then(|words| words.first_chunk::<4>())
			.ok_or_else(invalid)?
		else {
			return Err(invalid());
		};
		return Ok(ByteRead::Set { key, value });
	}
	if count == 2 {
		let [_, key, INDEX_TAG] = *pool
			.get(start as usize..)
			.and_then(|words| words.first_chunk::<3>())
			.ok_or_else(invalid)?
		else {
			return Err(invalid());
		};
		return Ok(ByteRead::Index(key));
	}
	if count != 1 {
		return Err(invalid());
	}
	let at = start.checked_add(1).ok_or_else(invalid)?;
	match *pool.get(at as usize).ok_or_else(invalid)? {
		CLEAR_TAG => Ok(ByteRead::Clear),
		FIRST_BYTE_TAG => Ok(ByteRead::First),
		LAST_BYTE_TAG => Ok(ByteRead::Last),
		_ => {
			let (words, len) = byte_pattern_descriptor(pool, start, count)?;
			Ok(ByteRead::Pattern(words, len))
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn pattern_operand_precedes_the_packed_bytes() {
		check_read_descriptors();
		check_mutation_descriptors();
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
	impl Code {
		pub(in crate::execution) fn corrupt_byte_index_for_test(
			&mut self,
			function: u32,
			word: usize,
			end: bool,
		) {
			let f = &mut self.functions[function as usize];
			let Op::Call {
				function: MATCH_LITERAL_BYTES,
				args_start,
				args_len: 2,
				..
			} = f.operation(2).unwrap()
			else {
				panic!("missing index")
			};
			f.args[args_start as usize + word] = if end { f.slots } else { u32::MAX };
		}

		// Exercise the executor's check independently of the seal.
		pub(in crate::execution) fn corrupt_byte_read_for_test(&mut self, main: u32) {
			let f = &mut self.functions[main as usize];
			let Op::Call {
				function: MATCH_LITERAL_BYTES,
				args_start,
				..
			} = f.operation(1).unwrap()
			else {
				panic!("missing read")
			};
			f.args[args_start as usize + 1] = u32::MAX;
		}
	}

	fn check_read_descriptors() {
		let pool = [0, FIRST_BYTE_TAG, 0, LAST_BYTE_TAG, 0, 4, FIRST_BYTE_TAG];
		assert!(matches!(
			byte_read_descriptor(&pool, 0, 1),
			Ok(ByteRead::First)
		));
		assert!(matches!(
			byte_read_descriptor(&pool, 2, 1),
			Ok(ByteRead::Last)
		));
		assert!(matches!(
			byte_read_descriptor(&pool, 4, 1),
			Ok(ByteRead::Pattern([FIRST_BYTE_TAG], 4))
		));
		for start in [0, 2] {
			assert!(byte_pattern_descriptor(&pool, start, 1).is_err());
			assert!(literal_bytes_descriptor(&pool, start + 1, 0).is_err());
		}
		let build = |pool: &[u32], start, count, out, template: bool| -> Result<Builder> {
			let mut f = Function::new(2, 1)?;
			let at = Location {
				source: 0,
				revision: 0,
				start: 0,
				end: 1,
			};
			f.arguments(pool)?;
			f.push(
				Op::Call {
					function: MATCH_LITERAL_BYTES,
					out,
					args_start: start,
					args_len: count,
				},
				at,
			)?;
			if template {
				f.push(
					Op::Template {
						out: 1,
						args_start: 0,
						args_len: 2,
					},
					at,
				)?;
			}
			f.push(Op::Return { value: 1 }, at)?;
			let mut builder = Builder::default();
			builder.push(f)?;
			Ok(builder)
		};
		let indexed = [0, 1, INDEX_TAG, 0];
		assert!(matches!(
			byte_read_descriptor(&indexed, 0, 2),
			Ok(ByteRead::Index(1))
		));
		assert!(byte_pattern_descriptor(&indexed, 0, 2).is_err());
		assert!(literal_bytes_descriptor(&indexed, 0, 2).is_err());
		assert!(build(&indexed, 0, 2, 1, false)
			.unwrap()
			.finish_validated(&nominal_valid)
			.is_ok());
		assert!(
			matches!(build(&indexed,0,2,1,false).unwrap().finish(),Err(e) if e.kind==ErrorKind::InvalidCode)
		);
		let pattern = [0, 4, INDEX_TAG, 0, 0];
		assert!(matches!(
			byte_read_descriptor(&pattern, 0, 1),
			Ok(ByteRead::Pattern([INDEX_TAG], 4))
		));
		assert!(matches!(
			byte_read_descriptor(&pattern, 3, 1),
			Ok(ByteRead::Pattern([], 0))
		));
		// A template takes the last six words out of the descriptor pool.
		let intrusion = [0, 6, 0, 1, 0, 0, 0, 0, 0, 0];
		assert!(
			matches!(build(&intrusion,2,2,1,true).unwrap().finish_validated(&nominal_valid),Err(e) if e.kind==ErrorKind::InvalidCode)
		);
		for start in [0, 2, 4] {
			let b = build(&pool, start, 1, 1, false).unwrap();
			assert!(b.finish_validated(&nominal_valid).is_ok());
			assert!(
				matches!(build(&pool,start,1,1,false).unwrap().finish(),Err(e) if e.kind==ErrorKind::InvalidCode)
			);
		}
		for (input, start, count, out) in [
			(&indexed[..1], 0, 2, 1),
			(&indexed[..2], 0, 2, 1),
			(&indexed[..], 0, 3, 1),
			(&indexed[..], u32::MAX, 2, 1),
			(&indexed[..], 0, 2, 2),
			(&[2, 0, INDEX_TAG], 0, 2, 1),
			(&[0, 2, INDEX_TAG], 0, 2, 1),
			(&[0, 1, 0], 0, 2, 1),
			(&[0, 1, u32::MAX], 0, 2, 1),
			(&[0, 1, FIRST_BYTE_TAG], 0, 2, 1),
			(&[0, 1, LAST_BYTE_TAG], 0, 2, 1),
			(&[][..], 0, 1, 1),
			(&[0][..], 0, 1, 1),
			(&[0, u32::MAX], 0, 1, 1),
			(&[0, 5, 255], 0, 1, 1),
			(&pool[..], 0, 0, 1),
			(&pool[..], 0, 2, 1),
			(&pool[..], u32::MAX, 1, 1),
			(&pool[..], 2, 1, 2),
			(&[2, FIRST_BYTE_TAG], 0, 1, 1),
		] {
			let sealed = build(input, start, count, out, false)
				.unwrap()
				.finish_validated(&nominal_valid);
			assert!(matches!(sealed,Err(e) if e.kind==ErrorKind::InvalidCode));
		}
		// The first zero of a template record cannot supply a missing length.
		for (words, valid) in [
			(&[0, 6, 0, 0, 0, 0, 0, 0, 0, 0][..], true),
			(&[0, 5, 0, 0, 0, 0, 0, 0, 0][..], false),
		] {
			assert!(byte_read_descriptor(words, 2, 1).is_ok());
			let sealed = build(words, 2, 1, 1, true)
				.unwrap()
				.finish_validated(&nominal_valid);
			if valid {
				assert!(sealed.is_ok());
			} else {
				assert!(matches!(sealed,Err(e) if e.kind==ErrorKind::InvalidCode));
			}
		}
	}

	fn check_mutation_descriptors() {
		let build = |pool: &[u32], start, count, out, template: bool| -> Result<Builder> {
			let mut f = Function::new(4, 3)?;
			let at = Location {
				source: 0,
				revision: 0,
				start: 0,
				end: 1,
			};
			f.arguments(pool)?;
			f.push(
				Op::Call {
					function: MATCH_LITERAL_BYTES,
					out,
					args_start: start,
					args_len: count,
				},
				at,
			)?;
			if template {
				f.push(
					Op::Template {
						out: 3,
						args_start: 0,
						args_len: 2,
					},
					at,
				)?;
			}
			f.push(Op::Return { value: 3 }, at)?;
			let mut b = Builder::default();
			b.push(f)?;
			Ok(b)
		};
		for (words, count) in [
			(&[0, CLEAR_TAG][..], 1),
			(&[0, 1, 2, SET_TAG], 3),
			(&[0, 1, 1, SET_TAG], 3),
		] {
			let seal = |args: &[u32], start, n, out| {
				build(args, start, n, out, false)
					.unwrap()
					.finish_validated(&nominal_valid)
			};
			assert!(seal(words, 0, count, 3).is_ok());
			assert!(
				matches!(build(words,0,count,3,false).unwrap().finish(),Err(e) if e.kind==ErrorKind::InvalidCode)
			);
			for end in 0..words.len() {
				assert!(
					matches!(seal(&words[..end],0,count,3),Err(e) if e.kind==ErrorKind::InvalidCode)
				);
			}
			for n in [0, 1, 2, 3, 4, u32::MAX] {
				// A count of one can reinterpret a small key as a packed pattern length.
				if n != count && !(count == 3 && n == 1) {
					assert!(matches!(seal(words,0,n,3),Err(e) if e.kind==ErrorKind::InvalidCode));
				}
			}
			assert!(seal(words, u32::MAX, count, 3).is_err());
			for out in [0, 4, u32::MAX] {
				assert!(seal(words, 0, count, out).is_err());
			}
			for i in 0..count as usize {
				for bad in [0, 3, 4, u32::MAX] {
					if i == 0 && bad == 0 {
						continue;
					}
					let mut damaged = words.to_vec();
					damaged[i] = bad;
					assert!(seal(&damaged, 0, count, 3).is_err());
				}
			}
			let tag = words[count as usize];
			for bad in [
				u32::MAX,
				if count == 1 { SET_TAG } else { CLEAR_TAG },
				INDEX_TAG,
			] {
				let mut damaged = words.to_vec();
				damaged[count as usize] = bad;
				assert!(seal(&damaged, 0, count, 3).is_err());
			}
			assert!(
				matches!(byte_read_descriptor(&[0,4,tag],0,1),Ok(ByteRead::Pattern([word],4)) if *word==tag)
			);
		}
		// The template payload is outside the call operand pool.
		let words = [0, 6, 0, 1, 0, 0, 0, 0, 0, 0];
		assert!(
			matches!(build(&words,2,3,3,true).unwrap().finish_validated(&nominal_valid),Err(e) if e.kind==ErrorKind::InvalidCode)
		);
	}

	impl Code {
		pub(in crate::execution) fn corrupt_mutation_for_test(
			&mut self,
			id: u32,
			count: usize,
			word: usize,
			overlap: bool,
		) {
			let f = &mut self.functions[id as usize];
			let Op::Call {
				function: MATCH_LITERAL_BYTES,
				out,
				args_start,
				args_len,
			} = f.operation(count).unwrap()
			else {
				panic!("missing mutation")
			};
			assert_eq!(args_len as usize, count);
			let start = args_start as usize;
			f.args[start + word] = if word == count {
				u32::MAX
			} else if !overlap {
				f.slots
			} else if word == 0 {
				out
			} else {
				f.args[start]
			};
		}
	}
}
