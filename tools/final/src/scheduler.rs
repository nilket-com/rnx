//! Concurrent final stages: what each writes, what it weighs, and when it
//! may start.
//!
//! A stage writes Cargo target directories, one per profile it builds. It
//! starts once every earlier stage that shares one of them has finished, so
//! builds into one directory keep selection order and never wait on Cargo's
//! lock; and once its declared producers have passed.
use crate::catalog::{self, Bulk, Command};
use crate::child::value_error;
use anyhow::{Context as _, Result};
use job_budget::fifo::Pool;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const GIB: u64 = 1024 * 1024 * 1024;
/// Before anything else: the commit checks and the dependency fetches.
pub const FIRST: &str = "first";
/// A stage that needs a quiet machine conflicts with every other stage.
pub const ALONE: &str = "alone";
pub const ALONE_STAGES: [&str; 1] = ["rune-contracts-exclusive"];
/// Test threads where a command names none.
pub const TEST_THREADS: usize = 4;
pub(crate) const FIXED_ROUTE_WIDTH: usize = 4;
/// A warm target directory grows by what a candidate rebuilds; a missing
/// one grows to its full size.
pub const WARM_GROWTH_BYTES: u64 = GIB;
pub const WARM_GROWTH_SHARE: f64 = 0.05;
pub const COLD_BYTES: u64 = 4 * GIB;
/// Temporary test fixtures, independently of bulk and Cargo outputs. Reserve
/// one allowance per possible concurrent writer, bounded by available tokens.
pub const STAGE_SCRATCH_BYTES: u64 = GIB / 8;

pub type Resources = BTreeSet<String>;

/// Bytes each owned bulk root may reach, rounded up from complete finals.
pub fn bulk_bytes(kind: Bulk) -> u64 {
	match kind {
		Bulk::Baseline => 2 * GIB,
		Bulk::Cross | Bulk::Fixed | Bulk::Project => GIB,
		Bulk::Contracts => 6 * GIB,
		Bulk::Parity => 2 * GIB,
	}
}

pub fn declared_bulk(name: &str) -> u64 {
	catalog::bulk_roots(name).into_iter().map(bulk_bytes).sum()
}

/// Wrapper stages by script: what each builds beyond the manifests it names.
fn wrapper(script: &str) -> Option<&'static [(&'static str, &'static str)]> {
	Some(match script {
		CLIPPY | SUITE => &[],
		PARITY => &[
			("Cargo.toml", "release"),
			("demos/candle/Cargo.toml", "release"),
		],
		INVENTORIES => &[
			("target/column-inventory-extract", "debug"),
			("tools/polars-gen/Cargo.toml", "debug"),
			("target/0072", ""),
		],
		JUPYTER => &[("Cargo.toml", "debug"), ("jupyter/Cargo.toml", "debug")],
		CLI => &[("adapters/polars/Cargo.toml", "release")],
		CROSS
		| FIXED
		| CONTRACTS_EXCLUSIVE
		| "ci/preflight.py"
		| "tools/test_refresh_census.py" => &[],
		_ => return None,
	})
}

/// Builds a stage's tests start themselves, beyond its own commands.
fn nested(name: &str) -> &'static [(&'static str, &'static str)] {
	match name {
		"polars-suite" => &[("target/0073", "")],
		_ => &[],
	}
}

pub fn profile(command: &[String]) -> String {
	if command.iter().any(|a| a == "--release") {
		return "release".into();
	}
	if let Some(i) = command.iter().position(|a| a == "--profile") {
		let name = command.get(i + 1).map(String::as_str).unwrap_or_default();
		return match name {
			"dev" | "test" => "debug",
			"bench" => "release",
			other => other,
		}
		.into();
	}
	"debug".into()
}

pub fn cargo_verb(command: &[String]) -> &str {
	command[1..]
		.iter()
		.find(|a| !a.starts_with('+'))
		.map(String::as_str)
		.unwrap_or_default()
}

/// The explicit Cargo `+toolchain` selector, without its leading `+`, if any.
pub fn toolchain(command: &[String]) -> Option<&str> {
	command
		.get(1)
		.and_then(|a| a.strip_prefix('+'))
		.filter(|tc| !tc.is_empty())
}

pub fn manifest(command: &[String]) -> &str {
	command
		.iter()
		.position(|a| a == "--manifest-path")
		.and_then(|i| command.get(i + 1))
		.map_or("Cargo.toml", String::as_str)
}

/// The program a stage runs: a Rust stage mode by its logical name, else
/// the Python script it names.
pub fn script(command: &[String]) -> Option<&str> {
	if command[0] == crate::stage::PROGRAM {
		return match command.get(2).map(String::as_str) {
			Some("suite") => Some(SUITE),
			Some("clippy") => Some(CLIPPY),
			Some("cli") => Some(CLI),
			Some("jupyter") => Some(JUPYTER),
			Some("inventories") => Some(INVENTORIES),
			Some("file-adapter-parity") => Some(PARITY),
			Some("cross") => Some(CROSS),
			Some("contracts-exclusive") => Some(CONTRACTS_EXCLUSIVE),
			Some("fixed-route") => Some(FIXED),
			_ => None,
		};
	}
	command[1..]
		.iter()
		.find(|a| a.ends_with(".py"))
		.map(String::as_str)
}

/// The Rust stage modes, as the scheduler names them.
const PARITY: &str = "rnx-final stage file-adapter-parity";
pub const SUITE: &str = "rnx-final stage suite";
pub const CLIPPY: &str = "rnx-final stage clippy";
pub const CLI: &str = "rnx-final stage cli";
pub const JUPYTER: &str = "rnx-final stage jupyter";
pub const INVENTORIES: &str = "rnx-final stage inventories";
pub const CROSS: &str = "rnx-final stage cross";
pub const CONTRACTS_EXCLUSIVE: &str = "rnx-final stage contracts-exclusive";
pub const FIXED: &str = "rnx-final stage fixed-route";

fn is_cargo(command: &[String]) -> bool {
	Path::new(&command[0])
		.file_name()
		.is_some_and(|n| n == "cargo")
}

fn is_unittest(command: &[String]) -> bool {
	command.get(2).map(String::as_str) == Some("-m")
		&& command.get(3).map(String::as_str) == Some("unittest")
}

/// Refuse a stage whose writes the scheduler cannot name.
pub fn declared(name: &str, command: &[String]) -> Result<()> {
	if ALONE_STAGES.contains(&name)
		|| name == "commit-discipline"
		|| name.starts_with("fetch-")
		|| is_cargo(command)
	{
		return Ok(());
	}
	if (command[0] == "python3" || command[0] == crate::stage::PROGRAM)
		&& (script(command).is_some_and(|s| wrapper(s).is_some()) || is_unittest(command))
	{
		return Ok(());
	}
	Err(value_error(&format!(
		"stage writes are not declared: {name}"
	)))
}

/// Each manifest's Cargo target directory, as Cargo resolves it.
pub struct Targets {
	root: PathBuf,
	known: Mutex<BTreeMap<String, PathBuf>>,
}

impl Targets {
	pub fn new(root: &Path) -> Self {
		Self {
			root: root.to_owned(),
			known: Mutex::new(BTreeMap::new()),
		}
	}

	pub fn resolve(&self, path: &str) -> Result<PathBuf> {
		if !path.ends_with("Cargo.toml") {
			return Ok(self.root.join(path));
		}
		if let Some(known) = self.known.lock().unwrap().get(path) {
			return Ok(known.clone());
		}
		let output = std::process::Command::new("cargo")
			.args([
				crate::toolchain::cargo_arg(),
				"metadata",
				"--format-version",
				"1",
				"--no-deps",
				"--offline",
				"--manifest-path",
				path,
			])
			.current_dir(&self.root)
			.output()?;
		anyhow::ensure!(
			output.status.success(),
			"cargo metadata {path}: {}",
			String::from_utf8_lossy(&output.stderr).trim()
		);
		let meta: serde_json::Value = serde_json::from_slice(&output.stdout)?;
		let target = PathBuf::from(
			meta["target_directory"]
				.as_str()
				.context("cargo metadata has no target directory")?,
		);
		self.known
			.lock()
			.unwrap()
			.insert(path.into(), target.clone());
		Ok(target)
	}
}

fn lane(directory: &Path, profile: &str) -> String {
	// Python's `directory / ''` is the directory itself.
	if profile.is_empty() {
		directory.to_string_lossy().into_owned()
	} else {
		directory.join(profile).to_string_lossy().into_owned()
	}
}

/// The (target directory/profile) lanes a stage writes, or FIRST or ALONE.
pub fn resources(
	name: &str,
	command: &[String],
	root: &Path,
	targets: &Targets,
) -> Result<Resources> {
	declared(name, command)?;
	if ALONE_STAGES.contains(&name) {
		return Ok([ALONE.to_string()].into());
	}
	if name == "commit-discipline" || name.starts_with("fetch-") {
		return Ok([FIRST.to_string()].into());
	}
	let cargo = |argv: &[String]| -> Result<Resources> {
		if ["fmt", "fetch", "metadata"].contains(&cargo_verb(argv)) {
			return Ok(Resources::new());
		}
		Ok([lane(&targets.resolve(manifest(argv))?, &profile(argv))].into())
	};
	let mut lanes = Resources::new();
	for (place, kind) in nested(name) {
		lanes.insert(lane(&targets.resolve(place)?, kind));
	}
	if is_cargo(command) {
		lanes.extend(cargo(command)?);
		return Ok(lanes);
	}
	match script(command) {
		Some(SUITE) => {
			let stage = &command[command
				.iter()
				.position(|a| a == "--stage")
				.context("suite stage without --stage")?
				+ 1];
			let mut all = Resources::new();
			for recipe in catalog::recipes(stage, root)? {
				all.extend(cargo(&recipe)?);
			}
			Ok(all)
		}
		Some(CLIPPY) => {
			let prefix = format!(
				"column-clippy-{}",
				if command.iter().any(|a| a == "--adapter") {
					"adapter-"
				} else {
					""
				}
			);
			["published", "candidate"]
				.iter()
				.map(|role| {
					Ok(lane(
						&targets.resolve(&format!("target/{prefix}{role}"))?,
						"debug",
					))
				})
				.collect()
		}
		Some(path) => wrapper(path)
			.unwrap_or(&[])
			.iter()
			.map(|(place, kind)| Ok(lane(&targets.resolve(place)?, kind)))
			.collect(),
		None => Ok(Resources::new()),
	}
}

/// Threads a test command runs: its --test-threads, else the default.
pub fn test_threads(command: &[String]) -> usize {
	command
		.iter()
		.find_map(|a| a.strip_prefix("--test-threads="))
		.and_then(|n| n.parse().ok())
		.unwrap_or(TEST_THREADS)
}

/// Tokens a stage holds while it runs: its widest test run, else one.
pub fn weight(_name: &str, command: &[String], root: &Path) -> Result<usize> {
	if is_cargo(command) {
		return Ok(if cargo_verb(command) == "test" {
			test_threads(command)
		} else {
			1
		});
	}
	match script(command) {
		Some(SUITE) => {
			let stage = &command[command
				.iter()
				.position(|a| a == "--stage")
				.context("suite stage without --stage")?
				+ 1];
			// The stage runs every test recipe with --test-threads=4.
			Ok(
				if catalog::recipes(stage, root)?
					.iter()
					.any(|r| r.iter().any(|a| a == "test"))
				{
					4
				} else {
					1
				},
			)
		}
		Some(CROSS) => Ok(TEST_THREADS),
		// The paired builds and the vector workers use up to four slots.
		Some(FIXED) => Ok(FIXED_ROUTE_WIDTH),
		_ => Ok(1),
	}
}

pub fn conflict(a: &Resources, b: &Resources) -> bool {
	!a.is_disjoint(b)
		|| [a, b]
			.iter()
			.any(|r| r.contains(FIRST) || r.contains(ALONE))
}

/// Frozen ADR 0409 Decision 5 admission order (`Order C`, Step 2 replay freeze):
/// FIRST stages, `rune-suite`, short format and non-Cargo checks, then the root
/// `target/debug` lane ahead of longest-remaining-path order of the rest (with
/// `adapters/polars/target/debug` placed immediately after the initial weight-1
/// heavy lane heads to avoid early queued-run head-of-line blocking), preserving
/// relative order within every shared target lane and keeping ALONE stages last.
pub const FROZEN_ADMISSION_ORDER: [&str; 124] = [
	"commit-discipline",
	"fetch-Cargo.toml",
	"fetch-tools-project-Cargo.toml",
	"fetch-adapters-candle-Cargo.toml",
	"fetch-adapters-plot-Cargo.toml",
	"fetch-adapters-plot-core-Cargo.toml",
	"fetch-adapters-polars-Cargo.toml",
	"fetch-adapters-postgres-Cargo.toml",
	"fetch-demos-candle-Cargo.toml",
	"fetch-demos-polars-Cargo.toml",
	"fetch-servers-http-postgres-Cargo.toml",
	"rune-suite",
	"controller-controls",
	"polars-inventory-preflight",
	"format",
	"adapter-format",
	"project-format",
	"format-adapter-candle",
	"format-adapter-postgres",
	"format-package-no-std",
	"format-package-examples",
	"format-package-benches",
	"format-package-hegel",
	"format-package-column-probe",
	"format-package-measure-harness",
	"format-package-xtask",
	"format-package-polars-gen",
	"format-package-execute-guard",
	"format-package-builder",
	"format-package-generate",
	"format-package-site",
	"format-check-demos-candle-Cargo.toml",
	"format-check-demos-polars-Cargo.toml",
	"format-check-servers-http-postgres-Cargo.toml",
	"census-refresh-controls",
	"benchmark-protocol",
	"jupyter-format",
	"format-budget",
	"format-final",
	"format-engine-image",
	"format-file-provider",
	"format-plot",
	"format-plot-core",
	"file-oracle-stock-build",
	"inventory",
	"column-host",
	"root-tests",
	"root-tests-builtin-only",
	"root-tests-no-defaults",
	"async-test-support",
	"rune-integration",
	"generated-projects",
	"python-list",
	"file-adapter-parity",
	"polars-inventories",
	"lint-package-examples",
	"file-oracle-polars-build",
	"production-cli-build",
	"cross",
	"lint-package-benches",
	"adapter-clippy",
	"column-adapter-unit",
	"column-adapter-integration",
	"adapter-polars",
	"polars-suite",
	"jupyter-clippy",
	"jupyter-tests",
	"jupyter-kernel",
	"engine-image-controls",
	"clippy-engine-image",
	"file-provider-controls",
	"plot-controls",
	"plot-core-controls",
	"lint-package-xtask",
	"project-suite",
	"lint-check-demos-candle-Cargo.toml",
	"lint-check-demos-polars-Cargo.toml",
	"file-oracle-postgres-build",
	"adapter-postgres",
	"lint-package-builder",
	"lint-package-no-std",
	"clippy",
	"lint-package-generate",
	"file-oracle-candle-build",
	"adapter-candle",
	"lint-check-servers-http-postgres-Cargo.toml",
	"clippy-adapter-polars",
	"rune-clippy",
	"lint-package-site",
	"budget-controls",
	"clippy-budget",
	"final-controls",
	"lint-package-hegel",
	"suite-adapter-candle",
	"lint-package-measure-harness",
	"clippy-file-provider",
	"clippy-plot",
	"clippy-plot-core",
	"suite-adapter-postgres",
	"clippy-adapter-postgres",
	"clippy-adapter-candle",
	"lint-package-column-probe",
	"project-clippy",
	"package-no-std",
	"package-hegel",
	"lint-package-polars-gen",
	"package-examples",
	"clippy-final",
	"package-benches",
	"lint-package-execute-guard",
	"package-polars-gen",
	"package-xtask",
	"package-site",
	"check-servers-http-postgres-Cargo.toml",
	"package-builder",
	"package-generate",
	"check-demos-polars-Cargo.toml",
	"production-cli-controls",
	"package-execute-guard",
	"check-demos-candle-Cargo.toml",
	"package-measure-harness",
	"package-column-probe",
	"rune-contracts-exclusive",
	"fixed-route",
];

/// Pinned SHA-256 of `FROZEN_ADMISSION_ORDER.join("\n")` (ADR 0409 Step 2).
pub const FROZEN_ADMISSION_ORDER_SHA256: &str =
	"94aec3de0d98cbcbd642a4c018013a7f99fda3498c6480d2620371f4782345c8";

/// Compute the SHA-256 hex digest of [`FROZEN_ADMISSION_ORDER`] joined by `'\n'`.
pub fn frozen_admission_order_sha256() -> String {
	let joined = FROZEN_ADMISSION_ORDER.join("\n");
	crate::pyjson::hex(&<sha2::Sha256 as sha2::Digest>::digest(joined.as_bytes()))
}

/// Selection and receipts keep catalog order. Admission uses the frozen
/// ADR 0409 order with fixed-route moved after rune-suite.
/// Synthetic test selections containing non-catalog
/// names keep input order with `rune-suite` moved first after any FIRST/ALONE
/// prefix so synthetic unit controls remain deterministic.
pub fn admission_order(names: &[String]) -> Vec<usize> {
	let rank: BTreeMap<&str, usize> = FROZEN_ADMISSION_ORDER
		.iter()
		.enumerate()
		.map(|(pos, &name)| (name, pos))
		.collect();
	let mut order: Vec<usize> = (0..names.len()).collect();
	if names.iter().all(|name| rank.contains_key(name.as_str())) {
		order.sort_by_key(|&i| {
			let name = names[i].as_str();
			match name {
				"fixed-route" => (rank["rune-suite"], 1),
				_ => (rank[name], 0),
			}
		});
		return order;
	}
	if let Some(i) = names.iter().position(|name| name == "rune-suite") {
		let first = names[..i]
			.iter()
			.rposition(|name| {
				name == "commit-discipline"
					|| name.starts_with("fetch-")
					|| ALONE_STAGES.contains(&name.as_str())
			})
			.map_or(0, |j| j + 1);
		order[first..=i].rotate_right(1);
	}
	order
}

/// Its producers have passed and every earlier stage sharing a resource
/// has finished; an ALONE stage also waits for quiet.
pub fn ready(
	index: usize,
	plan: &[Resources],
	finished: &BTreeSet<usize>,
	running: &BTreeSet<usize>,
	producers: &[usize],
	succeeded: &BTreeSet<usize>,
) -> bool {
	gate(index, plan, finished, running, producers, succeeded).is_none()
}

/// The first readiness check a stage fails, in the order `ready` applies
/// them, or none when it is ready.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gate {
	/// It runs alone and another stage is running.
	Alone,
	/// These declared producers have not passed.
	Producers(Vec<usize>),
	/// This earlier, unfinished stage shares a resource lane with it.
	Lanes(usize),
}

pub fn gate(
	index: usize,
	plan: &[Resources],
	finished: &BTreeSet<usize>,
	running: &BTreeSet<usize>,
	producers: &[usize],
	succeeded: &BTreeSet<usize>,
) -> Option<Gate> {
	gate_after(
		index,
		0..index,
		plan,
		finished,
		running,
		producers,
		succeeded,
	)
}

pub fn gate_after(
	index: usize,
	mut earlier: impl Iterator<Item = usize>,
	plan: &[Resources],
	finished: &BTreeSet<usize>,
	running: &BTreeSet<usize>,
	producers: &[usize],
	succeeded: &BTreeSet<usize>,
) -> Option<Gate> {
	if plan[index].contains(ALONE) && !running.is_empty() {
		return Some(Gate::Alone);
	}
	let waiting: Vec<usize> = producers
		.iter()
		.copied()
		.filter(|j| !succeeded.contains(j))
		.collect();
	if !waiting.is_empty() {
		return Some(Gate::Producers(waiting));
	}
	earlier
		.find(|j| !finished.contains(j) && conflict(&plan[index], &plan[*j]))
		.map(Gate::Lanes)
}

/// Selection indices of each stage's declared prerequisites.
pub fn producers(stages: &[(String, Command)]) -> Vec<Vec<usize>> {
	let order: BTreeMap<&str, usize> = stages
		.iter()
		.enumerate()
		.map(|(i, (n, _))| (n.as_str(), i))
		.collect();
	stages
		.iter()
		.map(|(name, _)| {
			catalog::prerequisites(name)
				.iter()
				.filter_map(|p| order.get(p).copied())
				.collect()
		})
		.collect()
}

fn tree_bytes(path: &Path) -> std::io::Result<u64> {
	let mut total = 0;
	for entry in std::fs::read_dir(path)? {
		let entry = entry?;
		if matches!(
			entry.file_name().to_str(),
			Some(".rnx-cache-owner.json" | ".rnx-marks.json")
		) {
			continue;
		}
		let kind = entry.file_type()?;
		if kind.is_dir() {
			total += tree_bytes(&entry.path()).unwrap_or(0);
		} else if kind.is_file() {
			total += entry.metadata().map(|m| m.len()).unwrap_or(0);
		}
	}
	Ok(total)
}

/// Bytes a stage's target directory may add: a share of a warm one, all of
/// a missing one.
pub fn growth(resource: &str, root: &Path) -> u64 {
	growth_with_cold(resource, root, COLD_BYTES)
}

pub(crate) fn growth_with_cold(resource: &str, root: &Path, cold: u64) -> u64 {
	if resource == FIRST || resource == ALONE || !resource.starts_with(&*root.to_string_lossy()) {
		return 0;
	}
	match tree_bytes(Path::new(resource)) {
		Ok(size) if size > 0 => WARM_GROWTH_BYTES.max((size as f64 * WARM_GROWTH_SHARE) as u64),
		_ => cold,
	}
}

/// The jobserver environment of a stage that shares the pool: every stage
/// but the fixed-route screen and the Python test suites.
pub fn stage_environment(
	name: &str,
	command: &[String],
	pool: &Pool,
	held: usize,
) -> Vec<(String, String)> {
	if ALONE_STAGES.contains(&name)
		|| script(command) == Some(FIXED)
		|| is_unittest(command)
		|| matches!(script(command), Some("tools/test_refresh_census.py"))
	{
		return vec![];
	}
	let flags = pool.flags();
	vec![
		("MAKEFLAGS".into(), flags.clone()),
		("CARGO_MAKEFLAGS".into(), flags),
		("RUST_TEST_THREADS".into(), TEST_THREADS.to_string()),
		("RNX_FINAL_STAGE_TOKENS".into(), held.to_string()),
	]
}

/// Each stage's resources, weight, bulk roots, environment and producers
/// against the Python controller's at ADR 0284's witness revision.
#[cfg(test)]
mod gates {
	use super::*;

	/// `ready` as it was before `gate`, kept to hold the two equal.
	fn ready_before(
		index: usize,
		plan: &[Resources],
		finished: &BTreeSet<usize>,
		running: &BTreeSet<usize>,
		producers: &[usize],
		succeeded: &BTreeSet<usize>,
	) -> bool {
		if plan[index].contains(ALONE) && !running.is_empty() {
			return false;
		}
		if !producers.iter().all(|j| succeeded.contains(j)) {
			return false;
		}
		(0..index).all(|j| finished.contains(&j) || !conflict(&plan[index], &plan[j]))
	}

	#[test]
	fn the_gate_agrees_with_readiness_everywhere() {
		let lane = |s: &str| -> Resources { [s.to_string()].into() };
		let plans: Vec<Vec<Resources>> = vec![
			vec![lane("a"), lane("a"), lane("b")],
			vec![lane("a"), [ALONE.to_string()].into(), lane("b")],
			vec![[FIRST.to_string()].into(), lane("a"), lane("a")],
			vec![
				lane("a"),
				lane("b"),
				[ALONE.to_string(), "a".to_string()].into(),
			],
		];
		let subsets = |n: usize| -> Vec<BTreeSet<usize>> {
			(0..1u32 << n)
				.map(|m| (0..n).filter(|i| m & (1 << i) != 0).collect())
				.collect()
		};
		let mut checked = 0;
		for plan in &plans {
			let n = plan.len();
			for finished in subsets(n) {
				for running in subsets(n) {
					for succeeded in subsets(n) {
						for index in 0..n {
							for producers in [vec![], vec![0], (0..index).collect::<Vec<_>>()] {
								let a = ready_before(
									index, plan, &finished, &running, &producers, &succeeded,
								);
								let g =
									gate(index, plan, &finished, &running, &producers, &succeeded);
								assert_eq!(a, g.is_none(), "{plan:?} {index} {g:?}");
								checked += 1;
							}
						}
					}
				}
			}
		}
		assert!(checked > 10_000, "{checked}");
	}
}

#[cfg(test)]
mod witness {
	use super::*;
	use serde_json::json;

	#[test]
	fn overlap_preserves_the_handoff_and_waits_for_quiet_when_required() {
		let mut plan = vec![Resources::new(); 5];
		plan[4].insert(ALONE.into());
		let running = BTreeSet::from([0, 1]);
		let finished = BTreeSet::new();
		let succeeded = BTreeSet::new();
		assert_eq!(gate(2, &plan, &finished, &running, &[], &succeeded), None);
		assert_eq!(
			gate(3, &plan, &finished, &running, &[1], &succeeded),
			Some(Gate::Producers(vec![1]))
		);
		let finished = BTreeSet::from([1]);
		let running = BTreeSet::from([0, 2]);
		assert_eq!(gate(3, &plan, &finished, &running, &[1], &finished), None);
		assert_eq!(
			gate(4, &plan, &finished, &running, &[], &finished),
			Some(Gate::Alone)
		);
	}

	#[test]
	fn every_stage_is_scheduled_as_the_witness_schedules_it() {
		let root = Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../..")
			.canonicalize()
			.unwrap();
		let out = std::env::temp_dir().join("rnx-final-witness/FINAL-x");
		let stages = catalog::commands(&out, &root).unwrap();
		let expected = crate::witness::expected(
			"scheduling",
			&[
				("<OUT>", &out.to_string_lossy()),
				("<ROOT>", &root.to_string_lossy()),
			],
		);
		let targets = Targets::new(&root);
		let pool_dir = std::env::temp_dir().join(format!(
			"rnx-final-witness-pool-{}",
			crate::receipt::invocation_id()
		));
		std::fs::create_dir_all(&pool_dir).unwrap();
		let pool = Pool::create(&pool_dir.join("fifo"), 7).unwrap();
		let flags = pool.flags();
		for ((name, command), row) in stages.iter().zip(expected["rows"].as_array().unwrap()) {
			assert_eq!(json!(name), row["name"]);
			// ADR 0429 makes fixed-route shared and accounts for four workers.
			let expected_resources = if name == "fixed-route" {
				json!([])
			} else {
				row["resources"].clone()
			};
			let expected_weight = if name == "fixed-route" {
				json!(4)
			} else {
				row["weight"].clone()
			};
			assert_eq!(
				json!(resources(name, command, &root, &targets).unwrap()),
				expected_resources,
				"{name} resources"
			);
			assert_eq!(
				json!(weight(name, command, &root).unwrap()),
				expected_weight,
				"{name} weight"
			);
			assert_eq!(json!(declared_bulk(name)), row["bulk"], "{name} bulk");
			let environment: BTreeMap<String, String> = stage_environment(name, command, &pool, 7)
				.into_iter()
				.map(|(k, v)| (k, v.replace(&flags, "FLAGS")))
				.collect();
			assert_eq!(json!(environment), row["environment"], "{name} environment");
		}
		assert_eq!(json!(producers(&stages)), expected["producers"]);
		pool.close().unwrap();
		let _ = std::fs::remove_dir_all(&pool_dir);
	}
}
