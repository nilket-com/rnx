//! ADR 0451 reference data. This module runs on the published base as well.
use super::{array, float, same, stock};
use std::{collections::BTreeSet, fmt::Write, format, string::String, vec::Vec};

pub(crate) const OPS: [&str; 6] = ["<", "<=", ">", ">=", "==", "!="];
pub(crate) const THRESHOLDS: [f64; 11] = [
	-0.,
	0.,
	-1.,
	1.,
	f64::from_bits(1),
	-f64::from_bits(1),
	f64::NEG_INFINITY,
	f64::INFINITY,
	f64::from_bits(0x7ff8_0000_0000_0042),
	f64::from_bits(0xfff0_0000_0000_0013),
	0.25,
];

pub(crate) fn predicate(op: &str, reverse: bool, t: &str) -> String {
	if reverse {
		format!("{t} {op} a")
	} else {
		format!("a {op} {t}")
	}
}

fn accepts(op: &str, a: f64, b: f64) -> bool {
	match op {
		"<" => a < b,
		"<=" => a <= b,
		">" => a > b,
		">=" => a >= b,
		"==" => a == b,
		"!=" => a != b,
		_ => panic!("unexpected comparison"),
	}
}

// Combine adjacent results in rounds. Carry a lone right edge without adding a seed.
pub(crate) fn reference(x: &[f64], op: &str, rev: bool, t: f64) -> (f64, bool) {
	let mut parts = Vec::new();
	let mut kept = false;
	for chunk in x.chunks(4096) {
		let mut lane = [-0.; 8];
		for (i, &a) in chunk.iter().enumerate() {
			if if rev {
				accepts(op, t, a)
			} else {
				accepts(op, a, t)
			} {
				lane[i % 8] += a;
				kept = true;
			}
		}
		for width in [1, 2, 4] {
			for j in (0..8).step_by(2 * width) {
				lane[j] += lane[j + width];
			}
		}
		parts.push(lane[0]);
	}
	while parts.len() > 1 {
		parts = parts
			.chunks(2)
			.map(|p| if p.len() == 2 { p[0] + p[1] } else { p[0] })
			.collect();
	}
	(if kept { parts[0] } else { 0. }, kept)
}

pub(crate) fn bits(x: f64) -> u64 {
	if x.is_nan() {
		0x7ff8_0000_0000_0000
	} else {
		x.to_bits()
	}
}

pub(crate) fn edges() -> BTreeSet<usize> {
	let mut lengths = BTreeSet::from_iter(0..=16);
	for edge in [32, 4096, 32768, 1048576] {
		lengths.extend(edge - 1..=edge + 1);
	}
	lengths.extend([3 * 4096 + 5, 3 * 32768 + 7, 1048576 + 4096 + 3]);
	lengths
}

pub(crate) fn pattern(id: &str, n: usize) -> Vec<f64> {
	(0..n)
		.map(|i| match id {
			"special" => THRESHOLDS[i % THRESHOLDS.len()],
			"irregular" => [
				9007199254740992.,
				0.,
				1.,
				1.,
				-1.,
				-9007199254740992.,
				0.25,
				-0.,
				-2.,
				f64::from_bits(1),
				-4.,
				0.5,
				3.,
			][i % 13],
			"all" => 1.,
			"none" => -1.,
			"sparse" => {
				if i % 4099 == 2 {
					1.
				} else {
					-1.
				}
			}
			"dense" => {
				if i % 67 == 1 {
					-1.
				} else {
					1.
				}
			}
			"negative_zero" => {
				if i == n / 2 {
					-0.
				} else {
					-1.
				}
			}
			"holes" => match i {
				0 => 9007199254740992.,
				4096 => 1.,
				12288 => 1.,
				_ => -1.,
			},
			"cancel" => {
				if i % 2 == 0 {
					1.
				} else {
					-1.
				}
			}
			_ => panic!("unknown pattern"),
		})
		.collect()
}

pub(crate) fn cases(mut add: impl FnMut(&str, &[f64], &str, bool, f64)) {
	for (x, op) in [
		(&[9007199254740992., 0., 1., 1.][..], ">"),
		(&[-0., -1.][..], ">="),
		(&[-1., -1.][..], ">"),
	] {
		add("table", x, op, false, 0.);
	}
	for n in edges() {
		let x = pattern("irregular", n);
		add("irregular", &x, ">", false, 0.);
		add("irregular", &x, "<", true, f64::NEG_INFINITY);
	}
	for (id, op, t, n) in [
		("all", ">", 0., 1048577),
		("none", ">", 0., 1048577),
		("sparse", ">", 0., 1052675),
		("dense", ">", 0., 1048576),
		("negative_zero", ">=", 0., 1048577),
		("holes", ">", 0., 12293),
		("cancel", "!=", 0., 32768),
	] {
		add(id, &pattern(id, n), op, false, t);
	}
	for op in OPS {
		for rev in [false, true] {
			for id in ["special", "irregular"] {
				for n in (8..=15).chain([4097]) {
					let x = pattern(id, n);
					for t in THRESHOLDS {
						add(id, &x, op, rev, t);
					}
				}
			}
			add("special", &pattern("special", 1048577), op, rev, 0.);
		}
	}
}

pub(crate) fn values() -> String {
	let mut out = String::new();
	cases(|id, x, op, rev, t| {
		let (v, kept) = reference(x, op, rev, t);
		writeln!(
			out,
			"{id}\t{}\t{op}\t{rev}\t{:016x}\t{:016x}\t{kept}",
			x.len(),
			t.to_bits(),
			bits(v)
		)
		.unwrap();
	});
	out
}

#[test]
fn rejected_rows_keep_their_source_positions() {
	for (x, op, expected, kept) in [
		(
			&[9007199254740992., 0., 1., 1.][..],
			">",
			9007199254740994.,
			true,
		),
		(&[-0., -1.][..], ">=", -0., true),
		(&[-1., -1.][..], ">", 0., false),
	] {
		let (value, any) = reference(x, op, false, 0.);
		same(value, expected);
		assert_eq!(any, kept);
	}
	same(
		reference(&pattern("negative_zero", 1048577), ">=", false, 0.).0,
		-0.,
	);
	same(
		reference(&pattern("holes", 12293), ">", false, 0.).0,
		9007199254740992.,
	);
	assert_eq!(
		reference(&pattern("cancel", 32768), "!=", false, 0.),
		(0., true)
	);
}

#[test]
#[cfg_attr(miri, ignore = "stock closure matrix")]
fn appended_mask_matches_explicit_map_and_sum() {
	for op in OPS {
		for rev in [false, true] {
			let pred = predicate(op, rev, "t");
			let mut vm = stock(&format!(
				"pub fn main(x,t){{x.iter().map(|a|if {pred} {{a}} else {{-0.0}}).sum()}}"
			));
			for id in ["special", "irregular"] {
				for n in [0, 1, 7, 8, 9, 33, 4097] {
					let x = pattern(id, n);
					let data = array(&x);
					for t in THRESHOLDS {
						let (v, kept) = reference(&x, op, rev, t);
						let actual = vm.call(["main"], (data.clone(), t)).unwrap();
						same(float(&actual), if kept || n == 0 { v } else { -0. });
					}
				}
			}
		}
	}
}

// Observe the base VM's ordinary comparison directly, including operand order.
pub(crate) fn mixed() -> String {
	let mut out = String::new();
	for op in OPS {
		for rev in [false, true] {
			let pred = predicate(op, rev, "t");
			for t in ["1", "false", "[1]"] {
				let mut vm = stock(&format!("pub fn main(a){{let t={t}; {pred}}}"));
				let error = vm.call(["main"], (1.0f64,)).unwrap_err();
				writeln!(out, "{op}\t{rev}\t{t}\t{}", error.error().kind()).unwrap();
			}
		}
	}
	out
}

pub(crate) mod freeze;

#[test]
#[cfg_attr(miri, ignore = "full sum_if reference tables")]
fn sum_if_matches_frozen_reference_tables() {
	for (name, data) in [
		("values", values()),
		("mixed", mixed()),
		("fuel", freeze::fuel()),
		("routes", String::from(freeze::ROUTES)),
		("faults", String::from(freeze::FAULTS)),
		("evidence", String::from(freeze::EVIDENCE)),
	] {
		use sha2::{Digest, Sha256};
		let mut digest = String::new();
		for byte in Sha256::digest(data.as_bytes()) {
			write!(digest, "{byte:02x}").unwrap();
		}
		assert_eq!(
			digest,
			match name {
				"values" => "ffcbeae7347596e923314a9a75e06c744c1ddc3bdf206f21705b6eed098a2a4a",
				"mixed" => "cf8b2ae18f3de0cef4d7e30b5a717e069a5e11191679e7907cd8722126603241",
				"fuel" => "7567aeba43976342713ec63c6ed3ef87f84afc49181ba593c0f295270268b5a5",
				"routes" => "ee3981f734ab2908e98087f40031db66f527f00c7eee78612aca512750983299",
				"faults" => "e2a98ddb49aeacc14335da5250bb0a27bbee15b4f362b7f8bef7d92d374ebcc5",
				"evidence" => "d78c4ce088792770b6bbf860205bedac749d1de33e9a875b405638cf65d1edb9",
				_ => panic!("unknown table"),
			}
		);
		std::println!("REFERENCE {name} {digest}");
		if let Some(path) = std::env::var_os("RNX_0451_REFERENCE") {
			std::fs::write(
				std::path::PathBuf::from(path).join(format!("{name}.tsv")),
				data,
			)
			.unwrap();
		}
	}
}

#[test]
fn predicate_faults_change_reference_results() {
	for line in freeze::EVIDENCE.lines().skip(6) {
		let fields = line.split('\t').collect::<Vec<_>>();
		let [plant, inputs, op, threshold, want, flag] = fields.as_slice() else {
			panic!("{line}")
		};
		let x = inputs
			.split(',')
			.map(|item| item.parse::<f64>().unwrap())
			.collect::<Vec<_>>();
		let t = threshold.parse::<f64>().unwrap();
		let (sum, kept) = reference(&x, op, false, t);
		let expected = if *want == "nan" {
			bits(f64::NAN)
		} else {
			u64::from_str_radix(want, 16).unwrap()
		};
		assert_eq!((bits(sum), kept), (expected, *flag == "true"));
		let changed = match *plant {
			"swap_direction" => reference(&x, op, true, t),
			"ordered_ne" => reference(
				&x.iter()
					.copied()
					.filter(|v| !v.is_nan())
					.collect::<Vec<_>>(),
				op,
				false,
				t,
			),
			"minus_zero_addend" => (sum + 0., kept),
			"wrong_lane" => {
				let mut shifted = x.clone();
				shifted.swap(1, 3);
				reference(&shifted, op, false, t)
			}
			"lost_flag" => (0., false),
			_ => panic!("{line}"),
		};
		assert_ne!((bits(changed.0), changed.1), (expected, kept));
	}
}

// Check the source fixtures on the base with the D2 appended stage.
// Route admission and the new terminal's own error are checked on the prototype.
#[test]
#[cfg_attr(miri, ignore = "stock source fixtures")]
fn stock_cases_0451() {
	use crate::runtime::{Value, Vec as List};
	for line in freeze::ROUTES.lines() {
		let fields = line.split('\t').collect::<Vec<_>>();
		let [_, expected, trace, body] = fields.as_slice() else {
			panic!("{line}")
		};
		let (prefix, rest) = body.split_once(".sum_if(").unwrap();
		let mut depth = 1;
		let end = rest
			.find(|c: char| {
				match c {
					'(' => depth += 1,
					')' => depth -= 1,
					_ => {}
				}
				depth == 0
			})
			.unwrap();
		let arg = &rest[..end];
		let suffix = &rest[end + 1..];
		let code = if prefix.ends_with(".zip(empty)")
			|| prefix.ends_with(".zip(std::num::Array::filled(1,0.0))")
		{
			format!("{prefix}.sum(){suffix}")
		} else {
			let (capture, expr) = if let Some(expr) = arg.strip_prefix("move |a|") {
				("move ", String::from(expr))
			} else if let Some(expr) = arg.strip_prefix("|a|").or_else(|| arg.strip_prefix("|_|")) {
				("", String::from(expr))
			} else {
				("", format!("{arg}(a)"))
			};
			format!("{prefix}.map({capture}|a|if ({expr}) {{a}} else {{-0.0}}).sum(){suffix}")
		};
		let mut vm = stock(&super::source(&code));
		let mark = Value::new(List::new()).unwrap();
		let result = vm.call(["main"], (mark.clone(),));
		if let Ok(n) = expected.parse::<f64>() {
			let actual = float(&result.unwrap_or_else(|e| panic!("{line}: {e:?}")));
			if n == 0. {
				assert_eq!(actual, 0.);
			} else {
				same(actual, n);
			}
		} else {
			let e = result.unwrap_err();
			let msg = format!("{}", e.error().kind());
			if expected.starts_with("ArrayIter.sum_if") {
				assert!(msg.contains("bool"), "{line}: {msg}");
			} else {
				assert!(msg.contains(*expected), "{line}: {msg}");
			}
		}
		let wanted = trace
			.split(',')
			.filter(|s| *s != "-")
			.map(|s| s.parse::<f64>().unwrap())
			.collect::<Vec<_>>();
		assert_eq!(
			mark.borrow_ref::<List>()
				.unwrap()
				.iter()
				.map(float)
				.collect::<Vec<_>>(),
			wanted,
			"{line}"
		);
	}
}
