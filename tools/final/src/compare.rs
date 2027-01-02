//! Reproducibility between two finals of one candidate: two Rust finals,
//! or a Rust final and one the retired Python controller wrote. Every receipt is read as its type and compared whole,
//! after substituting each final's own paths; only the run-specific paths
//! listed here are excluded, each by its exact place in its receipt. A
//! missing receipt, a broken binding or any other difference fails.
use crate::receipt::{Field, digest};
use crate::types::{self, Acceptance, ChildResult, FinalResult, Kind, Manifest, Selection};
use anyhow::{Context as _, Result};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::compare_oracle as oracle;
use crate::compare_route as route;
use crate::host_contract;

/// Run-specific places in a stage child's validation receipt.
pub const CHILD_RUN_SPECIFIC: [&str; 12] = [
	"context.invocation",
	// The declared values are compared through ENVIRONMENTS.json instead.
	"context.environment.sha256",
	"context.existing_results",
	"seconds",
	"cleanup_seconds",
	"cleanup[].seconds",
	"cleanup[].sha256",
	"artifacts.*",
	"producer.context",
	"producer.invocation",
	"producer.sha256",
	"failure.sha256",
];

/// Run-specific places in a producer's own semantic receipt: times, log
/// digests and the binding to this run's validation context.
pub const SEMANTIC_RUN_SPECIFIC: [&str; 8] = [
	"validation_context",
	"seconds",
	"artifacts.*",
	"contracts.seconds",
	"contracts.cases[].seconds",
	"contracts.cases[].artifacts.*",
	"contracts.cases[].child_maxima[].max_wall_s",
	"contracts.cases[].child_maxima[].max_cpu_s",
];

/// Further run-specific places in the cross verifier's receipt only:
/// binaries and metadata built in its own directory (not byte-reproducible
/// across directories), its owned build's accounting, and times; found by
/// diffing two runs of one tree. No other producer's fields are excused.
pub const CROSS_RUN_SPECIFIC: [&str; 16] = [
	"binding.artifact.executable_sha256",
	"binding.artifact.stream_sha256",
	"binding.binary_copy_sha256",
	"binding.dependencies.metadata_sha256",
	"binding.executable_sha256",
	"cleanup.allocated_file_bytes",
	"cleanup.logical_file_bytes",
	"cleanup.owner.invocation",
	"cleanup.owner.parent_inode",
	"cleanup.retained.*",
	"cleanup.seconds",
	"results.census.binary_sha256",
	"results.census.runs[].seconds",
	"results.census.seconds",
	"results.enrollment.child_binary_sha256",
	"results.enrollment.seconds",
];

/// Further run-specific places in the fixed-route screen's receipt only:
/// its binaries, profiles and anchor key are built and captured inside the
/// final's own directory, so their digests differ in any two finals; and
/// its anchor build's times.
pub const FIXED_ROUTE_RUN_SPECIFIC: [&str; 19] = [
	"anchor_cache.anchor_build_seconds",
	"anchor_cache.anchor_total_seconds",
	"anchor_cache.key",
	"baseline.artifacts.*",
	"baseline.binary_sha256",
	"baseline.capture_key",
	"baseline.records[].profile_sha256",
	"candidate.artifacts.*",
	"candidate.binary_sha256",
	"candidate.capture_key",
	"candidate.records[].profile_sha256",
	"baseline.records[].boundary.thread",
	"candidate.records[].boundary.thread",
	"baseline.records[].phases.*.profile_sha256",
	"candidate.records[].phases.*.profile_sha256",
	"baseline.records[].boundary_sha256",
	"candidate.records[].boundary_sha256",
	"baseline.records[].stderr_sha256",
	"candidate.records[].stderr_sha256",
];

/// The fixed-route screen's counts and the values derived from them. They
/// are left out of the whole-receipt comparison and checked by `route`
/// instead: each screen's derived values against its own counts, and the
/// counts exactly at one path length, with one named bounded case.
pub const FIXED_ROUTE_COUNTS: [&str; 15] = [
	"baseline.records[].accounting",
	"candidate.records[].accounting",
	"per_record[].B1",
	"per_record[].B5",
	"per_record[].C1",
	"per_record[].C5",
	"cumulative[].B1",
	"cumulative[].B5",
	"cumulative[].C1",
	"cumulative[].C5",
	"dynamic[].Ir",
	"baseline.records[].phases.*.accounting",
	"candidate.records[].phases.*.accounting",
	"per_record[].phases",
	"cumulative[].phases",
];

/// The Jupyter controls' receipt binds each nested check's own receipt by
/// digest; that receipt carries its run's invocation, so the digest is
/// run-specific and the receipts themselves are compared instead
/// (`nested_checks`).
pub const JUPYTER_RUN_SPECIFIC: [&str; 1] = ["checks[].validation.sha256"];

/// Run-specific handoff paths and digests in `rune-suite` and
/// `rune-contracts-exclusive` receipts: the shared handoff receipt carries
/// `seconds`, so its digest varies across runs.
pub const RUNE_CONTRACTS_RUN_SPECIFIC: [&str; 5] = [
	"contracts.binary",
	"contracts.binary_receipt",
	"contracts.binary_receipt_sha256",
	"contracts.handoff_sha256",
	"contracts.handoff_result_sha256",
];

/// The run-specific places of one producer's receipt.
fn semantic_run_specific(stage: &str) -> Vec<&'static str> {
	let mut places = SEMANTIC_RUN_SPECIFIC.to_vec();
	match stage {
		"cross" => places.extend(CROSS_RUN_SPECIFIC),
		"fixed-route" => {
			places.extend(FIXED_ROUTE_RUN_SPECIFIC);
			places.extend(FIXED_ROUTE_COUNTS);
		}
		"jupyter-kernel" => places.extend(JUPYTER_RUN_SPECIFIC),
		"rune-suite" | "rune-contracts-exclusive" => places.extend(RUNE_CONTRACTS_RUN_SPECIFIC),
		_ => {}
	}
	places
}

/// The run-specific places of one stage's validation receipt. The Polars
/// suite's oracle report is compared row by row instead of by digest.
fn child_run_specific(stage: &str) -> Vec<&'static str> {
	let mut places = CHILD_RUN_SPECIFIC.to_vec();
	if stage == "polars-suite" {
		places.push("declared_output.actual_sha256");
	}
	places
}

/// The oracle report, verified against its declared digest, with each
/// unordered row's output in its canonical form (`oracle`).
fn oracle_report(f: &Final, row: &ChildResult, hosts: bool) -> Result<Option<Value>> {
	let Some(output) = row.declared_output.value() else {
		return Ok(None);
	};
	let path = f.receipt_path(&output.archive);
	anyhow::ensure!(
		digest(&path)? == output.actual_sha256,
		"polars-suite: oracle report differs from its declared digest"
	);
	let mut report: Value = serde_json::from_slice(&std::fs::read(&path)?)?;
	oracle::canonicalize(&mut report);
	if hosts {
		let pool = f.host_pool()?;
		let cpus = pool["cpu_affinity"]
			.as_array()
			.context("missing validated CPU affinity")?;
		host_contract::oracle(&mut report, cpus.len() as u64)?;
		Ok(Some(report))
	} else {
		Ok(Some(f.normalize(&report)))
	}
}

/// Run-specific places in the selection: this final's directory and the
/// controller's own policy identity.
pub const SELECTION_RUN_SPECIFIC: [&str; 2] = ["out", "policy"];

/// Run-specific places in the verdict: times, this run's terminal record
/// digests, free space, and the finalization's own bindings to them.
pub const RESULT_RUN_SPECIFIC: [&str; 8] = [
	"seconds",
	"records",
	"free_bytes_before",
	"free_bytes_after",
	"finalization.selection",
	"finalization.durations",
	"finalization.evidence",
	"remote_context",
];

/// One final, with what makes a path its own.
struct Final {
	out: PathBuf,
	selection: Selection,
	result: FinalResult,
	acceptance: Acceptance,
	environments: BTreeMap<String, BTreeMap<String, String>>,
	substitutions: Vec<(String, &'static str)>,
}

impl Final {
	fn load(out: &Path) -> Result<Self> {
		let selection: Selection = types::read(&out.join("SELECTION.json"))?;
		let result: FinalResult = types::read(&out.join("RESULT.json"))?;
		// Everything compared is bound to the verdict's terminal records.
		for name in ["ACCEPTANCE", "MANIFEST", "RELEASE", "ENVIRONMENTS"] {
			let recorded = result.records.get(name).with_context(|| {
				format!("{}: terminal record {name} is not bound", out.display())
			})?;
			anyhow::ensure!(
				digest(&out.join(format!("{name}.json")))? == *recorded,
				"{}: {name} differs from its terminal record",
				out.display()
			);
		}
		if result.status == types::Status::Pass {
			crate::evidence::revalidate(out)?;
		}
		let acceptance: Acceptance = types::read(&out.join("ACCEPTANCE.json"))?;
		// A declared schedule is validated on its own; its times and choices
		// are this run's, not a parity field.
		crate::evidence::check_schedule(out, &result, &acceptance)?;
		let manifest: Manifest = types::read(&out.join("MANIFEST.json"))?;
		let environments = types::read(&out.join("ENVIRONMENTS.json"))?;
		static OWNER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9a-f]{32})-").unwrap());
		let mut substitutions = Vec::new();
		// The cross verifier's directory is derived from the final's; it goes first.
		for (_, command) in &selection.stages {
			if let Some(i) = command.iter().position(|a| a == "--out")
				&& let Some(parent) = command
					.get(i + 1)
					.filter(|o| o.contains("rnx-verify"))
					.and_then(|o| Path::new(o).parent())
			{
				substitutions.push((parent.to_string_lossy().into_owned(), "<CROSS>"));
			}
		}
		substitutions.push((selection.out.clone(), "<OUT>"));
		if let Some(id) = manifest.roots.iter().find_map(|r| {
			Path::new(&r.owner.path).file_name().and_then(|n| {
				OWNER
					.captures(&n.to_string_lossy())
					.map(|c| c[1].to_owned())
			})
		}) {
			substitutions.push((id, "<OWNER>"));
		}
		Ok(Self {
			out: out.to_owned(),
			selection,
			result,
			acceptance,
			environments,
			substitutions,
		})
	}

	fn substitute(&self, text: &str) -> String {
		self.substitutions
			.iter()
			.fold(text.to_owned(), |text, (from, to)| {
				text.replace(from.as_str(), to)
			})
	}

	fn host_pool(&self) -> Result<Value> {
		let schedule: Value =
			serde_json::from_slice(&std::fs::read(self.out.join("SCHEDULE.json"))?)?;
		Ok(schedule["pool"].clone())
	}

	/// A receipt with this final's paths substituted in every string and key.
	fn normalize(&self, value: &Value) -> Value {
		match value {
			Value::String(text) => Value::String(self.substitute(text)),
			Value::Array(items) => Value::Array(items.iter().map(|v| self.normalize(v)).collect()),
			Value::Object(map) => Value::Object(
				map.iter()
					.map(|(k, v)| (self.substitute(k), self.normalize(v)))
					.collect(),
			),
			other => other.clone(),
		}
	}

	/// The copy of a receipt usually lives at the published path. A
	/// transported final may have an alternate location for that subtree.
	fn receipt_path(&self, raw: &str) -> PathBuf {
		let original = Path::new(raw);
		match original.strip_prefix(&self.selection.out) {
			Ok(relative) => self.out.join(relative),
			Err(_) => original.to_owned(),
		}
	}

	/// The stage's validation receipt, bound to its acceptance row.
	fn stage(&self, name: &str) -> Result<ChildResult> {
		let row = self
			.acceptance
			.checks
			.iter()
			.find(|c| c.name == name)
			.with_context(|| format!("{name}: no acceptance row"))?;
		let validation = row
			.validation
			.as_ref()
			.with_context(|| format!("{name}: no validation receipt"))?;
		let path = self.receipt_path(&validation.path);
		anyhow::ensure!(
			digest(&path).with_context(|| format!("{name}: validation receipt missing"))?
				== validation.sha256,
			"{name}: validation receipt differs from its acceptance binding"
		);
		if let Field::Value(finalization) = &self.acceptance.finalization {
			anyhow::ensure!(
				finalization.evidence.get(name) == Some(validation),
				"{name}: finalization evidence differs from the acceptance row"
			);
		}
		types::read(&path)
	}

	/// The producer's own receipt, from where it ran or as retained before
	/// release, bound to the digest its validation recorded.
	fn semantic(&self, name: &str, row: &ChildResult) -> Result<Option<Value>> {
		let context = row
			.context
			.value()
			.with_context(|| format!("{name}: no context"))?;
		if context.kind != Kind::Producer {
			return Ok(None);
		}
		let binding = row
			.producer
			.value()
			.with_context(|| format!("{name}: producer without a binding"))?;
		let original = self.receipt_path(&binding.receipt);
		let path = if original.is_file() {
			original
		} else {
			self.out
				.join("retained")
				.join(format!("{name}-RESULT.json"))
		};
		anyhow::ensure!(
			digest(&path)
				.with_context(|| format!("{name}: producer receipt missing after release"))?
				== binding.sha256,
			"{name}: producer receipt differs from its binding"
		);
		Ok(Some(serde_json::from_slice(&std::fs::read(&path)?)?))
	}
}

/// Replace every listed place with a marker; keys stay, so a missing or an
/// extra one still differs.
fn exclude(value: &mut Value, patterns: &[&str]) {
	for pattern in patterns {
		let segments: Vec<&str> = pattern.split('.').collect();
		mark(value, &segments);
	}
}

fn mark(value: &mut Value, segments: &[&str]) {
	let Some((first, rest)) = segments.split_first() else {
		*value = json!("<RUN>");
		return;
	};
	let (key, each) = match first.strip_suffix("[]") {
		Some(key) => (key, true),
		None => (*first, false),
	};
	let Value::Object(map) = value else { return };
	let targets: Vec<String> = if key == "*" {
		map.keys().cloned().collect()
	} else if map.contains_key(key) {
		vec![key.to_owned()]
	} else {
		vec![]
	};
	for target in targets {
		let Some(child) = map.get_mut(&target) else {
			continue;
		};
		if each {
			if let Value::Array(items) = child {
				for item in items {
					mark(item, rest);
				}
			}
		} else {
			mark(child, rest);
		}
	}
}

/// Every place two values differ, by path.
fn differ(path: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
	match (a, b) {
		(Value::Object(x), Value::Object(y)) => {
			let keys: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
			for key in keys {
				match (x.get(key), y.get(key)) {
					(Some(p), Some(q)) => differ(&format!("{path}.{key}"), p, q, out),
					(p, _) => out.push(format!(
						"{path}.{key}: in the {} final only",
						if p.is_some() { "first" } else { "second" }
					)),
				}
			}
		}
		(Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
			for (i, (p, q)) in x.iter().zip(y).enumerate() {
				differ(&format!("{path}[{i}]"), p, q, out);
			}
		}
		_ if a != b => out.push(format!("{path}: {} != {}", brief(a), brief(b))),
		_ => {}
	}
}

fn brief(value: &Value) -> String {
	let text = value.to_string();
	match text.char_indices().nth(300) {
		Some((i, _)) => format!("{}...", &text[..i]),
		None => text,
	}
}

fn comparable<T: serde::Serialize>(final_: &Final, value: &T, patterns: &[&str]) -> Result<Value> {
	let mut value = final_.normalize(&serde_json::to_value(value)?);
	exclude(&mut value, patterns);
	Ok(value)
}

fn host_view<T: serde::Serialize>(
	final_: &Final,
	value: &T,
	patterns: &[&str],
	scope: Option<&str>,
) -> Result<Value> {
	let Some(scope) = scope else {
		return comparable(final_, value, patterns);
	};
	let mut value = serde_json::to_value(value)?;
	host_contract::require_fields(scope, &value)?;
	host_contract::tokens(&mut value, scope, &final_.substitutions)?;
	if scope == "fixed-route" {
		host_contract::record_threads(&mut value)?;
	}
	if scope == "cross" {
		let pool = final_.host_pool()?;
		host_contract::cross_pool(
			&value,
			pool["effective_width"]
				.as_u64()
				.context("missing validated pool width")?,
		)?;
	}
	for field in patterns {
		match *field {
			"artifacts.*" => host_contract::digest_inventory(&mut value, "artifacts")?,
			"contracts.cases[].artifacts.*" => {
				host_contract::digest_inventory(&mut value, "contracts.cases[].artifacts")?
			}
			"baseline.artifacts.*" => {
				host_contract::digest_inventory(&mut value, "baseline.artifacts")?
			}
			"candidate.artifacts.*" => {
				host_contract::digest_inventory(&mut value, "candidate.artifacts")?
			}
			"cleanup.retained.*" => {
				host_contract::digest_inventory(&mut value, "cleanup.retained")?
			}
			"baseline.records[].phases.*.profile_sha256" => exclude(
				&mut value,
				&[
					"baseline.records[].phases.setup.profile_sha256",
					"baseline.records[].phases.execution.profile_sha256",
				],
			),
			"candidate.records[].phases.*.profile_sha256" => exclude(
				&mut value,
				&[
					"candidate.records[].phases.setup.profile_sha256",
					"candidate.records[].phases.execution.profile_sha256",
				],
			),
			"baseline.records[].phases.*.accounting" => exclude(
				&mut value,
				&[
					"baseline.records[].phases.setup.accounting",
					"baseline.records[].phases.execution.accounting",
				],
			),
			"candidate.records[].phases.*.accounting" => exclude(
				&mut value,
				&[
					"candidate.records[].phases.setup.accounting",
					"candidate.records[].phases.execution.accounting",
				],
			),
			"baseline.records[].boundary.thread" | "candidate.records[].boundary.thread" => {}
			"remote_context" => exclude(&mut value, &["remote_context.host"]),
			path => {
				anyhow::ensure!(
					!path.contains('*'),
					"unlisted host comparison wildcard {path}"
				);
				exclude(&mut value, &[path]);
			}
		}
	}
	Ok(value)
}

/// Verify each `rune-suite` check's `discovered` list and `{i}-test.log`
/// artifact digest, then extract its ignored test names in sorted order.
pub fn verified_rune_suite_ignored(suite_dir: &Path, receipt: &Value) -> Result<Vec<Vec<String>>> {
	let checks = receipt
		.get("checks")
		.and_then(Value::as_array)
		.context("rune-suite receipt missing checks array")?;
	let artifacts = receipt
		.get("artifacts")
		.and_then(Value::as_object)
		.context("rune-suite receipt missing artifacts map")?;
	let mut per_check = Vec::with_capacity(checks.len());
	for (i, check) in checks.iter().enumerate() {
		let disc_arr = check
			.get("discovered")
			.and_then(Value::as_array)
			.with_context(|| format!("rune-suite check {i} missing discovered array"))?;
		let mut disc = Vec::with_capacity(disc_arr.len());
		for entry in disc_arr {
			let name = entry.as_str().with_context(|| {
				format!("rune-suite check {i} discovered entry is not a string")
			})?;
			disc.push(name.to_owned());
		}
		let log_name = format!("{i}-test.log");
		let matches: Vec<&Value> = artifacts
			.iter()
			.filter(|(k, _)| Path::new(k).file_name() == Some(log_name.as_ref()))
			.map(|(_, v)| v)
			.collect();
		anyhow::ensure!(
			matches.len() == 1,
			"rune-suite receipt expected one bound artifact for {log_name}, found {}",
			matches.len()
		);
		let expected_sha = matches[0].as_str().with_context(|| {
			format!("rune-suite artifact digest for {log_name} is not a string")
		})?;
		let log_path = suite_dir.join(&log_name);
		let bytes =
			std::fs::read(&log_path).with_context(|| format!("read {}", log_path.display()))?;
		let actual_sha: String = <sha2::Sha256 as sha2::Digest>::digest(&bytes)
			.iter()
			.map(|b| format!("{b:02x}"))
			.collect();
		anyhow::ensure!(
			actual_sha == expected_sha,
			"rune-suite {log_name} differs from its bound artifact digest"
		);
		let text = std::str::from_utf8(&bytes)
			.with_context(|| format!("decode UTF-8 {}", log_path.display()))?;
		per_check.push(crate::rune_suite::ignored_tests_in_log(&disc, text));
	}
	Ok(per_check)
}

/// Extract a comparable, run-agnostic view of one native contract case row.
fn comparable_contract_case(case: &Value) -> Value {
	let mut copy = case.clone();
	exclude(
		&mut copy,
		&[
			"seconds",
			"artifacts.*",
			"child_maxima[].max_wall_s",
			"child_maxima[].max_cpu_s",
		],
	);
	copy
}

/// Extract and cross-check the complete native contract case table from
/// already-loaded producer receipts (`rune-suite`, and `rune-contracts-exclusive`
/// when present in the ADR 0407 split layout).
fn extract_native_contracts(suite: &Value, exclusive: Option<&Value>) -> Result<Value> {
	let suite_contracts = suite
		.get("contracts")
		.context("rune-suite RESULT.json missing contracts")?;
	if let Some(exclusive) = exclusive {
		let ex_contracts = exclusive
			.get("contracts")
			.context("rune-contracts-exclusive RESULT.json missing contracts")?;
		anyhow::ensure!(
			suite_contracts.get("manifest_sha256") == ex_contracts.get("manifest_sha256"),
			"rune-suite and rune-contracts-exclusive manifest_sha256 differ"
		);
		anyhow::ensure!(
			suite_contracts.get("binary_sha256") == ex_contracts.get("binary_sha256"),
			"rune-suite and rune-contracts-exclusive binary_sha256 differ"
		);
		anyhow::ensure!(
			suite_contracts.get("source") == ex_contracts.get("source"),
			"rune-suite and rune-contracts-exclusive source differ"
		);
		let shared_cases = suite_contracts
			.get("cases")
			.and_then(Value::as_array)
			.context("rune-suite contracts missing cases")?;
		let combined_cases = ex_contracts
			.get("cases")
			.and_then(Value::as_array)
			.context("rune-contracts-exclusive contracts missing cases")?;
		let by_name: BTreeMap<&str, &Value> = combined_cases
			.iter()
			.filter_map(|c| c.get("name").and_then(Value::as_str).map(|n| (n, c)))
			.collect();
		for shared in shared_cases {
			let name = shared
				.get("name")
				.and_then(Value::as_str)
				.context("shared contract case missing name")?;
			let combined = by_name
				.get(name)
				.with_context(|| format!("rune-contracts-exclusive missing shared case {name}"))?;
			anyhow::ensure!(
				comparable_contract_case(shared) == comparable_contract_case(combined),
				"shared contract case {name} differs between rune-suite and rune-contracts-exclusive"
			);
		}
		let cases: Vec<Value> = combined_cases
			.iter()
			.map(comparable_contract_case)
			.collect();
		Ok(json!({
			"layout": "split",
			"manifest_sha256": ex_contracts["manifest_sha256"],
			"status": ex_contracts["status"],
			"shared_cases": shared_cases.len(),
			"total_cases": cases.len(),
			"cases": cases,
		}))
	} else {
		anyhow::ensure!(
			suite_contracts.get("mode").and_then(Value::as_str) != Some("shared-handoff"),
			"shared-handoff rune-suite missing rune-contracts-exclusive receipt"
		);
		let cases: Vec<Value> = suite_contracts
			.get("cases")
			.and_then(Value::as_array)
			.context("rune-suite contracts missing cases")?
			.iter()
			.map(comparable_contract_case)
			.collect();
		Ok(json!({
			"layout": "single",
			"manifest_sha256": suite_contracts["manifest_sha256"],
			"status": suite_contracts["status"],
			"shared_cases": cases.len(),
			"total_cases": cases.len(),
			"cases": cases,
		}))
	}
}

/// Compare two extracted native contract tables (ordered cases, manifest digest
/// and overall status).
fn compare_native_contract_views(left: &Value, right: &Value) -> Value {
	let mut differences = Vec::new();
	differ(
		"contracts.manifest_sha256",
		&left["manifest_sha256"],
		&right["manifest_sha256"],
		&mut differences,
	);
	differ(
		"contracts.status",
		&left["status"],
		&right["status"],
		&mut differences,
	);
	differ(
		"contracts.cases",
		&left["cases"],
		&right["cases"],
		&mut differences,
	);
	json!({
		"status": if differences.is_empty() { "PASS" } else { "FAIL" },
		"first_layout": left["layout"],
		"second_layout": right["layout"],
		"first_cases": left["total_cases"],
		"second_cases": right["total_cases"],
		"differences": differences,
	})
}

/// Read the complete native contract case table from a final directory,
/// supporting both the legacy single-stage `rune-suite` receipt (ADR 0406)
/// and the split `rune-suite` + `rune-contracts-exclusive` stages (ADR 0407).
/// In the split layout, verifies that `rune-suite`'s shared cases match their
/// corresponding rows in `rune-contracts-exclusive` and share the same
/// manifest, source and binary digest.
pub fn verified_native_contracts(out: &Path) -> Result<Value> {
	let suite_path = out.join("rune-suite/RESULT.json");
	let suite: Value = serde_json::from_slice(
		&std::fs::read(&suite_path).with_context(|| format!("read {}", suite_path.display()))?,
	)
	.with_context(|| format!("parse {}", suite_path.display()))?;
	let exclusive_path = out.join("rune-contracts-exclusive/RESULT.json");
	let exclusive = if exclusive_path.is_file() {
		Some(
			serde_json::from_slice::<Value>(
				&std::fs::read(&exclusive_path)
					.with_context(|| format!("read {}", exclusive_path.display()))?,
			)
			.with_context(|| format!("parse {}", exclusive_path.display()))?,
		)
	} else {
		None
	};
	extract_native_contracts(&suite, exclusive.as_ref())
}

/// Compare the complete native contract case sets of two finals, supporting
/// single-stage (ADR 0406) vs split-stage (ADR 0407) receipts.
pub fn compare_native_contracts(a: &Path, b: &Path) -> Result<Value> {
	let left = verified_native_contracts(a)?;
	let right = verified_native_contracts(b)?;
	Ok(compare_native_contract_views(&left, &right))
}

fn has_stage(f: &Final, name: &str) -> bool {
	f.selection.stages.iter().any(|(n, _)| n == name)
}

fn strip_exclusive_from_selection(value: &mut Value) {
	if let Some(stages) = value.get_mut("stages").and_then(Value::as_array_mut) {
		stages.retain(|s| s.get(0).and_then(Value::as_str) != Some("rune-contracts-exclusive"));
	}
	if let Some(required) = value
		.get_mut("record")
		.and_then(|r| r.get_mut("required"))
		.and_then(Value::as_array_mut)
	{
		required.retain(|s| s.as_str() != Some("rune-contracts-exclusive"));
	}
}

fn strip_exclusive_from_result(value: &mut Value) {
	if let Some(checks) = value.get_mut("checks").and_then(Value::as_array_mut) {
		checks.retain(|c| {
			!(c.get("name").and_then(Value::as_str) == Some("rune-contracts-exclusive")
				&& c.get("exit").and_then(Value::as_i64) == Some(0))
		});
	}
}

fn strip_exclusive_from_environments(value: &mut Value) {
	if let Some(map) = value.as_object_mut() {
		map.remove("rune-contracts-exclusive");
	}
}

/// Verify the split side's `rune-contracts-exclusive` stage receipt, its
/// environment key coverage, and its bound producer receipt.
fn load_bound_exclusive(which: &str, f: &Final, differences: &mut Vec<String>) -> Option<Value> {
	let row = match f.stage("rune-contracts-exclusive") {
		Ok(row) => row,
		Err(error) => {
			differences.push(format!(
				"rune-contracts-exclusive: {which} final: {error:#}"
			));
			return None;
		}
	};
	let declared: Vec<&String> = row
		.context
		.value()
		.map(|c| c.environment.keys.iter().collect())
		.unwrap_or_default();
	let recorded: Vec<&String> = f
		.environments
		.get("rune-contracts-exclusive")
		.map(|m| m.keys().collect())
		.unwrap_or_default();
	if declared != recorded {
		differences.push(format!(
			"rune-contracts-exclusive: the {which} final's environment record covers {recorded:?}, its context declares {declared:?}"
		));
	}
	match f.semantic("rune-contracts-exclusive", &row) {
		Ok(Some(receipt)) => Some(receipt),
		Ok(None) => {
			differences.push(format!(
				"rune-contracts-exclusive: the {which} final has no producer receipt"
			));
			None
		}
		Err(error) => {
			differences.push(format!(
				"rune-contracts-exclusive: {which} final: {error:#}"
			));
			None
		}
	}
}

/// Verify a direct two-phase stage's bound `<stage>.log` digest and extract
/// its ignored test names in sorted order from `discovery` and the log.
pub fn verified_direct_stage_ignored(
	out: &Path,
	name: &str,
	row: &ChildResult,
) -> Result<Vec<String>> {
	let disc = row
		.discovery
		.value()
		.with_context(|| format!("{name} child receipt missing discovery list"))?;
	let log_name = format!("{name}.log");
	let matches: Vec<&String> = row
		.artifacts
		.iter()
		.filter(|(k, _)| Path::new(k).file_name() == Some(log_name.as_ref()))
		.map(|(_, v)| v)
		.collect();
	anyhow::ensure!(
		matches.len() == 1,
		"{name} child receipt expected one bound artifact for {log_name}, found {}",
		matches.len()
	);
	let expected_sha = matches[0];
	let log_path = out.join(&log_name);
	let bytes = std::fs::read(&log_path).with_context(|| format!("read {}", log_path.display()))?;
	let actual_sha: String = <sha2::Sha256 as sha2::Digest>::digest(&bytes)
		.iter()
		.map(|b| format!("{b:02x}"))
		.collect();
	anyhow::ensure!(
		&actual_sha == expected_sha,
		"{name} {log_name} differs from its bound artifact digest"
	);
	let text = std::str::from_utf8(&bytes)
		.with_context(|| format!("decode UTF-8 {}", log_path.display()))?;
	Ok(crate::rune_suite::ignored_tests_in_log(disc, text))
}

/// Compare ignored test identities for a direct or suite two-phase stage
/// (ADR 0409 Decision 7).
fn two_phase_direct_ignored_parity(
	name: &str,
	a: &Final,
	x: &ChildResult,
	b: &Final,
	y: &ChildResult,
	differences: &mut Vec<String>,
) {
	if x.discovery.value().is_none() && y.discovery.value().is_none() {
		return;
	}
	match (
		verified_direct_stage_ignored(&a.out, name, x),
		verified_direct_stage_ignored(&b.out, name, y),
	) {
		(Ok(left), Ok(right)) => {
			if left != right {
				differ(
					&format!("{name} ignored tests"),
					&json!(left),
					&json!(right),
					differences,
				);
			}
		}
		(l, r) => {
			for (which, err) in [("first", l.err()), ("second", r.err())] {
				if let Some(error) = err {
					differences.push(format!("{name} ignored tests ({which} final): {error:#}"));
				}
			}
		}
	}
}

/// Compare ignored test identities per `rune-suite` command (Decision 7)
/// using each command's digest-verified `{i}-test.log` and discovered list.
fn rune_suite_ignored_parity(
	a: &Final,
	p: &Value,
	b: &Final,
	q: &Value,
	differences: &mut Vec<String>,
) {
	suite_ignored_parity("rune-suite", a, p, b, q, differences);
}

fn suite_ignored_parity(
	stage_name: &str,
	a: &Final,
	p: &Value,
	b: &Final,
	q: &Value,
	differences: &mut Vec<String>,
) {
	if p.get("checks").is_none() && q.get("checks").is_none() {
		return;
	}
	match (
		verified_rune_suite_ignored(&a.out.join(stage_name), p),
		verified_rune_suite_ignored(&b.out.join(stage_name), q),
	) {
		(Ok(left), Ok(right)) => {
			if left.len() != right.len() {
				differences.push(format!(
					"{stage_name} checks: {} != {}",
					left.len(),
					right.len()
				));
				return;
			}
			for (i, (li, ri)) in left.iter().zip(&right).enumerate() {
				if li != ri {
					differ(
						&format!("{stage_name} check {i} ignored tests"),
						&json!(li),
						&json!(ri),
						differences,
					);
				}
			}
		}
		(x, y) => {
			for (which, err) in [("first", x.err()), ("second", y.err())] {
				if let Some(error) = err {
					differences.push(format!(
						"{stage_name} ignored tests ({which} final): {error:#}"
					));
				}
			}
		}
	}
}

/// Each nested check of the Jupyter controls: its receipt must match its
/// bound digest and read as a stage receipt, and the two finals' receipts
/// are compared as stage receipts are.
fn nested_checks(
	a: &Final,
	p: &Value,
	b: &Final,
	q: &Value,
	hosts: bool,
	differences: &mut Vec<String>,
) {
	let checks = |v: &Value| v["checks"].as_array().cloned().unwrap_or_default();
	let (left, right) = (checks(p), checks(q));
	if left.len() != right.len() {
		differences.push(format!(
			"jupyter-kernel checks: {} != {}",
			left.len(),
			right.len()
		));
		return;
	}
	let read = |final_: &Final, check: &Value| -> Result<(ChildResult, String)> {
		let original = check["validation"]["path"]
			.as_str()
			.context("no validation path")?;
		let path = final_.receipt_path(original);
		anyhow::ensure!(
			Value::String(digest(&path)?) == check["validation"]["sha256"],
			"{} differs from its binding",
			path.display()
		);
		Ok((types::read(&path)?, original.to_owned()))
	};
	for (i, (l, r)) in left.iter().zip(&right).enumerate() {
		match (read(a, l), read(b, r)) {
			(Ok((x, px)), Ok((y, py))) => match (
				host_view(a, &x, &CHILD_RUN_SPECIFIC, hosts.then_some("child")),
				host_view(b, &y, &CHILD_RUN_SPECIFIC, hosts.then_some("child")),
			) {
				(Ok(x), Ok(y)) => differ(
					&format!("jupyter-kernel check {i}"),
					&stage_view(x, &child_dir(a, &px)),
					&stage_view(y, &child_dir(b, &py)),
					differences,
				),
				(x, y) => differences.push(format!(
					"jupyter-kernel check {i}: {:?} / {:?}",
					x.err(),
					y.err()
				)),
			},
			(x, y) => differences.push(format!(
				"jupyter-kernel check {i}: {:?} / {:?}",
				x.err().map(|e| format!("{e:#}")),
				y.err().map(|e| format!("{e:#}"))
			)),
		}
	}
}

/// A stage receipt as compared. Its cleanup list follows build completion
/// order, so it is sorted, keeping every entry. Its artifacts become a
/// sorted list of entries, so none can merge with another, and only the
/// cleanup records an owned build writes in this receipt's own directory
/// under a fresh identifier have that identifier normalized.
fn stage_view(mut value: Value, child: &str) -> Value {
	static ID: LazyLock<Regex> =
		LazyLock::new(|| Regex::new(r"^CLEANUP-[0-9a-f]{32}\.json$").unwrap());
	if let Some(Value::Array(items)) = value.get_mut("cleanup") {
		items.sort_by_key(|item| item.to_string());
	}
	if let Some(Value::Object(map)) = value.get("artifacts").cloned() {
		let mut entries: Vec<Value> = map
			.into_iter()
			.map(|(key, v)| {
				let key = match key.strip_prefix(child).and_then(|r| r.strip_prefix('/')) {
					Some(name) if ID.is_match(name) => format!("{child}/CLEANUP-<ID>.json"),
					_ => key,
				};
				json!([key, v])
			})
			.collect();
		entries.sort_by_key(|e| e.to_string());
		value["artifacts"] = Value::Array(entries);
	}
	value
}

/// The directory of a receipt at `path`, as this final's paths normalize it.
fn child_dir(f: &Final, path: &str) -> String {
	f.substitute(
		&Path::new(path)
			.parent()
			.map(|p| p.to_string_lossy().into_owned())
			.unwrap_or_default(),
	)
}

/// The fixed-route screens' counts (`route`). At one path length they must
/// agree exactly; otherwise a witness must bridge the lengths: a passed
/// final of the same candidate, run by the same controller as one final,
/// whose path has the other final's length, with that other final's
/// receipt and counts.
fn route_parity(
	a: &Final,
	p: &Value,
	b: &Final,
	q: &Value,
	witness: Option<&Final>,
	differences: &mut Vec<String>,
) -> Value {
	let (sa, sb) = match (route::Screen::read(p), route::Screen::read(q)) {
		(Ok(x), Ok(y)) => (x, y),
		(x, y) => {
			for (which, r) in [("first", x.err()), ("second", y.err())] {
				if let Some(error) = r {
					differences.push(format!(
						"fixed-route: the {which} final's screen: {error:#}"
					));
				}
			}
			return json!(null);
		}
	};
	let (la, lb) = (a.selection.out.len(), b.selection.out.len());
	if la == lb {
		differences.extend(
			sa.counts_differ(&sb)
				.into_iter()
				.map(|d| format!("fixed-route counts: {d}")),
		);
		return json!({"rule": "exact at one path length", "path_lengths": [la, lb], "witness": null});
	}
	let Some(w) = witness else {
		differences.push(format!(
			"fixed-route counts: the finals' directory paths differ in length ({la} != {lb}) and no witness is given"
		));
		return json!({"rule": "no witness", "path_lengths": [la, lb], "witness": null});
	};
	let lw = w.selection.out.len();
	let (peer, peer_receipt, peer_screen) = if w.selection.policy == a.selection.policy && lw == lb
	{
		(b, q, &sb)
	} else if w.selection.policy == b.selection.policy && lw == la {
		(a, p, &sa)
	} else {
		differences.push(format!(
			"fixed-route witness {}: it must share one final's controller and the other's path length ({la}, {lb}; witness {lw})",
			w.out.display()
		));
		return json!({"rule": "witness does not bridge", "path_lengths": [la, lb, lw], "witness": w.out});
	};
	if w.result.status != types::Status::Pass || w.result.candidate != peer.result.candidate {
		differences.push(format!(
			"fixed-route witness {}: not a passed final of {:?}",
			w.out.display(),
			peer.result.candidate
		));
	}
	let receipt = w.stage("fixed-route").and_then(|row| {
		w.semantic("fixed-route", &row)?
			.context("no producer receipt")
	});
	match receipt.and_then(|r| Ok((route::Screen::read(&r)?, r))) {
		Ok((screen, r)) => {
			let places = semantic_run_specific("fixed-route");
			match (
				comparable(w, &r, &places),
				comparable(peer, peer_receipt, &places),
			) {
				(Ok(x), Ok(y)) => differ("fixed-route witness receipt", &x, &y, differences),
				(x, y) => differences.push(format!(
					"fixed-route witness receipt: {:?} / {:?}",
					x.err(),
					y.err()
				)),
			}
			differences.extend(
				screen
					.counts_differ(peer_screen)
					.into_iter()
					.map(|d| format!("fixed-route witness counts: {d}")),
			);
		}
		Err(error) => differences.push(format!(
			"fixed-route witness {}: {error:#}",
			w.out.display()
		)),
	}
	json!({"rule": "exact against a path-matched witness", "path_lengths": [la, lb, lw], "witness": w.out})
}

/// ADR 0427 comparison contract v1. Host proof and schedule are validated
/// per final before comparison. Only these additional receipt fields hold
/// different CPU or raw capture-file identities on the two hosts.
const HOST_ROUTE_RUN_SPECIFIC: &[&str] = &[
	"baseline.recipe.cpu",
	"candidate.recipe.cpu",
	"build_recipes[].cpu",
	"baseline.records[].dispatch.inner_sha256",
	"candidate.records[].dispatch.inner_sha256",
	"baseline.records[].dispatch.maps_sha256",
	"candidate.records[].dispatch.maps_sha256",
	"baseline.records[].dispatch.profile_sha256",
	"candidate.records[].dispatch.profile_sha256",
	"baseline.records[].dispatch.proof_sha256",
	"candidate.records[].dispatch.proof_sha256",
	"baseline.records[].dispatch.query_sha256",
	"candidate.records[].dispatch.query_sha256",
];

fn host_dispatch(row: &Value) -> Result<Value> {
	let Some(dispatch) = row.get("dispatch") else {
		return Ok(Value::Null);
	};
	let known = [
		"T",
		"W",
		"allocator",
		"host_inputs",
		"inner",
		"inner_sha256",
		"launch_sha256",
		"maps",
		"maps_sha256",
		"profile",
		"profile_sha256",
		"proof",
		"proof_sha256",
		"query",
		"query_sha256",
		"stack_query",
		"relative_relocations",
	];
	for key in dispatch.as_object().context("invalid dispatch")?.keys() {
		anyhow::ensure!(
			known.contains(&key.as_str()),
			"unknown dispatch contract field {key}"
		);
	}
	Ok(json!({
		"T":dispatch["T"], "W":dispatch["W"], "stack_query":dispatch["stack_query"],
		"relative_relocations":dispatch["relative_relocations"],
	}))
}

fn host_screen(f: &Final, receipt: &Value) -> Result<route::Screen> {
	let anchor = receipt["anchor"]
		.as_str()
		.context("missing anchor evidence")?;
	let value = std::fs::read(f.receipt_path(anchor))?;
	route::Screen::read_with_anchor(receipt, &serde_json::from_slice(&value)?)
}

fn host_route_parity(
	a: &Final,
	p: &Value,
	b: &Final,
	q: &Value,
	differences: &mut Vec<String>,
) -> Result<Value> {
	let left = host_screen(a, p)?;
	let right = host_screen(b, q)?;
	differences.extend(left.counts_differ_with_bound(&right, 0));
	for role in ["baseline", "candidate"] {
		for field in ["per_record", "cumulative"] {
			differ(field, &p[field], &q[field], differences);
		}
		for (old, new) in p[role]["records"]
			.as_array()
			.context("missing host gate rows")?
			.iter()
			.zip(
				q[role]["records"]
					.as_array()
					.context("missing host gate rows")?,
			) {
			differ(
				"dispatch counts",
				&host_dispatch(old)?,
				&host_dispatch(new)?,
				differences,
			);
		}
	}
	Ok(json!({"rule":"exact counts and dispatch","path":a.selection.out}))
}

fn checked_host_artifacts(f: &Final) -> Result<Value> {
	let path = f.out.join("GATEINPUTS.json");
	let inputs: Value = serde_json::from_slice(&std::fs::read(&path)?)?;
	anyhow::ensure!(
		f.result.records.get("GATEINPUTS") == Some(&digest(&path)?),
		"unbound gate inputs"
	);
	let dir = f.out.join("gate-inputs/candidate");
	let build = dir.join("BUILD.json");
	anyhow::ensure!(
		inputs["candidate"] == digest(&build)?,
		"unbound candidate payloads"
	);
	let build: Value = serde_json::from_slice(&std::fs::read(build)?)?;
	let measured = &build["build"]["measured"];
	for role in ["runner", "installed", "engine"] {
		anyhow::ensure!(
			measured[role]["sha256"] == digest(&dir.join(role))?,
			"candidate {role} differs"
		);
	}
	Ok(measured.clone())
}

/// Every difference between two finals that the contract does not name.
pub fn compare(a: &Path, b: &Path, witness: Option<&Path>) -> Result<Value> {
	compare_inner(a, b, witness, None)
}

pub fn compare_hosts(a: &Path, b: &Path) -> Result<Value> {
	compare_inner(a, b, None, Some(HostMode::Live))
}

pub fn replay_hosts_0427(a: &Path, b: &Path) -> Result<Value> {
	// This replay cannot stand in for a live comparison. Admit only the two
	// finals recorded in the signed ADR 0427 Results.
	anyhow::ensure!(
		digest(&a.join("RESULT.json"))?
			== "97a193ec8a3cdfe20d3abd294bdae586b09d960d27e036afde9d2dadf05e1b4b"
			&& digest(&b.join("RESULT.json"))?
				== "8419f73327777c3e7d135fe31a46171fe12e355d62f9896b9b753536b206e134",
		"0427 replay requires the published nano and retained strix reference receipts"
	);
	compare_inner(a, b, None, Some(HostMode::Replay0427))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HostMode {
	Live,
	Replay0427,
}

fn check_host_stage_counts(nano: usize, strix: usize) -> Result<()> {
	anyhow::ensure!(
		matches!(
			(nano, strix),
			(113, 113) | (115, 115) | (123, 123) | (124, 124)
		),
		"unsupported host stage counts (nano {nano}, strix {strix})"
	);
	Ok(())
}

fn compare_inner(
	a: &Path,
	b: &Path,
	witness: Option<&Path>,
	mode: Option<HostMode>,
) -> Result<Value> {
	let hosts = mode.is_some();
	let (a, b) = (Final::load(a)?, Final::load(b)?);
	let witness = witness.map(Final::load).transpose()?;
	let mut fixed_route = json!(null);
	let mut native_contracts = json!(null);
	let mut differences = Vec::new();
	if hosts {
		check_host_stage_counts(a.selection.stages.len(), b.selection.stages.len())?;
		anyhow::ensure!(
			a.result.complete_final
				&& b.result.complete_final
				&& a.result.status == types::Status::Pass
				&& b.result.status == types::Status::Pass
				&& a.result.candidate == b.result.candidate
				&& a.selection.out == b.selection.out
				&& a.selection.root == b.selection.root
				&& a.result
					.remote_context
					.as_ref()
					.is_some_and(|host| host["host"] == "nano")
				&& b.result
					.remote_context
					.as_ref()
					.is_some_and(|host| host["host"] == "strix"),
			"host comparison requires the same candidate and measured paths on qualified nano and strix finals"
		);
		differ(
			"candidate measured images",
			&checked_host_artifacts(&a)?,
			&checked_host_artifacts(&b)?,
			&mut differences,
		);
	}
	let a_split = has_stage(&a, "rune-contracts-exclusive");
	let b_split = has_stage(&b, "rune-contracts-exclusive");
	// Cross-layout comparison (legacy single-stage 0406 vs split 0407): keep
	// same-layout comparisons 100% strict while routing single-vs-split native
	// contracts through the unified 50-case contract comparison.
	let split_contracts =
		has_stage(&a, "rune-suite") && has_stage(&b, "rune-suite") && (a_split != b_split);
	let mut result_patterns = RESULT_RUN_SPECIFIC.to_vec();
	if hosts {
		// Final::load revalidates this binding. Compare its target below.
		result_patterns.push("finalization.file_adapter_parity_sha256");
	}
	let mut sel_a = host_view(
		&a,
		&a.selection,
		&SELECTION_RUN_SPECIFIC,
		hosts.then_some("SELECTION"),
	)?;
	let mut sel_b = host_view(
		&b,
		&b.selection,
		&SELECTION_RUN_SPECIFIC,
		hosts.then_some("SELECTION"),
	)?;
	let mut res_a = host_view(&a, &a.result, &result_patterns, hosts.then_some("RESULT"))?;
	let mut res_b = host_view(&b, &b.result, &result_patterns, hosts.then_some("RESULT"))?;
	let mut env_a = json!(a.environments);
	let mut env_b = json!(b.environments);
	if split_contracts {
		if a_split {
			strip_exclusive_from_selection(&mut sel_a);
			strip_exclusive_from_result(&mut res_a);
			strip_exclusive_from_environments(&mut env_a);
		}
		if b_split {
			strip_exclusive_from_selection(&mut sel_b);
			strip_exclusive_from_result(&mut res_b);
			strip_exclusive_from_environments(&mut env_b);
		}
	}
	differ("SELECTION", &sel_a, &sel_b, &mut differences);
	differ("RESULT", &res_a, &res_b, &mut differences);
	differ("ENVIRONMENTS", &env_a, &env_b, &mut differences);
	// Each final's environments cover exactly the stages it started.
	for (which, f) in [("first", &a), ("second", &b)] {
		let ran: std::collections::BTreeSet<&String> =
			f.acceptance.checks.iter().map(|c| &c.name).collect();
		let recorded: std::collections::BTreeSet<&String> = f.environments.keys().collect();
		if ran != recorded {
			differences.push(format!(
				"ENVIRONMENTS: the {which} final records {recorded:?} for stages {ran:?}"
			));
		}
	}
	let names: Vec<String> = a
		.selection
		.stages
		.iter()
		.map(|(n, _)| n.clone())
		.filter(|n| !(split_contracts && n == "rune-contracts-exclusive"))
		.collect();
	let ran = |f: &Final, name: &str| f.acceptance.checks.iter().any(|c| c.name == name);
	let mut suite_receipts: (Option<Value>, Option<Value>) = (None, None);
	let mut exclusive_receipts: (Option<Value>, Option<Value>) = (None, None);
	if split_contracts {
		if a_split && ran(&a, "rune-contracts-exclusive") {
			exclusive_receipts.0 = load_bound_exclusive("first", &a, &mut differences);
		} else if a_split {
			differences
				.push("rune-contracts-exclusive: missing from first final acceptance".into());
		}
		if b_split && ran(&b, "rune-contracts-exclusive") {
			exclusive_receipts.1 = load_bound_exclusive("second", &b, &mut differences);
		} else if b_split {
			differences
				.push("rune-contracts-exclusive: missing from second final acceptance".into());
		}
	}
	for name in &names {
		if !ran(&a, name) && !ran(&b, name) {
			continue;
		}
		let (x, y) = match (a.stage(name), b.stage(name)) {
			(Ok(x), Ok(y)) => (x, y),
			(x, y) => {
				for (which, r) in [("first", x.err()), ("second", y.err())] {
					if let Some(error) = r {
						differences.push(format!("{name}: {which} final: {error:#}"));
					}
				}
				continue;
			}
		};
		let child = |f: &Final| {
			f.acceptance
				.checks
				.iter()
				.find(|c| c.name == *name)
				.and_then(|c| c.validation.as_ref())
				.map(|v| child_dir(f, &v.path))
				.unwrap_or_default()
		};
		differ(
			name,
			&stage_view(
				host_view(&a, &x, &child_run_specific(name), hosts.then_some("child"))?,
				&child(&a),
			),
			&stage_view(
				host_view(&b, &y, &child_run_specific(name), hosts.then_some("child"))?,
				&child(&b),
			),
			&mut differences,
		);
		if let Some(spec) = crate::two_phase::spec_by_name(name)
			&& spec.flavor == crate::two_phase::StageFlavor::Direct
		{
			two_phase_direct_ignored_parity(name, &a, &x, &b, &y, &mut differences);
		}
		// And each stage's recorded keys are the ones its context declared.
		for (which, f, row) in [("first", &a, &x), ("second", &b, &y)] {
			let declared: Vec<&String> = row
				.context
				.value()
				.map(|c| c.environment.keys.iter().collect())
				.unwrap_or_default();
			let recorded: Vec<&String> = f
				.environments
				.get(name)
				.map(|m| m.keys().collect())
				.unwrap_or_default();
			if declared != recorded {
				differences.push(format!("{name}: the {which} final's environment record covers {recorded:?}, its context declares {declared:?}"));
			}
		}
		if name == "polars-suite" {
			match (oracle_report(&a, &x, hosts), oracle_report(&b, &y, hosts)) {
				(Ok(Some(p)), Ok(Some(q))) => {
					differ("polars-suite oracle report", &p, &q, &mut differences)
				}
				(Ok(None), Ok(None)) => {}
				(p, q) => differences.push(format!(
					"polars-suite oracle report: {:?} / {:?}",
					p.map(|v| v.is_some()).map_err(|e| e.to_string()),
					q.map(|v| v.is_some()).map_err(|e| e.to_string())
				)),
			}
		}
		match (a.semantic(name, &x), b.semantic(name, &y)) {
			(Ok(Some(p)), Ok(Some(q))) => {
				let mut places = semantic_run_specific(name);
				if hosts && name == "fixed-route" {
					let replay = mode == Some(HostMode::Replay0427);
					let missing = host_contract::capture_evidence(&p, replay)?;
					let peer_missing = host_contract::capture_evidence(&q, replay)?;
					anyhow::ensure!(
						missing == peer_missing,
						"0427 replay record identities differ"
					);
					differences.extend(missing);
					places.extend(HOST_ROUTE_RUN_SPECIFIC.iter().copied());
					places.extend([
						"baseline.records[].config_sha256",
						"baseline.records[].valgrind_sha256",
						"candidate.records[].config_sha256",
						"candidate.records[].valgrind_sha256",
					]);
				}
				if hosts && name == "cross" {
					places.extend([
						"binding.environment.CARGO_BUILD_JOBS",
						"binding.request.jobs",
						"results.host_paths.elapsed_seconds",
					]);
				}
				if hosts && name == "file-adapter-parity" {
					places.push("peak_child_rss_bytes");
				}
				if split_contracts && name == "rune-suite" {
					// In single-vs-split comparison, `contracts` is checked
					// across `rune-suite` + `rune-contracts-exclusive` below.
					places.push("contracts");
				}
				differ(
					&format!("{name} receipt"),
					&host_view(&a, &p, &places, hosts.then_some(name))?,
					&host_view(&b, &q, &places, hosts.then_some(name))?,
					&mut differences,
				);
				if name == "jupyter-kernel" {
					nested_checks(&a, &p, &b, &q, hosts, &mut differences);
				}
				if name == "rune-suite" {
					rune_suite_ignored_parity(&a, &p, &b, &q, &mut differences);
					suite_receipts = (Some(p), Some(q));
				} else if let Some(spec) = crate::two_phase::spec_by_name(name)
					&& spec.flavor == crate::two_phase::StageFlavor::Suite
				{
					suite_ignored_parity(name, &a, &p, &b, &q, &mut differences);
				} else if name == "rune-contracts-exclusive" {
					exclusive_receipts = (Some(p), Some(q));
				} else if name == "fixed-route" {
					fixed_route = if hosts {
						host_route_parity(&a, &p, &b, &q, &mut differences)?
					} else {
						route_parity(&a, &p, &b, &q, witness.as_ref(), &mut differences)
					};
				}
			}
			(Ok(None), Ok(None)) => {}
			(p, q) => {
				for (which, r) in [("first", p), ("second", q)] {
					match r {
						Err(error) => differences.push(format!("{name}: {which} final: {error:#}")),
						Ok(None) => differences
							.push(format!("{name}: the {which} final has no producer receipt")),
						Ok(Some(_)) => {}
					}
				}
			}
		}
	}
	if let (Some(sa), Some(sb)) = (&suite_receipts.0, &suite_receipts.1)
		&& (split_contracts || (a_split && b_split))
	{
		match (
			extract_native_contracts(sa, exclusive_receipts.0.as_ref()),
			extract_native_contracts(sb, exclusive_receipts.1.as_ref()),
		) {
			(Ok(left), Ok(right)) => {
				let report = compare_native_contract_views(&left, &right);
				if let Some(diffs) = report["differences"].as_array() {
					for d in diffs {
						if let Some(text) = d.as_str() {
							differences.push(format!("native contracts: {text}"));
						}
					}
				}
				native_contracts = report;
			}
			(x, y) => {
				for (which, r) in [("first", x.err()), ("second", y.err())] {
					if let Some(error) = r {
						differences.push(format!("native contracts ({which} final): {error:#}"));
					}
				}
			}
		}
	}
	let mut excluded = Map::new();
	for (receipt, places) in [
		("SELECTION", &SELECTION_RUN_SPECIFIC[..]),
		("RESULT", &RESULT_RUN_SPECIFIC[..]),
		("stage RESULT", &CHILD_RUN_SPECIFIC[..]),
		("producer RESULT", &SEMANTIC_RUN_SPECIFIC[..]),
		("cross producer RESULT, also", &CROSS_RUN_SPECIFIC[..]),
		(
			"fixed-route producer RESULT, also",
			&FIXED_ROUTE_RUN_SPECIFIC[..],
		),
		(
			"fixed-route producer RESULT, checked by the count rule",
			&FIXED_ROUTE_COUNTS[..],
		),
		(
			"jupyter-kernel producer RESULT, also",
			&JUPYTER_RUN_SPECIFIC[..],
		),
		(
			"rune-suite and rune-contracts-exclusive producer RESULT, also",
			&RUNE_CONTRACTS_RUN_SPECIFIC[..],
		),
	] {
		excluded.insert(receipt.into(), json!(places));
	}
	let mut result = json!({"status": if differences.is_empty() { "PASS" } else { "FAIL" }, "differences": differences, "stages": names.len(), "run_specific": excluded, "fixed_route": fixed_route, "native_contracts": native_contracts});
	if hosts {
		result["contract"] = json!(host_contract::VERSION);
		result["run_specific"]["two-host fixed route"] = json!(HOST_ROUTE_RUN_SPECIFIC);
		if mode == Some(HostMode::Replay0427) {
			result["replay"] = json!("0427");
			result["publication_eligible"] = json!(false);
		}
	} else {
		result["variable_case"] =
			json!({"case":route::VARIABLE_CASE, "bound":route::VARIATION_BOUND});
	}
	Ok(result)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn host_comparison_requires_matching_supported_stage_counts() {
		for count in [113, 115, 123, 124] {
			check_host_stage_counts(count, count).unwrap();
		}
		for (nano, strix) in [
			(113, 115),
			(115, 113),
			(115, 123),
			(123, 115),
			(123, 124),
			(114, 114),
		] {
			let error = check_host_stage_counts(nano, strix).unwrap_err();
			assert_eq!(
				error.to_string(),
				format!("unsupported host stage counts (nano {nano}, strix {strix})")
			);
		}
	}

	#[test]
	fn an_unnamed_dispatch_field_is_rejected_even_if_values_match() {
		let both = json!({"dispatch":{"T":12,"W":4,"unclassified":1}});
		assert!(
			host_dispatch(&both)
				.unwrap_err()
				.to_string()
				.contains("unclassified")
		);
	}

	#[test]
	fn cleanup_records_keep_their_count_and_only_their_identifier_is_normalized() {
		let id = |n: u8| format!("<OUT>/s-child/CLEANUP-{}.json", format!("{n:x}").repeat(32));
		let receipt = |keys: &[String]| {
			json!({
				"artifacts": keys.iter().map(|k| (k.clone(), json!("<RUN>"))).collect::<Map<_, _>>(),
				"cleanup": [{"path": "b"}, {"path": "a"}, {"path": "a"}],
			})
		};
		let two = stage_view(receipt(&[id(1), id(2)]), "<OUT>/s-child");
		assert_eq!(
			two["artifacts"].as_array().unwrap().len(),
			2,
			"two records stay two"
		);
		assert_eq!(
			two,
			stage_view(receipt(&[id(3), id(4)]), "<OUT>/s-child"),
			"fresh identifiers alone"
		);
		assert_ne!(
			two,
			stage_view(receipt(&[id(3)]), "<OUT>/s-child"),
			"a removed record"
		);
		assert_ne!(
			two,
			stage_view(receipt(&[id(3), id(4), id(5)]), "<OUT>/s-child"),
			"an added record"
		);
		assert_eq!(
			two["cleanup"].as_array().unwrap().len(),
			3,
			"the cleanup list keeps duplicates"
		);
		// A record in another directory keeps its identifier.
		let elsewhere = format!("<OUT>/other/CLEANUP-{}.json", "a".repeat(32));
		let view = stage_view(receipt(std::slice::from_ref(&elsewhere)), "<OUT>/s-child");
		assert_eq!(view["artifacts"][0][0], json!(elsewhere));
	}
}
