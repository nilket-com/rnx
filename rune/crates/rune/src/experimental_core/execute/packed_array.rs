use super::*;
impl Executor {
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn array_call(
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
		let end = start.checked_add(count).ok_or_else(invalid)?;
		let args = function
			.args
			.get(start as usize..end as usize)
			.ok_or_else(invalid)?;
		let mut values = [Value::Unit; 2];
		let values = values.get_mut(..args.len()).ok_or_else(invalid)?;
		for (value, &slot) in values.iter_mut().zip(args) {
			*value = *self
				.slots
				.get(base.checked_add(slot as usize).ok_or_else(invalid)?)
				.ok_or_else(invalid)?;
		}
		let dest = base
			.checked_add(out as usize)
			.filter(|i| *i < self.slots.len())
			.ok_or_else(invalid)?;
		let result = store.array_operation(id, values)?;
		self.put(store, dest, result)
	}
}
