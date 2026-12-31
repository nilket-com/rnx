//! C17d iterator terminal and C17e adapter intrinsics. Operands were evaluated in source order.
use super::*;
use crate::function::iter_terminal::Intrinsic;

impl Executor {
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn terminal_call(
		&mut self,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		intrinsic: Intrinsic,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		if count != intrinsic.arity() || out >= function.slots {
			return Err(invalid());
		}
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
		let [a, b] = values;
		let number = |value| match value {
			Value::U64(n) => Ok(n),
			_ => Err(invalid()),
		};
		let result = match intrinsic {
			Intrinsic::AdapterCount => {
				let n = store.adapter_count(a)?;
				Value::U64(u64::try_from(n).map_err(|_| invalid())?)
			}
			Intrinsic::CloneI64 => {
				store.integer_clone(a, crate::function::iter_terminal::Number::I64)?
			}
			Intrinsic::CloneU64 => {
				store.integer_clone(a, crate::function::iter_terminal::Number::U64)?
			}
			Intrinsic::RequireNext => {
				store.require_next(a)?;
				Value::Unit
			}
			Intrinsic::ReadCursor => {
				store.read_cursor(a)?;
				Value::Unit
			}
			Intrinsic::Range => store.range_iterator(a, b)?,
			Intrinsic::Seed(target) => store.number_element(a, target)?,
			Intrinsic::Sum => store.number_fold(a, b, false)?,
			Intrinsic::Product => store.number_fold(a, b, true)?,
			Intrinsic::Insert => {
				store.collect_insert(a, b)?;
				Value::Unit
			}
			Intrinsic::IntoTuple => store.collect_tuple(a)?,
			Intrinsic::Append => {
				store.collect_append(a, b)?;
				Value::Unit
			}
			Intrinsic::OptionSome => Value::Bool(store.option_some(a)?),
			Intrinsic::RevEmpty => Value::Bool(store.rev_empty(a)?),
			Intrinsic::RevLast => Value::U64(store.rev_last(a)?),
			Intrinsic::RevAt => store.rev_at(a, b)?,
			Intrinsic::IntoIter => store.protocol_iterator(a)?,
			Intrinsic::PromiseTake => Value::U64(store.promise(a)?.min(number(b)?)),
			Intrinsic::PromiseSkip => Value::U64(store.promise(a)?.saturating_sub(number(b)?)),
			Intrinsic::PromiseChain => {
				Value::U64(store.promise(a)?.saturating_add(store.promise(b)?))
			}
			Intrinsic::PromiseWindow => {
				Value::U64(number(b)?.saturating_sub(number(a)?).saturating_add(1))
			}
			Intrinsic::Reserved => store.vec_with_promise(a)?,
			Intrinsic::OwnSource => {
				store.own_source(a)?;
				Value::Unit
			}
		};
		self.put(
			store,
			base.checked_add(out as usize).ok_or_else(invalid)?,
			result,
		)
	}
}
