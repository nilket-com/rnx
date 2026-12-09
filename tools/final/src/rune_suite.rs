//! ADR 0407 separated `rune-suite` execution:
//! - Decision 2: build test executables with `--no-run --message-format=json`,
//!   bind the exact artifact and runtime files, and list/run each executable
//!   under Cargo's test runtime contract while Cargo builds the next command
//!   on that target directory. Doc tests remain on Cargo.
//! - Decision 3: per-command leases inside `rune-suite` (`1` slot per Cargo
//!   invocation or shared contract worker, full `--test-threads` width per
//!   test run), whole-token pool acquisition with no partial reservation, and
//!   a full sibling drain barrier before any exclusive contract case.
//! - Decision 5: every child command runs under its own dedicated `guardian`
//!   subreaper so CPU-seconds cover that command and its descendants with no
//!   sibling mixing and no double counting.

use crate::build_targets;
use crate::child::{self, Stopper, discovered, executed, value_error};
use crate::contracts::{self, Call as ContractCall, Process as ContractProcess};
use crate::failure::Environment;
use crate::guardian;
use crate::receipt::{atomic_json, digest, invocation_id};
use crate::schedule::ChildTrace;
use crate::scheduler;
use crate::stage;
use anyhow::{Context as _, Result, bail, ensure};
use job_budget::fifo::{Client, Permit};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Cargo options that consume the following argument token.
const CARGO_VALUE_FLAGS: [&str; 17] = [
	"-p",
	"--package",
	"--manifest-path",
	"--profile",
	"--features",
	"-F",
	"--target",
	"--target-dir",
	"--test",
	"--bin",
	"--example",
	"--bench",
	"--jobs",
	"-j",
	"--config",
	"--color",
	"--message-format",
];

/// Parsed representation of a `cargo [+tc] test ...` command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedTestCommand {
	pub original: Vec<String>,
	pub build_command: Vec<String>,
	pub is_doc: bool,
	pub package: Option<String>,
	pub manifest_path: String,
	pub profile: String,
	pub toolchain: Option<String>,
	pub target_triple: Option<String>,
	pub target_dir_flag: Option<PathBuf>,
	pub lib_only: bool,
	pub selected_tests: Vec<String>,
	pub selected_bins: Vec<String>,
	pub selected_examples: Vec<String>,
	pub selected_benches: Vec<String>,
	pub all_targets: bool,
	pub bins_all: bool,
	pub tests_all: bool,
	pub examples_all: bool,
	pub benches_all: bool,
	pub filters: Vec<String>,
	pub libtest_args: Vec<String>,
	pub test_threads: usize,
	pub has_config_flag: bool,
}

impl ParsedTestCommand {
	pub fn parse(command: &[String]) -> Result<Self> {
		ensure!(
			command
				.first()
				.is_some_and(|p| { Path::new(p).file_name() == Some("cargo".as_ref()) })
				&& scheduler::cargo_verb(command) == "test",
			"not a cargo test command: {command:?}"
		);

		let split = command
			.iter()
			.position(|a| a == "--")
			.unwrap_or(command.len());
		let head = &command[..split];
		let libtest_args: Vec<String> = if split < command.len() {
			command[split + 1..].to_vec()
		} else {
			Vec::new()
		};

		let mut build_command = Vec::with_capacity(head.len() + 2);
		let mut is_doc = false;
		let mut package = None;
		let mut manifest_path = "Cargo.toml".to_owned();
		let mut target_triple = None;
		let mut target_dir_flag = None;
		let mut lib_only = false;
		let mut selected_tests = Vec::new();
		let mut selected_bins = Vec::new();
		let mut selected_examples = Vec::new();
		let mut selected_benches = Vec::new();
		let mut all_targets = false;
		let mut bins_all = false;
		let mut tests_all = false;
		let mut examples_all = false;
		let mut benches_all = false;
		let mut filters = Vec::new();
		let mut has_no_run = false;
		let mut has_message_format = false;
		let mut has_config_flag = false;

		let mut i = 0;
		// Keep `cargo`, optional `+toolchain`, and `test`.
		build_command.push(head[0].clone());
		i += 1;
		if head.get(i).is_some_and(|a| a.starts_with('+')) {
			build_command.push(head[i].clone());
			i += 1;
		}
		ensure!(
			head.get(i).map(String::as_str) == Some("test"),
			"expected `test` subcommand in {command:?}"
		);
		build_command.push(head[i].clone());
		i += 1;

		while i < head.len() {
			let arg = &head[i];
			if arg == "--doc" {
				is_doc = true;
				build_command.push(arg.clone());
				i += 1;
				continue;
			}
			if arg == "--no-run" {
				has_no_run = true;
				build_command.push(arg.clone());
				i += 1;
				continue;
			}
			if arg == "--lib" {
				lib_only = true;
				build_command.push(arg.clone());
				i += 1;
				continue;
			}
			if arg == "--all-targets" {
				all_targets = true;
				build_command.push(arg.clone());
				i += 1;
				continue;
			}
			if arg == "--bins" {
				bins_all = true;
				build_command.push(arg.clone());
				i += 1;
				continue;
			}
			if arg == "--tests" {
				tests_all = true;
				build_command.push(arg.clone());
				i += 1;
				continue;
			}
			if arg == "--examples" {
				examples_all = true;
				build_command.push(arg.clone());
				i += 1;
				continue;
			}
			if arg == "--benches" {
				benches_all = true;
				build_command.push(arg.clone());
				i += 1;
				continue;
			}

			// Handle `--flag=value` forms.
			if let Some((flag, val)) = arg.split_once('=')
				&& CARGO_VALUE_FLAGS.contains(&flag)
			{
				match flag {
					"-p" | "--package" => package = Some(val.to_owned()),
					"--manifest-path" => manifest_path = val.to_owned(),
					"--target" => target_triple = Some(val.to_owned()),
					"--target-dir" => target_dir_flag = Some(PathBuf::from(val)),
					"--test" => selected_tests.push(val.to_owned()),
					"--bin" => selected_bins.push(val.to_owned()),
					"--example" => selected_examples.push(val.to_owned()),
					"--bench" => selected_benches.push(val.to_owned()),
					"--message-format" => has_message_format = true,
					"--config" => has_config_flag = true,
					_ => {}
				}
				build_command.push(arg.clone());
				i += 1;
				continue;
			}

			// Handle `--flag value` forms.
			if CARGO_VALUE_FLAGS.contains(&arg.as_str()) {
				let val = head
					.get(i + 1)
					.with_context(|| format!("missing value for Cargo option {arg}"))?;
				match arg.as_str() {
					"-p" | "--package" => package = Some(val.clone()),
					"--manifest-path" => manifest_path = val.clone(),
					"--target" => target_triple = Some(val.clone()),
					"--target-dir" => target_dir_flag = Some(PathBuf::from(val)),
					"--test" => selected_tests.push(val.clone()),
					"--bin" => selected_bins.push(val.clone()),
					"--example" => selected_examples.push(val.clone()),
					"--bench" => selected_benches.push(val.clone()),
					"--message-format" => has_message_format = true,
					"--config" => has_config_flag = true,
					_ => {}
				}
				build_command.push(arg.clone());
				build_command.push(val.clone());
				i += 2;
				continue;
			}

			if arg.starts_with('-') {
				build_command.push(arg.clone());
				i += 1;
				continue;
			}

			// Positional argument before `--`: Cargo test-name filter.
			filters.push(arg.clone());
			i += 1;
		}

		if !is_doc {
			if !has_no_run {
				build_command.push("--no-run".into());
			}
			if !has_message_format {
				build_command.push("--message-format=json".into());
			}
		}

		let test_threads = parse_test_threads(&libtest_args).unwrap_or(scheduler::TEST_THREADS);

		Ok(Self {
			original: command.to_vec(),
			build_command,
			is_doc,
			package,
			manifest_path,
			profile: scheduler::profile(command),
			toolchain: scheduler::toolchain(command).map(str::to_owned),
			target_triple,
			target_dir_flag,
			lib_only,
			selected_tests,
			selected_bins,
			selected_examples,
			selected_benches,
			all_targets,
			bins_all,
			tests_all,
			examples_all,
			benches_all,
			filters,
			libtest_args,
			test_threads,
			has_config_flag,
		})
	}

	/// True when the Cargo test command omits target selectors (so Cargo
	/// implicitly runs doc tests after lib/integration/bin tests).
	pub fn has_implicit_doc(&self) -> bool {
		!self.is_doc
			&& !self.all_targets
			&& !self.lib_only
			&& !self.bins_all
			&& !self.tests_all
			&& !self.examples_all
			&& !self.benches_all
			&& self.selected_tests.is_empty()
			&& self.selected_bins.is_empty()
			&& self.selected_examples.is_empty()
			&& self.selected_benches.is_empty()
	}

	/// Build the `cargo [+tc] test ... --doc` command preserving features,
	/// manifest-path, package, locked/offline flags, and filters (without
	/// `--no-run` or `--message-format`).
	pub fn doc_command(&self) -> Vec<String> {
		let mut cmd = Vec::with_capacity(self.build_command.len() + self.filters.len() + 1);
		for arg in &self.build_command {
			if arg == "--no-run" || arg.starts_with("--message-format") {
				continue;
			}
			cmd.push(arg.clone());
		}
		if !cmd.iter().any(|a| a == "--doc") {
			cmd.push("--doc".into());
		}
		cmd.extend(self.filters.iter().cloned());
		cmd
	}

	/// Arguments passed to a compiled test executable for `--list`.
	pub fn list_args(&self) -> Vec<String> {
		let mut args = self.filters.clone();
		let mut i = 0;
		while i < self.libtest_args.len() {
			let a = &self.libtest_args[i];
			if a == "--test-threads" {
				i += 2;
				continue;
			}
			if a.starts_with("--test-threads=") || a == "--list" {
				i += 1;
				continue;
			}
			args.push(a.clone());
			i += 1;
		}
		args.push("--list".into());
		args
	}

	/// Arguments passed to a compiled test executable to run the tests.
	pub fn run_args(&self) -> Vec<String> {
		let mut args = self.filters.clone();
		args.extend(self.libtest_args.iter().cloned());
		if parse_test_threads(&self.libtest_args).is_none() {
			args.push(format!("--test-threads={}", self.test_threads));
		}
		args
	}

	/// Whether a `compiler-artifact` target matches this command's target selection.
	pub fn matches_target(&self, pkg_name: &str, target_name: &str, kinds: &[String]) -> bool {
		if let Some(expected_pkg) = &self.package
			&& pkg_name != expected_pkg
		{
			return false;
		}
		let explicit = self.lib_only
			|| !self.selected_tests.is_empty()
			|| !self.selected_bins.is_empty()
			|| !self.selected_examples.is_empty()
			|| !self.selected_benches.is_empty()
			|| self.bins_all
			|| self.tests_all
			|| self.examples_all
			|| self.benches_all;
		if self.all_targets || !explicit {
			return true;
		}
		let is_lib = kinds.iter().any(|k| {
			matches!(
				k.as_str(),
				"lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro"
			)
		});
		if self.lib_only && is_lib {
			return true;
		}
		if self.tests_all && (kinds.iter().any(|k| k == "test" || k == "bin") || is_lib) {
			return true;
		}
		if self.bins_all && kinds.iter().any(|k| k == "bin") {
			return true;
		}
		if self.examples_all && kinds.iter().any(|k| k == "example") {
			return true;
		}
		if self.benches_all && kinds.iter().any(|k| k == "bench") {
			return true;
		}
		if kinds.iter().any(|k| k == "test") && self.selected_tests.iter().any(|t| t == target_name)
		{
			return true;
		}
		if kinds.iter().any(|k| k == "bin") && self.selected_bins.iter().any(|b| b == target_name) {
			return true;
		}
		if kinds.iter().any(|k| k == "example")
			&& self.selected_examples.iter().any(|e| e == target_name)
		{
			return true;
		}
		if kinds.iter().any(|k| k == "bench")
			&& self.selected_benches.iter().any(|b| b == target_name)
		{
			return true;
		}
		false
	}
}

fn parse_test_threads(args: &[String]) -> Option<usize> {
	let mut i = 0;
	while i < args.len() {
		if let Some(val) = args[i].strip_prefix("--test-threads=") {
			return val.parse().ok();
		}
		if args[i] == "--test-threads" {
			return args.get(i + 1).and_then(|v| v.parse().ok());
		}
		i += 1;
	}
	None
}

/// One compiled test executable reported by Cargo's JSON stream.
#[derive(Clone, Debug)]
pub struct TestArtifact {
	pub executable: PathBuf,
	pub sha256: String,
	pub manifest_path: PathBuf,
	pub package_dir: PathBuf,
	pub package_name: String,
	pub package_version: String,
	pub target_name: String,
	pub target_kind: Vec<String>,
	pub features: Vec<String>,
}

/// One `build-script-executed` native link search path pointing into the build
/// tree, recorded so ADR 0409's 13 split stages can evaluate the committed,
/// audited static-only exception without altering ADR 0407's shared rule.
#[derive(Clone, Debug)]
pub struct BuildScriptLinkSearch {
	pub package_id: String,
	pub package_name: String,
	pub package_version: String,
	/// Source part of Cargo's `package_id` (e.g.
	/// `registry+https://github.com/rust-lang/crates.io-index`, `path+file://...`,
	/// `git+https://...`). Required so a path- or git-patched crate with the same
	/// name and version cannot match a registry audit entry.
	pub package_source: Option<String>,
	pub out_dir: Option<PathBuf>,
	pub linked_libs: Vec<String>,
	pub raw_link_path: String,
}

/// All artifacts collected from one `cargo test --no-run --message-format=json`.
#[derive(Clone, Debug)]
pub struct BuiltArtifacts {
	pub tests: Vec<TestArtifact>,
	pub bins: BTreeMap<String, (PathBuf, String)>,
	/// Set when a build script emitted live target-directory link search paths
	/// or target-directory runtime environment paths that require Cargo's live
	/// execution environment (fail-closed fallback to Cargo).
	pub unsupported_runtime_reason: Option<String>,
	/// Every live build-tree `linked_paths` entry observed from
	/// `build-script-executed` messages (inspected only by ADR 0409's 13
	/// split stages against their committed audited static-only policy).
	pub build_script_link_searches: Vec<BuildScriptLinkSearch>,
}

/// Parse package name and version from Cargo's `package_id` (both v1 and v2 formats).
fn parse_package_id(id: &str, manifest_path: &Path) -> (String, String) {
	// v2: `path+file:///.../rune/crates/rune#0.14.0` or `path+file:///...#rune@0.14.0`
	if let Some((prefix, frag)) = id.split_once('#') {
		if let Some((name, ver)) = frag.split_once('@') {
			return (name.to_owned(), ver.to_owned());
		}
		let name = prefix.rsplit('/').next().unwrap_or_default().to_owned();
		if !name.is_empty() {
			return (name, frag.to_owned());
		}
	}
	// v1: `rune 0.14.0 (path+file://...)`
	let mut parts = id.split_whitespace();
	if let (Some(name), Some(ver)) = (parts.next(), parts.next()) {
		return (name.to_owned(), ver.to_owned());
	}
	// Fallback: read Cargo.toml.
	if let Ok(text) = fs::read_to_string(manifest_path)
		&& let Ok(doc) = toml::from_str::<toml::Value>(&text)
	{
		let name = doc
			.get("package")
			.and_then(|p| p.get("name"))
			.and_then(toml::Value::as_str)
			.unwrap_or_default()
			.to_owned();
		let ver = doc
			.get("package")
			.and_then(|p| p.get("version"))
			.and_then(toml::Value::as_str)
			.unwrap_or_default()
			.to_owned();
		return (name, ver);
	}
	(String::new(), String::new())
}

/// Parse the source specifier from Cargo's `package_id` (both v2 `SRC#name@ver`
/// and v1 `name ver (SRC)` formats). Returns `None` if no non-empty source is present.
fn parse_package_source(id: &str) -> Option<String> {
	if let Some((prefix, _)) = id.split_once('#') {
		let src = prefix.trim();
		if !src.is_empty() {
			return Some(src.to_owned());
		}
		return None;
	}
	if let Some(open) = id.find('(')
		&& let Some(close) = id[open + 1..].rfind(')')
	{
		let src = id[open + 1..open + 1 + close].trim();
		if !src.is_empty() {
			return Some(src.to_owned());
		}
	}
	None
}

/// Extract test and binary executables from a single command's Cargo JSON messages.
pub fn parse_test_artifacts(
	json_output: &str,
	parsed: &ParsedTestCommand,
	expected_target_dir: Option<&Path>,
) -> Result<BuiltArtifacts> {
	let expected_target =
		expected_target_dir.map(|p| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()));
	let mut build_succeeded = false;
	let mut tests = Vec::new();
	let mut bins = BTreeMap::new();
	let mut unsupported_runtime_reason: Option<String> = None;
	let mut build_script_link_searches = Vec::new();

	for line in json_output.lines().filter(|l| l.starts_with('{')) {
		let msg: Value = serde_json::from_str(line)
			.with_context(|| format!("invalid Cargo JSON line: {line}"))?;
		match msg["reason"].as_str() {
			Some("build-finished") => {
				build_succeeded = msg["success"] == true;
			}
			Some("build-script-executed") => {
				// Only `linked_paths` participates in Cargo's runtime `LD_LIBRARY_PATH`
				// (`env` entries from `cargo:rustc-env` are compile-time `env!()` only).
				// Keep ADR 0407's unconditional fail-closed rule in this shared parser
				// so `rune-suite` and every non-split stage are completely unchanged.
				let out_dir = msg["out_dir"]
					.as_str()
					.filter(|s| !s.is_empty())
					.map(|s| fs::canonicalize(s).unwrap_or_else(|_| PathBuf::from(s)));
				let points_into_build = |raw: &str| -> bool {
					let stripped = raw
						.strip_prefix("native=")
						.or_else(|| raw.strip_prefix("all="))
						.or_else(|| raw.strip_prefix("dependency="))
						.or_else(|| raw.strip_prefix("crate="))
						.or_else(|| raw.strip_prefix("framework="))
						.unwrap_or(raw);
					let p = fs::canonicalize(stripped).unwrap_or_else(|_| PathBuf::from(stripped));
					expected_target.as_ref().is_some_and(|td| p.starts_with(td))
						|| out_dir.as_ref().is_some_and(|od| p.starts_with(od))
				};
				let package_id = msg["package_id"].as_str().unwrap_or_default().to_owned();
				let (package_name, package_version) = parse_package_id(&package_id, Path::new(""));
				let package_source = parse_package_source(&package_id);
				let linked_libs: Vec<String> = msg["linked_libs"]
					.as_array()
					.into_iter()
					.flatten()
					.filter_map(|v| v.as_str().map(str::to_owned))
					.collect();
				if let Some(paths) = msg["linked_paths"].as_array() {
					for lp in paths.iter().filter_map(Value::as_str) {
						if points_into_build(lp) {
							if unsupported_runtime_reason.is_none() {
								unsupported_runtime_reason = Some(format!(
									"build script emitted live target-dir link search path: {lp}"
								));
							}
							build_script_link_searches.push(BuildScriptLinkSearch {
								package_id: package_id.clone(),
								package_name: package_name.clone(),
								package_version: package_version.clone(),
								package_source: package_source.clone(),
								out_dir: out_dir.clone(),
								linked_libs: linked_libs.clone(),
								raw_link_path: lp.to_owned(),
							});
						}
					}
				}
			}
			Some("compiler-artifact") => {
				let Some(exe_str) = msg["executable"].as_str().filter(|s| !s.is_empty()) else {
					continue;
				};
				let exe_path = PathBuf::from(exe_str);
				ensure!(
					exe_path.is_file(),
					"Cargo reported missing test executable: {}",
					exe_path.display()
				);
				let canonical_exe = fs::canonicalize(&exe_path)?;
				if let Some(ref td) = expected_target {
					ensure!(
						canonical_exe.starts_with(td),
						"Cargo executable {} is outside expected target {}",
						canonical_exe.display(),
						td.display()
					);
				}
				let kinds: Vec<String> = msg["target"]["kind"]
					.as_array()
					.into_iter()
					.flatten()
					.filter_map(|v| v.as_str().map(str::to_owned))
					.collect();
				let target_name = msg["target"]["name"]
					.as_str()
					.unwrap_or_default()
					.to_owned();
				let is_test = msg["profile"]["test"] == true;
				if !is_test && kinds == ["bin"] {
					let sha = digest(&canonical_exe)?;
					bins.insert(target_name, (canonical_exe, sha));
					continue;
				}
				if !is_test {
					continue;
				}
				let manifest_str = msg["manifest_path"]
					.as_str()
					.context("compiler-artifact missing manifest_path")?;
				let manifest_path =
					fs::canonicalize(manifest_str).unwrap_or_else(|_| PathBuf::from(manifest_str));
				let package_dir = manifest_path
					.parent()
					.context("manifest_path has no parent")?
					.to_path_buf();
				let (package_name, package_version) = parse_package_id(
					msg["package_id"].as_str().unwrap_or_default(),
					&manifest_path,
				);
				if !parsed.matches_target(&package_name, &target_name, &kinds) {
					continue;
				}
				let features: Vec<String> = msg["features"]
					.as_array()
					.into_iter()
					.flatten()
					.filter_map(|v| v.as_str().map(str::to_owned))
					.collect();
				let sha256 = digest(&canonical_exe)?;
				tests.push(TestArtifact {
					executable: canonical_exe,
					sha256,
					manifest_path,
					package_dir,
					package_name,
					package_version,
					target_name,
					target_kind: kinds,
					features,
				});
			}
			_ => {}
		}
	}
	ensure!(
		build_succeeded,
		"Cargo --no-run output lacked build-finished success"
	);
	ensure!(
		!tests.is_empty(),
		"Cargo --no-run produced no matching test executable for {:?}",
		parsed.original
	);
	Ok(BuiltArtifacts {
		tests,
		bins,
		unsupported_runtime_reason,
		build_script_link_searches,
	})
}

/// Bound snapshot of one compiled test executable and its runtime files.
#[derive(Clone, Debug)]
pub struct BoundTest {
	pub original: TestArtifact,
	pub bound_exe: PathBuf,
	pub sha256: String,
	pub bound_bins: BTreeMap<String, (PathBuf, String)>,
	pub original_bins: BTreeMap<String, (PathBuf, String)>,
	pub bound_libs: BTreeMap<String, (PathBuf, String)>,
	pub bound_deps_dir: PathBuf,
	pub snapshot_dir: PathBuf,
	pub copied_bytes: u64,
	pub target_dir: PathBuf,
	pub profile_dir: PathBuf,
}

fn copy_file_accounted(
	src: &Path,
	dst: &Path,
	accounting: Option<&Mutex<CopyAccounting>>,
	tracked: &mut u64,
	label: &str,
) -> Result<u64> {
	let expected = fs::metadata(src)
		.with_context(|| format!("stat {label} {}", src.display()))?
		.len();
	if let Some(acc) = accounting {
		acc.lock().unwrap().reserve_in_flight(expected);
	}
	match fs::copy(src, dst) {
		Ok(actual) => {
			if let Some(acc) = accounting {
				acc.lock().unwrap().finish_in_flight(expected, actual);
			}
			*tracked += actual;
			Ok(actual)
		}
		Err(err) => {
			let _ = fs::remove_file(dst);
			if let Some(acc) = accounting {
				acc.lock().unwrap().release_live(expected);
			}
			Err(err).with_context(|| format!("copy {label} {} -> {}", src.display(), dst.display()))
		}
	}
}

/// Bind built test executables, `CARGO_BIN_EXE_*` binaries, and dynamic
/// libraries from `profile_dir` into an isolated per-command copy directory so
/// later Cargo invocations or in-place writers on the same target directory
/// cannot alias or mutate them. Returns the bound tests and total bytes copied
/// into `snapshot_dir`.
pub fn bind_artifacts(
	built: &BuiltArtifacts,
	snapshot_dir: &Path,
	target_dir: &Path,
	profile_dir: &Path,
) -> Result<(Vec<BoundTest>, u64)> {
	bind_artifacts_accounted(built, snapshot_dir, target_dir, profile_dir, None)
}

fn bind_artifacts_accounted(
	built: &BuiltArtifacts,
	snapshot_dir: &Path,
	target_dir: &Path,
	profile_dir: &Path,
	accounting: Option<&Mutex<CopyAccounting>>,
) -> Result<(Vec<BoundTest>, u64)> {
	let mut tracked: u64 = 0;
	let res = (|| -> Result<(Vec<BoundTest>, u64)> {
		fs::create_dir_all(snapshot_dir)?;
		let bound_deps_dir = snapshot_dir.join("deps");
		fs::create_dir_all(&bound_deps_dir)?;
		let mut copied_bytes: u64 = 0;

		// Copy and digest every runtime shared library in `profile_dir/deps` and `profile_dir`.
		// Fail closed on any I/O error rather than leaving a bound test dependent on live dirs.
		let mut bound_libs = BTreeMap::new();
		for dir in [profile_dir.join("deps"), profile_dir.to_path_buf()] {
			let entries = match fs::read_dir(&dir) {
				Ok(entries) => entries,
				Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
				Err(err) => {
					return Err(err).with_context(|| format!("read_dir {}", dir.display()));
				}
			};
			for entry in entries {
				let entry = entry.with_context(|| format!("read entry in {}", dir.display()))?;
				let path = entry.path();
				let meta =
					fs::metadata(&path).with_context(|| format!("stat {}", path.display()))?;
				if !meta.is_file() {
					continue;
				}
				let name = entry.file_name();
				let s = name.to_string_lossy().into_owned();
				if (s.ends_with(".so") || s.contains(".so.")) && !bound_libs.contains_key(&s) {
					let dst = bound_deps_dir.join(&name);
					copied_bytes += copy_file_accounted(
						&path,
						&dst,
						accounting,
						&mut tracked,
						"shared library",
					)?;
					let sha = digest(&dst)?;
					bound_libs.insert(s, (dst, sha));
				}
			}
		}

		let mut bound_bins = BTreeMap::new();
		for (name, (src, sha)) in &built.bins {
			let dst = snapshot_dir.join(format!("bin-{name}"));
			copied_bytes += copy_file_accounted(src, &dst, accounting, &mut tracked, "binary")?;
			ensure!(digest(&dst)? == *sha, "bound binary {name} digest mismatch");
			bound_bins.insert(name.clone(), (dst, sha.clone()));
		}

		let mut bound = Vec::with_capacity(built.tests.len());
		for (idx, art) in built.tests.iter().enumerate() {
			let dst = snapshot_dir.join(format!("test-{idx}-{}", art.target_name));
			copied_bytes += copy_file_accounted(
				&art.executable,
				&dst,
				accounting,
				&mut tracked,
				"test executable",
			)?;
			ensure!(
				digest(&dst)? == art.sha256,
				"bound test executable {} digest mismatch",
				art.target_name
			);
			bound.push(BoundTest {
				original: art.clone(),
				bound_exe: dst,
				sha256: art.sha256.clone(),
				bound_bins: bound_bins.clone(),
				original_bins: built.bins.clone(),
				bound_libs: bound_libs.clone(),
				bound_deps_dir: bound_deps_dir.clone(),
				snapshot_dir: snapshot_dir.to_path_buf(),
				copied_bytes: 0,
				target_dir: target_dir.to_path_buf(),
				profile_dir: profile_dir.to_path_buf(),
			});
		}
		if let Some(first) = bound.first_mut() {
			first.copied_bytes = copied_bytes;
		}
		Ok((bound, copied_bytes))
	})();
	if res.is_err() {
		let _ = fs::remove_dir_all(snapshot_dir);
		if tracked > 0
			&& let Some(acc) = accounting
		{
			acc.lock().unwrap().release_live(tracked);
		}
	}
	res
}

/// Refuse any missing, replaced, or stale bound executable, binary, or shared
/// library before listing or running.
pub fn verify_bound_artifact(bound: &BoundTest) -> Result<()> {
	ensure!(
		bound.bound_exe.is_file(),
		"missing bound test executable: {}",
		bound.bound_exe.display()
	);
	let actual = digest(&bound.bound_exe)?;
	ensure!(
		actual == bound.sha256,
		"stale or modified test executable {}: expected {}, got {}",
		bound.bound_exe.display(),
		bound.sha256,
		actual
	);
	for (name, (path, sha)) in &bound.bound_bins {
		ensure!(
			path.is_file() && digest(path)? == *sha,
			"stale or modified CARGO_BIN_EXE_{name}: {}",
			path.display()
		);
	}
	for (name, (path, sha)) in &bound.bound_libs {
		ensure!(
			path.is_file() && digest(path)? == *sha,
			"stale or modified bound shared library {name}: {}",
			path.display()
		);
	}
	Ok(())
}

/// Toolchain runtime metadata queried once per toolchain for constructing
/// Cargo + rustup's exact test runtime environment.
#[derive(Clone, Debug)]
pub struct ToolchainRuntimeInfo {
	pub host: String,
	pub sysroot: PathBuf,
	pub sysroot_lib: PathBuf,
	pub rustlib_lib: PathBuf,
	pub cargo_bin: PathBuf,
	pub toolchain_name: String,
	pub toolchain_from_cli: bool,
}

impl ToolchainRuntimeInfo {
	/// Query rustc's host triple, sysroot, rustlib lib dir, and toolchain cargo binary.
	pub fn query(toolchain: Option<&str>, env: &Environment) -> Result<Self> {
		let mut cmd = std::process::Command::new("rustc");
		if let Some(tc) = toolchain {
			cmd.arg(format!("+{tc}"));
		}
		cmd.args(["-vV"]);
		cmd.env_clear().envs(env);
		let vv = cmd.output().context("run rustc -vV")?;
		ensure!(vv.status.success(), "rustc -vV failed");
		let host = String::from_utf8_lossy(&vv.stdout)
			.lines()
			.find_map(|l| l.strip_prefix("host: "))
			.context("rustc -vV missing host")?
			.trim()
			.to_owned();

		let mut sc = std::process::Command::new("rustc");
		if let Some(tc) = toolchain {
			sc.arg(format!("+{tc}"));
		}
		sc.args(["--print", "sysroot"]);
		sc.env_clear().envs(env);
		let sr = sc.output().context("run rustc --print sysroot")?;
		ensure!(sr.status.success(), "rustc --print sysroot failed");
		let sysroot = PathBuf::from(String::from_utf8_lossy(&sr.stdout).trim());
		let sysroot_lib = sysroot.join("lib");
		let rustlib_lib = sysroot_lib.join("rustlib").join(&host).join("lib");
		let cargo_bin = sysroot.join("bin/cargo");
		let toolchain_name = sysroot
			.file_name()
			.map(|n| n.to_string_lossy().into_owned())
			.unwrap_or_else(|| match toolchain {
				Some(tc) => format!("{tc}-{host}"),
				None => host.clone(),
			});
		Ok(Self {
			host,
			sysroot,
			sysroot_lib,
			rustlib_lib,
			cargo_bin,
			toolchain_name,
			toolchain_from_cli: toolchain.is_some(),
		})
	}
}

/// Resolved package metadata matching Cargo's 14 `CARGO_PKG_*` runtime env vars.
#[derive(Clone, Debug, Default)]
pub struct PackageMetadata {
	pub manifest_path: PathBuf,
	pub name: String,
	pub version: String,
	pub version_major: String,
	pub version_minor: String,
	pub version_patch: String,
	pub version_pre: String,
	pub authors: String,
	pub description: String,
	pub homepage: String,
	pub license: String,
	pub license_file: String,
	pub readme: String,
	pub repository: String,
	pub rust_version: String,
}

fn split_semver(version: &str) -> (String, String, String, String) {
	let without_build = version.split_once('+').map_or(version, |(v, _)| v);
	let (core, pre) = without_build
		.split_once('-')
		.map_or((without_build, ""), |(c, p)| (c, p));
	let mut parts = core.split('.');
	let major = parts.next().unwrap_or_default().to_owned();
	let minor = parts.next().unwrap_or_default().to_owned();
	let patch = parts.next().unwrap_or_default().to_owned();
	(major, minor, patch, pre.to_owned())
}

/// Load resolved `CARGO_PKG_*` metadata for every workspace package via
/// `cargo metadata --no-deps --format-version 1` (resolving workspace inheritance).
pub fn load_workspace_metadata(
	manifest_path: &Path,
	toolchain: Option<&str>,
	env: &Environment,
) -> Result<BTreeMap<PathBuf, PackageMetadata>> {
	let mut cmd = std::process::Command::new("cargo");
	if let Some(tc) = toolchain {
		cmd.arg(format!("+{tc}"));
	}
	cmd.args([
		"metadata",
		"--no-deps",
		"--format-version",
		"1",
		"--offline",
		"--manifest-path",
	])
	.arg(manifest_path);
	cmd.env_clear().envs(env);
	let out = cmd.output().with_context(|| {
		format!(
			"run cargo metadata --no-deps --manifest-path {}",
			manifest_path.display()
		)
	})?;
	ensure!(
		out.status.success(),
		"cargo metadata failed for {}: {}",
		manifest_path.display(),
		String::from_utf8_lossy(&out.stderr)
	);
	let doc: Value = serde_json::from_slice(&out.stdout).context("parse cargo metadata JSON")?;
	let mut by_manifest = BTreeMap::new();
	if let Some(packages) = doc["packages"].as_array() {
		for pkg in packages {
			let Some(mp_str) = pkg["manifest_path"].as_str() else {
				continue;
			};
			let mp = fs::canonicalize(mp_str).unwrap_or_else(|_| PathBuf::from(mp_str));
			let version = pkg["version"].as_str().unwrap_or_default().to_owned();
			let (version_major, version_minor, version_patch, version_pre) = split_semver(&version);
			let authors = pkg["authors"]
				.as_array()
				.map(|arr| {
					arr.iter()
						.filter_map(Value::as_str)
						.collect::<Vec<_>>()
						.join(":")
				})
				.unwrap_or_default();
			let opt_str = |key: &str| pkg[key].as_str().unwrap_or_default().to_owned();
			by_manifest.insert(
				mp.clone(),
				PackageMetadata {
					manifest_path: mp,
					name: opt_str("name"),
					version,
					version_major,
					version_minor,
					version_patch,
					version_pre,
					authors,
					description: opt_str("description"),
					homepage: opt_str("homepage"),
					license: opt_str("license"),
					license_file: opt_str("license_file"),
					readme: opt_str("readme"),
					repository: opt_str("repository"),
					rust_version: opt_str("rust_version"),
				},
			);
		}
	}
	Ok(by_manifest)
}

/// Probe Linux OpenSSL certificate paths matching Cargo's `openssl-probe`.
fn probe_openssl_cert_env() -> (Option<PathBuf>, Option<PathBuf>) {
	const CERT_DIRS: [&str; 16] = [
		"/var/ssl",
		"/usr/share/ssl",
		"/usr/local/ssl",
		"/usr/local/openssl",
		"/usr/local/etc/openssl",
		"/usr/local/share",
		"/usr/lib/ssl",
		"/usr/ssl",
		"/etc/openssl",
		"/etc/pki/ca-trust/extracted/pem",
		"/etc/pki/tls",
		"/etc/ssl",
		"/etc/certs",
		"/opt/etc/ssl",
		"/data/data/com.termux/files/usr/etc/tls",
		"/boot/system/data/ssl",
	];
	const CERT_FILES: [&str; 10] = [
		"cert.pem",
		"certs.pem",
		"ca-bundle.pem",
		"cacert.pem",
		"ca-certificates.crt",
		"certs/ca-certificates.crt",
		"certs/ca-root-nss.crt",
		"certs/ca-bundle.crt",
		"CARootCertificates.pem",
		"tls-ca-bundle.pem",
	];
	for dir in CERT_DIRS {
		let base = Path::new(dir);
		if !base.exists() {
			continue;
		}
		let cert_file = CERT_FILES.iter().map(|f| base.join(f)).find(|p| p.exists());
		let certs_dir = {
			let d = base.join("certs");
			d.exists().then_some(d)
		};
		if cert_file.is_some() || certs_dir.is_some() {
			return (cert_file, certs_dir);
		}
	}
	(None, None)
}

/// Outcome of inspecting Cargo configuration and environment for direct test
/// execution. Unsupported Cargo config features (`--config`, `[env]`, or
/// `target.'cfg(...)'.runner`) fail closed by falling back to Cargo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunnerPolicy {
	Direct(Option<Vec<String>>),
	FallbackToCargo(String),
}

fn parse_runner_value(runner: &toml::Value, cfg_path: &Path) -> Result<Option<Vec<String>>> {
	if let Some(s) = runner.as_str() {
		let parts: Vec<String> = s.split_whitespace().map(str::to_owned).collect();
		return Ok((!parts.is_empty()).then_some(parts));
	}
	if let Some(arr) = runner.as_array() {
		let mut parts = Vec::with_capacity(arr.len());
		for v in arr {
			let s = v.as_str().with_context(|| {
				format!("non-string target runner entry in {}", cfg_path.display())
			})?;
			parts.push(s.to_owned());
		}
		return Ok((!parts.is_empty()).then_some(parts));
	}
	bail!(
		"unsupported target runner value type in {}",
		cfg_path.display()
	)
}

/// Pick the active Cargo config file in a single `.cargo` or `$CARGO_HOME`
/// directory: Cargo selects `config` over `config.toml` when both exist.
fn pick_cargo_config_in(dir: &Path) -> Option<PathBuf> {
	let legacy = dir.join("config");
	if legacy.is_file() {
		return Some(legacy);
	}
	let toml_cfg = dir.join("config.toml");
	if toml_cfg.is_file() {
		return Some(toml_cfg);
	}
	None
}

/// Resolve Cargo's test runner policy for `triple` matching Cargo's exact
/// config discovery from `cwd` (workspace invocation directory) up to `/` and
/// then `$CARGO_HOME` (or `$HOME/.cargo`), choosing `config` before
/// `config.toml` in each directory and never reading member-only `.cargo`
/// configs that Cargo itself ignores when invoked at `cwd`.
pub fn resolve_runner_policy(
	triple: &str,
	cwd: &Path,
	has_config_flag: bool,
	env: &Environment,
) -> Result<RunnerPolicy> {
	if has_config_flag {
		return Ok(RunnerPolicy::FallbackToCargo(
			"command passes --config".into(),
		));
	}

	let mut config_files = Vec::new();
	let mut seen = BTreeSet::new();
	let mut push_dir = |cfg_dir: PathBuf| {
		if let Some(file) = pick_cargo_config_in(&cfg_dir)
			&& seen.insert(file.clone())
		{
			config_files.push(file);
		}
	};

	// Walk ancestors of `cwd` (invocation directory) up to `/` only.
	let canonical_cwd = fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
	for dir in canonical_cwd.ancestors() {
		push_dir(dir.join(".cargo"));
	}

	// Also inspect $CARGO_HOME (or $HOME/.cargo).
	let cargo_home = env
		.get("CARGO_HOME")
		.filter(|s| !s.is_empty())
		.map(PathBuf::from)
		.or_else(|| {
			env.get("HOME")
				.filter(|s| !s.is_empty())
				.map(|h| Path::new(h).join(".cargo"))
		});
	if let Some(home) = cargo_home {
		let home = fs::canonicalize(&home).unwrap_or(home);
		push_dir(home);
	}

	let mut runner_sources: Vec<(String, Vec<String>)> = Vec::new();
	for cfg_path in config_files {
		let text = fs::read_to_string(&cfg_path)
			.with_context(|| format!("read Cargo config {}", cfg_path.display()))?;
		let doc: toml::Value = toml::from_str(&text)
			.with_context(|| format!("parse Cargo config {}", cfg_path.display()))?;
		if doc
			.get("env")
			.and_then(toml::Value::as_table)
			.is_some_and(|t| !t.is_empty())
		{
			return Ok(RunnerPolicy::FallbackToCargo(format!(
				"Cargo [env] table configured in {}",
				cfg_path.display()
			)));
		}
		if let Some(targets) = doc.get("target").and_then(toml::Value::as_table) {
			for (spec, table) in targets {
				if spec.starts_with("cfg(")
					&& table.as_table().is_some_and(|t| t.contains_key("runner"))
				{
					return Ok(RunnerPolicy::FallbackToCargo(format!(
						"Cargo target.'{spec}'.runner configured in {}",
						cfg_path.display()
					)));
				}
			}
			if let Some(runner) = targets.get(triple).and_then(|t| t.get("runner")) {
				match parse_runner_value(runner, &cfg_path) {
					Ok(Some(parsed)) => {
						runner_sources.push((cfg_path.display().to_string(), parsed));
					}
					Ok(None) => {}
					Err(err) => {
						return Ok(RunnerPolicy::FallbackToCargo(format!(
							"unsupported runner config: {err}"
						)));
					}
				}
			}
		}
	}

	let key = format!(
		"CARGO_TARGET_{}_RUNNER",
		triple.to_ascii_uppercase().replace(['-', '.'], "_")
	);
	if let Some(val) = env.get(&key).filter(|s| !s.trim().is_empty()) {
		let parts: Vec<String> = val.split_whitespace().map(str::to_owned).collect();
		if !parts.is_empty() {
			runner_sources.push((key, parts));
		}
	}

	if runner_sources.len() > 1 {
		let names: Vec<&str> = runner_sources.iter().map(|(s, _)| s.as_str()).collect();
		return Ok(RunnerPolicy::FallbackToCargo(format!(
			"multiple Cargo target runners configured: {}",
			names.join(", ")
		)));
	}
	if let Some((source, parts)) = runner_sources.into_iter().next() {
		let exe = &parts[0];
		if Path::new(exe).is_relative() && (exe.contains('/') || exe.contains('\\')) {
			return Ok(RunnerPolicy::FallbackToCargo(format!(
				"relative target runner path '{exe}' configured in {source}"
			)));
		}
		return Ok(RunnerPolicy::Direct(Some(parts)));
	}

	Ok(RunnerPolicy::Direct(None))
}

/// Construct Cargo + rustup's complete test runtime environment for a bound
/// test executable (all 25 Cargo/rustup/package/SSL variables).
/// `LD_LIBRARY_PATH` contains ONLY the bound snapshot's `deps` directory,
/// rustc's rustlib & sysroot lib directories, and any preexisting
/// `LD_LIBRARY_PATH` — never the live Cargo target directory.
pub fn test_runtime_environment(
	base_env: &Environment,
	bound: &BoundTest,
	toolchain: &ToolchainRuntimeInfo,
	pkg_meta: Option<&PackageMetadata>,
	extra_env: &[(String, String)],
) -> Result<Environment> {
	let mut env = base_env.clone();
	for (k, v) in extra_env {
		env.insert(k.clone(), v.clone());
	}

	// Toolchain & rustup variables matching `cargo +<toolchain> test`.
	if toolchain.cargo_bin.is_file() {
		env.insert(
			"CARGO".into(),
			toolchain.cargo_bin.to_string_lossy().into_owned(),
		);
	} else if !env.contains_key("CARGO")
		&& let Some(path_var) = env.get("PATH")
	{
		for dir in std::env::split_paths(path_var) {
			let cand = dir.join("cargo");
			if cand.is_file() {
				env.insert("CARGO".into(), cand.to_string_lossy().into_owned());
				break;
			}
		}
	}

	let cargo_home = env
		.get("CARGO_HOME")
		.filter(|s| !s.is_empty())
		.map(PathBuf::from)
		.or_else(|| {
			env.get("HOME")
				.filter(|s| !s.is_empty())
				.map(|h| Path::new(h).join(".cargo"))
		});
	if let Some(ref ch) = cargo_home {
		env.insert("CARGO_HOME".into(), ch.to_string_lossy().into_owned());
		// Cargo prepends `$CARGO_HOME/bin` to PATH when not already present.
		let cargo_bin_dir = ch.join("bin");
		let mut path_entries: Vec<PathBuf> = env
			.get("PATH")
			.map(|p| std::env::split_paths(p).collect())
			.unwrap_or_default();
		if !path_entries.iter().any(|p| p == &cargo_bin_dir) {
			path_entries.insert(0, cargo_bin_dir);
			env.insert(
				"PATH".into(),
				std::env::join_paths(&path_entries)
					.context("join PATH")?
					.to_string_lossy()
					.into_owned(),
			);
		}
	}

	if !env.get("RUSTUP_HOME").is_some_and(|s| !s.is_empty())
		&& let Some(home) = env.get("HOME").filter(|s| !s.is_empty())
	{
		env.insert(
			"RUSTUP_HOME".into(),
			Path::new(home)
				.join(".rustup")
				.to_string_lossy()
				.into_owned(),
		);
	}
	env.insert("RUSTUP_TOOLCHAIN".into(), toolchain.toolchain_name.clone());
	if toolchain.toolchain_from_cli {
		env.insert("RUSTUP_TOOLCHAIN_SOURCE".into(), "cli".into());
	}
	let recursion = env
		.get("RUST_RECURSION_COUNT")
		.and_then(|s| s.parse::<usize>().ok())
		.unwrap_or(0)
		+ 1;
	env.insert("RUST_RECURSION_COUNT".into(), recursion.to_string());

	// OpenSSL cert env vars matching Cargo's `openssl-probe`.
	let (cert_file, certs_dir) = probe_openssl_cert_env();
	if !env.contains_key("SSL_CERT_FILE")
		&& let Some(cf) = cert_file
	{
		env.insert("SSL_CERT_FILE".into(), cf.to_string_lossy().into_owned());
	}
	if !env.contains_key("SSL_CERT_DIR")
		&& let Some(cd) = certs_dir
	{
		env.insert("SSL_CERT_DIR".into(), cd.to_string_lossy().into_owned());
	}

	// Manifest and complete 14-var CARGO_PKG_* metadata.
	env.insert(
		"CARGO_MANIFEST_DIR".into(),
		bound.original.package_dir.to_string_lossy().into_owned(),
	);
	env.insert(
		"CARGO_MANIFEST_PATH".into(),
		bound.original.manifest_path.to_string_lossy().into_owned(),
	);
	let fallback_ver = split_semver(&bound.original.package_version);
	let meta = pkg_meta.cloned().unwrap_or_else(|| PackageMetadata {
		manifest_path: bound.original.manifest_path.clone(),
		name: bound.original.package_name.clone(),
		version: bound.original.package_version.clone(),
		version_major: fallback_ver.0,
		version_minor: fallback_ver.1,
		version_patch: fallback_ver.2,
		version_pre: fallback_ver.3,
		..PackageMetadata::default()
	});
	env.insert("CARGO_PKG_AUTHORS".into(), meta.authors);
	env.insert("CARGO_PKG_DESCRIPTION".into(), meta.description);
	env.insert("CARGO_PKG_HOMEPAGE".into(), meta.homepage);
	env.insert("CARGO_PKG_LICENSE".into(), meta.license);
	env.insert("CARGO_PKG_LICENSE_FILE".into(), meta.license_file);
	env.insert("CARGO_PKG_NAME".into(), meta.name);
	env.insert("CARGO_PKG_README".into(), meta.readme);
	env.insert("CARGO_PKG_REPOSITORY".into(), meta.repository);
	env.insert("CARGO_PKG_RUST_VERSION".into(), meta.rust_version);
	env.insert("CARGO_PKG_VERSION".into(), meta.version);
	env.insert("CARGO_PKG_VERSION_MAJOR".into(), meta.version_major);
	env.insert("CARGO_PKG_VERSION_MINOR".into(), meta.version_minor);
	env.insert("CARGO_PKG_VERSION_PATCH".into(), meta.version_patch);
	env.insert("CARGO_PKG_VERSION_PRE".into(), meta.version_pre);

	for (name, (path, _)) in &bound.bound_bins {
		env.insert(
			format!("CARGO_BIN_EXE_{name}"),
			path.to_string_lossy().into_owned(),
		);
	}

	// Match rustup's `LD_LIBRARY_PATH` form: rustlib comes from rustc's canonical
	// sysroot, while the toolchain lib dir comes from `$RUSTUP_HOME/toolchains/<tc>/lib`
	// (preserving symlinked `RUSTUP_HOME` paths inside a final).
	let rustup_toolchain_lib = env
		.get("RUSTUP_HOME")
		.filter(|s| !s.is_empty())
		.map(|rh| {
			Path::new(rh)
				.join("toolchains")
				.join(&toolchain.toolchain_name)
				.join("lib")
		})
		.filter(|p| p.is_dir())
		.unwrap_or_else(|| toolchain.sysroot_lib.clone());
	let mut ld_paths = vec![bound.bound_deps_dir.clone()];
	if toolchain.rustlib_lib.is_dir() {
		ld_paths.push(toolchain.rustlib_lib.clone());
	}
	ld_paths.push(rustup_toolchain_lib);
	if let Some(existing) = env.get("LD_LIBRARY_PATH").filter(|s| !s.is_empty()) {
		ld_paths.extend(std::env::split_paths(existing));
	}
	let joined = std::env::join_paths(ld_paths)
		.context("join LD_LIBRARY_PATH")?
		.to_string_lossy()
		.into_owned();
	env.insert("LD_LIBRARY_PATH".into(), joined);
	Ok(env)
}

/// Build the argv to execute a bound test executable (wrapping with any configured runner).
pub fn test_argv(bound: &BoundTest, runner: Option<&[String]>, args: &[String]) -> Vec<String> {
	let mut argv = Vec::new();
	if let Some(r) = runner {
		argv.extend(r.iter().cloned());
	}
	argv.push(bound.bound_exe.to_string_lossy().into_owned());
	argv.extend(args.iter().cloned());
	argv
}

/// Decision 3 local lease coordinator inside `rune-suite`.
///
/// Every live command (Cargo invocation, direct test executable, or shared
/// contract worker) holds its own lease. The stage's own slots are spent by
/// one command at a time, so concurrent Cargo invocations, a test run and
/// contract workers never spend the same slots.
/// - A runnable full-width test run (`width == own_capacity`) queues for the
///   stage's own slots. While any full-width run is queued, no new narrow work
///   takes an own slot. The queue head takes the available own slots and
///   borrows the remainder as a unit, holding nothing while waiting.
/// - Narrow work (`width < own_capacity`) takes own slots when no full-width
///   run is queued, or takes whole FIFO tokens from the shared pool when free
///   without a partial reservation.
/// - Cancellation removes queued waiters and wakes both classes immediately.
pub struct LeasePool {
	client: Option<Client>,
	own_capacity: usize,
	state: Mutex<LeaseState>,
	cv: Condvar,
}

struct LeaseState {
	own_free: usize,
	active_leases: usize,
	full_width_queue: VecDeque<u64>,
	next_waiter_id: u64,
	cancelled: bool,
	release_error: Option<String>,
}

pub struct Lease {
	pool: Arc<LeasePool>,
	own: usize,
	permit: Option<Permit<'static>>,
	released: bool,
}

impl Lease {
	/// Explicitly return this lease's stage slots and FIFO tokens, propagating
	/// any jobserver FIFO write error to the caller and recording it in the pool.
	pub fn release(mut self) -> Result<()> {
		self.released = true;
		let permit_res = self.permit.take().map(Permit::release).transpose();
		let mut st = self.pool.state.lock().unwrap();
		st.own_free += self.own;
		st.active_leases -= 1;
		if let Err(ref err) = permit_res {
			st.release_error.get_or_insert_with(|| format!("{err:#}"));
		}
		self.pool.cv.notify_all();
		permit_res.map(|_| ())
	}
}

impl Drop for Lease {
	fn drop(&mut self) {
		if self.released {
			return;
		}
		let permit_res = self.permit.take().map(Permit::release).transpose();
		let mut st = self.pool.state.lock().unwrap();
		st.own_free += self.own;
		st.active_leases -= 1;
		if let Err(err) = permit_res {
			st.release_error.get_or_insert_with(|| format!("{err:#}"));
		}
		self.pool.cv.notify_all();
	}
}

impl LeasePool {
	pub fn new(client: Option<Client>, standalone_capacity: usize) -> Arc<Self> {
		let own_capacity = match &client {
			Some(c) => c.held().max(1),
			None => standalone_capacity.max(1),
		};
		Arc::new(Self {
			client,
			own_capacity,
			state: Mutex::new(LeaseState {
				own_free: own_capacity,
				active_leases: 0,
				full_width_queue: VecDeque::new(),
				next_waiter_id: 1,
				cancelled: false,
				release_error: None,
			}),
			cv: Condvar::new(),
		})
	}

	pub fn cancel(&self) {
		let mut st = self.state.lock().unwrap();
		st.cancelled = true;
		st.full_width_queue.clear();
		self.cv.notify_all();
	}

	pub fn is_cancelled(&self) -> bool {
		self.state.lock().unwrap().cancelled
	}

	pub fn snapshot(&self) -> (usize, usize) {
		let st = self.state.lock().unwrap();
		(st.own_free, st.active_leases)
	}

	pub fn own_capacity(&self) -> usize {
		self.own_capacity
	}

	/// Block until at least one full-width test run is queued for the stage's
	/// own slots (or the pool is cancelled), allowing deterministic tests.
	pub fn wait_full_width_queued(&self) {
		let mut st = self.state.lock().unwrap();
		while st.full_width_queue.is_empty() && !st.cancelled {
			st = self.cv.wait(st).unwrap();
		}
	}

	/// Verify that no lease release failed, no waiter remains queued, and every
	/// stage slot has been returned.
	pub fn check_clean(&self) -> Result<()> {
		let st = self.state.lock().unwrap();
		if let Some(ref err) = st.release_error {
			bail!(value_error(&format!(
				"jobserver lease release failed: {err}"
			)));
		}
		ensure!(
			st.active_leases == 0
				&& st.full_width_queue.is_empty()
				&& st.own_free == self.own_capacity,
			"jobserver lease state not clean: own_free={}/{}, active={}, queued={}",
			st.own_free,
			self.own_capacity,
			st.active_leases,
			st.full_width_queue.len(),
		);
		Ok(())
	}

	/// Queue for a whole full-width lease, supplementing the stage's available
	/// slots from the shared pool. The stage must supply at least one slot.
	/// A queued request holds no slots or FIFO tokens until admitted.
	pub fn acquire_full_width_run(self: &Arc<Self>) -> Result<Lease> {
		let mut st = self.state.lock().unwrap();
		if st.cancelled {
			bail!(value_error(
				"rune-suite cancelled before queuing full-width run"
			));
		}
		let id = st.next_waiter_id;
		st.next_waiter_id += 1;
		st.full_width_queue.push_back(id);
		self.cv.notify_all();
		loop {
			if st.cancelled {
				st.full_width_queue.retain(|&w| w != id);
				self.cv.notify_all();
				bail!(value_error(
					"rune-suite cancelled while waiting for own slots"
				));
			}
			if st.full_width_queue.front() == Some(&id) && st.own_free != 0 {
				let own = st.own_free;
				let deficit = self.own_capacity - own;
				let permit = if deficit == 0 {
					None
				} else if let Some(client) = &self.client {
					match client.try_acquire(deficit) {
						Ok(Some(permit)) => Some(permit),
						Ok(None) => {
							// Sibling stages return FIFO tokens without notifying us.
							st = self
								.cv
								.wait_timeout(st, Duration::from_millis(20))
								.unwrap()
								.0;
							continue;
						}
						Err(error) => {
							st.full_width_queue.pop_front();
							self.cv.notify_all();
							return Err(error);
						}
					}
				} else {
					st = self.cv.wait(st).unwrap();
					continue;
				};
				st.full_width_queue.pop_front();
				st.own_free -= own;
				st.active_leases += 1;
				self.cv.notify_all();
				return Ok(Lease {
					pool: Arc::clone(self),
					own,
					permit,
					released: false,
				});
			}
			st = self.cv.wait(st).unwrap();
		}
	}

	/// Acquire a whole lease of `width` slots without holding a partial reservation.
	/// A full-width request (`width == own_capacity`) queues via
	/// [`Self::acquire_full_width_run`]. Narrower work takes own slots
	/// when no full-width run is queued, or takes whole FIFO tokens when free.
	pub fn acquire(self: &Arc<Self>, width: usize) -> Result<Lease> {
		ensure!(width > 0, "lease width must be positive");
		if width == self.own_capacity {
			return self.acquire_full_width_run();
		}
		if let Some(c) = &self.client {
			ensure!(
				width <= c.capacity(),
				"lease width {width} exceeds jobserver capacity {}",
				c.capacity()
			);
		}
		let mut st = self.state.lock().unwrap();
		loop {
			if st.cancelled {
				bail!(value_error("rune-suite cancelled while acquiring lease"));
			}
			let queue_empty = st.full_width_queue.is_empty();
			if queue_empty && st.own_free >= width {
				st.own_free -= width;
				st.active_leases += 1;
				return Ok(Lease {
					pool: Arc::clone(self),
					own: width,
					permit: None,
					released: false,
				});
			}
			match &self.client {
				None => {
					let take = width.min(self.own_capacity);
					if queue_empty && st.own_free >= take {
						st.own_free -= take;
						st.active_leases += 1;
						return Ok(Lease {
							pool: Arc::clone(self),
							own: take,
							permit: None,
							released: false,
						});
					}
					st = self.cv.wait(st).unwrap();
				}
				Some(client) => {
					// When a full-width run is queued, narrow work takes zero own
					// slots and may take `width` whole FIFO tokens when free.
					let take_own = if queue_empty {
						st.own_free.min(width)
					} else {
						0
					};
					let need_pool = width - take_own;
					drop(st);
					let permit = client.try_acquire(need_pool)?;
					st = self.state.lock().unwrap();
					if let Some(permit) = permit {
						if st.cancelled {
							drop(st);
							let _ = permit.release();
							bail!(value_error("rune-suite cancelled while acquiring lease"));
						}
						if take_own == 0
							|| (st.full_width_queue.is_empty() && st.own_free >= take_own)
						{
							st.own_free -= take_own;
							st.active_leases += 1;
							return Ok(Lease {
								pool: Arc::clone(self),
								own: take_own,
								permit: Some(permit),
								released: false,
							});
						}
						drop(st);
						permit.release()?;
						st = self.state.lock().unwrap();
						continue;
					}
					let (next_st, _) = self.cv.wait_timeout(st, Duration::from_millis(20)).unwrap();
					st = next_st;
				}
			}
		}
	}
}

#[cfg(test)]
mod lease_controls {
	use super::*;

	#[test]
	fn queued_full_width_runs_keep_fifo_order() {
		let pool = LeasePool::new(None, 4);
		let holder = pool.acquire(1).unwrap();
		let (admit, admitted) = std::sync::mpsc::channel();
		std::thread::scope(|scope| {
			for id in 0..2 {
				let worker_pool = Arc::clone(&pool);
				let admit = admit.clone();
				scope.spawn(move || {
					let lease = worker_pool.acquire_full_width_run().unwrap();
					admit.send(id).unwrap();
					lease.release().unwrap();
				});
				let state = pool.state.lock().unwrap();
				drop(
					pool.cv
						.wait_while(state, |state| state.full_width_queue.len() <= id)
						.unwrap(),
				);
			}
			holder.release().unwrap();
			assert_eq!(admitted.recv().unwrap(), 0);
			assert_eq!(admitted.recv().unwrap(), 1);
		});
		pool.check_clean().unwrap();
	}
}

/// Result of one guarded child command, always carrying reaped CPU-seconds even
/// when the command exited nonzero, timed out, or was cancelled and drained.
#[derive(Clone, Debug)]
pub struct CommandOutcome {
	pub status: i32,
	pub cpu_user_seconds: f64,
	pub cpu_system_seconds: f64,
	pub stopped: Option<String>,
}

/// Runs child commands under dedicated `guardian` subreapers so each command's
/// CPU-seconds come from command-owned reaping (Decision 5) and cancellation
/// drains every running child and descendant cleanly.
pub struct ChildRunner {
	guardian_exe: PathBuf,
	groups_dir: PathBuf,
	origin: Instant,
	stopper: Arc<Stopper>,
	records: Mutex<Vec<ChildTrace>>,
}

impl ChildRunner {
	pub fn new(guardian_exe: PathBuf, groups_dir: PathBuf, stopper: Arc<Stopper>) -> Result<Self> {
		fs::create_dir_all(&groups_dir)?;
		Ok(Self {
			guardian_exe,
			groups_dir,
			origin: Instant::now(),
			stopper,
			records: Mutex::new(Vec::new()),
		})
	}

	pub fn stopper(&self) -> &Arc<Stopper> {
		&self.stopper
	}

	pub fn records(&self) -> Vec<ChildTrace> {
		let mut out = self.records.lock().unwrap().clone();
		out.sort_by(|a, b| {
			a.started
				.total_cmp(&b.started)
				.then_with(|| a.ended.total_cmp(&b.ended))
				.then_with(|| a.kind.cmp(&b.kind))
				.then_with(|| a.label.cmp(&b.label))
		});
		out
	}

	#[allow(clippy::too_many_arguments)]
	pub fn run_command(
		&self,
		kind: &str,
		label: &str,
		command: &[String],
		cwd: &Path,
		env: &Environment,
		stdout: File,
		stderr: File,
		timeout: Duration,
		record: bool,
	) -> Result<CommandOutcome> {
		self.run_command_with_queue(
			kind, label, command, cwd, env, stdout, stderr, timeout, record, None, None,
		)
	}

	#[allow(clippy::too_many_arguments)]
	pub fn run_command_with_queue(
		&self,
		kind: &str,
		label: &str,
		command: &[String],
		cwd: &Path,
		env: &Environment,
		stdout: File,
		stderr: File,
		timeout: Duration,
		record: bool,
		queued: Option<f64>,
		acquired: Option<f64>,
	) -> Result<CommandOutcome> {
		let started = self
			.origin
			.elapsed()
			.as_secs_f64()
			.max(acquired.or(queued).unwrap_or(0.0));
		let env_vec: Vec<(OsString, OsString)> =
			env.iter().map(|(k, v)| (k.into(), v.into())).collect();
		let guarded = guardian::spawn(
			&self.guardian_exe,
			&self.groups_dir,
			command,
			cwd,
			&env_vec,
			stdout,
			stderr,
		)?;
		let proc_id = guarded.guardian().clone();
		if !self.stopper.enter(&proc_id) {
			let _ = guarded.stop();
		}
		let outcome = guarded.wait_until(Some(timeout), Some(&self.stopper.signal));
		self.stopper.leave(&proc_id);
		let outcome = outcome?;
		let ended = self.origin.elapsed().as_secs_f64().max(started);
		let cpu_user = outcome.cpu_user_seconds.unwrap_or(0.0);
		let cpu_sys = outcome.cpu_system_seconds.unwrap_or(0.0);
		if record {
			self.records.lock().unwrap().push(ChildTrace {
				kind: kind.to_owned(),
				label: label.to_owned(),
				queued,
				acquired,
				started,
				ended,
				cpu_user_seconds: cpu_user,
				cpu_system_seconds: cpu_sys,
			});
		}
		Ok(CommandOutcome {
			status: outcome.status,
			cpu_user_seconds: cpu_user,
			cpu_system_seconds: cpu_sys,
			stopped: outcome.stopped,
		})
	}

	/// Record a pre-aggregated child trace (e.g., one contract case combining
	/// its sequential discovery and execution guardians).
	pub fn push_record(&self, trace: ChildTrace) {
		self.records.lock().unwrap().push(trace);
	}
}

/// Adapter implementing `contracts::Process` over `ChildRunner` so every
/// contract case's commands run under dedicated guardians and accumulate
/// exact per-case CPU-seconds without mixing siblings — including on failure,
/// timeout, or cancellation.
struct GuardedContractProcess<'a> {
	runner: &'a ChildRunner,
	base_env: &'a Environment,
	cpu_acc: Mutex<(f64, f64)>,
}

impl<'a> GuardedContractProcess<'a> {
	fn new(runner: &'a ChildRunner, base_env: &'a Environment) -> Self {
		Self {
			runner,
			base_env,
			cpu_acc: Mutex::new((0.0, 0.0)),
		}
	}

	fn take_cpu(&self) -> (f64, f64) {
		let mut g = self.cpu_acc.lock().unwrap();
		let val = *g;
		*g = (0.0, 0.0);
		val
	}
}

impl ContractProcess for GuardedContractProcess<'_> {
	fn run(&self, call: &ContractCall) -> Result<i32> {
		let create = |path: &Path| {
			OpenOptions::new()
				.write(true)
				.create_new(true)
				.open(path)
				.with_context(|| format!("create {}", path.display()))
		};
		let stdout = create(&call.stdout)?;
		let stderr = match &call.stderr {
			Some(path) => create(path)?,
			None => stdout.try_clone()?,
		};
		let env = call.env.as_ref().unwrap_or(self.base_env);
		let outcome = self.runner.run_command(
			"contract case",
			&call.stdout.display().to_string(),
			&call.command,
			&call.cwd,
			env,
			stdout,
			stderr,
			call.timeout,
			false,
		)?;
		// Always accumulate CPU before checking stop/exit so failed or
		// cancelled contract cases still report their exact reaped CPU.
		{
			let mut acc = self.cpu_acc.lock().unwrap();
			acc.0 += outcome.cpu_user_seconds;
			acc.1 += outcome.cpu_system_seconds;
		}
		if let Some(stopped) = outcome.stopped {
			bail!(value_error(&format!(
				"{}: {stopped}",
				call.stdout.display()
			)));
		}
		if call.check && outcome.status != 0 {
			bail!(child::raise(
				"CalledProcessError",
				&format!(
					"Command '{}' returned non-zero exit status {}.",
					crate::failure::python_repr(&json!(call.command)),
					outcome.status
				)
			));
		}
		Ok(outcome.status)
	}
}

/// Signal flag installed so `SIGTERM` / `SIGINT` drains all inner guardians
/// and lets `Lease::drop` return every jobserver token cleanly.
static STAGE_SIGNAL: AtomicBool = AtomicBool::new(false);

extern "C" fn on_stage_signal(_sig: libc::c_int) {
	STAGE_SIGNAL.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
	STAGE_SIGNAL.store(false, Ordering::SeqCst);
	// SAFETY: simple async-signal-safe atomic flag setter.
	unsafe {
		libc::signal(
			libc::SIGTERM,
			on_stage_signal as *const () as libc::sighandler_t,
		);
		libc::signal(
			libc::SIGINT,
			on_stage_signal as *const () as libc::sighandler_t,
		);
	}
}

/// Output of running `rune-suite` with separated builds, test runs, and contracts.
pub struct RuneSuiteOutcome {
	pub checks: Vec<Value>,
	pub contracts: Value,
	pub children: Vec<ChildTrace>,
	pub launch_accounting: Value,
}

fn allocate_short_scratch_dir(child_env: &Environment) -> Result<PathBuf> {
	let parent = child_env
		.get("TMPDIR")
		.filter(|s| !s.is_empty())
		.map(PathBuf::from)
		.unwrap_or_else(std::env::temp_dir);
	let work_dir = parent.join(format!("rnx-rune-suite-work-{}", invocation_id()));
	fs::create_dir_all(&work_dir)
		.with_context(|| format!("create rune-suite scratch {}", work_dir.display()))?;
	Ok(work_dir)
}

/// Place bulk bound executable/library copies inside the accounted build area
/// rather than `TMPDIR`, so scoped or tmpfs-backed `TMPDIR` never absorbs bulk
/// copies.
pub(crate) fn allocate_bound_copy_root(root: &Path, child_env: &Environment) -> Result<PathBuf> {
	let id = format!("rune-suite-bound-{}", invocation_id());
	let dir = if let Some(checkout) = child_env
		.get("RNX_FINAL_BUILD_CHECKOUT")
		.filter(|s| !s.is_empty())
	{
		Path::new(checkout).join("target/final-builds").join(id)
	} else if let Some(td) = child_env.get("CARGO_TARGET_DIR").filter(|s| !s.is_empty()) {
		Path::new(td).join(id)
	} else {
		root.join("target").join(id)
	};
	fs::create_dir_all(&dir)
		.with_context(|| format!("create bound copy root {}", dir.display()))?;
	Ok(dir)
}

fn is_tmpfs(path: &Path) -> bool {
	use std::ffi::CString;
	use std::os::unix::ffi::OsStrExt as _;
	let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) else {
		return false;
	};
	let mut stat = std::mem::MaybeUninit::<libc::statfs>::zeroed();
	// SAFETY: valid CString and MaybeUninit<statfs>.
	if unsafe { libc::statfs(cpath.as_ptr(), stat.as_mut_ptr()) } != 0 {
		return false;
	}
	// SAFETY: statfs succeeded.
	let stat = unsafe { stat.assume_init() };
	stat.f_type == libc::TMPFS_MAGIC
}

struct CopyAccounting {
	bound_root: PathBuf,
	device_id: u64,
	on_tmpfs: bool,
	live_bytes: u64,
	peak_live_bytes: u64,
	total_copied_bytes: u64,
}

impl CopyAccounting {
	fn new(bound_root: &Path) -> Result<Self> {
		use std::os::unix::fs::MetadataExt as _;
		let device_id = fs::metadata(bound_root)?.dev();
		Ok(Self {
			bound_root: bound_root.to_path_buf(),
			device_id,
			on_tmpfs: is_tmpfs(bound_root),
			live_bytes: 0,
			peak_live_bytes: 0,
			total_copied_bytes: 0,
		})
	}

	fn reserve_in_flight(&mut self, bytes: u64) {
		self.live_bytes += bytes;
		if self.live_bytes > self.peak_live_bytes {
			self.peak_live_bytes = self.live_bytes;
		}
	}

	fn finish_in_flight(&mut self, reserved: u64, actual: u64) {
		self.live_bytes = self.live_bytes.saturating_sub(reserved) + actual;
		self.total_copied_bytes += actual;
		if self.live_bytes > self.peak_live_bytes {
			self.peak_live_bytes = self.live_bytes;
		}
	}

	fn release_live(&mut self, bytes: u64) {
		self.live_bytes = self.live_bytes.saturating_sub(bytes);
	}

	fn to_json(&self) -> Value {
		json!({
			"schema": 1,
			"bound_root": self.bound_root.to_string_lossy(),
			"device_id": self.device_id,
			"on_tmpfs": self.on_tmpfs,
			"peak_live_copy_bytes": self.peak_live_bytes,
			"peak_live_copy_bytes_includes_in_flight": true,
			"total_copied_bytes": self.total_copied_bytes,
			"remaining_live_copy_bytes": self.live_bytes,
		})
	}
}

pub(crate) fn preserve_build_diagnostics(
	build_log: &Path,
	build_err: &Path,
	dest: &Path,
) -> Result<()> {
	let mut diag = String::new();
	if let Ok(json_text) = fs::read_to_string(build_log) {
		for line in json_text.lines() {
			if line.starts_with('{') {
				if let Ok(msg) = serde_json::from_str::<Value>(line)
					&& let Some(rendered) = msg["message"]["rendered"].as_str()
				{
					diag.push_str(rendered);
				}
			} else if !line.is_empty() {
				diag.push_str(line);
				diag.push('\n');
			}
		}
	}
	if let Ok(err_text) = fs::read_to_string(build_err) {
		if !diag.is_empty() && !diag.ends_with('\n') {
			diag.push('\n');
		}
		diag.push_str(&err_text);
	}
	fs::write(dest, diag.as_bytes())
		.with_context(|| format!("write build diagnostics {}", dest.display()))?;
	Ok(())
}

pub(crate) fn read_from_offset(path: &Path, offset: u64) -> Result<String> {
	let mut file = File::open(path).with_context(|| format!("read {}", path.display()))?;
	file.seek(SeekFrom::Start(offset))?;
	let mut buf = Vec::new();
	file.read_to_end(&mut buf)?;
	Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Run the full `rune-suite` stage (all 12 commands + 50 native contract cases)
/// following Decisions 2, 3, and 5.
pub fn run_rune_suite(
	root: &Path,
	out: &Path,
	stage_env: &Environment,
	child_env: &Environment,
) -> Result<RuneSuiteOutcome> {
	let root = fs::canonicalize(root)?;
	let commands = crate::catalogue::recipes("rune-suite", &root)?;
	ensure!(!commands.is_empty(), "empty rune-suite recipe");
	let guardian_exe = fs::canonicalize("/proc/self/exe")?;
	run_suite_engine(
		&root,
		out,
		&commands,
		stage_env,
		child_env,
		&guardian_exe,
		true,
	)
}

/// Run an explicit list of `cargo test` commands using the exact production
/// separated build/list/run pipeline, build-area copy root, failure diagnostic
/// preservation, and `CHILDREN.json` / `LAUNCH_ACCOUNTING.json` outputs.
pub fn run_separated_commands(
	root: &Path,
	out: &Path,
	commands: &[Vec<String>],
	stage_env: &Environment,
	child_env: &Environment,
	guardian_exe: &Path,
) -> Result<(Vec<Value>, Vec<ChildTrace>)> {
	ensure!(!commands.is_empty(), "empty separated command list");
	let root = fs::canonicalize(root)?;
	let guardian_exe = fs::canonicalize(guardian_exe)?;
	let outcome = run_suite_engine(
		&root,
		out,
		commands,
		stage_env,
		child_env,
		&guardian_exe,
		false,
	)?;
	Ok((outcome.checks, outcome.children))
}

/// Same as `run_separated_commands`, with native contracts enabled (reading
/// `tools/column/native_contracts_manifest.json` from `root`) so controls can
/// exercise Cargo fallback with contract binary handoff enabled.
pub fn run_separated_commands_with_contracts(
	root: &Path,
	out: &Path,
	commands: &[Vec<String>],
	stage_env: &Environment,
	child_env: &Environment,
	guardian_exe: &Path,
) -> Result<RuneSuiteOutcome> {
	ensure!(!commands.is_empty(), "empty separated command list");
	let root = fs::canonicalize(root)?;
	let guardian_exe = fs::canonicalize(guardian_exe)?;
	run_suite_engine(
		&root,
		out,
		commands,
		stage_env,
		child_env,
		&guardian_exe,
		true,
	)
}

fn run_suite_engine(
	root: &Path,
	out: &Path,
	commands: &[Vec<String>],
	stage_env: &Environment,
	child_env: &Environment,
	guardian_exe: &Path,
	with_contracts: bool,
) -> Result<RuneSuiteOutcome> {
	install_signal_handlers();

	let work_dir = allocate_short_scratch_dir(child_env)?;
	let build_logs_dir = work_dir.join("builds");
	let groups_dir = match child_env.get("RNX_FINAL_GROUPS").filter(|g| !g.is_empty()) {
		Some(groups) => PathBuf::from(groups),
		None => work_dir.join("guards"),
	};
	fs::create_dir_all(&build_logs_dir)?;
	fs::create_dir_all(&groups_dir)?;

	let bound_root = allocate_bound_copy_root(root, child_env)?;
	let copy_accounting = Arc::new(Mutex::new(CopyAccounting::new(&bound_root)?));

	let stopper = Arc::new(Stopper::default());
	let runner = Arc::new(ChildRunner::new(
		guardian_exe.to_path_buf(),
		groups_dir,
		Arc::clone(&stopper),
	)?);

	// Signal monitor thread: translates SIGTERM/SIGINT into stopper + lease cancel.
	let sig_done = Arc::new(AtomicBool::new(false));
	let client = Client::from_environment(
		child_env.get("MAKEFLAGS").map(String::as_str),
		child_env.get("RNX_FINAL_STAGE_TOKENS").map(String::as_str),
	)?;
	let lease_pool = LeasePool::new(client, scheduler::TEST_THREADS);

	let sig_monitor = {
		let stopper = Arc::clone(&stopper);
		let lease_pool = Arc::clone(&lease_pool);
		let sig_done = Arc::clone(&sig_done);
		std::thread::spawn(move || {
			while !sig_done.load(Ordering::SeqCst) {
				if STAGE_SIGNAL.load(Ordering::SeqCst) {
					lease_pool.cancel();
					stopper.stop();
					return;
				}
				std::thread::sleep(Duration::from_millis(20));
			}
		})
	};

	let result = run_rune_suite_inner(
		root,
		out,
		&build_logs_dir,
		&bound_root,
		&copy_accounting,
		stage_env,
		child_env,
		commands,
		guardian_exe,
		&runner,
		&lease_pool,
		&stopper,
		with_contracts,
	);

	sig_done.store(true, Ordering::SeqCst);
	let _ = sig_monitor.join();
	let children = runner.records();
	let children_res = atomic_json(&out.join("CHILDREN.json"), &children)
		.with_context(|| format!("write {}", out.join("CHILDREN.json").display()));
	let short_cleanup_res = fs::remove_dir_all(&work_dir)
		.with_context(|| format!("remove rune-suite scratch {}", work_dir.display()));
	let bound_cleanup_res = fs::remove_dir_all(&bound_root)
		.with_context(|| format!("remove bound copy root {}", bound_root.display()));
	let launch_accounting = copy_accounting.lock().unwrap().to_json();
	let accounting_res = atomic_json(&out.join("LAUNCH_ACCOUNTING.json"), &launch_accounting)
		.with_context(|| format!("write {}", out.join("LAUNCH_ACCOUNTING.json").display()));
	let lease_res = lease_pool.check_clean();

	let (checks, contracts) = result?;
	children_res?;
	short_cleanup_res?;
	bound_cleanup_res?;
	accounting_res?;
	lease_res?;
	Ok(RuneSuiteOutcome {
		checks,
		contracts,
		children,
		launch_accounting,
	})
}

struct ContractSetup {
	manifest: Value,
	contract_features: String,
	contract_source: String,
	contract_bulk: PathBuf,
	contract_started: Instant,
	cases: Vec<Value>,
	shared_order: Vec<usize>,
	excl_indices: Vec<usize>,
}

#[allow(clippy::too_many_arguments)]
fn run_rune_suite_inner(
	root: &Path,
	out: &Path,
	build_logs_dir: &Path,
	bound_root: &Path,
	copy_accounting: &Arc<Mutex<CopyAccounting>>,
	stage_env: &Environment,
	child_env: &Environment,
	commands: &[Vec<String>],
	guardian_exe: &Path,
	runner: &Arc<ChildRunner>,
	lease_pool: &Arc<LeasePool>,
	stopper: &Arc<Stopper>,
	with_contracts: bool,
) -> Result<(Vec<Value>, Value)> {
	let debug_release_marker = stage_env
		.get(crate::controller::DEBUG_RELEASE)
		.map(PathBuf::from);

	// Partition commands into root debug lane vs engine-dev lane, preserving exact indices.
	let mut debug_indices = Vec::new();
	let mut edev_indices = Vec::new();
	for (i, cmd) in commands.iter().enumerate() {
		let is_root_debug = match build_targets::lookup(child_env, root, cmd)? {
			Some(route) => route.is_root_debug(),
			None => scheduler::profile(cmd) == "debug",
		};
		if is_root_debug {
			debug_indices.push(i);
		} else {
			edev_indices.push(i);
		}
	}

	let contract_setup = if with_contracts {
		let manifest = crate::selection::native_manifest(root)?;
		let contract_features = contracts::manifest_contract_features(&manifest)?;
		let contract_source = child::source(root)?;
		let contract_bulk = crate::producer::assigned_root(
			"RNX_FINAL_CONTRACT_ROOT",
			&out.join("contract-payload"),
			child_env,
		)?;
		match fs::create_dir(&contract_bulk) {
			Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e.into()),
			_ => {}
		}
		// Standalone memory headroom check (matches contracts::run_with_target).
		if child_env
			.get("MAKEFLAGS")
			.and_then(|f| job_budget::fifo::inherited_width(f))
			.is_none()
		{
			let obs = job_budget::memory::observe(&job_budget::memory::Sources::default())?;
			let headroom = match obs.ancestor_headroom_bytes {
				0 => u64::MAX,
				h => h,
			};
			if obs.mem_available_bytes.min(headroom) < 4 * 1024 * 1024 * 1024 {
				bail!(value_error(
					"native contract admission needs 4 GiB memory headroom"
				));
			}
		}
		let contract_started = Instant::now();
		let cases: Vec<Value> = manifest["cases"].as_array().cloned().unwrap_or_default();
		let shared_order = contracts::shared_dispatch_order(&cases);
		let excl_indices: Vec<usize> = cases
			.iter()
			.enumerate()
			.filter_map(|(i, c)| crate::failure::truthy(&c["exclusive"]).then_some(i))
			.collect();
		Some(ContractSetup {
			manifest,
			contract_features,
			contract_source,
			contract_bulk,
			contract_started,
			cases,
			shared_order,
			excl_indices,
		})
	} else {
		None
	};

	// Query toolchain runtime info and workspace package metadata under a 1-slot lease.
	let (toolchain_info, pkg_metadata) = {
		let meta_lease = lease_pool.acquire(1)?;
		let tc = ToolchainRuntimeInfo::query(Some(crate::catalogue::stable_toolchain()), child_env);
		let mut manifests = BTreeSet::new();
		for cmd in commands {
			if let Ok(parsed) = ParsedTestCommand::parse(cmd) {
				manifests.insert(root.join(&parsed.manifest_path));
			}
		}
		let mut all_meta = BTreeMap::new();
		let meta_res: Result<()> = (|| {
			for manifest_path in manifests {
				if manifest_path.is_file() {
					let map = load_workspace_metadata(
						&manifest_path,
						Some(crate::catalogue::stable_toolchain()),
						child_env,
					)?;
					all_meta.extend(map);
				}
			}
			Ok(())
		})();
		let rel = meta_lease.release();
		let tc = tc?;
		meta_res?;
		rel?;
		(Arc::new(tc), Arc::new(all_meta))
	};

	// Shared state for results, errors, and contract binary handoff.
	let check_rows: Arc<Mutex<Vec<Option<Value>>>> =
		Arc::new(Mutex::new(vec![None; commands.len()]));
	let contract_rows: Arc<Mutex<Vec<Option<Value>>>> =
		Arc::new(Mutex::new(vec![
			None;
			contract_setup
				.as_ref()
				.map_or(0, |s| s.cases.len())
		]));
	let first_error: Arc<Mutex<Option<anyhow::Error>>> = Arc::new(Mutex::new(None));
	let fail_all = |err: anyhow::Error| {
		let mut slot = first_error.lock().unwrap();
		if slot.is_none() {
			*slot = Some(err);
		}
		lease_pool.cancel();
		stopper.stop();
	};

	// Channel / condvar to hand verified `(binary, receipt)` to shared contract workers.
	type ContractHandoff = (Mutex<Option<Result<(PathBuf, PathBuf), String>>>, Condvar);
	let contract_ready: Arc<ContractHandoff> = Arc::new((Mutex::new(None), Condvar::new()));
	let contract_handed_off = Arc::new(AtomicBool::new(false));

	// Shared context for spawned test-run tasks.
	let test_ctx = Arc::new(TestTaskContext {
		check_rows: Arc::clone(&check_rows),
		first_error: Arc::clone(&first_error),
		runner: Arc::clone(runner),
		lease_pool: Arc::clone(lease_pool),
		stopper: Arc::clone(stopper),
		toolchain: Arc::clone(&toolchain_info),
		pkg_metadata: Arc::clone(&pkg_metadata),
		copy_accounting: Arc::clone(copy_accounting),
		out: out.to_path_buf(),
		child_env: child_env.clone(),
	});

	// Helper to run one Cargo build (`--no-run --message-format=json`) on its build lane.
	let build_one = |idx: usize,
	                 parsed: &ParsedTestCommand,
	                 extra_env: &[(String, String)]|
	 -> Result<(BuiltArtifacts, PathBuf, PathBuf)> {
		let lease = lease_pool.acquire(1)?;
		let build_log = build_logs_dir.join(format!("{idx}-build.json"));
		let build_err = build_logs_dir.join(format!("{idx}-build.stderr.log"));
		let route = build_targets::lookup(child_env, root, &parsed.build_command)?;
		let target_dir = route
			.as_ref()
			.map(|r| r.target.clone())
			.or_else(|| parsed.target_dir_flag.clone())
			.or_else(|| {
				child_env
					.get("CARGO_TARGET_DIR")
					.filter(|s| !s.is_empty())
					.map(PathBuf::from)
			})
			.unwrap_or_else(|| root.join("target"));
		let profile_dir = match &parsed.target_triple {
			Some(t) => target_dir.join(t).join(&parsed.profile),
			None => target_dir.join(&parsed.profile),
		};
		let wrapped;
		let argv: &[String] = if let Some(ref r) = route {
			wrapped = r.wrap(guardian_exe, &parsed.build_command)?;
			wrapped.as_slice()
		} else {
			parsed.build_command.as_slice()
		};
		let mut b_env = child_env.clone();
		for (k, v) in extra_env {
			b_env.insert(k.clone(), v.clone());
		}
		let stdout = OpenOptions::new()
			.write(true)
			.create_new(true)
			.open(&build_log)?;
		let stderr = OpenOptions::new()
			.write(true)
			.create_new(true)
			.open(&build_err)?;
		let outcome = runner.run_command(
			"build",
			&format!("cmd-{idx}"),
			argv,
			root,
			&b_env,
			stdout,
			stderr,
			Duration::from_secs(10800),
			true,
		);
		let release_res = lease.release();
		let outcome = outcome?;
		release_res?;
		if let Some(stopped) = outcome.stopped {
			let _ = preserve_build_diagnostics(
				&build_log,
				&build_err,
				&out.join(format!("{idx}-discovery.log")),
			);
			bail!(value_error(&format!("cmd-{idx}: {stopped}")));
		}
		if outcome.status != 0 {
			preserve_build_diagnostics(
				&build_log,
				&build_err,
				&out.join(format!("{idx}-discovery.log")),
			)?;
			bail!(value_error(&format!(
				"Command {argv:?} returned non-zero exit status {}.",
				outcome.status
			)));
		}
		let json_text =
			fs::read_to_string(&build_log).with_context(|| build_log.display().to_string())?;
		let built = match parse_test_artifacts(
			&json_text,
			parsed,
			route.as_ref().map(|r| r.target.as_path()),
		) {
			Ok(built) => built,
			Err(err) => {
				let _ = preserve_build_diagnostics(
					&build_log,
					&build_err,
					&out.join(format!("{idx}-discovery.log")),
				);
				return Err(err);
			}
		};
		Ok((built, target_dir, profile_dir))
	};

	// Helper to run one command directly through Cargo (doc tests or fail-closed
	// Cargo config fallbacks such as `--config`, `[env]`, or `cfg(...)` runner).
	let run_cargo_test_command =
		|idx: usize, parsed: &ParsedTestCommand, extra_env: &[(String, String)]| -> Result<Value> {
			let cmd = &parsed.original;
			let kind = if parsed.is_doc { "doc test" } else { "run" };
			let mut b_env = child_env.clone();
			for (k, v) in extra_env {
				b_env.insert(k.clone(), v.clone());
			}
			let split = cmd.iter().position(|a| a == "--").unwrap_or(cmd.len());
			let base = &cmd[..split];

			// 1. Discovery through Cargo (`-- ... --list`, 1-slot lease).
			let mut list_cmd = base.to_vec();
			list_cmd.push("--".into());
			let mut i = 0;
			while i < parsed.libtest_args.len() {
				let a = &parsed.libtest_args[i];
				if a == "--test-threads" {
					i += 2;
					continue;
				}
				if a.starts_with("--test-threads=") || a == "--list" {
					i += 1;
					continue;
				}
				list_cmd.push(a.clone());
				i += 1;
			}
			list_cmd.push("--list".into());
			let disc_log = out.join(format!("{idx}-discovery.log"));
			{
				let lease = lease_pool.acquire(1)?;
				let wrapped;
				let argv: &[String] =
					if let Some(r) = build_targets::lookup(child_env, root, &list_cmd)? {
						wrapped = r.wrap(guardian_exe, &list_cmd)?;
						wrapped.as_slice()
					} else {
						list_cmd.as_slice()
					};
				let f = OpenOptions::new()
					.write(true)
					.create_new(true)
					.open(&disc_log)?;
				let err = File::create_new(out.join(format!("{idx}-discovery.stderr.log")))?;
				let list_kind = if parsed.is_doc { "doc test" } else { "list" };
				let outcome = runner.run_command(
					list_kind,
					&format!("cmd-{idx}-list"),
					argv,
					root,
					&b_env,
					f,
					err,
					Duration::from_secs(10800),
					true,
				);
				let rel = lease.release();
				let outcome = outcome?;
				rel?;
				if let Some(stopped) = outcome.stopped {
					bail!(value_error(&format!("cmd-{idx}-list: {stopped}")));
				}
				if outcome.status != 0 {
					bail!(value_error(&format!(
						"Command {argv:?} returned non-zero exit status {}.",
						outcome.status
					)));
				}
			}
			let names = discovered(&String::from_utf8_lossy(&fs::read(&disc_log)?))?;

			// 2. Execution through Cargo (`-- ... --test-threads=N`, full thread-width lease).
			let mut run_cmd = base.to_vec();
			let threads = parsed.test_threads;
			run_cmd.push("--".into());
			run_cmd.extend(parsed.libtest_args.iter().cloned());
			if parse_test_threads(&parsed.libtest_args).is_none() {
				run_cmd.push(format!("--test-threads={threads}"));
			}
			let test_log = out.join(format!("{idx}-test.log"));
			{
				let queued_at = runner.origin.elapsed().as_secs_f64();
				let lease = lease_pool.acquire(threads)?;
				let acquired_at = runner.origin.elapsed().as_secs_f64().max(queued_at);
				let wrapped;
				let argv: &[String] =
					if let Some(r) = build_targets::lookup(child_env, root, &run_cmd)? {
						wrapped = r.wrap(guardian_exe, &run_cmd)?;
						wrapped.as_slice()
					} else {
						run_cmd.as_slice()
					};
				let f = OpenOptions::new()
					.write(true)
					.create_new(true)
					.open(&test_log)?;
				let err = f.try_clone()?;
				let outcome = runner.run_command_with_queue(
					kind,
					&format!("cmd-{idx}-run"),
					argv,
					root,
					&b_env,
					f,
					err,
					Duration::from_secs(10800),
					true,
					Some(queued_at),
					Some(acquired_at),
				);
				let rel = lease.release();
				let outcome = outcome?;
				rel?;
				if let Some(stopped) = outcome.stopped {
					bail!(value_error(&format!("cmd-{idx}-run: {stopped}")));
				}
				if outcome.status != 0 {
					bail!(value_error(&format!(
						"Command {argv:?} returned non-zero exit status {}.",
						outcome.status
					)));
				}
			}
			let output = String::from_utf8_lossy(&fs::read(&test_log)?).into_owned();
			let passed = if parsed.is_doc {
				let passed = executed(&output)?;
				let twins = crate::catalogue::TWINS
					.iter()
					.find(|(s, _)| Some(*s) == cmd.last().map(String::as_str))
					.map(|(_, n)| *n);
				if twins != Some(names.len()) || passed != names.len() as u64 {
					bail!(value_error(
						"API boundary requires both compiling and compile-fail twins"
					));
				}
				passed
			} else if cmd
				.last()
				.is_some_and(|s| s == crate::catalogue::OPTIMIZED_CORE_FEATURES)
			{
				stage::optimized_core_passed(&names, &output)?
			} else {
				crate::child::libtest_passed(&names, &output)?
			};
			Ok(json!({
				"command": cmd,
				"discovered": names,
				"passed": passed,
			}))
		};

	// Resolve runner policy from cwd (workspace invocation root) only, matching Cargo.
	let runner_policy_for =
		|parsed: &ParsedTestCommand, extra_env: &[(String, String)]| -> Result<RunnerPolicy> {
			let triple = parsed
				.target_triple
				.as_deref()
				.unwrap_or(&toolchain_info.host);
			let mut env = child_env.clone();
			for (k, v) in extra_env {
				env.insert(k.clone(), v.clone());
			}
			resolve_runner_policy(triple, root, parsed.has_config_flag, &env)
		};

	// Verify and hand off the prebuilt execution-serde binary for native contracts,
	// charging a 1-slot lease for `readelf` and discovery (Decision 3).
	let maybe_handoff_contract =
		|cmd: &[String], parsed: &ParsedTestCommand, built: &BuiltArtifacts| -> Result<()> {
			let Some(ref setup) = contract_setup else {
				return Ok(());
			};
			let is_contract_cmd = cmd
				.windows(2)
				.any(|w| w[0] == "--features" && w[1] == setup.contract_features);
			if !is_contract_cmd || contract_handed_off.load(Ordering::SeqCst) {
				return Ok(());
			}
			let verify_lease = lease_pool.acquire(1)?;
			let started = runner.origin.elapsed().as_secs_f64();
			let contract_proc = GuardedContractProcess::new(runner, child_env);
			let verified = contracts::verify_prebuilt_binary(
				root,
				&setup.contract_bulk,
				&setup.manifest,
				&built.tests,
				&parsed.build_command,
				&contract_proc,
			);
			let ended = runner.origin.elapsed().as_secs_f64().max(started);
			let (u, s) = contract_proc.take_cpu();
			runner.push_record(ChildTrace {
				kind: "list".into(),
				label: "contracts-prebuilt-list".into(),
				queued: None,
				acquired: None,
				started,
				ended,
				cpu_user_seconds: u,
				cpu_system_seconds: s,
			});
			let rel = verify_lease.release();
			match verified {
				Ok(pair) => {
					rel?;
					contract_handed_off.store(true, Ordering::SeqCst);
					let (lock, cv) = &*contract_ready;
					*lock.lock().unwrap() = Some(Ok(pair));
					cv.notify_all();
					Ok(())
				}
				Err(err) => {
					let (lock, cv) = &*contract_ready;
					*lock.lock().unwrap() = Some(Err(format!("{err:#}")));
					cv.notify_all();
					Err(err)
				}
			}
		};

	let needs_contract_handoff = |cmd: &[String]| -> bool {
		let Some(ref setup) = contract_setup else {
			return false;
		};
		!contract_handed_off.load(Ordering::SeqCst)
			&& cmd
				.windows(2)
				.any(|w| w[0] == "--features" && w[1] == setup.contract_features)
	};

	// Phase 0 (Decision 2 debug-first): The debug build has `rune-suite` to itself
	// until it builds, binds its immutable snapshot, and releases the root debug
	// lane. No engine-dev build and no shared contract case is dispatched before
	// that release. Once released, the debug command's test run overlaps with
	// engine-dev builds and shared contract workers.
	let mut pending_debug_tests = Vec::new();
	for &idx in &debug_indices {
		if lease_pool.is_cancelled() {
			break;
		}
		let cmd = &commands[idx];
		let res = (|| -> Result<()> {
			let extra = stage::probe_environment(cmd, child_env)?;
			let parsed = ParsedTestCommand::parse(cmd)?;
			let policy = runner_policy_for(&parsed, &extra)?;
			let fallback = matches!(policy, RunnerPolicy::FallbackToCargo(_));
			if parsed.is_doc || (fallback && !needs_contract_handoff(cmd)) {
				let row = run_cargo_test_command(idx, &parsed, &extra)?;
				check_rows.lock().unwrap()[idx] = Some(row);
			} else {
				let (built, target_dir, profile_dir) = build_one(idx, &parsed, &extra)?;
				maybe_handoff_contract(cmd, &parsed, &built)?;
				let RunnerPolicy::Direct(cfg_runner) = policy else {
					let row = run_cargo_test_command(idx, &parsed, &extra)?;
					check_rows.lock().unwrap()[idx] = Some(row);
					return Ok(());
				};
				if built.unsupported_runtime_reason.is_some() {
					let row = run_cargo_test_command(idx, &parsed, &extra)?;
					check_rows.lock().unwrap()[idx] = Some(row);
					return Ok(());
				}
				let snap = bound_root.join(format!("cmd-{idx}"));
				let (bound, snap_bytes) = bind_artifacts_accounted(
					&built,
					&snap,
					&target_dir,
					&profile_dir,
					Some(copy_accounting),
				)?;
				pending_debug_tests.push((idx, parsed, bound, snap, snap_bytes, cfg_runner, extra));
			}
			Ok(())
		})();
		if let Err(err) = res {
			fail_all(err);
			break;
		}
	}
	// Release root `target/debug` immediately after all debug writers and producer
	// marks are complete and the immutable snapshot is bound, BEFORE dispatching
	// any engine-dev build or shared contract worker.
	if let Some(ref marker) = debug_release_marker
		&& !lease_pool.is_cancelled()
		&& let Err(err) = OpenOptions::new()
			.write(true)
			.open(marker)
			.and_then(|mut f| f.write_all(b"released"))
	{
		fail_all(err.into());
	}

	// Phase 1: Overlap the debug command's bound test run with engine-dev builds,
	// engine-dev test runs, doc tests, and the 49 shared native contract workers.
	if !lease_pool.is_cancelled() {
		std::thread::scope(|scope| {
			for (idx, parsed, bound, snap, snap_bytes, cfg_runner, extra) in pending_debug_tests {
				let ctx = Arc::clone(&test_ctx);
				scope.spawn(move || {
					run_bound_test_task(
						&ctx, idx, parsed, bound, snap, snap_bytes, cfg_runner, extra,
					)
				});
			}

			// Thread B: engine-dev lane (`[1..11]`), building sequentially while
			// test runs & shared contracts overlap.
			scope.spawn(|| {
				for &idx in &edev_indices {
					if lease_pool.is_cancelled() {
						break;
					}
					let cmd = &commands[idx];
					let res = (|| -> Result<()> {
						let extra = stage::probe_environment(cmd, child_env)?;
						let parsed = ParsedTestCommand::parse(cmd)?;
						let policy = runner_policy_for(&parsed, &extra)?;
						let fallback = matches!(policy, RunnerPolicy::FallbackToCargo(_));
						if parsed.is_doc || (fallback && !needs_contract_handoff(cmd)) {
							let row = run_cargo_test_command(idx, &parsed, &extra)?;
							check_rows.lock().unwrap()[idx] = Some(row);
						} else {
							let (built, target_dir, profile_dir) = build_one(idx, &parsed, &extra)?;
							maybe_handoff_contract(cmd, &parsed, &built)?;
							let RunnerPolicy::Direct(cfg_runner) = policy else {
								let row = run_cargo_test_command(idx, &parsed, &extra)?;
								check_rows.lock().unwrap()[idx] = Some(row);
								return Ok(());
							};
							if built.unsupported_runtime_reason.is_some() {
								let row = run_cargo_test_command(idx, &parsed, &extra)?;
								check_rows.lock().unwrap()[idx] = Some(row);
								return Ok(());
							}
							let snap = bound_root.join(format!("cmd-{idx}"));
							let (bound, snap_bytes) = bind_artifacts_accounted(
								&built,
								&snap,
								&target_dir,
								&profile_dir,
								Some(copy_accounting),
							)?;
							let ctx = Arc::clone(&test_ctx);
							scope.spawn(move || {
								run_bound_test_task(
									&ctx, idx, parsed, bound, snap, snap_bytes, cfg_runner, extra,
								)
							});
						}
						Ok(())
					})();
					if let Err(err) = res {
						fail_all(err);
						break;
					}
				}
				// Wake shared contract dispatcher if contracts were never handed off (error/cancel).
				let (lock, cv) = &*contract_ready;
				let mut guard = lock.lock().unwrap();
				if guard.is_none() {
					*guard = Some(Err(
						"execution-serde test binary was not produced".to_owned()
					));
					cv.notify_all();
				}
			});

			// Thread C: shared contract workers — start immediately once `[1]`'s binary is verified!
			if let Some(ref setup) = contract_setup {
				scope.spawn(|| {
					let pair = {
						let (lock, cv) = &*contract_ready;
						let mut g = lock.lock().unwrap();
						while g.is_none() {
							g = cv.wait(g).unwrap();
						}
						g.clone().unwrap()
					};
					let Ok((binary, receipt)) = pair else {
						return;
					};
					if setup.shared_order.is_empty() || lease_pool.is_cancelled() {
						return;
					}
					let width = match contracts::stage_case_width(child_env) {
						Ok(w) => w.min(setup.shared_order.len()),
						Err(err) => {
							fail_all(err);
							return;
						}
					};
					let next = std::sync::atomic::AtomicUsize::new(0);
					std::thread::scope(|cscope| {
						for _ in 0..width {
							cscope.spawn(|| {
								loop {
									if lease_pool.is_cancelled() {
										return;
									}
									let n = next.fetch_add(1, Ordering::SeqCst);
									let Some(&case_idx) = setup.shared_order.get(n) else {
										return;
									};
									let c = &setup.cases[case_idx];
									let case_name = c["name"].as_str().unwrap_or("case").to_owned();
									let res = (|| -> Result<Value> {
										let lease = lease_pool.acquire(1)?;
										let started = runner.origin.elapsed().as_secs_f64();
										let proc = GuardedContractProcess::new(runner, child_env);
										let case_res = contracts::run_case(
											c,
											&binary,
											&receipt,
											root,
											&setup.contract_bulk,
											child_env,
											&proc,
										);
										let ended =
											runner.origin.elapsed().as_secs_f64().max(started);
										let (u, s) = proc.take_cpu();
										runner.push_record(ChildTrace {
											kind: "contract case".into(),
											label: case_name,
											queued: None,
											acquired: None,
											started,
											ended,
											cpu_user_seconds: u,
											cpu_system_seconds: s,
										});
										let rel = lease.release();
										let row = case_res?;
										rel?;
										Ok(row)
									})();
									match res {
										Ok(row) => {
											contract_rows.lock().unwrap()[case_idx] = Some(row);
										}
										Err(err) => {
											fail_all(err);
											return;
										}
									}
								}
							});
						}
					});
				});
			}
		});
	} else {
		// Release any bound debug snapshots if cancelled before Phase 1 started.
		for (_, _, _, snap, snap_bytes, _, _) in pending_debug_tests {
			let _ = fs::remove_dir_all(&snap);
			copy_accounting.lock().unwrap().release_live(snap_bytes);
		}
	}

	// All builds, test runs, doc tests, and shared contract workers have ended & been reaped.
	if let Some(err) = first_error.lock().unwrap().take() {
		return Err(err);
	}

	// Seal the immutable shared-case contract handoff receipt (Decision 2).
	// The dedicated `rune-contracts-exclusive` stage verifies this receipt
	// without modifying it, then runs its cases serially.
	let contract_receipt = if let Some(ref setup) = contract_setup {
		let (binary, receipt) = {
			let (lock, _) = &*contract_ready;
			match lock.lock().unwrap().clone() {
				Some(Ok(pair)) => pair,
				Some(Err(msg)) => bail!(value_error(&msg)),
				None => bail!(value_error("missing verified contract binary")),
			}
		};

		if child::source(root)? != setup.contract_source {
			bail!(value_error("source changed during native contracts"));
		}
		let rows_guard = contract_rows.lock().unwrap();
		let mut shared_rows = Vec::new();
		for (case_idx, c) in setup.cases.iter().enumerate() {
			if crate::failure::truthy(&c["exclusive"]) {
				continue;
			}
			let row = rows_guard[case_idx]
				.clone()
				.context("a shared contract case did not run")?;
			shared_rows.push(row);
		}
		drop(rows_guard);

		let has_exclusive = !setup.excl_indices.is_empty();
		let mut contract_receipt = json!({
			"schema": 1,
			"mode": if has_exclusive { "shared-handoff" } else { "complete" },
			"status": "FAIL",
			"manifest_sha256": digest(&root.join(contracts::NATIVE_MANIFEST))?,
			"source": setup.contract_source,
			"binary": binary.to_string_lossy(),
			"binary_sha256": digest(&binary)?,
			"binary_receipt": receipt.to_string_lossy(),
			"binary_receipt_sha256": digest(&receipt)?,
			"cases": shared_rows,
			"seconds": setup.contract_started.elapsed().as_secs_f64(),
		});
		let check_res = if has_exclusive {
			contracts::shared_catalogue_check(
				&setup.manifest,
				contract_receipt["cases"]
					.as_array()
					.map(Vec::as_slice)
					.unwrap_or_default(),
			)
		} else {
			contracts::catalogue_check(
				&setup.manifest,
				contract_receipt["cases"]
					.as_array()
					.map(Vec::as_slice)
					.unwrap_or_default(),
			)
		};
		match check_res {
			Ok(catalogue) => {
				contract_receipt["catalogue"] = catalogue;
				contract_receipt["status"] = json!("PASS");
			}
			Err(error) => contract_receipt["error"] = json!(child::message(&error)),
		}
		atomic_json(&out.join("CONTRACTS.json"), &contract_receipt)?;
		contract_receipt
	} else {
		json!({"status": "PASS"})
	};

	let final_checks: Vec<Value> = check_rows
		.lock()
		.unwrap()
		.iter()
		.cloned()
		.map(|r| r.context("a rune-suite check did not finish"))
		.collect::<Result<_>>()?;

	Ok((final_checks, contract_receipt))
}

struct TestTaskContext {
	check_rows: Arc<Mutex<Vec<Option<Value>>>>,
	first_error: Arc<Mutex<Option<anyhow::Error>>>,
	runner: Arc<ChildRunner>,
	lease_pool: Arc<LeasePool>,
	stopper: Arc<Stopper>,
	toolchain: Arc<ToolchainRuntimeInfo>,
	pkg_metadata: Arc<BTreeMap<PathBuf, PackageMetadata>>,
	copy_accounting: Arc<Mutex<CopyAccounting>>,
	out: PathBuf,
	child_env: Environment,
}

#[allow(clippy::too_many_arguments)]
fn run_bound_test_task(
	ctx: &TestTaskContext,
	idx: usize,
	parsed: ParsedTestCommand,
	bound: Vec<BoundTest>,
	snap_dir: PathBuf,
	snap_bytes: u64,
	cfg_runner: Option<Vec<String>>,
	extra_env: Vec<(String, String)>,
) {
	let res = (|| -> Result<Value> {
		let mut all_discovered = Vec::new();
		let mut passed = 0;
		let disc_path = ctx.out.join(format!("{idx}-discovery.log"));
		let test_path = ctx.out.join(format!("{idx}-test.log"));
		OpenOptions::new()
			.write(true)
			.create_new(true)
			.open(&disc_path)?;
		OpenOptions::new()
			.write(true)
			.create_new(true)
			.open(&test_path)?;

		for b in &bound {
			verify_bound_artifact(b)?;
			let pkg_meta = ctx.pkg_metadata.get(&b.original.manifest_path);
			let run_env =
				test_runtime_environment(&ctx.child_env, b, &ctx.toolchain, pkg_meta, &extra_env)?;

			// 1. List tests from compiled executable (1-slot lease), streaming
			// directly into `out/{idx}-discovery.log` so failure diagnostics survive.
			let list_argv = test_argv(b, cfg_runner.as_deref(), &parsed.list_args());
			let disc_offset = fs::metadata(&disc_path)?.len();
			{
				let lease = ctx.lease_pool.acquire(1)?;
				verify_bound_artifact(b)?;
				let f = OpenOptions::new().append(true).open(&disc_path)?;
				let err_f = OpenOptions::new()
					.append(true)
					.create(true)
					.open(ctx.out.join(format!("{idx}-discovery.stderr.log")))?;
				let outcome = ctx.runner.run_command(
					"list",
					&format!("cmd-{idx}-{}", b.original.target_name),
					&list_argv,
					&b.original.package_dir,
					&run_env,
					f,
					err_f,
					Duration::from_secs(600),
					true,
				);
				let rel = lease.release();
				let outcome = outcome?;
				rel?;
				if let Some(stopped) = outcome.stopped {
					bail!(value_error(&format!(
						"cmd-{idx}-{}: {stopped}",
						b.original.target_name
					)));
				}
				if outcome.status != 0 {
					bail!(value_error(&format!(
						"Command {list_argv:?} returned non-zero exit status {}.",
						outcome.status
					)));
				}
			}
			let list_text = read_from_offset(&disc_path, disc_offset)?;
			let discovered_names = discovered(&list_text)?;

			// 2. Run tests on compiled executable (full libtest thread width lease
			// queued on the stage's own slots), streaming directly into
			// `out/{idx}-test.log` so failure diagnostics survive.
			let run_argv = test_argv(b, cfg_runner.as_deref(), &parsed.run_args());
			let test_offset = fs::metadata(&test_path)?.len();
			{
				let queued_at = ctx.runner.origin.elapsed().as_secs_f64();
				let lease = ctx.lease_pool.acquire(parsed.test_threads)?;
				let acquired_at = ctx.runner.origin.elapsed().as_secs_f64().max(queued_at);
				verify_bound_artifact(b)?;
				let f = OpenOptions::new().append(true).open(&test_path)?;
				let err_f = f.try_clone()?;
				let outcome = ctx.runner.run_command_with_queue(
					"run",
					&format!("cmd-{idx}-{}", b.original.target_name),
					&run_argv,
					&b.original.package_dir,
					&run_env,
					f,
					err_f,
					Duration::from_secs(10800),
					true,
					Some(queued_at),
					Some(acquired_at),
				);
				let rel = lease.release();
				let outcome = outcome?;
				rel?;
				if let Some(stopped) = outcome.stopped {
					bail!(value_error(&format!(
						"cmd-{idx}-{}: {stopped}",
						b.original.target_name
					)));
				}
				if outcome.status != 0 {
					bail!(value_error(&format!(
						"Command {run_argv:?} returned non-zero exit status {}.",
						outcome.status
					)));
				}
			}
			let test_text = read_from_offset(&test_path, test_offset)?;
			passed += if parsed
				.original
				.last()
				.is_some_and(|s| s == crate::catalogue::OPTIMIZED_CORE_FEATURES)
			{
				stage::optimized_core_passed(&discovered_names, &test_text)?
			} else {
				crate::child::libtest_passed(&discovered_names, &test_text)?
			};
			all_discovered.extend(discovered_names);
		}

		Ok(json!({
			"command": parsed.original,
			"discovered": all_discovered,
			"passed": passed,
		}))
	})();

	// Remove this command's bound snapshot directory immediately after its last
	// reader finishes so live copy bytes never accumulate across the stage.
	let remove_res = fs::remove_dir_all(&snap_dir)
		.with_context(|| format!("remove bound snapshot {}", snap_dir.display()));
	ctx.copy_accounting.lock().unwrap().release_live(snap_bytes);

	let final_res = match (res, remove_res) {
		(Ok(row), Ok(())) => Ok(row),
		(Ok(_), Err(err)) => Err(err),
		(Err(err), _) => Err(err),
	};

	match final_res {
		Ok(row) => {
			ctx.check_rows.lock().unwrap()[idx] = Some(row);
		}
		Err(err) => {
			let mut slot = ctx.first_error.lock().unwrap();
			if slot.is_none() {
				*slot = Some(err);
			}
			ctx.lease_pool.cancel();
			ctx.stopper.stop();
		}
	}
}

/// Extract ignored test names from a `*-test.log` restricted to the command's
/// discovered test names (Decision 7 parity).
pub fn ignored_tests_in_log(discovered_names: &[String], test_log: &str) -> Vec<String> {
	let known: BTreeSet<&str> = discovered_names.iter().map(String::as_str).collect();
	let mut ignored = BTreeSet::new();
	for line in test_log.lines() {
		if let Some(rest) = line.strip_prefix("test ")
			&& let Some((name, status)) = rest.rsplit_once(" ... ")
			&& (status == "ignored" || status.starts_with("ignored, "))
			&& known.contains(name)
		{
			ignored.insert(name.to_owned());
		}
	}
	ignored.into_iter().collect()
}
