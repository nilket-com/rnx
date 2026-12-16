//! Compare every entry to a separate extraction of the expected Git object.
use super::*;
use std::os::unix::fs::PermissionsExt;
pub(super) fn git(repo: &Path) -> Command {
	let mut c = crate::child::git_command();
	c.env_clear()
		.env("PATH", "/usr/bin:/bin")
		.env("GIT_CONFIG_GLOBAL", "/dev/null")
		.env("GIT_CONFIG_NOSYSTEM", "1")
		.env("GIT_NO_REPLACE_OBJECTS", "1")
		.env("GIT_ATTR_NOSYSTEM", "1")
		.env("GIT_OPTIONAL_LOCKS", "0")
		.current_dir(repo);
	c
}
pub(super) fn tree(root: &Path) -> Result<BTreeMap<PathBuf, (bool, String)>> {
	let mut map = BTreeMap::new();
	let mut dirs = vec![root.to_owned()];
	while let Some(dir) = dirs.pop() {
		for entry in fs::read_dir(dir)? {
			let p = entry?.path();
			let m = p.symlink_metadata()?;
			let rel = p.strip_prefix(root)?.to_owned();
			if m.is_dir() {
				map.insert(rel, (true, String::new()));
				dirs.push(p);
			} else {
				ensure!(m.is_file(), "non-regular archive entry {rel:?}");
				map.insert(rel, (m.permissions().mode() & 0o111 != 0, digest(&p)?));
			}
		}
	}
	Ok(map)
}
pub(super) fn extract(tar: &Path, dest: &Path) -> Result<()> {
	fs::create_dir(dest)?;
	let mut archive = tar::Archive::new(fs::File::open(tar)?);
	let mut seen = BTreeSet::new();
	for entry in archive.entries()? {
		let mut entry = entry?;
		let kind = entry.header().entry_type();
		if kind.is_pax_global_extensions() {
			continue;
		}
		let p = entry.path()?.into_owned();
		ensure!(
			p.components()
				.all(|x| matches!(x, std::path::Component::Normal(_)))
				&& seen.insert(p.clone())
				&& (kind.is_dir() || kind.is_file()),
			"invalid archive member {p:?}"
		);
		ensure!(entry.unpack_in(dest)?, "archive traversal");
	}
	Ok(())
}
pub(super) fn canonical_archive(repo: &Path, oid: &str, tar: &Path) -> Result<()> {
	ensure!(
		oid.len() == 40
			&& oid.bytes().all(|b| b.is_ascii_hexdigit())
			&& output(git(repo).args(["rev-parse", "--verify", &format!("{oid}^{{commit}}")]))?
				== oid,
		"expected full commit"
	);
	// Use the caller's installed script. Never execute a script in a submitted archive.
	let mut c = Command::new("/bin/sh");
	c.current_dir(repo)
		.env_clear()
		.env("PATH", "/usr/bin:/bin")
		.env("GIT_NO_REPLACE_OBJECTS", "1")
		.env("GIT_CONFIG_GLOBAL", "/dev/null")
		.env("GIT_CONFIG_NOSYSTEM", "1")
		.env("GIT_ATTR_NOSYSTEM", "1")
		.arg("-c")
		.arg(include_str!("../../export-source.sh"))
		.arg("export")
		.arg(oid);
	ensure!(
		c.stdout(fs::File::create_new(tar)?).status()?.success(),
		"export failed"
	);
	Ok(())
}
pub(super) fn provenance(repo: &Path, oid: &str, tar: &Path, source: &Path) -> Result<Value> {
	let root = output(git(repo).args(["rev-parse", &format!("{oid}^{{tree}}")]))?;
	let rune = output(git(repo).args(["rev-parse", &format!("{oid}:rune")]))?;
	let proof = fs::read(source.join(".rnx-export"))?;
	let raw = git(repo).args(["cat-file", "tree", &root]).output()?;
	ensure!(
		raw.status.success()
			&& proof == [format!("{oid} {rune}\n").as_bytes(), &raw.stdout].concat(),
		"invalid archive proof"
	);
	let blob = git(repo)
		.args(["cat-file", "blob", &format!("{oid}:{}", inputs::IDENTITY)])
		.output()?;
	let expanded = fs::read(source.join(inputs::IDENTITY))?;
	ensure!(
		blob.status.success()
			&& inputs::canonical(&expanded).map_err(anyhow::Error::msg)? == blob.stdout
			&& String::from_utf8(expanded)?
				.lines()
				.any(|s| s == format!("const ARCHIVE: &str = \"{oid} {root}\";")),
		"marker differs from Git"
	);
	Ok(
		json!({"commit":oid,"root_tree":root,"rune_tree":rune,"archive_sha256":digest(tar)?,"proof_sha256":hash(&proof),"tools":tools()?}),
	)
}
