//! Futures that wait together, each on a stack of its own once it waits. The
//! interpreter runs one stack at a time. An operation that waits stops it, and
//! `next_stack` sets it aside and gives the interpreter the next one.
use super::super::heap::waits::{copy, Gives, Place, Taken, Waiting};
use super::super::value::{Handle, Type};
use super::sliced::CrossState;
use super::*;
use crate::function::host::awaiting::HostWait;
use crate::runtime as rt;
use core::future::Future as _;
use core::pin::{pin, Pin};
use core::task::{Context, Poll, Waker};

/// Why the stack that runs has stopped.
enum Stop {
	/// It waits for a host function.
	Host,
	/// It waits for the futures of a list, which it owns.
	List(Handle),
	/// Its future has ended with this value.
	Done(Value),
}

/// The futures that wait. Nothing of it exists before the first list.
#[derive(Default)]
pub(super) struct Waits {
	/// The future that runs, unless it is the first stack.
	current: Option<Place>,
	stop: Option<Stop>,
	/// The first stack, while it waits.
	first: Option<Value>,
	woken: std::sync::Arc<Woken>,
	/// What waits for host functions.
	wait: Option<HostWait>,
}

/// The places whose host function has reported.
#[derive(Default)]
struct Woken(std::sync::Mutex<(std::vec::Vec<Place>, Option<Waker>)>);

struct Wake {
	at: Place,
	woken: std::sync::Arc<Woken>,
}

impl std::task::Wake for Wake {
	fn wake(self: std::sync::Arc<Self>) {
		let waker = {
			let mut woken = self.woken.lock();
			woken.0.push(self.at);
			woken.1.take()
		};
		if let Some(waker) = waker {
			waker.wake();
		}
	}
}

impl Woken {
	fn lock(&self) -> std::sync::MutexGuard<'_, (std::vec::Vec<Place>, Option<Waker>)> {
		// A panic while it is locked leaves a whole list.
		self.0.lock().unwrap_or_else(|e| e.into_inner())
	}
}

const WORDS: usize = 3;
const NOWHERE: u64 = u32::MAX as u64;

fn invalid() -> Error {
	error(ErrorKind::InvalidCode)
}

fn half(n: usize) -> Result<u64> {
	u32::try_from(n)
		.ok()
		.map(u64::from)
		.filter(|n| *n != NOWHERE)
		.ok_or_else(|| error(ErrorKind::FrameCapacity))
}

fn words(frame: &Frame, owner: u32) -> Result<[Value; WORDS]> {
	let out = frame.out.map_or(Ok(NOWHERE), half)?;
	Ok([
		Value::U64(u64::from(frame.function) << 32 | u64::from(frame.callsite_pc)),
		Value::U64(half(frame.pc)? << 32 | half(frame.base)?),
		Value::U64(out << 32 | u64::from(owner)),
	])
}

fn frame(words: &[Value]) -> Result<(Frame, u32)> {
	let &[Value::U64(a), Value::U64(b), Value::U64(c)] = words else {
		return Err(invalid());
	};
	let out = c >> 32;
	Ok((
		Frame {
			function: (a >> 32) as u32,
			callsite_pc: a as u32,
			pc: (b >> 32) as usize,
			base: b as u32 as usize,
			out: (out != NOWHERE).then_some(out as usize),
		},
		c as u32,
	))
}

fn suspended() -> Error {
	invalid().with_detail(Detail::Suspended)
}

impl Executor {
	fn waits(&mut self) -> Result<&mut Waits> {
		if self.waits.is_none() {
			self.waits = Some(Box::try_new(Waits::default()).map_err(crate::alloc::Error::from)?);
		}
		self.waits.as_deref_mut().ok_or_else(invalid)
	}

	/// The place of the future that runs, if it is one of a list.
	pub(super) fn waiting_place(&self) -> Option<Place> {
		self.waits.as_ref().and_then(|w| w.current)
	}

	/// Drops every future that waits, with its stack.
	#[cold]
	#[inline(never)]
	pub(super) fn drop_waits(&mut self, store: &mut Store) -> Result<()> {
		let Some(waits) = self.waits.take() else {
			return Ok(());
		};
		let waits = Box::into_inner(waits);
		let mut result = Ok(());
		if let Some(Stop::Done(value)) = waits.stop {
			result = store.release(value);
		}
		if let Some(first) = waits.first {
			result = result.and(store.release(first));
		}
		result
	}

	/// `join`: stops the stack until every future has ended.
	#[cold]
	#[inline(never)]
	pub(super) fn join(
		&mut self,
		store: &mut Store,
		value: Value,
		task: Value,
		out: usize,
	) -> Result<()> {
		use rt::VmErrorKind as K;
		if value == Value::Unit {
			return self.put(store, out, Value::Unit);
		}
		let Some(count) = store.wait_count(value)? else {
			let found = store.host_diagnostic_type(value)?;
			let expected = K::expected::<rt::Vec>(found);
			return Err(self.host_error(rt::VmError::from([K::bad_argument(0), expected])));
		};
		let list = store.wait_all(value, count, task)?;
		// The slot owns the list, also when an element is no future.
		self.put(store, out, list)?;
		for index in 0..count {
			let element = store.wait_element(value, index)?;
			self.expect_future(store, element, Some(K::bad_argument(index)))?;
			let state = match store.take_future(element)? {
				Taken::Call(value) | Taken::Stack(value, _) => value,
				Taken::Ended => Value::I64(-1),
			};
			store.wait_start(list, index, state)?;
		}
		if count == 0 {
			let Value::Heap(h) = list else {
				return Err(invalid());
			};
			let results = store.wait_results(h)?;
			return self.put(store, out, results);
		}
		self.stop(list)
	}

	fn expect_future(
		&mut self,
		store: &Store,
		value: Value,
		context: Option<rt::VmErrorKind>,
	) -> Result<()> {
		if store.tag(value).ok() == Some(Type::Future) {
			return Ok(());
		}
		let found = store.host_diagnostic_type(value)?;
		let mut error = rt::VmError::new(rt::VmErrorKind::expected::<rt::Future>(found));
		if let Some(context) = context {
			error = error.with_error(context);
		}
		Err(self.host_error(error))
	}

	/// The call that an await makes, which it takes out of the future.
	#[cold]
	#[inline(never)]
	pub(super) fn awaited(&mut self, store: &mut Store, value: Value, out: usize) -> Result<()> {
		if store.tag(value).ok() != Some(Type::Future) {
			let found = store.diagnostic_type(value).ok_or_else(invalid)?;
			return Err(error(ErrorKind::Type).with_detail(Detail::MissingIntoFuture { found }));
		}
		let call = match store.take_future(value)? {
			Taken::Call(call) => call,
			Taken::Stack(stack, waits) => store.wait_call(stack, waits)?,
			Taken::Ended => return Err(self.already_ended()),
		};
		self.put(store, out, call)
	}

	fn already_ended(&mut self) -> Error {
		self.host_error(rt::VmError::new(rt::VmErrorKind::FutureCompleted))
	}

	/// `select`: stops the stack until one of the futures has ended.
	#[cold]
	#[inline(never)]
	pub(super) fn select(
		&mut self,
		store: &mut Store,
		futures: &[Value],
		functions: [Value; 2],
		out: usize,
	) -> Result<()> {
		let list = store.wait_list(Value::Unit, futures.len(), Gives::First, functions)?;
		self.put(store, out, list)?;
		let mut waits = false;
		for (index, future) in futures.iter().enumerate() {
			self.expect_future(store, *future, None)?;
			waits |= store.wait_first(list, index, *future)?;
		}
		if !waits {
			return self.put(store, out, Value::Unit);
		}
		self.stop(list)
	}

	/// Goes on with a future that has already started.
	#[cold]
	#[inline(never)]
	pub(super) fn wait_for(
		&mut self,
		store: &mut Store,
		stack: Value,
		task: Value,
		out: usize,
	) -> Result<()> {
		let list = store.wait_list(Value::Unit, 1, Gives::Only, [task, Value::Unit])?;
		self.put(store, out, list)?;
		store.retain(stack)?;
		store.wait_start(list, 0, stack)?;
		self.stop(list)
	}

	fn stop(&mut self, list: Value) -> Result<()> {
		let Value::Heap(h) = list else {
			return Err(invalid());
		};
		self.waits()?.stop = Some(Stop::List(h));
		Err(suspended())
	}

	/// The future of the stack that runs has ended.
	#[cold]
	#[inline(never)]
	pub(super) fn ended(&mut self, store: &mut Store, value: Value) -> Result<()> {
		store.retain(value)?;
		self.waits()?.stop = Some(Stop::Done(value));
		Err(suspended())
	}

	/// Asks a host function for its result once, for the future at `at`.
	pub(super) fn poll_host(
		&mut self,
		future: &rt::Value,
		wait: HostWait,
		at: Place,
	) -> core::result::Result<Option<rt::Value>, rt::VmError> {
		let failed = || rt::VmError::panic("no list of futures");
		let waits = self.waits.as_mut().ok_or_else(failed)?;
		waits.wait = Some(wait);
		let waker = Waker::from(std::sync::Arc::new(Wake {
			at,
			woken: waits.woken.clone(),
		}));
		let mut future = future.borrow_mut::<rt::Future>()?;
		let mut polled = Poll::Pending;
		wait(pin!(core::future::poll_fn(|_| {
			polled = Pin::new(&mut *future).poll(&mut Context::from_waker(&waker));
			Poll::Ready(())
		})))?;
		match polled {
			Poll::Ready(result) => result.map(Some),
			Poll::Pending => {
				waits.stop = Some(Stop::Host);
				Ok(None)
			}
		}
	}

	pub(super) fn stopped(&self) -> bool {
		self.waits.as_ref().is_some_and(|w| w.stop.is_some())
	}

	/// Sets the stack that runs aside. Gives the list that has it, if any.
	fn put_aside(
		&mut self,
		store: &mut Store,
		cross: &mut Option<CrossState<'_>>,
		waits: Option<Handle>,
	) -> Result<Option<Place>> {
		let mut described = Vec::try_with_capacity(self.frames.len() * WORDS)?;
		for (n, frame) in self.frames.iter().enumerate() {
			let owner = match cross {
				Some(state) => *state.owners.get(n).ok_or_else(invalid)?,
				None => 0,
			};
			copy(&mut described, &words(frame, owner)?)?;
		}
		let stack = store.set_aside(&mut self.slots, &described, waits)?;
		self.frames.clear();
		if let Some(state) = cross {
			state.owners.clear();
		}
		let all = self.waits()?;
		let current = all.current.take();
		match current {
			Some(at) => store.wait_keep(at, stack)?,
			None => all.first = Some(stack),
		}
		Ok(current)
	}

	/// Goes on with a stack that was set aside: the one at `at`, or the first.
	fn put_back(
		&mut self,
		store: &mut Store,
		cross: &mut Option<CrossState<'_>>,
		at: Option<Place>,
	) -> Result<()> {
		let stack = match at {
			Some(at) => store.wait_stack(at)?,
			None => self.waits()?.first.take().ok_or_else(invalid)?,
		};
		self.waits()?.current = at;
		let described = match self.room_for(store, cross, stack) {
			Ok(described) => described,
			Err(error) => {
				store.release(stack)?;
				return Err(error);
			}
		};
		store.take_back(stack, described.len(), &mut self.slots)?;
		for described in described.as_chunks::<WORDS>().0 {
			let (frame, owner) = frame(described)?;
			self.frames.try_push(frame)?;
			if let Some(state) = cross {
				state.owners.try_push(owner)?;
			}
		}
		Ok(())
	}

	/// What describes the frames of a stack, with the room to put them back.
	fn room_for(
		&mut self,
		store: &Store,
		cross: &mut Option<CrossState<'_>>,
		stack: Value,
	) -> Result<Vec<Value>> {
		let described = store.stack_frames(stack)?;
		let count = described.len() / WORDS;
		self.frames.try_reserve(count)?;
		self.diagnostics.try_reserve(count)?;
		if let Some(state) = cross {
			state.owners.try_reserve(count)?;
			state.failure_frames.try_reserve(count + 1)?;
		}
		Ok(described)
	}

	/// The stack that runs has stopped. Finds the next one that can go on, or
	/// waits until a host function reports.
	#[cold]
	#[inline(never)]
	pub(super) fn next_stack(
		&mut self,
		code: &Code,
		store: &mut Store,
		cross: &mut Option<CrossState<'_>>,
	) -> Result<()> {
		let mut list = match self.waits()?.stop.take().ok_or_else(invalid)? {
			Stop::Host => {
				self.put_aside(store, cross, None)?
					.ok_or_else(invalid)?
					.list
			}
			Stop::List(list) => {
				let owner = self.put_aside(store, cross, Some(list))?;
				store.set_wait_owner(list, owner)?;
				list
			}
			Stop::Done(value) => {
				let at = self.waits()?.current.take().ok_or_else(invalid)?;
				let last = store.wait_settle(at, value)?;
				self.leave(store)?;
				if let Some(state) = cross {
					state.owners.truncate(self.frames.len());
				}
				if last {
					let owner = store.wait_owner(at.list)?;
					self.put_back(store, cross, owner)?;
					let results = store.wait_results(at.list)?;
					let out = self.waiting_out(code, cross)?;
					return self.put(store, out, results);
				}
				at.list
			}
		};
		loop {
			let Some(at) = store.wait_next(list)? else {
				list = match store.wait_owner(list)? {
					Some(owner) => owner.list,
					None => {
						if let Err(error) = self.idle(store) {
							self.put_back(store, cross, None)?;
							return Err(error.at(super::super::code::TRANSPARENT_SORT_LOCATION));
						}
						list
					}
				};
				continue;
			};
			match store.wait_state(at)? {
				Waiting::Call(call) => return self.start(code, store, cross, at, call),
				Waiting::Ended => {
					let owner = store.wait_owner(list)?;
					self.put_back(store, cross, owner)?;
					let error = self.already_ended();
					return Err(error.at(super::super::code::TRANSPARENT_SORT_LOCATION));
				}
				Waiting::List(inner) => {
					store.set_wait_owner(inner, Some(at))?;
					list = inner;
				}
				Waiting::Host => {
					self.put_back(store, cross, Some(at))?;
					match self.wait_again(code, store, cross) {
						Err(error) if error.detail == Detail::Suspended => {
							self.waits()?.stop = None;
							self.put_aside(store, cross, None)?;
						}
						result => {
							return result
								.map_err(|e| e.at(super::super::code::TRANSPARENT_SORT_LOCATION));
						}
					}
				}
			}
		}
	}

	/// Runs a future that has not started.
	fn start(
		&mut self,
		code: &Code,
		store: &mut Store,
		cross: &mut Option<CrossState<'_>>,
		at: Place,
		call: Value,
	) -> Result<()> {
		let pushed = (|| {
			let Value::Function {
				code: owner,
				id: function,
			} = store.wait_task(at.list)?
			else {
				return Err(invalid());
			};
			Self::cross_prepare_owner(cross, owner)?;
			let slots = match cross {
				Some(state) => state.program(owner)?.code.function(function),
				None => code.function(function).filter(|_| owner == code.id()),
			}
			.ok_or_else(invalid)?
			.slots as usize;
			let frame = Frame {
				function,
				pc: 0,
				base: 0,
				out: None,
				callsite_pc: NO_CALLSITE,
			};
			self.push_call(store, slots, Args::Values(&[call]), frame)
				.map_err(|failure| failure.error)?;
			Self::cross_publish_owner(cross, owner);
			Ok(())
		})();
		self.waits()?.current = Some(at);
		pushed.and(store.release(call))
	}

	/// The function and the operation at which the last frame waits.
	fn waiting_at<'a>(
		&self,
		code: &'a Code,
		cross: &Option<CrossState<'a>>,
	) -> Result<(&'a Code, &'a super::super::code::Function, usize, [u32; 3])> {
		let code = match cross {
			Some(state) => &state.current()?.code,
			None => code,
		};
		let frame = self.frames.last().ok_or_else(invalid)?;
		let function = code.function(frame.function).ok_or_else(invalid)?;
		let pc = frame.pc.checked_sub(1).ok_or_else(invalid)?;
		let Op::Call {
			out,
			args_start,
			args_len,
			..
		} = function.cached_ref(pc).ok_or_else(invalid)?.op
		else {
			return Err(invalid());
		};
		Ok((code, function, frame.base, [out, args_start, args_len]))
	}

	fn waiting_out(&self, code: &Code, cross: &Option<CrossState<'_>>) -> Result<usize> {
		let (_, _, base, [out, ..]) = self.waiting_at(code, cross)?;
		Ok(base + out as usize)
	}

	/// Asks a host function again.
	fn wait_again(
		&mut self,
		code: &Code,
		store: &mut Store,
		cross: &Option<CrossState<'_>>,
	) -> Result<()> {
		let (code, function, base, [out, start, count]) = self.waiting_at(code, cross)?;
		self.host_wait(code, store, function, base, out, start, count)
	}

	/// Where the program waits for the future that runs. A step of the library
	/// at the bottom of a stack has no caller there, so the search goes on in
	/// the stack that waits for it.
	pub(super) fn waiting_location(&self, code: &Code, store: &Store) -> Option<Location> {
		let waits = self.waits.as_ref()?;
		let mut at = waits.current;
		while let Some(place) = at {
			at = store.wait_owner(place.list).ok()?;
			let stack = match at {
				Some(owner) => store.waiting_stack(owner).ok()?,
				None => waits.first?,
			};
			let described = store.stack_frames(stack).ok()?;
			let mut frames = Vec::try_with_capacity(described.len() / WORDS).ok()?;
			for described in described.as_chunks::<WORDS>().0 {
				frames.try_push(frame(described).ok()?.0).ok()?;
			}
			let index = frames.len().checked_sub(1)?;
			let last = *frames.get(index)?;
			let locations = &code.function(last.function)?.locations;
			let here = *locations.get(last.pc.checked_sub(1)?)?;
			let found = Self::diagnostic_location(&frames, code, index, last, here);
			if found.is_some() {
				return found;
			}
		}
		None
	}

	/// Waits until a host function reports, and marks its future and those that
	/// wait for it as ready.
	fn idle(&mut self, store: &mut Store) -> Result<()> {
		let waits = self.waits()?;
		let (woken, wait) = (waits.woken.clone(), waits.wait.ok_or_else(invalid)?);
		let mut ready = std::vec::Vec::new();
		wait(pin!(core::future::poll_fn(|cx| {
			let mut woken = woken.lock();
			if woken.0.is_empty() {
				woken.1 = Some(cx.waker().clone());
				return Poll::Pending;
			}
			ready.append(&mut woken.0);
			Poll::Ready(())
		})))
		.map_err(|error| self.host_error(error))?;
		for at in ready {
			let mut next = Some(at);
			while let Some(at) = next {
				if !store.wait_ready(at)? {
					break;
				}
				next = store.wait_owner(at.list)?;
			}
		}
		Ok(())
	}
}
