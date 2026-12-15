use crate::packed_array::reduce::parallel::Lease;
use std::{
	panic::{catch_unwind, AssertUnwindSafe},
	sync::Mutex,
	thread,
};

pub(super) type Range = (usize, usize);
type Job<J> = (usize, J);

struct Outcome<T> {
	count: usize,
	bad: Option<Range>,
	last: Option<T>,
	duplicate: bool,
}
impl<T> Default for Outcome<T> {
	fn default() -> Self {
		Self {
			count: 0,
			bad: None,
			last: None,
			duplicate: false,
		}
	}
}

fn execute<T, J>(
	state: &mut Outcome<T>,
	(ordinal, dst): Job<J>,
	width: usize,
	n: usize,
	run: &impl Fn(usize, J) -> Result<Option<T>, ()>,
) {
	let lo = ordinal * width;
	let range = (lo, n.min(lo + width));
	match catch_unwind(AssertUnwindSafe(|| run(lo, dst))) {
		Ok(Ok(last)) => {
			state.count += 1;
			if last.is_some() {
				state.duplicate |= state.last.is_some();
				state.last = last;
			}
		}
		_ => {
			state.bad = Some(state.bad.map_or(range, |old| old.min(range)));
		}
	}
}

pub(crate) fn schedule<T: Send, D: Send>(
	dst: &mut [D],
	width: usize,
	lease: &mut Lease<'_>,
	run: impl Fn(usize, &mut [D]) -> Result<Option<T>, ()> + Sync,
) -> Result<T, Range> {
	jobs(dst.len(), width, Some(lease), dst.chunks_mut(width), run)
}

pub(crate) fn jobs<T: Send, J: Send>(
	n: usize,
	width: usize,
	lease: Option<&mut Lease<'_>>,
	chunks: impl Iterator<Item = J> + Send,
	run: impl Fn(usize, J) -> Result<Option<T>, ()> + Sync,
) -> Result<T, Range> {
	const {
		assert!(
			core::mem::size_of::<Outcome<T>>()
				+ core::mem::size_of::<Job<J>>()
				+ core::mem::size_of::<thread::ScopedJoinHandle<'_, ()>>()
				+ core::mem::size_of::<super::Last>()
				<= 4096
		);
	}
	let mut chunks = chunks.enumerate();
	let Some(lease) = lease else {
		let mut state = Outcome::default();
		for job in chunks {
			execute(&mut state, job, width, n, &run);
		}
		#[cfg(test)]
		crate::packed_array::reduce::parallel::testing::record([state.count, 0, 0, 0, 0, 0, 0, 0]);
		if let Some(bad) = state.bad {
			return Err(bad);
		}
		if state.count != n.div_ceil(width) || state.duplicate {
			return Err((0, n));
		}
		return state.last.ok_or((0, n));
	};
	let helpers = lease.helpers();

	let caller = chunks.next().unwrap();
	// Reserve one disjoint tile per helper before sharing the tail.
	// A failed spawn leaves its reservation in the caller's array.
	let mut first: [Option<Job<J>>; 7] =
		core::array::from_fn(|i| if i < helpers { chunks.next() } else { None });
	let queue = Mutex::new(chunks);
	let work = |state: &mut Outcome<T>, first: Job<J>| {
		execute(state, first, width, n, &run);
		loop {
			let next = queue.lock().unwrap().next();
			let Some(job) = next else { break };
			execute(state, job, width, n, &run);
		}
	};
	let mut results: [Outcome<T>; 8] = core::array::from_fn(|_| Outcome::default());
	let (main, other) = results.split_first_mut().unwrap();
	#[cfg(test)]
	let settings = crate::packed_array::reduce::parallel::testing::settings();
	#[cfg(test)]
	let mode = super::FAULT.get().2;
	let joined = catch_unwind(AssertUnwindSafe(|| {
		thread::scope(|scope| {
			let mut handles = [const { None }; 7];
			for (i, ((job, result), handle)) in first
				.iter_mut()
				.zip(other)
				.zip(&mut handles)
				.take(helpers)
				.enumerate()
			{
				#[cfg(test)]
				if crate::packed_array::reduce::parallel::testing::settings().fail(i + 1) {
					lease.failed();
					continue;
				}
				let _ = i;
				let work = &work;
				match thread::Builder::new().spawn_scoped(scope, move || {
					#[cfg(test)]
					if settings.panic != 0 {
						settings.enter(i + 1);
					}
					work(result, job.take().unwrap())
				}) {
					Ok(h) => *handle = Some(h),
					Err(_) => lease.failed(),
				}
			}
			#[cfg(test)]
			{
				settings.enter(0);
				assert_ne!(mode, 14, "outside panic");
			}
			work(main, caller);
			let mut ok = true;
			for handle in handles.into_iter().flatten() {
				ok &= handle.join().is_ok();
			}
			ok
		})
	}));
	if !matches!(joined, Ok(true)) {
		return Err((0, n));
	}
	for job in first.into_iter().flatten() {
		execute(main, job, width, n, &run)
	}
	#[cfg(test)]
	crate::packed_array::reduce::parallel::testing::record(results.each_ref().map(|r| r.count));
	// A malformed last tile must report its range before checking coverage.
	if let Some(range) = results.iter().filter_map(|r| r.bad).min() {
		return Err(range);
	}
	#[cfg(test)]
	match mode {
		15 => results[0].count += 1,
		16 => {
			for r in &mut results {
				r.last = None;
			}
		}
		17 => results[0].duplicate = true,
		_ => {}
	}
	if results.iter().any(|r| r.duplicate)
		|| results.iter().map(|r| r.count).sum::<usize>() != n.div_ceil(width)
	{
		return Err((0, n));
	}
	let mut last = results.into_iter().filter_map(|r| r.last);
	match (last.next(), last.next()) {
		(Some(v), None) => Ok(v),
		_ => Err((0, n)),
	}
}

#[cfg(test)]
mod tests;
