//! The selection receipt of every scope matches the Python controller's at
//! ADR 0284's witness revision, except the controller's own policy
//! identity and the working tree's source digest. Development selection
//! uses the same recipes without adding the record's required stages.
mod common;
use common::witness::{WITNESS, expected};
use rnx_final::{catalog, selection};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

#[test]
fn selections_match_the_witness() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("../..")
		.canonicalize()
		.unwrap();
	let out = std::env::temp_dir().join("rnx-final-selection/FINAL-x");
	// Tools as a complete final's launch names them.
	let tools = std::env::temp_dir().join(format!(
		"rnx-final-selection-tools-{}",
		rnx_final::receipt::invocation_id()
	));
	{
		use std::os::unix::fs::PermissionsExt as _;
		std::fs::create_dir_all(tools.join("valgrind/bin")).unwrap();
		std::fs::write(tools.join("valgrind/bin/valgrind"), "#!/bin/sh\n").unwrap();
		std::fs::set_permissions(
			tools.join("valgrind/bin/valgrind"),
			std::fs::Permissions::from_mode(0o755),
		)
		.unwrap();
		std::fs::write(tools.join("python"), "").unwrap();
	}
	let environment: BTreeMap<String, String> = [
		("PATH".to_string(), std::env::var("PATH").unwrap()),
		(
			"RNX_VALGRIND_ROOT".into(),
			tools.join("valgrind").to_string_lossy().into_owned(),
		),
		(
			"RNX_JUPYTER_PYTHON".into(),
			tools.join("python").to_string_lossy().into_owned(),
		),
	]
	.into();
	let tag = {
		use sha2::Digest as _;
		let resolved = std::fs::canonicalize(&out).unwrap_or_else(|_| out.clone());
		rnx_final::pyjson::hex(&sha2::Sha256::digest(resolved.to_string_lossy().as_bytes()))
	};
	let fixture = expected(
		"selection",
		&[
			("<OUT>", &out.to_string_lossy()),
			("<ROOT>", &root.to_string_lossy()),
			("<TOOLS>", &tools.to_string_lossy()),
			("<TAG>", &tag[..16]),
		],
	);
	let source = python_source(&root);
	let scopes = fixture.as_object().unwrap();
	assert_eq!(scopes.len(), 4);
	for (scope, case) in scopes {
		let names: Option<Vec<String>> = serde_json::from_value(case["names"].clone()).unwrap();
		let mut want = case["expected"].clone();
		want["source"] = json!(source);
		if scope == "explicit" {
			let commands = rnx_final::catalog::commands(&out, &root).unwrap();
			let requested = names.as_ref().unwrap().iter().cloned().collect();
			let stages = selection::close_prerequisites(&commands, requested).unwrap();
			want["record"]["required"] = json!([]);
			want["stages"]
				.as_array_mut()
				.unwrap()
				.retain(|row| stages.contains(row[0].as_str().unwrap()));
		}
		let mut actual = selection::select(
			&root,
			&out,
			names.as_deref(),
			WITNESS,
			Some(scope),
			&environment,
		)
		.unwrap();
		actual["policy"] = json!("controller");
		assert_eq!(actual, want, "{scope}");
	}
	// The explicit selection closed over its producer.
	let explicit = selection::select(
		&root,
		&out,
		Some(&["polars-suite".to_string()]),
		WITNESS,
		Some("explicit"),
		&environment,
	)
	.unwrap();
	assert!(
		explicit["stages"]
			.as_array()
			.unwrap()
			.iter()
			.any(|s| s[0] == "polars-inventories")
	);
	let quality =
		selection::select(&root, &out, None, WITNESS, Some("quality"), &environment).unwrap();
	let complete = selection::select(
		&root,
		&out,
		None,
		"4fcb59f176ead616a42091268f9725e1e9f909e5",
		Some("complete"),
		&environment,
	)
	.unwrap();
	let complete_names: Vec<_> = complete["stages"]
		.as_array()
		.unwrap()
		.iter()
		.map(|row| row[0].as_str().unwrap())
		.collect();
	let published: Vec<_> = include_str!("witness/selection-0425.txt").lines().collect();
	assert_eq!(published.len(), 113);
	let mut expected_names = published;
	expected_names.splice(
		61..61,
		["root-tests-builtin-only", "root-tests-no-defaults"],
	);
	for (earlier, later) in [
		("async-test-support", &["rune-integration"][..]),
		(
			"fetch-adapters-candle-Cargo.toml",
			&[
				"fetch-adapters-plot-Cargo.toml",
				"fetch-adapters-plot-core-Cargo.toml",
			],
		),
		(
			"clippy-file-provider",
			&[
				"plot-controls",
				"format-plot",
				"clippy-plot",
				"plot-core-controls",
				"format-plot-core",
				"clippy-plot-core",
			],
		),
	] {
		let at = expected_names.iter().position(|n| *n == earlier).unwrap() + 1;
		expected_names.splice(at..at, later.iter().copied());
	}
	assert_eq!(complete_names, expected_names);

	let commands = catalog::commands(&out, &root).unwrap();
	let formats_and_lints = commands
		.iter()
		.filter(|(name, command)| {
			assert!(complete_names.contains(&name.as_str()));
			if command.first().is_some_and(|program| program == "cargo") {
				return command
					.iter()
					.take(3)
					.any(|word| matches!(word.as_str(), "fmt" | "clippy"));
			}
			if command.get(2).is_some_and(|mode| mode == "clippy") {
				return true;
			}
			command.get(2).is_some_and(|mode| mode == "suite")
				&& catalog::recipes(name, &root).unwrap().iter().any(|args| {
					args.first().is_some_and(|program| program == "cargo")
						&& args
							.iter()
							.take(3)
							.any(|word| matches!(word.as_str(), "fmt" | "clippy"))
				})
		})
		.map(|(name, _)| name.clone())
		.collect();
	let expected = selection::close_prerequisites(&commands, formats_and_lints).unwrap();
	let stages: std::collections::BTreeSet<_> = quality["stages"]
		.as_array()
		.unwrap()
		.iter()
		.map(|row| row[0].as_str().unwrap().to_owned())
		.collect();
	assert_eq!(stages, expected);
	assert_eq!(stages.len(), 56);
	assert_eq!(quality["publication_eligible"], false);

	let names = ["format".to_string(), "lint-package-no-std".to_string()];
	let explicit = selection::select(
		&root,
		&out,
		Some(&names),
		WITNESS,
		Some("explicit"),
		&environment,
	)
	.unwrap();
	let stages: Vec<_> = explicit["stages"]
		.as_array()
		.unwrap()
		.iter()
		.map(|row| row[0].as_str().unwrap())
		.collect();
	assert_eq!(stages, ["format", "lint-package-no-std"]);
	assert_eq!(explicit["record"]["required"], json!([]));
	let _ = std::fs::remove_dir_all(&tools);
}

/// The working tree's source digest as the Python stage protocol computes it.
fn python_source(root: &Path) -> Value {
	let script = "import json, sys; from pathlib import Path; import child_result; print(json.dumps(child_result.source(Path(sys.argv[1]))))";
	let output = std::process::Command::new("python3")
		.args(["-B", "-c", script])
		.arg(root)
		.current_dir(root.join("tools/column"))
		.output()
		.unwrap();
	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn module_rehearsal_is_never_publication_evidence() {
	assert!(!rnx_final::evidence::publication_eligible("module-rehearsal").unwrap_or(false));
}
