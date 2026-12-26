//! Certified Vec constructors use existing List storage and ordinary Call.
use super::*;

impl Executor {
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn vec_constructor_call(
		&mut self,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		id: u32,
		start: u32,
		count: u32,
	) -> Result<()> {
		if id == super::super::code::VEC_RESIZE {
			return self.vec_resize_call(store, function, base, out, start, count);
		}
		let invalid = || error(ErrorKind::InvalidCode);
		let capacity = id == super::super::code::VEC_WITH_CAPACITY;
		if !matches!(
			id,
			super::super::code::VEC_NEW | super::super::code::VEC_WITH_CAPACITY
		) || count != u32::from(capacity)
			|| out >= function.slots
		{
			return Err(invalid());
		}
		let destination = base.checked_add(out as usize).ok_or_else(invalid)?;
		if self.slots.get(destination).is_none() {
			return Err(invalid());
		}
		let end = start.checked_add(count).ok_or_else(invalid)?;
		let args = function
			.args
			.get(start as usize..end as usize)
			.ok_or_else(invalid)?;
		let n = if capacity {
			let slot = args[0];
			if slot >= function.slots {
				return Err(invalid());
			}
			let value = *self
				.slots
				.get(base.checked_add(slot as usize).ok_or_else(invalid)?)
				.ok_or_else(invalid)?;
			store.vec_capacity_argument(value)?
		} else {
			0
		};
		let value = store.vec_with_capacity(n)?;
		self.put(store, destination, value)
	}

	/// `Vec.capacity` of the operand.
	#[cold]
	#[inline(never)]
	pub(super) fn vec_capacity_call(
		&mut self,
		store: &mut Store,
		function: &code::Function,
		base: usize,
		out: u32,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		let end = start.checked_add(count).ok_or_else(invalid)?;
		let &[receiver] = function
			.args
			.get(start as usize..end as usize)
			.ok_or_else(invalid)?
		else {
			return Err(invalid());
		};
		if receiver >= function.slots || out >= function.slots {
			return Err(invalid());
		}
		let at = |slot: u32| base.checked_add(slot as usize).ok_or_else(invalid);
		let receiver = *self.slots.get(at(receiver)?).ok_or_else(invalid)?;
		let room = store.vec_capacity(receiver)?;
		self.put(store, at(out)?, room)
	}

	/// Holds the vector in the first operand, see `HOLD_VECTOR`.
	#[cold]
	#[inline(never)]
	pub(super) fn hold_call(
		&mut self,
		store: &mut Store,
		function: &code::Function,
		base: usize,
		out: u32,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		let end = start.checked_add(count).ok_or_else(invalid)?;
		let &[receiver, found] = function
			.args
			.get(start as usize..end as usize)
			.ok_or_else(invalid)?
		else {
			return Err(invalid());
		};
		let get = |slot: u32| -> Result<Value> {
			let slot = Some(slot).filter(|&s| s < function.slots);
			slot.and_then(|s| base.checked_add(s as usize))
				.and_then(|at| self.slots.get(at))
				.copied()
				.ok_or_else(invalid)
		};
		get(out)?;
		let hold = store.hold_vector(get(receiver)?, get(found)?)?;
		self.put(store, base + out as usize, hold)
	}

	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn mutation_call(
		&mut self,
		store: &mut Store,
		function: &code::Function,
		base: usize,
		out: u32,
		method: crate::function::object::Mutation,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		if count != method.arity() || out >= function.slots {
			return Err(invalid());
		}
		let destination = base.checked_add(out as usize).ok_or_else(invalid)?;
		if self.slots.get(destination).is_none() {
			return Err(invalid());
		}
		let end = start.checked_add(count).ok_or_else(invalid)?;
		let args = function
			.args
			.get(start as usize..end as usize)
			.ok_or_else(invalid)?;
		let mut values = [Value::Unit; 3];
		for (value, &slot) in values.iter_mut().zip(args) {
			if slot >= function.slots {
				return Err(invalid());
			}
			*value = *self
				.slots
				.get(base.checked_add(slot as usize).ok_or_else(invalid)?)
				.ok_or_else(invalid)?;
		}
		let result = store.mutation(method, &values)?;
		self.put(store, destination, result)
	}
}
