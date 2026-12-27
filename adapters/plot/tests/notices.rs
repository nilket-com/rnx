//! The notices are those of the packages in both lock files and of the fonts.
#![cfg(unix)]

#[test]
fn the_notices_describe_the_locked_packages() {
	let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
	let checked = std::process::Command::new("bash")
		.arg(root.join("scripts/third-party-notices.sh"))
		.arg("--check")
		.current_dir(root)
		.output()
		.expect("the notices script");
	assert!(
		checked.status.success(),
		"{}{}",
		String::from_utf8_lossy(&checked.stdout),
		String::from_utf8_lossy(&checked.stderr)
	);
}
