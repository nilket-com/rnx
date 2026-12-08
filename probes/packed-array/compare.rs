use std::error::Error;
use std::fs::{self, File};
use std::io::Write;
use std::process::Command;
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const TEMPLATE: &str = include_str!("vector.rn.in");

fn sample(
	runner: &str,
	native: &str,
	kind: &str,
	n: usize,
	passes: usize,
	c: bool,
	route: bool,
) -> Result<(u64, u64)> {
	let script = format!("{kind}-{n}-{passes}.rn");
	sample_file(runner, native, kind, n, passes, c, route, &script)
}

fn sample_file(
	runner: &str,
	native: &str,
	kind: &str,
	n: usize,
	passes: usize,
	c: bool,
	route: bool,
	script: &str,
) -> Result<(u64, u64)> {
	let mut cmd = if c {
		let mut cmd = Command::new(format!("./c-{kind}"));
		cmd.args([n.to_string(), passes.to_string()]);
		cmd
	} else {
		let executable = if native == "legacy" {
			std::env::var("RNX_TEST_LEGACY_FILE_ORACLE")?
		} else {
			runner.to_owned()
		};
		let mut cmd = Command::new(executable);
		cmd.args(["--color=never", "run", "--budget", "100000000000"]);
		if native != "legacy" {
			cmd.arg(format!("--native={native}"));
		}
		if route {
			cmd.arg("--debug-engine");
		}
		cmd.arg(script);
		cmd
	};
	let start = Instant::now();
	let out = cmd.output()?;
	let wall = start.elapsed().as_nanos().try_into()?;
	let stderr = String::from_utf8(out.stderr)?;
	if !out.status.success() {
		return Err(format!("{cmd:?}: {} {stderr}", out.status).into());
	}
	let ns = if c {
		stderr.trim_end().parse()?
	} else {
		let expected = if route {
			format!("rnx: engine=execution native-requested={native}\nrnx: result=Unit\n")
		} else {
			String::new()
		};
		if stderr != expected {
			return Err(format!("{cmd:?}: unexpected stderr {stderr}").into());
		}
		wall
	};
	let stdout = String::from_utf8(out.stdout)?;
	let line = stdout.strip_suffix('\n').ok_or("missing newline")?;
	let bits = if kind == "f64" {
		line.parse::<f64>()?.to_bits()
	} else {
		line.parse::<i64>()? as u64
	};
	Ok((ns, bits))
}

fn median(values: &mut [f64]) -> f64 {
	values.sort_by(f64::total_cmp);
	(values[(values.len() - 1) / 2] + values[values.len() / 2]) / 2.0
}

// Each destination goes out of scope before the following conversion. The
// within-round difference removes process startup and construction of the input.
fn conversions(runner: &str, native: &str, operation: &str) -> Result<()> {
	let mut raw = File::create_new("samples.tsv")?;
	writeln!(raw, "round\ttype\tlength\tconversions\tns")?;
	println!("operation\ttype\tlength\tns_per_conversion_with_release");
	for (kind, element) in [
		("i64", "i % 31 - 12"),
		("f64", "((i % 31) as f64) * 0.1 + 0.125"),
		("bool", "i % 3 == 0"),
	] {
		let pack = format!("std::num::Array::from_{kind}_vec(values)");
		let (setup, call) = if operation == "unpack" {
			(format!("let source = {pack};"), "source.to_vec()")
		} else {
			(String::new(), pack.as_str())
		};
		for n in [256, 4096, 65536] {
			let k = (1 << 18) / n;
			for p in [k, 4 * k] {
				let source = include_str!("conversion.rn.in")
					.replace("LENGTH", &n.to_string())
					.replace("ELEMENT", element)
					.replace("PASSES", &p.to_string())
					.replace("PREPARE", &setup)
					.replace("CONVERT", call);
				fs::write(format!("{kind}-{n}-{p}.rn"), source)?;
			}
			let mut times = Vec::new();
			for round in 0..6 {
				let mut ns = [0; 2];
				for order in 0..2 {
					let i = (round + order) % 2;
					let p = [k, 4 * k][i];
					let (wall, bits) = sample(runner, native, kind, n, p, false, round == 0)?;
					let observed = (p * n) as u64;
					let expected = if kind == "f64" {
						(observed as f64).to_bits()
					} else {
						observed
					};
					if bits != expected {
						return Err("conversion length checksum differs".into());
					}
					ns[i] = wall;
					writeln!(raw, "{round}\t{kind}\t{n}\t{p}\t{wall}")?;
				}
				times.push((ns[1] as f64 - ns[0] as f64) / (3 * k) as f64);
			}
			println!("{operation}\t{kind}\t{n}\t{:.2}", median(&mut times));
		}
	}
	Ok(())
}

mod bit_count;
mod length;
mod vec_dot;

fn main() -> Result<()> {
	if std::env::args().nth(1).as_deref() == Some("bit-count") {
		return bit_count::run(false);
	}
	if std::env::args().nth(1).as_deref() == Some("vec-condition") {
		return bit_count::run(true);
	}
	if std::env::args().nth(1).as_deref() == Some("vec-dot") {
		return vec_dot::run(false);
	}
	if std::env::args().nth(1).as_deref() == Some("packed-dot") {
		return vec_dot::run(true);
	}
	if std::env::args().nth(1).as_deref() == Some("length") {
		return length::run();
	}
	let runner = std::env::args().nth(1).ok_or("missing installed runner")?;
	let native = std::env::args().nth(2).ok_or("missing native mode")?;
	if !matches!(native.as_str(), "on" | "off") {
		return Err("native mode must be on or off".into());
	}
	let window = std::env::args().nth(3).unwrap_or_else(|| "short".into());
	if matches!(window.as_str(), "pack" | "unpack") {
		return conversions(&runner, &native, &window);
	}
	let integer = window.starts_with("i64-");
	let scan_window = window.strip_prefix("i64-").unwrap_or(&window);
	if integer && !matches!(scan_window, "negated-array" | "negated-vec" | "negated-vec-score" | "sum-vec") {
		return Err("unknown integer scan window".into());
	}
	let dot = matches!(scan_window, "dot-array" | "dot-score" | "dot-vec");
	let sum = matches!(scan_window, "sum-array" | "sum-score" | "sum-vec");
	let negated = matches!(scan_window, "negated-array" | "negated-score" | "negated-vec" | "negated-vec-score");
	let numeric = dot || sum || negated;
	let array = matches!(
		scan_window,
		"array" | "dot-array" | "dot-score" | "sum-array" | "sum-score" | "negated-array" | "negated-score"
	);
	let long = numeric || (window != "short" && !array);
	if long
		&& !numeric
		&& (!matches!(window.as_str(), "baseline" | "parity" | "score") || native != "on")
	{
		return Err("long float window requires on and baseline, parity or score".into());
	}
	fs::write("window.txt", format!("{window}\n"))?;
	let mut parity = File::create_new("parity.tsv")?;
	writeln!(parity, "type\tlength\tpasses\tmode\tsum_bits")?;
	let mut within_limit = true;
	fs::write("native-mode.txt", format!("{native}\n"))?;
	let mut raw = File::create_new("samples.tsv")?;
	writeln!(raw, "round\ttype\tlength\tpasses\tmode\tns\tsum_bits")?;
	let receiver = if array { "array" } else { "vec" };
	println!("type\tlength\t{receiver}_build_and_start_ms\t{receiver}_scan_ns_per_element\tc_scan_ns_per_element\tpaired_{receiver}_over_c");
	for (kind, element, zero, add) in [
		("i64", "i % 31 - 12", "0", "total += values[j];"),
		(
			"f64",
			"((i % 31) as f64) * 0.1 + 0.125",
			"0.0",
			"total += values[j];",
		),
		("bool", "i % 3 == 0", "0", "if values[j] { total += 1; }"),
	] {
		if integer && kind != "i64" {
			continue;
		}
		if (numeric && kind == "bool") || (!integer && (negated || (long && !numeric)) && kind != "f64") {
			continue;
		}
		for n in [256, 4096, 65536] {
			let visits = if long { 1 << 23 } else { 1 << 18 };
			let k = visits / n;
			let passes = [0, k, 4 * k];
			let mut refs = [0; 3];
			for (idx, p) in passes.into_iter().enumerate() {
				let scan = if dot {
					let owner = |name: &str| {
						if array {
							format!("std::num::Array::from_{kind}_vec({name})")
						} else {
							name.to_owned()
						}
					};
					let right = if kind == "f64" {
						"((i % 17) as f64) * 0.125 - 0.5"
					} else {
						"i % 17 - 4"
					};
					include_str!("dot.rn.in")
						.replace("LEFT_ELEMENT", element)
						.replace("RIGHT_ELEMENT", right)
						.replace("LEFT_OWNER", &owner("left"))
						.replace("RIGHT_OWNER", &owner("right"))
				} else if sum || negated {
					let owner = if array {
						format!("std::num::Array::from_{kind}_vec(values)")
					} else {
						"values".to_owned()
					};
					let template = if negated {
						include_str!("negated-sum.rn.in")
					} else {
						include_str!("sum.rn.in")
					};
					template.replace("OWNER", &owner)
				} else if array {
					TEMPLATE.replace(
						"let total =",
						&format!(
							"let array = std::num::Array::from_{kind}_vec(values);\n\tlet total ="
						),
					)
				} else {
					TEMPLATE.to_owned()
				};
				let text = scan
					.replace("LENGTH", &n.to_string())
					.replace("PASSES", &p.to_string())
					.replace("ELEMENT", element)
					.replace("ZERO", zero)
					.replace(
						"ACCUMULATE",
						&if array {
							add.replace("values[j]", "array[j]")
						} else {
							add.to_owned()
						},
					);
				fs::write(format!("{kind}-{n}-{p}.rn"), text)?;
				refs[idx] = sample(&runner, &native, kind, n, p, true, false)?.1;
				let single = [native.as_str()];
				let modes: &[&str] = if long && !numeric {
					&["on", "off", "legacy"]
				} else {
					&single
				};
				for mode in modes {
					let bits = sample(&runner, mode, kind, n, p, false, *mode != "legacy")?.1;
					if bits != refs[idx] {
						return Err(
							format!("route/parity witness failed: {mode} {kind} {n} {p}").into(),
						);
					}
					writeln!(parity, "{kind}\t{n}\t{p}\t{mode}\t{bits:016x}")?;
				}
			}
			if window == "parity" {
				continue;
			}
			let mut ratios = Vec::new();
			let (mut builds, mut scans, mut c_scans) = (Vec::new(), Vec::new(), Vec::new());
			for round in 0..6 {
				let mut elapsed = [[0u64; 3]; 2];
				for position in 0..3 {
					let idx = if round < 3 {
						(position + round) % 3
					} else {
						(2 + round - position) % 3
					};
					let p = passes[idx];
					for actor in 0..2 {
						let mode = (round + idx + actor) % 2;
						let c = mode == 1;
						let (ns, bits) = sample(&runner, &native, kind, n, p, c, false)?;
						if refs[idx] != bits {
							return Err(format!("timed checksum mismatch: {kind} {n} {p}").into());
						}
						elapsed[mode][idx] = ns;
						writeln!(
							raw,
							"{round}\t{kind}\t{n}\t{p}\t{}\t{ns}\t{bits:016x}",
							if c { "c" } else { receiver }
						)?;
					}
				}
				builds.push(elapsed[0][0] as f64 / 1e6);
				for (times, estimates) in elapsed.iter().zip([&mut scans, &mut c_scans]) {
					estimates.push(
						(times[2] as f64 - times[1] as f64) / ((passes[2] - passes[1]) * n) as f64,
					);
				}
				if long && (scans[round] <= 0.0 || c_scans[round] <= 0.0) {
					return Err(
						format!("unresolved paired slope at {kind} {n} round {round}").into(),
					);
				}
				ratios.push(scans[round] / c_scans[round]);
			}
			let ratio = median(&mut ratios);
			if window == "i64-negated-vec-score" {
				within_limit &= ratio <= 6.0;
			} else if kind == "f64" {
				within_limit &= ratio <= 4.0;
			}
			println!(
				"{kind}\t{n}\t{:.4}\t{:.4}\t{:.4}\t{ratio:.4}",
				median(&mut builds),
				median(&mut scans),
				median(&mut c_scans)
			);
		}
	}
	if window == "i64-negated-vec-score" && !within_limit {
		return Err("integer negated vector scan/C exceeds 6.0".into());
	}
	if matches!(window.as_str(), "score" | "dot-score" | "sum-score" | "negated-score" | "negated-vec-score") && !within_limit {
		return Err("float scan/C exceeds 4.0".into());
	}
	Ok(())
}
