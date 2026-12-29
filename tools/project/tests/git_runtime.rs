//! ADR 0512: a project whose runtime comes from Git is locked, built in the
//! shared directory and run. The repository under test is copied into a Git
//! repository of its own, which a `file:///` URL names, so the test sees the
//! working tree and fetches no rnx from the network. It compiles rnx in the
//! release profile and needs a few minutes and gigabytes.
#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]
use std::{
	collections::BTreeSet,
	fs,
	os::unix::fs::DirBuilderExt,
	path::{Path, PathBuf},
	process::{Command, Output},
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
			Command::new("cp")
				.arg("-R")
				.arg(user.join("registry/index"))
				.arg(own.join("index")),
		);
		assert!(copied.status.success(), "{}", both(&copied));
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
		let mut command = Command::new(
			std::env::var_os("CARGO_BIN_EXE_rnx-project")
				.expect("run this through cargo test, or set CARGO_BIN_EXE_rnx-project"),
		);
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
			.args(args);
		output(&mut command)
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

	// What was published does not need the directory.
	fs::remove_dir_all(t.root.join("cache/build")).unwrap();
	bare.runs();
	adapter.runs();
	// Kept for a look when an assertion above fails.
	fs::remove_dir_all(&t.root).unwrap();
}
