//! Locate the comparator built by the final. A standalone Cargo test builds
//! the same example on demand after Cargo releases its test-build lock.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

pub fn fixture(role: &str, manifest_dir: &str, product: &str) -> &'static Path {
	static PATH: OnceLock<PathBuf> = OnceLock::new();
	PATH.get_or_init(|| {
		if let Some(path) = std::env::var_os("RNX_TEST_LEGACY_FILE_ORACLE") {
			let path = PathBuf::from(path);
			assert!(
				path.is_absolute() && path.is_file(),
				"invalid oracle path {path:?}"
			);
			return path;
		}
		assert!(
			std::env::var_os("RNX_FINAL").is_none(),
			"the final must assign the declared file oracle"
		);
		let target = format!("legacy_file_oracle_{role}");
		let features = match (role, cfg!(feature = "test-support")) {
			("stock", true) => "legacy-file-oracle,project-sources,test-support",
			("stock", false) => "legacy-file-oracle,project-sources",
			_ => "legacy-file-oracle",
		};
		let profile = Path::new(product).parent().expect("test product profile");
		let target_dir = profile.parent().expect("test product target directory");
		let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
		let mut build = Command::new(cargo);
		build
			.current_dir(manifest_dir)
			.args([
				"build",
				"--locked",
				"--offline",
				"--example",
				&target,
				"--features",
				features,
			])
			.arg("--target-dir")
			.arg(target_dir);
		let profile_name = profile.file_name().expect("Cargo profile name");
		if profile_name != "debug" {
			build.arg("--profile").arg(profile_name);
		}
		let out = build.output().expect("build test-owned file oracle");
		assert!(
			out.status.success(),
			"could not build {target}: {}",
			String::from_utf8_lossy(&out.stderr)
		);
		profile
			.join("examples")
			.join(format!("{target}{}", std::env::consts::EXE_SUFFIX))
			.canonicalize()
			.expect("Cargo did not produce the file oracle")
	})
}
