//! ADR 0512: a project whose runtime comes from Git is locked, built in the
//! shared directory and run. The repository under test is copied into a Git
//! repository of its own, which a `file:///` URL names, so the test sees the
//! working tree and fetches no rnx from the network. It compiles rnx in the
//! release profile and needs a few minutes and gigabytes.
//!
//! ADR 0519: the same sandbox answers `:dep` requests, and a request that
//! worked is remembered.
#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]
use std::{
	collections::{BTreeMap, BTreeSet},
	ffi::OsStr,
	fs,
	io::{Read, Write},
	os::{
		fd::AsRawFd,
		unix::{
			fs::{DirBuilderExt, PermissionsExt},
			net::UnixStream,
			process::CommandExt,
		},
	},
	path::{Path, PathBuf},
	process::{Command, Output, Stdio},
};

struct Sandbox {
	root: PathBuf,
	revision: String,
}

fn repository() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("../..")
		.canonicalize()
		.unwrap()
}
fn output(command: &mut Command) -> Output {
	let label = format!("{command:?}");
	command.output().unwrap_or_else(|e| panic!("{label}: {e}"))
}
fn both(o: &Output) -> String {
	format!(
		"{}\n{}{}",
		o.status,
		String::from_utf8_lossy(&o.stdout),
		String::from_utf8_lossy(&o.stderr)
	)
}
fn holds(bytes: &[u8], text: &str) -> bool {
	let first = text.as_bytes()[0];
	bytes
		.iter()
		.enumerate()
		.any(|(i, b)| *b == first && bytes[i..].starts_with(text.as_bytes()))
}

impl Sandbox {
	fn create() -> Self {
		let root = std::env::temp_dir().join(format!("rnx-git-runtime-{}", std::process::id()));
		let private = |path: &Path| {
			fs::DirBuilder::new().mode(0o700).create(path).unwrap();
		};
		private(&root);
		let root = root.canonicalize().unwrap();
		for name in ["origin", "cache", "cargo", "images"] {
			private(&root.join(name));
		}
		eprintln!("a failure leaves {} behind", root.display());
		let mut sandbox = Self {
			root,
			revision: String::new(),
		};
		sandbox.registry();
		sandbox.origin();
		sandbox
	}

	/// A registry of the sandbox's own. The crates that the two lock files name
	/// are fetched the ordinary way. The index and their archives are then
	/// copied under Cargo's package lock, so that no other Cargo of the user
	/// writes meanwhile. The sandbox has another lock, so nothing in it may
	/// lead back to the user's registry.
	fn registry(&self) {
		let source = repository();
		let mut archives = BTreeSet::new();
		for directory in ["", "adapters/postgres"] {
			let package = source.join(directory);
			let o = output(
				Command::new("cargo")
					.current_dir(&source)
					.args(["fetch", "--locked", "--manifest-path"])
					.arg(package.join("Cargo.toml")),
			);
			assert!(o.status.success(), "fetch {directory}: {}", both(&o));
			let lock: toml::Value =
				toml::from_str(&fs::read_to_string(package.join("Cargo.lock")).unwrap()).unwrap();
			for package in lock["package"].as_array().unwrap() {
				if package.get("source").is_some() {
					archives.insert(format!(
						"{}-{}.crate",
						package["name"].as_str().unwrap(),
						package["version"].as_str().unwrap()
					));
				}
			}
		}
		let user = std::env::var_os("CARGO_HOME")
			.map(PathBuf::from)
			.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cargo")))
			.unwrap();
		let own = self.root.join("cargo/registry");
		fs::create_dir(&own).unwrap();
		let lock = fs::File::open(user.join(".package-cache")).unwrap();
		lock.lock_shared().unwrap();
		let copied = output(
			// what a link names is copied, so that no link leaves the sandbox
			Command::new("cp")
				.arg("-RL")
				.arg(user.join("registry/index"))
				.arg(own.join("index")),
		);
		assert!(copied.status.success(), "{}", both(&copied));
		never_withdrawn(&own.join("index"));
		for index in fs::read_dir(user.join("registry/cache")).unwrap() {
			let index = index.unwrap();
			let to = own.join("cache").join(index.file_name());
			fs::create_dir_all(&to).unwrap();
			for name in &archives {
				let from = index.path().join(name);
				if from.is_file() {
					fs::copy(from, to.join(name)).unwrap();
				}
			}
		}
		lock.unlock().unwrap();
	}

	/// The tracked files of this repository, and an adapter that reads its
	/// build script's output when it runs.
	fn origin(&mut self) {
		let source = repository();
		let origin = self.root.join("origin");
		let listing = self.git(&source, &["ls-files", "-z"]);
		for name in listing.split(|b| *b == 0).filter(|n| !n.is_empty()) {
			let name = std::str::from_utf8(name).unwrap();
			let from = source.join(name);
			if !from.exists() {
				continue;
			}
			let to = origin.join(name);
			fs::create_dir_all(to.parent().unwrap()).unwrap();
			fs::copy(from, to).unwrap();
		}
		fs::create_dir_all(origin.join("planted/src")).unwrap();
		for (name, text) in [
			(
				"Cargo.toml",
				"[package]\nname = \"rnx-planted\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n[dependencies]\nrnx = { path = \"..\", default-features = false, features = [\"count-allocations\"] }\n",
			),
			(
				"build.rs",
				"fn main() {\n\tlet out = std::env::var(\"OUT_DIR\").unwrap();\n\tstd::fs::write(format!(\"{out}/kept.txt\"), \"kept\").unwrap();\n}\n",
			),
			(
				"src/lib.rs",
				"pub fn build(_: &mut rnx::rune::Module) -> Result<Vec<(String, &'static str)>, String> {\n\tstd::fs::read(concat!(env!(\"OUT_DIR\"), \"/kept.txt\")).map_err(|e| e.to_string())?;\n\tOk(vec![])\n}\n",
			),
		] {
			fs::write(origin.join("planted").join(name), text).unwrap();
		}
		self.git(&origin, &["init", "--quiet"]);
		self.git(&origin, &["add", "--all", "--force"]);
		self.git(&origin, &["commit", "--quiet", "--message", "origin"]);
		let revision = self.git(&origin, &["rev-parse", "HEAD"]);
		self.revision = String::from_utf8(revision).unwrap().trim().into();
	}

	fn git(&self, at: &Path, args: &[&str]) -> Vec<u8> {
		let mut command = Command::new("git");
		for (name, _) in std::env::vars_os() {
			if name.to_string_lossy().starts_with("GIT_") {
				command.env_remove(name);
			}
		}
		command
			.current_dir(at)
			.args(["-c", "user.name=origin", "-c", "user.email=origin@invalid"])
			.args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
			.args(args);
		let o = output(&mut command);
		assert!(o.status.success(), "git {args:?}: {}", both(&o));
		o.stdout
	}

	/// The tool as a user starts it, not with what `cargo test` sets. Its path
	/// is read when the test runs: a final runs this suite from copies and
	/// gives the build directory to other stages meanwhile.
	fn tool(&self, args: &[&str]) -> Output {
		let program = std::env::var_os("CARGO_BIN_EXE_rnx-project")
			.expect("run this through cargo test, or set CARGO_BIN_EXE_rnx-project");
		output(self.clean(&program).args(args))
	}
	fn clean(&self, program: &OsStr) -> Command {
		let mut command = Command::new(program);
		for (name, _) in std::env::vars_os() {
			let text = name.to_string_lossy();
			if (text.starts_with("CARGO") || text.starts_with("RUST") || text.starts_with("RNX_"))
				&& !matches!(&*text, "RUSTUP_HOME" | "RUSTUP_TOOLCHAIN")
			{
				command.env_remove(&name);
			}
		}
		command
			.current_dir(&self.root)
			.env("CARGO_HOME", self.root.join("cargo"))
			.env("RNX_PROJECT_CACHE", self.root.join("cache"))
			.env("XDG_CACHE_HOME", self.root.join("images"))
			.env("XDG_STATE_HOME", self.root.join("state"));
		command
	}

	/// A `:dep --offline postgres` of a new session. The other side is this
	/// test program as `the_built_in_tool`, since the coordinates that a
	/// built-in CLI carries are an argument of the library.
	fn dep(&self, path: Option<&Path>) -> Reply {
		let (mut ours, theirs) = UnixStream::pair().unwrap();
		let fd = theirs.as_raw_fd();
		let mut command = self.clean(std::env::current_exe().unwrap().as_os_str());
		command
			.args(["--exact", "the_built_in_tool", "--nocapture"])
			.env("RNX_INTERNAL_DEP_FD", fd.to_string())
			.env(
				"RNX_TEST_RUNTIME",
				format!("file://{}", self.root.join("origin").display()),
			)
			.env("RNX_TEST_REVISION", &self.revision)
			.stdin(Stdio::null())
			.stdout(Stdio::null())
			.stderr(Stdio::piped());
		if let Some(path) = path {
			command.env("PATH", path);
		}
		unsafe {
			command.pre_exec(move || {
				if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
					return Err(std::io::Error::last_os_error());
				}
				Ok(())
			});
		}
		let child = command.spawn().unwrap();
		drop(theirs);
		let request = [
			(1, "postgres"),
			(2, ""),
			(3, "/unused"),
			(4, ""),
			(5, "offline"),
			(8, "execution"),
		];
		send(&mut ours, 1, &request.map(|(k, v)| (k, v.to_owned())));
		let (kind, description) = receive(&mut ours);
		assert_eq!(kind, 2, "{description:?}");
		send(
			&mut ours,
			4,
			&[(1, description[&1].clone()), (2, "execution".into())],
		);
		ours.shutdown(std::net::Shutdown::Write).unwrap();
		// Read to the end first: the answer waits in the socket meanwhile.
		let o = child.wait_with_output().unwrap();
		let (kind, fields) = receive(&mut ours);
		Reply {
			kind,
			fields,
			base: Path::new(&description[&3]).parent().unwrap().to_owned(),
			messages: String::from_utf8(o.stderr).unwrap(),
		}
	}

	/// A search path on which Git is refused, and Cargo and rustc but for
	/// their versions. `compiler` is a line that rustc adds to its own.
	fn only_versions(&self, name: &str, compiler: &str) -> PathBuf {
		let directory = self.root.join(name);
		fs::create_dir(&directory).unwrap();
		for (program, version) in [("git", "none"), ("cargo", "-V"), ("rustc", "-Vv")] {
			let found = output(Command::new("sh").args(["-c", "command -v \"$0\"", program]));
			assert!(found.status.success(), "{program}: {}", both(&found));
			let real = String::from_utf8(found.stdout).unwrap();
			let more = if program == "rustc" { compiler } else { "" };
			let file = directory.join(program);
			fs::write(
				&file,
				format!(
					"#!/bin/sh\n[ \"$*\" = \"{version}\" ] || {{ echo \"refused: {program} $*\" >&2; exit 1; }}\n'{}' \"$@\" || exit 1\n{more}\n",
					real.trim()
				),
			)
			.unwrap();
			fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
		}
		directory
	}
	fn record(&self) -> PathBuf {
		let mut found = fs::read_dir(self.root.join("cache/remembered")).unwrap();
		let record = found.next().unwrap().unwrap().path();
		assert!(found.next().is_none(), "one record and nothing beside it");
		record
	}

	/// A project that pins the versions of `lock`, a file of the repository.
	fn project(&self, name: &str, lock: &str, native: &str) -> Project<'_> {
		let base = self.root.join(name);
		fs::create_dir(&base).unwrap();
		let source = format!(
			"git = \"file://{}\"\nrev = \"{}\"\n",
			self.root.join("origin").display(),
			self.revision
		);
		let native = native.replace("SOURCE", &source);
		fs::write(
			base.join("rnx.toml"),
			format!("format = 2\n[application]\nentry = \"main.rn\"\n[runtime]\n{source}{native}"),
		)
		.unwrap();
		fs::write(
			base.join("main.rn"),
			"pub fn main(_args) { println!(\"{}\", 42); }\n",
		)
		.unwrap();
		fs::copy(
			self.root.join("origin").join(lock),
			base.join("rnx.Cargo.lock"),
		)
		.unwrap();
		Project {
			sandbox: self,
			base,
		}
	}

	fn shared_builds(&self) -> Vec<PathBuf> {
		fs::read_dir(self.root.join("cache/build"))
			.unwrap()
			.map(|e| e.unwrap().path())
			.collect()
	}
}

/// A version of the lock files can be withdrawn later. A new resolve refuses
/// it, and offline there is no other one. So the marks go from a copy of the
/// index, where each entry keeps its length. It must not follow a link, since
/// that could lead to the index of the user.
fn never_withdrawn(path: &Path) {
	let kind = fs::symlink_metadata(path).unwrap().file_type();
	assert!(!kind.is_symlink(), "{} is a link", path.display());
	if kind.is_dir() {
		for entry in fs::read_dir(path).unwrap() {
			never_withdrawn(&entry.unwrap().path());
		}
		return;
	}
	let (mark, none) = (br#""yanked":true"#, br#""yanked":null"#);
	let mut bytes = fs::read(path).unwrap();
	let mut at = 0;
	let mut found = false;
	while let Some(next) = bytes[at..].iter().position(|b| *b == mark[0]) {
		at += next;
		if bytes[at..].starts_with(mark) {
			bytes[at..at + mark.len()].copy_from_slice(none);
			found = true;
		}
		at += 1;
	}
	if found {
		fs::write(path, bytes).unwrap();
	}
}

struct Reply {
	kind: u8,
	fields: BTreeMap<u8, String>,
	base: PathBuf,
	messages: String,
}
impl Reply {
	/// The request led to a program, by one of the two ways.
	fn worked(&self, remembered: bool) {
		assert_eq!(self.kind, 5, "{:?}\n{}", self.fields, self.messages);
		for (phase, expected) in [
			("remembered", remembered),
			("resolve", !remembered),
			("build/attach", !remembered),
			("startup check", true),
		] {
			assert_eq!(
				self.messages
					.contains(&format!("dependency phase: {phase}\n")),
				expected,
				"{phase}: {}",
				self.messages
			);
		}
	}
	/// The record was refused for this reason, and the ordinary way began.
	fn missed(&self, reason: &str) {
		assert!(
			self.messages.contains("not remembered: "),
			"{}",
			self.messages
		);
		assert!(self.messages.contains(reason), "{}", self.messages);
		assert!(
			self.messages.contains("dependency phase: resolve\n"),
			"{}",
			self.messages
		);
	}
	/// The lock without what belongs to the place of the project.
	fn lock(&self) -> serde_json::Value {
		let mut lock: serde_json::Value =
			serde_json::from_slice(&fs::read(self.base.join("rnx.lock")).unwrap()).unwrap();
		lock.as_object_mut().unwrap().remove("sources").unwrap();
		lock["inputs"]
			.as_object_mut()
			.unwrap()
			.remove("source")
			.unwrap();
		lock
	}
}
/// One message of the private protocol, `src/dep_wire.rs`.
fn send(socket: &mut UnixStream, kind: u8, fields: &[(u8, String)]) {
	let mut body = vec![1, kind];
	for (tag, text) in fields {
		body.push(*tag);
		body.extend((text.len() as u32).to_be_bytes());
		body.extend(text.as_bytes());
	}
	socket
		.write_all(&(body.len() as u32).to_be_bytes())
		.unwrap();
	socket.write_all(&body).unwrap();
}
fn receive(socket: &mut UnixStream) -> (u8, BTreeMap<u8, String>) {
	let length = |bytes: &[u8]| u32::from_be_bytes(bytes.try_into().unwrap()) as usize;
	let mut head = [0; 4];
	socket.read_exact(&mut head).unwrap();
	let mut body = vec![0; length(&head)];
	socket.read_exact(&mut body).unwrap();
	let mut fields = BTreeMap::new();
	let mut rest = &body[2..];
	while !rest.is_empty() {
		let end = 5 + length(&rest[1..5]);
		fields.insert(rest[0], String::from_utf8(rest[5..end].to_vec()).unwrap());
		rest = &rest[end..];
	}
	(body[1], fields)
}
/// Not a test by itself: `Sandbox::dep` starts it with a socket.
#[test]
fn the_built_in_tool() {
	let Ok(url) = std::env::var("RNX_TEST_RUNTIME") else {
		return;
	};
	let revision = std::env::var("RNX_TEST_REVISION").unwrap();
	rnx_project::dispatch_builtin(
		vec![],
		rnx_project::Coordinates {
			url: url.leak(),
			revision: revision.leak(),
			state: "acquired",
			source_hint: "",
		},
	)
	.unwrap();
}

struct Project<'a> {
	sandbox: &'a Sandbox,
	base: PathBuf,
}
impl Project<'_> {
	fn command(&self, name: &str, rest: &[&str]) -> Output {
		let manifest = self.base.join("rnx.toml");
		let mut args = vec![name, "--manifest", manifest.to_str().unwrap()];
		args.extend(rest);
		self.sandbox.tool(&args)
	}
	fn passes(&self, name: &str, rest: &[&str]) -> Output {
		let o = self.command(name, rest);
		assert!(
			o.status.success(),
			"{name} in {}: {}",
			self.base.display(),
			both(&o)
		);
		o
	}
	fn runs(&self) {
		assert_eq!(self.passes("run", &["--verify"]).stdout, b"42\n");
	}
	/// The lock says that this project compiles in the shared directory.
	fn locked_as_shared(&self) {
		let lock = fs::read_to_string(self.base.join("rnx.lock")).unwrap();
		assert!(
			lock.replace('\\', "")
				.contains(r#""build":{"kind":"shared""#),
			"{lock}"
		);
	}
	fn executable(&self) -> Vec<u8> {
		let receipt: serde_json::Value =
			serde_json::from_slice(&fs::read(self.base.join(".rnx/receipt.json")).unwrap())
				.unwrap();
		fs::read(
			self.sandbox
				.root
				.join("cache/entries")
				.join(receipt["assembly_key"].as_str().unwrap())
				.join("artifacts")
				.join(receipt["executable_blake3"].as_str().unwrap()),
		)
		.unwrap()
	}
}

#[test]
fn projects_with_a_git_runtime_build_in_the_shared_directory_and_run() {
	let t = Sandbox::create();
	let bare = t.project("bare", "Cargo.lock", "");
	let adapter = t.project("adapter", "adapters/postgres/Cargo.lock", "");
	adapter.passes("add", &["postgres"]);
	for project in [&bare, &adapter] {
		project.passes("lock", &[]);
		project.locked_as_shared();
		project.passes("build", &[]);
		project.runs();
	}
	let directories = t.shared_builds();
	assert!(!directories.is_empty());
	for project in [&bare, &adapter] {
		let executable = project.executable();
		for directory in &directories {
			assert!(!holds(&executable, directory.to_str().unwrap()));
		}
		// The locations are there under the other name, so the rename is what
		// keeps the path out.
		assert!(holds(
			&executable,
			"rnx-build/release/build/cranelift-codegen"
		));
	}

	// An adapter that reads the directory when it runs is still refused.
	let planted = t.project(
		"reader",
		"Cargo.lock",
		"[native.planted]\nSOURCEpackage = \"rnx-planted\"\nbuilder = \"build\"\nhook = \"plain\"\nshared_build = true\n",
	);
	planted.passes("lock", &[]);
	planted.locked_as_shared();
	let refused = planted.command("build", &[]);
	assert!(!refused.status.success());
	assert!(
		both(&refused)
			.contains("shared build refused: the executable references the shared build directory"),
		"{}",
		both(&refused)
	);
	assert!(!planted.base.join(".rnx/receipt.json").exists());
	assert!(!planted.command("run", &[]).status.success());

	requests_are_remembered(&t);

	// What was published does not need the directory.
	fs::remove_dir_all(t.root.join("cache/build")).unwrap();
	bare.runs();
	adapter.runs();
	// Kept for a look when an assertion above fails.
	fs::remove_dir_all(&t.root).unwrap();
}

/// ADR 0519, Controls 2 to 6. The first request resolves offline, from the
/// crates that the sandbox has.
fn requests_are_remembered(t: &Sandbox) {
	// a request with a network may have fetched a mark again
	never_withdrawn(&t.root.join("cargo/registry/index"));
	let first = t.dep(None);
	first.worked(false);
	let record = fs::read(t.record()).unwrap();

	// No Git, no network, and of Cargo and rustc only their versions.
	let quick = t.only_versions("quick", "");
	let second = t.dep(Some(&quick));
	second.worked(true);
	assert_ne!(first.base, second.base);
	assert_eq!(first.fields[&1], second.fields[&1]);
	assert_eq!(first.fields[&3], second.fields[&3]);
	assert_eq!(first.lock(), second.lock());
	let cargo = |reply: &Reply| fs::read(reply.base.join("rnx.Cargo.lock")).unwrap();
	assert_eq!(cargo(&first), cargo(&second));
	// It is a project like any other, also for the full check.
	for reply in [&first, &second] {
		let project = Project {
			sandbox: t,
			base: reply.base.clone(),
		};
		project.passes("run", &["--verify"]);
	}

	// A record that is no use is a miss, and the request writes a good one.
	let absent = format!(r#"{{"format":1,"key":"{}"}}"#, "0".repeat(64));
	for bad in [&record[..record.len() / 2], absent.as_bytes()] {
		fs::write(t.record(), bad).unwrap();
		let reply = t.dep(None);
		reply.missed("");
		reply.worked(false);
		assert_eq!(fs::read(t.record()).unwrap(), record);
	}

	// Another compiler is a miss. The ordinary way ends at the refused Cargo.
	let other = t.only_versions("other", "echo 'another line'");
	let reply = t.dep(Some(&other));
	reply.missed("assembly compiler identity changed");
	assert_eq!(reply.kind, 8);

	// So is a program that changed and kept its size and its time.
	let program = Path::new(&first.fields[&1]);
	let good = fs::read(program).unwrap();
	let modified = fs::metadata(program).unwrap().modified().unwrap();
	let mut bad = good.clone();
	*bad.last_mut().unwrap() ^= 1;
	let write = |bytes: &[u8]| {
		fs::write(program, bytes).unwrap();
		let file = fs::File::options().write(true).open(program).unwrap();
		file.set_modified(modified).unwrap();
	};
	write(&bad);
	let reply = t.dep(Some(&quick));
	reply.missed("hash mismatch");
	assert_eq!(reply.kind, 8);
	write(&good);
	t.dep(Some(&quick)).worked(true);
}
