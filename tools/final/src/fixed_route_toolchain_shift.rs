//! ADR 0425 Decision 8. Keep the original bands and mark the exact
//! instruction counts accepted for the old-to-new toolchain comparison.
use anyhow::{Context as _, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

pub(crate) const POLICY_KEY: &str = "toolchain_shift_acceptance_sha256";
pub(crate) const RECEIPT_KEY: &str = "toolchain_shift_acceptance";
pub(crate) const VERDICT: &str = "accepted_toolchain_shift";
const RECORD: &[u8] = include_bytes!("../../../plans/impl/0425_toolchain_shift_acceptance.json");

const ROW_FIELDS: [&str; 7] = ["kind", "mode", "metric", "B1", "B5", "C1", "C5"];

fn matches_row(row: &Value, accepted: &Value) -> bool {
	row["pass_all"] == false
		&& row["level_pass"] == false
		&& row["growth_pass"] == false
		&& row["dispatch_levels"].as_array().is_some_and(|levels| {
			levels.len() == 2 && levels.iter().all(|level| level["pass"] == true)
		})
		&& ROW_FIELDS.iter().all(|field| row[field] == accepted[field])
}

pub(super) fn apply(
	policy: &Value,
	baseline: &Value,
	candidate: &Value,
	scored: &mut Value,
) -> Result<()> {
	let Some(digest) = policy.get(POLICY_KEY) else {
		return Ok(());
	};
	ensure!(
		digest == &json!(crate::pyjson::hex(&Sha256::digest(RECORD))),
		"unreviewed ADR 0425 toolchain shift acceptance"
	);
	let record: Value = serde_json::from_slice(RECORD)?;
	let toolchain_matches = |capture: &Value, toolchain: &Value| {
		["rustc", "cargo"]
			.iter()
			.all(|name| capture["recipe"]["toolchain"][name] == toolchain[name])
	};
	if baseline["revision"] != record["baseline"]
		|| !toolchain_matches(baseline, &record["baseline_toolchain"])
		|| !toolchain_matches(candidate, &record["candidate_toolchain"])
	{
		return Ok(());
	}
	let accepted = record["rows"]
		.as_array()
		.context("ADR 0425 acceptance rows")?;
	let per_record = scored["per_record"]
		.as_array_mut()
		.context("per-record bands")?;
	let mut matched = false;
	for row in per_record.iter_mut() {
		if accepted.iter().any(|entry| matches_row(row, entry)) {
			row[VERDICT] = json!(true);
			matched = true;
		}
	}
	if matched {
		let per_record_pass = per_record
			.iter()
			.all(|r| r["pass_all"] == true || r[VERDICT] == true);
		let cumulative_pass = scored["cumulative"]
			.as_array()
			.context("cumulative bands")?
			.iter()
			.all(|r| r["pass_all"] == true);
		scored[RECEIPT_KEY] = record;
		if per_record_pass && cumulative_pass {
			scored["status"] = json!("PASS");
			scored["effective_verdict"] = json!(VERDICT);
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn acceptance_is_exact_and_keeps_raw_and_cumulative_verdicts() {
		let record: Value = serde_json::from_slice(RECORD).unwrap();
		let policy: Value =
			serde_json::from_str(include_str!("../../column/fixed_route_policy.json")).unwrap();
		let baseline = json!({"revision":record["baseline"],"recipe":{"toolchain":record["baseline_toolchain"]}});
		let candidate = json!({"recipe":{"toolchain":record["candidate_toolchain"]}});
		let mut rows = record["rows"].as_array().unwrap().clone();
		assert_eq!(rows.len(), 4);
		for row in &mut rows {
			row["pass_all"] = json!(false);
			row["level_pass"] = json!(false);
			row["growth_pass"] = json!(false);
			row["dispatch_levels"] = json!([{"pass":true},{"pass":true}]);
		}
		let raw = json!({"status":"FAIL","per_record":rows,"cumulative":[{"pass_all":true}]});
		let mut scored = raw.clone();
		apply(&policy, &baseline, &candidate, &mut scored).unwrap();
		assert_eq!(scored["status"], "PASS");
		assert_eq!(scored["effective_verdict"], VERDICT);
		assert_eq!(scored[RECEIPT_KEY], record);
		assert_eq!(scored["cumulative"], raw["cumulative"]);
		for row in scored["per_record"].as_array().unwrap() {
			assert_eq!(row[VERDICT], true);
			assert_eq!(row["pass_all"], false);
		}

		for (path, value) in [
			(
				"/per_record/0/C5",
				json!(raw["per_record"][0]["C5"].as_u64().unwrap() + 1),
			),
			("/per_record/0/kind", json!("loops")),
			("/per_record/0/mode", json!("on")),
			("/per_record/0/metric", json!("other")),
			("/per_record/0/dispatch_levels/1/pass", json!(false)),
			("/cumulative/0/pass_all", json!(false)),
		] {
			let mut changed = raw.clone();
			*changed.pointer_mut(path).unwrap() = value;
			apply(&policy, &baseline, &candidate, &mut changed).unwrap();
			assert_eq!(changed["status"], "FAIL", "{path}");
			if path.starts_with("/per_record/") {
				assert!(changed["per_record"][0].get(VERDICT).is_none(), "{path}");
			}
		}
		let mut other_base = baseline.clone();
		other_base["revision"] = json!("another-base");
		let mut other_compiler = candidate.clone();
		other_compiler["recipe"]["toolchain"]["rustc"] = json!("another-compiler");
		for (policy, base, changed) in [
			(&policy, &other_base, &candidate),
			(&policy, &baseline, &other_compiler),
			(&policy, &candidate, &candidate),
			(&json!({}), &baseline, &candidate),
		] {
			let mut scored = raw.clone();
			apply(policy, base, changed, &mut scored).unwrap();
			assert_eq!(scored, raw);
		}
	}
}
