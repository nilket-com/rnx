//! Literal materialization, conversion and pattern matching share the cold certified call route.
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
		// Both drivers dispatch on the top frame. Its window ends at
		// slots.len(), so checked base-relative accesses also enforce
		// the frame bound without passing more function fields here.
		let dest = base
			.checked_add(out as usize)
			.filter(|&n| n < self.slots.len())
			.ok_or_else(invalid)?;
		use super::super::code::{
			BIND_LITERAL_BYTES, MATCH_LITERAL_BYTES, STRING_INTO_LOCAL_BYTES,
		};
		if out >= function.slots {
			return Err(invalid());
		}
		let result = match id {
			BIND_LITERAL_BYTES => {
				let (words, len) = super::super::code::literal_bytes_descriptor(
					&function.args,
					args_start,
					args_len,
				)?;
				store.materialize_literal_bytes(words, len)?
			}
			MATCH_LITERAL_BYTES | STRING_INTO_LOCAL_BYTES if args_len == 1 => {
				let &slot = function.args.get(args_start as usize).ok_or_else(invalid)?;
				if slot >= function.slots {
					return Err(invalid());
				}
				let value = *self
					.slots
					.get(base.checked_add(slot as usize).ok_or_else(invalid)?)
					.ok_or_else(invalid)?;
				if id == MATCH_LITERAL_BYTES {
					let (words, len) = super::super::code::byte_pattern_descriptor(
						&function.args,
						args_start,
						args_len,
					)?;
					Value::Bool(if store.tag(value)? == super::super::value::Type::Bytes {
						let bytes = store.local_bytes(value)?;
						bytes.len() == len
							&& bytes
								.iter()
								.copied()
								.eq(words.iter().flat_map(|word| word.to_le_bytes()).take(len))
					} else {
						false
					})
				} else {
					store.string_into_local_bytes(value)?
				}
			}
			_ => return Err(invalid()),
		};
		self.put(store, dest, result)
	}
}

impl Executor {
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn byte_method_call(
		&mut self,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		id: u32,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		let method = crate::function::methods::ByteMethod::from_id(id).ok_or_else(invalid)?;
		if count != method.arity() || out >= function.slots {
			return Err(invalid());
		}
		let destination = base
			.checked_add(out as usize)
			.filter(|&i| i < self.slots.len())
			.ok_or_else(invalid)?;
		let end = start.checked_add(count).ok_or_else(invalid)?;
		let args = function
			.args
			.get(start as usize..end as usize)
			.ok_or_else(invalid)?;
		let mut values = [Value::Unit; 2];
		for (value, &slot) in values.iter_mut().zip(args) {
			if slot >= function.slots {
				return Err(invalid());
			}
			*value = *self
				.slots
				.get(base.checked_add(slot as usize).ok_or_else(invalid)?)
				.ok_or_else(invalid)?;
		}
		let result = store.byte_method(method, &values[..count as usize])?;
		self.put(store, destination, result)
	}
}
