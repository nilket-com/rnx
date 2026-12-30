//! Futures that wait together. A list of futures and the stack of each one that
//! waits are lists of the store, so the store's limits count them, and the last
//! owner of a stack releases what its frames hold.
use super::boxed_iterator::{Held, Kind};
use super::*;

/// The parts of a list of futures, before its places.
const GUARD: usize = 0;
/// The place of the stack that waits for the list, or two units for the first
/// stack of an invocation. A number, since that stack owns the list.
const OWNER: usize = 1;
const OWNER_INDEX: usize = 2;
const LEFT: usize = 3;
/// The places to run, in the order in which they became ready.
const HEAD: usize = 4;
const TAIL: usize = 5;
/// The function that runs a future on a stack of its own, and the one that
/// waits for a single future which has already started.
const TASK: usize = 6;
const ONE: usize = 7;
/// What the list gives: the type of all results, or see [`Gives`].
const GIVES: usize = 8;
const RESULT: usize = 9;
const PLACES: usize = 10;

/// The call or the stack of a future, in its tuple, and what waits for it once
/// it has started.
const CALL: usize = 0;
const WAITS: usize = 1;
/// In the place of the call of a future that has ended.
const ENDED: Value = Value::I64(-1);

/// What a list of futures gives, once it need not wait any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gives {
	/// Every result, as a vector or a tuple.
	All(Type),
	/// The place and the result of the first future that ends.
	First,
	/// The result of the only future.
	Only,
}

/// The state of a future that was taken out of its value.
pub(crate) enum Taken {
	Call(Value),
	/// A stack, and the function that waits for one.
	Stack(Value, Value),
	Ended,
}

/// The link of a place: the next one to run, or one of these.
const END: u64 = u64::MAX;
const IDLE: u64 = u64::MAX - 1;
const SETTLED: u64 = u64::MAX - 2;

/// A future of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
	pub(crate) list: Handle,
	pub(crate) index: u32,
}

/// What a place holds.
pub(crate) enum Waiting {
	/// The call of a future that has not started.
	Call(Value),
	/// A stack that waits for a host function, or for the futures of a list.
	Host,
	List(Handle),
	/// The future has ended before.
	Ended,
}

fn invalid() -> Error {
	err(ErrorKind::InvalidCode)
}

fn number(value: Value) -> Result<u64> {
	match value {
		Value::U64(n) => Ok(n),
		_ => Err(invalid()),
	}
}

fn pack(h: Handle) -> Value {
	Value::U64(u64::from(h.slot) << 32 | u64::from(h.generation))
}

fn unpack(value: Value) -> Result<Handle> {
	let n = number(value)?;
	Ok(Handle {
		slot: (n >> 32) as u32,
		generation: n as u32,
	})
}

/// Adds copies, which own nothing yet.
pub(crate) fn copy(to: &mut Vec<Value>, from: &[Value]) -> Result<()> {
	to.try_reserve(from.len())?;
	for value in from {
		to.try_push(*value)?;
	}
	Ok(())
}

fn place(index: usize) -> usize {
	PLACES + 2 * index
}

impl Store {
	fn parts(&self, h: Handle) -> Result<&[Value]> {
		match self.payload(h)? {
			Payload::List { values, .. } => Ok(values),
			_ => Err(invalid()),
		}
	}

	fn parts_mut(&mut self, h: Handle) -> Result<&mut Vec<Value>> {
		match self.mutable(h)? {
			Payload::List { values, .. } => Ok(values),
			_ => Err(invalid()),
		}
	}

	fn number_at(&self, h: Handle, at: usize) -> Result<u64> {
		number(*self.parts(h)?.get(at).ok_or_else(invalid)?)
	}

	/// Writes a scalar over a scalar.
	fn write(&mut self, h: Handle, at: usize, value: Value) -> Result<()> {
		let part = self.parts_mut(h)?.get_mut(at).ok_or_else(invalid)?;
		debug_assert!(Self::is_slot_scalar(part) && Self::is_slot_scalar(&value));
		*part = value;
		Ok(())
	}

	/// Moves a value into a part that holds none.
	fn give(&mut self, h: Handle, at: usize, value: Value) -> Result<()> {
		let edges = self
			.replacement_edges(Value::Unit, value)
			.and_then(|edges| {
				let part = self.parts_mut(h)?.get_mut(at).ok_or_else(invalid)?;
				debug_assert_eq!(*part, Value::Unit);
				*part = value;
				Ok(edges)
			});
		match edges {
			Ok(edges) => self.edges = edges,
			Err(error) => {
				let _ = self.release(value);
				return Err(error);
			}
		}
		Ok(())
	}

	/// Moves a value out of a part.
	fn take_part(&mut self, h: Handle, at: usize) -> Result<Value> {
		let part = self.parts_mut(h)?.get_mut(at).ok_or_else(invalid)?;
		let value = core::mem::replace(part, Value::Unit);
		self.edges = self
			.edges
			.checked_sub(Self::heap_edge(value))
			.ok_or_else(invalid)?;
		Ok(value)
	}

	/// The futures of a vector or a tuple, or nothing for any other value.
	pub(crate) fn wait_count(&self, value: Value) -> Result<Option<usize>> {
		let Value::Heap(h) = value else {
			return Ok(None);
		};
		if !matches!(self.tag(value)?, Type::Vec | Type::Tuple) {
			return Ok(None);
		}
		let entry = self.entry(h)?;
		if entry.readers == sorting::EXCLUSIVE {
			return Err(sorting::conflict(sorting::Access::Read, entry));
		}
		self.parts(h).map(|values| Some(values.len()))
	}

	pub(crate) fn wait_element(&self, value: Value, index: usize) -> Result<Value> {
		let Value::Heap(h) = value else {
			return Err(invalid());
		};
		self.parts(h)?.get(index).copied().ok_or_else(invalid)
	}

	/// A list with a place for each future of the vector or tuple `value`, which
	/// cannot change while the list exists.
	pub(crate) fn wait_all(&mut self, value: Value, count: usize, task: Value) -> Result<Value> {
		let gives = Gives::All(self.tag(value)?);
		let Value::Heap(handle) = value else {
			return Err(invalid());
		};
		let guard = self.admit(Payload::VectorIterator(Iter {
			handle,
			index: 0,
			part: Part::Pair,
		}))?;
		self.wait_list(guard, count, gives, [task, Value::Unit])
	}

	/// A list with places for `count` futures. It takes the guard.
	pub(crate) fn wait_list(
		&mut self,
		guard: Value,
		count: usize,
		gives: Gives,
		[task, one]: [Value; 2],
	) -> Result<Value> {
		let made = (|| {
			let len = count
				.checked_mul(2)
				.and_then(|n| n.checked_add(PLACES))
				.ok_or_else(|| err(ErrorKind::Overflow))?;
			let bytes = len
				.checked_mul(size_of::<Value>())
				.ok_or_else(|| err(ErrorKind::Overflow))?;
			self.host_room(bytes, 1)?;
			let mut values = Vec::try_with_capacity(len)?;
			values.try_resize_with(len, || Value::Unit)?;
			values[GUARD] = guard;
			values[LEFT] = Value::U64(count as u64);
			values[HEAD] = Value::U64(END);
			values[TAIL] = Value::U64(END);
			values[TASK] = task;
			values[ONE] = one;
			values[GIVES] = match gives {
				Gives::All(tag) => Value::Type(tag),
				Gives::First => Value::Bool(true),
				Gives::Only => Value::Bool(false),
			};
			for index in 0..count {
				values[place(index) + 1] = Value::U64(IDLE);
			}
			self.admit(Payload::List {
				tag: Type::Tuple,
				values,
			})
		})();
		let released = self.release(guard);
		let list = made?;
		released?;
		Ok(list)
	}

	/// Puts the call of a future, or its stack, at a place, and makes it ready.
	pub(crate) fn wait_start(&mut self, list: Value, index: usize, value: Value) -> Result<()> {
		let Value::Heap(h) = list else {
			return Err(invalid());
		};
		self.give(h, place(index), value)?;
		self.wait_ready(Place {
			list: h,
			index: index as u32,
		})?;
		Ok(())
	}

	/// Adds a future of `select`, which nothing else can use while the list
	/// exists. False if it has ended before.
	pub(crate) fn wait_first(&mut self, list: Value, index: usize, future: Value) -> Result<bool> {
		let (Value::Heap(h), Value::Heap(cell)) = (list, future) else {
			return Err(invalid());
		};
		let parts = match self.mutable(cell)? {
			Payload::OtherRangeIterator { state, .. } => state.source.ok_or_else(invalid)?,
			_ => return Err(invalid()),
		};
		if self.parts(parts)?[CALL] == ENDED {
			let link = place(index) + 1;
			self.write(h, link, Value::U64(SETTLED))?;
			return Ok(false);
		}
		let guard = self.pipeline_admit(future, Kind::Guard { back: false }, 0, false)?;
		self.entry_mut(cell)?.readers = sorting::EXCLUSIVE;
		self.wait_start(list, index, guard)?;
		Ok(true)
	}

	/// Takes what a future is made of out of its value, which moves it.
	pub(crate) fn take_future(&mut self, value: Value) -> Result<Taken> {
		let taken = self.take_capture(value)?;
		let Value::Heap(h) = taken else {
			return Err(invalid());
		};
		let parts = match self.payload(h)? {
			Payload::OtherRangeIterator { state, .. } => state.source.ok_or_else(invalid)?,
			_ => return Err(invalid()),
		};
		let parts = self.parts(parts)?;
		let (call, waits) = (parts[CALL], parts.get(WAITS).copied());
		let state = match call {
			ENDED => Taken::Ended,
			Value::Heap(_) if self.tag(call)? == Type::Tuple => {
				Taken::Stack(call, waits.ok_or_else(invalid)?)
			}
			_ => Taken::Call(call),
		};
		self.retain(call)?;
		self.release(taken)?;
		Ok(state)
	}

	/// A future of a call, which it takes.
	pub(super) fn future_of(&mut self, call: Value) -> Result<Value> {
		let parts = self.list(Type::Tuple, &[call]);
		self.release(call)?;
		let parts = parts?;
		let kind = Kind::Call(super::boxed_iterator::Step::Idle, Held::Future);
		let future = self.pipeline_admit(parts, kind, 0, false);
		self.release(parts)?;
		future
	}

	/// The future of `function`, called with these values.
	pub(super) fn future_with(&mut self, function: Value, values: &[Value]) -> Result<Value> {
		let Value::Function { code, id } = function else {
			return Err(invalid());
		};
		let captures = self.list(Type::Tuple, values)?;
		let call = self.closure(code, id, captures);
		self.release(captures)?;
		self.future_of(call?)
	}

	/// The call that waits for a stack.
	pub(crate) fn wait_call(&mut self, stack: Value, waits: Value) -> Result<Value> {
		let Value::Function { code, id } = waits else {
			return Err(invalid());
		};
		let captures = self.list(Type::Tuple, &[stack]);
		self.release(stack)?;
		let captures = captures?;
		let call = self.closure(code, id, captures);
		self.release(captures)?;
		call
	}

	/// Where the call or the stack at a place is: in the list, or in a future of
	/// `select`, which keeps it when the list ends.
	fn home(&self, at: Place) -> Result<(Handle, usize, bool)> {
		let index = place(at.index as usize);
		let value = *self.parts(at.list)?.get(index).ok_or_else(invalid)?;
		if let Value::Heap(h) = value {
			if let Payload::OtherRangeIterator { state, .. } = self.payload(h)? {
				let cell = match state.kind {
					Kind::Guard { .. } => state.source.ok_or_else(invalid)?,
					_ => return Err(invalid()),
				};
				return match self.entry(cell)?.payload.as_ref() {
					Some(Payload::OtherRangeIterator { state, .. })
						if matches!(state.kind, Kind::Call(_, Held::Future)) =>
					{
						Ok((state.source.ok_or_else(invalid)?, CALL, true))
					}
					_ => Err(invalid()),
				};
			}
		}
		Ok((at.list, index, false))
	}

	/// Marks a place as ready. False if it is already, or no longer waits: the
	/// host function of a future that has ended may still report.
	pub(crate) fn wait_ready(&mut self, at: Place) -> Result<bool> {
		let h = at.list;
		if self.entry(h).is_err() {
			return Ok(false);
		}
		let link = place(at.index as usize) + 1;
		if self.number_at(h, link)? != IDLE {
			return Ok(false);
		}
		let tail = self.number_at(h, TAIL)?;
		let this = Value::U64(u64::from(at.index));
		if tail == END {
			self.write(h, HEAD, this)?;
		} else {
			self.write(h, place(tail as usize) + 1, this)?;
		}
		self.write(h, link, Value::U64(END))?;
		self.write(h, TAIL, this)?;
		Ok(true)
	}

	/// The next place to run.
	pub(crate) fn wait_next(&mut self, h: Handle) -> Result<Option<Place>> {
		let head = self.number_at(h, HEAD)?;
		if head == END {
			return Ok(None);
		}
		let link = place(head as usize) + 1;
		let next = self.number_at(h, link)?;
		self.write(h, HEAD, Value::U64(next))?;
		if next == END {
			self.write(h, TAIL, Value::U64(END))?;
		}
		self.write(h, link, Value::U64(IDLE))?;
		Ok(Some(Place {
			list: h,
			index: head as u32,
		}))
	}

	/// What the future at a place waits for. A call moves out.
	pub(crate) fn wait_state(&mut self, at: Place) -> Result<Waiting> {
		let (h, index, _) = self.home(at)?;
		let value = *self.parts(h)?.get(index).ok_or_else(invalid)?;
		// A call without captures is no entry.
		let stack = match value {
			ENDED => return Ok(Waiting::Ended),
			Value::Heap(h) if self.tag(value)? == Type::Tuple => h,
			_ => return self.take_part(h, index).map(Waiting::Call),
		};
		match self.parts(stack)?.last().copied().ok_or_else(invalid)? {
			Value::Unit => Ok(Waiting::Host),
			list => unpack(list).map(Waiting::List),
		}
	}

	pub(crate) fn wait_task(&self, h: Handle) -> Result<Value> {
		self.parts(h)?.get(TASK).copied().ok_or_else(invalid)
	}

	/// The place of the stack that waits for a list.
	pub(crate) fn wait_owner(&self, h: Handle) -> Result<Option<Place>> {
		match self.parts(h)?.get(OWNER).copied().ok_or_else(invalid)? {
			Value::Unit => Ok(None),
			list => Ok(Some(Place {
				list: unpack(list)?,
				index: self.number_at(h, OWNER_INDEX)? as u32,
			})),
		}
	}

	pub(crate) fn set_wait_owner(&mut self, h: Handle, owner: Option<Place>) -> Result<()> {
		let (list, index) = owner.map_or((Value::Unit, 0), |p| (pack(p.list), p.index));
		self.write(h, OWNER, list)?;
		self.write(h, OWNER_INDEX, Value::U64(u64::from(index)))
	}

	fn gives(&self, h: Handle) -> Result<Gives> {
		Ok(match self.parts(h)?.get(GIVES) {
			Some(&Value::Type(tag)) => Gives::All(tag),
			Some(Value::Bool(true)) => Gives::First,
			Some(Value::Bool(false)) => Gives::Only,
			_ => return Err(invalid()),
		})
	}

	/// Keeps the result of a future. True if the list need not wait any more.
	pub(crate) fn wait_settle(&mut self, at: Place, value: Value) -> Result<bool> {
		let index = place(at.index as usize);
		self.write(at.list, index + 1, Value::U64(SETTLED))?;
		if self.gives(at.list)? != Gives::First {
			self.give(at.list, index, value)?;
			let left = self
				.number_at(at.list, LEFT)?
				.checked_sub(1)
				.ok_or_else(invalid)?;
			self.write(at.list, LEFT, Value::U64(left))?;
			return Ok(left == 0);
		}
		self.give(at.list, RESULT, value)?;
		self.write(at.list, LEFT, Value::U64(u64::from(at.index)))?;
		let (h, index, _) = self.home(at)?;
		self.write(h, index, ENDED)?;
		Ok(true)
	}

	/// What a list gives that need not wait any more.
	pub(crate) fn wait_results(&mut self, h: Handle) -> Result<Value> {
		let gives = self.gives(h)?;
		let parts = self.parts(h)?;
		match gives {
			Gives::All(tag) => {
				let values = &parts[PLACES..];
				let mut results = Vec::try_with_capacity(values.len() / 2)?;
				for value in values.iter().step_by(2) {
					results.try_push(*value)?;
				}
				self.list(tag, &results)
			}
			Gives::First => {
				let result = [Value::I64(number(parts[LEFT])? as i64), parts[RESULT]];
				self.list(Type::Tuple, &result)
			}
			Gives::Only => {
				let value = parts[place(0)];
				self.retain(value)?;
				Ok(value)
			}
		}
	}

	/// Moves the slots of a stack into the store, with the numbers that describe
	/// its frames and the list that it waits for.
	pub(crate) fn set_aside(
		&mut self,
		slots: &mut Vec<Value>,
		frames: &[Value],
		waits: Option<Handle>,
	) -> Result<Value> {
		let len = slots
			.len()
			.checked_add(frames.len())
			.and_then(|n| n.checked_add(2))
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		let heap = slots.iter().filter(|v| !Self::is_slot_scalar(v)).count();
		let mut values = Vec::new();
		// A small stack leaves the room of the executor to the next one.
		let own = slots.capacity() / 2 <= len;
		if own {
			slots.try_reserve(len - slots.len())?;
		} else {
			values.try_reserve_exact(len)?;
		}
		let room = if own {
			slots.capacity()
		} else {
			values.capacity()
		};
		let charge = room
			.checked_mul(size_of::<Value>())
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		self.host_room(charge, 1)?;
		let edges = self
			.edges
			.checked_add(heap)
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		self.reserve_work(heap, 0)?;
		let list = self.admit(Payload::List {
			tag: Type::Tuple,
			values: Vec::new(),
		})?;
		let Value::Heap(h) = list else {
			return Err(invalid());
		};
		let bytes = self.replacement_bytes(h, charge)?;
		if own {
			core::mem::swap(&mut values, slots);
		} else {
			copy(&mut values, slots)?;
			slots.clear();
		}
		copy(&mut values, frames)?;
		values.try_push(Value::U64(frames.len() as u64))?;
		values.try_push(waits.map_or(Value::Unit, pack))?;
		*self.parts_mut(h)? = values;
		self.edges = edges;
		self.bytes = bytes;
		self.entry_mut(h)?.set_charged_bytes(charge);
		Ok(list)
	}

	/// Keeps the stack of a future that waits at its place.
	pub(crate) fn wait_keep(&mut self, at: Place, stack: Value) -> Result<()> {
		match self.wait_room(at) {
			Ok((h, index)) => self.give(h, index, stack),
			Err(error) => {
				self.release(stack)?;
				Err(error)
			}
		}
	}

	/// The part for the stack of the future at a place.
	fn wait_room(&mut self, at: Place) -> Result<(Handle, usize)> {
		let (h, index, selected) = self.home(at)?;
		if selected && self.parts(h)?.len() == 1 {
			let waits = *self.parts(at.list)?.get(ONE).ok_or_else(invalid)?;
			self.locals_room(h, 2)?;
			self.write(h, WAITS, waits)?;
		}
		Ok((h, index))
	}

	/// Moves the stack at a place out of its list.
	pub(crate) fn wait_stack(&mut self, at: Place) -> Result<Value> {
		let (h, index, _) = self.home(at)?;
		self.take_part(h, index)
	}

	/// The stack at `at`, which stays there.
	pub(crate) fn waiting_stack(&self, at: Place) -> Result<Value> {
		let (h, index, _) = self.home(at)?;
		self.parts(h)?.get(index).copied().ok_or_else(invalid)
	}

	/// What describes the frames of a stack.
	pub(crate) fn stack_frames(&self, stack: Value) -> Result<Vec<Value>> {
		let Value::Heap(h) = stack else {
			return Err(invalid());
		};
		let values = self.parts(h)?;
		let count = values.len().checked_sub(2).ok_or_else(invalid)?;
		let start = count
			.checked_sub(number(values[count])? as usize)
			.ok_or_else(invalid)?;
		let mut frames = Vec::try_with_capacity(count - start)?;
		copy(&mut frames, &values[start..count])?;
		Ok(frames)
	}

	/// Moves the slots of a stack back, which ends its entry. It allocates
	/// nothing: a stack that is lost between its owners is never released.
	pub(crate) fn take_back(
		&mut self,
		stack: Value,
		frames: usize,
		slots: &mut Vec<Value>,
	) -> Result<()> {
		let Value::Heap(h) = stack else {
			return Err(invalid());
		};
		let start = self
			.parts(h)?
			.len()
			.checked_sub(frames + 2)
			.ok_or_else(invalid)?;
		let own = slots.capacity() >= start;
		debug_assert!(slots.is_empty());
		let mut values = core::mem::take(self.parts_mut(h)?);
		values.truncate(start);
		if own {
			copy(slots, &values)?;
		} else {
			core::mem::swap(&mut values, slots);
		}
		let heap = slots.iter().filter(|v| !Self::is_slot_scalar(v)).count();
		self.edges = self.edges.checked_sub(heap).ok_or_else(invalid)?;
		self.bytes = self.replacement_bytes(h, 0)?;
		self.entry_mut(h)?.set_charged_bytes(0);
		self.release(stack)
	}
}
