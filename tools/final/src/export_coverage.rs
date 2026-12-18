//! Read the actual producer records. The aggregate Cargo depfile also
//! contains watcher declarations, so only per-unit reads authorize a role.
use super::*;
fn deps(path: &Path) -> Result<BTreeSet<String>> {
	let text = fs::read_to_string(path)?.replace("\\\n", " ");
	let mut result = BTreeSet::new();
	for line in text.lines() {
		if let Some(env) = line.strip_prefix("# env-dep:") {
			let (name, _) = env
				.split_once('=')
				.context("missing compiler environment value")?;
			ensure!(
				matches!(
					name,
					"CARGO_PKG_VERSION"
						| "OUT_DIR"
						| "RNX_ENGINE_IDENTITY"
						| "RNX_WORKER_IDENTITY"
						| "RNX_INSTALLED_RUNTIME_IMPORTS"
						| "CARGO_MANIFEST_DIR"
				),
				"unexpected compiler environment {name}"
			);
			continue;
		}
		if line.is_empty() {
			continue;
		}
		let (target, files) = line.split_once(':').context("malformed dependency rule")?;
		ensure!(!target.is_empty(), "no dependency target");
		let mut item = String::new();
		let mut chars = files.chars();
		while let Some(c) = chars.next() {
			match c {
				'\\' => item.push(chars.next().context("unfinished escape")?),
				' ' | '\t' => {
					if !item.is_empty() {
						result.insert(std::mem::take(&mut item));
					}
				}
				'$' => {
					ensure!(chars.next() == Some('$'), "unresolved dependency");
					item.push('$')
				}
				_ => item.push(c),
			}
		}
		if !item.is_empty() {
			result.insert(item);
		}
	}
	ensure!(
		!result.is_empty(),
		"empty dependency list {}",
		path.display()
	);
	Ok(result)
}
fn children(p: &Path) -> Result<Vec<PathBuf>> {
	Ok(fs::read_dir(p)?
		.map(|e| e.map(|d| d.path()))
		.collect::<std::io::Result<_>>()?)
}
fn single(paths: Vec<PathBuf>) -> Result<PathBuf> {
	ensure!(paths.len() == 1, "missing or ambiguous evidence {paths:?}");
	Ok(paths.into_iter().next().unwrap())
}
fn argv(p: &Path) -> Result<Vec<String>> {
	let raw = fs::read_to_string(p)?;
	Ok(raw
		.strip_suffix('\0')
		.context("incomplete command")?
		.split('\0')
		.map(str::to_owned)
		.collect())
}
struct Audit<'a> {
	layout: ExportLayout,
	root: &'a Path,
	nested: &'a Path,
	out: &'a Path,
	manifest: BTreeMap<&'a str, &'a str>,
	seen: BTreeMap<char, BTreeSet<String>>,
	headers: BTreeMap<String, String>,
	target: &'a Path,
	records: BTreeMap<String, Value>,
}
impl Audit<'_> {
	fn bind(&mut self, p: &Path) -> Result<()> {
		ensure!(
			p.symlink_metadata()?.is_file(),
			"invalid producer observation"
		);
		// Keep the observation, not a pointer into a target about to be deleted.
		// Cargo includes the random -L native=... in the example's unit name.
		let mut key = p
			.strip_prefix(self.target)?
			.to_str()
			.context("unit path")?
			.to_owned();
		let value = if p == self.out.join("libengine_image.so") || p == self.out.join("stock-file")
		{
			record(p)?
		} else {
			let mut data = fs::read_to_string(p)?;
			for (path, token) in [
				(self.nested, "@nested"),
				(self.target, "@target"),
				(self.root, "@source"),
			] {
				data = data.replace(path.to_str().context("non-UTF8 path")?, token);
			}
			if key.contains("/rnx-engine-image/") {
				let unit = p
					.parent()
					.and_then(Path::parent)
					.and_then(Path::file_name)
					.and_then(|s| s.to_str())
					.context("image unit")?;
				ensure!(
					unit.len() == 16 && unit.bytes().all(|b| b.is_ascii_hexdigit()),
					"unexpected unit"
				);
				key = key.replace(unit, "@example");
				data = data.replace(unit, "@example");
				if key.ends_with("export.argv") {
					data = regex::Regex::new("metadata=[a-f0-9]{16}")?
						.replace_all(&data, "metadata=@example")
						.into_owned();
				}
			}
			if key.ends_with("export.argv") {
				// Only remap flags vary with the physical temp and Cargo homes.
				let parts = data
					.split('\0')
					.map(|arg| {
						if arg.starts_with("--remap-path-prefix=") {
							let (_, prefix) = arg.rsplit_once('=').context("malformed remap")?;
							ensure!(prefix.starts_with("/rnx-build/"), "unexpected remap");
							Ok(format!("--remap-path-prefix={prefix}"))
						} else {
							Ok(arg.to_owned())
						}
					})
					.collect::<Result<Vec<_>>>()?;
				data = parts.join("\0");
			}
			json!(data)
		};
		if let Some(previous) = self.records.get(&key) {
			ensure!(*previous == value, "conflicting producer observations");
		} else {
			self.records.insert(key, value);
		}
		Ok(())
	}
	fn check(&mut self, role: char, path: &str, native: bool) -> Result<()> {
		let p = self.root.join(path);
		if native && (p.starts_with("/usr/include") || p.starts_with("/usr/lib/gcc")) {
			let actual = p.canonicalize()?;
			ensure!(
				actual.starts_with("/usr/include") || actual.starts_with("/usr/lib/gcc"),
				"unexpected system header"
			);
			self.headers.insert(path.into(), digest(&actual)?);
			return Ok(());
		}
		if role == 'E' && p == self.nested.join("runtime_imports.rs") {
			return Ok(());
		}
		if role != 'E'
			&& [
				"coordinates.rs",
				"libengine_image.so",
				"stock-file",
				"libengine_image.so.sha256",
				"stock-file.sha256",
			]
			.iter()
			.any(|s| p == self.out.join(s))
		{
			return self.bind(&p);
		}
		let mut full = self.root.to_owned();
		for part in p
			.strip_prefix(self.root)
			.or_else(|_| p.strip_prefix("/rnx-build/source"))
			.with_context(|| format!("outside source {path}"))?
			.components()
		{
			match part {
				std::path::Component::Normal(c) => {
					full.push(c);
					ensure!(!full.symlink_metadata()?.is_symlink(), "link in {path}");
				}
				std::path::Component::ParentDir if full != self.root => {
					full.pop();
				}
				_ => bail!("invalid traversal {path}"),
			}
		}
		let rel = full
			.strip_prefix(self.root)?
			.to_str()
			.context("non-UTF8 dependency")?;
		if role == '*' && matches!(rel, ".rnx-export" | inputs::MANIFEST) {
			return Ok(());
		}
		let owners = self.manifest.get(rel);
		if !owners.is_some_and(|s| role == '*' || s.contains(role)) {
			return Err(Fault("coverage", role.to_string(), rel.into()).into());
		}
		self.seen.entry(role).or_default().insert(rel.into());
		Ok(())
	}
	fn unit(&mut self, dir: &Path, role: char, package: &str) -> Result<String> {
		let file = dir.join("export.argv");
		self.bind(&file)?;
		let args = argv(&file)?;
		ensure!(
			args.len() > 6
				&& Path::new(&args[0]) == self.root
				&& args[1] == package
				&& args[3] == "--crate-name",
			"unit command for {package}"
		);
		let destination = dir
			.strip_prefix(self.out.join("export-v1"))
			.map(|rel| self.nested.join(rel))
			.unwrap_or_else(|_| dir.to_owned());
		ensure!(
			args.windows(2)
				.any(|a| a[0] == "--out-dir" && Path::new(&a[1]) == destination),
			"wrong compiler output"
		);
		let mut flags: Vec<_> = args
			.windows(2)
			.filter(|a| a[0] == "--cfg")
			.filter_map(|a| a[1].strip_prefix("feature=\"")?.strip_suffix('"'))
			.collect();
		flags.sort_unstable();
		let dep = single(
			children(dir)?
				.into_iter()
				.filter(|p| p.extension().is_some_and(|e| e == "d"))
				.collect(),
		)?;
		self.bind(&dep)?;
		ensure!(
			dep.file_stem()
				.unwrap()
				.to_string_lossy()
				.starts_with(&args[4]),
			"wrong dep-info for {package}"
		);
		let paths = deps(&dep)?;
		ensure!(
			args.iter().any(|a| a.ends_with(".rs") && paths.contains(a)),
			"missing rustc input for {package}"
		);
		for read in paths {
			self.check(role, &read, false)?;
		}
		Ok(format!("{package}={}", flags.join(",")))
	}
	fn units(&mut self, dirs: &[PathBuf], role: char, ids: &Value) -> Result<()> {
		let mut observed = BTreeSet::new();
		let mut scripts = vec![];
		let mut count = 0;
		for dir in dirs {
			for name in children(dir)? {
				let package = name.file_name().unwrap().to_str().context("package")?;
				if !package.starts_with("rnx") && !package.starts_with("rune") {
					continue;
				}
				for unit in children(&name)? {
					let script = unit.join("run/stdout");
					if script.exists() {
						ensure!(package == "rnx", "unexpected producer {package}");
						scripts.push(script);
						continue;
					}
					let out = unit.join("out");
					observed.insert(self.unit(&out, role, package)?);
					count += 1;
				}
			}
		}
		check_features(self.layout, role, count, &observed)?;
		let script = single(scripts)?;
		self.bind(&script)?;
		let stdout = fs::read_to_string(script)?;
		if role == 'R' {
			ensure!(
				stdout.lines().any(|s| s
					== format!(
						"cargo:rustc-env=RNX_WORKER_IDENTITY={}",
						text(&ids["worker"]).unwrap()
					)),
				"worker mismatch"
			);
		}
		if role == 'R' {
			let arg = format!(
				"cargo:rustc-link-arg-bin=rnx={}",
				self.out.join("affinity.o").display()
			);
			ensure!(
				stdout.lines().any(|line| line == arg),
				"missing affinity link"
			);
			self.records
				.insert("affinity.o".into(), record(&self.out.join("affinity.o"))?);
		}
		let mut required: BTreeSet<_> = self
			.manifest
			.iter()
			.filter(|(_, roles)| role == 'R' || roles.contains('E'))
			.map(|(p, _)| *p)
			.collect();
		required.extend([".rnx-export", inputs::MANIFEST]);
		for line in stdout.lines() {
			if let Some(s) = line.strip_prefix("cargo:rerun-if-changed=") {
				let rel = Path::new(s)
					.strip_prefix(self.root)?
					.to_str()
					.context("watcher")?;
				ensure!(required.remove(rel), "unexpected {role} watcher {rel}");
			}
		}
		check_watcher(self.layout, &stdout)?;
		ensure!(required.is_empty(), "missing watchers {required:?}");
		for key in if role == 'E' {
			&["engine"][..]
		} else {
			&["engine", "helper"][..]
		} {
			ensure!(
				stdout
					.lines()
					.any(|s| s == format!("cargo:metadata={key}={}", text(&ids[key]).unwrap())),
				"wrong {key} projection"
			);
		}
		Ok(())
	}
}
pub(super) fn check_features(
	layout: ExportLayout,
	role: char,
	count: usize,
	observed: &BTreeSet<String>,
) -> Result<()> {
	ensure!(
		count == if role == 'E' { 12 } else { 13 }
			&& *observed == layout.features(role)?.into_iter().collect(),
		"unexpected {role} unit features {observed:?}"
	);
	Ok(())
}

pub(super) fn check_watcher(layout: ExportLayout, stdout: &str) -> Result<()> {
	let mut watchers = stdout.lines().filter(|line| {
		line.starts_with("cargo:rerun-if-env-changed=")
			|| line.starts_with("cargo::rerun-if-env-changed=")
	});
	ensure!(
		watchers.next() == Some(layout.watcher()) && watchers.next().is_none(),
		"expected one matching environment watcher"
	);
	Ok(())
}

pub(super) fn check_image_read(
	layout: ExportLayout,
	seen: &BTreeMap<char, BTreeSet<String>>,
) -> Result<()> {
	let path = layout.image();
	ensure!(
		seen.get(&'E').is_some_and(|s| s.contains(path)),
		"missing required E read {path}"
	);
	Ok(())
}

pub(super) fn audit(
	root: &Path,
	target: &Path,
	files: &[inputs::File],
	ids: &Value,
	layout: ExportLayout,
) -> Result<(PathBuf, Value)> {
	let build = target.join("release/build");
	let out = single(
		children(&build.join("rnx"))?
			.into_iter()
			.map(|p| p.join("out"))
			.filter(|p| p.join("export-v1").is_dir())
			.collect(),
	)?;
	let evidence = out.join("export-v1");
	let nested = PathBuf::from(fs::read_to_string(evidence.join("root"))?.trim_end());
	ensure!(
		nested.parent() == Some(&out)
			&& nested
				.file_name()
				.unwrap()
				.to_string_lossy()
				.starts_with(".stock-file-"),
		"wrong nested root"
	);
	let mut a = Audit {
		layout,
		root,
		nested: &nested,
		out: &out,
		manifest: files
			.iter()
			.map(|f| (f.path.as_str(), f.roles.as_str()))
			.collect(),
		seen: BTreeMap::new(),
		headers: BTreeMap::new(),
		target,
		records: BTreeMap::new(),
	};
	a.units(&[build], 'R', ids)?;
	a.units(
		&[
			evidence.join("target/release/build"),
			evidence
				.join("target")
				.join(inputs::TRIPLE)
				.join("release/build"),
		],
		'E',
		ids,
	)?;
	for name in [
		"root",
		"stock-file.fd9",
		"imports",
		"runtime_imports.rs",
		"outputs",
	] {
		a.bind(&evidence.join(name))?
	}
	let image = nested
		.join("target")
		.join(inputs::TRIPLE)
		.join("release/examples/libengine_image.so");
	ensure!(
		Path::new(fs::read_to_string(evidence.join("stock-file.fd9"))?.trim_end()) == image,
		"wrong fd 9 input"
	);
	let outputs = fs::read_to_string(evidence.join("outputs"))?;
	for name in ["stock-file", "libengine_image.so"] {
		let sha = digest(&out.join(name))?;
		let producer = if name == "stock-file" {
			name
		} else {
			image.to_str().unwrap()
		};
		ensure!(
			outputs.lines().any(|l| l == format!("{sha}  {producer}"))
				&& fs::read_to_string(out.join(format!("{name}.sha256")))? == sha,
			"wrong generated {name}"
		);
	}
	for (name, roles, source) in [
		("process", "E", "engine/launcher/installed/process.rs"),
		("stock-file", "H", "engine/launcher/installed/main.c"),
		("affinity", "RE", "engine/image/src/affinity.c"),
	] {
		let dep = evidence.join(format!("{name}.d"));
		let cmd = evidence.join(format!("{name}.argv"));
		a.bind(&dep)?;
		a.bind(&cmd)?;
		let args = argv(&cmd)?;
		let clean = args
			.iter()
			.map(|x| x.replace(nested.to_str().unwrap(), "@nested"))
			.collect::<Vec<_>>();
		let expected = match name {
			"process" => {
				"--edition=2024 --crate-name rnx_installed_process --target x86_64-unknown-linux-gnu -O -C relocation-model=pic engine/launcher/installed/process.rs --emit=obj=@nested/process.o,dep-info=@nested/process.d"
			}
			"affinity" => {
				"-std=c11 -O2 -Wall -Wextra -Werror -fPIC -c engine/image/src/affinity.c -o @nested/affinity.o -MD -MF @nested/affinity.d -MT affinity.o"
			}
			_ => {
				"-std=c11 -O2 -Wall -Wextra -Werror -fPIE -pie engine/launcher/installed/main.c -MD -MF @nested/stock-file.d -MT stock-file /proc/self/fd/9 -ldl -o @nested/stock-file"
			}
		};
		ensure!(
			clean
				.get(1..)
				.is_some_and(|tail| tail.iter().eq(expected.split_ascii_whitespace())),
			"unexpected {name} producer arguments"
		);
		let reads = deps(&dep)?;
		ensure!(
			args.iter().any(|v| v == source) && reads.contains(source),
			"missing native source"
		);
		if name == "stock-file" {
			ensure!(
				args.iter().any(|s| s == "/proc/self/fd/9"),
				"missing engine dependency"
			)
		}
		for r in roles.chars() {
			for s in &reads {
				a.check(r, s, true)?;
			}
		}
	}
	let aggregate = target.join("release/rnx.d");
	ensure!(aggregate.symlink_metadata()?.is_file(), "invalid aggregate");
	let paths = deps(&aggregate)?;
	for p in &paths {
		a.check('*', p, false)?;
	}
	a.records.insert(
		"release/rnx.d".into(),
		json!(normalized_dependencies(&paths, root, target)?),
	);
	for (r, path) in [
		('H', "engine/image/engine_image.h"),
		('H', "engine/launcher/mapping.h"),
		('R', "src/main.rs"),
	] {
		ensure!(
			a.seen.get(&r).is_some_and(|s| s.contains(path)),
			"missing required {r} read {path}"
		);
	}
	check_image_read(layout, &a.seen)?;
	let result = json!({"schema":"rnx-coverage-v1","reads":a.seen,"system":a.headers,"evidence":a.records,"ids":ids});
	Ok((out, result))
}

// Cargo sorts its aggregate prerequisites by physical filename. A target
// named "cache" sorts before "source", while "target" sorts after it.
// Check each original path first, then sort its logical name for comparison.
fn normalized_dependencies(
	paths: &BTreeSet<String>,
	source: &Path,
	target: &Path,
) -> Result<Vec<String>> {
	let mut names = Vec::new();
	for path in paths {
		let p = Path::new(path);
		let (label, relative) = if let Ok(rel) = p.strip_prefix(target) {
			("@target", rel)
		} else {
			(
				"@source",
				p.strip_prefix(source)
					.or_else(|_| p.strip_prefix("/rnx-build/source"))?,
			)
		};
		names.push(format!("{label}/{}", relative.display()));
	}
	names.sort_unstable();
	Ok(names)
}

#[cfg(test)]
#[test]
fn dependency_order_is_independent_of_target_name() {
	let logical = |dir: &str| {
		let paths = BTreeSet::from([
			"/work/source/src/main.rs".to_owned(),
			format!("{dir}/generated file.rs"),
		]);
		normalized_dependencies(&paths, Path::new("/work/source"), Path::new(dir)).unwrap()
	};
	let expected = ["@source/src/main.rs", "@target/generated file.rs"];
	assert_eq!(logical("/work/cache"), expected);
	assert_eq!(logical("/work/target"), expected);
}
