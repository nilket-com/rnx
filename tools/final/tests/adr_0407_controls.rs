//! ADR 0407 Controls 1-4 + Compare Digest Control:
//! - Control 1: separated `rune-suite` full Cargo-vs-direct runtime
//!   environment parity (all 25 Cargo/rustup/package/SSL variables), JSON
//!   executable binding, copy isolation against in-place target overwrites
//!   including a real `dlopen`-loaded `cdylib`, build-script native search path
//!   fallback, exact `cwd`-only Cargo config precedence (`config` before
//!   `config.toml`), real custom runner execution on both Cargo and direct
//!   routes, stale/wrong/missing refusal, production failure diagnostics +
//!   accounted build-area copy scratch & `LAUNCH_ACCOUNTING.json`, real Cargo
//!   cancellation on the shared FIFO, and noncooperative SIGKILL FIFO
//!   reconciliation.
//! - Control 2: per-command leases inside `rune-suite`, all-or-nothing
//!   exclusive barrier with mandatory blocking outside-client acquire (zero
//!   partial reservation, zero deadlock, zero sleep race), cancellation
//!   recovery verified by physical FIFO token count, and Cargo fallback with
//!   native contracts enabled preserving the verified `--no-run` binary handoff.
//! - Control 3: Config B lanes, moved target directories inside build area,
//!   cleanup removal, and toolchain lane separation.
//! - Control 4: pure-Rust command-owned CPU-seconds accounting with
//!   overlapping siblings (including canceled/drained siblings), real
//!   `child::run` canceled CPU attribution, controller-written `SCHEDULE.json`
//!   with nested `CHILDREN.json` and required-`CHILDREN.json` enforcement,
//!   0406 backward compatibility, and admission invariance.
//! - Compare control: single-read digest verification and required `discovered`
//!   arrays on `rune-suite` ignored-test parity, refusing tampered `0-test.log`.

mod common;

use anyhow::Result;
use job_budget::fifo::{Client, Pool};
use rnx_final::build_targets::{self, BuildTargets, Route};
use rnx_final::catalogue;
use rnx_final::child::{self, Done, Stopper, discovered};
use rnx_final::compare::{compare, compare_native_contracts, verified_rune_suite_ignored};
use rnx_final::controller::{self, Hooks, SCORED_POOL_WIDTH, Settings, StageCall};
use rnx_final::failure::Environment;
use rnx_final::guardian;
use rnx_final::receipt::{atomic_json, digest, invocation_id};
use rnx_final::rune_suite::{
	ChildRunner, LeasePool, ParsedTestCommand, RunnerPolicy, ToolchainRuntimeInfo, bind_artifacts,
	ignored_tests_in_log, load_workspace_metadata, parse_test_artifacts, resolve_runner_policy,
	run_separated_commands, run_separated_commands_with_contracts, test_argv,
	test_runtime_environment, verify_bound_artifact,
};
use rnx_final::schedule::{self, ChildTrace, JobserverEvent, PoolObservation, Schedule};
use rnx_final::scheduler::{self, Resources, Targets};
use rnx_final::stage;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

struct SandboxDir(PathBuf);

impl SandboxDir {
	fn new(prefix: &str) -> Self {
		let path = std::env::temp_dir().join(format!("{prefix}-{}", invocation_id()));
		fs::create_dir_all(&path).unwrap();
		Self(path)
	}

	fn path(&self) -> &Path {
		&self.0
	}
}

impl Drop for SandboxDir {
	fn drop(&mut self) {
		let _ = fs::remove_dir_all(&self.0);
	}
}

/// Scrubbed base environment for ADR 0407 fixtures: strips all outer final
/// variables and jobserver settings so every fixture starts clean even when
/// executed inside `final-controls` of a live final.
fn current_env() -> Environment {
	std::env::vars()
		.filter(|(k, _)| {
			!k.starts_with("RNX_FINAL")
				&& !matches!(
					k.as_str(),
					"MAKEFLAGS"
						| "CARGO_MAKEFLAGS"
						| "MFLAGS"
						| "CARGO_BUILD_JOBS"
						| "RUST_TEST_THREADS"
				)
		})
		.collect()
}

fn repo_root() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("../..")
		.canonicalize()
		.unwrap()
}

fn rnx_final_bin() -> PathBuf {
	PathBuf::from(env!("CARGO_BIN_EXE_rnx-final"))
}

fn self_helper_cmd() -> Vec<String> {
	vec![
		std::env::current_exe()
			.unwrap()
			.to_string_lossy()
			.into_owned(),
		"--exact".into(),
		"adr_0407_process_helper".into(),
		"--ignored".into(),
		"--nocapture".into(),
	]
}

fn self_user_cpu_seconds() -> f64 {
	let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
	// SAFETY: valid pointer to MaybeUninit<rusage>.
	let rc = unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) };
	assert_eq!(rc, 0);
	// SAFETY: getrusage succeeded.
	let usage = unsafe { usage.assume_init() };
	usage.ru_utime.tv_sec as f64 + usage.ru_utime.tv_usec as f64 * 1e-6
}

fn burn_user_cpu(seconds: f64) {
	let target = self_user_cpu_seconds() + seconds;
	let mut acc: u64 = 1;
	while self_user_cpu_seconds() < target {
		for _ in 0..50_000 {
			acc = acc.wrapping_mul(6364136223846793005).wrapping_add(1);
		}
		std::hint::black_box(acc);
	}
}

/// Pure-Rust self-re-exec helper used by Controls 1 and 4 (zero Python).
#[test]
#[ignore = "helper invoked via self-re-exec by ADR 0407 controls"]
fn adr_0407_process_helper() {
	let mode = std::env::var("RNX_0407_HELPER_MODE").unwrap_or_default();
	match mode.as_str() {
		"burn_child" => {
			let secs: f64 = std::env::var("RNX_0407_BURN_SECS")
				.unwrap()
				.parse()
				.unwrap();
			burn_user_cpu(secs);
			if std::env::var("RNX_0407_HANG").is_ok_and(|v| v == "1") {
				std::thread::sleep(Duration::from_secs(30));
			}
		}
		"heavy_with_child" => {
			let cmd = self_helper_cmd();
			let mut child = Command::new(&cmd[0])
				.args(&cmd[1..])
				.env("RNX_0407_HELPER_MODE", "burn_child")
				.env("RNX_0407_BURN_SECS", "0.30")
				.spawn()
				.unwrap();
			burn_user_cpu(0.30);
			let status = child.wait().unwrap();
			assert!(status.success(), "burn_child failed: {status}");
		}
		"sleep_only" => {
			std::thread::sleep(Duration::from_millis(550));
		}
		"burn_then_hang" => {
			let ready = std::env::var("RNX_0407_READY_FILE").unwrap();
			let cmd = self_helper_cmd();
			let mut child = Command::new(&cmd[0])
				.args(&cmd[1..])
				.env("RNX_0407_HELPER_MODE", "burn_child")
				.env("RNX_0407_BURN_SECS", "0.25")
				.env("RNX_0407_HANG", "1")
				.spawn()
				.unwrap();
			burn_user_cpu(0.25);
			std::thread::sleep(Duration::from_millis(150));
			fs::write(&ready, "ready\n").unwrap();
			let _ = child.wait();
			std::thread::sleep(Duration::from_secs(30));
		}
		"noncooperative_fifo_thief" => {
			// Deliberately ignores SIGTERM and sleeps after acquiring a real
			// FIFO token so only SIGKILL terminates it without returning its token.
			let makeflags = std::env::var("MAKEFLAGS").unwrap();
			let client = Client::from_environment(Some(&makeflags), Some("1"))
				.unwrap()
				.unwrap();
			let _permit = client.acquire(1).unwrap();
			let ready = std::env::var("RNX_0407_READY_FILE").unwrap();
			fs::write(&ready, "stolen\n").unwrap();
			std::mem::forget(_permit);
			std::thread::sleep(Duration::from_secs(60));
		}
		"sigterm_ignoring_sleeper" => {
			// Ignore SIGTERM so a guardian with a short drain_deadline hits
			// its forced-drain path (guardian.rs:460-465) and reports an
			// incomplete drain without a completion record.
			// SAFETY: SIG_IGN is a valid async-signal-safe disposition.
			unsafe {
				libc::signal(libc::SIGTERM, libc::SIG_IGN);
			}
			if let Ok(ready) = std::env::var("RNX_0407_READY_FILE") {
				fs::write(&ready, "ready\n").unwrap();
			}
			std::thread::sleep(Duration::from_secs(60));
		}
		"stage_with_children" => {
			let guardian_exe = PathBuf::from(std::env::var("RNX_0407_GUARDIAN_EXE").unwrap());
			let groups_dir = PathBuf::from(std::env::var("RNX_0407_INNER_GROUPS").unwrap());
			let children_out = PathBuf::from(std::env::var("RNX_0407_CHILDREN_OUT").unwrap());
			let stopper = Arc::new(Stopper::default());
			let runner = Arc::new(ChildRunner::new(guardian_exe, groups_dir, stopper).unwrap());
			let base_env = current_env();
			let cmd = self_helper_cmd();
			let cwd = std::env::current_dir().unwrap();
			std::thread::scope(|s| {
				for (label, secs) in [("inner-a", "0.25"), ("inner-b", "0.25")] {
					let r = Arc::clone(&runner);
					let mut e = base_env.clone();
					e.insert("RNX_0407_HELPER_MODE".into(), "burn_child".into());
					e.insert("RNX_0407_BURN_SECS".into(), secs.into());
					let c = cmd.clone();
					let d = cwd.clone();
					let log_path = children_out.parent().unwrap().join(format!("{label}.log"));
					s.spawn(move || {
						let f = OpenOptions::new()
							.write(true)
							.create_new(true)
							.open(&log_path)
							.unwrap();
						let err = f.try_clone().unwrap();
						let out = r
							.run_command(
								"run",
								label,
								&c,
								&d,
								&e,
								f,
								err,
								Duration::from_secs(30),
								true,
							)
							.unwrap();
						assert_eq!(out.status, 0);
					});
				}
			});
			atomic_json(&children_out, &runner.records()).unwrap();
		}
		other => panic!("unexpected RNX_0407_HELPER_MODE={other:?}"),
	}
}

fn assert_physical_fifo_conserved(pool: Pool, capacity: usize) {
	let all = pool
		.take(capacity)
		.unwrap()
		.expect("every physical FIFO token byte must be present after drain");
	pool.give(all).unwrap();
	pool.close().unwrap();
}

fn parse_env_dump(text: &str) -> BTreeMap<String, String> {
	let mut map = BTreeMap::new();
	for line in text.lines() {
		if let Some((k, v)) = line.split_once('=') {
			map.insert(k.to_owned(), v.to_owned());
		}
	}
	map
}

// ============================================================================
// Control 1: Full runtime environment parity (all 25 Cargo/rustup/package/SSL
// variables), exact cwd-only Cargo config precedence (`config` > `config.toml`),
// real custom runner execution, real `dlopen`-loaded `cdylib` surviving an
// in-place live-target overwrite, build-script native search path fallback,
// build-area copy scratch & `LAUNCH_ACCOUNTING.json`, diagnostic survival,
// real Cargo cancellation on the shared FIFO, and noncooperative SIGKILL
// FIFO reconciliation.
// ============================================================================

#[test]
fn control_1_cargo_versus_direct_fixture_matches_full_runtime_environment_and_lists() {
	let work_dir = SandboxDir::new("rnx-0407-c1-fixture");
	let ws = work_dir.path().join("ws");
	let pkg = ws.join("crates/fixture_pkg");
	fs::create_dir_all(pkg.join("src")).unwrap();
	fs::create_dir_all(pkg.join("tests")).unwrap();

	fs::write(
		ws.join("Cargo.toml"),
		"[workspace]\nmembers = [\"crates/fixture_pkg\"]\nresolver = \"2\"\n",
	)
	.unwrap();
	fs::write(
		pkg.join("Cargo.toml"),
		concat!(
			"[package]\n",
			"name = \"fixture_pkg\"\n",
			"version = \"0.3.7-rc.1\"\n",
			"edition = \"2024\"\n",
			"authors = [\"Alice <a@example.com>\", \"Bob\"]\n",
			"description = \"runtime env parity fixture\"\n",
			"homepage = \"https://example.com/fixture\"\n",
			"license = \"MIT\"\n",
			"repository = \"https://example.com/fixture.git\"\n",
			"rust-version = \"1.85\"\n",
		),
	)
	.unwrap();
	fs::write(
		pkg.join("src/main.rs"),
		"fn main() { println!(\"HELPER_BIN_OK\"); }\n",
	)
	.unwrap();
	fs::write(
		pkg.join("src/lib.rs"),
		concat!(
			"pub fn value() -> u32 { 42 }\n\n",
			"#[cfg(test)]\n",
			"mod unit {\n",
			"\t#[test]\n",
			"\tfn unit_alpha() { assert_eq!(super::value(), 42); }\n\n",
			"\t#[test]\n",
			"\t#[ignore = \"control 1 ignored unit\"]\n",
			"\tfn unit_ignored_case() { panic!(\"should stay ignored\"); }\n",
			"}\n",
		),
	)
	.unwrap();
	fs::write(
		pkg.join("tests/runtime_contract.rs"),
		concat!(
			"use std::env;\n",
			"use std::fs;\n",
			"use std::process::Command;\n\n",
			"#[test]\n",
			"fn observe_runtime_contract() {\n",
			"\tlet out_path = env::var(\"OBSERVE_OUT\").expect(\"OBSERVE_OUT\");\n",
			"\tlet cwd = env::current_dir().unwrap().canonicalize().unwrap();\n",
			"\tlet bin_exe = env::var(\"CARGO_BIN_EXE_fixture_pkg\")\n",
			"\t\t.expect(\"CARGO_BIN_EXE_fixture_pkg\");\n",
			"\tlet bin_out = Command::new(&bin_exe).output().unwrap();\n",
			"\tassert!(bin_out.status.success());\n",
			"\tlet bin_stdout = String::from_utf8_lossy(&bin_out.stdout).trim().to_owned();\n",
			"\tlet mut vars: Vec<(String, String)> = env::vars().collect();\n",
			"\tvars.sort();\n",
			"\tlet mut out = format!(\"__CWD__={}\\n__BIN_STDOUT__={}\\n\", cwd.display(), bin_stdout);\n",
			"\tfor (k, v) in vars {\n",
			"\t\tout.push_str(&format!(\"{k}={v}\\n\"));\n",
			"\t}\n",
			"\tfs::write(out_path, out).unwrap();\n",
			"}\n\n",
			"#[test]\n",
			"fn filter_match_keep() {\n",
			"\tassert_eq!(fixture_pkg::value(), 42);\n",
			"}\n\n",
			"#[test]\n",
			"#[ignore = \"control 1 ignored integration\"]\n",
			"fn integration_ignored_case() {\n",
			"\tpanic!(\"should stay ignored\");\n",
			"}\n",
		),
	)
	.unwrap();

	let target_cargo = work_dir.path().join("target-cargo");
	let target_direct = work_dir.path().join("target-direct");
	let obs_cargo = work_dir.path().join("obs-cargo.txt");
	let obs_direct = work_dir.path().join("obs-direct.txt");
	let tc_flag = catalogue::cargo_arg();
	let tc_name = catalogue::stable_toolchain();

	// Minimal clean base environment (matching `env -i HOME PATH`).
	let mut minimal_env = Environment::new();
	minimal_env.insert("HOME".into(), std::env::var("HOME").unwrap());
	minimal_env.insert("PATH".into(), std::env::var("PATH").unwrap());

	// --- 1. Cargo route from minimal `env -i HOME PATH` ---
	let cargo_list = Command::new("cargo")
		.current_dir(&ws)
		.args([
			tc_flag,
			"test",
			"--offline",
			"-p",
			"fixture_pkg",
			"--test",
			"runtime_contract",
			"--",
			"--list",
		])
		.env_clear()
		.envs(&minimal_env)
		.env("CARGO_TARGET_DIR", &target_cargo)
		.output()
		.unwrap();
	assert!(
		cargo_list.status.success(),
		"{}",
		String::from_utf8_lossy(&cargo_list.stderr)
	);
	let cargo_listed = discovered(&String::from_utf8_lossy(&cargo_list.stdout)).unwrap();

	let cargo_run = Command::new("cargo")
		.current_dir(&ws)
		.args([
			tc_flag,
			"test",
			"--offline",
			"-p",
			"fixture_pkg",
			"--test",
			"runtime_contract",
			"--",
			"--test-threads=2",
		])
		.env_clear()
		.envs(&minimal_env)
		.env("CARGO_TARGET_DIR", &target_cargo)
		.env("OBSERVE_OUT", &obs_cargo)
		.output()
		.unwrap();
	assert!(
		cargo_run.status.success(),
		"{}",
		String::from_utf8_lossy(&cargo_run.stderr)
	);
	let cargo_ignored =
		ignored_tests_in_log(&cargo_listed, &String::from_utf8_lossy(&cargo_run.stdout));

	// --- 2. Direct separated route from the exact same minimal base env ---
	let cmd: Vec<String> = [
		"cargo",
		tc_flag,
		"test",
		"--offline",
		"-p",
		"fixture_pkg",
		"--test",
		"runtime_contract",
		"--",
		"--test-threads=2",
	]
	.into_iter()
	.map(String::from)
	.collect();
	let parsed = ParsedTestCommand::parse(&cmd).unwrap();
	let build_out = Command::new(&parsed.build_command[0])
		.current_dir(&ws)
		.args(&parsed.build_command[1..])
		.env_clear()
		.envs(&minimal_env)
		.env("CARGO_TARGET_DIR", &target_direct)
		.output()
		.unwrap();
	assert!(
		build_out.status.success(),
		"{}",
		String::from_utf8_lossy(&build_out.stderr)
	);

	let built = parse_test_artifacts(
		&String::from_utf8_lossy(&build_out.stdout),
		&parsed,
		Some(&target_direct),
	)
	.unwrap();
	assert!(built.unsupported_runtime_reason.is_none());
	assert_eq!(built.tests.len(), 1);
	assert!(built.bins.contains_key("fixture_pkg"));

	let snap = work_dir.path().join("bound");
	let (bound, snap_bytes) =
		bind_artifacts(&built, &snap, &target_direct, &target_direct.join("debug")).unwrap();
	assert!(snap_bytes > 0);
	verify_bound_artifact(&bound[0]).unwrap();

	let toolchain = ToolchainRuntimeInfo::query(Some(tc_name), &minimal_env).unwrap();
	let pkg_meta =
		load_workspace_metadata(&ws.join("Cargo.toml"), Some(tc_name), &minimal_env).unwrap();
	let run_env = test_runtime_environment(
		&minimal_env,
		&bound[0],
		&toolchain,
		pkg_meta.get(&bound[0].original.manifest_path),
		&[(
			"OBSERVE_OUT".into(),
			obs_direct.to_string_lossy().into_owned(),
		)],
	)
	.unwrap();

	let policy =
		resolve_runner_policy(&toolchain.host, &ws, parsed.has_config_flag, &run_env).unwrap();
	let RunnerPolicy::Direct(cfg_runner) = policy else {
		panic!("expected Direct runner policy, got {policy:?}");
	};

	let list_argv = test_argv(&bound[0], cfg_runner.as_deref(), &parsed.list_args());
	let direct_list = Command::new(&list_argv[0])
		.current_dir(&bound[0].original.package_dir)
		.args(&list_argv[1..])
		.env_clear()
		.envs(&run_env)
		.output()
		.unwrap();
	assert!(direct_list.status.success());
	let direct_listed = discovered(&String::from_utf8_lossy(&direct_list.stdout)).unwrap();

	let run_argv = test_argv(&bound[0], cfg_runner.as_deref(), &parsed.run_args());
	let direct_run = Command::new(&run_argv[0])
		.current_dir(&bound[0].original.package_dir)
		.args(&run_argv[1..])
		.env_clear()
		.envs(&run_env)
		.output()
		.unwrap();
	assert!(
		direct_run.status.success(),
		"{}",
		String::from_utf8_lossy(&direct_run.stderr)
	);
	let direct_ignored =
		ignored_tests_in_log(&direct_listed, &String::from_utf8_lossy(&direct_run.stdout));

	assert_eq!(cargo_listed, direct_listed, "listed tests must match");
	assert_eq!(cargo_ignored, direct_ignored, "ignored tests must match");
	assert_eq!(cargo_ignored, vec!["integration_ignored_case".to_owned()]);

	// --- Full environment comparison (ALL keys & values, short named volatile list) ---
	let mut cargo_vars = parse_env_dump(&fs::read_to_string(&obs_cargo).unwrap());
	let mut direct_vars = parse_env_dump(&fs::read_to_string(&obs_direct).unwrap());

	// Verify the volatile keys separately, then strip ONLY that short named list.
	let cargo_ld = cargo_vars.remove("LD_LIBRARY_PATH").unwrap();
	let direct_ld = direct_vars.remove("LD_LIBRARY_PATH").unwrap();
	let direct_ld_entries: Vec<PathBuf> = std::env::split_paths(&direct_ld).collect();
	assert_eq!(direct_ld_entries[0], bound[0].bound_deps_dir);
	assert!(
		!direct_ld_entries
			.iter()
			.any(|p| p.starts_with(&target_direct)),
		"live Cargo target dir leaked into LD_LIBRARY_PATH: {direct_ld_entries:?}"
	);
	let cargo_ld_suffix: Vec<PathBuf> = std::env::split_paths(&cargo_ld)
		.filter(|p| !p.starts_with(&target_cargo))
		.collect();
	assert_eq!(
		&direct_ld_entries[1..],
		cargo_ld_suffix.as_slice(),
		"LD_LIBRARY_PATH sysroot/rustlib suffix must match Cargo"
	);

	let cargo_bin = cargo_vars.remove("CARGO_BIN_EXE_fixture_pkg").unwrap();
	let direct_bin = direct_vars.remove("CARGO_BIN_EXE_fixture_pkg").unwrap();
	assert!(Path::new(&cargo_bin).starts_with(&target_cargo));
	assert_eq!(Path::new(&direct_bin), bound[0].bound_bins["fixture_pkg"].0);

	cargo_vars.remove("OBSERVE_OUT");
	direct_vars.remove("OBSERVE_OUT");
	// CARGO_TARGET_DIR was passed only to the Cargo route to separate target dirs.
	cargo_vars.remove("CARGO_TARGET_DIR");
	// `CARGO_TARGET_TMPDIR` is compile-time `env!()` (absent in runtime env), so
	// every remaining key & value — including all 25 Cargo/rustup/PKG/SSL vars —
	// MUST be 100% identical!
	assert_eq!(
		cargo_vars, direct_vars,
		"full runtime environment mismatch between Cargo and direct routes"
	);
	// Sanity-check key toolchain & metadata vars are actually present and non-empty.
	assert_eq!(direct_vars["CARGO"], toolchain.cargo_bin.to_string_lossy());
	assert_eq!(direct_vars["RUSTUP_TOOLCHAIN"], toolchain.toolchain_name);
	assert_eq!(direct_vars["RUSTUP_TOOLCHAIN_SOURCE"], "cli");
	assert_eq!(direct_vars["RUST_RECURSION_COUNT"], "1");
	assert_eq!(
		direct_vars["CARGO_PKG_AUTHORS"],
		"Alice <a@example.com>:Bob"
	);
	assert_eq!(direct_vars["CARGO_PKG_VERSION_PRE"], "rc.1");
	assert_eq!(direct_vars["CARGO_PKG_RUST_VERSION"], "1.85");

	// --- 2b. Symlinked RUSTUP_HOME loader path parity (matching a live final's home/.rustup symlink) ---
	let real_rustup_home = std::env::var("RUSTUP_HOME")
		.map(PathBuf::from)
		.unwrap_or_else(|_| PathBuf::from(&minimal_env["HOME"]).join(".rustup"));
	if real_rustup_home.is_dir() {
		let real_rustup_canon = fs::canonicalize(&real_rustup_home).unwrap();
		let linked_parent = work_dir.path().join("linked-final-home");
		fs::create_dir_all(&linked_parent).unwrap();
		let linked_rustup = linked_parent.join(".rustup");
		std::os::unix::fs::symlink(&real_rustup_canon, &linked_rustup).unwrap();
		let mut linked_env = minimal_env.clone();
		linked_env.insert(
			"RUSTUP_HOME".into(),
			linked_rustup.to_string_lossy().into_owned(),
		);
		let obs_cargo_sym = work_dir.path().join("obs-cargo-symlink.txt");
		let obs_direct_sym = work_dir.path().join("obs-direct-symlink.txt");
		let cargo_sym_run = Command::new("cargo")
			.current_dir(&ws)
			.args([
				tc_flag,
				"test",
				"--offline",
				"-p",
				"fixture_pkg",
				"--test",
				"runtime_contract",
				"--",
				"--test-threads=2",
			])
			.env_clear()
			.envs(&linked_env)
			.env("CARGO_TARGET_DIR", &target_cargo)
			.env("OBSERVE_OUT", &obs_cargo_sym)
			.output()
			.unwrap();
		assert!(
			cargo_sym_run.status.success(),
			"{}",
			String::from_utf8_lossy(&cargo_sym_run.stderr)
		);
		let linked_tc = ToolchainRuntimeInfo::query(Some(tc_name), &linked_env).unwrap();
		let linked_run_env = test_runtime_environment(
			&linked_env,
			&bound[0],
			&linked_tc,
			pkg_meta.get(&bound[0].original.manifest_path),
			&[(
				"OBSERVE_OUT".into(),
				obs_direct_sym.to_string_lossy().into_owned(),
			)],
		)
		.unwrap();
		let direct_sym_run = Command::new(&run_argv[0])
			.current_dir(&bound[0].original.package_dir)
			.args(&run_argv[1..])
			.env_clear()
			.envs(&linked_run_env)
			.output()
			.unwrap();
		assert!(
			direct_sym_run.status.success(),
			"{}",
			String::from_utf8_lossy(&direct_sym_run.stderr)
		);
		let cargo_sym_ld = parse_env_dump(&fs::read_to_string(&obs_cargo_sym).unwrap())
			.remove("LD_LIBRARY_PATH")
			.unwrap();
		let direct_sym_ld = parse_env_dump(&fs::read_to_string(&obs_direct_sym).unwrap())
			.remove("LD_LIBRARY_PATH")
			.unwrap();
		let cargo_sym_suffix: Vec<PathBuf> = std::env::split_paths(&cargo_sym_ld)
			.filter(|p| !p.starts_with(&target_cargo))
			.collect();
		let direct_sym_entries: Vec<PathBuf> = std::env::split_paths(&direct_sym_ld).collect();
		assert_eq!(
			&direct_sym_entries[1..],
			cargo_sym_suffix.as_slice(),
			"LD_LIBRARY_PATH under symlinked RUSTUP_HOME must match Cargo"
		);
		assert!(
			direct_sym_entries
				.iter()
				.any(|p| p.starts_with(&linked_rustup)),
			"expected symlinked RUSTUP_HOME toolchain lib entry in LD_LIBRARY_PATH: {direct_sym_entries:?}"
		);
	}

	// --- 3. Exact cwd-only Cargo config search + `config` over `config.toml` ---
	let runner_a = work_dir.path().join("runner-from-config.sh");
	let runner_b = work_dir.path().join("runner-from-toml.sh");
	let runner_member = work_dir.path().join("runner-member-decoy.sh");
	fs::write(
		&runner_a,
		"#!/bin/sh\necho \"FROM_CONFIG\" >> \"$RUNNER_MARKER\"\nexec \"$@\"\n",
	)
	.unwrap();
	fs::write(
		&runner_b,
		"#!/bin/sh\necho \"FROM_TOML\" >> \"$RUNNER_MARKER\"\nexec \"$@\"\n",
	)
	.unwrap();
	fs::write(
		&runner_member,
		"#!/bin/sh\necho \"FROM_MEMBER_DECOY\" >> \"$RUNNER_MARKER\"\nexec \"$@\"\n",
	)
	.unwrap();
	for s in [&runner_a, &runner_b, &runner_member] {
		fs::set_permissions(s, fs::Permissions::from_mode(0o755)).unwrap();
	}

	// Member-only `.cargo/config.toml` must be IGNORED by both Cargo (at ws) and direct!
	fs::create_dir_all(pkg.join(".cargo")).unwrap();
	fs::write(
		pkg.join(".cargo/config.toml"),
		format!(
			"[target.{}]\nrunner = [\"{}\"]\n",
			toolchain.host,
			runner_member.display()
		),
	)
	.unwrap();
	let runner_key = format!(
		"CARGO_TARGET_{}_RUNNER",
		toolchain.host.to_ascii_uppercase().replace(['-', '.'], "_")
	);
	let mut clean_env = run_env.clone();
	clean_env.remove(&runner_key);
	assert_eq!(
		resolve_runner_policy(&toolchain.host, &ws, false, &clean_env).unwrap(),
		RunnerPolicy::Direct(None),
		"member-only .cargo/config.toml must be ignored when invoked from workspace root"
	);

	// When BOTH `.cargo/config` AND `.cargo/config.toml` exist at cwd, Cargo chooses `config`!
	fs::create_dir_all(ws.join(".cargo")).unwrap();
	fs::write(
		ws.join(".cargo/config"),
		format!(
			"[target.{}]\nrunner = [\"{}\"]\n",
			toolchain.host,
			runner_a.display()
		),
	)
	.unwrap();
	fs::write(
		ws.join(".cargo/config.toml"),
		format!(
			"[target.{}]\nrunner = [\"{}\"]\n",
			toolchain.host,
			runner_b.display()
		),
	)
	.unwrap();
	let resolved = resolve_runner_policy(&toolchain.host, &ws, false, &clean_env).unwrap();
	let RunnerPolicy::Direct(Some(direct_runner)) = resolved else {
		panic!("expected Direct runner from .cargo/config, got {resolved:?}");
	};
	assert_eq!(direct_runner, vec![runner_a.display().to_string()]);

	let marker_cargo = work_dir.path().join("runner-marker-cargo.txt");
	let marker_direct = work_dir.path().join("runner-marker-direct.txt");
	let cargo_runner_out = Command::new("cargo")
		.current_dir(&ws)
		.args([
			tc_flag,
			"test",
			"--offline",
			"-p",
			"fixture_pkg",
			"--test",
			"runtime_contract",
			"filter_match_keep",
		])
		.env_clear()
		.envs(&minimal_env)
		.env("CARGO_TARGET_DIR", &target_cargo)
		.env("RUNNER_MARKER", &marker_cargo)
		.output()
		.unwrap();
	assert!(
		cargo_runner_out.status.success(),
		"{}",
		String::from_utf8_lossy(&cargo_runner_out.stderr)
	);

	let filtered_cmd: Vec<String> = [
		"cargo",
		tc_flag,
		"test",
		"--offline",
		"-p",
		"fixture_pkg",
		"--test",
		"runtime_contract",
		"filter_match_keep",
	]
	.into_iter()
	.map(String::from)
	.collect();
	let filtered = ParsedTestCommand::parse(&filtered_cmd).unwrap();
	let direct_runner_argv = test_argv(&bound[0], Some(&direct_runner), &filtered.run_args());
	let mut direct_runner_env = clean_env.clone();
	direct_runner_env.insert(
		"RUNNER_MARKER".into(),
		marker_direct.to_string_lossy().into_owned(),
	);
	let direct_runner_out = Command::new(&direct_runner_argv[0])
		.current_dir(&bound[0].original.package_dir)
		.args(&direct_runner_argv[1..])
		.env_clear()
		.envs(&direct_runner_env)
		.output()
		.unwrap();
	assert!(
		direct_runner_out.status.success(),
		"{}",
		String::from_utf8_lossy(&direct_runner_out.stderr)
	);
	assert_eq!(fs::read_to_string(&marker_cargo).unwrap(), "FROM_CONFIG\n");
	assert_eq!(fs::read_to_string(&marker_direct).unwrap(), "FROM_CONFIG\n");

	// --- 4. $CARGO_HOME config discovery & fail-closed fallback policy ---
	fs::remove_file(ws.join(".cargo/config")).unwrap();
	fs::remove_file(ws.join(".cargo/config.toml")).unwrap();
	let fake_cargo_home = work_dir.path().join("cargo-home");
	fs::create_dir_all(&fake_cargo_home).unwrap();
	fs::write(
		fake_cargo_home.join("config.toml"),
		format!(
			"[target.{}]\nrunner = [\"/usr/bin/env\", \"--\"]\n",
			toolchain.host
		),
	)
	.unwrap();
	let mut home_env = minimal_env.clone();
	home_env.insert(
		"CARGO_HOME".into(),
		fake_cargo_home.to_string_lossy().into_owned(),
	);
	assert_eq!(
		resolve_runner_policy(&toolchain.host, &ws, false, &home_env).unwrap(),
		RunnerPolicy::Direct(Some(vec!["/usr/bin/env".into(), "--".into()]))
	);

	fs::write(
		ws.join(".cargo/config.toml"),
		"[target.'cfg(unix)']\nrunner = [\"/usr/bin/env\"]\n",
	)
	.unwrap();
	assert!(matches!(
		resolve_runner_policy(&toolchain.host, &ws, false, &home_env).unwrap(),
		RunnerPolicy::FallbackToCargo(_)
	));
	fs::write(ws.join(".cargo/config.toml"), "[env]\nFOO = \"bar\"\n").unwrap();
	assert!(matches!(
		resolve_runner_policy(&toolchain.host, &ws, false, &home_env).unwrap(),
		RunnerPolicy::FallbackToCargo(_)
	));
	fs::remove_file(ws.join(".cargo/config.toml")).unwrap();
	assert!(matches!(
		resolve_runner_policy(&toolchain.host, &ws, true, &home_env).unwrap(),
		RunnerPolicy::FallbackToCargo(_)
	));
}

#[test]
fn control_1_real_loaded_cdylib_survives_inplace_overwrite_and_build_script_falls_back() {
	let work_dir = SandboxDir::new("rnx-0407-c1-cdylib");
	let tc_flag = catalogue::cargo_arg();
	let tc_name = catalogue::stable_toolchain();

	// --- Part A: Real compiled `cdylib` loaded via `dlopen` + `dlsym` ---
	let ws = work_dir.path().join("cdylib_ws");
	let cdylib_pkg = ws.join("crates/fixture_cdylib");
	let loader_pkg = ws.join("crates/fixture_loader");
	fs::create_dir_all(cdylib_pkg.join("src")).unwrap();
	fs::create_dir_all(loader_pkg.join("src")).unwrap();
	fs::create_dir_all(loader_pkg.join("tests")).unwrap();

	fs::write(
		ws.join("Cargo.toml"),
		"[workspace]\nmembers = [\"crates/fixture_cdylib\", \"crates/fixture_loader\"]\nresolver = \"2\"\n",
	)
	.unwrap();
	fs::write(
		cdylib_pkg.join("Cargo.toml"),
		concat!(
			"[package]\nname = \"fixture_cdylib\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n",
			"[lib]\ncrate-type = [\"cdylib\"]\n",
		),
	)
	.unwrap();
	fs::write(
		cdylib_pkg.join("src/lib.rs"),
		"#[unsafe(no_mangle)]\npub extern \"C\" fn fixture_magic() -> u32 {\n\t0xCAFE_BABE\n}\n",
	)
	.unwrap();
	fs::write(
		loader_pkg.join("Cargo.toml"),
		"[package]\nname = \"fixture_loader\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
	)
	.unwrap();
	fs::write(
		loader_pkg.join("src/lib.rs"),
		"pub fn ok() -> bool { true }\n",
	)
	.unwrap();
	fs::write(
		loader_pkg.join("tests/load_cdylib.rs"),
		concat!(
			"use std::ffi::{CStr, CString, c_char, c_int, c_void};\n\n",
			"unsafe extern \"C\" {\n",
			"\tfn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;\n",
			"\tfn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;\n",
			"\tfn dlerror() -> *const c_char;\n",
			"\tfn dlclose(handle: *mut c_void) -> c_int;\n",
			"}\n\n",
			"#[test]\n",
			"fn loads_bound_shared_library_via_ld_library_path() {\n",
			"\tlet lib = CString::new(\"libfixture_cdylib.so\").unwrap();\n",
			"\tlet sym = CString::new(\"fixture_magic\").unwrap();\n",
			"\tunsafe {\n",
			"\t\tlet handle = dlopen(lib.as_ptr(), 2 /* RTLD_NOW */);\n",
			"\t\tif handle.is_null() {\n",
			"\t\t\tlet err = CStr::from_ptr(dlerror()).to_string_lossy().into_owned();\n",
			"\t\t\tpanic!(\"dlopen failed: {err}\");\n",
			"\t\t}\n",
			"\t\tlet ptr = dlsym(handle, sym.as_ptr());\n",
			"\t\tassert!(!ptr.is_null(), \"dlsym(fixture_magic) returned null\");\n",
			"\t\tlet func: extern \"C\" fn() -> u32 = std::mem::transmute(ptr);\n",
			"\t\tassert_eq!(func(), 0xCAFE_BABE);\n",
			"\t\tassert_eq!(dlclose(handle), 0);\n",
			"\t}\n",
			"}\n",
		),
	)
	.unwrap();

	let target_dir = work_dir.path().join("cdylib-target");
	// Build the cdylib first into target/debug so libfixture_cdylib.so is present in profile_dir.
	let clean_env = current_env();
	let build_cdylib = Command::new("cargo")
		.current_dir(&ws)
		.args([tc_flag, "build", "--offline", "-p", "fixture_cdylib"])
		.env_clear()
		.envs(&clean_env)
		.env("CARGO_TARGET_DIR", &target_dir)
		.output()
		.unwrap();
	assert!(
		build_cdylib.status.success(),
		"{}",
		String::from_utf8_lossy(&build_cdylib.stderr)
	);

	let cmd: Vec<String> = [
		"cargo",
		tc_flag,
		"test",
		"--offline",
		"-p",
		"fixture_loader",
		"--test",
		"load_cdylib",
	]
	.into_iter()
	.map(String::from)
	.collect();
	let parsed = ParsedTestCommand::parse(&cmd).unwrap();
	let build_loader = Command::new(&parsed.build_command[0])
		.current_dir(&ws)
		.args(&parsed.build_command[1..])
		.env_clear()
		.envs(&clean_env)
		.env("CARGO_TARGET_DIR", &target_dir)
		.output()
		.unwrap();
	assert!(
		build_loader.status.success(),
		"{}",
		String::from_utf8_lossy(&build_loader.stderr)
	);
	let built = parse_test_artifacts(
		&String::from_utf8_lossy(&build_loader.stdout),
		&parsed,
		Some(&target_dir),
	)
	.unwrap();
	let snap = work_dir.path().join("cdylib-snap");
	let (bound, _) = bind_artifacts(&built, &snap, &target_dir, &target_dir.join("debug")).unwrap();
	assert!(
		bound[0].bound_libs.contains_key("libfixture_cdylib.so"),
		"expected real libfixture_cdylib.so to be copied & digested"
	);

	// Overwrite BOTH the live target executable AND the live `libfixture_cdylib.so`
	// copies IN-PLACE (preserving inode!) with garbage bytes.
	let corrupt_in_place = |p: &Path| {
		if p.is_file() {
			let mut f = OpenOptions::new()
				.write(true)
				.truncate(true)
				.open(p)
				.unwrap();
			f.write_all(b"CORRUPTED_IN_PLACE_LIVE_TARGET").unwrap();
			f.sync_all().unwrap();
		}
	};
	corrupt_in_place(&built.tests[0].executable);
	corrupt_in_place(&target_dir.join("debug/libfixture_cdylib.so"));
	corrupt_in_place(&target_dir.join("debug/deps/libfixture_cdylib.so"));

	// Bound snapshot must still verify AND execute `dlopen("libfixture_cdylib.so")`!
	verify_bound_artifact(&bound[0]).unwrap();
	let env = current_env();
	let toolchain = ToolchainRuntimeInfo::query(Some(tc_name), &env).unwrap();
	let pkg_meta = load_workspace_metadata(&ws.join("Cargo.toml"), Some(tc_name), &env).unwrap();
	let run_env = test_runtime_environment(
		&env,
		&bound[0],
		&toolchain,
		pkg_meta.get(&bound[0].original.manifest_path),
		&[],
	)
	.unwrap();
	let run_argv = test_argv(&bound[0], None, &parsed.run_args());
	let run_out = Command::new(&run_argv[0])
		.current_dir(&bound[0].original.package_dir)
		.args(&run_argv[1..])
		.env_clear()
		.envs(&run_env)
		.output()
		.unwrap();
	assert!(
		run_out.status.success(),
		"bound test failed to dlopen bound cdylib after live-target overwrite:\n{}\n{}",
		String::from_utf8_lossy(&run_out.stdout),
		String::from_utf8_lossy(&run_out.stderr)
	);

	// Tampering with the bound copy itself MUST fail verify_bound_artifact!
	let bound_so = bound[0].bound_libs["libfixture_cdylib.so"].0.clone();
	fs::write(&bound_so, b"TAMPERED_BOUND_SO").unwrap();
	let err = verify_bound_artifact(&bound[0]).unwrap_err().to_string();
	assert!(
		err.contains("stale or modified bound shared library"),
		"expected bound .so tampering refusal, got: {err}"
	);

	// --- Part B: Build script emitting live target-dir link search path falls back to Cargo ---
	let bs_ws = work_dir.path().join("build_script_ws");
	fs::create_dir_all(bs_ws.join("src")).unwrap();
	fs::write(
		bs_ws.join("Cargo.toml"),
		"[package]\nname = \"bs_native\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
	)
	.unwrap();
	fs::write(
		bs_ws.join("build.rs"),
		"fn main() {\n\tlet out = std::env::var(\"OUT_DIR\").unwrap();\n\tprintln!(\"cargo:rustc-link-search=native={out}\");\n}\n",
	)
	.unwrap();
	fs::write(
		bs_ws.join("src/lib.rs"),
		"#[test]\nfn bs_passes() {\n\tassert_eq!(1 + 1, 2);\n}\n",
	)
	.unwrap();
	let bs_target = work_dir.path().join("bs-target");
	let bs_cmd: Vec<String> = ["cargo", tc_flag, "test", "--offline", "--lib"]
		.into_iter()
		.map(String::from)
		.collect();
	let bs_parsed = ParsedTestCommand::parse(&bs_cmd).unwrap();
	let bs_build = Command::new(&bs_parsed.build_command[0])
		.current_dir(&bs_ws)
		.args(&bs_parsed.build_command[1..])
		.env_clear()
		.envs(&clean_env)
		.env("CARGO_TARGET_DIR", &bs_target)
		.output()
		.unwrap();
	assert!(bs_build.status.success());
	let bs_built = parse_test_artifacts(
		&String::from_utf8_lossy(&bs_build.stdout),
		&bs_parsed,
		Some(&bs_target),
	)
	.unwrap();
	assert!(
		bs_built
			.unsupported_runtime_reason
			.as_deref()
			.is_some_and(|r| r.contains("live target-dir link search path")),
		"expected build-script link-search fallback detection, got: {:?}",
		bs_built.unsupported_runtime_reason
	);
	let bs_out = work_dir.path().join("bs-out");
	fs::create_dir_all(&bs_out).unwrap();
	let mut bs_env = current_env();
	bs_env.insert(
		"CARGO_TARGET_DIR".into(),
		bs_target.to_string_lossy().into_owned(),
	);
	bs_env.remove("RNX_FINAL_BUILD_ROUTES");
	bs_env.remove("MAKEFLAGS");
	let (bs_checks, _) = run_separated_commands(
		&bs_ws,
		&bs_out,
		std::slice::from_ref(&bs_cmd),
		&bs_env,
		&bs_env,
		&rnx_final_bin(),
	)
	.unwrap();
	assert_eq!(bs_checks[0]["passed"], 1);
}

#[test]
fn control_1_refuses_stale_wrong_missing_executable_and_early_library_artifact() {
	let work_dir = SandboxDir::new("rnx-0407-c1-refuse");
	let fake_target = work_dir.path().join("target");
	fs::create_dir_all(&fake_target).unwrap();
	let fake_exe = fake_target.join("fake-test-bin");
	fs::write(&fake_exe, b"original-binary-bytes").unwrap();
	let outside_exe = work_dir.path().join("outside-bin");
	fs::write(&outside_exe, b"outside-bytes").unwrap();
	let manifest = work_dir.path().join("Cargo.toml");
	fs::write(&manifest, "[package]\nname='demo'\nversion='0.1.0'\n").unwrap();

	let parsed = ParsedTestCommand::parse(&[
		"cargo".into(),
		"test".into(),
		"-p".into(),
		"demo".into(),
		"--lib".into(),
	])
	.unwrap();

	let lib_only_json = format!(
		"{}\n{}\n",
		json!({
			"reason": "compiler-artifact",
			"package_id": "path+file:///tmp/demo#demo@0.1.0",
			"manifest_path": manifest,
			"target": {"name": "demo", "kind": ["lib"]},
			"profile": {"test": false},
			"features": [],
			"executable": fake_exe,
		}),
		json!({"reason": "build-finished", "success": true}),
	);
	assert!(parse_test_artifacts(&lib_only_json, &parsed, Some(&fake_target)).is_err());

	let missing_json = format!(
		"{}\n{}\n",
		json!({
			"reason": "compiler-artifact",
			"package_id": "path+file:///tmp/demo#demo@0.1.0",
			"manifest_path": manifest,
			"target": {"name": "demo", "kind": ["lib"]},
			"profile": {"test": true},
			"features": [],
			"executable": fake_target.join("does-not-exist"),
		}),
		json!({"reason": "build-finished", "success": true}),
	);
	assert!(parse_test_artifacts(&missing_json, &parsed, Some(&fake_target)).is_err());

	let outside_json = format!(
		"{}\n{}\n",
		json!({
			"reason": "compiler-artifact",
			"package_id": "path+file:///tmp/demo#demo@0.1.0",
			"manifest_path": manifest,
			"target": {"name": "demo", "kind": ["lib"]},
			"profile": {"test": true},
			"features": [],
			"executable": outside_exe,
		}),
		json!({"reason": "build-finished", "success": true}),
	);
	assert!(parse_test_artifacts(&outside_json, &parsed, Some(&fake_target)).is_err());

	let wrong_target = ParsedTestCommand::parse(&[
		"cargo".into(),
		"test".into(),
		"-p".into(),
		"demo".into(),
		"--test".into(),
		"other".into(),
	])
	.unwrap();
	let valid_json = format!(
		"{}\n{}\n",
		json!({
			"reason": "compiler-artifact",
			"package_id": "path+file:///tmp/demo#demo@0.1.0",
			"manifest_path": manifest,
			"target": {"name": "demo", "kind": ["lib"]},
			"profile": {"test": true},
			"features": [],
			"executable": fake_exe,
		}),
		json!({"reason": "build-finished", "success": true}),
	);
	assert!(parse_test_artifacts(&valid_json, &wrong_target, Some(&fake_target)).is_err());

	let built = parse_test_artifacts(&valid_json, &parsed, Some(&fake_target)).unwrap();
	let snap = work_dir.path().join("snap");
	let (bound, _) = bind_artifacts(&built, &snap, &fake_target, &fake_target).unwrap();
	verify_bound_artifact(&bound[0]).unwrap();
	fs::remove_file(&bound[0].bound_exe).unwrap();
	fs::write(&bound[0].bound_exe, b"stale-tampered-bytes").unwrap();
	let err = verify_bound_artifact(&bound[0]).unwrap_err().to_string();
	assert!(
		err.contains("stale or modified"),
		"expected stale diagnostic, got: {err}"
	);
}

#[test]
fn control_1_production_failure_diagnostics_survive_and_copies_use_accounted_build_area() {
	let work_dir = SandboxDir::new("rnx-0407-c1-diag");
	let tc_flag = catalogue::cargo_arg();
	let child_scratch = work_dir.path().join("scratch-tmpdir");
	let target_area = work_dir.path().join("accounted-target");
	fs::create_dir_all(&child_scratch).unwrap();
	fs::create_dir_all(&target_area).unwrap();

	let make_ws = |name: &str, lib_src: &str| -> PathBuf {
		let ws = work_dir.path().join(name);
		fs::create_dir_all(ws.join("src")).unwrap();
		fs::write(
			ws.join("Cargo.toml"),
			format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
		)
		.unwrap();
		fs::write(ws.join("src/lib.rs"), lib_src).unwrap();
		ws
	};

	let mut base_env = current_env();
	base_env.insert(
		"TMPDIR".into(),
		child_scratch.to_string_lossy().into_owned(),
	);
	base_env.insert(
		"CARGO_TARGET_DIR".into(),
		target_area.to_string_lossy().into_owned(),
	);
	base_env.remove("RNX_FINAL_BUILD_ROUTES");
	base_env.remove("RNX_FINAL_BUILD_CHECKOUT");
	base_env.remove("MAKEFLAGS");

	// Case A: failing build diagnostic survives in `out/0-discovery.log` and RESULT.json["artifacts"].
	let ws_build_fail = make_ws(
		"diag_build_fail",
		"pub fn broken() -> u32 { \"PLANTED_BUILD_TYPE_ERROR\" }\n",
	);
	let out_build_fail = work_dir.path().join("out-build-fail");
	fs::create_dir_all(&out_build_fail).unwrap();
	let cmd_a: Vec<String> = ["cargo", tc_flag, "test", "--offline", "--lib"]
		.into_iter()
		.map(String::from)
		.collect();
	let r_a = stage::receipt(
		"rune-suite",
		&out_build_fail,
		|| {
			run_separated_commands(
				&ws_build_fail,
				&out_build_fail,
				std::slice::from_ref(&cmd_a),
				&base_env,
				&base_env,
				&rnx_final_bin(),
			)
			.map(|(checks, _)| checks)
		},
		|| Ok(json!({"status": "FAIL"})),
	)
	.unwrap();
	assert_eq!(r_a["status"], "FAIL");
	assert!(!out_build_fail.join(".work").exists());
	let build_diag_path = out_build_fail.join("0-discovery.log");
	assert!(build_diag_path.is_file());
	let build_diag_text = fs::read_to_string(&build_diag_path).unwrap();
	assert!(
		build_diag_text.contains("mismatched types")
			|| build_diag_text.contains("PLANTED_BUILD_TYPE_ERROR"),
		"compiler diagnostic missing from 0-discovery.log: {build_diag_text}"
	);
	assert_eq!(
		r_a["artifacts"][build_diag_path.to_string_lossy().as_ref()],
		json!(digest(&build_diag_path).unwrap())
	);

	// Case B: failing direct test diagnostic survives in `out/0-test.log` and RESULT.json["artifacts"].
	let ws_test_fail = make_ws(
		"diag_test_fail",
		concat!(
			"#[test]\n",
			"fn fails_with_planted_message() {\n",
			"\tpanic!(\"PLANTED_DIRECT_TEST_FAILURE\");\n",
			"}\n",
		),
	);
	let out_test_fail = work_dir.path().join("out-test-fail");
	fs::create_dir_all(&out_test_fail).unwrap();
	let cmd_b: Vec<String> = ["cargo", tc_flag, "test", "--offline", "--lib"]
		.into_iter()
		.map(String::from)
		.collect();
	let r_b = stage::receipt(
		"rune-suite",
		&out_test_fail,
		|| {
			run_separated_commands(
				&ws_test_fail,
				&out_test_fail,
				std::slice::from_ref(&cmd_b),
				&base_env,
				&base_env,
				&rnx_final_bin(),
			)
			.map(|(checks, _)| checks)
		},
		|| Ok(json!({"status": "FAIL"})),
	)
	.unwrap();
	assert_eq!(r_b["status"], "FAIL");
	assert!(!out_test_fail.join(".work").exists());
	let test_diag_path = out_test_fail.join("0-test.log");
	assert!(test_diag_path.is_file());
	let test_diag_text = fs::read_to_string(&test_diag_path).unwrap();
	assert!(
		test_diag_text.contains("PLANTED_DIRECT_TEST_FAILURE"),
		"test panic diagnostic missing from 0-test.log: {test_diag_text}"
	);
	assert_eq!(
		r_b["artifacts"][test_diag_path.to_string_lossy().as_ref()],
		json!(digest(&test_diag_path).unwrap())
	);

	// Case C: Passing direct run places bulk copies inside the accounted build area
	// (NOT TMPDIR, NOT out/), removes snapshots after their last reader, and records
	// device_id + peak_live_copy_bytes in `LAUNCH_ACCOUNTING.json`.
	let ws_ok = make_ws(
		"diag_accounting_ok",
		"#[test]\nfn passes_ok() {\n\tassert_eq!(2 + 2, 4);\n}\n",
	);
	let out_ok = work_dir.path().join("out-accounting-ok");
	fs::create_dir_all(&out_ok).unwrap();
	let cmd_c: Vec<String> = ["cargo", tc_flag, "test", "--offline", "--lib"]
		.into_iter()
		.map(String::from)
		.collect();
	let (checks_c, children_c) = run_separated_commands(
		&ws_ok,
		&out_ok,
		std::slice::from_ref(&cmd_c),
		&base_env,
		&base_env,
		&rnx_final_bin(),
	)
	.unwrap();
	assert_eq!(checks_c[0]["passed"], 1);
	assert!(!children_c.is_empty());
	assert!(out_ok.join("CHILDREN.json").is_file());
	assert!(!out_ok.join(".work").exists());

	let acct: Value =
		serde_json::from_slice(&fs::read(out_ok.join("LAUNCH_ACCOUNTING.json")).unwrap()).unwrap();
	let bound_root = PathBuf::from(acct["bound_root"].as_str().unwrap());
	assert!(
		bound_root.starts_with(&target_area),
		"bulk copies must live in accounted build area {}, got {}",
		target_area.display(),
		bound_root.display()
	);
	assert!(
		!bound_root.starts_with(&child_scratch) && !bound_root.starts_with(&out_ok),
		"bulk copies must not live in TMPDIR or out/"
	);
	assert!(!bound_root.exists(), "bound_root must be removed on exit");
	assert!(acct["device_id"].as_u64().is_some());
	assert!(acct["on_tmpfs"].as_bool().is_some());
	assert!(
		acct["peak_live_copy_bytes"].as_u64().unwrap() > 0,
		"expected positive peak_live_copy_bytes: {acct}"
	);
	assert_eq!(
		acct["peak_live_copy_bytes_includes_in_flight"],
		json!(true),
		"LAUNCH_ACCOUNTING.json must declare whether peak_live_copy_bytes includes in-flight copies: {acct}"
	);
	assert_eq!(acct["remaining_live_copy_bytes"].as_u64().unwrap(), 0);

	// Owned short scratch under TMPDIR must also be completely cleaned up.
	let remaining_work: Vec<_> = fs::read_dir(&child_scratch)
		.unwrap()
		.flatten()
		.filter(|e| {
			e.file_name()
				.to_string_lossy()
				.starts_with("rnx-rune-suite-work-")
		})
		.collect();
	assert!(
		remaining_work.is_empty(),
		"scratch work directories leaked under TMPDIR: {remaining_work:?}"
	);
}

#[test]
fn control_1_real_cargo_cancellation_and_noncooperative_fifo_reconciliation() {
	let work_dir = SandboxDir::new("rnx-0407-c1-cargo-cancel");
	let tc_flag = catalogue::cargo_arg();
	let capacity = 6;
	let pool = Pool::create(&work_dir.path().join("jobserver.fifo"), capacity).unwrap();
	let held_tokens = pool.take(2).unwrap().unwrap();
	let client = Client::from_environment(Some(&pool.flags()), Some("2"))
		.unwrap()
		.unwrap();
	let lease_pool = LeasePool::new(Some(client), 2);
	let stopper = Arc::new(Stopper::default());
	let runner = Arc::new(
		ChildRunner::new(
			rnx_final_bin(),
			work_dir.path().join("guards"),
			Arc::clone(&stopper),
		)
		.unwrap(),
	);

	// --- Part A: Cancel a REAL `cargo test --no-run` build while it holds
	// an extra FIFO token (two parallel build scripts in a workspace; both start
	// concurrently under MAKEFLAGS so Cargo borrows an extra token from the FIFO!).
	let ws = work_dir.path().join("cancel_ws");
	for name in ["crate_a", "crate_b"] {
		let d = ws.join(name);
		fs::create_dir_all(d.join("src")).unwrap();
		fs::write(
			d.join("Cargo.toml"),
			format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
		)
		.unwrap();
		fs::write(d.join("src/lib.rs"), "pub fn v() -> u8 { 1 }\n").unwrap();
		fs::write(
			d.join("build.rs"),
			format!(
				concat!(
					"fn main() {{\n",
					"\tlet ready = std::env::var(\"READY_{}\").unwrap();\n",
					"\tstd::fs::write(&ready, \"building\").unwrap();\n",
					"\tstd::thread::sleep(std::time::Duration::from_secs(60));\n",
					"}}\n"
				),
				name.to_ascii_uppercase()
			),
		)
		.unwrap();
	}
	fs::write(
		ws.join("Cargo.toml"),
		"[workspace]\nmembers = [\"crate_a\", \"crate_b\"]\nresolver = \"2\"\n",
	)
	.unwrap();

	let ready_a = work_dir.path().join("ready_a");
	let ready_b = work_dir.path().join("ready_b");
	let target_dir = work_dir.path().join("cargo-cancel-target");
	let mut env = current_env();
	env.insert("MAKEFLAGS".into(), pool.flags());
	env.insert("CARGO_MAKEFLAGS".into(), pool.flags());
	env.insert(
		"CARGO_TARGET_DIR".into(),
		target_dir.to_string_lossy().into_owned(),
	);
	env.insert(
		"READY_CRATE_A".into(),
		ready_a.to_string_lossy().into_owned(),
	);
	env.insert(
		"READY_CRATE_B".into(),
		ready_b.to_string_lossy().into_owned(),
	);

	let log1 = work_dir.path().join("cargo-build.log");
	let cargo_finished = Arc::new(AtomicBool::new(false));
	let mut part_a_failure: Option<String> = None;

	std::thread::scope(|s| {
		let r1 = Arc::clone(&runner);
		let lp1 = Arc::clone(&lease_pool);
		let env1 = env.clone();
		let ws1 = ws.clone();
		let log1_thread = log1.clone();
		let done_flag = Arc::clone(&cargo_finished);
		s.spawn(move || {
			struct MarkDone(Arc<AtomicBool>);
			impl Drop for MarkDone {
				fn drop(&mut self) {
					self.0.store(true, Ordering::SeqCst);
				}
			}
			let _done = MarkDone(done_flag);
			let lease = lp1.acquire(1).unwrap();
			let f = OpenOptions::new()
				.write(true)
				.create_new(true)
				.open(&log1_thread)
				.unwrap();
			let e = f.try_clone().unwrap();
			let _ = r1.run_command(
				"build",
				"real-cargo-cancel",
				&[
					"cargo".into(),
					tc_flag.into(),
					"test".into(),
					"--offline".into(),
					"--workspace".into(),
					"--no-run".into(),
				],
				&ws1,
				&env1,
				f,
				e,
				Duration::from_secs(60),
				true,
			);
			lease.release().unwrap();
		});

		// Bounded wait until BOTH crate_a and crate_b build scripts are running
		// concurrently (proving real Cargo borrowed an extra token from our FIFO),
		// exiting early if Cargo terminates before writing both markers.
		let deadline = Instant::now() + Duration::from_secs(30);
		while !ready_a.is_file() || !ready_b.is_file() {
			if cargo_finished.load(Ordering::SeqCst) {
				let log = fs::read_to_string(&log1).unwrap_or_default();
				part_a_failure = Some(format!(
					"real Cargo exited before writing both readiness markers (ready_a={}, ready_b={}); build log:\n{log}",
					ready_a.is_file(),
					ready_b.is_file()
				));
				break;
			}
			if Instant::now() >= deadline {
				let log = fs::read_to_string(&log1).unwrap_or_default();
				part_a_failure = Some(format!(
					"timed out waiting for real Cargo build scripts (ready_a={}, ready_b={}); build log:\n{log}",
					ready_a.is_file(),
					ready_b.is_file()
				));
				break;
			}
			std::thread::sleep(Duration::from_millis(20));
		}
		if part_a_failure.is_none() {
			let avail = pool.available().unwrap();
			if avail >= capacity - 2 {
				let log = fs::read_to_string(&log1).unwrap_or_default();
				part_a_failure = Some(format!(
					"expected real Cargo to hold at least one borrowed FIFO token (avail={avail}, capacity={capacity}); build log:\n{log}"
				));
			}
		}

		// Always cancel and stop before the scope joins so the build thread drains
		// cleanly even on the failure path.
		lease_pool.cancel();
		stopper.stop();
	});
	if let Some(msg) = part_a_failure {
		panic!("{msg}");
	}

	lease_pool.check_clean().unwrap();
	pool.give(held_tokens).unwrap();
	// Reconcile if Cargo was killed before returning its extra token (or 0 if it returned cleanly).
	let _restored_after_cargo = pool.reconcile_idle().unwrap();
	assert_eq!(pool.available().unwrap(), capacity);

	// --- Part B: Noncooperative SIGKILL-ed borrower holding a FIFO token ---
	let stolen_ready = work_dir.path().join("stolen.ready");
	let thief_env = current_env();
	let mut thief = Command::new(&self_helper_cmd()[0])
		.args(&self_helper_cmd()[1..])
		.env_clear()
		.envs(&thief_env)
		.env("RNX_0407_HELPER_MODE", "noncooperative_fifo_thief")
		.env("MAKEFLAGS", pool.flags())
		.env("RNX_0407_READY_FILE", &stolen_ready)
		.stderr(std::process::Stdio::piped())
		.spawn()
		.unwrap();
	let thief_deadline = Instant::now() + Duration::from_secs(15);
	let mut thief_failure: Option<String> = None;
	while !stolen_ready.is_file() {
		if let Some(status) = thief.try_wait().unwrap() {
			let mut err_text = String::new();
			if let Some(mut se) = thief.stderr.take() {
				use std::io::Read as _;
				let _ = se.read_to_string(&mut err_text);
			}
			thief_failure = Some(format!(
				"noncooperative FIFO thief exited ({status}) before readiness; stderr:\n{err_text}"
			));
			break;
		}
		if Instant::now() >= thief_deadline {
			let _ = thief.kill();
			let _ = thief.wait();
			let mut err_text = String::new();
			if let Some(mut se) = thief.stderr.take() {
				use std::io::Read as _;
				let _ = se.read_to_string(&mut err_text);
			}
			thief_failure = Some(format!(
				"timed out waiting for noncooperative FIFO thief readiness; stderr:\n{err_text}"
			));
			break;
		}
		std::thread::sleep(Duration::from_millis(10));
	}
	if let Some(msg) = thief_failure {
		panic!("{msg}");
	}
	assert_eq!(pool.available().unwrap(), capacity - 1);
	thief.kill().unwrap();
	let _ = thief.wait().unwrap();
	assert_eq!(pool.available().unwrap(), capacity - 1);
	assert_eq!(
		pool.reconcile_idle().unwrap(),
		1,
		"reconcile_idle must restore the exact token lost to SIGKILLed borrower"
	);
	assert_physical_fifo_conserved(pool, capacity);
}

#[test]
fn control_1_controller_complete_reconciliation_deficit_surplus_and_incomplete_drain() {
	use std::os::fd::AsRawFd as _;
	use std::os::unix::fs::OpenOptionsExt as _;

	fn fifo_path_from_makeflags(makeflags: &str) -> PathBuf {
		makeflags
			.split_whitespace()
			.find_map(|tok| tok.strip_prefix("--jobserver-auth=fifo:"))
			.map(PathBuf::from)
			.expect("MAKEFLAGS must name a fifo jobserver")
	}

	fn fifo_available_bytes(fifo: &Path) -> usize {
		let f = OpenOptions::new()
			.read(true)
			.custom_flags(libc::O_NONBLOCK)
			.open(fifo)
			.unwrap();
		let mut count: libc::c_int = 0;
		// SAFETY: FIONREAD writes one int for a valid pipe descriptor.
		assert_eq!(
			unsafe { libc::ioctl(f.as_raw_fd(), libc::FIONREAD, &mut count) },
			0
		);
		count.max(0) as usize
	}

	#[derive(Clone, Copy)]
	enum Mode {
		Deficit,
		Surplus,
		IncompleteDrain,
		IncompleteGroupExactFifo,
	}

	struct ReconcileHooks {
		mode: Mode,
		stage_succeeds: bool,
		out: PathBuf,
		observed_after_complete: Arc<std::sync::Mutex<Option<usize>>>,
		second_stage_ran: Arc<AtomicBool>,
	}

	impl Hooks for ReconcileHooks {
		fn head(&self, _: &Path) -> Option<String> {
			Some("c".into())
		}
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
			scope: &str,
			_: &Environment,
		) -> Result<Value> {
			Ok(common::selection(
				scope,
				json!("c"),
				json!([["stage-a", ["command"]], ["stage-b", ["command"]]]),
			))
		}
		fn check_selection(&self, _: &Value, _: &Path, _: &Environment) -> Result<()> {
			// Called immediately after `complete()` and before `pool.close()`.
			let fifo = self.out.join("jobserver.fifo");
			if fifo.exists() {
				*self.observed_after_complete.lock().unwrap() = Some(fifo_available_bytes(&fifo));
			}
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
			// Share a lane so `stage-a` runs alone first and triggers `running.is_empty()`.
			let _ = name;
			Ok(["serial-lane".to_owned()].into())
		}
		fn weight(&self, _: &str, _: &[String], _: &Path) -> Result<usize> {
			Ok(1)
		}
		fn tools_identity(&self, _: &Settings) -> Result<Value> {
			Ok(json!({}))
		}
		fn stage(&self, call: &StageCall) -> Option<Result<Done>> {
			if call.name == "stage-b" {
				self.second_stage_ran.store(true, Ordering::SeqCst);
				return Some(Ok(Done {
					returncode: 0,
					validation: Value::Null,
					declared_output: None,
					cpu_user_seconds: None,
					cpu_system_seconds: None,
				}));
			}
			Some((|| -> Result<Done> {
				let makeflags = call.environment.get("MAKEFLAGS").unwrap();
				let fifo = fifo_path_from_makeflags(makeflags);
				match self.mode {
					Mode::Deficit => {
						use std::io::Read as _;
						let mut f = OpenOptions::new()
							.read(true)
							.custom_flags(libc::O_NONBLOCK)
							.open(&fifo)?;
						let mut buf = [0u8; 1];
						assert_eq!(f.read(&mut buf)?, 1);
					}
					Mode::Surplus => {
						let mut f = OpenOptions::new()
							.write(true)
							.custom_flags(libc::O_NONBLOCK)
							.open(&fifo)?;
						f.write_all(b"+")?;
					}
					Mode::IncompleteDrain => {
						// Steal one byte AND plant an incomplete GUARD-*.json (null completion)
						// in RNX_FINAL_GROUPS so `complete()` lacks positive drain evidence.
						use std::io::Read as _;
						let mut f = OpenOptions::new()
							.read(true)
							.custom_flags(libc::O_NONBLOCK)
							.open(&fifo)?;
						let mut buf = [0u8; 1];
						assert_eq!(f.read(&mut buf)?, 1);
						let groups =
							PathBuf::from(call.environment.get("RNX_FINAL_GROUPS").unwrap());
						let guard_path = groups.join("GUARD-incomplete-test.json");
						atomic_json(
							&guard_path,
							&json!({
								"schema": 1,
								"invocation": "incomplete-test",
								"guardian": {"pid": 999_999, "started": 1},
								"stage": {"pid": 999_998, "started": 2},
								"completion": null
							}),
						)?;
					}
					Mode::IncompleteGroupExactFifo => {
						// Leave the FIFO exact while planting a `GROUP-*.json` with
						// `drained: false` (matching `controller-controls`'s stop-on-purpose
						// Python unittests).
						let groups =
							PathBuf::from(call.environment.get("RNX_FINAL_GROUPS").unwrap());
						let group_path = groups.join("GROUP-stop-test.json");
						atomic_json(
							&group_path,
							&json!({
								"schema": 1,
								"pid": 999_997,
								"started": 1,
								"drained": false
							}),
						)?;
					}
				}
				if self.stage_succeeds {
					Ok(Done {
						returncode: 0,
						validation: Value::Null,
						declared_output: None,
						cpu_user_seconds: None,
						cpu_system_seconds: None,
					})
				} else {
					fs::write(&call.log, "PLANTED_ORIGINAL_STAGE_FAILURE\n")?;
					Err(child::value_error("PLANTED_ORIGINAL_STAGE_FAILURE"))
				}
			})())
		}
	}

	let work_dir = SandboxDir::new("rnx-0407-c1-complete-reconcile");
	let capacity = 3usize;

	let run_case =
		|label: &str, mode: Mode, stage_succeeds: bool| -> (Value, Schedule, Option<usize>, bool) {
			let root = work_dir.path().join(format!("{label}-checkout"));
			fs::create_dir_all(&root).unwrap();
			let root = root.canonicalize().unwrap();
			let out = work_dir.path().join(label);
			let observed = Arc::new(std::sync::Mutex::new(None));
			let second_ran = Arc::new(AtomicBool::new(false));
			let mut env = current_env();
			env.remove("RUSTFLAGS");
			let final_json = controller::run(&Settings {
				root: root.clone(),
				out: out.clone(),
				names: None,
				scope: "required".into(),
				fresh: false,
				environment: env,
				guardian: rnx_final_bin(),
				started: Instant::now(),
				bootstrap: None,
				unit: None,
				hooks: Arc::new(ReconcileHooks {
					mode,
					stage_succeeds,
					out: out.clone(),
					observed_after_complete: Arc::clone(&observed),
					second_stage_ran: Arc::clone(&second_ran),
				}),
				tokens: Some(capacity),
			})
			.unwrap();
			let sched: Schedule =
				serde_json::from_slice(&fs::read(out.join("SCHEDULE.json")).unwrap()).unwrap();
			schedule::validate(&sched, &["stage-a".into(), "stage-b".into()]).unwrap();
			let obs = *observed.lock().unwrap();
			let ran2 = second_ran.load(Ordering::SeqCst);
			(final_json, sched, obs, ran2)
		};

	// 1a. Deficit on successful path: restores FIFO back to capacity, records
	// `restored` in SCHEDULE.json, FAILS the final, and stops stage-b.
	let (r, sched, obs, ran2) = run_case("deficit-pass", Mode::Deficit, true);
	assert_eq!(
		r["status"], "FAIL",
		"deficit on passing stage must fail final: {r}"
	);
	assert!(!ran2, "stage-b must not start after deficit failure");
	assert_eq!(
		obs,
		Some(capacity),
		"FIFO must be restored to full capacity"
	);
	assert_eq!(sched.jobserver.len(), 1);
	assert_eq!(sched.jobserver[0].event, "restored");
	assert_eq!(sched.jobserver[0].observed, Some(capacity - 1));
	assert_eq!(sched.jobserver[0].restored, 1);

	// 1b. Deficit on failed path: restores FIFO, records `restored`, and
	// preserves the original stage failure verdict.
	let (r, sched, obs, ran2) = run_case("deficit-fail", Mode::Deficit, false);
	assert_eq!(r["status"], "FAIL");
	assert!(!ran2);
	assert_eq!(obs, Some(capacity));
	assert_eq!(sched.jobserver.len(), 1);
	assert_eq!(sched.jobserver[0].event, "restored");
	assert_eq!(sched.jobserver[0].restored, 1);
	assert!(
		r.to_string().contains("PLANTED_ORIGINAL_STAGE_FAILURE"),
		"original failure verdict must be preserved: {r}"
	);

	// 2a. Surplus on successful path: records `surplus` and FAILS the final.
	let (r, sched, obs, ran2) = run_case("surplus-pass", Mode::Surplus, true);
	assert_eq!(
		r["status"], "FAIL",
		"surplus on passing stage must fail final: {r}"
	);
	assert!(!ran2);
	assert_eq!(obs, Some(capacity + 1));
	assert_eq!(sched.jobserver.len(), 1);
	assert_eq!(sched.jobserver[0].event, "surplus");
	assert_eq!(sched.jobserver[0].observed, Some(capacity + 1));
	assert_eq!(sched.jobserver[0].restored, 0);

	// 2b. Surplus on failed path: records `surplus` and preserves original verdict.
	let (r, sched, obs, ran2) = run_case("surplus-fail", Mode::Surplus, false);
	assert_eq!(r["status"], "FAIL");
	assert!(!ran2);
	assert_eq!(obs, Some(capacity + 1));
	assert_eq!(sched.jobserver.len(), 1);
	assert_eq!(sched.jobserver[0].event, "surplus");
	assert!(
		r.to_string().contains("PLANTED_ORIGINAL_STAGE_FAILURE"),
		"original failure verdict must be preserved: {r}"
	);

	// 3a. Incomplete drain on successful path: MUST NOT refill FIFO (stays at
	// capacity - 1), records `unreconciled_drain`, and FAILS the final.
	let (r, sched, obs, ran2) = run_case("incomplete-pass", Mode::IncompleteDrain, true);
	assert_eq!(
		r["status"], "FAIL",
		"incomplete drain on passing stage must fail final: {r}"
	);
	assert!(!ran2);
	assert_eq!(
		obs,
		Some(capacity - 1),
		"FIFO MUST NOT be refilled when drain evidence is incomplete"
	);
	assert_eq!(sched.jobserver.len(), 1);
	assert_eq!(sched.jobserver[0].event, "unreconciled_drain");
	assert_eq!(sched.jobserver[0].observed, Some(capacity - 1));
	assert_eq!(sched.jobserver[0].restored, 0);
	assert!(
		r.to_string().contains("unreconciled jobserver drain"),
		"expected explicit unreconciled-drain failure: {r}"
	);

	// 3b. Incomplete drain on failed path: MUST NOT refill FIFO, records
	// `unreconciled_drain` beside original failure verdict.
	let (r, sched, obs, ran2) = run_case("incomplete-fail", Mode::IncompleteDrain, false);
	assert_eq!(r["status"], "FAIL");
	assert!(!ran2);
	assert_eq!(
		obs,
		Some(capacity - 1),
		"FIFO MUST NOT be refilled on failed path without positive drain evidence"
	);
	assert_eq!(sched.jobserver.len(), 1);
	assert_eq!(sched.jobserver[0].event, "unreconciled_drain");
	assert_eq!(sched.jobserver[0].restored, 0);
	assert!(
		r.to_string().contains("PLANTED_ORIGINAL_STAGE_FAILURE"),
		"original failure verdict must be preserved: {r}"
	);

	// 3b-exact. Incomplete GROUP record (`drained: false`) with an exact FIFO
	// count MUST PASS the production `complete()` path with no event and allow
	// `stage-b` to proceed.
	let (r, sched, obs, ran2) = run_case(
		"incomplete-group-exact",
		Mode::IncompleteGroupExactFifo,
		true,
	);
	assert_eq!(
		r["status"], "PASS",
		"incomplete GROUP record with exact FIFO count must pass complete(): {r}"
	);
	assert!(ran2, "stage-b must run after exact-FIFO stage-a passes");
	assert_eq!(obs, Some(capacity));
	assert!(
		sched.jobserver.is_empty(),
		"exact FIFO count must emit no jobserver event: {:?}",
		sched.jobserver
	);

	// 3c. Real guardian forced-drain path (guardian.rs:460-465): a process that
	// ignores SIGTERM causes a short `drain_deadline` to force-drain and leave
	// `drain_complete == false` and `verify_all_drained(&groups).is_err()`.
	let forced_groups = work_dir.path().join("forced-groups");
	fs::create_dir_all(&forced_groups).unwrap();
	let forced_ready = work_dir.path().join("forced.ready");
	let forced_log = work_dir.path().join("forced.log");
	let mut forced_env = current_env();
	forced_env.insert(
		"RNX_0407_HELPER_MODE".into(),
		"sigterm_ignoring_sleeper".into(),
	);
	forced_env.insert(
		"RNX_0407_READY_FILE".into(),
		forced_ready.to_string_lossy().into_owned(),
	);
	let env_vec: Vec<(OsString, OsString)> = forced_env
		.iter()
		.map(|(k, v)| (OsString::from(k), OsString::from(v)))
		.collect();
	let log_f = OpenOptions::new()
		.write(true)
		.create_new(true)
		.open(&forced_log)
		.unwrap();
	let mut guarded = guardian::spawn(
		&rnx_final_bin(),
		&forced_groups,
		&self_helper_cmd(),
		work_dir.path(),
		&env_vec,
		log_f.try_clone().unwrap(),
		log_f,
	)
	.unwrap();
	guarded.drain_deadline = Duration::from_millis(150);
	let ready_deadline = Instant::now() + Duration::from_secs(15);
	while !forced_ready.is_file() {
		assert!(
			Instant::now() < ready_deadline,
			"timed out waiting for sigterm_ignoring_sleeper readiness"
		);
		std::thread::sleep(Duration::from_millis(10));
	}
	let stop_sig = guardian::StopSignal::new().unwrap();
	stop_sig.raise();
	let outcome = guarded.wait_until(None, Some(&stop_sig)).unwrap();
	assert!(
		!outcome.drain_complete,
		"forced guardian drain must report drain_complete=false"
	);
	assert!(
		outcome
			.stopped
			.as_deref()
			.is_some_and(|s| s.contains("did not drain")),
		"expected forced-drain stopped message, got {:?}",
		outcome.stopped
	);
	assert!(
		guardian::verify_all_drained(&forced_groups).is_err(),
		"verify_all_drained must reject a group registry containing a force-drained guardian"
	);
}

#[test]
fn control_1_controller_controls_registry_passes_idle_predicate_with_full_fifo() {
	use std::io::Read as _;
	use std::os::unix::fs::OpenOptionsExt as _;

	let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
		.parent()
		.unwrap()
		.parent()
		.unwrap()
		.canonicalize()
		.unwrap();
	let work_dir = SandboxDir::new("rnx-0407-c1-ctrl-controls-idle");
	let groups = work_dir.path().join("groups");
	fs::create_dir_all(&groups).unwrap();

	// Obtain the real `controller-controls` recipe from the catalog and run it
	// with `RNX_FINAL_GROUPS` pointing at our temporary group registry.
	let out_dir = work_dir.path().join("out");
	fs::create_dir_all(&out_dir).unwrap();
	let stage_cmd = catalogue::commands(&out_dir, &repo_root)
		.unwrap()
		.into_iter()
		.find(|(name, _)| name == "controller-controls")
		.map(|(_, cmd)| cmd)
		.expect("catalog must define controller-controls");
	let stage_base = current_env();
	let output = Command::new(&stage_cmd[0])
		.args(&stage_cmd[1..])
		.current_dir(&repo_root)
		.env_clear()
		.envs(&stage_base)
		.env("RNX_FINAL_GROUPS", &groups)
		.output()
		.unwrap();
	assert!(
		output.status.success(),
		"real controller-controls recipe failed ({}):\nstdout:\n{}\nstderr:\n{}",
		output.status,
		String::from_utf8_lossy(&output.stdout),
		String::from_utf8_lossy(&output.stderr),
	);

	// Confirm the real `tools/column` unittests leave at least one `GROUP-*.json`
	// with `drained: false` (so `verify_all_drained` rejects the registry).
	let undrained_groups: Vec<String> = fs::read_dir(&groups)
		.unwrap()
		.flatten()
		.filter_map(|e| {
			let name = e.file_name().to_string_lossy().into_owned();
			if !name.starts_with("GROUP-") || !name.ends_with(".json") {
				return None;
			}
			let v: Value = serde_json::from_slice(&fs::read(e.path()).unwrap()).unwrap();
			(v.get("drained") != Some(&Value::Bool(true))).then_some(name)
		})
		.collect();
	assert!(
		!undrained_groups.is_empty(),
		"expected real controller-controls to leave drained=false GROUP records in {}",
		groups.display()
	);
	assert!(
		guardian::verify_all_drained(&groups).is_err(),
		"verify_all_drained must see the drained=false GROUP records left by controller-controls"
	);

	// Feed the registry left by `controller-controls` through the real idle
	// predicate with a full FIFO -> must PASS with no event!
	let capacity = 4usize;
	let fifo = work_dir.path().join("jobserver.fifo");
	let pool = Pool::create(&fifo, capacity).unwrap();
	let full_res =
		controller::reconcile_idle_pool(&pool, &groups, "controller-controls", None, 1.0);
	assert!(
		full_res.is_none(),
		"real idle predicate must pass with a full FIFO even when controller-controls left drained=false GROUP records: {full_res:?}"
	);
	assert_eq!(pool.available().unwrap(), capacity);

	// With a missing token on the same registry, the real idle predicate MUST
	// refuse to refill and surface `unreconciled_drain`.
	let mut f = OpenOptions::new()
		.read(true)
		.custom_flags(libc::O_NONBLOCK)
		.open(&fifo)
		.unwrap();
	let mut byte = [0u8; 1];
	assert_eq!(f.read(&mut byte).unwrap(), 1);
	let deficit_res =
		controller::reconcile_idle_pool(&pool, &groups, "controller-controls", None, 2.0);
	let (event, _msg) = deficit_res.expect("deficit with undrained GROUP records must fail closed");
	assert_eq!(event.event, "unreconciled_drain");
	assert_eq!(event.observed, Some(capacity - 1));
	assert_eq!(event.restored, 0);
	assert_eq!(
		pool.available().unwrap(),
		capacity - 1,
		"idle predicate must refuse to refill FIFO when registry has undrained records"
	);
	pool.close().unwrap();
}

#[test]
fn control_1_relative_and_multiple_runners_fall_back_to_cargo() {
	let work_dir = SandboxDir::new("rnx-0407-c1-rel-runner");
	let tc = catalogue::cargo_arg().trim_start_matches('+');
	let mut base_env = current_env();
	let tc_info = ToolchainRuntimeInfo::query(Some(tc), &base_env).unwrap();
	let triple = &tc_info.host;
	let env_runner_key = format!(
		"CARGO_TARGET_{}_RUNNER",
		triple.to_ascii_uppercase().replace(['-', '.'], "_")
	);
	base_env.remove(&env_runner_key);
	base_env.insert(
		"CARGO_HOME".into(),
		work_dir
			.path()
			.join("empty-cargo-home")
			.to_string_lossy()
			.into_owned(),
	);

	// 1. Policy unit matrix: relative runners and multiply-configured runners
	// fall back to Cargo; bare command names and absolute paths stay Direct.
	let pol_root = work_dir.path().join("policy-check");
	let pol_child = pol_root.join("child");
	fs::create_dir_all(pol_root.join(".cargo")).unwrap();
	fs::create_dir_all(pol_child.join(".cargo")).unwrap();

	fs::write(
		pol_root.join(".cargo/config"),
		format!("[target.{triple}]\nrunner = [\"./tools/runner.sh\"]\n"),
	)
	.unwrap();
	assert!(
		matches!(
			resolve_runner_policy(triple, &pol_root, false, &base_env).unwrap(),
			RunnerPolicy::FallbackToCargo(_)
		),
		"./tools/runner.sh must fall back to Cargo"
	);

	fs::write(
		pol_root.join(".cargo/config"),
		format!("[target.{triple}]\nrunner = \"tools/runner.sh --flag\"\n"),
	)
	.unwrap();
	assert!(
		matches!(
			resolve_runner_policy(triple, &pol_root, false, &base_env).unwrap(),
			RunnerPolicy::FallbackToCargo(_)
		),
		"tools/runner.sh must fall back to Cargo"
	);

	// Absolute runner in a single config stays Direct.
	fs::write(
		pol_root.join(".cargo/config"),
		format!("[target.{triple}]\nrunner = [\"/usr/bin/env\"]\n"),
	)
	.unwrap();
	assert_eq!(
		resolve_runner_policy(triple, &pol_root, false, &base_env).unwrap(),
		RunnerPolicy::Direct(Some(vec!["/usr/bin/env".into()]))
	);

	// Bare runner name (no separator) stays Direct, and config beats config.toml.
	fs::write(
		pol_root.join(".cargo/config"),
		format!("[target.{triple}]\nrunner = [\"env\"]\n"),
	)
	.unwrap();
	fs::write(
		pol_root.join(".cargo/config.toml"),
		format!("[target.{triple}]\nrunner = [\"./ignored-by-config\"]\n"),
	)
	.unwrap();
	assert_eq!(
		resolve_runner_policy(triple, &pol_root, false, &base_env).unwrap(),
		RunnerPolicy::Direct(Some(vec!["env".into()]))
	);

	// Multiply-configured: config + env -> FallbackToCargo.
	let mut env_with_runner = base_env.clone();
	env_with_runner.insert(env_runner_key.clone(), "/usr/bin/env".into());
	assert!(
		matches!(
			resolve_runner_policy(triple, &pol_root, false, &env_with_runner).unwrap(),
			RunnerPolicy::FallbackToCargo(_)
		),
		"config + env runners must fall back to Cargo"
	);

	// Multiply-configured: ancestor config + child config -> FallbackToCargo.
	fs::write(
		pol_child.join(".cargo/config.toml"),
		format!("[target.{triple}]\nrunner = [\"/usr/bin/env\"]\n"),
	)
	.unwrap();
	assert!(
		matches!(
			resolve_runner_policy(triple, &pol_child, false, &base_env).unwrap(),
			RunnerPolicy::FallbackToCargo(_)
		),
		"multiple Cargo config runners across ancestors must fall back to Cargo"
	);

	// Relative runner via env alone -> FallbackToCargo.
	let mut env_rel_only = base_env.clone();
	env_rel_only.insert(env_runner_key, "./tools/runner.sh".into());
	let empty_dir = work_dir.path().join("empty-ws");
	fs::create_dir_all(&empty_dir).unwrap();
	assert!(
		matches!(
			resolve_runner_policy(triple, &empty_dir, false, &env_rel_only).unwrap(),
			RunnerPolicy::FallbackToCargo(_)
		),
		"relative runner in CARGO_TARGET_*_RUNNER must fall back to Cargo"
	);

	// 2. End-to-end workspace fixture with member crate and workspace-root
	// `.cargo/config` defining `runner = ["./tools/runner.sh"]`. Running the
	// member crate from the workspace root fails if executed verbatim from the
	// member directory, and succeeds via the Cargo fallback!
	let ws = work_dir.path().join("ws");
	let member = ws.join("crates/member_pkg");
	fs::create_dir_all(ws.join(".cargo")).unwrap();
	fs::create_dir_all(ws.join("tools")).unwrap();
	fs::create_dir_all(member.join("src")).unwrap();

	fs::write(
		ws.join("Cargo.toml"),
		"[workspace]\nmembers = [\"crates/member_pkg\"]\nresolver = \"2\"\n",
	)
	.unwrap();
	fs::write(
		member.join("Cargo.toml"),
		"[package]\nname = \"member_pkg\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
	)
	.unwrap();
	fs::write(
		member.join("src/lib.rs"),
		concat!(
			"#[test]\n",
			"fn member_runs_under_workspace_relative_runner() {\n",
			"\tassert_eq!(std::env::var(\"REL_RUNNER_ACTIVE\").as_deref(), Ok(\"YES\"));\n",
			"}\n",
		),
	)
	.unwrap();

	let runner_marker = work_dir.path().join("rel-runner-marker.txt");
	let runner_path = ws.join("tools/runner.sh");
	fs::write(
		&runner_path,
		"#!/bin/sh\necho \"REL_RUNNER_OK\" >> \"$REL_RUNNER_MARKER\"\nexport REL_RUNNER_ACTIVE=YES\nexec \"$@\"\n",
	)
	.unwrap();
	fs::set_permissions(&runner_path, fs::Permissions::from_mode(0o755)).unwrap();

	// Workspace-root `.cargo/config` uses a workspace-relative runner path;
	// also plant a broken `.cargo/config.toml` to verify `config` wins.
	fs::write(
		ws.join(".cargo/config"),
		format!("[target.{triple}]\nrunner = [\"./tools/runner.sh\"]\n"),
	)
	.unwrap();
	fs::write(
		ws.join(".cargo/config.toml"),
		format!("[target.{triple}]\nrunner = [\"/nonexistent/must-not-win\"]\n"),
	)
	.unwrap();

	let out = work_dir.path().join("out");
	let target_dir = work_dir.path().join("target");
	fs::create_dir_all(&out).unwrap();
	let mut run_env = base_env.clone();
	run_env.insert(
		"CARGO_TARGET_DIR".into(),
		target_dir.to_string_lossy().into_owned(),
	);
	run_env.insert(
		"REL_RUNNER_MARKER".into(),
		runner_marker.to_string_lossy().into_owned(),
	);
	run_env.remove("RNX_FINAL_BUILD_ROUTES");
	run_env.remove("RNX_FINAL_BUILD_CHECKOUT");
	run_env.remove("MAKEFLAGS");

	let cmd: Vec<String> = [
		"cargo",
		catalogue::cargo_arg(),
		"test",
		"--offline",
		"-p",
		"member_pkg",
		"--lib",
	]
	.into_iter()
	.map(String::from)
	.collect();
	let (checks, _children) = run_separated_commands(
		&ws,
		&out,
		std::slice::from_ref(&cmd),
		&run_env,
		&run_env,
		&rnx_final_bin(),
	)
	.unwrap();
	assert_eq!(checks.len(), 1);
	assert_eq!(checks[0]["passed"], 1);
	let marker = fs::read_to_string(&runner_marker).unwrap();
	assert!(
		marker.contains("REL_RUNNER_OK"),
		"workspace-relative runner did not execute: {marker}"
	);
}

// ============================================================================
// Control 2: All-or-nothing exclusive barrier with mandatory blocking outside
// client acquire (zero partial reservation, zero deadlock, zero sleep race),
// cancellation recovery, and Cargo fallback with contracts enabled.
// ============================================================================

#[test]
fn control_2_queued_full_width_run_receives_own_slots_under_outside_borrow_without_deadlock() {
	let work_dir = SandboxDir::new("rnx-0407-c2-own-queue");
	let capacity = 8;
	let held = 4;
	let pool = Pool::create(&work_dir.path().join("jobserver.fifo"), capacity).unwrap();
	let stage_tokens = pool.take(held).unwrap().unwrap();
	let client = Client::from_environment(Some(&pool.flags()), Some(&held.to_string()))
		.unwrap()
		.unwrap();
	let lease_pool = LeasePool::new(Some(client.clone()), held);

	let live_slots = Arc::new(AtomicUsize::new(0));
	let peak_slots = Arc::new(AtomicUsize::new(0));
	let narrow_borrowed_while_queued = Arc::new(AtomicBool::new(false));
	let outside_borrowed_while_queued = Arc::new(AtomicBool::new(false));
	let full_width_acquired_after_holders = Arc::new(AtomicBool::new(false));
	let holders_released = Arc::new(AtomicBool::new(false));

	let bump = |live: &AtomicUsize, peak: &AtomicUsize, delta: usize| {
		let now = live.fetch_add(delta, Ordering::SeqCst) + delta;
		peak.fetch_max(now, Ordering::SeqCst);
		assert!(
			now <= capacity,
			"live slots {now} exceeded shared pool capacity {capacity}"
		);
	};

	// Outside sibling stage holds 1 implicit slot and will perform a MANDATORY
	// blocking `acquire(2)` from the shared FIFO while the full-width run is
	// queued for the stage's own slots.
	let outside_implicit = pool.take(1).unwrap().unwrap();
	bump(&live_slots, &peak_slots, 1);

	let holders_ready = Arc::new(Barrier::new(held + 1));
	let release_holders = Arc::new(Barrier::new(held + 1));

	std::thread::scope(|s| {
		// Narrow contract holders take all four of the stage's own slots.
		for _ in 0..held {
			let lp = Arc::clone(&lease_pool);
			let live = Arc::clone(&live_slots);
			let peak = Arc::clone(&peak_slots);
			let hr = Arc::clone(&holders_ready);
			let rh = Arc::clone(&release_holders);
			let done = Arc::clone(&holders_released);
			s.spawn(move || {
				let lease = lp.acquire(1).unwrap();
				bump(&live, &peak, 1);
				hr.wait();
				rh.wait();
				done.store(true, Ordering::SeqCst);
				live.fetch_sub(1, Ordering::SeqCst);
				lease.release().unwrap();
			});
		}

		holders_ready.wait();

		// The full-width test run queues while no own slots are available.
		let lp_full = Arc::clone(&lease_pool);
		let live_full = Arc::clone(&live_slots);
		let peak_full = Arc::clone(&peak_slots);
		let holders_done = Arc::clone(&holders_released);
		let full_ok = Arc::clone(&full_width_acquired_after_holders);
		let full_handle = s.spawn(move || {
			let lease = lp_full.acquire_full_width_run().unwrap();
			assert!(
				holders_done.load(Ordering::SeqCst),
				"full-width run must wait for existing own-slot holders"
			);
			bump(&live_full, &peak_full, held);
			full_ok.store(true, Ordering::SeqCst);
			std::thread::sleep(Duration::from_millis(25));
			live_full.fetch_sub(held, Ordering::SeqCst);
			lease.release().unwrap();
		});

		// Wait until the full-width run is queued for own slots.
		lease_pool.wait_full_width_queued();
		// Queued full-width run holds ZERO FIFO tokens: all 3 free FIFO tokens stay available.
		assert_eq!(pool.available().unwrap(), capacity - held - 1);

		// While the full-width run is queued, narrow work takes NO own slots
		// and may take whole tokens from the shared FIFO when free.
		let narrow_lease = lease_pool.acquire(1).unwrap();
		assert_eq!(
			lease_pool.snapshot().0,
			0,
			"narrow work must not consume stage own slots while full-width run is queued"
		);
		bump(&live_slots, &peak_slots, 1);
		narrow_borrowed_while_queued.store(true, Ordering::SeqCst);

		// Outside sibling performs a MANDATORY blocking `acquire(2)` while the
		// full-width run is queued and a narrow worker borrowed 1 FIFO token!
		let extra = client.acquire(2).unwrap();
		bump(&live_slots, &peak_slots, 2);
		outside_borrowed_while_queued.store(true, Ordering::SeqCst);

		// Release narrow FIFO borrower & outside tokens, then let own-slot holders finish.
		live_slots.fetch_sub(1, Ordering::SeqCst);
		narrow_lease.release().unwrap();
		live_slots.fetch_sub(2, Ordering::SeqCst);
		extra.release().unwrap();
		live_slots.fetch_sub(1, Ordering::SeqCst);
		pool.give(outside_implicit).unwrap();

		release_holders.wait();
		full_handle.join().unwrap();
	});

	assert!(narrow_borrowed_while_queued.load(Ordering::SeqCst));
	assert!(outside_borrowed_while_queued.load(Ordering::SeqCst));
	assert!(full_width_acquired_after_holders.load(Ordering::SeqCst));
	assert!(peak_slots.load(Ordering::SeqCst) <= capacity);
	lease_pool.check_clean().unwrap();
	pool.give(stage_tokens).unwrap();
	assert_physical_fifo_conserved(pool, capacity);
}

#[test]
fn full_width_run_uses_shared_tokens_while_a_contract_holds_an_own_slot() {
	let work_dir = SandboxDir::new("rnx-0429-full-width");
	let pool = Pool::create(&work_dir.path().join("jobserver.fifo"), 8).unwrap();
	let stage_tokens = pool.take(4).unwrap().unwrap();
	let client = Client::from_environment(Some(&pool.flags()), Some("4"))
		.unwrap()
		.unwrap();
	let leases = LeasePool::new(Some(client), 4);
	let contract = leases.acquire(1).unwrap();
	std::thread::scope(|scope| {
		let (admitted, entered) = std::sync::mpsc::channel();
		let (release, finished) = std::sync::mpsc::channel();
		let run_leases = &leases;
		let run = scope.spawn(move || {
			let lease = run_leases.acquire_full_width_run().unwrap();
			admitted.send(()).unwrap();
			finished.recv().unwrap();
			lease.release().unwrap();
		});
		let admission = entered.recv_timeout(Duration::from_secs(1));
		let observed = (leases.snapshot(), pool.available().unwrap());
		contract.release().unwrap();
		release.send(()).unwrap();
		run.join().unwrap();
		assert!(admission.is_ok(), "full-width run waited for the contract");
		assert_eq!(observed, ((0, 2), 3));
	});
	leases.check_clean().unwrap();
	pool.give(stage_tokens).unwrap();
	assert_physical_fifo_conserved(pool, 8);
}

#[test]
fn control_2_queued_full_width_cancellation_recovers_pool_and_slots_fully() {
	let work_dir = SandboxDir::new("rnx-0407-c2-cancel");
	let capacity = 6;
	let held = 4;
	let pool = Pool::create(&work_dir.path().join("jobserver.fifo"), capacity).unwrap();
	let stage_tokens = pool.take(held).unwrap().unwrap();
	let client = Client::from_environment(Some(&pool.flags()), Some(&held.to_string()))
		.unwrap()
		.unwrap();
	let lease_pool = LeasePool::new(Some(client.clone()), held);

	// Hold 1 own slot inside the stage and exhaust the remaining 2 FIFO tokens outside,
	// so both a queued full-width waiter AND a narrow waiter must wait and wake cleanly on cancel.
	let own_holder = lease_pool.acquire(1).unwrap();
	let outside = client.acquire(2).unwrap();

	std::thread::scope(|s| {
		let lp_full = Arc::clone(&lease_pool);
		let h_full = s.spawn(move || lp_full.acquire_full_width_run());

		lease_pool.wait_full_width_queued();
		let lp_narrow = Arc::clone(&lease_pool);
		let h_narrow = s.spawn(move || lp_narrow.acquire(1));
		std::thread::sleep(Duration::from_millis(30));

		lease_pool.cancel();

		assert!(
			h_full.join().unwrap().is_err(),
			"canceled queued full-width waiter must fail"
		);
		assert!(
			h_narrow.join().unwrap().is_err(),
			"canceled narrow waiter must wake and fail"
		);
	});

	own_holder.release().unwrap();
	lease_pool.check_clean().unwrap();
	outside.release().unwrap();
	pool.give(stage_tokens).unwrap();
	assert_physical_fifo_conserved(pool, capacity);
}

#[test]
fn control_2_cargo_fallback_preserves_contract_producer_and_runs_contracts() {
	let work_dir = SandboxDir::new("rnx-0407-c2-fallback-contracts");
	let ws = work_dir.path().join("ws");
	let crate_dir = ws.join("rune/crates/rune");
	let manifest_dir = ws.join("rune/tools/xtask/manifests");
	fs::create_dir_all(crate_dir.join("src")).unwrap();
	fs::create_dir_all(&manifest_dir).unwrap();
	fs::create_dir_all(ws.join(".cargo")).unwrap();

	let run_git = |args: &[&str]| {
		let out = Command::new("git")
			.current_dir(&ws)
			.args(args)
			.env("GIT_CONFIG_GLOBAL", "/dev/null")
			.env("GIT_AUTHOR_NAME", "test")
			.env("GIT_AUTHOR_EMAIL", "test@example.com")
			.env("GIT_COMMITTER_NAME", "test")
			.env("GIT_COMMITTER_EMAIL", "test@example.com")
			.output()
			.unwrap();
		assert!(out.status.success(), "{args:?}: {:?}", out.stderr);
	};
	run_git(&["init", "-q"]);

	fs::write(
		ws.join("Cargo.toml"),
		"[workspace]\nmembers = [\"rune/crates/rune\"]\nresolver = \"2\"\n\n[profile.engine-dev]\ninherits = \"dev\"\n",
	)
	.unwrap();
	fs::write(
		crate_dir.join("Cargo.toml"),
		concat!(
			"[package]\nname = \"rune\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n",
			"[features]\nexecution = []\nserde = []\n",
		),
	)
	.unwrap();
	fs::write(
		crate_dir.join("src/lib.rs"),
		concat!(
			"#[test]\n",
			"fn fallback_lib_check() {\n",
			"\tassert_eq!(std::env::var(\"FALLBACK_CFG_ENV\").unwrap(), \"ACTIVE\");\n",
			"}\n\n",
			"#[test]\n",
			"#[ignore = \"native contract fixture\"]\n",
			"fn contract_smoke() {\n",
			"\tuse std::io::Write as _;\n",
			"\tlet _ = writeln!(std::io::stdout(), \"\\nCONTRACT ROWS 1\");\n",
			"}\n",
		),
	)
	.unwrap();
	let manifest = json!({
		"version": 1,
		"reference": "fixture",
		"libraries": [{
			"name": "execution-serde",
			"features": "execution,serde",
			"passed": 1
		}],
		"clippy_features": [],
		"fixtures": [],
		"excluded_legacy": [],
		"cases": [{
			"name": "smoke",
			"selector": "contract_smoke",
			"rows": 1,
			"ignored": true,
			"exact": true,
			"sandbox": false,
			"empty_stderr": false,
			"env": {},
			"timeout": 30,
			"weight": 1
		}]
	});
	atomic_json(&manifest_dir.join("native.json"), &manifest).unwrap();

	let runner_script = work_dir.path().join("cfg-fallback-runner.sh");
	let runner_marker = work_dir.path().join("cfg-fallback-marker.txt");
	fs::write(
		&runner_script,
		"#!/bin/sh\necho \"CFG_RUNNER_OK\" >> \"$FALLBACK_RUNNER_MARKER\"\nexec \"$@\"\n",
	)
	.unwrap();
	fs::set_permissions(&runner_script, fs::Permissions::from_mode(0o755)).unwrap();

	// Configure BOTH Cargo `[env]` AND `target.'cfg(unix)'.runner` so Cargo fallback triggers!
	fs::write(
		ws.join(".cargo/config.toml"),
		format!(
			"[env]\nFALLBACK_CFG_ENV = \"ACTIVE\"\n\n[target.'cfg(unix)']\nrunner = [\"{}\"]\n",
			runner_script.display()
		),
	)
	.unwrap();

	// Generate Cargo.lock before committing so Cargo does not create an untracked
	// Cargo.lock during the build (which `child::source` would flag as source drift).
	let lock_out = Command::new("cargo")
		.current_dir(&ws)
		.args([catalogue::cargo_arg(), "generate-lockfile", "--offline"])
		.env_clear()
		.envs(&current_env())
		.output()
		.unwrap();
	assert!(
		lock_out.status.success(),
		"{}",
		String::from_utf8_lossy(&lock_out.stderr)
	);
	run_git(&["add", "."]);
	run_git(&["commit", "-q", "-m", "fixture"]);

	let out = work_dir.path().join("out");
	let target_dir = work_dir.path().join("target");
	let contract_root = work_dir.path().join("owned-contracts");
	let owner_dir = work_dir.path().join("owned-root-marker");
	fs::create_dir_all(&out).unwrap();
	fs::create_dir_all(&contract_root).unwrap();
	fs::create_dir_all(&owner_dir).unwrap();
	let mut env = current_env();
	// Exercise under an in-final wrapper with its own owned contract root!
	env.insert("RNX_FINAL".into(), "1".into());
	env.insert(
		"RNX_FINAL_OWNER".into(),
		owner_dir.to_string_lossy().into_owned(),
	);
	env.insert(
		"RNX_FINAL_CONTRACT_ROOT".into(),
		contract_root.to_string_lossy().into_owned(),
	);
	env.insert(
		"CARGO_TARGET_DIR".into(),
		target_dir.to_string_lossy().into_owned(),
	);
	env.insert(
		"FALLBACK_RUNNER_MARKER".into(),
		runner_marker.to_string_lossy().into_owned(),
	);

	let cmd: Vec<String> = [
		"cargo",
		catalogue::cargo_arg(),
		"test",
		"--offline",
		"--profile",
		"engine-dev",
		"-p",
		"rune",
		"--lib",
		"--no-default-features",
		"--features",
		"execution,serde",
	]
	.into_iter()
	.map(String::from)
	.collect();

	let outcome = run_separated_commands_with_contracts(
		&ws,
		&out,
		std::slice::from_ref(&cmd),
		&env,
		&env,
		&rnx_final_bin(),
	)
	.unwrap();

	assert_eq!(outcome.checks.len(), 1);
	assert_eq!(outcome.checks[0]["passed"], 1);
	assert_eq!(
		outcome.contracts["status"], "PASS",
		"contracts must still pass under Cargo fallback: {}",
		outcome.contracts
	);
	assert_eq!(outcome.contracts["cases"][0]["name"], "smoke");
	assert_eq!(outcome.contracts["cases"][0]["status"], "PASS");
	assert!(
		fs::read_to_string(&runner_marker)
			.unwrap()
			.contains("CFG_RUNNER_OK"),
		"Cargo fallback must have invoked cfg(unix) runner"
	);
	assert!(
		outcome
			.children
			.iter()
			.any(|c| c.label == "contracts-prebuilt-list"),
		"prebuilt contract verification trace missing"
	);
	assert!(
		outcome
			.children
			.iter()
			.any(|c| c.kind == "contract case" && c.label == "smoke"),
		"contract case trace missing"
	);
	assert!(
		contract_root.join("BINARY.json").is_file(),
		"owned RNX_FINAL_CONTRACT_ROOT must receive BINARY.json under in-final wrapper"
	);
}

#[test]
fn control_2_exclusive_stage_waits_for_quiet_and_refuses_bad_handoffs() {
	let root = repo_root();
	let out_probe = Path::new("/tmp/rnx-0407-sched-probe");
	let all_stages = catalogue::commands(out_probe, &root).unwrap();
	let targets = Targets::new(&root);
	let index = |name: &str| all_stages.iter().position(|(n, _)| n == name).unwrap();
	let ex_idx = index("rune-contracts-exclusive");
	let suite_idx = index("rune-suite");
	let fixed_idx = index("fixed-route");
	let plan: Vec<Resources> = all_stages
		.iter()
		.map(|(n, c)| scheduler::resources(n, c, &root, &targets).unwrap())
		.collect();
	let prods = scheduler::producers(&all_stages);
	assert_eq!(prods[ex_idx], vec![suite_idx]);
	assert_eq!(plan[ex_idx], [scheduler::ALONE.to_string()].into());
	assert!(plan[fixed_idx].is_empty());
	let (name, command) = &all_stages[fixed_idx];
	assert_eq!(scheduler::weight(name, command, &root).unwrap(), 4);
	let mut finished: BTreeSet<usize> = (0..all_stages.len())
		.filter(|&i| i != ex_idx && i != fixed_idx)
		.collect();
	let running = BTreeSet::from([fixed_idx]);
	let gate = |finished: &BTreeSet<usize>, running: &BTreeSet<usize>| {
		scheduler::gate_after(
			ex_idx,
			(0..=fixed_idx).filter(|&i| i != ex_idx),
			&plan,
			finished,
			running,
			&prods[ex_idx],
			finished,
		)
	};
	assert_eq!(gate(&finished, &running), Some(scheduler::Gate::Alone));
	let quiet = BTreeSet::new();
	finished.insert(fixed_idx);
	finished.remove(&suite_idx);
	assert_eq!(
		gate(&finished, &quiet),
		Some(scheduler::Gate::Producers(vec![suite_idx]))
	);
	finished.insert(suite_idx);
	assert_eq!(gate(&finished, &quiet), None);

	// --- Part B: Real handoff execution + absent, altered & failing handoff refusal ---
	let work_dir = SandboxDir::new("rnx-0407-c2-handoff");
	let ws = work_dir.path().join("ws");
	let crate_dir = ws.join("rune/crates/rune");
	let manifest_dir = ws.join("rune/tools/xtask/manifests");
	fs::create_dir_all(crate_dir.join("src")).unwrap();
	fs::create_dir_all(&manifest_dir).unwrap();

	let run_git = |args: &[&str]| {
		let out = Command::new("git")
			.current_dir(&ws)
			.args(args)
			.env("GIT_CONFIG_GLOBAL", "/dev/null")
			.env("GIT_AUTHOR_NAME", "test")
			.env("GIT_AUTHOR_EMAIL", "test@example.com")
			.env("GIT_COMMITTER_NAME", "test")
			.env("GIT_COMMITTER_EMAIL", "test@example.com")
			.output()
			.unwrap();
		assert!(out.status.success(), "{args:?}: {:?}", out.stderr);
	};
	run_git(&["init", "-q"]);
	fs::write(
		ws.join("Cargo.toml"),
		"[workspace]\nmembers = [\"rune/crates/rune\"]\nresolver = \"2\"\n\n[profile.engine-dev]\ninherits = \"dev\"\n",
	)
	.unwrap();
	fs::write(
		crate_dir.join("Cargo.toml"),
		"[package]\nname = \"rune\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\nexecution = []\nserde = []\n",
	)
	.unwrap();
	fs::write(
		crate_dir.join("src/lib.rs"),
		concat!(
			"#[test]\nfn unit_smoke() { assert_eq!(2 + 2, 4); }\n\n",
			"#[test]\n#[ignore = \"shared contract\"]\nfn contract_shared_case() {\n",
			"\tprintln!(\"\\nCONTRACT ROWS 1\");\n}\n\n",
			"#[test]\n#[ignore = \"exclusive contract\"]\nfn contract_exclusive_case() {\n",
			"\tprintln!(\"\\nCONTRACT ROWS 2\");\n}\n",
		),
	)
	.unwrap();
	let manifest = json!({
		"version": 1,
		"reference": "fixture",
		"libraries": [{"name": "execution-serde", "features": "execution,serde", "passed": 1}],
		"clippy_features": [],
		"fixtures": [],
		"excluded_legacy": [],
		"cases": [
			{
				"name": "shared_one",
				"selector": "contract_shared_case",
				"rows": 1,
				"ignored": true,
				"exact": true,
				"sandbox": false,
				"empty_stderr": false,
				"env": {},
				"timeout": 30,
				"weight": 1
			},
			{
				"name": "exclusive_one",
				"selector": "contract_exclusive_case",
				"rows": 2,
				"ignored": true,
				"exact": true,
				"sandbox": false,
				"empty_stderr": false,
				"exclusive": true,
				"env": {},
				"timeout": 30,
				"weight": 1
			}
		]
	});
	atomic_json(&manifest_dir.join("native.json"), &manifest).unwrap();
	let lock_out = Command::new("cargo")
		.current_dir(&ws)
		.args([catalogue::cargo_arg(), "generate-lockfile", "--offline"])
		.env_clear()
		.envs(&current_env())
		.output()
		.unwrap();
	assert!(lock_out.status.success());
	run_git(&["add", "."]);
	run_git(&["commit", "-q", "-m", "fixture"]);

	let suite_out = work_dir.path().join("final-pass/rune-suite");
	let suite_contracts_root = work_dir.path().join("suite-contracts-bulk");
	let target_dir = work_dir.path().join("target-handoff");
	fs::create_dir_all(&suite_out).unwrap();
	fs::create_dir_all(&suite_contracts_root).unwrap();
	let mut suite_env = current_env();
	suite_env.insert(
		"CARGO_TARGET_DIR".into(),
		target_dir.to_string_lossy().into_owned(),
	);
	suite_env.insert(
		"RNX_FINAL_CONTRACT_ROOT".into(),
		suite_contracts_root.to_string_lossy().into_owned(),
	);
	let cmd: Vec<String> = [
		"cargo",
		catalogue::cargo_arg(),
		"test",
		"--offline",
		"--profile",
		"engine-dev",
		"-p",
		"rune",
		"--lib",
		"--no-default-features",
		"--features",
		"execution,serde",
	]
	.into_iter()
	.map(String::from)
	.collect();
	let suite_outcome = run_separated_commands_with_contracts(
		&ws,
		&suite_out,
		std::slice::from_ref(&cmd),
		&suite_env,
		&suite_env,
		&rnx_final_bin(),
	)
	.unwrap();
	assert_eq!(suite_outcome.contracts["status"], "PASS");
	assert_eq!(suite_outcome.contracts["mode"], "shared-handoff");
	assert_eq!(
		suite_outcome.contracts["cases"].as_array().unwrap().len(),
		1
	);
	assert_eq!(suite_outcome.contracts["cases"][0]["name"], "shared_one");
	let suite_receipt = stage::receipt(
		"rune-suite",
		&suite_out,
		|| Ok(suite_outcome.checks.clone()),
		|| Ok(suite_outcome.contracts.clone()),
	)
	.unwrap();
	atomic_json(&suite_out.join("RESULT.json"), &suite_receipt).unwrap();
	let suite_result_sha_before = digest(&suite_out.join("RESULT.json")).unwrap();
	let suite_contracts_sha_before = digest(&suite_out.join("CONTRACTS.json")).unwrap();

	// 1. Valid handoff succeeds, keeps rune-suite immutable, runs exclusive case in its own bulk root,
	//    and matches a legacy single-stage 0406 receipt via compare_native_contracts!
	let ex_out = work_dir.path().join("final-pass/rune-contracts-exclusive");
	let ex_contracts_root = work_dir.path().join("exclusive-contracts-bulk");
	fs::create_dir_all(&ex_out).unwrap();
	fs::create_dir_all(&ex_contracts_root).unwrap();
	let mut ex_env = current_env();
	ex_env.insert("RNX_FINAL".into(), "1".into());
	ex_env.insert(
		"RNX_FINAL_CONTRACT_ROOT".into(),
		ex_contracts_root.to_string_lossy().into_owned(),
	);
	ex_env.insert(
		controller::HANDOFF_RECEIPT.into(),
		suite_out.join("RESULT.json").to_string_lossy().into_owned(),
	);
	ex_env.insert(
		controller::HANDOFF_SHA256.into(),
		suite_result_sha_before.clone(),
	);
	let ex_receipt = stage::contracts_exclusive(
		&ws,
		&ex_out,
		&suite_out,
		&ex_env,
		&rnx_final::contracts::Live {
			env: ex_env.clone(),
		},
	)
	.unwrap();
	assert_eq!(ex_receipt["status"], "PASS", "{ex_receipt}");
	assert_eq!(
		ex_receipt["contracts"]["handoff_result_sha256"],
		json!(suite_result_sha_before)
	);
	assert_eq!(
		ex_receipt["contracts"]["handoff_sha256"],
		json!(suite_contracts_sha_before)
	);
	atomic_json(&ex_out.join("RESULT.json"), &ex_receipt).unwrap();
	let combined_cases = ex_receipt["contracts"]["cases"].as_array().unwrap();
	assert_eq!(combined_cases.len(), 2);
	assert_eq!(combined_cases[0]["name"], "shared_one");
	assert_eq!(combined_cases[1]["name"], "exclusive_one");
	assert_eq!(combined_cases[1]["status"], "PASS");
	assert!(
		ex_contracts_root
			.join("exclusive_one/RESULT.json")
			.is_file()
	);
	assert_eq!(
		digest(&suite_out.join("RESULT.json")).unwrap(),
		suite_result_sha_before,
		"rune-contracts-exclusive must never modify rune-suite/RESULT.json"
	);
	assert_eq!(
		digest(&suite_out.join("CONTRACTS.json")).unwrap(),
		suite_contracts_sha_before,
		"rune-contracts-exclusive must never modify rune-suite/CONTRACTS.json"
	);

	// Legacy 0406 single-stage vs split 0407 comparison must PASS on identical cases.
	let legacy_final = work_dir.path().join("final-0406-legacy");
	fs::create_dir_all(legacy_final.join("rune-suite")).unwrap();
	let mut legacy_contracts = ex_receipt["contracts"].clone();
	legacy_contracts
		.as_object_mut()
		.unwrap()
		.remove("handoff_receipt");
	legacy_contracts
		.as_object_mut()
		.unwrap()
		.remove("handoff_sha256");
	atomic_json(
		&legacy_final.join("rune-suite/RESULT.json"),
		&json!({"status": "PASS", "stage": "rune-suite", "contracts": legacy_contracts}),
	)
	.unwrap();
	let cmp = compare_native_contracts(&legacy_final, &work_dir.path().join("final-pass")).unwrap();
	assert_eq!(cmp["status"], "PASS", "{cmp}");
	assert_eq!(cmp["first_layout"], "single");
	assert_eq!(cmp["second_layout"], "split");
	assert_eq!(cmp["first_cases"], 2);
	assert_eq!(cmp["second_cases"], 2);

	// 2. Absent, altered, failing, and post-acceptance-mutated bound producer receipt
	//    handoffs each fail rune-contracts-exclusive in controller::run BEFORE running
	//    the exclusive case.
	#[derive(Clone, Copy, PartialEq, Eq)]
	enum BadHandoff {
		Absent,
		Altered,
		Failing,
		BoundReceiptAlteredAfterAcceptance,
	}
	struct BadHandoffHooks {
		ws: PathBuf,
		source_suite: PathBuf,
		mode: BadHandoff,
		exclusive_case_ran: Arc<AtomicBool>,
	}
	impl Hooks for BadHandoffHooks {
		fn head(&self, _: &Path) -> Option<String> {
			Some("c".into())
		}
		fn disk_check(&self, _: &Path, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn disk_free(&self, _: &Path) -> Result<u64> {
			Ok(common::AMPLE_DISK_BYTES)
		}
		fn select(
			&self,
			root: &Path,
			out: &Path,
			_: Option<&[String]>,
			scope: &str,
			_: &Environment,
		) -> Result<Value> {
			let mut sel = common::selection(
				scope,
				json!("c"),
				json!([
					[
						"rune-suite",
						[
							"rnx-final",
							"stage",
							"suite",
							"--stage",
							"rune-suite",
							"--out",
							out.join("rune-suite")
						]
					],
					[
						"rune-contracts-exclusive",
						[
							"rnx-final",
							"stage",
							"contracts-exclusive",
							"--out",
							out.join("rune-contracts-exclusive"),
							"--handoff",
							out.join("rune-suite")
						]
					]
				]),
			);
			sel["out"] = json!(out);
			sel["root"] = json!(root);
			Ok(sel)
		}
		fn check_selection(&self, _: &Value, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn finalize(
			&self,
			_: &Value,
			evidence: &Map<String, Value>,
			_: &Path,
			_: &Environment,
		) -> Result<Value> {
			Ok(common::finalization_of(evidence))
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
		fn stage(&self, call: &StageCall) -> Option<Result<Done>> {
			Some((|| {
				let out = call.log.parent().unwrap();
				if call.name == "rune-suite" {
					let dst = out.join("rune-suite");
					fs::create_dir_all(&dst)?;
					fs::copy(
						self.source_suite.join("CHILDREN.json"),
						dst.join("CHILDREN.json"),
					)?;
					match self.mode {
						BadHandoff::Absent => {
							// Omit CONTRACTS.json while publishing a passing RESULT.json.
							fs::copy(
								self.source_suite.join("RESULT.json"),
								dst.join("RESULT.json"),
							)?;
						}
						BadHandoff::Altered => {
							fs::copy(
								self.source_suite.join("RESULT.json"),
								dst.join("RESULT.json"),
							)?;
							let mut c: Value = serde_json::from_slice(&fs::read(
								self.source_suite.join("CONTRACTS.json"),
							)?)?;
							c["cases"][0]["passed"] = json!(999);
							atomic_json(&dst.join("CONTRACTS.json"), &c)?;
						}
						BadHandoff::Failing => {
							let mut c: Value = serde_json::from_slice(&fs::read(
								self.source_suite.join("CONTRACTS.json"),
							)?)?;
							c["status"] = json!("FAIL");
							atomic_json(&dst.join("CONTRACTS.json"), &c)?;
							let mut r: Value = serde_json::from_slice(&fs::read(
								self.source_suite.join("RESULT.json"),
							)?)?;
							r["contracts"] = c;
							atomic_json(&dst.join("RESULT.json"), &r)?;
						}
						BadHandoff::BoundReceiptAlteredAfterAcceptance => {
							// Publish a valid passing handoff so the controller accepts
							// and binds its original RESULT.json SHA-256 at admission.
							fs::copy(
								self.source_suite.join("RESULT.json"),
								dst.join("RESULT.json"),
							)?;
							fs::copy(
								self.source_suite.join("CONTRACTS.json"),
								dst.join("CONTRACTS.json"),
							)?;
						}
					}
					let suite_receipt_path = dst.join("RESULT.json");
					let suite_receipt_sha = digest(&suite_receipt_path)?;
					fs::create_dir_all(&call.directory)?;
					let mut row = common::stage_receipt(true, 0, json!([]), json!({}));
					row["context"]["kind"] = json!("producer");
					row["producer"] = json!({
						"schema": 1,
						"context": invocation_id(),
						"invocation": invocation_id(),
						"source": "s",
						"status": "PASS",
						"receipt": suite_receipt_path,
						"sha256": suite_receipt_sha,
					});
					let result = call.directory.join("RESULT.json");
					atomic_json(&result, &row)?;
					return Ok(Done {
						returncode: 0,
						validation: json!({"path": result, "sha256": digest(&result)?}),
						declared_output: None,
						cpu_user_seconds: None,
						cpu_system_seconds: None,
					});
				}
				if call.name == "rune-contracts-exclusive" {
					let dst = out.join("rune-contracts-exclusive");
					fs::create_dir_all(&dst)?;
					let handoff = out.join("rune-suite");
					if self.mode == BadHandoff::BoundReceiptAlteredAfterAcceptance {
						// Alter BOTH RESULT.json and CONTRACTS.json consistently AFTER
						// the controller accepted and bound rune-suite's producer receipt!
						let mut c: Value =
							serde_json::from_slice(&fs::read(handoff.join("CONTRACTS.json"))?)?;
						c["seconds"] = json!(9876.5);
						atomic_json(&handoff.join("CONTRACTS.json"), &c)?;
						let mut r: Value =
							serde_json::from_slice(&fs::read(handoff.join("RESULT.json"))?)?;
						r["contracts"] = c;
						atomic_json(&handoff.join("RESULT.json"), &r)?;
					}
					let mut env = current_env();
					env.insert("RNX_FINAL".into(), "1".into());
					for key in [
						"RNX_FINAL_CONTRACT_ROOT",
						controller::HANDOFF_RECEIPT,
						controller::HANDOFF_SHA256,
					] {
						if let Some(val) = call.environment.get(key) {
							env.insert(key.into(), val.clone());
						}
					}
					let r = stage::contracts_exclusive(
						&self.ws,
						&dst,
						&handoff,
						&env,
						&rnx_final::contracts::Live { env: env.clone() },
					)?;
					if let Some(bulk) = env.get("RNX_FINAL_CONTRACT_ROOT")
						&& Path::new(bulk).join("exclusive_one").exists()
					{
						self.exclusive_case_ran.store(true, Ordering::SeqCst);
					}
					atomic_json(&dst.join("RESULT.json"), &r)?;
					let ok = r["status"] == "PASS";
					fs::create_dir_all(&call.directory)?;
					let row =
						common::stage_receipt(ok, if ok { 0 } else { 1 }, json!([]), json!({}));
					let result = call.directory.join("RESULT.json");
					atomic_json(&result, &row)?;
					return Ok(Done {
						returncode: if ok { 0 } else { 1 },
						validation: json!({"path": result, "sha256": digest(&result)?}),
						declared_output: None,
						cpu_user_seconds: None,
						cpu_system_seconds: None,
					});
				}
				unreachable!("unexpected stage {}", call.name)
			})())
		}
	}

	for (label, mode) in [
		("absent", BadHandoff::Absent),
		("altered", BadHandoff::Altered),
		("failing", BadHandoff::Failing),
		(
			"bound-receipt-altered-after-acceptance",
			BadHandoff::BoundReceiptAlteredAfterAcceptance,
		),
	] {
		let exclusive_ran = Arc::new(AtomicBool::new(false));
		let out = work_dir.path().join(format!("final-bad-{label}"));
		let settings = Settings {
			root: ws.clone(),
			out: out.clone(),
			names: None,
			scope: "required".into(),
			fresh: false,
			environment: current_env(),
			guardian: rnx_final_bin(),
			started: Instant::now(),
			bootstrap: None,
			unit: None,
			hooks: Arc::new(BadHandoffHooks {
				ws: ws.clone(),
				source_suite: suite_out.clone(),
				mode,
				exclusive_case_ran: Arc::clone(&exclusive_ran),
			}),
			tokens: Some(4),
		};
		let verdict = controller::run(&settings).unwrap();
		assert_eq!(
			verdict["status"], "FAIL",
			"{label} handoff must fail controller::run: {verdict}"
		);
		assert_eq!(
			verdict["failed_stage"], "rune-contracts-exclusive",
			"{label} handoff must fail at rune-contracts-exclusive: {verdict}"
		);
		assert!(
			!exclusive_ran.load(Ordering::SeqCst),
			"{label} handoff must refuse BEFORE running the exclusive case"
		);
		if mode == BadHandoff::BoundReceiptAlteredAfterAcceptance {
			let ex_doc: Value = serde_json::from_slice(
				&fs::read(out.join("rune-contracts-exclusive/RESULT.json")).unwrap(),
			)
			.unwrap();
			let err = ex_doc["error"].as_str().unwrap_or_default();
			assert!(
				err.contains("controller-accepted producer binding"),
				"expected admission binding mismatch error, got: {err}"
			);
		}
	}
}

// ============================================================================
// Control 3: Pool width (1/5 reserve, cap at 14, refuse < 14 before any stage,
// Schedule.pool recording), debug-first dispatch ordering, and Config B lanes.
// ============================================================================

#[test]
fn control_3_pool_width_fifth_reserve_cap_refuse_and_schedule_observation() {
	use job_budget::memory::{
		FINAL_TOKEN_MEMORY_BYTES, GIB, JOB_MEMORY_BYTES, Observation, build_jobs, final_jobs,
	};

	let obs_bytes =
		|mem_bytes: u64, cgroup_bytes: u64, cpus: usize, binding_limit: &str| Observation {
			cpu_ids: (0..cpus).collect(),
			mem_available_bytes: mem_bytes,
			ancestor_headroom_bytes: cgroup_bytes,
			binding_cgroup: if cgroup_bytes >= mem_bytes {
				"host".into()
			} else {
				"/rnx-final.scope".into()
			},
			binding_limit: binding_limit.into(),
			groups: vec![],
		};

	// Distinct pool token budget (2.75 GiB) while build_jobs stays at 3 GiB.
	assert_eq!(JOB_MEMORY_BYTES, 3 * GIB);
	assert_eq!(FINAL_TOKEN_MEMORY_BYTES, (11 * GIB) / 4);
	let nano_bytes: u64 = 52_796_468 * 1024;
	let nano_obs = obs_bytes(nano_bytes, nano_bytes, 16, "MemAvailable");
	assert_eq!(final_jobs(&nano_obs).unwrap(), 14);
	assert_eq!(build_jobs(&nano_obs).unwrap(), 16);
	assert_eq!(
		build_jobs(&obs_bytes(48 * GIB, 48 * GIB, 28, "MemAvailable")).unwrap(),
		15
	);
	// Below ~48.125 GiB (e.g. 48.1 GiB) derives 13 on either host or ancestor headroom.
	let below_14: u64 = (481 * GIB) / 10;
	assert_eq!(
		final_jobs(&obs_bytes(below_14, 64 * GIB, 16, "MemAvailable")).unwrap(),
		13
	);
	assert_eq!(
		final_jobs(&obs_bytes(64 * GIB, below_14, 16, "memory.max")).unwrap(),
		13
	);
	assert_eq!(
		final_jobs(&obs_bytes(64 * GIB, 60 * GIB, 28, "memory.high")).unwrap(),
		17
	);

	struct WidthHooks {
		observation: Observation,
		stages_started: Arc<AtomicUsize>,
	}
	impl Hooks for WidthHooks {
		fn head(&self, _: &Path) -> Option<String> {
			Some("c".into())
		}
		fn disk_check(&self, _: &Path, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn disk_free(&self, _: &Path) -> Result<u64> {
			Ok(common::AMPLE_DISK_BYTES)
		}
		fn memory_observation(&self) -> Result<Observation> {
			Ok(self.observation.clone())
		}
		fn select(
			&self,
			root: &Path,
			out: &Path,
			_: Option<&[String]>,
			scope: &str,
			_: &Environment,
		) -> Result<Value> {
			let mut sel = common::selection(
				scope,
				json!("c"),
				json!([["commit-discipline", ["python3", "-B", "ci/preflight.py"]]]),
			);
			sel["out"] = json!(out);
			sel["root"] = json!(root);
			Ok(sel)
		}
		fn check_selection(&self, _: &Value, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn finalize(
			&self,
			_: &Value,
			evidence: &Map<String, Value>,
			_: &Path,
			_: &Environment,
		) -> Result<Value> {
			Ok(common::finalization_of(evidence))
		}
		fn resources(&self, _: &str, _: &[String], _: &Path, _: &Targets) -> Result<Resources> {
			Ok([scheduler::FIRST.to_string()].into())
		}
		fn weight(&self, _: &str, _: &[String], _: &Path) -> Result<usize> {
			Ok(1)
		}
		fn tools_identity(&self, _: &Settings) -> Result<Value> {
			Ok(json!({}))
		}
		fn stage(&self, call: &StageCall) -> Option<Result<Done>> {
			self.stages_started.fetch_add(1, Ordering::SeqCst);
			Some((|| {
				fs::create_dir_all(&call.directory)?;
				let row = common::stage_receipt(true, 0, json!([]), json!({}));
				let result = call.directory.join("RESULT.json");
				atomic_json(&result, &row)?;
				Ok(Done {
					returncode: 0,
					validation: json!({"path": result, "sha256": digest(&result)?}),
					declared_output: None,
					cpu_user_seconds: None,
					cpu_system_seconds: None,
				})
			})())
		}
	}

	let work_dir = SandboxDir::new("rnx-0407-c3-width");
	let root = work_dir.path().join("checkout");
	fs::create_dir_all(&root).unwrap();

	// 1. Derived > 14 (60 GiB -> 17) on complete scope is capped at 14 and recorded in SCHEDULE.json.
	let out_cap = work_dir.path().join("final-cap");
	let started_cap = Arc::new(AtomicUsize::new(0));
	let settings_cap = Settings {
		root: root.clone(),
		out: out_cap.clone(),
		names: None,
		scope: "complete".into(),
		fresh: false,
		environment: current_env(),
		guardian: rnx_final_bin(),
		started: Instant::now(),
		bootstrap: None,
		unit: None,
		hooks: Arc::new(WidthHooks {
			observation: obs_bytes(64 * GIB, 60 * GIB, 28, "memory.high"),
			stages_started: Arc::clone(&started_cap),
		}),
		tokens: None,
	};
	let verdict_cap = controller::run(&settings_cap).unwrap();
	assert_eq!(verdict_cap["status"], "PASS", "{verdict_cap}");
	assert_eq!(started_cap.load(Ordering::SeqCst), 1);
	let sched: Schedule =
		serde_json::from_slice(&fs::read(out_cap.join("SCHEDULE.json")).unwrap()).unwrap();
	schedule::validate(&sched, &["commit-discipline".into()]).unwrap();
	let pool_rec = sched
		.pool
		.expect("SCHEDULE.json must record pool observation");
	assert_eq!(pool_rec.effective_width, SCORED_POOL_WIDTH);
	assert_eq!(pool_rec.derived_width, 17);
	assert_eq!(pool_rec.mem_available_bytes, 64 * GIB);
	assert_eq!(pool_rec.cpu_affinity.len(), 28);
	assert_eq!(pool_rec.binding_limit, "memory.high (/rnx-final.scope)");

	// 2. Derived < 14 (48.1 GiB -> 13) refuses BEFORE ANY STAGE STARTS on both
	//    ancestor-limited and host-limited observations.
	for (label, observation, expected_limit) in [
		(
			"ancestor-limited",
			obs_bytes(64 * GIB, below_14, 16, "memory.max"),
			"memory.max",
		),
		(
			"host-limited",
			obs_bytes(below_14, 64 * GIB, 16, "MemAvailable"),
			"MemAvailable",
		),
	] {
		let out_refuse = work_dir.path().join(format!("final-refuse-{label}"));
		let started_refuse = Arc::new(AtomicUsize::new(0));
		let settings_refuse = Settings {
			root: root.clone(),
			out: out_refuse.clone(),
			names: None,
			scope: "complete".into(),
			fresh: false,
			environment: current_env(),
			guardian: rnx_final_bin(),
			started: Instant::now(),
			bootstrap: None,
			unit: None,
			hooks: Arc::new(WidthHooks {
				observation,
				stages_started: Arc::clone(&started_refuse),
			}),
			tokens: None,
		};
		let err_text = controller::run(&settings_refuse)
			.expect_err("scored complete final deriving < 14 tokens must refuse to start")
			.to_string();
		assert_eq!(
			started_refuse.load(Ordering::SeqCst),
			0,
			"{label}: scored complete final deriving < 14 tokens must refuse before starting any stage"
		);
		assert!(
			err_text.contains("14") && err_text.contains(expected_limit),
			"{label}: refusal error must name 14 tokens and binding limit ({expected_limit}): {err_text}"
		);
	}
}

#[test]
fn control_3_rune_suite_debug_first_blocks_engine_dev_and_contracts_until_debug_lane_released() {
	let work_dir = SandboxDir::new("rnx-0407-c3-debug-first");
	let ws = work_dir.path().join("ws");
	let crate_dir = ws.join("rune/crates/rune");
	let manifest_dir = ws.join("rune/tools/xtask/manifests");
	fs::create_dir_all(crate_dir.join("src")).unwrap();
	fs::create_dir_all(&manifest_dir).unwrap();

	let run_git = |args: &[&str]| {
		let out = Command::new("git")
			.current_dir(&ws)
			.args(args)
			.env("GIT_CONFIG_GLOBAL", "/dev/null")
			.env("GIT_AUTHOR_NAME", "test")
			.env("GIT_AUTHOR_EMAIL", "test@example.com")
			.env("GIT_COMMITTER_NAME", "test")
			.env("GIT_COMMITTER_EMAIL", "test@example.com")
			.output()
			.unwrap();
		assert!(out.status.success(), "{args:?}: {:?}", out.stderr);
	};
	run_git(&["init", "-q"]);
	fs::write(
		ws.join("Cargo.toml"),
		"[workspace]\nmembers = [\"rune/crates/rune\"]\nresolver = \"2\"\n\n[profile.engine-dev]\ninherits = \"dev\"\n",
	)
	.unwrap();
	fs::write(
		crate_dir.join("Cargo.toml"),
		"[package]\nname = \"rune\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\nexecution = []\nserde = []\n",
	)
	.unwrap();
	fs::write(
		crate_dir.join("src/lib.rs"),
		concat!(
			"#[test]\nfn debug_or_edev_unit() { assert_eq!(1 + 1, 2); }\n\n",
			"#[test]\n#[ignore = \"shared contract\"]\nfn contract_debug_first_smoke() {\n",
			"\tprintln!(\"\\nCONTRACT ROWS 1\");\n}\n",
		),
	)
	.unwrap();
	let manifest = json!({
		"version": 1,
		"reference": "fixture",
		"libraries": [{"name": "execution-serde", "features": "execution,serde", "passed": 1}],
		"clippy_features": [],
		"fixtures": [],
		"excluded_legacy": [],
		"cases": [{
			"name": "shared_after_debug",
			"selector": "contract_debug_first_smoke",
			"rows": 1,
			"ignored": true,
			"exact": true,
			"sandbox": false,
			"empty_stderr": false,
			"env": {},
			"timeout": 30,
			"weight": 1
		}]
	});
	atomic_json(&manifest_dir.join("native.json"), &manifest).unwrap();
	let lock_out = Command::new("cargo")
		.current_dir(&ws)
		.args([catalogue::cargo_arg(), "generate-lockfile", "--offline"])
		.env_clear()
		.envs(&current_env())
		.output()
		.unwrap();
	assert!(lock_out.status.success());
	run_git(&["add", "."]);
	run_git(&["commit", "-q", "-m", "fixture"]);

	let out = work_dir.path().join("out");
	let target_dir = work_dir.path().join("target");
	let marker = work_dir.path().join("debug-release.marker");
	fs::create_dir_all(&out).unwrap();
	fs::write(&marker, "").unwrap();
	let mut env = current_env();
	env.insert(
		"CARGO_TARGET_DIR".into(),
		target_dir.to_string_lossy().into_owned(),
	);
	let mut stage_env = env.clone();
	stage_env.insert(
		"RNX_FINAL_DEBUG_RELEASE".into(),
		marker.to_string_lossy().into_owned(),
	);

	let commands: Vec<Vec<String>> = vec![
		// cmd-0: root debug build (no --profile engine-dev)
		[
			"cargo",
			catalogue::cargo_arg(),
			"test",
			"--offline",
			"-p",
			"rune",
			"--lib",
			"--no-default-features",
			"--features",
			"execution",
		]
		.into_iter()
		.map(String::from)
		.collect(),
		// cmd-1: engine-dev build (contract producer)
		[
			"cargo",
			catalogue::cargo_arg(),
			"test",
			"--offline",
			"--profile",
			"engine-dev",
			"-p",
			"rune",
			"--lib",
			"--no-default-features",
			"--features",
			"execution,serde",
		]
		.into_iter()
		.map(String::from)
		.collect(),
	];

	let outcome = run_separated_commands_with_contracts(
		&ws,
		&out,
		&commands,
		&stage_env,
		&env,
		&rnx_final_bin(),
	)
	.unwrap();
	assert_eq!(outcome.checks.len(), 2);
	assert_eq!(outcome.contracts["status"], "PASS");
	assert_eq!(fs::read_to_string(&marker).unwrap(), "released");

	let cmd0_build = outcome
		.children
		.iter()
		.find(|c| c.kind == "build" && c.label == "cmd-0")
		.expect("cmd-0 build trace");
	let cmd1_build = outcome
		.children
		.iter()
		.find(|c| c.kind == "build" && c.label == "cmd-1")
		.expect("cmd-1 build trace");
	let contract_case = outcome
		.children
		.iter()
		.find(|c| c.kind == "contract case" && c.label == "shared_after_debug")
		.expect("shared contract trace");
	assert!(
		cmd0_build.ended <= cmd1_build.started,
		"engine-dev build (started={}) started before debug build finished (ended={})",
		cmd1_build.started,
		cmd0_build.ended
	);
	assert!(
		cmd0_build.ended <= contract_case.started,
		"shared contract (started={}) started before debug build finished (ended={})",
		contract_case.started,
		cmd0_build.ended
	);

	// Bound test runs must record both queued and acquired timestamps in order.
	let cmd0_run = outcome
		.children
		.iter()
		.find(|c| c.kind == "run" && c.label.starts_with("cmd-0-"))
		.expect("cmd-0 run trace");
	let queued = cmd0_run.queued.expect("cmd-0 run queued timestamp");
	let acquired = cmd0_run.acquired.expect("cmd-0 run acquired timestamp");
	assert!(
		queued <= acquired && acquired <= cmd0_run.started && cmd0_run.started <= cmd0_run.ended,
		"invalid queue timeline: queued={queued} acquired={acquired} started={} ended={}",
		cmd0_run.started,
		cmd0_run.ended
	);
}

#[test]
fn control_3_config_b_lanes_separate_moved_stages_and_toolchains_and_clean_up() {
	let root = repo_root();
	let targets = Targets::new(&root);
	let tc_flag = catalogue::cargo_arg();

	let group = |stage: &str, cmd: &[&str]| -> PathBuf {
		let argv: Vec<String> = cmd.iter().map(|s| s.to_string()).collect();
		build_targets::sharing_group(&root, &targets, stage, &argv, false).unwrap()
	};

	let root_debug = group(
		"rune-suite",
		&["cargo", tc_flag, "test", "--locked", "-p", "rune", "--lib"],
	);
	assert_eq!(root_debug, Path::new("target/debug"));

	let no_std_lint = group(
		"lint-package-no-std",
		&[
			"cargo",
			"+nightly-2026-09-01",
			"clippy",
			"--locked",
			"--manifest-path",
			"rune/no-std/Cargo.toml",
		],
	);
	let no_std_pkg = group(
		"package-no-std",
		&[
			"cargo",
			"+nightly-2026-09-01",
			"run",
			"--locked",
			"--manifest-path",
			"rune/no-std/Cargo.toml",
		],
	);
	assert_eq!(no_std_lint, no_std_pkg);
	assert_ne!(no_std_lint, root_debug);
	assert!(
		no_std_lint
			.to_string_lossy()
			.contains("toolchain-nightly-2026-09-01")
	);

	let root_nightly = group(
		"hypothetical-nightly",
		&["cargo", "+nightly-2026-09-01", "check", "--locked"],
	);
	assert_ne!(root_nightly, root_debug);
	assert_eq!(
		root_nightly,
		Path::new("target/toolchain-nightly-2026-09-01/debug")
	);

	let g_budget = group(
		"budget-controls",
		&[
			"cargo",
			tc_flag,
			"test",
			"--locked",
			"--manifest-path",
			"rune/tools/budget/Cargo.toml",
		],
	);
	let g_final = group(
		"final-controls",
		&[
			"cargo",
			tc_flag,
			"test",
			"--locked",
			"--manifest-path",
			"tools/final/Cargo.toml",
		],
	);
	let g_xtask = group(
		"lint-package-xtask",
		&[
			"cargo",
			tc_flag,
			"clippy",
			"--locked",
			"--manifest-path",
			"rune/tools/xtask/Cargo.toml",
		],
	);
	assert_eq!(g_budget, Path::new("target/tools-debug/debug"));
	assert_eq!(g_final, g_budget);
	assert_eq!(g_xtask, g_budget);
	assert_ne!(g_budget, root_debug);

	let g_builder = group(
		"lint-package-builder",
		&[
			"cargo",
			tc_flag,
			"clippy",
			"--locked",
			"--manifest-path",
			"rune/tools/builder/Cargo.toml",
		],
	);
	let g_generate = group(
		"lint-package-generate",
		&[
			"cargo",
			tc_flag,
			"clippy",
			"--locked",
			"--manifest-path",
			"rune/tools/generate/Cargo.toml",
		],
	);
	let g_site = group(
		"lint-package-site",
		&[
			"cargo",
			tc_flag,
			"clippy",
			"--locked",
			"--manifest-path",
			"rune/tools/site/Cargo.toml",
		],
	);
	assert_eq!(g_builder, Path::new("target/builder-debug/debug"));
	assert_eq!(g_generate, Path::new("target/generate-debug/debug"));
	assert_eq!(g_site, Path::new("target/site-debug/debug"));

	let g_engine_image = group(
		"engine-image-controls",
		&[
			"cargo",
			tc_flag,
			"test",
			"--locked",
			"--manifest-path",
			"engine/image/Cargo.toml",
			"--features",
			"linked",
		],
	);
	assert_eq!(g_engine_image, root_debug);

	let work_dir = SandboxDir::new("rnx-0407-c3-clean");
	let area = work_dir.path().join("source");
	fs::create_dir_all(area.join("src")).unwrap();
	fs::write(
		area.join("Cargo.toml"),
		"[package]\nname = \"moved_tool\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
	)
	.unwrap();
	fs::write(area.join("src/lib.rs"), "pub fn ping() -> u8 { 1 }\n").unwrap();
	let moved_target = area.join("target/final-builds/target/tools-debug/debug");
	fs::create_dir_all(moved_target.parent().unwrap()).unwrap();
	let recipes = area.join("target/build-recipes");
	fs::create_dir_all(&recipes).unwrap();
	let route = json!({
		"recipe": "moved-tool",
		"target": moved_target,
		"products": recipes.join("moved-tool.products"),
	});
	let out = Command::new(rnx_final_bin())
		.current_dir(&area)
		.args([
			"build-cargo",
			&route.to_string(),
			"cargo",
			tc_flag,
			"check",
			"--offline",
		])
		.output()
		.unwrap();
	assert!(
		out.status.success(),
		"{}",
		String::from_utf8_lossy(&out.stderr)
	);
	assert!(moved_target.starts_with(area.join("target/final-builds")));
	assert!(moved_target.join("CACHEDIR.TAG").is_file());

	let clean = Command::new("cargo")
		.current_dir(&area)
		.args([
			tc_flag,
			"clean",
			"--target-dir",
			moved_target.to_str().unwrap(),
			"--offline",
		])
		.env("CARGO_BUILD_BUILD_DIR", &moved_target)
		.output()
		.unwrap();
	assert!(clean.status.success());
	fs::remove_dir_all(area.join("target/final-builds")).unwrap();
	assert!(!moved_target.exists());
	let _ = (BuildTargets::prepare, Route::is_root_debug);
}

// ============================================================================
// Control 4: Pure-Rust command-owned CPU accounting (no Python), canceled
// sibling + canceled child::run CPU attribution, controller-written
// SCHEDULE.json with nested CHILDREN.json and required-CHILDREN.json check,
// 0406 backward compatibility, and admission invariance.
// ============================================================================

#[test]
fn control_4_overlap_cpu_accounting_isolates_siblings_including_canceled_without_double_count() {
	let work_dir = SandboxDir::new("rnx-0407-c4-cpu");
	let groups_inner = work_dir.path().join("inner-guards");
	let stopper = Arc::new(Stopper::default());
	let runner =
		Arc::new(ChildRunner::new(rnx_final_bin(), groups_inner, Arc::clone(&stopper)).unwrap());
	let env = current_env();
	let ready_file = work_dir.path().join("c_ready");

	let (mut a_cpu, mut b_cpu, mut c_cpu) = (0.0, 0.0, 0.0);
	std::thread::scope(|s| {
		let r_a = Arc::clone(&runner);
		let mut env_a = env.clone();
		env_a.insert("RNX_0407_HELPER_MODE".into(), "heavy_with_child".into());
		let log_a = work_dir.path().join("a.log");
		let cwd_a = work_dir.path().to_path_buf();
		let ha = s.spawn(move || {
			let f = OpenOptions::new()
				.write(true)
				.create_new(true)
				.open(&log_a)
				.unwrap();
			let e = f.try_clone().unwrap();
			let out = r_a
				.run_command(
					"run",
					"sibling-heavy",
					&self_helper_cmd(),
					&cwd_a,
					&env_a,
					f,
					e,
					Duration::from_secs(30),
					true,
				)
				.unwrap();
			assert_eq!(out.status, 0);
			assert!(out.stopped.is_none());
			out.cpu_user_seconds
		});

		let r_b = Arc::clone(&runner);
		let mut env_b = env.clone();
		env_b.insert("RNX_0407_HELPER_MODE".into(), "sleep_only".into());
		let log_b = work_dir.path().join("b.log");
		let cwd_b = work_dir.path().to_path_buf();
		let hb = s.spawn(move || {
			let f = OpenOptions::new()
				.write(true)
				.create_new(true)
				.open(&log_b)
				.unwrap();
			let e = f.try_clone().unwrap();
			let out = r_b
				.run_command(
					"list",
					"sibling-sleeper",
					&self_helper_cmd(),
					&cwd_b,
					&env_b,
					f,
					e,
					Duration::from_secs(30),
					true,
				)
				.unwrap();
			assert_eq!(out.status, 0);
			assert!(out.stopped.is_none());
			out.cpu_user_seconds
		});

		let groups_c = work_dir.path().join("guard-c");
		fs::create_dir_all(&groups_c).unwrap();
		let mut env_c = env.clone();
		env_c.insert("RNX_0407_HELPER_MODE".into(), "burn_then_hang".into());
		env_c.insert(
			"RNX_0407_READY_FILE".into(),
			ready_file.to_string_lossy().into_owned(),
		);
		let env_vec: Vec<(OsString, OsString)> =
			env_c.iter().map(|(k, v)| (k.into(), v.into())).collect();
		let log_c = work_dir.path().join("c.log");
		let fc = OpenOptions::new()
			.write(true)
			.create_new(true)
			.open(&log_c)
			.unwrap();
		let ec = fc.try_clone().unwrap();
		let stop_c = guardian::StopSignal::new().unwrap();
		let guarded_c = guardian::spawn(
			&rnx_final_bin(),
			&groups_c,
			&self_helper_cmd(),
			work_dir.path(),
			&env_vec,
			fc,
			ec,
		)
		.unwrap();
		while !ready_file.is_file() {
			std::thread::sleep(Duration::from_millis(15));
		}
		std::thread::sleep(Duration::from_millis(40));
		stop_c.raise();
		let out_c = guarded_c
			.wait_until(Some(Duration::from_secs(30)), Some(&stop_c))
			.unwrap();
		assert!(
			out_c.stopped.is_some(),
			"sibling C must report stopped/drained"
		);
		c_cpu = out_c.cpu_user_seconds.unwrap_or(0.0);

		a_cpu = ha.join().unwrap();
		b_cpu = hb.join().unwrap();
	});

	assert!(
		a_cpu >= 0.40,
		"sibling A (self + child) user CPU too low: {a_cpu}"
	);
	assert!(
		b_cpu < 0.10,
		"overlapping sleeper sibling B absorbed sibling CPU: {b_cpu}"
	);
	assert!(
		c_cpu >= 0.30,
		"canceled & drained sibling C user CPU too low: {c_cpu}"
	);
}

#[test]
fn control_4_controller_schedule_records_nested_children_cpu_and_enforces_children_json() {
	let work_dir = SandboxDir::new("rnx-0407-c4-ctrl");
	let root = work_dir.path().join("repo");
	fs::create_dir_all(&root).unwrap();
	let root = root.canonicalize().unwrap();

	struct NestedHooks {
		write_children: bool,
	}

	impl Hooks for NestedHooks {
		fn head(&self, _: &Path) -> Option<String> {
			Some("c".into())
		}
		fn disk_check(&self, _: &Path, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn disk_free(&self, _: &Path) -> Result<u64> {
			Ok(common::AMPLE_DISK_BYTES)
		}
		fn select(
			&self,
			root: &Path,
			out: &Path,
			_: Option<&[String]>,
			scope: &str,
			_: &Environment,
		) -> Result<Value> {
			let mut sel = common::selection(
				scope,
				json!("c"),
				json!([[
					"rune-suite",
					[
						stage::PROGRAM,
						"stage",
						"suite",
						"--stage",
						"rune-suite",
						"--out",
						out.join("rune-suite")
					]
				]]),
			);
			sel["out"] = json!(out);
			sel["root"] = json!(root);
			Ok(sel)
		}
		fn check_selection(&self, _: &Value, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn finalize(
			&self,
			_: &Value,
			evidence: &Map<String, Value>,
			_: &Path,
			_: &Environment,
		) -> Result<Value> {
			Ok(common::finalization_of(evidence))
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
		fn stage(&self, call: &StageCall) -> Option<Result<Done>> {
			let write_children = self.write_children;
			Some((|| {
				let suite_dir = call.log.parent().unwrap().join("rune-suite");
				fs::create_dir_all(&suite_dir)?;
				let inner_groups = suite_dir.join("inner-groups");
				let children_path = suite_dir.join("CHILDREN.json");
				let outer_groups = suite_dir.join("outer-groups");
				fs::create_dir_all(&outer_groups)?;
				let mut env = call.environment.clone();
				env.insert("RNX_0407_HELPER_MODE".into(), "stage_with_children".into());
				env.insert(
					"RNX_0407_GUARDIAN_EXE".into(),
					rnx_final_bin().to_string_lossy().into_owned(),
				);
				env.insert(
					"RNX_0407_INNER_GROUPS".into(),
					inner_groups.to_string_lossy().into_owned(),
				);
				env.insert(
					"RNX_0407_CHILDREN_OUT".into(),
					children_path.to_string_lossy().into_owned(),
				);
				let env_vec: Vec<(OsString, OsString)> =
					env.iter().map(|(k, v)| (k.into(), v.into())).collect();
				let f = OpenOptions::new()
					.write(true)
					.create_new(true)
					.open(&call.log)?;
				let err = f.try_clone()?;
				let outer = guardian::spawn(
					&rnx_final_bin(),
					&outer_groups,
					&self_helper_cmd(),
					call.log.parent().unwrap(),
					&env_vec,
					f,
					err,
				)?
				.wait(Some(Duration::from_secs(30)))?;
				assert_eq!(outer.status, 0);
				if !write_children {
					let _ = fs::remove_file(&children_path);
				}
				let receipt_path = suite_dir.join("RESULT.json");
				atomic_json(&receipt_path, &json!({"status": "PASS"}))?;
				fs::create_dir(&call.directory)?;
				let mut row = common::stage_receipt(
					true,
					0,
					json!(["CARGO_BUILD_JOBS"]),
					json!({call.log.to_string_lossy(): "x"}),
				);
				row["context"]["kind"] = json!("producer");
				row["context"]["environment"] = child::environment(&call.environment)?;
				row["context"]["invocation"] = json!(invocation_id());
				row["producer"] = json!({
					"schema": 1,
					"context": invocation_id(),
					"invocation": invocation_id(),
					"source": "s",
					"status": "PASS",
					"receipt": receipt_path,
					"sha256": digest(&receipt_path)?
				});
				let result_path = call.directory.join("RESULT.json");
				atomic_json(&result_path, &row)?;
				Ok(Done {
					returncode: 0,
					validation: json!({"path": result_path, "sha256": digest(&result_path)?}),
					declared_output: None,
					cpu_user_seconds: outer.cpu_user_seconds,
					cpu_system_seconds: outer.cpu_system_seconds,
				})
			})())
		}
	}

	let out_ok = root.join("final-ok");
	let r_ok = controller::run(&Settings {
		root: root.clone(),
		out: out_ok.clone(),
		names: None,
		scope: "required".into(),
		fresh: false,
		environment: current_env(),
		guardian: rnx_final_bin(),
		started: Instant::now(),
		bootstrap: None,
		unit: None,
		hooks: Arc::new(NestedHooks {
			write_children: true,
		}),
		tokens: Some(2),
	})
	.unwrap();
	assert_eq!(r_ok["status"], "PASS", "{r_ok}");

	let sched: Schedule =
		serde_json::from_slice(&fs::read(out_ok.join("SCHEDULE.json")).unwrap()).unwrap();
	schedule::validate(&sched, &["rune-suite".into()]).unwrap();
	let stage_trace = &sched.stages[0];
	assert_eq!(stage_trace.children.len(), 2);
	let outer_u = stage_trace.cpu_user_seconds.expect("outer stage CPU");
	let nested_u: f64 = stage_trace
		.children
		.iter()
		.map(|c| c.cpu_user_seconds)
		.sum();
	assert!(nested_u >= 0.35, "nested child CPU sum too low: {nested_u}");
	assert!(
		outer_u >= nested_u * 0.85 && outer_u <= nested_u * 1.6 + 0.25,
		"outer stage CPU ({outer_u}s) must match nested children ({nested_u}s) once without double-counting"
	);

	let out_missing = root.join("final-missing-children");
	let r_missing = controller::run(&Settings {
		root: root.clone(),
		out: out_missing.clone(),
		names: None,
		scope: "required".into(),
		fresh: false,
		environment: current_env(),
		guardian: rnx_final_bin(),
		started: Instant::now(),
		bootstrap: None,
		unit: None,
		hooks: Arc::new(NestedHooks {
			write_children: false,
		}),
		tokens: Some(2),
	})
	.unwrap();
	assert_eq!(r_missing["status"], "FAIL", "{r_missing}");
	assert!(
		r_missing["error"]
			.as_str()
			.unwrap_or_default()
			.contains("CHILDREN.json"),
		"expected CHILDREN.json diagnostic, got: {r_missing}"
	);

	let git_ws = work_dir.path().join("git-ws");
	fs::create_dir_all(git_ws.join("src")).unwrap();
	let run_git = |args: &[&str]| {
		let out = Command::new("git")
			.current_dir(&git_ws)
			.args(args)
			.env("GIT_CONFIG_GLOBAL", "/dev/null")
			.env("GIT_AUTHOR_NAME", "test")
			.env("GIT_AUTHOR_EMAIL", "test@example.com")
			.env("GIT_COMMITTER_NAME", "test")
			.env("GIT_COMMITTER_EMAIL", "test@example.com")
			.output()
			.unwrap();
		assert!(out.status.success(), "{args:?}: {:?}", out.stderr);
	};
	run_git(&["init", "-q"]);
	let cancel_ready = work_dir.path().join("child-cancel-ready");
	fs::write(
		git_ws.join("Cargo.toml"),
		"[package]\nname = \"cancel_burn\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
	)
	.unwrap();
	fs::write(
		git_ws.join("src/main.rs"),
		concat!(
			"use std::{env, fs, time::{Duration, Instant}};\n",
			"fn main() {\n",
			"\tlet start = Instant::now();\n",
			"\tlet mut x: u64 = 1;\n",
			"\twhile start.elapsed() < Duration::from_millis(350) {\n",
			"\t\tfor _ in 0..50_000 { x = x.wrapping_mul(6364136223846793005).wrapping_add(1); }\n",
			"\t\tstd::hint::black_box(x);\n",
			"\t}\n",
			"\tfs::write(env::var(\"CANCEL_READY\").unwrap(), \"ready\").unwrap();\n",
			"\tstd::thread::sleep(Duration::from_secs(30));\n",
			"}\n",
		),
	)
	.unwrap();
	run_git(&["add", "."]);
	run_git(&["commit", "-q", "-m", "init"]);

	let cancel_target = work_dir.path().join("cancel-target");
	let pre = Command::new("cargo")
		.current_dir(&git_ws)
		.args([catalogue::cargo_arg(), "build", "--offline"])
		.env_clear()
		.envs(&current_env())
		.env("CARGO_TARGET_DIR", &cancel_target)
		.output()
		.unwrap();
	assert!(pre.status.success());

	let mut c_env = current_env();
	c_env.insert(
		"CARGO_TARGET_DIR".into(),
		cancel_target.to_string_lossy().into_owned(),
	);
	c_env.insert(
		"CANCEL_READY".into(),
		cancel_ready.to_string_lossy().into_owned(),
	);
	c_env.remove("RNX_FINAL_BUILD_ROUTES");
	let stopper = Arc::new(Stopper::default());
	let stopper_bg = Arc::clone(&stopper);
	let ready_bg = cancel_ready.clone();
	let killer = std::thread::spawn(move || {
		while !ready_bg.is_file() {
			std::thread::sleep(Duration::from_millis(15));
		}
		std::thread::sleep(Duration::from_millis(30));
		stopper_bg.stop();
	});

	let groups = work_dir.path().join("child-cancel-groups");
	fs::create_dir_all(&groups).unwrap();
	let done = child::run(child::Run {
		command: &[
			"cargo".into(),
			catalogue::cargo_arg().into(),
			"run".into(),
			"--offline".into(),
			"--quiet".into(),
		],
		cwd: &git_ws,
		root: &git_ws,
		env: &c_env,
		log: &work_dir.path().join("child-cancel.log"),
		timeout: Some(Duration::from_secs(30)),
		directory: &work_dir.path().join("child-cancel-dir"),
		groups: &groups,
		guardian: &rnx_final_bin(),
		after: None,
		stop: Some(&stopper),
	})
	.unwrap();
	killer.join().unwrap();
	assert_ne!(done.returncode, 0, "canceled child must exit nonzero");
	let canceled_cpu = done
		.cpu_user_seconds
		.expect("canceled child::run must still report cpu_user_seconds");
	assert!(
		canceled_cpu >= 0.15,
		"canceled child::run CPU too low: {canceled_cpu}"
	);
}

#[test]
fn control_4_schedule_backward_compat_validation_and_admission_invariance() {
	let legacy_0406 = json!({
		"schema": 1,
		"stages": [{
			"name": "rune-suite",
			"state": "passed",
			"ready": 1.0,
			"waits": [],
			"debug_lane_released": 5.0,
			"started": 1.5,
			"ended": 10.0
		}],
		"controller": []
	});
	let parsed: Schedule = serde_json::from_value(legacy_0406).unwrap();
	schedule::validate(&parsed, &["rune-suite".into()]).unwrap();
	assert_eq!(parsed.stages[0].cpu_user_seconds, None);
	assert!(parsed.stages[0].children.is_empty());

	let mut bad = parsed.clone();
	bad.stages[0].cpu_user_seconds = Some(-0.1);
	assert!(schedule::validate(&bad, &["rune-suite".into()]).is_err());

	let mut bad_child = parsed.clone();
	bad_child.stages[0].children.push(ChildTrace {
		kind: "bogus".into(),
		label: "x".into(),
		queued: None,
		acquired: None,
		started: 2.0,
		ended: 3.0,
		cpu_user_seconds: 0.1,
		cpu_system_seconds: 0.0,
	});
	assert!(schedule::validate(&bad_child, &["rune-suite".into()]).is_err());

	let mut good_queued = parsed.clone();
	good_queued.stages[0].children.push(ChildTrace {
		kind: "run".into(),
		label: "cmd-0".into(),
		queued: Some(4.0),
		acquired: Some(4.5),
		started: 5.0,
		ended: 6.0,
		cpu_user_seconds: 0.5,
		cpu_system_seconds: 0.1,
	});
	good_queued.pool = Some(PoolObservation {
		effective_width: 14,
		derived_width: 14,
		mem_available_bytes: 53 * 1024 * 1024 * 1024,
		cpu_affinity: (0..16).collect(),
		binding_limit: "memory.high".into(),
		memory_events_high_delta: Some(0),
	});
	schedule::validate(&good_queued, &["rune-suite".into()]).unwrap();

	let mut bad_queued = parsed.clone();
	bad_queued.stages[0].children.push(ChildTrace {
		kind: "run".into(),
		label: "cmd-0".into(),
		queued: Some(5.5),
		acquired: Some(5.0),
		started: 5.0,
		ended: 6.0,
		cpu_user_seconds: 0.5,
		cpu_system_seconds: 0.1,
	});
	assert!(schedule::validate(&bad_queued, &["rune-suite".into()]).is_err());

	let mut bad_js = parsed.clone();
	bad_js.jobserver.push(JobserverEvent {
		at: 10.0,
		event: "restored".into(),
		stage: Some("rune-suite".into()),
		capacity: 4,
		observed: Some(3),
		restored: 0,
		error: None,
	});
	assert!(schedule::validate(&bad_js, &["rune-suite".into()]).is_err());

	let mut bad_order = parsed;
	bad_order.stages[0].children = vec![
		ChildTrace {
			kind: "run".into(),
			label: "second".into(),
			queued: None,
			acquired: None,
			started: 5.0,
			ended: 6.0,
			cpu_user_seconds: 0.1,
			cpu_system_seconds: 0.0,
		},
		ChildTrace {
			kind: "run".into(),
			label: "first".into(),
			queued: None,
			acquired: None,
			started: 2.0,
			ended: 3.0,
			cpu_user_seconds: 0.1,
			cpu_system_seconds: 0.0,
		},
	];
	assert!(schedule::validate(&bad_order, &["rune-suite".into()]).is_err());

	let sample: Vec<String> = [
		"rune-suite",
		"polars-suite",
		"budget-controls",
		"final-controls",
		"lint-package-no-std",
		"fixed-route",
		"commit-discipline",
	]
	.into_iter()
	.map(String::from)
	.collect();
	let order_a = scheduler::admission_order(&sample);
	let order_b = scheduler::admission_order(&sample);
	assert_eq!(order_a, order_b);
	assert_eq!(
		order_a.iter().copied().collect::<BTreeSet<_>>(),
		(0..sample.len()).collect::<BTreeSet<_>>()
	);
}

// ============================================================================
// Compare Control: Single-read digest verification & required `discovered`
// on `rune-suite` ignored-test parity, refusing tampered `0-test.log`.
// ============================================================================

#[test]
fn control_5_compare_verifies_rune_suite_log_digest_and_required_discovery() {
	let work_dir = SandboxDir::new("rnx-0407-c5-compare");
	let root = work_dir.path().join("checkout");
	fs::create_dir_all(&root).unwrap();
	let root = root.canonicalize().unwrap();

	struct CompareHooks;

	impl Hooks for CompareHooks {
		fn head(&self, _: &Path) -> Option<String> {
			Some("c".into())
		}
		fn disk_check(&self, _: &Path, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn disk_free(&self, _: &Path) -> Result<u64> {
			Ok(common::AMPLE_DISK_BYTES)
		}
		fn select(
			&self,
			root: &Path,
			out: &Path,
			_: Option<&[String]>,
			scope: &str,
			_: &Environment,
		) -> Result<Value> {
			let mut sel = common::selection(
				scope,
				json!("c"),
				json!([["rune-suite", ["python3", "suite"]]]),
			);
			sel["out"] = json!(out);
			sel["root"] = json!(root);
			Ok(sel)
		}
		fn check_selection(&self, _: &Value, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn finalize(
			&self,
			_: &Value,
			evidence: &Map<String, Value>,
			_: &Path,
			_: &Environment,
		) -> Result<Value> {
			Ok(common::finalization_of(evidence))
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
		fn stage(&self, call: &StageCall) -> Option<Result<Done>> {
			Some((|| {
				let place = call.log.parent().unwrap().join("rune-suite");
				fs::create_dir_all(&place)?;
				let test_log = place.join("0-test.log");
				fs::write(
					&test_log,
					"test alpha ... ok\ntest beta ... ignored, intentional\ntest result: ok. 1 passed; 0 failed; 1 ignored;\n",
				)?;
				let semantic = json!({
					"status": "PASS",
					"seconds": 1.0,
					"validation_context": invocation_id(),
					"checks": [{
						"command": ["cargo", "test"],
						"discovered": ["alpha", "beta"],
						"passed": 1
					}],
					"artifacts": {
						test_log.to_string_lossy().into_owned(): digest(&test_log)?
					}
				});
				let receipt = place.join("RESULT.json");
				atomic_json(&receipt, &semantic)?;
				fs::create_dir(&call.directory)?;
				let mut row = common::stage_receipt(
					true,
					0,
					json!(["CARGO_BUILD_JOBS"]),
					json!({call.log.to_string_lossy(): "x"}),
				);
				row["context"]["kind"] = json!("producer");
				row["context"]["environment"] = child::environment(&call.environment)?;
				row["context"]["invocation"] = json!(invocation_id());
				row["producer"] = json!({
					"schema": 1,
					"context": invocation_id(),
					"invocation": invocation_id(),
					"source": "s",
					"status": "PASS",
					"receipt": receipt,
					"sha256": digest(&receipt)?
				});
				let result = call.directory.join("RESULT.json");
				atomic_json(&result, &row)?;
				Ok(Done {
					returncode: 0,
					validation: json!({"path": result, "sha256": digest(&result)?}),
					declared_output: None,
					cpu_user_seconds: None,
					cpu_system_seconds: None,
				})
			})())
		}
	}

	let run_one = |name: &str| -> PathBuf {
		let out = root.join(name);
		let mut env = current_env();
		env.remove("RUSTFLAGS");
		let r = controller::run(&Settings {
			root: root.clone(),
			out: out.clone(),
			names: None,
			scope: "required".into(),
			fresh: false,
			environment: env,
			guardian: rnx_final_bin(),
			started: Instant::now(),
			bootstrap: None,
			unit: None,
			hooks: Arc::new(CompareHooks),
			tokens: Some(2),
		})
		.unwrap();
		assert_eq!(r["status"], "PASS", "{r}");
		out
	};

	let a = run_one("final-a");
	let b = run_one("final-b");
	let ok = compare(&a, &b, None).unwrap();
	assert_eq!(ok["status"], "PASS", "{ok}");

	fs::write(
		b.join("rune-suite/0-test.log"),
		"test alpha ... ok\ntest beta ... ok\ntest result: ok. 2 passed; 0 failed; 0 ignored;\n",
	)
	.unwrap();
	let tampered = compare(&a, &b, None).unwrap();
	assert_eq!(tampered["status"], "FAIL", "{tampered}");
	let diffs = tampered["differences"].to_string();
	assert!(
		diffs.contains("differs from its bound artifact digest"),
		"expected digest mismatch diagnostic, got: {diffs}"
	);

	let suite_dir = a.join("rune-suite");
	let log_path = suite_dir.join("0-test.log");
	let good_sha = digest(&log_path).unwrap();
	let missing_disc = json!({
		"checks": [{"command": ["cargo", "test"], "passed": 1}],
		"artifacts": {log_path.to_string_lossy().into_owned(): good_sha}
	});
	assert!(
		verified_rune_suite_ignored(&suite_dir, &missing_disc)
			.unwrap_err()
			.to_string()
			.contains("missing discovered array")
	);
	let missing_art = json!({
		"checks": [{"command": ["cargo", "test"], "discovered": ["alpha", "beta"], "passed": 1}],
		"artifacts": {}
	});
	assert!(
		verified_rune_suite_ignored(&suite_dir, &missing_art)
			.unwrap_err()
			.to_string()
			.contains("expected one bound artifact")
	);
}

#[test]
fn control_5_compare_routes_split_and_single_native_contracts_and_keeps_same_layout_strict() {
	let repo = repo_root();
	let manifest: Value = serde_json::from_slice(
		&fs::read(repo.join(rnx_final::selection::NATIVE_MANIFEST)).unwrap(),
	)
	.unwrap();
	let manifest_sha = digest(&repo.join(rnx_final::selection::NATIVE_MANIFEST)).unwrap();
	let manifest_cases = manifest["cases"].as_array().unwrap();
	assert_eq!(manifest_cases.len(), 57);
	assert_eq!(
		manifest_cases
			.iter()
			.filter(|case| case["name"].as_str().unwrap().starts_with("shadow-"))
			.count(),
		8
	);

	let all_rows: Vec<Value> = manifest_cases
		.iter()
		.map(|c| {
			json!({
				"name": c["name"],
				"selector": c["selector"],
				"specification": rnx_final::pyjson::identity(c).unwrap(),
				"status": "PASS",
				"exit": 0,
				"selected": [c["selector"]],
				"passed": 1,
				"contract_rows": c.get("rows"),
				"seconds": 0.25,
				"artifacts": {"stdout.log": invocation_id()},
			})
		})
		.collect();
	let shared_rows: Vec<Value> = manifest_cases
		.iter()
		.zip(&all_rows)
		.filter(|(spec, _)| spec.get("exclusive") != Some(&json!(true)))
		.map(|(_, row)| row.clone())
		.collect();
	assert_eq!(shared_rows.len(), 56);

	#[derive(Clone, Copy)]
	enum Layout {
		Single0406,
		Split0407,
		Split0407ChangedExclusive,
		Split0407MissingCase,
		Split0407ExtraField,
	}

	struct SplitCompareHooks {
		layout: Layout,
		manifest_sha: String,
		all_rows: Vec<Value>,
		shared_rows: Vec<Value>,
	}

	impl Hooks for SplitCompareHooks {
		fn head(&self, _: &Path) -> Option<String> {
			Some("c".into())
		}
		fn disk_check(&self, _: &Path, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn disk_free(&self, _: &Path) -> Result<u64> {
			Ok(common::AMPLE_DISK_BYTES)
		}
		fn select(
			&self,
			root: &Path,
			out: &Path,
			_: Option<&[String]>,
			scope: &str,
			_: &Environment,
		) -> Result<Value> {
			let stages = match self.layout {
				Layout::Single0406 => json!([[
					"rune-suite",
					[
						"rnx-final",
						"stage",
						"suite",
						"--stage",
						"rune-suite",
						"--out",
						out.join("rune-suite")
					]
				]]),
				_ => json!([
					[
						"rune-suite",
						[
							"rnx-final",
							"stage",
							"suite",
							"--stage",
							"rune-suite",
							"--out",
							out.join("rune-suite")
						]
					],
					[
						"rune-contracts-exclusive",
						[
							"rnx-final",
							"stage",
							"contracts-exclusive",
							"--out",
							out.join("rune-contracts-exclusive"),
							"--handoff",
							out.join("rune-suite")
						]
					]
				]),
			};
			let mut sel = common::selection(scope, json!("c"), stages);
			sel["out"] = json!(out);
			sel["root"] = json!(root);
			Ok(sel)
		}
		fn check_selection(&self, _: &Value, _: &Path, _: &Environment) -> Result<()> {
			Ok(())
		}
		fn finalize(
			&self,
			_: &Value,
			evidence: &Map<String, Value>,
			_: &Path,
			_: &Environment,
		) -> Result<Value> {
			Ok(common::finalization_of(evidence))
		}
		fn resources(&self, name: &str, _: &[String], _: &Path, _: &Targets) -> Result<Resources> {
			if name == "rune-contracts-exclusive" {
				Ok([scheduler::ALONE.to_string()].into())
			} else {
				Ok([name.to_string()].into())
			}
		}
		fn weight(&self, _: &str, _: &[String], _: &Path) -> Result<usize> {
			Ok(1)
		}
		fn tools_identity(&self, _: &Settings) -> Result<Value> {
			Ok(json!({}))
		}
		fn stage(&self, call: &StageCall) -> Option<Result<Done>> {
			Some((|| {
				let out = call.log.parent().unwrap();
				if call.name == "rune-suite" {
					let suite_dir = out.join("rune-suite");
					fs::create_dir_all(&suite_dir)?;
					let log_path = suite_dir.join("0-test.log");
					fs::write(
						&log_path,
						"test alpha ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored;\n",
					)?;
					let log_sha = digest(&log_path)?;
					let contracts = match self.layout {
						Layout::Single0406 => json!({
							"status": "PASS",
							"manifest_sha256": self.manifest_sha,
							"source": "s",
							"binary_sha256": "b".repeat(64),
							"cases": self.all_rows,
							"seconds": 1.0,
						}),
						_ => json!({
							"status": "PASS",
							"mode": "shared-handoff",
							"manifest_sha256": self.manifest_sha,
							"source": "s",
							"binary": suite_dir.join("rune-tests"),
							"binary_sha256": "b".repeat(64),
							"binary_receipt": suite_dir.join("BINARY.json"),
							"binary_receipt_sha256": invocation_id(),
							"cases": self.shared_rows,
							"seconds": 0.9,
						}),
					};
					let mut semantic = json!({
						"status": "PASS",
						"stage": "rune-suite",
						"validation_context": invocation_id(),
						"checks": [{"command": ["cargo", "test"], "discovered": ["alpha"], "passed": 1}],
						"artifacts": {log_path.to_string_lossy(): log_sha},
						"contracts": contracts,
					});
					if matches!(self.layout, Layout::Split0407ExtraField) {
						semantic["unexpected_extra_field"] = json!(true);
					}
					let receipt = suite_dir.join("RESULT.json");
					atomic_json(&receipt, &semantic)?;
					atomic_json(
						&suite_dir.join("CHILDREN.json"),
						&json!([{
							"kind": "run",
							"label": "cmd-0-rune",
							"queued": 0.0,
							"acquired": 0.0,
							"started": 0.0,
							"ended": 0.01,
							"cpu_user_seconds": 0.0,
							"cpu_system_seconds": 0.0
						}]),
					)?;
					fs::create_dir_all(&call.directory)?;
					let mut row = common::stage_receipt(true, 0, json!([]), json!({}));
					row["context"]["kind"] = json!("producer");
					row["context"]["environment"] = child::environment(&call.environment)?;
					row["context"]["invocation"] = json!(invocation_id());
					row["producer"] = json!({
						"schema": 1,
						"context": invocation_id(),
						"invocation": invocation_id(),
						"source": "s",
						"status": "PASS",
						"receipt": receipt,
						"sha256": digest(&receipt)?,
					});
					let result = call.directory.join("RESULT.json");
					atomic_json(&result, &row)?;
					return Ok(Done {
						returncode: 0,
						validation: json!({"path": result, "sha256": digest(&result)?}),
						declared_output: None,
						cpu_user_seconds: None,
						cpu_system_seconds: None,
					});
				}
				if call.name == "rune-contracts-exclusive" {
					let ex_dir = out.join("rune-contracts-exclusive");
					fs::create_dir_all(&ex_dir)?;
					let mut cases = self.all_rows.clone();
					if matches!(self.layout, Layout::Split0407ChangedExclusive) {
						let ex_row = cases
							.iter_mut()
							.find(|c| c["name"] == "wrong_arity-fresh")
							.unwrap();
						ex_row["passed"] = json!(0);
						ex_row["status"] = json!("FAIL");
					} else if matches!(self.layout, Layout::Split0407MissingCase) {
						cases.retain(|c| c["name"] != "wrong_arity-fresh");
					}
					let semantic = json!({
						"status": "PASS",
						"stage": "rune-contracts-exclusive",
						"validation_context": invocation_id(),
						"artifacts": {},
						"contracts": {
							"schema": 1,
							"status": "PASS",
							"manifest_sha256": self.manifest_sha,
							"source": "s",
							"binary": out.join("rune-suite/rune-tests"),
							"binary_sha256": "b".repeat(64),
							"binary_receipt": out.join("rune-suite/BINARY.json"),
							"binary_receipt_sha256": invocation_id(),
							"handoff_receipt": out.join("rune-suite/CONTRACTS.json"),
							"handoff_sha256": invocation_id(),
							"handoff_result_sha256": invocation_id(),
							"cases": cases,
							"seconds": 0.5,
						}
					});
					let receipt = ex_dir.join("RESULT.json");
					atomic_json(&receipt, &semantic)?;
					fs::create_dir_all(&call.directory)?;
					let mut row = common::stage_receipt(true, 0, json!([]), json!({}));
					row["context"]["kind"] = json!("producer");
					row["context"]["environment"] = child::environment(&call.environment)?;
					row["context"]["invocation"] = json!(invocation_id());
					row["producer"] = json!({
						"schema": 1,
						"context": invocation_id(),
						"invocation": invocation_id(),
						"source": "s",
						"status": "PASS",
						"receipt": receipt,
						"sha256": digest(&receipt)?,
					});
					let result = call.directory.join("RESULT.json");
					atomic_json(&result, &row)?;
					return Ok(Done {
						returncode: 0,
						validation: json!({"path": result, "sha256": digest(&result)?}),
						declared_output: None,
						cpu_user_seconds: None,
						cpu_system_seconds: None,
					});
				}
				unreachable!("unexpected stage {}", call.name)
			})())
		}
	}

	let work_dir = SandboxDir::new("rnx-0407-c5-split-compare");
	let root = work_dir.path().join("checkout");
	fs::create_dir_all(&root).unwrap();
	let run_layout = |label: &str, layout: Layout| -> PathBuf {
		let out = work_dir.path().join(label);
		let r = controller::run(&Settings {
			root: root.clone(),
			out: out.clone(),
			names: None,
			scope: "required".into(),
			fresh: false,
			environment: current_env(),
			guardian: rnx_final_bin(),
			started: Instant::now(),
			bootstrap: None,
			unit: None,
			hooks: Arc::new(SplitCompareHooks {
				layout,
				manifest_sha: manifest_sha.clone(),
				all_rows: all_rows.clone(),
				shared_rows: shared_rows.clone(),
			}),
			tokens: Some(4),
		})
		.unwrap();
		assert_eq!(r["status"], "PASS", "{label}: {r}");
		out
	};

	let single = run_layout("final-0406", Layout::Single0406);
	let split_a = run_layout("final-0407-a", Layout::Split0407);
	let split_b = run_layout("final-0407-b", Layout::Split0407);
	let split_changed = run_layout("final-0407-changed", Layout::Split0407ChangedExclusive);
	let split_missing = run_layout("final-0407-missing", Layout::Split0407MissingCase);
	let split_extra = run_layout("final-0407-extra", Layout::Split0407ExtraField);

	// 1. Committed `compare::compare` passes for 0406 single vs 0407 split on all 57 ordered cases.
	let ok_cross = compare(&single, &split_a, None).unwrap();
	assert_eq!(ok_cross["status"], "PASS", "{ok_cross}");
	assert_eq!(ok_cross["native_contracts"]["status"], "PASS");
	assert_eq!(ok_cross["native_contracts"]["first_layout"], "single");
	assert_eq!(ok_cross["native_contracts"]["second_layout"], "split");
	assert_eq!(ok_cross["native_contracts"]["first_cases"], 57);
	assert_eq!(ok_cross["native_contracts"]["second_cases"], 57);
	// Symmetric order (split vs single) also passes.
	let ok_cross_rev = compare(&split_a, &single, None).unwrap();
	assert_eq!(ok_cross_rev["status"], "PASS", "{ok_cross_rev}");

	// 2. Changed exclusive case fails committed `compare::compare`.
	let fail_changed = compare(&single, &split_changed, None).unwrap();
	assert_eq!(fail_changed["status"], "FAIL", "{fail_changed}");
	assert!(
		fail_changed["differences"]
			.to_string()
			.contains("native contracts: contracts.cases"),
		"{fail_changed}"
	);

	// 3. Missing exclusive case fails committed `compare::compare`.
	let fail_missing = compare(&single, &split_missing, None).unwrap();
	assert_eq!(fail_missing["status"], "FAIL", "{fail_missing}");
	assert!(
		fail_missing["differences"]
			.to_string()
			.contains("native contracts: contracts.cases"),
		"{fail_missing}"
	);

	// 4. Same-layout (split vs split) passes when identical and stays strict on any extra field!
	let ok_same = compare(&split_a, &split_b, None).unwrap();
	assert_eq!(ok_same["status"], "PASS", "{ok_same}");
	let fail_strict = compare(&split_a, &split_extra, None).unwrap();
	assert_eq!(fail_strict["status"], "FAIL", "{fail_strict}");
	assert!(
		fail_strict["differences"]
			.to_string()
			.contains("rune-suite receipt.unexpected_extra_field"),
		"{fail_strict}"
	);

	// 5. When an existing single-stage ADR 0406 final receipt directory is
	//    supplied via `RNX_0406_FINAL_DIR`, read it directly, construct a
	//    split 49+1 twin from its exact 50 ordered cases, and verify pass on
	//    identity plus fail on a changed or missing case.
	if let Some(real_dir) = std::env::var_os("RNX_0406_FINAL_DIR") {
		let real_0406 = PathBuf::from(real_dir);
		assert!(
			real_0406.join("rune-suite/RESULT.json").is_file(),
			"RNX_0406_FINAL_DIR missing rune-suite/RESULT.json: {}",
			real_0406.display()
		);
		let real_contracts = rnx_final::compare::verified_native_contracts(&real_0406).unwrap();
		assert_eq!(real_contracts["layout"], "single");
		assert_eq!(real_contracts["status"], "PASS");
		let real_cases = real_contracts["cases"].as_array().unwrap();
		assert_eq!(real_cases.len(), 50);
		let real_suite_doc: Value =
			serde_json::from_slice(&fs::read(real_0406.join("rune-suite/RESULT.json")).unwrap())
				.unwrap();
		let real_c = &real_suite_doc["contracts"];
		let real_raw_cases = real_c["cases"].as_array().unwrap();
		assert_eq!(real_raw_cases.len(), 50);
		let split_real = work_dir.path().join("split-from-real-0406");
		fs::create_dir_all(split_real.join("rune-suite")).unwrap();
		fs::create_dir_all(split_real.join("rune-contracts-exclusive")).unwrap();
		let shared_real: Vec<Value> = real_raw_cases
			.iter()
			.filter(|c| c["name"] != "wrong_arity-fresh")
			.cloned()
			.collect();
		assert_eq!(shared_real.len(), 49);
		atomic_json(
			&split_real.join("rune-suite/RESULT.json"),
			&json!({
				"status": "PASS",
				"stage": "rune-suite",
				"contracts": {
					"status": "PASS",
					"mode": "shared-handoff",
					"manifest_sha256": real_c["manifest_sha256"],
					"source": real_c["source"],
					"binary_sha256": real_c["binary_sha256"],
					"cases": shared_real,
				}
			}),
		)
		.unwrap();
		atomic_json(
			&split_real.join("rune-contracts-exclusive/RESULT.json"),
			&json!({
				"status": "PASS",
				"stage": "rune-contracts-exclusive",
				"contracts": {
					"status": "PASS",
					"manifest_sha256": real_c["manifest_sha256"],
					"source": real_c["source"],
					"binary_sha256": real_c["binary_sha256"],
					"cases": real_raw_cases,
				}
			}),
		)
		.unwrap();
		let cmp_real = compare_native_contracts(&real_0406, &split_real).unwrap();
		assert_eq!(cmp_real["status"], "PASS", "{cmp_real}");
		assert_eq!(cmp_real["first_cases"], 50);
		assert_eq!(cmp_real["second_cases"], 50);

		// Alter the exclusive case in the split twin and verify failure against real 0406.
		let mut altered_cases = real_raw_cases.clone();
		let ex_entry = altered_cases
			.iter_mut()
			.find(|c| c["name"] == "wrong_arity-fresh")
			.unwrap();
		ex_entry["passed"] = json!(0);
		atomic_json(
			&split_real.join("rune-contracts-exclusive/RESULT.json"),
			&json!({
				"status": "PASS",
				"stage": "rune-contracts-exclusive",
				"contracts": {
					"status": "PASS",
					"manifest_sha256": real_c["manifest_sha256"],
					"source": real_c["source"],
					"binary_sha256": real_c["binary_sha256"],
					"cases": altered_cases,
				}
			}),
		)
		.unwrap();
		let cmp_real_changed = compare_native_contracts(&real_0406, &split_real).unwrap();
		assert_eq!(cmp_real_changed["status"], "FAIL", "{cmp_real_changed}");

		// Drop the exclusive case and verify failure against real 0406.
		atomic_json(
			&split_real.join("rune-contracts-exclusive/RESULT.json"),
			&json!({
				"status": "PASS",
				"stage": "rune-contracts-exclusive",
				"contracts": {
					"status": "PASS",
					"manifest_sha256": real_c["manifest_sha256"],
					"source": real_c["source"],
					"binary_sha256": real_c["binary_sha256"],
					"cases": shared_real,
				}
			}),
		)
		.unwrap();
		let cmp_real_missing = compare_native_contracts(&real_0406, &split_real).unwrap();
		assert_eq!(cmp_real_missing["status"], "FAIL", "{cmp_real_missing}");
	}
}
