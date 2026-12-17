//! Precompiled modular fills. The CPU capability is private to this module.
mod proof;
#[cfg(not(miri))]
use core::arch::x86_64::*;
pub(crate) use proof::{prove, Proof};

#[derive(Clone, Copy)]
pub(crate) struct Params {
	step: u32,
	mask: u32,
	scale: f64,
	bias: f64,
}
impl Params {
	#[inline(always)]
	fn at(self, row: usize) -> f64 {
		let residue = (row as u32).wrapping_mul(self.step) & self.mask;
		f64::from(residue) * self.scale - self.bias
	}
}

#[derive(Clone, Copy)]
pub(crate) struct Kernel(bool);

#[inline(never)]
pub(crate) fn select(portable: bool) -> Kernel {
	#[cfg(miri)]
	let available = false;
	#[cfg(not(miri))]
	let available = std::is_x86_feature_detected!("avx2");
	Kernel(!portable && available)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Completed {
	pub(crate) start: usize,
	pub(crate) rows: [usize; 2],
	pub(crate) avx2: bool,
}
impl Kernel {
	pub(crate) fn avx2(self) -> bool {
		self.0
	}
}

#[inline(never)]
pub(crate) fn dispatch(
	kernel: Kernel,
	[a, b]: [Params; 2],
	start: usize,
	x: &mut [f64],
	y: Option<&mut [f64]>,
) -> Option<Completed> {
	let len = x.len();
	if len == 0 || start.checked_add(len).is_none() || y.as_ref().is_some_and(|v| v.len() != len) {
		return None;
	}
	let second = if y.is_some() { len } else { 0 };
	match y {
		#[cfg(not(miri))]
		Some(y) if kernel.0 => {
			// SAFETY: select established AVX2. Both unique, live slices have identical lengths.
			unsafe { avx2_pair(a, b, start, x, y) }
		}
		#[cfg(not(miri))]
		None if kernel.0 => {
			// SAFETY: select established AVX2. The unique slice spans all requested rows.
			unsafe { avx2_one(a, start, x) }
		}
		Some(y) => portable_pair(a, b, start, x, y),
		None => portable_one(a, start, x),
	}
	Some(Completed {
		start,
		rows: [len, second],
		avx2: kernel.0,
	})
}

#[inline(never)]
fn portable_one(a: Params, start: usize, x: &mut [f64]) {
	for (j, v) in x.iter_mut().enumerate() {
		*v = a.at(start + j);
	}
}
#[inline(never)]
fn portable_pair(a: Params, b: Params, start: usize, x: &mut [f64], y: &mut [f64]) {
	for (j, (v, w)) in x.iter_mut().zip(y).enumerate() {
		*v = a.at(start + j);
		*w = b.at(start + j);
	}
}

// Only the low 31 bits can survive the mask. Advancing in Z/(2^32)
// preserves them even when the exact checked product exceeds i32::MAX.
#[cfg(not(miri))]
macro_rules! avx_fill {
	($p:ident, $out:ident, $start:ident) => {{
		let n = $out.len();
		let seed = |offset: u32| ($start as u32).wrapping_add(offset).wrapping_mul($p.step) as i32;
		let mut lane = _mm_setr_epi32(seed(0), seed(1), seed(2), seed(3));
		let mut j = 0;
		while n - j >= 4 {
			let low = _mm_and_si128(lane, _mm_set1_epi32($p.mask as i32));
			let scaled = _mm256_mul_pd(_mm256_cvtepi32_pd(low), _mm256_set1_pd($p.scale));
			let result = _mm256_sub_pd(scaled, _mm256_set1_pd($p.bias));
			// SAFETY: the AVX2 leaf owns this exclusive slice and j..j+4
			// is within it. The unaligned store requires no extra alignment.
			unsafe { _mm256_storeu_pd($out.as_mut_ptr().add(j), result) };
			lane = _mm_add_epi32(lane, _mm_set1_epi32($p.step.wrapping_mul(4) as i32));
			j += 4;
		}
		// Make the three-row bound visible to the vectorizer.
		for k in 0..(n & 3) {
			$out[j + k] = $p.at($start + j + k);
		}
	}};
}

#[cfg(not(miri))]
#[inline(never)]
#[target_feature(enable = "avx2")]
unsafe fn avx2_one(a: Params, start: usize, x: &mut [f64]) {
	avx_fill!(a, x, start);
}

#[cfg(not(miri))]
#[inline(never)]
#[target_feature(enable = "avx2")]
unsafe fn avx2_pair(a: Params, b: Params, start: usize, x: &mut [f64], y: &mut [f64]) {
	// One stream at a time avoids interleaving line-split stores. Both
	// exclusive slices belong to this job and start at the same global row.
	avx_fill!(a, x, start);
	#[cfg(test)]
	if BETWEEN.get() {
		std::panic!("between fill destinations");
	}
	avx_fill!(b, y, start);
}

#[cfg(all(test, not(miri)))]
std::thread_local! {
	static BETWEEN: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

#[cfg(all(test, not(miri)))]
pub(crate) fn fail_between<T>(run: impl FnOnce() -> T) -> T {
	struct Restore(bool);
	impl Drop for Restore {
		fn drop(&mut self) {
			BETWEEN.set(self.0);
		}
	}
	let _guard = Restore(BETWEEN.replace(true));
	run()
}

#[cfg(test)]
pub(crate) fn samples() -> (Params, Params) {
	(
		Params {
			step: 1000003,
			mask: 0x7fffffff,
			scale: 0.1,
			bias: 0.3,
		},
		Params {
			step: 11,
			mask: 63,
			scale: -0.,
			bias: 0.,
		},
	)
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn fill_kernel_slices() {
		for portable in [true, false] {
			let kernel = select(portable);
			if cfg!(miri) || portable {
				assert!(!kernel.avx2());
			}
			for offset in 0..4 {
				for n in [
					0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 15, 16, 17, 31, 32, 33, 2149, 16383, 16384, 16385,
				] {
					if cfg!(miri) && !matches!(n, 3..=5) {
						continue;
					}
					for pair in [false, true] {
						let (a, b) = samples();
						let mut x = std::vec![9.;n+8];
						let mut y = std::vec![9.;n+8];
						let dst = |x: &[f64]| (offset + 4 - (x.as_ptr() as usize / 8) % 4) % 4;
						let i = dst(&x);
						let j = dst(&y);
						let start = 2147;
						let done = dispatch(
							kernel,
							[a, b],
							start,
							&mut x[i..i + n],
							pair.then_some(&mut y[j..j + n]),
						);
						assert_eq!(done.is_some(), n != 0);
						for (arr, base, p, used) in [(&x, i, a, true), (&y, j, b, pair)] {
							for (k, &v) in arr.iter().enumerate() {
								let expected = if used && (base..base + n).contains(&k) {
									let residue = ((start + k - base) as u64 * u64::from(p.step))
										% (u64::from(p.mask) + 1);
									residue as f64 * p.scale - p.bias
								} else {
									9.
								};
								assert_eq!(v.to_bits(), expected.to_bits());
							}
						}
					}
				}
			}
		}
	}

	#[cfg(not(miri))]
	#[test]
	fn paired_fill_slice_offsets() {
		let (a, _) = samples();
		let b = Params {
			step: 11,
			mask: 31,
			scale: -0.5,
			bias: 8.0,
		};
		let guard_x = f64::from_bits(0x7ff8_0000_0000_0051);
		let guard_y = f64::from_bits(0x7ff8_0000_0000_0052);
		// At least one untouched element before and after each view.
		let skip = |v: &[f64], offset: usize| 1 + (offset + 3 - (v.as_ptr().addr() / 8) % 4) % 4;
		for kernel in [select(true), select(false)] {
			for n in (1..=9).chain(16_383..=16_387) {
				let mut x = std::vec![guard_x; n+8];
				let mut y = std::vec![guard_y; n+8];
				for u in 0..4 {
					for v in 0..4 {
						let i = skip(&x, u);
						let j = skip(&y, v);
						assert_eq!(x[i..].as_ptr().addr() % 32, 8 * u);
						assert_eq!(y[j..].as_ptr().addr() % 32, 8 * v);
						for (start, params) in [(2147, [a, b]), (16_383, [b, a])] {
							x.fill(guard_x);
							y.fill(guard_y);
							let done = dispatch(
								kernel,
								params,
								start,
								&mut x[i..i + n],
								Some(&mut y[j..j + n]),
							)
							.unwrap();
							assert_eq!(done.start, start);
							assert_eq!(done.rows, [n, n]);
							assert_eq!(done.avx2, kernel.avx2());
							for (arr, base, p, guard) in
								[(&x, i, params[0], guard_x), (&y, j, params[1], guard_y)]
							{
								for (k, actual) in arr.iter().enumerate() {
									let expected = if (base..base + n).contains(&k) {
										let product = (start + k - base) as u64 * u64::from(p.step);
										let residue = product % (1 + u64::from(p.mask));
										residue as f64 * p.scale - p.bias
									} else {
										guard
									};
									assert_eq!(actual.to_bits(), expected.to_bits());
								}
							}
						}
					}
				}
			}
			for (nx, ny) in [(7, 8), (8, 7)] {
				let mut x = [guard_x; 8];
				let mut y = [guard_y; 8];
				assert!(dispatch(kernel, [a, b], 2147, &mut x[..nx], Some(&mut y[..ny])).is_none());
				assert!(x.iter().all(|f| f.to_bits() == guard_x.to_bits()));
				assert!(y.iter().all(|f| f.to_bits() == guard_y.to_bits()));
			}
		}
	}

	#[cfg(not(miri))]
	#[test]
	fn paired_fill_unwind_preserves_second_slice() {
		use std::panic::{catch_unwind, AssertUnwindSafe};
		let kernel = select(false);
		if !kernel.avx2() {
			return;
		}
		let (a, b) = samples();
		let mut x = [-1.; 13];
		let mut y = [-2.; 15];
		let result = catch_unwind(AssertUnwindSafe(|| {
			fail_between(|| dispatch(kernel, [a, b], 2147, &mut x[1..12], Some(&mut y[2..13])))
		}));
		let Err(payload) = result else {
			std::panic!("pair completed")
		};
		assert_eq!(
			payload.downcast_ref::<&str>(),
			Some(&"between fill destinations")
		);
		assert!(!BETWEEN.get());
		assert_eq!((x[0], x[12]), (-1., -1.));
		for (i, actual) in x[1..12].iter().enumerate() {
			assert_eq!(actual.to_bits(), a.at(2147 + i).to_bits());
		}
		assert_eq!(y, [-2.; 15]);
	}
}
