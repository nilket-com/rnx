//! Exercise xtask's public verify command with the ADR 0425 scratch pins.
use std::process::Command;

#[test]
fn verify_records_the_selected_checkout_pin() {
	let output = Command::new("bash")
		.args([
			concat!(
				env!("CARGO_MANIFEST_DIR"),
				"/../../../tools/final/tests/toolchain-selection.sh"
			),
			"-",
			env!("CARGO_BIN_EXE_xtask"),
		])
		.output()
		.unwrap();
	assert!(
		output.status.success(),
		"{}\n{}",
		String::from_utf8_lossy(&output.stdout),
		String::from_utf8_lossy(&output.stderr)
	);
}
