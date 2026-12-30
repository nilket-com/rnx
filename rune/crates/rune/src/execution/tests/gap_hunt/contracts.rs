//! One operator entry for every frozen contract, including both engine modes.
//! Requires a new GAP_OUT. GAP_EXTERNAL can override the bundled S0 corpus.
//! GAP_JOBS sets the maximum number of concurrent children (default 1).
//! Run this ignored test by its exact name with --nocapture. Each subprocess
//! retains stdout/stderr and must echo its actual engine and frozen row count.

use std::{env, fs, path::PathBuf, process::Command};

// Match the xtask pins even when this ignored test is invoked directly.
// A directory with the right row count can still contain different scripts.
fn check_s0_export(external: &std::path::Path) {
	use sha2::{Digest, Sha256};
	let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("../../tools/xtask/fixtures/native/EXTERNAL-EXPORT.json");
	let pins: serde_json::Value = serde_json::from_slice(&fs::read(manifest).unwrap()).unwrap();
	let files = pins["files"].as_object().unwrap();
	let mut paths = std::vec::Vec::new();
	super::discover(external, &mut paths);
	assert_eq!(paths.len(), files.len(), "S0 script count");
	for (name, expected) in files {
		let path = external.join(name);
		assert!(paths.contains(&path), "missing S0 script {name}");
		let digest = super::hex(&Sha256::digest(fs::read(path).unwrap()));
		assert_eq!(expected.as_str(), Some(digest.as_str()), "S0 script {name}");
	}
}

#[test]
#[ignore = "full frozen contracts and S0: explicit operator run, requires GAP_OUT"]
fn all_frozen_contracts() {
	let out = PathBuf::from(env::var_os("GAP_OUT").expect("new GAP_OUT required"));
	let external = super::s0_external();
	check_s0_export(&external);
	fs::create_dir(&out).expect("new GAP_OUT required");
	let executable = env::current_exe().unwrap();
	let mut completed = std::string::String::new();
	let checks = [
		(
			"differential",
			"differential::differential_full_corpus",
			"both",
			675,
		),
		(
			"comparison-execution",
			"gap_hunt::comparison_contract",
			"fresh",
			3594,
		),
		("index-execution", "gap_hunt::index_contract", "fresh", 1035),
		(
			"field-execution",
			"gap_hunt::field_iter::contract",
			"fresh",
			228,
		),
		(
			"len-execution",
			"gap_hunt::len_clone::contract",
			"fresh",
			310,
		),
		(
			"global-both",
			"gap_hunt::len_clone::global_contract",
			"both",
			39,
		),
		(
			"range-execution",
			"gap_hunt::range_index::contract",
			"fresh",
			522,
		),
		(
			"endpoints-execution",
			"gap_hunt::range_index::endpoint_contract",
			"fresh",
			100,
		),
		(
			"assertions-execution",
			"gap_hunt::assertions::contract",
			"fresh",
			178,
		),
		(
			"result-patterns-execution",
			"gap_hunt::patterns::result_supplement::contract",
			"fresh",
			264,
		),
		(
			"patterns-execution",
			"gap_hunt::patterns::contract",
			"fresh",
			348,
		),
		(
			"host-execution",
			"gap_hunt::host_bridge::contract::contract",
			"fresh",
			144,
		),
		(
			"format-specs-execution",
			"gap_hunt::format_specs::contract",
			"fresh",
			266,
		),
		(
			"scalar-methods-execution",
			"gap_hunt::scalar_methods::contract",
			"fresh",
			199,
		),
		(
			"scalar-supplement-execution",
			"gap_hunt::scalar_methods_supplement::contract",
			"fresh",
			7,
		),
		(
			"deferred-index-execution",
			"gap_hunt::deferred_index::contract",
			"fresh",
			318,
		),
		(
			"tuple-let-execution",
			"gap_hunt::tuple_let::contract",
			"fresh",
			98,
		),
		("s0", "gap_hunt::corpus", "both", 639),
		(
			"output-execution",
			"gap_hunt::output_macros::contract",
			"fresh",
			367,
		),
	];
	let jobs = env::var("GAP_JOBS")
		.map(|v| v.parse::<usize>().expect("positive integer GAP_JOBS"))
		.unwrap_or(1);
	assert!(jobs > 0, "GAP_JOBS must be positive");
	let run = |(name, test, engine, rows): (&str, &str, &str, usize)| {
		let full_name = std::format!("execution::tests::{test}");
		let result = Command::new(&executable)
			.args(["--include-ignored", "--exact", &full_name, "--nocapture"])
			.env("GAP_OUT", out.join(name))
			.env("GAP_EXTERNAL", &external)
			.env("GAP_COMPARE_ENGINE", engine)
			.output()
			.unwrap();
		fs::write(out.join(std::format!("{name}.stdout")), &result.stdout).unwrap();
		fs::write(out.join(std::format!("{name}.stderr")), &result.stderr).unwrap();
		// A renamed test must not silently become a successful zero-test run.
		let stdout = std::string::String::from_utf8_lossy(&result.stdout);
		assert!(
			stdout.contains("1 passed; 0 failed"),
			"{name}: no passing test"
		);
		assert!(result.status.success(), "{name}: {:?}", result.status);
		assert_eq!(
			stdout
				.lines()
				.filter(|line| *line == std::format!("CONTRACT ENGINE {engine}"))
				.count(),
			1,
			"{name}: engine echo"
		);
		assert_eq!(
			stdout
				.lines()
				.filter(|line| *line == std::format!("CONTRACT ROWS {rows}"))
				.count(),
			1,
			"{name}: row count echo"
		);
	};
	// Keep the receipt order stable even when faster checks finish first.
	let next = std::sync::atomic::AtomicUsize::new(0);
	std::thread::scope(|scope| {
		for _ in 0..jobs.min(checks.len()) {
			scope.spawn(|| {
				while let Some(&check) =
					checks.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
				{
					run(check);
				}
			});
		}
	});
	for (name, ..) in checks {
		completed.push_str(name);
		completed.push('\n');
		std::println!("PASS {name}");
	}
	fs::write(out.join("COMPLETED"), completed).unwrap();
}
