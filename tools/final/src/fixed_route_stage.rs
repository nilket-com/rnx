//! `rnx-final stage fixed-route` (ADR 0298): the fixed-route gate,
//! as `fixed_route_gate.py` ran it, over the measurement policy, bands and
//! anchor cache of `fixed_route`. Its three measurement children stay
//! Python and run exactly as the gate ran them: `paired_build.py` and
//! `fixed_route_vectors.py` through the stage wrapper, `executor_identity.py`
//! when the revisions differ. The recipe and capture key are the published
//! gate's, so the live anchor cache's entries stay hits.
use crate::child::{Raised, raise, value_error};
use crate::failure::Environment;
use crate::fixed_route::{self as fr, Cache};
use crate::fixed_route_images as images;
use crate::pyjson::identity;
use crate::receipt::{atomic_json, digest};
use anyhow::{Context as _, Result, bail};
use serde_json::{Map, Value, json};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The measurement tooling the recipe digests; the children's own files.
pub const TOOLING: [&str; 6] = [
	"tools/column/paired_build.py",
	"tools/export-source.sh",
	"tools/column/fixed_route_vectors.py",
	"tools/column/old_path_child.py",
	"tools/column/ir_accounting.py",
	"tools/column/old_path_programs.py",
];
/// `paired_build.BUILD_KEYS`.
pub const BUILD_KEYS: [&str; 25] = [
	"AR",
	"CARGO_HOME",
	"CC",
	"CFLAGS",
	"CXX",
	"CXXFLAGS",
	"HOME",
	"LANG",
	"LC_ALL",
	"LDFLAGS",
	"PATH",
	"PKG_CONFIG_LIBDIR",
	"PKG_CONFIG_PATH",
	"PKG_CONFIG_SYSROOT_DIR",
	"RUSTC",
	"RUSTC_WORKSPACE_WRAPPER",
	"RUSTC_WRAPPER",
	"RUSTDOC",
	"RUSTDOCFLAGS",
	"RUSTFLAGS",
	"RUSTUP_HOME",
	"RUSTUP_TOOLCHAIN",
	"SOURCE_DATE_EPOCH",
	"TMPDIR",
	"TZ",
];
/// `paired_build.BUILD_PREFIXES`.
pub const BUILD_PREFIXES: [&str; 2] = ["CARGO_", "LC_"];
/// `ir_pool.ALLOCATOR`.
pub const ALLOCATOR: &str = "glibc.malloc.arena_max=1:glibc.malloc.mmap_threshold=131072:glibc.malloc.trim_threshold=131072:glibc.malloc.top_pad=0:glibc.malloc.perturb=0";
/// The anchor cache and the legacy anchors, under the checkout.
pub const CACHE: &str = "target/fixed-route-anchor-cache-v2";
const LEGACY: &str = "target/fixed-route-anchors";
/// What a stage child may take.
const CHILD_LIMIT: Duration = Duration::from_secs(28800);

#[path = "fixed_route_development.rs"]
mod development;

/// `ir_pool.capture_environment()`: the measured programs' environment.
pub fn capture_environment() -> Environment {
	[
		("PATH", "/usr/local/bin:/usr/bin:/bin"),
		("HOME", "/tmp"),
		("LC_ALL", "C"),
		("POLARS_MAX_THREADS", "1"),
		("PYTHONDONTWRITEBYTECODE", "1"),
		("GLIBC_TUNABLES", ALLOCATOR),
	]
	.into_iter()
	.map(|(k, v)| (k.to_string(), v.to_string()))
	.collect()
}

/// Everything the gate asks of its host, so a control can answer.
pub trait Host {
	/// The record's baseline and candidate.
	fn record(&mut self, root: &Path) -> Result<Value>;
	/// `git status --porcelain` in the checkout.
	fn status(&mut self, root: &Path) -> Result<Vec<u8>>;
	fn source(&mut self, root: &Path) -> Result<String>;
	fn head(&mut self, root: &Path) -> Option<String>;
	fn approval(
		&mut self,
		root: &Path,
		baseline: &str,
		candidate: &str,
		policy: &Value,
	) -> Result<()>;
	fn condition(
		&mut self,
		root: &Path,
		baseline: &str,
		candidate: &str,
		policy: &Value,
		guard: &Path,
	) -> Result<Value>;
	/// A command with its output in `log`: its exit code. Its whole group
	/// is drained before this returns.
	fn run(&mut self, command: &[String], cwd: Option<&Path>, log: File) -> Result<i32>;
	/// A stage child, in the checkout, with its output in `log`, within
	/// `limit`: its exit code.
	fn child(&mut self, command: &[String], cwd: &Path, log: File, limit: Duration) -> Result<i32>;
	/// A query's standard output (`rustup which`, `cargo metadata`).
	fn output(&mut self, command: &[String], cwd: Option<&Path>) -> Result<String>;
	fn cpuinfo(&mut self) -> Result<String>;
	/// Python's `shutil.which` over the environment's PATH.
	fn which(&self, name: &str, env: &Environment) -> Option<PathBuf>;
	fn check_runtime(&self, _policy: &Value) -> Result<()> {
		Ok(())
	}
}

/// `paired_build.build_environment`: the build's environment, every
/// unknown compiler override refused, the path, locales and Cargo
/// settings stabilized, the target dropped.
pub fn build_environment(env: &Environment, host: &mut dyn Host) -> Result<Environment> {
	build_environment_for(env, host, crate::toolchain::stable_toolchain())
}

fn build_environment_for(
	env: &Environment,
	host: &mut dyn Host,
	channel: &str,
) -> Result<Environment> {
	for key in env.keys() {
		let overriding = ["RUST", "CC_", "CXX_", "CFLAGS_", "LDFLAGS_", "PKG_CONFIG_"]
			.iter()
			.any(|p| key.starts_with(p));
		if overriding && !BUILD_KEYS.contains(&key.as_str()) {
			bail!(value_error(&format!("undeclared build variable: {key}")));
		}
	}
	let mut out: Environment = env
		.iter()
		.filter(|(k, _)| {
			BUILD_KEYS.contains(&k.as_str()) || BUILD_PREFIXES.iter().any(|p| k.starts_with(p))
		})
		.map(|(k, v)| (k.clone(), v.clone()))
		.collect();
	let Some(rustup) = host.which("rustup", env) else {
		bail!(value_error("rustup unavailable"));
	};
	let compiler = host
		.output(
			&[
				rustup.to_string_lossy().into_owned(),
				"which".into(),
				"--toolchain".into(),
				channel.into(),
				"rustc".into(),
			],
			None,
		)?
		.trim()
		.to_owned();
	let absolute = if rustup.is_absolute() {
		rustup.clone()
	} else {
		std::env::current_dir()?.join(&rustup)
	};
	let mut paths: Vec<String> = Vec::new();
	for p in [
		absolute.parent().map(|p| p.to_string_lossy().into_owned()),
		Path::new(&compiler)
			.parent()
			.map(|p| p.to_string_lossy().into_owned()),
		Some("/usr/local/bin".into()),
		Some("/usr/bin".into()),
		Some("/bin".into()),
	]
	.into_iter()
	.flatten()
	{
		if !paths.contains(&p) {
			paths.push(p);
		}
	}
	out.retain(|k, _| !k.starts_with("LC_"));
	for (k, v) in [
		("PATH", paths.join(":")),
		("LANG", "C".into()),
		("LC_ALL", "C".into()),
		("TZ", "UTC".into()),
		("CARGO_BUILD_JOBS", "4".into()),
		("CARGO_INCREMENTAL", "0".into()),
		("CARGO_TERM_COLOR", "never".into()),
	] {
		out.insert(k.into(), v);
	}
	out.remove("CARGO_TARGET_DIR");
	Ok(out)
}

/// The measurement recipe: what was built, by what toolchain, on what CPU,
/// in what environments, under what policy, with what tooling and fixtures.
pub fn recipe(
	root: &Path,
	policy: &Value,
	env: &Environment,
	host: &mut dyn Host,
) -> Result<Value> {
	recipe_for(
		root,
		policy,
		env,
		host,
		crate::toolchain::stable_toolchain(),
	)
}

fn recipe_for(
	root: &Path,
	policy: &Value,
	env: &Environment,
	host: &mut dyn Host,
	channel: &str,
) -> Result<Value> {
	let cpuinfo = host.cpuinfo()?;
	let first = cpuinfo.split("\n\n").next().unwrap_or_default();
	let cpu: Vec<&str> = first
		.lines()
		.filter(|l| {
			["model name", "vendor_id", "flags"]
				.iter()
				.any(|p| l.starts_with(p))
		})
		.collect();
	let mut toolchain = Map::new();
	for name in ["rustc", "cargo"] {
		let path = host.output(
			&["rustup", "which", "--toolchain", channel, name].map(String::from),
			None,
		)?;
		toolchain.insert(name.into(), json!(digest(Path::new(path.trim()))?));
	}
	let run_environment = capture_environment();
	let build = build_environment_for(env, host, channel)?;
	let mut subset = Map::new();
	for k in [
		"schema",
		"anchor",
		"kernels",
		"modes",
		"sizes",
		"per_record_per_mille",
		"cumulative_per_mille",
	] {
		subset.insert(
			k.into(),
			policy
				.get(k)
				.cloned()
				.ok_or_else(|| raise("KeyError", &format!("'{k}'")))?,
		);
	}
	if policy["schema"] == 2 {
		subset.insert(
			"launch_sha256".into(),
			policy["native_setup"]["launch_sha256"].clone(),
		);
	}
	if let Some(host_inputs) = policy["installed_setup"]["outer_reference"].get("host_inputs") {
		subset.insert("outer_host_inputs".into(), host_inputs.clone());
	}
	if let Some(meter) = policy.get("meter") {
		subset.insert("meter".into(), meter.clone());
	}
	let mut tooling = Map::new();
	for p in TOOLING {
		tooling.insert(p.into(), json!(digest(&root.join(p))?));
	}
	if policy["schema"] == 2 {
		for p in [
			"tools/column/cli_symbols.py",
			"tools/column/ir_pool.py",
			"tools/column/old_path_gdb.py",
			"rune/tools/xtask/measure/callgrind.py",
			"ci/execute_guard/module-map.tsv",
			"tools/column/ir_resources.py",
			"tools/column/child_result.py",
			"rune/tools/xtask/supplemental/memory_resources.py",
			"rune/tools/xtask/supplemental/receipts.py",
		] {
			tooling.insert(p.into(), json!(digest(&root.join(p))?));
		}
	}
	let mut kernels: Vec<PathBuf> = std::fs::read_dir(root.join("tools/routing-bench/kernels"))?
		.filter_map(|e| e.ok().map(|e| e.path()))
		.filter(|p| p.extension().is_some_and(|x| x == "rn"))
		.collect();
	kernels.sort();
	let mut fixtures = Map::new();
	for p in kernels {
		fixtures.insert(
			p.file_name()
				.unwrap_or_default()
				.to_string_lossy()
				.into_owned(),
			json!(digest(&p)?),
		);
	}
	let mut keys: Vec<&String> = build.keys().collect();
	keys.sort();
	Ok(json!({
		"build": ["cargo", format!("+{channel}"), "build", "--locked", "--release", "--bin", "rnx"],
		"toolchain": toolchain,
		"cpu": cpu,
		"environment": crate::child::environment(&run_environment)?,
		"run_environment": run_environment,
		"build_environment": {"sha256": identity(&build)?, "keys": keys,
			"allowlist": BUILD_KEYS, "prefixes": BUILD_PREFIXES},
		"policy": subset,
		"tooling": tooling,
		"fixtures": fixtures,
	}))
}

/// The cache's key: the binary and only what determines its counts.
pub fn capture_key(binary_sha256: &str, current: &Value) -> Result<String> {
	identity(
		&json!({"binary_sha256": binary_sha256, "measurement": fr::measurement_recipe(current)?}),
	)
}

/// The setup counts also depend on the path strings visible to the measured process.
fn capture_paths(
	binary: &Value,
	vectors: &Path,
	role: &str,
	root: &Path,
	valgrind: &Path,
	launches: &Value,
) -> Value {
	let mut paths = json!({"binary":binary["binary"], "vectors":vectors,"role":role,"cwd":root,"valgrind_root":valgrind,"launch_sha256":launches});
	if let Some(desc) = binary.get("measured") {
		paths["measured"] = desc.clone();
	}
	paths
}
pub fn contextual_key(sha: &str, recipe: &Value, paths: &Value) -> Result<String> {
	let key = capture_key(sha, recipe)?;
	if recipe["policy"]["schema"] != 2 {
		anyhow::ensure!(
			paths["measured"].get("engine").is_none(),
			"split images require the canonical capture recipe"
		);
		return Ok(key);
	}
	anyhow::ensure!(
		paths["launch_sha256"]
			.as_object()
			.is_some_and(|m| !m.is_empty()),
		"missing ordered launch evidence in capture key"
	);
	for name in ["binary", "vectors", "cwd", "valgrind_root"] {
		anyhow::ensure!(
			paths[name]
				.as_str()
				.is_some_and(|p| Path::new(p).is_absolute()),
			"missing absolute capture path: {name}"
		);
	}
	anyhow::ensure!(
		matches!(paths["role"].as_str(), Some("baseline" | "candidate")),
		"missing role in path configuration"
	);
	let mut context = json!({"measurement_key":key,"launch_sha256":paths["launch_sha256"]});
	if let Some(desc) = paths.get("measured") {
		images::validate(desc, &json!(sha))?;
		context["measured"] = desc.clone();
	}
	identity(&context)
}

/// A capture receipt whose every artifact still has its digest.
pub fn verified(receipt: Value) -> Result<Value> {
	if receipt.get("status") != Some(&json!("PASS"))
		|| !receipt
			.get("artifacts")
			.is_some_and(|a| a.as_object().is_some_and(|o| !o.is_empty()))
	{
		bail!(value_error("invalid capture receipt"));
	}
	for (path, sha) in receipt["artifacts"].as_object().into_iter().flatten() {
		if json!(digest(Path::new(path))?) != *sha {
			bail!(value_error(&format!("capture artifact changed: {path}")));
		}
	}
	Ok(receipt)
}

fn read(path: &Path) -> Result<Value> {
	Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

pub(crate) fn require_publication_receipt(receipt: &Value) -> Result<()> {
	anyhow::ensure!(
		receipt
			.get("publication_eligible")
			.is_none_or(|eligible| eligible == true)
			&& receipt["candidate"].get("inner_reuse").is_none()
			&& receipt.get("candidate_build_shared").is_none(),
		"development fixed-route receipt cannot be used as publication evidence"
	);
	Ok(())
}

pub(crate) fn gate_anchor_key(receipt: &Value) -> Result<&str> {
	let key = receipt["anchor_cache"]["key"]
		.as_str()
		.context("missing gate anchor key")?;
	let path = receipt["anchor"]
		.as_str()
		.context("missing gate anchor evidence")?;
	anyhow::ensure!(
		read(Path::new(path))?["capture_key"] == key,
		"gate anchor evidence differs"
	);
	Ok(key)
}

fn at<'a>(value: &'a Value, key: &str) -> Result<&'a Value> {
	value
		.get(key)
		.ok_or_else(|| raise("KeyError", &format!("'{key}'")))
}

fn text(path: &Path) -> String {
	path.to_string_lossy().into_owned()
}

/// A legacy capture of the anchor, imported under the binary identity rule.
pub fn reuse_anchor(path: &Path, binary: &Value, current: &Value, policy: &Value) -> Result<Value> {
	if policy["schema"] == 2 {
		bail!(value_error("fresh split capture required"));
	}
	let original = verified(read(path)?)?;
	if at(&original, "revision")? != at(policy, "anchor")? {
		bail!(value_error("wrong imported anchor revision"));
	}
	// Legacy receipts locate their binary in the preserved capture manifest.
	let first = &at(&original, "records")?[0];
	let profile = PathBuf::from(at(first, "profile")?.as_str().unwrap_or_default());
	let manifest_path = profile
		.parent()
		.and_then(Path::parent)
		.context("profile without capture directory")?
		.join("MANIFEST.json");
	let manifest = read(&manifest_path)?;
	let role = at(first, "role")?.as_str().unwrap_or_default();
	let measured = at(at(&manifest, "binaries")?, role)?;
	let measured_sha = at(measured, "sha256")?;
	if json!(digest(Path::new(
		at(measured, "binary")?.as_str().unwrap_or_default()
	))?) != *measured_sha
		|| measured_sha != at(binary, "sha256")?
	{
		bail!(value_error("anchor binary differs; new capture required"));
	}
	let environment = at(&manifest, "environment")?;
	let mut measured_recipe = at(&original, "recipe")?.clone();
	if measured_recipe
		.get("run_environment")
		.unwrap_or(environment)
		!= environment
	{
		bail!(value_error("capture environment provenance mismatch"));
	}
	let Some(recipe) = measured_recipe.as_object_mut() else {
		bail!(raise(
			"TypeError",
			"the legacy capture's recipe is not a mapping"
		));
	};
	recipe.insert("run_environment".into(), environment.clone());
	let env: Environment = serde_json::from_value(environment.clone())?;
	if crate::child::environment(&env)? != *at(at(&original, "recipe")?, "environment")? {
		bail!(value_error("legacy environment identity mismatch"));
	}
	if fr::measurement_recipe(&measured_recipe)? != fr::measurement_recipe(current)? {
		bail!(value_error(
			"anchor measurement inputs differ; new capture required"
		));
	}
	if env != capture_environment() {
		bail!(value_error("anchor run environment differs"));
	}
	let binary_path = PathBuf::from(at(binary, "binary")?.as_str().unwrap_or_default());
	if json!(digest(&binary_path)?) != *at(binary, "sha256")? {
		bail!(value_error("current build binary changed"));
	}
	let resolved = crate::cross::resolve(path)?;
	let mut artifacts = at(&original, "artifacts")?
		.as_object()
		.cloned()
		.unwrap_or_default();
	artifacts.insert(text(&resolved), json!(digest(path)?));
	artifacts.insert(text(&manifest_path), json!(digest(&manifest_path)?));
	artifacts.insert(text(&binary_path), at(binary, "sha256")?.clone());
	let sha = at(binary, "sha256")?
		.as_str()
		.unwrap_or_default()
		.to_owned();
	let mut out = original.clone();
	let o = out.as_object_mut().context("receipt is not an object")?;
	o.insert("recipe".into(), measured_recipe);
	o.insert("artifacts".into(), Value::Object(artifacts));
	o.insert("binary_sha256".into(), json!(sha));
	o.insert("capture_key".into(), json!(capture_key(&sha, current)?));
	o.insert(
		"reuse_proof".into(),
		json!({"original_receipt": text(&resolved), "original_sha256": digest(path)?,
			"manifest_sha256": digest(&manifest_path)?, "binary_sha256": sha,
			"current_build": binary, "current_recipe": current}),
	);
	Ok(out)
}

/// A stage child that failed, with its retained evidence.
#[derive(Debug)]
pub struct StageFailure {
	pub stage: String,
	pub failure: Value,
}

impl std::fmt::Display for StageFailure {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(
			f,
			"{} failed: STOP; {}",
			self.stage,
			self.failure["error"].as_str().unwrap_or_default()
		)
	}
}

impl std::error::Error for StageFailure {}

/// Python's class name of an error, as a receipt reports it.
fn class(error: &anyhow::Error) -> String {
	if let Some(r) = error.downcast_ref::<Raised>() {
		return r.class.to_string();
	}
	if error.downcast_ref::<StageFailure>().is_some() {
		return "failure_detail.StageFailure".into();
	}
	if let Some(e) = error.downcast_ref::<std::io::Error>() {
		return match e.kind() {
			std::io::ErrorKind::NotFound => "FileNotFoundError",
			std::io::ErrorKind::AlreadyExists => "FileExistsError",
			std::io::ErrorKind::PermissionDenied => "PermissionError",
			_ => "OSError",
		}
		.into();
	}
	if error.downcast_ref::<serde_json::Error>().is_some() {
		return "json.decoder.JSONDecodeError".into();
	}
	"RuntimeError".into()
}

/// Python's `str(error)`.
fn message(error: &anyhow::Error) -> String {
	match error.downcast_ref::<Raised>() {
		Some(r) => r.message.clone(),
		None => format!("{error:#}"),
	}
}

fn create(path: &Path) -> Result<File> {
	Ok(std::fs::OpenOptions::new()
		.write(true)
		.create_new(true)
		.open(path)?)
}

/// `cross_program_gate.stage`: a child in the checkout with its output in
/// `<name>.log`, its receipt read, a stage row written; a failure keeps its
/// receipt or the row, the log and the evidence they name.
#[allow(clippy::too_many_arguments)]
fn stage(
	out: &Path,
	root: &Path,
	name: &str,
	command: &[String],
	receipt: &Path,
	env: &Environment,
	host: &mut dyn Host,
) -> Result<Value> {
	let log = out.join(format!("{name}.log"));
	let row = out.join(format!("{name}-stage.json"));
	let mut code = None;
	let mut value = None;
	let attempt = (|| -> Result<Value> {
		let c = host.child(command, root, create(&log)?, CHILD_LIMIT)?;
		code = Some(c);
		let v = read(receipt)?;
		value = Some(v.clone());
		atomic_json(
			&row,
			&json!({"exit": c, "command": command, "receipt": text(receipt), "sha256": digest(receipt)?,
				"log_sha256": digest(&log)?, "status": v.get("status")}),
		)?;
		if c != 0 || v.get("status") != Some(&json!("PASS")) {
			let shown = v
				.get("error")
				.or_else(|| v.get("status"))
				.map(|s| match s {
					Value::String(s) => s.clone(),
					Value::Null => "None".into(),
					other => other.to_string(),
				})
				.unwrap_or_else(|| "None".into());
			bail!(raise("RuntimeError", &format!("child failed: {shown}")));
		}
		Ok(v)
	})();
	match attempt {
		Ok(v) => Ok(v),
		Err(error) => {
			let shown = message(&error);
			let short = class(&error);
			atomic_json(
				&row,
				&json!({"status": "FAIL", "exit": code, "error": shown,
					"error_type": short.rsplit('.').next().unwrap_or(&short)}),
			)?;
			let evidence = if value.as_ref().is_some_and(Value::is_object) {
				receipt.to_path_buf()
			} else {
				row.clone()
			};
			let failure = crate::failure::retain(
				out,
				name,
				Some(&evidence),
				&[log],
				&[out.to_path_buf()],
				env,
				&shown,
			)?;
			Err(anyhow::Error::new(StageFailure {
				stage: name.into(),
				failure,
			}))
		}
	}
}

/// Absolute against the launch directory, links not resolved, as Python's
/// `sys.executable` and `Path.absolute` spell a program: a relative PATH
/// entry survives the children's working directory.
fn absolute(path: PathBuf, launch: &Path) -> String {
	text(&if path.is_absolute() {
		path
	} else {
		launch.join(path)
	})
}

/// The interpreter the Python children run under, fixed once per run.
fn python(env: &Environment, host: &dyn Host, launch: &Path) -> Result<String> {
	Ok(absolute(
		host.which("python3", env)
			.context("python3 is required for the measurement children")?,
		launch,
	))
}

/// A paired build's receipt: exactly two builds, each naming its source
/// commit, binary and digest, before any of them is used.
fn checked_pair(pair: Value) -> Result<Value> {
	let builds = pair.get("builds").and_then(Value::as_array);
	let Some(builds) = builds.filter(|b| b.len() == 2) else {
		bail!(value_error("build receipt must name exactly two builds"));
	};
	for b in builds {
		let owner = images::owner(b)?;
		if b.get("export").is_some() {
			crate::export::check_bindings(b)?;
		}
		if let Some(desc) = b.get("measured") {
			anyhow::ensure!(
				json!(digest(Path::new(
					b["binary"].as_str().context("runner file")?
				))?) == desc["runner"]["sha256"],
				"runner build digest differs"
			);
			if let Some(outer) = desc.get("installed") {
				let path = Path::new(
					b["installed_binary"]
						.as_str()
						.context("installed binary path")?,
				);
				anyhow::ensure!(
					path.is_absolute() && json!(digest(path)?) == outer["sha256"],
					"installed binary digest differs"
				);
			}
			if let Some(engine) = desc.get("engine") {
				anyhow::ensure!(
					json!(digest(Path::new(owner))?) == engine["sha256"],
					"engine build digest differs"
				);
			}
		}
		let field = |k: &str| {
			b.get(k)
				.and_then(Value::as_str)
				.is_some_and(|v| !v.is_empty())
		};
		let sha = b.get("sha256").and_then(Value::as_str).unwrap_or_default();
		if !field("source_commit")
			|| !field("binary")
			|| sha.len() != 64
			|| !sha.bytes().all(|c| c.is_ascii_hexdigit())
		{
			bail!(value_error(
				"build receipt lacks a source commit, binary or digest"
			));
		}
	}
	Ok(pair)
}

#[allow(clippy::too_many_arguments)]
fn build(
	out: &Path,
	root: &Path,
	baseline: &str,
	candidate: &str,
	cargo: &str,
	py: &str,
	env: &Environment,
	host: &mut dyn Host,
	inputs: Option<&Value>,
	source_only: bool,
	candidate_build: Option<&Value>,
	development_cache: Option<&Path>,
) -> Result<Value> {
	let mut command = vec![
		py.to_string(),
		"-B".into(),
		"tools/column/paired_build.py".into(),
		"--out".into(),
		text(&out.join("pair")),
		"--baseline".into(),
		baseline.into(),
		"--candidate".into(),
		candidate.into(),
		"--cargo".into(),
		cargo.into(),
	];
	let controller = std::env::current_exe()?;
	command.extend([
		"--controller".into(),
		text(&controller),
		"--controller-sha256".into(),
		digest(&controller)?,
	]);
	if let Some(row) = inputs {
		let path = out.join("verified-baseline.json");
		atomic_json(&path, row)?;
		command.extend(["--baseline-input".into(), text(&path)]);
	}
	if source_only {
		command.push("--source-only".into());
	}
	if let Some(row) = candidate_build {
		let path = out.join("verified-candidate.json");
		atomic_json(&path, row)?;
		command.extend(["--candidate-input".into(), text(&path)]);
	}
	if let Some(cache) = development_cache {
		command.extend(["--development-cache".into(), text(cache)]);
	}
	checked_pair(stage(
		out,
		root,
		"build",
		&command,
		&out.join("pair/RESULT.json"),
		env,
		host,
	)?)
}

fn resolve_anchor(
	found: Option<Value>,
	reason: &str,
	split: bool,
	capture_legacy: impl FnOnce() -> Result<Value>,
) -> Result<Value> {
	match found {
		Some(anchor) => Ok(anchor),
		None if split => bail!(value_error(&format!(
			"approved anchor capture unavailable: {reason}"
		))),
		None => capture_legacy(),
	}
}

fn verify_build_recipe(row: &Value, revision: &str, recipe: &Value) -> Result<()> {
	let command = row["command"].as_array().context("missing build command")?;
	let expected = recipe["build"]
		.as_array()
		.context("missing recipe command")?;
	anyhow::ensure!(
		row.get("publication_commit")
			.unwrap_or(&row["source_commit"])
			== revision
			&& row["compiler"] == recipe["toolchain"]
			&& command.get(1..) == expected.get(1..),
		"build source or compiler recipe differs for {revision}"
	);
	Ok(())
}

/// The capture receipts of a built pair, baseline then candidate; the
/// instruction-identity observation first when the revisions differ, its
/// tool error fatal.
#[allow(clippy::too_many_arguments)]
fn captures(
	out: &Path,
	root: &Path,
	pair: &Value,
	valgrind: &Path,
	policy: &Value,
	recipes: [&Value; 2],
	py: &str,
	env: &Environment,
	host: &mut dyn Host,
	prior: Option<&development::Prior>,
) -> Result<Vec<Value>> {
	let builds = at(pair, "builds")?.as_array().cloned().unwrap_or_default();
	if builds[0]["source_commit"] != builds[1]["source_commit"] {
		let command = [
			py.to_string(),
			"-B".into(),
			"tools/column/executor_identity.py".into(),
			"--baseline".into(),
			images::owner(&builds[0])?.into(),
			"--candidate".into(),
			images::owner(&builds[1])?.into(),
			"--out".into(),
			text(&out.join("IDENTITY.json")),
		];
		let status = host.run(&command, Some(root), create(&out.join("identity.log"))?)?;
		let mut ident = read(&out.join("IDENTITY.json"))?;
		if ident.is_object() && builds.iter().any(|b| b["measured"]["engine"].is_object()) {
			ident["measured_roles"] = json!([builds[0]["measured"], builds[1]["measured"]]);
			atomic_json(&out.join("IDENTITY.json"), &ident)?;
		}
		let verdict = ident
			.as_object()
			.and_then(|o| o.get("status"))
			.and_then(Value::as_str)
			.is_some_and(|v| matches!(v, "PASS" | "FAIL"));
		let error = ident.get("error").is_some_and(|e| !e.is_null() && e != "");
		if !matches!(status, 0 | 1) || !verdict || error {
			bail!(value_error("identity tool failed, not a measured mismatch"));
		}
	}
	let mut command = vec![py.to_string(), "-B".into()];
	if let Some(prior) = prior {
		let input = out.join("verified-inner-capture.json");
		atomic_json(&input, &prior.capture)?;
		command.extend([
			"tools/column/paired_build.py".into(),
			"development-vectors".into(),
			"--candidate-capture".into(),
			text(&input),
			"--driver-sha256".into(),
			recipes[1]["tooling"]["tools/column/fixed_route_vectors.py"]
				.as_str()
				.context("missing checked vector driver")?
				.into(),
		]);
	} else {
		command.extend([
			"tools/column/fixed_route_vectors.py".into(),
			"--capture-only".into(),
		]);
	}
	command.extend([
		"--out".into(),
		text(&out.join("vectors")),
		"--build-receipt".into(),
		text(&out.join("pair/RESULT.json")),
		"--valgrind-root".into(),
		text(valgrind),
	]);
	let split = policy["schema"] == 2;
	if split && prior.is_none() {
		command.push("--native-phases".into());
	}
	host.check_runtime(policy)?;
	let vectors = stage(
		out,
		root,
		"capture",
		&command,
		&out.join("vectors/RESULT.json"),
		env,
		host,
	);
	host.check_runtime(policy)?;
	let vectors = vectors?;
	anyhow::ensure!(
		(vectors["development_only"] == true) == prior.is_some(),
		"capture receipt has the wrong scope"
	);
	let mut receipts = capture_receipts_for(
		&vectors,
		&builds,
		policy,
		recipes,
		&out.join("vectors"),
		root,
		valgrind,
	)?;
	if let Some(prior) = prior {
		receipts.push(development::rebind(prior, &builds[1], &vectors, policy)?);
	}
	Ok(receipts)
}

/// Bind the measured role matrices to their binary, recipe and on-disk evidence.
pub fn capture_receipts(
	vectors: &Value,
	builds: &[Value],
	policy: &Value,
	current: &Value,
	vectors_dir: &Path,
	root: &Path,
	valgrind: &Path,
) -> Result<Vec<Value>> {
	capture_receipts_for(
		vectors,
		builds,
		policy,
		[current; 2],
		vectors_dir,
		root,
		valgrind,
	)
}

fn capture_receipts_for(
	vectors: &Value,
	builds: &[Value],
	policy: &Value,
	recipes: [&Value; 2],
	vectors_dir: &Path,
	root: &Path,
	valgrind: &Path,
) -> Result<Vec<Value>> {
	anyhow::ensure!(
		vectors["status"] == "PASS" && builds.len() == 2,
		"incomplete paired capture"
	);
	let split = policy["schema"] == 2;
	let mut rows = Vec::new();
	for p in at(vectors, "records")?.as_array().into_iter().flatten() {
		rows.push(read(Path::new(p.as_str().unwrap_or_default()))?);
	}
	let policy_sha = identity(policy)?;
	let mut result = Vec::new();
	let roles = if vectors["development_only"] == true {
		&["baseline"][..]
	} else {
		&["baseline", "candidate"][..]
	};
	for ((role, binary), current) in roles.iter().zip(builds).zip(recipes) {
		let mut selected: Vec<Value> = rows
			.iter()
			.filter(|r| r["role"] == *role)
			.cloned()
			.collect();
		let mut artifacts = Map::new();
		artifacts.insert(
			binary["binary"].as_str().unwrap_or_default().into(),
			binary["sha256"].clone(),
		);
		let mut launches = json!({});
		if let Some(desc) = binary.get("measured") {
			images::owner(binary)?;
			let manifest = read(&vectors_dir.join("MANIFEST.json"))?;
			anyhow::ensure!(
				manifest["binaries"][role] == *binary
					&& desc["runner"]["sha256"] == binary["sha256"],
				"capture manifest image binding differs"
			);
		}
		if let Some(path) = binary.get("installed_binary").and_then(Value::as_str) {
			artifacts.insert(
				path.into(),
				binary["measured"]["installed"]["sha256"].clone(),
			);
		}
		if let Some(path) = binary.get("engine_binary").and_then(Value::as_str) {
			artifacts.insert(path.into(), binary["measured"]["engine"]["sha256"].clone());
		}
		for row in &mut selected {
			if split {
				let mode = row["policy"].as_str().context("capture mode")?.to_owned();
				let kind = row["kind"].as_str().context("capture kernel")?;
				let dir = vectors_dir.join(format!("{kind}-{mode}-{}-{role}", row["n"]));
				let profile = if mode == "on" {
					&row["phases"]["setup"]
				} else {
					&*row
				};
				anyhow::ensure!(
					Path::new(profile["profile"].as_str().context("capture profile")?).parent()
						== Some(dir.as_path()),
					"capture profile directory differs"
				);
				let config_path = dir.join("CONFIG.json");
				let config = read(&config_path)?;
				anyhow::ensure!(
					config.get("measured") == binary.get("measured")
						&& config.get("engine_binary") == binary.get("engine_binary")
						&& config.get("installed_binary") == binary.get("installed_binary")
						&& config["canonical_layout"] == true
						&& config["binary"] == binary["binary"]
						&& config["fixture"] == json!(dir.join("program.rn"))
						&& config["out"] == json!(dir)
						&& config["valgrind_root"] == json!(valgrind),
					"capture mount sources differ"
				);
				if let Some(meter) = policy.get("meter") {
					anyhow::ensure!(
						config.get("meter") == Some(meter),
						"guest measurement inputs differ"
					);
					let log = std::fs::read_to_string(dir.join("valgrind.log"))?;
					use sha2::Digest as _;
					row["valgrind_sha256"] =
						json!(crate::pyjson::hex(&sha2::Sha256::digest(log.as_bytes())));
					row["stable_content"] =
						crate::capture_content::digests(&config, binary, &dir, &log)?;
				}
				row["config_sha256"] = json!(digest(&config_path)?);
				row["launch_sha256"] = json!(digest(&dir.join("LAUNCH.json"))?);
				fr::validate_setup_context(row, policy)?;
				launches[&mode] = row["launch_sha256"].clone();
				let stderr = dir.join("program.stderr");
				let output = std::fs::read_to_string(&stderr)?;
				let route: Vec<_> = output
					.lines()
					.filter(|s| s.starts_with("rnx: engine="))
					.collect();
				anyhow::ensure!(
					route == [format!("rnx: engine=execution native-requested={mode}")],
					"wrong measured execution route"
				);
				if let Some(desc) = binary.get("measured") {
					if row["dispatch"].get("relative_relocations").is_some() {
						row["relocation_images"] = desc.clone();
					}
					images::validate_row(row, desc)?;
					if let Some(d) = row.get("dispatch") {
						let proof_path = vectors_dir
							.join(format!("dispatch-{role}-{mode}"))
							.join("DISPATCH.json");
						anyhow::ensure!(
							d["proof"] == json!(proof_path),
							"incorrect installed dispatch proof path"
						);
						images::dispatch_proof(row, desc, &read(&proof_path)?)?;
					}
				}
				if mode == "on"
					|| policy.get("meter").is_some()
					|| binary.get("engine_binary").is_some()
				{
					let boundary = dir.join("GDB.json");
					anyhow::ensure!(
						read(&boundary)?
							== row[if mode == "on" {
								"boundary"
							} else {
								"image_boundary"
							}],
						"capture boundary mismatch"
					);
					row["boundary_sha256"] = json!(digest(&boundary)?);
				}
				row["stderr_sha256"] = json!(digest(&stderr)?);
			}
			for file in fr::case_files(row, split)? {
				artifacts.insert(text(&file.source), file.sha);
			}
		}
		if split {
			fr::validate_capture_matrix(&Value::Array(selected.clone()), policy)?;
		}
		let sha = binary["sha256"].as_str().unwrap_or_default();
		let paths = capture_paths(binary, vectors_dir, role, root, valgrind, &launches);
		let mut receipt = json!({"status": "PASS", "revision": binary["source_commit"], "recipe": current, "policy_sha256": policy_sha,
			"binary_sha256": sha, "capture_key": contextual_key(sha,current,&paths)?, "records": selected, "artifacts": artifacts});
		if let Some(publication) = binary.get("publication_commit") {
			receipt["publication_commit"] = publication.clone();
		}
		if split {
			receipt["measurement_policy_sha256"] =
				json!(identity(&fr::measurement_policy(policy)?)?);
			receipt["capture_paths"] = paths;
			if let Some(path) = binary.get("installed_binary") {
				receipt["installed_binary"] = path.clone();
			}
			if let Some(path) = binary.get("engine_binary") {
				receipt["engine_binary"] = path.clone();
			}
		}
		result.push(receipt);
	}
	Ok(result)
}

/// The gate's arguments.
pub struct Options {
	/// The launch directory, against which relative programs are spelled.
	pub cwd: PathBuf,
	pub out: PathBuf,
	pub cargo: Option<String>,
	pub valgrind_root: Option<PathBuf>,
	pub anchor_only: bool,
	pub qualify_strix_anchor: bool,
	pub refresh_runtime_anchor: bool,
	pub source_only: bool,
	pub import_anchor: Option<PathBuf>,
	pub reuse_from: Option<PathBuf>,
	pub development_cache: Option<PathBuf>,
}

pub fn parse(args: &[String], cwd: &Path) -> Result<Options> {
	let mut o = Options {
		cwd: cwd.to_path_buf(),
		out: PathBuf::new(),
		cargo: None,
		valgrind_root: None,
		anchor_only: false,
		qualify_strix_anchor: false,
		refresh_runtime_anchor: false,
		source_only: false,
		import_anchor: None,
		reuse_from: None,
		development_cache: None,
	};
	let mut out = None;
	let path = |v: &str| {
		let p = PathBuf::from(v);
		if p.is_absolute() { p } else { cwd.join(p) }
	};
	let mut i = 0;
	while i < args.len() {
		let value = || args.get(i + 1).cloned().context("an option needs a value");
		match args[i].as_str() {
			"--out" => out = Some(path(&value()?)),
			"--cargo" => o.cargo = Some(value()?),
			"--valgrind-root" => o.valgrind_root = Some(path(&value()?)),
			"--import-anchor" => o.import_anchor = Some(path(&value()?)),
			"--reuse-from" => o.reuse_from = Some(path(&value()?)),
			"--development-cache" => o.development_cache = Some(path(&value()?)),
			"--source-only" => {
				o.source_only = true;
				i += 1;
				continue;
			}
			"--qualify-strix-anchor" => {
				o.qualify_strix_anchor = true;
				i += 1;
				continue;
			}
			"--refresh-runtime-anchor" => {
				o.refresh_runtime_anchor = true;
				i += 1;
				continue;
			}
			"--anchor-only" => {
				o.anchor_only = true;
				i += 1;
				continue;
			}
			other => bail!(value_error(&format!("unrecognized argument: {other}"))),
		}
		i += 2;
	}
	o.out = out.context("the fixed-route stage needs --out")?;
	Ok(o)
}

/// The semantic logs a final keeps from its assigned payload, never the
/// source exports or the raw vector payload.
const KEPT: [&str; 12] = [
	"guard-build.log",
	"mirror.log",
	"anchor/build-stage.json",
	"anchor/capture-stage.json",
	"anchor/build.log",
	"anchor/capture.log",
	"record/build-stage.json",
	"record/capture-stage.json",
	"record/build.log",
	"record/capture.log",
	"record/IDENTITY.json",
	"record/identity.log",
];

/// The gate: the stage's receipt, written whatever happens; the exit is 0
/// only for a PASS.
pub fn gate(o: &Options, root: &Path, env: &Environment, host: &mut dyn Host) -> Result<i32> {
	let retained = crate::cross::resolve(&o.out)?;
	std::fs::create_dir_all(retained.parent().context("--out has no parent")?)?;
	std::fs::create_dir(&retained)?;
	let out = crate::producer::assigned_root("RNX_FINAL_FIXED_ROOT", &retained, env)?;
	let mut r = Map::new();
	r.insert("status".into(), json!("FAIL"));
	if o.reuse_from.is_some()
		|| o.development_cache.is_some()
		|| o.qualify_strix_anchor
		|| o.refresh_runtime_anchor
	{
		r.insert("publication_eligible".into(), json!(false));
	}
	let outcome = run_gate(o, root, env, host, &retained, &out, &mut r);
	if let Err(error) = outcome {
		r.insert("status".into(), json!("FAIL"));
		r.insert(
			"error".into(),
			json!(format!("{}: {}", class(&error), message(&error))),
		);
		if let Some(failed) = error.downcast_ref::<StageFailure>() {
			let failure = if out != retained {
				crate::failure::copy_bundle(
					&retained,
					&failed.failure,
					std::slice::from_ref(&out),
					env,
				)?
			} else {
				failed.failure.clone()
			};
			r.insert("failure".into(), failure);
		}
	}
	if out != retained {
		for relative in KEPT {
			let source = out.join(relative);
			if source.is_file() {
				let dest = retained.join(relative);
				std::fs::create_dir_all(dest.parent().context("kept log without directory")?)?;
				std::fs::copy(&source, &dest)?;
			}
		}
		r.insert(
			"payload_lifetime".into(),
			json!("artifact paths valid through live final validation; after release see PAYLOAD-RELEASE.json and final MANIFEST.json"),
		);
	}
	let result = Value::Object(r);
	crate::producer::publish(&retained.join("RESULT.json"), &result, env)?;
	let status = result["status"].as_str().unwrap_or("FAIL");
	if o.refresh_runtime_anchor
		&& status == "PASS"
		&& let Err(error) = crate::runtime_anchor::prepare(
			Path::new(env.get("RNX_FINAL_GATE_AREA").context("missing area")?),
			root,
			&retained,
		) {
		let mut failure = result.clone();
		failure["status"] = json!("FAIL");
		failure["error"] = json!(format!("{error:#}"));
		atomic_json(&retained.join("RESULT.json"), &failure)?;
		return Err(error);
	}
	println!("{status} {}", retained.join("RESULT.json").display());
	Ok(if status == "PASS" { 0 } else { 1 })
}

#[allow(clippy::too_many_arguments)]
fn run_gate(
	o: &Options,
	root: &Path,
	env: &Environment,
	host: &mut dyn Host,
	retained: &Path,
	out: &Path,
	r: &mut Map<String, Value>,
) -> Result<()> {
	let valgrind = crate::stage::valgrind_root_from(o.valgrind_root.as_deref(), env)?;
	let cargo = match &o.cargo {
		Some(c) => c.clone(),
		None => host
			.which("cargo", env)
			.map_or_else(|| "cargo".to_string(), |p| absolute(p, &o.cwd)),
	};
	let py = python(env, host, &o.cwd)?;
	let info = host.record(root)?;
	let candidate = at(&info, "candidate")?
		.as_str()
		.unwrap_or_default()
		.to_owned();
	let baseline = at(&info, "baseline")?
		.as_str()
		.unwrap_or_default()
		.to_owned();
	let development = o.reuse_from.is_some() || o.development_cache.is_some();
	let standalone = !env.contains_key("RNX_FINAL_RUN") && !env.contains_key(crate::child::CONTEXT);
	anyhow::ensure!(
		!o.refresh_runtime_anchor
			|| (standalone
				&& !env.contains_key("RNX_FINAL")
				&& !development
				&& !o.anchor_only
				&& !o.qualify_strix_anchor
				&& !o.source_only
				&& o.import_anchor.is_none()),
		"runtime anchor recapture requires a standalone run"
	);
	anyhow::ensure!(
		!development || (standalone && !o.anchor_only),
		"development gate reuse is limited to standalone candidate comparisons"
	);
	anyhow::ensure!(
		!o.source_only || (development && !o.anchor_only && standalone),
		"the source-only build override requires a standalone toolchain comparison"
	);
	anyhow::ensure!(
		!o.qualify_strix_anchor
			|| (standalone
				&& !development
				&& !o.anchor_only
				&& !o.source_only
				&& crate::strix_anchor::on_strix()?),
		"anchor qualification requires a standalone strix run"
	);
	if o.qualify_strix_anchor || o.refresh_runtime_anchor {
		crate::clean::begin_host(root, &out.join("host-start.json"))?;
	}
	let policy = read(&root.join(fr::POLICY))?;
	host.check_runtime(&policy)?;
	let split = policy["schema"] == 2;
	anyhow::ensure!(
		!development || split,
		"development gate reuse requires split images"
	);
	let (baseline_pin, candidate_pin) = if split {
		crate::toolchain::comparison(root, &baseline, &candidate, o.source_only)?
	} else {
		let default = crate::toolchain::stable_toolchain().to_owned();
		(default.clone(), default)
	};
	let candidate_arg = format!("+{candidate_pin}");
	let source = host.source(root)?;
	if !o.qualify_strix_anchor && !host.status(root)?.is_empty() {
		bail!(value_error("clean candidate required"));
	}
	fr::validate_policy(&policy)?;
	host.approval(root, &baseline, &candidate, &policy)?;
	let manifest = "ci/execute_guard/Cargo.toml";
	let mut guard_build = [
		&cargo,
		&candidate_arg,
		"build",
		"--locked",
		"--manifest-path",
		manifest,
	]
	.map(String::from)
	.to_vec();
	let route = env
		.get("RNX_FINAL_GUARD_ROUTE")
		.map(|value| serde_json::from_str::<crate::build_targets::Route>(value))
		.transpose()?;
	if let Some(route) = &route {
		let exe = env
			.get("RNX_FINAL_GUARD_CONTROLLER")
			.context("missing bound guard controller")?;
		guard_build = route.wrap(Path::new(exe), &guard_build)?;
	}
	let code = host.run(
		&guard_build,
		Some(root),
		create(&out.join("guard-build.log"))?,
	)?;
	if code != 0 {
		bail!(crate::stage::called_process_error(&guard_build, code));
	}
	let mut guard = match &route {
		Some(route) => route.sole_binary()?,
		None => root.join("ci/execute_guard/target/debug/execute-guard"),
	};
	if !guard.exists() && route.is_none() {
		let meta: Value = serde_json::from_str(
			&host.output(
				&[
					&cargo,
					&candidate_arg,
					"metadata",
					"--no-deps",
					"--format-version=1",
					"--manifest-path",
					manifest,
				]
				.map(String::from),
				Some(root),
			)?,
		)?;
		guard = PathBuf::from(at(&meta, "target_directory")?.as_str().unwrap_or_default())
			.join("debug")
			.join(
				meta["packages"][0]["targets"][0]["name"]
					.as_str()
					.unwrap_or_default(),
			);
	}
	r.insert(
		"source_condition".into(),
		host.condition(root, &baseline, &candidate, &policy, &guard)?,
	);
	let mirror = [text(&guard), text(root)];
	let code = host.run(&mirror, None, create(&out.join("mirror.log"))?)?;
	if code != 0 {
		bail!(crate::stage::called_process_error(&mirror, code));
	}
	let anchor_started = Instant::now();
	let anchor_revision = at(&policy, "anchor")?
		.as_str()
		.context("missing anchor revision")?;
	let anchor_pin = if split {
		crate::toolchain::at_revision(root, anchor_revision)?
	} else {
		candidate_pin.clone()
	};
	let mut recipe = |channel| -> Result<Value> {
		let mut current = recipe_for(root, &policy, env, host, channel)?;
		current["valgrind"] = json!(digest(&valgrind.join("bin/valgrind"))?);
		if policy["schema"] == 2 {
			for (name, path) in [
				("vgdb", valgrind.join("bin/vgdb")),
				(
					"callgrind",
					valgrind.join("libexec/valgrind/callgrind-amd64-linux"),
				),
				("bwrap", PathBuf::from("/usr/bin/bwrap")),
				("gdb", PathBuf::from("/usr/bin/gdb")),
				("nm", PathBuf::from("/usr/bin/nm")),
				("python", PathBuf::from(&py)),
			] {
				current["tooling"][name] = json!(digest(&path)?);
			}
		}
		Ok(current)
	};
	let current = recipe(&candidate_pin)?;
	let base_recipe = recipe(&baseline_pin)?;
	let anchor_recipe = recipe(&anchor_pin)?;
	let shared = env.get("RNX_FINAL_GATE_AREA").map(Path::new);
	if o.refresh_runtime_anchor {
		anyhow::ensure!(split, "runtime anchor recapture needs a split gate");
		let area = shared.context("runtime anchor recapture needs the publication area")?;
		let on_strix = crate::strix_anchor::on_strix()?;

		anyhow::ensure!(
			!on_strix
				&& std::fs::read_to_string("/proc/sys/kernel/hostname")?.trim() == "nano"
				&& retained == crate::recipe_anchor::directory(area, &policy, &anchor_recipe)?,
			"runtime anchor recapture needs the host's runtime anchor directory"
		);
		let (publication, previous, input) =
			crate::strix_anchor::runtime_reference(area, root, &policy)?;
		let attempt = out.join("record");
		std::fs::create_dir(&attempt)?;
		let built = build(
			&attempt,
			root,
			anchor_revision,
			anchor_revision,
			&cargo,
			&py,
			env,
			host,
			Some(&input),
			false,
			None,
			None,
		)?;
		verify_build_recipe(&built["builds"][0], anchor_revision, &anchor_recipe)?;
		let mut captures = captures(
			&attempt,
			root,
			&built,
			&valgrind,
			&policy,
			[&anchor_recipe; 2],
			&py,
			env,
			host,
			None,
		)?;
		let measured = verified(captures.remove(0))?;
		if on_strix {
			let approval = read(&root.join("tools/final/nano-anchor-approval.json"))?;
			let (nano, packet) =
				crate::strix_anchor::runtime_capture(area, &policy, "nano", &approval)?;
			anyhow::ensure!(
				packet["previous_capture_key"] == previous["capture_key"],
				"nano source anchor differs"
			);
			let differences = crate::strix_anchor::differences(&nano, &measured, &policy)?;
			r.insert("differences".into(), json!(differences));
			anyhow::ensure!(
				differences.is_empty(),
				"refreshed runtime anchor counts or witnesses differ"
			);
			r.insert("nano_capture_key".into(), nano["capture_key"].clone());
			r.insert("nano_capture_sha256".into(), json!(identity(&nano)?));
		}
		let mut cache = Cache::open(&retained.join("capture"))?;
		let runner = Path::new(
			built["builds"][0]["binary"]
				.as_str()
				.context("missing anchor runner")?,
		);
		let stored = cache.publish(
			&measured,
			runner,
			&json!({"previous_capture_key":previous["capture_key"]}),
		)?;
		let capture = Path::new(
			stored["binary"]
				.as_str()
				.context("missing retained anchor")?,
		)
		.parent()
		.context("missing anchor bundle")?;
		let key = stored["capture_key"]
			.as_str()
			.context("missing runtime anchor key")?;
		Cache::verify(capture, key)?;
		anyhow::ensure!(
			host.source(root)? == source && host.head(root).as_deref() == Some(candidate.as_str()),
			"source changed during runtime anchor recapture"
		);
		let host = crate::clean::finish_host(root, &json!({"directory":out}), retained)?;
		anyhow::ensure!(host["status"] == "PASS", "kernel reported a hardware error");
		r.extend([
			("status".into(), json!("PASS")),
			(
				"host_sha256".into(),
				json!(digest(&retained.join("HOST.json"))?),
			),
			("anchor_publication".into(), json!(publication)),
			("before".into(), json!(baseline)),
			(
				"previous_capture_key".into(),
				previous["capture_key"].clone(),
			),
			("runtime_capture_path".into(), json!(capture)),
			("runtime_capture_key".into(), json!(key)),
			(
				"runtime_capture_sha256".into(),
				json!(digest(&capture.join("ANCHOR.json"))?),
			),
		]);
		return Ok(());
	}
	let recipes = json!([base_recipe, current, anchor_recipe]);
	if policy["schema"] == 2 {
		r.insert("policy".into(), policy.clone());
	}
	if split {
		r.insert("build_recipes".into(), recipes.clone());
		r.insert("source_only".into(), json!(o.source_only));
		r.insert("strict_toolchain_transition".into(), json!(false));
	}
	let attempt = out.join("anchor");
	std::fs::create_dir(&attempt)?;
	if o.qualify_strix_anchor {
		anyhow::ensure!(split, "qualification needs a split anchor");
		let area = shared.context("qualification needs the published anchor area")?;
		anyhow::ensure!(
			retained == area.join("strix-anchor-qualified"),
			"qualification output must be in the owned final area"
		);
		let (nano, input) = crate::gate_inputs::published_anchor(area, root, &baseline, &policy)?;
		let built = build(
			&attempt,
			root,
			anchor_revision,
			anchor_revision,
			&cargo,
			&py,
			env,
			host,
			Some(&input),
			false,
			None,
			None,
		)?;
		verify_build_recipe(&built["builds"][0], anchor_revision, &anchor_recipe)?;
		let mut captured = captures(
			&attempt,
			root,
			&built,
			&valgrind,
			&policy,
			[&anchor_recipe; 2],
			&py,
			env,
			host,
			None,
		)?;
		let measured = verified(captured.remove(0))?;
		let differences = crate::strix_anchor::differences(&nano, &measured, &policy)?;
		r.insert("differences".into(), json!(differences));
		anyhow::ensure!(
			differences.is_empty(),
			"strix anchor counts or witnesses differ"
		);
		let mut cache = Cache::open(&retained.join("capture"))?;
		let path = Path::new(
			built["builds"][0]["binary"]
				.as_str()
				.context("missing anchor build runner")?,
		);
		let stored = cache.publish(
			&measured,
			path,
			&json!({"nano_capture_key":nano["capture_key"]}),
		)?;
		let dir = Path::new(
			stored["binary"]
				.as_str()
				.context("missing retained anchor")?,
		)
		.parent()
		.context("missing anchor bundle")?;
		let retained_capture =
			Cache::verify(dir, stored["capture_key"].as_str().context("capture key")?)?;
		anyhow::ensure!(
			host.source(root)? == source && host.head(root).as_deref() == Some(candidate.as_str()),
			"source changed during anchor qualification"
		);
		let host = crate::clean::finish_host(root, &json!({"directory":out}), retained)?;
		anyhow::ensure!(
			host["status"] == "PASS",
			"strix kernel reported a hardware error"
		);
		r.extend([
			(
				"host_sha256".into(),
				json!(digest(&retained.join("HOST.json"))?),
			),
			("status".into(), json!("PASS")),
			("anchor_publication".into(), json!(baseline)),
			("nano_capture_key".into(), nano["capture_key"].clone()),
			("nano_capture_sha256".into(), json!(identity(&nano)?)),
			("qualified_capture_path".into(), json!(dir)),
			(
				"qualified_capture_key".into(),
				stored["capture_key"].clone(),
			),
			(
				"qualified_capture_sha256".into(),
				json!(digest(&dir.join("ANCHOR.json"))?),
			),
			(
				"anchor_artifacts".into(),
				retained_capture["artifacts"].clone(),
			),
		]);
		return Ok(());
	}
	let approved = if split {
		let area = shared.context("approved anchor capture unavailable: no publication area")?;
		let on_strix = crate::strix_anchor::on_strix()?;
		if standalone {
			r.insert("publication_eligible".into(), json!(false));
			r.insert("approval_origin_checked".into(), json!(false));
		}
		let approved = crate::strix_anchor::approved_runtime(
			area,
			root,
			&anchor_recipe,
			&policy,
			on_strix,
			standalone,
		);
		Some(
			approved
				.and_then(|refreshed| match refreshed {
					Some(anchor) => Ok(anchor),
					None if on_strix => {
						crate::strix_anchor::approved(area, root, &anchor_recipe, &policy)
					}
					None => crate::gate_inputs::approved_nano_anchor(
						area,
						root,
						&anchor_recipe,
						&policy,
					),
				})
				.context("approved anchor capture unavailable or incompatible")?,
		)
	} else {
		None
	};
	let anchor_input = approved.as_ref().map(|(_, binary)| binary);
	let anchor_pair = build(
		&attempt,
		root,
		anchor_revision,
		anchor_revision,
		&cargo,
		&py,
		env,
		host,
		anchor_input,
		false,
		None,
		None,
	)?;
	let anchor_build_seconds = anchor_started.elapsed().as_secs_f64();
	let anchor_binary = anchor_pair["builds"][0].clone();
	if split {
		verify_build_recipe(&anchor_binary, anchor_revision, &anchor_recipe)?;
	}
	let key = contextual_key(
		anchor_binary["sha256"].as_str().unwrap_or_default(),
		&anchor_recipe,
		&capture_paths(
			&anchor_binary,
			&attempt.join("vectors"),
			"baseline",
			root,
			&valgrind,
			&policy["native_setup"]["launch_sha256"],
		),
	)?;
	let mut cache = Cache::open(&root.join(CACHE))?;
	let published = if let Some((anchor, _)) = approved {
		anyhow::ensure!(
			anchor["capture_key"] == key,
			"approved anchor capture key differs"
		);
		Some(anchor)
	} else {
		shared.and_then(|area| crate::gate_inputs::prior_anchor(area, root, &baseline, &key).ok())
	};
	let (found, reason) = match published {
		Some(anchor) => (Some(anchor), "verified published anchor"),
		None => cache.lookup(&key)?,
	};
	let mut state = if found.is_some() { "hit" } else { "miss" };
	let mut legacy_outcome = json!({"status": "none"});
	let anchor = resolve_anchor(found, reason, split, || {
		let legacy = root.join(LEGACY).join(&key).join("ANCHOR.json");
		let imported = o
			.import_anchor
			.clone()
			.or_else(|| legacy.is_file().then_some(legacy));
		let mut provenance = json!({});
		let mut anchor = None;
		if let Some(imported) = imported {
			match reuse_anchor(&imported, &anchor_binary, &anchor_recipe, &policy) {
				Ok(a) => {
					provenance = json!({"receipt_sha256": digest(&imported)?,
						"manifest_sha256": a["reuse_proof"]["manifest_sha256"]});
					state = "migrated";
					legacy_outcome = json!({"status": "migrated"});
					anchor = Some(a);
				}
				Err(error) => {
					let name = class(&error);
					let short = name.rsplit('.').next().unwrap_or(&name).to_owned();
					if !matches!(
						short.as_str(),
						"ValueError"
							| "KeyError"
							| "JSONDecodeError"
							| "OSError"
							| "FileNotFoundError"
							| "FileExistsError"
							| "PermissionError"
					) {
						return Err(error);
					}
					legacy_outcome = json!({"status": "failed", "error_class": short});
				}
			}
		}
		let anchor = match anchor {
			Some(a) => a,
			None => {
				let a = captures(
					&attempt,
					root,
					&anchor_pair,
					&valgrind,
					&policy,
					[&anchor_recipe; 2],
					&py,
					env,
					host,
					None,
				)?
				.remove(0);
				provenance = json!({"capture_sha256": identity(&a)?});
				a
			}
		};
		cache.publish(
			&anchor,
			Path::new(anchor_binary["binary"].as_str().unwrap_or_default()),
			&provenance,
		)
	})?;
	// The cache owns the anchor bytes; the current-build proof is ephemeral.
	if anchor["capture_paths"].get("measured") != anchor_binary.get("measured")
		|| anchor["revision"] != anchor_revision
		|| anchor["binary_sha256"] != anchor_binary["sha256"]
		|| fr::measurement_recipe(&anchor["recipe"])? != fr::measurement_recipe(&anchor_recipe)?
	{
		bail!(value_error("anchor cache recipe differs"));
	}
	let mut anchor = anchor;
	anchor["reuse_proof"] = json!({"binary_sha256": anchor_binary["sha256"],
		"current_build": anchor_binary, "current_recipe": anchor_recipe});
	r.insert(
		"anchor_cache".into(),
		json!({"state": state, "lookup_reason": reason, "legacy_import": legacy_outcome, "key": key,
			"anchor_build_seconds": anchor_build_seconds, "anchor_total_seconds": anchor_started.elapsed().as_secs_f64()}),
	);
	let evidence = retained.join("ANCHOR-EVIDENCE.json");
	atomic_json(&evidence, &anchor)?;
	if o.anchor_only {
		r.insert("status".into(), json!("PASS"));
		r.insert("anchor".into(), json!(text(&evidence)));
		r.insert("recipe".into(), anchor_recipe);
	} else {
		let pair = out.join("record");
		std::fs::create_dir(&pair)?;
		// Build the published commit on every host. A retained gate input
		// can describe a docs predecessor whose launcher bytes differ.
		if let Some(path) = &o.reuse_from
			&& let Ok(row) = read(path)
			&& row["candidate"]["revision"] == candidate
		{
			crate::export::check_bindings(&row["candidate_build"])?;
		}
		let reusable = o.reuse_from.as_ref().and_then(|path| {
			match development::load(path, &current, &policy, &key) {
				Ok(prior) => Some(prior),
				Err(error) => {
					r.insert("development_reuse_miss".into(), json!(format!("{error:#}")));
					None
				}
			}
		});
		// A same-source offer must verify as supplied. Never replace a
		// broken export with a cache miss and a new, successful build.
		let shared_build = if let Some(prior) = reusable
			.as_ref()
			.filter(|p| p.capture["revision"] == candidate)
		{
			let build = prior.build.as_ref().context("missing shared export")?;
			verify_build_recipe(build, &candidate, &current)?;
			crate::export::check_bindings(build)?;
			Some(build)
		} else {
			None
		};
		let built = build(
			&pair,
			root,
			&baseline,
			&candidate,
			&cargo,
			&py,
			env,
			host,
			None,
			o.source_only,
			shared_build,
			o.development_cache.as_deref(),
		)?;
		if split {
			verify_build_recipe(&built["builds"][0], &baseline, &base_recipe)?;
			verify_build_recipe(&built["builds"][1], &candidate, &current)?;
		}
		if development {
			let build = &built["builds"][1];
			let installed = build["installed_binary"]
				.as_str()
				.context("missing installed launcher")?;
			let verified = crate::export::verify_build(root, &candidate, build)?;
			let version = host.output(&[installed.to_owned(), "--version".into()], Some(root))?;
			r.insert("candidate_export_verification".into(), verified);
			r.insert("candidate_build".into(), build.clone());
			r.insert("candidate_launcher_version".into(), json!(version));
			r.insert(
				"candidate_build_shared".into(),
				json!(shared_build.is_some()),
			);
		}
		if shared.is_some() && !o.source_only && !development {
			let dir = root.join("target/gate-inputs");
			std::fs::create_dir(&dir)?;
			atomic_json(&dir.join("capture.json"), &anchor)?;
			crate::gate_inputs::save(
				&dir.join("anchor"),
				&anchor_binary,
				&anchor["recipe"],
				&policy,
			)?;
			crate::gate_inputs::save(
				&dir.join("candidate"),
				&built["builds"][1],
				&current,
				&policy,
			)?;
		}

		let reusable = reusable.filter(|prior| {
			if development::matches_inner(prior, &built["builds"][1]) {
				true
			} else {
				r.insert(
					"development_reuse_miss".into(),
					json!("candidate payload output digest differs"),
				);
				false
			}
		});
		let mut both = captures(
			&pair,
			root,
			&built,
			&valgrind,
			&policy,
			[&base_recipe, &current],
			&py,
			env,
			host,
			reusable.as_ref(),
		)?;
		let changed = both.pop().context("no candidate capture")?;
		let base = both.pop().context("no baseline capture")?;
		let base = verified(base)?;
		let changed = verified(changed)?;
		let raw = fr::score_with_recipes(
			&base,
			&changed,
			Some(&anchor),
			&policy,
			split.then_some(&recipes),
		)?;
		let mut refusal = None;
		let witness = if raw["status"] != "PASS" {
			let per_record = raw["per_record"].as_array();
			let cumulative = raw["cumulative"].as_array();
			if let (Some(per), Some(cum)) = (per_record, cumulative) {
				let all_cum = cum.iter().all(|row| row["pass_all"] == true);
				let failing: Vec<&Value> =
					per.iter().filter(|row| row["pass_all"] != true).collect();
				if all_cum
					&& !failing.is_empty()
					&& failing
						.iter()
						.all(|row| fr::drift::row_execution_only_failure(row))
				{
					let affected = fr::drift::failing_row_ids(per);
					match fr::drift::structural_witness(
						root, &baseline, &candidate, &guard, &base, &changed, &policy, &affected,
					) {
						Ok(w) => Some(w),
						Err(err) => {
							refusal = Some(format!("{err:#}"));
							None
						}
					}
				} else {
					None
				}
			} else {
				None
			}
		} else {
			None
		};
		let scored = fr::drift::apply_witness(
			raw,
			&base,
			&changed,
			&policy,
			witness.as_ref(),
			root,
			&guard,
		)?;
		for (k, v) in scored.as_object().into_iter().flatten() {
			r.insert(k.clone(), v.clone());
		}
		if let Some(reason) = refusal {
			r.insert("layout_drift_refusal".into(), json!(reason));
		}
		r.insert("baseline".into(), base);
		r.insert("candidate".into(), changed);
		r.insert("anchor".into(), json!(text(&evidence)));
	}
	drop(cache);
	if host.source(root)? != source || host.head(root).as_deref() != Some(candidate.as_str()) {
		bail!(value_error("source changed during gate"));
	}
	Ok(())
}

/// The live host: git and records through the controller, the policy
/// checks of `fixed_route`, children under the guardian.
pub struct Live {
	pub guardian: PathBuf,
	pub groups: PathBuf,
	pub env: Environment,
	/// Raised by SIGINT or SIGTERM in a standalone run: the running child is
	/// stopped and drained, no further child starts, and the gate publishes
	/// its FAIL receipt. Inside a final the controller owns interruption.
	pub stop: Option<&'static crate::guardian::StopSignal>,
}

impl Live {
	fn spawn(
		&self,
		command: &[String],
		cwd: &Path,
		log: File,
		limit: Option<Duration>,
	) -> Result<i32> {
		if self.stop.is_some() {
			crate::cross::interrupted()?;
		}
		let environment: Vec<(std::ffi::OsString, std::ffi::OsString)> =
			self.env.iter().map(|(k, v)| (k.into(), v.into())).collect();
		let guarded = crate::guardian::spawn(
			&self.guardian,
			&self.groups,
			command,
			cwd,
			&environment,
			log.try_clone()?,
			log,
		)?;
		let outcome = guarded.wait_until(limit, self.stop)?;
		if self.stop.is_some() {
			crate::cross::interrupted()?;
		}
		if let Some(stopped) = outcome.stopped {
			bail!(raise("RuntimeError", &stopped));
		}
		Ok(outcome.status)
	}
}

impl Host for Live {
	fn check_runtime(&self, policy: &Value) -> Result<()> {
		check_runtime(
			policy,
			self.env
				.get("RNX_FINAL_RUNTIME_AT_START")
				.is_some_and(|v| v == "1"),
		)
	}

	fn record(&mut self, root: &Path) -> Result<Value> {
		crate::selection::record(root, "HEAD")
	}
	fn status(&mut self, root: &Path) -> Result<Vec<u8>> {
		let output = crate::child::git_command()
			.args(["status", "--porcelain"])
			.current_dir(root)
			.output()?;
		if !output.status.success() {
			bail!(crate::stage::called_process_error(
				&["git", "status", "--porcelain"].map(String::from),
				output.status.code().unwrap_or(-1)
			));
		}
		Ok(output.stdout)
	}
	fn source(&mut self, root: &Path) -> Result<String> {
		crate::child::source(root)
	}
	fn head(&mut self, root: &Path) -> Option<String> {
		crate::child::head(root)
	}
	fn approval(
		&mut self,
		root: &Path,
		baseline: &str,
		candidate: &str,
		policy: &Value,
	) -> Result<()> {
		fr::anchor_approval(root, baseline, candidate, policy)
	}
	fn condition(
		&mut self,
		root: &Path,
		baseline: &str,
		candidate: &str,
		policy: &Value,
		guard: &Path,
	) -> Result<Value> {
		fr::source_condition(root, baseline, candidate, policy, guard)
	}
	fn run(&mut self, command: &[String], cwd: Option<&Path>, log: File) -> Result<i32> {
		let cwd = match cwd {
			Some(c) => c.to_path_buf(),
			None => std::env::current_dir()?,
		};
		self.spawn(command, &cwd, log, None)
	}
	fn child(&mut self, command: &[String], cwd: &Path, log: File, limit: Duration) -> Result<i32> {
		self.spawn(command, cwd, log, Some(limit))
	}
	fn output(&mut self, command: &[String], cwd: Option<&Path>) -> Result<String> {
		let mut c = std::process::Command::new(&command[0]);
		c.args(&command[1..]).env_clear().envs(&self.env);
		if let Some(cwd) = cwd {
			c.current_dir(cwd);
		}
		let out = c
			.output()
			.map_err(|e| crate::stage::spawn_error(&command[0], &e))?;
		if !out.status.success() {
			bail!(crate::stage::called_process_error(
				command,
				out.status.code().unwrap_or(-1)
			));
		}
		Ok(String::from_utf8(out.stdout)?)
	}
	fn cpuinfo(&mut self) -> Result<String> {
		Ok(std::fs::read_to_string("/proc/cpuinfo")?)
	}
	fn which(&self, name: &str, env: &Environment) -> Option<PathBuf> {
		let path = env.get("PATH").map_or("/bin:/usr/bin", String::as_str);
		path.split(':').find_map(|dir| {
			let candidate = Path::new(if dir.is_empty() { "." } else { dir }).join(name);
			let meta = std::fs::metadata(&candidate).ok()?;
			let c = std::ffi::CString::new(candidate.as_os_str().as_encoded_bytes()).ok()?;
			// SAFETY: access(2) on a NUL-terminated path.
			let runnable = unsafe { libc::access(c.as_ptr(), libc::X_OK) } == 0;
			(runnable && !meta.is_dir()).then_some(candidate)
		})
	}
}

fn check_runtime(policy: &Value, verified_at_start: bool) -> Result<()> {
	let Some(libraries) =
		policy["installed_setup"]["outer_reference"]["host_inputs"].get("libraries")
	else {
		return Ok(());
	};
	for (path, expected) in libraries.as_object().context("invalid host runtime pins")? {
		let expected = expected.as_str().context("invalid host runtime digest")?;
		let actual = digest(Path::new(path));
		if actual.as_deref().ok() != Some(expected) {
			let reason = if verified_at_start {
				"host runtime changed during the run"
			} else {
				"host runtime digest differs"
			};
			bail!(
				"{reason}: {path} (expected {expected}, found {})",
				actual.unwrap_or_else(|error| error.to_string())
			);
		}
	}
	Ok(())
}

/// `rnx-final stage fixed-route ...`: inside a final, the stage is first
/// bound to its context, before any child starts.
pub fn main(args: &[String], root: &Path, env: &Environment) -> Result<i32> {
	let cwd = std::env::current_dir()?;
	let o = parse(args, &cwd)?;
	let mut full = vec!["fixed-route".to_string()];
	full.extend(args.iter().cloned());
	crate::stage::bound(&full, &o.out, env)?;
	let groups = match env.get("RNX_FINAL_GROUPS").filter(|g| !g.is_empty()) {
		Some(g) => PathBuf::from(g),
		None => {
			let g = std::env::temp_dir().join(format!(
				"rnx-final-fixed-route-groups-{}",
				crate::receipt::invocation_id()
			));
			std::fs::create_dir(&g)?;
			g
		}
	};
	let standalone = env.get(crate::child::CONTEXT).is_none_or(|c| c.is_empty());
	let mut children_env = env.clone();
	children_env.remove("RNX_FINAL_GUARD_ROUTE");
	children_env.remove("RNX_FINAL_GUARD_CONTROLLER");
	let mut live = Live {
		guardian: std::fs::canonicalize("/proc/self/exe")?,
		groups: groups.clone(),
		env: children_env,
		stop: if standalone {
			Some(crate::cross::interruptible()?)
		} else {
			None
		},
	};
	let result = gate(&o, root, env, &mut live);
	if env.get("RNX_FINAL_GROUPS").is_none_or(|g| g.is_empty()) {
		let _ = std::fs::remove_dir_all(&groups);
	}
	result
}

#[cfg(test)]
mod pin_controls {
	use super::*;

	#[test]
	fn runtime_recheck_reports_drift_after_a_verified_start() -> Result<()> {
		let path = std::env::temp_dir().join(crate::receipt::invocation_id());
		std::fs::write(&path, "verified runtime")?;
		let policy = json!({"installed_setup":{"outer_reference":{"host_inputs":{
			"libraries":{(text(&path)):digest(&path)?}
		}}}});
		check_runtime(&policy, false)?;
		std::fs::write(&path, "replacement runtime")?;
		let start = check_runtime(&policy, false);
		let late = check_runtime(&policy, true);
		std::fs::remove_file(path)?;
		assert!(
			start
				.unwrap_err()
				.to_string()
				.contains("host runtime digest differs")
		);
		assert!(
			late.unwrap_err()
				.to_string()
				.contains("host runtime changed during the run")
		);
		Ok(())
	}

	#[test]
	fn gate_anchor_key_binds_the_cache_key_to_the_retained_receipt() -> Result<()> {
		let path = std::env::temp_dir().join(crate::receipt::invocation_id());
		atomic_json(&path, &json!({"capture_key":"verified key"}))?;
		let gate = json!({
			"anchor": path,
			"anchor_cache": {"key":"verified key"},
		});
		let actual = gate_anchor_key(&gate);
		let mut stale = gate.clone();
		stale["anchor_cache"]["key"] = json!("other key");
		let rejected = gate_anchor_key(&stale);
		std::fs::remove_file(&path)?;
		assert_eq!(actual?, "verified key");
		assert!(rejected.is_err());
		Ok(())
	}

	#[test]
	fn a_missing_or_incompatible_approved_anchor_stops_before_capture() {
		for reason in ["absent", "key differs", "verification failed"] {
			let error =
				resolve_anchor(None, reason, true, || panic!("anchor recapture")).unwrap_err();
			assert!(error.to_string().contains(reason));
		}
	}

	#[test]
	fn cached_baseline_bytes_cannot_be_retagged_as_a_different_compiler() {
		let base = json!({
			"source_commit":"tested",
			"publication_commit":"published",
			"command":["cargo",format!("+1.{}.0", 82),"build","--locked"],
			"compiler":{"rustc":"base","cargo":"base"}
		});
		let mut recipe = json!({"build":base["command"],"toolchain":base["compiler"]});
		verify_build_recipe(&base, "published", &recipe).unwrap();
		recipe["build"][1] = json!(format!("+1.{}.0", 83));
		recipe["toolchain"]["rustc"] = json!("candidate");
		assert!(verify_build_recipe(&base, "published", &recipe).is_err());
	}
}
