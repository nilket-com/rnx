//! Native setup level scoring, including replay of the signed ADR 0385 exception.
use super::drift::git_bytes;
use crate::pyjson::hex;
use anyhow::{Context as _, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use std::path::Path;

pub const KIND: &str = "native_setup_levels_v1";
const BASE: &str = "4ddf70e260945a6b99ef8e29c7ca602a5c80940b";

fn commit_id(s: &str) -> bool {
	s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn eligible_base(base: &Value) -> bool {
	base.get("publication_commit").unwrap_or(&base["revision"]) == BASE
}

fn binding(
	root: &Path,
	expected_base: &str,
	base: &Value,
	candidate: &Value,
) -> Result<Option<Value>> {
	let publication = base.get("publication_commit").unwrap_or(&base["revision"]);
	if publication != expected_base {
		return Ok(None);
	}
	let candidate = candidate["revision"]
		.as_str()
		.context("candidate revision")?;
	ensure!(commit_id(candidate), "invalid candidate revision");
	let lineage = String::from_utf8(git_bytes(root, &["show", "-s", "--format=%P", candidate])?)?;
	let plan = lineage.trim();
	if !commit_id(plan) {
		return Ok(None);
	}
	let parent = String::from_utf8(git_bytes(root, &["show", "-s", "--format=%P", plan])?)?;
	if parent.trim() != expected_base {
		return Ok(None);
	}
	// Read the authorization from the signed plan tree, never from the candidate.
	let files = git_bytes(
		root,
		&[
			"diff",
			"--name-only",
			"--no-renames",
			"-z",
			expected_base,
			plan,
		],
	)?;
	let documents = git_bytes(
		root,
		&[
			"diff",
			"--name-only",
			"-z",
			"--no-renames",
			"--diff-filter=AM",
			expected_base,
			plan,
		],
	)?;
	let mut pin = None;
	for path in documents.split(|b| *b == 0).filter(|p| !p.is_empty()) {
		let path = std::str::from_utf8(path)?;
		if !path.starts_with("plans/impl/") || !path.ends_with(".md") {
			continue;
		}
		let blob = git_bytes(root, &["show", &format!("{plan}:{path}")])?;
		for line in std::str::from_utf8(&blob)?.lines() {
			if let Some(expected) = line.strip_prefix("Native setup levels v1 delta sha256: ") {
				ensure!(
					pin.replace(expected.to_owned()).is_none(),
					"duplicate native setup authorization"
				);
			}
		}
	}
	let Some(pin) = pin else { return Ok(None) };
	git_bytes(root, &["verify-commit", plan])?;
	ensure!(
		files
			.split(|b| *b == 0)
			.filter(|p| !p.is_empty())
			.all(|path| {
				path.ends_with(b".md")
					&& (path.starts_with(b"plans/impl/") || path.starts_with(b"plans/adr/"))
			}),
		"setup authorization must be a docs-only plan"
	);
	super::drift::verify_baseline_succession(
		root,
		base["revision"].as_str().context("baseline revision")?,
		expected_base,
	)?;
	// Pin all implementation bytes and file modes. Results may be added to the
	// record at signing. Only Markdown in the two record directories is exempt.
	let raw = git_bytes(
		root,
		&[
			"diff-tree",
			"--no-commit-id",
			"-r",
			"--raw",
			"--no-renames",
			"--no-abbrev",
			"-z",
			plan,
			candidate,
			"--",
			".",
			":(exclude,glob)plans/impl/*.md",
			":(exclude,glob)plans/adr/*.md",
		],
	)?;
	let actual = hex(&Sha256::digest(&raw));
	ensure!(
		pin == actual && !raw.is_empty(),
		"native setup implementation differs from signed delta"
	);
	Ok(Some(
		json!({"kind":KIND,"baseline_publication":expected_base,"baseline":base["revision"],"plan":plan,"delta_sha256":actual,"candidate":candidate}),
	))
}

pub(super) fn apply(row: &mut Value, limit: i64) -> Result<()> {
	let ordinary = row["pass_all"].as_bool().context("ordinary row verdict")?;
	row["ordinary_pass_all"] = json!(ordinary);
	if row["mode"] != "on" {
		return Ok(());
	}
	let mut pass = row["growth_pass"] == true;
	let total = row["metric"] == "T";
	let phases = &mut row["phases"];
	let mut loader_ok = [true; 2];
	if total {
		let reloc = &phases["relative_relocations"];
		ensure!(reloc["version"] == 2, "missing independent loader budget");
		for (i, ok) in loader_ok.iter_mut().enumerate() {
			*ok = reloc["loader"][i].as_i64().context("loader delta")?
				<= reloc["allowance"][i].as_i64().context("loader budget")?;
		}
	}
	let levels = phases["setup"].as_array_mut().context("setup axes")?;
	ensure!(levels.len() == 3, "missing setup axis");
	for (i, axis) in ["size1", "size5"].into_iter().enumerate() {
		let level = &mut levels[i];
		ensure!(level["axis"] == axis, "unexpected setup axis");
		let before = level["before"].as_i64().context("base setup cost")?;
		ensure!(before > 0, "invalid setup denominator");
		let cap = before.checked_mul(limit).context("setup limit overflow")? / 1000;
		level["frozen_allowance"] = level["allowance"].clone();
		level["frozen_pass"] = level["pass"].clone();
		level["allowance"] = json!(cap);
		level["pass"] =
			json!(loader_ok[i] && level["delta"].as_i64().context("raw setup delta")? <= cap);
	}
	pass &= levels.iter().all(|v| v["pass"] == true);
	pass &= phases["execution"]
		.as_array()
		.context("execution axes")?
		.iter()
		.all(|v| v["pass"] == true);
	row["pass_all"] = json!(pass);
	Ok(())
}

pub fn score_bound(
	root: &Path,
	base: &Value,
	candidate: &Value,
	policy: &Value,
	scored: &mut Value,
) -> Result<bool> {
	if policy.get("setup_level_rule").is_some() {
		return Ok(false);
	}
	let Some(proof) = binding(root, BASE, base, candidate)? else {
		return Ok(false);
	};
	let limit = policy["per_record_per_mille"]
		.as_i64()
		.context("per-record limit")?;
	let mut pass = true;
	for row in scored["per_record"]
		.as_array_mut()
		.context("per-record rows")?
	{
		apply(row, limit)?;
		pass &= row["pass_all"] == true;
	}
	for row in scored["cumulative"]
		.as_array_mut()
		.context("cumulative rows")?
	{
		row["ordinary_pass_all"] = row["pass_all"].clone();
		pass &= row["pass_all"] == true;
	}
	scored["status"] = json!(if pass { "PASS" } else { "FAIL" });
	scored["effective_verdict"] = json!(if pass { KIND } else { "fail" });
	scored["setup_policy"] = proof;
	Ok(true)
}

pub(super) fn verify_replay(rescored: &Value, gate: &Value) -> Result<()> {
	ensure!(
		rescored["status"] == "PASS"
			&& [
				"status",
				"effective_verdict",
				"per_record",
				"cumulative",
				"setup_policy"
			]
			.iter()
			.all(|k| rescored[*k] == gate[*k]),
		"native setup receipt disagrees with replay"
	);
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::{fs, path::PathBuf, process::Command};

	#[test]
	fn setup_cap_preserves_independent_limits() {
		let row = json!({"mode":"on","metric":"T","pass_all":false,"growth_pass":true,
            "phases":{"relative_relocations":{"version":2,"loader":[0,2],"allowance":[2,2]},
            "setup":[{"axis":"size1","before":1000,"allowance":1,"delta":5,"pass":false},
                     {"axis":"size5","before":2000,"allowance":1,"delta":10,"pass":false},
                     {"axis":"growth","pass":true}],
            "execution":[{"pass":true},{"pass":true}]}});
		let mut exact = row.clone();
		apply(&mut exact, 5).unwrap();
		assert_eq!(exact["pass_all"], true);
		assert_eq!(exact["ordinary_pass_all"], false);
		for (pointer, value) in [
			("/phases/setup/1/delta", json!(11)),
			("/phases/relative_relocations/loader/1", json!(3)),
			("/phases/execution/0/pass", json!(false)),
			("/phases/setup/2/pass", json!(false)),
			("/growth_pass", json!(false)),
		] {
			let mut bad = row.clone();
			*bad.pointer_mut(pointer).unwrap() = value;
			apply(&mut bad, 5).unwrap();
			assert_eq!(bad["pass_all"], false, "{pointer}");
		}
		for metric in ["W", "T"] {
			let mut exact = row.clone();
			exact["metric"] = json!(metric);
			// Fractional instruction allowances round down independently at each size.
			exact["phases"]["setup"][0]["before"] = json!(1199);
			exact["phases"]["setup"][1]["before"] = json!(2199);
			for (size, cap) in [(0, 5), (1, 10)] {
				let mut over = exact.clone();
				over["phases"]["setup"][size]["delta"] = json!(cap + 1);
				apply(&mut over, 5).unwrap();
				assert_eq!(over["pass_all"], false);
			}
			apply(&mut exact, 5).unwrap();
			assert_eq!(exact["pass_all"], true);
			for (size, cap) in [(0, 5), (1, 10)] {
				let level = &exact["phases"]["setup"][size];
				assert_eq!(level["allowance"], cap);
				assert_eq!(level["frozen_allowance"], 1);
				assert_eq!(level["frozen_pass"], false);
			}
		}
		let mut off = row;
		off["mode"] = json!("off");
		let original_phases = off["phases"].clone();
		apply(&mut off, 5).unwrap();
		assert_eq!(off["pass_all"], false);
		assert_eq!(off["phases"], original_phases);
	}

	struct Scratch(PathBuf);
	impl Drop for Scratch {
		fn drop(&mut self) {
			let _ = fs::remove_dir_all(&self.0);
		}
	}
	#[test]
	fn signed_plan_binds_blob_base_and_measured_candidate() {
		let p = std::env::temp_dir().join(format!("rnx-setup-{}", crate::receipt::invocation_id()));
		fs::create_dir(&p).unwrap();
		let dir = Scratch(p);
		let root = &dir.0;
		let git = |args: &[&str]| git_bytes(root, args).unwrap();
		git(&["init", "-q"]);
		for (key, value) in [
			("user.name", "test"),
			("user.email", "test@example.com"),
			("commit.gpgsign", "false"),
			("gpg.format", "ssh"),
		] {
			git(&["config", key, value]);
		}
		let key = root.join("key");
		assert!(
			Command::new("ssh-keygen")
				.args(["-q", "-t", "ed25519", "-N", "", "-f"])
				.arg(&key)
				.status()
				.unwrap()
				.success()
		);
		fs::write(
			root.join("allowed"),
			format!(
				"test@example.com {}",
				fs::read_to_string(key.with_extension("pub")).unwrap()
			),
		)
		.unwrap();
		git(&[
			"config",
			"gpg.ssh.allowedSignersFile",
			root.join("allowed").to_str().unwrap(),
		]);
		git(&["config", "user.signingkey", key.to_str().unwrap()]);
		let commit = |msg: &str| {
			git(&["commit", "--no-gpg-sign", "-qm", msg]);
		};
		let head = || {
			String::from_utf8(git(&["rev-parse", "HEAD"]))
				.unwrap()
				.trim()
				.to_owned()
		};
		fs::write(root.join("src"), "a").unwrap();
		git(&["add", "src"]);
		commit("base");
		let base = head();
		fs::write(root.join("src"), "b").unwrap();
		git(&["add", "src"]);
		let raw = git(&[
			"diff",
			"--cached",
			"--raw",
			"--no-renames",
			"--no-abbrev",
			"-z",
		]);
		git(&["reset", "-q", "HEAD", "--", "src"]);
		fs::create_dir_all(root.join("plans/impl")).unwrap();
		fs::write(
			root.join("plans/impl/plan.md"),
			format!(
				"Native setup levels v1 delta sha256: {}\n",
				hex(&Sha256::digest(raw))
			),
		)
		.unwrap();
		git(&["add", "plans"]);
		git(&["commit", "-S", "-qm", "plan"]);
		git(&["add", "src"]);
		commit("candidate");
		let b = json!({"revision":base});
		let candidate = json!({"revision":head()});
		let proof = binding(root, &base, &b, &candidate).unwrap().unwrap();
		assert_eq!(proof["candidate"], candidate["revision"]);
		assert!(
			binding(root, &base, &json!({"revision":head()}), &candidate)
				.unwrap()
				.is_none()
		);
		let scored = json!({"status":"PASS","effective_verdict":KIND,"per_record":[],"cumulative":[],"setup_policy":proof});
		verify_replay(&scored, &scored).unwrap();
		let mut forged = scored.clone();
		forged["setup_policy"]["candidate"] = json!(base);
		assert!(verify_replay(&scored, &forged).is_err());
		fs::write(root.join("src"), "other").unwrap();
		git(&["add", "src"]);
		git(&[
			"commit",
			"--no-gpg-sign",
			"--amend",
			"-qm",
			"other candidate",
		]);
		assert!(binding(root, &base, &b, &json!({"revision":head()})).is_err());
	}
}
