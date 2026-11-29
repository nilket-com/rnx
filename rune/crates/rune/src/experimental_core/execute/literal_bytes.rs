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
		let result = if id == super::super::code::LOCAL_BYTES_LEN {
			if args_len != 1 {
				return Err(invalid());
			}
			let arg = *function.args.get(args_start as usize).ok_or_else(invalid)?;
			let index = base.checked_add(arg as usize).ok_or_else(invalid)?;
			store.local_bytes_len(*self.slots.get(index).ok_or_else(invalid)?)?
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
