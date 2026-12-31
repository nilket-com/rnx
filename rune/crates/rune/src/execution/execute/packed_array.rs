use super::*;
impl Executor {
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn array_set_call(
		&mut self,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		let end = start.checked_add(count).ok_or_else(invalid)?;
		let Some([receiver, index, value]) = function.args.get(start as usize..end as usize) else {
			return Err(invalid());
		};
		let read = |slot: u32| {
			if slot >= function.slots {
				return Err(invalid());
			}
			let index = base.checked_add(slot as usize).ok_or_else(invalid)?;
			self.slots.get(index).copied().ok_or_else(invalid)
		};
		let receiver = read(*receiver)?;
		let index = read(*index)?;
		let value = read(*value)?;

		// Lowering reserves a fresh result slot. Its unit value is already
		// in place, so the store has no fallible publication after mutation.
		if read(out)? != Value::Unit {
			return Err(invalid());
		}
		store.array_set(receiver, index, value)
	}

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
		fuel: &mut usize,
		#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
		native: Option<crate::execution::region::cache::IterRoute<'_>>,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		let end = start.checked_add(count).ok_or_else(invalid)?;
		let args = function
			.args
			.get(start as usize..end as usize)
			.ok_or_else(invalid)?;
		let mut values = [Value::Unit; 10];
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
		use super::super::code::{ITER_FIRST, ITER_KIND, ITER_LAST, ITER_ZIP};
		let result = match id {
			ITER_KIND | ITER_ZIP => {
				store.iter_guard(values)?;
				Value::Unit
			}
			ITER_FIRST..=ITER_LAST => {
				let site = function
					.iter_sites
					.iter()
					.find(|s| s.start == start)
					.ok_or_else(invalid)?;
				let eligible = !self.canceled;
				#[cfg(test)]
				let eligible = eligible && !CANCEL_AT_CHARGE.with(|c| c.get().is_some());
				store.iter_run(
					site,
					values,
					fuel,
					eligible,
					#[cfg(all(
						feature = "native-code",
						target_arch = "x86_64",
						target_os = "linux"
					))]
					native,
				)?
			}
			super::super::code::ARRAY_SUM | super::super::code::ARRAY_DOT => {
				let eligible = !self.canceled;
				#[cfg(test)]
				let eligible = eligible && !CANCEL_AT_CHARGE.with(|c| c.get().is_some());
				#[cfg(test)]
				if function.is_transparent_sort() {
					use crate::execution::heap::packed_array::probes::CHECKED;
					CHECKED.set(CHECKED.get() + 1);
				}
				store.reduce_array(id, values, fuel, eligible)?
			}
			_ => store.array_operation(id, values)?,
		};
		self.put(store, dest, result)
	}
}
