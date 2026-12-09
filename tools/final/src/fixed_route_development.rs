//! A standalone gate may carry forward a verified candidate's inner capture.
//! Keep the recorded measurement and the new launcher observations distinct.
use super::{contextual_key, gate_anchor_key, read, verified};
use crate::fixed_route;
use crate::fixed_route_images as images;
use crate::pyjson::identity;
use crate::receipt::digest;
use anyhow::{Context, Result, ensure};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(super) struct Prior {
	pub capture: Value,
	pub build: Option<Value>,
	path: PathBuf,
	sha256: String,
}

pub(super) fn load(path: &Path, recipe: &Value, policy: &Value, anchor: &str) -> Result<Prior> {
	let path = path.canonicalize()?;
	let sha256 = digest(&path)?;
	let result = read(&path)?;
	ensure!(
		result["status"] == "PASS",
		"previous standalone gate did not pass"
	);
	let capture = verified(result["candidate"].clone())?;
	check_measurement_context(&capture, recipe, policy, gate_anchor_key(&result)?, anchor)?;
	let paths = &capture["capture_paths"];
	let runner = capture["binary_sha256"]
		.as_str()
		.context("candidate runner digest")?;
	ensure!(
		capture["capture_key"] == contextual_key(runner, recipe, paths)?,
		"previous candidate capture key differs"
	);
	fixed_route::validate_capture_matrix(&capture["records"], policy)?;
	let build = result
		.get("candidate_build")
		.filter(|row| {
			row["measured"] == paths["measured"] && row["source_commit"] == capture["revision"]
		})
		.cloned();
	ensure!(digest(&path)? == sha256, "previous gate receipt changed");
	Ok(Prior {
		capture,
		build,
		path,
		sha256,
	})
}

fn check_measurement_context(
	capture: &Value,
	recipe: &Value,
	policy: &Value,
	recorded_anchor: &str,
	anchor: &str,
) -> Result<()> {
	let paths = &capture["capture_paths"];
	ensure!(
		capture["recipe"] == *recipe
			&& capture["policy_sha256"] == identity(policy)?
			&& capture["measurement_policy_sha256"]
				== identity(&fixed_route::measurement_policy(policy)?)?
			&& recorded_anchor == anchor
			&& paths["role"] == "candidate"
			&& paths["launch_sha256"] == policy["installed_setup"]["launch_sha256"],
		"previous candidate recipe, policy, anchor or launch context differs"
	);
	Ok(())
}

fn launcher_changed(prior: &Prior, build: &Value) -> bool {
	prior.capture["capture_paths"]["measured"]["installed"] != build["measured"]["installed"]
}

pub(super) fn matches_inner(prior: &Prior, build: &Value) -> bool {
	let measured = &build["measured"];
	let old = &prior.capture["capture_paths"]["measured"];
	["runner", "engine", "version", "target"]
		.into_iter()
		.all(|field| !measured[field].is_null() && measured[field] == old[field])
}

pub(super) fn rebind(
	prior: &Prior,
	build: &Value,
	vectors: &Value,
	policy: &Value,
) -> Result<Value> {
	ensure!(matches_inner(prior, build), "candidate payload changed");
	ensure!(
		digest(&prior.path)? == prior.sha256,
		"prior receipt changed during capture"
	);
	let measured = &build["measured"];
	let mut candidate = verified(prior.capture.clone())?;
	let refresh_launcher = launcher_changed(prior, build);
	let parts = ["binary", "engine_binary", "installed_binary"];
	for (field, role) in parts.into_iter().zip(["runner", "engine", "installed"]) {
		let path = build[field]
			.as_str()
			.with_context(|| format!("missing candidate {role} file"))?;
		candidate["artifacts"][path] = measured[role]["sha256"].clone();
		candidate[field] = json!(path);
	}
	let mut additional = Map::new();
	let rows = candidate["records"]
		.as_array_mut()
		.context("missing candidate capture rows")?;
	if refresh_launcher {
		let refresh = vectors["refresh"]
			.as_object()
			.context("fresh outer dispatch required")?;
		let direct = vectors["direct"]
			.as_array()
			.context("fresh launcher outputs required")?;
		ensure!(
			direct.len() == rows.len() && refresh.len() == 2,
			"incomplete launcher refresh"
		);
		let mut direct_paths = BTreeSet::new();
		for (row, replay) in rows.iter_mut().zip(direct) {
			let mode = row["policy"].as_str().context("capture mode")?.to_owned();
			ensure!(
				replay["kind"] == row["kind"]
					&& replay["mode"] == mode
					&& replay["size"] == row["n"],
				"launcher output checked the wrong corpus row"
			);
			let artifacts = replay["artifacts"]
				.as_object()
				.context("launcher output files")?;
			for (name, field) in [
				("program.rn", "fixture_sha256"),
				("stdout", "stdout_sha256"),
				("stderr", "stderr_sha256"),
			] {
				let (path, sha) = artifacts
					.iter()
					.find(|(path, _)| Path::new(path).file_name().is_some_and(|n| n == name))
					.with_context(|| format!("missing direct launcher file {name}"))?;
				ensure!(
					sha == &row[field] && direct_paths.insert(path.clone()),
					"direct launcher file differs or was reused"
				);
				additional.insert(path.clone(), sha.clone());
			}
			let dispatch = refresh.get(&mode).context("missing installed mode")?;
			row["dispatch"] = dispatch.clone();
			if dispatch.get("relative_relocations").is_some() {
				row["relocation_images"] = measured.clone();
			} else if let Some(row) = row.as_object_mut() {
				row.remove("relocation_images");
			}
			let proof = dispatch["proof"].as_str().context("dispatch proof path")?;
			images::dispatch_proof(row, measured, &read(Path::new(proof))?)?;
			fixed_route::validate_setup_context(row, policy)?;
			for file in fixed_route::case_files(row, true)? {
				let name = file.source.to_str().context("non-UTF-8 capture artifact")?;
				additional.insert(name.to_owned(), file.sha);
			}
		}
	} else {
		ensure!(
			!vectors
				.as_object()
				.is_some_and(|v| v.contains_key("refresh")),
			"unexpected outer refresh"
		);
	}
	for row in rows {
		images::validate_row(row, measured)?;
	}
	candidate["artifacts"]
		.as_object_mut()
		.context("missing measured artifacts")?
		.extend(additional);
	fixed_route::validate_capture_matrix(&candidate["records"], policy)?;
	candidate["revision"] = build["source_commit"].clone();
	candidate["capture_paths"]["binary"] = build["binary"].clone();
	candidate["capture_paths"]["measured"] = measured.clone();
	candidate["capture_key"] = json!(contextual_key(
		build["sha256"]
			.as_str()
			.context("missing candidate digest")?,
		&candidate["recipe"],
		&candidate["capture_paths"]
	)?);
	candidate["inner_reuse"] = json!({
		"prior_receipt": prior.path,
		"prior_receipt_sha256": prior.sha256,
		"prior_capture_key": prior.capture["capture_key"],
		"measured_revision": prior.capture["revision"],
		"measurement": prior.capture["capture_paths"],
		"launcher": if refresh_launcher { "remeasured" } else { "shared" },
	});
	verified(candidate)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn changed_gate_measurement_inputs_require_a_fresh_candidate_capture() -> Result<()> {
		let recipe = json!({
			"build": ["cargo", "build"],
			"toolchain": {"rustc": "pinned"},
			"fixtures": {"vector": "pinned"},
			"cpu": "host",
			"environment": "build environment",
			"run_environment": "run environment",
			"tooling": {"driver": "checked"},
			"valgrind": "measurer",
		});
		let policy = json!({"installed_setup": {"launch_sha256": {"launcher": "checked"}}});
		let capture = json!({
			"recipe": recipe,
			"policy_sha256": identity(&policy)?,
			"measurement_policy_sha256": identity(&fixed_route::measurement_policy(&policy)?)?,
			"capture_paths": {"role": "candidate", "launch_sha256": policy["installed_setup"]["launch_sha256"]},
		});
		check_measurement_context(&capture, &recipe, &policy, "anchor", "anchor")?;
		for field in recipe.as_object().unwrap().keys() {
			let mut changed = recipe.clone();
			changed[field] = json!("different input");
			assert!(
				check_measurement_context(&capture, &changed, &policy, "anchor", "anchor").is_err(),
				"{field}"
			);
		}
		let mut changed = policy.clone();
		changed["per_record_per_mille"] = json!(1);
		assert!(
			check_measurement_context(&capture, &recipe, &changed, "anchor", "anchor").is_err()
		);
		assert!(check_measurement_context(&capture, &recipe, &policy, "anchor", "other").is_err());
		let mut capture = capture;
		capture["capture_paths"]["launch_sha256"] = json!({"launcher": "different launch"});
		assert!(check_measurement_context(&capture, &recipe, &policy, "anchor", "anchor").is_err());
		Ok(())
	}

	#[test]
	fn payload_changes_replace_inner_evidence_and_launcher_changes_refresh_only_dispatch() {
		let build = json!({"measured": {
			"runner": {"sha256": "helper"},
			"engine": {"sha256": "engine"},
			"installed": {"sha256": "launcher"},
			"version": "abi",
			"target": "host",
		}});
		let prior = Prior {
			capture: json!({"capture_paths": {"measured": build["measured"]}}),
			build: None,
			path: PathBuf::new(),
			sha256: String::new(),
		};
		assert!(matches_inner(&prior, &build));
		assert!(!launcher_changed(&prior, &build));
		for role in ["runner", "engine"] {
			let mut changed = build.clone();
			changed["measured"][role]["sha256"] = json!("new digest");
			assert!(!matches_inner(&prior, &changed), "{role}");
		}
		for field in ["version", "target"] {
			let mut changed = build.clone();
			changed["measured"][field] = json!("new context");
			assert!(!matches_inner(&prior, &changed), "{field}");
		}
		let mut changed = build;
		changed["measured"]["installed"]["sha256"] = json!("new launcher");
		assert!(matches_inner(&prior, &changed));
		assert!(launcher_changed(&prior, &changed));
	}
}
