use super::*;
use crate::execution::region::abi::ExitRecord;
use crate::packed_array::reduce::parallel::{
	acquire,
	testing::{self, Settings},
};
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
fn output(n: i64) -> Output {
	let mut buf = [0; crate::execution::region::MAX_REGION_CELLS];
	buf[0] = n;
	Output {
		buf,
		record: ExitRecord::new(0),
	}
}
#[test]
fn count_workers_join_after_spawn_failure() {
	static FREE: AtomicUsize = AtomicUsize::new(7);
	let (_, hit, total) = run(9, 4, None, 0, |lo, _| Some(output(i64::from(lo == 0)))).unwrap();
	assert_eq!(total, 1);
	assert_eq!(hit.unwrap().buf[0], 1);
	for failures in [0, 2] {
		testing::using(
			Settings {
				free: Some(&FREE),
				width: Some(2),
				failures,
				..Settings::default()
			},
			|| {
				let mut lease = acquire(4).unwrap();
				let (mut end, hit, total) = run(13, 4, Some(&mut lease), 0, |lo, hi| {
					let mut frame = output(if lo == 0 { (hi - lo) as i64 } else { 0 });
					if lo == 0 {
						frame.record.written = 7;
						frame.record.bools = 2;
						frame.record.units = 4;
						frame.buf[1] = 1;
					}
					Some(frame)
				})
				.unwrap();
				assert_eq!(total, 4);
				end.copy_mask(&hit.unwrap(), 7);
				assert_eq!(
					(
						end.record.written,
						end.record.bools,
						end.record.units,
						end.buf[1]
					),
					(7, 2, 4, 1)
				);
				assert_eq!(testing::active(), if failures == 0 { 2 } else { 1 });
				let (end, hit, total) =
					run(13, 4, Some(&mut lease), 0, |_, _| Some(output(0))).unwrap();
				assert!(hit.is_none() && total == 0 && end.record.written == 0);
			},
		);
		assert_eq!(FREE.load(Relaxed), 7);
	}
}
#[test]
#[cfg(not(miri))]
fn counts_share_the_worker_budget() {
	use crate::packed_array::reduce::{dispatch, parallel::with_array_parallelism};
	use core::num::NonZeroUsize;
	use std::{boxed::Box, sync::Barrier, vec};
	static AVAILABLE: AtomicUsize = AtomicUsize::new(7);
	let s = Settings {
		width: Some(8),
		free: Some(&AVAILABLE),
		..Settings::default()
	};
	let counter = || {
		if let Some(mut lease) = acquire(12) {
			let (_, _, total) = super::run(34, 3, Some(&mut lease), 0, |lo, hi| {
				Some(output((hi - lo) as i64))
			})
			.unwrap();
			assert_eq!(total, 34);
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
							counter()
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
		let third = testing::using(s, counter);
		a.wait();
		b.wait();
		assert_eq!((free, held, third), (3, 0, 1));
		assert_eq!((first.join().unwrap(), second.join().unwrap()), (5, 4));
		assert_eq!(AVAILABLE.load(Relaxed), 7);
	}
	let run = || testing::using(s, counter);
	assert_eq!(run(), 8);
	let err = with_array_parallelism(NonZeroUsize::new(3).unwrap(), || {
		assert_eq!(run(), 3);
		with_array_parallelism(NonZeroUsize::new(6).unwrap(), || assert_eq!(run(), 3));
		with_array_parallelism(NonZeroUsize::MIN, || {
			assert_eq!(run(), 1);
			assert_eq!(testing::checks(), 0);
			assert_eq!(
				thread::spawn(move || testing::using(s, counter))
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
			counter
		),
		1
	);
}

#[test]
#[cfg(all(not(miri), panic = "unwind"))]
fn last_hit_follows_source_order() {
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
			let (end, hit, total) = super::run(5, 3, Some(&mut lease), 0, |lo, _| {
				barrier.wait();
				Some(output(if lo == 0 { 1 } else { 2 }))
			})
			.unwrap();
			assert_eq!((end.buf[0], hit.unwrap().buf[0], total), (2, 2, 3));
		},
	);
}
