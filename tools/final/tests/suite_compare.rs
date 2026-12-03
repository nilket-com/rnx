//! Unit controls for suite test-inventory bijection verification and target
//! directory byte measurement.

use rnx_final::suite_compare::{
	TestId, canonical_base_id, measure_final_metrics, measure_target_dir, parse_added_spec,
	parse_list_output, suite_compare_main, suite_map_main, verify_bijection,
	verify_bijection_with_added,
};
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{SystemTime, UNIX_EPOCH};

fn id(kind: &str, target: &str, name: &str) -> TestId {
	TestId {
		kind: kind.to_owned(),
		target: target.to_owned(),
		name: name.to_owned(),
	}
}

#[test]
fn parse_list_extracts_only_test_lines() {
	let sample = "\
alpha::one: test
beta::two: test
gamma::bench: benchmark
2 tests, 1 benchmark
";
	assert_eq!(parse_list_output(sample), vec!["alpha::one", "beta::two"]);
}

#[test]
fn canonical_base_id_maps_consolidated_suite_modules_one_to_one() {
	assert_eq!(
		canonical_base_id(&id("test", "suite", "dense_alloc::refusals")),
		id("test", "dense_alloc", "refusals")
	);
	assert_eq!(
		canonical_base_id(&id("test", "suite", "a::b::c")),
		id("test", "a", "b::c")
	);
	assert_eq!(
		canonical_base_id(&id("test", "column", "direct")),
		id("test", "column", "direct")
	);
	assert_eq!(
		canonical_base_id(&id("lib", "rnx_polars", "suite::helper")),
		id("lib", "rnx_polars", "suite::helper")
	);
}

#[test]
fn bijection_accepts_exact_consolidated_suite_and_same_ignored_set() {
	let base_all = BTreeSet::from([
		id("lib", "rnx_polars", "unit_a"),
		id("test", "column", "col_a"),
		id("test", "dense_alloc", "refusals"),
		id("test", "regcost", "breakdown"),
	]);
	let base_ign = BTreeSet::from([id("test", "regcost", "breakdown")]);

	let cand_all = BTreeSet::from([
		id("lib", "rnx_polars", "unit_a"),
		id("test", "column", "col_a"),
		id("test", "suite", "dense_alloc::refusals"),
		id("test", "suite", "regcost::breakdown"),
	]);
	let cand_ign = BTreeSet::from([id("test", "suite", "regcost::breakdown")]);

	let report = verify_bijection(&base_all, &base_ign, &cand_all, &cand_ign);
	assert_eq!(report.status, "PASS");
	assert_eq!(report.base_total, 4);
	assert_eq!(report.candidate_total, 4);
	assert_eq!(report.entries.len(), 4);
	assert!(report.missing_from_candidate.is_empty());
	assert!(report.extra_in_candidate.is_empty());
	assert!(report.ignored_only_in_base.is_empty());
	assert!(report.ignored_only_in_candidate.is_empty());
}

#[test]
fn bijection_refuses_missing_extra_duplicate_and_ignored_drift() {
	let base_all = BTreeSet::from([id("test", "alpha", "one"), id("test", "beta", "two")]);
	let base_ign = BTreeSet::from([id("test", "beta", "two")]);

	// Missing beta::two and adding gamma::three.
	let cand_missing = BTreeSet::from([
		id("test", "suite", "alpha::one"),
		id("test", "suite", "gamma::three"),
	]);
	let r1 = verify_bijection(&base_all, &base_ign, &cand_missing, &BTreeSet::new());
	assert_eq!(r1.status, "FAIL");
	assert_eq!(r1.missing_from_candidate, vec![id("test", "beta", "two")]);
	assert_eq!(
		r1.extra_in_candidate,
		vec![id("test", "suite", "gamma::three")]
	);

	// Duplicate mapping: both standalone alpha::one and suite::alpha::one.
	let cand_dup = BTreeSet::from([
		id("test", "alpha", "one"),
		id("test", "suite", "alpha::one"),
		id("test", "suite", "beta::two"),
	]);
	let r2 = verify_bijection(
		&base_all,
		&base_ign,
		&cand_dup,
		&BTreeSet::from([id("test", "suite", "beta::two")]),
	);
	assert_eq!(r2.status, "FAIL");
	assert_eq!(r2.duplicate_mapped_keys, vec![id("test", "alpha", "one")]);

	// Ignored set drift: beta::two un-ignored in candidate.
	let cand_same = BTreeSet::from([
		id("test", "suite", "alpha::one"),
		id("test", "suite", "beta::two"),
	]);
	let r3 = verify_bijection(&base_all, &base_ign, &cand_same, &BTreeSet::new());
	assert_eq!(r3.status, "FAIL");
	assert_eq!(r3.ignored_only_in_base, vec![id("test", "beta", "two")]);
}

#[test]
fn measure_target_dir_deduplicates_hardlinks_and_counts_executables() {
	let stamp = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.unwrap()
		.as_nanos();
	let root = std::env::temp_dir().join(format!("rnx-suite-compare-test-{stamp}"));
	let deps = root.join("debug/deps");
	fs::create_dir_all(&deps).unwrap();

	let bin = deps.join("suite-1234");
	fs::write(&bin, vec![0u8; 4096]).unwrap();
	fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
	let hardlink = root.join("debug/suite-link");
	fs::hard_link(&bin, &hardlink).unwrap();

	let lib = deps.join("libfoo.rlib");
	fs::write(&lib, vec![1u8; 2048]).unwrap();

	let stats = measure_target_dir(&root).unwrap();
	let _ = fs::remove_dir_all(&root);

	assert_eq!(stats.file_count, 2);
	assert_eq!(stats.apparent_bytes, 4096 + 2048);
	assert_eq!(stats.test_executables_count, 1);
	assert_eq!(stats.test_executables_bytes, 4096);
}

struct FixtureDir(std::path::PathBuf);

impl FixtureDir {
	fn new(label: &str) -> Self {
		let path = std::env::temp_dir().join(format!(
			"rnx-final-metrics-{label}-{}",
			rnx_final::receipt::invocation_id()
		));
		fs::create_dir_all(&path).unwrap();
		Self(path)
	}
}

impl Drop for FixtureDir {
	fn drop(&mut self) {
		let _ = fs::remove_dir_all(&self.0);
	}
}

fn write_valid_final_fixture(root: &std::path::Path) {
	fs::write(
		root.join("CLEANUP.json"),
		r#"{"peak_bytes":{"build":64798552064,"memory":987136}}"#,
	)
	.unwrap();
	fs::write(
		root.join("polars-suite.log"),
		"\n   Compiling rnx-polars v0.0.0 (/repo/adapters/polars)
   Compiling rnx v0.0.0 (/repo)
     Running unittests src/lib.rs (target/debug/deps/rnx_polars-1)
     Running unittests src/main.rs (target/debug/deps/rnx_polars-2)
     Running unittests src/bin/fixture.rs (target/debug/deps/rnx_polars_fixture-3)
     Running tests/column.rs (target/debug/deps/column-4)
     Running tests/execution_routing.rs (target/debug/deps/execution_routing-5)
     Running
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.44s
 tests/generated_oracle.rs (target/debug/deps/generated_oracle-6)
     Running tests/suite.rs (target/debug/deps/suite-7)
   Doc-tests rnx_polars
     Running Doc-tests rnx_polars
",
	)
	.unwrap();
	let candle_dir = root.join("suite-adapter-candle");
	fs::create_dir_all(&candle_dir).unwrap();
	fs::write(
		candle_dir.join("0-test.log"),
		"\n   Compiling rnx-candle v0.0.0 (/repo/adapters/candle)
     Running unittests src/lib.rs (target/debug/deps/rnx_candle-1)
     Running unittests src/main.rs (target/debug/deps/rnx_candle-2)
     Running tests/execution_routing.rs (target/debug/deps/execution_routing-3)
     Running tests/suite.rs (target/debug/deps/suite-4)
",
	)
	.unwrap();
	fs::write(
		root.join("adapter-clippy.log"),
		"\n    Checking rnx-polars v0.0.0 (/repo/adapters/polars)
    Checking rnx-candle v0.0.0 (/repo/adapters/candle)
    Checking rnx-file-provider v0.0.0 (/repo/adapters/file-provider)
",
	)
	.unwrap();
}

#[test]
fn final_metrics_counts_peak_bytes_running_executables_and_compile_units() {
	let dir = FixtureDir::new("valid");
	write_valid_final_fixture(&dir.0);

	let metrics = measure_final_metrics(&dir.0).unwrap();
	assert_eq!(metrics.status, "PASS");
	assert_eq!(metrics.peak_build_bytes, 64_798_552_064);
	assert_eq!(metrics.polars_test_executables, 7);
	assert_eq!(metrics.candle_test_executables, 4);
	assert_eq!(metrics.compiling_units, 3);
	assert_eq!(metrics.checking_units, 3);
	assert_eq!(metrics.total_compile_check_units, 6);
	assert_eq!(metrics.log_files_scanned, 3);
}

#[test]
fn final_metrics_fails_closed_on_missing_or_empty_required_inputs() {
	// Missing CLEANUP.json.
	{
		let dir = FixtureDir::new("no-cleanup");
		write_valid_final_fixture(&dir.0);
		fs::remove_file(dir.0.join("CLEANUP.json")).unwrap();
		assert!(measure_final_metrics(&dir.0).is_err());
	}

	// Zero or missing peak_bytes.build.
	{
		let dir = FixtureDir::new("zero-peak");
		write_valid_final_fixture(&dir.0);
		fs::write(dir.0.join("CLEANUP.json"), r#"{"peak_bytes":{"build":0}}"#).unwrap();
		assert!(measure_final_metrics(&dir.0).is_err());
	}

	// Missing polars-suite.log.
	{
		let dir = FixtureDir::new("no-polars");
		write_valid_final_fixture(&dir.0);
		fs::remove_file(dir.0.join("polars-suite.log")).unwrap();
		assert!(measure_final_metrics(&dir.0).is_err());
	}

	// Missing suite-adapter-candle/0-test.log.
	{
		let dir = FixtureDir::new("no-candle");
		write_valid_final_fixture(&dir.0);
		fs::remove_file(dir.0.join("suite-adapter-candle/0-test.log")).unwrap();
		assert!(measure_final_metrics(&dir.0).is_err());
	}

	// Empty or non-test Running lines in polars-suite.log.
	{
		let dir = FixtureDir::new("empty-polars");
		write_valid_final_fixture(&dir.0);
		fs::write(
			dir.0.join("polars-suite.log"),
			"   Compiling rnx-polars v0.0.0\n     Running Doc-tests rnx_polars\n",
		)
		.unwrap();
		assert!(measure_final_metrics(&dir.0).is_err());
	}

	// Empty suite-adapter-candle/0-test.log.
	{
		let dir = FixtureDir::new("empty-candle");
		write_valid_final_fixture(&dir.0);
		fs::write(dir.0.join("suite-adapter-candle/0-test.log"), "").unwrap();
		assert!(measure_final_metrics(&dir.0).is_err());
	}

	// Zero Compiling and Checking lines across all logs.
	{
		let dir = FixtureDir::new("no-compile-units");
		write_valid_final_fixture(&dir.0);
		fs::write(
			dir.0.join("polars-suite.log"),
			"     Running unittests src/lib.rs (target/debug/deps/rnx_polars-1)\n",
		)
		.unwrap();
		fs::write(
			dir.0.join("suite-adapter-candle/0-test.log"),
			"     Running unittests src/lib.rs (target/debug/deps/rnx_candle-1)\n",
		)
		.unwrap();
		fs::write(dir.0.join("adapter-clippy.log"), "Finished dev profile\n").unwrap();
		assert!(measure_final_metrics(&dir.0).is_err());
	}
}

#[test]
fn suite_map_and_suite_compare_require_explicit_base() {
	let dir = FixtureDir::new("missing-base");
	let map_err = suite_map_main(&[], &dir.0).unwrap_err().to_string();
	assert!(map_err.contains("--base"), "{map_err}");
	let cmp_err = suite_compare_main(&[], &dir.0).unwrap_err().to_string();
	assert!(cmp_err.contains("--base"), "{cmp_err}");
}

#[test]
fn bijection_with_added_accepts_declared_new_test_and_fails_closed_both_ways() {
	assert!(parse_added_spec("no_separator").is_err());
	assert!(parse_added_spec("::missing_target").is_err());
	assert!(parse_added_spec("missing_name::").is_err());
	assert_eq!(
		parse_added_spec("suite::isolation_audit::check").unwrap(),
		("suite".to_owned(), "isolation_audit::check".to_owned())
	);

	let base_all = BTreeSet::from([id("test", "alpha", "one"), id("test", "beta", "two")]);
	let base_ign = BTreeSet::new();
	let cand_with_new = BTreeSet::from([
		id("test", "suite", "alpha::one"),
		id("test", "suite", "beta::two"),
		id("test", "suite", "isolation_audit::check"),
	]);

	// Undeclared addition still fails.
	let undeclared = verify_bijection(&base_all, &base_ign, &cand_with_new, &BTreeSet::new());
	assert_eq!(undeclared.status, "FAIL");
	assert_eq!(undeclared.extra_in_candidate.len(), 1);

	// Declared addition present in candidate and absent in base passes.
	let declared = BTreeSet::from([("suite".to_owned(), "isolation_audit::check".to_owned())]);
	let accepted = verify_bijection_with_added(
		&base_all,
		&base_ign,
		&cand_with_new,
		&BTreeSet::new(),
		&declared,
	);
	assert_eq!(accepted.status, "PASS");
	assert_eq!(accepted.base_total, 2);
	assert_eq!(accepted.candidate_total, 3);
	assert_eq!(accepted.entries.len(), 2);
	assert_eq!(
		accepted.declared_additions,
		vec![id("test", "suite", "isolation_audit::check")]
	);

	// Direction 1 fail-closed: declared addition missing from candidate.
	let cand_without_new = BTreeSet::from([
		id("test", "suite", "alpha::one"),
		id("test", "suite", "beta::two"),
	]);
	let missing = verify_bijection_with_added(
		&base_all,
		&base_ign,
		&cand_without_new,
		&BTreeSet::new(),
		&declared,
	);
	assert_eq!(missing.status, "FAIL");
	assert_eq!(
		missing.declared_additions_missing_from_candidate,
		vec!["suite::isolation_audit::check"]
	);

	// Direction 2 fail-closed: declared addition already present in base.
	let existing_declared = BTreeSet::from([("suite".to_owned(), "alpha::one".to_owned())]);
	let present_in_base = verify_bijection_with_added(
		&base_all,
		&base_ign,
		&cand_without_new,
		&BTreeSet::new(),
		&existing_declared,
	);
	assert_eq!(present_in_base.status, "FAIL");
	assert_eq!(
		present_in_base.declared_additions_present_in_base,
		vec!["suite::alpha::one"]
	);
}
