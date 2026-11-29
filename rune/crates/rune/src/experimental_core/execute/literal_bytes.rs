//! The proof-dependent operations share the cold certified call route.
use super::*;

impl Executor {
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn literal_bytes_call(
		&mut self,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		id: u32,
		args_start: u32,
		args_len: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		let dest = base
			.checked_add(out as usize)
			.filter(|&n| n < self.slots.len())
			.ok_or_else(invalid)?;
		use super::super::code::{
			LOCAL_BYTES_CAPACITY, LOCAL_BYTES_LEN, MATCH_LITERAL_BYTES, STRING_INTO_LOCAL_BYTES,
		};
		let result = if id == super::super::code::LOCAL_BYTES_PUSH {
			if args_len != 2 {
				return Err(invalid());
			}
			let start = args_start as usize;
			let pair = function
				.args
				.get(start..)
				.and_then(|args| args.first_chunk::<2>())
				.ok_or_else(invalid)?;
			let read = |slot: u32| {
				base.checked_add(slot as usize)
					.and_then(|index| self.slots.get(index))
					.copied()
					.ok_or_else(invalid)
			};
			store.push_local_byte(read(pair[0])?, read(pair[1])?)?;
			Value::Unit
		} else if matches!(
			id,
			LOCAL_BYTES_LEN | MATCH_LITERAL_BYTES | LOCAL_BYTES_CAPACITY | STRING_INTO_LOCAL_BYTES
		) {
			if args_len != 1 {
				return Err(invalid());
			}
			let arg = *function.args.get(args_start as usize).ok_or_else(invalid)?;
			let index = base.checked_add(arg as usize).ok_or_else(invalid)?;
			let value = *self.slots.get(index).ok_or_else(invalid)?;
			if id == MATCH_LITERAL_BYTES {
				let (words, len) = super::super::code::byte_pattern_descriptor(
					&function.args,
					args_start,
					args_len,
				)?;
				let bytes = store.local_bytes(value)?;
				Value::Bool(
					bytes.len() == len
						&& bytes
							.iter()
							.copied()
							.eq(words.iter().flat_map(|w| w.to_le_bytes()).take(len)),
				)
			} else if id == STRING_INTO_LOCAL_BYTES {
				store.string_into_local_bytes(value)?
			} else if id == LOCAL_BYTES_CAPACITY {
				Value::U64(store.local_bytes(value)?.capacity() as u64)
			} else {
				Value::U64(store.local_bytes(value)?.len() as u64)
			}
		} else {
			let (words, length) =
				super::super::code::literal_bytes_descriptor(&function.args, args_start, args_len)?;
			let value = store.materialize_literal_bytes(words, length)?;
			if id == super::super::code::DISCARD_LITERAL_BYTES {
				store.release(value)?;
				Value::Unit
			} else {
				value
			}
		};
		self.put(store, dest, result)
	}
}
