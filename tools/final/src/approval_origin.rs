//! Where an approval file comes from. A signed commit must have brought it in,
//! so that no unsigned edit can approve a measurement.
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{fs, path::Path};

/// The one implementation that may bring in the recipe approval: its plan and
/// the start of its subject.
const RECIPE: [&str; 2] = [
	"1d7ed76c3af89767aadbc94adf39c45ca010a00d",
	"impl: adr 0453 ",
];

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
	let output = crate::child::git_command()
		.current_dir(root)
		.arg("--no-replace-objects")
		.args(args)
		.output()?;
	ensure!(
		output.status.success(),
		"approval Git verification failed {args:?}"
	);
	Ok(output.stdout)
}

fn shown(root: &Path, commit: &str, format: &str) -> Result<String> {
	let text = String::from_utf8(git(
		root,
		&["show", "-s", &format!("--format={format}"), commit],
	)?)?;
	Ok(text.trim_end().to_owned())
}

/// Requires an SSH signature by a key that this host allows.
fn signed(root: &Path, commit: &str) -> Result<()> {
	let object = git(root, &["cat-file", "commit", commit])?;
	ensure!(
		object
			.split(|b| *b == b'\n')
			.take_while(|line| !line.is_empty())
			.any(|line| line == b"gpgsig -----BEGIN SSH SIGNATURE-----"),
		"missing SSH signature"
	);
	git(root, &["verify-commit", commit]).context("signature is not good")?;
	Ok(())
}

/// The signed commit that last changed `path`, with its only parent. The file
/// in the worktree must be the one of that commit.
fn introduced(root: &Path, path: &str) -> Result<[String; 2]> {
	let log = ["log", "--first-parent", "-1", "--format=%H", "HEAD", "--"];
	let commit = String::from_utf8(git(root, &[&log[..], &[path]].concat())?)?
		.trim()
		.to_owned();
	ensure!(commit.len() == 40, "no commit brought in {path}");
	signed(root, &commit)?;
	let parent = shown(root, &commit, "%P")?;
	ensure!(parent.len() == 40, "the implementation needs one parent");
	git(root, &["merge-base", "--is-ancestor", &commit, "HEAD"])?;
	ensure!(
		git(root, &["show", &format!("{commit}:{path}")])? == fs::read(root.join(path))?,
		"{path} is not the file of its commit"
	);
	Ok([commit, parent])
}

/// The record number of a subject such as `plan: adr 0501 the gate`.
fn number<'a>(subject: &'a str, kind: &str) -> Option<&'a str> {
	let (number, title) = subject
		.strip_prefix(kind)?
		.strip_prefix(": adr ")?
		.split_once(' ')?;
	(number.len() == 4 && number.bytes().all(|b| b.is_ascii_digit()) && !title.is_empty())
		.then_some(number)
}

/// The recipe approval comes from its one record.
pub(crate) fn recipe(root: &Path, path: &str) -> Result<()> {
	let [commit, parent] = introduced(root, path)?;
	let [plan, subject] = RECIPE;
	ensure!(parent == plan, "wrong approval parent");
	ensure!(
		shown(root, &commit, "%s")?.starts_with(subject),
		"wrong approval subject"
	);
	Ok(())
}

/// A list of approvals may come from any record: from the signed implementation
/// of its signed plan. The last entry starts from a commit before that plan.
pub(crate) fn list(root: &Path, path: &str) -> Result<()> {
	let [commit, plan] = introduced(root, path)?;
	signed(root, &plan).context("the plan of the approval")?;
	let record = shown(root, &commit, "%s")?;
	let record = number(&record, "impl").context("no implementation brought in the approval")?;
	let planned = shown(root, &plan, "%s")?;
	let planned = number(&planned, "plan").context("the implementation has no plan as parent")?;
	ensure!(record == planned, "the plan is of another record");
	let entries: Value = serde_json::from_slice(&fs::read(root.join(path))?)?;
	let before = entries
		.as_array()
		.and_then(|entries| entries.last())
		.and_then(|entry| entry["before"].as_str())
		.context("the approval names no commit")?;
	ensure!(
		before.len() == 40 && before.bytes().all(|b| b.is_ascii_hexdigit()),
		"the approval names no commit"
	);
	git(root, &["merge-base", "--is-ancestor", before, &plan])
		.context("the approval starts outside its history")?;
	Ok(())
}

/// Checks every approval of `HEAD`. It builds and measures nothing.
pub fn check(root: &Path) -> Result<()> {
	for (path, origin) in [
		(
			crate::recipe_anchor::APPROVAL,
			recipe as fn(&Path, &str) -> Result<()>,
		),
		(crate::runtime_anchor::APPROVAL, list),
	] {
		origin(root, path).with_context(|| format!("approval {path}"))?;
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;
	use std::path::PathBuf;

	const FILE: &str = "approval.json";

	/// A repository with a key that its signers file allows and one that it does not.
	struct Repository(PathBuf);

	impl Drop for Repository {
		fn drop(&mut self) {
			let _ = fs::remove_dir_all(&self.0);
		}
	}

	#[derive(Clone, Copy)]
	enum Key {
		Allowed,
		Other,
		None,
	}

	impl Repository {
		fn create() -> Self {
			let root = std::env::temp_dir()
				.join(format!("rnx-origin-{}", crate::receipt::invocation_id()));
			fs::create_dir(&root).unwrap();
			let repository = Self(root);
			let root = &repository.0;
			git(root, &["init", "-q"]).unwrap();
			for name in ["allowed", "other"] {
				let status = std::process::Command::new("ssh-keygen")
					.args(["-q", "-t", "ed25519", "-N", "", "-f"])
					.arg(root.join(name))
					.status()
					.unwrap();
				assert!(status.success());
			}
			let key = fs::read_to_string(root.join("allowed.pub")).unwrap();
			fs::write(root.join("signers"), format!("test@example.invalid {key}")).unwrap();
			let signers = root.join("signers");
			for (name, value) in [
				("user.name", "Fixture"),
				("user.email", "test@example.invalid"),
				("commit.gpgsign", "false"),
				("core.hooksPath", "/dev/null"),
				("gpg.format", "ssh"),
				("gpg.ssh.allowedSignersFile", signers.to_str().unwrap()),
			] {
				git(root, &["config", name, value]).unwrap();
			}
			repository.commit("base", Key::None);
			repository
		}

		fn commit(&self, subject: &str, key: Key) -> String {
			let name = match key {
				Key::Allowed => "allowed",
				Key::Other => "other",
				Key::None => "",
			};
			let signer = format!("user.signingkey={}", self.0.join(name).display());
			let sign = if name.is_empty() {
				"--no-gpg-sign"
			} else {
				"-S"
			};
			let args = ["-c", &signer, "commit", "--allow-empty", sign, "-qm"];
			git(&self.0, &[&args[..], &[subject]].concat()).unwrap();
			self.head()
		}

		fn head(&self) -> String {
			shown(&self.0, "HEAD", "%H").unwrap()
		}

		fn write(&self, before: &[&str]) {
			let entries: Vec<_> = before.iter().map(|id| json!({"before": id})).collect();
			fs::write(self.0.join(FILE), json!(entries).to_string()).unwrap();
			git(&self.0, &["add", FILE]).unwrap();
		}

		/// A plan on `HEAD` and the implementation that adds an entry to the list.
		fn record(&self, plan: (&str, Key), implementation: (&str, Key)) {
			let base = self.head();
			self.commit(plan.0, plan.1);
			self.write(&[&base]);
			self.commit(implementation.0, implementation.1);
		}

		fn refusal(&self) -> String {
			format!("{:#}", list(&self.0, FILE).unwrap_err())
		}
	}

	const PLAN: &str = "plan: adr 0501 the gate";
	const IMPLEMENTATION: &str = "impl: adr 0501 the gate";

	#[test]
	fn a_signed_implementation_of_its_signed_plan_brings_in_a_list() {
		let repository = Repository::create();
		repository.record((PLAN, Key::Allowed), (IMPLEMENTATION, Key::Allowed));
		list(&repository.0, FILE).unwrap();
		// Commits that leave the file alone need no signature of their own.
		repository.commit("docs", Key::None);
		list(&repository.0, FILE).unwrap();
		// The later of two records is the one that counts.
		repository.record(
			("plan: adr 0502 the gate", Key::Allowed),
			("impl: adr 0502 the gate", Key::None),
		);
		assert_eq!(repository.refusal(), "missing SSH signature");
		let args = ["reset", "-q", "--hard", "HEAD~1"];
		git(&repository.0, &args).unwrap();
		list(&repository.0, FILE).unwrap();
		repository.record(
			("plan: adr 0503 the gate", Key::Allowed),
			("impl: adr 0503 the gate", Key::Allowed),
		);
		list(&repository.0, FILE).unwrap();
	}

	#[test]
	fn every_other_origin_is_refused() {
		for (plan, implementation, expected) in [
			(
				(PLAN, Key::Allowed),
				(IMPLEMENTATION, Key::None),
				"missing SSH signature",
			),
			(
				(PLAN, Key::Allowed),
				(IMPLEMENTATION, Key::Other),
				"signature is not good",
			),
			(
				(PLAN, Key::None),
				(IMPLEMENTATION, Key::Allowed),
				"the plan of the approval: missing SSH signature",
			),
			(
				(PLAN, Key::Other),
				(IMPLEMENTATION, Key::Allowed),
				"the plan of the approval: signature is not good",
			),
			(
				("plan: adr 0500 the gate", Key::Allowed),
				(IMPLEMENTATION, Key::Allowed),
				"the plan is of another record",
			),
			(
				("impl: adr 0501 the gate", Key::Allowed),
				(IMPLEMENTATION, Key::Allowed),
				"the implementation has no plan as parent",
			),
			(
				(PLAN, Key::Allowed),
				("plan: adr 0501 the gate", Key::Allowed),
				"no implementation brought in the approval",
			),
			(
				(PLAN, Key::Allowed),
				("impl: adr 501 the gate", Key::Allowed),
				"no implementation brought in the approval",
			),
		] {
			let repository = Repository::create();
			repository.record(plan, implementation);
			let refusal = repository.refusal();
			assert!(refusal.starts_with(expected), "{refusal}");
		}
	}

	#[test]
	fn a_merge_an_edit_and_a_foreign_start_are_refused() {
		let repository = Repository::create();
		let root = &repository.0;
		let base = repository.head();
		repository.commit("side", Key::None);
		let side = repository.head();
		git(root, &["reset", "-q", "--hard", &base]).unwrap();

		repository.commit(PLAN, Key::Allowed);
		let plan = repository.head();
		repository.write(&[&base, &side]);
		repository.commit(IMPLEMENTATION, Key::Allowed);
		let refusal = repository.refusal();
		assert!(
			refusal.starts_with("the approval starts outside its history"),
			"{refusal}"
		);

		git(root, &["reset", "-q", "--hard", &plan]).unwrap();
		repository.write(&[&base]);
		let tree = String::from_utf8(git(root, &["write-tree"]).unwrap()).unwrap();
		let signer = format!("user.signingkey={}", root.join("allowed").display());
		let merge = git(
			root,
			&[
				"-c",
				&signer,
				"commit-tree",
				"-S",
				"-p",
				&plan,
				"-p",
				&side,
				"-m",
				IMPLEMENTATION,
				tree.trim(),
			],
		)
		.unwrap();
		let merge = String::from_utf8(merge).unwrap();
		git(root, &["reset", "-q", "--hard", merge.trim()]).unwrap();
		assert_eq!(repository.refusal(), "the implementation needs one parent");

		git(root, &["reset", "-q", "--hard", &plan]).unwrap();
		repository.write(&[&base]);
		repository.commit(IMPLEMENTATION, Key::Allowed);
		list(root, FILE).unwrap();
		fs::write(root.join(FILE), "[]").unwrap();
		assert_eq!(
			repository.refusal(),
			"approval.json is not the file of its commit"
		);
	}

	#[test]
	fn the_recipe_approval_keeps_its_one_record() {
		let repository = Repository::create();
		repository.record(
			("plan: adr 0453 names", Key::Allowed),
			("impl: adr 0453 names", Key::None),
		);
		let refusal = |repository: &Repository| recipe(&repository.0, FILE).unwrap_err();
		assert_eq!(refusal(&repository).to_string(), "missing SSH signature");
		repository.record(
			("plan: adr 0453 names", Key::Allowed),
			("impl: adr 0453 names", Key::Allowed),
		);
		assert_eq!(refusal(&repository).to_string(), "wrong approval parent");
	}
}
