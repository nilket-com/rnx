//! ADR 0428's host comparison projection. The ordinary historical comparator
//! keeps its own receipt views.
use anyhow::{Context as _, Result, ensure};
use serde_json::{Map, Value, json};

pub(crate) const VERSION: u8 = 2;

// Exact receipt paths at which the bound output, cross directory or owner
// token may appear. Array indices are the only path wildcard.
fn value_paths(scope: &str) -> &'static [&'static str] {
	match scope {
		"SELECTION" => &["stages[][][]"],
		"child" => &[
			"cleanup[].path",
			"command[]",
			"context.command[]",
			"context.result_directory",
			"declared_output.archive",
			"producer.receipt",
		],
		"cross" => &[
			"binding.args[]",
			"binding.artifact.record.executable",
			"binding.artifact.record.filenames[]",
			"binding.binary_copy",
			"binding.environment.CARGO_TARGET_DIR",
			"binding.executable",
			"binding.request.original_lock",
			"binding.request.original_manifest",
			"binding.request.out",
			"cleanup.owner.parent",
			"cleanup.owner.path",
			"results.census.binary",
			"results.census.runs[].program",
		],
		"fixed-route" => &[
			"anchor",
			"baseline.capture_paths.binary",
			"baseline.capture_paths.vectors",
			"baseline.engine_binary",
			"baseline.installed_binary",
			"baseline.records[].dispatch.inner",
			"baseline.records[].dispatch.maps",
			"baseline.records[].dispatch.profile",
			"baseline.records[].dispatch.proof",
			"baseline.records[].dispatch.query",
			"baseline.records[].phases.execution.profile",
			"baseline.records[].phases.setup.profile",
			"baseline.records[].profile",
			"candidate.capture_paths.binary",
			"candidate.capture_paths.vectors",
			"candidate.engine_binary",
			"candidate.installed_binary",
			"candidate.records[].dispatch.inner",
			"candidate.records[].dispatch.maps",
			"candidate.records[].dispatch.profile",
			"candidate.records[].dispatch.proof",
			"candidate.records[].dispatch.query",
			"candidate.records[].phases.execution.profile",
			"candidate.records[].phases.setup.profile",
			"candidate.records[].profile",
		],
		"jupyter-kernel" => &["checks[].validation.path"],
		"polars-inventories" => &["checks[].command[]"],
		"rune-suite" => &["contracts.binary", "contracts.binary_receipt"],
		"rune-contracts-exclusive" => &[
			"contracts.binary",
			"contracts.binary_receipt",
			"contracts.handoff_receipt",
		],
		_ => &[],
	}
}

fn path_inventory(scope: &str, path: &str) -> bool {
	match (scope, path) {
		("SELECTION" | "RESULT", _) => false,
		(_, "artifacts" | "contracts.cases[].artifacts") => true,
		("fixed-route", "baseline.artifacts" | "candidate.artifacts") => true,
		("cross", "cleanup.retained") => true,
		_ => false,
	}
}

fn substitute(text: &str, tokens: &[(String, &'static str)]) -> String {
	tokens.iter().fold(text.to_owned(), |text, (from, to)| {
		text.replace(from.as_str(), to)
	})
}

pub(crate) fn tokens(
	value: &mut Value,
	scope: &str,
	bound: &[(String, &'static str)],
) -> Result<()> {
	fn visit(
		value: &mut Value,
		path: &str,
		scope: &str,
		allowed: &[&str],
		bound: &[(String, &'static str)],
	) -> Result<()> {
		match value {
			Value::String(text) if allowed.contains(&path) => *text = substitute(text, bound),
			Value::Array(items) => {
				let child = format!("{path}[]");
				for item in items {
					visit(item, &child, scope, allowed, bound)?;
				}
			}
			Value::Object(fields) if path_inventory(scope, path) => {
				let mut entries = Map::new();
				for (key, value) in std::mem::take(fields) {
					let key = substitute(&key, bound);
					ensure!(
						entries.insert(key.clone(), value).is_none(),
						"duplicate artifact path after projection: {key}"
					);
				}
				*fields = entries;
			}
			Value::Object(fields) => {
				for (key, child) in fields {
					let field = if path.is_empty() {
						key.clone()
					} else {
						format!("{path}.{key}")
					};
					visit(child, &field, scope, allowed, bound)?;
				}
			}
			_ => {}
		}
		Ok(())
	}
	visit(value, "", scope, value_paths(scope), bound)
}

pub(crate) fn oracle(value: &mut Value, usable_cpus: u64) -> Result<()> {
	const CASE: &str = "polars_io__pl_async__get_concurrency_limit";
	let rows = value["results"]
		.as_array_mut()
		.context("missing oracle results")?;
	let mut candidates = rows.iter_mut().filter(|row| row["id"] == CASE);
	let row = candidates
		.next()
		.context("missing usable CPU oracle case")?;
	ensure!(
		candidates.next().is_none(),
		"duplicate usable CPU oracle case"
	);
	ensure!(
		row["status"] == "match"
			&& usable_cpus > 0
			&& row["detail"].as_str().and_then(|n| n.parse::<u64>().ok()) == Some(usable_cpus),
		"usable CPU oracle did not match the validated host affinity"
	);
	row["detail"] = json!("<CPU COUNT>");
	Ok(())
}

pub(crate) fn cross_pool(receipt: &Value, effective_width: u64) -> Result<()> {
	ensure!(
		effective_width > 0
			&& receipt["binding"]["request"]["jobs"].as_u64() == Some(effective_width)
			&& receipt["binding"]["environment"]["CARGO_BUILD_JOBS"]
				.as_str()
				.and_then(|jobs| jobs.parse::<u64>().ok())
				== Some(effective_width),
		"cross receipt did not use the validated host pool width"
	);
	Ok(())
}

pub(crate) fn capture_evidence(receipt: &Value, replay: bool) -> Result<Vec<String>> {
	let mut missing = Vec::new();
	for role in ["baseline", "candidate"] {
		let rows = receipt[role]["records"]
			.as_array()
			.context("missing fixed-route records")?;
		ensure!(rows.len() == 32, "incomplete fixed-route capture evidence");
		for row in rows {
			let evidence = &row["stable_content"];
			if replay {
				ensure!(
					evidence.is_null(),
					"unexpected live evidence in the 0427 replay"
				);
				missing.push(format!(
					"fixed-route replay: missing stable content for {role}/{}/{}/{}",
					row["kind"].as_str().context("missing fixed-route kind")?,
					row["policy"]
						.as_str()
						.context("missing fixed-route policy")?,
					row["n"].as_u64().context("missing fixed-route size")?
				));
			} else {
				ensure!(
					evidence.as_object().is_some_and(|obj| obj.len() == 2)
						&& ["config_sha256", "valgrind_sha256"]
							.iter()
							.all(|field| evidence[field]
								.as_str()
								.is_some_and(|sha| sha.len() == 64
									&& sha.bytes().all(|b| b.is_ascii_hexdigit()))),
					"missing or invalid stable fixed-route capture evidence for {role}"
				);
			}
		}
	}
	Ok(missing)
}

pub(crate) fn require_fields(scope: &str, value: &Value) -> Result<()> {
	let required: &[&str] = match scope {
		"SELECTION" => &[
			"schema", "root", "out", "record", "stages", "source", "scope",
		],
		"RESULT" => &[
			"candidate",
			"checks",
			"status",
			"complete_final",
			"publication_eligible",
			"records",
			"seconds",
			"remote_context.host",
			"finalization.file_adapter_parity_sha256",
		],
		"child" => &[
			"schema",
			"command",
			"context",
			"process_exit",
			"status",
			"artifacts",
		],
		"cross" => &[
			"binding.request.jobs",
			"binding.environment.CARGO_BUILD_JOBS",
			"results.host_paths.elapsed_seconds",
		],
		"fixed-route" => &[
			"baseline.records",
			"candidate.records",
			"per_record",
			"cumulative",
			"dynamic",
			"anchor",
		],
		"file-adapter-parity" => &[
			"schema",
			"stage",
			"status",
			"candidate",
			"seconds",
			"peak_child_rss_bytes",
			"cases",
			"artifacts",
		],
		_ => &[],
	};
	for path in required {
		let value = path
			.split('.')
			.try_fold(value, |value, field| value.get(field));
		ensure!(
			value.is_some_and(|value| !value.is_null()),
			"missing required {scope} field {path}"
		);
	}
	Ok(())
}

/// Each path-keyed inventory is locally bound by the final's revalidation.
/// Preserve its exact key set and validate the digest type at each entry;
/// the compared receipt or stable capture carries the semantic contents.
pub(crate) fn digest_inventory(value: &mut Value, path: &str) -> Result<()> {
	fn verify(value: &mut Value, fields: &[&str]) -> Result<()> {
		let Some((field, remaining)) = fields.split_first() else {
			for digest in value
				.as_object_mut()
				.context("invalid artifact inventory")?
				.values_mut()
			{
				ensure!(
					digest
						.as_str()
						.is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
					"invalid artifact digest"
				);
				*digest = json!("<BOUND DIGEST>");
			}
			return Ok(());
		};
		if let Some(list) = field.strip_suffix("[]") {
			if let Some(value) = value.get_mut(list) {
				for item in value
					.as_array_mut()
					.context("invalid artifact inventory sequence")?
				{
					verify(item, remaining)?;
				}
			}
		} else if let Some(child) = value.get_mut(*field) {
			verify(child, remaining)?;
		}
		Ok(())
	}
	verify(value, &path.split('.').collect::<Vec<_>>())
}

pub(crate) fn record_threads(receipt: &mut Value) -> Result<()> {
	for role in ["baseline", "candidate"] {
		let rows = receipt[role]["records"]
			.as_array_mut()
			.context("missing fixed-route rows")?;
		for row in rows {
			for field in ["boundary", "image_boundary"] {
				let Some(boundary) = row.get_mut(field) else {
					continue;
				};
				if boundary.is_null() {
					continue;
				}
				let thread = boundary["thread"]
					.as_array()
					.context("missing boundary thread ID")?;
				ensure!(
					thread.len() == 3 && thread.iter().all(Value::is_u64),
					"invalid boundary thread ID"
				);
				let key = format!("({}, {}, {})", thread[0], thread[1], thread[2]);
				let normalized = format!("({}, <TID>, {})", thread[0], thread[2]);
				let inputs = boundary["input_threads"]
					.as_object_mut()
					.context("missing input thread counts")?;
				let row = inputs
					.remove(&key)
					.context("boundary thread is not among the input threads")?;
				ensure!(
					inputs.insert(normalized, row).is_none(),
					"duplicate thread after projection"
				);
				boundary["thread"][1] = json!("<TID>");
			}
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_the_listed_receipt_paths_admit_run_tokens() {
		let mut value = json!({
			"producer": {"receipt": "/run/final/RESULT.json"},
			"discovery": ["/run/final/semantic-result"],
		});
		tokens(&mut value, "child", &[("/run/final".into(), "<OUT>")]).unwrap();
		assert_eq!(value["producer"]["receipt"], "<OUT>/RESULT.json");
		assert_eq!(value["discovery"][0], "/run/final/semantic-result");
	}

	#[test]
	fn oracle_selector_checks_identity_status_and_value() {
		let case = "polars_io__pl_async__get_concurrency_limit";
		let mut report = json!({"results":[
			{"id":"another_case","status":"match","detail":"31"},
			{"id":case,"status":"match","detail":"30"},
		]});
		oracle(&mut report, 30).unwrap();
		assert_eq!(report["results"][0]["detail"], "31");
		assert_eq!(report["results"][1]["detail"], "<CPU COUNT>");
		report["results"][1]["detail"] = json!("0");
		assert!(oracle(&mut report, 30).is_err());
	}

	#[test]
	fn an_absent_required_field_fails_independently_of_the_peer() {
		let bad = json!({"binding":{"request":{},"environment":{"CARGO_BUILD_JOBS":"14"}},"results":{"host_paths":{"elapsed_seconds":2}}});
		assert!(require_fields("cross", &bad).is_err());
	}

	#[test]
	fn thread_projection_preserves_the_guest_thread_and_input_counts() {
		let record = |tid| {
			let key = format!("(42000, {tid}, 0)");
			json!({"boundary": {"thread":[42000, tid, 0], "input_threads":{key:{"clock_entries":9,"seed_entries":1}}}})
		};
		let side = |tid| json!({"baseline":{"records":[record(tid)]},"candidate":{"records":[]}});
		let (mut nano, mut strix) = (side(150), side(450));
		record_threads(&mut nano).unwrap();
		record_threads(&mut strix).unwrap();
		assert_eq!(nano, strix);
		strix["baseline"]["records"][0]["boundary"]["input_threads"]["(42000, <TID>, 0)"]["clock_entries"] =
			json!(10);
		assert_ne!(nano, strix);
	}
}
