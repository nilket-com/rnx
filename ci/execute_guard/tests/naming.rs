//! The tables and Git trees supply inputs to the guard tests. Expected outcomes stay here.
include!("../src/naming.rs");
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

const DECLARATIONS: &str = include_str!("declarations.tsv");
const EXCEPTIONS: &str = include_str!("exceptions.tsv");

fn rows<const N: usize>(text: &str) -> Vec<[&str; N]> {
	let mut ids = BTreeSet::new();
	text.lines()
		.skip(1)
		.map(|line| {
			let fields: [&str; N] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
			assert!(ids.insert(fields[0]) && fields.iter().all(|s| !s.is_empty()));
			fields
		})
		.collect()
}

#[test]
fn declarations_are_parseable_in_isolation() {
	let cases = rows::<4>(DECLARATIONS);
	assert_eq!(cases.len(), 50);
	for [id, path, source, outcome] in cases {
		if path.ends_with(".rs") {
			syn::parse_file(&source.replace("\\n", "\n")).unwrap_or_else(|e| panic!("{id}: {e}"));
		}
		let mut got = Debt::new();
		inspect(&mut got, path, &source.replace("\\n", "\n")).unwrap();
		let hits: Vec<_> = got
			.iter()
			.flat_map(|(k, n)| std::iter::repeat_n(k[4].as_str(), *n))
			.collect();
		assert_eq!(
			hits,
			if outcome == "PASS" {
				vec![]
			} else {
				vec![outcome]
			},
			"{id}"
		);
		assert!(!outcome.contains(' '));
	}
}

// The default source path is src/lib.rs. Only file::interpret in that file is VM-bound.
fn entries(fields: [&str; 8]) -> Vec<(&'static str, String, &'static str)> {
	let [_, _, owner, kind, name, component, category, reason] = fields;
	let line =
		format!("src/lib.rs\t{owner}\t{kind}\t{name}\t{component}\t1\t{category}\t{reason}\n");
	vec![
		("exact", line.clone(), "PASS"),
		("absent", String::new(), "uncovered"),
		("duplicate", line.repeat(2), "duplicate"),
		("directory", line.replace("src/lib.rs", "src/"), "bad-path"),
		("wildcard", line.replace("src/lib.rs", "src/*"), "bad-path"),
		("owner", line.replacen(owner, "file::other", 1), "stale"),
		("reason", line.replace(reason, ""), "missing-reason"),
		("surplus", line.replace("\t1\t", "\t2\t"), "bad-count"),
		("zero", line.replace("\t1\t", "\t0\t"), "bad-count"),
	]
}

#[test]
fn exception_faults_change_only_the_entry() {
	let cases = rows::<8>(EXCEPTIONS);
	assert_eq!(cases.len(), 6);
	for case in cases {
		syn::parse_file(case[1]).unwrap();
		let changes = entries(case);
		for (id, entry, outcome) in &changes {
			let mut got = Debt::new();
			inspect(&mut got, "src/lib.rs", case[1]).unwrap();
			let err = check_entries(got, entry, &[("src/lib.rs", "file::interpret")]).err();
			assert_eq!(
				err.as_deref()
					.unwrap_or("PASS")
					.split_whitespace()
					.next()
					.unwrap(),
				*outcome,
				"{} {id}",
				case[0]
			);
		}
		assert_eq!(changes.len(), 9);
		assert_eq!(
			changes
				.iter()
				.filter(|(_, _, outcome)| *outcome == "PASS")
				.count(),
			1
		);
		assert_eq!(
			changes
				.iter()
				.map(|(_, line, _)| line)
				.collect::<BTreeSet<_>>()
				.len(),
			changes.len()
		);
	}
}

fn git(repo: &Path, args: &[&str]) -> String {
	let out = Command::new("git")
		.current_dir(repo)
		.env_remove("GIT_DIR")
		.env_remove("GIT_INDEX_FILE")
		.env_remove("GIT_WORK_TREE")
		.env("GIT_CONFIG_NOSYSTEM", "1")
		.env("GIT_CONFIG_GLOBAL", "/dev/null")
		.env("LC_ALL", "C")
		.args(args)
		.output()
		.unwrap();
	assert!(out.status.success(), "{args:?}: {out:?}");
	String::from_utf8(out.stdout).unwrap()
}

fn tree(repo: &Path, files: &[(&str, &str)]) -> String {
	git(repo, &["read-tree", "--empty"]);
	for (path, source) in files {
		syn::parse_file(source).unwrap();
		fs::write(repo.join(path), source).unwrap();
		git(repo, &["add", "--", path]);
	}
	git(repo, &["write-tree"]).trim().to_owned()
}

const SEED: &str = "fn run() { let old = 0; }\nfn one() {}\nfn two() {}\nfn three() {}\n";
const EDIT: &str = "fn run() { let old = 0; }\nfn one() {}\nfn two() {}\nfn four() {}\n";

// Outcome is relative to the exact baseline of the left tree. No exception entries.
type Side = &'static [(&'static str, &'static str)];
const PAIRS: &[(&str, Side, Side, &str, bool)] = &[
	("same", &[("a.rs", SEED)], &[("a.rs", SEED)], "PASS", false),
	(
		"retired",
		&[("a.rs", SEED)],
		&[("a.rs", "fn run() {}")],
		"PASS",
		false,
	),
	("rename", &[("a.rs", SEED)], &[("b.rs", SEED)], "PASS", true),
	(
		"rewrite",
		&[("a.rs", SEED)],
		&[("b.rs", EDIT)],
		"PASS",
		true,
	),
	(
		"copy",
		&[("a.rs", SEED)],
		&[("a.rs", SEED), ("b.rs", SEED)],
		"uncovered",
		false,
	),
	(
		"unpaired",
		&[("a.rs", SEED)],
		&[("b.rs", "fn run() { let old = 99; }")],
		"uncovered",
		false,
	),
	(
		"transfer",
		&[("a.rs", SEED), ("b.rs", "fn run() {}")],
		&[("a.rs", "fn run() {}"), ("b.rs", SEED)],
		"uncovered",
		false,
	),
	(
		"owner",
		&[("a.rs", SEED)],
		&[("a.rs", "fn check() { let old = 0; }")],
		"uncovered",
		false,
	),
	(
		"kind",
		&[("a.rs", SEED)],
		&[("a.rs", "fn run(old: usize) {}")],
		"uncovered",
		false,
	),
	(
		"spelling",
		&[("a.rs", SEED)],
		&[("a.rs", "fn run() { let old_value = 0; }")],
		"uncovered",
		false,
	),
	(
		"twice",
		&[("a.rs", SEED)],
		&[("a.rs", "fn run() { let old = 0; let old = 1; }")],
		"uncovered",
		false,
	),
	(
		"fork",
		&[("a.rs", SEED)],
		&[("b.rs", SEED), ("c.rs", EDIT)],
		"uncovered",
		true,
	),
];

#[test]
fn git_determines_the_only_transferable_paths() {
	let repo = std::env::temp_dir().join(format!("naming-trees-{}", std::process::id()));
	fs::create_dir(&repo).unwrap();
	git(&repo, &["init", "-q"]);
	for &(id, left, right, outcome, renamed) in PAIRS {
		let a = tree(&repo, left);
		let b = tree(&repo, right);
		let diff = git(
			&repo,
			&[
				"--no-replace-objects",
				"-c",
				"diff.renames=true",
				"-c",
				"diff.renameLimit=0",
				"diff-tree",
				"-r",
				"--no-commit-id",
				"--name-status",
				"-z",
				"--no-ext-diff",
				"--no-textconv",
				"--diff-algorithm=myers",
				"-M50%",
				"-l0",
				&a,
				&b,
			],
		);
		let pairs: Vec<_> = diff.split('\0').filter(|s| s.starts_with('R')).collect();
		assert_eq!(pairs.len(), usize::from(renamed), "{id}: {diff:?}");
		if renamed {
			assert!(diff.contains("\0a.rs\0b.rs\0"), "{id}: {diff:?}");
			assert_eq!(pairs[0] == "R100", id != "rewrite");
		}
		let census = |files: Side| {
			let mut got = Debt::new();
			for (path, s) in files {
				inspect(&mut got, path, s).unwrap();
			}
			got
		};
		let (_, need) = carry(&census(left), &census(right), &diff).unwrap();
		assert_eq!(need.is_empty(), outcome == "PASS", "{id}");
		assert!(matches!(outcome, "PASS" | "uncovered"));
	}
	fs::remove_dir_all(repo).unwrap();
}

// These rows exercise registry validation independently of the VM body positive.
const REGISTRY_FAULTS: &[(&str, &str, &str)] = &[
	(
		"fn other() { let legacy = (); }",
		"src/lib.rs\tfile::other\trust.binding\tlegacy\tlegacy\t1\tvm\tNot in the VM owner list\n",
		"unlisted-owner",
	),
	(
		"fn interpret() { let stock = (); }",
		"src/lib.rs\tfile::interpret\trust.binding\tstock\tstock\t1\tvm\tWrong component\n",
		"bad-category",
	),
	(
		"fn run() {}",
		"src/lib.rs\tfile::run\trust.binding\ttemp\ttemp\t1\tstorage\tRemoved cleanup binding\n",
		"stale",
	),
	(
		"fn run() { let temp = (); }",
		"src/lib.rs\tfile::run\trust.binding\ttemp\ttemp\t1\tgeneral\tUnknown category\n",
		"bad-category",
	),
];

#[test]
fn registry_faults_have_a_single_exact_entry() {
	for &(source, entry, error) in REGISTRY_FAULTS {
		syn::parse_file(source).unwrap();
		assert_eq!(entry.trim_end().split('\t').count(), 8);
		assert_ne!(error, "PASS");
		let mut got = Debt::new();
		inspect(&mut got, "src/lib.rs", source).unwrap();
		assert!(
			check_entries(got, entry, &[("src/lib.rs", "file::interpret")])
				.unwrap_err()
				.starts_with(error)
		);
	}
}

#[test]
fn canonical_baseline_and_retirement() {
	let text = include_str!("../naming.baseline.tsv");
	let mut rows = parse_debt(text).unwrap();
	assert_eq!(encode(&rows), text);
	let key = rows.keys().find(|k| rows[*k] > 1).unwrap().clone();
	*rows.get_mut(&key).unwrap() -= 1;
	let shorter = encode(&rows);
	assert_eq!(
		text.lines()
			.zip(shorter.lines())
			.filter(|(a, b)| a != b)
			.count(),
		1
	);
	assert_ne!(parse_debt(text).unwrap(), rows);
	let line = "@\ta.rs\nfile\trust.fn\told\told\t1\n";
	for bad in [
		line.repeat(2),
		line.replace("1", "0"),
		line.replace("1", "01"),
		line.replace("old", "%xx"),
		line.trim_end().into(),
		line.replace("file", ""),
		line.replace("file", "file\tfield"),
		format!("@\tother.rs\n{line}"),
		"x".repeat(800000),
	] {
		assert!(parse_debt(&bad).is_err())
	}
	let data = format!(
		"tree\0P\0\0\0{}\0plan\0\0\0tree\0C\0\0\0{}\0check\0{line}\0\0end\0",
		0, 0
	);
	assert!(check(&data).unwrap_err().contains("baseline differs"));
	assert!(!VM.is_empty());
}
