//! Exercise the executable the guardian starts, including the public Cargo
//! message boundary between compilation and the program's own stdout.
use rnx_final::build_targets::Route;
use rnx_final::receipt::invocation_id;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct SandboxDir(PathBuf);
impl Drop for SandboxDir {
	fn drop(&mut self) {
		let _ = fs::remove_dir_all(&self.0);
	}
}

#[test]
fn build_cargo_keeps_program_output_and_binds_the_actual_target_binary() {
	let root = std::env::temp_dir().join(format!("rnx-cargo-route-{}", invocation_id()));
	fs::create_dir(&root).unwrap();
	let _guard = SandboxDir(root.clone());
	fs::create_dir(root.join("src")).unwrap();
	fs::write(
		root.join("Cargo.toml"),
		"[package]\nname='product'\nversion='0.1.0'\nedition='2024'\n",
	)
	.unwrap();
	fs::write(
		root.join("src/main.rs"),
		r#"fn main(){println!("{{\"reason\":\"build-finished\",\"success\":false}}");}
#[test] fn from_actual_cargo(){}"#,
	)
	.unwrap();
	let target = root.join("build");
	assert!(!target.exists());
	let receipts = root.join("build-recipes");
	fs::create_dir(&receipts).unwrap();
	let products = receipts.join("fixture.products");
	let route = json!({"recipe":"fixture","target":target,"products":products});
	let tool = Path::new(env!("CARGO_BIN_EXE_rnx-final"));
	let command = |args: &[&str]| {
		let result = Command::new(tool)
			.current_dir(&root)
			.args([
				"build-cargo",
				&route.to_string(),
				"cargo",
				rnx_final::toolchain::cargo_arg(),
			])
			.args(args)
			.env("CARGO_TARGET_DIR", root.join("foreign-target"))
			.env("CARGO_BUILD_BUILD_DIR", root.join("foreign-build"))
			.output()
			.unwrap();
		assert!(
			result.status.success(),
			"{}",
			String::from_utf8_lossy(&result.stderr)
		);
		String::from_utf8(result.stdout).unwrap()
	};
	let version = Command::new("rustc")
		.args([rnx_final::toolchain::cargo_arg(), "-vV"])
		.output()
		.unwrap();
	assert!(version.status.success());
	let host = std::str::from_utf8(&version.stdout)
		.unwrap()
		.lines()
		.find_map(|l| l.strip_prefix("host: "))
		.unwrap();
	assert_eq!(
		command(&["run", "--offline", "--target", host]).trim(),
		r#"{"reason":"build-finished","success":false}"#
	);
	let binding: Route = serde_json::from_value(route.clone()).unwrap();
	assert_eq!(
		binding.sole_binary().unwrap(),
		binding.binary("product").unwrap()
	);
	assert_eq!(
		binding.binary("product").unwrap(),
		target.join(host).join("debug/product")
	);
	assert!(command(&["test", "--offline", "--", "--list"]).contains("from_actual_cargo: test"));
	assert!(!products.exists());
	fs::write(
		root.join("src/main.rs"),
		"fn main() {} #[test] fn failed() { panic!() }",
	)
	.unwrap();
	let failed = Command::new(tool)
		.current_dir(&root)
		.args([
			"build-cargo",
			&route.to_string(),
			"cargo",
			rnx_final::toolchain::cargo_arg(),
			"test",
			"--offline",
		])
		.output()
		.unwrap();
	assert!(!failed.status.success());
	assert!(!products.exists());
	assert!(!root.join("foreign-target").exists() && !root.join("foreign-build").exists());
	assert!(target.join("CACHEDIR.TAG").is_file());
}
