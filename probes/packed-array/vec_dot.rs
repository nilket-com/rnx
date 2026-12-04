//! Compare ordered dot products with hoisted and in-condition length reads.
use super::{median, sample_file, Result};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

const VEC_FORMS: &[&str] = &["condition", "cast", "hoisted", "packed"];
const PACKED_FORMS: &[&str] = &["condition", "cast", "hoisted"];
pub(super) const LENGTHS: [usize; 3] = [256, 4096, 65536];
pub(super) const PASS_ORDERS: [[usize; 3]; 6] = [
	[0, 1, 2],
	[1, 2, 0],
	[2, 0, 1],
	[2, 1, 0],
	[0, 2, 1],
	[1, 0, 2],
];
// Every ordered pair precedes its reverse equally often for each pass count.
pub(super) const ACTOR_ORDERS: [[usize; 4]; 6] = [
	[0, 1, 3, 2],
	[1, 2, 0, 3],
	[2, 0, 3, 1],
	[2, 3, 1, 0],
	[3, 0, 2, 1],
	[1, 3, 0, 2],
];

fn script(actor: &str, n: usize, passes: usize) -> String {
	format!("{actor}-{n}-{passes}.rn")
}

fn sources(kind: &str, packed: bool) -> Result<()> {
	let (left, right, zero) = match kind {
		"i64" => ("i % 31 - 12", "i % 17 - 4", "0"),
		"f64" => (
			"((i % 31) as f64) * 0.1 + 0.125",
			"((i % 17) as f64) * 0.125 - 0.5",
			"0.0",
		),
		_ => return Err("unknown dot element kind".into()),
	};
	let forms = if packed { PACKED_FORMS } else { VEC_FORMS };
	for &actor in forms {
		let owner = |name: &str| {
			if packed || actor == "packed" {
				format!("std::num::Array::from_{kind}_vec({name})")
			} else {
				name.to_owned()
			}
		};
		let mut src = include_str!("dot.rn.in")
			.replace("LEFT_ELEMENT", left)
			.replace("RIGHT_ELEMENT", right)
			.replace("LEFT_OWNER", &owner("left"))
			.replace("RIGHT_OWNER", &owner("right"))
			.replace("ZERO", zero);
		if matches!(actor, "condition" | "cast") {
			let bound = if actor == "cast" {
				"(a.len() as i64)"
			} else {
				"a.len()"
			};
			src = src
				.replace("\tlet n = a.len() as i64;\n", "")
				.replace("while j < n {", &format!("while j < {bound} {{"));
		}
		for n in [1, 7, 8, 9, 64, 65, 256, 4096, 65536] {
			let k = (1 << 23) / n;
			let counts: &[usize] = if LENGTHS.contains(&n) {
				&[3, 0, k, 4 * k]
			} else {
				&[3]
			};
			for &p in counts {
				fs::write(
					script(actor, n, p),
					src.replace("LENGTH", &n.to_string())
						.replace("PASSES", &p.to_string()),
				)?;
			}
		}
	}
	Ok(())
}

fn parity(runner: &str, kind: &str, forms: &[&str]) -> Result<()> {
	let mut file = File::create_new("parity.tsv")?;
	writeln!(file, "length\tspelling\tmode\tsum_bits")?;
	for n in [1, 7, 8, 9, 64, 65, 256, 4096, 65536] {
		let expected = sample_file(runner, "on", kind, n, 3, true, false, "")?.1;
		for &actor in forms {
			for mode in ["off", "on"] {
				let bits =
					sample_file(runner, mode, kind, n, 3, false, true, &script(actor, n, 3))?.1;
				if bits != expected {
					return Err(format!("parity mismatch: {kind}/{n}/{actor}/{mode}").into());
				}
				writeln!(file, "{n}\t{actor}\t{mode}\t{bits:016x}")?;
			}
		}
	}
	Ok(())
}

pub(super) fn run(packed: bool) -> Result<()> {
	let args: Vec<_> = std::env::args().skip(2).collect();
	let [runner, kind, mode, baseline] = args.as_slice() else {
		return Err(
			"dot comparison requires runner, kind, mode and baseline directory or -".into(),
		);
	};
	if mode == "sources" {
		return sources(kind, packed);
	}
	if !matches!(kind.as_str(), "i64" | "f64")
		|| !matches!(mode.as_str(), "score" | "baseline" | "parity")
	{
		return Err("unknown kind or mode".into());
	}
	parity(runner, kind, if packed { PACKED_FORMS } else { VEC_FORMS })?;
	if mode == "parity" {
		return Ok(());
	}

	let actors: &[&str] = if packed {
		&["hoisted", "condition", "c"]
	} else {
		&["hoisted", "condition", "packed", "c"]
	};
	let c = actors.len() - 1;
	let (names, comparisons): (&[&str], &[(usize, usize)]) = if packed {
		(
			&[
				"condition_over_hoisted",
				"condition_over_c",
				"hoisted_over_c",
			],
			&[(1, 0), (1, c), (0, c)],
		)
	} else {
		(
			&[
				"hoisted_over_packed",
				"condition_over_packed",
				"hoisted_over_c",
				"condition_over_c",
				"packed_over_c",
			],
			&[(0, 2), (1, 2), (0, c), (1, c), (2, c)],
		)
	};
	let mut raw = File::create_new("samples.tsv")?;
	writeln!(raw, "round\tlength\tpasses\tactor\tns\tsum_bits")?;
	print!("length");
	for actor in actors {
		print!("\t{actor}_ns_per_element");
	}
	for name in names {
		print!("\t{name}");
	}
	println!();
	let mut passed = true;
	for n in LENGTHS {
		let k = (1 << 23) / n;
		let counts = [0, k, 4 * k];
		let mut slopes = vec![Vec::new(); actors.len()];
		let mut ratios = vec![Vec::new(); comparisons.len()];
		for (round, order) in PASS_ORDERS.iter().enumerate() {
			let mut times = [[0u64; 3]; 4];
			for &index in order {
				let p = counts[index];
				let mut sums = [0u64; 4];
				for actor in ACTOR_ORDERS[(round + index) % 6]
					.into_iter()
					.filter(|&a| a <= c)
				{
					let name = actors[actor];
					let (ns, bits) = sample_file(
						runner,
						"on",
						kind,
						n,
						p,
						name == "c",
						false,
						&script(name, n, p),
					)?;
					times[actor][index] = ns;
					sums[actor] = bits;
					writeln!(raw, "{round}\t{n}\t{p}\t{name}\t{ns}\t{bits:016x}")?;
				}
				if sums[..=c].iter().any(|&s| s != sums[c]) {
					return Err(format!("timed checksum mismatch: {kind}/{n}/{round}/{p}").into());
				}
			}
			let values = times.map(|t| (t[2] as f64 - t[1] as f64) / (3 * k * n) as f64);
			if values[..=c].iter().any(|&v| v <= 0.0) {
				return Err(format!("nonpositive slope: {kind}/{n}/{round}").into());
			}
			for (set, v) in slopes.iter_mut().zip(values) {
				set.push(v);
			}
			for (set, &(lhs, rhs)) in ratios.iter_mut().zip(comparisons) {
				set.push(values[lhs] / values[rhs]);
			}
		}
		let relative: Vec<_> = ratios.iter_mut().map(|s| median(s)).collect();
		print!("{n}");
		for v in slopes
			.iter_mut()
			.map(|s| median(s))
			.chain(relative.iter().copied())
		{
			print!("\t{v}");
		}
		println!();
		if mode == "score" {
			let table = fs::read_to_string(Path::new(baseline).join(kind).join("timings.tsv"))?;
			let reference: f64 = table
				.lines()
				.skip(1)
				.filter_map(|l| l.split_once('\t'))
				.find(|(len, _)| *len == n.to_string())
				.and_then(|(_, tail)| tail.rsplit('\t').next())
				.ok_or("missing baseline packed/C")?
				.parse()?;
			if !reference.is_finite() || reference <= 0.0 {
				return Err("invalid baseline packed/C".into());
			}
			let limit = if kind == "f64" { 5.0 } else { 9.0 };
			passed &= if packed {
				relative[0] <= 1.25 && relative[1] <= limit && relative[2] <= 1.15 * reference
			} else {
				relative[0] <= 1.5
					&& relative[1] <= 1.5
					&& relative[2] <= limit
					&& relative[3] <= limit
					&& relative[4] <= 1.15 * reference
			};
		}
	}
	if !passed {
		return Err(format!("dot score limit missed: {kind}").into());
	}
	Ok(())
}
