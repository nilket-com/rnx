//! Verification that a live final computes commit-derived selection once
//! while rechecking mutable run-time invariants between stages and at
//! finalization.
mod common;
use anyhow::Result;
use rnx_final::child::{self, Done};
use rnx_final::controller::{self, Hooks, Settings, StageCall};
use rnx_final::evidence;
use rnx_final::failure::Environment;
use rnx_final::pyjson;
use rnx_final::receipt::{atomic_json, digest, invocation_id};
use rnx_final::scheduler::{Resources, Targets};
use rnx_final::selection;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

const ARCHIVE_LOG_ENV: &str = "RNX_TEST_GIT_ARCHIVE_LOG";

struct SandboxDir(PathBuf);

impl SandboxDir {
	fn new(prefix: &str) -> Self {
		let path = std::env::temp_dir().join(format!("{prefix}-{}", invocation_id()));
		std::fs::create_dir(&path).unwrap();
		Self(path.canonicalize().unwrap())
	}
}

impl Drop for SandboxDir {
	fn drop(&mut self) {
		let _ = std::fs::remove_dir_all(&self.0);
	}
}

struct Fixture {
	dir: SandboxDir,
	baseline: String,
	candidate: String,
}

impl Fixture {
	fn new() -> Self {
		let dir = SandboxDir::new("rnx-final-recheck");
		let mut fixture = Self {
			dir,
			baseline: String::new(),
			candidate: String::new(),
		};
		fixture.git(&["init", "-q"]);
		fixture.write(".gitignore", "runs/\ntarget/\n");
		fixture.write(
			"demos/polars/Cargo.toml",
			"[package]\nname = \"fixture-polars\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
		);
		fixture.write("demos/polars/src/lib.rs", "pub fn marker() -> u32 { 1 }\n");
		fixture.commit("baseline");
		fixture.write("plans/adr/9999.md", "plan\n");
		fixture.commit("plan: adr 9999 recheck");
		fixture.write("demos/polars/src/lib.rs", "pub fn marker() -> u32 { 2 }\n");
		fixture.commit("impl: adr 9999 recheck");
		fixture.baseline = fixture.git(&["rev-parse", "HEAD"]);
		fixture.write(
			"demos/polars/Cargo.toml",
			"[package]\nname = \"fixture-polars\"\nversion = \"0.1.1\"\nedition = \"2024\"\n",
		);
		fixture.commit("fix: bump fixture polars package version");
		fixture.candidate = fixture.git(&["rev-parse", "HEAD"]);
		fixture
	}

	fn root(&self) -> &Path {
		&self.dir.0
	}

	fn git(&self, args: &[&str]) -> String {
		let output = std::process::Command::new("git")
			.arg("-C")
			.arg(self.root())
			.args([
				"-c",
				"user.name=Test",
				"-c",
				"user.email=test@example.invalid",
				"-c",
				"commit.gpgSign=false",
			])
			.args(args)
			.output()
			.unwrap();
		assert!(
			output.status.success(),
			"git {args:?}: {}",
			String::from_utf8_lossy(&output.stderr)
		);
		String::from_utf8(output.stdout).unwrap().trim().to_owned()
	}

	fn write(&self, rel: &str, text: &str) {
		let path = self.root().join(rel);
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(path, text).unwrap();
	}

	fn commit(&self, subject: &str) {
		self.git(&["add", "-A"]);
		self.git(&["commit", "-qm", subject]);
	}

	fn env(&self) -> BTreeMap<String, String> {
		std::env::vars().collect()
	}
}

type FirstStageMutation = Box<dyn Fn(&Path, &Path) + Send + Sync>;

struct ControlledHooks {
	root: PathBuf,
	out: PathBuf,
	serial: bool,
	mutated: AtomicBool,
	on_first_stage: Option<FirstStageMutation>,
}

impl Hooks for ControlledHooks {
	fn disk_check(&self, _: &Path, _: &Path, _: &Environment) -> Result<()> {
		Ok(())
	}

	fn disk_free(&self, _: &Path) -> Result<u64> {
		Ok(common::AMPLE_DISK_BYTES)
	}

	fn tools_identity(&self, _: &Settings) -> Result<Value> {
		Ok(json!({}))
	}

	fn resources(&self, name: &str, _: &[String], _: &Path, _: &Targets) -> Result<Resources> {
		let lane = if self.serial { "serial" } else { name };
		Ok([lane.to_owned()].into())
	}

	fn weight(&self, _: &str, _: &[String], _: &Path) -> Result<usize> {
		Ok(1)
	}

	fn stage(&self, call: &StageCall) -> Option<Result<Done>> {
		Some((|| {
			std::fs::create_dir(&call.directory)?;
			let receipt = call.directory.join("RESULT.json");
			let mut value = common::stage_receipt(true, 0, json!([]), json!({}));
			value["command"] = json!(call.command);
			value["context"]["command"] = json!(call.command);
			value["context"]["candidate"] = json!(child::head(&self.root));
			value["context"]["source"] = json!(child::source(&self.root)?);
			if selection::requires_producer(&call.name) {
				let result_dir = call.directory.join("out");
				std::fs::create_dir(&result_dir)?;
				let semantic = result_dir.join("RESULT.json");
				atomic_json(&semantic, &json!({"status": "PASS"}))?;
				value["context"]["kind"] = json!("producer");
				value["context"]["result_directory"] = json!(result_dir.to_string_lossy());
				atomic_json(&call.directory.join("CONTEXT.json"), &value["context"])?;
				let binding = json!({
					"schema": 1,
					"context": pyjson::identity(&value["context"])?,
					"invocation": value["context"]["invocation"],
					"source": value["context"]["source"],
					"status": "PASS",
					"receipt": semantic.to_string_lossy(),
					"sha256": digest(&semantic)?,
				});
				atomic_json(&call.directory.join("CHILD.json"), &binding)?;
				value["producer"] = binding;
			}
			atomic_json(&receipt, &value)?;
			if let Some(mutate) = &self.on_first_stage
				&& !self.mutated.swap(true, Ordering::SeqCst)
			{
				mutate(&self.root, &self.out);
			}
			Ok(Done {
				returncode: 0,
				validation: json!({"path": receipt, "sha256": digest(&receipt)?}),
				declared_output: None,
				cpu_user_seconds: None,
				cpu_system_seconds: None,
			})
		})())
	}
}

struct PolicyDirHooks {
	inner: ControlledHooks,
	policy_dir: PathBuf,
}

impl Hooks for PolicyDirHooks {
	fn disk_check(&self, root: &Path, out: &Path, env: &Environment) -> Result<()> {
		self.inner.disk_check(root, out, env)
	}

	fn disk_free(&self, path: &Path) -> Result<u64> {
		self.inner.disk_free(path)
	}

	fn check_selection(
		&self,
		selection_value: &Value,
		root: &Path,
		environment: &Environment,
	) -> Result<()> {
		selection::recheck_selection_at(selection_value, root, true, environment, &self.policy_dir)
	}

	fn tools_identity(&self, settings: &Settings) -> Result<Value> {
		self.inner.tools_identity(settings)
	}

	fn resources(
		&self,
		name: &str,
		command: &[String],
		root: &Path,
		targets: &Targets,
	) -> Result<Resources> {
		self.inner.resources(name, command, root, targets)
	}

	fn weight(&self, name: &str, command: &[String], root: &Path) -> Result<usize> {
		self.inner.weight(name, command, root)
	}

	fn stage(&self, call: &StageCall) -> Option<Result<Done>> {
		self.inner.stage(call)
	}
}

fn find_real_git(path_var: &str) -> PathBuf {
	path_var
		.split(":")
		.map(|dir| Path::new(dir).join("git"))
		.find(|candidate| {
			std::fs::metadata(candidate)
				.is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
		})
		.expect("git executable on PATH")
}

fn shell_quote(text: &str) -> String {
	let quote = "\x27";
	let escaped = "\x27\\\x27\x27";
	format!("{quote}{}{quote}", text.replace(quote, escaped))
}

fn run_controlled(fixture: &Fixture, out: &Path, hooks: Arc<dyn Hooks>, tokens: usize) -> Value {
	controller::run(&Settings {
		root: fixture.root().to_owned(),
		out: out.to_owned(),
		names: None,
		scope: "required".into(),
		fresh: false,
		environment: fixture.env(),
		guardian: PathBuf::from(env!("CARGO_BIN_EXE_rnx-final")),
		started: Instant::now(),
		bootstrap: None,
		unit: None,
		hooks,
		tokens: Some(tokens),
	})
	.unwrap()
}

#[test]
fn cargo_toml_change_runs_graph_exactly_twice() {
	let Some(log_path) = std::env::var_os(ARCHIVE_LOG_ENV) else {
		let orig_path = std::env::var("PATH").unwrap_or_default();
		let real_git = find_real_git(&orig_path);
		let wrapper_dir = SandboxDir::new("rnx-final-git-shim");
		let log_path = wrapper_dir.0.join("archive.log");
		let git_wrapper = wrapper_dir.0.join("git");
		let script = format!(
			"#!/bin/sh\nfor arg in \"$@\"; do\n\tif [ \"$arg\" = \"archive\" ]; then\n\t\tprintf \x27%s\\n\x27 \"$*\" >> \"${ARCHIVE_LOG_ENV}\"\n\t\tbreak\n\tfi\ndone\nexec {} \"$@\"\n",
			shell_quote(&real_git.to_string_lossy())
		);
		// A process of its own writes the program. If this one held it open
		// for writing, a child that another test forks could inherit the
		// descriptor, and the start would fail with "Text file busy".
		let text = wrapper_dir.0.join("git.sh");
		std::fs::write(&text, script).unwrap();
		let installed = std::process::Command::new("install")
			.args(["-m", "755"])
			.args([&text, &git_wrapper])
			.status()
			.unwrap();
		assert!(installed.success());

		let shimmed_path = format!("{}:{}", wrapper_dir.0.display(), orig_path);
		let output = std::process::Command::new(std::env::current_exe().unwrap())
			.env("PATH", shimmed_path)
			.env(ARCHIVE_LOG_ENV, &log_path)
			.args([
				"--exact",
				"cargo_toml_change_runs_graph_exactly_twice",
				"--test-threads=1",
				"--nocapture",
			])
			.output()
			.unwrap();
		assert!(
			output.status.success(),
			"child test failed:\nstdout:\n{}\nstderr:\n{}",
			String::from_utf8_lossy(&output.stdout),
			String::from_utf8_lossy(&output.stderr)
		);
		return;
	};

	let fixture = Fixture::new();
	let out = fixture.root().join("runs/final");
	let hooks = Arc::new(ControlledHooks {
		root: fixture.root().to_owned(),
		out: out.clone(),
		serial: false,
		mutated: AtomicBool::new(false),
		on_first_stage: None,
	});
	let result = run_controlled(&fixture, &out, hooks, 2);
	assert_eq!(result["status"], "PASS", "{result}");
	assert_eq!(result["publication_eligible"], true);
	let checks = result["checks"].as_array().unwrap();
	assert!(
		checks.len() >= 4,
		"expected multi-stage selection for Cargo.toml change, got {checks:?}"
	);
	evidence::revalidate(&out).unwrap();

	let logged = std::fs::read_to_string(log_path).unwrap_or_default();
	let lines: Vec<&str> = logged.lines().filter(|line| !line.is_empty()).collect();
	assert_eq!(
		lines.len(),
		2,
		"expected exactly 2 git archive calls (baseline + candidate), got {}:\n{logged}",
		lines.len()
	);
	assert!(
		lines[0].contains(&fixture.baseline),
		"first archive call should be baseline {}: {}",
		fixture.baseline,
		lines[0]
	);
	assert!(
		lines[1].contains(&fixture.candidate),
		"second archive call should be candidate {}: {}",
		fixture.candidate,
		lines[1]
	);
}

fn copy_policy_dir(dst: &Path) {
	let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
	std::fs::create_dir_all(dst).unwrap();
	for entry in std::fs::read_dir(&src).unwrap() {
		let entry = entry.unwrap();
		if entry.file_type().unwrap().is_file() {
			std::fs::copy(entry.path(), dst.join(entry.file_name())).unwrap();
		}
	}
}

#[test]
fn between_stage_mutations_are_refused() {
	// 1. Moving HEAD mid-run is refused immediately after the first stage.
	{
		let fixture = Fixture::new();
		let out = fixture.root().join("runs/head-moved");
		let hooks = Arc::new(ControlledHooks {
			root: fixture.root().to_owned(),
			out: out.clone(),
			serial: true,
			mutated: AtomicBool::new(false),
			on_first_stage: Some(Box::new(|root, _| {
				std::fs::write(root.join("README.md"), "extra commit\n").unwrap();
				for args in [
					&["add", "-A"][..],
					&["commit", "-qm", "fix: advance head mid-run"][..],
				] {
					let status = std::process::Command::new("git")
						.arg("-C")
						.arg(root)
						.args([
							"-c",
							"user.name=Test",
							"-c",
							"user.email=test@example.invalid",
							"-c",
							"commit.gpgSign=false",
						])
						.args(args)
						.status()
						.unwrap();
					assert!(status.success(), "git {args:?}");
				}
			})),
		});
		let result = run_controlled(&fixture, &out, hooks, 1);
		assert_eq!(result["status"], "FAIL", "{result}");
		assert_eq!(result["checks"].as_array().unwrap().len(), 1, "{result}");
		assert!(
			result["error"]
				.as_str()
				.unwrap_or_default()
				.contains("selection is not for checkout candidate"),
			"{result}"
		);
	}

	// 2. Modifying a tracked file mid-run is refused immediately after the first stage.
	{
		let fixture = Fixture::new();
		let out = fixture.root().join("runs/tracked-dirty");
		let hooks = Arc::new(ControlledHooks {
			root: fixture.root().to_owned(),
			out: out.clone(),
			serial: true,
			mutated: AtomicBool::new(false),
			on_first_stage: Some(Box::new(|root, _| {
				std::fs::write(
					root.join("demos/polars/src/lib.rs"),
					"pub fn marker() -> u32 { 3 }\n",
				)
				.unwrap();
			})),
		});
		let result = run_controlled(&fixture, &out, hooks, 1);
		assert_eq!(result["status"], "FAIL", "{result}");
		assert_eq!(result["checks"].as_array().unwrap().len(), 1, "{result}");
		assert!(
			result["error"]
				.as_str()
				.unwrap_or_default()
				.contains("clean implementation or fix commit"),
			"{result}"
		);
	}

	// 3. Adding an untracked file mid-run is refused immediately after the first stage.
	{
		let fixture = Fixture::new();
		let out = fixture.root().join("runs/untracked-dirty");
		let hooks = Arc::new(ControlledHooks {
			root: fixture.root().to_owned(),
			out: out.clone(),
			serial: true,
			mutated: AtomicBool::new(false),
			on_first_stage: Some(Box::new(|root, _| {
				std::fs::write(root.join("stray.txt"), "untracked\n").unwrap();
			})),
		});
		let result = run_controlled(&fixture, &out, hooks, 1);
		assert_eq!(result["status"], "FAIL", "{result}");
		assert_eq!(result["checks"].as_array().unwrap().len(), 1, "{result}");
		assert!(
			result["error"]
				.as_str()
				.unwrap_or_default()
				.contains("clean implementation or fix commit"),
			"{result}"
		);
	}

	// 4. Mutating a controller policy source file mid-run is refused immediately.
	{
		let fixture = Fixture::new();
		let policy_copy = SandboxDir::new("rnx-final-policy-copy");
		copy_policy_dir(&policy_copy.0);
		let out = fixture.root().join("runs/policy-mutated");
		let policy_dir_for_hook = policy_copy.0.clone();
		let policy_dir_for_stage = policy_copy.0.clone();
		let hooks = Arc::new(PolicyDirHooks {
			inner: ControlledHooks {
				root: fixture.root().to_owned(),
				out: out.clone(),
				serial: true,
				mutated: AtomicBool::new(false),
				on_first_stage: Some(Box::new(move |_, _| {
					let target = policy_dir_for_stage.join("selection.rs");
					let mut text = std::fs::read_to_string(&target).unwrap();
					text.push_str("\n// mutated\n");
					std::fs::write(&target, text).unwrap();
				})),
			},
			policy_dir: policy_dir_for_hook,
		});
		let result = run_controlled(&fixture, &out, hooks, 1);
		assert_eq!(result["status"], "FAIL", "{result}");
		assert_eq!(result["checks"].as_array().unwrap().len(), 1, "{result}");
		assert!(
			result["error"]
				.as_str()
				.unwrap_or_default()
				.contains("selection, source, policy or required gates changed"),
			"{result}"
		);
	}

	// 5. Tampering with on-disk SELECTION.json mid-run is refused immediately.
	{
		let fixture = Fixture::new();
		let out = fixture.root().join("runs/selection-tampered");
		let hooks = Arc::new(ControlledHooks {
			root: fixture.root().to_owned(),
			out: out.clone(),
			serial: true,
			mutated: AtomicBool::new(false),
			on_first_stage: Some(Box::new(|_, out| {
				let receipt = out.join("SELECTION.json");
				let mut manifest: Value =
					serde_json::from_slice(&std::fs::read(&receipt).unwrap()).unwrap();
				manifest["scope"] = json!("explicit");
				atomic_json(&receipt, &manifest).unwrap();
			})),
		});
		let result = run_controlled(&fixture, &out, hooks, 1);
		assert_eq!(result["status"], "FAIL", "{result}");
		assert_eq!(result["checks"].as_array().unwrap().len(), 1, "{result}");
		assert!(
			result["error"]
				.as_str()
				.unwrap_or_default()
				.contains("selection, source, policy or required gates changed"),
			"{result}"
		);
	}

	// 6. Deleting on-disk SELECTION.json mid-run is refused immediately.
	{
		let fixture = Fixture::new();
		let out = fixture.root().join("runs/selection-deleted");
		let hooks = Arc::new(ControlledHooks {
			root: fixture.root().to_owned(),
			out: out.clone(),
			serial: true,
			mutated: AtomicBool::new(false),
			on_first_stage: Some(Box::new(|_, out| {
				std::fs::remove_file(out.join("SELECTION.json")).unwrap();
			})),
		});
		let result = run_controlled(&fixture, &out, hooks, 1);
		assert_eq!(result["status"], "FAIL", "{result}");
		assert_eq!(result["checks"].as_array().unwrap().len(), 1, "{result}");
		assert!(
			result["error"]
				.as_str()
				.unwrap_or_default()
				.contains("selection, source, policy or required gates changed"),
			"{result}"
		);
	}
}

#[test]
fn standalone_check_selection_still_refuses_forged_manifest() {
	let fixture = Fixture::new();
	let out = fixture.root().join("runs/forged");
	let env = fixture.env();
	let selected =
		selection::select(fixture.root(), &out, None, "HEAD", Some("required"), &env).unwrap();
	selection::check_selection(&selected, fixture.root(), true, &env).unwrap();

	let mut dropped_stage = selected.clone();
	dropped_stage["stages"].as_array_mut().unwrap().pop();
	assert!(selection::check_selection(&dropped_stage, fixture.root(), true, &env).is_err());

	let mut forged_baseline = selected;
	forged_baseline["record"]["baseline"] = json!(fixture.candidate);
	assert!(selection::check_selection(&forged_baseline, fixture.root(), true, &env).is_err());
}

#[test]
fn a_development_run_rejects_source_edited_after_launch() {
	let fixture = Fixture::new();
	let out = fixture.root().join("runs/development-edited");
	let source = fixture.root().join("demos/polars/src/lib.rs");
	std::fs::write(
		&source,
		"pub fn marker() -> u32 { 4 }
",
	)
	.unwrap();
	let hooks = Arc::new(ControlledHooks {
		root: fixture.root().to_owned(),
		out: out.clone(),
		serial: true,
		mutated: AtomicBool::new(false),
		on_first_stage: Some(Box::new(move |_, _| {
			std::fs::write(
				&source,
				"pub fn marker() -> u32 { 5 }
",
			)
			.unwrap();
		})),
	});
	let result = controller::run_development(
		&Settings {
			root: fixture.root().to_owned(),
			out,
			names: Some(vec!["format".into(), "lint-package-no-std".into()]),
			scope: "explicit".into(),
			fresh: false,
			environment: fixture.env(),
			guardian: PathBuf::from(env!("CARGO_BIN_EXE_rnx-final")),
			started: Instant::now(),
			bootstrap: None,
			unit: None,
			hooks,
			tokens: Some(1),
		},
		false,
	)
	.unwrap();
	assert_eq!(result["status"], "FAIL", "{result}");
	assert_eq!(result["checks"].as_array().unwrap().len(), 1, "{result}");
	assert!(
		result["error"]
			.as_str()
			.unwrap_or_default()
			.contains("selection, source, policy or required gates changed"),
		"{result}"
	);
}
