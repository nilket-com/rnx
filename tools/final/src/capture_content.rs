//! Stable contents of the frozen vector capture's raw config and log.
//! Keep image identities exact while projecting their verified mount sources
//! to the guest paths. Capture-local paths and Valgrind PIDs vary by run.
use anyhow::{Context as _, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use std::path::Path;

pub(crate) fn digests(
	config: &Value,
	build: &Value,
	directory: &Path,
	valgrind: &str,
) -> Result<Value> {
	let config = stable_config(config, build, directory)?;
	let log = stable_log(valgrind)?;
	Ok(json!({
		"config_sha256": crate::pyjson::identity(&config)?,
		"valgrind_sha256": crate::pyjson::hex(&Sha256::digest(log)),
	}))
}

fn stable_config(config: &Value, build: &Value, directory: &Path) -> Result<Value> {
	// The driver writes <payload>/record/vectors/<case>/CONFIG.json.
	let payload = directory
		.ancestors()
		.nth(3)
		.context("capture payload directory")?;
	ensure!(
		directory
			.parent()
			.and_then(Path::file_name)
			.is_some_and(|n| n == "vectors")
			&& directory
				.ancestors()
				.nth(2)
				.and_then(Path::file_name)
				.is_some_and(|n| n == "record"),
		"invalid fixed-route vector directory"
	);
	let mut stable = config.clone();
	ensure!(
		config["measured"] == build["measured"],
		"capture image identities differ from the verified build"
	);
	for (field, role) in [
		("binary", "runner"),
		("engine_binary", "engine"),
		("installed_binary", "installed"),
	] {
		if role != "runner"
			&& build.get(field).is_none()
			&& config.get(field).is_none()
			&& build["measured"].get(role).is_none()
		{
			continue;
		}
		let physical = build[field]
			.as_str()
			.with_context(|| format!("missing verified build path {field}"))?;
		let logical = build["measured"][role]["path"]
			.as_str()
			.with_context(|| format!("missing measured guest path {role}"))?;
		ensure!(
			Path::new(physical).is_absolute() && config[field].as_str() == Some(physical),
			"capture path {field} differs from the verified build"
		);
		stable[field] = json!(logical);
	}
	for (field, path) in [
		("fixture", directory.join("program.rn")),
		("gdb_receipt", directory.join("GDB.json")),
		("out", directory.to_owned()),
	] {
		ensure!(
			config[field] == json!(path),
			"capture path {field} differs from its assigned vector directory"
		);
		let relative = path
			.strip_prefix(payload)
			.with_context(|| format!("capture path {field} outside its payload"))?;
		ensure!(
			relative
				.components()
				.all(|c| matches!(c, std::path::Component::Normal(_))),
			"noncanonical capture path"
		);
		stable[field] = json!(Path::new("<PAYLOAD>").join(relative));
	}
	Ok(stable)
}

fn stable_log(raw: &str) -> Result<String> {
	const VGDB: &str = concat!(
		"  target remote | /run/rnx-route/valgrind/libexec/valgrind/../../bin/vgdb",
		" --vgdb-prefix=/run/rnx-route/out/vgdb --pid="
	);
	let pid = raw
		.lines()
		.next()
		.and_then(|header| {
			let (pid, body) = header.strip_prefix("==")?.split_once("== ")?;
			(body == "Callgrind, a call-graph generating cache profiler" && is_pid(pid))
				.then_some(pid)
		})
		.context("missing Valgrind process header")?;
	let prefix = format!("=={pid}== ");
	let mut stable = String::with_capacity(raw.len());
	for segment in raw.split_inclusive('\n') {
		let Some(body) = segment.strip_prefix(&prefix) else {
			stable.push_str(segment);
			continue;
		};
		stable.push_str("==<PID>== ");
		let (line, ending) = body
			.strip_suffix('\n')
			.map_or((body, ""), |line| (line, "\n"));
		if line.strip_prefix("Parent PID: ").is_some_and(is_pid) {
			stable.push_str("Parent PID: <PARENT>");
		} else if line.strip_prefix(VGDB) == Some(pid) {
			stable.push_str(VGDB);
			stable.push_str("<PID>");
		} else {
			stable.push_str(line);
		}
		stable.push_str(ending);
	}
	Ok(stable)
}

fn is_pid(text: &str) -> bool {
	!text.is_empty() && text.bytes().all(|ch| ch.is_ascii_digit())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn config(payload: &Path) -> Value {
		let directory = payload.join("record/vectors/case");
		json!({
			"out": directory, "fixture": directory.join("program.rn"),
			"gdb_receipt": directory.join("GDB.json"),
			"binary": payload.join("record/pair/file-helper-baseline"),
			"engine_binary": payload.join("record/pair/engine-baseline.so"),
			"installed_binary": payload.join("record/pair/rnx-baseline"),
			"budget": 100, "measured": {
				"runner": {"path": "/run/rnx-route/rnx", "sha256": "runner bytes"},
				"engine": {"path": "/run/rnx-route/libengine_image.so", "sha256": "engine bytes"},
				"installed": {"path": "/run/rnx-route/installed", "sha256": "launcher bytes"}
			},
			"options": ["--native=on"]
		})
	}

	fn log(pid: u32, parent: u32) -> String {
		format!(
			"=={pid}== Callgrind, a call-graph generating cache profiler\n=={pid}== Parent PID: {parent}\n=={pid}== Collected : 42\n"
		)
	}

	#[test]
	fn published_baseline_paths_can_live_outside_the_capture_payload() {
		let payload = Path::new("/var/tmp/rnx-finals-me/run/scratch/owned-fixed-route-payload");
		let inputs = Path::new("/srv/rnx-final/target/0427/FINAL-v4/gate-inputs/candidate");
		let directory = payload.join("record/vectors/case");
		let candidate_config = config(payload);
		let mut retained = candidate_config.clone();
		retained["binary"] = json!(inputs.join("runner"));
		retained["engine_binary"] = json!(inputs.join("engine"));
		retained["installed_binary"] = json!(inputs.join("installed"));
		let expected = digests(
			&candidate_config,
			&candidate_config,
			&directory,
			&log(11, 10),
		)
		.unwrap();
		assert_eq!(
			expected,
			digests(&retained, &retained, &directory, &log(21, 20)).unwrap()
		);
		let mut unrelated = retained.clone();
		unrelated["binary"] = json!("/tmp/unbound-runner");
		assert!(digests(&unrelated, &retained, &directory, &log(21, 20)).is_err());
		let mut misplaced = retained.clone();
		misplaced["gdb_receipt"] = json!(inputs.join("GDB.json"));
		assert!(digests(&misplaced, &retained, &directory, &log(21, 20)).is_err());
		let mut changed_image = retained.clone();
		changed_image["measured"]["installed"]["sha256"] = json!("changed");
		assert_ne!(
			expected,
			digests(&changed_image, &changed_image, &directory, &log(21, 20)).unwrap()
		);
	}

	#[test]
	fn stable_config_preserves_engine_identity_budget_and_options() {
		let a = Path::new("/tmp/nano");
		let b = Path::new("/var/tmp/strix");
		let config_a = config(a);
		let first = digests(
			&config_a,
			&config_a,
			&a.join("record/vectors/case"),
			&log(11, 10),
		)
		.unwrap();
		let mut peer = config(b);
		let project = |config: &Value| {
			digests(config, config, &b.join("record/vectors/case"), &log(21, 20)).unwrap()
		};
		assert_eq!(first, project(&peer));
		peer["options"][0] = json!("--native=off");
		assert_ne!(first, project(&peer));
		peer = config(b);
		peer["budget"] = json!(101);
		assert_ne!(first, project(&peer));
		peer = config(b);
		peer["measured"]["engine"]["sha256"] = json!("changed");
		assert_ne!(first, project(&peer));
	}

	#[test]
	fn valgrind_projection_keeps_instruction_counts_and_added_diagnostics() {
		let first = stable_log(&log(11, 10)).unwrap();
		let next = log(21, 20);
		assert_eq!(first, stable_log(&next).unwrap());
		assert_ne!(first, stable_log(&next.replace("42", "43")).unwrap());
		assert_ne!(
			first,
			stable_log(&format!("{next}==21== new diagnostic\n")).unwrap()
		);
	}
}
