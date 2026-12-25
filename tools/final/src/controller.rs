//! The final: live validation of every selected stage, durable acceptance,
//! then named-root release.
use crate::catalog::{self, Bulk};
use crate::child::{self, Stopper, value_error};
use crate::evidence::{self, Owners, publication_eligible};
use crate::failure::{self, ERROR_CAP, Environment, FINAL_CAP, bounded, sanitize};
use crate::guardian;
use crate::outputs;
use crate::receipt::{atomic_json, digest};
use crate::scheduler::{self, ALONE, Resources, Targets};
use crate::selection;
use crate::storage::WRITEBACK_BUDGET;
use crate::types;
use anyhow::{Context as _, Result, bail};
use job_budget::fifo::{Pool, Tokens};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const DISK_FLOOR_BYTES: u64 = 20 * 1024 * 1024 * 1024;
/// People wait on the complete final. Past an hour it fails, so a slow
/// stage is fixed when it appears rather than after the loop has doubled.
pub const WALL_BUDGET_SECONDS: f64 = 3600.0;
pub(crate) const DEBUG_RELEASE: &str = "RNX_FINAL_DEBUG_RELEASE";
/// Controller-accepted `rune-suite` producer receipt path injected at admission
/// into `rune-contracts-exclusive`.
pub const HANDOFF_RECEIPT: &str = "RNX_FINAL_HANDOFF_RECEIPT";
/// Controller-accepted SHA-256 of `rune-suite`'s bound producer receipt injected
/// at admission into `rune-contracts-exclusive`.
pub const HANDOFF_SHA256: &str = "RNX_FINAL_HANDOFF_SHA256";
const STAGE_TIMEOUT: Duration = Duration::from_secs(10800);

pub fn wall_budget_error(scope: &str, seconds: f64) -> Option<String> {
	(scope == "complete" && seconds > WALL_BUDGET_SECONDS).then(|| {
		format!(
			"complete final took {:.1} minutes; its budget is {}",
			seconds / 60.0,
			WALL_BUDGET_SECONDS as u64 / 60
		)
	})
}

/// What a test may replace, as the Python controls patch the same calls.
pub trait Hooks: Send + Sync {
	fn route_builds(&self) -> bool {
		false
	}
	/// Checks the approvals of `HEAD` before a run that counts starts.
	fn approvals(&self, _: &Path) -> Result<()> {
		Ok(())
	}
	fn suite_debug_target(
		&self,
		build_targets: Option<&crate::build_targets::BuildTargets>,
	) -> Option<PathBuf> {
		build_targets?.suite_debug_target().map(Path::to_owned)
	}
	fn head(&self, root: &Path) -> Option<String> {
		child::head(root)
	}
	fn disk_check(&self, root: &Path, out: &Path, environment: &Environment) -> Result<()> {
		disk_check(root, out, environment)
	}
	fn select(
		&self,
		root: &Path,
		out: &Path,
		names: Option<&[String]>,
		scope: &str,
		environment: &Environment,
	) -> Result<Value> {
		selection::select(root, out, names, "HEAD", Some(scope), environment)
	}
	fn check_selection(
		&self,
		selection_value: &Value,
		root: &Path,
		environment: &Environment,
	) -> Result<()> {
		selection::recheck_selection(selection_value, root, true, environment)
	}
	fn finalize(
		&self,
		selection_value: &Value,
		evidence_map: &Map<String, Value>,
		root: &Path,
		environment: &Environment,
	) -> Result<Value> {
		selection::finalize_pinned(selection_value, evidence_map, root, environment)
	}
	fn resources(
		&self,
		name: &str,
		command: &[String],
		root: &Path,
		targets: &Targets,
	) -> Result<Resources> {
		scheduler::resources(name, command, root, targets)
	}
	fn weight(&self, name: &str, command: &[String], root: &Path) -> Result<usize> {
		scheduler::weight(name, command, root)
	}
	fn tools_identity(&self, settings: &Settings) -> Result<Value> {
		tools_identity(settings)
	}
	fn disk_free(&self, path: &Path) -> Result<u64>;
	fn release(&self, owner: &mut Owners) -> Result<Value> {
		owner.release()
	}
	fn compact(
		&self,
		selection_value: &Value,
		evidence_map: &Map<String, Value>,
		owner: &Owners,
		tools: &Value,
	) -> Result<Value> {
		evidence::compact(selection_value, evidence_map, owner, tools)
	}
	fn diagnostics(
		&self,
		out: &Path,
		entries: &[evidence::Root],
		error: &str,
		environment: &Environment,
	) -> Result<()> {
		diagnostics(out, entries, error, environment)
	}
	/// Seconds since the final began.
	fn elapsed(&self, started: Instant) -> f64 {
		started.elapsed().as_secs_f64()
	}
	/// Tests run a fake child; None runs the stage's command.
	fn stage(&self, _call: &StageCall) -> Option<Result<child::Done>> {
		None
	}
	/// Called just before the controller blocks between passes; a control
	/// writes there to land between a refusal and the block.
	fn before_block(&self) {}
	/// The controller has taken a `Tokens` event and not yet cleared its
	/// flag: a control writes there to land while the event is outstanding.
	fn tokens_received(&self) {}
	/// A stage was just refused its tokens, inside its pass.
	fn after_token_refusal(&self) {}
	/// The watcher read a batch with a write in it and sent an event
	/// (`sent`) or found one outstanding.
	fn watcher_decided(&self, _sent: bool) {}
	/// The watch on the jobserver's writes; a control substitutes one.
	fn jobserver_watch(&self, pool: &Pool) -> Result<job_budget::fifo::Watch> {
		pool.watch()
	}
	/// Resource observation used to derive the final's jobserver pool width.
	fn memory_observation(&self) -> Result<job_budget::memory::Observation> {
		job_budget::memory::observe(&Default::default())
	}
	/// Two-phase specification for a stage, defaulting to ADR 0409's 13 stages.
	fn two_phase_spec(
		&self,
		name: &str,
		command: &[String],
	) -> Option<crate::two_phase::TwoPhaseSpec> {
		crate::two_phase::spec_for_command(name, command)
	}
}

/// Exact jobserver pool width bound for a scored complete final (ADR 0407 Decision 1).
pub const SCORED_POOL_WIDTH: usize = 14;

/// Derive the controller's effective pool width and structured schedule record
/// from one resource observation. When `enforce_scored_14` is true (a scored
/// complete final with automatic derivation), caps at `SCORED_POOL_WIDTH` (14)
/// and refuses to start if fewer than 14 tokens are derived.
pub fn resolve_pool_observation(
	observation: &job_budget::memory::Observation,
	enforce_scored_14: bool,
) -> Result<crate::schedule::PoolObservation> {
	resolve_pool_width(observation, enforce_scored_14.then_some(SCORED_POOL_WIDTH))
}

fn resolve_pool_width(
	observation: &job_budget::memory::Observation,
	required: Option<usize>,
) -> Result<crate::schedule::PoolObservation> {
	let derived = job_budget::memory::final_jobs(observation)?;
	let effective = if let Some(required) = required {
		anyhow::ensure!(
			derived >= required,
			"scored final requires {required} tokens, derived {derived} (mem_available_bytes={}, ancestor_headroom_bytes={}, binding_cgroup={}, binding_limit={})",
			observation.mem_available_bytes,
			observation.ancestor_headroom_bytes,
			observation.binding_cgroup,
			observation.binding_limit,
		);
		required
	} else {
		derived
	};
	let binding_limit = if observation.ancestor_headroom_bytes < observation.mem_available_bytes {
		format!(
			"{} ({})",
			observation.binding_limit, observation.binding_cgroup
		)
	} else {
		"host margin".to_owned()
	};
	Ok(crate::schedule::PoolObservation {
		effective_width: effective,
		derived_width: derived,
		mem_available_bytes: observation.mem_available_bytes,
		cpu_affinity: observation.cpu_ids.clone(),
		binding_limit,
		memory_events_high_delta: None,
	})
}

fn writeback_pool(
	admitted: &job_budget::memory::Observation,
	current: &job_budget::memory::Observation,
	parent: &Path,
) -> Result<(crate::schedule::PoolObservation, Value)> {
	let cap = WRITEBACK_BUDGET.reservation_bytes;
	let threshold = WRITEBACK_BUDGET.threshold_bytes;
	let cpus: Vec<_> = (0..8).chain(10..32).collect();
	anyhow::ensure!(
		admitted.cpu_ids == cpus && current.cpu_ids == cpus,
		"writeback CPU affinity changed"
	);
	anyhow::ensure!(
		admitted
			.groups
			.iter()
			.map(|g| &g.group)
			.eq(current.groups.iter().map(|g| &g.group)),
		"writeback admission cgroup hierarchy changed"
	);
	let available = admitted
		.groups
		.iter()
		.flat_map(|g| g.limits.values().flatten())
		.map(|limit| limit.raw_headroom_bytes)
		.fold(admitted.mem_available_bytes, u64::min);
	anyhow::ensure!(
		available >= threshold && job_budget::memory::final_jobs(admitted)? == 30,
		"invalid pre-mount writeback admission"
	);
	let mut outer = current.clone();
	outer.ancestor_headroom_bytes = outer.mem_available_bytes;
	outer.binding_cgroup = "host".into();
	outer.binding_limit = "MemAvailable".into();
	let mut found = false;
	for group in &current.groups {
		for (name, limit) in &group.limits {
			let Some(limit) = limit else { continue };
			if Path::new(&group.group) == parent && name == "memory.max" {
				anyhow::ensure!(limit.limit_bytes == cap, "private writeback cap changed");
				found = true;
				continue;
			}
			if limit.usable_bytes < outer.ancestor_headroom_bytes {
				outer.ancestor_headroom_bytes = limit.usable_bytes;
				outer.binding_cgroup = group.group.clone();
				outer.binding_limit = name.clone();
			}
		}
	}
	anyhow::ensure!(found, "missing private writeback cap");
	let width = resolve_pool_width(&outer, Some(30))?;
	let inside = job_budget::memory::final_jobs(current)?;
	Ok((
		width,
		json!({"available_before_mount":available,"threshold_bytes":threshold,"pre_mount_pool":30,"private_cap_bytes":cap,"inside_cap_pool":inside,"host_ancestor_pool":job_budget::memory::final_jobs(&outer)?}),
	))
}

#[cfg(test)]
mod writeback_tests {
	use super::*;
	use job_budget::memory::{Group, Limit, Observation};
	#[test]
	fn only_qualified_writeback_uses_the_pre_mount_pool() -> Result<()> {
		let budget = &*WRITEBACK_BUDGET;
		assert_eq!(budget.non_target_bytes, 39_130_275_840 + (12_u64 << 30));
		assert_eq!(
			budget.reservation_bytes,
			budget.non_target_bytes + budget.sampled_slice_shmem_limit_bytes
		);
		assert_eq!(
			budget.threshold_bytes,
			budget.reservation_bytes + budget.host_reserve_bytes
		);
		let parent = Path::new("/rnxwriteback01234567890123456789012345678901.slice");
		let mut outside = Observation {
			cpu_ids: (0..8).chain(10..32).collect(),
			mem_available_bytes: budget.threshold_bytes,
			ancestor_headroom_bytes: budget.threshold_bytes,
			binding_limit: "MemAvailable".into(),
			binding_cgroup: "host".into(),
			groups: vec![],
		};
		let mut inside = outside.clone();
		inside.ancestor_headroom_bytes = budget.reservation_bytes;
		inside.groups.push(Group {
			group: parent.display().to_string(),
			fields: BTreeMap::new(),
			current_bytes: 0,
			cache_credit_bytes: 0,
			limits: BTreeMap::from([(
				"memory.max".into(),
				Some(Limit {
					limit_bytes: budget.reservation_bytes,
					raw_headroom_bytes: budget.reservation_bytes,
					usable_bytes: budget.reservation_bytes,
				}),
			)]),
		});
		outside.groups.push(Group {
			limits: BTreeMap::new(),
			..inside.groups[0].clone()
		});
		assert_eq!(resolve_pool_width(&inside, None)?.derived_width, 26);
		assert_eq!(resolve_pool_observation(&inside, true)?.effective_width, 14);
		let (pool, receipt) = writeback_pool(&outside, &inside, parent)?;
		assert_eq!(pool.effective_width, 30);
		assert_eq!(receipt["inside_cap_pool"], 26);
		let mut low = outside.clone();
		low.mem_available_bytes -= 1;
		assert!(writeback_pool(&low, &inside, parent).is_err());
		assert!(writeback_pool(&outside, &inside, Path::new("/wrong.slice")).is_err());
		inside.groups.push(Group {
			group: "/outer".into(),
			..inside.groups[0].clone()
		});
		assert!(writeback_pool(&outside, &inside, parent).is_err());
		Ok(())
	}
}

/// The real calls.
pub struct Live;
impl Hooks for Live {
	fn route_builds(&self) -> bool {
		true
	}
	fn approvals(&self, root: &Path) -> Result<()> {
		crate::approval_origin::check(root)
	}
	fn disk_free(&self, path: &Path) -> Result<u64> {
		disk_free(path)
	}
}

/// Everything about one final that is fixed before its first stage.
#[derive(Clone)]
pub struct Settings {
	pub root: PathBuf,
	pub out: PathBuf,
	pub names: Option<Vec<String>>,
	pub scope: String,
	pub fresh: bool,
	pub environment: Environment,
	/// The running controller, which also serves as every stage's guardian.
	pub guardian: PathBuf,
	/// When the final began: before the controller was compiled, for a
	/// complete final the entry started.
	pub started: Instant,
	pub bootstrap: Option<Value>,
	/// The final's own unit, required for a complete final.
	pub unit: Option<String>,
	pub hooks: Arc<dyn Hooks>,
	/// Tests replace the job count; None derives it from the host.
	pub tokens: Option<usize>,
}

impl Settings {
	fn clean_run(&self) -> Option<&Value> {
		self.bootstrap
			.as_ref()
			.and_then(|record| record.get("clean_run"))
	}
}

/// One stage's call to its child, as a test runner sees it.
pub struct StageCall {
	pub name: String,
	pub command: Vec<String>,
	pub environment: Environment,
	pub log: PathBuf,
	pub directory: PathBuf,
}

pub fn disk_free(path: &Path) -> Result<u64> {
	let mut path = path.to_owned();
	while !path.exists() {
		path = path.parent().context("no existing ancestor")?.to_owned();
	}
	let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())?;
	let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
	// SAFETY: a valid path and an owned statvfs.
	if unsafe { libc::statvfs(c.as_ptr(), &mut stat) } != 0 {
		return Err(std::io::Error::last_os_error().into());
	}
	Ok(stat.f_bavail as u64 * stat.f_frsize as u64)
}

/// The shared 20 GiB admission of every build launcher: the final's root,
/// its directory and any `CARGO_TARGET_DIR`. The Python launchers ask
/// `ci/disk_space.py`, which a control holds to this rule.
pub fn disk_check(root: &Path, out: &Path, environment: &Environment) -> Result<()> {
	disk_check_with(root, out, environment, &disk_free)
}

/// `disk_check` with the free-space reading given, as a control replaces it.
pub fn disk_check_with(
	root: &Path,
	out: &Path,
	environment: &Environment,
	free: &dyn Fn(&Path) -> Result<u64>,
) -> Result<()> {
	let (pass, text) =
		disk_observation(&disk_paths(root, out, environment), DISK_FLOOR_BYTES, free)?;
	std::fs::OpenOptions::new()
		.write(true)
		.create_new(true)
		.open(out.join("disk-admission.json"))
		.and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()))?;
	if !pass {
		return Err(raise_called_process("ci/disk_space.py"));
	}
	Ok(())
}

/// The paths a launch is admitted for: the given ones, then a nonempty
/// `CARGO_TARGET_DIR`.
pub fn disk_paths(root: &Path, out: &Path, environment: &Environment) -> Vec<PathBuf> {
	let mut paths = vec![root.to_owned(), out.to_owned()];
	if let Some(target) = environment
		.get("CARGO_TARGET_DIR")
		.filter(|t| !t.is_empty())
	{
		paths.push(PathBuf::from(target));
	}
	paths
}

/// Each path's filesystem, judged at its nearest existing ancestor, against
/// the floor: whether every one has room, and the record as
/// `ci/disk_space.py` prints it. `free` reads a filesystem's free bytes.
pub fn disk_observation(
	paths: &[PathBuf],
	floor: u64,
	free: &dyn Fn(&Path) -> Result<u64>,
) -> Result<(bool, String)> {
	anyhow::ensure!(floor > 0, "positive disk reserve required");
	let mut rows = Vec::new();
	let mut pass = !paths.is_empty();
	for path in paths {
		let mut existing = std::fs::canonicalize(path).unwrap_or(path.clone());
		while !existing.exists() {
			existing = existing
				.parent()
				.context("no existing ancestor")?
				.to_owned();
		}
		let bytes = free(&existing)?;
		pass &= bytes >= floor;
		rows.push(format!("    {{\n      \"path\": {},\n      \"free_bytes\": {bytes},\n      \"minimum_free_bytes\": {floor}\n    }}", crate::pyjson::compact(&json!(existing.to_string_lossy()))?));
	}
	let text = format!(
		"{{\n  \"status\": \"{}\",\n  \"filesystems\": [\n{}\n  ]\n}}\n",
		if pass { "PASS" } else { "FAIL" },
		rows.join(",\n")
	);
	Ok((pass, text))
}

fn raise_called_process(what: &str) -> anyhow::Error {
	child::raise(
		"CalledProcessError",
		&format!("disk admission failed: {what}"),
	)
}

pub fn fresh_violation(root: &Path, fresh: bool, environment: &Environment) -> Option<String> {
	if environment
		.get("CARGO_TARGET_DIR")
		.is_some_and(|t| !t.is_empty())
	{
		return Some("final refuses CARGO_TARGET_DIR override".into());
	}
	if fresh {
		for manifest in catalog::MANIFESTS {
			if root
				.join(manifest)
				.parent()
				.is_some_and(|p| p.join("target").exists())
			{
				return Some(format!(
					"fresh acceptance refuses preexisting native target: {manifest}"
				));
			}
		}
	}
	None
}

fn executable_digest(name: &str, environment: &Environment) -> Option<String> {
	let path = environment
		.get("PATH")?
		.split(':')
		.map(|d| Path::new(d).join(name))
		.find(|p| p.is_file())?;
	digest(&std::fs::canonicalize(path).ok()?).ok()
}

/// The toolchain and the controller that ran this final.
fn tools_identity(settings: &Settings) -> Result<Value> {
	let rustc = std::process::Command::new("rustc")
		.args([crate::toolchain::cargo_arg(), "-vV"])
		.output()?;
	let executables: Map<String, Value> = ["cargo", "rustc", "git", "python3", "bwrap"]
		.iter()
		.filter_map(|n| {
			executable_digest(n, &settings.environment).map(|d| (n.to_string(), json!(d)))
		})
		.collect();
	Ok(json!({
		"rustc": String::from_utf8_lossy(&rustc.stdout),
		"controller": {"binary_sha256": digest(Path::new("/proc/self/exe"))?, "bootstrap": settings.bootstrap, "unit": settings.unit},
		"executables": executables,
	}))
}

/// General diagnostics of a failed final, bounded per stage and in total.
pub fn diagnostics(
	out: &Path,
	entries: &[evidence::Root],
	error: &str,
	environment: &Environment,
) -> Result<()> {
	let mut budget: usize = 4 * 1024 * 1024;
	let mut files = Vec::new();
	let mut stage_budgets: BTreeMap<String, usize> = BTreeMap::new();
	'entries: for entry in entries {
		let mut stage_budget = *stage_budgets
			.entry(entry.stage.clone())
			.or_insert(256 * 1024);
		let mut paths = Vec::new();
		walk(Path::new(&entry.path), &mut paths);
		paths.sort();
		for p in paths {
			let meta = std::fs::symlink_metadata(&p)?;
			let suffix = p
				.extension()
				.map(|e| format!(".{}", e.to_string_lossy()))
				.unwrap_or_default();
			if !meta.is_file() || ![".log", ".stderr", ".stdout"].contains(&suffix.as_str()) {
				continue;
			}
			if stage_budget.min(budget) < 1024 {
				break;
			}
			let take = stage_budget.min(budget).min(32768);
			let (data, truncated) = failure::log_excerpt(&p, take)?;
			let row = json!({
				"stage": entry.stage, "name": sanitize(&p.to_string_lossy(), environment), "bytes": meta.len(),
				"sha256": digest(&p)?, "truncated": truncated, "text": sanitize(&String::from_utf8_lossy(&data), environment),
			});
			let cost = python_dumps_len(&row)?;
			if cost > stage_budget.min(budget) {
				continue;
			}
			files.push(row);
			stage_budget -= cost;
			budget -= cost;
		}
		stage_budgets.insert(entry.stage.clone(), stage_budget);
		if budget < 1024 {
			break 'entries;
		}
	}
	let error = bounded(&sanitize(error, environment), 16384).0;
	let mut r = json!({"error": error, "files": files, "release_point": "explicit abandon; no automatic retention sweep"});
	while python_dumps_len(&r)? > 4 * 1024 * 1024 {
		r["files"].as_array_mut().unwrap().pop();
	}
	atomic_json(&out.join("DIAGNOSTICS.json"), &r)
}

/// `len(json.dumps(value).encode())`: default separators, ASCII escapes.
fn python_dumps_len(value: &Value) -> Result<usize> {
	let compact = crate::pyjson::compact(value)?;
	// Each separator gains a space: ", " and ": " (none inside strings, which
	// the compact form escapes).
	let mut extra = 0;
	let mut in_string = false;
	let mut escaped = false;
	for c in compact.chars() {
		if in_string {
			match (escaped, c) {
				(true, _) => escaped = false,
				(false, '\\') => escaped = true,
				(false, '"') => in_string = false,
				_ => {}
			}
		} else if c == '"' {
			in_string = true;
		} else if c == ',' || c == ':' {
			extra += 1;
		}
	}
	Ok(compact.len() + extra)
}

fn walk(path: &Path, out: &mut Vec<PathBuf>) {
	for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
		let p = entry.path();
		if entry.file_type().is_ok_and(|t| t.is_dir()) {
			walk(&p, out);
		}
		out.push(p);
	}
}

/// Each declared variable's digest, its value with this final's own paths
/// and job count substituted, so two finals' stage environments compare
/// without any value being kept, as the retired Python controller computed
/// them (ADR 0284's witness fixture).
pub fn environment_digests(
	env: &Environment,
	out: &Path,
	owner_id: &str,
	cross: Option<&Path>,
) -> Result<BTreeMap<String, String>> {
	static JOBS: std::sync::LazyLock<regex::Regex> =
		std::sync::LazyLock::new(|| regex::Regex::new(r"(^|\s)-j\d+").unwrap());
	let keys = child::environment(env)?;
	let mut rows = BTreeMap::new();
	for key in keys["keys"]
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(Value::as_str)
	{
		let mut value = env[key].clone();
		if let Some(cross) = cross {
			value = value.replace(&*cross.to_string_lossy(), "<CROSS>");
		}
		value = value.replace(&*out.to_string_lossy(), "<OUT>");
		if !owner_id.is_empty() {
			value = value.replace(owner_id, "<OWNER>");
		}
		if key == "CARGO_BUILD_JOBS" {
			value = "<TOKENS>".into();
		} else if key == HANDOFF_SHA256 {
			value = "<RUN>".into();
		} else if key.ends_with("MAKEFLAGS") {
			value = JOBS.replace_all(&value, "${1}-j<TOKENS>").into_owned();
		}
		rows.insert(
			key.to_owned(),
			crate::pyjson::hex(&<sha2::Sha256 as sha2::Digest>::digest(value.as_bytes())),
		);
	}
	Ok(rows)
}

/// Producer receipts inside owned roots outlive release, for parity.
fn retain_semantic(out: &Path, evidence_map: &Map<String, Value>, owner: &Owners) -> Result<()> {
	let roots: Vec<PathBuf> = owner
		.row
		.roots
		.iter()
		.map(|e| PathBuf::from(&e.path))
		.collect();
	for (name, reference) in evidence_map {
		let row: types::ChildResult =
			types::read(Path::new(reference["path"].as_str().unwrap_or_default()))?;
		let Some(binding) = row.producer.value() else {
			continue;
		};
		let receipt = PathBuf::from(&binding.receipt);
		if !roots.iter().any(|root| receipt.starts_with(root)) {
			continue;
		}
		anyhow::ensure!(
			digest(&receipt)? == binding.sha256,
			"producer receipt changed: {name}"
		);
		std::fs::create_dir_all(out.join("retained"))?;
		std::fs::copy(
			&receipt,
			out.join("retained").join(format!("{name}-RESULT.json")),
		)?;
	}
	Ok(())
}

/// The first failing stage: the final's cause, whatever ran beside it.
struct StageFailed {
	message: String,
	row: Value,
}

/// Git, Cargo and rustup search ancestors, including through a linked worktree.
fn neutral_parent(path: &Path) -> Result<bool> {
	for ancestor in path.ancestors() {
		for name in [
			".git",
			"Cargo.toml",
			".cargo",
			"rust-toolchain",
			"rust-toolchain.toml",
		] {
			match ancestor.join(name).symlink_metadata() {
				Ok(_) => return Ok(false),
				Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
				Err(e) => return Err(e.into()),
			}
		}
	}
	Ok(true)
}

fn scratch_parent(out: &Path) -> Result<&Path> {
	if neutral_parent(out)? {
		return Ok(out);
	}
	let parent = Path::new("/var/tmp");
	evidence::canonical(parent)?;
	anyhow::ensure!(
		neutral_parent(parent)?,
		"stage scratch under {} would inherit project configuration",
		parent.display()
	);
	Ok(parent)
}

/// The payload parent and the separately journaled TMPDIR root for this final.
struct StageScratch {
	parent: PathBuf,
	temporaries: PathBuf,
}

impl StageScratch {
	fn claim(run: Option<&Value>, out: &Path, owner: &mut Owners) -> Result<Self> {
		let label = "stage-temporaries";
		let (parent, temporaries) = if let Some(run) = run {
			let dir = Path::new(
				run["directory"]
					.as_str()
					.context("missing build directory")?,
			);
			// The clean entry has exclusive custody of this mode-0700 directory.
			(dir.join("scratch"), owner.assign(dir, label, Some("t"))?)
		} else {
			let parent = scratch_parent(out)?;
			(parent.to_owned(), owner.assign_private(parent, label)?)
		};
		Ok(Self {
			parent,
			temporaries,
		})
	}

	fn stage_dir(&self, index: usize, fixed_route: bool) -> PathBuf {
		if fixed_route {
			// TMPDIR participates in the fixed-route build recipe.
			self.parent.join("fixed-route-tmp")
		} else {
			self.temporaries.join(index.to_string())
		}
	}
}

/// Owned roots and the environment of one stage, fixed before it starts.
fn stage_environment(
	settings: &Settings,
	stage: (usize, &str),
	scratch_roots: &StageScratch,
	command: &[String],
	owner: &mut Owners,
	base: &Environment,
	pool: Option<(&Pool, usize)>,
) -> Result<Environment> {
	let (root, out) = (&settings.root, &settings.out);
	// Keep Cargo payloads outside caller configuration, even when the
	// durable receipt lives in the caller's checkout.
	let payload_parent = if settings.clean_run().is_some() {
		scratch_roots.parent.as_path()
	} else {
		out.as_path()
	};
	let lint_parent = if settings.clean_run().is_some() || crate::cli::development(&settings.scope)
	{
		// The archived xtask queries its enclosing Git revision. Keep its
		// original context below the verified checkout's ignored target.
		root.join("target/routing-cli")
	} else {
		out.clone()
	};
	let mut env = base.clone();
	if base.contains_key("RNX_FINAL_STORAGE_SAMPLE") {
		env.insert("RNX_FINAL_STORAGE_STAGE".into(), stage.1.to_owned());
		if let Some(slice) = crate::storage::fixture_slice(stage.1) {
			env.insert("RNX_FINAL_FIXTURE_SLICE".into(), slice);
		}
	}
	env.remove("RNX_FINAL_DEVELOPMENT");
	env.remove("RNX_FINAL_RUNTIME_AT_START");
	if stage.1 == "fixed-route" {
		env.insert(
			"CARGO_BUILD_JOBS".into(),
			scheduler::FIXED_ROUTE_WIDTH.to_string(),
		);
		if settings.clean_run().is_some() {
			env.insert("RNX_FINAL_RUNTIME_AT_START".into(), "1".into());
		}
	}
	if stage.1 == "commit-discipline" && crate::cli::development(&settings.scope) {
		env.insert("RNX_FINAL_DEVELOPMENT".into(), "1".into());
	}
	if let Some(area) = env.remove("RNX_FINAL_AREA")
		&& stage.1 == "fixed-route"
	{
		env.insert("RNX_FINAL_GATE_AREA".into(), area);
	}

	for key in [
		"RNX_FINAL_RUN",
		"RNX_FINAL_BASELINE",
		"RNX_FINAL_CANDIDATE",
		"RNX_FINAL_STARTED",
		"RNX_FINAL_RECEIPTS",
		"RNX_FINAL_RUNS_ROOT",
	] {
		env.remove(key);
	}
	let (index, name) = stage;
	let scratch = scratch_roots.stage_dir(
		index,
		settings.clean_run().is_some() && name == "fixed-route",
	);
	use std::os::unix::fs::DirBuilderExt as _;
	std::fs::DirBuilder::new().mode(0o700).create(&scratch)?;
	env.insert("TMPDIR".into(), scratch.display().to_string());
	// Product tests exercise the real cache-selection paths. Start them
	// cold, including children of Cargo that inherit the stage environment.
	let product_cache = scratch.join("product-cache");
	std::fs::DirBuilder::new()
		.mode(0o700)
		.create(&product_cache)?;
	env.insert("XDG_CACHE_HOME".into(), product_cache.display().to_string());
	env.insert(
		"RNX_PROJECT_CACHE".into(),
		product_cache.join("rnx/assemblies").display().to_string(),
	);
	env.insert(
		"RNX_FINAL_ROUTING_ROOT".into(),
		owner
			.assign(&root.join("target/routing-cli"), name, None)?
			.to_string_lossy()
			.into_owned(),
	);
	for kind in catalog::bulk_roots(name) {
		let (key, path) = match kind {
			Bulk::Baseline => (
				"RNX_FINAL_BASELINE_ROOT",
				owner.assign_private(&lint_parent, &format!("{name}-baseline"))?,
			),
			Bulk::Fixed => (
				"RNX_FINAL_FIXED_ROOT",
				owner.assign_private(payload_parent, &format!("{name}-payload"))?,
			),
			Bulk::Project => (
				"RNX_FINAL_PROJECT_ROOT",
				owner.assign_private(scratch_roots.parent.as_path(), &format!("{name}-project"))?,
			),
			Bulk::Cross => {
				let parent = PathBuf::from(
					&command[command
						.iter()
						.position(|a| a == "--out")
						.context("cross without --out")?
						+ 1],
				);
				let parent = parent
					.parent()
					.context("cross output has no parent")?
					.to_owned();
				let label = parent.file_name().map(|n| n.to_string_lossy().into_owned());
				let cross =
					owner.assign(&root.join("target/rnx-verify"), name, label.as_deref())?;
				if cross != parent {
					return Err(value_error("cross assignment differs from selection"));
				}
				("RNX_FINAL_CROSS_ROOT", cross)
			}
			Bulk::Parity => (
				"RNX_FINAL_PARITY_ROOT",
				owner.assign_private(payload_parent, "file-adapter-parity-payload")?,
			),
			Bulk::Contracts => (
				"RNX_FINAL_CONTRACT_ROOT",
				owner.assign_private(payload_parent, &format!("{name}-contracts"))?,
			),
		};
		env.insert(key.into(), path.to_string_lossy().into_owned());
	}
	if matches!(name, "polars-inventories" | "polars-suite") {
		let scratch = Path::new(&env["RNX_FINAL_ROUTING_ROOT"]).join("generator");
		env.insert(
			"RNX_FINAL_POLARS_SCRATCH".into(),
			scratch.display().to_string(),
		);
		let assets = if name == "polars-inventories" {
			owner.assign(payload_parent, "polars-assets", None)?
		} else {
			let entry = owner
				.row
				.roots
				.iter()
				.find(|entry| entry.stage == "polars-assets")
				.context("Polars suite started without the inventory producer")?;
			PathBuf::from(&entry.path)
		};
		env.insert(
			"RNX_FINAL_POLARS_ASSETS".into(),
			assets.join("inventories").display().to_string(),
		);
	}
	if name == "polars-suite" {
		env.insert(
			"RNX_ORACLE_RESULTS".into(),
			outputs::owned_report(out).to_string_lossy().into_owned(),
		);
	}
	// Fixed-route has a reserved width and cannot borrow additional FIFO tokens.
	if let Some((pool, held)) = pool {
		env.extend(scheduler::stage_environment(name, command, pool, held));
	}
	Ok(env)
}

/// Extract the controller-accepted `rune-suite` producer `(receipt, sha256)`
/// binding from its verified validation receipt.
fn extract_suite_handoff(validation: &Value) -> Result<(String, String)> {
	let val_path = Path::new(
		validation["path"]
			.as_str()
			.context("rune-suite validation missing path")?,
	);
	let val_sha = validation["sha256"]
		.as_str()
		.context("rune-suite validation missing sha256")?;
	if digest(val_path)? != val_sha {
		return Err(value_error(
			"rune-suite validation receipt changed at acceptance",
		));
	}
	let row: Value = serde_json::from_slice(&std::fs::read(val_path)?)?;
	let producer = row
		.get("producer")
		.context("rune-suite validation missing producer binding")?;
	if producer.get("status").and_then(Value::as_str) != Some("PASS") {
		return Err(value_error("rune-suite producer binding is not PASS"));
	}
	let receipt = producer["receipt"]
		.as_str()
		.filter(|s| !s.is_empty())
		.context("rune-suite producer binding missing receipt path")?
		.to_owned();
	let sha = producer["sha256"]
		.as_str()
		.filter(|s| !s.is_empty())
		.context("rune-suite producer binding missing sha256")?
		.to_owned();
	Ok((receipt, sha))
}

/// Copy a failed stage's cause while invocation-owned bulk still exists.
fn stage_failure(
	settings: &Settings,
	name: &str,
	done: &Value,
	owner: &Owners,
	row: &mut Value,
) -> String {
	let out = &settings.out;
	let environment = &settings.environment;
	let mut stage_error = done
		.get("error")
		.and_then(Value::as_str)
		.unwrap_or("child failed")
		.to_owned();
	let mut roots = vec![out.clone()];
	let attempt = (|| -> Result<Value> {
		roots = std::iter::once(out.clone())
			.chain(owner.row.roots.iter().map(|e| PathBuf::from(&e.path)))
			.collect();
		let validation_path = PathBuf::from(
			done["validation"]["path"]
				.as_str()
				.context("no validation")?,
		);
		let validation = failure::value(&validation_path, &roots)?;
		let producer = validation_path
			.parent()
			.unwrap_or(Path::new(""))
			.join("CHILD.json");
		let semantic = if producer.is_file() {
			PathBuf::from(
				failure::value(&producer, &roots)?["receipt"]
					.as_str()
					.unwrap_or_default(),
			)
		} else {
			validation_path.clone()
		};
		let cause = failure::value(&semantic, &roots)?;
		stage_error = failure::reason(&cause);
		let retained = if let Some(reference) = validation
			.get("failure")
			.or_else(|| cause.get("failure"))
			.filter(|f| failure::truthy(f))
		{
			failure::copy_bundle(out, reference, &roots, environment)?
		} else {
			let error = cause
				.get("error")
				.or_else(|| validation.get("error"))
				.map(failure::python_str)
				.unwrap_or_else(|| "child failed".into());
			failure::retain(
				out,
				name,
				Some(&semantic),
				&[out.join(format!("{name}.log"))],
				&roots,
				environment,
				&error,
			)?
		};
		let size: u64 = std::fs::read_dir(out.join("failure"))?
			.flatten()
			.filter_map(|e| e.metadata().ok())
			.map(|m| m.len())
			.sum::<u64>()
			+ std::fs::metadata(out.join("FAILURE.json"))?.len();
		if size as usize > FINAL_CAP {
			bail!(value_error("final failure diagnostics exceed bound"));
		}
		Ok(retained)
	})();
	let mut retained = None;
	match attempt {
		Ok(value) => retained = Some(value),
		Err(problem) => {
			// Diagnostics cannot replace the original failure or prevent release.
			row["failure_retention_error"] = json!(
				problem
					.downcast_ref::<child::Raised>()
					.map_or("Exception", |r| r.class)
			);
			if !out.join("failure").exists()
				&& let Some(path) = done["validation"]["path"].as_str()
			{
				retained = failure::retain(
					out,
					name,
					Some(Path::new(path)),
					&[out.join(format!("{name}.log"))],
					&roots,
					environment,
					&stage_error,
				)
				.ok();
			}
		}
	}
	if let Some(retained) = &retained {
		row["failure"] = retained.clone();
	}
	let detail = match &retained {
		Some(r) => r["error"].as_str().unwrap_or_default().to_owned(),
		None => bounded(&sanitize(&stage_error, environment), ERROR_CAP).0,
	};
	format!("stage failed: {name}; {detail}")
}

enum Event {
	DebugReleased,
	Done(
		usize,
		Result<child::Done>,
		Option<Box<crate::schedule::TwoPhaseTrace>>,
	),
	BuildReady(usize, Box<crate::two_phase::PreparedRun>),
	RunNeedsDoc(usize, Box<crate::two_phase::PreparedDoc>),
	Signal(i32),
	/// The jobserver fifo was written, or its watch overflowed: capacity
	/// may have changed (ADR 0290). At most one is outstanding.
	Tokens,
	/// The jobserver watch ended with an error; the controller must not
	/// sleep on it.
	WatchFailed(String),
}

/// The thread that turns jobserver writes into [`Event::Tokens`]. Dropping
/// it, on every return and unwinding, stops and joins the thread, so it
/// never outlives the pool.
struct Watcher {
	stop: job_budget::fifo::StopWatch,
	handle: Option<std::thread::JoinHandle<()>>,
}

impl Watcher {
	/// The suite writes the marker only after the routed invocation returns.
	/// Overflow can wake inotify too, so check the file before notifying.
	fn debug_release(path: &Path, sender: Notifier) -> Result<Self> {
		use job_budget::fifo::{Notice, Watch};
		std::fs::File::create_new(path)?;
		let watch = Watch::new(path)?;
		let stop = watch.stopper()?;
		let path = path.to_owned();
		let handle = std::thread::spawn(move || {
			let wait = || -> Result<()> {
				while watch.wait()? == Notice::Modified {
					if std::fs::read(&path)? == b"released" {
						sender.send(Event::DebugReleased);
						break;
					}
				}
				Ok(())
			};
			if let Err(error) = wait() {
				sender.send(Event::WatchFailed(format!("debug lane release: {error:#}")));
			}
		});
		Ok(Self {
			stop,
			handle: Some(handle),
		})
	}

	fn start(
		watch: job_budget::fifo::Watch,
		sender: Notifier,
		pending: Arc<AtomicBool>,
		hooks: Arc<dyn Hooks>,
	) -> Result<Self> {
		use job_budget::fifo::Notice;
		let stop = watch.stopper()?;
		let handle = std::thread::spawn(move || {
			loop {
				match watch.wait() {
					// The batch is read; one event covers it and any later
					// write until the controller clears the flag.
					Ok(Notice::Modified) => {
						let sent = !pending.swap(true, Ordering::SeqCst);
						hooks.watcher_decided(sent);
						if sent && !sender.send(Event::Tokens) {
							return;
						}
					}
					Ok(Notice::Stopped) => return,
					Err(error) => {
						let _ = sender.send(Event::WatchFailed(format!("{error:#}")));
						return;
					}
				}
			}
		});
		Ok(Self {
			stop,
			handle: Some(handle),
		})
	}
}

impl Drop for Watcher {
	fn drop(&mut self) {
		let _ = self.stop.stop();
		if let Some(handle) = self.handle.take() {
			let _ = handle.join();
		}
	}
}

/// Sends events to a running final: stage completions and signals.
#[derive(Clone)]
struct Notifier {
	sender: mpsc::Sender<Event>,
}

impl Notifier {
	fn send(&self, event: Event) -> bool {
		self.sender.send(event).is_ok()
	}
}

fn notifier() -> (Notifier, mpsc::Receiver<Event>) {
	let (sender, receiver) = mpsc::channel();
	(Notifier { sender }, receiver)
}

/// Run the selection concurrently; rows come back in selection order.
/// What the stages leave for acceptance: each stage's evidence, its row
/// in selection order, and the disk admission record.
#[derive(Default)]
struct Collected {
	build_targets: Option<crate::build_targets::BuildTargets>,
	pool_observation: Option<crate::schedule::PoolObservation>,
	events_before: Option<BTreeMap<String, u64>>,
	evidence: Map<String, Value>,
	rows: Vec<Value>,
	disk: Map<String, Value>,
}

pub(crate) fn bulk_demand(name: &str, private_build: bool, routed: bool) -> [u64; 3] {
	let mut checkout = 0;
	let mut output = 0;
	let mut scratch = 0;
	for kind in catalog::bulk_roots(name) {
		let bytes = scheduler::bulk_bytes(kind);
		match kind {
			Bulk::Cross => checkout += bytes,
			Bulk::Baseline if private_build => checkout += bytes,
			Bulk::Project => scratch += bytes,
			_ if private_build => scratch += bytes,
			_ => output += bytes,
		}
	}
	if routed {
		match name {
			"polars-inventories" => {
				checkout += 2 * scheduler::GIB; // generator
				output += 2 * scheduler::GIB; // consumer's inventories
			}
			"polars-suite" => checkout += 2 * scheduler::GIB,
			_ => {}
		}
	}
	[checkout, output, scratch]
}

fn run_stages(
	settings: &Settings,
	selection_value: &Value,
	owner: &mut Owners,
	base: &Environment,
	collected: &mut Collected,
	events: (&Notifier, &mpsc::Receiver<Event>, &AtomicI32),
	failure_mode: FailureMode,
) -> Result<Option<StageFailed>> {
	let Collected {
		build_targets,
		pool_observation,
		events_before,
		evidence: evidence_map,
		rows,
		disk,
	} = collected;
	let root = &settings.root;
	let stages: Vec<(String, Vec<String>)> = selection_value["stages"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|s| {
			(
				s[0].as_str().unwrap_or_default().to_owned(),
				serde_json::from_value(s[1].clone()).unwrap_or_default(),
			)
		})
		.collect();
	let targets = Targets::new(root);
	let plan: Vec<Resources> = stages
		.iter()
		.map(|(n, c)| {
			let mut resources = settings.hooks.resources(n, c, root, &targets)?;
			if let Some(targets) = build_targets.as_ref() {
				let lanes = targets.targets(n);
				if !lanes.is_empty()
					|| matches!(
						n.as_str(),
						"polars-inventory-preflight"
							| "polars-inventories"
							| "production-cli-controls"
					) {
					resources.retain(|r| r == scheduler::FIRST || r == scheduler::ALONE);
					resources.extend(lanes);
				}
			}
			Ok(resources)
		})
		.collect::<Result<_>>()?;
	let needs = scheduler::producers(&stages);
	let bulk: Vec<[u64; 3]> = stages
		.iter()
		.map(|(name, _)| {
			bulk_demand(
				name,
				settings.clean_run().is_some(),
				build_targets.is_some(),
			)
		})
		.collect();
	let tokens: usize = base
		.get("CARGO_BUILD_JOBS")
		.and_then(|j| j.parse().ok())
		.unwrap_or(1);
	let weights: Vec<usize> = stages
		.iter()
		.map(|(n, c)| settings.hooks.weight(n, c, root))
		.collect::<Result<_>>()?;
	// A stage runs its full test width; it is refused, not run on fewer tokens.
	let wide: Vec<String> = stages
		.iter()
		.zip(&weights)
		.filter(|(_, w)| **w > tokens)
		.map(|((n, _), w)| format!("{n} ({w})"))
		.collect();
	if !wide.is_empty() {
		return Err(value_error(&format!(
			"budget of {tokens} tokens is below the test width of {}",
			wide.join(", ")
		)));
	}
	let growth: BTreeMap<_, _> = plan
		.iter()
		.flatten()
		.collect::<BTreeSet<_>>()
		.into_iter()
		.map(|r| {
			let bytes = scheduler::growth(r, root);
			Ok((r.clone(), bytes))
		})
		.collect::<Result<_>>()?;
	let scratch_roots = StageScratch::claim(settings.clean_run(), &settings.out, owner)?;
	let parent = scratch_roots.parent.as_path();
	// Charge each writer to its device; sites sharing a device also share one floor.
	use std::os::unix::fs::MetadataExt as _;
	let sites = [root.as_path(), settings.out.as_path(), parent];
	let devices = [
		sites[0].metadata()?.dev(),
		sites[1].metadata()?.dev(),
		sites[2].metadata()?.dev(),
	];
	let bindings = std::array::from_fn::<_, 3, _>(|i| {
		devices[..i]
			.iter()
			.position(|&dev| dev == devices[i])
			.unwrap_or(i)
	});
	let declared = |indices: &mut dyn Iterator<Item = usize>| {
		if settings.clean_run().is_some() {
			return [0; 3];
		}
		let mut lanes = BTreeSet::new();
		let mut bytes = [0; 3];
		let mut count = 0;
		for i in indices {
			count += 1;
			for (site, demand) in bulk[i].iter().enumerate() {
				bytes[bindings[site]] += demand;
			}
			lanes.extend(plan[i].iter().cloned());
		}
		bytes[bindings[0]] += lanes.iter().map(|r| growth[r]).sum::<u64>();
		bytes[bindings[2]] += count.min(tokens) as u64 * scheduler::STAGE_SCRATCH_BYTES;
		bytes
	};
	let pool = Arc::new(Pool::create(&settings.out.join("jobserver.fifo"), tokens)?);
	// Armed before any stage, so no write after a refusal is missed.
	let tokens_pending = Arc::new(AtomicBool::new(false));
	let watch = settings
		.hooks
		.jobserver_watch(&pool)
		.context("start the jobserver watch")?;
	let watcher = Watcher::start(
		watch,
		events.0.clone(),
		tokens_pending.clone(),
		settings.hooks.clone(),
	)?;
	let estimates = declared(&mut (0..stages.len()));
	let keys = [
		("binding", "estimate_bytes", "lowest_free_bytes"),
		(
			"output_path",
			"output_estimate_bytes",
			"output_lowest_free_bytes",
		),
		(
			"scratch_path",
			"scratch_estimate_bytes",
			"scratch_lowest_free_bytes",
		),
	];
	disk.insert("floor_bytes".into(), json!(DISK_FLOOR_BYTES));
	disk.insert("lowest_free_bytes".into(), Value::Null);
	for (site, &(path, estimate, _)) in keys.iter().enumerate() {
		if bindings[site] == site {
			disk.insert(path.into(), json!(sites[site]));
			disk.insert(estimate.into(), json!(DISK_FLOOR_BYTES + estimates[site]));
		}
	}

	let mut running: BTreeMap<usize, (Tokens, Arc<Stopper>, std::thread::JoinHandle<()>)> =
		BTreeMap::new();
	let mut queued_runs: VecDeque<(usize, f64, Box<crate::two_phase::PreparedRun>)> =
		VecDeque::new();
	let mut queued_docs: VecDeque<(usize, Box<crate::two_phase::PreparedDoc>)> = VecDeque::new();
	let (mut finished, mut succeeded) = (BTreeSet::new(), BTreeSet::new());
	let mut done_rows: BTreeMap<usize, Value> = BTreeMap::new();
	let mut failed: Option<StageFailed> = None;
	let (sender, receiver, interrupted) = events;
	let mut environments: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
	let names: Vec<String> = stages.iter().map(|(n, _)| n.clone()).collect();
	let two_phase_specs: Vec<Option<crate::two_phase::TwoPhaseSpec>> = stages
		.iter()
		.map(|(n, c)| settings.hooks.two_phase_spec(n, c))
		.collect();
	let order = scheduler::admission_order(&names);
	let mut pending = order.clone();
	let mut blocked = BTreeMap::new();
	let stop_admission =
		|failed: &Option<StageFailed>| failed.is_some() && failure_mode != FailureMode::Continue;
	let mut held_lanes = plan.clone();
	let suite_debug = names
		.iter()
		.position(|n| n == "rune-suite")
		.zip(settings.hooks.suite_debug_target(build_targets.as_ref()));
	let root_debug_lane_key: Option<String> = settings
		.hooks
		.suite_debug_target(build_targets.as_ref())
		.map(|p| p.to_string_lossy().into_owned())
		.or_else(|| {
			plan.iter()
				.flatten()
				.find(|r| r.ends_with("/target/debug") || *r == "target/debug")
				.cloned()
		});
	let marker = scratch_roots.temporaries.join("release-rune-suite-debug");
	let _release_watch = suite_debug
		.as_ref()
		.map(|_| Watcher::debug_release(&marker, sender.clone()))
		.transpose()?;

	let recorder = std::cell::RefCell::new(crate::schedule::Recorder::new(&names));
	let now = || settings.hooks.elapsed(settings.started);
	let release_debug = |finished: &BTreeSet<usize>, held: &mut [Resources]| {
		if let Some((i, path)) = &suite_debug
			&& !finished.contains(i)
			&& held[*i].remove(path.to_string_lossy().as_ref())
		{
			recorder.borrow_mut().release_debug(*i, now());
		}
	};

	let stage_thread_panicked: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
	let suite_handoff: std::cell::RefCell<Option<(String, String)>> = std::cell::RefCell::new(None);
	let mut complete = |owner: &Owners,
	                    index: usize,
	                    result: Result<child::Done>,
	                    tp_trace: Option<crate::schedule::TwoPhaseTrace>,
	                    running: &mut BTreeMap<
		usize,
		(Tokens, Arc<Stopper>, std::thread::JoinHandle<()>),
	>,
	                    held_lanes: &mut [Resources],
	                    failed: &mut Option<StageFailed>,
	                    finished: &mut BTreeSet<usize>,
	                    succeeded: &mut BTreeSet<usize>,
	                    preserving_failure: bool| {
		let (join_res, give_res) = if let Some((tokens, _, handle)) = running.remove(&index) {
			(handle.join(), pool.give(tokens))
		} else {
			(Ok(()), Ok(()))
		};
		held_lanes[index].clear();
		finished.insert(index);
		let name = &stages[index].0;
		let result = result.and_then(|done| {
			if matches!(name.as_str(), "polars-inventories" | "polars-suite") {
				owner.release_child(name, "generator")?;
				if name == "polars-suite" {
					owner.release_child("polars-assets", "inventories")?;
				}
			}
			Ok(done)
		});
		let (cpu_user, cpu_system) = match &result {
			Ok(d) => (d.cpu_user_seconds, d.cpu_system_seconds),
			Err(_) => (None, None),
		};
		let done = match result {
			Ok(d) => {
				json!({"returncode": d.returncode, "validation": d.validation, "declared_output": d.declared_output})
			}
			Err(error) => {
				json!({"returncode": 1, "validation": null, "error": format!("{error:#}")})
			}
		};
		let mut row =
			json!({"name": name, "exit": done["returncode"], "validation": done["validation"]});
		if !done["declared_output"].is_null() {
			row["declared_output"] = done["declared_output"].clone();
		}
		if !done["validation"].is_null() {
			evidence_map.insert(name.clone(), done["validation"].clone());
		}
		if done["returncode"] != 0 && (failed.is_none() || failure_mode == FailureMode::Continue) {
			let message = stage_failure(settings, name, &done, owner, &mut row);
			failed.get_or_insert_with(|| StageFailed {
				message,
				row: row.clone(),
			});
		}
		if let Err(error) = owner.release_child("stage-temporaries", &index.to_string()) {
			row["exit"] = json!(1);
			row["cleanup_error"] = json!(error.to_string());
			failed.get_or_insert_with(|| StageFailed {
				message: error.to_string(),
				row: row.clone(),
			});
		}
		let mut passed = row["exit"] == 0;
		let mut suite_children: Option<Vec<crate::schedule::ChildTrace>> = None;
		if name == "rune-suite" {
			if passed
				&& !done["validation"].is_null()
				&& let Ok(binding) = extract_suite_handoff(&done["validation"])
			{
				*suite_handoff.borrow_mut() = Some(binding);
			}
			let require_children = passed
				&& stages[index].1.first().map(String::as_str) == Some(crate::stage::PROGRAM)
				&& settings.out.join("rune-suite/RESULT.json").is_file();
			let children_path = settings.out.join("rune-suite/CHILDREN.json");
			if children_path.is_file() {
				match std::fs::read(&children_path)
					.map_err(anyhow::Error::from)
					.and_then(|bytes| {
						serde_json::from_slice::<Vec<crate::schedule::ChildTrace>>(&bytes)
							.map_err(anyhow::Error::from)
					}) {
					Ok(children) if !children.is_empty() || !require_children => {
						suite_children = Some(children);
					}
					Ok(_) => {
						let msg = "rune-suite CHILDREN.json is empty".to_owned();
						row["exit"] = json!(1);
						row["error"] = json!(msg);
						passed = false;
						failed.get_or_insert_with(|| StageFailed {
							message: msg,
							row: row.clone(),
						});
					}
					Err(error) => {
						if require_children {
							let msg = format!("invalid rune-suite CHILDREN.json: {error:#}");
							row["exit"] = json!(1);
							row["error"] = json!(msg);
							passed = false;
							failed.get_or_insert_with(|| StageFailed {
								message: msg,
								row: row.clone(),
							});
						}
					}
				}
			} else if require_children {
				let msg = "rune-suite missing required CHILDREN.json".to_owned();
				row["exit"] = json!(1);
				row["error"] = json!(msg);
				passed = false;
				failed.get_or_insert_with(|| StageFailed {
					message: msg,
					row: row.clone(),
				});
			}
		}

		// Fail-closed jobserver return and idle FIFO reconciliation:
		// - Record every restoration and error in SCHEDULE.json.
		// - On a successful path, fail the final on any mismatch, deficit,
		//   surplus, return error, or unreconciled drain.
		// - On a failure or cancellation, keep the original verdict and record
		//   any repair/error beside it.
		// - Refill only with positive drain evidence from the group registry.
		let keep_prior_verdict = preserving_failure
			|| !passed
			|| failed.is_some()
			|| interrupted.load(Ordering::SeqCst) != 0;
		let capacity = pool.capacity();
		let mut fail_on_success = |msg: String| {
			if !keep_prior_verdict {
				row["exit"] = json!(1);
				row["error"] = json!(msg);
				passed = false;
				failed.get_or_insert_with(|| StageFailed {
					message: msg,
					row: row.clone(),
				});
			}
		};
		if join_res.is_err() {
			let msg = format!("stage thread for {name} panicked");
			stage_thread_panicked
				.borrow_mut()
				.get_or_insert_with(|| msg.clone());
			recorder
				.borrow_mut()
				.jobserver(crate::schedule::JobserverEvent {
					at: now(),
					event: "error".into(),
					stage: Some(name.clone()),
					capacity,
					observed: pool.available().ok(),
					restored: 0,
					error: Some(msg.clone()),
				});
			fail_on_success(msg);
		}
		if let Err(error) = give_res {
			let msg = format!("return jobserver tokens after {name}: {error:#}");
			recorder
				.borrow_mut()
				.jobserver(crate::schedule::JobserverEvent {
					at: now(),
					event: "error".into(),
					stage: Some(name.clone()),
					capacity,
					observed: pool.available().ok(),
					restored: 0,
					error: Some(msg.clone()),
				});
			fail_on_success(msg);
		}
		if running.is_empty()
			&& let Some((event, msg)) = reconcile_idle_pool(
				&pool,
				&owner.groups,
				name,
				stage_thread_panicked.borrow().as_deref(),
				now(),
			) {
			recorder.borrow_mut().jobserver(event);
			fail_on_success(msg);
		}

		if passed {
			succeeded.insert(index);
		}
		let ended_at = now();
		{
			let mut rec = recorder.borrow_mut();
			rec.end(index, ended_at, passed);
			rec.record_cpu(index, cpu_user, cpu_system);
			if let Some(mut children) = suite_children {
				let base = rec.started_at(index).unwrap_or(0.0);
				for child in &mut children {
					if let Some(q) = child.queued {
						child.queued = Some((base + q).clamp(base, ended_at));
					}
					let min_acq = child.queued.unwrap_or(base);
					if let Some(a) = child.acquired {
						child.acquired = Some((base + a).clamp(min_acq, ended_at));
					}
					let min_start = child.acquired.or(child.queued).unwrap_or(base);
					child.started = (base + child.started).clamp(min_start, ended_at);
					child.ended = (base + child.ended).clamp(child.started, ended_at);
				}
				rec.record_children(index, children);
			}
			if let Some(mut trace) = tp_trace {
				let base = rec.started_at(index).unwrap_or(0.0);
				clamp_two_phase_trace(&mut trace, base, ended_at);
				rec.record_two_phase(index, trace);
			}
		}
		done_rows.insert(index, row);
	};
	let finish_phase_tokens =
		|owner: &Owners,
		 index: usize,
		 running: &mut BTreeMap<usize, (Tokens, Arc<Stopper>, std::thread::JoinHandle<()>)>,
		 failed: &mut Option<StageFailed>| {
			let (tokens, _, handle) = running.remove(&index).expect("a running phase");
			let join_res = handle.join();
			let give_res = pool.give(tokens);
			let name = &stages[index].0;
			let capacity = pool.capacity();
			if join_res.is_err() {
				let msg = format!("stage thread for {name} panicked");
				stage_thread_panicked
					.borrow_mut()
					.get_or_insert_with(|| msg.clone());
				recorder
					.borrow_mut()
					.jobserver(crate::schedule::JobserverEvent {
						at: now(),
						event: "error".into(),
						stage: Some(name.clone()),
						capacity,
						observed: pool.available().ok(),
						restored: 0,
						error: Some(msg.clone()),
					});
				if failed.is_none() {
					*failed = Some(StageFailed {
						message: msg.clone(),
						row: json!({"name": name, "exit": 1, "error": msg}),
					});
				}
			}
			if let Err(error) = give_res {
				let msg = format!("return jobserver tokens after {name} phase: {error:#}");
				recorder
					.borrow_mut()
					.jobserver(crate::schedule::JobserverEvent {
						at: now(),
						event: "error".into(),
						stage: Some(name.clone()),
						capacity,
						observed: pool.available().ok(),
						restored: 0,
						error: Some(msg.clone()),
					});
				if failed.is_none() {
					*failed = Some(StageFailed {
						message: msg.clone(),
						row: json!({"name": name, "exit": 1, "error": msg}),
					});
				}
			}
			if running.is_empty()
				&& let Some((event, msg)) = reconcile_idle_pool(
					&pool,
					&owner.groups,
					name,
					stage_thread_panicked.borrow().as_deref(),
					now(),
				) {
				recorder.borrow_mut().jobserver(event);
				if failed.is_none() {
					*failed = Some(StageFailed {
						message: msg.clone(),
						row: json!({"name": name, "exit": 1, "error": msg}),
					});
				}
			}
		};
	let (mut token_waiting, mut tokens_noted) = (false, false);
	let outcome = (|| -> Result<()> {
		loop {
			if failure_mode == FailureMode::Continue && failed.is_some() {
				// A blocked consumer is itself a failed prerequisite of later stages.
				loop {
					let before = pending.len();
					pending.retain(|&index| {
						let producers: Vec<_> = needs[index]
							.iter()
							.filter(|&&producer| {
								finished.contains(&producer) && !succeeded.contains(&producer)
							})
							.map(|&producer| names[producer].clone())
							.collect();
						if producers.is_empty() {
							return true;
						}
						finished.insert(index);
						recorder.borrow_mut().wait(
							index,
							now(),
							"producers",
							producers.clone(),
							json!({"reason": "producer failed"}),
						);
						blocked.insert(
							index,
							json!({"name": names[index], "exit": 125, "validation": null, "blocked_by": producers}),
						);
						false
					});
					if before == pending.len() {
						break;
					}
				}
			}
			if pending.is_empty()
				&& running.is_empty()
				&& queued_runs.is_empty()
				&& queued_docs.is_empty()
			{
				return Ok(());
			}
			let signal = interrupted.load(Ordering::SeqCst);
			if signal != 0 {
				bail!(child::raise(
					"RuntimeError",
					&format!("final interrupted by signal {signal}")
				));
			}
			// A refused stage or queued run waits for tokens until a later pass admits it.
			token_waiting = false;
			if !stop_admission(&failed) {
				// Drain already-arrived events before admitting new work.
				let mut revisit = false;
				while let Ok(event) = receiver.try_recv() {
					match event {
						Event::Done(done, result, tp_trace) => {
							complete(
								owner,
								done,
								result,
								tp_trace.map(|t| *t),
								&mut running,
								&mut held_lanes,
								&mut failed,
								&mut finished,
								&mut succeeded,
								false,
							);
							recheck_written_selection(settings, selection_value, root)?;
						}
						Event::BuildReady(idx, mut prepared) => {
							finish_phase_tokens(owner, idx, &mut running, &mut failed);
							if prepared.release_lane_early {
								held_lanes[idx].clear();
								prepared.state.trace.lane_released = Some(now());
								revisit = true;
							}
							if stop_admission(&failed) || interrupted.load(Ordering::SeqCst) != 0 {
								let (done, trace) = crate::two_phase::cancel_queued_stage(
									&prepared.state,
									"cancelled before run phase",
								);
								drop(prepared);
								complete(
									owner,
									idx,
									done,
									Some(trace),
									&mut running,
									&mut held_lanes,
									&mut failed,
									&mut finished,
									&mut succeeded,
									true,
								);
							} else {
								queued_runs.push_back((idx, now(), prepared));
							}
						}
						Event::RunNeedsDoc(idx, prepared_doc) => {
							finish_phase_tokens(owner, idx, &mut running, &mut failed);
							if stop_admission(&failed) || interrupted.load(Ordering::SeqCst) != 0 {
								let (done, trace) = crate::two_phase::cancel_queued_stage(
									&prepared_doc.state,
									"cancelled before doc phase",
								);
								drop(prepared_doc);
								complete(
									owner,
									idx,
									done,
									Some(trace),
									&mut running,
									&mut held_lanes,
									&mut failed,
									&mut finished,
									&mut succeeded,
									true,
								);
							} else {
								queued_docs.push_back((idx, prepared_doc));
							}
						}
						Event::Signal(signal) => interrupted.store(signal, Ordering::SeqCst),
						Event::Tokens => tokens_noted = true,
						Event::DebugReleased => {
							release_debug(&finished, &mut held_lanes);
							revisit = true;
						}
						Event::WatchFailed(error) => {
							bail!(value_error(&format!("jobserver watch failed: {error}")))
						}
					}
				}
				if !stop_admission(&failed) && interrupted.load(Ordering::SeqCst) == 0 {
					// Decision 2: The oldest eligible queued run has the first claim on
					// width returned to the pool, ahead of new weight-1 builds; when the
					// full declared width is not free, stop the admission pass, record
					// the actual producer/lane/alone blocker on ineligible pending stages
					// and the queued-run token block ONLY on eligible pending stages, and
					// wait on existing FIFO events.
					let mut queued_block: Option<(String, Value)> = None;
					while let Some((q_idx, _, _)) = queued_runs.front() {
						let need = weights[*q_idx];
						let avail = pool.available()?;
						let lease = if avail >= need {
							pool.take(need)?
						} else {
							None
						};
						let Some(lease) = lease else {
							let owned_held: usize =
								running.values().map(|(l, _, _)| l.count()).sum();
							let pool_width = pool.capacity();
							let nested_borrow = owned_held + need <= pool_width;
							let blocker = stages[*q_idx].0.clone();
							let ev = json!({
								"reason": "queued_run_tokens",
								"weight": need,
								"owned_held": owned_held,
								"pool_width": pool_width,
								"available": avail,
								"nested_borrow": nested_borrow,
							});
							queued_block = Some((blocker, ev));
							token_waiting = true;
							settings.hooks.after_token_refusal();
							break;
						};
						let (index, queued_at, prepared) = queued_runs.pop_front().unwrap();
						let acquired_at = now().max(queued_at);
						let stopper = Arc::new(Stopper::default());
						let handle = spawn_two_phase_run(
							index,
							*prepared,
							queued_at,
							acquired_at,
							stopper.clone(),
							sender.clone(),
						);
						running.insert(index, (lease, stopper, handle));
					}
					// Decision 1: trailing weight-1 `--doc` phase for empty-doc stages
					// after their direct run returned its width.
					if queued_block.is_none() {
						while let Some((d_idx, _)) = queued_docs.front() {
							let avail = pool.available()?;
							let lease = if avail >= 1 { pool.take(1)? } else { None };
							let Some(lease) = lease else {
								let owned_held: usize =
									running.values().map(|(l, _, _)| l.count()).sum();
								let pool_width = pool.capacity();
								let nested_borrow = owned_held < pool_width;
								let blocker = stages[*d_idx].0.clone();
								let ev = json!({
									"reason": "queued_doc_tokens",
									"weight": 1,
									"owned_held": owned_held,
									"pool_width": pool_width,
									"available": avail,
									"nested_borrow": nested_borrow,
								});
								queued_block = Some((blocker, ev));
								token_waiting = true;
								settings.hooks.after_token_refusal();
								break;
							};
							let (index, prepared_doc) = queued_docs.pop_front().unwrap();
							let stopper = Arc::new(Stopper::default());
							let handle = spawn_two_phase_doc(
								index,
								*prepared_doc,
								stopper.clone(),
								sender.clone(),
							);
							running.insert(index, (lease, stopper, handle));
						}
					}
					let blocked_by_queued = if let Some((blocker, ev)) = queued_block {
						let t = now();
						let mut active_set: BTreeSet<usize> = running.keys().copied().collect();
						for (idx, _, _) in &queued_runs {
							active_set.insert(*idx);
						}
						for (idx, _) in &queued_docs {
							active_set.insert(*idx);
						}
						let name = |j: &usize| stages[*j].0.clone();
						for &later in &pending {
							if let Some(gate) = scheduler::gate_after(
								later,
								order.iter().copied().take_while(|i| *i != later),
								&held_lanes,
								&finished,
								&active_set,
								&needs[later],
								&succeeded,
							) {
								let (gate_name, behind) = match gate {
									scheduler::Gate::Alone => {
										("alone", active_set.iter().map(name).collect())
									}
									scheduler::Gate::Producers(p) => {
										("producers", p.iter().map(name).collect())
									}
									scheduler::Gate::Lanes(j) => ("lanes", vec![name(&j)]),
								};
								recorder.borrow_mut().wait(
									later,
									t,
									gate_name,
									behind,
									Value::Null,
								);
							} else {
								recorder.borrow_mut().ready(later, t);
								recorder.borrow_mut().wait(
									later,
									t,
									"queued",
									vec![blocker.clone()],
									ev.clone(),
								);
							}
						}
						true
					} else {
						false
					};

					if !blocked_by_queued {
						let pass = pending.clone();
						// The stages a refusal leaves unevaluated in this pass.
						let queue_rest = |position: usize, by: usize| {
							for &later in &pass[position + 1..] {
								recorder.borrow_mut().wait(
									later,
									now(),
									"queued",
									vec![stages[by].0.clone()],
									Value::Null,
								);
							}
						};
						for (position, &index) in pass.iter().enumerate() {
							// A stage that already failed stops admission before the next start.
							let mut queued_arrived = false;
							while let Ok(event) = receiver.try_recv() {
								match event {
									Event::Done(done, result, tp_trace) => {
										complete(
											owner,
											done,
											result,
											tp_trace.map(|t| *t),
											&mut running,
											&mut held_lanes,
											&mut failed,
											&mut finished,
											&mut succeeded,
											false,
										);
										recheck_written_selection(settings, selection_value, root)?;
									}
									Event::BuildReady(idx, mut prepared) => {
										finish_phase_tokens(owner, idx, &mut running, &mut failed);
										if prepared.release_lane_early {
											held_lanes[idx].clear();
											prepared.state.trace.lane_released = Some(now());
										}
										if stop_admission(&failed)
											|| interrupted.load(Ordering::SeqCst) != 0
										{
											let (done, trace) =
												crate::two_phase::cancel_queued_stage(
													&prepared.state,
													"cancelled before run phase",
												);
											drop(prepared);
											complete(
												owner,
												idx,
												done,
												Some(trace),
												&mut running,
												&mut held_lanes,
												&mut failed,
												&mut finished,
												&mut succeeded,
												true,
											);
										} else {
											queued_runs.push_back((idx, now(), prepared));
											queued_arrived = true;
										}
									}
									Event::RunNeedsDoc(idx, prepared_doc) => {
										finish_phase_tokens(owner, idx, &mut running, &mut failed);
										if stop_admission(&failed)
											|| interrupted.load(Ordering::SeqCst) != 0
										{
											let (done, trace) =
												crate::two_phase::cancel_queued_stage(
													&prepared_doc.state,
													"cancelled before doc phase",
												);
											drop(prepared_doc);
											complete(
												owner,
												idx,
												done,
												Some(trace),
												&mut running,
												&mut held_lanes,
												&mut failed,
												&mut finished,
												&mut succeeded,
												true,
											);
										} else {
											queued_docs.push_back((idx, prepared_doc));
											queued_arrived = true;
										}
									}
									Event::Signal(signal) => {
										interrupted.store(signal, Ordering::SeqCst)
									}
									// Noted, its flag still set: earlier stages of this
									// pass are rechecked only by the next pass.
									Event::Tokens => tokens_noted = true,
									Event::DebugReleased => {
										release_debug(&finished, &mut held_lanes);
										revisit = true;
									}
									Event::WatchFailed(error) => {
										bail!(value_error(&format!(
											"jobserver watch failed: {error}"
										)))
									}
								}
							}
							if stop_admission(&failed) || interrupted.load(Ordering::SeqCst) != 0 {
								break;
							}
							if queued_arrived {
								// Re-enter pass so the newly queued run gets first claim.
								revisit = true;
								break;
							}
							// Decision 2: queued runs and queued docs count as outstanding
							// at the alone boundary.
							let mut active_set: BTreeSet<usize> = running.keys().copied().collect();
							for (idx, _, _) in &queued_runs {
								active_set.insert(*idx);
							}
							for (idx, _) in &queued_docs {
								active_set.insert(*idx);
							}
							if let Some(gate) = scheduler::gate_after(
								index,
								order.iter().copied().take_while(|i| *i != index),
								&held_lanes,
								&finished,
								&active_set,
								&needs[index],
								&succeeded,
							) {
								let name = |j: &usize| stages[*j].0.clone();
								let (gate, behind) = match gate {
									scheduler::Gate::Alone => {
										("alone", active_set.iter().map(name).collect())
									}
									scheduler::Gate::Producers(p) => {
										("producers", p.iter().map(name).collect())
									}
									scheduler::Gate::Lanes(j) => ("lanes", vec![name(&j)]),
								};
								recorder
									.borrow_mut()
									.wait(index, now(), gate, behind, Value::Null);
								continue;
							}
							recorder.borrow_mut().ready(index, now());
							let estimates = declared(
								&mut pending.iter().copied().chain(active_set.iter().copied()),
							);
							let mut refusal = None;
							for (site, &path) in sites.iter().enumerate() {
								if bindings[site] != site {
									continue;
								}
								let key = keys[site].2;
								let bytes = estimates[site];
								let free = settings.hooks.disk_free(path)?;
								if disk
									.get(key)
									.and_then(Value::as_u64)
									.is_none_or(|l| free < l)
								{
									disk.insert(key.into(), json!(free));
								}
								let needed = DISK_FLOOR_BYTES + bytes;
								if free < needed {
									refusal = Some((path, free, needed));
									break;
								}
							}
							if let Some((path, free, needed)) = refusal {
								recorder.borrow_mut().wait(
									index,
									now(),
									"disk",
									vec![],
									json!({"path": path,"free_bytes": free, "needed_bytes": needed}),
								);
								queue_rest(position, index);
								if !active_set.is_empty() {
									break;
								}
								return Err(value_error(&format!(
									"disk admission before {} at {}: {free} bytes free, {needed} needed",
									stages[index].0,
									path.display()
								)));
							}
							// Decision 1: a two-phase stage's build phase is admitted on 1
							// token; every other stage takes its full declared weight whole.
							let admit_weight = if two_phase_specs[index].is_some() {
								1
							} else {
								weights[index]
							};
							let avail = pool.available()?;
							let lease = if avail >= admit_weight {
								pool.take(admit_weight)?
							} else {
								None
							};
							let Some(lease) = lease else {
								let owned_held: usize =
									running.values().map(|(l, _, _)| l.count()).sum();
								let pool_width = pool.capacity();
								let nested_borrow = owned_held + admit_weight <= pool_width;
								let ev = if nested_borrow {
									json!({
										"weight": admit_weight,
										"nested_borrow": true,
										"owned_held": owned_held,
										"pool_width": pool_width,
										"available": avail,
									})
								} else {
									json!({"weight": admit_weight})
								};
								token_waiting = true;
								settings.hooks.after_token_refusal();
								recorder
									.borrow_mut()
									.wait(index, now(), "tokens", vec![], ev);
								queue_rest(position, index);
								break;
							};
							let (name, command) = stages[index].clone();
							recheck_written_selection(settings, selection_value, root)?;
							let shared =
								(!plan[index].contains(ALONE)).then_some((&*pool, weights[index]));
							let mut env = match stage_environment(
								settings,
								(index, &name),
								&scratch_roots,
								&command,
								owner,
								base,
								shared,
							) {
								Ok(env) => env,
								Err(error) => {
									drop(lease);
									return Err(error);
								}
							};
							env.remove(DEBUG_RELEASE);
							env.remove(HANDOFF_RECEIPT);
							env.remove(HANDOFF_SHA256);
							if suite_debug.as_ref().is_some_and(|(i, _)| *i == index) {
								env.insert(DEBUG_RELEASE.into(), marker.display().to_string());
							}
							if name == "rune-contracts-exclusive" {
								match suite_handoff.borrow().as_ref() {
									Some((receipt, sha)) => {
										env.insert(HANDOFF_RECEIPT.into(), receipt.clone());
										env.insert(HANDOFF_SHA256.into(), sha.clone());
									}
									None => {
										drop(lease);
										return Err(value_error(
											"rune-contracts-exclusive admitted without accepted rune-suite producer binding",
										));
									}
								}
							}
							if let Some(targets) = build_targets.as_ref() {
								targets.environment(&name, &mut env)?;
							}
							let cross = command
								.windows(2)
								.find(|w| w[0] == "--out" && w[1].contains("rnx-verify"))
								.and_then(|w| Path::new(&w[1]).parent().map(Path::to_owned));
							environments.insert(
								name.clone(),
								environment_digests(
									&env,
									&settings.out,
									&owner.id,
									cross.as_deref(),
								)?,
							);
							pending.retain(|i| *i != index);
							recorder.borrow_mut().start(index, now());
							let stopper = Arc::new(Stopper::default());
							let handle = if let Some(spec) = two_phase_specs[index] {
								spawn_two_phase_build(
									settings,
									index,
									name,
									spec,
									weights[index],
									command,
									env,
									stopper.clone(),
									sender.clone(),
								)
							} else {
								spawn_stage(
									settings,
									index,
									name,
									command,
									env,
									stopper.clone(),
									sender.clone(),
								)
							};
							running.insert(index, (lease, stopper, handle));
							if plan[index].contains(ALONE) {
								queue_rest(position, index);
								break;
							}
						}
					}
				}
				if revisit && !stop_admission(&failed) {
					continue;
				}
			}
			if failure_mode == FailureMode::Cancel && failed.is_some() {
				return Ok(());
			}
			if failure_mode == FailureMode::Continue
				&& pending.iter().any(|&index| {
					needs[index].iter().any(|producer| {
						finished.contains(producer) && !succeeded.contains(producer)
					})
				}) {
				continue;
			}
			if running.is_empty() {
				if stop_admission(&failed) {
					while let Some((idx, _, prepared)) = queued_runs.pop_front() {
						let (done, trace) = crate::two_phase::cancel_queued_stage(
							&prepared.state,
							"cancelled after sibling failure",
						);
						drop(prepared);
						complete(
							owner,
							idx,
							done,
							Some(trace),
							&mut running,
							&mut held_lanes,
							&mut failed,
							&mut finished,
							&mut succeeded,
							true,
						);
					}
					while let Some((idx, prepared_doc)) = queued_docs.pop_front() {
						let (done, trace) = crate::two_phase::cancel_queued_stage(
							&prepared_doc.state,
							"cancelled after sibling failure",
						);
						drop(prepared_doc);
						complete(
							owner,
							idx,
							done,
							Some(trace),
							&mut running,
							&mut held_lanes,
							&mut failed,
							&mut finished,
							&mut succeeded,
							true,
						);
					}
					return Ok(());
				}
				if pending.is_empty() && queued_runs.is_empty() && queued_docs.is_empty() {
					return Ok(());
				}
				if !queued_runs.is_empty() || !queued_docs.is_empty() {
					// Idle pool can immediately satisfy queued phases on the next pass
					// unless an outside token holder is still draining; wait on tokens.
					if !token_waiting {
						continue;
					}
				} else {
					// Nothing runs and nothing could start: no later pass would differ.
					return Err(value_error(&format!(
						"no selected stage can start: {}",
						stages[pending[0]].0
					)));
				}
			}
			// Wait on a stage's end, a signal, or a write to the jobserver
			// while a stage waits on tokens.
			enum Woken {
				Tokens,
				Event(Event),
				Closed,
			}
			let woken = loop {
				if tokens_noted {
					tokens_noted = false;
					// Cleared before the recheck, never after: a write coalesced
					// under the old flag is covered by the coming pass, and a
					// later write sends a new event.
					tokens_pending.store(false, Ordering::SeqCst);
					if token_waiting {
						break Woken::Tokens;
					}
				}
				settings.hooks.before_block();
				recorder.borrow_mut().controller(now(), "blocked", None);
				match receiver.recv() {
					Ok(Event::Tokens) => {
						settings.hooks.tokens_received();
						tokens_noted = true;
					}
					Ok(Event::WatchFailed(error)) => {
						bail!(value_error(&format!("jobserver watch failed: {error}")))
					}
					Ok(event) => break Woken::Event(event),
					Err(_) => break Woken::Closed,
				}
			};
			let event = match woken {
				Woken::Tokens => {
					recorder
						.borrow_mut()
						.controller(now(), "woken", Some("tokens".into()));
					continue;
				}
				Woken::Event(event) => Some(event),
				Woken::Closed => None,
			};
			let by = match &event {
				Some(Event::Done(index, _, _))
				| Some(Event::BuildReady(index, _))
				| Some(Event::RunNeedsDoc(index, _)) => Some(stages[*index].0.clone()),
				Some(Event::Signal(_)) => Some("signal".to_string()),
				Some(Event::DebugReleased) => Some("rune-suite".to_string()),
				_ => None,
			};
			recorder.borrow_mut().controller(now(), "woken", by);
			match event {
				Some(Event::Done(index, result, tp_trace)) => {
					complete(
						owner,
						index,
						result,
						tp_trace.map(|t| *t),
						&mut running,
						&mut held_lanes,
						&mut failed,
						&mut finished,
						&mut succeeded,
						false,
					);
					// Recheck the clean tree and the pinned selection after every stage.
					recheck_written_selection(settings, selection_value, root)?;
				}
				Some(Event::BuildReady(idx, mut prepared)) => {
					finish_phase_tokens(owner, idx, &mut running, &mut failed);
					if prepared.release_lane_early {
						held_lanes[idx].clear();
						prepared.state.trace.lane_released = Some(now());
					}
					if stop_admission(&failed) || interrupted.load(Ordering::SeqCst) != 0 {
						let (done, trace) = crate::two_phase::cancel_queued_stage(
							&prepared.state,
							"cancelled before run phase",
						);
						drop(prepared);
						complete(
							owner,
							idx,
							done,
							Some(trace),
							&mut running,
							&mut held_lanes,
							&mut failed,
							&mut finished,
							&mut succeeded,
							true,
						);
					} else {
						queued_runs.push_back((idx, now(), prepared));
					}
				}
				Some(Event::RunNeedsDoc(idx, prepared_doc)) => {
					finish_phase_tokens(owner, idx, &mut running, &mut failed);
					if stop_admission(&failed) || interrupted.load(Ordering::SeqCst) != 0 {
						let (done, trace) = crate::two_phase::cancel_queued_stage(
							&prepared_doc.state,
							"cancelled before doc phase",
						);
						drop(prepared_doc);
						complete(
							owner,
							idx,
							done,
							Some(trace),
							&mut running,
							&mut held_lanes,
							&mut failed,
							&mut finished,
							&mut succeeded,
							true,
						);
					} else {
						queued_docs.push_back((idx, prepared_doc));
					}
				}
				Some(Event::DebugReleased) => release_debug(&finished, &mut held_lanes),
				Some(Event::Signal(signal)) => interrupted.store(signal, Ordering::SeqCst),
				_ => {}
			}
		}
	})();
	if outcome.is_err() || (failure_mode == FailureMode::Cancel && failed.is_some()) {
		// Stop every running stage, keep receipts,
		// drop queued runs cleanly, and return every token.
		for (_, stopper, _) in running.values() {
			stopper.stop();
		}
		while !running.is_empty() {
			match receiver.recv() {
				Ok(Event::Done(index, result, tp_trace)) => complete(
					owner,
					index,
					result,
					tp_trace.map(|t| *t),
					&mut running,
					&mut held_lanes,
					&mut failed,
					&mut finished,
					&mut succeeded,
					true,
				),
				Ok(Event::BuildReady(idx, prepared)) => {
					finish_phase_tokens(owner, idx, &mut running, &mut failed);
					let (done, trace) = crate::two_phase::cancel_queued_stage(
						&prepared.state,
						"producer interrupted by signal 15",
					);
					drop(prepared);
					complete(
						owner,
						idx,
						done,
						Some(trace),
						&mut running,
						&mut held_lanes,
						&mut failed,
						&mut finished,
						&mut succeeded,
						true,
					);
				}
				Ok(Event::RunNeedsDoc(idx, prepared_doc)) => {
					finish_phase_tokens(owner, idx, &mut running, &mut failed);
					let (done, trace) = crate::two_phase::cancel_queued_stage(
						&prepared_doc.state,
						"producer interrupted by signal 15",
					);
					drop(prepared_doc);
					complete(
						owner,
						idx,
						done,
						Some(trace),
						&mut running,
						&mut held_lanes,
						&mut failed,
						&mut finished,
						&mut succeeded,
						true,
					);
				}
				Ok(
					Event::Signal(_) | Event::Tokens | Event::DebugReleased | Event::WatchFailed(_),
				) => {}
				Err(_) => break,
			}
		}
		while let Some((idx, _, prepared)) = queued_runs.pop_front() {
			let (done, trace) = crate::two_phase::cancel_queued_stage(
				&prepared.state,
				"producer interrupted by signal 15",
			);
			drop(prepared);
			complete(
				owner,
				idx,
				done,
				Some(trace),
				&mut running,
				&mut held_lanes,
				&mut failed,
				&mut finished,
				&mut succeeded,
				true,
			);
		}
		while let Some((idx, prepared_doc)) = queued_docs.pop_front() {
			let (done, trace) = crate::two_phase::cancel_queued_stage(
				&prepared_doc.state,
				"producer interrupted by signal 15",
			);
			drop(prepared_doc);
			complete(
				owner,
				idx,
				done,
				Some(trace),
				&mut running,
				&mut held_lanes,
				&mut failed,
				&mut finished,
				&mut succeeded,
				true,
			);
		}
	}
	done_rows.extend(blocked);
	rows.extend(done_rows.into_values());
	atomic_json(&settings.out.join("ENVIRONMENTS.json"), &environments)?;
	// The watcher stops and joins before the pool closes and its fifo goes.
	drop(watcher);
	let pool = Arc::try_unwrap(pool).map_err(|_| anyhow::anyhow!("jobserver still shared"))?;
	let pool_capacity = pool.capacity();
	let closed = pool.close();
	if let Err(ref err) = closed {
		recorder
			.borrow_mut()
			.jobserver(crate::schedule::JobserverEvent {
				at: now(),
				event: "error".into(),
				stage: None,
				capacity: pool_capacity,
				observed: None,
				restored: 0,
				error: Some(format!("{err:#}")),
			});
	}
	if let Some(mut obs) = pool_observation.clone() {
		let events_after = crate::storage::memory_events();
		obs.memory_events_high_delta = events_before
			.as_ref()
			.and_then(|b| b.get("high"))
			.zip(events_after.as_ref().and_then(|a| a.get("high")))
			.map(|(before, after)| after.saturating_sub(*before));
		recorder.borrow_mut().record_pool(obs);
	}
	{
		let mut rec = recorder.borrow_mut();
		let metrics = crate::two_phase::compute_schedule_metrics(
			rec.stages(),
			&plan,
			&weights,
			root_debug_lane_key.as_deref(),
		);
		rec.record_metrics(metrics);
	}
	let schedule = std::mem::replace(
		&mut *recorder.borrow_mut(),
		crate::schedule::Recorder::new(&[]),
	)
	.finish();
	atomic_json(&settings.out.join("SCHEDULE.json"), &schedule)?;
	outcome?;
	if failed.is_none() {
		closed?;
	}
	Ok(failed)
}

/// Idle jobserver reconciliation predicate called by `complete()` whenever
/// `running` is empty.
/// - `outstanding != 0`: returns an `"error"` event.
/// - `available == capacity`: passes (`None`), without checking the group
///   registry (passing stages such as `controller-controls` intentionally leave
///   `GROUP-*.json` records with `drained: false`).
/// - `available > capacity`: returns a `"surplus"` event without refilling.
/// - `available < capacity`: requires positive drain evidence
///   (`stage_thread_panicked.is_none()` and `guardian::verify_all_drained(groups)`)
///   before calling `pool.reconcile_idle()`; otherwise refuses the refill and
///   returns `"unreconciled_drain"`.
pub fn reconcile_idle_pool(
	pool: &Pool,
	groups: &Path,
	stage_name: &str,
	stage_thread_panicked: Option<&str>,
	at: f64,
) -> Option<(crate::schedule::JobserverEvent, String)> {
	let capacity = pool.capacity();
	let outstanding = pool.outstanding();
	if outstanding != 0 {
		let msg = format!(
			"jobserver still has {outstanding} leased controller tokens after {stage_name}"
		);
		return Some((
			crate::schedule::JobserverEvent {
				at,
				event: "error".into(),
				stage: Some(stage_name.to_owned()),
				capacity,
				observed: pool.available().ok(),
				restored: 0,
				error: Some(msg.clone()),
			},
			msg,
		));
	}
	match pool.available() {
		Ok(avail) if avail == capacity => None,
		Ok(avail) if avail < capacity => {
			let drain_issue = stage_thread_panicked.map(str::to_owned).or_else(|| {
				crate::guardian::verify_all_drained(groups)
					.err()
					.map(|e| format!("{e:#}"))
			});
			if let Some(reason) = drain_issue {
				let msg = format!(
					"unreconciled jobserver drain after {stage_name} (refill refused): {reason}"
				);
				return Some((
					crate::schedule::JobserverEvent {
						at,
						event: "unreconciled_drain".into(),
						stage: Some(stage_name.to_owned()),
						capacity,
						observed: Some(avail),
						restored: 0,
						error: Some(msg.clone()),
					},
					msg,
				));
			}
			match pool.reconcile_idle() {
				Ok(0) => {
					let msg = format!(
						"jobserver token count changed while idle after {stage_name}: observed {avail} of {capacity} before reconcile"
					);
					Some((
						crate::schedule::JobserverEvent {
							at,
							event: "error".into(),
							stage: Some(stage_name.to_owned()),
							capacity,
							observed: Some(avail),
							restored: 0,
							error: Some(msg.clone()),
						},
						msg,
					))
				}
				Ok(restored) => {
					let msg = format!(
						"jobserver token deficit after {stage_name}: observed {avail} of {capacity}, restored {restored}"
					);
					Some((
						crate::schedule::JobserverEvent {
							at,
							event: "restored".into(),
							stage: Some(stage_name.to_owned()),
							capacity,
							observed: Some(avail),
							restored,
							error: None,
						},
						msg,
					))
				}
				Err(error) => {
					let msg =
						format!("jobserver reconciliation failed after {stage_name}: {error:#}");
					Some((
						crate::schedule::JobserverEvent {
							at,
							event: "error".into(),
							stage: Some(stage_name.to_owned()),
							capacity,
							observed: Some(avail),
							restored: 0,
							error: Some(msg.clone()),
						},
						msg,
					))
				}
			}
		}
		Ok(avail) => {
			let msg = format!(
				"jobserver token surplus after {stage_name}: observed {avail} exceeding capacity {capacity}"
			);
			Some((
				crate::schedule::JobserverEvent {
					at,
					event: "surplus".into(),
					stage: Some(stage_name.to_owned()),
					capacity,
					observed: Some(avail),
					restored: 0,
					error: Some(msg.clone()),
				},
				msg,
			))
		}
		Err(error) => {
			let msg = format!("count jobserver tokens after {stage_name}: {error:#}");
			Some((
				crate::schedule::JobserverEvent {
					at,
					event: "error".into(),
					stage: Some(stage_name.to_owned()),
					capacity,
					observed: None,
					restored: 0,
					error: Some(msg.clone()),
				},
				msg,
			))
		}
	}
}

fn recheck_written_selection(
	settings: &Settings,
	selection_value: &Value,
	root: &Path,
) -> Result<()> {
	if !settings.out.join("SELECTION.json").is_file() {
		return Err(value_error(
			"selection, source, policy or required gates changed",
		));
	}
	settings
		.hooks
		.check_selection(selection_value, root, &settings.environment)
}

fn spawn_stage(
	settings: &Settings,
	index: usize,
	name: String,
	command: Vec<String>,
	env: Environment,
	stopper: Arc<Stopper>,
	sender: Notifier,
) -> std::thread::JoinHandle<()> {
	let (root, out, guardian_exe, hooks) = (
		settings.root.clone(),
		settings.out.clone(),
		settings.guardian.clone(),
		settings.hooks.clone(),
	);
	let groups = PathBuf::from(env.get("RNX_FINAL_GROUPS").cloned().unwrap_or_default());
	std::thread::spawn(move || {
		let log = out.join(format!("{name}.log"));
		let directory = out.join(format!("{name}-child"));
		let call = StageCall {
			name: name.clone(),
			command: command.clone(),
			environment: env.clone(),
			log: log.clone(),
			directory: directory.clone(),
		};
		let result = match hooks.stage(&call) {
			Some(result) => result,
			None => {
				let after_root = root.clone();
				let after_out = out.clone();
				let after_name = name.clone();
				let after = move || outputs::finish_stage(&after_root, &after_name, &after_out);
				child::run(child::Run {
					command: &command,
					cwd: &root,
					root: &root,
					env: &env,
					log: &log,
					timeout: Some(STAGE_TIMEOUT),
					directory: &directory,
					groups: &groups,
					guardian: &guardian_exe,
					after: Some(&after),
					stop: Some(&stopper),
				})
			}
		};
		let _ = sender.send(Event::Done(index, result, None));
	})
}

fn clamp_two_phase_trace(trace: &mut crate::schedule::TwoPhaseTrace, base: f64, end: f64) {
	let end = end.max(base);
	let mut cursor = base;
	if let Some(ref mut b) = trace.build {
		b.started = b.started.clamp(cursor, end);
		b.ended = b.ended.clamp(b.started, end);
		cursor = b.ended;
	}
	if let Some(ref mut b) = trace.bind {
		b.started = b.started.clamp(cursor, end);
		b.ended = b.ended.clamp(b.started, end);
		cursor = b.ended;
	}
	if let Some(ref mut lr) = trace.lane_released {
		*lr = (*lr).clamp(base, end);
	}
	if let Some(ref mut r) = trace.run {
		r.queued = r.queued.clamp(cursor, end);
		r.acquired = r.acquired.clamp(r.queued, end);
		r.started = r.started.clamp(r.acquired, end);
		r.ended = r.ended.clamp(r.started, end);
		cursor = r.ended;
	}
	if let Some(ref mut d) = trace.doc_test {
		d.started = d.started.clamp(cursor, end);
		d.ended = d.ended.clamp(d.started, end);
	}
	if let Some(ref mut fb) = trace.fallback {
		fb.started = fb.started.clamp(base, end);
		fb.ended = fb.ended.clamp(fb.started, end);
	}
}

#[allow(clippy::too_many_arguments)]
fn spawn_two_phase_build(
	settings: &Settings,
	index: usize,
	name: String,
	spec: crate::two_phase::TwoPhaseSpec,
	declared_weight: usize,
	command: Vec<String>,
	env: Environment,
	stopper: Arc<Stopper>,
	sender: Notifier,
) -> std::thread::JoinHandle<()> {
	let groups = PathBuf::from(env.get("RNX_FINAL_GROUPS").cloned().unwrap_or_default());
	let params = crate::two_phase::BuildParams {
		index,
		name,
		spec,
		declared_weight,
		command,
		root: settings.root.clone(),
		out: settings.out.clone(),
		env,
		groups,
		guardian: settings.guardian.clone(),
		final_started: settings.started,
		timeout: STAGE_TIMEOUT,
	};
	std::thread::spawn(
		move || match crate::two_phase::execute_build_phase(params, &stopper) {
			crate::two_phase::BuildOutcome::Ready(prepared) => {
				let _ = sender.send(Event::BuildReady(index, prepared));
			}
			crate::two_phase::BuildOutcome::Finished { done, trace } => {
				let _ = sender.send(Event::Done(index, done, Some(trace)));
			}
		},
	)
}

fn spawn_two_phase_run(
	index: usize,
	prepared: crate::two_phase::PreparedRun,
	queued_at: f64,
	acquired_at: f64,
	stopper: Arc<Stopper>,
	sender: Notifier,
) -> std::thread::JoinHandle<()> {
	std::thread::spawn(move || {
		match crate::two_phase::execute_run_phase(prepared, queued_at, acquired_at, &stopper) {
			crate::two_phase::RunOutcome::NeedsDoc(prepared_doc) => {
				let _ = sender.send(Event::RunNeedsDoc(index, prepared_doc));
			}
			crate::two_phase::RunOutcome::Finished { done, trace } => {
				let _ = sender.send(Event::Done(index, done, Some(trace)));
			}
		}
	})
}

fn spawn_two_phase_doc(
	index: usize,
	prepared: crate::two_phase::PreparedDoc,
	stopper: Arc<Stopper>,
	sender: Notifier,
) -> std::thread::JoinHandle<()> {
	std::thread::spawn(move || {
		let outcome = crate::two_phase::execute_doc_phase(prepared, &stopper);
		let _ = sender.send(Event::Done(
			index,
			outcome.done,
			Some(Box::new(outcome.trace)),
		));
	})
}

/// Snapshot errors cannot prevent release after failed acceptance.
pub fn terminal(
	settings: &Settings,
	owner: Option<&mut Owners>,
	selection_value: Option<&Value>,
	evidence_map: &Map<String, Value>,
	tools: &Value,
	acceptance: &mut Value,
) -> Value {
	let out = &settings.out;
	let mut release = json!({"status": "FAIL"});
	let mut manifest = json!({"schema": 1, "candidate": acceptance["candidate"], "roots": []});
	let outcome = (|| -> Result<()> {
		let mut owner = owner;
		if let Some(owner) = owner.as_deref_mut() {
			guardian::drain_python_groups(&owner.groups)?;
			guardian::drain_guardians(&owner.groups, owner.row.unit.value().map(String::as_str))?;
			if let Some(selection_value) = selection_value {
				match settings
					.hooks
					.compact(selection_value, evidence_map, owner, tools)
				{
					Ok(m) => manifest = m,
					Err(error) => {
						acceptance["manifest_error"] = json!(format!("{error:#}"));
						if acceptance["status"] == "PASS" {
							// A passing acceptance may not release without its full manifest.
							return Err(error);
						}
						manifest["incomplete"] = json!(true);
						manifest["roots"] = json!(
							owner
								.row
								.roots
								.iter()
								.map(|e| json!({"owner": e}))
								.collect::<Vec<_>>()
						);
					}
				}
			}
			if acceptance["status"] != "PASS"
				&& let Err(error) = settings.hooks.diagnostics(
					out,
					&owner.row.roots,
					acceptance
						.get("error")
						.and_then(Value::as_str)
						.unwrap_or("None"),
					&settings.environment,
				) {
				acceptance["diagnostics_error"] = json!(format!("{error:#}"));
			}
		}
		types::write_as::<types::Acceptance>(&out.join("ACCEPTANCE.json"), acceptance)?;
		types::write_as::<types::Manifest>(&out.join("MANIFEST.json"), &manifest)?;
		if let Some(owner) = owner {
			retain_semantic(out, evidence_map, owner)?;
			release = settings.hooks.release(owner)?;
			release["acceptance_sha256"] = json!(digest(&out.join("ACCEPTANCE.json"))?);
			release["manifest_sha256"] = json!(digest(&out.join("MANIFEST.json"))?);
		}
		Ok(())
	})();
	if let Err(error) = outcome {
		release["status"] = json!("FAIL");
		release["error"] = json!(format!("{error:#}"));
		// Persist the original outcome even when the manifest failed.
		if !out.join("ACCEPTANCE.json").exists() {
			let _ = types::write_as::<types::Acceptance>(&out.join("ACCEPTANCE.json"), acceptance);
		}
	}
	if let Err(error) = types::write_as::<types::Release>(&out.join("RELEASE.json"), &release) {
		// A release that is not its type is recorded as a failed one.
		release = json!({"status": "FAIL", "error": format!("{error:#}")});
		let _ = types::write_as::<types::Release>(&out.join("RELEASE.json"), &release);
	}
	if release["status"] == "PASS" && out.join("fixed-route/RESULT.json").is_file() {
		let _ = (|| -> Result<()> {
			atomic_json(
				&out.join("fixed-route/PAYLOAD-RELEASE.json"),
				&json!({
					"status": "PASS", "payload": "released; artifact paths in measurement receipts are historical",
					"manifest_sha256": digest(&out.join("MANIFEST.json"))?, "release_sha256": digest(&out.join("RELEASE.json"))?,
				}),
			)
		})();
	}
	release
}

static SIGNAL_PIPE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
static SIGNAL_LISTENERS: std::sync::Mutex<Vec<Notifier>> = std::sync::Mutex::new(Vec::new());
static SIGNAL_SETUP: std::sync::Once = std::sync::Once::new();

extern "C" fn on_signal(signal: libc::c_int) {
	let fd = SIGNAL_PIPE.load(Ordering::Relaxed);
	let byte = signal as u8;
	// SAFETY: write(2) is async-signal-safe.
	unsafe { libc::write(fd, (&byte as *const u8).cast(), 1) };
}

/// SIGINT and SIGTERM become events for every running final, whichever
/// thread the kernel delivers them to; a stage's exec resets them.
fn signal_events(sender: Notifier) -> Result<()> {
	SIGNAL_LISTENERS.lock().unwrap().push(sender);
	let mut failure = None;
	SIGNAL_SETUP.call_once(|| {
		let mut fds = [0; 2];
		// SAFETY: two descriptors for the self-pipe, close-on-exec.
		if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
			failure = Some(std::io::Error::last_os_error());
			return;
		}
		SIGNAL_PIPE.store(fds[1], Ordering::Relaxed);
		std::thread::spawn(move || {
			let mut byte = 0u8;
			// SAFETY: blocking reads of the self-pipe's read end.
			while unsafe { libc::read(fds[0], (&mut byte as *mut u8).cast(), 1) } == 1 {
				SIGNAL_LISTENERS
					.lock()
					.unwrap()
					.retain(|s| s.send(Event::Signal(byte as i32)));
			}
		});
		for signal in [libc::SIGINT, libc::SIGTERM] {
			let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
			action.sa_sigaction = on_signal as *const () as usize;
			action.sa_flags = libc::SA_RESTART;
			// SAFETY: installing a handler that only writes to a pipe.
			unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) };
		}
	});
	match failure {
		Some(error) => Err(error.into()),
		None => Ok(()),
	}
}

struct DriverLock {
	file: std::fs::File,
	held: bool,
}

impl DriverLock {
	fn open(path: &Path) -> std::io::Result<Self> {
		let file = std::fs::OpenOptions::new()
			.read(true)
			.append(true)
			.create(true)
			.open(path)?;
		Ok(Self { file, held: false })
	}

	fn acquire(&mut self) -> Result<()> {
		self.file
			.try_lock()
			.map_err(|_| child::raise("BlockingIOError", "another final holds the driver lock"))?;
		self.held = true;
		Ok(())
	}
}

impl Drop for DriverLock {
	fn drop(&mut self) {
		if self.held {
			// A parallel fork can retain this open file description until exec.
			// Release its lock even if the child still has a copy.
			let _ = self.file.unlock();
		}
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FailureMode {
	Wait,
	Cancel,
	Continue,
}

pub fn run(settings: &Settings) -> Result<Value> {
	run_with_failure_mode(settings, FailureMode::Wait)
}

pub fn run_development(settings: &Settings, keep_going: bool) -> Result<Value> {
	anyhow::ensure!(
		crate::cli::development(&settings.scope),
		"expected a development scope"
	);
	let mode = if keep_going {
		FailureMode::Continue
	} else {
		FailureMode::Cancel
	};
	run_with_failure_mode(settings, mode)
}

fn run_with_failure_mode(settings: &Settings, failure_mode: FailureMode) -> Result<Value> {
	let scope = settings.scope.as_str();
	publication_eligible(scope)?;
	let development = crate::cli::development(scope);
	let root = std::fs::canonicalize(&settings.root)?;
	if !development {
		// The first stage that needs an approval comes after long builds.
		settings.hooks.approvals(&root)?;
	}
	let out = &settings.out;
	// Inspect fresh targets before this invocation creates any directory.
	let violation = fresh_violation(&root, settings.fresh, &settings.environment);
	std::fs::create_dir_all(out.parent().context("output has no parent")?)?;
	let static_phase = settings.hooks.route_builds()
		&& (development || (settings.clean_run().is_some() && scope != "docs"));
	if static_phase {
		let entries: BTreeSet<_> = std::fs::read_dir(out)?
			.map(|e| e.map(|entry| entry.file_name()))
			.collect::<std::io::Result<_>>()?;
		anyhow::ensure!(
			entries == BTreeSet::from(["STATIC.json".into()]),
			"the run needs only its pre-bootstrap static receipt"
		);
	} else if settings.clean_run().is_some() && scope != "docs" {
		let entries: BTreeSet<_> = std::fs::read_dir(out)?
			.map(|e| e.map(|entry| entry.file_name()))
			.collect::<std::io::Result<_>>()?;
		anyhow::ensure!(entries.is_empty(), "unexpected files in fresh output");
	} else {
		std::fs::create_dir(out).with_context(|| format!("output exists: {}", out.display()))?;
	}
	let registry = root.join("target/final-owners");
	std::fs::create_dir_all(&registry)?;
	let free_before = disk_free(&root)?;
	let (sender, receiver) = notifier();
	signal_events(sender.clone())?;
	let sampler = if let Some(run) = settings.clean_run().filter(|_| scope != "docs") {
		Some(crate::space::Sampler::start(
			PathBuf::from(run["directory"].as_str().context("missing directory")?),
			out.clone(),
			{
				let tx = sender.clone();
				move || {
					let _ = tx.send(Event::Signal(libc::SIGTERM));
				}
			},
		)?)
	} else {
		None
	};
	let interrupted = Arc::new(AtomicI32::new(0));
	// Stages fingerprint .git: no git command may refresh the index meanwhile.
	let mut environment = settings.environment.clone();
	environment.insert("GIT_OPTIONAL_LOCKS".into(), "0".into());
	let host_run = settings
		.clean_run()
		.filter(|_| scope == "complete" && settings.hooks.route_builds());
	let host_start = host_run.map(crate::clean::host_start).transpose()?;
	let observation = settings.hooks.memory_observation();
	let events_before = job_budget::memory::memory_events();
	let mut writeback_admission = None;
	let (tokens, pool_observation) = match settings.tokens {
		Some(tokens) => {
			let obs = observation.ok().map(|o| {
				let derived = job_budget::memory::final_jobs(&o).unwrap_or(tokens);
				let binding_limit = if o.ancestor_headroom_bytes < o.mem_available_bytes {
					format!("{} ({})", o.binding_limit, o.binding_cgroup)
				} else {
					"host margin".to_owned()
				};
				crate::schedule::PoolObservation {
					effective_width: tokens,
					derived_width: derived,
					mem_available_bytes: o.mem_available_bytes,
					cpu_affinity: o.cpu_ids,
					binding_limit,
					memory_events_high_delta: None,
				}
			});
			(tokens, obs)
		}
		None => {
			let required = (scope == "complete").then(|| {
				if host_start
					.as_ref()
					.is_some_and(|row| row["host"] == "strix")
				{
					30
				} else {
					SCORED_POOL_WIDTH
				}
			});
			let current = observation?;
			let obs = if required == Some(30) && host_run.is_some() {
				let backing = std::env::var("RNX_FINAL_WRITEBACK")
					.context("missing admitted writeback backing")?;
				let runtime = PathBuf::from(
					std::env::var_os("RUNTIME_DIRECTORY")
						.context("missing writeback runtime directory")?,
				);
				let proof: Value = serde_json::from_slice(&std::fs::read(
					runtime.join("WRITEBACK-ADMISSION.json"),
				)?)?;
				anyhow::ensure!(
					proof["path"].as_str() == Some(backing.as_str())
						&& proof["linger"] == "yes"
						&& proof["available_bytes"].as_u64().is_some_and(
							|free| free >= WRITEBACK_BUDGET.sampled_slice_shmem_limit_bytes
						),
					"writeback backing admission changed"
				);
				let admitted: job_budget::memory::Observation =
					serde_json::from_slice(&std::fs::read(runtime.join("admission.json"))?)?;
				let unit = settings.unit.as_deref().context("missing writeback unit")?;
				let parent = Path::new(unit)
					.parent()
					.context("missing writeback parent")?;
				let (width, mut receipt) = writeback_pool(&admitted, &current, parent)?;
				let path = out.join("WRITEBACK-ADMISSION.json");
				atomic_json(&path, &proof)?;
				receipt["backing_sha256"] = json!(digest(&path)?);
				writeback_admission = Some(receipt);
				width
			} else {
				resolve_pool_width(&current, required)?
			};
			(obs.effective_width, Some(obs))
		}
	};
	environment.insert("CARGO_BUILD_JOBS".into(), tokens.to_string());
	environment.insert("PYTHONDONTWRITEBYTECODE".into(), "1".into());
	environment.insert("RNX_FINAL".into(), "1".into());
	let settings = Settings {
		environment: environment.clone(),
		root: root.clone(),
		out: out.clone(),
		..settings.clone()
	};
	let candidate = settings.hooks.head(&root);
	let mut acceptance = json!({"status": "FAIL", "candidate": candidate, "acceptance_scope": scope, "mode": if settings.fresh { "fresh-clone" } else { "ordinary" }});
	let (mut selection_value, mut owner, mut failed_row) = (None, None, None);
	// Set once the stages begin: from then on the final owes a schedule.
	let mut scheduled = false;
	let mut storage = None;

	let (mut evidence_map, mut tools, mut rows, mut disk) =
		(Map::new(), json!({}), Vec::new(), Map::new());
	let mut lock = DriverLock::open(&registry.join("DRIVER.lock"))?;
	let outcome = (|| -> Result<()> {
		lock.acquire()?;
		let recovered = evidence::recover(&registry, guardian::drain_registry)?;
		let mut owners = Owners::with_unit(&registry, out, settings.unit.as_deref())?;
		environment.insert(
			"RNX_FINAL_GROUPS".into(),
			owners.groups.to_string_lossy().into_owned(),
		);
		let result = (|| -> Result<()> {
			if let Some(violation) = &violation {
				return Err(value_error(violation));
			}
			settings.hooks.disk_check(&root, out, &environment)?;
			let selected = settings.hooks.select(
				&root,
				out,
				settings.names.as_deref(),
				scope,
				&settings.environment,
			)?;
			if static_phase {
				let record: Value =
					serde_json::from_slice(&std::fs::read(out.join("STATIC.json"))?)?;
				anyhow::ensure!(
					record["status"] == "PASS"
						&& record["candidate"] == selected["record"]["candidate"]
						&& record["source"] == selected["source"],
					"source changed after the pre-bootstrap static checks"
				);
			}
			settings
				.hooks
				.check_selection(&selected, &root, &settings.environment)?;
			let build_targets = if !settings.hooks.route_builds() {
				None
			} else if development {
				let selection: types::Selection = types::conform(&selected, "selection")?;
				let baseline = selected["record"]["baseline"]
					.as_str()
					.context("missing build baseline")?;
				Some(crate::build_targets::BuildTargets::prepare_development(
					&root,
					out,
					baseline,
					selection.stages,
				)?)
			} else {
				let baseline = environment
					.get("RNX_FINAL_BASELINE")
					.context("missing build baseline")?;
				Some(crate::build_targets::BuildTargets::prepare(
					&root, out, baseline,
				)?)
			};
			types::write_as::<types::Selection>(&out.join("SELECTION.json"), &selected)?;
			selection_value = Some(selected.clone());
			tools = settings.hooks.tools_identity(&settings)?;
			let mut collected = Collected {
				build_targets,
				pool_observation: pool_observation.clone(),
				events_before: events_before.clone(),
				..Default::default()
			};
			if host_run.is_some() {
				let session = storage.insert(crate::storage::Session::start(
					&root,
					out,
					settings
						.unit
						.as_deref()
						.context("instrumented final requires a unit")?,
				)?);
				for row in selected["stages"].as_array().context("missing stages")? {
					session.stage(row[0].as_str().context("missing stage name")?)?;
				}
				environment.insert(
					"RNX_FINAL_STORAGE_SAMPLE".into(),
					session.latest.display().to_string(),
				);
				environment.insert("RNX_FINAL_WAIT_DIR".into(), out.display().to_string());
			}
			if settings
				.unit
				.as_deref()
				.and_then(|u| Path::new(u).file_name())
				.and_then(|name| name.to_str())
				.is_some_and(|s| s.starts_with("rnx-entry-rehearsal-"))
			{
				anyhow::ensure!(
					writeback_admission.is_some() && storage.is_some(),
					"entry rehearsal lacks Strix admission or storage"
				);
				bail!("entry rehearsal reached stage dispatch");
			}
			scheduled = true;
			let failure = run_stages(
				&settings,
				&selected,
				&mut owners,
				&environment,
				&mut collected,
				(&sender, &receiver, &interrupted),
				failure_mode,
			);

			// Rows and evidence count even when the stages ended in an error.
			(evidence_map, rows, disk) = (collected.evidence, collected.rows, collected.disk);
			let failure = failure?;
			if let Some(failure) = failure {
				failed_row = Some(failure.row);
				bail!(failure.message);
			}
			acceptance["status"] = json!("PASS");
			acceptance["finalization"] =
				settings
					.hooks
					.finalize(&selected, &evidence_map, &root, &settings.environment)?;
			acceptance["recovered"] = json!(recovered);
			Ok(())
		})();
		owner = Some(owners);
		result
	})();
	if let Err(error) = &outcome {
		acceptance["status"] = json!("FAIL");
		acceptance["error"] = match failed_row.as_ref().and_then(|r| r.get("failure")) {
			Some(f) => f["error"].clone(),
			None => json!(format!("{error:#}")),
		};
	}
	acceptance["checks"] = json!(rows);
	acceptance["seconds"] = json!(settings.hooks.elapsed(settings.started));
	if !disk.is_empty() {
		acceptance["disk"] = Value::Object(disk.clone());
	}
	// A final that ran its stages declares their schedule, so revalidation
	// requires it; without the record it cannot pass.
	if scheduled {
		match digest(&out.join("SCHEDULE.json")) {
			Ok(sha) => acceptance["schedule_sha256"] = json!(sha),
			Err(error) => {
				if acceptance["status"] == "PASS" || acceptance["error"].is_null() {
					acceptance["error"] = json!(format!("schedule record unreadable: {error:#}"));
				}
				acceptance["status"] = json!("FAIL");
			}
		}
	}
	// Throttling at the control group's high limit is evidence about a failed deadline.
	acceptance["memory"] = json!({"tokens": tokens.to_string(), "events_before": events_before, "events_after": crate::storage::memory_events()});
	if let Some(admission) = writeback_admission {
		acceptance["writeback_admission"] = admission;
	}
	if let Some(row) = &failed_row {
		acceptance["failed_stage"] = row["name"].clone();
		if let Some(f) = row.get("failure") {
			acceptance["failure"] = f.clone();
		}
	}
	if storage.is_some() {
		acceptance["storage_required"] = json!(true);
	}
	let release = terminal(
		&settings,
		owner.as_mut(),
		selection_value.as_ref(),
		&evidence_map,
		&tools,
		&mut acceptance,
	);
	let pass = acceptance["status"] == "PASS" && release["status"] == "PASS";
	// The declared schedule must still be the one bound below.
	let declared = acceptance.get("schedule_sha256").cloned();
	let schedule_now = digest(&out.join("SCHEDULE.json")).ok().map(|d| json!(d));
	let schedule_error = (declared.is_some() && declared != schedule_now)
		.then(|| json!("schedule record changed before binding"));
	let pass = pass && schedule_error.is_none();
	let records: Map<String, Value> = [
		"ACCEPTANCE",
		"MANIFEST",
		"RELEASE",
		"ENVIRONMENTS",
		"SCHEDULE",
		"STATIC",
	]
	.iter()
	.filter_map(|n| {
		digest(&out.join(format!("{n}.json")))
			.ok()
			.map(|d| (n.to_string(), json!(d)))
	})
	.collect();
	let mut r = json!({
		"status": if pass { "PASS" } else { "FAIL" }, "candidate": acceptance["candidate"], "seconds": settings.hooks.elapsed(settings.started),
		"checks": rows.iter().map(|row| {
			let mut check = json!({"name": row["name"], "exit": row["exit"]});
			if let Some(producers) = row.get("blocked_by") {
				check["blocked_by"] = producers.clone();
			}
			check
		}).collect::<Vec<_>>(),
		"error": acceptance.get("error").cloned().filter(|e| !e.is_null()).or(schedule_error).unwrap_or(Value::Null), "release_error": release.get("error").cloned().unwrap_or(Value::Null),
		"manifest_error": acceptance.get("manifest_error").cloned().unwrap_or(Value::Null), "diagnostics_error": acceptance.get("diagnostics_error").cloned().unwrap_or(Value::Null),
		"finalization": acceptance.get("finalization").cloned().unwrap_or(Value::Null), "remote_context": null,
		"acceptance_scope": scope, "complete_final": scope == "complete" && pass, "publication_eligible": publication_eligible(scope)? && pass,
		"free_bytes_before": free_before, "free_bytes_after": disk_free(&root)?, "records": records,
	});
	if let Some(selection) = &selection_value
		&& selection["record"]["phase"] == "fix"
	{
		r["fix_subject"] = selection["record"]["subject"].clone();
	}
	if r["status"] == "PASS"
		&& let Ok(gate_bytes) = std::fs::read(out.join("fixed-route/RESULT.json"))
		&& let Ok(gate) = serde_json::from_slice::<Value>(&gate_bytes)
		&& let Some(verdict) = crate::fixed_route::bound_verdict(&gate["effective_verdict"])
	{
		r["effective_verdict"] = json!(verdict);
		r["fixed_route_sha256"] = json!(digest(&out.join("fixed-route/RESULT.json"))?);
	}
	if let Some(row) = &failed_row {
		r["failed_stage"] = row["name"].clone();
		if let Some(f) = row.get("failure") {
			r["failure"] = f.clone();
		}
	}
	if let Some(owner) = &owner
		&& release["status"] == "PASS"
		&& let Err(error) = owner.retire()
	{
		r["status"] = json!("FAIL");
		r["complete_final"] = json!(false);
		r["publication_eligible"] = json!(false);
		r["retirement_error"] = json!(format!("{error:#}"));
	}
	if let Some(run) = host_run {
		match crate::clean::finish_host(&root, run, out) {
			Ok(host) => {
				r["records"]["HOST"] = json!(digest(&out.join("HOST.json"))?);
				r["remote_context"] = json!({"host": host["host"]});
				if host["status"] != "PASS" {
					r["status"] = json!("FAIL");
					r["complete_final"] = json!(false);
					r["publication_eligible"] = json!(false);
					r["error"] = json!("final host reported a kernel hardware error");
				}
			}
			Err(error) => {
				r["status"] = json!("FAIL");
				r["complete_final"] = json!(false);
				r["publication_eligible"] = json!(false);
				r["error"] = json!(format!("final host verification: {error:#}"));
			}
		}
	}
	// The budget covers the whole run: stages, finalization and release.
	if r["status"] == "PASS" && scope == "complete" && settings.clean_run().is_some() {
		match crate::gate_inputs::retain(&root, out) {
			Ok(sha) => r["records"]["GATEINPUTS"] = json!(sha),
			Err(e) => {
				r["status"] = json!("FAIL");
				r["complete_final"] = json!(false);
				r["publication_eligible"] = json!(false);
				r["error"] = json!(format!("retaining gate inputs: {e:#}"));
			}
		}
	}
	let mut seconds = settings.hooks.elapsed(settings.started);
	let mut limit = Some(WALL_BUDGET_SECONDS);
	if let Some(run) = settings.clean_run() {
		// A docs successor completes its nested checks before releasing the enclosing run.
		if scope != "docs" {
			let usage = sampler.context("missing filesystem sampler")?.finish();
			let released = crate::clean::release(&root, out, run);
			let settled = usage.and(released);
			match settled {
				Ok(record) => {
					seconds = record.elapsed()?;
					r["records"]["CLEANUP"] = json!(digest(&out.join("CLEANUP.json"))?);
				}
				Err(e) => {
					r["status"] = json!("FAIL");
					r["publication_eligible"] = json!(false);
					r["complete_final"] = json!(false);
					r["release_error"] = json!(format!("{e:#}"));
				}
			}
		}
		limit = run["limits"]["seconds"].as_u64().map(|n| n as f64);
	}
	if let Some(session) = storage {
		match session
			.finish()
			.and_then(|()| digest(&out.join("STORAGE.json")))
		{
			Ok(hash) => r["records"]["STORAGE"] = json!(hash),
			Err(error) => {
				r["status"] = json!("FAIL");
				r["complete_final"] = json!(false);
				r["publication_eligible"] = json!(false);
				r["error"] = json!(format!(
					"{}storage: {error:#}",
					r["error"]
						.as_str()
						.map(|s| format!("{s}; "))
						.unwrap_or_default()
				));
			}
		}
	}
	r["seconds"] = json!(seconds);
	if scope == "complete"
		&& let Some(maximum) = limit
		&& seconds > maximum
	{
		let error = format!(
			"complete final took {:.1} minutes; its budget is {}",
			seconds / 60.0,
			maximum / 60.0
		);
		r["status"] = json!("FAIL");
		r["complete_final"] = json!(false);
		r["publication_eligible"] = json!(false);
		r["wall_budget_error"] = json!(error);
		if r["error"].is_null() {
			r["error"] = json!(error);
		}
	}
	if settings.clean_run().is_some() && scope == "complete" && r["status"] != "PASS" {
		crate::gate_inputs::discard(out)?;
	}
	let result_path = out.join("RESULT.json");
	child_publish(&result_path, &r)?;
	if let Some(run) = settings.clean_run()
		&& scope == "complete"
		&& r["status"] == "PASS"
	{
		if run["limits"].is_null() {
			let cleanup: crate::clean::Cleanup =
				serde_json::from_reader(std::fs::File::open(out.join("CLEANUP.json"))?)?;
			atomic_json(
				&out.join("DERIVED-LIMITS.json"),
				&cleanup.limits(&result_path)?,
			)?;
		}
		let area = Path::new(
			settings
				.environment
				.get("RNX_FINAL_AREA")
				.context("missing build area")?,
		);
		crate::gate_inputs::index(
			area,
			r["candidate"].as_str().context("missing candidate")?,
			out,
		)?;
	}
	Ok(r)
}

/// The controller's own result: no validation context binds it.
fn child_publish(path: &Path, value: &Value) -> Result<()> {
	types::write_as::<types::FinalResult>(path, value)
}

/// The paths an amend changed, when it changed nothing but the plans.
pub fn docs_change(root: &Path, prior: &str, candidate: &str) -> Result<Vec<String>> {
	let git = |args: &[&str]| -> Result<Vec<u8>> {
		let output = crate::child::git_command()
			.args(["-c", "color.ui=false"])
			.args(args)
			.current_dir(root)
			.output()?;
		anyhow::ensure!(output.status.success(), "git {args:?} failed");
		Ok(output.stdout)
	};
	if git(&["rev-parse", &format!("{prior}^")])? != git(&["rev-parse", &format!("{candidate}^")])?
	{
		return Err(value_error(
			"docs successor must amend the passed commit onto the same parent",
		));
	}
	// Without rename folding, a file moved into plans/ also lists its source.
	let changed: Vec<String> = git(&[
		"diff",
		"--no-renames",
		"--name-only",
		"-z",
		prior,
		candidate,
	])?
	.split(|b| *b == 0)
	.filter(|p| !p.is_empty())
	.map(|p| String::from_utf8_lossy(p).into_owned())
	.collect();
	if changed.is_empty() || changed.iter().any(|p| !p.starts_with("plans/")) {
		return Err(value_error(&format!(
			"docs successor allows changes under plans/ only: {}",
			failure::python_repr(&json!(changed))
		)));
	}
	Ok(changed)
}

/// Extend a passed complete final to a docs-only amend of its commit.
pub fn successor(settings: &Settings, prior: &Path) -> Result<Value> {
	let prior = std::fs::canonicalize(prior)?;
	let earlier = revalidate_any(&prior)?;
	if earlier["complete_final"] != true || earlier["publication_eligible"] != true {
		return Err(value_error(
			"docs successor requires a passed complete final",
		));
	}
	let root = &settings.root;
	let candidate = settings.hooks.head(root).context("no candidate")?;
	let status = crate::child::git_command()
		.args(["status", "--porcelain"])
		.current_dir(root)
		.output()?;
	if !status.stdout.is_empty() {
		return Err(value_error("docs successor requires a clean tree"));
	}
	let changed = docs_change(
		root,
		earlier["candidate"].as_str().unwrap_or_default(),
		&candidate,
	)?;
	crate::clean::check_successor(
		root,
		&prior,
		&changed,
		earlier["candidate"]
			.as_str()
			.context("missing tested revision")?,
	)?;
	let out = &settings.out;
	if settings.clean_run().is_none() {
		std::fs::create_dir(out)?;
	}
	let plans_final = out.join("plans-final");
	let docs = run(&Settings {
		out: plans_final.clone(),
		scope: "docs".into(),
		names: None,
		fresh: false,
		..settings.clone()
	})?;
	let mut r = json!({
		"status": "FAIL", "candidate": candidate, "prior": prior.to_string_lossy(), "prior_candidate": earlier["candidate"],
		"prior_result_sha256": digest(&prior.join("RESULT.json"))?, "changed": changed, "reran": catalog::READS_PLANS, "plans_final": plans_final.to_string_lossy(),
	});
	if docs["status"] == "PASS" {
		r["plans_final_result_sha256"] = json!(digest(&plans_final.join("RESULT.json"))?);
		r["status"] = json!("PASS");
	}
	if let Some(verdict) = crate::fixed_route::bound_verdict(&earlier["effective_verdict"]) {
		r["effective_verdict"] = json!(verdict);
	}
	if let Some(run) = settings.clean_run() {
		crate::clean::release(root, out, run)?;
		r["cleanup_sha256"] = json!(digest(&out.join("CLEANUP.json"))?);
	}
	types::write_as::<types::Successor>(&out.join("SUCCESSOR.json"), &r)?;
	if settings.clean_run().is_some() && r["status"] == "PASS" {
		let area = Path::new(
			settings
				.environment
				.get("RNX_FINAL_AREA")
				.context("missing build area")?,
		);
		crate::gate_inputs::index(area, &candidate, &prior)?;
	}
	let pass = r["status"] == "PASS";
	r["acceptance_scope"] = if pass { json!("complete") } else { Value::Null };
	Ok(r)
}

/// A final or a docs successor, whichever `out` holds.
pub fn revalidate_any(out: &Path) -> Result<Value> {
	if out.join("SUCCESSOR.json").exists() {
		revalidate_successor(out, None)
	} else {
		evidence::revalidate(out)
	}
}

pub fn revalidate_successor(out: &Path, root: Option<&Path>) -> Result<Value> {
	let typed: types::Successor = types::read(&out.join("SUCCESSOR.json"))?;
	let r = serde_json::to_value(&typed)?;
	if typed.status != types::Status::Pass {
		return Err(value_error("docs successor did not pass"));
	}
	let original_prior = PathBuf::from(r["prior"].as_str().unwrap_or_default());
	let original_plans = Path::new(r["plans_final"].as_str().unwrap_or_default());
	let original_out = original_plans
		.parent()
		.context("invalid plans receipt path")?;
	let relocated =
		out != original_out && original_plans.file_name() == Some("plans-final".as_ref());
	let plans_final = if relocated {
		out.join("plans-final")
	} else {
		original_plans.to_path_buf()
	};
	let prior = if relocated && original_prior.parent() == original_out.parent() {
		out.parent().context("no successor parent")?.join(
			original_prior
				.file_name()
				.context("invalid prior final path")?,
		)
	} else {
		original_prior
	};
	if Some(digest(&prior.join("RESULT.json"))?.as_str()) != r["prior_result_sha256"].as_str() {
		return Err(value_error("prior final changed"));
	}
	let earlier = evidence::revalidate(&prior)?;
	if earlier["candidate"] != r["prior_candidate"] || earlier["complete_final"] != true {
		return Err(value_error("prior final differs"));
	}
	let prior_verdict = crate::fixed_route::bound_verdict(&earlier["effective_verdict"]);
	if typed.effective_verdict.value().map(String::as_str) != prior_verdict {
		return Err(value_error(
			"docs successor effective_verdict disagrees with prior final",
		));
	}
	if Some(digest(&plans_final.join("RESULT.json"))?.as_str())
		!= r["plans_final_result_sha256"].as_str()
	{
		return Err(value_error("plans final changed"));
	}
	let plans = evidence::revalidate(&plans_final)?;
	if plans["candidate"] != r["candidate"] {
		return Err(value_error("plans final is for another commit"));
	}
	if plans["acceptance_scope"] != "docs" {
		return Err(value_error("plans final ran another selection"));
	}
	let docs_manifest: Value =
		serde_json::from_reader(std::fs::File::open(plans_final.join("MANIFEST.json"))?)?;
	if docs_manifest["tools"]["controller"]["bootstrap"]
		.get("clean_run")
		.is_some()
	{
		let path = out.join("CLEANUP.json");
		anyhow::ensure!(
			r["cleanup_sha256"] == digest(&path)?,
			"docs cleanup changed"
		);
		let record: crate::clean::Cleanup = serde_json::from_reader(std::fs::File::open(path)?)?;
		anyhow::ensure!(
			record.candidate == typed.candidate && record.elapsed().is_ok(),
			"invalid docs cleanup"
		);
	}
	let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
	let default_root = if default_root.is_dir() {
		default_root
	} else {
		std::env::current_dir()?
	};
	let root = root.unwrap_or(&default_root);
	let changed: Value = json!(docs_change(
		root,
		r["prior_candidate"].as_str().unwrap_or_default(),
		r["candidate"].as_str().unwrap_or_default()
	)?);
	if changed != r["changed"] {
		return Err(value_error("docs change differs"));
	}
	Ok(
		json!({"status": "PASS", "candidate": r["candidate"], "acceptance_scope": "complete", "complete_final": true, "publication_eligible": true, "extends": r["prior"], "changed": r["changed"]}),
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn driver_lock_is_released_even_if_a_child_still_has_the_descriptor() -> Result<()> {
		let path = std::env::temp_dir().join(crate::receipt::invocation_id());
		let mut first = DriverLock::open(&path)?;
		let mut next = DriverLock::open(&path)?;
		first.acquire()?;
		let inherited = first.file.try_clone()?;
		assert!(next.acquire().is_err());

		drop(first);
		let reacquired = next.acquire();
		drop(inherited);
		drop(next);
		std::fs::remove_file(path)?;
		reacquired
	}

	#[test]
	fn clean_stage_temporaries_fit_the_admitted_socket_budget() -> Result<()> {
		let run = std::env::temp_dir().join(crate::receipt::invocation_id());
		std::fs::create_dir(&run)?;
		let out = run.join("out");
		let mut owner = Owners::new(&run.join("registry"), &out)?;
		let scratch = StageScratch::claim(Some(&json!({"directory": run})), &out, &mut owner)?;
		let ordinary = scratch.stage_dir(usize::MAX, false);
		let fixed = scratch.stage_dir(0, true);
		let admitted_root = Path::new("/0123456789012345678901234567890");
		let maximum_socket = admitted_root
			.join("run")
			.join(fixed.strip_prefix(&run)?)
			.join("rnx-0275-4294967295-18446744073709551615/ready");
		owner.release()?;
		drop(owner);
		std::fs::remove_dir_all(&run)?;
		assert_eq!(ordinary, run.join("t").join(usize::MAX.to_string()));
		assert_eq!(fixed, run.join("scratch/fixed-route-tmp"));
		assert!(ordinary.as_os_str().len() <= fixed.as_os_str().len());
		assert_eq!(maximum_socket.as_os_str().len(), 107);
		Ok(())
	}
}
