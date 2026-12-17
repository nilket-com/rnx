use super::*;
use crate::modules::num::array::iterator::tests::sum_if::{
	bits, pattern, reference, OPS, THRESHOLDS,
};

#[test]
#[cfg(not(miri))]
fn portable_and_avx_leaves_match_at_offsets_and_tails() {
	for (op, name) in [
		Comparison::Lt,
		Comparison::Le,
		Comparison::Gt,
		Comparison::Ge,
		Comparison::Eq,
		Comparison::Ne,
	]
	.into_iter()
	.zip(OPS)
	{
		for rev in [false, true] {
			for id in ["special", "irregular", "negative_zero", "none"] {
				let data = pattern(id, 4100);
				for start in 0..4 {
					for n in (0..=33).chain([4095, 4096]) {
						let x = &data[start..start + n];
						for t in THRESHOLDS {
							let (v, kept) = reference(x, name, rev, t);
							let want = (bits(if kept { v } else { -0. }), kept);
							for force in [false, true] {
								let k = select(op, rev, force);
								assert_eq!(k.avx, !force && std::is_x86_feature_detected!("avx2"));
								let (actual, any) = dispatch(k, x, t);
								assert_eq!(
									(bits(actual), any),
									want,
									"{start} {n} {name} {rev} {t} {force}"
								);
							}
						}
					}
				}
			}
		}
	}
}

#[test]
fn leaf_faults_change_sum_or_match_flag() {
	use crate::modules::num::array::iterator::tests::sum_if::freeze::EVIDENCE;
	for line in EVIDENCE.lines().skip(6) {
		let mut cols = line.split('\t');
		let plant = cols.next().unwrap();
		let mut x = cols
			.next()
			.unwrap()
			.split(',')
			.map(|s| s.parse::<f64>().unwrap())
			.collect::<std::vec::Vec<_>>();
		let op = match cols.next().unwrap() {
			">" => Comparison::Gt,
			"!=" => Comparison::Ne,
			">=" => Comparison::Ge,
			"==" => Comparison::Eq,
			_ => panic!(),
		};
		let threshold = cols.next().unwrap().parse::<f64>().unwrap();
		let want = match cols.next().unwrap() {
			"nan" => bits(f64::NAN),
			s => u64::from_str_radix(s, 16).unwrap(),
		};
		let kept = cols.next().unwrap().parse::<bool>().unwrap();
		x.resize(8, if plant == "lost_flag" { 1. } else { -1. });
		for force in [true, false] {
			let k = select(op, false, force);
			let (value, flag) = dispatch(k, &x, threshold);
			assert_eq!((bits(value), flag), (want, kept), "{plant}");
			let mut y = x.clone();
			let (bad, flag) = match plant {
				"swap_direction" => dispatch(select(op, true, force), &y, threshold),
				"ordered_ne" => {
					y[0] = threshold;
					dispatch(k, &y, threshold)
				}
				"minus_zero_addend" => {
					y[1] = 0.;
					dispatch(k, &y, threshold)
				}
				"wrong_lane" => {
					y.swap(1, 3);
					dispatch(k, &y, threshold)
				}
				"lost_flag" => (value, false),
				_ => panic!(),
			};
			assert_ne!((bits(bad), flag), (want, kept), "{plant}");
		}
	}
}
