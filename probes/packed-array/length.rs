//! Paired scan slopes for a bound read inside or outside the condition (ADR 0396).
use super::{median, sample_file, Result};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

const ORDERS: [[usize; 3]; 6] = [
	[0, 1, 2],
	[1, 2, 0],
	[2, 0, 1],
	[2, 1, 0],
	[0, 2, 1],
	[1, 0, 2],
];
const ACTORS: [&str; 3] = ["condition", "hoisted", "c"];

fn source(row: &str, n: usize, passes: usize, spelling: &str) -> Result<String> {
	let kind = if row == "vec-i64" { "i64" } else { "f64" };
	let template = match row {
		"vec-f64" => include_str!("vector.rn.in")
			.replace("ACCUMULATE", "total += values[j];")
			.replace("let total =", "let n = values.len() as i64;\n\tlet total =")
			.replace("while j < LENGTH", "while j < n"),
		"vec-i64" => include_str!("sum.rn.in").replace("OWNER", "values"),
		"packed-f64" => {
			include_str!("sum.rn.in").replace("OWNER", "std::num::Array::from_f64_vec(values)")
		}
		"packed-neg-f64" => include_str!("negated-sum.rn.in")
			.replace("OWNER", "std::num::Array::from_f64_vec(values)"),
		_ => return Err(format!("unknown length row {row}").into()),
	};
	let owner = if row == "vec-f64" { "values" } else { "a" };
	let bound = match spelling {
		"hoisted" => template,
		"condition" | "cast" => {
			let expr = if spelling == "cast" {
				format!("({owner}.len() as i64)")
			} else {
				format!("{owner}.len()")
			};
			template
				.replace(&format!("\tlet n = {owner}.len() as i64;\n"), "")
				.replace("while j < n", &format!("while j < {expr}"))
		}
		_ => return Err("unknown length spelling".into()),
	};
	Ok(bound
		.replace("LENGTH", &n.to_string())
		.replace("PASSES", &passes.to_string())
		.replace(
			"ELEMENT",
			if kind == "i64" {
				"i % 31 - 12"
			} else {
				"((i % 31) as f64) * 0.1 + 0.125"
			},
		)
		.replace("ZERO", if kind == "i64" { "0" } else { "0.0" }))
}

fn script(spelling: &str, n: usize, p: usize) -> String {
	format!("{spelling}-{n}-{p}.rn")
}

pub(super) fn run() -> Result<()> {
	let args: Vec<_> = std::env::args().skip(2).collect();
	let [runner, row, mode, baseline] = args.as_slice() else {
		return Err("length requires runner, row, mode and baseline directory or -".into());
	};
	let kind = if row == "vec-i64" { "i64" } else { "f64" };
	if mode == "sources" {
		for n in [1, 7, 8, 9, 64, 65, 256, 4096, 65536] {
			let k = (1 << 23) / n;
			let counts = if n < 256 {
				vec![3]
			} else {
				vec![3, 0, k, 4 * k]
			};
			for p in counts {
				for spelling in ["condition", "hoisted", "cast"] {
					fs::write(script(spelling, n, p), source(row, n, p, spelling)?)?;
				}
			}
		}
		return Ok(());
	}
	if !matches!(mode.as_str(), "baseline" | "score") {
		return Err("unknown length mode".into());
	}
	let mut samples = File::create_new("samples.tsv")?;
	writeln!(samples, "round\tlength\tpasses\tactor\tns\tsum_bits")?;
	let mut parity = File::create_new("parity.tsv")?;
	writeln!(parity, "length\tspelling\tmode\tsum_bits")?;
	for n in [1, 7, 8, 9, 64, 65, 256, 4096, 65536] {
		let reference = sample_file(runner, "on", kind, n, 3, true, false, "")?.1;
		for spelling in ["condition", "hoisted", "cast"] {
			for native in ["off", "on"] {
				let bits = sample_file(
					runner,
					native,
					kind,
					n,
					3,
					false,
					true,
					&script(spelling, n, 3),
				)?
				.1;
				if bits != reference {
					return Err(format!("parity failed: {row}/{n}/{spelling}/{native}").into());
				}
				writeln!(parity, "{n}\t{spelling}\t{native}\t{bits:016x}")?;
			}
		}
	}
	let mut pass = true;
	println!("length\tcondition_ns_per_element\thoisted_ns_per_element\tc_ns_per_element\tcondition_over_hoisted\tcondition_over_c\thoisted_over_c");
	for n in [256, 4096, 65536] {
		let k = (1 << 23) / n;
		let passes = [0, k, 4 * k];
		let mut slopes: [Vec<f64>; 3] = Default::default();
		let mut ratios: [Vec<f64>; 3] = Default::default();
		for (round, pass_order) in ORDERS.iter().enumerate() {
			let mut times = [[0u64; 3]; 3];
			for &index in pass_order {
				let p = passes[index];
				let mut bits = [0; 3];
				for actor in ORDERS[(round + index) % 6] {
					let (ns, value) = sample_file(
						runner,
						"on",
						kind,
						n,
						p,
						actor == 2,
						false,
						&script(ACTORS[actor], n, p),
					)?;
					times[actor][index] = ns;
					bits[actor] = value;
					writeln!(
						samples,
						"{round}\t{n}\t{p}\t{}\t{ns}\t{value:016x}",
						ACTORS[actor]
					)?;
				}
				if bits[0] != bits[2] || bits[1] != bits[2] {
					return Err(format!("timed checksum failed: {row}/{n}/{p}/{round}").into());
				}
			}
			let per_element = times.map(|t| (t[2] as f64 - t[1] as f64) / (3 * k * n) as f64);
			if per_element.iter().any(|&s| s <= 0.0) {
				return Err(format!("nonpositive slope: {row}/{n}/{round}").into());
			}
			for (series, value) in slopes.iter_mut().zip(per_element) {
				series.push(value);
			}
			let [condition, hoisted, c] = per_element;
			for (series, value) in
				ratios
					.iter_mut()
					.zip([condition / hoisted, condition / c, hoisted / c])
			{
				series.push(value);
			}
		}
		let [condition, hoisted, c] = slopes.each_mut().map(|v| median(v));
		let [relative, cond_c, hoist_c] = ratios.each_mut().map(|v| median(v));
		println!("{n}\t{condition}\t{hoisted}\t{c}\t{relative}\t{cond_c}\t{hoist_c}");
		if mode == "score" && row != "packed-f64" {
			let base = fs::read_to_string(Path::new(baseline).join(row).join("timings.tsv"))?;
			let reference: f64 = base
				.lines()
				.skip(1)
				.filter_map(|l| l.split_once('\t'))
				.find(|(length, _)| *length == n.to_string())
				.and_then(|(_, fields)| fields.split('\t').next_back())
				.ok_or("missing published-base cell")?
				.parse()?;
			if !(reference.is_finite() && reference > 0.0) {
				return Err("invalid baseline ratio".into());
			}
			pass &= relative <= 1.25 && hoist_c <= 1.15 * reference;
		}
	}
	if !pass {
		return Err(format!("0396 score limit missed: {row}").into());
	}
	Ok(())
}
