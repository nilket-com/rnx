//! Score the calibration's measured pair with the same code that scores a final.
use anyhow::{Context as _, Result, ensure};
use rnx_final::{fixed_route as route, fixed_route_stage as stage, receipt};
use serde_json::{Value, json};
use std::{env, fs, path::Path};

fn read(path: &Path) -> Result<Value> {
	Ok(serde_json::from_slice(&fs::read(path)?)?)
}

/// Rescore retained profiles using the receipt's own baseline and anchor.
/// Verify the published result independently before changing its level rule.
fn historical(root: &Path, dir: &Path, output: &Path) -> Result<()> {
	let gate = read(&dir.join("RESULT.json"))?;
	route::drift::revalidate_receipt(&gate, Some(dir), Some(root), None)?;
	let mut policy = gate["policy"].clone();
	policy["setup_level_rule"] = json!("base_per_mille_v1");
	route::validate_policy(&policy)?;
	let next = route::compare(
		&gate["baseline"]["records"],
		&gate["candidate"]["records"],
		&policy,
		5,
	)?;
	let anchor = read(&dir.join("ANCHOR-EVIDENCE.json"))?;
	let cumulative = route::compare(
		&anchor["records"],
		&gate["candidate"]["records"],
		&policy,
		10,
	)?;
	let recorded = gate["cumulative"]
		.as_array()
		.context("old cumulative rows")?;
	ensure!(
		recorded.len() == cumulative.len(),
		"missing cumulative rows"
	);
	for (old, new) in recorded.iter().zip(&cumulative) {
		let mut old = old.clone();
		old.as_object_mut()
			.context("cumulative row")?
			.remove("ordinary_pass_all");
		ensure!(&old == new, "cumulative scores changed");
	}
	let old_rows = gate["per_record"]
		.as_array()
		.context("old per-record rows")?;
	ensure!(old_rows.len() == next.len(), "missing per-record rows");
	let mut changes = Vec::new();
	for (old, new) in old_rows.iter().zip(&next) {
		for key in ["kind", "metric", "mode"] {
			ensure!(old[key] == new[key], "row identity changed");
		}
		if new["mode"] == "on" {
			for i in 0..2 {
				let a = &old["phases"]["setup"][i];
				let b = &new["phases"]["setup"][i];
				if a["pass"] != b["pass"] || b["frozen_pass"] != b["pass"] {
					changes.push(
						json!({"kind":new["kind"],"metric":new["metric"],"axis":b["axis"],
                        "published":a["pass"],"frozen":b["frozen_pass"],"new":b["pass"],
                        "raw_delta":b["delta"],"new_allowance":b["allowance"]}),
					);
				}
			}
		}
	}
	let all = next
		.iter()
		.chain(&cumulative)
		.all(|r| r["pass_all"] == true);
	receipt::atomic_json(
		output,
		&json!({"receipt":dir,"changes":changes,"old_rows":old_rows,
        "new_rows":next,"old_status":gate["status"],"old_verdict":gate["effective_verdict"],
        "all_numeric_rows_pass":all,"cumulative_identical":true}),
	)?;
	Ok(())
}

fn main() -> Result<()> {
	let args: Vec<_> = env::args_os().skip(1).collect();
	let root = fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))?;
	if let [flag, directory, out] = args.as_slice()
		&& flag == "--historical"
	{
		return historical(&root, Path::new(directory), Path::new(out));
	}
	ensure!(args.len() == 1, "expected the paired calibration directory");
	let dir = fs::canonicalize(&args[0])?;
	let policy = read(&root.join(route::POLICY))?;
	route::validate_policy(&policy)?;
	let pairs = read(&dir.join("pair/RESULT.json"))?;
	ensure!(pairs["status"] == "PASS", "pair build failed");
	let builds = pairs["builds"].as_array().context("pair builds")?;
	let vectors = dir.join("vectors");
	let valgrind = fs::canonicalize(env::var_os("RNX_VALGRIND_ROOT").context("Valgrind root")?)?;
	let environment: std::collections::BTreeMap<_, _> = env::vars().collect();
	let mut host = stage::Live {
		env: environment.clone(),
		guardian: env::current_exe()?,
		groups: dir.clone(),
		stop: None,
	};
	let mut recipe = stage::recipe(&root, &policy, &environment, &mut host)?;
	recipe["valgrind"] = json!(receipt::digest(&valgrind.join("bin/valgrind"))?);
	let roles = stage::capture_receipts(
		&read(&vectors.join("RESULT.json"))?,
		builds,
		&policy,
		&recipe,
		&vectors,
		&root,
		&valgrind,
	)?;
	let rows = route::compare(&roles[0]["records"], &roles[1]["records"], &policy, 5)?;
	let pass = rows
		.iter()
		.filter(|r| r["mode"] == "on")
		.all(|r| r["pass_all"] == true);
	receipt::atomic_json(
		&dir.join("score.json"),
		&json!({
			"status": if pass { "PASS" } else { "FAIL" },
			"base": roles[0]["revision"], "variant": roles[1]["revision"], "recipe":recipe,
			"policy_sha256": roles[1]["policy_sha256"], "rows": rows,
		}),
	)?;
	println!(
		"{} {}",
		if pass { "PASS" } else { "FAIL" },
		dir.join("score.json").display()
	);
	Ok(())
}
