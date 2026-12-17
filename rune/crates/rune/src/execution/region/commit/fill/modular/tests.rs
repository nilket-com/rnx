use super::*;
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use parallel::testing::{self, Settings};

#[test]
fn fill_queue_covers_tail_rows_after_spawn_failure() {
	static FREE: AtomicUsize = AtomicUsize::new(7);
	LOWER.set(true);
	for width in [7, 16384] {
		for workers in 1..=8 {
			if cfg!(miri) && (width != 7 || workers != 3) {
				continue;
			}
			for pair in [false, true] {
				let n = width * 9 + 3;
				for failed in [false, true] {
					let settings = Settings {
						width: Some(workers),
						free: Some(&FREE),
						failures: if failed { 2 } else { 0 },
						..Settings::default()
					};
					testing::using(settings, || {
						let (a, b) = fill_kernel::samples();
						let jobs = Jobs {
							params: [a, b],
							n,
							width,
							kernel: fill_kernel::select(true),
							fault: 0,
						};
						let mut x = std::vec![-1.;n];
						let mut y = std::vec![-1.;n];
						jobs.execute(&mut x, pair.then_some(&mut y)).unwrap();
						for (i, (&v, &w)) in x.iter().zip(&y).enumerate() {
							let expected = ((i as u64 * 1000003) % (1 << 31)) as f64 * 0.1 - 0.3;
							assert_eq!(v.to_bits(), expected.to_bits());
							assert_eq!(w.to_bits(), if pair { -0.0f64 } else { -1.0f64 }.to_bits());
						}
						assert_eq!(
							testing::active(),
							workers - usize::from(workers > 1 && failed)
						);
						assert_eq!(FREE.load(Relaxed), 7);
					});
				}
			}
		}
	}
	LOWER.set(false);
}

#[test]
#[cfg(not(miri))]
fn fills_respect_worker_limits() {
	use core::num::NonZeroUsize;
	use parallel::with_array_parallelism;
	static FREE: AtomicUsize = AtomicUsize::new(7);
	let s = Settings {
		width: Some(8),
		free: Some(&FREE),
		..Settings::default()
	};
	let (a, b) = fill_kernel::samples();
	let j = Jobs {
		params: [a, b],
		n: 65,
		width: 7,
		kernel: fill_kernel::select(true),
		fault: 0,
	};
	let serial = || {
		testing::reset();
		let mut x = [-1.; 65];
		j.execute(&mut x, None).unwrap();
		assert_eq!(testing::active(), 1);
		assert!(x.iter().all(|&v| v != -1.));
	};
	testing::using(s, || {
		serial();
		assert_eq!(testing::checks(), 0);
		LOWER.set(true);
		with_array_parallelism(NonZeroUsize::MIN, || {
			with_array_parallelism(NonZeroUsize::new(8).unwrap(), serial)
		});
		assert_eq!(testing::checks(), 0);
		// Hold all seven slots from a concurrent reduction.
		static HOLD: std::sync::Barrier = std::sync::Barrier::new(2);
		std::thread::scope(|scope| {
			let handle = scope.spawn(|| {
				testing::using(
					Settings {
						force: true,
						pause: Some(&HOLD),
						..s
					},
					|| {
						let mut fuel = 1_048_576;
						crate::packed_array::reduce::dispatch(
							&std::vec![1.0;fuel],
							None,
							&mut fuel,
							true,
						)
						.unwrap()
					},
				)
			});
			HOLD.wait();
			let free = FREE.load(Relaxed);
			serial();
			HOLD.wait();
			assert_eq!(free, 0);
			assert!(handle.join().unwrap().is_some());
		});
		assert_eq!(FREE.load(Relaxed), 7);
		LOWER.set(false);
	});
}

#[test]
#[cfg(not(miri))]
fn fill_tiles_can_finish_out_of_order() {
	static FREE: AtomicUsize = AtomicUsize::new(7);
	for (n, width) in [(65usize, 7), (65537, 16384)] {
		let (a, b) = fill_kernel::samples();
		let mut x = std::vec![0.;n];
		let mut y = std::vec![1.;n];
		let mut order = std::vec![0;n.div_ceil(width)];
		let finish = AtomicUsize::new(0);
		testing::using(
			Settings {
				width: Some(2),
				free: Some(&FREE),
				..Settings::default()
			},
			|| {
				let mut lease = parallel::acquire(order.len()).unwrap();
				let (tx, rx) = std::sync::mpsc::channel();
				let rx = std::sync::Mutex::new(rx);
				let chunks = x.chunks_mut(width).zip(y.chunks_mut(width)).zip(&mut order);
				let kernel = fill_kernel::select(false);
				writers::schedule::jobs(
					n,
					width,
					Some(&mut lease),
					chunks,
					|lo, ((xs, ys), position)| {
						if lo == 0 {
							rx.lock()
								.unwrap()
								.recv_timeout(std::time::Duration::from_secs(30))
								.unwrap();
						}
						let done = fill_kernel::dispatch(kernel, [a, b], lo, xs, Some(ys)).unwrap();
						assert_eq!(done.rows, [xs.len(); 2]);
						*position = finish.fetch_add(1, Relaxed) + 1;
						if lo == width {
							tx.send(()).unwrap();
						}
						Ok((lo + xs.len() == n).then_some(()))
					},
				)
				.unwrap();
			},
		);
		assert!(order[0] > order[1]);
		order.sort_unstable();
		assert!(order.iter().enumerate().all(|(i, &v)| v == i + 1));
		assert_eq!(FREE.load(Relaxed), 7);
	}
}
