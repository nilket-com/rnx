//! ADR 0398. Evaluate the same hoisted scan against its matched C storage.
use super::vec_dot::{ACTOR_ORDERS, LENGTHS, PASS_ORDERS};
use super::{median, sample_file, Result};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::process::Command;

const CHECK_LENGTHS: [usize; 11] = [0, 1, 7, 8, 9, 63, 64, 65, 256, 4096, 65536];
const PATTERNS: [&str; 6] = [
	"i % 3 == 0",
	"true",
	"false",
	"i % 2 == 0",
	"i == 0",
	"i + 1 == LENGTH",
];

fn actors(kind: &str, condition: bool) -> &[&str] {
	if condition {
		&["bare", "vec", "byte"]
	} else if kind == "bool" {
		&["packed", "vec", "bitmap", "byte"]
	} else {
		&["packed", "c"]
	}
}

fn forms(kind: &str, condition: bool) -> &[&str] {
	if condition {
		&["bare", "vec", "cast", "packed"]
	} else if kind == "bool" {
		&["packed", "vec"]
	} else {
		&["packed"]
	}
}

fn path(actor: &str, n: usize, passes: usize, pattern: usize) -> String {
	format!("{actor}-{n}-{passes}-{pattern}.rn")
}

fn sources(kind: &str, condition: bool) -> Result<()> {
	let patterns: &[&str] = match kind {
		"bool" => &PATTERNS,
		"i64" => &["i % 31 - 12"],
		"f64" => &["((i % 31) as f64) * 0.1 + 0.125"],
		_ => return Err("unknown element kind".into()),
	};
	for &actor in forms(kind, condition) {
		let owner = if actor == "packed" {
			format!("std::num::Array::from_{kind}_vec(values)")
		} else {
			"values".to_owned()
		};
		let template = include_str!("sum.rn.in")
			.replace("OWNER", &owner)
			.replace("ZERO", if kind == "f64" { "0.0" } else { "0" });
		let mut template = if kind == "bool" {
			template.replace("total += a[j];", "if a[j] { total += 1; }")
		} else {
			template
		};
		if matches!(actor, "bare" | "cast") {
			let bound = if actor == "bare" {
				"a.len()"
			} else {
				"(a.len() as i64)"
			};
			template = template
				.replace("\tlet n = a.len() as i64;\n", "")
				.replace("while j < n {", &format!("while j < {bound} {{"));
		}
		for n in CHECK_LENGTHS {
			for (pattern, expr) in patterns.iter().enumerate() {
				let src = template
					.replace("ELEMENT", expr)
					.replace("LENGTH", &n.to_string());
				let mut counts = vec![3];
				if LENGTHS.contains(&n) && pattern == 0 {
					let k = (1 << 23) / n;
					counts.extend([0, k, 4 * k]);
					if condition {
						counts.push(1);
					}
				}
				for p in counts {
					fs::write(
						path(actor, n, p, pattern),
						src.replace("PASSES", &p.to_string()),
					)?;
				}
			}
		}
	}
	Ok(())
}

fn parity(runner: &str, kind: &str, condition: bool) -> Result<()> {
	let mut rows = File::create_new("parity.tsv")?;
	writeln!(rows, "length\tpattern\tactor\tnative\tbits")?;
	for n in CHECK_LENGTHS {
		for pattern in 0..if kind == "bool" { PATTERNS.len() } else { 1 } {
			let expected = if kind == "bool" {
				let reference = if condition {
					"./c-bool-parity"
				} else {
					"./c-bitmap"
				};
				let out = Command::new(reference)
					.args([n.to_string(), "3".into(), pattern.to_string()])
					.output()?;
				if !out.status.success() {
					return Err(format!("{reference} parity failed").into());
				}
				String::from_utf8(out.stdout)?.trim_end().parse()?
			} else {
				sample_file(runner, "on", kind, n, 3, true, false, "")?.1
			};
			for &actor in forms(kind, condition) {
				for native in ["off", "on"] {
					let bits = sample_file(
						runner,
						native,
						kind,
						n,
						3,
						false,
						true,
						&path(actor, n, 3, pattern),
					)?
					.1;
					if bits != expected {
						return Err(format!("parity {kind} {n} {actor} {native} {pattern}").into());
					}
					writeln!(rows, "{n}\t{pattern}\t{actor}\t{native}\t{bits:016x}")?;
				}
			}
		}
	}
	Ok(())
}

fn reference(base: &Path, kind: &str, n: usize) -> Result<f64> {
	let data = fs::read_to_string(base.join(kind).join("timings.tsv"))?;
	let row = data
		.lines()
		.skip(1)
		.find(|row| row.split('\t').next() == Some(n.to_string().as_str()))
		.ok_or("missing base length")?;
	let ratio: f64 = row.rsplit('\t').next().ok_or("missing ratio")?.parse()?;
	if !(ratio.is_finite() && ratio > 0.0) {
		return Err("invalid base ratio".into());
	}
	Ok(ratio)
}

pub(super) fn run(condition: bool) -> Result<()> {
	let args: Vec<_> = std::env::args().skip(2).collect();
	let [runner, kind, mode, base] = args.as_slice() else {
		return Err("expected runner, kind, mode and base or -".into());
	};
	if condition && kind != "bool" {
		return Err("vector condition mode requires Boolean inputs".into());
	}
	if mode == "sources" {
		return sources(kind, condition);
	}
	parity(runner, kind, condition)?;
	if mode == "parity" {
		return Ok(());
	}
	let names = actors(kind, condition);
	let boolean = kind == "bool";
	let mut raw = File::create_new("samples.tsv")?;
	writeln!(raw, "round\tlength\tpasses\tactor\tns\tbits")?;
	print!("length");
	for name in names {
		print!("\t{name}_ns_per_element");
	}
	if condition {
		println!("\tbare_over_vec\tbare_over_byte_c\tvec_over_byte_c");
	} else if boolean {
		println!("\tpacked_over_vec\tpacked_over_scalar_bitmap_c\tvec_over_byte_c");
	} else {
		println!("\tpacked_over_c");
	}
	let mut passed = true;
	for n in LENGTHS {
		let k = (1 << 23) / n;
		let mut slopes = vec![Vec::new(); names.len()];
		let mut ratios = vec![Vec::new(); if boolean { 3 } else { 1 }];
		for (round, order) in PASS_ORDERS.iter().enumerate() {
			let mut times = vec![[0u64; 3]; names.len()];
			for &index in order {
				let passes = [0, k, 4 * k][index];
				let mut checksum = None;
				for actor in ACTOR_ORDERS[(round + index) % 6]
					.into_iter()
					.filter(|&i| i < names.len())
				{
					let name = names[actor];
					let c = matches!(name, "bitmap" | "byte" | "c");
					let binary = if name == "bitmap" { "bitmap" } else { kind };
					let (ns, bits) = sample_file(
						runner,
						"on",
						binary,
						n,
						passes,
						c,
						false,
						&path(name, n, passes, 0),
					)?;
					if checksum.replace(bits).is_some_and(|prior| prior != bits) {
						return Err(format!("checksum {kind}/{round}/{n}/{passes}/{name}").into());
					}
					times[actor][index] = ns;
					writeln!(raw, "{round}\t{n}\t{passes}\t{name}\t{ns}\t{bits:016x}")?;
				}
			}
			let mut s = Vec::new();
			for (row, samples) in times.iter().zip(&mut slopes) {
				let delta = row[2]
					.checked_sub(row[1])
					.filter(|v| *v > 0)
					.ok_or("nonpositive slope")?;
				let slope = delta as f64 / (3 * k * n) as f64;
				s.push(slope);
				samples.push(slope);
			}
			ratios[0].push(s[0] / s[1]);
			if boolean {
				ratios[1].push(s[0] / s[2]);
				let c = if condition { 2 } else { 3 };
				ratios[2].push(s[1] / s[c]);
			}
		}
		let ratios: Vec<_> = ratios.iter_mut().map(|r| median(r)).collect();
		print!("{n}");
		for s in &mut slopes {
			print!("\t{}", median(s));
		}
		for r in &ratios {
			print!("\t{r}");
		}
		println!();
		if mode == "score" {
			passed &= *ratios.last().unwrap() <= 1.15 * reference(Path::new(base), kind, n)?;
			if condition {
				passed &= ratios[0] <= 1.25 && ratios[1] <= 6.0;
			} else if boolean {
				passed &= ratios[0] <= 1.25 && ratios[1] <= 8.0;
			}
		}
	}
	if !passed {
		return Err(format!("{kind} score missed").into());
	}
	Ok(())
}
