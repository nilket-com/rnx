//! Verify an original signed score, then compare files against independently
//! reconstructed inputs. A decision is evidence for one check only.
use super::*;
const FILES: [&str; 5] = ["installed", "engine", "helper", "observer", "witness"];
const METHOD: [&str; 7] = [
	"baseline",
	"benchmark",
	"instrumentation",
	"workload",
	"host_policy",
	"limits",
	"scorer",
];

pub struct Policy<'a> {
	pub allowed: &'a Path,
	pub principal: &'a str,
	pub fingerprint: &'a str,
	pub score: &'a str,
	pub freeze: &'a str,
	pub index: &'a str,
	pub check: &'a str,
	pub old: &'a str,
	pub new: &'a str,
}
fn oid(s: &str) -> Result<()> {
	ensure!(
		s.len() == 40
			&& s.bytes()
				.all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f')),
		"invalid Git object ID"
	);
	Ok(())
}
fn authenticate(dir: &Path, p: &Policy<'_>) -> Result<Value> {
	oid(p.freeze)?;
	oid(p.score)?;
	ensure!(
		p.allowed.is_absolute() && p.allowed.symlink_metadata()?.is_file(),
		"signer policy"
	);
	let tmp = Private::create(dir)?;
	let repo = &tmp.0;
	ensure!(
		git(repo)
			.args([
				"init",
				"-q",
				"--template=",
				"--object-format=sha1",
				"--bare"
			])
			.status()?
			.success(),
		"private Git"
	);
	output(
		git(repo)
			.args(["index-pack", "--stdin", "--strict"])
			.stdin(fs::File::open(dir.join("objects.pack"))?),
	)?;
	let policy = format!("gpg.ssh.allowedSignersFile={}", p.allowed.display());
	let verified = || {
		let mut c = git(repo);
		c.args([
			"-c",
			"gpg.format=ssh",
			"-c",
			"gpg.ssh.program=/usr/bin/ssh-keygen",
			"-c",
			&policy,
		]);
		c
	};
	for id in [p.freeze, p.score] {
		let object = output(git(repo).args(["cat-file", "commit", id]))?;
		ensure!(
			object
				.split("\n\n")
				.next()
				.unwrap()
				.lines()
				.any(|l| l == "gpgsig -----BEGIN SSH SIGNATURE-----"),
			"missing SSH signature"
		);
		output(verified().args(["verify-commit", id]))?;
		let fields =
			output(verified().args(["log", "--no-walk", "--format=%G?%x00%GS%x00%GF", id, "--"]))?;
		ensure!(
			fields == format!("G\0{}\0{}", p.principal, p.fingerprint),
			"unauthorized signer"
		);
	}
	ensure!(
		output(git(repo).args(["rev-parse", &format!("{}^", p.score)]))? == p.freeze,
		"unrelated freeze"
	);
	for (id, name) in [(p.freeze, "freeze.json"), (p.score, "index.json")] {
		let path = format!("evidence/{}/{name}", p.check);
		let row = output(git(repo).args(["ls-tree", id, "--", &path]))?;
		ensure!(
			row.starts_with("100644 blob ") && row.ends_with(&format!("\t{path}")),
			"wrong signed evidence entry"
		);
		let out = git(repo)
			.args(["cat-file", "blob", &format!("{id}:{path}")])
			.output()?;
		ensure!(
			out.status.success() && out.stdout == fs::read(dir.join(name))?,
			"signed {name} differs"
		);
	}
	ensure!(
		digest(&dir.join("index.json"))? == p.index,
		"unapproved evidence hash"
	);
	let index = read(&dir.join("index.json"))?;
	for (rel, r) in index.as_object().context("index")? {
		let mut path = dir.to_owned();
		for name in rel.split('/') {
			ensure!(
				name != "." && name != ".." && !name.is_empty() && !name.contains('\\'),
				"index traversal"
			);
			path.push(name);
			ensure!(!path.symlink_metadata()?.is_symlink(), "index link");
		}
		ensure!(record(&path)? == *r, "changed indexed file {rel}");
	}
	for key in [
		"freeze.json",
		"score.json",
		"scored/receipt.json",
		"scored/verification.json",
		"scored/binding.json",
		"raw.json",
	]
	.into_iter()
	.map(str::to_string)
	.chain(FILES.map(|n| format!("scored/{n}")))
	{
		ensure!(index.get(&key).is_some(), "missing index item {key}");
	}
	Ok(json!({"principal":p.principal,"fingerprint":p.fingerprint,"policy":digest(p.allowed)?}))
}

fn normalized(mut value: Value) -> Result<Value> {
	value
		.as_object_mut()
		.context("receipt")?
		.remove("provenance")
		.context("missing provenance")?;
	Ok(value)
}
fn binding(dir: &Path, id: &str, method: &Value, kind: &str, patch: &str) -> Result<Value> {
	let receipt = read(&dir.join("receipt.json"))?;
	let verified = read(&dir.join("verification.json"))?;
	ensure!(
		receipt["schema"] == "rnx-installed-export-v1"
			&& receipt["provenance"]["commit"] == id
			&& verified["schema"] == "rnx-verification-v1"
			&& verified["commit"] == id
			&& verified["receipt"] == digest(&dir.join("receipt.json"))?
			&& verified["artifacts"] == receipt["artifacts"],
		"unverified receipt"
	);
	let mut fields = json!({"parent":id,"roles":FILES,"observer_kind":kind,"patch":patch,"recipe":pyjson::identity(&receipt["recipe"])?});
	for k in METHOD {
		let sha = text(&method[k])?;
		ensure!(
			sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
			"invalid method field {k}"
		);
		fields[k] = json!(sha);
	}
	for (role, tag) in [
		("runner", "rnx-v1-sha256:"),
		("engine", "engine-v1-sha256:"),
	] {
		fields[role] = json!(
			text(&receipt["ids"][role])?
				.strip_prefix(tag)
				.context("wrong input tag")?
		);
	}
	for r in ROLES {
		ensure!(
			receipt["artifacts"][r] == record(&dir.join(r))?,
			"artifact differs {r}"
		);
	}
	Ok(fields)
}

fn decide(
	dir: &Path,
	p: &Policy<'_>,
	result: &mut Value,
	reconstruct: impl Fn(&Path, &str, &Value) -> Result<Value>,
) -> Result<()> {
	oid(p.old)?;
	oid(p.new)?;
	result["signer"] = authenticate(dir, p)?;
	let freeze = read(&dir.join("freeze.json"))?;
	let score = read(&dir.join("score.json"))?;
	let request = read(&dir.join("request.json"))?;
	ensure!(
		score["status"] == "PASS"
			&& score["schema"] == "rnx-original-score-v1"
			&& score["check"] == p.check
			&& score["commit"] == p.old
			&& score["raw"] == digest(&dir.join("raw.json"))?
			&& score["freeze"] == digest(&dir.join("freeze.json"))?
			&& freeze["check"] == p.check
			&& freeze["roles"] == json!(FILES),
		"wrong score or freeze"
	);
	ensure!(
		request["old_commit"] == p.old && request["new_commit"] == p.new,
		"wrong commits"
	);
	let kind = text(&freeze["observer_kind"])?;
	let patch = text(&freeze["patch"])?;
	ensure!(
		matches!(kind, "patched" | "pristine") && patch.len() == 64,
		"invalid overlay"
	);
	result["method"] = json!(pyjson::identity(&freeze["method"])?);
	result["score"] = json!(digest(&dir.join("score.json"))?);
	result["freeze"] = score["freeze"].clone();
	let mut first = None;
	for (name, id) in [("scored", p.old), ("fresh", p.new)] {
		let side = dir.join(name);
		let fields = binding(&side, id, &freeze["method"], kind, patch)?;
		ensure!(
			fields == read(&side.join("binding.json"))?,
			"changed {name} binding"
		);
		if name == "fresh" {
			ensure!(fields == request["fresh"], "changed fresh request");
		}
		let receipt = normalized(read(&side.join("receipt.json"))?)?;
		if let Some(a) = &first {
			ensure!(*a == receipt, "different verified input or artifact")
		} else {
			first = Some(receipt)
		}
		let verification = reconstruct(&side, id, &freeze)?;
		result[name] = json!({"receipt":digest(&side.join("receipt.json"))?,"verification":digest(&side.join("verification.json"))?,"reconstruction":verification,"binding":fields});
	}
	for f in FILES {
		let a = dir.join("scored").join(f);
		same(&a, &dir.join("fresh").join(f))?;
		result["equal"][f] = record(&a)?;
	}
	Ok(())
}
fn decision(
	dir: &Path,
	p: &Policy<'_>,
	reconstruct: impl Fn(&Path, &str, &Value) -> Result<Value>,
) -> Result<i32> {
	ensure!(
		!p.check.is_empty()
			&& p.check
				.bytes()
				.all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'),
		"invalid check"
	);
	let path = dir.join(format!("{}-CARRY.json", p.check));
	ensure!(!path.try_exists()?, "decision exists");
	let mut result = json!({"schema":"rnx-score-carry-v1","old_commit":p.old,"new_commit":p.new,"signed_object":p.score,"evidence_sha256":p.index,"freeze_commit":p.freeze,"check":p.check,"verifier":digest(Path::new("/proc/self/exe"))?});
	let verdict = decide(dir, p, &mut result, reconstruct);
	let status = match verdict {
		Ok(()) => {
			result["decision"] = json!("CARRY");
			0
		}
		Err(e) => {
			result["decision"] = json!("RESCORE");
			result["reason"] = json!(format!("{e:#}"));
			1
		}
	};
	atomic_json(&path, &result)?;
	Ok(status)
}

// Apply a signed overlay to a private index and compare the resulting tree.
// The input repository is read-only. Objects made by git apply stay private.
fn derived(repo: &Path, id: &str, side: &Path, freeze: &Value) -> Result<String> {
	let patch = side.join("observer.patch");
	ensure!(digest(&patch)? == freeze["patch"], "wrong overlay");
	let meta = read(&side.join("overlay.json"))?;
	let child = text(&meta["commit"])?;
	oid(child)?;
	ensure!(
		output(git(repo).args(["rev-list", "--parents", "-n1", child]))? == format!("{child} {id}"),
		"wrong overlay parent"
	);
	let tmp = Private::create(&std::env::temp_dir())?;
	let objects = output(git(repo).args([
		"rev-parse",
		"--path-format=absolute",
		"--git-path",
		"objects",
	]))?;
	let isolated = || {
		let mut cmd = git(repo);
		cmd.env("GIT_INDEX_FILE", tmp.0.join("index"))
			.env("GIT_OBJECT_DIRECTORY", &tmp.0)
			.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &objects);
		cmd
	};
	output(isolated().args(["read-tree", id]))?;
	output(
		isolated()
			.args(["apply", "--cached", "--whitespace=error-all"])
			.arg(&patch),
	)?;
	let tree = output(isolated().arg("write-tree"))?;
	ensure!(
		tree == output(git(repo).args(["rev-parse", &format!("{child}^{{tree}}")]))?
			&& meta["tree"] == tree,
		"overlay tree"
	);
	let diff = git(repo)
		.args([
			"diff",
			"--no-ext-diff",
			"--no-textconv",
			"--binary",
			"--full-index",
			"--no-renames",
			id,
			child,
			"--",
		])
		.output()?;
	ensure!(
		diff.status.success() && !diff.stdout.is_empty() && diff.stdout == fs::read(patch)?,
		"overlay bytes or modes"
	);
	Ok(child.into())
}
pub(super) fn run(repo: &Path, dir: &Path, policy: &Path) -> Result<i32> {
	let expected = read(policy)?;
	let p = Policy {
		allowed: Path::new(text(&expected["allowed"])?),
		principal: text(&expected["principal"])?,
		fingerprint: text(&expected["fingerprint"])?,
		score: text(&expected["score"])?,
		freeze: text(&expected["freeze"])?,
		index: text(&expected["index"])?,
		check: text(&expected["check"])?,
		old: text(&expected["old_commit"])?,
		new: text(&expected["new_commit"])?,
	};
	decision(dir, &p, |side, id, freeze| {
		ensure!(
			expected["method"] == freeze["method"]
				&& expected["patch"] == freeze["patch"]
				&& expected["observer_kind"] == freeze["observer_kind"],
			"wrong measurement policy"
		);
		ensure!(
			expected["controller"] == digest(Path::new("/proc/self/exe"))?,
			"controller mismatch"
		);
		let verification = verify(repo, id, side)?;
		ensure!(
			verification == read(&side.join("verification.json"))?,
			"unbound build verification"
		);
		same(
			&side.join("receipt.json"),
			&side.join("candidate-EXPORT.json"),
		)?;
		let mut result = json!({"parent":verification});
		// The supported witness is a pristine installed executable. Reject other
		// producers until their own reconstruction is available.
		same(&side.join("installed"), &side.join("witness"))?;
		if freeze["observer_kind"] == "patched" {
			let child = derived(repo, id, side, freeze)?;
			let overlay = side.join("derived");
			let proof = verify(repo, &child, &overlay)?;
			ensure!(
				proof == read(&overlay.join("verification.json"))?,
				"unbound observer verification"
			);
			if side.ends_with("fresh") {
				let old = dir.join("scored/derived");
				ensure!(
					normalized(read(&old.join("candidate-EXPORT.json"))?)?
						== normalized(read(&overlay.join("candidate-EXPORT.json"))?)?,
					"different derived inputs"
				);
				for role in ROLES {
					same(&old.join(role), &overlay.join(role))?;
				}
			}
			same(&side.join("observer"), &overlay.join("installed"))?;
			result["observer"] = json!({"parent":id,"parent_receipt":result["parent"]["receipt"],"derived":child,"overlay":read(&side.join("overlay.json"))?,"verification":proof,"patch":freeze["patch"]});
		} else {
			ensure!(
				freeze["patch"] == hash(b"")
					&& !side.join("overlay.json").try_exists()?
					&& !side.join("observer.patch").try_exists()?
					&& !side.join("derived").try_exists()?,
				"disguised derived input"
			);
			same(&side.join("installed"), &side.join("observer"))?;
		}
		Ok(result)
	})
}

// The fixture producer replaces the expensive compiler in the *decision*
// tests only. The release command always reconstructs via verify().
fn unit_build(repo: &Path, id: &str, dir: &Path, patch: &[u8]) -> Result<()> {
	fs::create_dir(dir)?;
	let source = output(git(repo).args(["show", &format!("{id}:input")]))?;
	let engine = hash(source.as_bytes());
	let runner = hash(format!("runner {engine}").as_bytes());
	let mut r = json!({"schema":"rnx-installed-export-v1","provenance":{"commit":id},"recipe":{"schema":"unit-test"},"ids":{"runner":format!("rnx-v1-sha256:{runner}"),"engine":format!("engine-v1-sha256:{engine}")}});
	for file in ROLES {
		let p = dir.join(file);
		fs::write(&p, format!("{file} {source}"))?;
		r["artifacts"][file] = record(&p)?;
	}
	let path = dir.join("receipt.json");
	atomic_json(&path, &r)?;
	atomic_json(
		&dir.join("verification.json"),
		&json!({"schema":"rnx-verification-v1","commit":id,"receipt":digest(&path)?,"artifacts":r["artifacts"]}),
	)?;
	fs::copy(dir.join("installed"), dir.join("witness"))?;
	if patch.is_empty() {
		fs::copy(dir.join("installed"), dir.join("observer"))?;
	} else {
		fs::write(dir.join("observer.patch"), patch)?;
		let tmp = Private::create(dir)?;
		let run = |args: &[&str]| {
			output(
				git(repo)
					.env("GIT_INDEX_FILE", tmp.0.join("index"))
					.args(args),
			)
		};
		run(&["read-tree", id])?;
		run(&[
			"apply",
			"--cached",
			dir.join("observer.patch").to_str().unwrap(),
		])?;
		let tree = run(&["write-tree"])?;
		let child = output(
			git(repo)
				.args([
					"-c",
					"user.name=fixture",
					"-c",
					"user.email=test@invalid",
					"commit-tree",
					&tree,
					"-p",
					id,
					"-m",
					"observer",
				])
				.env("GIT_AUTHOR_DATE", "2020-01-01T00:00:00Z")
				.env("GIT_COMMITTER_DATE", "2020-01-01T00:00:00Z"),
		)?;
		atomic_json(
			&dir.join("overlay.json"),
			&json!({"commit":child,"tree":tree,"parent":id,"patch":hash(patch)}),
		)?;
		let data = output(git(repo).args(["show", &format!("{child}:input")]))?;
		fs::write(dir.join("observer"), format!("installed {data}"))?;
	}
	Ok(())
}
pub(super) fn fixture_pair(dir: &Path, mode: &str) -> Result<()> {
	fs::create_dir(dir)?;
	let repo = dir.join("parents");
	fs::create_dir(&repo)?;
	output(git(&repo).args(["init", "-q", "--template=", "--object-format=sha1"]))?;
	let commit = |name: &str| -> Result<String> {
		output(git(&repo).args(["add", "-A"]))?;
		output(git(&repo).args([
			"-c",
			"user.name=fixture",
			"-c",
			"user.email=test@invalid",
			"commit",
			"-qm",
			name,
		]))?;
		output(git(&repo).args(["rev-parse", "HEAD"]))
	};
	fs::write(repo.join("input"), "source\n")?;
	let old = commit("original")?;
	fs::write(repo.join("README"), "docs\n")?;
	let new = commit("documentation")?;
	let mut patch = vec![];
	if mode == "patched" {
		fs::write(repo.join("input"), "instrumented\n")?;
		let diff = git(&repo)
			.args(["diff", "--binary", "--full-index"])
			.output()?;
		ensure!(diff.status.success() && !diff.stdout.is_empty(), "patch");
		patch = diff.stdout;
		output(git(&repo).args(["restore", "input"]))?;
	}
	let method = METHOD
		.into_iter()
		.map(|key| (key.to_owned(), hash(key.as_bytes())))
		.collect::<BTreeMap<_, _>>();
	let kind = if mode == "patched" {
		"patched"
	} else {
		"pristine"
	};
	let freeze = json!({"check":"fixture","method":method,"roles":FILES,"patch":hash(&patch),"observer_kind":kind});
	atomic_json(&dir.join("freeze.json"), &freeze)?;
	atomic_json(
		&dir.join("raw.json"),
		&json!({"fixture":"measurement input"}),
	)?;
	atomic_json(
		&dir.join("score.json"),
		&json!({"schema":"rnx-original-score-v1","check":"fixture","status":"PASS","commit":old,"freeze":digest(&dir.join("freeze.json"))?,"raw":digest(&dir.join("raw.json"))?}),
	)?;
	for (name, id) in [("scored", &old), ("fresh", &new)] {
		let side = dir.join(name);
		unit_build(&repo, id, &side, &patch)?;
		unit_build(&repo, id, &dir.join(format!("reference-{name}")), &patch)?;
		let fields = binding(&side, id, &freeze["method"], kind, &hash(&patch))?;
		atomic_json(&side.join("binding.json"), &fields)?;
	}
	atomic_json(
		&dir.join("request.json"),
		&json!({"old_commit":old,"new_commit":new,"fresh":read(&dir.join("fresh/binding.json"))?}),
	)?;
	let mut index = json!({});
	for key in ["freeze.json", "raw.json", "score.json"] {
		index[key] = record(&dir.join(key))?;
	}
	for f in fs::read_dir(dir.join("scored"))? {
		let f = f?;
		index[format!("scored/{}", f.file_name().to_str().unwrap())] = record(&f.path())?;
	}
	atomic_json(&dir.join("index.json"), &index)?;
	atomic_json(
		&dir.join("pinned.json"),
		&json!({"old":old,"new":new,"index":digest(&dir.join("index.json"))?}),
	)
}
pub(super) fn fixture_decision(dir: &Path, score: &str) -> Result<i32> {
	let pins = read(&dir.join("pinned.json"))?;
	let fingerprint = fs::read_to_string(dir.join("fingerprint"))?;
	let freeze = fs::read_to_string(dir.join("freeze.oid"))?;
	let policy = Policy {
		allowed: &dir.join("allowed"),
		principal: "test@example.invalid",
		fingerprint: fingerprint.trim(),
		score,
		freeze: freeze.trim(),
		index: text(&pins["index"])?,
		check: "fixture",
		old: text(&pins["old"])?,
		new: text(&pins["new"])?,
	};
	decision(dir, &policy, |side, id, freeze| {
		let reference = dir.join(format!(
			"reference-{}",
			side.file_name().unwrap().to_str().unwrap()
		));
		for f in FILES
			.into_iter()
			.chain(["receipt.json", "verification.json"])
		{
			same(&side.join(f), &reference.join(f))?;
		}
		if freeze["observer_kind"] == "patched" {
			same(&side.join("overlay.json"), &reference.join("overlay.json"))?;
			derived(&dir.join("parents"), id, side, freeze)?;
		}
		read(&reference.join("verification.json"))
	})
}
