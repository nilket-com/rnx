//! Unscored module move. Run from the clean controller checkout.
//! move COMMIT MAP MOVE_TSV DESTINATION EVIDENCE
//! check EVIDENCE (validates a complete four-column reader run)
//! release EVIDENCE (only the registered build directory)
//! Use fresh sibling outputs under a caller-owned 0700 directory on disk.
//! The evidence parent defines the study root in every mode.
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use rnx_final::{
	module_paths::{self, Layout, REPO},
	receipt::digest,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
	collections::{BTreeMap, BTreeSet},
	env, fs,
	os::unix::fs::{DirBuilderExt, MetadataExt},
	path::{Path, PathBuf},
	process::Command,
};

const MOVES: &str = include_str!("../module-matrix/move.tsv");
const READERS: &str = include_str!("../module-matrix/readers.tsv");
const DATA: &str = include_str!("../module-matrix/data.tsv");
const PRODUCTS: &str = include_str!("../module-matrix/consumers.tsv");
const MATRICES: [(&str, &str); 5] = [
	("readers", READERS),
	("consumers", PRODUCTS),
	("data", DATA),
	("pins", include_str!("../module-matrix/pins.tsv")),
	("selectors", include_str!("../module-matrix/selectors.tsv")),
];
const CONTRACT: &str = "tools/final/tests/contracts.rs";
const EXCEPTIONS: &str = "ci/execute_guard/naming.exceptions.tsv";
const DEBT: &str = "ci/execute_guard/naming.baseline.tsv";
const MAP: &str = "ci/execute_guard/module-map.tsv";

fn table(input: &str) -> impl Iterator<Item = Vec<&str>> {
	input.lines().skip(1).map(|r| r.split('\t').collect())
}
fn hash(s: &str) -> String {
	rnx_final::pyjson::hex(&Sha256::digest(s.as_bytes()))
}
fn write(p: &Path, data: impl AsRef<[u8]>) -> Result<()> {
	use std::io::Write;
	fs::File::create_new(p)?.write_all(data.as_ref())?;
	Ok(())
}
fn git(dir: &Path, args: &[&str]) -> Result<String> {
	let out = Command::new("git")
		.current_dir(dir)
		.args([
			"--no-replace-objects",
			"-c",
			"core.hooksPath=/dev/null",
			"-c",
			"commit.gpgSign=false",
		])
		.args(args)
		.env("GIT_CONFIG_GLOBAL", "/dev/null")
		.env("GIT_CONFIG_NOSYSTEM", "1")
		.env("GIT_ALLOW_PROTOCOL", "file")
		.env("LC_ALL", "C")
		.output()?;
	ensure!(
		out.status.success(),
		"git {args:?}: {}",
		String::from_utf8_lossy(&out.stderr)
	);
	Ok(String::from_utf8(out.stdout)?)
}
fn private(path: &Path) -> Result<Value> {
	let m = path.symlink_metadata()?;
	ensure!(
		path.canonicalize()?.as_os_str() == path.as_os_str()
		&& m.is_dir() && m.mode() & 0o7777 == 0o700
		// SAFETY: geteuid has no arguments or memory preconditions.
		&& m.uid() == unsafe { libc::geteuid() },
		"unsafe directory"
	);
	Ok(json!([path, m.dev(), m.ino(), m.uid()]))
}
fn sibling(root: &Path, path: &Path) -> Result<()> {
	let name = path.file_name().context("missing study child")?;
	ensure!(
		root.join(name).as_os_str() == path.as_os_str(),
		"expected a direct study child"
	);
	Ok(())
}

fn study(evidence: &Path) -> Result<(&Path, String)> {
	let root = evidence.parent().context("missing study root")?;
	sibling(root, evidence)?;
	private(root)?;
	// Check all enclosing checkouts, including worktrees with a .git file.
	// clean/ownership.sh also marks claimed final areas with OWNER. This
	// protects a custom area even after the launch environment is gone.
	for parent in evidence.ancestors() {
		ensure!(!parent.join(".git").try_exists()?, "study inside checkout");
		ensure!(
			!parent.join("OWNER").try_exists()?,
			"study inside claimed storage"
		);
	}
	let home = PathBuf::from(env::var_os("HOME").context("HOME")?);
	for area in [
		"RNX_FINAL_RUNS_ROOT",
		"RNX_FINAL_AREA",
		"RNX_FINAL_GATE_AREA",
		"RNX_FINAL_RUN",
	]
	.into_iter()
	.filter_map(env::var_os)
	.map(PathBuf::from)
	.chain([home.join(".rnx-finals")])
	{
		if area.try_exists()? {
			ensure!(
				!evidence.starts_with(area.canonicalize()?),
				"study inside final storage"
			);
		}
	}
	let space = disk(root)?;
	let kind = space
		.lines()
		.nth(1)
		.and_then(|line| line.split_whitespace().next());
	ensure!(
		!matches!(kind, None | Some("tmpfs" | "ramfs")),
		"study requires disk storage"
	);
	Ok((root, space))
}
fn create(path: &Path) -> Result<()> {
	fs::DirBuilder::new().mode(0o700).create(path)?;
	private(path)?;
	Ok(())
}
fn disk(path: &Path) -> Result<String> {
	let out = Command::new("df")
		.args(["-B1", "--output=fstype,avail,target"])
		.arg(path)
		.env("LC_ALL", "C")
		.output()?;
	ensure!(out.status.success(), "df failed");
	String::from_utf8(out.stdout).map_err(Into::into)
}
fn inventory() -> Result<BTreeMap<&'static str, BTreeSet<usize>>> {
	let mut sites = BTreeMap::<_, BTreeSet<_>>::new();
	for r in table(PRODUCTS) {
		ensure!(r[2] == "live", "unexpected consumer");
		sites.entry(r[0]).or_default().insert(r[1].parse()?);
	}
	for r in table(READERS).filter(|r| r[0].starts_with('R') && r[3] == "live") {
		for n in r[2].split(',') {
			sites.entry(r[1]).or_default().insert(n.parse()?);
		}
	}
	Ok(sites)
}
struct Rewrite {
	pattern: Regex,
	pairs: BTreeMap<&'static str, &'static str>,
}
impl Rewrite {
	fn read() -> Result<Self> {
		let pairs: BTreeMap<_, _> = module_paths::rows()
			.map_err(anyhow::Error::msg)?
			.into_iter()
			.map(|[a, b]| (a.trim_end_matches(".rs"), b.trim_end_matches(".rs")))
			.collect();
		let pattern = Regex::new(&format!(
			r"\b(?:{})\b",
			pairs.keys().copied().collect::<Vec<_>>().join("|")
		))?;
		Ok(Self { pattern, pairs })
	}
	fn apply(&self, text: &str) -> String {
		self.pattern
			.replace_all(text, |c: &regex::Captures<'_>| self.pairs[&c[0]])
			.into_owned()
	}
	fn render(&self, source: &Path) -> Result<BTreeMap<String, String>> {
		let mut out = BTreeMap::new();
		let sites = inventory()?;
		let read = |p: &str| -> Result<String> {
			ensure!(
				module_paths::disk(source, p).map_err(anyhow::Error::msg)? == Some(false),
				"unsafe source {p}"
			);
			Ok(fs::read_to_string(source.join(p))?)
		};
		let core = module_paths::rows().map_err(anyhow::Error::msg)?[0];
		let gap = format!("{REPO}/{}/tests/gap_hunt.rs", core[0]);
		let corpus = read(&format!("{REPO}/{}/tests/gap_corpus.tsv", core[0]))?;
		let mut arms = BTreeSet::new();
		for key in corpus
			.lines()
			.filter_map(|l| l.split('\t').nth(2))
			.filter(|s| s.starts_with(&format!("crates/rune/src/{}/", core[0])))
		{
			ensure!(source.join("rune").join(key).is_file(), "missing gap input");
			arms.insert(format!("{key:?} => {:?},", self.apply(key)));
		}
		ensure!(arms.len() == 5, "gap inventory changed");
		for (path, want) in &sites {
			let text = read(path)?;
			let got: BTreeSet<_> = text
				.lines()
				.enumerate()
				.filter(|(_, s)| self.pattern.is_match(s))
				.map(|(i, _)| i + 1)
				.collect();
			ensure!(&got == want, "unreviewed spans in {path}");
			let mut changed = self.apply(&text);
			if *path == gap {
				ensure!(
					changed.matches("root.join(fields[2])").count() == 1,
					"gap lookup changed"
				);
				changed = changed.replace(
					"root.join(fields[2])",
					&format!(
						"root.join(match fields[2] {{\n{}\n path => path,\n}})",
						arms.iter().cloned().collect::<Vec<_>>().join("\n")
					),
				);
			}
			out.insert(path.to_string(), changed);
		}
		for row in table(DATA) {
			let p = row[0];
			let text = read(p)?;
			if row[1] == "frozen" {
				ensure!(hash(&text) == row[4], "changed frozen {p}");
				continue;
			}
			let mut changed = String::new();
			for line in text.split_inclusive('\n') {
				let live = match row[2] {
					"guide" | "registry" => true,
					"selector" | "selector,path" => {
						line.trim_start().starts_with("\"selector\":")
							|| line.trim_start().starts_with("\"fixture_source\":")
							|| p.starts_with("tools/column/")
								&& line.trim_start().starts_with("\"name\":")
					}
					_ => bail!("unknown category {p}"),
				};
				if live {
					changed.push_str(&self.apply(line))
				} else {
					changed.push_str(line)
				}
			}
			ensure!(text != changed, "empty live rewrite {p}");
			if p.ends_with(".json") {
				serde_json::from_str::<Value>(&changed)?;
			}
			if p == "tools/identity/inputs.tsv" {
				let mut rows: Vec<_> = changed.split_inclusive('\n').collect();
				rows.sort_by_key(|line| line.split('\t').nth(3));
				changed = rows.concat();
			}
			out.insert(p.to_owned(), changed);
		}
		let text = read(CONTRACT)?;
		let (live, fixtures) = text
			.split_once("mod module_selectors {")
			.context("selector boundary")?;
		ensure!(
			self.pattern.find_iter(live).count() == 4,
			"contract inventory changed"
		);
		out.insert(
			CONTRACT.into(),
			format!("{}mod module_selectors {{{fixtures}", self.apply(live)),
		);
		ensure!(
			read(EXCEPTIONS)?.is_empty(),
			"review exception transfer first"
		);
		out.insert(EXCEPTIONS.into(),format!("{CONTRACT}\tfile::{}::tests::gap_hunt::handoff_fixture\trust.binding\ttmp\ttmp\t1\tstorage\tParent fixture removes the private child scratch directory.\n",core[1]));
		Ok(out)
	}
}

fn materialize(source: &Path, id: &str, dest: &Path, evidence: &Path) -> Result<()> {
	let (root, free) = study(evidence)?;
	sibling(root, dest)?;
	ensure!(
		!dest.try_exists()? && !evidence.try_exists()? && dest != evidence,
		"occupied output"
	);
	let available = free
		.lines()
		.nth(1)
		.and_then(|line| line.split_whitespace().nth(1))
		.context("free bytes")?
		.parse::<u64>()?;
	ensure!(available >= 151_000_000_000, "disk admission");
	ensure!(
		id.len() == 40
			&& id == git(source, &["rev-parse", "HEAD"])?.trim()
			&& git(source, &["status", "--porcelain"])?.is_empty(),
		"require clean input commit"
	);
	let map = module_paths::rows().map_err(anyhow::Error::msg)?;
	ensure!(
		Layout::read(source, REPO)
			.map_err(anyhow::Error::msg)?
			.roots
			== map.map(|r| r[0]),
		"already moved"
	);
	let rows = table(MOVES).collect::<Vec<_>>();
	let edit = Rewrite::read()?;
	for row in &rows {
		ensure!(
			edit.apply(row[0]) == row[1] && digest(&source.join(row[0]))? == row[2],
			"move input differs {}",
			row[0]
		);
	}
	let changed = edit.render(source)?;
	ensure!(changed == edit.render(source)?, "unstable rewrite");
	create(evidence)?;
	create(dest)?;
	let builds = evidence.join("builds");
	create(&builds)?;
	let mut dirs = Vec::new();
	for side in ["P", "C", "R", "scratch"] {
		let path = builds.join(side);
		create(&path)?;
		dirs.push(private(&path)?);
	}
	write(
		&evidence.join("ownership.json"),
		serde_json::to_vec(
			&json!({"parent":private(evidence)?,"builds":private(&builds)?,"children":dirs}),
		)?,
	)?;
	write(&evidence.join("df.before"), free)?;
	let name = dest.to_str().context("non-UTF8 destination")?;
	git(
		source,
		&[
			"clone",
			"--shared",
			"--no-checkout",
			"--no-tags",
			"--template=",
			".",
			name,
		],
	)?;
	git(dest, &["remote", "remove", "origin"])?;
	git(dest, &["checkout", "--detach", id])?;
	ensure!(git(dest, &["remote"])?.is_empty(), "unexpected remote");
	for [a, b] in map {
		git(
			dest,
			&["mv", &format!("{REPO}/{a}"), &format!("{REPO}/{b}")],
		)?;
	}
	let layout = Layout::read(dest, REPO).map_err(anyhow::Error::msg)?;
	let mut ledger = Vec::new();
	let mut permitted = BTreeSet::new();
	for row in &rows {
		ensure!(
			Layout::file(
				dest,
				REPO,
				row[0]
					.strip_prefix(&format!("{REPO}/"))
					.context("move root")?,
				false
			)
			.map_err(anyhow::Error::msg)?
				== row[1][REPO.len() + 1..],
			"map disagreement"
		);
		permitted.extend([row[0].to_owned(), row[1].to_owned()]);
		ledger.push(json!([row[0], row[1], "git mv", row[2], row[2]]));
	}
	for (path, body) in &changed {
		let target = if path.starts_with(&format!("{REPO}/")) {
			edit.apply(path)
		} else {
			path.clone()
		};
		let file = dest.join(&target);
		let orig = fs::read_to_string(&file)?;
		ensure!(
			orig == fs::read_to_string(source.join(path))?,
			"unexpected preimage"
		);
		ledger.push(json!([
			path,
			target,
			"reviewed spans in rewrite.diff",
			hash(&orig),
			hash(body)
		]));
		fs::write(file, body)?;
		permitted.insert(target);
	}
	for row in table(DATA).filter(|r| r[1] == "frozen") {
		ensure!(
			digest(&dest.join(edit.apply(row[0])))? == row[4],
			"frozen data changed {}",
			row[0]
		);
	}
	ensure!(layout.roots == map.map(|r| r[1]), "wrong layout");
	git(dest, &["add", "-u"])?;
	let guard = |write_debt: bool| -> Result<()> {
		let mut cmd = Command::new("python3");
		cmd.current_dir(dest)
			.args(["-B", "ci/preflight.py"])
			.env("CARGO_TARGET_DIR", builds.join("R"))
			.env("TMPDIR", builds.join("scratch"))
			.env("CARGO_INCREMENTAL", "0");
		if write_debt {
			cmd.arg("--write-naming");
		} else {
			cmd.arg("--check-naming");
		}
		let answer = cmd.output()?;
		write(
			&evidence.join(if write_debt {
				"generate.log"
			} else {
				"guard.log"
			}),
			answer.stderr,
		)?;
		ensure!(answer.status.success(), "guard failed");
		Ok(())
	};
	guard(true)?;
	permitted.insert(DEBT.into());
	ledger.push(json!([
		DEBT,
		DEBT,
		"surviving debt",
		digest(&source.join(DEBT))?,
		digest(&dest.join(DEBT))?
	]));
	git(dest, &["add", "-u"])?;
	guard(false)?;
	let actual = git(dest, &["diff", "--cached", "--no-renames", "--name-only"])?;
	ensure!(
		actual.lines().all(|p| permitted.contains(p)),
		"unclassified edit"
	);
	let diff = git(
		dest,
		&[
			"diff",
			"--cached",
			"--no-ext-diff",
			"--no-textconv",
			"-M50%",
			"--binary",
		],
	)?;
	write(&evidence.join("rewrite.diff"), &diff)?;
	write(
		&evidence.join("ledger.json"),
		serde_json::to_vec_pretty(&ledger)?,
	)?;
	let tree = git(dest, &["write-tree"])?;
	// Replay the complete binary patch against the input tree in a private index.
	let index = evidence.join("replay.index");
	let replay = |args: &[&str]| -> Result<Vec<u8>> {
		let out = Command::new("git")
			.current_dir(dest)
			.env("GIT_INDEX_FILE", &index)
			.args(args)
			.output()?;
		ensure!(
			out.status.success(),
			"replay failed {args:?}: {}",
			String::from_utf8_lossy(&out.stderr)
		);
		Ok(out.stdout)
	};
	replay(&["read-tree", id])?;
	replay(&[
		"apply",
		"--cached",
		"--binary",
		evidence
			.join("rewrite.diff")
			.to_str()
			.context("diff path")?,
	])?;
	ensure!(
		replay(&["write-tree"])? == tree.as_bytes(),
		"replayed tree differs"
	);
	let stamp = git(source, &["show", "-s", "--format=%cI", id])?;
	let commit = Command::new("git")
		.current_dir(dest)
		.args([
			"-c",
			"commit.gpgSign=false",
			"commit-tree",
			tree.trim(),
			"-p",
			id,
			"-m",
			"Unscored mechanical module rehearsal",
		])
		.env("GIT_AUTHOR_DATE", stamp.trim())
		.env("GIT_COMMITTER_DATE", stamp.trim())
		.env("GIT_AUTHOR_NAME", "Rehearsal")
		.env("GIT_COMMITTER_NAME", "Rehearsal")
		.env("GIT_AUTHOR_EMAIL", "local@example.invalid")
		.env("GIT_COMMITTER_EMAIL", "local@example.invalid")
		.output()?;
	ensure!(commit.status.success(), "commit-tree");
	let child = String::from_utf8(commit.stdout)?;
	git(dest, &["checkout", "--detach", child.trim()])?;
	ensure!(
		git(dest, &["status", "--porcelain"])?.is_empty(),
		"dirty child"
	);
	write(
		&evidence.join("move.json"),
		serde_json::to_vec_pretty(
			&json!({"schema":"module-rehearsal","publication_eligible":false,"controller":id,"map":hash(module_paths::MAP),"inventory":hash(MOVES),"child":child.trim(),"tree":tree.trim(),"destination":dest,"diff":hash(&diff)}),
		)?,
	)
}

fn read(path: &Path) -> Result<Value> {
	Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn obligations() -> BTreeMap<String, String> {
	let mut required = BTreeMap::new();
	for (name, contents) in MATRICES {
		for (i, row) in table(contents).enumerate() {
			for (pair, rule) in ["PC", "CR", "RR", "AR"]
				.into_iter()
				.zip(&row[row.len() - 4..])
			{
				if !rule.starts_with("NA ") {
					required.insert(format!("{name}/{}/{pair}", i + 2), rule.to_string());
				}
			}
		}
	}
	required
}
fn verify(evidence: &Path) -> Result<String> {
	let mut required = obligations();
	let mut manifest = BTreeMap::new();
	for file in [
		"ownership.json",
		"df.before",
		"ledger.json",
		"move.json",
		"rewrite.diff",
		"generate.log",
		"guard.log",
		"observations.jsonl",
	] {
		manifest.insert(file.to_owned(), digest(&evidence.join(file))?);
	}
	let moved = read(&evidence.join("move.json"))?;
	let source = Path::new(
		moved["destination"]
			.as_str()
			.context("missing destination")?,
	);
	sibling(evidence.parent().context("study root")?, source)?;
	private(source)?;
	ensure!(source != evidence, "overlapping study paths");
	ensure!(
		git(source, &["rev-parse", "HEAD"])?.trim() == moved["child"]
			&& git(source, &["rev-parse", "HEAD^"])?.trim() == moved["controller"]
			&& git(source, &["rev-parse", "HEAD^{tree}"])?.trim() == moved["tree"]
			&& git(source, &["status", "--porcelain"])?.is_empty(),
		"changed rehearsal checkout"
	);
	ensure!(
		moved["publication_eligible"] == false
			&& moved["schema"] == "module-rehearsal"
			&& moved["map"] == hash(module_paths::MAP)
			&& moved["inventory"] == hash(MOVES)
			&& moved["diff"] == manifest["rewrite.diff"],
		"move identity"
	);
	let mut receipts = BTreeSet::new();
	for line in fs::read_to_string(evidence.join("observations.jsonl"))?.lines() {
		let row: Value = serde_json::from_str(line)?;
		let key = row["cell"].as_str().context("cell")?;
		let rule = required
			.remove(key)
			.context("unexpected or duplicate cell")?;
		ensure!(
			row["rule"] == rule
				&& row["status"] == "PASS"
				&& row["observed"].as_u64().is_some_and(|n| n > 0),
			"failed or empty: {key}"
		);
		if key.ends_with("/RR") {
			ensure!(row["equal"] == true, "self mismatch {key}");
		}
		if key.starts_with("selectors/") {
			let n: usize = key.split('/').nth(1).context("line")?.parse()?;
			let selector = table(MATRICES[4].1).nth(n - 2).context("selector")?;
			let hits = row["matches"].as_u64().context("missing selector")?;
			ensure!(
				match selector[3] {
					"must-be-absent" => hits == 0,
					"filter" => hits > 0,
					_ => hits == 1,
				},
				"selector {key}"
			);
		}
		let files = row["receipts"].as_array().context("missing receipts")?;
		ensure!(!files.is_empty(), "no receipts");
		for item in files {
			let path = item["path"].as_str().context("receipt path")?;
			ensure!(
				path.starts_with("raw/")
					&& !path.contains(['\n', '\r'])
					&& module_paths::disk(evidence, path).map_err(anyhow::Error::msg)?
						== Some(false),
				"unsafe receipt"
			);
			if !manifest.contains_key(path) {
				manifest.insert(path.into(), digest(&evidence.join(path))?);
			}
			ensure!(manifest[path] == item["sha256"], "changed receipt {path}");
			if receipts.insert(path.to_owned()) {
				let packet = read(&evidence.join(path))?;
				ensure!(
					packet["status"] == 0
						&& packet["argv"].as_array().is_some_and(|a| !a.is_empty())
						&& packet["cwd"].is_string()
						&& packet["env"].is_object()
						&& packet["inputs"].is_object(),
					"bad command packet {path}"
				);
				let files = packet["outputs"].as_object().context("missing files")?;
				ensure!(
					files.contains_key("stdout") && files.contains_key("stderr"),
					"missing logs"
				);
				for v in files.values() {
					let filename = v["path"].as_str().context("missing file")?;
					ensure!(
						filename.starts_with("raw/")
							&& !filename.contains(['\n', '\r'])
							&& module_paths::disk(evidence, filename)
								.map_err(anyhow::Error::msg)?
								== Some(false),
						"bad output"
					);
					let value = digest(&evidence.join(filename))?;
					ensure!(v["sha256"] == value, "changed output {filename}");
					manifest.insert(filename.into(), value);
				}
			}
		}
	}
	ensure!(
		required.is_empty(),
		"missing cell {:?}",
		required.keys().next()
	);
	Ok(manifest
		.iter()
		.map(|(k, v)| format!("{v}  {k}\n"))
		.collect())
}
fn ownership(root: &Path, owner: &Value) -> Result<()> {
	let parent = root.join("builds");
	ensure!(
		private(root)? == owner["parent"] && private(&parent)? == owner["builds"],
		"changed owner"
	);
	let dirs = owner["children"].as_array().context("ledger")?;
	ensure!(
		dirs.len() == 4 && fs::read_dir(&parent)?.count() == 4,
		"unknown build path"
	);
	for (name, item) in ["P", "C", "R", "scratch"].iter().zip(dirs) {
		ensure!(private(&parent.join(name))? == *item, "changed directory");
	}
	let device = root.metadata()?.dev();
	let user = root.metadata()?.uid();
	// Bind mounts can share the same device ID. Fail closed on any nested mount.
	for line in fs::read_to_string("/proc/self/mountinfo")?.lines() {
		let point = line
			.split_whitespace()
			.nth(4)
			.context("missing mount path")?;
		let path = point
			.replace("\\040", " ")
			.replace("\\011", "\t")
			.replace("\\012", "\n")
			.replace("\\134", "\\");
		ensure!(
			!Path::new(&path).starts_with(&parent),
			"mount under build directory"
		);
	}
	let mut stack = vec![parent];
	while let Some(dir) = stack.pop() {
		let meta = dir.symlink_metadata()?;
		ensure!(
			meta.dev() == device && meta.uid() == user && (meta.is_dir() || meta.is_file()),
			"unowned build entry {dir:?}"
		);
		if meta.is_dir() {
			for entry in fs::read_dir(dir)? {
				stack.push(entry?.path());
			}
		}
	}
	Ok(())
}
fn main() -> Result<()> {
	let args = env::args().skip(1).collect::<Vec<_>>();
	let mode = args.first().context("mode")?.as_str();
	if mode == "move" {
		let [_, id, map, inventory, dest, evidence] = args.as_slice() else {
			bail!("move COMMIT MAP MOVE_TSV DESTINATION EVIDENCE")
		};
		ensure!(
			map == MAP
				&& fs::read_to_string(map)? == module_paths::MAP
				&& fs::read_to_string(inventory)? == MOVES,
			"wrong inputs"
		);
		ensure!(
			!env::vars_os().any(|(s, _)| s.to_string_lossy().starts_with("GIT_"))
				&& env::var_os("RUSTC_WRAPPER").is_none(),
			"ambient checkout or compiler override"
		);
		return materialize(
			&env::current_dir()?,
			id,
			Path::new(dest),
			Path::new(evidence),
		);
	}
	ensure!(
		args.len() == 2 && matches!(mode, "check" | "release"),
		"check|release EVIDENCE"
	);
	let path = Path::new(&args[1]);
	study(path)?;
	private(path)?;
	let manifest = verify(path)?;
	let receipt = json!({"schema":"module-rehearsal","publication_eligible":false,"status":"PASS","manifest":hash(&manifest)});
	if mode == "check" {
		write(&path.join("MANIFEST.sha256"), &manifest)?;
		return write(
			&path.join("RESULT.json"),
			serde_json::to_vec_pretty(&receipt)?,
		);
	}
	ensure!(
		fs::read_to_string(path.join("MANIFEST.sha256"))? == manifest
			&& read(&path.join("RESULT.json"))? == receipt,
		"evidence changed"
	);
	ownership(path, &read(&path.join("ownership.json"))?)?;
	write(&path.join("df.pre-release"), disk(path)?)?;
	fs::remove_dir_all(path.join("builds"))?;
	ensure!(verify(path)? == manifest, "post-release evidence changed");
	write(&path.join("df.post-release"), disk(path)?)
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn study_is_private_disk_outside_checkouts_and_final_storage() -> Result<()> {
		use std::os::unix::fs::{PermissionsExt, symlink};
		let name = format!("module-{}", rnx_final::receipt::invocation_id());
		let root = Path::new("/var/tmp").join(&name);
		create(&root)?;
		let path = root.join("evidence");
		let (parent, _) = study(&path)?;
		assert_eq!(parent, root);
		assert!(sibling(parent, &root.join("nested/move")).is_err());
		assert!(sibling(parent, &root.join("nested/../move")).is_err());
		let link = root.join("link");
		symlink(&root, &link)?;
		assert!(study(&link.join("evidence")).is_err());
		fs::set_permissions(&root, fs::Permissions::from_mode(0o720))?;
		assert!(study(&path).is_err());
		fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
		let checkout = root.join("repo");
		create(&checkout)?;
		fs::create_dir(checkout.join(".git"))?;
		let nested = checkout.join("nested");
		create(&nested)?;
		assert_eq!(
			study(&nested.join("evidence")).unwrap_err().to_string(),
			"study inside checkout"
		);
		fs::write(root.join("OWNER"), b"claimed")?;
		assert_eq!(
			study(&path).unwrap_err().to_string(),
			"study inside claimed storage"
		);
		fs::remove_dir_all(&root)?;
		let memory = Path::new("/dev/shm").join(name);
		create(&memory)?;
		let refusal = study(&memory.join("evidence")).unwrap_err();
		fs::remove_dir(&memory)?;
		assert_eq!(refusal.to_string(), "study requires disk storage");
		Ok(())
	}

	#[test]
	fn directory_identity_and_generation() -> Result<()> {
		let path = env::temp_dir().join(format!("module-{}", rnx_final::receipt::invocation_id()));
		create(&path)?;
		let child = path.join("child");
		create(&child)?;
		let stamp = private(&child)?;
		fs::rename(&child, path.join("saved"))?;
		create(&child)?;
		assert_ne!(private(&child)?, stamp);
		std::os::unix::fs::symlink(&child, path.join("link"))?;
		assert!(private(&path.join("link")).is_err());
		fs::remove_dir_all(path)?;
		Ok(())
	}
	#[test]
	fn inputs_are_complete() -> Result<()> {
		let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
		let layout = Layout::read(&source, REPO).map_err(anyhow::Error::msg)?;
		if layout.roots[0] == module_paths::rows().unwrap()[0][0] {
			let map = Rewrite::read()?;
			assert_eq!(map.render(&source)?, map.render(&source)?);
		}
		assert_eq!(table(MOVES).count(), 821);
		assert_eq!(table(DATA).filter(|r| r[1] == "frozen").count(), 62);
		assert_eq!(
			MATRICES.map(|(_, v)| table(v).count()),
			[85, 1507, 86, 228, 552]
		);
		assert!(!obligations().is_empty());
		Ok(())
	}
}
