//! C17c numeric calls. Operands were evaluated in source order.
use super::*;
use crate::function::number::{Method, Pair, Receiver};

impl Executor {
	/// Resolve the numeric provider by ID or receiver. On a numeric miss,
	/// route collection mutations before reading the two numeric slots.
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn number_call(
		&mut self,
		code: &Code,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		id: u32,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		let (pair, method) = match Pair::from_id(id) {
			Some(pair) => (Some(pair), pair.method()),
			None => match Method::from_dynamic_id(id) {
				Some(method) => (None, method),
				None => {
					if id == super::super::code::HOLD_VECTOR {
						return self.hold_call(store, function, base, out, start, count);
					}
					if let Some(operation) = crate::function::library::Operation::from_id(id) {
						return self
							.library_call(store, function, base, out, operation, start, count);
					}
					if id == super::super::code::VEC_CAPACITY {
						return self.vec_capacity_call(store, function, base, out, start, count);
					}
					if super::super::code::later_text_intrinsic(id).is_some() {
						return self.text_call(store, function, base, out, id, start, count);
					}
					if let Some(method) = crate::function::object::Mutation::from_id(id) {
						return self
							.mutation_call(store, function, base, out, method, start, count);
					}
					if super::super::code::held_intrinsic(id).is_some() {
						return self.text_call(store, function, base, out, id, start, count);
					}
					if let Some(operation) = crate::function::packed::Operation::from_id(id) {
						return self
							.packed_call(store, function, base, out, operation, start, count);
					}
					if let Some(operation) = crate::function::collections::Operation::from_id(id) {
						return self
							.collection_call(store, function, base, out, operation, start, count);
					}
					return self.byte_method_call(store, function, base, out, id, start, count);
				}
			},
		};
		if count != method.arity() || out >= function.slots {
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
		let values = &values[..count as usize];
		let destination = base.checked_add(out as usize).ok_or_else(invalid)?;
		let pair = match pair {
			Some(pair) => pair,
			None => {
				let receiver = match values[0] {
					Value::I64(_) => Some(Receiver::I64),
					Value::U64(_) => Some(Receiver::U64),
					Value::F64(_) => Some(Receiver::F64),
					Value::Char(_) => Some(Receiver::Char),
					_ => None,
				};
				match receiver.and_then(|r| Pair::new(method, r)) {
					Some(pair) => pair,
					None => return Err(missing_method(code, store, values[0], method)),
				}
			}
		};
		let result = store.number(pair, values)?;
		self.put(store, destination, result)
	}
}

impl Executor {
	/// One step of a library body for packed values, snapshots or conversions.
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	fn packed_call(
		&mut self,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		operation: crate::function::packed::Operation,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		if count != operation.arity() || out >= function.slots {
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
		let result = store.packed_call(operation, values)?;
		self.put(store, base + out as usize, result)
	}
	/// A method of the library for any receiver that has it.
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	fn collection_call(
		&mut self,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		operation: crate::function::collections::Operation,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		if count != operation.arity() || out >= function.slots {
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
		let result = store.collection_call(operation, values)?;
		self.put(store, base + out as usize, result)
	}
	/// A method of the library for any receiver that has it.
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	fn library_call(
		&mut self,
		store: &mut Store,
		function: &super::super::code::Function,
		base: usize,
		out: u32,
		operation: crate::function::library::Operation,
		start: u32,
		count: u32,
	) -> Result<()> {
		let invalid = || error(ErrorKind::InvalidCode);
		if count != operation.arity() || out >= function.slots {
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
		let result = store.library_method(operation, values[0], values[1])?;
		self.put(store, base + out as usize, result)
	}
}

/// The stock missing-method error; the compile proved no receiver of this
/// type provides the name.
fn missing_method(code: &Code, store: &Store, receiver: Value, method: Method) -> Error {
	let invalid = || error(ErrorKind::InvalidCode);
	let Some(target) = store.diagnostic_type(receiver) else {
		return invalid();
	};
	let instance = match target {
		TypeName::Struct(n) => super::super::nominal::hash_copy(n).map(crate::Hash::new),
		_ => target.builtin_hash(),
	};
	let Some(instance) = instance else {
		return invalid();
	};
	let hash = crate::Hash::associated_function(instance, method.hash());
	if !code.absent_method(hash) {
		return invalid();
	}
	error(ErrorKind::Type).with_detail(Detail::MissingInstanceFunction {
		target,
		instance,
		hash,
	})
}
