//! Runtime-selected count capability. Only this module constructs it.
use super::super::lower::counts::{Other, Predicate};
use crate::{execution::arithmetic::Binary, packed_array::NumericSlice};

#[derive(Clone, Copy)]
pub(crate) struct Kernel {
	float: bool,
	op: Binary,
	input: Input,
}

#[derive(Clone, Copy)]
enum Input {
	Scalar(i64),
	Array(u8),
}

impl Kernel {
	#[inline(never)]
	pub(crate) fn select(p: Predicate, frame: &[i64], portable: bool) -> Option<Self> {
		#[cfg(miri)]
		let available = false;
		#[cfg(not(miri))]
		let available = std::is_x86_feature_detected!("avx2");
		if portable || !available {
			return None;
		}
		use Binary::*;
		let op = match (p.op, p.reversed) {
			(Lt, true) => Gt,
			(Gt, true) => Lt,
			(Le, true) => Ge,
			(Ge, true) => Le,
			(op, _) => op,
		};
		let input = match p.other {
			Other::Slot(i) => Input::Scalar(frame[i]),
			Other::Literal(v) => Input::Scalar(v),
			Other::Array(i) => Input::Array(i),
		};
		Some(Self {
			float: p.float,
			op,
			input,
		})
	}

	#[inline(never)]
	pub(crate) fn count(self, inputs: [NumericSlice<'_>; 2]) -> Option<i64> {
		#[cfg(miri)]
		{
			let _ = (
				self.float,
				self.op,
				inputs,
				match self.input {
					Input::Array(i) => i64::from(i),
					Input::Scalar(v) => v,
				},
			);
			None
		}
		#[cfg(not(miri))]
		{
			use NumericSlice::{F64, I64};
			// SAFETY: select checked AVX2. Slice types match the sealed
			// predicate and pair lengths are checked before either load.
			unsafe {
				match (self.float, inputs[0], self.input) {
					(false, I64(x), Input::Scalar(t)) => Some(i_scalar(self.op, x, t)),
					(true, F64(x), Input::Scalar(t)) => {
						Some(f_scalar(self.op, x, f64::from_bits(t as u64)))
					}
					(false, I64(x), Input::Array(i)) => match inputs.get(i as usize)? {
						I64(y) if x.len() == y.len() => Some(i_pair(self.op, x, y)),
						_ => None,
					},
					(true, F64(x), Input::Array(i)) => match inputs.get(i as usize)? {
						F64(y) if x.len() == y.len() => Some(f_pair(self.op, x, y)),
						_ => None,
					},
					_ => None,
				}
			}
		}
	}
}

#[cfg(not(miri))]
use core::arch::x86_64::*;

// Specialize once per range. The tail uses the original relation, including
// unordered !=. Each true vector lane is -1, so subtract it to count a hit.
#[cfg(not(miri))]
macro_rules! leaf {
	($name:ident,$ty:ty,$rhs:ty,$load:ident,$other:expr,$tail:expr,$compare:ident) => {
		#[target_feature(enable="avx2")]
		#[inline(never)]
		unsafe fn $name(op:Binary,x:&[$ty],y:$rhs)->i64 {
			macro_rules! scan {
				($rel:tt,$test:tt) => {{
					let mut sums=_mm256_setzero_si256();
					let mut i=0;
					while i+4<=x.len(){
						// SAFETY: four elements remain in both input slices.
						let (a,b)=unsafe {($load(x.as_ptr().add(i).cast()),($other)(y,i))};
						let mask=$compare!($rel,a,b);
						sums=_mm256_sub_epi64(sums,mask);
						i+=4;
					}
					// SAFETY: four initialized i64 lanes, unaligned store.
					let mut lanes=[0i64;4];
					unsafe {_mm256_storeu_si256(lanes.as_mut_ptr().cast(),sums);}
					let mut total=lanes.into_iter().sum::<i64>();
					while i<x.len(){
						total+=i64::from(x[i] $test ($tail)(y,i));
						i+=1;
					}
					total
				}};
			}
			match op {
				Binary::Eq=>scan!(eq,==), Binary::Ne=>scan!(ne,!=),
				Binary::Lt=>scan!(lt,<), Binary::Le=>scan!(le,<=),
				Binary::Gt=>scan!(gt,>), Binary::Ge=>scan!(ge,>=),
				_=>unreachable!("sealed comparison"),
			}
		}
	};
}
#[cfg(not(miri))]
macro_rules! integer {
	(eq,$a:expr,$b:expr) => {
		_mm256_cmpeq_epi64($a, $b)
	};
	(ne,$a:expr,$b:expr) => {
		_mm256_xor_si256(integer!(eq, $a, $b), _mm256_set1_epi64x(-1))
	};
	(gt,$a:expr,$b:expr) => {
		_mm256_cmpgt_epi64($a, $b)
	};
	(lt,$a:expr,$b:expr) => {
		integer!(gt, $b, $a)
	};
	(le,$a:expr,$b:expr) => {
		_mm256_xor_si256(integer!(gt, $a, $b), _mm256_set1_epi64x(-1))
	};
	(ge,$a:expr,$b:expr) => {
		integer!(le, $b, $a)
	};
}
#[cfg(not(miri))]
macro_rules! float {
	(eq,$a:expr,$b:expr) => {
		float!(_CMP_EQ_OQ, $a, $b)
	};
	(ne,$a:expr,$b:expr) => {
		float!(_CMP_NEQ_UQ, $a, $b)
	};
	(lt,$a:expr,$b:expr) => {
		float!(_CMP_LT_OQ, $a, $b)
	};
	(le,$a:expr,$b:expr) => {
		float!(_CMP_LE_OQ, $a, $b)
	};
	(gt,$a:expr,$b:expr) => {
		float!(_CMP_GT_OQ, $a, $b)
	};
	(ge,$a:expr,$b:expr) => {
		float!(_CMP_GE_OQ, $a, $b)
	};
	($pred:ident,$a:expr,$b:expr) => {
		_mm256_castpd_si256(_mm256_cmp_pd::<$pred>($a, $b))
	};
}
#[cfg(not(miri))]
leaf!(
	i_scalar,
	i64,
	i64,
	_mm256_loadu_si256,
	|y, _| _mm256_set1_epi64x(y),
	|y, _| y,
	integer
);
#[cfg(not(miri))]
leaf!(
	i_pair,
	i64,
	&[i64],
	_mm256_loadu_si256,
	|y: &[i64], i| _mm256_loadu_si256(y.as_ptr().add(i).cast()),
	|y: &[i64], i: usize| y[i],
	integer
);
#[cfg(not(miri))]
leaf!(
	f_scalar,
	f64,
	f64,
	_mm256_loadu_pd,
	|y, _| _mm256_set1_pd(y),
	|y, _| y,
	float
);
#[cfg(not(miri))]
leaf!(
	f_pair,
	f64,
	&[f64],
	_mm256_loadu_pd,
	|y: &[f64], i| _mm256_loadu_pd(y.as_ptr().add(i)),
	|y: &[f64], i: usize| y[i],
	float
);

#[cfg(all(test, not(miri)))]
#[test]
fn count_kernel_slice_offsets() {
	use Binary::*;
	use NumericSlice::{F64, I64};
	let mut ints = [0i64; 40];
	let mut floats = [0.; 40];
	for i in 0..40 {
		ints[i] = [i64::MIN, i64::MAX, 0, -1, 1][i % 5];
		floats[i] = [
			f64::from_bits(0x7ff8_0000_0000_0001),
			f64::from_bits(0xfff0_0000_0000_0021),
			f64::INFINITY,
			f64::NEG_INFINITY,
			-0.,
			0.,
			1.,
			-1.,
		][i % 8];
	}
	for (op, reverse) in [(Eq, Eq), (Ne, Ne), (Lt, Gt), (Gt, Lt), (Le, Ge), (Ge, Le)] {
		for reversed in [true, false] {
			for pair in [true, false] {
				for float in [true, false] {
					let p = Predicate {
						op,
						reversed,
						float,
						other: if pair {
							Other::Array(1)
						} else {
							Other::Literal(0)
						},
					};
					assert!(Kernel::select(p, &[], true).is_none());
					let Some(k) = Kernel::select(p, &[], false) else {
						assert!(!std::is_x86_feature_detected!("avx2"));
						return;
					};
					assert_eq!(k.op, if reversed { reverse } else { op });
					for a in 0..4 {
						for b in 0..4 {
							for n in 1..=36 {
								macro_rules! verify {
									($x:expr,$zero:expr,$kind:ident) => {{
										let x = &$x[a..a + n];
										let y = &$x[b..b + n];
										let expected = (0..n)
											.filter(|&i| {
												let (l, r) =
													(x[i], if pair { y[i] } else { $zero });
												let (l, r) = if reversed { (r, l) } else { (l, r) };
												match op {
													Eq => l == r,
													Ne => l != r,
													Lt => l < r,
													Le => l <= r,
													Gt => l > r,
													Ge => l >= r,
													_ => unreachable!(),
												}
											})
											.count();
										assert_eq!(
											k.count([$kind(x), $kind(y)]),
											Some(expected as i64)
										);
									}};
								}
								if float {
									verify!(floats, 0., F64);
								} else {
									verify!(ints, 0, I64);
								}
							}
						}
					}
				}
			}
		}
	}
}
