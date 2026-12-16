//! Fixed predicates over complete blocks of eight, then a scalar tail.
use crate::experimental_core::array_iter::Comparison;
use crate::packed_array::reduce::finish;
#[cfg(not(miri))]
use core::arch::x86_64::*;

#[derive(Clone, Copy)]
pub(crate) struct Kernel {
	op: Comparison,
	avx: bool,
}

#[inline(never)]
pub(crate) fn select(op: Comparison, reverse: bool, portable: bool) -> Kernel {
	let op = if reverse {
		match op {
			Comparison::Lt => Comparison::Gt,
			Comparison::Le => Comparison::Ge,
			Comparison::Gt => Comparison::Lt,
			Comparison::Ge => Comparison::Le,
			Comparison::Eq | Comparison::Ne => op,
		}
	} else {
		op
	};
	#[cfg(miri)]
	let available = false;
	#[cfg(not(miri))]
	let available = std::is_x86_feature_detected!("avx2");
	Kernel {
		op,
		avx: available && !portable,
	}
}

macro_rules! leaves {
	($plain:ident, $wide:ident, $pred:ident, $cmp:tt) => {
		#[inline(never)]
		fn $plain(x: &[f64], t: f64) -> (f64, bool) {
			let (blocks, tail) = x.as_chunks::<8>();
			let mut lanes = [-0.; 8];
			let mut flags = [false; 8];
			for block in blocks {
				for j in 0..8 {
					let v = block[j];
					let keep = v $cmp t;
					flags[j] |= keep;
					lanes[j] += if keep { v } else { -0. };
				}
			}
			let mut any = flags.into_iter().fold(false, |a, b| a | b);
			for (lane, &v) in lanes.iter_mut().zip(tail) {
				let keep = v $cmp t;
				any |= keep;
				*lane += if keep { v } else { -0. };
			}
			(finish(lanes), any)
		}
		#[cfg(not(miri))]
		#[inline(never)]
		#[target_feature(enable = "avx2")]
		unsafe fn $wide(x: &[f64], t: f64) -> (f64, bool) {
			let (blocks, tail) = x.as_chunks::<8>();
			let threshold = _mm256_set1_pd(t);
			let negative = _mm256_set1_pd(-0.);
			let mut accum = [negative; 2];
			let mut masks = [_mm256_setzero_pd(); 2];
			for block in blocks {
				for j in 0..2 {
					// SAFETY: each half contains four initialized doubles. No alignment required.
					let v = unsafe { _mm256_loadu_pd(block.as_ptr().add(4 * j)) };
					let m = _mm256_cmp_pd::<$pred>(v, threshold);
					masks[j] = _mm256_or_pd(masks[j], m);
					accum[j] = _mm256_add_pd(accum[j], _mm256_blendv_pd(negative, v, m));
				}
			}
			let mut lanes = [-0.; 8];
			for (j, v) in accum.into_iter().enumerate() {
				// SAFETY: the two disjoint four-element stores exactly fill lanes.
				unsafe { _mm256_storeu_pd(lanes.as_mut_ptr().add(4 * j), v) };
			}
			let mut any = _mm256_movemask_pd(_mm256_or_pd(masks[0], masks[1])) != 0;
			for (lane, &v) in lanes.iter_mut().zip(tail) {
				let keep = v $cmp t;
				any |= keep;
				*lane += if keep { v } else { -0. };
			}
			(finish(lanes), any)
		}
	};
}

leaves!(plain_lt, wide_lt, _CMP_LT_OQ, <);
leaves!(plain_le, wide_le, _CMP_LE_OQ, <=);
leaves!(plain_gt, wide_gt, _CMP_GT_OQ, >);
leaves!(plain_ge, wide_ge, _CMP_GE_OQ, >=);
leaves!(plain_eq, wide_eq, _CMP_EQ_OQ, ==);
leaves!(plain_ne, wide_ne, _CMP_NEQ_UQ, !=);

#[inline(never)]
pub(crate) fn dispatch(k: Kernel, x: &[f64], t: f64) -> (f64, bool) {
	#[cfg(not(miri))]
	if k.avx {
		// SAFETY: only select can construct the private AVX2 capability.
		return unsafe {
			match k.op {
				Comparison::Lt => wide_lt(x, t),
				Comparison::Le => wide_le(x, t),
				Comparison::Gt => wide_gt(x, t),
				Comparison::Ge => wide_ge(x, t),
				Comparison::Eq => wide_eq(x, t),
				Comparison::Ne => wide_ne(x, t),
			}
		};
	}
	match k.op {
		Comparison::Lt => plain_lt(x, t),
		Comparison::Le => plain_le(x, t),
		Comparison::Gt => plain_gt(x, t),
		Comparison::Ge => plain_ge(x, t),
		Comparison::Eq => plain_eq(x, t),
		Comparison::Ne => plain_ne(x, t),
	}
}

#[cfg(all(test, not(miri)))]
mod tests;
