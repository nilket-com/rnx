//! Replay the pinned pre-hand-in corpus with a verified installed launcher.
use crate::receipt::{atomic_json, digest};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

const USAGE: &str = "usage: rnx-final corpus --gate RESULT --cases DIR --baseline RESULT --oracle BIN --out RESULT [--reuse RESULT]";
const FLAGS: [&str; 2] = ["--color=never", "run"];

fn inputs(args: &[OsString]) -> Result<BTreeMap<&str, PathBuf>> {
	let mut inputs = BTreeMap::new();
	let mut args = args.iter();
	while let Some(name) = args.next() {
		let name = name.to_str().context(USAGE)?;
		ensure!(
			matches!(
				name,
				"--gate" | "--cases" | "--baseline" | "--oracle" | "--out" | "--reuse"
			),
			"{USAGE}"
		);
		ensure!(
			inputs
				.insert(name, args.next().context(USAGE)?.into())
				.is_none(),
			"{USAGE}"
		);
	}
	for name in ["--gate", "--cases", "--baseline", "--oracle", "--out"] {
		ensure!(inputs.contains_key(name), "{USAGE}");
	}
	Ok(inputs)
}

fn read(path: &Path) -> Result<Value> {
	serde_json::from_reader(fs::File::open(path)?)
		.with_context(|| format!("read {}", path.display()))
}

fn files(root: &Path, directory: &Path, manifest: &mut BTreeMap<PathBuf, Value>) -> Result<()> {
	for entry in fs::read_dir(directory)? {
		let entry = entry?;
		let path = entry.path();
		let relative = path.strip_prefix(root)?.to_path_buf();
		let ty = entry.file_type()?;
		if ty.is_dir() {
			manifest.insert(relative, json!("directory"));
			files(root, &path, manifest)?;
		} else if ty.is_file() {
			let executable = entry.metadata()?.permissions().mode() & 0o111 != 0;
			manifest.insert(relative, json!([digest(&path)?, executable]));
		} else {
			bail!("non-regular corpus input: {}", path.display());
		}
	}
	Ok(())
}

fn case_inputs(cases: &Path, rows: &[Value]) -> Result<BTreeMap<PathBuf, Value>> {
	let mut manifest = BTreeMap::new();
	let mut ids = BTreeMap::<_, BTreeSet<_>>::new();
	for row in rows {
		let name = row["id"].as_str().context("missing corpus case id")?;
		let id = Path::new(name);
		ensure!(
			matches!(
				id.components().collect::<Vec<_>>().as_slice(),
				[Component::Normal(_)]
			) && !name.contains('/'),
			"invalid corpus case id {name}"
		);
		let mode = row["mode"].as_str().context("missing corpus native mode")?;
		ensure!(
			matches!(mode, "on" | "off"),
			"invalid corpus native mode {mode}"
		);
		let modes = ids.entry(name).or_default();
		if modes.is_empty() {
			let directory = cases.join(id);
			ensure!(
				directory.canonicalize()? == directory,
				"noncanonical corpus case {name}"
			);
			files(cases, &directory, &mut manifest)?;
		}
		ensure!(modes.insert(mode), "duplicate corpus row {name}/{mode}");
		let script = id.join("script.rn");
		ensure!(
			manifest.get(&script).and_then(|r| r[0].as_str()) == row["source_sha256"].as_str(),
			"pinned corpus script changed: {name}"
		);
		ensure!(
			manifest.get(&id.join("work")) == Some(&json!("directory")),
			"missing corpus work directory: {name}"
		);
	}
	ensure!(
		ids.len() == 118 && ids.values().all(|modes| modes.len() == 2),
		"expected the 236 pinned corpus rows"
	);
	Ok(manifest)
}

fn observe(
	program: &Path,
	directory: &Path,
	mode: &str,
	debug: bool,
	env: &BTreeMap<String, OsString>,
) -> Result<Value> {
	let mut command = Command::new("/usr/bin/timeout");
	command
		.args(["--kill-after=5", "45"])
		.arg(program)
		.args(FLAGS)
		.arg(format!("--native={mode}"));
	if debug {
		command.arg("--debug-engine");
	}
	let output = command
		.arg(directory.join("script.rn"))
		.current_dir(directory.join("work"))
		.env_clear()
		.envs(env)
		.output()?;
	let exit = output
		.status
		.code()
		.context("corpus child terminated by signal")?;
	ensure!(exit != 124 && exit != 137, "corpus child timed out");
	Ok(json!({
		"exit": exit,
		"stdout": String::from_utf8(output.stdout)?,
		"stderr": String::from_utf8(output.stderr)?,
	}))
}

fn matches_baseline(actual: &Value, baseline: &Value) -> bool {
	actual["passed"] == true
		&& actual["id"] == baseline["id"]
		&& actual["mode"] == baseline["mode"]
		&& actual["source_sha256"] == baseline["source_sha256"]
		&& actual["route"] == baseline["route"]
		&& actual["auto"] == baseline["auto"]
		&& actual["legacy"] == baseline["auto"]
}

fn reusable_rows(old: &Value, key: &Value, key_sha256: &Value, rows: &[Value]) -> bool {
	old["status"] == "PASS"
		&& old["key"] == *key
		&& old["key_sha256"] == *key_sha256
		&& old["rows"].as_array().is_some_and(|previous| {
			previous.len() == rows.len()
				&& previous
					.iter()
					.zip(rows)
					.all(|(actual, baseline)| matches_baseline(actual, baseline))
		})
}

fn replay(options: &BTreeMap<&str, PathBuf>, result: &mut Value) -> Result<()> {
	let gate_path = &options["--gate"].canonicalize()?;
	let gate_sha256 = digest(gate_path)?;
	let gate = read(gate_path)?;
	ensure!(
		gate["status"] == "PASS",
		"the corpus needs a passing gate receipt"
	);
	let candidate = crate::fixed_route_stage::verified(gate["candidate"].clone())?;
	let measured = &candidate["capture_paths"]["measured"];
	let runner = Path::new(
		candidate["installed_binary"]
			.as_str()
			.context("gate did not name an installed launcher")?,
	)
	.canonicalize()?;
	let runner_sha256 = digest(&runner)?;
	ensure!(
		measured["installed"]["sha256"] == runner_sha256,
		"launcher differs from the gate"
	);
	let baseline_path = options["--baseline"].canonicalize()?;
	let baseline_sha256 = digest(&baseline_path)?;
	let baseline = read(&baseline_path)?;
	ensure!(
		baseline["status"] == "PASS",
		"expected a passing pinned corpus baseline"
	);
	let rows = baseline["rows"]
		.as_array()
		.context("missing pinned corpus rows")?;
	let cases = options["--cases"].canonicalize()?;
	let before = case_inputs(&cases, rows)?;
	let oracle = options["--oracle"].canonicalize()?;
	let oracle_sha256 = digest(&oracle)?;
	let env = BTreeMap::from([
		("PATH".to_owned(), OsString::from("/usr/bin:/bin")),
		(
			"HOME".to_owned(),
			std::env::var_os("HOME").context("no HOME for the corpus")?,
		),
		(
			"XDG_CACHE_HOME".to_owned(),
			std::env::var_os("XDG_CACHE_HOME").unwrap_or_else(|| {
				PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
					.join(".cache")
					.into_os_string()
			}),
		),
		("RNX_CONFIG".to_owned(), OsString::new()),
		("LC_ALL".to_owned(), OsString::from("C")),
	]);
	let key = json!({
		"images": measured,
		"recipe": candidate["recipe"],
		"policy": candidate["policy_sha256"],
		"anchor": crate::fixed_route_stage::gate_anchor_key(&gate)?,
		"baseline": baseline_sha256,
		"cases": crate::pyjson::identity(&before)?,
		"cases_root": cases,
		"runner": runner_sha256,
		"oracle": oracle_sha256,
		"flags": [FLAGS.join(" "), "--native={mode}", "--debug-engine", "timeout=45"],
		"environment": crate::pyjson::identity(&env)?,
		"harness": digest(Path::new("/proc/self/exe"))?,
	});
	*result = json!({
		"status": "FAIL",
		"publication_eligible": false,
		"source_commit": candidate["revision"],
		"gate_sha256": gate_sha256,
		"runner": runner,
		"key": key,
		"key_sha256": crate::pyjson::identity(&key)?,
	});
	if let Some(path) = options.get("--reuse")
		&& let Ok(old) = read(path)
		&& reusable_rows(&old, &key, &result["key_sha256"], rows)
	{
		result["rows"] = old["rows"].clone();
		result["reuse"] = json!({"receipt": path.canonicalize()?, "sha256": digest(path)?});
	} else {
		let mut observed = Vec::with_capacity(rows.len());
		for old in rows {
			let name = old["id"].as_str().context("missing corpus case id")?;
			let directory = cases.join(name);
			let mode = old["mode"].as_str().context("missing corpus mode")?;
			let diagnostics = observe(&runner, &directory, mode, true, &env)?;
			let route: Vec<_> = diagnostics["stderr"]
				.as_str()
				.unwrap_or_default()
				.lines()
				.filter(|line| line.starts_with("rnx: engine="))
				.collect();
			let auto = observe(&runner, &directory, mode, false, &env)?;
			let legacy = observe(&oracle, &directory, mode, false, &env)?;
			let mut row = json!({"id": name, "mode": mode, "source_sha256": old["source_sha256"],
				"route": route, "auto": auto, "legacy": legacy, "passed": true});
			row["passed"] = json!(matches_baseline(&row, old));
			observed.push(row);
		}
		result["rows"] = json!(observed);
	}
	ensure!(
		case_inputs(&cases, rows)? == before
			&& digest(&runner)? == runner_sha256
			&& digest(&oracle)? == oracle_sha256
			&& digest(&baseline_path)? == baseline_sha256
			&& digest(gate_path)? == gate_sha256,
		"corpus inputs changed during the run"
	);
	ensure!(
		result["rows"]
			.as_array()
			.is_some_and(|rows| rows.iter().all(|r| r["passed"] == true)),
		"corpus output or route differs from the pinned baseline"
	);
	result["status"] = json!("PASS");
	Ok(())
}

pub fn main(args: &[OsString]) -> Result<i32> {
	let inputs = inputs(args)?;
	let out = &inputs["--out"];
	ensure!(
		!out.symlink_metadata().is_ok(),
		"corpus receipt already exists: {}",
		out.display()
	);
	let mut result = json!({"status":"FAIL", "publication_eligible":false});
	let outcome = replay(&inputs, &mut result);
	if let Err(error) = &outcome {
		result["error"] = json!(format!("{error:#}"));
	}
	atomic_json(out, &result)?;
	println!(
		"{} {}",
		result["status"].as_str().unwrap_or("FAIL"),
		out.display()
	);
	Ok(i32::from(outcome.is_err()))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn corpus_replays_when_any_bound_input_changes() -> Result<()> {
		let key = json!({
			"images": "measured payloads",
			"recipe": "gate recipe",
			"policy": "gate policy",
			"anchor": "gate anchor",
			"baseline": "pinned result digest",
			"cases": "case inputs",
			"cases_root": "case location",
			"runner": "installed launcher",
			"oracle": "stock runner",
			"flags": "command flags",
			"environment": "process environment",
			"harness": "corpus controller digest",
		});
		let key_sha256 = json!(crate::pyjson::identity(&key)?);
		let rows = [
			json!({"id": "case", "mode": "on", "source_sha256": "script",
			"route": ["native"], "auto": {"exit": 0}}),
		];
		let mut observed = rows[0].clone();
		observed["legacy"] = observed["auto"].clone();
		observed["passed"] = json!(true);
		let saved_receipt =
			json!({"status": "PASS", "key": key, "key_sha256": key_sha256, "rows": [observed]});
		assert!(reusable_rows(&saved_receipt, &key, &key_sha256, &rows));
		for field in key.as_object().unwrap().keys() {
			let mut changed = key.clone();
			changed[field] = json!("changed input");
			let changed_sha = json!(crate::pyjson::identity(&changed)?);
			assert!(
				!reusable_rows(&saved_receipt, &changed, &changed_sha, &rows),
				"{field}"
			);
		}
		let mut saved_receipt = saved_receipt;
		saved_receipt["rows"][0]["route"] = json!(["unexpected route"]);
		assert!(!reusable_rows(&saved_receipt, &key, &key_sha256, &rows));
		Ok(())
	}
}
