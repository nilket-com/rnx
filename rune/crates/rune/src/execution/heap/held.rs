//! Held iterator adapters: an adapter that is a value. The cell keeps the
//! tuple of its parts. An element needs script code, so the store never makes
//! one: it marks the cell, and the compiled code around the draw runs the step
//! function of the cell and draws again.
use super::super::error::{Detail, MovedAccess, TypeName};
use super::boxed_iterator::{Held, Kind, State, Step, Window};
use super::*;
use crate::function::held::Operation;

/// The parts of a cell, by their place in its tuple.
const SOURCE: usize = 0;
const STEP: usize = 1;
const ELEMENT: usize = 2;
/// The function, the count, the peeked element or the second iterator.
pub(super) const STATE: usize = 3;
/// The function that finishes a comparison which draws from the cell.
const FINISH: usize = 4;
/// `flat_map`: the inner iterators at the front and at the back.
const FRONT: usize = 5;
const BACK: usize = 6;

/// A generator: where its body goes on, the value that the body reads from its
/// `yield`, and the first of its locals. `lower::generators` writes them.
pub(super) const POINT: usize = SOURCE;
pub(super) const FEEDBACK: usize = ELEMENT;
const LOCALS: usize = 5;

/// The deepest nest of adapters that a length walks, as in the legacy VM.
const DEPTH: usize = 64;

/// A part that a step reads, whose place depends on the direction.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
	Source,
	Near,
	Far,
}

impl Side {
	fn new(value: Value) -> Option<Self> {
		let Value::U64(n) = value else {
			return None;
		};
		[Self::Source, Self::Near, Self::Far]
			.get(usize::try_from(n).ok()?)
			.copied()
	}
}

fn invalid() -> Error {
	err(ErrorKind::InvalidCode)
}

fn size(n: usize) -> Value {
	Value::U64(n as u64)
}

impl Store {
	/// The iterator trait's adapter functions can wrap a receiver
	/// without NEXT. Retain the value, even if it is a moved handle.
	fn adapter_source(&mut self, value: Value) -> Result<Value> {
		if matches!(value, Value::Heap(_)) && self.tag(value)? == Type::Iterator {
			self.retain(value)?;
			return Ok(value);
		}
		let name = self.diagnostic_type(value).ok_or_else(invalid)?;
		let tuple = self.list(Type::Tuple, &[value])?;
		let source = self.pipeline_admit(tuple, Kind::Missing(name), 0, false);
		self.release(tuple)?;
		source
	}

	#[cold]
	#[inline(never)]
	pub(crate) fn held_operation(&mut self, op: Operation, values: [Value; 3]) -> Result<Value> {
		let [a, b, c] = values;
		let side = || Side::new(b).ok_or_else(invalid);
		match op {
			Operation::AdapterSource => self.adapter_source(a),
			Operation::ReversePath => {
				let source = self.adapter_source(a)?;
				let view = self.pipeline_admit(source, Kind::Back, 0, false);
				self.release(source)?;
				view
			}
			Operation::DefaultHint => self.hint_pair(0, None),
			Operation::Adapter => self.held_adapter(a, b),
			Operation::Rev => self.held_rev(a),
			Operation::Wanted => Ok(Value::Bool(self.step_wanted(a))),
			Operation::Enter => self.step_enter(a),
			Operation::Begin => self.step_begin(a),
			Operation::Side => self.step_side(a, side()?),
			Operation::Put => self.step_put(a, side()?, c),
			Operation::Function => self.step_function(a),
			Operation::Index => self.step_index(a),
			Operation::Drops => self.step_drops(a),
			Operation::Peeked => self.step_peeked(a),
			Operation::Last => self.step_last(a),
			Operation::Peek => self.step_peek(a),
			Operation::Keep => self.step_keep(a, b),
			Operation::Ready => self.step_done(a, Some(b)),
			Operation::End => self.step_done(a, None),
			Operation::Give => self.step_give(a, b),
			Operation::SizeHint => self.size_hint(a),
			Operation::Compared => self.compared(a),
			Operation::Compare => self.compare_on(a),
			Operation::OptionTake => self.option_take(a),
			Operation::Stays => self.stays(a, b),
			Operation::Packet => self.packet(a, b),
			Operation::Stepped => {
				let element = self.generator_goes_on(a)?.then_some(b);
				self.step_done(a, element)
			}
			Operation::State => {
				let yielded = self.generator_goes_on(a)?;
				self.variant(Type::GeneratorState, yielded, Some(b))
			}
			Operation::Yielded | Operation::Complete | Operation::Continue | Operation::Break => {
				let (tag, success) = op.case().ok_or_else(invalid)?;
				self.variant(tag, success, Some(a))
			}
			Operation::Once => {
				let element = self.variant(Type::Option, true, Some(a))?;
				let once = self.pipeline_admit(element, Kind::Once, 0, false);
				self.release(element)?;
				once
			}
			Operation::Empty => {
				let state = crate::alloc::Box::try_new(State {
					source: None,
					kind: Kind::Empty,
				})
				.map_err(crate::alloc::Error::from)?;
				self.admit(Payload::boxed(state))
			}
			Operation::Resumed => self.stream_future(a, Some(b)),
			Operation::StreamStep => self.stream_step(a, b),
			Operation::StreamDone => self.stream_done(a, b, c),
			Operation::Splitter => self.splitter(a),
			Operation::Splits => {
				self.argument(a, 1, MovedAccess::Read)?;
				self.clone_value(a)
			}
			Operation::SplitChar => self.split_char(a),
			Operation::SplitPass => self.split_pass(a),
			Operation::SplitPiece => self.split_piece(a),
			Operation::Suspend
			| Operation::Restore
			| Operation::Awaited
			| Operation::Waited
			| Operation::Select
			| Operation::Only
			| Operation::Join
			| Operation::Ended => Err(invalid()),
		}
	}

	/// An adapter of the parts that the compiler gathered, or the view of an
	/// iterator from its back.
	fn held_adapter(&mut self, parts: Value, kind: Value) -> Result<Value> {
		let Value::U64(kind) = kind else {
			return Err(invalid());
		};
		let kind = Held::new(kind).ok_or_else(invalid)?;
		self.pipeline_admit(parts, Kind::Call(Step::Idle, kind), 0, false)
	}

	/// `iter` of a generator, which moves it.
	#[cold]
	#[inline(never)]
	pub(crate) fn generator_iterator(&mut self, value: Value) -> Result<Value> {
		let iterator = self
			.take_capture(value)
			.map_err(|error| match error.detail {
				Detail::TakeExclusive => error.with_detail(Detail::ExclusiveArgument {
					access: MovedAccess::Take,
					arg: 0,
				}),
				_ => error,
			})?;
		let Value::Heap(h) = iterator else {
			return Err(invalid());
		};
		let Some(Payload::OtherRangeIterator { tag, state }) = self.entry_mut(h)?.payload.as_mut()
		else {
			return Err(invalid());
		};
		state.kind = Kind::Call(Step::Idle, Held::GeneratorIter);
		*tag = state.tag();
		Ok(iterator)
	}

	/// The parts of the generator below `guard`, with the value that the body
	/// reads from its `yield`. Unit is a generator that has ended.
	fn packet(&mut self, guard: Value, feedback: Value) -> Result<Value> {
		let (parts, ..) = self.guarded(guard)?;
		if self.part(Some(parts), POINT)? == Value::I64(-1) {
			return Ok(Value::Unit);
		}
		self.tuple_set(parts, FEEDBACK, feedback)?;
		self.retain(parts)?;
		Ok(parts)
	}

	/// Moves the locals of a body into its generator, which goes on at `point`.
	#[cold]
	#[inline(never)]
	pub(crate) fn save_locals(
		&mut self,
		parts: Value,
		point: Value,
		locals: &mut [Value],
	) -> Result<()> {
		let Value::Heap(h) = parts else {
			return Err(invalid());
		};
		let heap = locals.iter().filter(|v| !Self::is_slot_scalar(v)).count();
		self.reserve_work(heap, 0)?;
		let edges = self
			.edges
			.checked_add(heap)
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		let len = LOCALS + locals.len();
		let Payload::List { values, .. } = self.mutable(h)? else {
			return Err(invalid());
		};
		if values.len() < len {
			self.locals_room(h, len)?;
		}
		let Payload::List { values, .. } = self.mutable(h)? else {
			return Err(invalid());
		};
		values[POINT] = point;
		for (place, local) in values[LOCALS..].iter_mut().zip(locals) {
			debug_assert_eq!(*place, Value::Unit);
			*place = core::mem::replace(local, Value::Unit);
		}
		self.edges = edges;
		Ok(())
	}

	/// Makes room for the locals of a body that keeps more than it did before.
	#[cold]
	#[inline(never)]
	pub(super) fn locals_room(&mut self, h: Handle, len: usize) -> Result<()> {
		let charge = |n: usize| {
			n.checked_mul(size_of::<Value>())
				.ok_or_else(|| err(ErrorKind::Overflow))
		};
		self.replacement_bytes(h, charge(len)?)?;
		let Payload::List { values, .. } = self.mutable(h)? else {
			return Err(invalid());
		};
		values.try_reserve_exact(len - values.len())?;
		values.try_resize_with(len, || Value::Unit)?;
		let charge = charge(values.capacity())?;
		self.bytes = self.replacement_bytes(h, charge)?;
		self.entry_mut(h)?.set_charged_bytes(charge);
		Ok(())
	}

	/// Moves the locals of a body back, which marks its generator as ended until
	/// the body stops again. Gives the value that the body reads from its `yield`.
	#[cold]
	#[inline(never)]
	pub(crate) fn restore_locals(&mut self, parts: Value, locals: &mut [Value]) -> Result<Value> {
		let Value::Heap(h) = parts else {
			return Err(invalid());
		};
		let Payload::List { values, .. } = self.mutable(h)? else {
			return Err(invalid());
		};
		if values.len() < LOCALS + locals.len() {
			return Err(invalid());
		}
		values[POINT] = Value::I64(-1);
		let feedback = core::mem::replace(&mut values[FEEDBACK], Value::Unit);
		let mut heap = Self::heap_edge(feedback);
		for (place, local) in values[LOCALS..].iter_mut().zip(locals) {
			// The dispatch to a resume point leaves its scalars here.
			debug_assert!(Self::is_slot_scalar(local));
			*local = core::mem::replace(place, Value::Unit);
			heap += Self::heap_edge(*local);
		}
		self.edges = self.edges.checked_sub(heap).ok_or_else(invalid)?;
		Ok(feedback)
	}

	/// Whether the body of the generator below `guard` stopped at a `yield`.
	fn generator_goes_on(&self, guard: Value) -> Result<bool> {
		let (parts, ..) = self.guarded(guard)?;
		Ok(self.part(Some(parts), POINT)? != Value::I64(-1))
	}

	/// Whether a generator has ended, which is all that it prints.
	pub(super) fn generator_ended(&self, value: Value) -> Result<bool> {
		let Value::Heap(h) = value else {
			return Err(invalid());
		};
		self.unlocked(h)?;
		let Payload::OtherRangeIterator { state, .. } = self.payload(h)? else {
			return Err(invalid());
		};
		let parts = state.source.map(Value::Heap);
		if matches!(state.kind, Kind::Call(_, Held::Stream)) {
			return self.stream_ended(parts);
		}
		Ok(self.part(parts, POINT)? == Value::I64(-1))
	}

	/// A copy of a generator: its own place in the body and its own locals, with
	/// the same values.
	pub(super) fn clone_generator(&mut self, h: Handle) -> Result<Value> {
		self.unlocked(h)?;
		let Payload::OtherRangeIterator { state, .. } = self.payload(h)? else {
			return Err(invalid());
		};
		let (Kind::Call(_, held @ (Held::Generator | Held::Stream)), Some(parts)) =
			(&state.kind, state.source)
		else {
			return Err(invalid());
		};
		let held = *held;
		let parts = match held {
			Held::Stream => self.clone_stream(parts)?,
			_ => self.copy_parts(parts)?,
		};
		let cell = self.pipeline_admit(parts, Kind::Call(Step::Idle, held), 0, false);
		self.release(parts)?;
		cell
	}

	/// The parts of a generator, in a tuple of their own.
	pub(super) fn copy_parts(&mut self, parts: Handle) -> Result<Value> {
		let Payload::List { values, .. } = self.payload(parts)? else {
			return Err(invalid());
		};
		let mut copy = Vec::new();
		copy.try_resize_with(values.len(), || Value::Unit)?;
		copy.copy_from_slice(values);
		self.list(Type::Tuple, &copy)
	}

	/// The iterator of a vector moves only if it has an element at the count. One
	/// that was moved away fails at the draw.
	fn stays(&self, iterator: Value, count: Value) -> Result<Value> {
		let vector = self.diagnostic_type(iterator) == Some(TypeName::VecIter)
			&& self.is_readable(iterator)?;
		let (true, Value::U64(count)) = (vector, count) else {
			return Ok(Value::Bool(false));
		};
		Ok(Value::Bool(self.length(iterator, 0)? as u64 <= count))
	}

	/// `Option.take`: the option as it was, and `None` in its place.
	fn option_take(&mut self, option: Value) -> Result<Value> {
		self.argument(option, 0, MovedAccess::Write)?;
		let (Value::Heap(h), true) = (option, self.option_some(option)?) else {
			return self.variant(Type::Option, false, None);
		};
		let element = self.tuple_get(option, 0)?;
		let taken = self.variant(Type::Option, true, Some(element));
		self.release(element)?;
		let taken = taken?;
		let edges = self.replacement_edges(element, Value::Unit)?;
		let Payload::Variant {
			success, payload, ..
		} = self.mutable(h)?
		else {
			return Err(invalid());
		};
		(*success, *payload) = (false, None);
		self.edges = edges;
		self.release(element)?;
		Ok(taken)
	}

	/// `rev`: a view of `source` from its back.
	/// The first draw finds out that the iterator has moved.
	fn held_rev(&mut self, source: Value) -> Result<Value> {
		if !self.moved_reversible(source) && !self.double_ended(source)? {
			return Err(self.text_missing(source, crate::Hash::ident("rev"))?);
		}
		self.pipeline_admit(source, Kind::Back, 0, false)
	}

	/// Whether `value` has moved and was an iterator that can be read from its
	/// back.
	fn moved_reversible(&self, value: Value) -> bool {
		use super::super::error::TypeName as Name;
		let Value::Heap(h) = value else {
			return false;
		};
		let moved = self
			.entry(h)
			.is_ok_and(|e| matches!(e.payload, Some(Payload::Moved(Type::Iterator))));
		moved
			&& !matches!(
				self.diagnostic_type(value),
				None | Some(
					Name::HashMapIter
						| Name::HashMapKeys
						| Name::HashMapValues
						| Name::HashSetIter
						| Name::Difference
						| Name::Intersection
						| Name::Union
						| Name::ObjectIter
						| Name::ObjectKeys
						| Name::ObjectValues
						| Name::RangeFromIter
						| Name::UnsignedRangeFromIter
						| Name::CharRangeFromIter
						| Name::StringSplit
						| Name::CharSplit
						| Name::FunctionSplit
						| Name::GeneratorIter
				)
			)
	}

	/// A draw from the back of a source that has only a front.
	#[cold]
	#[inline(never)]
	fn no_back(&self, source: Handle) -> Error {
		self.diagnostic_type(Value::Heap(source))
			.map_or_else(invalid, |found| {
				err(ErrorKind::Type).with_detail(Detail::MissingNextBack { found, nth: false })
			})
	}

	/// The iterator that a draw from `value` reaches, and whether from its back.
	fn drawn(&self, value: Value) -> Result<(Handle, bool)> {
		let Value::Heap(mut h) = value else {
			return Err(err(ErrorKind::Type));
		};
		let mut back = false;
		let mut payload = self.payload(h)?;
		while let Payload::OtherRangeIterator { state, .. } = payload {
			if !matches!(state.kind, Kind::Back) {
				break;
			}
			h = state.source.ok_or_else(invalid)?;
			back = !back;
			payload = self.payload(h).map_err(|error| match error.detail {
				Detail::Moved { .. } if back && !self.moved_reversible(Value::Heap(h)) => {
					self.no_back(h)
				}
				// A draw writes to what the view shows.
				Detail::Moved { .. } => error.with_detail(Detail::Moved {
					access: MovedAccess::Write,
				}),
				_ => error,
			})?;
		}
		Ok((h, back))
	}

	/// The cell that a draw from `value` reaches. Its lock is not looked at.
	fn stepped(&mut self, value: Value) -> Result<(Value, &mut Step, Held, bool)> {
		let Value::Heap(mut h) = value else {
			return Err(invalid());
		};
		let mut back = false;
		loop {
			match self.entry(h)?.payload.as_ref() {
				Some(Payload::OtherRangeIterator { state, .. })
					if matches!(state.kind, Kind::Back) =>
				{
					h = state.source.ok_or_else(invalid)?;
					back = !back;
				}
				_ => break,
			}
		}
		let Some(Payload::OtherRangeIterator { state, .. }) = self.entry_mut(h)?.payload.as_mut()
		else {
			return Err(invalid());
		};
		let parts = Value::Heap(state.source.ok_or_else(invalid)?);
		match &mut state.kind {
			Kind::Call(step, held) => Ok((parts, step, *held, back)),
			_ => Err(invalid()),
		}
	}

	/// Whether a draw from `value` waits for a step function.
	#[cold]
	#[inline(never)]
	pub(crate) fn step_wanted(&mut self, value: Value) -> bool {
		matches!(self.stepped(value), Ok((_, Step::Wanted { .. }, ..)))
	}

	/// The function that finishes a comparison which waits for `value`.
	pub(super) fn step_finish(&mut self, value: Value) -> Result<Value> {
		let (parts, ..) = self.stepped(value)?;
		self.tuple_get(parts, FINISH)
	}

	fn step_enter(&mut self, value: Value) -> Result<Value> {
		let (parts, ..) = self.stepped(value)?;
		self.tuple_get(parts, STEP)
	}

	/// Locks the cell for its step function, which holds the guard. `peek` is a
	/// step that nothing asked for.
	fn step_begin(&mut self, value: Value) -> Result<Value> {
		// A value that has moved is no adapter any more.
		if let Value::Heap(h) = value {
			self.mutable(h)?;
		}
		let (_, step, ..) = self.stepped(value)?;
		let back = matches!(step, Step::Wanted { back: true });
		let (h, _) = self.drawn(value)?;
		self.mutable(h)?;
		let guard = self.pipeline_admit(value, Kind::Guard { back }, 0, false)?;
		*self.stepped(value)?.1 = Step::Idle;
		if let Value::Heap(h) = value {
			self.lock(h, sorting::EXCLUSIVE)?;
		}
		Ok(guard)
	}

	/// Locks or frees an adapter and the views through which it was drawn from.
	fn lock(&mut self, mut h: Handle, readers: u32) -> Result<()> {
		loop {
			let entry = self.entry_mut(h)?;
			entry.readers = readers;
			match entry.payload.as_ref() {
				Some(Payload::OtherRangeIterator { state, .. })
					if matches!(state.kind, Kind::Back) =>
				{
					h = state.source.ok_or_else(invalid)?;
				}
				_ => return Ok(()),
			}
		}
	}

	/// The end of the guard frees the cell, also where a step ends in an error.
	pub(super) fn step_unlock(&mut self, cell: Handle) -> Result<()> {
		self.lock(cell, 0)
	}

	pub(super) fn guarded(&self, guard: Value) -> Result<(Value, Handle, Held, bool)> {
		let Value::Heap(h) = guard else {
			return Err(invalid());
		};
		let Payload::OtherRangeIterator { state, .. } = self.payload(h)? else {
			return Err(invalid());
		};
		let (Kind::Guard { back }, Some(mut cell)) = (&state.kind, state.source) else {
			return Err(invalid());
		};
		let (state, held) = loop {
			let Some(Payload::OtherRangeIterator { state, .. }) =
				self.entry(cell)?.payload.as_ref()
			else {
				return Err(invalid());
			};
			match state.kind {
				Kind::Back => cell = state.source.ok_or_else(invalid)?,
				Kind::Call(_, held) => break (state, held),
				_ => return Err(invalid()),
			}
		};
		let parts = Value::Heap(state.source.ok_or_else(invalid)?);
		Ok((parts, cell, held, *back))
	}

	fn place(held: Held, back: bool, side: Side) -> usize {
		match (side, held, back) {
			(Side::Source, ..) => SOURCE,
			(Side::Near, Held::FlatMap, false) | (Side::Far, Held::FlatMap, true) => FRONT,
			(Side::Near | Side::Far, Held::FlatMap, _) => BACK,
			(Side::Near, _, false) | (Side::Far, _, true) => SOURCE,
			(Side::Near | Side::Far, ..) => STATE,
		}
	}

	/// The iterator on `side`, seen in the direction of the step. Unit is one
	/// that has ended.
	fn step_side(&mut self, guard: Value, side: Side) -> Result<Value> {
		let (parts, _, held, back) = self.guarded(guard)?;
		let part = self.tuple_get(parts, Self::place(held, back, side))?;
		if !back || part == Value::Unit {
			return Ok(part);
		}
		let view = self.pipeline_admit(part, Kind::Back, 0, false);
		self.release(part)?;
		view
	}

	/// Puts an iterator on `side`, or Unit when the one there has ended.
	fn step_put(&mut self, guard: Value, side: Side, part: Value) -> Result<Value> {
		let (parts, _, held, back) = self.guarded(guard)?;
		self.tuple_set(parts, Self::place(held, back, side), part)?;
		Ok(Value::Unit)
	}

	/// The function of the adapter.
	fn step_function(&mut self, guard: Value) -> Result<Value> {
		let (parts, ..) = self.guarded(guard)?;
		self.tuple_get(parts, STATE)
	}

	/// The index of the element that `enumerate` just drew.
	fn step_index(&mut self, guard: Value) -> Result<Value> {
		let (parts, _, _, back) = self.guarded(guard)?;
		let Value::U64(count) = self.tuple_get(parts, STATE)? else {
			return Err(invalid());
		};
		if back {
			let source = self.tuple_get(parts, SOURCE)?;
			let len = self.held_len(source);
			self.release(source)?;
			let index = count.checked_add(len? as u64);
			return Ok(Value::U64(index.ok_or_else(|| err(ErrorKind::Overflow))?));
		}
		let next = count
			.checked_add(1)
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		self.tuple_set(parts, STATE, Value::U64(next))?;
		Ok(Value::U64(count))
	}

	/// How many elements `skip` or `take` draws and drops before the next one.
	/// Unit is the end.
	fn step_drops(&mut self, guard: Value) -> Result<Value> {
		let (parts, _, held, back) = self.guarded(guard)?;
		let Value::U64(n) = self.tuple_get(parts, STATE)? else {
			return Err(invalid());
		};
		let len = |store: &mut Self| {
			let source = store.tuple_get(parts, SOURCE)?;
			let len = store.held_len(source);
			store.release(source)?;
			Ok::<_, Error>(len? as u64)
		};
		match (held, back) {
			(Held::Skip, false) => {
				self.tuple_set(parts, STATE, Value::U64(0))?;
				Ok(Value::U64(n))
			}
			(Held::Skip, true) => Ok(if len(self)? > n {
				Value::U64(0)
			} else {
				Value::Unit
			}),
			(Held::Take, _) if n == 0 => Ok(Value::Unit),
			(Held::Take, false) => {
				self.tuple_set(parts, STATE, Value::U64(n - 1))?;
				Ok(Value::U64(0))
			}
			(Held::Take, true) => {
				self.tuple_set(parts, STATE, Value::U64(n - 1))?;
				let len = len(self)?;
				let source = self.part(Some(parts), SOURCE)?;
				if !self.double_ended(source)? {
					return Err(err(ErrorKind::Type).with_detail(Detail::MissingNextBack {
						found: self.diagnostic_type(source).ok_or_else(invalid)?,
						nth: true,
					}));
				}
				Ok(Value::U64(len.saturating_sub(n)))
			}
			_ => Err(invalid()),
		}
	}

	/// What `peekable` gives without a draw, as an option. Unit asks for a draw.
	fn step_peeked(&mut self, guard: Value) -> Result<Value> {
		let (parts, _, _, back) = self.guarded(guard)?;
		let peeked = self.tuple_get(parts, STATE)?;
		if peeked == Value::Unit {
			return Ok(peeked);
		}
		if !back {
			self.tuple_set(parts, STATE, Value::Unit)?;
			return Ok(peeked);
		}
		if self.option_some(peeked)? {
			self.release(peeked)?;
			return Ok(Value::Unit);
		}
		Ok(peeked)
	}

	/// What `peekable` gives after a draw that found nothing, as an option.
	fn step_last(&mut self, guard: Value) -> Result<Value> {
		let (parts, ..) = self.guarded(guard)?;
		let none = self.variant(Type::Option, false, None)?;
		let peeked = self.tuple_get(parts, STATE)?;
		if peeked == Value::Unit {
			return Ok(none);
		}
		self.tuple_set(parts, STATE, none)?;
		self.release(none)?;
		Ok(peeked)
	}

	/// The peeked element of `peek`, as an option, or Unit.
	fn step_peek(&mut self, guard: Value) -> Result<Value> {
		let (parts, _, held, _) = self.guarded(guard)?;
		if held != Held::Peekable {
			return Err(invalid());
		}
		let kept = self.part(Some(parts), STATE)?;
		if kept == Value::Unit {
			return Ok(kept);
		}
		let (tag, some, element) = self.variant_parts(kept)?;
		self.variant(tag, some, element)
	}

	fn step_keep(&mut self, guard: Value, peeked: Value) -> Result<Value> {
		let (parts, ..) = self.guarded(guard)?;
		self.tuple_set(parts, STATE, peeked)?;
		Ok(Value::Unit)
	}

	/// The step has made an element, or has found the end.
	fn step_done(&mut self, guard: Value, element: Option<Value>) -> Result<Value> {
		let (parts, cell, ..) = self.guarded(guard)?;
		if let Some(element) = element {
			self.tuple_set(parts, ELEMENT, element)?;
		}
		*self.stepped(Value::Heap(cell))?.1 = if element.is_some() {
			Step::Ready
		} else {
			Step::End
		};
		Ok(Value::Unit)
	}

	/// The step has made an option: the element or the end.
	fn step_give(&mut self, guard: Value, option: Value) -> Result<Value> {
		if !self.option_some(option)? {
			return self.step_done(guard, None);
		}
		let element = self.tuple_get(option, 0)?;
		let done = self.step_done(guard, Some(element));
		self.release(element)?;
		done
	}

	/// A draw from an adapter or from a view: what the step has made, or
	/// nothing with the wish for a step.
	#[cold]
	#[inline(never)]
	pub(super) fn held_next(&mut self, h: Handle) -> Result<Option<Value>> {
		let (h, back) = self.drawn(Value::Heap(h))?;
		self.draw(h, back)
	}

	fn draw(&mut self, h: Handle, back: bool) -> Result<Option<Value>> {
		let state = match self.mutable(h)? {
			Payload::OtherRangeIterator { state, .. } => state,
			_ if back => return self.plain_back(h),
			_ => return self.iterator_next(Value::Heap(h)),
		};
		let source = state.source;
		let Kind::Call(step, held) = &mut state.kind else {
			return if back {
				self.plain_back(h)
			} else {
				self.iterator_next(Value::Heap(h))
			};
		};
		let held = *held;
		let parts = Value::Heap(source.ok_or_else(invalid)?);
		match core::mem::replace(step, Step::Idle) {
			Step::Ready => {
				let element = self.tuple_get(parts, ELEMENT)?;
				self.tuple_set(parts, ELEMENT, Value::Unit)?;
				Ok(Some(element))
			}
			Step::End => Ok(None),
			Step::Idle | Step::Wanted { .. } => {
				if back && held.forward_only() {
					return Err(self.no_back(h));
				}
				// The source of a fused adapter ends once.
				if matches!(held, Held::Map | Held::FilterMap) {
					let source = self.tuple_get(parts, SOURCE)?;
					self.release(source)?;
					if source == Value::Unit {
						return Ok(None);
					}
				}
				*self.stepped(Value::Heap(h))?.1 = Step::Wanted { back };
				Ok(None)
			}
		}
	}

	/// Whether the iterator's type can be read from its back. Any other value
	/// gives false as well.
	fn double_ended(&self, value: Value) -> Result<bool> {
		let Value::Heap(h) = value else {
			return Ok(false);
		};
		if self.moved_iterator_name(h) == Some(TypeName::VecDequeIter) {
			return Ok(true);
		}
		Ok(match self.payload(h)? {
			Payload::VectorIterator(iter) => {
				matches!(self.payload(iter.handle)?, Payload::List { .. })
			}
			Payload::OptionIterator { .. }
			| Payload::RangeIterator { .. }
			| Payload::ValueRangeIterator { .. } => true,
			Payload::OtherRangeIterator { state, .. } => match &state.kind {
				Kind::Collection(c) => c.name == TypeName::VecDequeIter,
				Kind::Missing(_) | Kind::Appending => false,
				Kind::Range(cursor) => cursor.end.is_some(),
				Kind::Call(_, held) => !held.forward_only(),
				Kind::Chars(_)
				| Kind::Once
				| Kind::Empty
				| Kind::Window(_)
				| Kind::Back
				| Kind::Skip(_)
				| Kind::Take(_) => true,
				Kind::Split(_) | Kind::Hold | Kind::Guard { .. } | Kind::Comparison(_) => false,
			},
			_ => false,
		})
	}

	/// The element of `once`, or nothing.
	pub(super) fn once_next(&mut self, h: Handle) -> Result<Option<Value>> {
		let Payload::OtherRangeIterator { state, .. } = self.mutable(h)? else {
			return Err(invalid());
		};
		let Some(source) = state.source.take().map(Value::Heap) else {
			return Ok(None);
		};
		self.edges = self.edges.checked_sub(1).ok_or_else(invalid)?;
		let element = self.tuple_get(source, 0);
		self.release(source)?;
		element.map(Some)
	}

	/// The last element of an iterator that is no adapter.
	fn plain_back(&mut self, h: Handle) -> Result<Option<Value>> {
		let value = Value::Heap(h);
		if !self.double_ended(value)? {
			return Err(err(ErrorKind::Type).with_detail(Detail::MissingNextBack {
				found: self.diagnostic_type(value).ok_or_else(invalid)?,
				nth: false,
			}));
		}
		match self.mutable(h)? {
			Payload::OptionIterator { .. } => return self.iterator_next(value),
			Payload::VectorIterator(iter) => {
				let (list, index) = (iter.handle, iter.index);
				let end = self.len(Value::Heap(list))?;
				self.window(h, list, Window { index, end })?;
				return self.plain_back(h);
			}
			Payload::OtherRangeIterator { state, .. } => match &mut state.kind {
				Kind::Collection(_) => return self.collection_next(h, true),
				Kind::Window(window) => {
					if window.index >= window.end {
						return Ok(None);
					}
					window.end -= 1;
					let (index, list) = (window.end, state.source.ok_or_else(invalid)?);
					return self.get(Value::Heap(list), index).map(Some);
				}
				Kind::Chars(_) => return self.chars_back(h),
				Kind::Once | Kind::Empty => return self.once_next(h),
				// Both need the length of their source first. No text has one,
				// but for a `take` that has ended.
				Kind::Take(adapter) if adapter.remaining == 0 => return Ok(None),
				Kind::Skip(_) | Kind::Take(_) => {
					let source = state.source.map(Value::Heap).ok_or_else(invalid)?;
					if let Kind::Take(adapter) = &mut state.kind {
						adapter.remaining -= 1;
					}
					return match self.held_len(source)? {
						0 => Ok(None),
						_ => Err(invalid()),
					};
				}
				_ => (),
			},
			_ => (),
		}
		// A range: the element at its end, then the range without it.
		if self.rev_empty(value)? {
			return Ok(None);
		}
		let last = Value::U64(self.rev_last(value)?);
		let element = self.rev_at(value, last)?;
		match self.mutable(h)? {
			Payload::RangeIterator { end, .. } => {
				if let Value::I64(n) = element {
					*end = n;
				}
			}
			Payload::ValueRangeIterator { end, .. } => *end = element,
			Payload::OtherRangeIterator { state, .. } => {
				let Kind::Range(cursor) = &mut state.kind else {
					return Err(invalid());
				};
				cursor.done = last == Value::U64(0);
				let end = match element {
					Value::I64(n) => n.checked_sub(1).map(Value::I64),
					Value::U64(n) => n.checked_sub(1).map(Value::U64),
					Value::Char('\u{e000}') => Some(Value::Char('\u{d7ff}')),
					Value::Char(c) => (c as u32)
						.checked_sub(1)
						.and_then(char::from_u32)
						.map(Value::Char),
					_ => return Err(invalid()),
				};
				// The first element of the type has none before it.
				if end.is_some() {
					cursor.end = end;
				}
			}
			_ => return Err(invalid()),
		}
		Ok(Some(element))
	}

	/// A draw from `skip` or `take` over text, which needs no script code.
	pub(super) fn text_adapter_next(&mut self, h: Handle) -> Result<Option<Value>> {
		let Payload::OtherRangeIterator { state, .. } = self.mutable(h)? else {
			return Err(invalid());
		};
		let source = Value::Heap(state.source.ok_or_else(invalid)?);
		let drops = match &mut state.kind {
			Kind::Skip(adapter) => core::mem::take(&mut adapter.remaining),
			Kind::Take(adapter) if adapter.remaining == 0 => return Ok(None),
			Kind::Take(adapter) => {
				adapter.remaining -= 1;
				0
			}
			_ => return Err(invalid()),
		};
		for _ in 0..drops {
			match self.iterator_next(source)? {
				Some(element) => self.release(element)?,
				None => return Ok(None),
			}
		}
		self.iterator_next(source)
	}

	pub(super) fn window_next(&mut self, h: Handle) -> Result<Option<Value>> {
		let Payload::OtherRangeIterator { state, .. } = self.mutable(h)? else {
			return Err(invalid());
		};
		let source = state.source;
		let (Kind::Window(window), Some(list)) = (&mut state.kind, source) else {
			return Err(invalid());
		};
		if window.index >= window.end {
			return Ok(None);
		}
		let index = window.index;
		window.index += 1;
		self.get(Value::Heap(list), index).map(Some)
	}

	/// The last character of `chars`.
	fn chars_back(&mut self, h: Handle) -> Result<Option<Value>> {
		let Payload::OtherRangeIterator { state, .. } = self.payload(h)? else {
			return Err(invalid());
		};
		let (Kind::Chars(chars), Some(source)) = (&state.kind, state.source) else {
			return Err(invalid());
		};
		let c = self
			.text(Value::Heap(source))?
			.get(chars.offset..chars.end)
			.ok_or_else(invalid)?
			.chars()
			.next_back();
		if let Some(c) = c {
			if let Payload::OtherRangeIterator { state, .. } = self.mutable(h)? {
				if let Kind::Chars(chars) = &mut state.kind {
					chars.end -= c.len_utf8();
				}
			}
		}
		Ok(c.map(Value::Char))
	}

	/// Turns the iterator of a list into one with an end. Its lease and its edge
	/// to the list stay as they are.
	fn window(&mut self, h: Handle, list: Handle, window: Window) -> Result<()> {
		let charge = size_of::<State>();
		let bytes = self.replacement_bytes(h, charge)?;
		let node = Box::try_new(State {
			source: Some(list),
			kind: Kind::Window(window),
		})
		.map_err(crate::alloc::Error::from)?;
		*self.mutable(h)? = Payload::boxed(node);
		self.entry_mut(h)?.set_charged_bytes(charge);
		self.bytes = bytes;
		Ok(())
	}

	/// `len` of an iterator by its protocol, with the errors of the protocol.
	pub(crate) fn held_len(&self, value: Value) -> Result<usize> {
		self.length(value, 0)
	}

	fn length(&self, value: Value, depth: usize) -> Result<usize> {
		let Value::Heap(h) = value else {
			return Err(invalid());
		};
		let missing = || -> Result<Error> {
			Ok(err(ErrorKind::Type).with_detail(Detail::NoLenProtocol {
				found: self.diagnostic_type(value).ok_or_else(invalid)?,
			}))
		};
		if matches!(self.entry(h)?.payload, Some(Payload::Moved(_))) && self.lacks_len(value) {
			return Err(missing()?);
		}
		if let Payload::VectorIterator(iterator) = self.payload(h)? {
			let len = self.len(Value::Heap(iterator.handle))?;
			return Ok(len.saturating_sub(iterator.index));
		}
		self.unlocked(h)?;
		let Payload::OtherRangeIterator { state, .. } = self.payload(h)? else {
			return self
				.iterator_method_len(value)
				.or_else(|error| match error.detail {
					Detail::None => Err(missing()?),
					_ => Err(error),
				});
		};
		Self::walk(&state.kind, depth)?;
		let source = state.source.map(Value::Heap);
		match &state.kind {
			Kind::Collection(c) if c.exact() => Ok(c.left),
			Kind::Collection(_) | Kind::Missing(_) => Err(missing()?),
			Kind::Appending => Err(invalid()),
			Kind::Window(window) => Ok(window.end.saturating_sub(window.index)),
			Kind::Back => self.length(source.ok_or_else(invalid)?, depth + 1),
			Kind::Call(_, held) => {
				let part = |n| self.part(source, n);
				let of = |part: Value| match part {
					Value::Unit => Ok(0),
					part => self.length(part, depth + 1),
				};
				let count = || match part(STATE)? {
					Value::U64(n) => Ok(usize::try_from(n).unwrap_or(usize::MAX)),
					_ => Err(invalid()),
				};
				match held {
					Held::Filter
					| Held::FilterMap
					| Held::FlatMap
					| Held::GeneratorIter
					| Held::Generator
					| Held::Future
					| Held::Stream
					| Held::Split => Err(missing()?),
					Held::Map | Held::Enumerate => of(part(SOURCE)?),
					Held::Chain => Ok(of(part(SOURCE)?)?.saturating_add(of(part(STATE)?)?)),
					Held::Skip => Ok(of(part(SOURCE)?)?.saturating_sub(count()?)),
					Held::Take => match count()? {
						0 => Ok(0),
						n => Ok(of(part(SOURCE)?)?.min(n)),
					},
					Held::Peekable => {
						let peeked = match part(STATE)? {
							Value::Unit => 0,
							option if self.option_some(option)? => 1,
							_ => return Ok(0),
						};
						Ok(of(part(SOURCE)?)?.saturating_add(peeked))
					}
				}
			}
			Kind::Range(cursor) if cursor.end.is_none() => Err(missing()?),
			Kind::Range(_) | Kind::Skip(_) | Kind::Take(_) => self
				.iterator_method_len(value)
				.or_else(|error| match error.detail {
					Detail::None => Err(missing()?),
					_ => Err(error),
				}),
			Kind::Chars(_) | Kind::Split(_) | Kind::Once | Kind::Empty => Err(missing()?),
			Kind::Hold | Kind::Guard { .. } | Kind::Comparison(_) => Err(invalid()),
		}
	}

	/// A part of a cell, not retained.
	pub(super) fn part(&self, parts: Option<Value>, n: usize) -> Result<Value> {
		let Some(Value::Heap(h)) = parts else {
			return Err(invalid());
		};
		let Payload::List { values, .. } = self.payload(h)? else {
			return Err(invalid());
		};
		values.get(n).copied().ok_or_else(invalid)
	}

	/// `size_hint`: the least and, if known, the most elements left.
	fn hint(&self, value: Value, depth: usize) -> Result<(usize, Option<usize>)> {
		let Value::Heap(h) = value else {
			return Err(invalid());
		};
		let exact = |n: u64| {
			let n = usize::try_from(n).unwrap_or(usize::MAX);
			(n, Some(n))
		};
		let payload = match self.entry(h)?.payload.as_ref() {
			// It says so without a look at its parts, also while its step runs.
			Some(Payload::OtherRangeIterator { state, .. })
				if matches!(
					state.kind,
					Kind::Call(_, Held::FilterMap | Held::GeneratorIter | Held::Split)
				) =>
			{
				Self::walk(&state.kind, depth)?;
				return Ok((0, None));
			}
			Some(Payload::Moved(_)) if self.silent(value) => return Ok((0, None)),
			_ => {
				self.unlocked(h)?;
				self.payload(h)?
			}
		};
		let Payload::OtherRangeIterator { state, .. } = payload else {
			return Ok(exact(self.promise(value)?));
		};
		Self::walk(&state.kind, depth)?;
		let source = state.source.map(Value::Heap);
		match &state.kind {
			Kind::Missing(found) => {
				Err(err(ErrorKind::Type).with_detail(Detail::MissingHint { found: *found }))
			}
			Kind::Collection(c) => Ok(c.hint()),
			Kind::Appending => Err(invalid()),
			Kind::Range(cursor) if cursor.end.is_none() => Ok((usize::MAX, None)),
			Kind::Range(_) => Ok(exact(self.promise(value)?)),
			Kind::Window(window) => Ok(exact(window.end.saturating_sub(window.index) as u64)),
			Kind::Chars(_) | Kind::Split(_) => Ok((0, None)),
			Kind::Once | Kind::Empty => Ok(exact(u64::from(source.is_some()))),
			Kind::Skip(a) => {
				let (low, high) = self.hint(source.ok_or_else(invalid)?, depth + 1)?;
				let n = a.remaining;
				Ok((low.saturating_sub(n), high.map(|h| h.saturating_sub(n))))
			}
			Kind::Take(a) => match a.remaining {
				0 => Ok((0, Some(0))),
				n => {
					let (low, high) = self.hint(source.ok_or_else(invalid)?, depth + 1)?;
					Ok((low.min(n), Some(high.map_or(n, |h| h.min(n)))))
				}
			},
			Kind::Back => self.hint(source.ok_or_else(invalid)?, depth + 1),
			Kind::Hold | Kind::Guard { .. } | Kind::Comparison(_) => Err(invalid()),
			Kind::Call(_, held) => {
				let part = |n| self.part(source, n);
				let of = |part: Value| match part {
					Value::Unit => Ok((0, Some(0))),
					part => self.hint(part, depth + 1),
				};
				let add = |(a, b): (usize, Option<usize>), (c, d): (usize, Option<usize>)| {
					let high = b.zip(d).and_then(|(b, d)| b.checked_add(d));
					(a.saturating_add(c), high)
				};
				let count = || match part(STATE)? {
					Value::U64(n) => Ok(usize::try_from(n).unwrap_or(usize::MAX)),
					_ => Err(invalid()),
				};
				match held {
					Held::FilterMap
					| Held::GeneratorIter
					| Held::Generator
					| Held::Future
					| Held::Stream
					| Held::Split => Err(invalid()),
					Held::Filter => Ok((0, of(part(SOURCE)?)?.1)),
					Held::Map | Held::Enumerate => of(part(SOURCE)?),
					Held::Chain => Ok(add(of(part(SOURCE)?)?, of(part(STATE)?)?)),
					Held::FlatMap => {
						let (low, high) = add(of(part(FRONT)?)?, of(part(BACK)?)?);
						let known = of(part(SOURCE)?)? == (0, Some(0));
						Ok((low, high.filter(|_| known)))
					}
					Held::Skip => {
						let (low, high) = of(part(SOURCE)?)?;
						let n = count()?;
						Ok((low.saturating_sub(n), high.map(|h| h.saturating_sub(n))))
					}
					Held::Take => match count()? {
						0 => Ok((0, Some(0))),
						n => {
							let (low, high) = of(part(SOURCE)?)?;
							Ok((low.min(n), Some(high.map_or(n, |h| h.min(n)))))
						}
					},
					Held::Peekable => match part(STATE)? {
						Value::Unit => of(part(SOURCE)?),
						option if self.option_some(option)? => {
							Ok(add(of(part(SOURCE)?)?, (1, Some(1))))
						}
						_ => Ok((0, Some(0))),
					},
				}
			}
		}
	}

	/// `size_hint` as the script sees it.
	fn size_hint(&mut self, value: Value) -> Result<Value> {
		if self.tag(value)? != Type::Iterator {
			return Err(self.text_missing(value, crate::Hash::ident("size_hint"))?);
		}
		let (low, high) = self.hint(value, 0)?;
		self.hint_pair(low, high)
	}
	fn hint_pair(&mut self, low: usize, high: Option<usize>) -> Result<Value> {
		let high = self.variant(Type::Option, high.is_some(), high.map(size))?;
		let pair = self.list(Type::Tuple, &[size(low), high]);
		self.release(high)?;
		pair
	}

	/// What a held adapter promises to a collection.
	pub(super) fn held_promise(&self, value: Value) -> Result<u64> {
		match self.hint(value, 0) {
			Err(error)
				if matches!(
					error.detail,
					Detail::ExclusiveArgument { .. }
						| Detail::Moved { .. }
						| Detail::MissingHint { .. }
				) =>
			{
				Err(error)
			}
			hint => Ok(hint.map_or(0, |(low, _)| low as u64)),
		}
	}

	/// Whether a dropped iterator is of a type without a `len`.
	fn lacks_len(&self, value: Value) -> bool {
		use super::super::error::TypeName as Name;
		self.silent(value)
			|| matches!(
				self.diagnostic_type(value),
				Some(
					Name::Filter
						| Name::FlatMap
						| Name::HashMapIter
						| Name::HashMapKeys
						| Name::HashMapValues
						| Name::Difference
						| Name::Intersection
				)
			)
	}

	/// Whether a dropped iterator is of a type without a `size_hint` of its own,
	/// which never looks at it.
	fn silent(&self, value: Value) -> bool {
		self.diagnostic_type(value)
			.is_some_and(TypeName::default_size_hint)
	}

	/// Fails for an adapter below `DEPTH` others. Other iterators do not count.
	fn walk(kind: &Kind, depth: usize) -> Result<()> {
		if depth >= DEPTH && matches!(kind, Kind::Back | Kind::Call(..)) {
			return Err(err(ErrorKind::ValueDepth).with_detail(Detail::ValueDepth));
		}
		Ok(())
	}

	/// Fails for an adapter whose step runs.
	pub(super) fn unlocked(&self, h: Handle) -> Result<()> {
		if self.entry(h)?.readers != sorting::EXCLUSIVE {
			return Ok(());
		}
		Err(
			err(ErrorKind::AccessConflict).with_detail(Detail::ExclusiveArgument {
				access: MovedAccess::Read,
				arg: 0,
			}),
		)
	}

	/// `len` of an adapter by its name: a type without one has no such method.
	pub(super) fn held_method_len(&self, value: Value) -> Result<usize> {
		if let Value::Heap(h) = value {
			if let Payload::OtherRangeIterator { state, .. } = self.payload(h)? {
				if matches!(
					state.kind,
					Kind::Window(_)
						| Kind::Call(
							_,
							Held::Filter
								| Held::FilterMap
								| Held::FlatMap
								| Held::GeneratorIter
								| Held::Split
						)
				) {
					return Err(err(ErrorKind::Type));
				}
			}
		}
		self.held_len(value)
	}
}
