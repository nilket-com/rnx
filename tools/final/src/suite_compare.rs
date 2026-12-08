//! Suite test-inventory bijection checks and clean-build before/after
//! comparisons across changed adapter workspaces.

use anyhow::{Context as _, Result, bail, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct TestId {
	pub kind: String,
	pub target: String,
	pub name: String,
}

impl TestId {
	pub fn label(&self) -> String {
		format!("{}:{}::{}", self.kind, self.target, self.name)
	}
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MappedEntry {
	pub base: TestId,
	pub candidate: TestId,
	pub ignored: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BijectionReport {
	pub status: String,
	pub base_total: usize,
	pub candidate_total: usize,
	pub base_ignored: usize,
	pub candidate_ignored: usize,
	pub missing_from_candidate: Vec<TestId>,
	pub extra_in_candidate: Vec<TestId>,
	pub duplicate_mapped_keys: Vec<TestId>,
	pub ignored_only_in_base: Vec<TestId>,
	pub ignored_only_in_candidate: Vec<TestId>,
	pub declared_additions: Vec<TestId>,
	pub declared_additions_missing_from_candidate: Vec<String>,
	pub declared_additions_present_in_base: Vec<String>,
	pub entries: Vec<MappedEntry>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DirStats {
	pub apparent_bytes: u64,
	pub allocated_bytes: u64,
	pub file_count: u64,
	pub test_executables_count: u64,
	pub test_executables_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct RunMeasurement {
	pub revision: String,
	pub command: Vec<String>,
	pub wall_seconds: f64,
	pub cpu_seconds: f64,
	pub target_bytes: u64,
	pub target_allocated_bytes: u64,
	pub target_files: u64,
	pub test_executables_count: u64,
	pub test_executables_bytes: u64,
	pub exit_code: i32,
}

struct ScratchDir(PathBuf);

impl ScratchDir {
	fn new(base_dir: Option<&Path>, prefix: &str) -> Result<Self> {
		let stamp = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.unwrap_or_default()
			.as_nanos();
		let parent = base_dir
			.map(Path::to_path_buf)
			.unwrap_or_else(std::env::temp_dir);
		let path = parent.join(format!("{prefix}-{}-{stamp}", std::process::id()));
		fs::create_dir_all(&path)
			.with_context(|| format!("create scratch directory {}", path.display()))?;
		Ok(Self(path))
	}

	fn path(&self) -> &Path {
		&self.0
	}
}

impl Drop for ScratchDir {
	fn drop(&mut self) {
		let _ = fs::remove_dir_all(&self.0);
	}
}

struct SuiteSpec {
	name: &'static str,
	workspace: &'static str,
	manifest: &'static str,
	cargo_args: &'static [&'static str],
	filter: Option<&'static str>,
}

const MAP_SUITES: [SuiteSpec; 7] = [
	SuiteSpec {
		name: "polars-suite",
		workspace: "polars",
		manifest: "adapters/polars/Cargo.toml",
		cargo_args: &["--features", "test-support"],
		filter: None,
	},
	SuiteSpec {
		name: "column-adapter-unit",
		workspace: "polars",
		manifest: "adapters/polars/Cargo.toml",
		cargo_args: &["--features", "test-support", "--lib"],
		filter: Some("column::"),
	},
	SuiteSpec {
		name: "column-adapter-integration",
		workspace: "polars",
		manifest: "adapters/polars/Cargo.toml",
		cargo_args: &["--features", "test-support", "--test", "column"],
		filter: None,
	},
	SuiteSpec {
		name: "adapter-polars",
		workspace: "polars",
		manifest: "adapters/polars/Cargo.toml",
		cargo_args: &["--test", "execution_routing"],
		filter: None,
	},
	SuiteSpec {
		name: "suite-adapter-candle",
		workspace: "candle",
		manifest: "adapters/candle/Cargo.toml",
		cargo_args: &["--features", "test-support", "--lib", "--tests"],
		filter: None,
	},
	SuiteSpec {
		name: "adapter-candle",
		workspace: "candle",
		manifest: "adapters/candle/Cargo.toml",
		cargo_args: &["--test", "execution_routing"],
		filter: None,
	},
	SuiteSpec {
		name: "file-provider-controls",
		workspace: "file-provider",
		manifest: "adapters/file-provider/Cargo.toml",
		cargo_args: &[],
		filter: None,
	},
];

struct CompareWorkspace {
	name: &'static str,
	manifest: &'static str,
	stage: &'static str,
	cargo_args: &'static [&'static str],
	needs_polars_assets: bool,
}

const COMPARE_WORKSPACES: [CompareWorkspace; 3] = [
	CompareWorkspace {
		name: "polars",
		manifest: "adapters/polars/Cargo.toml",
		stage: "polars-suite",
		cargo_args: &["--features", "test-support", "--", "--test-threads=4"],
		needs_polars_assets: true,
	},
	CompareWorkspace {
		name: "candle",
		manifest: "adapters/candle/Cargo.toml",
		stage: "suite-adapter-candle",
		cargo_args: &[
			"--features",
			"test-support",
			"--lib",
			"--tests",
			"--",
			"--test-threads=4",
		],
		needs_polars_assets: false,
	},
	CompareWorkspace {
		name: "file-provider",
		manifest: "adapters/file-provider/Cargo.toml",
		stage: "file-provider-controls",
		cargo_args: &[],
		needs_polars_assets: false,
	},
];

/// Map a candidate test identity onto its base identity.
/// Tests consolidated into `[[test]] name = "suite"` carry `<old_target>::<test_name>`
/// and map one-to-one back to `("test", <old_target>, <test_name>)`.
pub fn canonical_base_id(candidate: &TestId) -> TestId {
	if candidate.kind == "test"
		&& candidate.target == "suite"
		&& let Some((module, rest)) = candidate.name.split_once("::")
	{
		return TestId {
			kind: "test".to_owned(),
			target: module.to_owned(),
			name: rest.to_owned(),
		};
	}
	candidate.clone()
}

/// Parse `libtest` `--list` output into sorted test names.
pub fn parse_list_output(output: &str) -> Vec<String> {
	let mut names = Vec::new();
	for line in output.lines() {
		if let Some(name) = line.strip_suffix(": test") {
			names.push(name.to_owned());
		}
	}
	names.sort();
	names
}

/// Parse an `--added <target>::<name>` declaration into `(target, name)`.
pub fn parse_added_spec(raw: &str) -> Result<(String, String)> {
	let Some((target, name)) = raw.split_once("::") else {
		bail!("--added expects <target>::<name>, got {raw:?}");
	};
	ensure!(
		!target.is_empty() && !name.is_empty(),
		"--added expects non-empty <target>::<name>, got {raw:?}"
	);
	Ok((target.to_owned(), name.to_owned()))
}

/// Verify that candidate tests map one-to-one onto base tests with the exact
/// same ignored set.
pub fn verify_bijection(
	base_all: &BTreeSet<TestId>,
	base_ignored: &BTreeSet<TestId>,
	candidate_all: &BTreeSet<TestId>,
	candidate_ignored: &BTreeSet<TestId>,
) -> BijectionReport {
	verify_bijection_with_added(
		base_all,
		base_ignored,
		candidate_all,
		candidate_ignored,
		&BTreeSet::new(),
	)
}

/// Verify that candidate tests map one-to-one onto base tests with the exact
/// same ignored set, allowing only explicitly declared additions verified
/// fail-closed in both directions (present on candidate, absent on base).
pub fn verify_bijection_with_added(
	base_all: &BTreeSet<TestId>,
	base_ignored: &BTreeSet<TestId>,
	candidate_all: &BTreeSet<TestId>,
	candidate_ignored: &BTreeSet<TestId>,
	declared_added: &BTreeSet<(String, String)>,
) -> BijectionReport {
	let mut declared_additions = Vec::new();
	let mut declared_additions_missing_from_candidate = Vec::new();
	let mut declared_additions_present_in_base = Vec::new();
	let mut matched_added_ids: BTreeSet<TestId> = BTreeSet::new();

	for (target, name) in declared_added {
		let spec_label = format!("{target}::{name}");
		let cand_matches: Vec<&TestId> = candidate_all
			.iter()
			.filter(|id| id.target == *target && id.name == *name)
			.collect();
		let base_direct_match = base_all
			.iter()
			.any(|id| id.target == *target && id.name == *name);
		let base_canonical_match = cand_matches
			.iter()
			.any(|id| base_all.contains(&canonical_base_id(id)));
		if base_direct_match || base_canonical_match {
			declared_additions_present_in_base.push(spec_label.clone());
		}
		if cand_matches.is_empty() {
			declared_additions_missing_from_candidate.push(spec_label);
		} else {
			for id in cand_matches {
				matched_added_ids.insert(id.clone());
				declared_additions.push(id.clone());
			}
		}
	}

	let mut mapped_to_candidate: BTreeMap<TestId, TestId> = BTreeMap::new();
	let mut duplicate_mapped_keys = Vec::new();
	for cand in candidate_all {
		if matched_added_ids.contains(cand) {
			continue;
		}
		let mapped = canonical_base_id(cand);
		if mapped_to_candidate
			.insert(mapped.clone(), cand.clone())
			.is_some()
		{
			duplicate_mapped_keys.push(mapped);
		}
	}
	let mapped_all: BTreeSet<TestId> = mapped_to_candidate.keys().cloned().collect();
	let mapped_ignored: BTreeSet<TestId> = candidate_ignored
		.iter()
		.filter(|cand| !matched_added_ids.contains(*cand))
		.map(canonical_base_id)
		.collect();

	let missing_from_candidate: Vec<TestId> = base_all.difference(&mapped_all).cloned().collect();
	let extra_in_candidate: Vec<TestId> = mapped_all
		.difference(base_all)
		.filter_map(|k| mapped_to_candidate.get(k).cloned())
		.collect();
	let ignored_only_in_base: Vec<TestId> =
		base_ignored.difference(&mapped_ignored).cloned().collect();
	let mut ignored_only_in_candidate: Vec<TestId> =
		mapped_ignored.difference(base_ignored).cloned().collect();
	for cand in &matched_added_ids {
		if candidate_ignored.contains(cand) {
			ignored_only_in_candidate.push(cand.clone());
		}
	}

	let entries: Vec<MappedEntry> = base_all
		.iter()
		.filter_map(|base_id| {
			mapped_to_candidate.get(base_id).map(|cand_id| MappedEntry {
				base: base_id.clone(),
				candidate: cand_id.clone(),
				ignored: base_ignored.contains(base_id),
			})
		})
		.collect();

	let ok = !base_all.is_empty()
		&& missing_from_candidate.is_empty()
		&& extra_in_candidate.is_empty()
		&& duplicate_mapped_keys.is_empty()
		&& ignored_only_in_base.is_empty()
		&& ignored_only_in_candidate.is_empty()
		&& declared_additions_missing_from_candidate.is_empty()
		&& declared_additions_present_in_base.is_empty();

	BijectionReport {
		status: if ok { "PASS" } else { "FAIL" }.to_owned(),
		base_total: base_all.len(),
		candidate_total: candidate_all.len(),
		base_ignored: base_ignored.len(),
		candidate_ignored: candidate_ignored.len(),
		missing_from_candidate,
		extra_in_candidate,
		duplicate_mapped_keys,
		ignored_only_in_base,
		ignored_only_in_candidate,
		declared_additions,
		declared_additions_missing_from_candidate,
		declared_additions_present_in_base,
		entries,
	}
}

/// Recursively measure unique-inode apparent and allocated bytes in `root`,
/// plus executable files in `root/debug/deps`.
pub fn measure_target_dir(root: &Path) -> Result<DirStats> {
	let mut seen = BTreeSet::new();
	let mut seen_deps_exec = BTreeSet::new();
	let mut apparent_bytes = 0u64;
	let mut allocated_bytes = 0u64;
	let mut file_count = 0u64;
	let mut test_executables_count = 0u64;
	let mut test_executables_bytes = 0u64;
	let deps_dir = root.join("debug").join("deps");

	let mut stack = vec![root.to_path_buf()];
	while let Some(dir) = stack.pop() {
		let entries = match fs::read_dir(&dir) {
			Ok(entries) => entries,
			Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
			Err(err) => return Err(err).with_context(|| format!("read_dir {}", dir.display())),
		};
		for entry in entries {
			let entry = entry?;
			let path = entry.path();
			let meta =
				fs::symlink_metadata(&path).with_context(|| format!("stat {}", path.display()))?;
			let file_type = meta.file_type();
			if file_type.is_symlink() {
				continue;
			}
			if file_type.is_dir() {
				stack.push(path);
				continue;
			}
			if !file_type.is_file() {
				continue;
			}
			let key = (meta.dev(), meta.ino());
			let len = meta.len();
			if seen.insert(key) {
				apparent_bytes += len;
				allocated_bytes += meta.blocks() * 512;
				file_count += 1;
			}
			if path.parent() == Some(deps_dir.as_path())
				&& (meta.mode() & 0o111) != 0
				&& seen_deps_exec.insert(key)
			{
				test_executables_count += 1;
				test_executables_bytes += len;
			}
		}
	}

	Ok(DirStats {
		apparent_bytes,
		allocated_bytes,
		file_count,
		test_executables_count,
		test_executables_bytes,
	})
}

fn children_cpu_seconds() -> Result<f64> {
	let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
	let rc = unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, usage.as_mut_ptr()) };
	ensure!(rc == 0, "getrusage(RUSAGE_CHILDREN) failed");
	let usage = unsafe { usage.assume_init() };
	let user = usage.ru_utime.tv_sec as f64 + (usage.ru_utime.tv_usec as f64) / 1_000_000.0;
	let sys = usage.ru_stime.tv_sec as f64 + (usage.ru_stime.tv_usec as f64) / 1_000_000.0;
	Ok(user + sys)
}

fn extract_revision(repo: &Path, rev: &str, dest: &Path) -> Result<()> {
	fs::create_dir_all(dest)?;
	let export_script = repo.join("tools/export-source.sh");
	let mut child = if export_script.is_file() {
		let mut cmd = Command::new("sh");
		cmd.current_dir(repo).arg(&export_script).arg(rev);
		cmd
	} else {
		let mut cmd = crate::child::git_command();
		cmd.arg("-C")
			.arg(repo)
			.args(["archive", "--format=tar", rev]);
		cmd
	}
	.stdout(Stdio::piped())
	.stderr(Stdio::piped())
	.spawn()
	.with_context(|| format!("spawn source export for {rev}"))?;
	let stdout = child.stdout.take().context("source export stdout")?;
	let mut archive = tar::Archive::new(stdout);
	archive
		.unpack(dest)
		.with_context(|| format!("unpack source export {rev} into {}", dest.display()))?;
	let output = child.wait_with_output()?;
	ensure!(
		output.status.success(),
		"source export {rev} failed: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	Ok(())
}

fn resolve_revision_sha(repo: &Path, rev: &str) -> Result<String> {
	let output = crate::child::git_command()
		.arg("-C")
		.arg(repo)
		.args(["rev-parse", "--verify", rev])
		.output()
		.with_context(|| format!("git rev-parse {rev}"))?;
	ensure!(
		output.status.success(),
		"git rev-parse {rev} failed: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

fn collect_suite_tests(
	checkout: &Path,
	spec: &SuiteSpec,
	target_dir: &Path,
) -> Result<(BTreeSet<TestId>, BTreeSet<TestId>, usize)> {
	let toolchain = format!("+{}", crate::toolchain::at(checkout)?);
	let mut cmd = Command::new("cargo");
	cmd.current_dir(checkout)
		.env("CARGO_TARGET_DIR", target_dir)
		.args([
			&toolchain,
			"test",
			"--locked",
			"--no-run",
			"--message-format=json",
			"--manifest-path",
			spec.manifest,
		])
		.args(spec.cargo_args)
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	let output = cmd
		.output()
		.with_context(|| format!("cargo test --no-run for {}", spec.name))?;
	ensure!(
		output.status.success(),
		"cargo test --no-run for {} failed:\n{}",
		spec.name,
		String::from_utf8_lossy(&output.stderr)
	);

	let mut binaries: Vec<(String, String, PathBuf)> = Vec::new();
	for line in String::from_utf8_lossy(&output.stdout).lines() {
		let Ok(item) = serde_json::from_str::<Value>(line) else {
			continue;
		};
		if item["reason"] != "compiler-artifact" {
			continue;
		}
		if item["profile"]["test"] != true {
			continue;
		}
		let Some(exe) = item["executable"].as_str() else {
			continue;
		};
		let target_name = item["target"]["name"]
			.as_str()
			.unwrap_or_default()
			.to_owned();
		let kind = item["target"]["kind"]
			.as_array()
			.and_then(|arr| arr.first())
			.and_then(Value::as_str)
			.unwrap_or("unknown")
			.to_owned();
		binaries.push((kind, target_name, PathBuf::from(exe)));
	}
	binaries.sort();
	binaries.dedup();

	let mut all = BTreeSet::new();
	let mut ignored = BTreeSet::new();
	for (kind, target, exe) in &binaries {
		for (flag_ignored, dest) in [(false, &mut all), (true, &mut ignored)] {
			let mut run = Command::new(exe);
			run.current_dir(checkout);
			if let Some(filter) = spec.filter {
				run.arg(filter);
			}
			run.arg("--list");
			if flag_ignored {
				run.arg("--ignored");
			}
			let list_out = run
				.output()
				.with_context(|| format!("list tests in {}", exe.display()))?;
			ensure!(
				list_out.status.success(),
				"{} --list failed: {}",
				exe.display(),
				String::from_utf8_lossy(&list_out.stderr)
			);
			for name in parse_list_output(&String::from_utf8_lossy(&list_out.stdout)) {
				dest.insert(TestId {
					kind: kind.clone(),
					target: target.clone(),
					name,
				});
			}
		}
	}

	Ok((all, ignored, binaries.len()))
}

fn find_or_generate_polars_assets(
	candidate: &Path,
	explicit: Option<&Path>,
	scratch: &Path,
) -> Result<PathBuf> {
	let has_assets = |dir: &Path| {
		dir.join("0.55.2-adapter-json/result/inventory.json")
			.is_file()
			&& dir.join("0.55.2-adapter/result/inventory.json").is_file()
	};
	if let Some(dir) = explicit {
		ensure!(
			has_assets(dir),
			"missing Polars inventories under {}",
			dir.display()
		);
		return Ok(dir.to_path_buf());
	}
	if let Ok(env_dir) = std::env::var("RNX_FINAL_POLARS_ASSETS") {
		let p = PathBuf::from(env_dir);
		if has_assets(&p) {
			return Ok(p);
		}
	}
	let in_tree = candidate.join("probes/0072/out");
	if has_assets(&in_tree) {
		return Ok(in_tree);
	}
	let assets = scratch.join("polars-assets");
	fs::create_dir_all(&assets)?;
	let inv_out = scratch.join("polars-inventories-out");
	let exe = std::env::current_exe().context("current rnx-final executable")?;
	let status = Command::new(exe)
		.current_dir(candidate)
		.env("RNX_FINAL_POLARS_ASSETS", &assets)
		.args(["stage", "inventories", "--out"])
		.arg(&inv_out)
		.status()
		.context("generate Polars inventories")?;
	ensure!(
		status.success() && has_assets(&assets),
		"could not generate Polars inventories; supply --polars-assets or RNX_FINAL_POLARS_ASSETS"
	);
	Ok(assets)
}

fn run_measured_workspace(
	checkout: &Path,
	revision: &str,
	ws: &CompareWorkspace,
	target_dir: &Path,
	polars_assets: Option<&Path>,
) -> Result<RunMeasurement> {
	if target_dir.exists() {
		fs::remove_dir_all(target_dir)?;
	}
	fs::create_dir_all(target_dir)?;

	let mut cmd_words = vec![
		"cargo".to_owned(),
		format!("+{}", crate::toolchain::at(checkout)?),
		"test".to_owned(),
		"--locked".to_owned(),
		"--manifest-path".to_owned(),
		ws.manifest.to_owned(),
	];
	cmd_words.extend(ws.cargo_args.iter().map(|s| (*s).to_owned()));

	let mut cmd = Command::new("cargo");
	cmd.current_dir(checkout)
		.env("CARGO_TARGET_DIR", target_dir)
		.args(&cmd_words[1..])
		.stdout(Stdio::null())
		.stderr(Stdio::piped());
	if ws.needs_polars_assets {
		if let Some(assets) = polars_assets {
			cmd.env("RNX_FINAL_POLARS_ASSETS", assets);
		}
		cmd.env("RNX_ORACLE_RESULTS", target_dir.join("oracle-results.json"));
	}

	let cpu_before = children_cpu_seconds()?;
	let wall_start = Instant::now();
	let output = cmd
		.output()
		.with_context(|| format!("run {} ({revision})", ws.stage))?;
	let wall_seconds = wall_start.elapsed().as_secs_f64();
	let cpu_after = children_cpu_seconds()?;
	let cpu_seconds = (cpu_after - cpu_before).max(0.0);

	if !output.status.success() {
		let stderr = String::from_utf8_lossy(&output.stderr);
		let tail: Vec<&str> = stderr.lines().rev().take(40).collect();
		let tail: Vec<&str> = tail.into_iter().rev().collect();
		bail!(
			"{} ({revision}) failed with {:?}:\n{}",
			ws.stage,
			output.status.code(),
			tail.join("\n")
		);
	}

	let stats = measure_target_dir(target_dir)?;
	let _ = fs::remove_dir_all(target_dir);

	Ok(RunMeasurement {
		revision: revision.to_owned(),
		command: cmd_words,
		wall_seconds,
		cpu_seconds,
		target_bytes: stats.apparent_bytes,
		target_allocated_bytes: stats.allocated_bytes,
		target_files: stats.file_count,
		test_executables_count: stats.test_executables_count,
		test_executables_bytes: stats.test_executables_bytes,
		exit_code: output.status.code().unwrap_or(1),
	})
}

fn parse_flag_value(iter: &mut std::slice::Iter<'_, OsString>, flag: &str) -> Result<String> {
	iter.next()
		.and_then(|v| v.to_str())
		.map(str::to_owned)
		.with_context(|| format!("{flag} requires a UTF-8 value"))
}

pub fn suite_map_main(args: &[OsString], root: &Path) -> Result<i32> {
	let mut base: Option<String> = None;
	let mut candidate = root.to_path_buf();
	let mut out_path: Option<PathBuf> = None;
	let mut scratch_root: Option<PathBuf> = None;
	let mut declared_added: BTreeSet<(String, String)> = BTreeSet::new();

	let mut iter = args.iter();
	while let Some(arg) = iter.next() {
		match arg.to_str().unwrap_or_default() {
			"--base" => base = Some(parse_flag_value(&mut iter, "--base")?),
			"--candidate" => candidate = PathBuf::from(parse_flag_value(&mut iter, "--candidate")?),
			"--out" => out_path = Some(PathBuf::from(parse_flag_value(&mut iter, "--out")?)),
			"--scratch" => {
				scratch_root = Some(PathBuf::from(parse_flag_value(&mut iter, "--scratch")?))
			}
			"--added" => {
				let raw = parse_flag_value(&mut iter, "--added")?;
				for part in raw.split(',') {
					let parsed = parse_added_spec(part.trim())?;
					ensure!(
						declared_added.insert(parsed.clone()),
						"duplicate --added declaration: {}::{}",
						parsed.0,
						parsed.1
					);
				}
			}
			other => bail!(
				"usage: rnx-final suite-map --base REV [--candidate DIR] [--added TARGET::NAME]... [--scratch DIR] [--out PATH] (unexpected {other})"
			),
		}
	}

	let base = base.context("suite-map requires --base <REV>")?;
	let base_sha = resolve_revision_sha(&candidate, &base)?;
	let scratch = ScratchDir::new(scratch_root.as_deref(), "rnx-suite-map")?;
	let base_dir = scratch.path().join("base");
	extract_revision(&candidate, &base_sha, &base_dir)?;

	let mut suite_reports = BTreeMap::new();
	let mut all_passed = true;
	let mut matched_added: BTreeSet<(String, String)> = BTreeSet::new();

	for workspace in ["polars", "candle", "file-provider"] {
		let base_target = scratch.path().join(format!("target-base-{workspace}"));
		let cand_target = scratch.path().join(format!("target-cand-{workspace}"));
		for spec in MAP_SUITES.iter().filter(|s| s.workspace == workspace) {
			let (base_all, base_ign, base_bins) =
				collect_suite_tests(&base_dir, spec, &base_target)?;
			let (cand_all, cand_ign, cand_bins) =
				collect_suite_tests(&candidate, spec, &cand_target)?;
			let suite_added: BTreeSet<(String, String)> = declared_added
				.iter()
				.filter(|(t, n)| {
					cand_all.iter().any(|id| id.target == *t && id.name == *n)
						|| base_all.iter().any(|id| id.target == *t && id.name == *n)
				})
				.cloned()
				.collect();
			for key in &suite_added {
				if cand_all
					.iter()
					.any(|id| id.target == key.0 && id.name == key.1)
				{
					matched_added.insert(key.clone());
				}
			}
			let report = verify_bijection_with_added(
				&base_all,
				&base_ign,
				&cand_all,
				&cand_ign,
				&suite_added,
			);
			if report.status != "PASS" {
				all_passed = false;
			}
			suite_reports.insert(
				spec.name.to_owned(),
				json!({
					"workspace": spec.workspace,
					"base_test_binaries": base_bins,
					"candidate_test_binaries": cand_bins,
					"report": report,
				}),
			);
		}
		let _ = fs::remove_dir_all(&base_target);
		let _ = fs::remove_dir_all(&cand_target);
	}

	let unmatched_declared_additions: Vec<String> = declared_added
		.difference(&matched_added)
		.map(|(t, n)| format!("{t}::{n}"))
		.collect();
	if !unmatched_declared_additions.is_empty() {
		all_passed = false;
	}

	let result = json!({
		"status": if all_passed { "PASS" } else { "FAIL" },
		"base": base_sha,
		"candidate": candidate.display().to_string(),
		"declared_added": declared_added.iter().map(|(t, n)| format!("{t}::{n}")).collect::<Vec<_>>(),
		"unmatched_declared_additions": unmatched_declared_additions,
		"suites": suite_reports,
	});

	let rendered = serde_json::to_string_pretty(&result)?;
	if let Some(path) = &out_path {
		if let Some(parent) = path.parent() {
			fs::create_dir_all(parent)?;
		}
		fs::write(path, &rendered)?;
		eprintln!(
			"suite-map {} (wrote {})",
			result["status"].as_str().unwrap_or("FAIL"),
			path.display()
		);
	} else {
		println!("{rendered}");
	}
	Ok(if all_passed { 0 } else { 1 })
}

pub fn suite_compare_main(args: &[OsString], root: &Path) -> Result<i32> {
	let mut base: Option<String> = None;
	let mut candidate = root.to_path_buf();
	let mut polars_assets_opt: Option<PathBuf> = None;
	let mut out_path: Option<PathBuf> = None;
	let mut scratch_root: Option<PathBuf> = None;
	let mut selected: Option<BTreeSet<String>> = None;

	let mut iter = args.iter();
	while let Some(arg) = iter.next() {
		match arg.to_str().unwrap_or_default() {
			"--base" => base = Some(parse_flag_value(&mut iter, "--base")?),
			"--candidate" => candidate = PathBuf::from(parse_flag_value(&mut iter, "--candidate")?),
			"--polars-assets" => {
				polars_assets_opt = Some(PathBuf::from(parse_flag_value(
					&mut iter,
					"--polars-assets",
				)?))
			}
			"--scratch" => {
				scratch_root = Some(PathBuf::from(parse_flag_value(&mut iter, "--scratch")?))
			}
			"--out" => out_path = Some(PathBuf::from(parse_flag_value(&mut iter, "--out")?)),
			"--workspaces" => {
				let raw = parse_flag_value(&mut iter, "--workspaces")?;
				selected = Some(raw.split(',').map(str::to_owned).collect());
			}
			other => bail!(
				"usage: rnx-final suite-compare --base REV [--candidate DIR] [--polars-assets DIR] [--scratch DIR] [--workspaces LIST] [--out PATH] (unexpected {other})"
			),
		}
	}

	let base = base.context("suite-compare requires --base <REV>")?;
	let base_sha = resolve_revision_sha(&candidate, &base)?;
	let scratch = ScratchDir::new(scratch_root.as_deref(), "rnx-suite-compare")?;
	let base_dir = scratch.path().join("base");
	extract_revision(&candidate, &base_sha, &base_dir)?;

	let workspaces: Vec<&CompareWorkspace> = COMPARE_WORKSPACES
		.iter()
		.filter(|ws| selected.as_ref().is_none_or(|set| set.contains(ws.name)))
		.collect();
	ensure!(!workspaces.is_empty(), "no matching workspaces selected");

	let polars_assets = if workspaces.iter().any(|w| w.needs_polars_assets) {
		Some(find_or_generate_polars_assets(
			&candidate,
			polars_assets_opt.as_deref(),
			scratch.path(),
		)?)
	} else {
		None
	};

	let mut rows = Vec::new();
	let mut total_before_bytes = 0u64;
	let mut total_after_bytes = 0u64;
	let mut total_before_cpu = 0.0f64;
	let mut total_after_cpu = 0.0f64;
	let mut total_before_wall = 0.0f64;
	let mut total_after_wall = 0.0f64;

	for ws in workspaces {
		eprintln!("measuring {} (before: {})...", ws.name, &base_sha[..8]);
		let before = run_measured_workspace(
			&base_dir,
			&base_sha,
			ws,
			&scratch.path().join(format!("target-before-{}", ws.name)),
			polars_assets.as_deref(),
		)?;
		eprintln!("measuring {} (after: candidate)...", ws.name);
		let after = run_measured_workspace(
			&candidate,
			"candidate",
			ws,
			&scratch.path().join(format!("target-after-{}", ws.name)),
			polars_assets.as_deref(),
		)?;

		total_before_bytes += before.target_bytes;
		total_after_bytes += after.target_bytes;
		total_before_cpu += before.cpu_seconds;
		total_after_cpu += after.cpu_seconds;
		total_before_wall += before.wall_seconds;
		total_after_wall += after.wall_seconds;

		rows.push(json!({
			"workspace": ws.name,
			"manifest": ws.manifest,
			"stage": ws.stage,
			"before": before,
			"after": after,
			"delta_target_bytes": after.target_bytes as i128 - before.target_bytes as i128,
			"delta_cpu_seconds": after.cpu_seconds - before.cpu_seconds,
			"delta_wall_seconds": after.wall_seconds - before.wall_seconds,
		}));
	}

	let host = fs::read_to_string("/etc/hostname")
		.map(|s| s.trim().to_owned())
		.unwrap_or_else(|_| "unknown".to_owned());

	let result = json!({
		"status": "PASS",
		"host": host,
		"base": base_sha,
		"workspaces": rows,
		"totals": {
			"before_target_bytes": total_before_bytes,
			"after_target_bytes": total_after_bytes,
			"delta_target_bytes": total_after_bytes as i128 - total_before_bytes as i128,
			"before_cpu_seconds": total_before_cpu,
			"after_cpu_seconds": total_after_cpu,
			"delta_cpu_seconds": total_after_cpu - total_before_cpu,
			"before_wall_seconds": total_before_wall,
			"after_wall_seconds": total_after_wall,
			"delta_wall_seconds": total_after_wall - total_before_wall,
		}
	});

	let rendered = serde_json::to_string_pretty(&result)?;
	if let Some(path) = &out_path {
		if let Some(parent) = path.parent() {
			fs::create_dir_all(parent)?;
		}
		fs::write(path, &rendered)?;
	}
	println!("{rendered}");
	Ok(0)
}

/// Deterministic structural metrics extracted from a completed final directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FinalMetrics {
	pub status: &'static str,
	pub final_dir: String,
	pub peak_build_bytes: u64,
	pub polars_test_executables: usize,
	pub candle_test_executables: usize,
	pub compiling_units: usize,
	pub checking_units: usize,
	pub total_compile_check_units: usize,
	pub log_files_scanned: usize,
}

fn is_indented_cargo_line(line: &str) -> Option<&str> {
	let trimmed = line.trim_start();
	(trimmed.len() < line.len()).then_some(trimmed)
}

fn count_test_binary_running_lines(log_path: &Path) -> Result<usize> {
	let bytes = fs::read(log_path)
		.with_context(|| format!("missing or unreadable suite log: {}", log_path.display()))?;
	let text = String::from_utf8_lossy(&bytes);
	let mut count = 0usize;
	let mut pending_running = 0usize;
	for line in text.lines() {
		let Some(trimmed) = is_indented_cargo_line(line) else {
			continue;
		};
		if trimmed.starts_with("Running unittests ") || trimmed.starts_with("Running tests/") {
			count += 1;
		} else if trimmed == "Running" {
			// Cargo writes the status prefix and target path in separate
			// stderr writes; child stdout can interleave between them in a
			// shared log file.
			pending_running += 1;
		} else if pending_running > 0
			&& (trimmed.starts_with("unittests ") || trimmed.starts_with("tests/"))
			&& trimmed.ends_with(')')
		{
			pending_running -= 1;
			count += 1;
		}
	}
	ensure!(
		count > 0,
		"suite log contains zero test-binary Running lines: {}",
		log_path.display()
	);
	Ok(count)
}

fn collect_log_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
	let mut entries: Vec<PathBuf> = fs::read_dir(dir)
		.with_context(|| format!("reading directory {}", dir.display()))?
		.map(|entry| Ok(entry?.path()))
		.collect::<Result<_>>()?;
	entries.sort();
	for path in entries {
		let meta =
			fs::symlink_metadata(&path).with_context(|| format!("stat {}", path.display()))?;
		if meta.file_type().is_symlink() {
			continue;
		}
		if meta.is_dir() {
			collect_log_files(&path, out)?;
		} else if meta.is_file() && path.extension().is_some_and(|ext| ext == "log") {
			out.push(path);
		}
	}
	Ok(())
}

/// Read peak build bytes, linked test executable counts, and Cargo compile/check
/// unit counts from a final output directory, failing closed if any required
/// receipt or suite log is missing, unreadable, or empty.
pub fn measure_final_metrics(final_dir: &Path) -> Result<FinalMetrics> {
	let root = fs::canonicalize(final_dir)
		.with_context(|| format!("final directory not found: {}", final_dir.display()))?;
	let cleanup_path = root.join("CLEANUP.json");
	let cleanup_bytes = fs::read(&cleanup_path)
		.with_context(|| format!("missing or unreadable {}", cleanup_path.display()))?;
	let cleanup: serde_json::Value = serde_json::from_slice(&cleanup_bytes)
		.with_context(|| format!("invalid JSON in {}", cleanup_path.display()))?;
	let peak_build_bytes = cleanup
		.get("peak_bytes")
		.and_then(|v| v.get("build"))
		.and_then(serde_json::Value::as_u64)
		.filter(|bytes| *bytes > 0)
		.with_context(|| {
			format!(
				"missing or zero peak_bytes.build in {}",
				cleanup_path.display()
			)
		})?;

	let polars_test_executables = count_test_binary_running_lines(&root.join("polars-suite.log"))?;
	let candle_test_executables =
		count_test_binary_running_lines(&root.join("suite-adapter-candle/0-test.log"))?;

	let mut logs = Vec::new();
	collect_log_files(&root, &mut logs)?;
	let mut compiling_units = 0usize;
	let mut checking_units = 0usize;
	for log in &logs {
		let bytes = fs::read(log).with_context(|| format!("unreadable log {}", log.display()))?;
		let text = String::from_utf8_lossy(&bytes);
		for trimmed in text.lines().filter_map(is_indented_cargo_line) {
			if trimmed.starts_with("Compiling ") {
				compiling_units += 1;
			} else if trimmed.starts_with("Checking ") {
				checking_units += 1;
			}
		}
	}
	let total_compile_check_units = compiling_units + checking_units;
	ensure!(
		total_compile_check_units > 0,
		"no Cargo Compiling or Checking lines found under {}",
		root.display()
	);

	Ok(FinalMetrics {
		status: "PASS",
		final_dir: root.to_string_lossy().into_owned(),
		peak_build_bytes,
		polars_test_executables,
		candle_test_executables,
		compiling_units,
		checking_units,
		total_compile_check_units,
		log_files_scanned: logs.len(),
	})
}

/// CLI entrypoint for `rnx-final suite-metrics <final-out-dir> [--out <path>]`.
pub fn suite_metrics_main(args: &[OsString]) -> Result<i32> {
	let mut final_dir: Option<PathBuf> = None;
	let mut out_path: Option<PathBuf> = None;
	let mut i = 0;
	while i < args.len() {
		let arg = args[i].to_string_lossy();
		match arg.as_ref() {
			"--out" => {
				i += 1;
				let val = args.get(i).context("--out requires a path")?;
				out_path = Some(PathBuf::from(val));
			}
			"-h" | "--help" => {
				println!("usage: rnx-final suite-metrics <final-out-dir> [--out <path>]");
				return Ok(0);
			}
			other if other.starts_with('-') => bail!("unknown flag for suite-metrics: {other}"),
			_ => {
				ensure!(
					final_dir.is_none(),
					"suite-metrics takes one final directory"
				);
				final_dir = Some(PathBuf::from(&args[i]));
			}
		}
		i += 1;
	}
	let final_dir = final_dir.context("suite-metrics requires <final-out-dir>")?;
	let metrics = measure_final_metrics(&final_dir)?;
	let rendered = serde_json::to_string_pretty(&metrics)?;
	if let Some(path) = &out_path {
		if let Some(parent) = path.parent()
			&& !parent.as_os_str().is_empty()
		{
			fs::create_dir_all(parent)?;
		}
		fs::write(path, &rendered)?;
	}
	println!("{rendered}");
	Ok(0)
}
