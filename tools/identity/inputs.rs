//! The controller and both build scripts use this parser and framing.
//! A manifest is a declaration. Observations never add entries to it.
#[path = "sha256.rs"]
pub mod sha256;
use std::{collections::BTreeMap, fs, path::Path, process::Command};
pub const MANIFEST: &str = "tools/identity/inputs.tsv";
pub const IDENTITY: &str = "tools/build_identity.rs";
pub const TRIPLE: &str = "x86_64-unknown-linux-gnu";
pub const PIN: &str = "1.100.1";
pub const ARCHIVE_LITERAL: &str = concat!("$For", "mat:%H %T$");
pub type Fields = BTreeMap<String, String>;
pub type Rules = BTreeMap<&'static str, Vec<&'static str>>;
type Result<T> = std::result::Result<T, String>;

pub struct File {
	pub roles: String,
	pub kind: String,
	pub path: String,
	pub mode: String,
	pub data: Vec<u8>,
}
fn read(root: &Path, path: &str, mode: &str) -> Result<Vec<u8>> {
	let mut p = root.to_owned();
	for part in path.split('/') {
		if part == "."
			|| part == ".."
			|| part.is_empty()
			|| !part.bytes().all(|c| c.is_ascii_graphic() && c != b'\\')
		{
			return Err(format!("schema: {path}"));
		}
		p.push(part);
		let m = p.symlink_metadata().map_err(|e| format!("{path}: {e}"))?;
		if m.is_symlink() {
			return Err(format!("link: {path}"));
		}
	}
	let m = p.metadata().map_err(|e| e.to_string())?;
	if !m.is_file() || !matches!(mode, "100644" | "100755") {
		return Err(format!("mode: {path}"));
	}
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		if (m.permissions().mode() & 0o111 != 0) != (mode == "100755") {
			return Err(format!("mode: {path}"));
		}
	}
	fs::read(p).map_err(|e| e.to_string())
}

pub fn canonical(bytes: &[u8]) -> Result<Vec<u8>> {
	const PREFIX: &str = "const ARCHIVE: &str = \"";
	let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
	let mut declarations = text
		.lines()
		.filter(|l| l.trim_start().starts_with("const ARCHIVE:"));
	let line = declarations.next().ok_or("missing archive declaration")?;
	if declarations.next().is_some() {
		return Err("duplicate archive declaration".into());
	}
	let stamp = line
		.strip_prefix(PREFIX)
		.and_then(|l| l.strip_suffix("\";"))
		.ok_or("malformed archive declaration")?;
	if stamp != ARCHIVE_LITERAL
		&& !(stamp.len() == 81
			&& stamp.as_bytes()[40] == b' '
			&& stamp
				.bytes()
				.enumerate()
				.all(|(i, c)| i == 40 || c.is_ascii_digit() || matches!(c, b'a'..=b'f')))
	{
		return Err("invalid archive stamp".into());
	}
	let start = line.as_ptr() as usize - text.as_ptr() as usize + PREFIX.len();
	let mut raw = text.to_owned();
	raw.replace_range(start..start + stamp.len(), ARCHIVE_LITERAL);
	Ok(raw.into_bytes())
}

pub fn load(root: &Path, only_engine: bool) -> Result<Vec<File>> {
	let bytes = read(root, MANIFEST, "100644")?;
	let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
	if !text.ends_with('\n') || text.contains('\r') {
		return Err("invalid manifest terminator".into());
	}
	let mut files = Vec::new();
	let mut prev = "";
	for line in text.lines() {
		let mut parts = line.split('\t');
		let (Some(roles), Some(kind), Some(mode), Some(path), None) = (
			parts.next(),
			parts.next(),
			parts.next(),
			parts.next(),
			parts.next(),
		) else {
			return Err("invalid manifest row".into());
		};
		if !matches!(roles, "R" | "RE" | "REH" | "H" | "E")
			|| !matches!(kind, "recipe" | "source")
			|| path <= prev
			|| path == MANIFEST
		{
			return Err(format!("schema: {path}"));
		}
		prev = path;
		if only_engine && !roles.contains('E') {
			continue;
		}
		let mut data = read(root, path, mode)?;
		if path == IDENTITY {
			data = canonical(&data)?;
		}
		files.push(File {
			roles: roles.into(),
			kind: kind.into(),
			mode: mode.into(),
			path: path.into(),
			data,
		});
	}
	if files.is_empty() {
		return Err("empty manifest".into());
	}
	Ok(files)
}

pub fn rules(role: char) -> Rules {
	let mut map = Rules::new();
	if matches!(role, 'R' | 'E') {
		map.insert(
			"affinity.o",
			vec![
				"engine/launcher/installed/image.sh",
				"engine/image/src/affinity.c",
				"cc",
			],
		);
	}
	match role {
		'E' => {
			map.insert(
				"process.o",
				vec![
					"engine/launcher/installed/image.sh",
					"engine/launcher/installed/process.rs",
					"rustc",
				],
			);
			map.insert("start.o", vec!["process.o", "objcopy"]);
			map.insert("imports", vec!["start.o", "nm"]);
			map.insert(
				"runtime_imports.rs",
				vec!["imports", "engine/launcher/installed/image.sh", "awk"],
			);
			map.insert("libinstalled_start.a", vec!["start.o", "affinity.o", "ar"]);
			map.insert(
				"libengine_image.so",
				vec![
					"cargo",
					"runtime_imports.rs",
					"libinstalled_start.a",
					"engine/image/src/lib.rs",
				],
			);
		}
		'H' => {
			map.insert(
				"stock-file",
				vec![
					"engine/launcher/installed/link.sh",
					"engine/launcher/installed/main.c",
					"engine/launcher/mapping.h",
					"engine/image/engine_image.h",
					"cc",
					"engine@fd9",
				],
			);
		}
		'R' => {
			map.insert("coordinates.rs", vec!["build.rs", "Cargo.toml"]);
			map.insert(
				"bundle",
				vec![
					"engine/launcher/installed/build.sh",
					"engine",
					"helper",
					"sha256sum",
				],
			);
			map.insert(
				"rnx",
				vec![
					"cargo",
					"coordinates.rs",
					"bundle",
					"affinity.o",
					"src/main.rs",
				],
			);
		}
		'W' => {}
		_ => unreachable!(),
	}
	map
}

pub fn features(role: char) -> Vec<String> {
	let mut local = vec![
		"rune-alloc-macros=",
		"rune-core=alloc,default,std",
		"rune-macros=",
		"rune-tracing=default",
		"rune-tracing-macros=",
		"rune-alloc=alloc,musli,serde,std",
	];
	match role {
		'R' => local.extend([
			"rnx=count-allocations,default,http-server,server-runtime,stock-management",
			"rnx-project=",
			"rune=alloc,anyhow,execution,fmt,native-code,serde,std",
		]),
		'E' => local.extend([
			"rnx=count-allocations,engine-image",
			"rnx-engine-image=linked,rnx,rune-alloc",
			"rune=alloc,anyhow,engine-image,execution,fmt,native-code,serde,std",
			"rune-alloc=alloc,default,engine-image-tls,musli,serde,std",
		]),
		_ => local.clear(),
	}
	local.sort_unstable();
	local.into_iter().map(str::to_owned).collect()
}

pub fn stock() -> Result<Fields> {
	let mut fields = Fields::from([
		("profile".into(), "installed-v1".into()),
		("target".into(), TRIPLE.into()),
		("host".into(), TRIPLE.into()),
		("channel".into(), PIN.into()),
		("flags".into(), String::new()),
		(
			"config".into(),
			"release locked offline incremental=0 remap-v1".into(),
		),
		(
			"runner".into(),
			"cargo build --locked --release --bin rnx".into(),
		),
		(
			"engine".into(),
			concat!(
				"cargo rustc --locked --release --manifest-path engine/image/Cargo.toml ",
				"--target TARGET --target-dir TARGET_DIR --example engine_image ",
				"--features linked -- --cfg rnx_installed_start -L native=WORK"
			)
			.into(),
		),
		(
			"native".into(),
			concat!(
				"cc -std=c11 -O2 -Wall -Wextra -Werror -fPIC -c affinity.c | ",
				"cc -std=c11 -O2 -Wall -Wextra -Werror -fPIE -pie main.c /proc/self/fd/9 -ldl"
			)
			.into(),
		),
	]);
	for (name, arg) in [("rustc", "-vV"), ("cargo", "-V")] {
		let output = Command::new(name)
			.env("RUSTUP_TOOLCHAIN", PIN)
			.arg(arg)
			.env("LC_ALL", "C")
			.output()
			.map_err(|e| e.to_string())?;
		let version = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
		if !output.status.success()
			|| !version.starts_with(&format!("{name} {PIN} "))
			|| name == "rustc" && !version.lines().any(|s| s == format!("host: {TRIPLE}"))
		{
			return Err(format!("wrong {name} for installed profile"));
		}
		fields.insert(name.into(), version);
	}
	Ok(fields)
}

fn frame(out: &mut Vec<u8>, s: &[u8]) {
	out.extend_from_slice(&(s.len() as u64).to_le_bytes());
	out.extend_from_slice(s);
}
fn sequence(out: &mut Vec<u8>, rows: impl ExactSizeIterator<Item = impl AsRef<[u8]>>) {
	out.extend_from_slice(&(rows.len() as u64).to_le_bytes());
	for row in rows {
		frame(out, row.as_ref());
	}
}
fn record(items: &[&[u8]]) -> Vec<u8> {
	let mut v = vec![];
	for s in items {
		frame(&mut v, s);
	}
	v
}
fn worker(f: &File) -> bool {
	let path = f.path.as_str();
	f.roles == "RE" && path.ends_with(".rs")
		|| matches!(path, "Cargo.toml" | "Cargo.lock" | "rust-toolchain.toml")
		|| [
			"rune",
			"rune-alloc",
			"rune-alloc-macros",
			"rune-core",
			"rune-macros",
			"rune-tracing",
			"rune-tracing-macros",
		]
		.iter()
		.any(|name| path == format!("rune/crates/{name}/Cargo.toml"))
}
pub fn sha(bytes: &[u8]) -> String {
	let mut hash = sha256::Hash::new();
	hash.update(bytes);
	hash.finish()
}
pub fn project(
	role: char,
	files: &[File],
	fields: &Fields,
	features: &[String],
	edges: &[(&str, &str)],
	hash: fn(&[u8]) -> String,
) -> String {
	let tag = match role {
		'R' => "rnx-v1-sha256",
		'H' => "helper-v1-sha256",
		'E' => "engine-v1-sha256",
		'W' => "worker-v1-sha256",
		_ => unreachable!(),
	};
	let mut data = record(&[b"rnx-inputs", tag.as_bytes()]);
	let mut options: BTreeMap<_, _> = fields
		.iter()
		.map(|(k, v)| (k.as_str(), v.as_bytes().to_vec()))
		.collect();
	let mut list = Vec::new();
	sequence(&mut list, features.iter());
	options.insert("features", list);
	sequence(
		&mut data,
		options.iter().map(|(k, v)| record(&[k.as_bytes(), v])),
	);
	let rows: Vec<_> = files
		.iter()
		.filter(|f| {
			if role == 'W' {
				worker(f)
			} else {
				f.roles.contains(role)
			}
		})
		.collect();
	sequence(
		&mut data,
		rows.iter().map(|f| {
			record(&[
				f.kind.as_bytes(),
				f.path.as_bytes(),
				f.mode.as_bytes(),
				&f.data,
			])
		}),
	);
	sequence(
		&mut data,
		rules(role).into_iter().map(|(k, v)| {
			let mut x = vec![];
			frame(&mut x, k.as_bytes());
			sequence(&mut x, v.iter());
			x
		}),
	);
	sequence(
		&mut data,
		edges
			.iter()
			.map(|(k, v)| record(&[k.as_bytes(), v.as_bytes()])),
	);
	format!("{tag}:{}", hash(&data))
}
pub fn worker_id(files: &[File]) -> String {
	let f = Fields::from([
		("protocol".into(), "1".into()),
		("rnx".into(), "0.0.0".into()),
		("rune".into(), "0.15.0".into()),
	]);
	project('W', files, &f, &[], &[], sha)
}
