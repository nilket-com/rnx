use super::*;
use crate::packed_array::reduce::parallel::{
	acquire,
	testing::{self, Settings},
};
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

#[test]
fn axpy_and_fused_workers_join_after_spawn_failure() {
	static FREE: AtomicUsize = AtomicUsize::new(7);
	for failures in [0, 2] {
		for fused in [false, true] {
			let mut z = [7.; 13];
			let x = [2.; 13];
			let y = &x;
			testing::using(
				Settings {
					free: Some(&FREE),
					width: Some(2),
					failures,
					..Settings::default()
				},
				|| {
					let mut lease = acquire(4).unwrap();
					let result = schedule(&mut z[..11], 3, &mut lease, |lo, dst| {
						for (i, a) in dst.iter_mut().enumerate() {
							let j = lo + i;
							*a = if fused {
								x[j] * y[j] + x[j]
							} else {
								*a + 0.5 * x[j]
							};
						}
						Ok((lo == 9).then_some(lo))
					});
					assert_eq!(result, Ok(9));
					assert_eq!(testing::active(), if failures == 0 { 2 } else { 1 });
				},
			);
			assert_eq!(FREE.load(Relaxed), 7);
			assert_eq!(z[..11], [if fused { 6. } else { 8. }; 11]);
			assert_eq!(z[11..], [7.; 2]);
		}
	}
}

#[test]
#[cfg(not(miri))]
fn writers_share_the_worker_budget() {
	use crate::packed_array::reduce::{dispatch, parallel::with_array_parallelism};
	use core::num::NonZeroUsize;
	use std::{boxed::Box, sync::Barrier, vec};
	static AVAILABLE: AtomicUsize = AtomicUsize::new(7);
	let s = Settings {
		width: Some(8),
		free: Some(&AVAILABLE),
		..Settings::default()
	};
	let writer = || {
		let mut dst = [0.; 34];
		if let Some(mut lease) = acquire(12) {
			assert_eq!(
				schedule(&mut dst, 3, &mut lease, |lo, a| {
					for v in a.iter_mut() {
						*v += 1.;
					}
					Ok((lo == 33).then_some(lo))
				}),
				Ok(33)
			);
			assert_eq!(dst, [1.; 34]);
		}
		testing::active()
	};
	for reduction_first in [false, true] {
		let a: &'static Barrier = Box::leak(Box::new(Barrier::new(2)));
		let b: &'static Barrier = Box::leak(Box::new(Barrier::new(2)));
		let call = |pause, width, reduce: bool| {
			thread::spawn(move || {
				testing::using(
					Settings {
						pause: Some(pause),
						width: Some(width),
						..s
					},
					|| {
						if reduce {
							let x = vec![1.; 1 << 20];
							assert_eq!(
								dispatch(&x, None, &mut x.len(), true),
								Ok(Some(x.len() as f64))
							);
							testing::active()
						} else {
							writer()
						}
					},
				)
			})
		};
		let first = call(a, 5, reduction_first);
		a.wait();
		let free = AVAILABLE.load(Relaxed);
		let second = call(b, 8, !reduction_first);
		b.wait();
		let held = AVAILABLE.load(Relaxed);
		let third = testing::using(s, writer);
		a.wait();
		b.wait();
		assert_eq!((free, held, third), (3, 0, 1));
		assert_eq!((first.join().unwrap(), second.join().unwrap()), (5, 4));
		assert_eq!(AVAILABLE.load(Relaxed), 7);
	}
	let run = || testing::using(s, writer);
	assert_eq!(run(), 8);
	let err = with_array_parallelism(NonZeroUsize::new(3).unwrap(), || {
		assert_eq!(run(), 3);
		with_array_parallelism(NonZeroUsize::new(6).unwrap(), || assert_eq!(run(), 3));
		with_array_parallelism(NonZeroUsize::MIN, || {
			assert_eq!(run(), 1);
			assert_eq!(testing::checks(), 0);
			assert_eq!(
				thread::spawn(move || testing::using(s, writer))
					.join()
					.unwrap(),
				8
			);
		});
		assert_eq!(run(), 3);
		Err::<(), _>(7)
	});
	assert_eq!(err, Err(7));
	#[cfg(panic = "unwind")]
	assert!(
		catch_unwind(|| with_array_parallelism(NonZeroUsize::MIN, || std::panic!("restore")))
			.is_err()
	);
	assert_eq!(run(), 8);
	assert_eq!(
		testing::using(
			Settings {
				width: Some(0),
				..s
			},
			writer
		),
		1
	);
}

#[test]
#[cfg(all(not(miri), panic = "unwind"))]
fn writer_errors_follow_source_order() {
	let mut state = Outcome::<usize>::default();
	let mut dst = [0.; 3];
	execute(&mut state, (1, &mut dst), 3, 27, &|_, _| Err(()));
	execute(&mut state, (8, &mut dst), 3, 27, &|_, _| {
		std::panic!("later tile")
	});
	assert_eq!(state.bad, Some((3, 6)));
	static AVAILABLE: AtomicUsize = AtomicUsize::new(7);
	testing::using(
		Settings {
			width: Some(2),
			free: Some(&AVAILABLE),
			..Settings::default()
		},
		|| {
			let mut lease = acquire(2).unwrap();
			let barrier = std::sync::Barrier::new(2);
			let mut z = [0.; 5];
			let last = schedule(&mut z, 3, &mut lease, |lo, x| {
				if lo == 0 {
					barrier.wait();
					x.fill(1.)
				} else {
					x.fill(2.);
					barrier.wait();
				}
				Ok((lo == 3).then_some(lo))
			});
			assert_eq!(last, Ok(3));
			assert_eq!(z, [1., 1., 1., 2., 2.]);
		},
	);
}

#[test]
fn independent_writers_join_after_spawn_failure() {
	static FREE: AtomicUsize = AtomicUsize::new(7);
	for failures in [0, 2] {
		for paired in [false, true] {
			let mut z = [41.; 15];
			let x = [2.; 13];
			let y = &x;
			testing::using(
				Settings {
					free: Some(&FREE),
					width: Some(2),
					failures,
					..Settings::default()
				},
				|| {
					let mut lease = acquire(5).unwrap();
					let last = schedule(&mut z[..13], 3, &mut lease, |lo, dst| {
						let end = lo + dst.len();
						let first = &x[lo..end];
						let second = paired.then(|| &y[lo..end]);
						for (i, v) in dst.iter_mut().enumerate() {
							assert_eq!(*v, 41.);
							let a = first[i];
							*v = if let Some(b) = second {
								a * b[i] + 0.5 * a - b[i]
							} else {
								-a + 0.25 / a
							};
						}
						Ok((end == 13).then_some((lo, dst.len())))
					});
					assert_eq!(last, Ok((12, 1)));
					assert_eq!(testing::active(), if failures == 0 { 2 } else { 1 });
				},
			);
			assert_eq!(FREE.load(Relaxed), 7);
			assert_eq!(z[..13], [if paired { 3. } else { -1.875 }; 13]);
			assert_eq!(z[13..], [41.; 2]);
		}
	}
}
