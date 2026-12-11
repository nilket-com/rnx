//! Bounded child runs for paired-engine contracts.
//!
//! A contract compares the execution engine against the legacy engine run live
//! on the same case, so no expected output is stored. Each engine runs one case
//! in a separate child process of this test binary, selected by its exact
//! `#[ignore]` child test name.
use super::*;
use serde_json::Value as Json;
use std::{ffi::OsStr, os::unix::process::CommandExt};

/// Byte limit for each captured stream and for the observation file.
pub(super) const CAP: usize = 2 << 20;
const STDERR_EXCERPT: usize = 1024;
const WALL: Duration = Duration::from_secs(20);

/// One completed child: its observation envelope and captured streams.
pub(super) struct Run {
	pub(super) observation: Json,
	pub(super) stdout: Vec<u8>,
	pub(super) stderr: Vec<u8>,
	pub(super) timing: Option<ChildTiming>,
}

pub(super) struct ChildTiming {
	pub(super) wall: f64,
	pub(super) cpu: f64,
}

struct ChildLimits {
	cpu: u64,
	wall: Duration,
	measure_cpu: bool,
}

/// Run the child test `selector` in a new `folder`, with a cleared environment
/// plus `env`, and return the observation it wrote to `folder/observation.json`,
/// whose path is passed in the variable `result_var`.
///
/// The child runs under `prlimit` in its own process group. It is killed if it
/// exceeds the wall-clock limit or either stream exceeds [`CAP`]; a killed or
/// failing child fails the calling test. Streams and a receipt are retained in
/// `folder`.
pub(super) fn run_child(
	selector: &str,
	label: &str,
	folder: &Path,
	result_var: &str,
	env: &[(&str, &OsStr)],
) -> Run {
	run_bounded_child(
		selector,
		label,
		folder,
		result_var,
		env,
		ChildLimits {
			cpu: 15,
			wall: WALL,
			measure_cpu: false,
		},
	)
}

pub(super) fn run_child_with_limits(
	selector: &str,
	label: &str,
	folder: &Path,
	result_var: &str,
	env: &[(&str, &OsStr)],
	cpu_seconds: u64,
	wall: Duration,
) -> Run {
	run_bounded_child(
		selector,
		label,
		folder,
		result_var,
		env,
		ChildLimits {
			cpu: cpu_seconds,
			wall,
			measure_cpu: true,
		},
	)
}

fn run_bounded_child(
	selector: &str,
	label: &str,
	folder: &Path,
	result_var: &str,
	env: &[(&str, &OsStr)],
	limits: ChildLimits,
) -> Run {
	let ChildLimits {
		cpu: cpu_seconds,
		wall,
		measure_cpu,
	} = limits;
	fs::create_dir_all(folder).unwrap();
	let result = folder.join("observation.json");
	let mut command = if measure_cpu {
		let mut timed = Command::new("/usr/bin/time");
		timed.args(["-f", "%U %S", "-o", "cpu.txt", "--", "/usr/bin/prlimit"]);
		timed
	} else {
		Command::new("/usr/bin/prlimit")
	};
	command
		.arg(format!("--cpu={cpu_seconds}"))
		.args(["--as=2147483648", "--fsize=2097152", "--core=0", "--"])
		.arg(std::env::current_exe().unwrap())
		.args(["--exact", selector, "--ignored", "--nocapture", "--quiet"])
		.process_group(0)
		.env_clear()
		.env("PATH", "/usr/bin:/bin")
		.env("LANG", "C.UTF-8")
		.env("TZ", "UTC")
		.env(result_var, &result)
		.current_dir(folder)
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	for (key, value) in env {
		command.env(key, value);
	}
	let mut child = command.spawn().unwrap();
	let group = child.id();
	let exceeded = Arc::new(AtomicBool::new(false));
	let flag = exceeded.clone();
	let pipe = child.stdout.take().unwrap();
	let stdout = std::thread::spawn(move || drain(pipe, flag, group));
	let flag = exceeded.clone();
	let pipe = child.stderr.take().unwrap();
	let stderr = std::thread::spawn(move || drain(pipe, flag, group));
	let start = Instant::now();
	let started_ms = unix_ms();

	let (completed, exit) = std::sync::mpsc::channel();
	let timer = std::thread::spawn(move || {
		if matches!(
			exit.recv_timeout(wall),
			Err(std::sync::mpsc::RecvTimeoutError::Timeout)
		) {
			let fired = unix_ms();
			let sample = storage_sample(fired);
			let mut snapshot = process_snapshot(group);
			// With CPU measurement the group leader is GNU time. Sample its
			// actual test child too, before killing either process.
			if measure_cpu {
				if let Ok(children) =
					fs::read_to_string(format!("/proc/{group}/task/{group}/children"))
				{
					for pid in children
						.split_whitespace()
						.filter_map(|s| s.parse::<u32>().ok())
					{
						snapshot.push_str(&format!("; child {}", process_snapshot(pid)));
					}
				}
			}
			let kill_requested = unix_ms();
			kill_group(group);
			Some((snapshot, fired, kill_requested, sample))
		} else {
			None
		}
	});
	// Exit and stream EOF drive completion; the one-shot deadline also covers
	// descendants that retain a pipe after their immediate parent exits.
	let status = child.wait().unwrap();
	let exit_observed = unix_ms();
	let stdout = stdout.join().unwrap();
	let stderr = stderr.join().unwrap();
	let drained = unix_ms();
	let _ = completed.send(());
	let snapshot = timer.join().unwrap();
	let timeout = snapshot.is_some();
	if let Some(path) = std::env::var_os("RNX_FINAL_STORAGE_SAMPLE") {
		use std::io::Write;
		let directory = std::env::var_os("RNX_FINAL_WAIT_DIR")
			.map(PathBuf::from)
			.unwrap_or_else(|| PathBuf::from(path).parent().unwrap().to_owned());
		let report = directory.join(format!("STORAGE-bounded-{}.jsonl", std::process::id()));
		let entry = serde_json::json!({"case":label,"selector":selector,"started_ms":started_ms,"deadline_fired_ms":snapshot.as_ref().map(|x|x.1),"wait_return_ms":snapshot.as_ref().map_or(drained,|x|x.1),"deadline_kill_requested_ms":snapshot.as_ref().map(|x|x.2),"exit_observed_ms":exit_observed,"drain_observed_ms":drained,"storage":snapshot.as_ref().map_or_else(||storage_sample(drained),|x|x.3.clone())});
		fs::OpenOptions::new()
			.create(true)
			.append(true)
			.open(report)
			.unwrap()
			.write_all(format!("{entry}\n").as_bytes())
			.unwrap();
	}
	let deadline = snapshot
		.map(|(s,fired,kill,sample)| format!("deadline_proc: {s}\ndeadline_fired_ms={fired} deadline_wake_ms={fired} kill_requested_ms={kill} storage={sample}\n"))
		.unwrap_or_default();
	let stream_limit = exceeded.load(Ordering::Relaxed);
	let stop = timeout || stream_limit;
	let elapsed = start.elapsed();
	fs::write(folder.join("stdout"), &stdout).unwrap();
	fs::write(folder.join("stderr"), &stderr).unwrap();
	fs::write(
		folder.join("receipt.txt"),
		format!(
			"case:{label}\nrc:{status}\nstop:{stop}\nelapsed:{:?}\ntimeout:{}\nstream_limit:{}\nexit_observed_ms={exit_observed} drain_observed_ms={drained}\n{deadline}",
			elapsed, timeout, stream_limit
		),
	)
	.unwrap();
	if stop || !status.success() {
		let case = env
			.iter()
			.filter(|(key, _)| key.ends_with("_ENGINE") || key.ends_with("_CASE"))
			.collect::<std::vec::Vec<_>>();
		let excerpt = String::from_utf8_lossy(&stderr[..stderr.len().min(STDERR_EXCERPT)]);
		panic!(
			"bounded child {selector}: {label}, case={case:?}, status={status}, elapsed={elapsed:?}, timeout={timeout}, stream_limit={stream_limit}, {deadline}exit_observed_ms={exit_observed} drain_observed_ms={drained} stderr={excerpt:?} ({} bytes captured)",
			stderr.len(),
		);
	}
	assert!(fs::metadata(&result).unwrap().len() <= CAP as u64);
	let observation = serde_json::from_slice(&fs::read(&result).unwrap()).unwrap();
	let timing = measure_cpu.then(|| {
		let text = fs::read_to_string(folder.join("cpu.txt")).unwrap();
		let cpu: Vec<f64> = text
			.split_whitespace()
			.map(|field| field.parse().unwrap())
			.collect();
		assert_eq!(cpu.len(), 2);
		ChildTiming {
			wall: elapsed.as_secs_f64(),
			cpu: cpu[0] + cpu[1],
		}
	});
	Run {
		observation,
		stdout,
		stderr,
		timing,
	}
}

fn unix_ms() -> u64 {
	std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.unwrap()
		.as_millis() as u64
}

fn storage_sample(at: u64) -> Json {
	let sample = std::env::var_os("RNX_FINAL_STORAGE_SAMPLE")
		.and_then(|path| fs::read(path).ok())
		.and_then(|bytes| serde_json::from_slice::<Json>(&bytes).ok());
	match sample.and_then(|row| Some((row["unix_ms"].as_u64()?, row))) {
		Some((time, row)) => {
			serde_json::json!({"age_ms":i128::from(at)-i128::from(time),"sample":row})
		}
		None => Json::String("unavailable".into()),
	}
}

/// The libtest leader normally waits for its test thread. Include every task
/// present at the deadline so the receipt identifies the worker's wait too.
fn process_snapshot(pid: u32) -> String {
	let tasks = PathBuf::from(format!("/proc/{pid}/task"));
	let mut tids = std::vec![pid];
	if let Ok(entries) = fs::read_dir(&tasks) {
		tids.extend(
			entries
				.flatten()
				.filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok()),
		);
	}
	tids.sort_unstable();
	tids.dedup();
	let mut snapshot = format!("pid={pid}");
	for tid in tids {
		let task = tasks.join(tid.to_string());
		let stat = fs::read_to_string(task.join("stat")).unwrap_or_default();
		// The parenthesized comm can itself contain spaces and closing parentheses.
		let mut fields = stat
			.rsplit_once(')')
			.map_or("", |(_, tail)| tail)
			.split_whitespace();
		let state = fields.next().unwrap_or("unavailable");
		let utime = fields.nth(10).unwrap_or("unavailable");
		let stime = fields.next().unwrap_or("unavailable");
		let read = |name| {
			fs::read_to_string(task.join(name))
				.map(|s| s.trim().to_owned())
				.unwrap_or_else(|e| format!("unavailable({:?})", e.kind()))
		};
		let wchan = read("wchan");
		let syscall = read("syscall");
		snapshot.push_str(&format!(" [tid={tid} state={state} utime_ticks={utime} stime_ticks={stime} wchan={wchan} syscall={syscall}]"));
	}
	snapshot
}

fn kill_group(group: u32) {
	let _ = Command::new("/usr/bin/kill")
		.args(["-KILL", "--", &format!("-{group}")])
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.status();
}

fn drain(mut pipe: impl Read, exceeded: Arc<AtomicBool>, group: u32) -> Vec<u8> {
	let mut bytes = Vec::new();
	let mut buf = [0; 4096];
	loop {
		let n = pipe.read(&mut buf).unwrap();
		if n == 0 {
			break;
		}
		let room = CAP - bytes.len();
		bytes.extend_from_slice(&buf[..n.min(room)]);
		if n > room && !exceeded.swap(true, Ordering::Relaxed) {
			kill_group(group);
		}
	}
	bytes
}

#[test]
#[ignore = "internal child for blocking bounds controls"]
fn blocking_wait_child() {
	match std::env::var("V4_ORACLE_MODE").unwrap().as_str() {
		"timeout" => {
			let (_sender, receiver) = std::sync::mpsc::channel::<()>();
			receiver.recv().unwrap();
		}
		"stream" => {
			std::eprintln!("bounded stderr witness");
			use std::io::Write as _;
			let _ = std::io::stdout().write_all(&std::vec![b'x'; CAP + 4096]);
		}
		"success" => {
			fs::write(
				std::env::var_os("V4_ORACLE_RESULT").unwrap(),
				b"{\"ok\":true}",
			)
			.unwrap();
		}
		_ => panic!("invalid bounds control"),
	}
}

#[test]
#[ignore = "explicit bounds regression for the native contract supervisor"]
fn blocking_wait_controls() {
	let root = std::path::PathBuf::from(std::env::var_os("GAP_OUT").unwrap());
	let selector = "experimental_core::tests::gap_hunt::live_oracle::blocking_wait_child";
	let mut row_differences = super::ContractRows::default();
	row_differences.check("success", |_diagnostic| {
		let success = run_child_with_limits(
			selector,
			"success",
			&root.join("success"),
			"V4_ORACLE_RESULT",
			&[("V4_ORACLE_MODE", "success".as_ref())],
			5,
			Duration::from_secs(5),
		);
		assert_eq!(success.observation, serde_json::json!({"ok":true}));
	});
	for (mode, wall) in [
		("timeout", Duration::from_millis(250)),
		("stream", Duration::from_secs(5)),
	] {
		row_differences.check(mode, |_diagnostic| {
			let folder = root.join(mode);
			let failed = std::panic::catch_unwind(|| {
				run_child_with_limits(
					selector,
					mode,
					&folder,
					"V4_ORACLE_RESULT",
					&[
						("V4_ORACLE_MODE", mode.as_ref()),
						("V4_ORACLE_ENGINE", "control".as_ref()),
						("V4_ORACLE_CASE", "1".as_ref()),
					],
					5,
					wall,
				)
			});
			let Err(failure) = failed else {
				panic!("{mode}: required stop missing")
			};
			let message = failure.downcast_ref::<std::string::String>().unwrap();
			assert!(message.contains(&format!("bounded child {selector}: {mode}")));
			for field in [
				"V4_ORACLE_ENGINE",
				"V4_ORACLE_CASE",
				"status=",
				"elapsed=",
				"timeout=",
				"stream_limit=",
				"stderr=",
			] {
				assert!(message.contains(field), "{message}");
			}
			if mode == "stream" {
				assert!(message.contains("bounded stderr witness"), "{message}");
			}
			let receipt = fs::read_to_string(folder.join("receipt.txt")).unwrap();
			assert!(receipt.contains("stop:true\n"));
			assert!(receipt.contains(if mode == "timeout" {
				"timeout:true\nstream_limit:false\n"
			} else {
				"timeout:false\nstream_limit:true\n"
			}));
			if mode == "timeout" {
				let snapshot = receipt
					.lines()
					.find_map(|line| line.strip_prefix("deadline_proc: "))
					.unwrap();
				assert!(message.contains(snapshot), "{message}");
				for field in [
					"deadline_fired_ms=",
					"kill_requested_ms=",
					"exit_observed_ms=",
					"drain_observed_ms=",
					"storage=",
				] {
					assert!(
						message.contains(field) && receipt.contains(field),
						"{message}"
					);
				}
				// GNU time can itself be delayed before it forks the worker.
				// Check the group leader and every child present at expiry.
				for process in snapshot.split("; child ") {
					for field in [
						"pid=",
						"[tid=",
						"state=",
						"utime_ticks=",
						"stime_ticks=",
						"wchan=",
						"syscall=",
					] {
						let value = process
							.split_whitespace()
							.find_map(|word| word.strip_prefix(field))
							.unwrap();
						assert!(!value.is_empty() && value != "unavailable", "{process}");
						if field.ends_with("_ticks=") {
							value.parse::<u64>().unwrap();
						}
					}
				}
			} else {
				assert!(!receipt.contains("deadline_proc:"));
			}
			for stream in ["stdout", "stderr"] {
				assert!(fs::metadata(folder.join(stream)).unwrap().len() <= CAP as u64);
			}
		});
	}
	row_differences.finish();
	std::println!("CONTRACT ENGINE both");
	std::println!("CONTRACT ROWS 3");
}
