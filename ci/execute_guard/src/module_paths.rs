//! Controller-owned path schema, shared by the guard, xtask and final.
use std::path::Path;
pub const MAP: &str = include_str!("../module-map.tsv");
pub const REPO: &str = "rune/crates/rune/src";
pub const EXPORT: &str = "crates/rune/src";
type Check<T> = Result<T, &'static str>;

#[derive(Clone, Copy)]
pub struct Layout {
	pub roots: [&'static str; 3],
	origin: [&'static str; 3],
}
pub fn rows() -> Check<[[&'static str; 2]; 3]> {
	let mut all = std::collections::BTreeSet::new();
	let mut lines = MAP.split_terminator('\n');
	let mut rows = [[""; 2]; 3];
	for (i, role) in ["core", "backend", "primitives"].iter().enumerate() {
		let fields = lines
			.next()
			.ok_or("bad-map")?
			.split('\t')
			.collect::<Vec<_>>();
		let [name, kind, a, b] = fields.as_slice() else {
			return Err("bad-map");
		};
		if name != role || *kind != if i == 2 { "file" } else { "dir" } {
			return Err("bad-map");
		}
		for part in [*a, *b] {
			let id = if i == 2 {
				part.strip_suffix(".rs").ok_or("bad-map")?
			} else {
				part
			};
			if !id.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
				|| !id.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
				|| !all.insert(id)
			{
				return Err("bad-map");
			}
		}
		rows[i] = [a, b];
	}
	if lines.next().is_some() || !MAP.ends_with('\n') {
		return Err("bad-map");
	}
	Ok(rows)
}

pub fn resolve(prefix: &str, mut kind: impl FnMut(&str) -> Check<Option<bool>>) -> Check<Layout> {
	let alternate = match prefix {
		REPO => EXPORT,
		EXPORT => REPO,
		_ => return Err("wrong-namespace"),
	};
	if kind(alternate)?.is_some() {
		return Err("wrong-namespace");
	}
	let map = rows()?;
	let mut side = None;
	for (i, [a, b]) in map.iter().enumerate() {
		let (index, dir) = match (
			kind(&format!("{prefix}/{a}"))?,
			kind(&format!("{prefix}/{b}"))?,
		) {
			(Some(x), None) => (0, x),
			(None, Some(x)) => (1, x),
			(None, None) => return Err("missing-root"),
			_ => return Err("ambiguous-root"),
		};
		if dir != (i < 2) {
			return Err("invalid-path");
		}
		if side.replace(index).is_some_and(|n| n != index) {
			return Err("mixed-roots");
		}
	}
	Ok(Layout {
		roots: map.map(|p| p[side.unwrap()]),
		origin: map.map(|p| p[0]),
	})
}
pub fn disk(base: &Path, key: &str) -> Check<Option<bool>> {
	let mut p = base.to_owned();
	for part in key.split('/') {
		if matches!(part, "" | "." | "..") {
			return Err("invalid-path");
		}
		p.push(part);
		match p.symlink_metadata() {
			Ok(meta) if meta.is_dir() || meta.is_file() => (),
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
			_ => return Err("invalid-path"),
		}
	}
	Ok(Some(p.is_dir()))
}

impl Layout {
	pub fn read(base: &Path, prefix: &str) -> Check<Self> {
		resolve(prefix, |p| disk(base, p))
	}
	pub fn translate(&self, key: &str, live: bool) -> Check<String> {
		if key.split('/').any(|p| matches!(p, "" | "." | "..")) || key.contains('\\') {
			return Err("invalid-path");
		}
		for (i, pair) in rows()?.iter().enumerate() {
			for seg in pair {
				if let Some(rest) = key.strip_prefix(seg) {
					if !(rest.is_empty() || i < 2 && rest.starts_with('/')) {
						continue;
					}
					if live && *seg != self.roots[i] {
						return Err("stale-live");
					}
					if !live && *seg != self.origin[i] {
						return Err("invalid-path");
					}
					return Ok(format!("{}{rest}", self.roots[i]));
				}
			}
		}
		Err("invalid-path")
	}
	pub fn file(base: &Path, prefix: &str, key: &str, live: bool) -> Check<String> {
		let path = Self::read(base, prefix)?.translate(key, live)?;
		if disk(base, &format!("{prefix}/{path}"))? != Some(false) {
			return Err("missing-leaf");
		}
		Ok(path)
	}
}
pub fn select<'a>(key: &str, list: &'a [String]) -> Check<&'a str> {
	let mut matches = list.iter().filter(|s| s.as_str() == key);
	let value = matches.next();
	if matches.next().is_some() {
		return Err("duplicate-selector");
	}
	for [a, b] in rows()? {
		for (from, to) in [(a, b), (b, a)] {
			if key
				.strip_prefix(&format!("{from}::"))
				.is_some_and(|tail| list.contains(&format!("{to}::{tail}")))
			{
				return Err("stale-live");
			}
		}
	}
	value.map(String::as_str).ok_or("empty-selector")
}
