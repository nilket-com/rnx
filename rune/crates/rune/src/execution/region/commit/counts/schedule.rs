use super::{parallel, Output};
use std::{
	panic::{catch_unwind, AssertUnwindSafe},
	sync::Mutex,
	thread,
};
type Range = (usize, usize);
#[derive(Default)]
struct State {
	jobs: usize,
	total: i64,
	bad: Option<Range>,
	last: Option<Output>,
	hit: Option<(usize, Output)>,
}
pub(super) fn run(
	n: usize,
	width: usize,
	mut lease: Option<&mut parallel::Lease<'_>>,
	count: usize,
	job: impl Fn(usize, usize) -> Option<Output> + Sync,
) -> Result<(Output, Option<Output>, i64), Range> {
	const {
		assert!(
			size_of::<State>()
				+ size_of::<Output>() * 3
				+ size_of::<thread::ScopedJoinHandle<'_, ()>>()
				<= 4096
		);
		assert!(
			size_of::<super::Frame>() * 4
				+ size_of::<super::Scan>()
				+ size_of::<Mutex<core::ops::Range<usize>>>()
				<= 8192
		);
	}
	let helpers = lease.as_deref().map_or(0, parallel::Lease::helpers);
	let jobs = n.div_ceil(width);
	let queue = Mutex::new(helpers + 1..jobs);
	let execute = |s: &mut State, i: usize| {
		let lo = i * width;
		let hi = (lo + width).min(n);
		let result = catch_unwind(AssertUnwindSafe(|| job(lo, hi)))
			.ok()
			.flatten();
		if let Some(out) = result {
			let part = out.buf[count];
			if let Some(sum) = s.total.checked_add(part) {
				s.jobs += 1;
				s.total = sum;
				if hi == n {
					s.last = Some(out)
				}
				if part > 0 && s.hit.is_none_or(|(prev, _)| i > prev) {
					s.hit = Some((i, out))
				}
				return;
			}
		}
		s.bad = Some(s.bad.map_or((lo, hi), |old| old.min((lo, hi))));
	};
	let work = |s: &mut State, i| {
		execute(s, i);
		loop {
			let next = queue.lock().unwrap().next();
			let Some(k) = next else { break };
			execute(s, k)
		}
	};
	let mut states: [State; 8] = core::array::from_fn(|_| State::default());
	let (main, rest) = states.split_first_mut().unwrap();
	#[cfg(test)]
	let mode = super::BAD.get().2;
	let joined = catch_unwind(AssertUnwindSafe(|| {
		thread::scope(|scope| {
			let mut handles = [const { None }; 7];
			for (i, (state, h)) in rest.iter_mut().zip(&mut handles).take(helpers).enumerate() {
				let k = i + 1;
				#[cfg(test)]
				if parallel::testing::settings().fail(k) {
					lease.as_mut().expect("reserved helper").failed();
					execute(main, k);
					continue;
				}
				let work = &work;
				match thread::Builder::new().spawn_scoped(scope, move || work(state, k)) {
					Ok(handle) => *h = Some(handle),
					Err(_) => {
						lease.as_mut().expect("reserved helper").failed();
						execute(main, k)
					}
				}
			}
			#[cfg(test)]
			{
				parallel::testing::settings().enter(0);
				assert_ne!(mode, 4, "outside panic");
			}
			work(main, 0);
			let mut ok = true;
			for h in handles.into_iter().flatten() {
				ok &= h.join().is_ok()
			}
			ok
		})
	}));
	let whole = (0, n);
	if !matches!(joined, Ok(true)) {
		return Err(whole);
	}
	#[cfg(test)]
	{
		parallel::testing::record(states.each_ref().map(|s| s.jobs));
		if mode == 2 {
			states[0].jobs += 1;
		}
	}
	if let Some(bad) = states.iter().filter_map(|s| s.bad).min() {
		return Err(bad);
	}
	if states.iter().map(|s| s.jobs).sum::<usize>() != jobs {
		return Err(whole);
	}
	let total = states
		.iter()
		.try_fold(0i64, |sum, s| sum.checked_add(s.total))
		.ok_or(whole)?;
	let mut last = states.iter().filter_map(|s| s.last);
	let end = last.next().ok_or(whole)?;
	if last.next().is_some() {
		return Err(whole);
	}
	let hit = states
		.iter()
		.filter_map(|s| s.hit)
		.max_by_key(|v| v.0)
		.map(|v| v.1);
	Ok((end, hit, total))
}
#[cfg(test)]
mod tests;
