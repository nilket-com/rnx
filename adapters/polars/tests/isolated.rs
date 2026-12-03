//! Re-execute a process-sensitive test in a fresh single-threaded child process
//! of this test binary so global allocator observations, engine counters, and
//! process-wide test limits remain isolated from sibling tests.

use std::ffi::OsStr;
use std::process::Command;

const MARKER: &str = "RNX_ISOLATED_TEST_CHILD";

/// Returns `true` after delegating `module::test_fn` to a fresh child process,
/// or `false` when already executing inside that child process.
pub(crate) fn delegated(module: &str, test_fn: &str) -> bool {
	let full = match module.split_once("::") {
		Some((_, rest)) => format!("{rest}::{test_fn}"),
		None => test_fn.to_owned(),
	};
	if std::env::var_os(MARKER).as_deref() == Some(OsStr::new(&full)) {
		return false;
	}
	let exe = std::env::current_exe().expect("current test executable");
	let output = Command::new(exe)
		.args([
			"--exact",
			&full,
			"--test-threads=1",
			"--include-ignored",
			"--nocapture",
		])
		.env(MARKER, &full)
		.output()
		.expect("spawn isolated test child");
	if !output.stderr.is_empty() {
		eprint!("{}", String::from_utf8_lossy(&output.stderr));
	}
	let stdout = String::from_utf8_lossy(&output.stdout);
	assert!(
		output.status.success() && stdout.contains("test result: ok. 1 passed; 0 failed;"),
		"isolated child for {full} failed (status {:?})\nstdout:\n{stdout}\nstderr:\n{}",
		output.status.code(),
		String::from_utf8_lossy(&output.stderr),
	);
	true
}
