//! Frozen ADR 0452 inputs. The adapter is supplied after the test-only freeze.
//! The tests choose the mutations and verdicts. Never pass a case name or
//! expected result to the adapter. See fixtures/0452/README.md.
use rnx_final::receipt::{atomic_json, digest, invocation_id};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const INPUTS: &str = include_str!("fixtures/0452/inputs.tsv");
const CARRY: &str = include_str!("fixtures/0452/carry.tsv");
const FILES: [&str; 5] = ["installed", "engine", "helper", "observer", "witness"];

fn live_source(path: &str) -> &str {
	match path {
		"engine/image/src/stock.rs" => "engine/image/src/builtin.rs",
		_ => path,
	}
}

fn fixture(name: &str) -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("tests/fixtures/0452")
		.join(name)
}

struct SandboxDir(PathBuf);
impl SandboxDir {
	fn new() -> Self {
		let path = std::env::temp_dir().join(format!("export-identity-{}", invocation_id()));
		fs::create_dir(&path).unwrap();
		Self(path)
	}
}
impl Drop for SandboxDir {
	fn drop(&mut self) {
		let _ = fs::remove_dir_all(&self.0);
	}
}

fn read(path: &Path) -> Value {
	serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn change_file(path: &Path, op: &str, arg: &str) {
	let mut data = fs::read(path).unwrap();
	match op {
		"flip" => data[0] ^= 1,
		"remove" => return fs::remove_file(path).unwrap(),
		"append" => data.extend_from_slice(format!("\n{arg}\n").as_bytes()),
		"replace" => {
			let (before, after) = arg.split_once("=>").unwrap();
			let original_text = String::from_utf8(data).unwrap();
			assert_eq!(original_text.matches(before).count(), 1);
			data = original_text.replace(before, after).into_bytes();
		}
		_ => panic!("unknown mutation {op}"),
	}
	fs::write(path, data).unwrap();
}

fn fields<const N: usize>(line: &str) -> [&str; N] {
	line.split('\t').collect::<Vec<_>>().try_into().unwrap()
}

fn sign(dir: &Path) {
	let result = Command::new("/bin/bash")
		.env_clear()
		.env("PATH", "/usr/bin:/bin")
		.arg(fixture("sign.sh"))
		.arg(dir)
		.output()
		.unwrap();
	assert!(result.status.success(), "{result:?}");
}

#[test]
fn cases_are_complete_and_the_signer_is_independent_of_the_index() {
	assert_eq!(
		digest(&fixture("inputs.tsv")).unwrap(),
		"6114e990e5273ae832ee6a114a2b309090d9b6116e324e608bf5f734f73e557f"
	);
	assert_eq!(
		digest(&fixture("carry.tsv")).unwrap(),
		"d6be48b508ecbfb372bb519ab1a1f8655f66f8ad7b21cf84c0eb747cdf378788"
	);
	let scratch = SandboxDir::new();
	let mut names = BTreeSet::new();
	for line in INPUTS.lines() {
		let [name, rel, op, arg, _] = fields(line);
		assert!(names.insert(name));
		if matches!(op, "append" | "replace") {
			let source = Path::new(env!("CARGO_MANIFEST_DIR"))
				.join("../..")
				.join(live_source(rel));
			let copy = scratch.0.join("copy");
			fs::write(&copy, fs::read(&source).unwrap()).unwrap();
			change_file(&copy, op, arg);
			assert_ne!(digest(&copy).unwrap(), digest(&source).unwrap());
		}
	}
	assert_eq!(names.len(), 14);
	let mut cases = BTreeSet::new();
	for line in CARRY.lines() {
		let [name, op, target, result] = fields(line);
		assert!(cases.insert((op, target)));
		assert_eq!(
			result,
			if op == "none" { "CARRY" } else { "RESCORE" },
			"{name}"
		);
	}
	for side in ["scored", "fresh"] {
		for role in FILES {
			for op in ["flip", "remove"] {
				let path = format!("{side}/{role}");
				assert!(cases.contains(&(op, path.as_str())));
			}
		}
	}
	let freeze = scratch.0.join("freeze.json");
	atomic_json(&freeze, &json!({"check":"fixture","roles":FILES})).unwrap();
	let item =
		json!({"length":fs::metadata(&freeze).unwrap().len(),"sha256":digest(&freeze).unwrap()});
	atomic_json(&scratch.0.join("index.json"), &json!({"freeze":item})).unwrap();
	sign(&scratch.0);
}

fn adapter(action: &str, dir: &Path) -> Command {
	let bin = std::env::var_os("RNX_EXPORT_TEST_ADAPTER")
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_export-test-adapter")));
	assert!(bin.is_absolute());
	let mut cmd = Command::new(bin);
	cmd.arg(action).arg(dir);
	cmd
}

fn success(cmd: &mut Command) {
	let output = cmd.output().unwrap();
	assert!(output.status.success(), "{cmd:?}: {output:?}");
}

#[test]
fn source_id_projections() {
	let work_dir = SandboxDir::new();
	for line in INPUTS.lines() {
		let [name, rel, op, arg, expected] = fields(line);
		let dir = work_dir.0.join(invocation_id());
		success(&mut adapter("inputs", &dir));
		let snapshot = || {
			let out = adapter("project", &dir).output().unwrap();
			assert!(out.status.success(), "{out:?}");
			serde_json::from_slice::<Value>(&out.stdout).unwrap()
		};
		let before = snapshot();
		match op {
			"flip" | "add" => {
				let options = dir.join("options.json");
				let mut doc = read(&options);
				if op == "flip" {
					let h = doc["provenance"]["tools"]["cc"].as_str().unwrap();
					assert_eq!(h.len(), 64);
					let first = if h.starts_with('0') { '1' } else { '0' };
					doc["provenance"]["tools"]["cc"] = json!(format!("{first}{}", &h[1..]));
				} else {
					let list = doc["features"]["R"].as_array_mut().unwrap();
					assert!(!list.contains(&json!(arg)));
					list.push(json!(arg));
				}
				atomic_json(&options, &doc).unwrap();
			}
			_ => change_file(&dir.join("source").join(live_source(rel)), op, arg),
		}
		let after = snapshot();
		for (member, key) in [('R', "runner"), ('E', "engine"), ('H', "helper")] {
			let (a, b) = (&before["ids"][key], &after["ids"][key]);
			assert!(a.is_string() && b.is_string());
			assert_eq!(a != b, expected.contains(member), "{name} {member}");
		}
		if op == "flip" {
			assert_eq!(before["ids"], after["ids"]);
			assert!(before["recipe"].is_object());
			assert_eq!(before["recipe"], after["recipe"]);
			assert_ne!(
				before["provenance"]["tools"]["cc"],
				after["provenance"]["tools"]["cc"]
			);
			let out = adapter("check-tools", &dir).output().unwrap();
			assert_eq!(out.status.code(), Some(1), "{out:?}");
			assert_eq!(
				String::from_utf8(out.stdout).unwrap().trim(),
				"tool-mismatch"
			);
		}
		fs::remove_dir_all(&dir).unwrap();
	}
}

#[test]
fn only_matching_verified_scores_carry() {
	let scratch = SandboxDir::new();
	for line in CARRY.lines() {
		let [name, op, target, expected] = fields(line);
		let dir = scratch.0.join(invocation_id());
		let mode = if name == "plain" { "plain" } else { "patched" };
		success(adapter("pair", &dir).arg(mode));
		sign(&dir);
		let request = dir.join("request.json");
		let mut selected = "signed";
		let binding = read(&request);
		let index_hash = digest(&dir.join("index.json")).unwrap();
		for file in FILES {
			let scored = dir.join("scored").join(file);
			let rebuilt_file = dir.join("fresh").join(file);
			assert!(fs::symlink_metadata(&scored).unwrap().is_file());
			assert!(fs::symlink_metadata(&rebuilt_file).unwrap().is_file());
			assert!(fs::metadata(&scored).unwrap().len() > 0);
			assert_eq!(fs::read(scored).unwrap(), fs::read(rebuilt_file).unwrap());
		}
		match op {
			"none" => {}
			"select" => selected = target,
			"flip" | "remove" => change_file(&dir.join(target), op, ""),
			"change" => {
				let mut doc = binding.clone();
				let field = &mut doc["fresh"][target];
				assert!(!field.is_null(), "{target}");
				if target == "roles" {
					let list = field.as_array_mut().unwrap();
					let n = list.len();
					list.retain(|r| r != "observer");
					assert_eq!(list.len() + 1, n);
				} else if target == "observer_kind" {
					assert_eq!(field, "patched");
					*field = json!("pristine");
				} else {
					let original_digest = field.as_str().unwrap();
					assert!(matches!(original_digest.len(), 40 | 64));
					let first = if original_digest.starts_with('0') {
						'1'
					} else {
						'0'
					};
					*field = json!(format!("{first}{}", &original_digest[1..]));
				}
				atomic_json(&request, &doc).unwrap();
			}
			_ => panic!("unknown operation"),
		}
		let oid = fs::read_to_string(dir.join(format!("{selected}.oid"))).unwrap();
		let decision = dir.join("fixture-CARRY.json");
		assert!(!decision.exists());
		let output = adapter("carry", &dir).arg(oid.trim()).output().unwrap();
		let ok = expected == "CARRY";
		assert_eq!(
			output.status.code(),
			Some(i32::from(!ok)),
			"{name}: {output:?}"
		);
		let record = read(&decision);
		assert_eq!(record["schema"], "rnx-score-carry-v1");
		assert_eq!(record["check"], "fixture");
		assert_eq!(record["decision"], expected, "{name}");
		if ok {
			assert_eq!(record["signed_object"], oid.trim());
			assert_eq!(record["evidence_sha256"], index_hash);
			for key in ["old_commit", "new_commit"] {
				assert_eq!(record[key].as_str().unwrap().len(), 40);
				assert_eq!(record[key], binding[key]);
			}
			assert_ne!(record["old_commit"], record["new_commit"]);
		} else {
			assert!(!record["reason"].as_str().unwrap().is_empty());
		}
		fs::remove_dir_all(&dir).unwrap();
	}
}
