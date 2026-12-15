//! A successful private final row seals the scalar commit before workers
//! receive any mutable arrays. No failure past admission is replayable.
use super::*;
use crate::experimental_native::boundary::{
	fill_kernel::{self, Kernel, Params, Proof},
	NativeRegion,
};
use crate::packed_array::reduce::parallel;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[cfg(test)]
std::thread_local! {
	pub(crate) static SERIAL: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
	pub(crate) static PORTABLE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
	pub(crate) static WIDTH: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
	pub(crate) static LOWER: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
	pub(crate) static LAST: core::cell::Cell<Option<(usize, usize, bool, ExitRecord)>> =
		const { core::cell::Cell::new(None) };
	pub(crate) static FAULT: core::cell::Cell<u8> = const { core::cell::Cell::new(0) };
}

pub(super) struct Path<'a> {
	native: &'a NativeRegion,
	proof: Proof,
	job: Jobs,
	offer: u64,
	remaining: u64,
}
#[derive(Clone, Copy)]
struct Jobs {
	params: [Params; 2],
	kernel: Kernel,
	width: usize,
	n: usize,
	#[cfg(test)]
	fault: u8,
}
pub(super) fn admit<'a>(
	writer: &Writer<'_>,
	native: &'a NativeRegion,
	fuel: usize,
) -> Option<Path<'a>> {
	let proof = native.modular()?;
	#[cfg(test)]
	if SERIAL.get()
		|| REFUSE_PUBLICATION.get().is_some()
		|| INJECT_M1_FAILURE.get()
		|| INJECT_M2_FAILURE.get()
		|| budget::INJECT_EXTRA_CAPACITY.get() != 0
		|| staged_tiles::armed()
		|| super::super::super::cache::armed_writer()
		|| crate::experimental_core::execute::cancel_hook_armed_for_test()
	{
		return None;
	}
	let n = writer.len;
	if writer.region.iter.is_some() || writer.region.native_cells() > MAX_REGION_CELLS {
		return None;
	}
	let initial = fuel as u64;
	let remaining = initial.checked_sub(writer.fill.charges(n)?.checked_add(1)?)?;
	let offer = initial.checked_sub(writer.fill.charges(n - 1)?)?;
	let params = proof.resolve(writer.frame, (n - 1) as i64)?;
	#[cfg(test)]
	let portable = PORTABLE.get();
	#[cfg(not(test))]
	let portable = false;
	let width = 16384;
	#[cfg(test)]
	let width = if WIDTH.get() == 0 { width } else { WIDTH.get() };
	let job = Jobs {
		params,
		kernel: fill_kernel::select(portable),
		width,
		n,
		#[cfg(test)]
		fault: FAULT.get(),
	};
	Some(Path {
		native,
		proof,
		job,
		offer,
		remaining,
	})
}

impl Jobs {
	fn execute(
		self,
		x: &mut [f64],
		y: Option<&mut [f64]>,
	) -> core::result::Result<(), (usize, usize)> {
		let Self {
			kernel,
			params,
			width,
			n,
			..
		} = self;
		let d = 1 + usize::from(y.is_some());
		if x.len() != n || y.as_ref().is_some_and(|s| s.len() != n) {
			return Err((0, n));
		}
		let threshold = 1_000_000;
		#[cfg(test)]
		let threshold = if LOWER.get() { 1 } else { threshold };
		let mut lease = if n >= threshold {
			parallel::acquire(n.div_ceil(width))
		} else {
			None
		};
		let mut other = y.map(|v| v.chunks_mut(width));
		let jobs = x
			.chunks_mut(width)
			.map(move |chunk| (chunk, other.as_mut().and_then(Iterator::next)));
		writers::schedule::jobs(n, width, lease.as_mut(), jobs, |start, (a, b)| {
			let rows = width.min(n - start);
			let dispatch = || fill_kernel::dispatch(kernel, params, start, a, b);
			#[cfg(all(test, not(miri)))]
			let dispatch = || {
				// Arm only the executing thread, including a reserved helper.
				if (self.fault == 23 && start == 0) || (self.fault == 24 && start == width) {
					fill_kernel::fail_between(dispatch)
				} else {
					dispatch()
				}
			};
			let done = dispatch().ok_or(())?;
			#[cfg(test)]
			let done = self.plant(start, done);
			if done.start != start
				|| done.rows != [rows, if d == 2 { rows } else { 0 }]
				|| done.avx2 != kernel.avx2()
			{
				return Err(());
			}
			Ok((start + rows == n).then_some(()))
		})
	}

	#[cfg(test)]
	fn plant(self, start: usize, mut done: fill_kernel::Completed) -> fill_kernel::Completed {
		let i = start / self.width;
		match self.fault {
			1 if i == 0 => done.start += 1,
			2 | 7 if i == 1 => done.rows[0] -= 1,
			3 if i == 1 || i == 2 => done.avx2 = !done.avx2,
			4 if i == 0 => std::panic!("caller"),
			5 if i == 1 => std::panic!("helper"),
			6 if i == 1 || i == 2 => std::panic!("multiple"),
			_ => {}
		}
		done
	}
}

impl Path<'_> {
	pub(super) fn run<const D: usize>(
		&self,
		w: &Writer<'_>,
		window: &mut [Value],
		store: &mut Store,
		owners: [Value; D],
		fuel: usize,
	) -> Result<Exited> {
		let n = w.len;
		let last = ((n - 1) / self.job.width * self.job.width, n);
		let fail =
			|(lo, hi)| staged_tiles::live_write_failure(w.fill.destinations[0], lo, hi, fuel);
		let region = w.region;
		let cells = region.cells();
		let mut frame = *w.frame;
		frame[w.index] = (n - 1) as i64;
		let mut record = ExitRecord::new(self.offer);
		let Some(mut views) = store.fill_packed_f64(owners, n) else {
			return Err(fail((0, n)));
		};
		let private = catch_unwind(AssertUnwindSafe(|| {
			let mut sinks = [[0.; 1]; D];
			let mut one = sinks.each_mut().map(|s| &mut s[..]);
			let status = self
				.native
				.call_fill(&mut frame[..cells + D], &mut record, &mut one)?;
			#[cfg(test)]
			let status = match self.job.fault {
				10 => 0,
				11 => {
					record.status = 0;
					status
				}
				12 => {
					record.exit = u32::MAX;
					status
				}
				13 => {
					record.pc = u32::MAX;
					status
				}
				14 => {
					record.reserved = 1;
					status
				}
				15 => {
					frame[cells + D - 1] = 0;
					status
				}
				16 => {
					frame[w.index] = 0;
					status
				}
				17 => {
					frame[self.proof.condition] = 1;
					status
				}
				18 => {
					record.written = 0;
					status
				}
				19 => {
					record.fuel += 1;
					status
				}
				20 => std::panic!("private"),
				_ => status,
			};
			let exit = region.exits.get(self.proof.exit as usize)?;
			(status == Status::Continue as u32
				&& status == record.status
				&& record.exit == self.proof.exit
				&& record.pc == exit.pc
				&& record.reserved == 0
				&& exit.fill_prefix == 0
				&& frame[cells..cells + D].iter().all(|&v| v == 1)
				&& frame[w.index] == n as i64
				&& frame[self.proof.condition] == 0
				&& record.written == (exit.definite | exit.maybe)
				&& record.fuel == self.remaining)
				.then_some(status)
		}));
		let Ok(Some(status)) = private else {
			return Err(fail(last));
		};
		#[cfg(test)]
		LAST.set(Some((n, D, self.job.kernel.avx2(), record)));
		let jobs = catch_unwind(AssertUnwindSafe(|| {
			let [x, rest @ ..] = views.as_mut_slice() else {
				return Err((0, n));
			};
			self.job.execute(x, rest.first_mut().map(|s| &mut **s))
		}))
		.map_err(|_| fail((0, n)))?;
		#[cfg(test)]
		if matches!(self.job.fault, 7 | 8) {
			record.reserved = 1;
		}
		let result = catch_unwind(AssertUnwindSafe(|| {
			let plan = validate(
				region,
				window,
				store,
				self.offer,
				None,
				&frame[..cells],
				&record,
				status,
			);
			if let Err(range) = jobs {
				return Err(fail(range.min(last)));
			}
			let Ok(plan) = plan else {
				return Err(fail(last));
			};
			if w.fill
				.destinations
				.iter()
				.zip(owners)
				.any(|(&slot, owner)| window.get(slot as usize) != Some(&owner))
			{
				return Err(fail(last));
			}
			match apply(plan, window, store) {
				Ok(Ok(exit)) => Ok(exit),
				_ => Err(fail(last)),
			}
		}));
		result.unwrap_or_else(|_| Err(fail((0, n))))
	}
}

#[cfg(test)]
mod tests;
