//! Installed export boundary. Reconstruct from caller-selected objects before
//! trusting any submitted artifact, including a warm development build.
use crate::{
	pyjson,
	receipt::{atomic_json, digest, invocation_id},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
	collections::{BTreeMap, BTreeSet},
	ffi::OsString,
	fs,
	io::{BufReader, Read},
	path::{Path, PathBuf},
	process::Command,
};
#[path = "export_archive.rs"]
mod archive;
#[path = "export_carry.rs"]
mod carry;
#[path = "export_coverage.rs"]
mod coverage;
#[path = "../../identity/inputs.rs"]
mod inputs;
use archive::{canonical_archive, extract, git, tree};

const ROLES: [&str; 3] = ["installed", "engine", "helper"];
const PLAN: &str = "da297a16bdb638b9509618b4c909550c253d0f28";
fn hash(bytes: &[u8]) -> String {
	pyjson::hex(&Sha256::digest(bytes))
}
fn text(v: &Value) -> Result<&str> {
	v.as_str().context("expected string")
}
fn record(p: &Path) -> Result<Value> {
	let m = p.symlink_metadata()?;
	ensure!(
		m.is_file() && m.len() > 0,
		"missing or empty regular file {}",
		p.display()
	);
	Ok(json!({"length":m.len(),"sha256":digest(p)?}))
}
fn read(p: &Path) -> Result<Value> {
	ensure!(p.symlink_metadata()?.is_file(), "expected regular file");
	let s = fs::read_to_string(p)?;
	let value = serde_json::from_str(&s)?;
	ensure!(
		s == pyjson::pretty(&value)?,
		"noncanonical record {}",
		p.display()
	);
	Ok(value)
}
fn same(a: &Path, b: &Path) -> Result<()> {
	use std::os::unix::fs::MetadataExt;
	let m = a.symlink_metadata()?;
	let n = b.symlink_metadata()?;
	ensure!(m.dev() != n.dev() || m.ino() != n.ino(), "aliased files");
	ensure!(
		record(a)? == record(b)?,
		"different files {} and {}",
		a.display(),
		b.display()
	);
	let mut x = BufReader::new(fs::File::open(a)?);
	let mut y = BufReader::new(fs::File::open(b)?);
	let (mut left, mut right) = ([0; 32768], [0; 32768]);
	loop {
		let count = x.read(&mut left)?;
		y.read_exact(&mut right[..count])?;
		ensure!(left[..count] == right[..count], "changed bytes");
		if count == 0 {
			ensure!(y.read(&mut right)? == 0, "different lengths");
			break;
		}
	}
	Ok(())
}
fn output(c: &mut Command) -> Result<String> {
	let out = c.output()?;
	ensure!(
		out.status.success(),
		"{c:?}: {}",
		String::from_utf8_lossy(&out.stderr)
	);
	Ok(String::from_utf8(out.stdout)?.trim_end().into())
}
fn tools() -> Result<inputs::Fields> {
	let mut result = BTreeMap::new();
	for name in [
		"rustc",
		"cargo",
		"cc",
		"as",
		"ar",
		"nm",
		"objcopy",
		"awk",
		"sh",
		"ld",
		"sha256sum",
		"readelf",
		"git",
		"ssh-keygen",
	] {
		let path = if matches!(name, "rustc" | "cargo") {
			output(Command::new("rustup").args(["which", "--toolchain", inputs::PIN, name]))?
		} else {
			output(Command::new("sh").args(["-c", "command -v \"$1\"", "sh", name]))?
		};
		result.insert(name.into(), digest(Path::new(&path))?);
	}
	let linker = output(Command::new("cc").arg("-print-prog-name=ld"))?;
	let path = output(Command::new("sh").args(["-c", "command -v \"$1\"", "sh", &linker]))?;
	result.insert("cc-linker".into(), digest(Path::new(&path))?);
	Ok(result)
}
fn options(layout: ExportLayout) -> Result<Value> {
	Ok(
		json!({"fields":inputs::builtin().map_err(anyhow::Error::msg)?,"features":{"R":layout.features('R')?,"E":inputs::features('E'),"H":inputs::features('H')},"provenance":{"tools":tools()?}}),
	)
}
fn projection(files: &[inputs::File], options: &Value) -> Result<Value> {
	let fields: inputs::Fields = serde_json::from_value(options["fields"].clone())?;
	let id = |r: char, edges: &[(&str, &str)]| -> Result<String> {
		let mut features: Vec<String> =
			serde_json::from_value(options["features"][r.to_string()].clone())?;
		features.sort();
		features.dedup();
		let direct = inputs::project(r, files, &fields, &features, edges, hash);
		ensure!(
			direct == inputs::project(r, files, &fields, &features, edges, inputs::sha),
			"digest disagreement"
		);
		Ok(direct)
	};
	let e = id('E', &[])?;
	let h = id('H', &[("engine", &e)])?;
	let r = id('R', &[("engine", &e), ("helper", &h)])?;
	let recipe_files = files
		.iter()
		.filter(|f| f.kind == "recipe")
		.map(|f| json!({"path":f.path,"mode":f.mode,"length":f.data.len(),"sha256":hash(&f.data)}))
		.collect::<Vec<_>>();
	Ok(
		json!({"schema":"rnx-installed-export-v1","ids":{"engine":e,"helper":h,"runner":r},"recipe":{"schema":"rnx-recipe-v1","fields":fields,"features":options["features"],"files":recipe_files,"rules":{"R":inputs::rules('R'),"E":inputs::rules('E'),"H":inputs::rules('H')}},"provenance":options["provenance"]}),
	)
}
fn check_tools(a: &Value, b: &Value) -> Result<()> {
	ensure!(
		a["provenance"]["tools"].is_object()
			&& a["provenance"]["tools"] == b["provenance"]["tools"],
		"tool-mismatch"
	);
	Ok(())
}
struct Private(PathBuf);
impl Private {
	fn create(root: &Path) -> Result<Self> {
		use std::os::unix::fs::DirBuilderExt;
		let path = root.join(invocation_id());
		fs::DirBuilder::new().mode(0o700).create(&path)?;
		Ok(Self(path))
	}
}
impl Drop for Private {
	fn drop(&mut self) {
		let _ = fs::remove_dir_all(&self.0);
	}
}
#[derive(Debug)]
struct Fault(&'static str, String, String);
impl std::fmt::Display for Fault {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "{} {} {}", self.0, self.1, self.2)
	}
}
impl std::error::Error for Fault {}
fn validate_profile(source: &Path) -> Result<()> {
	for (key, _) in std::env::vars_os() {
		let key = key.to_string_lossy();
		ensure!(
			![
				"CARGO_PROFILE_",
				"CARGO_TARGET_X86_",
				"CARGO_BUILD_RUST",
				"CARGO_SOURCE_",
				"CARGO_ENCODED_RUSTDOCFLAGS"
			]
			.iter()
			.any(|prefix| key.starts_with(prefix)),
			"undeclared {key}"
		);
	}
	for p in source
		.ancestors()
		.map(|p| p.join(".cargo"))
		.chain([home()?])
	{
		for config in ["config", "config.toml"] {
			ensure!(
				!p.join(config).try_exists()?,
				"undeclared Cargo config in {}",
				p.display()
			);
		}
	}
	for key in [
		"RUSTFLAGS",
		"CARGO_ENCODED_RUSTFLAGS",
		"RUSTC",
		"RUSTC_WRAPPER",
		"RUSTC_WORKSPACE_WRAPPER",
		"CARGO_BUILD_BUILD_DIR",
		"CARGO_BUILD_TARGET",
		"CC",
		"CFLAGS",
		"LDFLAGS",
		"AR",
	] {
		ensure!(
			std::env::var_os(key).is_none_or(|s| s.is_empty()),
			"undeclared {key}"
		);
	}
	Ok(())
}
fn home() -> Result<PathBuf> {
	Ok(match std::env::var_os("CARGO_HOME") {
		Some(p) => PathBuf::from(p),
		None => PathBuf::from(std::env::var_os("HOME").context("HOME")?).join(".cargo"),
	})
}
fn builtin_command(source: &Path) -> Command {
	let mut c = Command::new("sh");
	c.current_dir(source).env_clear();
	for k in [
		"HOME",
		"PATH",
		"TMPDIR",
		"CARGO_HOME",
		"RUSTUP_HOME",
		"CARGO_BUILD_JOBS",
	] {
		if let Some(v) = std::env::var_os(k) {
			c.env(k, v);
		}
	}
	c.env("CARGO_NET_OFFLINE", "true")
		.env("CARGO_INCREMENTAL", "0")
		.env("CARGO_TERM_COLOR", "never")
		.env("LANG", "C")
		.env("TZ", "UTC")
		.env("LC_ALL", "C")
		.env("RNX_EXPORT_DRIVER", "installed-v1");
	c
}
const PROJECT_BEFORE: &str = "tools/project/src/catalogue.rs";
const PROJECT_AFTER: &str = "tools/project/src/catalog.rs";
const WORDING_BEFORE: &str = "d1_message.rs";
const WORDING_AFTER: &str = "missing_method_wording.rs";

fn core_path(core: &str, leaf: &str) -> String {
	format!("{}/{core}/{leaf}", crate::module_paths::REPO)
}

const IMAGE_BEFORE: &str = "engine/image/src/stock.rs";
const IMAGE_AFTER: &str = "engine/image/src/builtin.rs";
const FEATURES_BEFORE: &str =
	"rnx=count-allocations,default,http-server,server-runtime,stock-management";
const FEATURES_AFTER: &str = "rnx=builtin-cli,count-allocations,default,http-server,server-runtime";
const WATCHER_BEFORE: &str = "cargo:rerun-if-env-changed=CARGO_FEATURE_STOCK_MANAGEMENT";
const WATCHER_AFTER: &str = "cargo:rerun-if-env-changed=CARGO_FEATURE_BUILTIN_CLI";

// A historical layout undoes a prefix of these steps, newest first.
#[derive(Clone, Copy, PartialEq)]
enum Step {
	/// Source files that a record added and removed.
	Sources(&'static Sources),
	Builtin,
	CatalogAndWording,
	ModuleRoots,
}

const STEPS: [Step; 15] = [
	Step::Sources(&CSV),
	Step::Sources(&CONSTANTS),
	Step::Sources(&HOST_BRIDGE),
	Step::Sources(&SCRIPTS),
	Step::Sources(&PACKED_VALUES),
	Step::Sources(&REMEMBERED),
	Step::Sources(&COLLECTIONS),
	Step::Sources(&LIBRARY_METHODS),
	Step::Sources(&HELD_FUTURES),
	Step::Sources(&SESSION_MODULES),
	Step::Sources(&HELD_ITERATORS),
	Step::Sources(&BYTE_PROOFS),
	Step::Builtin,
	Step::CatalogAndWording,
	Step::ModuleRoots,
];

#[derive(Clone, Copy)]
struct ExportLayout {
	undone: usize,
}

impl ExportLayout {
	const CURRENT: Self = Self { undone: 0 };

	fn prior_cli(self) -> bool {
		STEPS[..self.undone].contains(&Step::Builtin)
	}

	fn features(self, role: char) -> Result<Vec<String>> {
		let mut rows = inputs::features(role);
		if role == 'R' && self.prior_cli() {
			let mut package = rows.iter_mut().filter(|r| r.starts_with("rnx="));
			let row = package.next().context("missing runner features")?;
			ensure!(
				row == FEATURES_AFTER && package.next().is_none(),
				"unexpected runner features"
			);
			*row = FEATURES_BEFORE.into();
		}
		Ok(rows)
	}

	fn image(self) -> &'static str {
		if self.prior_cli() {
			IMAGE_BEFORE
		} else {
			IMAGE_AFTER
		}
	}

	fn watcher(self) -> &'static str {
		if self.prior_cli() {
			WATCHER_BEFORE
		} else {
			WATCHER_AFTER
		}
	}
}

// Only derive expectations from the controller. Never sort a submission.
fn undo_files(data: &[u8], moves: &[(&str, &str)]) -> Result<Vec<u8>> {
	let mut rows = BTreeMap::new();
	for line in std::str::from_utf8(data)?.lines() {
		let (fields, path) = line.rsplit_once('\t').context("missing path")?;
		ensure!(
			rows.insert(path, fields).is_none(),
			"duplicate embedded path"
		);
	}
	for &(from, to) in moves {
		let fields = rows.remove(from).context("missing embedded path")?;
		ensure!(
			rows.insert(to, fields).is_none(),
			"duplicate projected path"
		);
	}
	let mut out = Vec::new();
	for (path, fields) in rows {
		use std::io::Write;
		writeln!(out, "{fields}\t{path}")?;
	}
	Ok(out)
}

/// Files below the source root of the engine, or with `src/` or `tools/` below
/// that of rnx.
/// The execution directory had another name once.
#[derive(PartialEq)]
struct Sources {
	added: &'static [&'static str],
	removed: &'static [&'static str],
}

const CSV: Sources = Sources {
	added: &["src/csv.rs"],
	removed: &[],
};
const CONSTANTS: Sources = Sources {
	added: &["execution/constant_program.rs", "execution/lower/spine.rs"],
	removed: &[
		"execution/constant_loops.rs",
		"execution/constant_patterns.rs",
	],
};
const HOST_BRIDGE: Sources = Sources {
	added: &[
		"execution/code/file_operators.rs",
		"execution/heap/host_graph.rs",
		"runtime/conversion.rs",
	],
	removed: &[],
};
const SCRIPTS: Sources = Sources {
	added: &["worker/scripts.rs"],
	removed: &[],
};
const PACKED_VALUES: Sources = Sources {
	added: &[
		"execution/heap/packed_values.rs",
		"execution/lower/packed_values.rs",
		"function/packed.rs",
	],
	removed: &[],
};
const REMEMBERED: Sources = Sources {
	added: &["tools/project/src/workflow/remembered.rs"],
	removed: &[],
};
const COLLECTIONS: Sources = {
	Sources {
		added: &[
			"execution/heap/collections.rs",
			"execution/heap/collections/cursor.rs",
			"execution/lower/collections.rs",
			"function/collections.rs",
		],
		removed: &[],
	}
};
const LIBRARY_METHODS: Sources = Sources {
	added: &["function/library.rs"],
	removed: &[],
};
const HELD_FUTURES: Sources = Sources {
	added: &[
		"execution/execute/waits.rs",
		"execution/heap/streams.rs",
		"execution/heap/waits.rs",
	],
	removed: &["execution/code/ready_select.rs"],
};
const SESSION_MODULES: Sources = Sources {
	added: &["src/session/modules.rs"],
	removed: &[],
};
const HELD_ITERATORS: Sources = Sources {
	added: &[
		"execution/heap/held.rs",
		"execution/lower/held.rs",
		"function/held.rs",
	],
	removed: &["execution/lower/adapter_escape.rs"],
};
const BYTE_PROOFS: Sources = Sources {
	added: &[],
	removed: &[
		"execution/frontend/byte_returns.rs",
		"execution/lower/literal_bytes.rs",
	],
};

impl Sources {
	fn path(core: &str, leaf: &str) -> String {
		match leaf.strip_prefix("execution/") {
			Some(leaf) => core_path(core, leaf),
			None if leaf.starts_with("src/") || leaf.starts_with("tools/") => leaf.to_owned(),
			None => format!("{}/{leaf}", crate::module_paths::REPO),
		}
	}

	/// Whether the source is older than the record. A mix is refused.
	fn prior(&self, source: &Path, core: &str) -> Result<bool> {
		let all = |leaves: &[&str], kind: Option<bool>| -> Result<bool> {
			for leaf in leaves {
				let found = crate::module_paths::disk(source, &Self::path(core, leaf))
					.map_err(anyhow::Error::msg)?;
				if found != kind {
					return Ok(false);
				}
			}
			Ok(true)
		};
		if all(self.added, None)? && all(self.removed, Some(false))? {
			return Ok(true);
		}
		ensure!(
			all(self.added, Some(false))? && all(self.removed, None)?,
			"mixed source layout"
		);
		Ok(false)
	}

	fn undo(&self, data: &[u8], core: &str) -> Result<Vec<u8>> {
		let row = |leaf: &&str| {
			// the installed image does not hold the project tool
			let roles = if leaf.starts_with("tools/") {
				"R"
			} else {
				"RE"
			};
			format!("{roles}\tsource\t100644\t{}\n", Self::path(core, leaf))
		};
		let mut manifest = String::from_utf8(data.to_vec())?;
		for row in self.added.iter().map(row) {
			ensure!(manifest.matches(&row).count() == 1, "missing source row");
			manifest = manifest.replace(&row, "");
		}
		manifest.extend(self.removed.iter().map(row));
		undo_files(manifest.as_bytes(), &[])
	}
}

// Both names must be checked, including links at an otherwise absent path.
fn uses_prior_name(source: &Path, prior: &str, current: &str) -> Result<bool> {
	let kind = |p| crate::module_paths::disk(source, p).map_err(anyhow::Error::msg);
	match (kind(prior)?, kind(current)?) {
		(Some(false), None) => Ok(true),
		(None, Some(false)) => Ok(false),
		_ => bail!("invalid export path pair"),
	}
}

// inputs::load has already checked the submitted manifest in its own path order.
fn approve_roles(source: &Path, submitted: &[u8]) -> Result<ExportLayout> {
	use crate::module_paths::{Layout, REPO, rows};
	let core = Layout::read(source, REPO)
		.map_err(anyhow::Error::msg)?
		.roots[0];
	let map = rows().map_err(anyhow::Error::msg)?;
	let mut expected = include_bytes!("../../identity/inputs.tsv").to_vec();
	let mut layout = ExportLayout::CURRENT;
	for (index, step) in STEPS.into_iter().enumerate() {
		let prior = match step {
			Step::Sources(sources) => sources.prior(source, core)?,
			Step::Builtin => uses_prior_name(source, IMAGE_BEFORE, IMAGE_AFTER)?,
			Step::CatalogAndWording => {
				let prior = uses_prior_name(source, PROJECT_BEFORE, PROJECT_AFTER)?;
				ensure!(
					prior
						== uses_prior_name(
							source,
							&core_path(core, WORDING_BEFORE),
							&core_path(core, WORDING_AFTER)
						)?,
					"mixed export paths"
				);
				prior
			}
			Step::ModuleRoots => core == map[0][0],
		};
		if !prior {
			continue;
		}
		ensure!(layout.undone == index, "out-of-order export layout");
		expected = match step {
			Step::Sources(sources) => sources.undo(&expected, map[0][1])?,
			Step::Builtin => undo_files(&expected, &[(IMAGE_AFTER, IMAGE_BEFORE)])?,
			Step::CatalogAndWording => undo_files(
				&expected,
				&[
					(PROJECT_AFTER, PROJECT_BEFORE),
					(
						&core_path(map[0][1], WORDING_AFTER),
						&core_path(map[0][1], WORDING_BEFORE),
					),
				],
			)?,
			Step::ModuleRoots => project_paths(&expected, map.map(|[a, b]| [b, a]))?,
		};
		layout.undone += 1;
	}
	ensure!(submitted == expected, "unapproved roles");
	Ok(layout)
}

// Change only the typed component immediately below the crate source.
// Sorting is necessary because the renamed components cross other paths.
fn project_paths(data: &[u8], map: [[&str; 2]; 3]) -> Result<Vec<u8>> {
	use crate::module_paths::REPO;
	let prefix = format!("{REPO}/");
	let mut rows = BTreeMap::new();
	for line in std::str::from_utf8(data)?.lines() {
		let (fields, path) = line.rsplit_once('\t').context("missing path")?;
		let mut target = path.to_owned();
		if let Some(key) = path.strip_prefix(&prefix) {
			let (head, tail) = key.split_once('/').unwrap_or((key, ""));
			for (index, [from, to]) in map.iter().enumerate() {
				ensure!(head != *to, "mixed manifest");
				if head == *from {
					ensure!(
						if index == 2 {
							key == head
						} else {
							!tail.is_empty()
						},
						"wrong path kind"
					);
					target = format!("{prefix}{to}{}", &key[head.len()..]);
					break;
				}
			}
		}
		ensure!(
			rows.insert(target, fields).is_none(),
			"duplicate projected path"
		);
	}
	let mut out = Vec::new();
	for (path, fields) in rows {
		use std::io::Write;
		writeln!(out, "{fields}\t{path}")?;
	}
	Ok(out)
}

fn compile(
	repo: &Path,
	oid: &str,
	dest: &Path,
	source: &Path,
	target: &Path,
	archive: &Path,
) -> Result<()> {
	validate_profile(source)?;
	ensure!(
		source.is_absolute()
			&& source.canonicalize()? == source
			&& target.is_absolute()
			&& target.canonicalize()? == target
			&& !target.starts_with(source),
		"noncanonical source or target"
	);
	let reference = Private::create(dest)?;
	let independent = reference.0.join("canonical.tar");
	canonical_archive(repo, oid, &independent)?;
	same(&independent, archive)?;
	let clean = reference.0.join("canonical");
	extract(&independent, &clean)?;
	let expected = tree(&clean)?;
	ensure!(tree(source)? == expected, "source differs from export");
	let files = inputs::load(source, false).map_err(|s| match s.strip_prefix("schema: ") {
		Some(p) => anyhow::Error::new(Fault("preflight", "schema".into(), p.into())),
		None => anyhow::Error::msg(s),
	})?;
	let layout = approve_roles(source, &fs::read(source.join(inputs::MANIFEST))?)?;
	let settings = options(layout)?;
	let mut receipt = projection(&files, &settings)?;
	ensure!(
		git(repo)
			.args(["merge-base", "--is-ancestor", PLAN, oid])
			.status()?
			.success(),
		"unapproved export history"
	);
	receipt["provenance"] = archive::provenance(repo, oid, archive, source)?;
	check_tools(&receipt, &settings)?;
	let mut cmd = builtin_command(source);
	let status = cmd
		.env("CARGO_TARGET_DIR", target)
		.args([
			"engine/launcher/installed/build-export.sh",
			"cargo",
			&format!("+{}", inputs::PIN),
			"build",
			"--locked",
			"--release",
			"--bin",
			"rnx",
		])
		.status()?;
	ensure!(status.success(), "built-in CLI build failed");
	ensure!(tree(source)? == expected, "changed source during build");
	check_tools(&receipt, &options(layout)?)?;
	let mut checked = receipt["ids"].clone();
	checked["worker"] = json!(inputs::worker_id(&files));
	let (out, evidence) = coverage::audit(source, target, &files, &checked, layout)?;
	atomic_json(&dest.join("coverage.json"), &evidence)?;
	for (role, p) in [
		("installed", target.join("release/rnx")),
		("engine", out.join("libengine_image.so")),
		("helper", out.join("stock-file")),
	] {
		let path = dest.join(role);
		fs::copy(&p, &path)?;
		same(&p, &path)?;
		receipt["artifacts"][role] = record(&path)?;
	}
	probe(dest, &receipt)?;
	atomic_json(&dest.join("candidate-EXPORT.json"), &receipt)?;
	Ok(())
}
fn probe(dir: &Path, receipt: &Value) -> Result<()> {
	let exe = dir.join("installed");
	let ids = &receipt["ids"];
	let version = Command::new(&exe).arg("--version").output()?;
	ensure!(
		version.status.success()
			&& version.stdout
				== format!(
					"rnx 0.0.0\nrune 0.15.0 (runner={} engine={} source=verified-export)\n",
					text(&ids["runner"])?,
					text(&ids["engine"])?
				)
				.as_bytes(),
		"version differs"
	);
	let work = Private::create(dir)?;
	let src = work.0.join("probe.rn");
	fs::write(&src, "pub fn main(args) { 42 }\n")?;
	let run = Command::new(&exe)
		.args(["run", "--debug-engine"])
		.arg(src)
		.env("XDG_CACHE_HOME", &work.0)
		.env("GLIBC_TUNABLES", "glibc.rtld.nns=1")
		.output()?;
	ensure!(
		run.status.success()
			&& run.stdout == b"42\n"
			&& String::from_utf8_lossy(&run.stderr).contains("rnx: engine=execution"),
		"installed probe failed"
	);
	let generation = work.0.join("rnx-file-images").join(format!(
		"{}-{}",
		digest(&dir.join("engine"))?,
		digest(&dir.join("helper"))?
	));
	for name in ["engine", "helper"] {
		same(&generation.join(name), &dir.join(name))?;
	}
	Ok(())
}
fn cold(repo: &Path, oid: &str, dest: &Path) -> Result<()> {
	fs::create_dir(dest)?;
	let private = Private::create(dest)?;
	let tar = dest.join("candidate.tar");
	canonical_archive(repo, oid, &tar)?;
	let src = private.0.join("source");
	extract(&tar, &src)?;
	let target = private.0.join("target");
	fs::create_dir(&target)?;
	compile(repo, oid, dest, &src, &target, &tar)
}
fn verify_pair(submitted: &Path, rebuilt: &Path) -> Result<Value> {
	let path = submitted.join("candidate-EXPORT.json");
	let receipt = read(&path)?;
	let rebuilt_receipt = read(&rebuilt.join("candidate-EXPORT.json"))?;
	check_tools(&receipt, &rebuilt_receipt)?;
	ensure!(
		receipt == rebuilt_receipt,
		"receipt differs from reconstruction"
	);
	same(
		&submitted.join("candidate.tar"),
		&rebuilt.join("candidate.tar"),
	)?;
	for r in ROLES {
		same(&submitted.join(r), &rebuilt.join(r))?;
	}
	let coverage = read(&submitted.join("coverage.json"))?;
	let other = read(&rebuilt.join("coverage.json"))?;
	ensure!(
		coverage == other,
		"producer observations differ from reconstruction"
	);
	Ok(
		json!({"schema":"rnx-verification-v1","commit":receipt["provenance"]["commit"],"controller":digest(Path::new("/proc/self/exe"))?,"receipt":digest(&path)?,"recipe":pyjson::identity(&receipt["recipe"])?,"coverage":pyjson::identity(&coverage)?,"reconstructed":pyjson::identity(&other)?,"artifacts":receipt["artifacts"]}),
	)
}
fn verify(repo: &Path, oid: &str, dir: &Path) -> Result<Value> {
	let work = Private::create(&std::env::temp_dir())?;
	let rebuilt = work.0.join("reference");
	cold(repo, oid, &rebuilt)?;
	verify_pair(dir, &rebuilt)
}
pub fn run(args: &[OsString]) -> Result<i32> {
	let args = args
		.iter()
		.map(|x| x.to_str().context("expected UTF-8 argument"))
		.collect::<Result<Vec<_>>>()?;
	match args.as_slice() {
		["carry", repo, dir, policy] => {
			return carry::run(Path::new(repo), Path::new(dir), Path::new(policy));
		}
		["verify-build", repo, oid, row, result] => {
			let build: Value = serde_json::from_reader(fs::File::open(row)?)?;
			atomic_json(
				Path::new(result),
				&verify_build(Path::new(repo), oid, &build)?,
			)?;
		}
		["build", repo, oid, dest] => cold(Path::new(repo), oid, Path::new(dest))?,
		["verify", repo, oid, dir, result] => atomic_json(
			Path::new(result),
			&verify(Path::new(repo), oid, Path::new(dir))?,
		)?,
		["stage", repo, oid, dest, source, target, archive] => {
			let d = Path::new(dest);
			fs::create_dir(d)?;
			let tar = d.join("candidate.tar");
			fs::copy(archive, &tar)?;
			compile(
				Path::new(repo),
				oid,
				d,
				Path::new(source),
				Path::new(target),
				&tar,
			)?;
		}
		_ => bail!("export build REPO OID NEW-DIR | verify REPO OID DIR RESULT"),
	}
	Ok(0)
}

#[doc(hidden)]
pub fn exercise(action: &str, repo: &Path, id: &str, out: &Path) -> Result<i32> {
	if action == "verify" {
		atomic_json(&out.join("verification.json"), &verify(repo, id, out)?)?;
		return Ok(0);
	}
	if let Err(e) = cold(repo, id, out) {
		if let Some(Fault(stage, role, path)) = e.downcast_ref::<Fault>() {
			atomic_json(
				&out.join("fault.json"),
				&json!({"status":"REFUSE","stage":stage,"role":role,"path":path}),
			)?;
			return Ok(1);
		}
		return Err(e);
	}
	Ok(0)
}

#[doc(hidden)]
pub fn fixture(action: &str, dir: &Path, args: &[String]) -> Result<i32> {
	let source = dir.join("source");
	let opts = dir.join("options.json");
	match action {
		"inputs" => {
			fs::create_dir(dir)?;
			let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
			for p in include_str!("../../identity/inputs.tsv")
				.lines()
				.map(|l| l.split('\t').next_back().unwrap())
				.chain([inputs::MANIFEST, "rune/README.md", "tools/final/src/main.rs", "plans/impl/0451_exact_length_array_iterators_sum_the_elements_a_comparison_keeps_in_source_positions_on_several_cores.md"])
			{
				let dst = source.join(p);
				fs::create_dir_all(dst.parent().unwrap())?;
				fs::copy(root.join(p), dst)?;
			}
			atomic_json(&opts, &options(ExportLayout::CURRENT)?)?;
		}
		"project" => {
			let f = inputs::load(&source, false).map_err(anyhow::Error::msg)?;
			println!("{}", projection(&f, &read(&opts)?)?);
		}
		"check-tools" => {
			if let Err(e) = check_tools(&read(&opts)?, &options(ExportLayout::CURRENT)?) {
				println!("{e}");
				return Ok(1);
			}
		}
		"pair" => carry::fixture_pair(dir, &args[0])?,
		"carry" => return carry::fixture_decision(dir, &args[0]),
		_ => bail!("unknown test command"),
	}
	Ok(0)
}

pub(crate) const BINDINGS: [&str; 6] = [
	"candidate.tar",
	"candidate-EXPORT.json",
	"coverage.json",
	"installed",
	"engine",
	"helper",
];

pub(crate) fn check_bindings(build: &Value) -> Result<&Path> {
	let rows = &build["export"];
	ensure!(
		rows.as_object().context("missing export bindings")?.len() == BINDINGS.len(),
		"unknown export binding"
	);
	let dir = Path::new(text(&rows["candidate.tar"]["path"])?)
		.parent()
		.context("missing export location")?;
	ensure!(
		dir.is_absolute() && dir.canonicalize()? == dir,
		"export location is not canonical"
	);
	for name in BINDINGS {
		let p = dir.join(name);
		ensure!(
			Path::new(text(&rows[name]["path"])?) == p
				&& record(&p)?["sha256"] == rows[name]["sha256"],
			"changed export {name}"
		);
	}
	ensure!(
		rows["candidate.tar"]["sha256"] == build["archive_sha256"],
		"changed archive"
	);
	for (name, field, role) in [
		("installed", "installed_binary", "installed"),
		("engine", "engine_binary", "engine"),
		("helper", "binary", "runner"),
	] {
		ensure!(
			rows[name]["sha256"] == build["measured"][role]["sha256"],
			"changed measured digest"
		);
		same(&dir.join(name), Path::new(text(&build[field])?))?;
	}
	Ok(dir)
}

pub(crate) fn verify_build(repo: &Path, oid: &str, build: &Value) -> Result<Value> {
	ensure!(build["source_commit"] == oid, "wrong build source");
	let dir = check_bindings(build)?;
	let receipt = read(&dir.join("candidate-EXPORT.json"))?;
	ensure!(
		receipt["provenance"]["commit"] == oid,
		"wrong candidate receipt"
	);
	for role in ROLES {
		ensure!(
			receipt["artifacts"][role] == record(&dir.join(role))?,
			"wrong artifact"
		);
	}
	let result = verify(repo, oid, dir)?;
	check_bindings(build)?;
	Ok(result)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn manifest_approval_follows_export_layout() -> Result<()> {
		use crate::module_paths::{REPO, rows};
		let map = rows().map_err(anyhow::Error::msg)?;
		let newest = include_str!("../../identity/inputs.tsv");
		let constants_bytes = CSV.undo(newest.as_bytes(), map[0][1])?;
		let constants_layout = std::str::from_utf8(&constants_bytes)?;
		let bridge_bytes = CONSTANTS.undo(&constants_bytes, map[0][1])?;
		let bridge_layout = std::str::from_utf8(&bridge_bytes)?;
		let scripts_bytes = HOST_BRIDGE.undo(&bridge_bytes, map[0][1])?;
		let scripts_layout = std::str::from_utf8(&scripts_bytes)?;
		let packed_bytes = SCRIPTS.undo(&scripts_bytes, map[0][1])?;
		let packed_layout = std::str::from_utf8(&packed_bytes)?;
		let prior_bytes = PACKED_VALUES.undo(&packed_bytes, map[0][1])?;
		let prior = std::str::from_utf8(&prior_bytes)?;
		let collected_bytes = REMEMBERED.undo(&prior_bytes, map[0][1])?;
		let collected = std::str::from_utf8(&collected_bytes)?;
		let library_bytes = COLLECTIONS.undo(&collected_bytes, map[0][1])?;
		let methods = std::str::from_utf8(&library_bytes)?;
		let futures_bytes = LIBRARY_METHODS.undo(&library_bytes, map[0][1])?;
		let futures = std::str::from_utf8(&futures_bytes)?;
		let modular_bytes = HELD_FUTURES.undo(futures.as_bytes(), map[0][1])?;
		let modular = std::str::from_utf8(&modular_bytes)?;
		let embedded_bytes = SESSION_MODULES.undo(modular.as_bytes(), map[0][1])?;
		let embedded = std::str::from_utf8(&embedded_bytes)?;
		let published_bytes = HELD_ITERATORS.undo(embedded.as_bytes(), map[0][1])?;
		let published = std::str::from_utf8(&published_bytes)?;
		let previous_bytes = BYTE_PROOFS.undo(&published_bytes, map[0][1])?;
		let previous = std::str::from_utf8(&previous_bytes)?;
		let base_bytes = undo_files(&previous_bytes, &[(IMAGE_AFTER, IMAGE_BEFORE)])?;
		let base = std::str::from_utf8(&base_bytes)?;
		let prior_path = core_path(map[0][1], WORDING_BEFORE);
		let current_path = core_path(map[0][1], WORDING_AFTER);
		let pair = [
			(PROJECT_AFTER, PROJECT_BEFORE),
			(current_path.as_str(), prior_path.as_str()),
		];
		let middle_bytes = undo_files(&base_bytes, &pair)?;
		let middle = std::str::from_utf8(&middle_bytes)?;
		let inverse = project_paths(&middle_bytes, map.map(|[a, b]| [b, a]))?;
		let original = std::str::from_utf8(&inverse)?;
		let root = Private::create(&std::env::temp_dir())?;
		let src = root.0.join(REPO);
		fs::create_dir_all(&src)?;
		let approve = |text: &str| approve_roles(&root.0, text.as_bytes());
		let only = |expected: &str| -> Result<()> {
			let layout = approve(expected)?;
			let layouts = [
				newest,
				constants_layout,
				bridge_layout,
				scripts_layout,
				packed_layout,
				prior,
				collected,
				methods,
				futures,
				modular,
				embedded,
				published,
				previous,
				base,
				middle,
				original,
			];
			for (depth, other) in layouts.into_iter().enumerate() {
				if other == expected {
					assert_eq!(layout.undone, depth);
				} else {
					assert!(approve(other).is_err());
				}
			}
			let (image, wrong_image, watcher, wrong_watcher, runner, wrong_runner) = if [
				newest,
				constants_layout,
				bridge_layout,
				scripts_layout,
				packed_layout,
				prior,
				collected,
				methods,
				futures,
				modular,
				embedded,
				published,
				previous,
			]
			.contains(&expected)
			{
				(
					IMAGE_AFTER,
					IMAGE_BEFORE,
					WATCHER_AFTER,
					WATCHER_BEFORE,
					FEATURES_AFTER,
					FEATURES_BEFORE,
				)
			} else {
				(
					IMAGE_BEFORE,
					IMAGE_AFTER,
					WATCHER_BEFORE,
					WATCHER_AFTER,
					FEATURES_BEFORE,
					FEATURES_AFTER,
				)
			};
			let reads = |path: &str| BTreeMap::from([('E', BTreeSet::from([path.to_owned()]))]);
			coverage::check_image_read(layout, &reads(image))?;
			assert!(coverage::check_image_read(layout, &reads(wrong_image)).is_err());
			assert!(coverage::check_image_read(layout, &BTreeMap::new()).is_err());
			for (role, count) in [('E', 12), ('R', 13)] {
				let mut units: BTreeSet<_> = inputs::features(role).into_iter().collect();
				if role == 'R' {
					assert!(units.remove(FEATURES_AFTER));
					units.insert(runner.to_owned());
				}
				coverage::check_features(layout, role, count, &units)?;
				assert!(coverage::check_features(layout, role, count - 1, &units).is_err());
				if role == 'R' {
					units.remove(runner);
					units.insert(wrong_runner.to_owned());
					assert!(coverage::check_features(layout, role, count, &units).is_err());
				}
			}
			coverage::check_watcher(layout, &format!("cargo:rerun-if-changed=test\n{watcher}\n"))?;
			for bad in [
				String::new(),
				wrong_watcher.into(),
				format!("{watcher}\n{watcher}"),
				"cargo:rerun-if-env-changed=OTHER".into(),
				format!("{watcher}\n{wrong_watcher}"),
				format!("{watcher}\ncargo::rerun-if-env-changed=OTHER"),
			] {
				assert!(coverage::check_watcher(layout, &bad).is_err());
			}
			Ok(())
		};
		let image_before = root.0.join(IMAGE_BEFORE);
		let image_after = root.0.join(IMAGE_AFTER);
		fs::create_dir_all(image_before.parent().unwrap())?;
		fs::write(&image_before, [])?;
		// Out-of-order checkouts must fail even with their own matching manifest.
		let out_of_order = |bytes: &[u8]| {
			let err = approve_roles(&root.0, bytes).err().unwrap();
			assert_eq!(err.to_string(), "out-of-order export layout");
		};
		let project = root.0.join(PROJECT_BEFORE);
		let catalog = root.0.join(PROJECT_AFTER);
		fs::create_dir_all(project.parent().unwrap())?;
		fs::write(&project, [])?;
		let first = src.join(map[0][0]);
		let swap = |text: &str| {
			let mut lines: Vec<_> = text.split_inclusive('\n').collect();
			lines.swap(0, 1);
			lines.concat()
		};
		for [a, _] in &map[..2] {
			fs::create_dir(src.join(a))?;
		}
		// Below the execution directory, whatever its name.
		let below = |sources: &Sources| {
			let leaves = sources.removed.iter();
			leaves
				.map(|leaf| leaf.strip_prefix("execution/").unwrap())
				.collect::<Vec<_>>()
		};
		let proofs = below(&BYTE_PROOFS);
		let escape = below(&HELD_ITERATORS)[0];
		let select = below(&HELD_FUTURES)[0];
		let constants = below(&CONSTANTS);
		for leaf in proofs.iter().chain([&escape, &select]).chain(&constants) {
			let path = first.join(leaf);
			fs::create_dir_all(path.parent().unwrap())?;
			fs::write(path, [])?;
		}
		fs::write(first.join(WORDING_BEFORE), [])?;
		let leaf = src.join(map[2][0]);
		assert!(approve(original).is_err());
		fs::create_dir(&leaf)?;
		assert!(approve(original).is_err());
		fs::remove_dir(&leaf)?;
		fs::write(&leaf, [])?;
		only(original)?;
		// The earliest roots cannot be combined with the current pair.
		fs::rename(&project, &catalog)?;
		fs::rename(first.join(WORDING_BEFORE), first.join(WORDING_AFTER))?;
		let impossible = project_paths(base.as_bytes(), map.map(|[a, b]| [b, a]))?;
		out_of_order(&impossible);
		assert!(approve(embedded).is_err());
		fs::rename(&image_before, &image_after)?;
		out_of_order(&project_paths(&previous_bytes, map.map(|[a, b]| [b, a]))?);
		fs::rename(first.join(WORDING_AFTER), first.join(WORDING_BEFORE))?;
		fs::rename(&catalog, &project)?;
		let newer_image = undo_files(&previous_bytes, &pair)?;
		out_of_order(&project_paths(&newer_image, map.map(|[a, b]| [b, a]))?);
		fs::rename(&image_after, &image_before)?;
		only(original)?;
		assert!(approve(embedded).is_err());
		for (a, b) in [
			("Cargo.lock", "Cargo.lockX"),
			("REH\t", "RE\t"),
			("\trecipe\t", "\tsource\t"),
			("100644", "100755"),
		] {
			let changed = original.replacen(a, b, 1);
			assert_ne!(changed, original);
			assert!(approve(&changed).is_err());
		}
		assert!(approve(original.split_once('\n').unwrap().1).is_err());
		assert!(approve(&format!("{original}R\tsource\t100644\tzzzz.rs\n")).is_err());
		assert!(approve(&format!("{original}{original}")).is_err());
		let sibling = format!("R\tsource\t100644\t{REPO}/{}_extra/mod.rs\n", map[0][0]);
		assert_eq!(project_paths(sibling.as_bytes(), map)?, sibling.as_bytes());
		let mut collision = map;
		collision[1][1] = collision[0][1];
		let collision_input = format!(
			"R\tsource\t100644\t{REPO}/{}/mod.rs\nR\tsource\t100644\t{REPO}/{}/mod.rs\n",
			map[0][0], map[1][0]
		);
		assert_eq!(
			project_paths(collision_input.as_bytes(), collision)
				.unwrap_err()
				.to_string(),
			"duplicate projected path"
		);

		// The schema must refuse a shuffled input even when projecting
		// it would produce the approved bytes.
		let manifest = root.0.join(inputs::MANIFEST);
		fs::create_dir_all(manifest.parent().unwrap())?;
		fs::write(root.0.join("Cargo.toml"), [])?;
		let shuffled = swap(original);
		assert_eq!(project_paths(shuffled.as_bytes(), map)?, middle.as_bytes());
		fs::write(&manifest, shuffled)?;
		assert!(
			inputs::load(&root.0, false)
				.err()
				.unwrap()
				.starts_with("schema: ")
		);
		fs::write(&manifest, original.trim_end())?;
		assert_eq!(
			inputs::load(&root.0, false).err().unwrap(),
			"invalid manifest terminator"
		);

		let core = src.join(map[0][1]);
		fs::create_dir(&core)?;
		let generic = core.join(WORDING_BEFORE);
		let wording = core.join(WORDING_AFTER);
		fs::write(&generic, [])?;
		assert!(approve(original).is_err());
		fs::remove_file(first.join(WORDING_BEFORE))?;
		for leaf in proofs.iter().chain([&select]) {
			let dir = Path::new(leaf).parent().unwrap();
			fs::rename(first.join(dir), core.join(dir))?;
		}
		for leaf in &constants {
			fs::rename(first.join(leaf), core.join(leaf))?;
		}
		fs::remove_dir(&first)?;
		assert!(approve(original).is_err());
		for [a, b] in &map[1..] {
			fs::rename(src.join(a), src.join(b))?;
		}
		only(middle)?;
		use std::os::unix::fs::symlink;
		fs::rename(&image_before, &image_after)?;
		out_of_order(&newer_image);
		fs::rename(&image_after, &image_before)?;
		for (to, from) in pair {
			// Give each partial move a correctly sorted manifest of its own.
			let partial = middle.replace(from, to);
			let mut lines: Vec<_> = partial.lines().collect();
			lines.sort_by_key(|line| line.rsplit_once('\t').unwrap().1);
			let partial = lines.join("\n") + "\n";
			assert_ne!(partial, middle);
			assert_ne!(partial, embedded);
			assert!(approve(&partial).is_err());
			let a = root.0.join(from);
			let b = root.0.join(to);
			fs::rename(&a, &b)?;
			for text in [middle, base, previous, embedded, &partial] {
				assert!(approve(text).is_err());
			}
			fs::rename(&b, &a)?;
			only(middle)?;
			fs::write(&b, [])?;
			assert!(approve(middle).is_err());
			fs::remove_file(&b)?;
			only(middle)?;
			symlink("missing-target", &b)?;
			assert!(approve(middle).is_err());
			fs::remove_file(&b)?;
			only(middle)?;
			fs::remove_file(&a)?;
			assert!(approve(middle).is_err());
			fs::create_dir(&a)?;
			assert!(approve(middle).is_err());
			fs::remove_dir(&a)?;
			symlink(root.0.join("Cargo.toml"), &a)?;
			assert!(approve(middle).is_err());
			fs::remove_file(&a)?;
			fs::write(&a, [])?;
			only(middle)?;
			assert!(approve(&middle.replace(from, &format!("{from}x"))).is_err());
		}
		let dir = project.parent().unwrap();
		let saved = dir.with_file_name("saved");
		fs::rename(dir, &saved)?;
		symlink(&saved, dir)?;
		assert!(approve(middle).is_err());
		fs::remove_file(dir)?;
		fs::rename(saved, dir)?;
		only(middle)?;
		fs::rename(&generic, &wording)?;
		fs::rename(&project, &catalog)?;
		only(base)?;
		for leaf in &proofs {
			fs::remove_file(core.join(leaf))?;
		}
		out_of_order(&undo_files(
			&published_bytes,
			&[(IMAGE_AFTER, IMAGE_BEFORE)],
		)?);
		for leaf in &proofs {
			fs::write(core.join(leaf), [])?;
		}
		assert!(undo_files(&middle_bytes, &pair).is_err());
		assert!(undo_files(format!("{base}{base}").as_bytes(), &pair).is_err());
		assert!(
			undo_files(
				format!("{base}R\tsource\t100644\t{PROJECT_BEFORE}\n").as_bytes(),
				&pair
			)
			.is_err()
		);
		fs::write(&image_after, [])?;
		assert!(approve(base).is_err());
		assert!(approve(embedded).is_err());
		fs::remove_file(&image_before)?;
		only(previous)?;
		assert!(BYTE_PROOFS.undo(&previous_bytes, map[0][1]).is_err());
		assert!(approve(&swap(previous)).is_err());
		assert!(approve(&format!("{previous}R\tsource\t100644\tzzzz.rs\n")).is_err());
		for leaf in &proofs {
			let path = core.join(leaf);
			let row = format!("RE\tsource\t100644\t{}\n", core_path(map[0][1], leaf));
			assert!(previous.contains(&row));
			for replacement in [
				String::new(),
				row.repeat(2),
				row.replace("RE\t", "R\t"),
				row.replace("100644", "100755"),
			] {
				assert!(approve(&previous.replace(&row, &replacement)).is_err());
			}
			let mixed = || {
				assert!(approve(previous).is_err());
				assert!(approve(embedded).is_err());
				assert!(approve(&previous.replace(&row, "")).is_err());
			};
			fs::remove_file(&path)?;
			mixed();
			symlink(root.0.join("Cargo.toml"), &path)?;
			mixed();
			fs::remove_file(&path)?;
			fs::create_dir(&path)?;
			mixed();
			fs::remove_dir(&path)?;
			fs::write(&path, [])?;
		}
		only(previous)?;
		for leaf in &proofs {
			fs::remove_file(core.join(leaf))?;
		}
		only(published)?;
		assert!(HELD_ITERATORS.undo(&published_bytes, map[0][1]).is_err());
		let added: Vec<_> = HELD_ITERATORS
			.added
			.iter()
			.map(|leaf| root.0.join(Sources::path(map[0][1], leaf)))
			.collect();
		for path in &added {
			fs::create_dir_all(path.parent().unwrap())?;
			fs::write(path, [])?;
			assert!(approve(published).is_err());
			assert!(approve(embedded).is_err());
		}
		fs::remove_file(core.join(escape))?;
		only(embedded)?;
		for path in &added {
			fs::remove_file(path)?;
			assert!(approve(published).is_err());
			assert!(approve(embedded).is_err());
			fs::write(path, [])?;
		}
		only(embedded)?;
		let modules = root.0.join(SESSION_MODULES.added[0]);
		fs::create_dir_all(modules.parent().unwrap())?;
		fs::write(&modules, [])?;
		only(modular)?;
		assert!(HELD_FUTURES.undo(&modular_bytes, map[0][1]).is_err());
		let waits: Vec<_> = HELD_FUTURES
			.added
			.iter()
			.map(|leaf| root.0.join(Sources::path(map[0][1], leaf)))
			.collect();
		for path in &waits {
			fs::create_dir_all(path.parent().unwrap())?;
			fs::write(path, [])?;
			assert!(approve(modular).is_err());
			assert!(approve(futures).is_err());
		}
		fs::remove_file(core.join(select))?;
		only(futures)?;
		for path in &waits {
			fs::remove_file(path)?;
			assert!(approve(modular).is_err());
			assert!(approve(futures).is_err());
			fs::write(path, [])?;
		}
		only(futures)?;
		assert!(LIBRARY_METHODS.undo(&futures_bytes, map[0][1]).is_err());
		let library = root
			.0
			.join(Sources::path(map[0][1], LIBRARY_METHODS.added[0]));
		fs::create_dir_all(library.parent().unwrap())?;
		fs::write(&library, [])?;
		assert!(approve(futures).is_err());
		only(methods)?;
		let mut collections = Vec::new();
		for leaf in COLLECTIONS.added {
			let path = root.0.join(Sources::path(map[0][1], leaf));
			fs::create_dir_all(path.parent().unwrap())?;
			fs::write(&path, [])?;
			collections.push(path);
			assert!(approve(methods).is_err());
		}
		only(collected)?;
		for path in &collections {
			fs::remove_file(path)?;
			assert!(approve(collected).is_err());
			fs::write(path, [])?;
		}
		let remembered = root.0.join(REMEMBERED.added[0]);
		fs::create_dir_all(remembered.parent().unwrap())?;
		fs::write(&remembered, [])?;
		assert!(approve(collected).is_err());
		only(prior)?;
		let add_sources = |sources: &Sources, before: &str, after: &str| -> Result<Vec<PathBuf>> {
			let mut paths = Vec::new();
			for leaf in sources.added {
				let path = root.0.join(Sources::path(map[0][1], leaf));
				fs::create_dir_all(path.parent().unwrap())?;
				fs::write(&path, [])?;
				paths.push(path);
				assert!(approve(before).is_err());
			}
			only(after)?;
			for path in &paths {
				fs::remove_file(path)?;
				assert!(approve(after).is_err());
				fs::write(path, [])?;
			}
			Ok(paths)
		};
		let packed = add_sources(&PACKED_VALUES, prior, packed_layout)?;
		let scripts = add_sources(&SCRIPTS, packed_layout, scripts_layout)?;
		let bridge = add_sources(&HOST_BRIDGE, scripts_layout, bridge_layout)?;
		// A record that replaces files: every mix of the two is refused.
		let mixed = || approve(bridge_layout).is_err() && approve(constants_layout).is_err();
		let mut programs = Vec::new();
		for leaf in CONSTANTS.added {
			let path = root.0.join(Sources::path(map[0][1], leaf));
			fs::create_dir_all(path.parent().unwrap())?;
			fs::write(&path, [])?;
			programs.push(path);
			assert!(mixed());
		}
		for leaf in &constants {
			assert!(mixed());
			fs::remove_file(core.join(leaf))?;
		}
		only(constants_layout)?;
		let csv = add_sources(&CSV, constants_layout, newest)?;
		csv.iter().try_for_each(fs::remove_file)?;
		only(constants_layout)?;
		for path in &programs {
			fs::remove_file(path)?;
			assert!(mixed());
			fs::write(path, [])?;
		}
		for leaf in &constants {
			fs::write(core.join(leaf), [])?;
			assert!(mixed());
		}
		programs.iter().try_for_each(fs::remove_file)?;
		only(bridge_layout)?;
		bridge.iter().try_for_each(fs::remove_file)?;
		only(scripts_layout)?;
		scripts.iter().try_for_each(fs::remove_file)?;
		only(packed_layout)?;
		packed.iter().try_for_each(fs::remove_file)?;
		only(prior)?;
		fs::remove_file(&remembered)?;
		only(collected)?;
		collections.iter().try_for_each(fs::remove_file)?;
		only(methods)?;
		fs::remove_file(&library)?;
		only(futures)?;
		waits.iter().try_for_each(fs::remove_file)?;
		fs::write(core.join(select), [])?;
		only(modular)?;
		fs::remove_file(&modules)?;
		only(embedded)?;
		symlink("missing-target", &image_before)?;
		assert!(approve(embedded).is_err());
		fs::remove_file(&image_before)?;
		fs::remove_file(&image_after)?;
		assert!(approve(embedded).is_err());
		fs::create_dir(&image_after)?;
		assert!(approve(embedded).is_err());
		fs::remove_dir(&image_after)?;
		symlink(root.0.join("Cargo.toml"), &image_after)?;
		assert!(approve(embedded).is_err());
		fs::remove_file(&image_after)?;
		fs::write(&image_after, [])?;
		only(embedded)?;
		assert!(approve(&embedded.replace(IMAGE_AFTER, &format!("{IMAGE_AFTER}x"))).is_err());
		assert!(approve(embedded.trim_end()).is_err());
		assert!(approve(&swap(embedded)).is_err());
		fs::create_dir_all(root.0.join(crate::module_paths::EXPORT))?;
		assert!(approve(embedded).is_err());
		Ok(())
	}

	#[test]
	fn digest_is_sha256_including_partial_blocks() {
		for (message, expected) in [
			(
				&b""[..],
				"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
			),
			(
				b"abc",
				"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
			),
			(
				b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
				"248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
			),
			(
				&vec![b'a'; 1_000_000],
				"cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
			),
		] {
			assert_eq!(inputs::sha(message), expected);
		}
		for n in [55, 56, 63, 64, 65, 119, 120] {
			let msg = vec![0x81; n];
			for i in 0..=n {
				let mut digest = inputs::sha256::Hash::new();
				digest.update(&msg[..i]);
				digest.update(&msg[i..]);
				assert_eq!(digest.finish(), hash(&msg));
			}
		}
	}
}
