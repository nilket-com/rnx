// Each sample includes a fresh process. Only the child command is timed.
use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::process::Command;
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const BUDGET: &str = "100000000000";
const MODES: [&str; 3] = ["c", "on", "off"];
// Each mode occupies each position twice at every size.
const ORDERS: [[usize; 3]; 6] = [
	[0, 1, 2],
	[1, 2, 0],
	[2, 0, 1],
	[2, 1, 0],
	[0, 2, 1],
	[1, 0, 2],
];

struct Sample {
	ns: u64,
	bits: u64,
	line: String,
}

fn sample(runner: &str, mode: &str, steps: u64, debug: bool) -> Result<Sample> {
	let mut cmd = if mode == "c" {
		Command::new(format!("./c-{steps}"))
	} else {
		let executable = if mode == "legacy" {
			std::env::var("RNX_TEST_LEGACY_FILE_ORACLE")?
		} else {
			runner.to_owned()
		};
		let mut rnx = Command::new(executable);
		rnx.args(["--color=never", "run", "--budget", BUDGET]);
		if mode != "legacy" {
			rnx.arg(format!("--native={mode}"));
		}
		if debug {
			rnx.arg("--debug-engine");
		}
		rnx.arg(format!("loop-{steps}.rn"));
		rnx
	};
	let start = Instant::now();
	let output = cmd.output()?;
	let ns = start.elapsed().as_nanos().try_into()?;
	let expected_stderr = if debug {
		format!("rnx: engine=execution native-requested={mode}\nrnx: result=Unit\n")
	} else {
		String::new()
	};
	if !output.status.success() || output.stderr != expected_stderr.as_bytes() {
		return Err(format!(
			"{cmd:?}: {}: {}",
			output.status,
			String::from_utf8_lossy(&output.stderr)
		)
		.into());
	}
	let line = String::from_utf8(output.stdout)?;
	let number: f64 = line
		.strip_suffix('\n')
		.ok_or("output must be a single line")?
		.parse()?;
	if !number.is_finite() {
		return Err(format!("non-finite recurrence at {steps} steps").into());
	}
	Ok(Sample {
		ns,
		bits: number.to_bits(),
		line,
	})
}

fn median(mut data: Vec<f64>) -> f64 {
	data.sort_by(f64::total_cmp);
	let mid = data.len() / 2;
	(data[mid] + data[(data.len() - 1) / 2]) / 2.0
}

// Median of all pairwise (time difference)/(step difference) estimates in a round.
fn slope(steps: &[u64], times: &[u64]) -> f64 {
	let mut slopes = Vec::new();
	for (j, &count) in steps.iter().enumerate() {
		for i in 0..j {
			slopes.push((times[j] as f64 - times[i] as f64) / (count - steps[i]) as f64);
		}
	}
	median(slopes)
}

fn main() -> Result<()> {
	let mut args = std::env::args().skip(1);
	let runner = args.next().ok_or("missing installed runner")?;
	let steps = args
		.map(|s| s.parse())
		.collect::<std::result::Result<Vec<u64>, _>>()?;
	if steps.len() < 3 || steps.windows(2).any(|p| p[0] >= p[1]) {
		return Err("need at least three strictly increasing loop lengths".into());
	}
	let mut reference = Vec::new();
	let mut parity = File::create_new("parity.tsv")?;
	writeln!(parity, "steps\tmode\tfloat_bits\tstdout")?;
	for &n in &steps {
		let c = sample(&runner, "c", n, false)?;
		let old = sample(&runner, "legacy", n, false)?;
		if c.bits != old.bits {
			return Err(
				format!("C and legacy differ at {n}: {} versus {}", c.line, old.line).into(),
			);
		}
		writeln!(parity, "{n}\tc\t{:016x}\t{}", c.bits, c.line.trim_end())?;
		writeln!(
			parity,
			"{n}\tlegacy\t{:016x}\t{}",
			old.bits,
			old.line.trim_end()
		)?;
		for mode in ["on", "off"] {
			let checked = sample(&runner, mode, n, true)?;
			if checked.line != old.line {
				return Err(format!("CLI parity failed in {mode} at {n}").into());
			}
			writeln!(
				parity,
				"{n}\t{mode}\t{:016x}\t{}",
				checked.bits,
				checked.line.trim_end()
			)?;
		}
		reference.push(old);
	}
	let mut raw = File::create_new("samples.tsv")?;
	writeln!(raw, "round\tsteps\tmode\tns\tfloat_bits")?;
	let mut summary = File::create_new("slopes.tsv")?;
	writeln!(
		summary,
		"round\tc_ns_per_step\ton_ns_per_step\toff_ns_per_step\ton_over_c\toff_over_on"
	)?;
	let mut by_mode = [Vec::new(), Vec::new(), Vec::new()];
	let mut on_over_c = Vec::new();
	let mut off_over_on = Vec::new();
	for round in 0..ORDERS.len() {
		let mut times = vec![vec![0; steps.len()]; MODES.len()];
		for position in 0..steps.len() {
			let i = if round % 2 == 0 {
				position
			} else {
				steps.len() - 1 - position
			};
			let n = steps[i];
			for m in ORDERS[(round + i) % ORDERS.len()] {
				let mode = MODES[m];
				let observed = sample(&runner, mode, n, false)?;
				if observed.bits != reference[i].bits
					|| (mode != "c" && observed.line != reference[i].line)
				{
					return Err(format!("timed output mismatch in {mode} at {n}").into());
				}
				times[m][i] = observed.ns;
				writeln!(
					raw,
					"{round}\t{n}\t{mode}\t{}\t{:016x}",
					observed.ns, observed.bits
				)?;
			}
		}
		let s = times.iter().map(|t| slope(&steps, t)).collect::<Vec<_>>();
		if s.iter().any(|v| *v <= 0.0) {
			return Err(format!("non-positive slope in round {round}: {s:?}").into());
		}
		for (group, value) in by_mode.iter_mut().zip(&s) {
			group.push(*value);
		}
		on_over_c.push(s[1] / s[0]);
		off_over_on.push(s[2] / s[1]);
		writeln!(
			summary,
			"{round}\t{}\t{}\t{}\t{}\t{}",
			s[0],
			s[1],
			s[2],
			s[1] / s[0],
			s[2] / s[1]
		)?;
	}
	let [c, on, off] = by_mode.map(median);
	println!("{{\"status\":\"PASS\",\"rounds\":{},\"steps\":{steps:?},\"budget\":{BUDGET},\"ns_per_step\":{{\"c\":{c},\"on\":{on},\"off\":{off}}},\"on_over_c\":{},\"off_over_on\":{}}}", ORDERS.len(), median(on_over_c), median(off_over_on));
	Ok(())
}
