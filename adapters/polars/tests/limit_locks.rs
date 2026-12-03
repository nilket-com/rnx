//! Record 0130: the test materialize and JSON limits are process-wide, and
//! 0080's bridge reads them on another thread, so they can't be per thread.
//! Once the integration tests share one consolidated `suite` binary, a per-file
//! lock alone does not isolate sibling modules: any test that lowers a
//! process-wide limit or reads the global allocator (directly or through a
//! helper in the same file) must delegate to a child process via
//! `crate::isolated::delegated(module_path!(), "<fn name>")` right after its
//! lock, while limit-lowering modules continue to take their lock first. This
//! audit enforces both invariants and pins the expected counts.

use std::collections::BTreeSet;
use std::path::Path;

struct FnItem<'a> {
	name: String,
	is_test: bool,
	should_panic: bool,
	body_orig: &'a str,
	body_masked: &'a str,
}

fn is_ident_byte(b: u8) -> bool {
	b.is_ascii_alphanumeric() || b == b'_'
}

fn mask_comments_and_strings(src: &str) -> String {
	let bytes = src.as_bytes();
	let n = bytes.len();
	let mut out = bytes.to_vec();
	let mut i = 0;
	while i < n {
		let b = bytes[i];
		if b == b'/' && i + 1 < n && bytes[i + 1] == b'/' {
			while i < n && bytes[i] != b'\n' {
				out[i] = b' ';
				i += 1;
			}
			continue;
		}
		if b == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
			let mut depth = 1usize;
			out[i] = b' ';
			out[i + 1] = b' ';
			i += 2;
			while i < n && depth > 0 {
				if bytes[i] == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
					depth += 1;
					out[i] = b' ';
					out[i + 1] = b' ';
					i += 2;
				} else if bytes[i] == b'*' && i + 1 < n && bytes[i + 1] == b'/' {
					depth -= 1;
					out[i] = b' ';
					out[i + 1] = b' ';
					i += 2;
				} else {
					if bytes[i] != b'\n' {
						out[i] = b' ';
					}
					i += 1;
				}
			}
			continue;
		}
		if b == b'r' || (b == b'b' && i + 1 < n && bytes[i + 1] == b'r') {
			let mut j = i + if b == b'b' { 2 } else { 1 };
			let mut hashes = 0usize;
			while j < n && bytes[j] == b'#' {
				hashes += 1;
				j += 1;
			}
			if j < n && bytes[j] == b'"' {
				for slot in &mut out[i..=j] {
					if *slot != b'\n' {
						*slot = b' ';
					}
				}
				j += 1;
				while j < n {
					if bytes[j] == b'"'
						&& j + 1 + hashes <= n
						&& bytes[j + 1..j + 1 + hashes].iter().all(|c| *c == b'#')
					{
						for slot in &mut out[j..j + 1 + hashes] {
							if *slot != b'\n' {
								*slot = b' ';
							}
						}
						j += 1 + hashes;
						break;
					}
					if out[j] != b'\n' {
						out[j] = b' ';
					}
					j += 1;
				}
				i = j;
				continue;
			}
		}
		if b == b'"' {
			out[i] = b' ';
			i += 1;
			while i < n {
				if bytes[i] == b'\\' {
					out[i] = b' ';
					i += 1;
					if i < n {
						if out[i] != b'\n' {
							out[i] = b' ';
						}
						i += 1;
					}
				} else if bytes[i] == b'"' {
					out[i] = b' ';
					i += 1;
					break;
				} else {
					if out[i] != b'\n' {
						out[i] = b' ';
					}
					i += 1;
				}
			}
			continue;
		}
		if b == b'\'' && i + 2 < n {
			if bytes[i + 1] == b'\\' {
				let mut j = i + 2;
				while j < n && bytes[j] != b'\'' && bytes[j] != b'\n' {
					j += 1;
				}
				if j < n && bytes[j] == b'\'' {
					for slot in &mut out[i..=j] {
						*slot = b' ';
					}
					i = j + 1;
					continue;
				}
			} else if bytes[i + 2] == b'\'' {
				out[i] = b' ';
				out[i + 1] = b' ';
				out[i + 2] = b' ';
				i += 3;
				continue;
			}
		}
		i += 1;
	}
	String::from_utf8(out).expect("masked source stays valid UTF-8")
}

fn parse_top_level_fns<'a>(src: &'a str, masked: &'a str) -> Vec<FnItem<'a>> {
	let bytes = masked.as_bytes();
	let n = bytes.len();
	let mut depths = vec![0usize; n];
	let mut depth = 0usize;
	for (idx, &b) in bytes.iter().enumerate() {
		depths[idx] = depth;
		if b == b'{' {
			depth += 1;
		} else if b == b'}' {
			depth = depth.saturating_sub(1);
		}
	}

	let mut fns = Vec::new();
	let mut i = 0;
	while i + 3 < n {
		if depths[i] == 0
			&& bytes[i] == b'f'
			&& bytes[i + 1] == b'n'
			&& (i == 0 || !is_ident_byte(bytes[i - 1]))
			&& bytes[i + 2].is_ascii_whitespace()
		{
			let mut j = i + 2;
			while j < n && bytes[j].is_ascii_whitespace() {
				j += 1;
			}
			let name_start = j;
			while j < n && is_ident_byte(bytes[j]) {
				j += 1;
			}
			if j > name_start {
				let name = masked[name_start..j].to_owned();
				let mut k = j;
				while k < n && bytes[k].is_ascii_whitespace() {
					k += 1;
				}
				if k < n && bytes[k] == b'<' {
					let mut angle = 1usize;
					k += 1;
					while k < n && angle > 0 {
						if bytes[k] == b'<' {
							angle += 1;
						} else if bytes[k] == b'>' {
							angle -= 1;
						}
						k += 1;
					}
					while k < n && bytes[k].is_ascii_whitespace() {
						k += 1;
					}
				}
				if k < n && bytes[k] == b'(' {
					let mut brace = k;
					while brace < n && bytes[brace] != b'{' && bytes[brace] != b';' {
						brace += 1;
					}
					if brace < n && bytes[brace] == b'{' {
						let mut end = brace + 1;
						let mut bd = 1usize;
						while end < n && bd > 0 {
							if bytes[end] == b'{' {
								bd += 1;
							} else if bytes[end] == b'}' {
								bd -= 1;
							}
							end += 1;
						}
						let mut attr_start = i;
						while attr_start > 0
							&& bytes[attr_start - 1] != b'}'
							&& bytes[attr_start - 1] != b';'
						{
							attr_start -= 1;
						}
						let attrs = &masked[attr_start..i];
						fns.push(FnItem {
							name,
							is_test: attrs.contains("#[test]"),
							should_panic: attrs.contains("#[should_panic"),
							body_orig: &src[brace + 1..end - 1],
							body_masked: &masked[brace + 1..end - 1],
						});
						i = end;
						continue;
					}
				}
			}
		}
		i += 1;
	}
	fns
}

fn contains_limit_call(text: &str) -> bool {
	let bytes = text.as_bytes();
	let n = bytes.len();
	let mut i = 0;
	while i + 9 < n {
		if &bytes[i..i + 4] == b"set_" && (i == 0 || !is_ident_byte(bytes[i - 1])) {
			let mut j = i + 4;
			while j < n
				&& (bytes[j].is_ascii_lowercase() || bytes[j].is_ascii_digit() || bytes[j] == b'_')
			{
				j += 1;
			}
			let ident = &text[i..j];
			if ident.ends_with("limit") {
				let mut k = j;
				while k < n && bytes[k].is_ascii_whitespace() {
					k += 1;
				}
				if k < n && bytes[k] == b'(' {
					return true;
				}
			}
			i = j;
			continue;
		}
		i += 1;
	}
	false
}

fn contains_ident_call(masked: &str, callee: &str) -> bool {
	let bytes = masked.as_bytes();
	let needle = callee.as_bytes();
	let n = bytes.len();
	let m = needle.len();
	if m == 0 || n < m {
		return false;
	}
	let mut i = 0;
	while i + m <= n {
		if &bytes[i..i + m] == needle && (i == 0 || !is_ident_byte(bytes[i - 1])) {
			let mut k = i + m;
			if k < n && is_ident_byte(bytes[k]) {
				i += 1;
				continue;
			}
			while k < n && bytes[k].is_ascii_whitespace() {
				k += 1;
			}
			if k < n && bytes[k] == b'(' {
				return true;
			}
		}
		i += 1;
	}
	false
}

fn contains_allocator_call(masked: &str) -> bool {
	contains_ident_call(masked, "reset_peak")
		|| contains_ident_call(masked, "peak")
		|| contains_ident_call(masked, "live")
}

fn parse_delegated_call(body_orig: &str) -> Option<(usize, String)> {
	let marker = "crate::isolated::delegated(";
	let start = body_orig.find(marker)?;
	let rest = &body_orig[start + marker.len()..];
	let quote_start = rest.find('"')?;
	assert!(
		rest[..quote_start].contains("module_path!()"),
		"delegated call must pass module_path!() as its first argument"
	);
	let after_quote = &rest[quote_start + 1..];
	let quote_end = after_quote.find('"')?;
	Some((start, after_quote[..quote_end].to_owned()))
}

fn suite_modules(tests_dir: &Path) -> Vec<String> {
	let suite = std::fs::read_to_string(tests_dir.join("suite.rs")).unwrap();
	let mut modules = Vec::new();
	for line in suite.lines() {
		let trimmed = line.trim();
		if let Some(rest) = trimmed.strip_prefix("#[path = \"")
			&& let Some(rel) = rest.strip_suffix("\"]")
			&& !rel.starts_with("../")
		{
			modules.push(rel.to_owned());
		}
	}
	modules
}

fn audit_delegation_position(path: &Path, fn_name: &str, before: &str) {
	let trimmed = before.trim_end();
	let prefix = trimmed.strip_suffix("if").unwrap_or_else(|| {
		panic!(
			"{}::{fn_name}: delegated call must be inside `if crate::isolated::delegated(...)`",
			path.display()
		)
	});
	for line in prefix.lines() {
		let stmt = line.trim();
		if stmt.is_empty() || stmt.starts_with("//") || stmt.starts_with("use ") {
			continue;
		}
		assert!(
			stmt.starts_with("let _") && stmt.contains(".lock()"),
			"{}::{fn_name}: statement before delegated call is not a lock: {stmt:?}",
			path.display()
		);
	}
}

#[test]
fn every_test_in_a_limit_lowering_binary_holds_its_lock() {
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
	let mut lock_audited = 0usize;
	let mut entries: Vec<_> = std::fs::read_dir(&dir)
		.unwrap()
		.map(|e| e.unwrap().path())
		.collect();
	entries.sort();
	for path in entries {
		if path.extension().is_none_or(|e| e != "rs") || path.ends_with("limit_locks.rs") {
			continue;
		}
		let text = std::fs::read_to_string(&path).unwrap();
		if !(text.contains("set_materialize_limit(") || text.contains("set_json_limit(")) {
			continue;
		}
		lock_audited += 1;
		let mut rest = text.as_str();
		while let Some(at) = rest.find("#[test]") {
			rest = &rest[at + "#[test]".len()..];
			let body = &rest[rest.find('{').unwrap() + 1..];
			let first = body
				.lines()
				.map(str::trim)
				.find(|l| !l.is_empty() && !l.starts_with("use ") && !l.starts_with("//"))
				.unwrap_or("");
			assert!(
				first.starts_with("let _") && first.contains(".lock()"),
				"{}: a test does not take the lock first: {first:?}",
				path.display()
			);
		}
	}
	assert_eq!(lock_audited, 19, "the limit-lowering test modules");

	let mut delegated_total = 0usize;
	for rel in suite_modules(&dir) {
		if rel == "limit_locks.rs" {
			continue;
		}
		let path = dir.join(&rel);
		let src = std::fs::read_to_string(&path).unwrap();
		let masked = mask_comments_and_strings(&src);
		let fns = parse_top_level_fns(&src, &masked);

		let mut sensitive: BTreeSet<String> = fns
			.iter()
			.filter(|f| contains_limit_call(f.body_orig) || contains_allocator_call(f.body_masked))
			.map(|f| f.name.clone())
			.collect();
		loop {
			let mut added = false;
			for f in &fns {
				if sensitive.contains(&f.name) {
					continue;
				}
				if sensitive
					.iter()
					.any(|callee| contains_ident_call(f.body_masked, callee))
				{
					sensitive.insert(f.name.clone());
					added = true;
				}
			}
			if !added {
				break;
			}
		}

		for f in &fns {
			if !f.is_test {
				continue;
			}
			if let Some((offset, arg_name)) = parse_delegated_call(f.body_orig) {
				delegated_total += 1;
				assert!(
					!f.should_panic,
					"{}::{}: delegated test must not be #[should_panic]",
					path.display(),
					f.name
				);
				assert_eq!(
					arg_name,
					f.name,
					"{}::{}: delegated name mismatch ({arg_name:?})",
					path.display(),
					f.name
				);
				audit_delegation_position(&path, &f.name, &f.body_orig[..offset]);
			} else {
				assert!(
					!sensitive.contains(&f.name),
					"{}::{}: lowers a process-wide limit or reads the allocator without delegating to a child process",
					path.display(),
					f.name
				);
			}
		}
	}
	assert_eq!(
		delegated_total, 32,
		"expected 32 delegated tests in adapters/polars/tests/suite.rs"
	);
}
