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
	let mut cmd = if c {
		let mut cmd = Command::new(format!("./c-{kind}"));
		cmd.args([n.to_string(), passes.to_string()]);
		cmd
	} else {
		let mut cmd = Command::new(runner);
		cmd.args(["--color=never", "run", "--budget", "100000000000"]);
		if native == "legacy" {
			cmd.arg("--engine=legacy");
		} else {
			cmd.arg(format!("--native={native}"));
		}
		if route {
			cmd.arg("--debug-engine");
		}
		cmd.arg(format!("{kind}-{n}-{passes}.rn"));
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

fn main() -> Result<()> {
	let runner = std::env::args().nth(1).ok_or("missing installed runner")?;
	let native = std::env::args().nth(2).ok_or("missing native mode")?;
	if !matches!(native.as_str(), "on" | "off") {
		return Err("native mode must be on or off".into());
	}
	let window = std::env::args().nth(3).unwrap_or_else(|| "short".into());
	let long = window != "short";
	if long && (!matches!(window.as_str(), "baseline" | "parity" | "score") || native != "on") {
		return Err("long float window requires on and baseline, parity or score".into());
	}
	fs::write("window.txt", format!("{window}\n"))?;
	let mut parity = File::create_new("parity.tsv")?;
	writeln!(parity, "type\tlength\tpasses\tmode\tsum_bits")?;
	let mut within_limit = true;
	fs::write("native-mode.txt", format!("{native}\n"))?;
	let mut raw = File::create_new("samples.tsv")?;
	writeln!(raw, "round\ttype\tlength\tpasses\tmode\tns\tsum_bits")?;
	println!("type\tlength\tvec_build_and_start_ms\tvec_scan_ns_per_element\tc_scan_ns_per_element\tpaired_vec_over_c");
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
		if long && kind != "f64" {
			continue;
		}
		for n in [256, 4096, 65536] {
			let visits = if long { 1 << 23 } else { 1 << 18 };
			let k = visits / n;
			let passes = [0, k, 4 * k];
			let mut refs = [0; 3];
			for (idx, p) in passes.into_iter().enumerate() {
				let text = TEMPLATE
					.replace("LENGTH", &n.to_string())
					.replace("PASSES", &p.to_string())
					.replace("ELEMENT", element)
					.replace("ZERO", zero)
					.replace("ACCUMULATE", add);
				fs::write(format!("{kind}-{n}-{p}.rn"), text)?;
				refs[idx] = sample(&runner, &native, kind, n, p, true, false)?.1;
				let single = [native.as_str()];
				let modes: &[&str] = if long {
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
							if c { "c" } else { "vec" }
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
			within_limit &= ratio <= 4.0;
			println!(
				"{kind}\t{n}\t{:.4}\t{:.4}\t{:.4}\t{ratio:.4}",
				median(&mut builds),
				median(&mut scans),
				median(&mut c_scans)
			);
		}
	}
	if window == "score" && !within_limit {
		return Err("float vector/C exceeds 4.0".into());
	}
	Ok(())
}
