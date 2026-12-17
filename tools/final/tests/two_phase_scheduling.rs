//! ADR 0409 Controls 1-5:
//! - Control 1: two-phase build@1 / bind / queued@0 / run@4 lifecycle, empty
//!   and nonempty doc-test fixtures (verifying pre-run doc check executes once),
//!   named fallbacks, test-name/ignored/count parity, failing build, failing
//!   test, and cancellation with pool reconciliation.
//! - Control 2: queued run priority over newer weight-1 admissions under an
//!   outside nested FIFO borrower without starvation or circular wait, and alone
//!   boundary respect.
//! - Control 3: D4 `target/examples-benches-debug` sibling lane for the exact
//!   4 candidate routes, published-baseline separation, unchanged remaining
//!   mappings, and D3 early-release vs keep-lane & doc-phase lane exclusion.
//! - Control 4: frozen Decision 5 admission order (`Order C`) pinned digest,
//!   bijection, FIRST/ALONE bounds, prerequisites, and zero within-lane flips
//!   for complete and scoped selections.
//! - Control 5: D6 schedule metrics (including 0408 FINAL-v1 baseline excess
//!   reservation) and D7 ignored-test parity with bound digest verification.

mod common;

use anyhow::Result;
use job_budget::fifo::Client;
use rnx_final::build_targets;
use rnx_final::catalogue;
use rnx_final::child;
use rnx_final::compare;
use rnx_final::controller::{self, Hooks, Settings, StageCall};
use rnx_final::failure::Environment;
use rnx_final::receipt::{atomic_json, digest, invocation_id};
use rnx_final::schedule::{self, Schedule};
use rnx_final::scheduler::{self, ALONE, Resources, Targets};
use rnx_final::two_phase::{self, StageFlavor, TwoPhaseSpec};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn rnx_final_bin() -> PathBuf {
	PathBuf::from(env!("CARGO_BIN_EXE_rnx-final"))
}

fn repo_root() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("../..")
		.canonicalize()
		.unwrap()
}

struct SandboxDir(PathBuf);

impl SandboxDir {
	fn new(prefix: &str) -> Self {
		let dir = std::env::temp_dir().join(format!("{prefix}-{}", invocation_id()));
		fs::create_dir_all(&dir).unwrap();
		Self(dir)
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

fn git_init_and_commit(root: &Path) {
	let run_git = |args: &[&str]| {
		let out = Command::new("git")
			.arg("-C")
			.arg(root)
			.args(args)
			.env("GIT_CONFIG_GLOBAL", "/dev/null")
			.env("GIT_CONFIG_NOSYSTEM", "1")
			.output()
			.unwrap();
		assert!(
			out.status.success(),
			"git {args:?} failed: {}",
			String::from_utf8_lossy(&out.stderr)
		);
	};
	run_git(&["init", "-q"]);
	run_git(&["config", "user.email", "controls@example.invalid"]);
	run_git(&["config", "user.name", "Controls"]);
	run_git(&["config", "commit.gpgsign", "false"]);
	run_git(&["add", "-A"]);
	run_git(&["commit", "-q", "-m", "fixture"]);
}

fn write_cargo_fixture(root: &Path, lib_rs: &str, build_rs: Option<&str>) {
	fs::create_dir_all(root.join("src")).unwrap();
	fs::write(
		root.join("Cargo.toml"),
		"[package]\nname = \"tp_fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
	)
	.unwrap();
	fs::write(root.join("src/lib.rs"), lib_rs).unwrap();
	if let Some(code) = build_rs {
		fs::write(root.join("build.rs"), code).unwrap();
	}
	fs::write(root.join(".gitignore"), "/target\n/Cargo.lock\n").unwrap();
	git_init_and_commit(root);
}

fn fake_done(call: &StageCall, exit: i32, sleep: Duration) -> Result<child::Done> {
	if !sleep.is_zero() {
		std::thread::sleep(sleep);
	}
	fs::create_dir_all(&call.directory)?;
	fs::write(&call.log, format!("fake {} exit={exit}\n", call.name))?;
	let receipt_path = call.directory.join("RESULT.json");
	let receipt = common::stage_receipt(
		exit == 0,
		exit,
		json!([]),
		json!({
			call.log.to_string_lossy().to_string(): digest(&call.log)?
		}),
	);
	atomic_json(&receipt_path, &receipt)?;
	Ok(child::Done {
		returncode: exit,
		validation: json!({
			"path": receipt_path.to_string_lossy(),
			"sha256": digest(&receipt_path)?,
		}),
		declared_output: None,
		cpu_user_seconds: Some(0.0),
		cpu_system_seconds: Some(0.0),
	})
}

fn base_env() -> Environment {
	let mut env: Environment = std::env::vars()
		.filter(|(k, _)| {
			!matches!(
				k.as_str(),
				"CARGO_TARGET_DIR"
					| "MAKEFLAGS"
					| "CARGO_MAKEFLAGS"
					| "RNX_FINAL_STAGE_TOKENS"
					| "RNX_VALIDATION_CONTEXT"
			)
		})
		.collect();
	env.insert("GIT_CONFIG_GLOBAL".into(), "/dev/null".into());
	env.insert("GIT_CONFIG_NOSYSTEM".into(), "1".into());
	env
}

type FakeStageFn = Arc<dyn Fn(&StageCall) -> Result<child::Done> + Send + Sync>;

struct FixtureHooks {
	stages: Vec<(String, Vec<String>)>,
	lanes: BTreeMap<String, Resources>,
	weights: BTreeMap<String, usize>,
	specs: BTreeMap<String, Option<TwoPhaseSpec>>,
	fake_stage: Option<FakeStageFn>,
	on_token_refusal: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl FixtureHooks {
	fn new(stages: Vec<(String, Vec<String>)>) -> Self {
		Self {
			stages,
			lanes: BTreeMap::new(),
			weights: BTreeMap::new(),
			specs: BTreeMap::new(),
			fake_stage: None,
			on_token_refusal: None,
		}
	}
}

impl Hooks for FixtureHooks {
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
		let mut sel = common::selection(scope, json!("fixture"), json!(self.stages));
		sel["out"] = json!(out);
		sel["root"] = json!(root);
		sel["source"] = json!(child::source(root)?);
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

	fn resources(
		&self,
		name: &str,
		command: &[String],
		root: &Path,
		targets: &Targets,
	) -> Result<Resources> {
		if let Some(r) = self.lanes.get(name) {
			return Ok(r.clone());
		}
		scheduler::resources(name, command, root, targets)
	}

	fn weight(&self, name: &str, command: &[String], root: &Path) -> Result<usize> {
		if let Some(&w) = self.weights.get(name) {
			return Ok(w);
		}
		scheduler::weight(name, command, root)
	}

	fn two_phase_spec(&self, name: &str, command: &[String]) -> Option<TwoPhaseSpec> {
		if let Some(over) = self.specs.get(name) {
			return *over;
		}
		two_phase::spec_for_command(name, command)
	}

	fn stage(&self, call: &StageCall) -> Option<Result<child::Done>> {
		self.fake_stage.as_ref().map(|f| f(call))
	}

	fn after_token_refusal(&self) {
		if let Some(ref f) = self.on_token_refusal {
			f();
		}
	}
}

fn run_fixture_controller(
	root: &Path,
	out: &Path,
	hooks: Arc<FixtureHooks>,
	tokens: usize,
) -> (Value, Schedule) {
	let settings = Settings {
		root: root.to_path_buf(),
		out: out.to_path_buf(),
		names: None,
		scope: "explicit".into(),
		fresh: false,
		environment: base_env(),
		guardian: rnx_final_bin(),
		started: Instant::now(),
		bootstrap: None,
		unit: None,
		hooks,
		tokens: Some(tokens),
	};
	let res = controller::run(&settings).unwrap();
	let sched: Schedule =
		serde_json::from_slice(&fs::read(out.join("SCHEDULE.json")).unwrap()).unwrap();
	let selected: Vec<String> = serde_json::from_slice::<Value>(
		&fs::read(out.join("SELECTION.json")).unwrap(),
	)
	.unwrap()["stages"]
		.as_array()
		.unwrap()
		.iter()
		.map(|s| s[0].as_str().unwrap().to_owned())
		.collect();
	schedule::validate(&sched, &selected).unwrap();
	(res, sched)
}

fn cargo_test_cmd(extra: &[&str]) -> Vec<String> {
	let mut cmd = vec![
		"cargo".to_owned(),
		catalogue::cargo_arg().to_owned(),
		"test".to_owned(),
		"--offline".to_owned(),
	];
	cmd.extend(extra.iter().map(|s| (*s).to_owned()));
	cmd
}

// ============================================================================
// Control 1A: Direct two-phase build@1 -> bind -> queued@0 -> run@4 lifecycle,
// parity with single-phase Cargo (test names, ignored tests, counts), and D6
// schedule metrics including 0408 FINAL-v1 baseline excess reservation.
// ============================================================================

#[test]
fn control_1_direct_two_phase_lifecycle_tokens_test_parity_and_schedule_metrics() {
	let work_dir = SandboxDir::new("rnx-0409-c1-parity");
	let root = work_dir.path().join("repo");
	write_cargo_fixture(
		&root,
		r#"
pub fn add(a: i32, b: i32) -> i32 { a + b }

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn alpha_ok() { assert_eq!(add(2, 3), 5); }
	#[test]
	fn beta_ok() { assert_eq!(add(10, 20), 30); }
	#[test]
	#[ignore = "intentional ignored test"]
	fn gamma_ignored() { panic!("should stay ignored"); }
}
"#,
		None,
	);
	let cmd = cargo_test_cmd(&["--lib", "--", "--test-threads=4"]);

	// 1. Single-phase reference run.
	let out_single = work_dir.path().join("out-single");
	let mut hooks_single = FixtureHooks::new(vec![("inventory".into(), cmd.clone())]);
	hooks_single.specs.insert("inventory".into(), None);
	let (res_single, _) = run_fixture_controller(&root, &out_single, Arc::new(hooks_single), 6);
	assert_eq!(res_single["status"], "PASS", "{res_single}");

	// 2. Two-phase run (`inventory`: Direct, early-release).
	let out_tp = work_dir.path().join("out-two-phase");
	let hooks_tp = FixtureHooks::new(vec![("inventory".into(), cmd)]);
	let (res_tp, sched_tp) = run_fixture_controller(&root, &out_tp, Arc::new(hooks_tp), 6);
	assert_eq!(res_tp["status"], "PASS", "{res_tp}");

	// Verify two-phase intervals & held weights in SCHEDULE.json.
	let tr = &sched_tp.stages[0];
	let tp = tr.two_phase.as_ref().expect("two_phase trace recorded");
	assert_eq!(tp.declared_weight, 4);
	assert!(tp.early_lane_release);
	assert!(tp.lane_released.is_some());
	let build = tp.build.as_ref().expect("build interval");
	let bind = tp.bind.as_ref().expect("bind interval");
	let run = tp.run.as_ref().expect("run interval");
	assert_eq!(build.weight, 1);
	assert_eq!(bind.weight, 1);
	assert_eq!(run.queued_weight, 0);
	assert_eq!(run.weight, 4);
	assert!(tp.doc_test.is_none());
	assert!(tp.fallback.is_none());
	assert!(build.ended <= bind.started && bind.ended <= run.queued);
	assert!(run.queued <= run.acquired && run.acquired <= run.started && run.started <= run.ended);
	assert!(sched_tp.jobserver.is_empty(), "pool reconciled cleanly");

	// Verify D6 schedule metrics include exact Step 1 baseline reference.
	let metrics = sched_tp.metrics.as_ref().expect("D6 metrics present");
	assert_eq!(
		metrics
			.excess_reservation
			.two_phase_compile_excess_token_seconds,
		0.0
	);
	assert_eq!(
		metrics
			.excess_reservation
			.two_phase_fallback_whole_stage_bound_token_seconds,
		0.0
	);
	assert_eq!(metrics.excess_reservation.fallback_count, 0);
	assert_eq!(
		metrics
			.excess_reservation
			.baseline_0408_two_phase_compile_excess_token_seconds,
		two_phase::BASELINE_0408_TWO_PHASE_EXCESS_TOKEN_SECONDS
	);
	assert_eq!(
		metrics
			.excess_reservation
			.baseline_0408_single_phase_whole_stage_bound_token_seconds,
		two_phase::BASELINE_0408_SINGLE_PHASE_WHOLE_STAGE_BOUND_TOKEN_SECONDS
	);
	assert_eq!(
		metrics
			.excess_reservation
			.baseline_0408_all_non_rune_suite_compile_excess_token_seconds,
		two_phase::BASELINE_0408_ALL_NON_RUNE_SUITE_EXCESS_TOKEN_SECONDS
	);
	assert_eq!(metrics.last_required_stage.as_deref(), Some("inventory"));

	// Verify exact parity of test names, ignored tests, and counts vs single-phase.
	let cr_single: rnx_final::types::ChildResult =
		rnx_final::types::read(&out_single.join("inventory-child/RESULT.json")).unwrap();
	let cr_tp: rnx_final::types::ChildResult =
		rnx_final::types::read(&out_tp.join("inventory-child/RESULT.json")).unwrap();
	assert_eq!(cr_single.discovery.value(), cr_tp.discovery.value());
	assert_eq!(cr_single.test_count.value(), cr_tp.test_count.value());
	assert_eq!(cr_tp.test_count.value(), Some(&2));
	let ign_single =
		compare::verified_direct_stage_ignored(&out_single, "inventory", &cr_single).unwrap();
	let ign_tp = compare::verified_direct_stage_ignored(&out_tp, "inventory", &cr_tp).unwrap();
	assert_eq!(ign_single, vec!["tests::gamma_ignored".to_owned()]);
	assert_eq!(ign_single, ign_tp);

	// Verify bound snapshot copies were cleaned up.
	let target_dir = root.join("target");
	if target_dir.is_dir() {
		for entry in fs::read_dir(&target_dir).unwrap().flatten() {
			let n = entry.file_name().to_string_lossy().into_owned();
			assert!(
				!n.starts_with("rune-suite-bound-"),
				"leaked bound copy dir: {n}"
			);
		}
	}
}

// ============================================================================
// Control 1B: Implicit doc-test stages — empty doc fast path runs trailing
// `--doc` at weight 1 after direct run returns its width; nonempty doc fixture
// checks inventory BEFORE launching any direct test and executes ONCE via the
// single-Cargo fallback at full width (Codex's note + Decision 1).
// ============================================================================

#[test]
fn control_1_implicit_doc_empty_fast_path_and_nonempty_single_execution_fallback() {
	// Part A: empty doc-test inventory -> direct run@4 then trailing --doc@1.
	{
		let work_dir = SandboxDir::new("rnx-0409-c1-doc-empty");
		let root = work_dir.path().join("repo");
		write_cargo_fixture(
			&root,
			r#"
pub fn val() -> u32 { 7 }

#[cfg(test)]
mod tests {
	#[test]
	fn unit_one() { assert_eq!(super::val(), 7); }
}
"#,
			None,
		);
		let cmd = cargo_test_cmd(&[]);
		let out = work_dir.path().join("out");
		let hooks = FixtureHooks::new(vec![("budget-controls".into(), cmd)]);
		let (res, sched) = run_fixture_controller(&root, &out, Arc::new(hooks), 6);
		assert_eq!(res["status"], "PASS", "{res}");

		let tp = sched.stages[0].two_phase.as_ref().unwrap();
		assert!(!tp.early_lane_release);
		assert!(tp.lane_released.is_none());
		assert_eq!(tp.build.as_ref().unwrap().weight, 1);
		assert_eq!(tp.bind.as_ref().unwrap().weight, 1);
		let run = tp.run.as_ref().unwrap();
		assert_eq!(run.queued_weight, 0);
		assert_eq!(run.weight, 4);
		let doc = tp.doc_test.as_ref().expect("trailing empty doc interval");
		assert_eq!(doc.weight, 1);
		assert!(run.ended <= doc.started);
		assert!(tp.fallback.is_none());
	}

	// Part B: nonempty doc-test inventory -> single-Cargo fallback at wt=4,
	// executing the logical stage ONCE (verified via counter file).
	{
		let work_dir = SandboxDir::new("rnx-0409-c1-doc-nonempty");
		let root = work_dir.path().join("repo");
		let counter = work_dir.path().join("unit-exec-count.txt");
		let lib_rs = format!(
			r#"
/// Adds one.
/// ```
/// assert_eq!(tp_fixture::inc(41), 42);
/// ```
pub fn inc(x: i32) -> i32 {{ x + 1 }}

#[cfg(test)]
mod tests {{
	use std::io::Write;
	#[test]
	fn count_single_execution() {{
		let mut f = std::fs::OpenOptions::new()
			.create(true)
			.append(true)
			.open({:?})
			.unwrap();
		writeln!(f, "ran").unwrap();
		assert_eq!(super::inc(1), 2);
	}}
}}
"#,
			counter.to_string_lossy()
		);
		write_cargo_fixture(&root, &lib_rs, None);
		let cmd = cargo_test_cmd(&[]);
		let out = work_dir.path().join("out");
		let hooks = FixtureHooks::new(vec![("budget-controls".into(), cmd)]);
		let (res, sched) = run_fixture_controller(&root, &out, Arc::new(hooks), 6);
		assert_eq!(res["status"], "PASS", "{res}");

		let tp = sched.stages[0].two_phase.as_ref().unwrap();
		assert!(
			tp.run.is_none(),
			"direct run must NOT execute on nonempty doc"
		);
		assert!(tp.doc_test.is_none());
		let fb = tp.fallback.as_ref().expect("named fallback recorded");
		assert_eq!(fb.weight, 4);
		assert!(
			tp.fallback_reason
				.as_deref()
				.unwrap_or_default()
				.contains("nonempty doc-test inventory"),
			"unexpected fallback reason: {:?}",
			tp.fallback_reason
		);
		// Verify unit test executed EXACTLY ONCE!
		let lines: Vec<String> = fs::read_to_string(&counter)
			.unwrap()
			.lines()
			.map(str::to_owned)
			.collect();
		assert_eq!(lines.len(), 1, "stage must execute once, got {lines:?}");

		// Verify test_count includes both unit test + doc test (2).
		let cr: rnx_final::types::ChildResult =
			rnx_final::types::read(&out.join("budget-controls-child/RESULT.json")).unwrap();
		assert_eq!(cr.test_count.value(), Some(&2));
		let metrics = sched.metrics.as_ref().unwrap();
		assert_eq!(metrics.excess_reservation.fallback_count, 1);
		assert!(
			metrics
				.excess_reservation
				.two_phase_fallback_whole_stage_bound_token_seconds
				>= 0.0
		);
	}
}

// ============================================================================
// Control 1C: Named runner/config fallback, failing build, failing test, and
// cancellation of a queued run with pool reconciliation.
// ============================================================================

#[test]
fn control_1_named_fallback_failures_and_queued_cancellation() {
	// 1. Named fallback via `--config`.
	{
		let work_dir = SandboxDir::new("rnx-0409-c1-cfg-fallback");
		let root = work_dir.path().join("repo");
		write_cargo_fixture(&root, "#[test] fn ok_test() { assert_eq!(1, 1); }\n", None);
		let cmd = cargo_test_cmd(&["--config", "term.color='never'", "--lib"]);
		let out = work_dir.path().join("out");
		let hooks = FixtureHooks::new(vec![("column-host".into(), cmd)]);
		let (res, sched) = run_fixture_controller(&root, &out, Arc::new(hooks), 6);
		assert_eq!(res["status"], "PASS", "{res}");
		let tp = sched.stages[0].two_phase.as_ref().unwrap();
		assert_eq!(tp.fallback.as_ref().unwrap().weight, 4);
		assert!(
			tp.fallback_reason
				.as_deref()
				.unwrap_or_default()
				.contains("--config")
		);
		assert!(tp.run.is_none());
	}

	// 2. Failing build preserves real Cargo exit status, compiler diagnostics,
	// failing phase (`build`), and reconciles pool.
	{
		let work_dir = SandboxDir::new("rnx-0409-c1-build-fail");
		let root = work_dir.path().join("repo");
		write_cargo_fixture(
			&root,
			"compile_error!(\"adr0409_intentional_build_failure\");\n",
			None,
		);
		let cmd = cargo_test_cmd(&["--lib"]);
		let out = work_dir.path().join("out");
		let hooks = FixtureHooks::new(vec![("column-host".into(), cmd)]);
		let (res, sched) = run_fixture_controller(&root, &out, Arc::new(hooks), 6);
		assert_eq!(res["status"], "FAIL");
		let log = fs::read_to_string(out.join("column-host.log")).unwrap();
		assert!(
			log.contains("adr0409_intentional_build_failure"),
			"build diagnostic missing: {log}"
		);
		let cr: rnx_final::types::ChildResult =
			rnx_final::types::read(&out.join("column-host-child/RESULT.json")).unwrap();
		assert_eq!(
			cr.process_exit,
			Some(101),
			"failing build must preserve real Cargo exit code, got {:?}",
			cr.process_exit
		);
		assert!(
			cr.error
				.value()
				.is_some_and(|e| e.contains("adr0409_intentional_build_failure")),
			"child receipt error must retain compiler text: {:?}",
			cr.error
		);
		assert!(
			cr.failure
				.value()
				.is_some_and(|f| f.error.contains("adr0409_intentional_build_failure")),
			"retained failure must retain compiler text: {:?}",
			cr.failure
		);
		let failure_text = fs::read_to_string(out.join("FAILURE.json")).unwrap();
		assert!(
			failure_text.contains("adr0409_intentional_build_failure"),
			"FAILURE.json must retain compiler text: {failure_text}"
		);
		let tp = sched.stages[0].two_phase.as_ref().unwrap();
		assert_eq!(tp.build.as_ref().unwrap().weight, 1);
		assert_eq!(tp.failed_phase.as_deref(), Some("build"));
		assert!(tp.run.is_none());
		assert!(sched.jobserver.is_empty());
	}

	// 3. Failing test preserves real exit status, diagnostics, failing phase
	// (`run`), cleans bound snapshot, reconciles pool.
	{
		let work_dir = SandboxDir::new("rnx-0409-c1-test-fail");
		let root = work_dir.path().join("repo");
		write_cargo_fixture(
			&root,
			"#[test] fn boom() { panic!(\"adr0409_intentional_test_failure\"); }\n",
			None,
		);
		let cmd = cargo_test_cmd(&["--lib"]);
		let out = work_dir.path().join("out");
		let hooks = FixtureHooks::new(vec![("column-host".into(), cmd)]);
		let (res, sched) = run_fixture_controller(&root, &out, Arc::new(hooks), 6);
		assert_eq!(res["status"], "FAIL");
		let log = fs::read_to_string(out.join("column-host.log")).unwrap();
		assert!(
			log.contains("adr0409_intentional_test_failure"),
			"test diagnostic missing: {log}"
		);
		let cr: rnx_final::types::ChildResult =
			rnx_final::types::read(&out.join("column-host-child/RESULT.json")).unwrap();
		assert_eq!(cr.process_exit, Some(101));
		assert!(out.join("FAILURE.json").is_file());
		let tp = sched.stages[0].two_phase.as_ref().unwrap();
		assert_eq!(tp.build.as_ref().unwrap().weight, 1);
		assert_eq!(tp.run.as_ref().unwrap().weight, 4);
		assert_eq!(tp.failed_phase.as_deref(), Some("run"));
		assert!(sched.jobserver.is_empty());
	}

	// 4. Cancellation while a run is queued (sibling holds 1 token out of 4
	// and fails after the two-phase build completes and queues): no child ran
	// in the canceled phase, so `process_exit` is `null` and `failed_phase` is `"queued"`.
	{
		let work_dir = SandboxDir::new("rnx-0409-c1-queued-cancel");
		let root = work_dir.path().join("repo");
		write_cargo_fixture(
			&root,
			"#[test] fn ok_test() { assert_eq!(2 + 2, 4); }\n",
			None,
		);
		let cmd = cargo_test_cmd(&["--lib"]);
		let out = work_dir.path().join("out");
		let mut hooks = FixtureHooks::new(vec![
			("column-host".into(), cmd),
			("sibling-fail".into(), vec!["fake-sibling".into()]),
		]);
		hooks
			.lanes
			.insert("column-host".into(), ["lane-a".into()].into());
		hooks
			.lanes
			.insert("sibling-fail".into(), ["lane-b".into()].into());
		hooks.weights.insert("column-host".into(), 4);
		hooks.weights.insert("sibling-fail".into(), 1);
		hooks.fake_stage = Some(Arc::new(|call| {
			fake_done(call, 1, Duration::from_millis(800))
		}));
		let (res, sched) = run_fixture_controller(&root, &out, Arc::new(hooks), 4);
		assert_eq!(res["status"], "FAIL");
		let cr: rnx_final::types::ChildResult =
			rnx_final::types::read(&out.join("column-host-child/RESULT.json")).unwrap();
		assert_eq!(
			cr.process_exit, None,
			"queued cancellation with no child exit must keep process_exit=null"
		);
		let tp = sched.stages[0].two_phase.as_ref().unwrap();
		assert_eq!(tp.failed_phase.as_deref(), Some("queued"));
		assert!(
			sched.jobserver.is_empty(),
			"pool reconciled after queued cancel"
		);
	}
}

// ============================================================================
// Control 2: Starvation & priority — queued run facing a stream of weight-1
// admissions AND an outside nested Cargo borrower is admitted before any newer
// weight-1 build, with no circular wait, and counts as outstanding at ALONE.
// ============================================================================

#[test]
fn control_2_queued_run_priority_under_outside_borrower_and_alone_barrier() {
	let work_dir = SandboxDir::new("rnx-0409-c2-priority");
	let root = work_dir.path().join("repo");
	write_cargo_fixture(
		&root,
		"#[test] fn fast_ok() { assert_eq!(1 + 1, 2); }\n",
		None,
	);
	let cmd = cargo_test_cmd(&["--lib"]);
	let out = work_dir.path().join("out");

	// Use `tokens = 5`:
	// - `w1-holder` (wt=1, lane-holder) starts beside `column-host`'s build
	//   (wt=1, lane-tp) and borrows 3 nested tokens via `MAKEFLAGS` (`available = 0`).
	// - `w1-later-a` and `w1-later-b` (wt=1, lane-tp) wait on `lane-tp` during
	//   `column-host`'s build and become lane-ready at the exact moment
	//   `column-host` finishes building, releases `lane-tp` early (D3), returns
	//   its 1 token (`available = 1`), and queues its wt=4 run!
	// - Decision 2 MUST refuse `w1-later-a` and `w1-later-b` while `column-host`
	//   is queued holding 0 tokens, even though `available == 1 >= 1`.
	// - After `w1-holder` observes the queued run's refusal and waits 120ms, it
	//   returns its 3 borrowed tokens (`available = 4`): `column-host`'s queued
	//   run MUST acquire exact width 4 BEFORE `w1-later-a` or `w1-later-b` start!
	// - `fixed-route` (ALONE) MUST start only after every earlier stage finishes.
	let borrowed_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
	let borrowed_in_stage = Arc::clone(&borrowed_flag);
	let refused = Arc::new(std::sync::atomic::AtomicBool::new(false));
	let refused_cb = Arc::clone(&refused);
	let refused_in_stage = Arc::clone(&refused);
	let release_seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
	let release_in_stage = Arc::clone(&release_seen);

	let mut hooks = FixtureHooks::new(vec![
		("w1-holder".into(), vec!["fake-holder".into()]),
		("column-host".into(), cmd),
		("w1-later-a".into(), vec!["fake-later-a".into()]),
		("w1-later-b".into(), vec!["fake-later-b".into()]),
		("fixed-route".into(), vec!["fake-alone".into()]),
	]);
	hooks
		.lanes
		.insert("w1-holder".into(), ["lane-holder".into()].into());
	hooks
		.lanes
		.insert("column-host".into(), ["lane-tp".into()].into());
	hooks
		.lanes
		.insert("w1-later-a".into(), ["lane-tp".into()].into());
	hooks
		.lanes
		.insert("w1-later-b".into(), ["lane-tp".into()].into());
	hooks
		.lanes
		.insert("fixed-route".into(), [ALONE.into()].into());
	hooks.weights.insert("w1-holder".into(), 1);
	hooks.weights.insert("column-host".into(), 4);
	hooks.weights.insert("w1-later-a".into(), 1);
	hooks.weights.insert("w1-later-b".into(), 1);
	hooks.weights.insert("fixed-route".into(), 1);

	let build_done = Arc::new(std::sync::atomic::AtomicBool::new(false));
	let build_done_cb = Arc::clone(&build_done);
	hooks.on_token_refusal = Some(Arc::new(move || {
		if build_done_cb.load(std::sync::atomic::Ordering::SeqCst) {
			refused_cb.store(true, std::sync::atomic::Ordering::SeqCst);
		}
	}));

	let build_done_stage = Arc::clone(&build_done);
	hooks.fake_stage = Some(Arc::new(move |call| {
		if call.name == "w1-holder" {
			let flags = call.environment.get("MAKEFLAGS").map(String::as_str);
			let client = Client::from_environment(flags, None)?.expect("inherited jobserver");
			let permit = client.acquire(3)?;
			borrowed_in_stage.store(true, std::sync::atomic::Ordering::SeqCst);
			let start = Instant::now();
			while start.elapsed() < Duration::from_secs(10) {
				if call
					.directory
					.parent()
					.unwrap()
					.join("column-host-child/discovery.log")
					.is_file()
				{
					build_done_stage.store(true, std::sync::atomic::Ordering::SeqCst);
				}
				if refused_in_stage.load(std::sync::atomic::Ordering::SeqCst) {
					break;
				}
				std::thread::sleep(Duration::from_millis(10));
			}
			// Hold 120ms after queued-run refusal while `available == 1` and
			// `w1-later-a` is lane-ready to verify newer wt=1 stages cannot steal.
			std::thread::sleep(Duration::from_millis(120));
			permit.release()?;
			release_in_stage.store(true, std::sync::atomic::Ordering::SeqCst);
			std::thread::sleep(Duration::from_millis(120));
			return fake_done(call, 0, Duration::ZERO);
		}
		fake_done(call, 0, Duration::from_millis(20))
	}));

	let (res, sched) = run_fixture_controller(&root, &out, Arc::new(hooks), 5);
	assert_eq!(res["status"], "PASS", "{res}");
	assert!(sched.jobserver.is_empty(), "pool reconciled cleanly");
	assert!(borrowed_flag.load(std::sync::atomic::Ordering::SeqCst));
	assert!(release_seen.load(std::sync::atomic::Ordering::SeqCst));

	let by_name: BTreeMap<&str, &schedule::StageTrace> =
		sched.stages.iter().map(|s| (s.name.as_str(), s)).collect();
	let tp = by_name["column-host"].two_phase.as_ref().unwrap();
	let run = tp.run.as_ref().unwrap();
	assert_eq!(run.queued_weight, 0);
	assert_eq!(run.weight, 4);
	assert!(
		run.acquired > run.queued,
		"queued run waited for outside nested borrower"
	);
	for later in ["w1-later-a", "w1-later-b"] {
		let lstart = by_name[later].started.unwrap();
		assert!(
			lstart >= run.acquired,
			"newer wt=1 stage {later} ({lstart:.4}) slipped ahead of queued run acquired at {:.4}",
			run.acquired
		);
	}
	// Verify Decision 6 recorded the queued-run token block with `nested_borrow = true`
	// ONLY on the eligible lane head (`w1-later-a`), while `w1-later-b` (ineligible behind
	// `w1-later-a` on `lane-tp`) recorded its actual `"lanes"` wait behind `w1-later-a`.
	let has_q_wait = by_name["w1-later-a"].waits.iter().any(|w| {
		w.gate == "queued"
			&& w.behind == ["column-host"]
			&& w.evidence.get("reason") == Some(&json!("queued_run_tokens"))
			&& w.evidence.get("nested_borrow") == Some(&json!(true))
	});
	assert!(
		has_q_wait,
		"expected queued_run_tokens nested_borrow wait on eligible w1-later-a, got {:?}",
		by_name["w1-later-a"].waits
	);
	let has_lane_wait = by_name["w1-later-b"]
		.waits
		.iter()
		.any(|w| w.gate == "lanes" && w.behind == ["w1-later-a"]);
	assert!(
		has_lane_wait,
		"expected ineligible w1-later-b to record lanes wait behind w1-later-a, got {:?}",
		by_name["w1-later-b"].waits
	);
	// ALONE stage starts strictly after every earlier stage ended.
	let alone_start = by_name["fixed-route"].started.unwrap();
	for earlier in ["w1-holder", "column-host", "w1-later-a", "w1-later-b"] {
		assert!(
			alone_start >= by_name[earlier].ended.unwrap(),
			"ALONE stage started before {earlier} ended"
		);
	}
}

// ============================================================================
// Control 3: D4 `target/examples-benches-debug` sibling lane for the exact 4
// candidate routes, published-baseline separation, unchanged other mappings,
// and D3 keep-lane vs early-release & doc-phase lane safety.
// ============================================================================

#[test]
fn control_3_d4_sibling_lane_role_separation_and_d3_lane_exclusion() {
	let root = repo_root();
	let targets = Targets::new(&root);
	let out = SandboxDir::new("rnx-0409-c3-lanes");
	let commands = catalogue::commands(out.path(), &root).unwrap();
	let sibling = Path::new("target/examples-benches-debug/debug");
	let root_debug = Path::new("target/debug");
	let baseline_debug = Path::new("baseline/target/debug");
	let moved_expected: BTreeSet<&str> = [
		"lint-package-examples",
		"lint-package-benches",
		"package-examples",
		"package-benches",
	]
	.into_iter()
	.collect();

	let mut saw_sibling = BTreeSet::new();
	for (stage, args) in &commands {
		let recipes: Vec<Vec<String>> = if args
			.first()
			.is_some_and(|p| Path::new(p).file_name() == Some("cargo".as_ref()))
		{
			vec![args.clone()]
		} else if args.get(2).map(String::as_str) == Some("suite") {
			catalogue::recipes(stage, &root).unwrap()
		} else {
			vec![]
		};
		for cmd in recipes {
			if matches!(scheduler::cargo_verb(&cmd), "fetch" | "fmt" | "metadata") {
				continue;
			}
			let cand = build_targets::sharing_group(&root, &targets, stage, &cmd, false).unwrap();
			if cand == sibling {
				saw_sibling.insert(stage.as_str());
			}
			if moved_expected.contains(stage.as_str()) {
				assert_eq!(cand, sibling, "{stage} candidate must move to sibling lane");
				assert_ne!(
					cand, root_debug,
					"{stage} must hold no root target/debug lease"
				);
				if stage.starts_with("lint-") {
					let pub_group =
						build_targets::sharing_group(&root, &targets, stage, &cmd, true).unwrap();
					assert_eq!(
						pub_group, baseline_debug,
						"{stage} published baseline must keep baseline/target/debug"
					);
					assert_ne!(
						cand, pub_group,
						"{stage} candidate and published roles must never merge"
					);
				}
			} else {
				assert_ne!(
					cand, sibling,
					"unexpected stage {stage} mapped to examples-benches sibling lane"
				);
			}
		}
	}
	assert_eq!(
		saw_sibling, moved_expected,
		"exactly the 4 named stages share target/examples-benches-debug"
	);

	// Verify `engine-image-controls` stays single-phase on root `target/debug`.
	assert!(!two_phase::is_two_phase_stage("engine-image-controls"));
	let ei_cmd = commands
		.iter()
		.find(|(n, _)| n == "engine-image-controls")
		.unwrap()
		.1
		.clone();
	assert_eq!(
		build_targets::sharing_group(&root, &targets, "engine-image-controls", &ei_cmd, false)
			.unwrap(),
		root_debug
	);

	// Verify exact frozen 6 / 3 / 4 D3 partition of TWO_PHASE_STAGES.
	let early: BTreeSet<&str> = two_phase::TWO_PHASE_STAGES
		.iter()
		.filter(|s| s.allow_early_lane_release)
		.map(|s| s.name)
		.collect();
	let doc: BTreeSet<&str> = two_phase::TWO_PHASE_STAGES
		.iter()
		.filter(|s| s.implicit_doc)
		.map(|s| s.name)
		.collect();
	let keep_bins: BTreeSet<&str> = two_phase::TWO_PHASE_STAGES
		.iter()
		.filter(|s| !s.allow_early_lane_release && !s.implicit_doc)
		.map(|s| s.name)
		.collect();
	assert_eq!(
		early,
		[
			"inventory",
			"column-host",
			"column-adapter-unit",
			"column-adapter-integration",
			"project-suite",
			"package-xtask"
		]
		.into_iter()
		.collect()
	);
	assert_eq!(
		keep_bins,
		[
			"async-test-support",
			"suite-adapter-candle",
			"suite-adapter-postgres"
		]
		.into_iter()
		.collect()
	);
	assert_eq!(
		doc,
		[
			"file-provider-controls",
			"package-hegel",
			"jupyter-tests",
			"budget-controls"
		]
		.into_iter()
		.collect()
	);

	// Verify doc-phase lane safety: a following writer on the same lane waits
	// until the doc-phase stage finishes its trailing `--doc` phase.
	let work_dir = SandboxDir::new("rnx-0409-c3-doc-lane");
	let fix_root = work_dir.path().join("repo");
	write_cargo_fixture(
		&fix_root,
		"#[test] fn ok() { std::thread::sleep(std::time::Duration::from_millis(80)); }\n",
		None,
	);
	let fix_out = work_dir.path().join("out");
	let mut hooks = FixtureHooks::new(vec![
		("budget-controls".into(), cargo_test_cmd(&[])),
		("follower-writer".into(), vec!["fake-follower".into()]),
	]);
	hooks.fake_stage = Some(Arc::new(|call| fake_done(call, 0, Duration::ZERO)));
	hooks
		.lanes
		.insert("budget-controls".into(), ["shared-lane".into()].into());
	hooks
		.lanes
		.insert("follower-writer".into(), ["shared-lane".into()].into());
	hooks.weights.insert("budget-controls".into(), 4);
	hooks.weights.insert("follower-writer".into(), 1);
	let (res, sched) = run_fixture_controller(&fix_root, &fix_out, Arc::new(hooks), 6);
	assert_eq!(res["status"], "PASS", "{res}");
	let doc_stage = &sched.stages[0];
	let follower = &sched.stages[1];
	let tp = doc_stage.two_phase.as_ref().unwrap();
	let doc_end = tp.doc_test.as_ref().unwrap().ended;
	assert!(
		follower.started.unwrap() >= doc_end,
		"follower started ({:.4}) before doc phase ended ({:.4})",
		follower.started.unwrap(),
		doc_end
	);
}

// ============================================================================
// Control 4: Frozen Decision 5 admission order (`Order C`) pinned digest,
// bijection, FIRST/ALONE bounds, prerequisites, and zero within-lane flips for
// complete and scoped selections while selection order stays in catalog order.
// ============================================================================

#[test]
fn control_4_frozen_order_digest_and_invariants_complete_and_scoped() {
	assert_eq!(scheduler::FROZEN_ADMISSION_ORDER.len(), 113);
	assert_eq!(
		scheduler::frozen_admission_order_sha256(),
		scheduler::FROZEN_ADMISSION_ORDER_SHA256,
		"frozen D5 admission order digest changed without a reviewed update"
	);

	let root = repo_root();
	let out = SandboxDir::new("rnx-0409-c4-order");
	let stages = catalogue::commands(out.path(), &root).unwrap();
	let names: Vec<String> = stages.iter().map(|(n, _)| n.clone()).collect();
	assert_eq!(names.len(), 113);

	let targets = Targets::new(&root);
	let lanes_for = |stage_name: &str, cmd: &[String]| -> Resources {
		let mut res = scheduler::resources(stage_name, cmd, &root, &targets).unwrap();
		// Apply D4 sharing_group mapping for all routed Cargo writers.
		let mut routed = BTreeSet::new();
		if cmd
			.first()
			.is_some_and(|p| Path::new(p).file_name() == Some("cargo".as_ref()))
		{
			if !matches!(scheduler::cargo_verb(cmd), "fetch" | "fmt" | "metadata") {
				routed.insert(
					build_targets::sharing_group(&root, &targets, stage_name, cmd, false)
						.unwrap()
						.to_string_lossy()
						.into_owned(),
				);
			}
		} else if cmd.get(2).map(String::as_str) == Some("suite") {
			for recipe in catalogue::recipes(stage_name, &root).unwrap() {
				if matches!(scheduler::cargo_verb(&recipe), "fetch" | "fmt" | "metadata") {
					continue;
				}
				routed.insert(
					build_targets::sharing_group(&root, &targets, stage_name, &recipe, false)
						.unwrap()
						.to_string_lossy()
						.into_owned(),
				);
				if scheduler::cargo_verb(&recipe) == "clippy"
					&& catalogue::bulk_roots(stage_name).contains(&catalogue::Bulk::Baseline)
				{
					routed.insert(
						build_targets::sharing_group(&root, &targets, stage_name, &recipe, true)
							.unwrap()
							.to_string_lossy()
							.into_owned(),
					);
				}
			}
		}
		if !routed.is_empty() {
			res.retain(|r| r == scheduler::FIRST || r == ALONE);
			res.extend(routed);
		}
		res
	};

	let check_selection = |subset: &[(String, Vec<String>)]| {
		let sub_names: Vec<String> = subset.iter().map(|(n, _)| n.clone()).collect();
		let order = scheduler::admission_order(&sub_names);
		// 1. Exact bijection.
		assert_eq!(order.len(), sub_names.len());
		let uniq: BTreeSet<usize> = order.iter().copied().collect();
		assert_eq!(uniq.len(), sub_names.len());

		let pos_in_order: BTreeMap<&str, usize> = order
			.iter()
			.enumerate()
			.map(|(p, &idx)| (sub_names[idx].as_str(), p))
			.collect();
		let sub_lanes: Vec<Resources> = subset.iter().map(|(n, c)| lanes_for(n, c)).collect();

		// 2. FIRST stages first, ALONE stages last.
		let first_count = sub_lanes
			.iter()
			.filter(|l| l.contains(scheduler::FIRST))
			.count();
		let alone_count = sub_lanes.iter().filter(|l| l.contains(ALONE)).count();
		for (p, &idx) in order.iter().enumerate() {
			if p < first_count {
				assert!(sub_lanes[idx].contains(scheduler::FIRST));
			}
			if p >= order.len() - alone_count {
				assert!(sub_lanes[idx].contains(ALONE));
			}
		}

		// 3. Every prerequisite appears strictly earlier.
		for (n, _) in subset {
			for pre in catalogue::prerequisites(n) {
				if let Some(&pre_pos) = pos_in_order.get(pre) {
					assert!(
						pre_pos < pos_in_order[n.as_str()],
						"prerequisite {pre} placed after {n}"
					);
				}
			}
		}

		// 4. Relative order within every shared target lane matches baseline
		// admission order (catalog order with `rune-suite` first after FIRST, 0 flips).
		let mut base_order: Vec<usize> = (0..sub_names.len()).collect();
		if let Some(i) = sub_names.iter().position(|n| n == "rune-suite") {
			let first = sub_names[..i]
				.iter()
				.rposition(|n| {
					n == "commit-discipline"
						|| n.starts_with("fetch-")
						|| scheduler::ALONE_STAGES.contains(&n.as_str())
				})
				.map_or(0, |j| j + 1);
			base_order[first..=i].rotate_right(1);
		}
		let base_pos: BTreeMap<usize, usize> = base_order
			.iter()
			.enumerate()
			.map(|(p, &idx)| (idx, p))
			.collect();
		for i in 0..subset.len() {
			for j in (i + 1)..subset.len() {
				if sub_lanes[i].contains(scheduler::FIRST)
					|| sub_lanes[j].contains(scheduler::FIRST)
					|| sub_lanes[i].contains(ALONE)
					|| sub_lanes[j].contains(ALONE)
				{
					continue;
				}
				if !sub_lanes[i].is_disjoint(&sub_lanes[j]) {
					let (earlier, later) = if base_pos[&i] < base_pos[&j] {
						(i, j)
					} else {
						(j, i)
					};
					assert!(
						pos_in_order[sub_names[earlier].as_str()]
							< pos_in_order[sub_names[later].as_str()],
						"shared lane order flipped between {} and {}",
						sub_names[earlier],
						sub_names[later]
					);
				}
			}
		}
	};

	// Complete selection.
	check_selection(&stages);
	let complete_order = scheduler::admission_order(&names);
	let complete_ordered_names: Vec<&str> =
		complete_order.iter().map(|&i| names[i].as_str()).collect();
	let mut live = scheduler::FROZEN_ADMISSION_ORDER.to_vec();
	live.retain(|name| *name != "fixed-route");
	let rune = live.iter().position(|name| *name == "rune-suite").unwrap();
	live.insert(rune + 1, "fixed-route");
	assert_eq!(complete_ordered_names, live);

	// Scoped selection: the 13 two-phase + 4 moved S-A stages.
	let scoped_set: BTreeSet<&str> = two_phase::TWO_PHASE_STAGES
		.iter()
		.map(|s| s.name)
		.chain([
			"lint-package-examples",
			"lint-package-benches",
			"package-examples",
			"package-benches",
		])
		.collect();
	let scoped: Vec<(String, Vec<String>)> = stages
		.iter()
		.filter(|(n, _)| scoped_set.contains(n.as_str()))
		.cloned()
		.collect();
	assert_eq!(scoped.len(), 17);
	check_selection(&scoped);
}

// ============================================================================
// Control 5: D7 ignored-test parity verifier refuses tampered log or missing
// discovery.
// ============================================================================

#[test]
fn control_5_compare_verifies_direct_two_phase_log_digest_and_refuses_tamper() {
	let work_dir = SandboxDir::new("rnx-0409-c5-tamper");
	let out = work_dir.path().join("final");
	fs::create_dir_all(&out).unwrap();
	let log_path = out.join("inventory.log");
	fs::write(
		&log_path,
		"running 2 tests\ntest a::one ... ok\ntest a::two ... ignored\ntest result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out;\n",
	)
	.unwrap();
	let sha = digest(&log_path).unwrap();
	let row_val = json!({
		"schema": 1,
		"status": "PASS",
		"command": ["cargo", rnx_final::toolchain::cargo_arg(), "test"],
		"process_exit": 0,
		"discovery": ["a::one", "a::two"],
		"test_count": 1,
		"seconds": 0.1,
		"cleanup_seconds": 0,
		"cleanup": [],
		"artifacts": {
			log_path.to_string_lossy().to_string(): sha
		}
	});
	let receipt_path = out.join("inventory-child/RESULT.json");
	fs::create_dir_all(receipt_path.parent().unwrap()).unwrap();
	atomic_json(&receipt_path, &row_val).unwrap();
	let row: rnx_final::types::ChildResult = rnx_final::types::read(&receipt_path).unwrap();

	let ignored = compare::verified_direct_stage_ignored(&out, "inventory", &row).unwrap();
	assert_eq!(ignored, vec!["a::two".to_owned()]);

	// Tamper the log after receipt signing -> must fail closed!
	fs::write(
		&log_path,
		"running 2 tests\ntest a::one ... ok\ntest a::two ... ok\ntest result: ok. 2 passed; 0 failed; 0 ignored;\n",
	)
	.unwrap();
	assert!(compare::verified_direct_stage_ignored(&out, "inventory", &row).is_err());

	// Verify StageFlavor coverage of all 13 stages.
	let direct_n = two_phase::TWO_PHASE_STAGES
		.iter()
		.filter(|s| s.flavor == StageFlavor::Direct)
		.count();
	let suite_n = two_phase::TWO_PHASE_STAGES
		.iter()
		.filter(|s| s.flavor == StageFlavor::Suite)
		.count();
	assert_eq!((direct_n, suite_n), (8, 5));
}

#[test]
fn control_1_audited_static_link_search_policy_and_rune_suite_unchanged() {
	use rnx_final::rune_suite::{
		ParsedTestCommand, ToolchainRuntimeInfo, bind_artifacts, load_workspace_metadata,
		parse_test_artifacts,
	};

	let work_dir = SandboxDir::new("rnx-0409-audited-static-policy");
	let root = work_dir.path().join("ws");
	write_cargo_fixture(
		&root,
		"#[test] fn smoke() { assert_eq!(2 + 2, 4); }\n",
		None,
	);
	let env = base_env();
	let target_dir = work_dir.path().join("target");

	// Compile a real test executable so `bind_artifacts`, `readelf -d` and `ldd` run on a real ELF binary.
	let build = Command::new("cargo")
		.args([
			rnx_final::toolchain::cargo_arg(),
			"test",
			"--offline",
			"--lib",
			"--no-run",
			"--message-format=json",
		])
		.current_dir(&root)
		.env_clear()
		.envs(&env)
		.env("CARGO_TARGET_DIR", &target_dir)
		.output()
		.unwrap();
	assert!(
		build.status.success(),
		"fixture build failed: {}",
		String::from_utf8_lossy(&build.stderr)
	);
	let parsed = ParsedTestCommand::parse(&[
		"cargo".into(),
		rnx_final::toolchain::cargo_arg().into(),
		"test".into(),
		"--lib".into(),
	])
	.unwrap();
	let real_stdout = String::from_utf8_lossy(&build.stdout).into_owned();
	let base_built = parse_test_artifacts(&real_stdout, &parsed, Some(&target_dir)).unwrap();
	assert!(base_built.unsupported_runtime_reason.is_none());
	let toolchain =
		ToolchainRuntimeInfo::query(Some(rnx_final::toolchain::stable_toolchain()), &env).unwrap();
	let profile_dir = target_dir.join("debug");

	// Bind the real test executable into a snapshot dir so we test the actual bound loader proof.
	let snap_dir = work_dir.path().join("bound-snap");
	let (bound, _) = bind_artifacts(&base_built, &snap_dir, &target_dir, &profile_dir).unwrap();
	let pkg_meta = load_workspace_metadata(
		&root.join("Cargo.toml"),
		Some(rnx_final::toolchain::stable_toolchain()),
		&env,
	)
	.unwrap();

	// Write a Cargo.lock containing the exact audited registry entry & checksum for ring 0.17.14.
	let lock_good = work_dir.path().join("Cargo.lock.good");
	fs::write(
		&lock_good,
		r#"version = 4

[[package]]
name = "ring"
version = "0.17.14"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "a4689e6c2294d81e88dc6261c768b63bc4fcdb852be6d1352498b114f61383b7"
"#,
	)
	.unwrap();
	let lock_bad_checksum = work_dir.path().join("Cargo.lock.badchk");
	fs::write(
		&lock_bad_checksum,
		r#"version = 4

[[package]]
name = "ring"
version = "0.17.14"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "0000000000000000000000000000000000000000000000000000000000000000"
"#,
	)
	.unwrap();

	// Build a real `ar` static archive (empty valid GNU archive `!<arch>\n`) and a real ELF cdylib.
	let out_dir = target_dir.join("debug/build/ring-audited/out");
	fs::create_dir_all(&out_dir).unwrap();
	fs::write(out_dir.join("libring_core_0_17_14_.a"), b"!<arch>\n").unwrap();
	fs::write(out_dir.join("dep.d"), b"libring_core.a: ring.c\n").unwrap();

	let cdylib_src = work_dir.path().join("loadable.rs");
	fs::write(
		&cdylib_src,
		"#[unsafe(no_mangle)] pub extern \"C\" fn answer() -> i32 { 42 }\n",
	)
	.unwrap();
	let cdylib_path = work_dir.path().join("libcompiled_cdylib.so");
	let rustc = Command::new("rustc")
		.args([
			rnx_final::toolchain::cargo_arg(),
			"--crate-type=cdylib",
			"-o",
		])
		.arg(&cdylib_path)
		.arg(&cdylib_src)
		.env_clear()
		.envs(&env)
		.output()
		.unwrap();
	assert!(
		rustc.status.success(),
		"cdylib compile failed: {}",
		String::from_utf8_lossy(&rustc.stderr)
	);

	let synth_json = |pkg_id: &str, out: &Path, lp: &str, libs: Value| -> String {
		format!(
			"{}\n{}",
			json!({
				"reason": "build-script-executed",
				"package_id": pkg_id,
				"out_dir": out.to_string_lossy(),
				"linked_libs": libs,
				"linked_paths": [lp],
			}),
			real_stdout
		)
	};

	// 1. Audited `(ring, 0.17.14, crates.io registry, matching Cargo.lock checksum)`:
	//    - Shared ADR 0407 parser (`rune-suite`) STILL sets `unsupported_runtime_reason`!
	//    - Split-stage audited policy + bound loader proof ALLOW direct!
	let audited_id = "registry+https://github.com/rust-lang/crates.io-index#ring@0.17.14";
	let audited_json = synth_json(
		audited_id,
		&out_dir,
		&format!("native={}", out_dir.display()),
		json!(["static=ring_core_0_17_14_"]),
	);
	let audited_built = parse_test_artifacts(&audited_json, &parsed, Some(&target_dir)).unwrap();
	assert!(
		audited_built.unsupported_runtime_reason.is_some(),
		"shared ADR 0407 parser (rune-suite) must remain unconditionally fail-closed!"
	);
	let audited_dirs = two_phase::audit_static_build_scripts(&audited_built, Some(&lock_good))
		.expect("audited static-only ring 0.17.14 should pass step 1 audit");
	assert_eq!(audited_dirs.len(), 1);
	two_phase::verify_bound_detached_runtime(
		&bound,
		&audited_dirs,
		&env,
		&toolchain,
		&pkg_meta,
		&[],
	)
	.expect("bound executable detached runtime proof should pass");

	// 2. Same name and version (`ring`, `0.17.14`) from a DIFFERENT source (path or git patch)
	//    -> MUST fall back!
	for diff_src_id in [
		"path+file:///tmp/patched-ring#ring@0.17.14",
		"git+https://example.invalid/ring?rev=deadbeef#ring@0.17.14",
		"registry+https://example.invalid/alt-index#ring@0.17.14",
	] {
		let j = synth_json(
			diff_src_id,
			&out_dir,
			&format!("native={}", out_dir.display()),
			json!(["static=ring_core_0_17_14_"]),
		);
		let b = parse_test_artifacts(&j, &parsed, Some(&target_dir)).unwrap();
		let err = two_phase::audit_static_build_scripts(&b, Some(&lock_good)).unwrap_err();
		assert!(
			err.contains("unaudited"),
			"same name/version from different source {diff_src_id} must fall back, got: {err}"
		);
	}

	// 3. Same name, version, and registry source, but mismatched Cargo.lock checksum -> MUST fall back!
	let err = two_phase::audit_static_build_scripts(&audited_built, Some(&lock_bad_checksum))
		.unwrap_err();
	assert!(
		err.contains("Cargo.lock"),
		"mismatched Cargo.lock checksum must fall back, got: {err}"
	);

	// 4. Unaudited dependency name or unaudited version -> MUST fall back!
	for bad_id in [
		"registry+https://github.com/rust-lang/crates.io-index#mystery-sys@0.1.0",
		"registry+https://github.com/rust-lang/crates.io-index#ring@0.99.0",
	] {
		let j = synth_json(
			bad_id,
			&out_dir,
			&format!("native={}", out_dir.display()),
			json!(["static=ring_core"]),
		);
		let b = parse_test_artifacts(&j, &parsed, Some(&target_dir)).unwrap();
		let err = two_phase::audit_static_build_scripts(&b, Some(&lock_good)).unwrap_err();
		assert!(
			err.contains("unaudited"),
			"expected unaudited fallback for {bad_id}, got: {err}"
		);
	}

	// 5. Audited dependency whose `linked_paths` escapes its own `out_dir` -> MUST fall back!
	let other_dir = target_dir.join("debug/build/other-dir/out");
	fs::create_dir_all(&other_dir).unwrap();
	let escape_json = synth_json(
		audited_id,
		&out_dir,
		&format!("native={}", other_dir.display()),
		json!(["static=ring_core_0_17_14_"]),
	);
	let escape_built = parse_test_artifacts(&escape_json, &parsed, Some(&target_dir)).unwrap();
	let err = two_phase::audit_static_build_scripts(&escape_built, Some(&lock_good)).unwrap_err();
	assert!(
		err.contains("escapes"),
		"expected out_dir escape error: {err}"
	);

	// 6. Ambiguous binary file inside audited `out_dir` -> MUST fall back!
	let ambig_file = out_dir.join("opaque.dat");
	fs::write(&ambig_file, b"\x00\x01\x02\xffambiguous-binary").unwrap();
	let err = two_phase::audit_static_build_scripts(&audited_built, Some(&lock_good)).unwrap_err();
	assert!(
		err.contains("ambiguous"),
		"expected ambiguous binary fallback: {err}"
	);
	fs::remove_file(&ambig_file).unwrap();

	// 7. Ambiguous symlink inside audited `out_dir` -> MUST fall back!
	let link_path = out_dir.join("alias.txt");
	std::os::unix::fs::symlink(out_dir.join("dep.d"), &link_path).unwrap();
	let err = two_phase::audit_static_build_scripts(&audited_built, Some(&lock_good)).unwrap_err();
	assert!(err.contains("symlink"), "expected symlink fallback: {err}");
	fs::remove_file(&link_path).unwrap();

	// 8. Loadable ELF shared object under an innocent filename in a subdirectory -> MUST fall back!
	let sub = out_dir.join("nested/sub");
	fs::create_dir_all(&sub).unwrap();
	fs::copy(&cdylib_path, sub.join("totally_innocent.txt")).unwrap();
	let err = two_phase::audit_static_build_scripts(&audited_built, Some(&lock_good)).unwrap_err();
	assert!(
		err.contains("ELF"),
		"expected content-based ELF rejection regardless of filename/subdir: {err}"
	);
	fs::remove_dir_all(out_dir.join("nested")).unwrap();

	// 9. Loadable ELF disguised as a `.o` -> MUST STILL fall back!
	fs::copy(&cdylib_path, out_dir.join("disguised.o")).unwrap();
	let err = two_phase::audit_static_build_scripts(&audited_built, Some(&lock_good)).unwrap_err();
	assert!(err.contains("ELF"), "disguised .o must fail closed: {err}");
	fs::remove_file(out_dir.join("disguised.o")).unwrap();

	// Clean again -> allowed again.
	two_phase::audit_static_build_scripts(&audited_built, Some(&lock_good))
		.expect("clean audited directory passes again after removing loadable object");
}

#[test]
fn control_1_bound_loader_proof_origin_runpath_and_companion_binary() {
	use rnx_final::rune_suite::{self, BoundTest, TestArtifact, ToolchainRuntimeInfo};

	let work_dir = SandboxDir::new("rnx-0409-bound-loader-proof");
	let env = base_env();
	let toolchain =
		ToolchainRuntimeInfo::query(Some(rnx_final::toolchain::stable_toolchain()), &env).unwrap();

	// Compile a real cdylib `liborigin_dep.so` in `live_dir`.
	let live_dir = work_dir.path().join("live_dir");
	let bound_dir = work_dir.path().join("bound_snap");
	let bound_deps = bound_dir.join("deps");
	let audited_dir = work_dir.path().join("audited_out");
	fs::create_dir_all(&live_dir).unwrap();
	fs::create_dir_all(&bound_deps).unwrap();
	fs::create_dir_all(&audited_dir).unwrap();

	let lib_src = work_dir.path().join("origin_dep.rs");
	fs::write(
		&lib_src,
		"#[unsafe(no_mangle)] pub extern \"C\" fn helper_val() -> i32 { 7 }\n",
	)
	.unwrap();
	let lib_so = live_dir.join("liborigin_dep.so");
	let st = Command::new("rustc")
		.args([
			rnx_final::toolchain::cargo_arg(),
			"--crate-type=cdylib",
			"-o",
		])
		.arg(&lib_so)
		.arg(&lib_src)
		.env_clear()
		.envs(&env)
		.status()
		.unwrap();
	assert!(st.success());

	// Compile a binary linking `liborigin_dep.so` with `-Wl,-rpath,$ORIGIN`:
	// in `live_dir` next to `liborigin_dep.so`, `ldd` succeeds; once copied to
	// `bound_dir` (without `liborigin_dep.so` in `bound_deps`), `$ORIGIN` no
	// longer finds `liborigin_dep.so`!
	let bin_src = work_dir.path().join("uses_origin.rs");
	fs::write(
		&bin_src,
		"unsafe extern \"C\" { fn helper_val() -> i32; }\nfn main() { assert_eq!(unsafe { helper_val() }, 7); }\n",
	)
	.unwrap();
	let live_bin = live_dir.join("uses_origin");
	let st = Command::new("rustc")
		.args([
			rnx_final::toolchain::cargo_arg(),
			"-L",
			&format!("native={}", live_dir.display()),
			"-l",
			"dylib=origin_dep",
			"-C",
			"link-arg=-Wl,-rpath,$ORIGIN",
			"-o",
		])
		.arg(&live_bin)
		.arg(&bin_src)
		.env_clear()
		.envs(&env)
		.status()
		.unwrap();
	assert!(st.success());

	// Also compile a clean standalone binary (no external dylib).
	let clean_src = work_dir.path().join("clean_bin.rs");
	fs::write(&clean_src, "fn main() {}\n").unwrap();
	let clean_bin = bound_dir.join("clean_test_exe");
	let st = Command::new("rustc")
		.args([rnx_final::toolchain::cargo_arg(), "-o"])
		.arg(&clean_bin)
		.arg(&clean_src)
		.env_clear()
		.envs(&env)
		.status()
		.unwrap();
	assert!(st.success());

	let bound_origin_exe = bound_dir.join("test-0-uses_origin");
	fs::copy(&live_bin, &bound_origin_exe).unwrap();

	let mk_bound = |exe: PathBuf,
	                bins: BTreeMap<String, (PathBuf, String)>,
	                orig_bins: BTreeMap<String, (PathBuf, String)>| BoundTest {
		original: TestArtifact {
			executable: exe.clone(),
			sha256: digest(&exe).unwrap(),
			manifest_path: work_dir.path().join("Cargo.toml"),
			package_dir: work_dir.path().to_path_buf(),
			package_name: "p".into(),
			package_version: "0.1.0".into(),
			target_name: "p".into(),
			target_kind: vec!["lib".into()],
			features: vec![],
		},
		sha256: digest(&exe).unwrap(),
		bound_exe: exe,
		bound_bins: bins,
		original_bins: orig_bins,
		bound_libs: BTreeMap::new(),
		bound_deps_dir: bound_deps.clone(),
		snapshot_dir: bound_dir.clone(),
		copied_bytes: 0,
		target_dir: work_dir.path().to_path_buf(),
		profile_dir: work_dir.path().to_path_buf(),
	};

	// 1. Bound test executable whose `$ORIGIN` RUNPATH broke after copying -> caught!
	let bt_broken_origin = mk_bound(bound_origin_exe.clone(), BTreeMap::new(), BTreeMap::new());
	let err = two_phase::verify_bound_detached_runtime(
		&[bt_broken_origin],
		std::slice::from_ref(&audited_dir),
		&env,
		&toolchain,
		&BTreeMap::new(),
		&[],
	)
	.unwrap_err();
	assert!(
		err.contains("missing shared library") || err.contains("not found"),
		"broken $ORIGIN RUNPATH after bind copy must force fallback, got: {err}"
	);

	// 2. Clean bound test executable paired with a companion `CARGO_BIN_EXE_*`
	//    binary that needs an un-copied library -> caught on companion binary!
	let mut companion_bins = BTreeMap::new();
	companion_bins.insert(
		"helper-cli".into(),
		(bound_origin_exe.clone(), digest(&bound_origin_exe).unwrap()),
	);
	let mut orig_companion_bins = BTreeMap::new();
	orig_companion_bins.insert(
		"helper-cli".into(),
		(live_bin.clone(), digest(&live_bin).unwrap()),
	);
	let bt_broken_companion = mk_bound(
		clean_bin.clone(),
		companion_bins.clone(),
		orig_companion_bins,
	);
	let err = two_phase::verify_bound_detached_runtime(
		&[bt_broken_companion],
		std::slice::from_ref(&audited_dir),
		&env,
		&toolchain,
		&BTreeMap::new(),
		&[],
	)
	.unwrap_err();
	assert!(
		err.contains("missing shared library") || err.contains("not found"),
		"broken companion CARGO_BIN_EXE_* binary must force fallback, got: {err}"
	);

	// 2B. Companion in `bound_bins` without a live Cargo path in `original_bins` -> caught!
	let bt_missing_live = mk_bound(clean_bin.clone(), companion_bins, BTreeMap::new());
	let err = two_phase::verify_bound_detached_runtime(
		&[bt_missing_live],
		std::slice::from_ref(&audited_dir),
		&env,
		&toolchain,
		&BTreeMap::new(),
		&[],
	)
	.unwrap_err();
	assert!(
		err.contains("missing live Cargo path"),
		"companion without live Cargo path must force fallback, got: {err}"
	);

	// 3. `$ORIGIN` expanding into `audited_dir` (e.g. `-Wl,-rpath,$ORIGIN/../audited_out`)
	//    -> caught by `readelf` `$ORIGIN` expansion even if the library is copied!
	let rpath_bin = bound_dir.join("test-rpath-audited");
	let st = Command::new("rustc")
		.args([
			rnx_final::toolchain::cargo_arg(),
			"-C",
			"link-arg=-Wl,-rpath,$ORIGIN/../audited_out",
			"-o",
		])
		.arg(&rpath_bin)
		.arg(&clean_src)
		.env_clear()
		.envs(&env)
		.status()
		.unwrap();
	assert!(st.success());
	let bt_rpath = mk_bound(rpath_bin, BTreeMap::new(), BTreeMap::new());
	let err = two_phase::verify_bound_detached_runtime(
		&[bt_rpath],
		&[fs::canonicalize(&audited_dir).unwrap()],
		&env,
		&toolchain,
		&BTreeMap::new(),
		&[],
	)
	.unwrap_err();
	assert!(
		err.contains("RPATH/RUNPATH resolving into audited build dir"),
		"$ORIGIN-expanded RUNPATH into audited dir must force fallback, got: {err}"
	);

	// 3B. Bare cwd-relative RUNPATH (`-Wl,-rpath,relative_lib`) and empty
	//     RUNPATH component (`-Wl,-rpath,:/usr/lib`) on real ELF binaries -> fail closed!
	let rel_rpath_bin = bound_dir.join("test-rpath-relative");
	let st = Command::new("rustc")
		.args([
			rnx_final::toolchain::cargo_arg(),
			"-C",
			"link-arg=-Wl,-rpath,relative_lib",
			"-o",
		])
		.arg(&rel_rpath_bin)
		.arg(&clean_src)
		.env_clear()
		.envs(&env)
		.status()
		.unwrap();
	assert!(st.success());
	let bt_rel = mk_bound(rel_rpath_bin, BTreeMap::new(), BTreeMap::new());
	let err = two_phase::verify_bound_detached_runtime(
		&[bt_rel],
		&[fs::canonicalize(&audited_dir).unwrap()],
		&env,
		&toolchain,
		&BTreeMap::new(),
		&[],
	)
	.unwrap_err();
	assert!(
		err.contains("cwd-relative RPATH/RUNPATH"),
		"bare cwd-relative RUNPATH must force fallback, got: {err}"
	);

	let empty_rpath_bin = bound_dir.join("test-rpath-empty-slot");
	let st = Command::new("rustc")
		.args([
			rnx_final::toolchain::cargo_arg(),
			"-C",
			"link-arg=-Wl,-rpath,:/usr/lib",
			"-o",
		])
		.arg(&empty_rpath_bin)
		.arg(&clean_src)
		.env_clear()
		.envs(&env)
		.status()
		.unwrap();
	assert!(st.success());
	let bt_empty = mk_bound(empty_rpath_bin, BTreeMap::new(), BTreeMap::new());
	let err = two_phase::verify_bound_detached_runtime(
		&[bt_empty],
		&[fs::canonicalize(&audited_dir).unwrap()],
		&env,
		&toolchain,
		&BTreeMap::new(),
		&[],
	)
	.unwrap_err();
	assert!(
		err.contains("empty (cwd-relative)"),
		"empty RUNPATH component must force fallback, got: {err}"
	);

	// 4. Real Cargo fixture with a compile-time `env!("CARGO_BIN_EXE_helper_cli")`
	//    companion whose `$ORIGIN` resolves differently at the live Cargo path
	//    vs. the bound snapshot copy:
	//    - `helper_cli` has `RUNPATH = $ORIGIN/../audited_out`.
	//    - At `<snap_dir>/bin-helper_cli`, `$ORIGIN/../audited_out` points OUTSIDE
	//      `<target_dir>/audited_out` (would pass if only bound copies were checked).
	//    - At `<target_dir>/debug/helper_cli` (the compile-time `env!` path that
	//      the integration test actually launches!), `$ORIGIN/../audited_out`
	//      resolves DIRECTLY into `<target_dir>/audited_out` -> CAUGHT!
	let pkg_root = work_dir.path().join("env_companion_pkg");
	fs::create_dir_all(pkg_root.join("src/bin")).unwrap();
	fs::create_dir_all(pkg_root.join("tests")).unwrap();
	fs::write(
		pkg_root.join("Cargo.toml"),
		"[package]\nname = \"env_companion_pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
	)
	.unwrap();
	fs::write(
		pkg_root.join("build.rs"),
		"fn main() {\n\tprintln!(\"cargo:rustc-link-arg-bin=helper_cli=-Wl,-rpath,$ORIGIN/../audited_out\");\n}\n",
	)
	.unwrap();
	fs::write(
		pkg_root.join("src/bin/helper_cli.rs"),
		"fn main() { println!(\"ok\"); }\n",
	)
	.unwrap();
	fs::write(
		pkg_root.join("tests/launch_env.rs"),
		"#[test]\nfn launches_baked_companion() {\n\tlet st = std::process::Command::new(env!(\"CARGO_BIN_EXE_helper_cli\")).status().unwrap();\n\tassert!(st.success());\n}\n",
	)
	.unwrap();
	let pkg_target = pkg_root.join("target");
	let pkg_audited = pkg_target.join("audited_out");
	fs::create_dir_all(&pkg_audited).unwrap();
	let cargo_cmd = vec![
		"cargo".to_owned(),
		rnx_final::toolchain::cargo_arg().to_owned(),
		"test".to_owned(),
		"--manifest-path".to_owned(),
		pkg_root.join("Cargo.toml").to_string_lossy().into_owned(),
		"--test".to_owned(),
		"launch_env".to_owned(),
	];
	let parsed_env_pkg = rune_suite::ParsedTestCommand::parse(&cargo_cmd).unwrap();
	let build_out = Command::new("cargo")
		.args(&parsed_env_pkg.build_command[1..])
		.current_dir(&pkg_root)
		.env_clear()
		.envs(&env)
		.env("CARGO_TARGET_DIR", &pkg_target)
		.output()
		.unwrap();
	assert!(
		build_out.status.success(),
		"fixture cargo test --no-run failed: {}",
		String::from_utf8_lossy(&build_out.stderr)
	);
	let built_env_pkg = rune_suite::parse_test_artifacts(
		&String::from_utf8_lossy(&build_out.stdout),
		&parsed_env_pkg,
		Some(&pkg_target),
	)
	.unwrap();
	let sep_snap = work_dir.path().join("separate_snap_root/snap");
	fs::create_dir_all(&sep_snap).unwrap();
	let (bound_env_pkg, _) = rune_suite::bind_artifacts(
		&built_env_pkg,
		&sep_snap,
		&pkg_target,
		&pkg_target.join("debug"),
	)
	.unwrap();
	assert!(
		bound_env_pkg[0].original_bins.contains_key("helper_cli"),
		"bind_artifacts must preserve live Cargo companion path in original_bins"
	);
	// Sanity check: checking ONLY the bound copy (with live path replaced by clean_bin)
	// would NOT see `<target_dir>/audited_out` because `$ORIGIN/../audited_out` from
	// `separate_snap_root/snap` resolves to `separate_snap_root/audited_out`!
	let mut bound_only_probe = bound_env_pkg.clone();
	bound_only_probe[0].original_bins.insert(
		"helper_cli".into(),
		(clean_bin.clone(), digest(&clean_bin).unwrap()),
	);
	two_phase::verify_bound_detached_runtime(
		&bound_only_probe,
		&[fs::canonicalize(&pkg_audited).unwrap()],
		&env,
		&toolchain,
		&BTreeMap::new(),
		&[],
	)
	.expect(
		"at separate snapshot location alone, $ORIGIN/../audited_out resolves outside pkg_audited",
	);

	// With the real `original_bins` live Cargo path probed, `$ORIGIN/../audited_out`
	// resolves into `<target_dir>/audited_out` -> caught and forced to fallback!
	let err = two_phase::verify_bound_detached_runtime(
		&bound_env_pkg,
		&[fs::canonicalize(&pkg_audited).unwrap()],
		&env,
		&toolchain,
		&BTreeMap::new(),
		&[],
	)
	.unwrap_err();
	assert!(
		err.contains("RPATH/RUNPATH resolving into audited build dir")
			&& err.contains("helper_cli"),
		"live Cargo env!(CARGO_BIN_EXE_*) companion whose $ORIGIN enters audited_out must force fallback, got: {err}"
	);

	// 5. Missing launch cwd (`bt.original.package_dir`) fails closed!
	let mut bt_missing_cwd = mk_bound(clean_bin.clone(), BTreeMap::new(), BTreeMap::new());
	bt_missing_cwd.original.package_dir = work_dir.path().join("nonexistent_package_dir");
	let err = two_phase::verify_bound_detached_runtime(
		&[bt_missing_cwd],
		&[fs::canonicalize(&audited_dir).unwrap()],
		&env,
		&toolchain,
		&BTreeMap::new(),
		&[],
	)
	.unwrap_err();
	assert!(
		err.contains("launch cwd does not exist"),
		"missing launch cwd must force fallback, got: {err}"
	);

	// 6. Clean bound test executable -> passes!
	let bt_clean = mk_bound(clean_bin, BTreeMap::new(), BTreeMap::new());
	two_phase::verify_bound_detached_runtime(
		&[bt_clean],
		&[fs::canonicalize(&audited_dir).unwrap()],
		&env,
		&toolchain,
		&BTreeMap::new(),
		&[],
	)
	.expect("clean bound test executable should pass detached loader proof");
}

#[test]
fn control_4_comparable_d6_cohorts_and_interval_bound_root_lane_gaps() {
	use rnx_final::schedule::{PhaseInterval, RunInterval, StageTrace, TwoPhaseTrace, Wait};

	// Part A: Mixed-blocker fixture — a root writer (`root-and-jupyter`) that
	// needs BOTH `target/debug` AND `jupyter/target/debug` while a different
	// run (`project-suite`) is queued on tokens (`10..21`) and `jupyter-holder`
	// holds the jupyter lane until `15.0`.
	//   [10.0, 15.0] -> blocked by `jupyter-holder` (`lanes`), NOT `queued_run_tokens` -> `no_ready_writer` = 5.0
	//   [15.0, 19.0] -> eligible and blocked by `project-suite` (`queued_run_tokens`, nested_borrow=true) -> 4.0
	//   [19.0, 20.5] -> `project-suite` acquired tokens at 19.0; stale wait STOPS at 19.0 -> `handoff` = 1.5
	let root_lane = "target/debug";
	let jup_lane = "jupyter/target/debug";
	let mixed_stages = vec![
		StageTrace {
			name: "inventory".into(),
			state: "passed".into(),
			ready: Some(0.0),
			waits: vec![],
			debug_lane_released: None,
			started: Some(0.0),
			ended: Some(14.0),
			cpu_user_seconds: None,
			cpu_system_seconds: None,
			children: vec![],
			two_phase: Some(TwoPhaseTrace {
				declared_weight: 4,
				early_lane_release: true,
				lane_released: Some(10.0),
				build: Some(PhaseInterval {
					started: 0.0,
					ended: 9.5,
					weight: 1,
				}),
				bind: Some(PhaseInterval {
					started: 9.5,
					ended: 10.0,
					weight: 1,
				}),
				run: Some(RunInterval {
					queued: 10.0,
					queued_weight: 0,
					acquired: 10.5,
					started: 10.5,
					ended: 14.0,
					weight: 4,
				}),
				doc_test: None,
				fallback: None,
				fallback_reason: None,
				failed_phase: None,
			}),
		},
		StageTrace {
			name: "jupyter-holder".into(),
			state: "passed".into(),
			ready: Some(0.0),
			waits: vec![],
			debug_lane_released: None,
			started: Some(0.0),
			ended: Some(15.0),
			cpu_user_seconds: None,
			cpu_system_seconds: None,
			children: vec![],
			two_phase: None,
		},
		StageTrace {
			name: "project-suite".into(),
			state: "passed".into(),
			ready: Some(0.0),
			waits: vec![],
			debug_lane_released: None,
			started: Some(0.0),
			ended: Some(22.0),
			cpu_user_seconds: None,
			cpu_system_seconds: None,
			children: vec![],
			two_phase: Some(TwoPhaseTrace {
				declared_weight: 4,
				early_lane_release: true,
				lane_released: Some(9.0),
				build: Some(PhaseInterval {
					started: 0.0,
					ended: 8.5,
					weight: 1,
				}),
				bind: Some(PhaseInterval {
					started: 8.5,
					ended: 9.0,
					weight: 1,
				}),
				run: Some(RunInterval {
					queued: 9.0,
					queued_weight: 0,
					acquired: 19.0,
					started: 19.0,
					ended: 22.0,
					weight: 4,
				}),
				doc_test: None,
				fallback: None,
				fallback_reason: None,
				failed_phase: None,
			}),
		},
		StageTrace {
			name: "root-and-jupyter".into(),
			state: "passed".into(),
			ready: Some(15.0),
			waits: vec![
				Wait {
					at: 0.0,
					gate: "lanes".into(),
					behind: vec!["inventory".into()],
					evidence: Value::Null,
				},
				// At t=10.0, `inventory` released `target/debug` while `project-suite`
				// is queued on tokens, but `jupyter-holder` still blocks `jupyter/target/debug`.
				Wait {
					at: 10.0,
					gate: "lanes".into(),
					behind: vec!["jupyter-holder".into()],
					evidence: Value::Null,
				},
				// At t=15.0, `jupyter-holder` ended -> `root-and-jupyter` is now eligible
				// and blocked by `project-suite`'s queued run.
				Wait {
					at: 15.0,
					gate: "queued".into(),
					behind: vec!["project-suite".into()],
					evidence: json!({
						"reason": "queued_run_tokens",
						"weight": 4,
						"owned_held": 10,
						"pool_width": 14,
						"available": 1,
						"nested_borrow": true,
					}),
				},
			],
			debug_lane_released: None,
			started: Some(20.5),
			ended: Some(30.0),
			cpu_user_seconds: None,
			cpu_system_seconds: None,
			children: vec![],
			two_phase: None,
		},
		StageTrace {
			name: "root-tests".into(),
			state: "passed".into(),
			ready: Some(30.0),
			waits: vec![],
			debug_lane_released: None,
			started: Some(30.0),
			ended: Some(197.39),
			cpu_user_seconds: None,
			cpu_system_seconds: None,
			children: vec![],
			two_phase: None,
		},
	];
	let mixed_plan = vec![
		[root_lane.to_string()].into(),
		[jup_lane.to_string()].into(),
		["tools/project/target/debug".to_string()].into(),
		[root_lane.to_string(), jup_lane.to_string()].into(),
		[root_lane.to_string()].into(),
	];
	let mixed_weights = vec![4, 1, 4, 1, 4];

	let m = two_phase::compute_schedule_metrics(
		&mixed_stages,
		&mixed_plan,
		&mixed_weights,
		Some(root_lane),
	);
	assert_eq!(
		m.excess_reservation.two_phase_compile_excess_token_seconds,
		0.0
	);
	assert!(
		(m.excess_reservation
			.single_phase_whole_stage_bound_token_seconds
			- 502.17)
			.abs()
			< 0.02,
		"root-tests whole-stage bound should be ~502.17, got {}",
		m.excess_reservation
			.single_phase_whole_stage_bound_token_seconds
	);
	assert_eq!(
		m.excess_reservation
			.baseline_0408_single_phase_whole_stage_bound_token_seconds,
		2030.2
	);

	let rl = m.root_debug_lane.as_ref().unwrap();
	let g = &rl.idle_gaps;
	assert!(
		(g.no_ready_writer - 5.0).abs() < 1e-6,
		"jupyter-lane ineligibility [10..15] must credit no_ready_writer=5.0, got {g:?}"
	);
	assert!(
		(g.queued_run_tokens_nested_borrow - 4.0).abs() < 1e-6,
		"only eligible interval [15..19] before project-suite.acquired=19.0 may credit queued_run_tokens_nested_borrow=4.0, got {g:?}"
	);
	assert!(
		(g.handoff - 1.5).abs() < 1e-6,
		"stale queued_run_tokens wait must stop at acquired=19.0, crediting [19..20.5] to handoff=1.5, got {g:?}"
	);
	let sum = g.no_ready_writer
		+ g.producer
		+ g.barrier
		+ g.queued_run_tokens_nested_borrow
		+ g.queued_run_tokens_owned
		+ g.tokens_owned
		+ g.tokens_nested_borrow
		+ g.handoff;
	assert!(
		(sum - rl.idle_gap_seconds).abs() < 1e-6,
		"sum={sum} idle={}",
		rl.idle_gap_seconds
	);

	// Part B: Live controller check — verify `controller.rs` records `lanes`
	// (NOT `queued_run_tokens`) on an ineligible pending stage (`root-and-jupyter`)
	// blocked on a second lane while another run (`column-host`) is queued on tokens.
	let work_dir = SandboxDir::new("rnx-0409-c4-mixed-blocker-live");
	let root = work_dir.path().join("repo");
	write_cargo_fixture(
		&root,
		"#[test] fn fast_ok() { assert_eq!(1 + 1, 2); }\n",
		None,
	);
	let cmd = cargo_test_cmd(&["--lib"]);
	let out = work_dir.path().join("out");

	let refused = Arc::new(std::sync::atomic::AtomicBool::new(false));
	let refused_cb = Arc::clone(&refused);
	let refused_in_stage = Arc::clone(&refused);
	let build_done = Arc::new(std::sync::atomic::AtomicBool::new(false));
	let build_done_cb = Arc::clone(&build_done);
	let build_done_stage = Arc::clone(&build_done);

	let mut hooks = FixtureHooks::new(vec![
		("jupyter-holder".into(), vec!["fake-jup".into()]),
		("column-host".into(), cmd),
		("root-and-jupyter".into(), vec!["fake-mixed".into()]),
	]);
	hooks
		.lanes
		.insert("jupyter-holder".into(), ["lane-jup".into()].into());
	hooks
		.lanes
		.insert("column-host".into(), ["lane-root".into()].into());
	hooks.lanes.insert(
		"root-and-jupyter".into(),
		["lane-root".into(), "lane-jup".into()].into(),
	);
	hooks.weights.insert("jupyter-holder".into(), 1);
	hooks.weights.insert("column-host".into(), 4);
	hooks.weights.insert("root-and-jupyter".into(), 1);
	hooks.on_token_refusal = Some(Arc::new(move || {
		if build_done_cb.load(std::sync::atomic::Ordering::SeqCst) {
			refused_cb.store(true, std::sync::atomic::Ordering::SeqCst);
		}
	}));
	hooks.fake_stage = Some(Arc::new(move |call| {
		if call.name == "jupyter-holder" {
			// Hold `lane-jup` AND borrow 3 nested tokens out of 5 so `column-host`
			// builds, releases `lane-root`, queues its wt=4 run, and is refused
			// tokens while `jupyter-holder` STILL holds `lane-jup`!
			let flags = call.environment.get("MAKEFLAGS").map(String::as_str);
			let client = Client::from_environment(flags, None)?.expect("inherited jobserver");
			let permit = client.acquire(3)?;
			let start = Instant::now();
			while start.elapsed() < Duration::from_secs(10) {
				if call
					.directory
					.parent()
					.unwrap()
					.join("column-host-child/discovery.log")
					.is_file()
				{
					build_done_stage.store(true, std::sync::atomic::Ordering::SeqCst);
				}
				if refused_in_stage.load(std::sync::atomic::Ordering::SeqCst) {
					break;
				}
				std::thread::sleep(Duration::from_millis(10));
			}
			std::thread::sleep(Duration::from_millis(60));
			permit.release()?;
			return fake_done(call, 0, Duration::ZERO);
		}
		fake_done(call, 0, Duration::from_millis(10))
	}));
	let (res, sched) = run_fixture_controller(&root, &out, Arc::new(hooks), 5);
	assert_eq!(res["status"], "PASS", "{res}");
	let mixed = sched
		.stages
		.iter()
		.find(|s| s.name == "root-and-jupyter")
		.unwrap();
	let saw_jup_lane_wait = mixed
		.waits
		.iter()
		.any(|w| w.gate == "lanes" && w.behind == ["jupyter-holder"]);
	assert!(
		saw_jup_lane_wait,
		"expected root-and-jupyter to record actual lanes wait behind jupyter-holder during queued-run block, got {:?}",
		mixed.waits
	);
	let jup_end = sched
		.stages
		.iter()
		.find(|s| s.name == "jupyter-holder")
		.unwrap()
		.ended
		.unwrap();
	assert!(
		mixed.ready.unwrap() >= jup_end - 1e-3,
		"root-and-jupyter must not be marked ready before jupyter-holder ended"
	);
	for w in &mixed.waits {
		if w.gate == "queued" && w.evidence.get("reason") == Some(&json!("queued_run_tokens")) {
			assert!(
				w.at >= mixed.ready.unwrap() - 1e-6,
				"queued_run_tokens wait recorded before readiness: {w:?} vs ready={:?}",
				mixed.ready
			);
		}
	}
}
