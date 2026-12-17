use super::*;
use std::sync::Barrier;
#[derive(Clone, Copy, Default)]
pub(crate) struct Settings {
	pub(crate) force: bool,
	pub(crate) width: Option<usize>,
	pub(crate) panic: u8,
	pub(crate) failures: u8,
	pub(crate) refuse: bool,
	pub(crate) free: Option<&'static AtomicUsize>,
	pub(crate) pause: Option<&'static Barrier>,
}
impl Settings {
	fn bit(mask: u8, i: usize) -> bool {
		mask & (1 << i) != 0
	}
	pub(crate) fn fail(self, i: usize) -> bool {
		Self::bit(self.failures, i)
	}
	pub(crate) fn enter(self, i: usize) {
		if i == 0 {
			if let Some(b) = self.pause {
				b.wait();
				b.wait();
			}
		}
		assert!(!Self::bit(self.panic, i), "injected panic");
	}
}
std::thread_local! {
	static SETTINGS:Cell<Settings>=Cell::new(Settings::default());
	static COUNTS:Cell<[usize;8]>=const{Cell::new([0;8])};
	static CHECKS:Cell<usize>=const{Cell::new(0)};
}
pub(crate) fn settings() -> Settings {
	SETTINGS.get()
}
pub(super) fn discover() -> (usize, &'static AtomicUsize) {
	CHECKS.set(CHECKS.get() + 1);
	let s = settings();
	(
		s.width
			.unwrap_or_else(|| thread::available_parallelism().map_or(1, NonZeroUsize::get)),
		s.free.unwrap_or(&FREE),
	)
}
pub(crate) fn record(counts: [usize; 8]) {
	COUNTS.set(counts)
}
pub(crate) fn reset() {
	COUNTS.set([0; 8]);
	CHECKS.set(0);
}
pub(crate) fn checks() -> usize {
	CHECKS.get()
}
pub(crate) fn active() -> usize {
	COUNTS.get().iter().filter(|&&n| n > 0).count().max(1)
}
pub(crate) fn using<T>(s: Settings, f: impl FnOnce() -> T) -> T {
	struct Guard(Settings);
	impl Drop for Guard {
		fn drop(&mut self) {
			SETTINGS.set(self.0);
		}
	}
	let _guard = Guard(SETTINGS.replace(s));
	reset();
	f()
}

use super::super::dispatch;
use std::boxed::Box;
use std::vec;
use std::vec::Vec;

fn check(s: Settings, n: usize, expected: usize) {
	let x = vec![1.25; n];
	using(s, || {
		for y in [None, Some(x.as_slice())] {
			reset();
			let mut fuel = n;
			let expected_value = reduce(&x, y, &mut n.clone()).unwrap();
			assert_eq!(dispatch(&x, y, &mut fuel, true), Ok(Some(expected_value)));
			assert_eq!(fuel, 0);
			assert_eq!(active(), expected);
			if checks() > 0 && COUNTS.get()[0] > 0 {
				assert_eq!(COUNTS.get().iter().sum::<usize>(), n.div_ceil(32768));
			}
		}
	});
	assert!(x.iter().all(|v| *v == 1.25));
}

#[test]
fn reduction_workers_join_and_release_slots() {
	static AVAILABLE: AtomicUsize = AtomicUsize::new(7);
	let s = Settings {
		force: true,
		width: Some(2),
		free: Some(&AVAILABLE),
		..Settings::default()
	};
	check(s, 32769, 2);
	check(Settings { failures: 2, ..s }, 32769, 1);
	assert_eq!(AVAILABLE.load(Relaxed), 7);
}

#[test]
#[cfg(not(miri))]
fn reductions_fall_back_when_workers_are_unavailable() {
	static AVAILABLE: AtomicUsize = AtomicUsize::new(7);
	let s = Settings {
		width: Some(8),
		free: Some(&AVAILABLE),
		..Settings::default()
	};
	for failures in [2, 16, 128, 254] {
		check(
			Settings { failures, ..s },
			THRESHOLD,
			if failures == 254 { 1 } else { 7 },
		);
		assert_eq!(AVAILABLE.load(Relaxed), 7);
	}
	check(
		Settings {
			width: Some(0),
			..s
		},
		THRESHOLD,
		1,
	);
	check(Settings { refuse: true, ..s }, THRESHOLD, 1);
	assert_eq!(AVAILABLE.load(Relaxed), 7);
	for n in [0, 1_000_000, THRESHOLD - 1, THRESHOLD, THRESHOLD + 1] {
		check(s, n, if n < THRESHOLD { 1 } else { 8 });
		assert_eq!(checks(), usize::from(n >= THRESHOLD));
	}
	with_array_parallelism(NonZeroUsize::MIN, || {
		check(s, THRESHOLD, 1);
		assert_eq!(checks(), 0);
		assert_eq!(thread::spawn(|| LIMIT.get()).join().unwrap(), 8);
	});
	#[cfg(panic = "unwind")]
	{
		let _ = catch_unwind(|| with_array_parallelism(NonZeroUsize::MIN, || panic!("restore")));
		assert_eq!(LIMIT.get(), 8);
	}
}

#[test]
fn grouped_merge_preserves_the_reduction_tree() {
	for (c, expected) in [
		(32768, (8, 4096)),
		(32769, (16, 2049)),
		(65536, (16, 4096)),
		(65537, (32, 2049)),
	] {
		assert_eq!(layout(c), expected);
	}
	let mut edge = 32768usize;
	while edge <= (isize::MAX as usize / 8) / CHUNK {
		for c in edge - 1..=edge + 1 {
			let (g, u) = layout(c);
			assert!(g.is_power_of_two() && u <= MAX_GROUPS && (u - 1) * g < c && c <= u * g);
			assert!(g.checked_mul(u).unwrap().checked_mul(CHUNK).is_some());
		}
		edge *= 2;
	}
	fn reference(x: &[f64]) -> f64 {
		if x.len() == 1 {
			return x[0];
		}
		let (l, r) = x.split_at(1 << (x.len() - 1).ilog2());
		reference(l) + reference(r)
	}
	for c in (1..=257).chain(32767..=32770).chain(65535..=65538) {
		let (g, _) = layout(c);
		let mut v = vec![-0.0; c];
		for (i, group) in v.chunks_mut(g).enumerate() {
			group[0] = [1e16, 1., -1e16, 1.][i % 4];
		}
		let groups: Vec<_> = v.chunks(g).map(reference).collect();
		assert_eq!(merge(&groups).to_bits(), reference(&v).to_bits());
		if groups.len() == 4 {
			assert_ne!(groups.iter().sum::<f64>(), merge(&groups));
		}
	}
}

#[test]
#[cfg(not(miri))]
fn concurrent_reductions_share_worker_slots() {
	static AVAILABLE: AtomicUsize = AtomicUsize::new(7);
	let a: &'static Barrier = Box::leak(Box::new(Barrier::new(2)));
	let b: &'static Barrier = Box::leak(Box::new(Barrier::new(2)));
	let s = Settings {
		width: Some(8),
		free: Some(&AVAILABLE),
		..Settings::default()
	};
	let call = |pause, width| {
		thread::spawn(move || {
			using(
				Settings {
					pause: Some(pause),
					width: Some(width),
					..s
				},
				|| {
					let x = vec![1.; THRESHOLD];
					assert_eq!(
						dispatch(&x, None, &mut x.len(), true),
						Ok(Some(THRESHOLD as f64))
					);
					active()
				},
			)
		})
	};
	let first = call(a, 5);
	a.wait();
	let left = AVAILABLE.load(Relaxed);
	let second = call(b, 8);
	b.wait();
	let remaining = AVAILABLE.load(Relaxed);
	check(s, THRESHOLD, 1);
	a.wait();
	b.wait();
	assert_eq!((left, remaining), (3, 0));
	assert_eq!((first.join().unwrap(), second.join().unwrap()), (5, 4));
	assert_eq!(AVAILABLE.load(Relaxed), 7);
}

#[test]
fn mapped_reductions_release_slots_on_failure() {
	static SLOTS: AtomicUsize = AtomicUsize::new(7);
	let x = vec![1.; 32769];
	for (width, failures, panic) in [
		(1, 0, 0),
		(2, 2, 0),
		(2, 0, 1),
		(2, 0, 2),
		(2, 0, 3),
		(2, 0, 0),
	] {
		using(
			Settings {
				width: Some(width),
				failures,
				panic,
				free: Some(&SLOTS),
				..Settings::default()
			},
			|| {
				if width == 1 {
					assert!(acquire(5).is_none());
				}
				let got = mapped(&x, None, Some(&|lo, hi| (hi - lo) as f64));
				assert_eq!(
					got,
					if width == 1 {
						Ok(None)
					} else if panic != 0 {
						Err(FAILURE)
					} else {
						Ok(Some(32769.))
					}
				);
			},
		);
		assert_eq!(SLOTS.load(Relaxed), 7);
	}
}
