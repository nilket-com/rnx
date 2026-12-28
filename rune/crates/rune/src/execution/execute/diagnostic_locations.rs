//! Cold diagnostic resolution for transparent synthetic sort and Any frames.
use super::*;

/// The state of a program that stopped at a comparison which waits.
pub(super) struct Parked {
	frames: Vec<Frame>,
	slots: Vec<Value>,
	/// Has room for a position of each frame. The failure that stops the
	/// program would take it along, and each stop would make it again.
	diagnostics: Vec<Location>,
}

impl Parked {
	pub(super) fn publish(self, executor: &mut Executor) {
		executor.frames = self.frames;
		executor.slots = self.slots;
		executor.diagnostics = self.diagnostics;
	}
}

impl Executor {
	// The saved frame is passed explicitly: a failed return may have popped it.
	#[cold]
	#[inline(never)]
	pub(super) fn diagnostic_location(
		frames: &[Frame],
		code: &Code,
		mut index: usize,
		mut frame: Frame,
		mut at: Location,
	) -> Option<Location> {
		while code.function(frame.function)?.is_transparent_sort() {
			if frame.callsite_pc == NO_CALLSITE {
				return None;
			}
			index = index.checked_sub(1)?;
			let caller = *frames.get(index)?;
			at = *code
				.function(caller.function)?
				.locations
				.get(frame.callsite_pc as usize)?;
			frame = caller;
		}
		Some(at)
	}
	// The dispatch loop keeps C10's e.at(...) error exits. Only a synthetic
	// primary needs resolution, once, before cleanup destroys the frames.
	#[cold]
	#[inline(never)]
	pub(super) fn resolve_failure_location(
		&mut self,
		code: &Code,
		store: &Store,
		error: &mut Error,
	) {
		if error.detail == Detail::Suspended {
			// Out of the way of the cleanup, see `run_steps`.
			self.parked = Some(Parked {
				frames: core::mem::take(&mut self.frames),
				slots: core::mem::take(&mut self.slots),
				diagnostics: core::mem::take(&mut self.diagnostics),
			});
			return;
		}
		if self.crossing || error.location != Some(super::super::code::TRANSPARENT_SORT_LOCATION) {
			return;
		}
		error.location = (|| {
			let index = self.frames.len().checked_sub(1)?;
			let frame = *self.frames.get(index)?;
			let function = code.function(frame.function)?;
			if function.is_transparent_sort() {
				return Self::diagnostic_location(
					&self.frames,
					code,
					index,
					frame,
					super::super::code::TRANSPARENT_SORT_LOCATION,
				);
			}
			// A failed Return may have popped the helper. Its caller was
			// committed to the next pc before the ordinary call entered it.
			let call_pc = frame.pc.checked_sub(1)?;
			let instruction = function.cached_ref(call_pc)?;
			let Op::Call {
				function: callee, ..
			} = instruction.op
			else {
				return None;
			};
			if !code.function(callee)?.is_transparent_sort() {
				return None;
			}
			function.locations.get(call_pc).copied()
		})()
		.or_else(|| self.waiting_location(code, store));
	}
	#[cold]
	#[inline(never)]
	pub(super) fn collect_failure_chain(&mut self, code: &Code) {
		for index in (1..self.frames.len()).rev() {
			let frame = self.frames[index];
			// A helper's own caller appears when its user callee resolves the helper.
			// The helper frame itself contributes no duplicate caller window.
			if frame.callsite_pc == NO_CALLSITE
				|| code
					.function(frame.function)
					.is_some_and(|f| f.is_transparent_sort())
			{
				continue;
			}
			let caller = self.frames[index - 1];
			let at = code
				.function(caller.function)
				.and_then(|f| f.locations.get(frame.callsite_pc as usize))
				.copied()
				.and_then(|at| Self::diagnostic_location(&self.frames, code, index - 1, caller, at))
				.unwrap_or(Location::UNKNOWN);
			if self.diagnostics.try_push(at).is_err() {
				break;
			}
		}
	}
}
