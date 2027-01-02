//! Each test of `rune/crates/rune/tests/*.rn` passes in a file that the
//! product runs, and the file does not leave the execution engine.
#![cfg(all(
	feature = "builtin-cli",
	target_arch = "x86_64",
	target_os = "linux",
	target_env = "gnu"
))]

#[path = "harness/scratch.rs"]
#[allow(dead_code)]
mod scratch;

use scratch::Scratch;
use std::fs;
use std::path::Path;
use std::process::Command;

const MARK: &str = "#[test]";

/// The file with a `main` that calls its tests, and their number.
fn program(text: &str) -> (String, usize) {
	let (mut calls, mut out) = (String::new(), String::new());
	let (mut module, mut marked, mut waits, mut found) = (None, false, false, 0);
	for line in text.lines() {
		let code = line.trim_start();
		if line.starts_with("mod ") || line.starts_with('}') {
			module = line
				.strip_prefix("mod ")
				.and_then(|rest| rest.split_whitespace().next());
		}
		if code == MARK {
			marked = true;
			continue;
		}
		if marked && !code.is_empty() && !code.starts_with("#[") {
			let (future, rest) = match code.strip_prefix("async fn ") {
				Some(rest) => (true, rest),
				None => (
					false,
					code.strip_prefix("fn ").expect("a test is a function"),
				),
			};
			let name = rest.split_once("()").expect("a test takes nothing").0;
			let path = module.map_or(String::new(), |module| format!("{module}::"));
			let wait = if future { ".await" } else { "" };
			calls.push_str(&format!("\t{path}{name}(){wait};\n"));
			out.push_str("pub ");
			(marked, waits, found) = (false, waits | future, found + 1);
		}
		out.push_str(line);
		out.push('\n');
	}
	assert!(!marked);
	let main = if waits { "async fn" } else { "fn" };
	out.push_str(&format!(
		"pub {main} main(args) {{\n{calls}\tprintln!(\"{found}\");\n}}\n"
	));
	(out, found)
}

#[test]
fn the_tests_of_the_language_run_on_the_execution_engine() {
	let root =
		Scratch::dir(std::env::temp_dir().join(format!("rnx-language-{}", std::process::id())));
	let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("rune/crates/rune/tests");
	let (mut files, mut tests, mut failed) = (0, 0, Vec::new());
	for entry in fs::read_dir(source).unwrap() {
		let path = entry.unwrap().path();
		if path.extension().is_none_or(|extension| extension != "rn") {
			continue;
		}
		let text = fs::read_to_string(&path).unwrap();
		let (program, found) = program(&text);
		assert_eq!(found, text.matches(MARK).count(), "{}", path.display());
		assert!(found > 0, "{} has no test", path.display());
		fs::write(root.join("test.rn"), program).unwrap();
		let out = Command::new("/bin/sh")
			.args(["-c", "exec 9>routes; exec \"$0\" run test.rn"])
			.arg(env!("CARGO_BIN_EXE_rnx"))
			.current_dir(&*root)
			.env("RNX_FILE_ROUTE_FD", "9")
			.env("RNX_HISTORY", "/dev/null")
			.env("XDG_CACHE_HOME", root.join("cache"))
			.output()
			.unwrap();
		let routes = fs::read_to_string(root.join("routes")).unwrap();
		let routed = routes.lines().count() == 1
			&& serde_json::from_str::<serde_json::Value>(&routes).unwrap()["route"] == "execution";
		if !out.status.success()
			|| !routed
			|| !out.stderr.is_empty()
			|| out.stdout.trim_ascii_end().rsplit(|b| *b == b'\n').next()
				!= Some(found.to_string().as_bytes())
		{
			failed.push(format!(
				"{}: {}, {routes}{}",
				path.file_name().unwrap().display(),
				out.status,
				String::from_utf8_lossy(&out.stderr)
			));
		}
		files += 1;
		tests += found;
	}
	assert!(failed.is_empty(), "{}", failed.join("\n"));
	// A file that is lost would pass in silence.
	assert!(
		files >= 48 && tests >= 182,
		"{tests} tests in {files} files"
	);
}
