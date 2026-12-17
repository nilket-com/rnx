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
fn options() -> Result<Value> {
	Ok(
		json!({"fields":inputs::stock().map_err(anyhow::Error::msg)?,"features":{"R":inputs::features('R'),"E":inputs::features('E'),"H":inputs::features('H')},"provenance":{"tools":tools()?}}),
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
fn stock_command(source: &Path) -> Command {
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
// The same controller builds both sides of the move. The submitted
// manifest has already passed inputs::load in its own strict path order.
fn approve_roles(source: &Path, submitted: &[u8]) -> Result<()> {
	use crate::module_paths::{REPO, disk, resolve, rows};
	let layout = resolve(REPO, |path| disk(source, path)).map_err(anyhow::Error::msg)?;
	let map = rows().map_err(anyhow::Error::msg)?;
	let embedded = include_bytes!("../../identity/inputs.tsv");
	if layout.roots == map.map(|row| row[1]) {
		ensure!(submitted == embedded, "unapproved roles");
	} else {
		ensure!(
			project_paths(submitted, map)? == embedded,
			"unapproved roles"
		);
	}
	Ok(())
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
	approve_roles(source, &fs::read(source.join(inputs::MANIFEST))?)?;
	let settings = options()?;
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
	let mut cmd = stock_command(source);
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
	ensure!(status.success(), "stock build failed");
	ensure!(tree(source)? == expected, "changed source during build");
	check_tools(&receipt, &options()?)?;
	let mut checked = receipt["ids"].clone();
	checked["worker"] = json!(inputs::worker_id(&files));
	let (out, evidence) = coverage::audit(source, target, &files, &checked)?;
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
			atomic_json(&opts, &options()?)?;
		}
		"project" => {
			let f = inputs::load(&source, false).map_err(anyhow::Error::msg)?;
			println!("{}", projection(&f, &read(&opts)?)?);
		}
		"check-tools" => {
			if let Err(e) = check_tools(&read(&opts)?, &options()?) {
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
		let embedded = include_str!("../../identity/inputs.tsv");
		let inverse = project_paths(embedded.as_bytes(), map.map(|[a, b]| [b, a]))?;
		let original = std::str::from_utf8(&inverse)?;
		let root = Private::create(&std::env::temp_dir())?;
		let src = root.0.join(REPO);
		fs::create_dir_all(&src)?;
		let approve = |text: &str| approve_roles(&root.0, text.as_bytes());
		let swap = |text: &str| {
			let mut lines: Vec<_> = text.split_inclusive('\n').collect();
			lines.swap(0, 1);
			lines.concat()
		};
		for [a, _] in &map[..2] {
			fs::create_dir(src.join(a))?;
		}
		let leaf = src.join(map[2][0]);
		assert!(approve(original).is_err());
		fs::create_dir(&leaf)?;
		assert!(approve(original).is_err());
		fs::remove_dir(&leaf)?;
		fs::write(&leaf, [])?;
		approve(original)?;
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
		let pair = format!(
			"R\tsource\t100644\t{REPO}/{}/mod.rs\nR\tsource\t100644\t{REPO}/{}/mod.rs\n",
			map[0][0], map[1][0]
		);
		assert_eq!(
			project_paths(pair.as_bytes(), collision)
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
		assert_eq!(
			project_paths(shuffled.as_bytes(), map)?,
			embedded.as_bytes()
		);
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

		fs::create_dir(src.join(map[0][1]))?;
		assert!(approve(original).is_err());
		fs::remove_dir(src.join(map[0][0]))?;
		assert!(approve(original).is_err());
		for [a, b] in &map[1..] {
			fs::rename(src.join(a), src.join(b))?;
		}
		approve(embedded)?;
		assert!(approve(original).is_err());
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
