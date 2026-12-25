//! The strix anchor is a fresh capture of the published anchor's exact
//! payload. A signed implementation must approve its immutable receipt.
use crate::fixed_route::{self, Cache};
use crate::receipt::digest;
use crate::runtime_anchor::{Chain, Inputs};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const APPROVAL: &str = "tools/final/strix-anchor-approval.json";
const NANO_APPROVAL: &str = "tools/final/nano-anchor-approval.json";

fn read(path: &Path) -> Result<Value> {
	serde_json::from_slice(&std::fs::read(path)?)
		.with_context(|| format!("read {}", path.display()))
}

pub(crate) fn on_strix() -> Result<bool> {
	Ok(std::fs::read_to_string("/proc/sys/kernel/hostname")?.trim() == "strix")
}

pub(crate) fn runtime_directory(
	area: &Path,
	policy: &Value,
	host: &str,
) -> Result<std::path::PathBuf> {
	ensure!(matches!(host, "nano" | "strix"), "unknown anchor host");
	let inputs = &policy["installed_setup"]["outer_reference"]["host_inputs"];
	ensure!(inputs.is_object(), "missing runtime inputs for anchor");
	Ok(area
		.join("runtime-anchors")
		.join(crate::pyjson::identity(inputs)?)
		.join(host))
}

pub(crate) fn runtime_reference(
	area: &Path,
	root: &Path,
	policy: &Value,
) -> Result<(String, Value, Value)> {
	let approval = read(&root.join(NANO_APPROVAL))?;
	let publication = approval["publication"]
		.as_str()
		.context("missing source publication")?;
	let previous_key = approval["previous_capture_key"]
		.as_str()
		.context("missing previous capture key")?;
	let output = crate::child::git_command()
		.current_dir(root)
		.args(["show", &format!("{publication}:{}", fixed_route::POLICY)])
		.output()?;
	ensure!(
		output.status.success(),
		"cannot read source publication's fixed-route policy"
	);
	let previous: Value = serde_json::from_slice(&output.stdout)?;
	ensure!(
		previous["anchor"] == policy["anchor"]
			&& previous["installed_setup"]["outer_reference"]["host_inputs"]
				!= policy["installed_setup"]["outer_reference"]["host_inputs"],
		"runtime recapture needs the same source anchor and a different pinned runtime"
	);
	let (anchor, build) = crate::gate_inputs::published_anchor(area, root, publication, &previous)?;
	ensure!(
		anchor["capture_key"] == previous_key,
		"published source anchor differs"
	);
	Ok((publication.into(), anchor, build))
}

pub(crate) fn runtime_capture(
	area: &Path,
	policy: &Value,
	host: &str,
	approval: &Value,
) -> Result<(Value, Value)> {
	let dir = runtime_directory(area, policy, host)?;
	let receipt = dir.join("RESULT.json");
	ensure!(
		approval["runtime_receipt_sha256"] == digest(&receipt)?,
		"{host} runtime anchor receipt differs from approval"
	);
	let packet = read(&receipt)?;
	let host_file = dir.join("HOST.json");
	let capture = Path::new(
		packet["runtime_capture_path"]
			.as_str()
			.context("missing runtime capture")?,
	);
	let key = packet["runtime_capture_key"]
		.as_str()
		.context("missing runtime capture key")?;
	ensure!(
		packet["status"] == "PASS"
			&& packet["publication_eligible"] == false
			&& packet["anchor_publication"] == approval["publication"]
			&& packet["runtime_capture_key"] == approval["capture_key"]
			&& packet["host_sha256"] == digest(&host_file)?
			&& read(&host_file)?["host"] == host
			&& capture.parent() == Some(dir.join("capture").as_path())
			&& capture.canonicalize()? == capture
			&& packet["runtime_capture_sha256"] == digest(&capture.join("ANCHOR.json"))?,
		"invalid {host} runtime anchor qualification"
	);
	Ok((Cache::verify(capture, key)?, packet))
}

pub(crate) fn approved_runtime(
	area: &Path,
	root: &Path,
	expected: &Value,
	policy: &Value,
	on_strix: bool,
	standalone: bool,
) -> Result<Option<(Value, Value)>> {
	let approval = read(&root.join(NANO_APPROVAL))?;
	if approval.get("previous_capture_key").is_none() {
		return Ok(None);
	}
	let chain = Chain::read(root, policy, expected)?;
	let (first, build) = recipe_capture(area, root, chain.first(), on_strix, standalone)?;
	let capture = chain.verify(area, root, first, standalone)?;
	let recipe = &capture["recipe"];
	ensure!(
		capture["revision"] == policy["anchor"]
			&& capture["binary_sha256"] == build["sha256"]
			&& capture["capture_paths"]["measured"] == build["measured"]
			&& recipe["build"] == expected["build"]
			&& recipe["toolchain"] == expected["toolchain"]
			&& fixed_route::measurement_recipe(recipe)?
				== fixed_route::measurement_recipe(expected)?,
		"approved runtime anchor differs from the published build or host measurement recipe"
	);
	Ok(Some((capture, build)))
}

/// The capture and the build that were approved before any later update of the
/// library, checked with the policy and the recipe of that time.
pub(crate) fn recipe_capture(
	area: &Path,
	root: &Path,
	inputs: &Inputs,
	on_strix: bool,
	standalone: bool,
) -> Result<(Value, Value)> {
	let Inputs {
		policy,
		recipe: expected,
	} = inputs;
	let approval = read(&root.join(NANO_APPROVAL))?;
	let (publication, previous, build) = runtime_reference(area, root, policy)?;
	let (nano, nano_packet) = runtime_capture(area, policy, "nano", &approval)?;
	ensure!(
		nano_packet["previous_capture_key"] == previous["capture_key"],
		"nano source anchor changed"
	);
	ensure!(
		!on_strix
			|| expected["tooling"]
				.get("ci/execute_guard/module-map.tsv")
				.is_none(),
		"unqualified strix recipe"
	);
	let capture = if on_strix {
		let strix_approval = read(&root.join(APPROVAL))?;
		let (strix, packet) = runtime_capture(area, policy, "strix", &strix_approval)?;
		ensure!(
			packet["anchor_publication"] == publication
				&& packet["previous_capture_key"] == previous["capture_key"]
				&& packet["nano_capture_key"] == nano["capture_key"]
				&& packet["nano_capture_sha256"] == crate::pyjson::identity(&nano)?
				&& differences(&nano, &strix, policy)?.is_empty(),
			"strix runtime anchor differs from the refreshed nano reference"
		);
		strix
	} else {
		// Keep the original nano capture as the reference for the strix
		// qualification. The tool-only refresh has a separate immutable slot.
		let tool = read(&root.join("tools/final/nano-binutils-approval.json"))?;
		let pins = read(&root.join("tools/final/host-tools.json"))?;
		let path = tool_area(area, &pins, &tool, &nano)?;
		let (tool_capture, packet) = runtime_capture(&path, policy, "nano", &tool)?;
		ensure!(
			packet["anchor_publication"] == publication
				&& packet["previous_capture_key"] == previous["capture_key"]
				&& tool_capture["recipe"]["tooling"]["nm"] == tool["nm_sha256"],
			"wrong nano tool capture"
		);
		crate::recipe_anchor::verify(area, root, policy, expected, &tool_capture, standalone)?
	};
	Ok((capture, build))
}

pub(crate) fn tool_area(
	area: &Path,
	pins: &Value,
	approval: &Value,
	nano: &Value,
) -> Result<std::path::PathBuf> {
	let nm = approval["nm_sha256"]
		.as_str()
		.context("missing nm digest")?;
	ensure!(
		nm.len() == 64
			&& nm.bytes().all(|b| b.is_ascii_hexdigit())
			&& pins["native"]["/usr/bin/nm"] == nm
			&& approval["prior_runtime_capture_key"].is_string()
			&& approval["prior_runtime_capture_key"] == nano["capture_key"],
		"wrong nano tool approval"
	);
	Ok(area.join("tool-anchors").join(nm))
}

fn inputs_match(reference: &Value, measured: &Value) -> Result<()> {
	let mut before = fixed_route::measurement_recipe(reference)?;
	let mut after = fixed_route::measurement_recipe(measured)?;
	before
		.as_object_mut()
		.context("anchor recipe fields")?
		.remove("cpu");
	after
		.as_object_mut()
		.context("strix recipe fields")?
		.remove("cpu");
	ensure!(
		before == after
			&& reference["build"] == measured["build"]
			&& reference["toolchain"] == measured["toolchain"],
		"strix qualification differs from the frozen measurement recipe outside CPU identity"
	);
	Ok(())
}

type Case<'a> = (&'a str, &'a str, u64);

pub(crate) fn cases(capture: &Value) -> Result<BTreeMap<Case<'_>, &Value>> {
	let mut result = BTreeMap::new();
	for row in capture["records"]
		.as_array()
		.context("missing anchor cases")?
	{
		let key = (
			row["kind"].as_str().context("missing anchor case kind")?,
			row["policy"].as_str().context("missing anchor case mode")?,
			row["n"].as_u64().context("missing anchor case size")?,
		);
		ensure!(result.insert(key, row).is_none(), "duplicate anchor case");
	}
	ensure!(result.len() == 32, "expected the 32 frozen anchor cases");
	Ok(result)
}

fn counters(accounting: &Value) -> Result<[u64; 4]> {
	let mut counters = [0; 4];
	for (name, count) in ["rnx_Ir", "other_Ir", "dynamic_Ir", "total_Ir"]
		.into_iter()
		.zip(&mut counters)
	{
		*count = accounting[name]
			.as_u64()
			.with_context(|| format!("missing count {name}"))?;
	}
	Ok(counters)
}

fn changed_functions(old: &Value, new: &Value) -> Vec<Value> {
	let mut changes = Vec::new();
	for field in ["rnx_functions", "other_functions", "dynamic_functions"] {
		let keys: BTreeSet<_> = [old, new]
			.into_iter()
			.flat_map(|accounting| {
				accounting[field]
					.as_object()
					.into_iter()
					.flat_map(|map| map.keys())
			})
			.collect();
		for name in keys {
			if old[field][name] != new[field][name] {
				changes.push(
					json!({"kind":field,"name":name,"nano":old[field][name],"strix":new[field][name]}),
				);
			}
		}
	}
	changes
}

pub(crate) fn differences(
	reference: &Value,
	measured: &Value,
	policy: &Value,
) -> Result<Vec<Value>> {
	inputs_match(&reference["recipe"], &measured["recipe"])?;
	ensure!(
		reference["revision"] == measured["revision"]
			&& reference["binary_sha256"] == measured["binary_sha256"]
			&& reference["capture_paths"]["measured"] == measured["capture_paths"]["measured"]
			&& reference["capture_paths"]["launch_sha256"]
				== measured["capture_paths"]["launch_sha256"],
		"strix anchor does not bind the same executable and launch"
	);
	fixed_route::validate_capture_matrix(&reference["records"], policy)?;
	fixed_route::validate_capture_matrix(&measured["records"], policy)?;
	let before = cases(reference)?;
	let after = cases(measured)?;
	ensure!(
		before.keys().eq(after.keys()),
		"the anchor case matrix differs"
	);
	let mut differences = Vec::new();
	for (key, old) in before {
		let new = after[&key];
		let mut lanes = vec![("total", &old["accounting"], &new["accounting"])];
		for name in ["setup", "execution"] {
			let a = &old["phases"][name];
			let b = &new["phases"][name];
			ensure!(
				a.is_null() == b.is_null(),
				"missing anchor lane {key:?}/{name}"
			);
			if !a.is_null() {
				lanes.push((name, &a["accounting"], &b["accounting"]));
			}
		}
		for (lane, old, new) in lanes {
			let left = counters(old)?;
			let right = counters(new)?;
			if left != right {
				differences.push(json!({"case":key,"lane":lane,"nano":left,"strix":right,
					"functions":changed_functions(old,new)}));
			}
		}
		for field in [
			"status",
			"fixture_sha256",
			"stdout_sha256",
			"stderr_sha256",
			"launch_sha256",
		] {
			if old[field] != new[field] {
				differences
					.push(json!({"case":key,"field":field,"nano":old[field],"strix":new[field]}));
			}
		}
	}
	Ok(differences)
}

pub(crate) fn approved(
	area: &Path,
	root: &Path,
	expected: &Value,
	policy: &Value,
) -> Result<(Value, Value)> {
	let approval = read(&root.join(APPROVAL)).context("missing signed strix anchor approval")?;
	let publication = approval["publication"]
		.as_str()
		.context("missing original anchor publication")?;
	let dir = area.join("strix-anchor-qualified");
	let proposal = dir.join("RESULT.json");
	ensure!(
		approval["qualification_sha256"] == digest(&proposal)?,
		"strix qualification receipt differs from approval"
	);
	let packet = read(&proposal)?;
	ensure!(
		packet["status"] == "PASS"
			&& packet["publication_eligible"] == false
			&& packet["host_sha256"] == digest(&dir.join("HOST.json"))?
			&& packet["anchor_publication"] == publication
			&& packet["differences"] == json!([]),
		"invalid strix anchor qualification"
	);
	let cache = Path::new(
		packet["qualified_capture_path"]
			.as_str()
			.context("missing qualified capture")?,
	);
	ensure!(
		cache.starts_with(dir.join("capture"))
			&& cache.canonicalize()? == cache
			&& packet["qualified_capture_sha256"] == digest(&cache.join("ANCHOR.json"))?,
		"qualified capture differs"
	);
	let key = packet["qualified_capture_key"]
		.as_str()
		.context("missing capture key")?;
	let strix = Cache::verify(cache, key)?;
	let (nano, build) = crate::gate_inputs::published_anchor(area, root, publication, policy)?;
	ensure!(
		packet["nano_capture_key"] == nano["capture_key"]
			&& packet["nano_capture_sha256"] == crate::pyjson::identity(&nano)?
			&& packet["anchor_artifacts"] == strix["artifacts"]
			&& strix["recipe"]["build"] == expected["build"]
			&& strix["recipe"]["toolchain"] == expected["toolchain"]
			&& fixed_route::measurement_recipe(&strix["recipe"])?
				== fixed_route::measurement_recipe(expected)?,
		"approved strix anchor is incompatible with this host or the frozen reference"
	);
	ensure!(
		differences(&nano, &strix, policy)?.is_empty(),
		"qualified anchor accounting changed"
	);
	Ok((strix, build))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn tool_capture_is_bound_to_both_the_previous_approval_and_the_current_nm() {
		let nm = "a".repeat(64);
		let pins = json!({"native":{"/usr/bin/nm":nm}});
		let nano = json!({"capture_key":"original"});
		let mut approval = json!({"nm_sha256":nm,"prior_runtime_capture_key":"original"});
		let area = Path::new("evidence");
		assert_eq!(
			tool_area(area, &pins, &approval, &nano).unwrap(),
			area.join("tool-anchors").join(&nm)
		);
		approval["nm_sha256"] = json!("b".repeat(64));
		assert!(tool_area(area, &pins, &approval, &nano).is_err());
		approval["nm_sha256"] = json!(nm);
		approval["prior_runtime_capture_key"] = json!("other");
		assert!(tool_area(area, &pins, &approval, &nano).is_err());
	}

	#[test]
	fn nano_refuses_a_strix_packet_installed_in_its_runtime_slot() {
		let area = std::env::temp_dir().join(crate::receipt::invocation_id());
		let policy =
			json!({"installed_setup":{"outer_reference":{"host_inputs":{"runtime":"pinned"}}}});
		let nano = runtime_directory(&area, &policy, "nano").unwrap();
		let strix = runtime_directory(&area, &policy, "strix").unwrap();
		for (host, dir) in [("nano", &nano), ("strix", &strix)] {
			std::fs::create_dir_all(dir).unwrap();
			let host_file = dir.join("HOST.json");
			crate::receipt::atomic_json(&host_file, &json!({"host": host})).unwrap();
			crate::receipt::atomic_json(
				&dir.join("RESULT.json"),
				&json!({
					"status":"PASS",
					"publication_eligible":false,
					"runtime_capture_path":dir.join("capture/anchor"),
					"runtime_capture_key":"anchor",
					"host_sha256":digest(&host_file).unwrap(),
				}),
			)
			.unwrap();
		}
		let receipt = nano.join("RESULT.json");
		let approved = json!({"runtime_receipt_sha256":digest(&receipt).unwrap()});
		std::fs::copy(strix.join("HOST.json"), nano.join("HOST.json")).unwrap();
		std::fs::copy(strix.join("RESULT.json"), receipt).unwrap();
		let rejected = runtime_capture(&area, &policy, "nano", &approved);
		std::fs::remove_dir_all(area).unwrap();
		assert_eq!(
			rejected.unwrap_err().to_string(),
			"nano runtime anchor receipt differs from approval"
		);
	}
}
