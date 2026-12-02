//! Recovery after a final is killed outright: every stage's descendants,
//! detached ones included, are gone before any root is released; and a
//! guardian killed without its completion record makes recovery refuse.
mod common;
use anyhow::Result;
use rnx_final::controller::{self, Hooks, Settings};
use rnx_final::evidence::{self, Ledger};
use rnx_final::failure::Environment;
use rnx_final::guardian::{self, Process, read_record, start_ticks};
use rnx_final::receipt::invocation_id;
use rnx_final::scheduler::{Resources, Targets};
use serde_json::{Map, Value, json};
use std::fs::{File, OpenOptions};
use std::io::Read as _;
use std::os::fd::AsRawFd as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct OneStage;
impl Hooks for OneStage {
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
			json!([["a", ["python3", "test_a.py"]]]),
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
}

fn checkout() -> PathBuf {
	let root = std::env::temp_dir().join(format!("rnx-final-recovery-{}", invocation_id()));
	std::fs::create_dir(&root).unwrap();
	let root = root.canonicalize().unwrap();
	assert!(
		std::process::Command::new("git")
			.arg("-C")
			.arg(&root)
			.args(["init", "-q"])
			.output()
			.unwrap()
			.status
			.success()
	);
	std::fs::write(root.join(".gitignore"), "*\n").unwrap();
	root
}

fn run_controller(root: PathBuf) -> ! {
	let settings = Settings {
		root: root.clone(),
		out: root.join("final"),
		names: Some(vec!["a".into()]),
		scope: "explicit".into(),
		fresh: false,
		environment: std::env::vars().collect(),
		guardian: PathBuf::from(env!("CARGO_BIN_EXE_rnx-final")),
		started: Instant::now(),
		bootstrap: None,
		unit: None,
		hooks: Arc::new(OneStage),
		tokens: Some(2),
	};
	panic!(
		"controller returned before the test killed it: {:#?}",
		controller::run(&settings)
	);
}

/// Run the assertions in their own process under a subreaper. It only drains
/// after that process exits, so a panic cannot strand even a detached sleep,
/// and its cleanup cannot stand in for the recovery being tested.
fn recovery_case(test: &str, check: fn(&Path, &mut Child, Process)) {
	if let Some(root) = std::env::var_os("RNX_RECOVERY_CONTROLLER") {
		run_controller(root.into());
	}
	if std::env::var_os("RNX_RECOVERY_CASE").is_some() {
		let root = std::env::current_dir().unwrap();
		let mut ready = readiness_fifo(&root);
		let mut controller = Command::new(std::env::current_exe().unwrap())
			.args(["--exact", test, "--nocapture", "--test-threads=1"])
			.env("RNX_RECOVERY_CONTROLLER", &root)
			.spawn()
			.unwrap();
		let grandchild = wait_for_stage(&mut ready, &mut controller);
		check(&root, &mut controller, grandchild);
		std::fs::write(root.join("checked"), test).unwrap();
		return;
	}
	let root = checkout();
	let log = File::create(root.join("fixture.log")).unwrap();
	let command = [
		std::env::current_exe()
			.unwrap()
			.to_str()
			.unwrap()
			.to_owned(),
		"--exact".into(),
		test.into(),
		"--nocapture".into(),
		"--test-threads=1".into(),
	];
	// The nested controller owns its own two-token pool. Give it no outer
	// stage flags, routing paths or jobserver environment.
	let mut env: Vec<_> = ["PATH", "HOME", "TMPDIR"]
		.into_iter()
		.filter_map(|key| std::env::var_os(key).map(|value| (key.into(), value)))
		.collect();
	env.push(("RNX_RECOVERY_CASE".into(), "1".into()));
	let outcome = guardian::spawn(
		Path::new(env!("CARGO_BIN_EXE_rnx-final")),
		&root,
		&command,
		&root,
		&env,
		log.try_clone().unwrap(),
		log,
	)
	.unwrap()
	.wait(None)
	.unwrap();
	let output = std::fs::read_to_string(root.join("fixture.log")).unwrap();
	// An --exact filter matching no test also returns success.
	let checked = std::fs::read_to_string(root.join("checked")).is_ok_and(|name| name == test);
	let registry = root.join("target/final-owners");
	if registry.is_dir() {
		// The enclosing guardian has now drained the entire fixture, including
		// writers deliberately left outside the stage group by the refusal test.
		assert!(
			read_record(&outcome.record)
				.unwrap()
				.completion
				.value()
				.is_some()
		);
		evidence::recover(&registry, |_, _| Ok(())).unwrap();
	}
	std::fs::remove_dir_all(&root).unwrap();
	assert!(
		outcome.status == 0 && outcome.stopped.is_none() && checked,
		"{outcome:?}\n{output}"
	);
}

fn readiness_fifo(root: &Path) -> File {
	let fifo = root.join("pids");
	assert!(
		Command::new("mkfifo")
			.arg(&fifo)
			.status()
			.unwrap()
			.success()
	);
	// On Linux opening both ends lets the reader start before the writer.
	let ready = OpenOptions::new()
		.read(true)
		.write(true)
		.open(fifo)
		.unwrap();
	std::fs::write(
		root.join("test_a.py"),
		r#"import signal, subprocess
p = subprocess.Popen(['sleep', 'infinity'], start_new_session=True)
with open('pids', 'wb', buffering=0) as ready:
    ready.write(p.pid.to_bytes(4, 'little'))
signal.pause()
"#,
	)
	.unwrap();
	ready
}

fn wait_for_stage(ready: &mut File, controller: &mut Child) -> Process {
	let controller_fd = guardian::pidfd(controller.id() as i32).unwrap();
	let mut fds = [controller_fd.as_raw_fd(), ready.as_raw_fd()].map(|fd| libc::pollfd {
		fd,
		events: libc::POLLIN,
		revents: 0,
	});
	loop {
		// SAFETY: both descriptors are live and the array has two entries.
		if unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) } >= 0 {
			break;
		}
		let error = std::io::Error::last_os_error();
		assert_eq!(error.kind(), std::io::ErrorKind::Interrupted, "{error}");
	}
	if fds[0].revents != 0 {
		panic!(
			"controller exited before stage readiness: {}",
			controller.wait().unwrap()
		);
	}
	assert_eq!(fds[1].revents, libc::POLLIN);
	let mut bytes = [0; 4];
	ready.read_exact(&mut bytes).unwrap();
	let pid = i32::from_le_bytes(bytes);
	Process {
		pid,
		started: start_ticks(pid).expect("detached sleep exists at readiness"),
	}
}

fn ledger(root: &Path) -> (PathBuf, Ledger) {
	let registry = root.join("target/final-owners");
	let path = std::fs::read_dir(&registry)
		.unwrap()
		.flatten()
		.map(|e| e.path())
		.find(|p| p.to_string_lossy().ends_with(".owner.json"))
		.unwrap();
	(
		path.clone(),
		serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap(),
	)
}

fn guard_record(groups: &Path) -> PathBuf {
	std::fs::read_dir(groups)
		.unwrap()
		.flatten()
		.map(|e| e.path())
		.find(|p| {
			p.file_name()
				.unwrap()
				.to_string_lossy()
				.starts_with("GUARD-")
		})
		.unwrap()
}

#[test]
fn a_killed_controller_is_recovered_only_after_its_stage_is_drained() {
	recovery_case(
		"a_killed_controller_is_recovered_only_after_its_stage_is_drained",
		assert_drained,
	);
}

fn assert_drained(root: &Path, controller: &mut Child, grandchild: Process) {
	controller.kill().unwrap();
	controller.wait().unwrap();
	let (_, row) = ledger(root);
	let routing = PathBuf::from(&row.roots[0].path);
	assert!(routing.exists());
	// Recovery drains first: when the drain step runs, the root is still there.
	let registry = root.join("target/final-owners");
	let drained_with_root = std::sync::Mutex::new(None);
	evidence::recover(&registry, |groups, ledger| {
		guardian::drain_registry(groups, ledger)?;
		*drained_with_root.lock().unwrap() = Some((guardian::alive(&grandchild), routing.exists()));
		Ok(())
	})
	.unwrap();
	assert_eq!(
		*drained_with_root.lock().unwrap(),
		Some((false, true)),
		"(grandchild alive, root present) when the drain returned"
	);
	assert!(!routing.exists(), "the root is released after the drain");
}

#[test]
fn a_guardian_killed_without_its_record_makes_recovery_refuse() {
	recovery_case(
		"a_guardian_killed_without_its_record_makes_recovery_refuse",
		assert_refused,
	);
}

fn assert_refused(root: &Path, controller: &mut Child, grandchild: Process) {
	let (_, row) = ledger(root);
	let groups = PathBuf::from(&row.groups);
	let record = read_record(&guard_record(&groups)).unwrap();
	// Pin all three fixture processes while the stage is waiting.
	let stage = record.stage.value().unwrap();
	let processes = [&record.guardian, stage, &grandchild];
	let handles = processes.map(|p| guardian::pidfd(p.pid).unwrap());
	// The guardian dies outright first, then the controller: nothing drains.
	assert!(guardian::signal(&record.guardian, libc::SIGKILL).unwrap());
	controller.kill().unwrap();
	controller.wait().unwrap();
	let routing = PathBuf::from(&row.roots[0].path);
	let error =
		evidence::recover(&root.join("target/final-owners"), guardian::drain_registry).unwrap_err();
	assert!(
		error.to_string().contains("stage drain incomplete"),
		"{error:#}"
	);
	assert!(
		routing.exists(),
		"no root is released without a completed drain or an ended unit"
	);
	// Recovery already drained the stage group. This fixture also owns the
	// detached sleep. Wait for every writer before releasing its ledger.
	assert!(
		guardian::wait_exit(&handles[1], Some(Duration::ZERO)).unwrap(),
		"recovery returned with a live stage"
	);
	assert!(guardian::signal(&grandchild, libc::SIGKILL).unwrap());
	let receipts = evidence::recover(&root.join("target/final-owners"), |_, _| {
		for handle in &handles {
			anyhow::ensure!(guardian::wait_exit(handle, None)?);
		}
		Ok(())
	})
	.unwrap();
	assert_eq!(receipts.len(), 1);
	for entry in row.roots {
		assert!(
			!Path::new(&entry.path).try_exists().unwrap(),
			"{}",
			entry.path
		);
	}
}
