//! A signal to the controller drains every running stage and releases.
//! Its own test binary: the signal reaches every controller in the process.
mod common;
use anyhow::{Context, Result, ensure};
use rnx_final::controller::{self, Hooks, Settings};
use rnx_final::failure::Environment;
use rnx_final::receipt::invocation_id;
use rnx_final::scheduler::{Resources, Targets};
use serde_json::{Map, Value, json};
use std::fs::OpenOptions;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Real;
impl Hooks for Real {
	fn disk_check(&self, _: &Path, _: &Path, _: &Environment) -> Result<()> {
		Ok(())
	}
	fn disk_free(&self, _: &Path) -> Result<u64> {
		Ok(common::AMPLE_DISK_BYTES)
	}
	fn select(
		&self,
		_: &Path,
		_: &Path,
		_: Option<&[String]>,
		_: &str,
		_: &Environment,
	) -> Result<Value> {
		let stages: Vec<Value> = ["a", "b"]
			.iter()
			.map(|n| json!([n, ["python3", format!("test_{n}.py")]]))
			.collect();
		Ok(common::selection("explicit", json!("c"), json!(stages)))
	}
	fn check_selection(&self, _: &Value, _: &Path, _: &Environment) -> Result<()> {
		Ok(())
	}
	fn finalize(
		&self,
		_: &Value,
		_: &Map<String, Value>,
		_: &Path,
		_: &Environment,
	) -> Result<Value> {
		Ok(common::finalization())
	}
	fn resources(&self, name: &str, _: &[String], _: &Path, _: &Targets) -> Result<Resources> {
		Ok([name.to_string()].into())
	}
	fn weight(&self, _: &str, _: &[String], _: &Path) -> Result<usize> {
		Ok(1)
	}
	fn tools_identity(&self, _: &Settings) -> Result<Value> {
		Ok(json!({}))
	}
	fn compact(
		&self,
		_: &Value,
		_: &Map<String, Value>,
		_: &rnx_final::evidence::Owners,
		_: &Value,
	) -> Result<Value> {
		Ok(json!({"schema": 1, "candidate": "c", "roots": []}))
	}
}

fn interrupt_when_ready(fifo: &Path, stages: &[u8]) -> Result<Vec<i32>> {
	// On Linux the read-write open lets the reader start before the workers.
	let mut ready = OpenOptions::new()
		.read(true)
		.write(true)
		.custom_flags(libc::O_NONBLOCK)
		.open(fifo)?;
	let deadline = Instant::now() + Duration::from_secs(15);
	let mut pending = stages.to_vec();
	let mut pids = Vec::with_capacity(stages.len());
	while !pending.is_empty() {
		let remaining = deadline.saturating_duration_since(Instant::now());
		ensure!(
			!remaining.is_zero(),
			"stages still awaiting readiness: {pending:?}"
		);
		let mut fd = libc::pollfd {
			fd: ready.as_raw_fd(),
			events: libc::POLLIN,
			revents: 0,
		};
		// SAFETY: fd is a live descriptor and poll receives one initialized entry.
		let events = unsafe { libc::poll(&mut fd, 1, remaining.as_millis().max(1) as i32) };
		if events < 0 {
			let error = std::io::Error::last_os_error();
			if error.kind() == std::io::ErrorKind::Interrupted {
				continue;
			}
			return Err(error.into());
		}
		ensure!(events > 0, "stages still awaiting readiness: {pending:?}");
		ensure!(
			fd.revents == libc::POLLIN,
			"unexpected readiness event: {}",
			fd.revents
		);

		// Each worker publishes one atomic FIFO record with its name and PID.
		let mut record = [0; 5];
		ready.read_exact(&mut record)?;
		let stage = record[0];
		let slot = pending
			.iter()
			.position(|&name| name == stage)
			.with_context(|| format!("unexpected readiness from stage {}", char::from(stage)))?;
		let pid = i32::from_le_bytes(record[1..].try_into().unwrap());
		ensure!(
			pid > 0 && !pids.contains(&pid),
			"invalid or repeated detached PID {pid}"
		);
		ensure!(
			rnx_final::guardian::start_ticks(pid).is_some(),
			"detached child {pid} exited before readiness"
		);
		pending.swap_remove(slot);
		pids.push(pid);
	}
	// SAFETY: a signal to this process, which the controller handles.
	ensure!(
		unsafe { libc::kill(libc::getpid(), libc::SIGTERM) } == 0,
		"sending SIGTERM failed"
	);
	Ok(pids)
}

#[test]
fn a_signal_drains_every_running_stage() {
	let root = std::env::temp_dir().join(format!("rnx-final-signals-{}", invocation_id()));
	std::fs::create_dir(&root).unwrap();
	let root = root.canonicalize().unwrap();
	let git = |args: &[&str]| {
		assert!(
			std::process::Command::new("git")
				.arg("-C")
				.arg(&root)
				.args(args)
				.output()
				.unwrap()
				.status
				.success()
		)
	};
	git(&["init", "-q"]);
	std::fs::write(root.join(".gitignore"), "*\n").unwrap();
	let fifo = root.join("ready");
	assert!(
		std::process::Command::new("mkfifo")
			.arg(&fifo)
			.status()
			.unwrap()
			.success()
	);
	for name in ["a", "b"] {
		// Publish readiness after spawning the detached child the drain must reap.
		std::fs::write(root.join(format!("test_{name}.py")), format!(
			"import subprocess, time\np = subprocess.Popen(['sleep', '1000'], start_new_session=True)\nwith open('ready', 'wb', buffering=0) as ready:\n\tready.write(b'{name}' + p.pid.to_bytes(4, 'little'))\ntime.sleep(30)\n",
		)).unwrap();
	}
	let settings = Settings {
		root: root.clone(),
		out: root.join("final"),
		names: Some(vec!["a".into(), "b".into()]),
		scope: "explicit".into(),
		fresh: false,
		environment: std::env::vars().collect(),
		guardian: PathBuf::from(env!("CARGO_BIN_EXE_rnx-final")),
		started: Instant::now(),
		bootstrap: None,
		unit: None,
		hooks: Arc::new(Real),
		tokens: Some(4),
	};
	let started = Instant::now();
	let ready = fifo.clone();
	let signaller = std::thread::spawn(move || interrupt_when_ready(&ready, b"ab"));
	let r = controller::run(&settings).unwrap();
	let pids = signaller.join().unwrap().unwrap();
	assert!(
		started.elapsed() < Duration::from_secs(20),
		"the stages were not stopped"
	);
	assert_eq!(r["status"], "FAIL");
	assert!(
		r["error"]
			.as_str()
			.unwrap()
			.contains("interrupted by signal 15"),
		"{r}"
	);
	let mut exits: Vec<(String, i64)> = r["checks"]
		.as_array()
		.unwrap()
		.iter()
		.map(|c| {
			(
				c["name"].as_str().unwrap().into(),
				c["exit"].as_i64().unwrap(),
			)
		})
		.collect();
	exits.sort();
	assert_eq!(exits.len(), 2);
	assert!(exits.iter().all(|(_, e)| *e != 0), "{exits:?}");
	assert!(!root.join("final/jobserver.fifo").exists());
	assert_eq!(pids.len(), 2);
	for pid in pids {
		assert!(
			rnx_final::guardian::start_ticks(pid).is_none(),
			"detached grandchild {pid} survived"
		);
	}
	assert_eq!(
		serde_json::from_slice::<Value>(&std::fs::read(root.join("final/RELEASE.json")).unwrap())
			.unwrap()["status"],
		"PASS"
	);
	// An interrupted final releases, is not complete, and keeps bounded diagnostics.
	assert_eq!(
		(
			r["complete_final"].clone(),
			r["publication_eligible"].clone()
		),
		(json!(false), json!(false))
	);
	assert!(
		std::fs::metadata(root.join("final/DIAGNOSTICS.json"))
			.unwrap()
			.len()
			<= 4 * 1024 * 1024
	);
	rnx_final::evidence::abandon_diagnostics(&root.join("final")).unwrap();
	assert!(!root.join("final/DIAGNOSTICS.json").exists());

	// Signals that arrive during the terminal release are ignored: it completes.
	struct SignalledRelease;
	impl Hooks for SignalledRelease {
		fn disk_check(&self, _: &Path, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn disk_free(&self, _: &Path) -> Result<u64> {
			Ok(common::AMPLE_DISK_BYTES)
		}
		fn select(
			&self,
			_: &Path,
			_: &Path,
			_: Option<&[String]>,
			_: &str,
			_: &Environment,
		) -> Result<Value> {
			Ok(common::selection(
				"explicit",
				json!("c"),
				json!([["quick", ["python3", "test_quick.py"]]]),
			))
		}
		fn check_selection(&self, _: &Value, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn finalize(
			&self,
			_: &Value,
			_: &Map<String, Value>,
			_: &Path,
			_: &Environment,
		) -> Result<Value> {
			Ok(common::finalization())
		}
		fn resources(&self, name: &str, _: &[String], _: &Path, _: &Targets) -> Result<Resources> {
			Ok([name.to_string()].into())
		}
		fn weight(&self, _: &str, _: &[String], _: &Path) -> Result<usize> {
			Ok(1)
		}
		fn tools_identity(&self, _: &Settings) -> Result<Value> {
			Ok(json!({}))
		}
		fn release(&self, owner: &mut rnx_final::evidence::Owners) -> Result<Value> {
			// SAFETY: signals to this process, which the controller handles.
			unsafe {
				libc::kill(libc::getpid(), libc::SIGTERM);
				libc::kill(libc::getpid(), libc::SIGINT);
			}
			std::thread::sleep(Duration::from_millis(200));
			owner.release()
		}
	}
	std::fs::write(root.join("test_quick.py"), "pass\n").unwrap();
	let mut quiet = settings.clone();
	quiet.out = root.join("final-quiet");
	quiet.names = Some(vec!["quick".into()]);
	quiet.hooks = Arc::new(SignalledRelease);
	let r = controller::run(&quiet).unwrap();
	assert_eq!(r["status"], "PASS", "{r}");
	assert_eq!(
		serde_json::from_slice::<Value>(
			&std::fs::read(root.join("final-quiet/RELEASE.json")).unwrap()
		)
		.unwrap()["status"],
		"PASS"
	);
	// A signal while a wide stage is refused its tokens: the running stage
	// stops, the wide one never starts, and every token is back at close
	// (a lease still out would be reported as the run's error).
	struct Refused;
	impl Hooks for Refused {
		fn disk_check(&self, _: &Path, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn disk_free(&self, _: &Path) -> Result<u64> {
			Ok(common::AMPLE_DISK_BYTES)
		}
		fn select(
			&self,
			_: &Path,
			_: &Path,
			_: Option<&[String]>,
			_: &str,
			_: &Environment,
		) -> Result<Value> {
			Ok(common::selection(
				"explicit",
				json!("c"),
				json!([
					["a", ["python3", "test_a.py"]],
					["wide", ["python3", "test_quick.py"]]
				]),
			))
		}
		fn check_selection(&self, _: &Value, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn finalize(
			&self,
			_: &Value,
			_: &Map<String, Value>,
			_: &Path,
			_: &Environment,
		) -> Result<Value> {
			Ok(common::finalization())
		}
		fn resources(&self, name: &str, _: &[String], _: &Path, _: &Targets) -> Result<Resources> {
			Ok([name.to_string()].into())
		}
		fn weight(&self, name: &str, _: &[String], _: &Path) -> Result<usize> {
			Ok(if name == "wide" { 4 } else { 1 })
		}
		fn tools_identity(&self, _: &Settings) -> Result<Value> {
			Ok(json!({}))
		}
		fn compact(
			&self,
			_: &Value,
			_: &Map<String, Value>,
			_: &rnx_final::evidence::Owners,
			_: &Value,
		) -> Result<Value> {
			Ok(json!({"schema": 1, "candidate": "c", "roots": []}))
		}
	}
	let mut refused = settings.clone();
	refused.out = root.join("final-refused");
	refused.names = Some(vec!["a".into(), "wide".into()]);
	refused.hooks = Arc::new(Refused);
	refused.tokens = Some(4);
	let started = Instant::now();
	let signaller = std::thread::spawn(move || interrupt_when_ready(&fifo, b"a"));
	let r = controller::run(&refused).unwrap();
	let pids = signaller.join().unwrap().unwrap();
	assert!(rnx_final::guardian::start_ticks(pids[0]).is_none());
	assert!(
		started.elapsed() < Duration::from_secs(20),
		"the refused final did not stop"
	);
	let error = r["error"].as_str().unwrap();
	assert!(
		error.contains("interrupted by signal 15") && !error.contains("tokens"),
		"{error}"
	);
	let names: Vec<&str> = r["checks"]
		.as_array()
		.unwrap()
		.iter()
		.map(|c| c["name"].as_str().unwrap())
		.collect();
	assert_eq!(names, ["a"], "the refused stage started");
	assert!(!root.join("final-refused/jobserver.fifo").exists());
	let _ = std::fs::remove_dir_all(&root);
}
