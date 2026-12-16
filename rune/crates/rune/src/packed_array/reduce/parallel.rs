//! Scoped workers share immutable inputs. Only the caller combines partials.
use super::{reduce, CHUNK};
use core::cell::Cell;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;
use std::thread;

const WIDTH: usize = 8;
const MAX_GROUPS: usize = 4096;
const THRESHOLD: usize = 1 << 20;
const FAILURE: &str = "Array reduction participant panicked";
static FREE: AtomicUsize = AtomicUsize::new(WIDTH - 1);

std::thread_local! {
	static LIMIT: Cell<usize> = const { Cell::new(WIDTH) };
}

/// With the standard library, reductions of at least 1,048,576 elements may
/// use up to seven helper threads per library copy. The caller participates
/// and joins the helpers before returning. The arithmetic order is fixed.
///
/// Native ArrayIter sum and sum_if use the same threshold. Native collect,
/// comparison counts, live AXPY and fused
/// writers, and modular fills of at least 1,000,000 rows share the same seven
/// helper slots with reductions.
///
/// Limit the total participants in these terminals, counts, writers and Array sum or dot on this thread
/// during the synchronous call to `f`. One requests sequential execution.
/// This limits threads. Native counts and modular fills may use SIMD on one CPU.
/// Nested limits take the minimum. The limit does not follow new threads
/// or a future returned by the closure. Unwinding restores the prior limit.
pub fn with_array_parallelism<T>(limit: NonZeroUsize, f: impl FnOnce() -> T) -> T {
	struct Restore(usize);
	impl Drop for Restore {
		fn drop(&mut self) {
			LIMIT.set(self.0);
		}
	}
	let _restore = Restore(LIMIT.get());
	LIMIT.set(LIMIT.get().min(limit.get()));
	f()
}

pub(crate) fn large(n: usize) -> bool {
	#[cfg(test)]
	if testing::settings().force {
		return n > 0;
	}
	n >= THRESHOLD
}

pub(crate) struct Lease<'a> {
	free: &'a AtomicUsize,
	count: usize,
}

impl<'a> Lease<'a> {
	fn take(free: &'a AtomicUsize, wanted: usize) -> Self {
		let mut old = free.load(Relaxed);
		while let Err(actual) =
			free.compare_exchange_weak(old, old.saturating_sub(wanted), Relaxed, Relaxed)
		{
			old = actual;
		}
		Self {
			free,
			count: old.min(wanted),
		}
	}

	pub(crate) fn failed(&mut self) {
		self.count -= 1;
		self.free.fetch_add(1, Relaxed);
	}
}

impl Drop for Lease<'_> {
	fn drop(&mut self) {
		self.free.fetch_add(self.count, Relaxed);
	}
}

pub(crate) fn layout(chunks: usize) -> (usize, usize) {
	let group = chunks.div_ceil(MAX_GROUPS).next_power_of_two().max(8);
	(group, chunks.div_ceil(group))
}

// A full group is an aligned subtree. The last group may be a single
// partial chunk. Merge the groups just as the serial tree merges chunks.
fn merge(groups: &[f64]) -> f64 {
	let mut tree = [0.0; MAX_GROUPS.ilog2() as usize + 1];
	for (index, &v) in groups.iter().enumerate() {
		let level = index.trailing_ones() as usize;
		tree[level] = tree[..level].iter().fold(v, |right, left| left + right);
	}
	let mut count = groups.len();
	let mut right = None;
	while count != 0 {
		let left = tree[count.trailing_zeros() as usize];
		right = Some(right.map_or(left, |r| left + r));
		count &= count - 1;
	}
	right.expect("nonempty group list")
}

type Eval<'a> = dyn Fn(usize, usize) -> f64 + Sync + 'a;
#[derive(Clone, Copy)]
struct Input<'a> {
	mapped: Option<&'a Eval<'a>>,
	x: &'a [f64],
	y: Option<&'a [f64]>,
	size: usize,
}

impl Input<'_> {
	fn compute(self, index: usize) -> f64 {
		let start = index * self.size;
		let end = (start + self.size).min(self.x.len());
		if let Some(f) = self.mapped {
			return f(start, end);
		}
		let mut quota = end - start;
		reduce(
			&self.x[start..end],
			self.y.map(|y| &y[start..end]),
			&mut quota,
		)
		.expect("full group")
	}
}

type Queue<'a> = Mutex<core::iter::Enumerate<core::slice::IterMut<'a, f64>>>;

struct Work<'a> {
	input: Input<'a>,
	queue: Queue<'a>,
	aborted: AtomicBool,
	#[cfg(test)]
	settings: testing::Settings,
}

impl Work<'_> {
	fn run(&self, (first, slot): (usize, &mut f64)) -> usize {
		let result = catch_unwind(AssertUnwindSafe(|| {
			#[cfg(test)]
			self.settings.enter(first);
			*slot = self.input.compute(first);
			let mut done = 1;
			loop {
				let item = {
					let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
					if self.aborted.load(Relaxed) {
						break;
					}
					queue.next()
				};
				let Some((index, slot)) = item else { break };
				*slot = self.input.compute(index);
				done += 1;
			}
			done
		}));
		result.unwrap_or_else(|_| {
			self.aborted.store(true, Relaxed);
			0
		})
	}
}

fn schedule(
	input: Input<'_>,
	outputs: &mut [f64],
	lease: &mut Lease<'_>,
) -> Result<(), &'static str> {
	fn shared<T: Send + Sync>() {}
	shared::<Input<'_>>();
	shared::<Queue<'_>>();
	shared::<(usize, &mut f64)>();
	let mut slots = outputs.iter_mut().enumerate();
	let caller = slots.next().unwrap();
	let helpers = lease.count;
	let mut prefix =
		core::array::from_fn::<_, { WIDTH - 1 }, _>(
			|i| if i < helpers { slots.next() } else { None },
		);
	let work = Work {
		input,
		queue: Mutex::new(slots),
		aborted: AtomicBool::new(false),
		#[cfg(test)]
		settings: testing::settings(),
	};
	let mut failed = [false; WIDTH - 1];
	let mut counts = [0; WIDTH];
	thread::scope(|scope| {
		let mut handles = [const { None }; WIDTH - 1];
		for (i, first) in prefix.iter_mut().take(helpers).enumerate() {
			let first = first.take().unwrap();
			#[cfg(test)]
			if work.settings.fail(i + 1) {
				failed[i] = true;
				lease.failed();
				continue;
			}
			let work = &work;
			match thread::Builder::new().spawn_scoped(scope, move || work.run(first)) {
				Ok(handle) => handles[i] = Some(handle),
				Err(_) => {
					failed[i] = true;
					lease.failed();
				}
			}
		}
		counts[0] = work.run(caller);
		for (i, handle) in handles.into_iter().enumerate() {
			if let Some(handle) = handle {
				counts[i + 1] = handle.join().unwrap_or_default();
				if counts[i + 1] == 0 {
					work.aborted.store(true, Relaxed);
				}
			}
		}
	});
	if work.aborted.load(Relaxed) {
		return Err(FAILURE);
	}
	for (i, missing) in failed.into_iter().enumerate() {
		if missing {
			outputs[i + 1] = input.compute(i + 1);
			counts[0] += 1;
		}
	}
	#[cfg(test)]
	testing::record(counts);
	Ok(())
}

#[inline(never)]
pub(super) fn attempt(x: &[f64], y: Option<&[f64]>) -> Result<Option<f64>, &'static str> {
	mapped(x, y, None)
}
pub(crate) fn mapped(
	x: &[f64],
	y: Option<&[f64]>,
	mapped: Option<&Eval<'_>>,
) -> Result<Option<f64>, &'static str> {
	let (group, units) = layout(x.len().div_ceil(CHUNK));
	let Some(mut lease) = acquire(units) else {
		return Ok(None);
	};
	#[cfg(test)]
	if testing::settings().refuse {
		return Ok(None);
	}
	let mut outputs = std::vec::Vec::new();
	if outputs.try_reserve_exact(units).is_err() {
		return Ok(None);
	}
	outputs.resize(units, 0.0);
	let input = Input {
		mapped,
		x,
		y,
		size: group * CHUNK,
	};
	catch_unwind(AssertUnwindSafe(|| {
		schedule(input, &mut outputs, &mut lease)
	}))
	.map_err(|_| FAILURE)??;
	Ok(Some(merge(&outputs)))
}

#[cfg(test)]
pub(crate) mod testing;

pub(crate) fn acquire(units: usize) -> Option<Lease<'static>> {
	let cap = LIMIT.get().min(units);
	if cap <= 1 {
		return None;
	}
	#[cfg(test)]
	let (available, free) = testing::discover();
	#[cfg(not(test))]
	let (available, free) = (
		thread::available_parallelism().map_or(1, NonZeroUsize::get),
		&FREE,
	);
	if available <= 1 {
		return None;
	}
	let lease = Lease::take(free, cap.min(available) - 1);
	if lease.count == 0 {
		return None;
	}
	Some(lease)
}
impl Lease<'_> {
	#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
	pub(crate) fn helpers(&self) -> usize {
		self.count
	}
}
