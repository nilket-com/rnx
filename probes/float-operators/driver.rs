use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::process::Command;
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Answer = (u64, u64);

struct Window {
	args: Vec<String>,
	trips: u64,
}

fn sample(
	runner: &str,
	pilot: &str,
	window: &Window,
	mode: &str,
	check_route: bool,
) -> Result<(u64, Answer)> {
	let mut cmd = if mode == "c" {
		let mut cmd = Command::new("./reference");
		cmd.arg(pilot).args(&window.args);
		cmd
	} else {
		let executable = if mode == "legacy" {
			std::env::var("RNX_TEST_LEGACY_FILE_ORACLE")?
		} else {
			runner.to_owned()
		};
		let mut cmd = Command::new(executable);
		cmd.args(["--color=never", "run", "--budget", "100000000000"]);
		if mode != "legacy" {
			cmd.arg(format!("--native={mode}"));
			if check_route {
				cmd.arg("--debug-engine");
			}
		}
		cmd.arg(format!("{pilot}-{}-{}.rn", window.args[0], window.trips));
		if pilot == "deviation" {
			cmd.arg("centre");
		}
		cmd
	};
	let start = Instant::now();
	let output = cmd.output()?;
	let wall = start.elapsed().as_nanos().try_into()?;
	let stderr = String::from_utf8(output.stderr)?;
	if !output.status.success() {
		return Err(format!("{cmd:?} exited {}: {stderr}", output.status).into());
	}
	let ns = if mode == "c" {
		stderr.trim_end().parse()?
	} else {
		let expected = if check_route && mode != "legacy" {
			format!("rnx: engine=execution native-requested={mode}\nrnx: result=Unit\n")
		} else {
			String::new()
		};
		if stderr != expected {
			return Err(format!("{cmd:?} stderr: {stderr}").into());
		}
		wall
	};
	let stdout = String::from_utf8(output.stdout)?;
	let (count, value) = stdout
		.trim_end()
		.split_once(' ')
		.ok_or("expected count and value")?;
	let trips = count.parse::<u64>()?;
	if trips != window.trips {
		return Err(format!("{cmd:?}: expected {} trips, got {trips}", window.trips).into());
	}
	Ok((ns, (trips, value.parse::<f64>()?.to_bits())))
}

fn median(mut values: [f64; 6]) -> f64 {
	values.sort_by(f64::total_cmp);
	(values[2] + values[3]) / 2.0
}

fn measure(
	runner: &str,
	pilot: &str,
	length: u64,
	windows: [Window; 3],
	parity_only: bool,
	parity: &mut File,
	samples: &mut File,
) -> Result<f64> {
	let mut answers = [(0, 0); 3];
	for (idx, window) in windows.iter().enumerate() {
		let source = if pilot == "deviation" {
			include_str!("deviation.rn.in")
				.replace("LENGTH", &window.args[0])
				.replace("PASSES", &window.args[1])
		} else {
			include_str!("decay.rn.in").replace(
				"THRESHOLD",
				if window.args[0] == "1" {
					"1.0"
				} else {
					&window.args[0]
				},
			)
		};
		std::fs::write(
			format!("{pilot}-{}-{}.rn", window.args[0], window.trips),
			source,
		)?;
		answers[idx] = sample(runner, pilot, window, "c", false)?.1;
		for mode in ["on", "off", "legacy"] {
			let (_, answer) = sample(runner, pilot, window, mode, true)?;
			if answer != answers[idx] {
				return Err(format!(
					"parity: {mode} {pilot} {length} {idx} {answer:?}, C {:?}",
					answers[idx]
				)
				.into());
			}
			writeln!(
				parity,
				"{pilot}\t{length}\t{idx}\t{mode}\t{}\t{:016x}",
				answer.0, answer.1
			)?;
		}
	}
	if parity_only {
		return Ok(0.0);
	}
	let mut slopes = [[0.0; 6]; 2];
	let mut ratios = [0.0; 6];
	let visits = (windows[2].trips - windows[1].trips) as f64;
	for round in 0..6 {
		let mut ns = [[0; 3]; 2];
		for position in 0..3 {
			let idx = if round < 3 {
				(round + position) % 3
			} else {
				(round + 2 - position) % 3
			};
			for turn in 0..2 {
				let actor = (round + idx + turn) % 2;
				let mode = ["on", "c"][actor];
				let (time, answer) = sample(runner, pilot, &windows[idx], mode, false)?;
				if answer != answers[idx] {
					return Err(format!("timed checksum: {pilot} {length} {idx} {mode}").into());
				}
				writeln!(
					samples,
					"{pilot}\t{length}\t{round}\t{idx}\t{mode}\t{time}\t{}\t{:016x}",
					answer.0, answer.1
				)?;
				ns[actor][idx] = time;
			}
		}
		for actor in 0..2 {
			let delta = ns[actor][2] as f64 - ns[actor][1] as f64;
			if delta <= 0.0 {
				return Err(format!(
					"nonpositive slope: {pilot} {length} round {round} actor {actor}"
				)
				.into());
			}
			slopes[actor][round] = delta / visits;
		}
		ratios[round] = slopes[0][round] / slopes[1][round];
	}
	let ratio = median(ratios);
	println!(
		"{pilot}\t{length}\t{:.6}\t{:.6}\t{ratio:.6}",
		median(slopes[0]),
		median(slopes[1])
	);
	Ok(ratio)
}

fn main() -> Result<()> {
	let args: Vec<_> = std::env::args().skip(1).collect();
	let (runner, parity_only, limit) = match args.as_slice() {
		[r, mode] if mode == "baseline" || mode == "parity" => (r, mode == "parity", None),
		[r, mode, cap] if mode == "score" => {
			let cap: f64 = cap.parse()?;
			if !cap.is_finite() || cap <= 0.0 {
				return Err("invalid score limit".into());
			}
			(r, false, Some(cap))
		}
		_ => return Err("expected runner and baseline|parity|score LIMIT".into()),
	};
	let mut parity = File::create_new("parity.tsv")?;
	let mut samples = File::create_new("samples.tsv")?;
	writeln!(parity, "pilot\tlength\twindow\troute\ttrips\tbits")?;
	writeln!(
		samples,
		"pilot\tlength\tround\twindow\troute\tns\ttrips\tbits"
	)?;
	println!("pilot\tlength\tnative_ns_per_trip\tc_ns_per_trip\tpaired_native_over_c");
	let mut ratios = Vec::new();
	for length in [256, 4096, 65536] {
		let windows = [0, 1 << 23, 1 << 25].map(|trips| Window {
			args: vec![
				length.to_string(),
				(trips / length).to_string(),
				"1.375".into(),
			],
			trips,
		});
		ratios.push(measure(
			runner,
			"deviation",
			length,
			windows,
			parity_only,
			&mut parity,
			&mut samples,
		)?);
	}
	let windows =
		[("1", 0), ("0.5", 5_814_541), ("0.25", 11_629_081)].map(|(stop, trips)| Window {
			args: vec![stop.into(), "1.00000011920928955078125".into()],
			trips,
		});
	ratios.push(measure(
		runner,
		"decay",
		0,
		windows,
		parity_only,
		&mut parity,
		&mut samples,
	)?);
	if let Some(cap) = limit {
		if ratios.iter().any(|&ratio| ratio > cap) {
			return Err(format!("a paired median exceeded {cap}").into());
		}
	}
	Ok(())
}
