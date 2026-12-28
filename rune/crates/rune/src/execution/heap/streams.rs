//! Streams that are values. A stream is a generator whose body can wait. Its
//! step is a future, which runs on a stack of its own and belongs to the
//! stream: `next` and `resume` give futures that wait for it. If one of those
//! is dropped, the next one goes on with the same step.
use super::boxed_iterator::Kind;
use super::held::{FEEDBACK, POINT, STATE};
use super::*;

/// The parts of a stream: those of its generator, the function that waits for
/// a step, and the step that has started. The step refers to the parts of the
/// generator, so they cannot hold it.
const GENERATOR: usize = 0;
const WAITS: usize = 1;
const CURRENT: usize = 2;

const ENDED: Value = Value::I64(-1);

fn invalid() -> Error {
	err(ErrorKind::InvalidCode)
}

impl Store {
	/// `next` of a stream, or `resume` with its value: a future, which alone can
	/// use the stream until it ends or is dropped.
	#[cold]
	#[inline(never)]
	pub(crate) fn stream_future(&mut self, stream: Value, resume: Option<Value>) -> Result<Value> {
		let Value::Heap(h) = stream else {
			return Err(invalid());
		};
		let parts = match self.mutable(h)? {
			Payload::OtherRangeIterator { state, .. } => state.source,
			_ => return Err(invalid()),
		};
		let waits = self.part(parts.map(Value::Heap), WAITS)?;
		let guard = self.pipeline_admit(stream, Kind::Guard { back: false }, 0, false)?;
		self.entry_mut(h)?.readers = sorting::EXCLUSIVE;
		let resumes = Value::Bool(resume.is_some());
		let future = self.future_with(waits, &[guard, resume.unwrap_or(Value::Unit), resumes]);
		self.release(guard)?;
		future
	}

	/// The step of the stream below `guard`: the one that has started, or a new
	/// one, whose body reads `feedback` from its `yield`. Unit if the body has
	/// ended.
	pub(super) fn stream_step(&mut self, guard: Value, feedback: Value) -> Result<Value> {
		let (parts, ..) = self.guarded(guard)?;
		let current = self.part(Some(parts), CURRENT)?;
		if current != Value::Unit {
			self.retain(current)?;
			return Ok(current);
		}
		let generator = self.part(Some(parts), GENERATOR)?;
		if self.part(Some(generator), POINT)? == ENDED {
			return Ok(Value::Unit);
		}
		self.tuple_set(generator, FEEDBACK, feedback)?;
		let body = self.part(Some(generator), STATE)?;
		let step = self.future_with(body, &[generator])?;
		if let Err(error) = self.tuple_set(parts, CURRENT, step) {
			self.release(step)?;
			return Err(error);
		}
		Ok(step)
	}

	/// What `next` or `resume` gives, of what `select` gave for the step.
	pub(super) fn stream_done(
		&mut self,
		guard: Value,
		first: Value,
		resumes: Value,
	) -> Result<Value> {
		let (parts, ..) = self.guarded(guard)?;
		self.tuple_set(parts, CURRENT, Value::Unit)?;
		let generator = self.part(Some(parts), GENERATOR)?;
		let yielded = self.part(Some(generator), POINT)? != ENDED;
		let value = self.part(Some(first), 1)?;
		match resumes {
			Value::Bool(true) => self.variant(Type::GeneratorState, yielded, Some(value)),
			_ => self.variant(Type::Option, yielded, yielded.then_some(value)),
		}
	}

	pub(super) fn stream_ended(&self, parts: Option<Value>) -> Result<bool> {
		let generator = self.part(parts, GENERATOR)?;
		Ok(
			self.part(Some(generator), POINT)? == ENDED
				&& self.part(parts, CURRENT)? == Value::Unit,
		)
	}

	/// The parts of a copy. A step that waits has only one stack, so a stream in
	/// one has no copy.
	pub(super) fn clone_stream(&mut self, parts: Handle) -> Result<Value> {
		let parts = Some(Value::Heap(parts));
		if self.part(parts, CURRENT)? != Value::Unit {
			return Err(err(ErrorKind::AccessConflict)
				.with_detail(super::super::error::Detail::StreamWaits));
		}
		let waits = self.part(parts, WAITS)?;
		let Value::Heap(generator) = self.part(parts, GENERATOR)? else {
			return Err(invalid());
		};
		let generator = self.copy_parts(generator)?;
		let copy = self.list(Type::Tuple, &[generator, waits, Value::Unit]);
		self.release(generator)?;
		copy
	}
}
