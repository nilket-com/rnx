//! Live file/module/source-map routing through the actual rnx executable.
#![cfg(unix)]
#[path = "support/legacy_file_oracle.rs"]
mod file_oracle;

use std::{
	fs,
	path::{Path, PathBuf},
	process::{Command, Output, Stdio},
	time::{SystemTime, UNIX_EPOCH},
};
fn scratch(name: &str) -> PathBuf {
	let nonce = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.unwrap()
		.as_nanos();
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
		"target/routing-paths/{name}-{}-{nonce}",
		std::process::id()
	));
	fs::create_dir_all(&root).unwrap();
	fs::write(root.join("RESULT.json"), b"{\"status\":\"FAIL\"}\n").unwrap();
	root
}
fn run(
	root: &Path,
	extra: &[&Path],
	legacy: bool,
	native: bool,
	debug: &[&str],
	label: &str,
) -> Output {
	let (color, debug) = match debug {
		["--color=always", rest @ ..] => ("--color=always", rest),
		_ => ("--color=never", debug),
	};
	let mut c = Command::new("/usr/bin/timeout");
	c.args(["--kill-after=2s", "60s"])
		.arg(if legacy {
			file_oracle::fixture(
				"stock",
				env!("CARGO_MANIFEST_DIR"),
				env!("CARGO_BIN_EXE_rnx"),
			)
		} else {
			Path::new(env!("CARGO_BIN_EXE_rnx"))
		})
		.args([color, "run"])
		.arg(if native {
			"--native=on"
		} else {
			"--native=off"
		});
	c.args(debug);
	if !extra.is_empty() {
		c.arg("--source-map").arg(extra[0]);
	}
	c.arg(root.join("main.rn"))
		.args(["sentinel", "--engine=legacy"])
		.stdin(Stdio::null())
		.env("RNX_CONFIG", "")
		.current_dir(root);
	let output = c.output().unwrap();
	fs::write(root.join(format!("{label}.stdout")), &output.stdout).unwrap();
	fs::write(root.join(format!("{label}.stderr")), &output.stderr).unwrap();
	fs::write(
		root.join(format!("{label}.status")),
		format!("{:?}\n", output.status.code()),
	)
	.unwrap();
	assert!(
		!matches!(output.status.code(), None | Some(124 | 137)),
		"deadline/signal: {}",
		root.display()
	);
	output
}
fn verify(root: &Path, extra: &[&Path], route: &str) {
	verify_outcome(root, extra, route, true);
}

fn verify_outcome(root: &Path, extra: &[&Path], route: &str, success: bool) {
	let mut routes = Vec::new();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let vm_run = run(root, extra, true, native, &[], &format!("{mode}-legacy"));
		let engine_run = run(root, extra, false, native, &[], &format!("{mode}-auto"));
		assert_eq!(
			vm_run.status.success(),
			success,
			"{}",
			String::from_utf8_lossy(&vm_run.stderr)
		);
		assert_eq!(
			(vm_run.status.code(), vm_run.stdout, vm_run.stderr),
			(
				engine_run.status.code(),
				engine_run.stdout,
				engine_run.stderr
			)
		);
		let evidence = run(
			root,
			extra,
			false,
			native,
			&["--debug-engine"],
			&format!("{mode}-route"),
		);
		assert_eq!(evidence.status.success(), success);
		let text = String::from_utf8(evidence.stderr).unwrap();
		let selected: Vec<_> = text
			.lines()
			.filter(|line| line.starts_with("rnx: engine="))
			.collect();
		assert_eq!(selected.len(), 1, "{text}");
		assert!(selected[0].starts_with(route), "{text}");
		routes.push(
			serde_json::json!({"native": mode, "route": selected[0], "exit": evidence.status.code()}),
		);
	}
	fs::write(
		root.join("RESULT.json"),
		serde_json::json!({"status":"PASS","legacy_file_oracle_sha256":std::env::var("RNX_TEST_LEGACY_FILE_ORACLE_SHA256").ok(),"native_modes":["off","on"],"auto_routes":routes})
			.to_string(),
	)
	.unwrap();
	println!(
		"PASS routing path; receipt {}",
		root.join("RESULT.json").display()
	);
}
/// The decoy that layout precedence must not compile when `helper/mod.rn`
/// exists. Checked by its whole text: the debug output also contains the
/// scratch path, whose process id and timestamp can contain any digits.
const DECOY: &str = "pub fn value(){999}";

#[test]
fn nested_module_files_use_execution_and_keep_layout_precedence() {
	// "999" in the directory name keeps the path-collision case exercised.
	let root = scratch("modules-999");
	fs::write(
		root.join("main.rn"),
		"mod helper;pub fn main(args){println!(\"once\");[helper::value(),args]}",
	)
	.unwrap();
	fs::create_dir(root.join("helper")).unwrap();
	fs::write(root.join("helper.rn"), DECOY).unwrap();
	fs::write(
		root.join("helper/mod.rn"),
		"mod nested;pub fn value(){nested::value()}",
	)
	.unwrap();
	fs::write(root.join("helper/nested.rn"), "pub fn value(){42}").unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	let debug = run(&root, &[], false, false, &["--debug-source"], "source");
	let text = String::from_utf8(debug.stderr).unwrap();
	for file in ["main.rn", "helper/mod.rn", "helper/nested.rn"] {
		let mark = format!("--- compiled source of {}", root.join(file).display());
		assert_eq!(text.matches(&mark).count(), 1, "{text}");
	}
	assert!(text.contains("999"), "the scratch path should contain 999");
	assert!(!text.contains(DECOY), "{text}");
}

#[test]
fn the_layout_check_sees_the_decoy_when_it_is_compiled() {
	// The control for the check above: with no `helper/` directory the
	// decoy is the module, so its text must appear in the debug output.
	let root = scratch("modules-999-flat");
	fs::write(
		root.join("main.rn"),
		"mod helper;pub fn main(args){println!(\"once\");[helper::value(),args]}",
	)
	.unwrap();
	fs::write(root.join("helper.rn"), DECOY).unwrap();
	let debug = run(&root, &[], false, false, &["--debug-source"], "source");
	let text = String::from_utf8(debug.stderr).unwrap();
	assert_eq!(text.matches(DECOY).count(), 1, "{text}");
}

#[test]
fn file_discards_a_byte_string_without_falling_back() {
	let root = scratch("discard-byte-string");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(args) { b"\0\xff"; 7 }"#,
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	assert_eq!(fs::read(root.join("off-auto.stdout")).unwrap(), b"7\n");
}

#[test]
fn file_reads_the_length_of_a_local_byte_string() {
	let root = scratch("local-byte-length");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(args) { let x=b"ab"; x.len() }"#,
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	assert_eq!(fs::read(root.join("off-auto.stdout")).unwrap(), b"2\n");
}

#[test]
fn refused_module_falls_back_before_side_effects_and_shows_each_source_once() {
	let root = scratch("module-refusal");
	fs::write(
		root.join("main.rn"),
		"mod helper;pub fn main(args){println!(\"once\");helper::value()}",
	)
	.unwrap();
	fs::write(root.join("helper.rn"), "pub fn value(){let x=b\"abc\";42}").unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	let check_sources = |label| {
		let output = run(&root, &[], false, false, &["--debug-source"], label);
		assert_eq!(output.stdout, b"once\n42\n");
		let sources = String::from_utf8(output.stderr).unwrap();
		for file in ["main.rn", "helper.rn"] {
			let mark = format!("--- compiled source of {}", root.join(file).display());
			assert_eq!(sources.matches(&mark).count(), 1, "{sources}");
		}
	};
	check_sources("named");
	fs::write(
		root.join("helper.rn"),
		"pub fn value(){let _=std::collections::HashMap::new();42}",
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	check_sources("wildcard");
	fs::write(
		root.join("helper.rn"),
		"pub fn value(){let _=(1).to::<f64>();42}",
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	check_sources("conversion");
	fs::write(
		root.join("helper.rn"),
		r#"const DEFERRED={std::io::print("");7};
pub fn value(){if false {DEFERRED;}42}"#,
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=legacy refusal=FrontendDiagnostic");
	check_sources("constant-call");
	fs::write(
		root.join("helper.rn"),
		r#"pub fn value(){let x=b"abc";x.clone();42}"#,
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	fs::write(
		root.join("helper.rn"),
		r#"pub fn value(){let x=b"abc";match x {b"abc"=>42,_=>x}}"#,
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	fs::write(
		root.join("helper.rn"),
		r#"pub fn value(){let x=b"abc";if false {x.push(x)};x.push(65);42}"#,
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	assert_eq!(
		fs::read(root.join("off-auto.stdout")).unwrap(),
		b"once\n42\n"
	);
	fs::write(
		root.join("helper.rn"),
		r#"pub fn value(){let s="abc";let x=s.into_bytes();let copy=x.clone();42}"#,
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	assert_eq!(
		fs::read(root.join("off-auto.stdout")).unwrap(),
		b"once\n42\n"
	);
	let debug = run(&root, &[], false, false, &["--debug-source"], "source");
	assert_eq!(debug.stdout, b"once\n42\n");
	let text = String::from_utf8(debug.stderr).unwrap();
	for file in ["main.rn", "helper.rn"] {
		let mark = format!("--- compiled source of {}", root.join(file).display());
		assert_eq!(text.matches(&mark).count(), 1, "{text}");
	}
}

#[test]
fn missing_read_and_allowance_errors_keep_the_declaring_module_location() {
	for error in ["missing", "read", "allowance"] {
		let root = scratch(error);
		fs::write(
			root.join("main.rn"),
			"mod helper;pub fn main(args){println!(\"unexpected\");helper::value()}",
		)
		.unwrap();
		fs::write(
			root.join("helper.rn"),
			"mod child;pub fn value(){child::value()}",
		)
		.unwrap();
		fs::create_dir(root.join("helper")).unwrap();
		match error {
			"read" => fs::write(root.join("helper/child.rn"), [0xff]).unwrap(),
			"allowance" => {
				fs::write(root.join("helper/child.rn"), vec![b' '; 8 * 1024 * 1024]).unwrap()
			}
			_ => {}
		}
		verify_outcome(
			&root,
			&[],
			"rnx: engine=legacy refusal=FrontendDiagnostic",
			false,
		);
		let result = run(&root, &[], false, false, &[], "diagnostic");
		assert!(result.stdout.is_empty());
		let text = String::from_utf8(result.stderr).unwrap();
		assert!(
			text.contains(&format!(
				"{}, line 1, column 1:",
				root.join("helper.rn").display()
			)),
			"{text}"
		);
		assert!(text.contains("mod child;"), "{text}");
	}
}

#[test]
fn a_runtime_failure_in_a_module_is_located_and_terminal() {
	let root = scratch("module-runtime");
	fs::write(
		root.join("main.rn"),
		"mod helper;pub fn main(args){println!(\"once\");helper::value()}",
	)
	.unwrap();
	fs::write(
		root.join("helper.rn"),
		"pub fn value(){\n  panic!(\"module failure\")\n}",
	)
	.unwrap();
	verify_outcome(&root, &[], "rnx: engine=execution ", false);
	let result = run(&root, &[], false, false, &[], "diagnostic");
	assert_eq!(result.stdout, b"once\n");
	let text = String::from_utf8(result.stderr).unwrap();
	assert!(
		text.contains(&format!(
			"{}, line 2, column 3:",
			root.join("helper.rn").display()
		)),
		"{text}"
	);
}

#[test]
#[cfg(feature = "project-sources")]
fn explicit_source_map_preserves_admission_and_argument_boundaries() {
	let root = scratch("source-map");
	fs::write(
		root.join("main.rn"),
		"pub fn main(args){let a=[];a.push(a);[a,args]}",
	)
	.unwrap();
	let map = root.join("map.json");
	fs::write(
		&map,
		serde_json::to_vec(
			&serde_json::json!({"format":1,"entry":root.join("main.rn"),"mounts":[]}),
		)
		.unwrap(),
	)
	.unwrap();
	verify(&root, &[&map], "rnx: engine=execution native-requested=");
}

#[test]
#[cfg(feature = "project-sources")]
fn explicit_source_map_loads_an_external_module_and_keeps_entry_admission() {
	let root = scratch("source-map");
	fs::write(
		root.join("main.rn"),
		"mod pkg;pub fn main(args){[pkg::value(),args]}",
	)
	.unwrap();
	let package = scratch("mapped-module");
	fs::write(package.join("mod.rn"), "pub fn value(){42}").unwrap();
	let map = root.join("map.json");
	fs::write(
		&map,
		serde_json::to_vec(
			&serde_json::json!({"format":1,"entry":root.join("main.rn"),"mounts":[{"prefix":["pkg"],"root":package}]}),
		)
		.unwrap(),
	)
	.unwrap();
	verify(&root, &[&map], "rnx: engine=execution native-requested=");

	fs::write(
		&map,
		serde_json::json!({"format":1,"entry":root.join("other.rn"),"mounts":[]}).to_string(),
	)
	.unwrap();
	let legacy = run(&root, &[&map], true, false, &[], "bad-map-legacy");
	let auto = run(
		&root,
		&[&map],
		false,
		false,
		&["--debug-engine"],
		"bad-map-auto",
	);
	assert_eq!(
		(legacy.status.code(), &legacy.stdout, &legacy.stderr),
		(auto.status.code(), &auto.stdout, &auto.stderr)
	);
	assert_eq!(auto.status.code(), Some(1));
	let text = String::from_utf8(auto.stderr).unwrap();
	assert!(
		text.contains("source map entry does not match the absolute run entry"),
		"{text}"
	);
}

#[test]
fn default_native_request_matches_on_and_off_stays_explicit_even_under_perf_environment() {
	let root = scratch("native-default");
	let input = root.join("main.rn");
	fs::write(
		&input,
		"pub fn main(args){println!(\"once\");let n=0;while n<10000{n+=1;}n}",
	)
	.unwrap();
	for environment in [false, true] {
		for (label, option, requested) in [
			("default", None, "on"),
			("on", Some("--native=on"), "on"),
			("off", Some("--native=off"), "off"),
		] {
			let mut command = Command::new("/usr/bin/timeout");
			command.args([
				"--kill-after=2s",
				"60s",
				env!("CARGO_BIN_EXE_rnx"),
				"--color=never",
				"run",
				"--debug-engine",
			]);
			if let Some(option) = option {
				command.arg(option);
			}
			command
				.arg(&input)
				.current_dir(&root)
				.stdin(Stdio::null())
				.env("RNX_CONFIG", "");
			if environment {
				command.env("PERF_BUILDID_DIR", root.join("perf"));
			} else {
				command.env_remove("PERF_BUILDID_DIR");
			}
			let out = command.output().unwrap();
			let label = format!("{label}-perf-env-{environment}");
			fs::write(root.join(format!("{label}.stdout")), &out.stdout).unwrap();
			fs::write(root.join(format!("{label}.stderr")), &out.stderr).unwrap();
			fs::write(
				root.join(format!("{label}.status")),
				format!("{:?}\n", out.status.code()),
			)
			.unwrap();
			assert_eq!(
				out.status.code(),
				Some(0),
				"{label}: {}",
				String::from_utf8_lossy(&out.stderr)
			);
			assert_eq!(out.stdout, b"once\n10000\n", "{label}");
			// This is a request report, including when the environment disables loading.
			assert_eq!(
				out.stderr,
				format!("rnx: engine=execution native-requested={requested}\n").as_bytes(),
				"{label}"
			);
		}
	}
	fs::write(root.join("RESULT.json"), b"{\"status\":\"PASS\"}\n").unwrap();
}

#[test]
fn match_receiver_runs_each_effect_once_on_its_selected_route() {
	for (route, method, caller) in [
		("execution", "m", "x.m()"),
		("execution", "capacity", "through(x)"),
		("execution", "capacity", "make().capacity()"),
		("execution", "keys", "through(x)"),
	] {
		let root = scratch("match-receiver");
		for (v, hit) in [(1, true), (2, false)] {
			let pick = format!("match {v} {{1=>S{{}}}}");
			let (helper, init) = match caller {
				// An object can reach the call too.
				"through(x)" => (
					format!("fn through(x){{x.{method}()}} fn other(){{through(#{{}})}}"),
					pick,
				),
				"make().capacity()" => (format!("fn make(){{{pick}}}"), "0".to_owned()),
				_ => (String::new(), pick),
			};
			let src = format!(
				"struct S{{}} impl S{{fn {method}(self){{println!(\"body\");7}}}}\n{helper}\npub fn main(args){{println!(\"entry\");let x={init};dbg!({caller});}}"
			);
			fs::write(root.join("main.rn"), &src).unwrap();
			for native in [false, true] {
				let output = run(&root, &[], false, native, &["--debug-engine"], "match");
				let stderr = String::from_utf8(output.stderr).unwrap();
				let selected = stderr.lines().next().unwrap();
				assert!(
					selected.starts_with(&format!("rnx: engine={route}")),
					"{stderr}"
				);
				assert_eq!(
					output.status.code(),
					Some(if hit { 0 } else { 1 }),
					"{stderr}"
				);
				assert_eq!(
					output.stdout,
					if hit {
						b"entry\nbody\n7\n".as_slice()
					} else {
						b"entry\n".as_slice()
					}
				);
				if !hit {
					let through = format!("x.{method}()");
					let called = if caller == "through(x)" {
						&through
					} else {
						caller
					};
					let (line, text) = src
						.lines()
						.enumerate()
						.find(|(_, line)| line.contains(called))
						.unwrap();
					let column = text.find(called).unwrap() + 1;
					assert!(
						stderr.contains(&format!(
							"line {}, column {column}: no method `{method}` on `std::tuple::Tuple`",
							line + 1
						)),
						"{stderr}"
					);
				}
			}
		}
		fs::remove_dir_all(root).unwrap();
	}
}

#[test]
fn range_patterns_match_through_the_file_entry() {
	let root = scratch("range-patterns");
	let source = r#"
		use std::ops::{Range, RangeInclusive, RangeFull, RangeFrom, RangeTo, RangeToInclusive};
		struct Wrapper { value }
		fn bounds(Range { start, end }) { start + end }
		fn endpoint(n) { println!("{}", n); n }
		fn produced() { 3..8 }
		pub fn main(args) {
			assert_eq!(match 2..5 { _ => 7 }, 7);
			assert_eq!(match 2..5 { r => r.start }, 2);
			let first = |Range {start,..}| start;
			assert_eq!(first(2..5), 2);
			let sum=0;
			for Range {start,..} in [2..5, 3..7] { sum+=start; }
			assert_eq!(sum, 5);
			assert_eq!(match endpoint(2)..endpoint(5) {
				Range { start: 3, .. } => 0,
				std::ops::Range { start: a, end: b } if a < b => a+b, _ => 0
			}, 7);
			assert_eq!(match 2.. { RangeFrom {start} => start, _ => 0 }, 2);
			assert_eq!(match 2.. { RangeFrom {..} => 1, _ => 0 }, 1);
			assert_eq!(match .. { RangeFull => 1, _ => 0 }, 1);
			assert_eq!(match .. { RangeFull {..} => 1, _ => 0 }, 1);
			assert_eq!(match 2..=5 { RangeInclusive {start,end} => start+end, _ => 0 }, 7);
			assert_eq!(match 2..=5 { RangeInclusive {end,..} => end, _ => 0 }, 5);
			assert_eq!(match ..5 { RangeTo {end} => end, _ => 0 }, 5);
			assert_eq!(match ..5 { RangeTo {..} => 1, _ => 0 }, 1);
			assert_eq!(match ..=5 { RangeToInclusive {end} => end, _ => 0 }, 5);
			assert_eq!(match ..=5 { RangeToInclusive {..} => 1, _ => 0 }, 1);
			assert_eq!(match 2.. { Range {..} => 0, _ => 1 }, 1);
			assert_eq!(match .. { RangeFrom {..} => 0, _ => 1 }, 1);
			assert_eq!(match 2..=5 { RangeFull => 0, _ => 1 }, 1);
			assert_eq!(match ..5 { RangeInclusive {..} => 0, _ => 1 }, 1);
			assert_eq!(match ..=5 { RangeTo {..} => 0, _ => 1 }, 1);
			assert_eq!(match 2..5 { RangeToInclusive {..} => 0, _ => 1 }, 1);
			for x in [(), 5, [1,2], #{start:1,end:2}] {
				assert_eq!(match x { Range {start,..} => start, _ => 9 }, 9);
			}
			let p = Wrapper { value: Some([(("start", 7)..5,)]) };
			assert_eq!(match p.value {
				Some([(Range { start: ("start", n), .. },)]) => n, _ => 0
			}, 7);
			let Range {start, end} = produced();
			assert_eq!(start+end, 11);
			assert_eq!(bounds(produced()), 11);
			let r=produced(); let hits=0;
			if let Range {..} = r { hits+=1; }
			if let RangeFull = r { hits+=10; }
			while let RangeFull = r { hits+=100; break; }
			while let Range {..} = r { hits+=1; break; }
			assert_eq!(hits, 2);
		}
	"#;
	fs::write(root.join("main.rn"), source).unwrap();
	for native in [false, true] {
		let output = run(&root, &[], false, native, &["--debug-engine"], "ranges");
		let stderr = String::from_utf8(output.stderr).unwrap();
		assert!(output.status.success(), "{stderr}");
		assert!(stderr.starts_with("rnx: engine=execution "), "{stderr}");
		assert_eq!(output.stdout, b"2\n5\n");
	}
	fs::remove_dir_all(root).unwrap();
}

#[test]
fn range_patterns_keep_misses_and_diagnostics_at_the_source() {
	let root = scratch("range-pattern-errors");
	let cases = [
		(
			"pub fn main(args){let f=|std::ops::Range{start,..}|start;f(1..)}",
			"std::ops::Range",
			"Panicked: pattern did not match",
			"execution",
		),
		(
			"pub fn main(args){for std::ops::Range{start,..} in [2..] {println!(\"wrong\");}}",
			"std::ops::Range",
			"Panicked: pattern did not match",
			"execution",
		),
		(
			"pub fn main(args){let std::ops::Range{start,..}=1..=2;start}",
			"std::ops::Range",
			"Panicked: pattern did not match",
			"execution",
		),
		(
			"fn f(std::ops::Range{start,..}){start} pub fn main(args){f(1..)}",
			"std::ops::Range",
			"Panicked: pattern did not match",
			"execution",
		),
		(
			"struct S{} impl S{fn m(self){println!(\"wrong\");7}} pub fn main(args){let x=match .. {std::ops::Range{..}=>S{}};x.m()}",
			"x.m()",
			"no method `m` on `std::tuple::Tuple`",
			"execution",
		),
		(
			"pub fn main(args){match 1..2 {std::ops::Range{begin,..}=>begin}}",
			"std::ops::Range",
			"Field `begin` is not a field in `::std::ops::Range`",
			"legacy refusal=FrontendDiagnostic",
		),
		(
			"pub fn main(args){match 1..2 {std::ops::Range{start}=>start}}",
			"std::ops::Range",
			"Non-exhaustive pattern for `::std::ops::Range`",
			"legacy refusal=FrontendDiagnostic",
		),
		(
			"pub fn main(args){match 1..2 {std::ops::Range(a,b)=>a}}",
			"std::ops::Range",
			"Expected type that can be used in a tuple pattern",
			"legacy refusal=FrontendDiagnostic",
		),
		(
			"pub fn main(args){match .. {std::ops::RangeFull{start,..}=>start}}",
			"std::ops::RangeFull",
			"Expected type that can be used in a struct pattern",
			"legacy refusal=FrontendDiagnostic",
		),
	];
	for (source, at, diagnostic, route) in cases {
		fs::write(root.join("main.rn"), source).unwrap();
		let column = source.find(at).unwrap() + 1;
		for native in [false, true] {
			let output = run(&root, &[], false, native, &["--debug-engine"], "error");
			let stderr = String::from_utf8(output.stderr).unwrap();
			assert_eq!(output.status.code(), Some(1), "{stderr}");
			assert!(output.stdout.is_empty());
			assert!(
				stderr.starts_with(&format!("rnx: engine={route}")),
				"{stderr}"
			);
			assert!(
				stderr.contains(&format!("line 1, column {column}: {diagnostic}")),
				"{stderr}"
			);
		}
	}
	fs::remove_dir_all(root).unwrap();
}

#[test]
fn script_method_results_select_the_actual_returning_body() {
	let root = scratch("method-results");
	let defs = r#"
		struct A; struct B; struct X; struct Y;
		impl A {
			fn new(){ A }
			fn make(self){ println!("make A"); X }
			fn iter(self){ println!("iter"); self.make() }
			fn produce(self){ X }
			fn maybe(self,n){ match n {1=>X} }
			fn recurse(self,n){ if n == 0 { X } else { self.recurse(n-1) } }
			fn left(self,n){ if n == 0 { X } else { self.right(n-1) } }
			fn right(self,n){ self.left(n) }
		}
		impl B { fn make(self){ println!("make B"); Y } fn produce(self){ A.produce() } }
		impl X { fn next(self){ println!("next X"); 3 } fn len(self){ println!("len"); 17 } fn push(self){ println!("push"); 19 } }
		impl Y { fn next(self){ println!("next Y"); 9 } }
	"#;
	for (body, route, success) in [
		(
			"dbg!((A.make().next(), B.make().next()));",
			"execution",
			true,
		),
		("dbg!(B.produce().next());", "execution", true),
		("dbg!(A::new().iter().push());", "execution", true),
		("dbg!(A.maybe(1).next());", "execution", true),
		(
			"let receiver = if args.len() == 0 { A } else { B }; dbg!(receiver.make().next());",
			"execution",
			true,
		),
		("A.make(1).next();", "execution", false),
		("dbg!(A.recurse(2).len());", "execution", true),
		("dbg!(A.left(2).len());", "execution", true),
		("dbg!(A.maybe(2).next());", "execution", false),
		("dbg!(A.maybe(2).len());", "execution", true),
	] {
		fs::write(
			root.join("main.rn"),
			format!("{defs} pub fn main(args){{{body}}}"),
		)
		.unwrap();
		verify_outcome(&root, &[], &format!("rnx: engine={route}"), success);
	}
	fs::remove_dir_all(root).unwrap();
}

#[test]
fn returning_constant_match_guard_preserves_running_programs() {
	let root = scratch("constant-match-guard");
	for (input, wildcard, expected) in [
		(0, "9", Some("7")),
		(1, "9", Some("9")),
		(0, "{1=2;9}", None),
		(1, "{1=2;9}", None),
	] {
		let source = format!(
			"const fn f(x){{match x {{0 if {{return 7;}}=>5,_=>{wildcard}}}}} const V=f({input});pub fn main(args){{println!(\"{{}}\",V);}}"
		);
		fs::write(root.join("main.rn"), source).unwrap();
		for native in [false, true] {
			let reference = run(&root, &[], true, native, &["--debug-engine"], "stock");
			assert!(reference.status.success(), "{reference:?}");
			let out = run(&root, &[], false, native, &["--debug-engine"], "auto");
			assert!(out.status.success(), "{out:?}");
			let route = String::from_utf8(out.stderr).unwrap();
			if let Some(value) = expected {
				assert!(route.starts_with("rnx: engine=execution"), "{route}");
				assert_eq!(out.stdout, format!("{value}\n").as_bytes());
			} else {
				assert!(
					route.starts_with("rnx: engine=legacy refusal=FrontendDiagnostic"),
					"{route}"
				);
				assert_eq!(out.stdout, reference.stdout);
			}
		}
	}
	fs::remove_dir_all(root).unwrap();
}

#[test]
fn const_calls_in_file_bodies_use_distinct_values_and_preserve_diagnostics() {
	let root = scratch("const-call");
	for (source, route, success) in [
		(
			r#"const fn list(n) { [n] }
			const N = 2;
			fn make() { list(N + 1) }
			pub fn main(args) { let a = make(); a.push(9); dbg!((a, make(), list(3))); }"#,
			"execution",
			true,
		),
		(
			r#"const fn bad(){if false {1=2;}7} pub fn main(args){println!("{}",bad());}"#,
			"legacy refusal=Assignment",
			false,
		),
	] {
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(&root, &[], &format!("rnx: engine={route}"), success);
	}
	fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_constant_is_refused_only_at_a_host_call_that_it_reaches() {
	let root = scratch("const-effect");
	for (constant, route, expected) in [
		(
			"if false {time::now_ms()} else {7}",
			"execution ",
			Some("7\n"),
		),
		("{let f=time::now_ms; 7}", "execution ", None),
		("if true {time::now_ms()} else {7}", "legacy refusal=", None),
		("{std::io::println(\"now\"); 7}", "legacy refusal=", None),
		(
			"{let f=std::io::dbg; f(1); 7}",
			"legacy refusal=",
			Some("1\n7\n"),
		),
	] {
		fs::write(
			root.join("main.rn"),
			format!("const A={constant}; pub fn main(_){{println!(\"{{}}\", A);}}"),
		)
		.unwrap();
		for native in [false, true] {
			let out = run(&root, &[], false, native, &["--debug-engine"], "effect");
			let text = String::from_utf8(out.stderr).unwrap();
			assert!(
				text.starts_with(&format!("rnx: engine={route}")),
				"{constant}: {text}"
			);
			if let Some(expected) = expected {
				assert_eq!(out.stdout, expected.as_bytes(), "{constant}");
			}
		}
	}
	fs::remove_dir_all(root).unwrap();
}

// The VM refuses three of these while it compiles, and prints "compiling"
// before the program starts. A `return` in an argument leaves `main`, as for
// any function. On the VM it ends the argument.
#[test]
fn a_constant_function_in_ordinary_code_is_called_when_it_is_reached() {
	let root = scratch("const-call-reached");
	for (source, expected) in [
		(
			r#"const fn add(a,b){a+b} pub fn main(args) {
				let local=42;
				println!("{}",add({return 2;},if false {local} else {3}));
			}"#,
			"2\n",
		),
		(
			r#"const fn add(a,b) {a+b} pub fn main(args) {
				let local=42;
				println!("{}",add({return 2; local},{return 3;}));
			}"#,
			"2\n",
		),
		(
			r#"const fn noisy() { std::io::println("compiling"); 7 }
			pub fn main(args) { if false { noisy(); } println!("running"); }"#,
			"running\n",
		),
		(
			r#"const fn noisy() { std::io::println("called"); 7 }
			pub fn main(args) { println!("running"); println!("{}", noisy() + noisy()); }"#,
			"running\ncalled\ncalled\n14\n",
		),
		(
			r#"const fn id(x){x} pub fn main(args){let n=true; id(false && n)}"#,
			"false\n",
		),
		(
			r#"const fn bad(n){n+1} pub fn main(args){if false {bad(9223372036854775807);} }"#,
			"",
		),
	] {
		fs::write(root.join("main.rn"), source).unwrap();
		for native in [false, true] {
			let out = run(&root, &[], false, native, &["--debug-engine"], "called");
			assert!(out.status.success(), "{source}: {out:?}");
			let text = String::from_utf8(out.stderr).unwrap();
			assert!(
				text.starts_with("rnx: engine=execution"),
				"{source}: {text}"
			);
			assert_eq!(String::from_utf8(out.stdout).unwrap(), expected, "{source}");
		}
	}
	fs::remove_dir_all(root).unwrap();
}

#[test]
fn constant_format_templates_preserve_errors_and_compile_time_output() {
	let root = scratch("const-template");
	for (source, route, success) in [
		(
			r#"const T = "{{{v:04}}}"; pub fn main(args) {
			print!(const { "{"+"}" }, 1);
			println!(T, v=2);
			assert!(true,T,v=3); assert_eq!(1,1,T,v=4); assert_ne!(1,2,T,v=5);
			if false {panic!(T,v=6);} dbg!(format!(T,v=7));
		}"#,
			"execution",
			true,
		),
		(
			r#"const T = "{}"; pub fn main(args) { println!(T); }"#,
			"legacy refusal=FrontendDiagnostic",
			false,
		),
		(
			r#"pub fn main(args){println!(const {std::io::println("compiling"); "{}"}, 7)}"#,
			"legacy refusal=FrontendDiagnostic",
			true,
		),
	] {
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(&root, &[], &format!("rnx: engine={route}"), success);
	}
	fs::remove_dir_all(root).unwrap();
}

#[test]
fn returning_constant_guards_select_the_matched_body_at_each_root() {
	let root = scratch("constant-guard-roots");
	let defs = r#"const fn text(x) {
		match x {0 if {return "early";} => {std::io::println("guard-effect"); "left"}, _ => "right"}
	}"#;
	for (items, body) in [
		("", r#"println!("{}", text(1));"#),
		("", r#"println!(text(1));"#),
		("const T=text(1);", r#"println!(T);"#),
		(
			"const T=text(1); const fn id(x){x}",
			r#"id(3); println!("{}", T);"#,
		),
	] {
		fs::write(
			root.join("main.rn"),
			format!("{defs}{items}pub fn main(args){{{body}}}"),
		)
		.unwrap();
		for native in [false, true] {
			let out = run(&root, &[], false, native, &["--debug-engine"], "guard");
			assert!(out.status.success(), "{out:?}");
			assert!(out.stderr.starts_with(b"rnx: engine=execution"), "{out:?}");
			assert_eq!(out.stdout, b"right\n");
		}
	}
	fs::remove_dir_all(root).unwrap();
}

#[test]
fn string_builder_aliases_copies_and_access_errors_in_files() {
	let root = scratch("string-builder");
	let shared = r#"
		fn append(s) { s.push_str("x"); }
		fn identity(s) { s }
		pub fn main(args) {
			let s = String::from("a"); let alias = s;
			alias.push_str("x"); let field = #{ v: s }; field.v.push_str("x");
			let v = [s]; v[0].push_str("x"); let f = || s.push_str("x"); f();
			append(s); identity(s).push_str("x"); println!("{}", s);
			let m = #{}; m[s] = 7;
			let a = s.clone(); let b = String::from(s); let c = s + "";
			let d = format!("{}",s); let e = `${s}`;
			for t in [a,b,c,d,e] { t.push_str("z"); println!("{}", t); }
			s.clear(); println!("{} {}", s.len(), m["axxxxxx"]);
		}"#;
	fs::write(root.join("main.rn"), shared).unwrap();
	verify_outcome(&root, &[], "rnx: engine=execution", true);
	for body in [
		r#"let s="ab";let it=s.chars();s.push_str(s);it.next()"#,
		r#"let s="ab";let it=s.chars();s.clear();it.next()"#,
		r#"let s="ab";let it=s.chars();s.reserve_exact(8);it.next()"#,
		r#""a".push("x")"#,
		r#""a".push_str('x')"#,
		r#""a".push_str(3)"#,
		r#"String::with_capacity(-1)"#,
		r#"String::with_capacity(1.5)"#,
		r#"fail(3)"#,
		r#"fail([])"#,
		r#"fail(())"#,
	] {
		let source = format!("fn fail(x){{x.push_str(\"z\")}} pub fn main(args){{{body}}}");
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(&root, &[], "rnx: engine=execution", false);
	}
	fs::remove_dir_all(root).unwrap();
}

#[test]
fn qualified_vec_operations_use_the_installed_vec_provider() {
	for (name, source, expected) in [
		(
			"remove",
			"let v=[10,20]; let r=Vec::remove(v,1); println!(\"{:?}/{:?}\",r,v)",
			"20/[10]\n",
		),
		(
			"insert",
			"let v=[10,20]; let r=Vec::insert(v,0,9); println!(\"{:?}/{:?}\",r,v)",
			"()/[9, 10, 20]\n",
		),
		(
			"token",
			"let f=Vec::insert; println!(\"{}\",std::is_readable(f))",
			"true\n",
		),
	] {
		let root = scratch(name);
		fs::write(
			root.join("main.rn"),
			format!("pub fn main(args){{{source}}}"),
		)
		.unwrap();
		verify(&root, &[], "rnx: engine=execution");
		assert_eq!(
			fs::read_to_string(root.join("off-auto.stdout")).unwrap(),
			expected
		);
	}
}

#[test]
fn rejected_host_string_returns_the_host_error_before_any_write() {
	let root = scratch("host-string");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(args){
		let r = fs::write("never", 1..=3);
		let w = web::text(200, 1..=3);
		println!("{:?}/{:?}",r,w)
	}"#,
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=execution");
	assert_eq!(
		fs::read_to_string(root.join("off-auto.stdout")).unwrap(),
		"Err(\"cannot write never: data must be String or Bytes\")/Err(\"web: expected String or Bytes\")\n"
	);
	assert!(!root.join("never").exists());
}

#[test]
fn qualified_clone_and_reduction_follow_the_selected_handler() {
	const SUM: &str = "std::object::Iter::sum::<i64>";
	const PRODUCT: &str = "std::object::Iter::product::<u64>";
	const FLOAT_SUM: &str = "std::object::Iter::sum::<f64>";
	const ARG: &str = "{dbg!(7); it}";

	fn compare(
		name: &str,
		path: &str,
		setup: &str,
		args: &str,
		after: &str,
		success: bool,
		route: &str,
	) {
		for stored in [false, true] {
			let root = scratch(name);
			let (binding, callee) = if stored {
				(format!("let f={path};"), "f")
			} else {
				(String::new(), path)
			};
			let source = format!(
				"pub fn main(args){{\n{setup}\n{binding}\nlet v={callee}({args});\n{after}\n}}"
			);
			fs::write(root.join("main.rn"), source).unwrap();
			verify_outcome(&root, &[], route, success);
		}
	}
	const DIRECT: &str = "rnx: engine=execution";
	for (name, path, receiver, tag) in [
		("signed", "i64::clone", "1u64", "i64"),
		("unsigned", "u64::clone", "3", "u64"),
		("mixed", SUM, "[2,3u64].iter()", "i64"),
		(
			"float",
			"std::object::Iter::product::<f64>",
			"[1.25,2.0].iter()",
			"f64",
		),
		("empty-sum", FLOAT_SUM, "[].iter()", "f64"),
		("empty-product", PRODUCT, "[].iter()", "u64"),
		(
			"same-owner",
			"std::slice::Iter::sum::<i64>",
			"[2,3].iter()",
			"i64",
		),
		(
			"same-cross",
			"std::slice::Iter::sum::<i64>",
			"[2u64,3u64].iter()",
			"i64",
		),
		(
			"same-empty",
			"std::slice::Iter::sum::<f64>",
			"[].iter()",
			"f64",
		),
		(
			"mixed-reverse",
			"std::slice::Iter::product::<u64>",
			"[2,3u64].iter()",
			"u64",
		),
	] {
		compare(
			name,
			path,
			"",
			&format!("{{dbg!(7); {receiver}}}"),
			&format!("dbg!(v); dbg!(v is {tag});"),
			true,
			DIRECT,
		);
	}
	for (name, path, receiver) in [
		("negative", "u64::clone", "-1"),
		("too-large", "i64::clone", "18446744073709551615u64"),
		("float-int", FLOAT_SUM, "[1].iter()"),
		("plain-bad", SUM, "[1,\"bad\",3].iter()"),
		("plain-over", SUM, "[9223372036854775807,1,99].iter()"),
		("no-next", SUM, "[1,2]"),
		("nominal-vector", "Vec::len", "true"),
		("nominal-float", "f64::clone", "1"),
	] {
		compare(
			name,
			path,
			"",
			&format!("{{dbg!(7); {receiver}}}"),
			"dbg!(v);",
			false,
			DIRECT,
		);
	}
	compare(
		"wrong-arity",
		SUM,
		"",
		"{dbg!(7); [1].iter()}, {dbg!(8); false}",
		"dbg!(v);",
		false,
		DIRECT,
	);
	compare(
		"dropped",
		SUM,
		"let it=[1].iter(); std::mem::drop(it);",
		ARG,
		"dbg!(v);",
		false,
		DIRECT,
	);
	compare(
		"partial",
		SUM,
		"let it=[1,2,3].iter(); dbg!(it.next());",
		ARG,
		"dbg!(v);",
		true,
		DIRECT,
	);
	compare(
		"spent",
		"std::object::Iter::product::<i64>",
		"let it=[1].iter(); dbg!(it.next());",
		ARG,
		"dbg!(v);",
		true,
		DIRECT,
	);
	compare(
		"alias-after",
		SUM,
		"let it=[1,2].iter(); let alias=it;",
		ARG,
		"dbg!(v); dbg!(alias.next());",
		true,
		DIRECT,
	);

	// The output of a mapped cursor in a local makes the last item consumed
	// before the error observable from the CLI.
	for (name, path, items) in [
		("bad-item", SUM, "[1,\"bad\",3]"),
		("overflow", SUM, "[9223372036854775807,1,99]"),
		("bad-first", PRODUCT, "[-1,2]"),
	] {
		let setup = format!("let it={items}.iter().map(|x| {{dbg!(x); x}});");
		compare(name, path, &setup, ARG, "dbg!(v);", false, DIRECT);
	}
}

#[test]
fn file_byte_clone_returns_through_named_calls_only() {
	let root = scratch("file-byte-clone");
	let entry = root.join("main.rn");
	fs::write(
		&entry,
		r#"fn leaf(){let x=b"\x00\xff\"\\";x.clone()}
	fn relay(){leaf()} pub fn main(args){println!("once");relay()}"#,
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	assert_eq!(
		fs::read(root.join("off-auto.stdout")).unwrap(),
		b"once\nb\"\\x00\\xff\\\"\\\\\"\n"
	);
	fs::write(
		&entry,
		r#"fn leaf(){let x=b"ab";x.clone()} fn relay(){leaf()}
	pub fn main(args){println!("once");relay().len()}"#,
	)
	.unwrap();
	verify(&root, &[], "rnx: engine=execution ");
	assert_eq!(
		fs::read(root.join("off-auto.stdout")).unwrap(),
		b"once\n2\n"
	);
}

#[test]
fn file_generator_drives_a_direct_loop_or_local_next() {
	let root = scratch("direct-generator");
	let entry = root.join("main.rn");
	for (body, route, expected) in [
		(
			"let sum=0; for x in g() {sum+=x;} sum",
			"rnx: engine=execution ",
			"once\n3\n",
		),
		(
			"let gen=g(); gen.next().unwrap()",
			"rnx: engine=execution ",
			"once\n1\n",
		),
		(
			"let gen=g(); for x in gen { return x; } 0",
			"rnx: engine=execution ",
			"once\n1\n",
		),
		(
			"let v=g(); let s=0; while let Some(x)=v.next(){s+=x;} s",
			"rnx: engine=execution ",
			"once\n3\n",
		),
		(
			"let v=g(); let alias=v; alias.next().unwrap()",
			"rnx: engine=execution ",
			"once\n1\n",
		),
		(
			"let v=g(); let f=||v.next(); f().unwrap()",
			"rnx: engine=execution ",
			"once\n1\n",
		),
		(
			"let v=g(); [v][0].next().unwrap()",
			"rnx: engine=execution ",
			"once\n1\n",
		),
		("take(g())", "rnx: engine=execution ", "once\n1\n"),
		(
			"make().next().unwrap()",
			"rnx: engine=execution ",
			"once\n1\n",
		),
		(
			"g().iter().collect::<Vec>().len()",
			"rnx: engine=execution ",
			"once\n2\n",
		),
		(
			"if let std::ops::generator::GeneratorState::Yielded(x)=g().resume(()) {x} else {0}",
			"rnx: engine=execution ",
			"once\n1\n",
		),
		(
			"let c=|| {yield 4;}; for x in c(){return x;} 0",
			"rnx: engine=execution ",
			"once\n4\n",
		),
		(
			"for x in g(){for y in g(){return x+y;}} 0",
			"rnx: engine=execution ",
			"once\n2\n",
		),
	] {
		let helper = match body {
			"take(g())" => "fn take(gen) { gen.next().unwrap() }",
			"make().next().unwrap()" => "fn make() { let gen=g(); gen }",
			_ => "",
		};
		fs::write(
			&entry,
			format!(
				"fn g(){{yield 1;yield 2;}} {helper} pub fn main(args){{println!(\"once\"); {body} }}"
			),
		)
		.unwrap();
		verify(&root, &[], route);
		assert_eq!(
			fs::read(root.join("off-auto.stdout")).unwrap(),
			expected.as_bytes()
		);
	}
}

#[test]
fn file_generator_calls_a_local_closure_across_yields() {
	let root = scratch("generator-closure");
	for (producer, route, output) in [
		(
			"let give=||n+1; yield give(); yield give(); yield give();",
			"rnx: engine=execution ",
			"once\n3\n",
		),
		(
			"let give=||1; yield give();",
			"rnx: engine=execution ",
			"once\n1\n",
		),
		("yield incoming();", "rnx: engine=execution ", "once\n1\n"),
		(
			"let give=||drive(n); yield give();",
			"rnx: engine=execution ",
			"once\n1\n",
		),
	] {
		let src = format!(
			"fn plain(){{1}} fn gen(incoming,n){{{producer}}} fn drive(n){{if n<0 {{for x in gen(plain,0){{return x;}}}} 1}} pub fn main(args){{println!(\"once\");let sum=0;for x in gen(plain,0){{sum+=x;}} sum}}"
		);
		fs::write(root.join("main.rn"), src).unwrap();
		verify(&root, &[], route);
		assert_eq!(
			fs::read(root.join("off-auto.stdout")).unwrap(),
			output.as_bytes()
		);
	}
}

/// `next` sends nothing: the body reads `()`, where the other engine has a value
/// that prints as `<empty>`.
#[test]
fn a_generator_reads_unit_after_next() {
	let root = scratch("generator-feedback");
	for consumer in [
		"for x in g(){dbg!(x);}",
		"let v=g();dbg!(v.next().unwrap());dbg!(v.next().unwrap());",
	] {
		fs::write(
			root.join("main.rn"),
			format!(
				"fn g(){{let sent=yield 1;yield sent;}} pub fn main(args){{println!(\"once\");{consumer}}}"
			),
		)
		.unwrap();
		for native in [false, true] {
			for (oracle, expected) in [(true, "once\n1\n<empty>\n"), (false, "once\n1\n()\n")] {
				let options: &[&str] = if oracle { &[] } else { &["--debug-engine"] };
				let label = format!("{native}-{oracle}");
				let output = run(&root, &[], oracle, native, options, &label);
				assert!(output.status.success());
				assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
				let text = String::from_utf8(output.stderr).unwrap();
				assert_eq!(
					text.starts_with("rnx: engine=execution "),
					!oracle,
					"{text}"
				);
			}
		}
	}
}

#[test]
fn resume_state_and_consuming_collect_match_stock() {
	let root = scratch("generator-resume");
	let entry = root.join("main.rn");
	let state = "use std::ops::generator::GeneratorState;";
	let g = "fn g(){yield 1;yield 2;9}";
	let effect = "fn input(){println!(\"input\");77}";
	for (producer, body, route, expected, success) in [
		(
			"fn g(){let a=yield 1;yield a;9}",
			"let v=g(); if let GeneratorState::Complete(x)=v.resume(input()) {dbg!(x);} else {println!(\"miss\");} match v.resume(4){GeneratorState::Complete(x)=>dbg!(x),GeneratorState::Yielded(x)=>dbg!(x)}; if let GeneratorState::Complete(x)=v.resume(()){dbg!(x);}",
			"execution",
			"once\ninput\nmiss\n4\n9\n",
			true,
		),
		(
			g,
			"let v=g();dbg!(v.next());if let GeneratorState::Yielded(x)=v.resume(4){dbg!(x);} dbg!(v.next());",
			"execution",
			"once\nSome(1)\n2\nNone\n",
			true,
		),
		(
			g,
			"let v=g();v.next();v.next();v.next();if let GeneratorState::Complete(x)=v.resume(input()){dbg!(x);}",
			"execution",
			"once\ninput\n",
			false,
		),
		(
			g,
			"let v=g();v.next();dbg!(v.iter().collect::<Vec>());v.next()",
			"execution",
			"once\n[2]\n",
			false,
		),
		(
			g,
			"dbg!(g().iter().collect::<Vec>());",
			"execution",
			"once\n[1, 2]\n",
			true,
		),
		(
			g,
			"let v=g();let state=v.resume(());dbg!(state);",
			"execution",
			"once\nYielded(1)\n",
			true,
		),
		(
			g,
			"let v=g();dbg!(v.resume(()));",
			"execution",
			"once\nYielded(1)\n",
			true,
		),
		(
			g,
			"let v=g();enum User{Yielded(field)} if let User::Yielded(x)=v.resume(()) {dbg!(x);}",
			"execution",
			"once\n",
			true,
		),
		(
			g,
			"let v=g();dbg!(v.iter().skip(1).collect::<Vec>());",
			"execution",
			"once\n[2]\n",
			true,
		),
	] {
		fs::write(
			&entry,
			format!("{state} {producer} {effect} pub fn main(args){{println!(\"once\");{body}}}"),
		)
		.unwrap();
		verify_outcome(&root, &[], &format!("rnx: engine={route}"), success);
		assert_eq!(
			fs::read(root.join("off-auto.stdout")).unwrap(),
			expected.as_bytes(),
			"{body}"
		);
	}
}

/// Keep the selection line separate from the user-visible diagnostic.
fn conditional_number_route(
	root: &Path,
	native: bool,
	budget: &str,
	refusal: Option<&str>,
	output: &Output,
) {
	let mode = if native { "on" } else { "off" };
	let selected = match refusal {
		None => format!("rnx: engine=execution native-requested={mode}\n"),
		Some(reason) => format!("rnx: engine=legacy refusal={reason}\n"),
	};
	let debug = run(
		root,
		&[],
		false,
		native,
		&["--debug-engine", "--budget", budget],
		&format!("{mode}-{budget}-route"),
	);
	assert_eq!(debug.status, output.status);
	assert_eq!(debug.stdout, output.stdout);
	assert_eq!(
		debug.stderr,
		[selected.as_bytes(), &output.stderr].concat(),
		"{}",
		root.display()
	);
}

#[test]
fn conditional_number_methods_match_the_file_oracle() {
	let check = |name: &str, source: &str, refusal: Option<&str>, expected: Option<&str>| {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		let budget = "2000000";
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(
				reference.status.code(),
				Some(if expected.is_some() { 0 } else { 1 }),
				"{name}: {reference:?}"
			);
			if let Some(stdout) = expected {
				assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
			} else {
				let column = if name == "operand" { 40 } else { 16 };
				assert!(
					String::from_utf8_lossy(&reference.stderr)
						.contains(&format!("line 1, column {column}:")),
					"{name}: {reference:?}"
				);
			}
			assert_eq!(actual.status, reference.status, "{name}");
			assert_eq!(actual.stdout, reference.stdout, "{name}");
			assert_eq!(actual.stderr, reference.stderr, "{name}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};
	check(
		"signed-max-true",
		"pub fn main(_){(if true{1}else{2}).max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"signed-max-false",
		"pub fn main(_){(if false{1}else{2}).max(1)}",
		None,
		Some("2\n"),
	);
	check(
		"signed-min-true",
		"pub fn main(_){(if true{1}else{2}).min(2)}",
		None,
		Some("1\n"),
	);
	check(
		"signed-min-false",
		"pub fn main(_){(if false{1}else{2}).min(2)}",
		None,
		Some("2\n"),
	);
	check(
		"unsigned-max-true",
		"pub fn main(_){(if true{1u64}else{2u64}).max(1u64)}",
		None,
		Some("1\n"),
	);
	check(
		"unsigned-max-false",
		"pub fn main(_){(if false{1u64}else{2u64}).max(1u64)}",
		None,
		Some("2\n"),
	);
	check(
		"unsigned-min-true",
		"pub fn main(_){(if true{1u64}else{2u64}).min(2u64)}",
		None,
		Some("1\n"),
	);
	check(
		"unsigned-min-false",
		"pub fn main(_){(if false{1u64}else{2u64}).min(2u64)}",
		None,
		Some("2\n"),
	);
	check(
		"float-max-true",
		"pub fn main(_){(if true{1.0}else{2.0}).max(1.0)}",
		None,
		Some("1.0\n"),
	);
	check(
		"float-max-false",
		"pub fn main(_){(if false{1.0}else{2.0}).max(1.0)}",
		None,
		Some("2.0\n"),
	);
	check(
		"float-min-true",
		"pub fn main(_){(if true{1.0}else{2.0}).min(2.0)}",
		None,
		Some("1.0\n"),
	);
	check(
		"float-min-false",
		"pub fn main(_){(if false{1.0}else{2.0}).min(2.0)}",
		None,
		Some("2.0\n"),
	);
	check(
		"float-partial_cmp-true",
		"pub fn main(_){(if true{1.0}else{2.0}).partial_cmp(2.0)==Some(std::cmp::Ordering::Less)}",
		None,
		Some("true\n"),
	);
	check(
		"float-partial_cmp-false",
		"pub fn main(_){(if false{1.0}else{2.0}).partial_cmp(2.0)==Some(std::cmp::Ordering::Equal)}",
		None,
		Some("true\n"),
	);
	check(
		"else-if",
		"pub fn main(_){(if false{1}else if true{2}else{3}).max(1)}",
		None,
		Some("2\n"),
	);
	check(
		"else-fallback",
		"pub fn main(_){(if false{1}else if false{2}else{3}).max(1)}",
		None,
		Some("3\n"),
	);
	check(
		"groups",
		"pub fn main(_){(((if true{((2))}else{(3)}))).max(1)}",
		None,
		Some("2\n"),
	);
	check(
		"byte",
		"pub fn main(_){(if true{b'A'}else{2u64}).max(1u64)}",
		None,
		Some("65\n"),
	);
	check(
		"suffix",
		"pub fn main(_){(if false{1u8}else{2u64}).min(3u64)}",
		None,
		Some("2\n"),
	);
	check(
		"effects",
		r#"pub fn main(_){(if {println!("g");false}{println!("a");1}else{println!("b");2}).max({println!("r");3})}"#,
		None,
		Some("g\nb\nr\n3\n"),
	);
	check(
		"skip-panic",
		r#"pub fn main(_){(if false{panic!("no");1}else{2}).max(1)}"#,
		None,
		Some("2\n"),
	);
	check(
		"unused",
		"fn f(){(if true{1}else{2}).max(1)} pub fn main(_){7}",
		None,
		Some("7\n"),
	);
	check(
		"bad-argument",
		"pub fn main(_){(if true{1}else{2}).max(3.0)}",
		None,
		None,
	);
	check(
		"sqrt",
		"struct P{x} impl P{fn sqrt(self){self.x}} pub fn main(_){(if true{4.0}else{P{x:4.0}}).sqrt()}",
		None,
		Some("2.0\n"),
	);

	// These receivers retain their original refusal.
	check(
		"mixed",
		"pub fn main(_){(if true{1}else{2.0}).max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"mixed-dead",
		"pub fn main(_){(if true{1}else if false{2u64}else{3}).max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"string",
		r#"pub fn main(_){(if true{1u64}else{b"A"}).max(1u64)}"#,
		None,
		Some("1\n"),
	);
	check("no-else", "pub fn main(_){(if true{1}).max(1)}", None, None);
	check(
		"no-tail",
		"pub fn main(_){(if true{1}else{2;}).max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"pattern",
		"pub fn main(_){(if let Some(x)=Some(1){1}else{2}).max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"pattern-late",
		"pub fn main(_){(if true{1}else if let Some(x)=Some(1){2}else{3}).max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"label",
		"pub fn main(_){(if true{'a: {break 'a 1;2}}else{2}).max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"block",
		"pub fn main(_){(if true{{1}}else{2}).max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"arithmetic",
		"pub fn main(_){(if true{1+1}else{2}).max(1)}",
		None,
		Some("2\n"),
	);
	check(
		"variable",
		"pub fn main(_){let n=1;(if true{n}else{2}).max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"nested",
		"pub fn main(_){(if true{if true{1}else{2}}else{3}).max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"unsupported",
		"pub fn main(_){(if true{1}else{2}).partial_cmp(2)}",
		None,
		Some("Some(<::std::cmp::Ordering>)\n"),
	);
	check(
		"held",
		"pub fn main(_){let n=if true{1}else{2};n.max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"mutated",
		"pub fn main(_){let n=1;n=if true{1}else{2};n.max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"unknown",
		"fn f(x){x.max(1)} pub fn main(_){f(1)}",
		None,
		Some("1\n"),
	);
	check(
		"generic",
		"pub fn main(_){(if true{1}else{2}).max::<i64>(1)}",
		None,
		None,
	);
	check(
		"arity",
		"pub fn main(_){(if true{1}else{2}).max()}",
		None,
		None,
	);
	check(
		"shadow",
		"struct P{x}impl P{fn max(self,v){self.x+v}} pub fn main(_){(if true{1}else{2}).max(1)}",
		None,
		Some("1\n"),
	);
	check(
		"shadow-instance",
		"struct P{x}impl P{fn max(self,v){self.x+v}} pub fn main(_){(if false{1}else{P{x:5}}).max(1)}",
		None,
		Some("6\n"),
	);

	// Previously masked errors keep the same visible outcome.
	check(
		"operand",
		"pub fn main(_){(if true{1}else{2}).max(1.max())}",
		None,
		None,
	);
	check(
		"dead-operand",
		r#"pub fn main(_){(if true{1}else{let _=std::collections::HashMap::new();2}).max(1)}"#,
		None,
		Some("1\n"),
	);
	check(
		"unused-operand",
		"fn f(){(if true{1}else{2}).max(1.max())} pub fn main(_){7}",
		None,
		Some("7\n"),
	);

	for (name, tail, refusal) in [
		("walk-63", "(1)", None),
		("walk-64", "((1))", None),
		("walk-65", "(((1)))", None),
	] {
		let middle = "else if false{1}".repeat(28);
		let source = format!("pub fn main(_){{(if true{{{tail}}}{middle}else{{1}}).max(1)}}");
		check(name, &source, refusal, Some("1\n"));
	}
}

#[test]
fn conditional_number_work_preserves_ordered_effect_prefixes() {
	let root = scratch("conditional-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){let i=0;while i<20{let x=(if i<10{1}else{2}).max(1);println!("{}",i);i+=x;}42}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 80, 200, 2000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n12\n14\n16\n18\n42\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn indexed_number_methods_match_the_file_oracle() {
	let check = |name: &str, source: &str, refusal: Option<&str>, expected: Result<&str, usize>| {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		let budget = "2000000";
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(
				reference.status.code(),
				Some(if expected.is_ok() { 0 } else { 1 }),
				"{name}: {reference:?}"
			);
			match expected {
				Ok(stdout) => assert_eq!(reference.stdout, stdout.as_bytes(), "{name}"),
				Err(column) => {
					assert!(reference.stdout.is_empty(), "{name}");
					assert!(
						String::from_utf8_lossy(&reference.stderr)
							.contains(&format!("line 1, column {column}:")),
						"{name}: {reference:?}"
					);
				}
			}
			assert_eq!(actual.status, reference.status, "{name}");
			assert_eq!(actual.stdout, reference.stdout, "{name}");
			assert_eq!(actual.stderr, reference.stderr, "{name}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};
	check(
		"signed-min",
		"pub fn main(_){let v=[1,2];v[1].min(1)}",
		None,
		Ok("1\n"),
	);
	check(
		"signed-max",
		"pub fn main(_){let v=[1,2];v[1].max(1)}",
		None,
		Ok("2\n"),
	);
	check(
		"unsigned-min",
		"pub fn main(_){let v=[1u64,2u64];v[1].min(1u64)}",
		None,
		Ok("1\n"),
	);
	check(
		"unsigned-max",
		"pub fn main(_){let v=[1u64,2u64];v[1].max(1u64)}",
		None,
		Ok("2\n"),
	);
	check(
		"float-min",
		"pub fn main(_){let v=[1.0,2.0];v[1].min(1.0)}",
		None,
		Ok("1.0\n"),
	);
	check(
		"float-max",
		"pub fn main(_){let v=[1.0,2.0];v[1].max(1.0)}",
		None,
		Ok("2.0\n"),
	);
	check(
		"indexed",
		"pub fn main(_){let v=[1.0];v[0].partial_cmp(2.0)}",
		None,
		Ok("Some(<::std::cmp::Ordering>)\n"),
	);
	check(
		"less",
		"pub fn main(_){let v=[1.0];v[0].partial_cmp(2.0)==Some(std::cmp::Ordering::Less)}",
		None,
		Ok("true\n"),
	);
	check(
		"nan",
		"pub fn main(_){let v=[f64::NAN];v[0].partial_cmp(0.0)==None}",
		None,
		Ok("true\n"),
	);
	check(
		"group",
		"pub fn main(_){let v=[2];((v[0])).min(1)}",
		None,
		Ok("1\n"),
	);
	check(
		"write",
		"pub fn main(_){let v=[2];let i=0;v[i]=3;v[0u64]+=2;v[i].max(1)}",
		None,
		Ok("5\n"),
	);
	check(
		"compound",
		"pub fn main(_){let v=[10u64];v[0]-=2u64;v[0]*=3u64;v[0]/=2u64;v[0]%=5u64;v[0].min(3u64)}",
		None,
		Ok("2\n"),
	);
	check(
		"locals",
		"pub fn main(_){let a=2;let i=0u64;let v=[a,a+1];a+=2;i+=1u64;v[i]=a;v[i].max(1)}",
		None,
		Ok("4\n"),
	);
	check(
		"byte",
		"pub fn main(_){let v=[1u8,b'A'];v[1u64].max(7u64)}",
		None,
		Ok("65\n"),
	);
	check(
		"twice",
		"pub fn main(_){let v=[1,5];v[1].min(4)+v[0].max(2)}",
		None,
		Ok("6\n"),
	);
	check(
		"separate",
		"pub fn main(_){let v=[1];{let v=[2.0];v.push(3.0);}v[0].max(2)}",
		None,
		Ok("2\n"),
	);
	check(
		"effects",
		r#"pub fn main(_){let v=[2];v[{println!("i");0}].max({println!("a");3})}"#,
		None,
		Ok("i\na\n3\n"),
	);
	check(
		"mutation-order",
		"pub fn main(_){let v=[1];let r=v[{v[0]=2;0}].max({v[0]=4;0});(r,v[0])}",
		None,
		Ok("(2, 4)\n"),
	);
	check(
		"bad-argument",
		"pub fn main(_){let v=[1];v[0].max(3.0)}",
		None,
		Err(26),
	);
	check(
		"past",
		r#"pub fn main(_){let v=[1];v[1].max({println!("skip");0})}"#,
		None,
		Err(26),
	);
	check(
		"negative",
		"pub fn main(_){let v=[1];v[-1].min(0)}",
		None,
		Err(26),
	);
	check(
		"unsigned-past",
		"pub fn main(_){let v=[1];v[18446744073709551615u64].min(0)}",
		None,
		Err(26),
	);
	check(
		"bad-write",
		"pub fn main(_){let v=[1];v[2]=3;v[0].max(2)}",
		None,
		Err(26),
	);
	check(
		"bad-compound",
		"pub fn main(_){let v=[1];v[-1]+=3;v[0].max(2)}",
		None,
		Err(26),
	);
	check(
		"unused",
		"fn f(){let v=[1];v[0].max(2)} pub fn main(_){7}",
		None,
		Ok("7\n"),
	);
	check(
		"control",
		"pub fn main(_){(if true{1}else{2}).max(1)}",
		None,
		Ok("1\n"),
	);

	// Preserve the first refusal even for later writes and unreachable uses.
	check(
		"mixed",
		"pub fn main(_){let v=[1,2.0];v[0].max(0)}",
		None,
		Ok("1\n"),
	);
	check(
		"empty",
		"pub fn main(_){let v=[];v[0].max(1)}",
		None,
		Err(25),
	);
	check(
		"changed",
		"pub fn main(_){let v=[1];v[0]=3.0;v[0].max(2.0)}",
		None,
		Ok("3.0\n"),
	);
	check(
		"late-write",
		"pub fn main(_){let v=[1];let x=v[0].max(2);v[0]=3.0;x}",
		None,
		Ok("2\n"),
	);
	check(
		"bad-op",
		"pub fn main(_){let v=[1];v[0]|=2;v[0].max(2)}",
		None,
		Ok("3\n"),
	);
	check(
		"other-kind",
		"pub fn main(_){let v=[1];v[0]+=2u64;v[0].max(2)}",
		None,
		Ok("3\n"),
	);
	check(
		"group-assignment",
		r#"pub fn main(_){let v=[1];let x=v[0].max(2);(v[0])="bad";x}"#,
		Some("Assignment"),
		Err(44),
	);
	check(
		"group-compound",
		"pub fn main(_){let v=[1];let x=v[0].max(2);(v[0])+=2.0;x}",
		Some("Assignment"),
		Err(44),
	);
	check(
		"group-target",
		"pub fn main(_){let v=[1];(v)[0].max(2)}",
		None,
		Ok("2\n"),
	);
	check(
		"group-init",
		"pub fn main(_){let v=([1]);v[0].max(2)}",
		None,
		Ok("2\n"),
	);
	check(
		"rebind",
		"pub fn main(_){let v=[1];v=[3];v[0].max(2)}",
		None,
		Ok("3\n"),
	);
	check(
		"passed",
		"fn f(x){x[0]=1.0;} pub fn main(_){let v=[1];f(v);v[0].max(2.0)}",
		None,
		Ok("2.0\n"),
	);
	check(
		"push",
		"pub fn main(_){let v=[1];v.push(2);v[1].max(1)}",
		None,
		Ok("2\n"),
	);
	check(
		"alias",
		"pub fn main(_){let v=[1];let w=v;w[0]=3.0;v[0].max(2.0)}",
		None,
		Ok("3.0\n"),
	);
	check(
		"callee",
		"pub fn main(_){let v=[1];let x=v[0].max(2);if false{v();}x}",
		None,
		Ok("2\n"),
	);
	check(
		"capture",
		"pub fn main(_){let v=[1];let f=||{v[0]=3.0;};f();v[0].max(2.0)}",
		None,
		Ok("3.0\n"),
	);
	check(
		"read-capture",
		"pub fn main(_){let v=[1];let x=v[0].max(2);let f=||v[0];x+f()}",
		None,
		Ok("3\n"),
	);
	check(
		"async",
		"pub fn main(_){let v=[1];let x=v[0].max(2);let f=async{v[0]};x}",
		None,
		Ok("2\n"),
	);
	check(
		"range",
		"pub fn main(_){let v=[1];v[..].max([2])}",
		None,
		Ok("[2]\n"),
	);
	check(
		"range-before",
		"pub fn main(_){let v=[1];let w=v[..];w[0]=0;v[0].max(2)}",
		None,
		Ok("2\n"),
	);
	check(
		"pattern",
		"pub fn main(_){let v=[1];let [a]=v;v[0].max(a)}",
		None,
		Ok("1\n"),
	);
	check(
		"template",
		r#"pub fn main(_){let v=[1];println!("{:?}",v);v[0].max(2)}"#,
		None,
		Ok("[1]\n2\n"),
	);
	check(
		"loop",
		r#"pub fn main(_){let v=[1];for n in v{println!("{}",n);}v[0].max(2)}"#,
		None,
		Ok("1\n2\n"),
	);
	check(
		"field",
		"pub fn main(_){let v=[1];v.0=2.0;v[0].max(1.0)}",
		None,
		Ok("2.0\n"),
	);
	check(
		"object-use",
		"pub fn main(_){let v=[1];let w=#{v};w.v[0]=3.0;v[0].max(1.0)}",
		None,
		Ok("3.0\n"),
	);
	check(
		"index-unknown",
		"pub fn main(_){let v=[1];v[if true{0}else{1}].max(2)}",
		None,
		Ok("2\n"),
	);
	check(
		"key-change",
		"pub fn main(_){let v=[1];let i=0;i=0u64;v[i].max(2)}",
		None,
		Ok("2\n"),
	);
	check(
		"key-write",
		"pub fn main(_){let v=[1];v[if true{0}else{1}]=2;v[0].max(1)}",
		None,
		Ok("2\n"),
	);
	check(
		"key-read",
		"pub fn main(_){let v=[1];let a=v[if true{0}else{1}];v[0].max(a)}",
		None,
		Ok("1\n"),
	);
	check(
		"float-key",
		"pub fn main(_){let v=[1];v[0.0].max(1)}",
		None,
		Err(26),
	);
	check(
		"shadow",
		"pub fn main(_){let v=[1];let v=[1,2.0];v[0].max(2)}",
		None,
		Ok("2\n"),
	);
	check(
		"parameter",
		"fn f(v){v[0].max(2)} pub fn main(_){f([1])}",
		None,
		Ok("2\n"),
	);
	check(
		"nested",
		"pub fn main(_){let v=[[1]];v[0][0].max(2)}",
		None,
		Ok("2\n"),
	);
	check(
		"tuple",
		"pub fn main(_){let v=(1,2);v[0].max(3)}",
		None,
		Ok("3\n"),
	);
	check(
		"object",
		r#"pub fn main(_){let v=#{a:1};v["a"].max(2)}"#,
		None,
		Ok("2\n"),
	);
	check(
		"constructed",
		"pub fn main(_){let v=Vec::new();v.push(1);v[0].max(2)}",
		None,
		Ok("2\n"),
	);
	check(
		"held",
		"pub fn main(_){let v=[1];let a=v[0];a.max(2)}",
		None,
		Ok("2\n"),
	);
	check(
		"chain",
		"pub fn main(_){let v=[1];v[0].max(2).min(1)}",
		None,
		Ok("1\n"),
	);
	check(
		"unsupported",
		"pub fn main(_){let v=[1];v[0].partial_cmp(2)}",
		None,
		Ok("Some(<::std::cmp::Ordering>)\n"),
	);
	check(
		"generic",
		"pub fn main(_){let v=[1];v[0].max::<i64>(1)}",
		None,
		Err(26),
	);
	check(
		"arity",
		"pub fn main(_){let v=[1];v[0].max()}",
		None,
		Err(26),
	);
	check(
		"script",
		"struct P{x}impl P{fn max(self,v){self.x+v}} pub fn main(_){let v=[1];v[0].max(2)}",
		None,
		Ok("2\n"),
	);

	// Admitting the outer method exposes the first error in an operand.
	check(
		"operand",
		"pub fn main(_){let v=[1];v[0].max(1.max())}",
		None,
		Err(35),
	);
	check(
		"unused-operand",
		"fn f(){let v=[1];v[0].max(1.max())} pub fn main(_){7}",
		None,
		Ok("7\n"),
	);
	check(
		"index-body",
		r#"pub fn main(_){let v=[1];v[{if false{let _=std::collections::HashMap::new();}0}].max(2)}"#,
		None,
		Ok("2\n"),
	);

	// A chain of names that is longer than the proof follows runs as well.
	for count in [126, 127, 128] {
		use std::fmt::Write;
		let mut source = String::from("pub fn main(_){let k0=0;");
		for i in 1..count {
			write!(source, "let k{i}=k{};", i - 1).unwrap();
		}
		write!(source, "let v=[1];v[k{}].max(2)}}", count - 1).unwrap();
		check(&format!("depth-{count}"), &source, None, Ok("2\n"));
	}
}

#[test]
fn indexed_number_work_preserves_ordered_effect_prefixes() {
	let root = scratch("indexed-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){let v=[1,2];let i=0;while i<20{let x=v[i/10].max(1);println!("{}",i+x);i+=1;}42}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 80, 200, 2000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n12\n13\n14\n15\n16\n17\n18\n19\n20\n21\n42\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn held_adapter_methods_match_the_file_oracle() {
	let check = |name: &str, source: &str, refusal: Option<&str>, expected: Result<&str, usize>| {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		let budget = "2000000";
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(
				reference.status.code(),
				Some(if expected.is_ok() { 0 } else { 1 }),
				"{name}: {reference:?}"
			);
			match expected {
				Ok(stdout) => assert_eq!(reference.stdout, stdout.as_bytes(), "{name}"),
				Err(column) => {
					let effects: &[u8] = if name == "panic" { b"once\n" } else { b"" };
					assert_eq!(reference.stdout, effects, "{name}");
					assert!(
						String::from_utf8_lossy(&reference.stderr)
							.contains(&format!("line 1, column {column}:")),
						"{name}: {reference:?}"
					);
				}
			}
			assert_eq!(actual.status, reference.status, "{name}");
			assert_eq!(actual.stdout, reference.stdout, "{name}");
			assert_eq!(actual.stderr, reference.stderr, "{name}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};
	let deeper = |name: &str, source: &str, stdout: &str| {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		let budget = "2000000";
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let label = format!("{mode}-reference");
			let reference = run(&root, &[], true, native, &flags, &label);
			assert_eq!(reference.status.code(), Some(1), "{name}: {reference:?}");
			assert!(
				String::from_utf8_lossy(&reference.stderr)
					.contains("Value is nested too deeply to walk, limit is 64"),
				"{name}: {reference:?}"
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(actual.status.code(), Some(0), "{name}: {actual:?}");
			assert_eq!(actual.stdout, stdout.as_bytes(), "{name}");
			conditional_number_route(&root, native, budget, None, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};
	check(
		"qualified",
		"pub fn main(_) {let v=[1,2,3]; let n=v.iter(); n.take(2).collect::<Vec>().len()}",
		None,
		Ok("2\n"),
	);
	check(
		"held-iter",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(2).collect::<Vec>().len()}",
		None,
		Ok("2\n"),
	);
	check(
		"direct",
		"pub fn main(_){let v=[1,2,3];v.iter().take(2).collect::<Vec>().len()}",
		None,
		Ok("2\n"),
	);
	check(
		"bare",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.collect::<Vec>().len()}",
		None,
		Ok("3\n"),
	);
	check(
		"sum-u64",
		"pub fn main(_){let n=[2u64,3u64,4u64].iter();let t=n.take(2).sum::<u64>();(t,n.next())}",
		None,
		Ok("(5, Some(4))\n"),
	);
	check(
		"product-u64",
		"pub fn main(_){let n=[2u64,3u64,4u64].iter();let t=n.take(2).product::<u64>();(t,n.next())}",
		None,
		Ok("(6, Some(4))\n"),
	);
	check(
		"sum-f64",
		"pub fn main(_){let n=[2.0,3.0,4.0].iter();let t=n.take(2).sum::<f64>();(t,n.next())}",
		None,
		Ok("(5.0, Some(4.0))\n"),
	);
	check(
		"product-f64",
		"pub fn main(_){let n=[2.0,3.0,4.0].iter();let t=n.take(2).product::<f64>();(t,n.next())}",
		None,
		Ok("(6.0, Some(4.0))\n"),
	);
	check(
		"empty-sum",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();(n.take(0).sum::<i64>(),n.next())}",
		None,
		Ok("(0, Some(1))\n"),
	);
	check(
		"empty-product",
		"pub fn main(_){let n=std::iter::range(1,4);(n.take(0).product::<i64>(),n.next())}",
		None,
		Ok("(1, Some(1))\n"),
	);
	check(
		"tuple",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();(n.take(2).collect::<Tuple>(),n.next())}",
		None,
		Ok("((1, 2), Some(3))\n"),
	);
	check(
		"object",
		r#"pub fn main(_){let n=[("k",1),("k",2),("k",3)].iter();(n.take(2).collect::<Object>().k,n.next())}"#,
		None,
		Ok("(2, Some((\"k\", 3)))\n"),
	);
	check(
		"string",
		r#"pub fn main(_){let n=['a',"é",'ç','!'].iter();(n.take(3).collect::<String>(),n.next())}"#,
		None,
		Ok("(\"aéç\", Some('!'))\n"),
	);
	check(
		"string-error",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).collect::<String>()}",
		None,
		Err(45),
	);
	check(
		"advanced",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let a=n;n.next();(n.take(1).collect::<Vec>(),a.next(),n.next())}",
		None,
		Ok("([2], Some(3), None)\n"),
	);
	check(
		"rebind",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let a=n;n=[7,8].iter();(n.take(1).count(),a.next(),n.next())}",
		None,
		Ok("(1, Some(1), Some(8))\n"),
	);
	check(
		"rebind-in-take",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let a=n;(n.take({n=[7,8].iter();1}).collect::<Vec>(),a.next(),n.next())}",
		None,
		Ok("([1], Some(2), Some(7))\n"),
	);
	check(
		"mixed-origins",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let x=n;n=std::iter::range(7,9);let y=n;(y.take(1).count(),x.next(),n.next())}",
		None,
		Ok("(1, Some(1), Some(8))\n"),
	);
	check(
		"group",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();(((n)).skip(1)).take(1).collect::<Vec>()}",
		None,
		Ok("[2]\n"),
	);
	check(
		"effects",
		r#"pub fn main(_){let v={println!("s");[1,2,3]};let n=v.iter();n.take({println!("a");1}).map(|x|{println!("c");x}).count()}"#,
		None,
		Ok("s\na\nc\n1\n"),
	);
	check(
		"ordered",
		r#"pub fn main(_){let v=[1,2,3];let n=v.iter();n.skip({println!("s");1}).take({println!("t");1}).map(|x|{println!("m");x}).fold({println!("i");0},|a,x|{println!("f");a+x})}"#,
		None,
		Ok("s\nt\ni\nm\nf\n2\n"),
	);
	check(
		"panic",
		r#"pub fn main(_){let v=[1,2,3];let n=v.iter();n.map(|x|{println!("once");panic!("stop")}).count()}"#,
		None,
		Err(72),
	);
	check(
		"bad-take",
		r#"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take("bad").skip({println!("late");1}).count()}"#,
		None,
		Err(45),
	);
	check(
		"flat-iter",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.flat_map(|x|[x].iter()).count()}",
		None,
		Ok("3\n"),
	);
	check(
		"chain-self",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).chain(n).collect::<Vec>()}",
		None,
		Ok("[1, 2, 3]\n"),
	);
	check(
		"closure-alias",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let a=n;let t=n.map(|x|{a.next();x}).take(1).count();(t,n.next())}",
		None,
		Ok("(1, Some(3))\n"),
	);
	check(
		"gap-skip",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.skip(1).take(1).count()}",
		None,
		Ok("1\n"),
	);
	check(
		"gap-map",
		"pub fn main(_){let n=[1,2].iter();n.map(|x|x).count()}",
		None,
		Ok("2\n"),
	);
	check(
		"gap-after",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.next();n.map(|x|x).collect::<Vec>()}",
		None,
		Ok("[2, 3]\n"),
	);
	check(
		"unused",
		"fn f(){let n=[1].iter();n.take(1).count()} pub fn main(_){7}",
		None,
		Ok("7\n"),
	);
	check(
		"shadow",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();{let n=7;}n.take(1).count()}",
		None,
		Ok("1\n"),
	);

	// A later operand may move a saved cursor before the first pull.
	check(
		"right-late",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let b=[8].iter();let a=b;n.chain(b).take({drop(a);1}).collect::<Vec>()}",
		None,
		Err(70),
	);
	check(
		"right-zero",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let b=[8].iter();let a=b;n.chain(b).take({drop(a);0}).collect::<Vec>()}",
		None,
		Ok("[]\n"),
	);
	check(
		"outer-right",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let b=[8].iter();let a=b;n.chain([8]).take(0).chain(b).take({drop(a);1}).collect::<Vec>()}",
		None,
		Err(70),
	);
	check(
		"inner-skip",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let b=[8].iter();let a=b;n.chain(b).take({drop(a);0}).chain([9]).collect::<Vec>()}",
		None,
		Ok("[9]\n"),
	);
	check(
		"filter-right",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let b=[8].iter();let a=b;n.filter_map(|x|Some(x)).chain(b).take({drop(a);1}).collect::<Vec>()}",
		None,
		Err(70),
	);
	check(
		"filter-skip",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let b=[8].iter();let a=b;n.chain(b).filter_map(|x|Some(x)).take({drop(a);1}).collect::<Vec>()}",
		None,
		Ok("[1]\n"),
	);
	check(
		"two-right",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let b=[8].iter();let a=b;n.chain(b).chain([9]).take({drop(a);1}).collect::<Vec>()}",
		None,
		Err(70),
	);
	check(
		"two-held",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let b1=[8].iter();let b2=[9].iter();let a=b1;drop(a);n.chain(b1).take(0).chain(b2).collect::<Vec>()}",
		None,
		Ok("[9]\n"),
	);
	check(
		"two-held-fail",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let b1=[8].iter();let b2=[9].iter();let a=b2;drop(a);n.chain(b1).take(0).chain(b2).collect::<Vec>()}",
		None,
		Err(98),
	);
	check(
		"read-before-effects",
		r#"pub fn main(_){let v=[1,2,3];let n=v.iter();let b=[8].iter();let a=b;n.map(|x|{println!("wrong");x}).chain(b).take({drop(a);1}).collect::<Vec>()}"#,
		None,
		Err(70),
	);

	// Preserve the route and first refusal outside the proof.
	check(
		"rev-first",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.rev().take(1).count()}",
		None,
		Ok("1\n"),
	);
	check(
		"rev-last",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).rev().count()}",
		None,
		Ok("1\n"),
	);
	check(
		"next",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).next()}",
		None,
		Ok("Some(1)\n"),
	);
	check(
		"for",
		r#"pub fn main(_){let v=[1,2,3];let n=v.iter();for x in n.take(1){println!("{}",x);}0}"#,
		None,
		Ok("1\n0\n"),
	);
	check(
		"field",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let o=#{it:n};o.it.take(1).count()}",
		None,
		Ok("1\n"),
	);
	check(
		"capture",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let f=||n.take(1).count();f()}",
		None,
		Ok("1\n"),
	);
	check(
		"reassign",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n=1;n.take(1).count()}",
		None,
		Err(49),
	);
	check(
		"later",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let t=n.take(1).count();n=1;t}",
		None,
		Ok("1\n"),
	);
	check(
		"compound",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let t=n.take(1).count();n+=1;t}",
		None,
		Err(69),
	);
	check(
		"stored",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let t=n.take(1);t.count()}",
		None,
		Ok("1\n"),
	);
	check(
		"generic",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).count::<i64>()}",
		None,
		Err(45),
	);
	check(
		"count-arity",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).count(1)}",
		None,
		Err(45),
	);
	check(
		"vec-arity",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).collect::<Vec>(1)}",
		None,
		Err(45),
	);
	check(
		"sum-arity",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).sum::<i64>(1)}",
		None,
		Err(45),
	);
	check(
		"reduce-arity",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).reduce()}",
		None,
		Err(45),
	);
	check(
		"fold-arity",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).fold(0)}",
		None,
		Err(45),
	);
	check(
		"any-value",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).any(1)}",
		None,
		Err(45),
	);
	check(
		"chain-iter",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).chain([8].iter()).count()}",
		None,
		Ok("2\n"),
	);
	check(
		"adapter-arity",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take().count()}",
		None,
		Err(45),
	);
	check(
		"adapter-type",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take::<i64>(1).count()}",
		None,
		Err(45),
	);
	check(
		"plain-sum",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).sum()}",
		None,
		Err(45),
	);
	check(
		"unsupported",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.peekable().count()}",
		None,
		Ok("3\n"),
	);
	check(
		"group-write",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let t=n.take(1).count();(n)=2;t}",
		Some("Assignment"),
		Err(69),
	);
	check(
		"array",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();let x=[n];x[0].take(1).count()}",
		None,
		Ok("1\n"),
	);
	check(
		"parameter",
		"fn f(n){n.take(1).count()} pub fn main(_){f([1].iter())}",
		None,
		Ok("1\n"),
	);
	check(
		"returned",
		"fn f(){[1].iter()} pub fn main(_){f().take(1).count()}",
		None,
		Ok("1\n"),
	);
	check(
		"text",
		r#"pub fn main(_){let n="abc".chars();n.map(|x|x).count()}"#,
		None,
		Ok("3\n"),
	);
	check(
		"split",
		r#"pub fn main(_){let n="a b".split(" ");n.map(|x|x).count()}"#,
		None,
		Ok("2\n"),
	);
	check(
		"script-adapter",
		"struct S;impl S{fn iter(self){self}fn take(self,x){[x].iter()}} pub fn main(_){let n=S.iter();n.take(1).count()}",
		None,
		Ok("1\n"),
	);
	check(
		"script-end",
		"struct S;impl S{fn iter(self){self}fn take(self,x){self}fn count(self){7}} pub fn main(_){let n=S.iter();n.take(1).count()}",
		None,
		Ok("7\n"),
	);

	// A valid terminal can expose a callback or operand refusal.
	check(
		"callback",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1).fold(0,|x|x)}",
		None,
		Err(45),
	);
	check(
		"adapter-callback",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.map(|x,y|x).count()}",
		None,
		Err(45),
	);
	check(
		"operand",
		"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take(1.max()).count()}",
		None,
		Err(52),
	);
	check(
		"byte",
		r#"pub fn main(_){let v=[1,2,3];let n=v.iter();n.take({if false{let _=std::collections::HashMap::new();}1}).count()}"#,
		None,
		Ok("1\n"),
	);

	// The alias and binding see successive pulls on the same cursor.
	for (origin, init) in [
		("iter", "let v=[1,2,3];let n=v.iter();"),
		("range", "let n=std::iter::range(1,4);"),
	] {
		for (name, chain, stdout) in [
			(
				"take",
				"take(1).collect::<Vec>()",
				"([1], Some(2), Some(3))\n",
			),
			("skip", "skip(1).collect::<Vec>()", "([2, 3], None, None)\n"),
			(
				"map",
				"map(|x|x*2).collect::<Vec>()",
				"([2, 4, 6], None, None)\n",
			),
			(
				"filter",
				"filter(|x|x>1).collect::<Vec>()",
				"([2, 3], None, None)\n",
			),
			(
				"filter-map",
				"filter_map(|x|if x>1{Some(x)}else{None}).collect::<Vec>()",
				"([2, 3], None, None)\n",
			),
			(
				"flat-map",
				"flat_map(|x|[x,x]).collect::<Vec>()",
				"([1, 1, 2, 2, 3, 3], None, None)\n",
			),
			(
				"enumerate",
				"enumerate().collect::<Vec>()",
				"([(0, 1), (1, 2), (2, 3)], None, None)\n",
			),
			(
				"chain",
				"chain([4]).collect::<Vec>()",
				"([1, 2, 3, 4], None, None)\n",
			),
			("end-count", "take(2).count()", "(2, Some(3), None)\n"),
			(
				"end-vec",
				"take(2).collect::<Vec>()",
				"([1, 2], Some(3), None)\n",
			),
			("end-sum", "take(2).sum::<i64>()", "(3, Some(3), None)\n"),
			(
				"end-product",
				"take(2).product::<i64>()",
				"(2, Some(3), None)\n",
			),
			(
				"end-fold",
				"take(2).fold(0,|a,x|a+x)",
				"(3, Some(3), None)\n",
			),
			(
				"end-reduce",
				"take(2).reduce(|a,x|a+x)",
				"(Some(3), Some(3), None)\n",
			),
			(
				"end-find",
				"take(2).find(|x|x==1)",
				"(Some(1), Some(2), Some(3))\n",
			),
			(
				"end-any",
				"take(2).any(|x|x==1)",
				"(true, Some(2), Some(3))\n",
			),
			(
				"end-all",
				"take(2).all(|x|x>1)",
				"(false, Some(2), Some(3))\n",
			),
		] {
			let source =
				format!("pub fn main(_){{{init}let a=n;let t=n.{chain};(t,a.next(),n.next())}}");
			check(&format!("{origin}-{name}"), &source, None, Ok(stdout));
		}
	}

	// A moved cursor can fail on a size-hint read, on a later pull,
	// or never be touched. Compare the full error with the live oracle.
	for (kind, items, empty, second) in [
		("Vec", "[1,2]", "[]\n", "[1, 2]\n"),
		("Tuple", "[1,2]", "()\n", "(1, 2)\n"),
		("Object", r#"[("k",1)]"#, "{}\n", "{\"k\": 1}\n"),
		("String", "['a','b']", "\"\"\n", "\"ab\"\n"),
	] {
		for (name, adapter) in [
			("take", "take(1)"),
			("skip", "skip(1)"),
			("map", "map(|x|x*2)"),
			("filter", "filter(|x|x>1)"),
			("filter-map", "filter_map(|x|if x>1{Some(x)}else{None})"),
			("flat-map", "flat_map(|x|[x,x])"),
			("enumerate", "enumerate()"),
			("chain", "chain([4])"),
			("zero", "take(0)"),
			("right", "chain(b)"),
			("zero-left", "take(0)"),
		] {
			let mut source = format!("pub fn main(_){{let n={items}.iter();");
			if name == "right" {
				source.push_str(&format!("let b={items}.iter();let a=b;"));
			} else {
				source.push_str("let a=n;");
			}
			source.push_str("drop(a);");
			let column = source.len() + 1;
			source.push_str(&format!("n.{adapter}"));
			let expected = match name {
				"zero" => Ok(empty),
				"zero-left" => {
					source.push_str(&format!(".chain({items})"));
					Ok(second)
				}
				_ => Err(column),
			};
			source.push_str(&format!(".collect::<{kind}>()}}"));
			check(&format!("moved-{kind}-{name}"), &source, None, expected);
		}
	}

	for (count, refusal) in [(126, None), (127, None), (128, None)] {
		use std::fmt::Write;
		let mut source = String::from("pub fn main(_){let n0=[1].iter();");
		for i in 1..count {
			write!(source, "let n{i}=n{};", i - 1).unwrap();
		}
		write!(source, "n{}.take(1).count()}}", count - 1).unwrap();
		check(&format!("fuel-{count}"), &source, refusal, Ok("1\n"));
	}
	let start = "pub fn main(_){let v=[1,2,3];let n=v.iter();";
	for (groups, refusal) in [(125, None), (127, None), (1000, None)] {
		let source = format!(
			"{start}{}n.take(1){}.count()}}",
			"(".repeat(groups),
			")".repeat(groups)
		);
		check(&format!("groups-{groups}"), &source, refusal, Ok("1\n"));
	}

	// The file oracle stops at a nest of 64 adapters, the numeric consumers
	// at 63. The engine draws from any nest that the compiler can read.
	for (name, items, end, cap, stdout) in [
		("count", "[1,2,3]", "count()", 64, "1\n"),
		("collect::<Vec>", "[1,2,3]", "collect::<Vec>()", 64, "[1]\n"),
		("Tuple", "[1,2,3]", "collect::<Tuple>()", 64, "(1,)\n"),
		(
			"Object",
			r#"[("key",1)]"#,
			"collect::<Object>()",
			64,
			"{\"key\": 1}\n",
		),
		("String", "['a']", "collect::<String>()", 64, "\"a\"\n"),
		("find", "[1,2,3]", "find(|x|x==1)", 64, "Some(1)\n"),
		("fold", "[1,2,3]", "fold(0,|a,x|a+x)", 64, "1\n"),
		("reduce", "[1,2,3]", "reduce(|a,x|a+x)", 64, "Some(1)\n"),
		("any", "[1,2,3]", "any(|x|x==1)", 64, "true\n"),
		("all", "[1,2,3]", "all(|x|x>1)", 64, "false\n"),
		("sum", "[1,2,3]", "sum::<i64>()", 63, "1\n"),
		("product", "[1,2,3]", "product::<i64>()", 63, "1\n"),
		("sum-u64", "[2u64,3u64]", "sum::<u64>()", 63, "2\n"),
		("product-u64", "[2u64,3u64]", "product::<u64>()", 63, "2\n"),
		("sum-f64", "[2.0,3.0]", "sum::<f64>()", 63, "2.0\n"),
		("product-f64", "[2.0,3.0]", "product::<f64>()", 63, "2.0\n"),
	] {
		let depths: &[usize] = if matches!(name, "count" | "collect::<Vec>") {
			&[63, 64, 65, 127, 128, 1000]
		} else {
			&[cap, cap + 1]
		};
		let init = format!("pub fn main(_){{let v={items};let n=v.iter();");
		for &depth in depths {
			let source = format!("{init}n{}.{end}}}", ".take(1)".repeat(depth));
			let name = format!("layers-{depth}-{name}");
			if depth <= cap {
				check(&name, &source, None, Ok(stdout));
			} else {
				deeper(&name, &source, stdout);
			}
		}
	}
	check(
		"layers-cut",
		&format!("{start}n{}.take(0).count()}}", ".take(1)".repeat(64)),
		None,
		Ok("0\n"),
	);
}

#[test]
fn held_adapter_work_preserves_ordered_effect_prefixes() {
	let root = scratch("held-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){let n=std::iter::range(1,21);n.take(20).map(|x|{println!("{}",x);x}).count();42}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 40, 80, 2000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) if force => {
						let error = String::from_utf8_lossy(&output.stderr);
						assert!(
							error
								.contains("line 1, column 45: Exhausted the budget it was given\n"),
							"{error}"
						);
						let halt = format!(
							"halted: the budget of {work} work units was exhausted at that point; --budget N raises it\n"
						);
						assert!(error.ends_with(&halt), "{error}");
					}
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n20\n42\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn qualified_vec_mutations_match_the_file_oracle() {
	let check =
		|name: &str, source: &str, refusal: Option<&str>, stdout: &str, column: Option<usize>| {
			let root = scratch(name);
			fs::write(root.join("main.rn"), source).unwrap();
			let budget = "2000000";
			for native in [false, true] {
				let mode = if native { "on" } else { "off" };
				let flags = ["--budget", budget];
				let reference = run(
					&root,
					&[],
					true,
					native,
					&flags,
					&format!("{mode}-reference"),
				);
				let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
				assert_eq!(
					reference.status.code(),
					Some(i32::from(column.is_some())),
					"{name}: {reference:?}"
				);
				assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
				if let Some(position) = column {
					assert!(
						String::from_utf8_lossy(&reference.stderr)
							.contains(&format!("line 1, column {position}:")),
						"{name}: {reference:?}"
					);
				} else {
					assert!(reference.stderr.is_empty(), "{name}: {reference:?}");
				}
				assert_eq!(actual, reference, "{name}: {source}");
				// Only the execution debug stream reports a successful unit result.
				let mut diagnostic = actual;
				if matches!(
					name,
					"insert-path-unsigned"
						| "insert-value-unsigned"
						| "insert-token"
						| "remove-token"
						| "insert-ordinary-literal"
						| "insert-ordinary-local"
						| "insert-ordinary-parameter"
						| "insert-shadow-literal"
						| "insert-shadow-local"
						| "insert-shadow-parameter"
				) {
					diagnostic.stderr = b"rnx: result=Unit\n".to_vec();
				}
				conditional_number_route(&root, native, budget, refusal, &diagnostic);
			}
			fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
		};

	// Exercise the identical operands through a qualified path and a held value.
	for (case, body, stdout, column) in [
		(
			"empty0",
			"let v=[];let a=v;let r=$call(v,0,9);(r,v,a)",
			"((), [9], [9])\n",
			0,
		),
		(
			"empty1",
			"let v=[];let a=v;let r=$call(v,1,9);(r,v,a)",
			"",
			39,
		),
		(
			"full0",
			"let v=[10,20];let a=v;let r=$call(v,0,9);(r,v,a)",
			"((), [9, 10, 20], [9, 10, 20])\n",
			0,
		),
		(
			"full1",
			"let v=[10,20];let a=v;let r=$call(v,1,9);(r,v,a)",
			"((), [10, 9, 20], [10, 9, 20])\n",
			0,
		),
		(
			"full2",
			"let v=[10,20];let a=v;let r=$call(v,2,9);(r,v,a)",
			"((), [10, 20, 9], [10, 20, 9])\n",
			0,
		),
		(
			"full3",
			"let v=[10,20];let a=v;let r=$call(v,3,9);(r,v,a)",
			"",
			44,
		),
		("negative", "let v=[10];$call(v,-1,9)", "", 27),
		("float", "let v=[10];$call(v,0.5,9)", "", 27),
		("unsigned", "let v=[10];$call(v,0u64,9)", "", 0),
		(
			"unsigned-max",
			"let v=[10];$call(v,18446744073709551615u64,9)",
			"",
			27,
		),
		("text", "let v=[10];$call(v,\"x\",9)", "", 27),
		("unit", "let v=[10];$call(v,(),9)", "", 27),
		("receiver-object", "$call(#{},0,9)", "", 16),
		("receiver-tuple", "$call((1,2),0,9)", "", 16),
		("receiver-string", "$call(\"x\",0,9)", "", 16),
		("receiver-number", "$call(1,0,9)", "", 16),
		("receiver-unit", "$call((),0,9)", "", 16),
		("precedence", "$call(7,-1,9)", "", 16),
		(
			"effects",
			"let v=[10,20];let r=$call({println!(\"v\");v},{println!(\"i\");1},{println!(\"x\");9});(r,v)",
			"v\ni\nx\n((), [10, 9, 20])\n",
			0,
		),
		(
			"reassign",
			"let v=[10];let a=v;let r=$call(v,{v=[77];0},9);(r,v,a)",
			"((), [77], [9, 10])\n",
			0,
		),
		("moved", "let v=[10];let a=v;drop(a);$call(v,0,9)", "", 43),
		("late", "let v=[10];let a=v;$call(v,{drop(a);0},9)", "", 35),
		(
			"moved-first",
			"let v=[10];let a=v;drop(a);$call(v,-1,9)",
			"",
			43,
		),
		(
			"moved-index",
			"let v=[10];let i=[0];let a=i;drop(a);$call(v,i,9)",
			"",
			53,
		),
		(
			"borrow",
			"let v=[10];let it=v.iter();$call(v,0,9);it.next()",
			"",
			43,
		),
		(
			"borrow-first",
			"let v=[10];let it=v.iter();$call(v,-1,9);it.next()",
			"",
			43,
		),
		(
			"released",
			"let v=[10];let it=v.iter();drop(it);let r=$call(v,0,9);(r,v)",
			"((), [9, 10])\n",
			0,
		),
		("arity-none", "$call()", "", 16),
		("arity-short", "$call([1],0)", "", 16),
		(
			"arity-long",
			"$call([1],0,9,{println!(\"last\");5})",
			"last\n",
			16,
		),
		(
			"moved-value",
			"let x=[1];let a=x;drop(a);let v=[];$call(v,0,x);(v.len(),std::is_readable(v[0]))",
			"(1, false)\n",
			0,
		),
		(
			"heap",
			"let x=[1];let v=[];$call(v,0,x);x.push(2);v",
			"[[1, 2]]\n",
			0,
		),
		(
			"spare",
			"let v=Vec::with_capacity(5);v.push(1);$call(v,0,9);v",
			"[9, 1]\n",
			0,
		),
		(
			"self",
			"let v=[];$call(v,0,v);let x=Vec::remove(v,0);x.push(7);v",
			"[7]\n",
			0,
		),
	] {
		for (form, prefix, call) in [
			("path", "", "Vec::insert"),
			("value", "let f=Vec::insert;", "f"),
		] {
			let statement = body.replace("$call", call);
			check(
				&format!("insert-{form}-{case}"),
				&format!("pub fn main(_){{{prefix}{statement}}}"),
				None,
				stdout,
				(column != 0).then_some(column + prefix.len()),
			);
		}
	}

	// Exercise the identical operands through a qualified path and a held value.
	for (case, body, stdout, column) in [
		(
			"empty0",
			"let v=[];let a=v;let r=$call(v,0);(r,v,a)",
			"",
			39,
		),
		(
			"full0",
			"let v=[10,20];let a=v;let r=$call(v,0);(r,v,a)",
			"(10, [20], [20])\n",
			0,
		),
		(
			"full1",
			"let v=[10,20];let a=v;let r=$call(v,1);(r,v,a)",
			"(20, [10], [10])\n",
			0,
		),
		(
			"full2",
			"let v=[10,20];let a=v;let r=$call(v,2);(r,v,a)",
			"",
			44,
		),
		("negative", "let v=[10];$call(v,-1)", "", 27),
		("float", "let v=[10];$call(v,0.5)", "", 27),
		("unsigned", "let v=[10];$call(v,0u64)", "10\n", 0),
		(
			"unsigned-max",
			"let v=[10];$call(v,18446744073709551615u64)",
			"",
			27,
		),
		("text", "let v=[10];$call(v,\"x\")", "", 27),
		("unit", "let v=[10];$call(v,())", "", 27),
		("receiver-object", "$call(#{},0)", "", 16),
		("receiver-tuple", "$call((1,2),0)", "", 16),
		("receiver-string", "$call(\"x\",0)", "", 16),
		("receiver-number", "$call(1,0)", "", 16),
		("receiver-unit", "$call((),0)", "", 16),
		("precedence", "$call(7,-1)", "", 16),
		(
			"effects",
			"let v=[10,20];let r=$call({println!(\"v\");v},{println!(\"i\");1});(r,v)",
			"v\ni\n(20, [10])\n",
			0,
		),
		(
			"reassign",
			"let v=[10];let a=v;let r=$call(v,{v=[77];0});(r,v,a)",
			"(10, [77], [])\n",
			0,
		),
		("moved", "let v=[10];let a=v;drop(a);$call(v,0)", "", 43),
		("late", "let v=[10];let a=v;$call(v,{drop(a);0})", "", 35),
		(
			"moved-first",
			"let v=[10];let a=v;drop(a);$call(v,-1)",
			"",
			43,
		),
		(
			"moved-index",
			"let v=[10];let i=[0];let a=i;drop(a);$call(v,i)",
			"",
			53,
		),
		(
			"borrow",
			"let v=[10];let it=v.iter();$call(v,0);it.next()",
			"",
			43,
		),
		(
			"borrow-first",
			"let v=[10];let it=v.iter();$call(v,-1);it.next()",
			"",
			43,
		),
		(
			"released",
			"let v=[10];let it=v.iter();drop(it);let r=$call(v,0);(r,v)",
			"(10, [])\n",
			0,
		),
		("arity-none", "$call()", "", 16),
		("arity-short", "$call([1])", "", 16),
		(
			"arity-long",
			"$call([1],0,{println!(\"last\");5})",
			"last\n",
			16,
		),
		(
			"heap",
			"let v=[[1],[2]];let x=$call(v,0);x.push(3);(x,v)",
			"([1, 3], [[2]])\n",
			0,
		),
		(
			"duplicate",
			"let x=[1];let v=[x,x];let a=$call(v,0);a.push(2);(x,v)",
			"([1, 2], [[1, 2]])\n",
			0,
		),
		(
			"moved-child",
			"let x=[1];let v=[x];drop(x);std::is_readable($call(v,0))",
			"false\n",
			0,
		),
	] {
		for (form, prefix, call) in [
			("path", "", "Vec::remove"),
			("value", "let f=Vec::remove;", "f"),
		] {
			let statement = body.replace("$call", call);
			check(
				&format!("remove-{form}-{case}"),
				&format!("pub fn main(_){{{prefix}{statement}}}"),
				None,
				stdout,
				(column != 0).then_some(column + prefix.len()),
			);
		}
	}

	for (name, source, refusal, stdout, column) in [
		(
			"insert-token",
			"pub fn main(_){let f=Vec::insert;println!(\"{}\",std::is_readable(f))}",
			None,
			"true\n",
			None,
		),
		(
			"insert-stored",
			"pub fn main(_){let a=[Vec::insert];let f=a[0];let v=[10];let r=f(v,0,9);(r,v)}",
			None,
			"((), [9, 10])\n",
			None,
		),
		(
			"insert-passed",
			"fn go(f,v){f(v,0,9)} pub fn main(_){let v=[10];let r=go(Vec::insert,v);(r,v)}",
			None,
			"((), [9, 10])\n",
			None,
		),
		(
			"insert-passed-error",
			"fn go(f,v){f(v,1,9)} pub fn main(_){go(Vec::insert,[])}",
			None,
			"",
			Some(12),
		),
		(
			"insert-qualified",
			"pub fn main(_){let v=[10];let r=std::vec::Vec::insert(v,0,9);(r,v)}",
			None,
			"((), [9, 10])\n",
			None,
		),
		(
			"insert-ordinary-literal",
			"pub fn main(_){[10,20].insert(0,9)}",
			None,
			"",
			None,
		),
		(
			"insert-ordinary-local",
			"pub fn main(_){let v=[10,20];v.insert(0,9)}",
			None,
			"",
			None,
		),
		(
			"insert-ordinary-parameter",
			"fn go(x){x.insert(0,9)} pub fn main(_){go([10,20])}",
			None,
			"",
			None,
		),
		(
			"insert-shadow-literal",
			"struct S;impl S{fn insert(self,j,x){7}} pub fn main(_){[10,20].insert(0,9)}",
			None,
			"",
			None,
		),
		(
			"insert-shadow-local",
			"struct S;impl S{fn insert(self,j,x){7}} pub fn main(_){let v=[10,20];v.insert(0,9)}",
			None,
			"",
			None,
		),
		(
			"insert-shadow-parameter",
			"struct S;impl S{fn insert(self,j,x){7}} fn go(x){x.insert(0,9)} pub fn main(_){go([10,20])}",
			None,
			"",
			None,
		),
		(
			"insert-mixed",
			"struct S;impl S{fn insert(self,j,x){7}} fn go(x){x.insert(0,9)} pub fn main(_){(go(S),go([10,20]))}",
			None,
			"(7, ())\n",
			None,
		),
		(
			"insert-script",
			"struct S;impl S{fn insert(self,j,x){7}} pub fn main(_){S.insert(0,9)}",
			None,
			"7\n",
			None,
		),
		(
			"insert-script-param",
			"struct S;impl S{fn insert(self,j,x){7}} fn go(x){x.insert(0,9)} pub fn main(_){go(S)}",
			None,
			"7\n",
			None,
		),
		(
			"insert-obj",
			"pub fn main(_){let o=#{x:1};let r=Object::insert(o,\"x\",9);(r,o)}",
			None,
			"(Some(1), {\"x\": 9})\n",
			None,
		),
		(
			"insert-objdot",
			"pub fn main(_){let o=#{x:1};let r=o.insert(\"x\",9);(r,o)}",
			None,
			"(Some(1), {\"x\": 9})\n",
			None,
		),
		(
			"remove-token",
			"pub fn main(_){let f=Vec::remove;println!(\"{}\",std::is_readable(f))}",
			None,
			"true\n",
			None,
		),
		(
			"remove-stored",
			"pub fn main(_){let a=[Vec::remove];let f=a[0];let v=[10];let r=f(v,0);(r,v)}",
			None,
			"(10, [])\n",
			None,
		),
		(
			"remove-passed",
			"fn go(f,v){f(v,0)} pub fn main(_){let v=[10];let r=go(Vec::remove,v);(r,v)}",
			None,
			"(10, [])\n",
			None,
		),
		(
			"remove-passed-error",
			"fn go(f,v){f(v,1)} pub fn main(_){go(Vec::remove,[])}",
			None,
			"",
			Some(12),
		),
		(
			"remove-qualified",
			"pub fn main(_){let v=[10];let r=std::vec::Vec::remove(v,0);(r,v)}",
			None,
			"(10, [])\n",
			None,
		),
		(
			"remove-ordinary-literal",
			"pub fn main(_){[10,20].remove(1)}",
			None,
			"20\n",
			None,
		),
		(
			"remove-ordinary-local",
			"pub fn main(_){let v=[10,20];v.remove(1)}",
			None,
			"20\n",
			None,
		),
		(
			"remove-ordinary-parameter",
			"fn go(x){x.remove(1)} pub fn main(_){go([10,20])}",
			None,
			"20\n",
			None,
		),
		(
			"remove-shadow-literal",
			"struct S;impl S{fn remove(self,j){7}} pub fn main(_){[10,20].remove(1)}",
			None,
			"20\n",
			None,
		),
		(
			"remove-shadow-local",
			"struct S;impl S{fn remove(self,j){7}} pub fn main(_){let v=[10,20];v.remove(1)}",
			None,
			"20\n",
			None,
		),
		(
			"remove-shadow-parameter",
			"struct S;impl S{fn remove(self,j){7}} fn go(x){x.remove(1)} pub fn main(_){go([10,20])}",
			None,
			"20\n",
			None,
		),
		(
			"remove-mixed",
			"struct S;impl S{fn remove(self,j){7}} fn go(x){x.remove(1)} pub fn main(_){(go(S),go([10,20]))}",
			None,
			"(7, 20)\n",
			None,
		),
		(
			"remove-script",
			"struct S;impl S{fn remove(self,j){7}} pub fn main(_){S.remove(1)}",
			None,
			"7\n",
			None,
		),
		(
			"remove-script-param",
			"struct S;impl S{fn remove(self,j){7}} fn go(x){x.remove(1)} pub fn main(_){go(S)}",
			None,
			"7\n",
			None,
		),
		(
			"remove-obj",
			"pub fn main(_){let o=#{x:1};let r=Object::remove(o,\"x\");(r,o)}",
			None,
			"(Some(1), {})\n",
			None,
		),
		(
			"remove-objdot",
			"pub fn main(_){let o=#{x:1};let r=o.remove(\"x\");(r,o)}",
			None,
			"(Some(1), {})\n",
			None,
		),
		(
			"get",
			"pub fn main(_){Vec::get([1],0)}",
			None,
			"Some(1)\n",
			None,
		),
		(
			"push",
			"pub fn main(_){let v=[];Vec::push(v,1);v}",
			None,
			"[1]\n",
			None,
		),
		("len", "pub fn main(_){Vec::len([1])}", None, "1\n", None),
		(
			"is_empty",
			"pub fn main(_){Vec::is_empty([])}",
			None,
			"true\n",
			None,
		),
		(
			"capacity",
			"pub fn main(_){let v=[1];let r=Vec::capacity(v);(r,v)}",
			None,
			"(4, [1])\n",
			None,
		),
		(
			"capacity-token",
			"pub fn main(_){let f=Vec::capacity;std::is_readable(f)}",
			None,
			"true\n",
			None,
		),
		(
			"clear",
			"pub fn main(_){let v=[1];let r=Vec::clear(v);(r,v)}",
			None,
			"((), [])\n",
			None,
		),
		(
			"clear-token",
			"pub fn main(_){let f=Vec::clear;std::is_readable(f)}",
			None,
			"true\n",
			None,
		),
		(
			"extend",
			"pub fn main(_){let v=[1];let r=Vec::extend(v,[2]);(r,v)}",
			None,
			"((), [1, 2])\n",
			None,
		),
		(
			"extend-token",
			"pub fn main(_){let f=Vec::extend;std::is_readable(f)}",
			None,
			"true\n",
			None,
		),
		(
			"pop",
			"pub fn main(_){let v=[1];let r=Vec::pop(v);(r,v)}",
			None,
			"(Some(1), [])\n",
			None,
		),
		(
			"pop-token",
			"pub fn main(_){let f=Vec::pop;std::is_readable(f)}",
			None,
			"true\n",
			None,
		),
		(
			"resize",
			"pub fn main(_){let v=[1];let r=Vec::resize(v,2,0);(r,v)}",
			None,
			"((), [1, 0])\n",
			None,
		),
		(
			"resize-token",
			"pub fn main(_){let f=Vec::resize;std::is_readable(f)}",
			None,
			"true\n",
			None,
		),
	] {
		check(name, source, refusal, stdout, column);
	}

	// Trait-installed aliases and defaults do not certify plain Vec mutations.
	for (method, stdout) in [
		("eq", "false\n"),
		("ne", "true\n"),
		("partial_cmp", "Some(<::std::cmp::Ordering>)\n"),
		("lt", "true\n"),
		("le", "true\n"),
		("gt", "false\n"),
		("ge", "false\n"),
		("min", "[2, 1]\n"),
		("max", "[3]\n"),
	] {
		check(
			&format!("trait-{method}-call"),
			&format!("pub fn main(_){{let v=[2,1];let b=Vec::{method}(v,[3]);b}}"),
			None,
			stdout,
			None,
		);
		check(
			&format!("trait-{method}-token"),
			&format!("pub fn main(_){{let f=Vec::{method};std::is_readable(f)}}"),
			None,
			"true\n",
			None,
		);
	}
}

#[test]
fn qualified_vec_work_preserves_ordered_effect_prefixes() {
	let root = scratch("qualified-vec-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){let v=[];let i=0;while i<20{Vec::insert(v,0,i);println!("{}",Vec::remove(v,0));i+=1;}42}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n42\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn unused_byte_bindings_match_the_file_oracle() {
	let check =
		|name: &str, source: &str, refusal: Option<&str>, stdout: &str, column: Option<usize>| {
			let root = scratch(name);
			if name == "bytes-helper" {
				fs::write(root.join("helper.rn"), r#"pub fn value(){let x=b"abc";42}"#).unwrap();
			}
			fs::write(root.join("main.rn"), source).unwrap();
			let budget = "2000000";

			for native in [false, true] {
				let mode = if native { "on" } else { "off" };
				let flags = ["--budget", budget];
				let reference = run(
					&root,
					&[],
					true,
					native,
					&flags,
					&format!("{mode}-reference"),
				);
				let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
				assert_eq!(
					reference.status.code(),
					Some(i32::from(column.is_some())),
					"{name}: {reference:?}"
				);
				assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
				if let Some(position) = column {
					assert!(
						String::from_utf8_lossy(&reference.stderr)
							.contains(&format!("line 1, column {position}:")),
						"{name}: {reference:?}"
					);
				} else {
					assert!(reference.stderr.is_empty(), "{name}: {reference:?}");
				}
				assert_eq!(actual, reference, "{name}: {source}");
				conditional_number_route(&root, native, budget, refusal, &actual);
			}
			fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
		};
	check(
		"bytes-helper",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-inline",
		r#"pub fn main(args){println!("once");let x=b"abc";42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-empty",
		r#"pub fn main(_){let x=b"";println!("once");42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-nul",
		r#"pub fn main(_){let x=b"a\0b";println!("once");42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-high",
		r#"pub fn main(_){let x=b"\xff\x80";println!("once");42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-long",
		&format!(
			r#"pub fn main(_){{let x=b"{}";println!("once");42}}"#,
			"abcd".repeat(1024)
		),
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-together",
		r#"pub fn main(_){let a=b"ab";let b=b"xyz";println!("once");42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-shadow",
		r#"pub fn main(_){let x=b"a";let x=42;x}"#,
		None,
		"42\n",
		None,
	);
	check(
		"bytes-shadow-inner",
		r#"pub fn main(_){let x=b"a";{let x=b"bb";x.len()}}"#,
		None,
		"2\n",
		None,
	);
	check(
		"bytes-shadow-outer",
		r#"pub fn main(_){let x=b"ab";{let x=b"c";};x.len()}"#,
		None,
		"2\n",
		None,
	);
	check(
		"bytes-repeat",
		r#"pub fn main(_){let i=0;while i<3{let x=b"a";println!("{}",i);i+=1;}42}"#,
		None,
		"0\n1\n2\n42\n",
		None,
	);
	check(
		"bytes-early",
		r#"pub fn main(_){let x=b"abc";println!("once");return 42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-propagate",
		r#"fn f(){let x=b"abc";println!("once");Err(42)?;Ok(0)}pub fn main(_){match f(){Err(n)=>n,_=>0}}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-error",
		r#"pub fn main(_){let x=b"abc";println!("once");panic!("expected")}"#,
		None,
		"once\n",
		Some(46),
	);
	check(
		"bytes-async",
		r#"pub async fn main(_){let x=b"ab";println!("once");42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-await",
		r#"async fn answer(){42}pub async fn main(_){let x=b"ab";println!("once");answer().await}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-async-callee",
		r#"async fn answer(){let x=b"ab";println!("once");42}pub async fn main(_){answer().await}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-discard",
		r#"pub fn main(_){b"x";42}"#,
		None,
		"42\n",
		None,
	);
	check(
		"bytes-len",
		r#"pub fn main(_){let x=b"abc";x.len()}"#,
		None,
		"3\n",
		None,
	);
	check(
		"bytes-conversion-read",
		r#"pub fn main(_){let s="abc";let x=s.into_bytes();x.len()}"#,
		None,
		"3\n",
		None,
	);
	check(
		"bytes-wildcard",
		r#"pub fn main(_){println!("once");let _=b"abc";42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-conversion",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-alias",
		r#"pub fn main(_){println!("once");let x=b"xy";let y=(x);42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-return",
		r#"pub fn main(_){println!("once");let x=b"xy";return x}"#,
		None,
		"once\nb\"xy\"\n",
		None,
	);
	check(
		"bytes-aggregate",
		r#"pub fn main(_){println!("once");let x=b"xy";let y=[x];42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-assign",
		r#"pub fn main(_){println!("once");let x=b"xy";x=1;42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-argument",
		r#"fn f(_){42}pub fn main(_){println!("once");let x=b"xy";f(x)}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-capture",
		r#"pub fn main(_){println!("once");let x=b"xy";let f=|| x.len();f()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"bytes-capture-async",
		r#"pub fn main(_){println!("once");let x=b"xy";let f=async {x.len()};42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-indirect",
		r#"pub fn main(_){println!("once");let x=b"xy";if false{x()};42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-dead",
		r#"pub fn main(_){println!("once");let x=b"xy";if false{let y=(x);};42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-read-and-escape",
		r#"pub fn main(_){println!("once");let x=b"xy";x.len();let y=(x);42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-nested-escape",
		r#"pub fn main(_){println!("once");let x=b"xy";{let y=(x);42}}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-shadow-bad",
		r#"pub fn main(_){println!("once");let x=b"xy";let y=(x);let x=b"x";x.len()}"#,
		None,
		"once\n1\n",
		None,
	);
	check(
		"bytes-mixed-literal-first-unused",
		r#"pub fn main(_){println!("once");let a=b"a";let b=b"b";let alias=(b);42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-mixed-literal-first-bad",
		r#"pub fn main(_){println!("once");let b=b"b";let a=b"a";let alias=(b);42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-mixed-conversion-first-unused",
		r#"pub fn main(_){println!("once");let s="bc";let a=b"a";let b=s.into_bytes();let alias=(b);42}"#,
		None,
		"once\n42\n",
		None,
	);
	check(
		"bytes-mixed-conversion-first-bad",
		r#"pub fn main(_){println!("once");let s="bc";let b=s.into_bytes();let a=b"a";let alias=(b);42}"#,
		None,
		"once\n42\n",
		None,
	);
}

#[test]
fn unused_byte_binding_work_preserves_ordered_effect_prefixes() {
	let root = scratch("unused-byte-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){let i=0;while i<20{let x=b"abc";println!("{}",i);i+=1;}42}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n42\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn local_byte_clones_match_the_file_oracle() {
	let check = |name: &str,
	             source: &str,
	             helper: Option<&str>,
	             refusal: Option<&str>,
	             stdout: &str,
	             column: Option<usize>| {
		let root = scratch(name);
		if let Some(module) = helper {
			fs::write(root.join("helper.rn"), module).unwrap();
		}
		fs::write(root.join("main.rn"), source).unwrap();
		let budget = "2000000";

		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(
				reference.status.code(),
				Some(i32::from(column.is_some())),
				"{name}: {reference:?}"
			);
			assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
			if let Some(position) = column {
				assert!(
					String::from_utf8_lossy(&reference.stderr)
						.contains(&format!("line 1, column {position}:")),
					"{name}: {reference:?}"
				);
			} else {
				assert!(reference.stderr.is_empty(), "{name}: {reference:?}");
			}
			assert_eq!(actual, reference, "{name}: {source}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};
	check(
		"clone-literal-helper",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){let x=b"abc";x.clone();42}"#),
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-literal-inline",
		r#"pub fn main(args){println!("once");let x=b"abc";x.clone();42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-converted-helper",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){let s="abc";let x=s.into_bytes();let copy=x.clone();42}"#),
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-converted-inline",
		r#"pub fn main(args){println!("once");let s="abc";let x=s.into_bytes();let copy=x.clone();42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-converted-stmt",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();x.clone();42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-empty",
		r#"pub fn main(_){let x=b"";let c=x.clone();c.len()}"#,
		None,
		None,
		"0\n",
		None,
	);
	check(
		"clone-nul",
		r#"pub fn main(_){let x=b"a\0b";let c=x.clone();c.len()}"#,
		None,
		None,
		"3\n",
		None,
	);
	check(
		"clone-high",
		r#"pub fn main(_){let x=b"\xff\x80";let c=x.clone();c.len()}"#,
		None,
		None,
		"2\n",
		None,
	);
	check(
		"clone-long",
		&format!(
			r#"pub fn main(_){{let x=b"{}";let c=x.clone();c.len()}}"#,
			"abcd".repeat(1024)
		),
		None,
		None,
		"4096\n",
		None,
	);
	check(
		"clone-unused",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();42}"#,
		None,
		None,
		"42\n",
		None,
	);
	check(
		"clone-len",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();c.len()}"#,
		None,
		None,
		"3\n",
		None,
	);
	check(
		"clone-capacity",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();c.capacity()}"#,
		None,
		None,
		"3\n",
		None,
	);
	check(
		"clone-debug",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();dbg!(c);42}"#,
		None,
		None,
		"[97, 98, 99]\n42\n",
		None,
	);
	check(
		"clone-match",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();match c {b"abc"=>42,_=>0}}"#,
		None,
		None,
		"42\n",
		None,
	);
	check(
		"clone-push-copy",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();c.push(100);dbg!(c);dbg!(x);x.len()}"#,
		None,
		None,
		"[97, 98, 99, 100]\n[97, 98, 99]\n3\n",
		None,
	);
	check(
		"clone-push-source",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();x.push(100);dbg!(x);dbg!(c);c.len()}"#,
		None,
		None,
		"[97, 98, 99, 100]\n[97, 98, 99]\n3\n",
		None,
	);
	check(
		"clone-multiple",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();let d=x.clone();c.push(65);dbg!(d);x.len()+d.len()}"#,
		None,
		None,
		"[97, 98, 99]\n6\n",
		None,
	);
	check(
		"clone-copy-copy",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();let d=c.clone();d.len()}"#,
		None,
		None,
		"3\n",
		None,
	);
	check(
		"clone-copy-stmt",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();c.clone();42}"#,
		None,
		None,
		"42\n",
		None,
	);
	check(
		"clone-inner-read",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();{c.len()}}"#,
		None,
		None,
		"3\n",
		None,
	);
	check(
		"clone-shadow",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();let c=42;c}"#,
		None,
		None,
		"42\n",
		None,
	);
	check(
		"clone-shadow-source",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();let x=b"z";c.len()+x.len()}"#,
		None,
		None,
		"4\n",
		None,
	);
	check(
		"clone-early",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();println!("once");return 42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-error",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();println!("once");panic!("expected")}"#,
		None,
		None,
		"once\n",
		Some(62),
	);
	check(
		"clone-sealed",
		r#"pub fn main(_){let x=b"abc";let c=x.clone();x.clone()}"#,
		None,
		None,
		"b\"abc\"\n",
		None,
	);
	check(
		"clone-spare",
		r#"pub fn main(_){let x=b"abc";x.push(100);let c=x.clone();dbg!(c);c.capacity()}"#,
		None,
		None,
		"[97, 98, 99, 100]\n4\n",
		None,
	);
	check(
		"clone-converted-chain",
		r#"pub fn main(_){let s="abc";let x=s.into_bytes();let c=x.clone();let d=c.clone();d.len()}"#,
		None,
		None,
		"3\n",
		None,
	);
	check(
		"clone-converted-sealed",
		r#"pub fn main(_){let s="abc";let x=s.into_bytes();let c=x.clone();x.clone()}"#,
		None,
		None,
		"b\"abc\"\n",
		None,
	);
	check(
		"clone-repeat",
		r#"pub fn main(_){let i=0;while i<3{let x=b"abc";let c=x.clone();println!("{}",c.len());i+=1;}42}"#,
		None,
		None,
		"3\n3\n3\n42\n",
		None,
	);
	check(
		"clone-propagate",
		r#"fn f(){let x=b"abc";let c=x.clone();println!("once");Err(42)?;Ok(0)}pub fn main(_){match f(){Err(n)=>n,_=>0}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-async",
		r#"pub async fn main(_){let x=b"abc";let c=x.clone();println!("once");42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-await",
		r#"async fn answer(){42}pub async fn main(_){let x=b"abc";x.clone();println!("once");answer().await}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-async-callee",
		r#"async fn answer(){let x=b"abc";let c=x.clone();println!("once");42}pub async fn main(_){answer().await}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-tail",
		r#"pub fn main(_){let x=b"abc";x.clone()}"#,
		None,
		None,
		"b\"abc\"\n",
		None,
	);
	check(
		"clone-explicit",
		r#"pub fn main(_){println!("once");let x=b"abc";return x.clone()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"clone-unused-original",
		r#"pub fn main(_){let x=b"abc";42}"#,
		None,
		None,
		"42\n",
		None,
	);
	check(
		"clone-control-vec",
		r#"pub fn main(_){let x=[1,2];let c=x.clone();c.len()}"#,
		None,
		None,
		"2\n",
		None,
	);
	check(
		"clone-wildcard",
		r#"pub fn main(_){println!("once");let x=b"abc";let _=x.clone();42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-chain",
		r#"pub fn main(_){println!("once");let x=b"abc";x.clone().len()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"clone-argument",
		r#"fn f(_){42}pub fn main(_){println!("once");let x=b"abc";f(x.clone())}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-block-tail",
		r#"pub fn main(_){println!("once");let x=b"abc";{x.clone()};42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-conditional",
		r#"pub fn main(_){println!("once");let x=b"abc";if true{x.clone()}else{x.clone()}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"clone-nested",
		r#"pub fn main(_){println!("once");let x=b"abc";{x.clone();};42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-nested-held",
		r#"pub fn main(_){println!("once");let x=b"abc";{let c=x.clone();c.len()}}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"clone-closure",
		r#"pub fn main(_){println!("once");let x=b"abc";let f=|| x.clone();42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-arity",
		r#"pub fn main(_){println!("once");let x=b"abc";if false{x.clone(1)};42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-group",
		r#"pub fn main(_){println!("once");let x=b"abc";(x.clone());42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-unsealed-return",
		r#"pub fn main(_){println!("once");let x=b"abc";if true{return x.clone()};42}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"clone-original-escape",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=(x);42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-bad-alias",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=(c);42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-bad-return",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();return c}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"clone-bad-aggregate",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=[c];42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-bad-assign",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c=1;42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-bad-argument",
		r#"fn f(_){42}pub fn main(_){println!("once");let x=b"abc";let c=x.clone();f(c)}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-bad-capture",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let f=|| c.len();f()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"clone-bad-capture-async",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let f=async {c.len()};42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-bad-indirect",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();if false{c()};42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-bad-dead",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();if false{let y=(c);};42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-bad-read-and-escape",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.len();let y=(c);42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-bad-grandchild",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let d=c.clone();return d}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"clone-bad-copy-tail",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.clone()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"clone-bad-copy-chain",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.clone().len()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"clone-converted-bad-tail",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let c=x.clone();c.clone()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"clone-converted-bad-deep",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let c=x.clone();let d=c.clone();return d}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"clone-conversion",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-partial-match",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-push-alias",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};x.push(65);42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-checked-use",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n2\n",
		None,
	);
	check(
		"clone-mixed-literal-first-good",
		r#"pub fn main(_){println!("once");let a=b"a";a.clone();let b=b"b";let alias=(b);42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-mixed-literal-first-bad",
		r#"pub fn main(_){println!("once");let b=b"b";let a=b"a";a.clone();let alias=(b);42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-mixed-conversion-first-good",
		r#"pub fn main(_){println!("once");let s="bc";let a=b"a";a.clone();let b=s.into_bytes();let alias=(b);42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"clone-mixed-conversion-first-bad",
		r#"pub fn main(_){println!("once");let s="bc";let b=s.into_bytes();let a=b"a";a.clone();let alias=(b);42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
}

#[test]
fn local_byte_clone_work_preserves_ordered_effect_prefixes() {
	let root = scratch("local-byte-clone-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){let i=0;while i<20{let x=b"abc";let c=x.clone();println!("{}",i);i+=1;}42}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n42\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn forwarded_byte_lengths_match_the_file_oracle() {
	let check =
		|name: &str, source: &str, refusal: Option<&str>, stdout: &str, column: Option<usize>| {
			let root = scratch(name);
			fs::write(root.join("main.rn"), source).unwrap();
			let budget = "2000000";

			for native in [false, true] {
				let mode = if native { "on" } else { "off" };
				let flags = ["--budget", budget];
				let reference = run(
					&root,
					&[],
					true,
					native,
					&flags,
					&format!("{mode}-reference"),
				);
				let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
				assert_eq!(
					reference.status.code(),
					Some(i32::from(column.is_some())),
					"{name}: {reference:?}"
				);
				assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
				if let Some(position) = column {
					assert!(
						String::from_utf8_lossy(&reference.stderr)
							.contains(&format!("line 1, column {position}:")),
						"{name}: {reference:?}"
					);
				} else {
					assert!(reference.stderr.is_empty(), "{name}: {reference:?}");
				}
				assert_eq!(actual, reference, "{name}: {source}");
				conditional_number_route(&root, native, budget, refusal, &actual);
			}
			fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
		};
	check(
		"length-example",
		r#"fn leaf(){let x=b"ab";x.clone()} fn relay(){leaf()} pub fn main(args){println!("once");relay().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-direct",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-quiet",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){leaf().len()}"#,
		None,
		"2\n",
		None,
	);
	check(
		"length-two",
		r#"fn leaf(){let x=b"ab";x.clone()} fn relay(){leaf()}fn via(){return (relay());}pub fn main(_){println!("once");via().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-three",
		r#"fn leaf(){let x=b"ab";x.clone()} fn relay(){leaf()}fn via(){relay()} fn top(){via()}pub fn main(_){println!("once");top().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-converted",
		r#"fn leaf(){let s="é!";let x=s.into_bytes();x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n3\n",
		None,
	);
	check(
		"length-empty",
		r#"fn leaf(){let x=b"";x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n0\n",
		None,
	);
	check(
		"length-nul",
		r#"fn leaf(){let x=b"a\x00b";x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n3\n",
		None,
	);
	check(
		"length-high",
		r#"fn leaf(){let x=b"\xff\x80";x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-long",
		&r#"fn leaf(){let x=b"PAYLOAD";x.clone()}pub fn main(_){println!("once");leaf().len()}"#
			.replace("PAYLOAD", &"z".repeat(4097)),
		None,
		"once\n4097\n",
		None,
	);
	check(
		"length-spare",
		r#"fn leaf(){let x=b"ab";x.push(99);x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n3\n",
		None,
	);
	check(
		"length-return",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");return (leaf().len());}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-groups",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");(((leaf())).len())}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-held",
		r#"fn leaf(){let x=b"ab";let c=x.clone();x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-export",
		r#"mod inner{fn leaf(){let x=b"ab";x.clone()}pub fn work(args){leaf().len()}}pub use inner::work as main;"#,
		None,
		"2\n",
		None,
	);
	check(
		"length-effects",
		r#"fn arg(){println!("argument");42} fn leaf(n){println!("leaf");let x=b"ab";x.clone()} fn relay(n){println!("relay");leaf(n)} fn top(n){println!("top");relay(n)} pub fn main(_){println!("main");top(arg()).len()}"#,
		None,
		"main\nargument\ntop\nrelay\nleaf\n2\n",
		None,
	);
	check(
		"length-panic",
		r#"fn leaf(){let x=b"ab";x.clone()}fn relay(n){println!("relay");if n==42{panic!("stop")};leaf()}pub fn main(_){println!("once");relay(42).len()}"#,
		None,
		"once\nrelay\n",
		Some(72),
	);
	check(
		"length-script",
		r#"fn leaf(){let x=b"ab";x.clone()}fn len(){println!("len");0}pub fn main(_){len();leaf().len()}"#,
		None,
		"len\n2\n",
		None,
	);
	check(
		"length-member",
		r#"struct S;impl S{fn leaf(self){println!("method");42}}fn leaf(){let x=b"ab";x.clone()}pub fn main(_){S.leaf();leaf().len()}"#,
		None,
		"method\n2\n",
		None,
	);
	check(
		"length-vector",
		r#"fn leaf(){[1,2,3]}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n3\n",
		None,
	);
	check(
		"length-other-type",
		r#"struct S;impl S{fn len(self){17}}fn leaf(){S}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n17\n",
		None,
	);
	check(
		"length-free-len",
		r#"fn len(){9}pub fn main(_){println!("once");len()}"#,
		None,
		"once\n9\n",
		None,
	);
	check(
		"length-observer",
		r#"fn leaf(){let x=b"ab";x.clone()} fn relay(){leaf()}pub fn main(_){println!("once");relay()}"#,
		None,
		"once\nb\"ab\"\n",
		None,
	);
	check(
		"length-local",
		r#"pub fn main(_){println!("once");let x=b"ab";x.len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-clone",
		r#"pub fn main(_){println!("once");let x=b"ab";x.clone().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-capacity",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");leaf().capacity()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-arity",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");leaf().len(1)}"#,
		None,
		"once\n",
		Some(65),
	);
	check(
		"length-parameter",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");leaf().len::<i64>()}"#,
		None,
		"once\n",
		Some(65),
	);
	check(
		"length-arithmetic",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");let n=leaf().len()+1;println!("after");n}"#,
		None,
		"once\nafter\n3\n",
		None,
	);
	check(
		"length-binding",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");let b=leaf();let n=b.len();println!("after");n}"#,
		None,
		"once\nafter\n2\n",
		None,
	);
	check(
		"length-held-length",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");let n=leaf().len();println!("after");n}"#,
		None,
		"once\nafter\n2\n",
		None,
	);
	check(
		"length-argument",
		r#"fn leaf(){let x=b"ab";x.clone()}fn sink(n){println!("after");n}pub fn main(_){println!("once");sink(leaf().len())}"#,
		None,
		"once\nafter\n2\n",
		None,
	);
	check(
		"length-condition",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");if leaf().len()==2{println!("after");1}else{0}}"#,
		None,
		"once\nafter\n1\n",
		None,
	);
	check(
		"length-conditional",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");if true{leaf().len()}else{0}}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-non-tail",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");leaf().len();println!("after");42}"#,
		None,
		"once\nafter\n42\n",
		None,
	);
	check(
		"length-early",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");if true{return leaf().len()};0}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-extra-return",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");if false{return 0};leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-label",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");'a: {leaf().len()}}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-try",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");Some(2)?;leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-second",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");if false{leaf()};leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-token",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");let f=leaf;leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-main-call",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");if false{main(0)};leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-mixed-lit",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");let a=b"bad";let alias=(a);leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-mixed-conv",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");let s="bad";let a=s.into_bytes();let alias=(a);leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-helper",
		r#"fn leaf(){let x=b"ab";x.clone()}fn relay(){leaf().len()}pub fn main(_){println!("once");let n=relay();println!("after");n}"#,
		None,
		"once\nafter\n2\n",
		None,
	);
	check(
		"length-other-caller",
		r#"fn leaf(){let x=b"ab";x.clone()} fn relay(){leaf()}pub fn other(){leaf().len()}pub fn main(_){println!("once");relay().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-other-token",
		r#"fn leaf(){let x=b"ab";x.clone()} fn relay(){leaf()}pub fn other(){relay}pub fn main(_){println!("once");relay().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-other-producer",
		r#"fn leaf(){let x=b"ab";x.clone()}fn other(){let x=b"ab";x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-helper-return",
		r#"fn leaf(){let x=b"ab";x.clone()}fn relay(){if false{return 1};leaf()}pub fn main(_){println!("once");relay().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-async",
		r#"fn leaf(){let x=b"ab";x.clone()}pub async fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-mixed-order",
		r#"fn leaf(){let s="é!";let x=s.into_bytes();x.clone()}pub fn main(_){println!("once");let x=b"bad";let y=(x);leaf().len()}"#,
		None,
		"once\n3\n",
		None,
	);
	check(
		"length-alias",
		r#"fn leaf(){let x=b"ab";let a=(x);x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-cycle",
		r#"fn leaf(){let x=b"ab";x.clone()}fn a(){if true{panic!("cycle")};b()} fn b(){a()}pub fn main(_){println!("once");a().len()}"#,
		None,
		"once\n",
		Some(48),
	);
	check(
		"length-yield",
		r#"fn leaf(){let x=b"ab";x.clone()}fn relay(){yield 1;leaf()}pub fn main(_){println!("once");relay().len()}"#,
		None,
		"once\n",
		Some(91),
	);
	check(
		"length-method-collision",
		r#"struct S;impl S{fn len(self){17}}fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("{}",S.len());leaf().len()}"#,
		None,
		"17\n2\n",
		None,
	);
	check(
		"length-mixed-main-first",
		r#"pub fn main(_){let x=b"bad";let y=(x);leaf().len()}fn leaf(){let x=b"ab";x.clone()}"#,
		None,
		"2\n",
		None,
	);
	check(
		"length-mixed-before",
		r#"pub fn main(_){let s="bad";let a=s.into_bytes();let z=(a);leaf().len()}fn leaf(){let x=b"ab";x.clone()}"#,
		None,
		"2\n",
		None,
	);
	check(
		"length-second-len",
		r#"fn leaf(){let x=b"ab";x.clone()}fn other(){[3]}pub fn main(_){println!("{}",other().len());leaf().len()}"#,
		None,
		"1\n2\n",
		None,
	);
	check(
		"length-helper-try",
		r#"fn leaf(){let x=b"ab";x.clone()}fn relay(){Some(1)?;leaf()}pub fn main(_){println!("once");relay().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-arity-receiver",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");leaf(1).len()}"#,
		None,
		"once\n",
		Some(65),
	);
	check(
		"length-bare-return",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");return leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-explicit-leaf",
		r#"fn leaf(){let x=b"ab";return (x.clone());}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-two-modules",
		r#"mod inner{fn leaf(){let x=b"ab";x.clone()}pub fn work(_){leaf().len()}}mod api{pub use crate::inner::work as run;}pub use api::run as main;"#,
		None,
		"2\n",
		None,
	);
	check(
		"length-wrong-helper",
		r#"fn leaf(){let x=b"ab";x.clone()}fn relay(){leaf(4)}pub fn main(_){println!("once");relay().len()}"#,
		None,
		"once\n",
		Some(44),
	);
	check(
		"length-helper-label",
		r#"fn leaf(){let x=b"ab";x.clone()}fn relay(){'label: {leaf()}}pub fn main(_){println!("once");relay().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-helper-conditional",
		r#"fn leaf(){let x=b"ab";x.clone()}fn relay(){if true{leaf()}else{[]}}pub fn main(_){println!("once");relay().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-holder",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");let n=leaf();println!("after");n.len()}"#,
		None,
		"once\nafter\n2\n",
		None,
	);
	check(
		"length-forwarded-token",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");let f=leaf;f().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-reexport-second",
		r#"mod inner{fn leaf(){let x=b"ab";x.clone()}pub fn work(_){leaf().len()}pub fn other(){work(0)}}pub use inner::work as main;"#,
		None,
		"2\n",
		None,
	);
	check(
		"length-bad-helper-return",
		r#"fn leaf(){let x=b"ab";x.clone()}fn relay(){return leaf();42}pub fn main(_){println!("once");relay().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-mixed-arity",
		r#"fn leaf(){let x=b"ab";x.clone()}fn f(a){1}pub fn main(_){if false{f()};leaf().len()}"#,
		None,
		"2\n",
		None,
	);
	check(
		"length-mixed-method",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){if false{1.no_such_method()};leaf().len()}"#,
		None,
		"2\n",
		None,
	);
	check(
		"length-self-in-main",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");if false{let f=main;};leaf().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-unreachable-leaf",
		r#"fn leaf(){let x=b"ab";x.clone()}fn relay(){[1]}pub fn main(_){println!("once");relay().len()}"#,
		None,
		"once\n1\n",
		None,
	);
	check(
		"length-other-length",
		r#"fn leaf(){let x=b"ab";x.clone()}fn other(){[1,2,3]}pub fn main(_){println!("once");other().len()}"#,
		None,
		"once\n3\n",
		None,
	);
	check(
		"length-method-call",
		r#"fn leaf(){let x=b"ab";x.clone()}struct S;impl S{fn relay(self){leaf()}}pub fn main(_){println!("once");S.relay().len()}"#,
		None,
		"once\n2\n",
		None,
	);
	check(
		"length-formatted",
		r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("{:04}",7);leaf().len()}"#,
		None,
		"0007\n2\n",
		None,
	);
	check(
		"length-formatted-vec",
		r#"fn leaf(){[1,2,3]}pub fn main(_){println!("{:04}",7);leaf().len()}"#,
		None,
		"0007\n3\n",
		None,
	);
}

#[test]
fn forwarded_byte_length_work_preserves_ordered_effect_prefixes() {
	let root = scratch("forwarded-byte-length-work");
	fs::write(
		root.join("main.rn"),
		r#"fn leaf(){let x=b"ab";let i=0;while i<20{println!("{}",i);i+=1;}x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n2\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn byte_self_push_matches_the_file_oracle() {
	let check = |name: &str,
	             source: &str,
	             helper: Option<&str>,
	             refusal: Option<&str>,
	             stdout: &str,
	             column: Option<usize>| {
		let root = scratch(name);
		if let Some(module) = helper {
			fs::write(root.join("helper.rn"), module).unwrap();
		}
		fs::write(root.join("main.rn"), source).unwrap();
		let budget = "2000000";

		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(
				reference.status.code(),
				Some(i32::from(column.is_some())),
				"{name}: {reference:?}"
			);
			assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
			if let Some(position) = column {
				assert!(
					String::from_utf8_lossy(&reference.stderr)
						.contains(&format!("line 1, column {position}:")),
					"{name}: {reference:?}"
				);
			} else {
				assert!(reference.stderr.is_empty(), "{name}: {reference:?}");
			}
			assert_eq!(actual, reference, "{name}: {source}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};
	check(
		"self-push-example",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){let x=b"abc";if false {x.push(x)};x.push(65);42}"#),
		None,
		"once\n42\n",
		None,
	);
	check(
		"self-push-helper-live",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){let x=b"abc";x.push(x);println!("late");42}"#),
		None,
		"once\n",
		Some(29),
	);
	check(
		"self-push-direct",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};x.push(65);42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"self-push-quiet",
		r#"pub fn main(_){let x=b"a";x.push(x);42}"#,
		None,
		None,
		"",
		Some(27),
	);
	check(
		"self-push-length-tail",
		r#"fn foo(v){0} pub fn main(_){let x=b"xy"; x.len(); x.push(x)}"#,
		None,
		None,
		"",
		Some(51),
	);
	check(
		"self-push-literal-dead",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-literal-bare",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(46),
	);
	check(
		"self-push-literal-group",
		r#"pub fn main(_){println!("once");let x=b"abc";(x).push(((x)));println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(46),
	);
	check(
		"self-push-converted-dead",
		r#"pub fn main(_){println!("once");let s="é!";let x=s.into_bytes();if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-converted-bare",
		r#"pub fn main(_){println!("once");let s="é!";let x=s.into_bytes();x.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(65),
	);
	check(
		"self-push-converted-group",
		r#"pub fn main(_){println!("once");let s="é!";let x=s.into_bytes();(x).push(((x)));println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(65),
	);
	check(
		"self-push-copy-dead",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-copy-bare",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();x.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(62),
	);
	check(
		"self-push-copy-group",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();(x).push(((x)));println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(62),
	);
	check(
		"self-push-chain-dead",
		r#"pub fn main(_){println!("once");let z=b"a";let a=z.clone();let x=a.clone();if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n2\n",
		None,
	);
	check(
		"self-push-chain-bare",
		r#"pub fn main(_){println!("once");let z=b"a";let a=z.clone();let x=a.clone();x.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(76),
	);
	check(
		"self-push-chain-group",
		r#"pub fn main(_){println!("once");let z=b"a";let a=z.clone();let x=a.clone();(x).push(((x)));println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(76),
	);
	check(
		"self-push-converted-copy-dead",
		r#"pub fn main(_){println!("once");let s="é!";let a=s.into_bytes();let x=a.clone();if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-converted-copy-bare",
		r#"pub fn main(_){println!("once");let s="é!";let a=s.into_bytes();let x=a.clone();x.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(81),
	);
	check(
		"self-push-converted-copy-group",
		r#"pub fn main(_){println!("once");let s="é!";let a=s.into_bytes();let x=a.clone();(x).push(((x)));println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(81),
	);
	check(
		"self-push-empty",
		r#"pub fn main(_){println!("once");let x=b"";if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n1\n",
		None,
	);
	check(
		"self-push-empty-live",
		r#"pub fn main(_){println!("once");let x=b"";x.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(43),
	);
	check(
		"self-push-nul",
		r#"pub fn main(_){println!("once");let x=b"a\x00b";if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-nul-live",
		r#"pub fn main(_){println!("once");let x=b"a\x00b";x.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(49),
	);
	check(
		"self-push-high",
		r#"pub fn main(_){println!("once");let x=b"\xff\x80";if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"self-push-high-live",
		r#"pub fn main(_){println!("once");let x=b"\xff\x80";x.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(51),
	);
	check("self-push-long", &r#"pub fn main(_){println!("once");let x=b"PAYLOAD";if false {x.push(x)};x.push(65);x.len()}"#.replace("PAYLOAD", &"z".repeat(4097)), None, None, "once\n4098\n", None);
	check(
		"self-push-long-live",
		&r#"pub fn main(_){println!("once");let x=b"PAYLOAD";x.push(x);println!("late");42}"#
			.replace("PAYLOAD", &"z".repeat(4097)),
		None,
		None,
		"once\n",
		Some(4140),
	);
	check(
		"self-push-runtime",
		r#"pub fn main(args){println!("once");let x=b"abc";if args.len()==0{x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-runtime-live",
		r#"pub fn main(args){println!("once");let x=b"abc";if args.len()>0{x.push(x)};println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(65),
	);
	check(
		"self-push-loop",
		r#"pub fn main(_){println!("once");let x=b"abc";let i=0;while i<0{x.push(x);i+=1;}x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-nested",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push({x.push(x);1});println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(54),
	);
	check(
		"self-push-nested-dead",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push({if false {x.push(x)};1});x.push(65);x.len()}"#,
		None,
		None,
		"once\n5\n",
		None,
	);
	check(
		"self-push-beside",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(x.len());x.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(62),
	);
	check(
		"self-push-beside-dead",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};x.push(x.len());x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-async",
		r#"pub async fn main(_){println!("once");let x=b"abc";if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-async-live",
		r#"pub async fn main(_){println!("once");let x=b"abc";x.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(52),
	);
	check(
		"self-push-shadow-self",
		r#"pub fn main(_){println!("once");let x=b"abc";{let x=b"a";if false {x.push(x)};x.push(70);};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-twice",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-read-group",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push((x));println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(46),
	);
	check(
		"self-push-partial-cap",
		r#"pub fn main(_){println!("once");let x=b"a";x.push(98);x.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(55),
	);
	check(
		"self-push-read",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(x.len());x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-integer",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-shadow",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push({let x=65;x});x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-shadow-byte",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push({let x=b"q";x.len()});x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-byte",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(0u8);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-count",
		r#"pub fn main(_){println!("once");let x=b"abc";let n=0;x.push({n+=1;65});n}"#,
		None,
		None,
		"once\n1\n",
		None,
	);
	check(
		"self-push-other-type",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(true);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(46),
	);
	check(
		"self-push-other",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=b"b";x.push(y);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(57),
	);
	check(
		"self-push-group-other",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=b"b";x.push(((y)));println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(57),
	);
	check(
		"self-push-other-dead",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=b"b";if false{x.push(y)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-copy-arg",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=x.clone();x.push(y);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(62),
	);
	check(
		"self-push-original-arg",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=x.clone();y.push(x);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(62),
	);
	check(
		"self-push-alias",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=x;x.push(y);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(54),
	);
	check(
		"self-push-alias-receiver",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=(x);y.push(y);println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(56),
	);
	check(
		"self-push-same-name",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push({let x=b"b";x});println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(46),
	);
	check(
		"self-push-block",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push({x});println!("late");42}"#,
		None,
		None,
		"once\n",
		Some(46),
	);
	check(
		"self-push-two",
		r#"pub fn main(_){println!("once");let x=b"abc";if false{x.push(x,1)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-zero",
		r#"pub fn main(_){println!("once");let x=b"abc";if false{x.push()};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-parameter",
		r#"pub fn main(_){println!("once");let x=b"abc";if false{x.push::<i64>(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-capture",
		r#"pub fn main(_){println!("once");let x=b"abc";let f=|| x.len();f()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"self-push-async-capture",
		r#"pub fn main(_){println!("once");let x=b"abc";let f=async {x.len()};42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"self-push-escape",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};let a=(x);a.len()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"self-push-escape-first",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=(x);if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-reverse",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};let c=x.clone();let y=(c);42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"self-push-copy-escape",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();if false{c.push(c)};return c}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"self-push-return",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};return x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"self-push-unreachable",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};if false{let y=(x);};42}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"self-push-partial-match",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"self-push-self-partial",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"self-push-self-capture",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};let f=|| x.len();f()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"self-push-bad-after-live",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(x);let y=(x);42}"#,
		None,
		None,
		"once\n",
		Some(46),
	);
	check(
		"self-push-pass",
		r#"fn foo(_){println!("called");1}pub fn main(_){println!("once");let x=b"abc";x.push({foo(x);1});x.len()}"#,
		None,
		None,
		"once\ncalled\n4\n",
		None,
	);
	check(
		"self-push-self-pass",
		r#"fn foo(_){println!("called");1}pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};foo(x)}"#,
		None,
		None,
		"once\ncalled\n1\n",
		None,
	);
	check(
		"self-push-nested-pass",
		r#"fn foo(_){println!("called");1}pub fn main(_){println!("once");let x=b"abc";x.push({if false {x.push(x)};foo(x);1});x.len()}"#,
		None,
		None,
		"once\ncalled\n4\n",
		None,
	);
	check(
		"self-push-mixed-lit",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};let y=b"bad";let z=(y);x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-mixed-conv",
		r#"pub fn main(_){println!("once");let s="é!";let x=s.into_bytes();if false {x.push(x)};let t="bad";let y=t.into_bytes();let z=(y);x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-mixed-lit-conv",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};let t="bad";let y=t.into_bytes();let z=(y);x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-mixed-conv-lit",
		r#"pub fn main(_){println!("once");let s="é!";let x=s.into_bytes();if false {x.push(x)};let y=b"bad";let z=(y);x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-mixed-copy",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();if false {x.push(x)};let y=b"bad";let z=(y);x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-mixed-before",
		r#"pub fn main(_){println!("once");let y=b"bad";let z=(y);let x=b"abc";if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
	check(
		"self-push-mixed-earlier-conv",
		r#"pub fn main(_){println!("once");let t="bad";let y=t.into_bytes();let z=(y);let x=b"abc";if false {x.push(x)};x.push(65);x.len()}"#,
		None,
		None,
		"once\n4\n",
		None,
	);
}

#[test]
fn byte_self_push_work_preserves_ordered_effect_prefixes() {
	let root = scratch("byte-self-push-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};let i=0;while i<20{println!("{}",i);i+=1;}x.push(65);x.len()}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n4\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn byte_match_returns_follow_the_file_oracle() {
	let check = |name: &str,
	             source: &str,
	             helper: Option<&str>,
	             refusal: Option<&str>,
	             stdout: &str,
	             column: Option<usize>| {
		let root = scratch(name);
		if let Some(module) = helper {
			fs::write(root.join("helper.rn"), module).unwrap();
		}
		fs::write(root.join("main.rn"), source).unwrap();
		let budget = "2000000";

		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(
				reference.status.code(),
				Some(i32::from(column.is_some())),
				"{name}: {reference:?}"
			);
			assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
			if let Some(position) = column {
				assert!(
					String::from_utf8_lossy(&reference.stderr)
						.contains(&format!("line 1, column {position}:")),
					"{name}: {reference:?}"
				);
			} else {
				assert!(reference.stderr.is_empty(), "{name}: {reference:?}");
			}
			assert_eq!(actual, reference, "{name}: {source}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};
	check(
		"byte-match-example",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){let x=b"abc";match x {b"abc"=>42,_=>x}}"#),
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-helper-miss",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){let x=b"abc";match x {b"xyz"=>42,_=>x}}"#),
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-direct",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-self-partial",
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-quiet",
		r#"pub fn main(_){let x=b"abc";match x {b"xyz"=>42,_=>x}}"#,
		None,
		None,
		"b\"abc\"\n",
		None,
	);
	check(
		"byte-match-returned",
		r#"pub fn main(_){println!("once");let x=b"abc";return (match x {b"xyz"=>42,_=>x});}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-groups",
		r#"pub fn main(_){println!("once");let x=b"abc";return ((match ((x)) {b"abc"=>((17)),_=>((x))}))}"#,
		None,
		None,
		"once\n17\n",
		None,
	);
	check(
		"byte-match-one",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}fn relay(){leaf()}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-two",
		r#"fn leaf(){let a=b"abc";let x=a.clone();match x {b"xyz"=>42,_=>x}}fn relay(){leaf()}fn top(){return (relay());}pub fn main(_){println!("once");top()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-export",
		r#"mod inner{fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn work(_){leaf()}}pub use inner::work as main;"#,
		None,
		None,
		"42\n",
		None,
	);
	check(
		"byte-match-effects",
		r#"fn arg(){println!("argument");42}fn leaf(n){println!("leaf");let s="abc";let x=s.into_bytes();x.push(n);match x {b"abc"=>42,_=>x}}fn relay(n){println!("relay");leaf(n)}fn top(n){println!("top");relay(n)}pub fn main(_){println!("main");top(arg())}"#,
		None,
		None,
		"main\nargument\ntop\nrelay\nleaf\nb\"abc*\"\n",
		None,
	);
	check(
		"byte-match-panic",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(
			r#"pub fn value(){let x=b"abc";if x.len()==3{panic!("stop")};println!("late");match x {b"abc"=>42,_=>x}}"#,
		),
		None,
		"once\n",
		Some(43),
	);
	check(
		"byte-match-self-error",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(x);println!("late");match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n",
		Some(46),
	);
	check(
		"byte-match-negative",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>-42,_=>x}}"#,
		None,
		None,
		"once\n-42\n",
		None,
	);
	check(
		"byte-match-unsigned",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>18446744073709551615u64,_=>x}}"#,
		None,
		None,
		"once\n18446744073709551615\n",
		None,
	);
	check(
		"byte-match-byte",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>b'A',_=>x}}"#,
		None,
		None,
		"once\n65\n",
		None,
	);
	check(
		"byte-match-signed",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42i64,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-suffix",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>255u8,_=>x}}"#,
		None,
		None,
		"once\n255\n",
		None,
	);
	check(
		"byte-match-grouped",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>(((1u64))),_=>x}}"#,
		None,
		None,
		"once\n1\n",
		None,
	);
	check(
		"byte-match-multi-first",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>-9,b"abcd"=>18446744073709551615u64,b"b"=>0,_=>(x)}}"#,
		None,
		None,
		"once\n-9\n",
		None,
	);
	check(
		"byte-match-multi-second",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(100);match x {b"abc"=>-9,b"abcd"=>18446744073709551615u64,b"b"=>0,_=>(x)}}"#,
		None,
		None,
		"once\n18446744073709551615\n",
		None,
	);
	check(
		"byte-match-multi-miss",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(255);match x {b"abc"=>-9,b"abcd"=>18446744073709551615u64,b"b"=>0,_=>(x)}}"#,
		None,
		None,
		"once\nb\"abc\\xff\"\n",
		None,
	);
	check(
		"byte-match-runtime-hit",
		r#"pub fn main(args){println!("once");let x=b"abc";if args.len()==0{x.push(100)};match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-runtime-miss",
		r#"pub fn main(args){println!("once");let x=b"abc";if args.len()>0{x.push(100)};match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"abcd\"\n",
		None,
	);
	check(
		"byte-match-empty",
		r#"pub fn main(_){println!("once");let x=b"";match x {b"xyz"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"\"\n",
		None,
	);
	check(
		"byte-match-empty-hit",
		r#"pub fn main(_){println!("once");let x=b"";match x {b""=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-nul",
		r#"pub fn main(_){println!("once");let x=b"a\x00b";match x {b"xyz"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"a\\x00b\"\n",
		None,
	);
	check(
		"byte-match-nul-hit",
		r#"pub fn main(_){println!("once");let x=b"a\x00b";match x {b"a\x00b"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-high",
		r#"pub fn main(_){println!("once");let x=b"\xff\x80";match x {b"xyz"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"\\xff\\x80\"\n",
		None,
	);
	check(
		"byte-match-high-hit",
		r#"pub fn main(_){println!("once");let x=b"\xff\x80";match x {b"\xff\x80"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-long",
		&r#"pub fn main(_){println!("once");let x=b"PAYLOAD";match x {b"xyz"=>42,_=>x}}"#
			.replace("PAYLOAD", &"z".repeat(4097)),
		None,
		None,
		&"once\nb\"PAYLOAD\"\n".replace("PAYLOAD", &"z".repeat(4097)),
		None,
	);
	check(
		"byte-match-long-hit",
		&r#"pub fn main(_){println!("once");let x=b"PAYLOAD";match x {b"PAYLOAD"=>42,_=>x}}"#
			.replace("PAYLOAD", &"z".repeat(4097)),
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-conversion-hit",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-conversion-miss",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();match x {b"xyz"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-copy-hit",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-copy-miss",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();match x {b"xyz"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-copy-twice-hit",
		r#"pub fn main(_){println!("once");let a=b"abc";let c=a.clone();let x=c.clone();match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-copy-twice-miss",
		r#"pub fn main(_){println!("once");let a=b"abc";let c=a.clone();let x=c.clone();match x {b"xyz"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-converted-copy-hit",
		r#"pub fn main(_){println!("once");let s="abc";let a=s.into_bytes();let x=a.clone();match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-converted-copy-miss",
		r#"pub fn main(_){println!("once");let s="abc";let a=s.into_bytes();let x=a.clone();match x {b"xyz"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-utf8",
		r#"pub fn main(_){println!("once");let s="é!";let x=s.into_bytes();match x {b"xyz"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"\\xc3\\xa9!\"\n",
		None,
	);
	check(
		"byte-match-read",
		r#"pub fn main(_){println!("once");let x=b"abc";println!("{}",x.len());println!("{}",x.capacity());x.push(100);match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n3\n3\nb\"abcd\"\n",
		None,
	);
	check(
		"byte-match-shadow",
		r#"pub fn main(_){println!("once");let x=b"abc";{let x=b"b";x.push(99);};match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-mutate",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();a.push(121);x.push(122);match x {b"xyz"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"abcz\"\n",
		None,
	);
	check(
		"byte-match-push-to-match",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(100);match x {b"abcd"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-integers",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>0}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-clone",
		r#"pub fn main(_){println!("once");let x=b"abc";x.clone()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-length",
		r#"fn leaf(){let x=b"abc";x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"byte-match-nonbyte",
		r#"pub fn main(_){println!("once");let x=2;match x {1=>42,_=>x}}"#,
		None,
		None,
		"once\n2\n",
		None,
	);
	check(
		"byte-match-discard",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>0};x.len()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"byte-match-method",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>x.len()}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-only",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {_=>x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-guard",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc" if true=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-wild-guard",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_ if true=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-wild-first",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {_=>x,b"abc"=>42}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-binding",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {v=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-other-pattern",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {1=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-literal-block",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>{42},_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-expression",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>1+2,_=>x}}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"byte-match-float",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>1.0,_=>x}}"#,
		None,
		None,
		"once\n1.0\n",
		None,
	);
	check(
		"byte-match-read-body",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>x.len(),_=>x}}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"byte-match-read-arg",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>x,_=>x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-bool",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>true,_=>x}}"#,
		None,
		None,
		"once\ntrue\n",
		None,
	);
	check(
		"byte-match-block",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>{x}}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-method-body",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>x.clone()}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-clone-wildcard",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();match x {b"abc"=>42,_=>c}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-second-local",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=b"abc";match x {b"abc"=>42,_=>y}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-alias",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=(x);match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-capture",
		r#"pub fn main(_){println!("once");let x=b"abc";let f=||x.len();match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-other-use",
		r#"pub fn main(_){println!("once");let x=b"abc";if false{let a=(x);};match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-copy-veto",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=(c);match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-not-tail",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>x};println!("after");42}"#,
		None,
		None,
		"once\nafter\n42\n",
		None,
	);
	check(
		"byte-match-held",
		r#"pub fn main(_){println!("once");let x=b"abc";let v=match x {b"abc"=>42,_=>x};v}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-branch",
		r#"pub fn main(_){println!("once");let x=b"abc";if true{match x {b"abc"=>42,_=>x}}else{0}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-nested",
		r#"pub fn main(_){println!("once");let x=b"abc";{match x {b"abc"=>42,_=>x}}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-return-early",
		r#"pub fn main(_){println!("once");let x=b"abc";if false{return 1};match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-forward-use",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=match x {b"abc"=>42,_=>x};match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-try",
		r#"pub fn main(_){println!("once");let x=b"abc";Some(1)?;match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-no-pattern",
		r#"pub fn main(_){println!("once");let x=b"abc";x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		None,
	);
	check(
		"byte-match-other-binding",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=b"abc";match x {b"abc"=>42,_=>a}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-async",
		r#"pub async fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-async-helper",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub async fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-len",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n",
		Some(82),
	);
	check(
		"byte-match-len-forward",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}fn relay(){leaf()}pub fn main(_){println!("once");relay().len()}"#,
		None,
		None,
		"once\n",
		Some(100),
	);
	check(
		"byte-match-capacity",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");leaf().capacity()}"#,
		None,
		None,
		"once\n",
		Some(82),
	);
	check(
		"byte-match-bound",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");let v=leaf();println!("after");v}"#,
		None,
		None,
		"once\nafter\n42\n",
		None,
	);
	check(
		"byte-match-argument",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}fn sink(n){println!("sink");n}pub fn main(_){println!("once");sink(leaf())}"#,
		None,
		None,
		"once\nsink\n42\n",
		None,
	);
	check(
		"byte-match-condition",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");if leaf()==42{1}else{2}}"#,
		None,
		None,
		"once\n1\n",
		None,
	);
	check(
		"byte-match-expression-use",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");leaf()+1}"#,
		None,
		None,
		"once\n43\n",
		None,
	);
	check(
		"byte-match-conditional",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");if true{leaf()}else{1}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-extra-call",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");if false{leaf()};leaf()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-token",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");let f=leaf;leaf()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-call-main",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");if false{main(0)};leaf()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-token-main",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");if false{let f=main;};leaf()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-extra-return",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");if false{return 1};leaf()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-label",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");'a: {leaf()}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-wrong-arity",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");leaf(4)}"#,
		None,
		None,
		"once\n",
		Some(82),
	);
	check(
		"byte-match-bad-copy",
		r#"fn leaf(){let a=b"abc";let x=a.clone();match x {b"xyz"=>42,_=>x}}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"byte-match-bad-conv",
		r#"fn leaf(){let s="abc";let x=s.into_bytes();match x {b"xyz"=>42,_=>x}}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"byte-match-bad-conv-copy",
		r#"fn leaf(){let s="abc";let a=s.into_bytes();let x=a.clone();match x {b"xyz"=>42,_=>x}}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		None,
	);
	check(
		"byte-match-extra-caller",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}fn relay(){leaf()}pub fn other(){leaf()}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-forward-token",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}fn relay(){leaf()}pub fn other(){relay}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-two-producers",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}fn other(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-clone-pair",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}fn other(){let y=b"a";y.clone()}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-cycle",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}fn a(){if true{panic!("stop")};b()}fn b(){a()}pub fn main(_){println!("once");a()}"#,
		None,
		None,
		"once\n",
		Some(65),
	);
	check(
		"byte-match-yield",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}fn relay(){yield 1;leaf()}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\n<::std::ops::generator::Generator>\n",
		None,
	);
	check(
		"byte-match-bad-forward",
		r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}fn relay(){if false{return 1};leaf()}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-main-alias",
		r#"mod inner{fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}pub fn work(_){leaf()}pub fn other(){work(0)}}pub use inner::work as main;"#,
		None,
		None,
		"42\n",
		None,
	);
	check(
		"byte-match-shift-lit",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=b"bad";let z=(y);match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-shift-conv",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=b"bad";let z=(y);match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-shift-copy",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let t="bad";let y=t.into_bytes();let z=(y);match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-shift-lit-conv",
		r#"pub fn main(_){println!("once");let x=b"abc";let t="bad";let y=t.into_bytes();let z=(y);match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
	check(
		"byte-match-earlier",
		r#"pub fn main(_){println!("once");let y=b"bad";let z=(y);let x=b"abc";match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		None,
	);
}

#[test]
fn byte_match_work_preserves_ordered_effect_prefixes() {
	let root = scratch("byte-match-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){println!("once");let x=b"abc";let i=0;while i<20{println!("{}",i);i+=1;}match x {b"xyz"=>42,_=>x}}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\nb\"abc\"\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn direct_byte_returns_match_the_file_oracle() {
	let budget = "2000000";
	let check = |name: &str,
	             source: &str,
	             module: Option<&str>,
	             refusal: Option<&str>,
	             stdout: &str,
	             stderr: &str| {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		if let Some(helper) = module {
			fs::write(root.join("helper.rn"), helper).unwrap();
		}
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(
				reference.status.code(),
				Some(i32::from(!stderr.is_empty())),
				"{name}: {reference:?}"
			);
			assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
			assert_eq!(
				reference.stderr,
				stderr.replace("$ROOT", root.to_str().unwrap()).as_bytes(),
				"{name}"
			);
			assert_eq!(actual, reference, "{name}: {source}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};
	let long = "z".repeat(4097);
	check(
		"direct-return",
		r#"pub fn main(_){println!("once");let x=b"abc";return x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-statement",
		r#"pub fn main(_){println!("once");let x=b"abc";return x;}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-groups",
		r#"pub fn main(_){println!("once");let x=b"abc";(((x)))}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-group-return",
		r#"pub fn main(_){println!("once");let x=b"abc";return ((x));}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-quiet",
		r#"pub fn main(_){let x=b"abc";x}"#,
		None,
		None,
		"b\"abc\"\n",
		"",
	);
	check(
		"direct-module",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){println!("value");let x=b"abc";x}"#),
		None,
		"once\nvalue\nb\"abc\"\n",
		"",
	);
	check(
		"direct-one",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(
			r#"pub fn value(){println!("value");leaf()}fn leaf(){println!("leaf");let a=b"abc";let x=a.clone();x}"#,
		),
		None,
		"once\nvalue\nleaf\nb\"abc\"\n",
		"",
	);
	check(
		"direct-two",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(
			r#"pub fn value(){println!("value");top()}fn top(){println!("top");return (leaf());}fn leaf(){println!("leaf");let a=b"abc";let x=a.clone();x}"#,
		),
		None,
		"once\nvalue\ntop\nleaf\nb\"abc\"\n",
		"",
	);
	check(
		"direct-export",
		r#"mod inner{fn leaf(){let x=b"abc";x}pub fn work(_){leaf()}}pub use inner::work as main;"#,
		None,
		None,
		"b\"abc\"\n",
		"",
	);
	check(
		"direct-effects",
		r#"fn arg(){println!("argument");42}fn leaf(n){println!("leaf");let s="abc";let x=s.into_bytes();x.push(n);x}fn relay(n){println!("relay");leaf(n)}fn top(n){println!("top");relay(n)}pub fn main(_){println!("main");top(arg())}"#,
		None,
		None,
		"main\nargument\ntop\nrelay\nleaf\nb\"abc*\"\n",
		"",
	);
	check(
		"direct-panic",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){let x=b"abc";if x.len()==3{panic!("stop")};println!("late");x}"#),
		None,
		"once\n",
		"runtime error at $ROOT/helper.rn, line 1, column 43: Panicked: stop\n  pub fn value(){let x=b\"abc\";if x.len()==3{panic!(\"stop\")};println!(\"late\");x}\n                                            ^\n",
	);
	check(
		"direct-self-error",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(x);println!("late");x}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Expected number type, but found `std::bytes::Bytes`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x.push(x);println!(\"late\");x}\n                                               ^\n",
	);
	check(
		"direct-runtime-hit",
		r#"pub fn main(args){println!("once");let x=b"abc";if args.len()==0{x.push(100)};x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-runtime-miss",
		r#"pub fn main(args){println!("once");let x=b"abc";if args.len()>0{x.push(100)};x}"#,
		None,
		None,
		"once\nb\"abcd\"\n",
		"",
	);
	check(
		"direct-empty",
		r#"pub fn main(_){println!("once");let x=b"";x}"#,
		None,
		None,
		"once\nb\"\"\n",
		"",
	);
	check(
		"direct-nul",
		r#"pub fn main(_){println!("once");let x=b"a\x00b";x}"#,
		None,
		None,
		"once\nb\"a\\x00b\"\n",
		"",
	);
	check(
		"direct-high",
		r#"pub fn main(_){println!("once");let x=b"\xff\x80";x}"#,
		None,
		None,
		"once\nb\"\\xff\\x80\"\n",
		"",
	);
	check(
		"direct-long",
		&format!("pub fn main(_){{println!(\"once\");let x=b\"{long}\";x}}"),
		None,
		None,
		&format!("once\nb\"{long}\"\n"),
		"",
	);
	check(
		"direct-conversion",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-copy",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-copy-twice",
		r#"pub fn main(_){println!("once");let a=b"abc";let c=a.clone();let x=c.clone();x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-converted-copy",
		r#"pub fn main(_){println!("once");let s="abc";let a=s.into_bytes();let x=a.clone();x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-utf8",
		r#"pub fn main(_){println!("once");let s="é!";let x=s.into_bytes();x}"#,
		None,
		None,
		"once\nb\"\\xc3\\xa9!\"\n",
		"",
	);
	check(
		"direct-read",
		r#"pub fn main(_){println!("once");let x=b"abc";println!("{}",x.len());println!("{}",x.capacity());x.push(0);x.push(255);x}"#,
		None,
		None,
		"once\n3\n3\nb\"abc\\x00\\xff\"\n",
		"",
	);
	check(
		"direct-shadow",
		r#"pub fn main(_){println!("once");let x=b"abc";{let x=7;println!("{}",x);};x}"#,
		None,
		None,
		"once\n7\nb\"abc\"\n",
		"",
	);
	check(
		"direct-mutate",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();a.push(121);x.push(122);x}"#,
		None,
		None,
		"once\nb\"abcz\"\n",
		"",
	);
	check(
		"direct-pair-x",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=b"def";x.push(49);y.push(50);x}"#,
		None,
		None,
		"once\nb\"abc1\"\n",
		"",
	);
	check(
		"direct-pair-y",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=b"def";x.push(49);y.push(50);y}"#,
		None,
		None,
		"once\nb\"def2\"\n",
		"",
	);
	check(
		"direct-clone",
		r#"pub fn main(_){println!("once");let x=b"abc";x.clone()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-match",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"direct-miss",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"z"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-scalar",
		r#"pub fn main(_){println!("once");let x=42;x}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"direct-scalar-shadow",
		r#"pub fn main(_){println!("once");let x=b"abc";let x=42;x}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"direct-copy-shadow",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let x=42;x}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"direct-string",
		r#"pub fn main(_){println!("once");let x="abc";x}"#,
		None,
		None,
		"once\n\"abc\"\n",
		"",
	);
	check(
		"direct-vec",
		r#"pub fn main(_){println!("once");let x=[1,2];x}"#,
		None,
		None,
		"once\n[1, 2]\n",
		"",
	);
	check(
		"direct-unrelated",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=7;y}"#,
		None,
		None,
		"once\n7\n",
		"",
	);
	check(
		"direct-length-read",
		r#"pub fn main(_){println!("once");let x=b"abc";x.len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"direct-length",
		r#"fn leaf(){let x=b"abc";x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"direct-parameter",
		r#"pub fn main(args){args}"#,
		None,
		None,
		"[\"sentinel\", \"--engine=legacy\"]\n",
		"",
	);
	check(
		"direct-only",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {_=>x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-block",
		r#"pub fn main(_){println!("once");let x=b"abc";{x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-method",
		r#"pub fn main(_){println!("once");let x=b"abc";x.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"direct-tuple",
		r#"pub fn main(_){println!("once");let x=b"abc";(x,)}"#,
		None,
		None,
		"once\n(b\"abc\",)\n",
		"",
	);
	check(
		"direct-alias",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=(x);y}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-capture",
		r#"pub fn main(_){println!("once");let x=b"abc";let f=||x.len();x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-other-use",
		r#"pub fn main(_){println!("once");let x=b"abc";if false{let a=(x);};x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-copy-veto",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=(c);x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-bad-copy",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=(c);c}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-branch",
		r#"pub fn main(_){println!("once");let x=b"abc";if true{x}else{x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-early",
		r#"pub fn main(_){println!("once");let x=b"abc";if true{return x};42}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-return-early",
		r#"pub fn main(_){println!("once");let x=b"abc";if false{return 1};x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-try",
		r#"pub fn main(_){println!("once");let x=b"abc";Some(1)?;x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-labeled",
		r#"pub fn main(_){println!("once");let x=b"abc";'a: {42};x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-copy-clone",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.clone()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-shadow-alias",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=(x);let x=b"b";x}"#,
		None,
		None,
		"once\nb\"b\"\n",
		"",
	);
	check(
		"direct-arg",
		r#"fn sink(n){n}pub fn main(_){println!("once");let x=b"abc";sink(x)}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-async",
		r#"pub async fn main(_){println!("once");let x=b"abc";x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-async-helper",
		r#"fn leaf(){let x=b"abc";x}pub async fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-len",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"direct-len-forward",
		r#"fn leaf(){let x=b"abc";x}fn relay(){leaf()}pub fn main(_){println!("once");relay().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"direct-capacity",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");leaf().capacity()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"direct-bound",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");let v=leaf();println!("after");v}"#,
		None,
		None,
		"once\nafter\nb\"abc\"\n",
		"",
	);
	check(
		"direct-argument",
		r#"fn leaf(){let x=b"abc";x}fn sink(n){println!("sink");n}pub fn main(_){println!("once");sink(leaf())}"#,
		None,
		None,
		"once\nsink\nb\"abc\"\n",
		"",
	);
	check(
		"direct-conditional",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");if true{leaf()}else{1}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-extra-call",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");if false{leaf()};leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-token",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");let f=leaf;leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-call-main",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");if false{main(0)};leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-token-main",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");if false{let f=main;};leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-extra-return",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");if false{return 1};leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-label",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");'a: {leaf()}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-label-before",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");'a: {42};leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-wrong-arity",
		r#"fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");leaf(4)}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 58: Wrong number of arguments 1, expected 0\n  fn leaf(){let x=b\"abc\";x}pub fn main(_){println!(\"once\");leaf(4)}\n                                                           ^\n",
	);
	check(
		"direct-bad-seal-copy",
		r#"fn leaf(){let a=b"abc";let x=a.clone();x}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"direct-bad-use-copy",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=(x);x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-bad-seal-conv",
		r#"fn leaf(){let s="abc";let x=s.into_bytes();x}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"direct-bad-use-conv",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=(x);x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-bad-seal-conv-copy",
		r#"fn leaf(){let s="abc";let a=s.into_bytes();let x=a.clone();x}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"direct-bad-use-conv-copy",
		r#"pub fn main(_){println!("once");let s="abc";let a=s.into_bytes();let x=a.clone();let y=(x);x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-extra-caller",
		r#"fn leaf(){let x=b"abc";x}fn relay(){leaf()}pub fn other(){leaf()}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-forward-token",
		r#"fn leaf(){let x=b"abc";x}fn relay(){leaf()}pub fn other(){relay}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-clone-pair-first",
		r#"fn leaf(){let x=b"abc";x}fn other(){let s="abc";let x=s.into_bytes();x.clone()}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-clone-pair-last",
		r#"fn other(){let s="abc";let x=s.into_bytes();x.clone()}fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-match-pair-first",
		r#"fn leaf(){let x=b"abc";x}fn other(){let s="abc";let x=s.into_bytes();match x {b"z"=>42,_=>x}}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-match-pair-last",
		r#"fn other(){let s="abc";let x=s.into_bytes();match x {b"z"=>42,_=>x}}fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-direct-pair-first",
		r#"fn leaf(){let x=b"abc";x}fn other(){let s="abc";let x=s.into_bytes();x}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-direct-pair-last",
		r#"fn other(){let s="abc";let x=s.into_bytes();x}fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-cycle",
		r#"fn leaf(){let x=b"abc";x}fn a(){if true{panic!("stop")};b()}fn b(){a()}pub fn main(_){println!("once");a()}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 41: Panicked: stop\n  fn leaf(){let x=b\"abc\";x}fn a(){if true{panic!(\"stop\")};b()}fn b(){a()}pub fn main(_){println!(\"once\");a()}\n                                          ^\n",
	);
	check(
		"direct-yield",
		r#"fn leaf(){let x=b"abc";x}fn relay(){yield 1;leaf()}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\n<::std::ops::generator::Generator>\n",
		"",
	);
	check(
		"direct-bad-forward",
		r#"fn leaf(){let x=b"abc";x}fn relay(){if false{return 1};leaf()}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-main-alias",
		r#"mod inner{fn leaf(){let x=b"abc";x}pub fn work(_){leaf()}pub fn other(){work(0)}}pub use inner::work as main;"#,
		None,
		None,
		"b\"abc\"\n",
		"",
	);
	check(
		"direct-shift-lit",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=b"bad";let z=(y);x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-shift-conv",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=b"bad";let z=(y);x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-shift-copy",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let t="bad";let y=t.into_bytes();let z=(y);x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-shift-lit-conv",
		r#"pub fn main(_){println!("once");let x=b"abc";let t="bad";let y=t.into_bytes();let z=(y);x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-earlier",
		r#"pub fn main(_){println!("once");let y=b"bad";let z=(y);let x=b"abc";x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-other-clone-first",
		r#"fn leaf(){let x=b"abc";x}fn other(){let s="abc";let x=s.into_bytes();x.clone()}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-other-clone-last",
		r#"fn other(){let s="abc";let x=s.into_bytes();x.clone()}fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-other-match-first",
		r#"fn leaf(){let x=b"abc";x}fn other(){let s="abc";let x=s.into_bytes();match x {b"z"=>42,_=>x}}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-other-match-last",
		r#"fn other(){let s="abc";let x=s.into_bytes();match x {b"z"=>42,_=>x}}fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-other-direct-first",
		r#"fn leaf(){let x=b"abc";x}fn other(){let s="abc";let x=s.into_bytes();x}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-other-direct-last",
		r#"fn other(){let s="abc";let x=s.into_bytes();x}fn leaf(){let x=b"abc";x}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-parameter-shadow",
		r#"pub fn main(x){println!("once");let y=b"x";x}"#,
		None,
		None,
		"once\n[\"sentinel\", \"--engine=legacy\"]\n",
		"",
	);
	check(
		"direct-sibling-conversion",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=b"ok";y}"#,
		None,
		None,
		"once\nb\"ok\"\n",
		"",
	);
	check(
		"direct-two-types",
		r#"pub fn main(_){println!("once");let x=b"abc";let s="ok";let y=s.into_bytes();y.len();x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-bad-sibling",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let other=(c);let y=b"ok";y}"#,
		None,
		None,
		"once\nb\"ok\"\n",
		"",
	);
	check(
		"direct-copy-both",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();x.push(0);x.push(255);a.push(98);x}"#,
		None,
		None,
		"once\nb\"abc\\x00\\xff\"\n",
		"",
	);
	check(
		"direct-return-sibling",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.push(0);x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"direct-int-read",
		r#"pub fn main(_){println!("once");let x=b"abc";x.len();x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);

	// Without the two trailing arguments supplied by run, the other branch must run.
	for (name, source, expected) in [
		(
			"empty-runtime-hit",
			r#"pub fn main(args){println!("once");let x=b"abc";if args.len()==0{x.push(100)};x}"#,
			"once\nb\"abcd\"\n",
		),
		(
			"empty-runtime-miss",
			r#"pub fn main(args){println!("once");let x=b"abc";if args.len()>0{x.push(100)};x}"#,
			"once\nb\"abc\"\n",
		),
	] {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		for mode in ["off", "on"] {
			let oracle = file_oracle::fixture(
				"stock",
				env!("CARGO_MANIFEST_DIR"),
				env!("CARGO_BIN_EXE_rnx"),
			);
			let cli = Path::new(env!("CARGO_BIN_EXE_rnx"));
			for (exe, debug) in [(oracle, false), (cli, false), (cli, true)] {
				let mut command = Command::new("/usr/bin/timeout");
				command.args(["--kill-after=2s", "60s"]).arg(exe).args([
					"--color=never",
					"run",
					&format!("--native={mode}"),
					"--budget",
					budget,
				]);
				if debug {
					command.arg("--debug-engine");
				}
				let output = command
					.arg(root.join("main.rn"))
					.stdin(Stdio::null())
					.env("RNX_CONFIG", "")
					.current_dir(&root)
					.output()
					.unwrap();
				assert!(output.status.success(), "{output:?}");
				assert_eq!(output.stdout, expected.as_bytes());
				let selection = if debug {
					format!("rnx: engine=execution native-requested={mode}\n")
				} else {
					String::new()
				};
				assert_eq!(output.stderr, selection.as_bytes());
			}
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	}
}

#[test]
fn byte_return_work_preserves_ordered_effect_prefixes() {
	let root = scratch("byte-return-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){println!("once");let x=b"abc";let i=0;while i<20{println!("{}",i);i+=1;}x}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\nb\"abc\"\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn literal_byte_returns_match_the_file_oracle() {
	let budget = "2000000";
	let check = |name: &str,
	             source: &str,
	             module: Option<&str>,
	             refusal: Option<&str>,
	             stdout: &str,
	             stderr: &str| {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		if let Some(helper) = module {
			fs::write(root.join("helper.rn"), helper).unwrap();
		}
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(
				reference.status.code(),
				Some(i32::from(!stderr.is_empty())),
				"{name}: {reference:?}"
			);
			assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
			assert_eq!(
				reference.stderr,
				stderr.replace("$ROOT", root.to_str().unwrap()).as_bytes(),
				"{name}"
			);
			assert_eq!(actual, reference, "{name}: {source}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};
	check(
		"literal-example",
		r#"pub fn main(_){println!("once");b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-return",
		r#"pub fn main(_){println!("once");return b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-statement",
		r#"pub fn main(_){println!("once");return b"abc";}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-groups",
		r#"pub fn main(_){println!("once");(((b"abc")))}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-group-return",
		r#"pub fn main(_){println!("once");return ((b"abc"));}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-quiet",
		r#"pub fn main(_){b"abc"}"#,
		None,
		None,
		"b\"abc\"\n",
		"",
	);
	check(
		"literal-module",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){println!("value");b"abc"}"#),
		None,
		"once\nvalue\nb\"abc\"\n",
		"",
	);
	check(
		"literal-one",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(
			r#"pub fn value(){println!("value");leaf()}fn leaf(){println!("leaf");return (b"abc");}"#,
		),
		None,
		"once\nvalue\nleaf\nb\"abc\"\n",
		"",
	);
	check(
		"literal-two",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(
			r#"pub fn value(){println!("value");top()}fn top(){println!("top");return (leaf());}fn leaf(){println!("leaf");return (b"abc");}"#,
		),
		None,
		"once\nvalue\ntop\nleaf\nb\"abc\"\n",
		"",
	);
	check(
		"literal-export",
		r#"mod inner{fn leaf(){b"abc"}pub fn work(_){leaf()}}pub use inner::work as main;"#,
		None,
		None,
		"b\"abc\"\n",
		"",
	);
	check(
		"literal-effects",
		r#"fn arg(){println!("argument");42}fn leaf(n){println!("leaf");println!("{}",n);b"abc"}fn relay(n){println!("relay");leaf(n)}fn top(n){println!("top");relay(n)}pub fn main(_){println!("main");top(arg())}"#,
		None,
		None,
		"main\nargument\ntop\nrelay\nleaf\n42\nb\"abc\"\n",
		"",
	);
	check(
		"literal-panic",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(
			r#"pub fn value(){let x=b"abc";if x.len()==3{panic!("stop")};println!("late");b"abc"}"#,
		),
		None,
		"once\n",
		"runtime error at $ROOT/helper.rn, line 1, column 43: Panicked: stop\n  pub fn value(){let x=b\"abc\";if x.len()==3{panic!(\"stop\")};println!(\"late\");b\"abc\"}\n                                            ^\n",
	);
	check(
		"literal-self-error",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(x);println!("late");b"abc"}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Expected number type, but found `std::bytes::Bytes`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x.push(x);println!(\"late\");b\"abc\"}\n                                               ^\n",
	);
	check(
		"literal-runtime-hit",
		r#"pub fn main(args){println!("once");if args.len()>0{println!("branch")};b"abc"}"#,
		None,
		None,
		"once\nbranch\nb\"abc\"\n",
		"",
	);
	check(
		"literal-runtime-miss",
		r#"pub fn main(args){println!("once");if args.len()==0{println!("branch")};b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-empty",
		r#"pub fn main(_){println!("once");b""}"#,
		None,
		None,
		"once\nb\"\"\n",
		"",
	);
	check(
		"literal-nul",
		r#"pub fn main(_){println!("once");b"a\x00b"}"#,
		None,
		None,
		"once\nb\"a\\x00b\"\n",
		"",
	);
	check(
		"literal-high",
		r#"pub fn main(_){println!("once");b"\xff\x80"}"#,
		None,
		None,
		"once\nb\"\\xff\\x80\"\n",
		"",
	);
	check(
		"literal-unescaped",
		r#"pub fn main(_){println!("once");b"é"}"#,
		None,
		None,
		"once\nb\"\\xc3\\xa9\"\n",
		"",
	);
	check(
		"literal-escaped",
		r#"pub fn main(_){println!("once");b"\xc3\xa9"}"#,
		None,
		None,
		"once\nb\"\\xc3\\xa9\"\n",
		"",
	);
	check(
		"literal-mixed",
		r#"pub fn main(_){println!("once");b"é\n"}"#,
		None,
		None,
		"once\nb\"\\xe9\\x0a\"\n",
		"",
	);
	check(
		"literal-escapes",
		r#"pub fn main(_){println!("once");b"\n\r\t\\\""}"#,
		None,
		None,
		"once\nb\"\\x0a\\x0d\\x09\\\\\\\"\"\n",
		"",
	);
	check(
		"literal-discard",
		r#"pub fn main(_){println!("once");b"abc";b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-live",
		r#"pub fn main(_){println!("once");let x=b"abc";b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-read",
		r#"pub fn main(_){println!("once");let x=b"abc";println!("{}",x.len());b"abc"}"#,
		None,
		None,
		"once\n3\nb\"abc\"\n",
		"",
	);
	check(
		"literal-push",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(100);b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-copy",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=x.clone();y.push(100);b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-match-first",
		r#"pub fn main(_){println!("once");match b"abc"{b"abc"=>1,_=>2};b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-bound",
		r#"pub fn main(_){println!("once");let x=b"abc";x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-converted",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-clone",
		r#"pub fn main(_){println!("once");let x=b"abc";x.clone()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-match",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"z"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-hit",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>x}}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"literal-scalar",
		r#"pub fn main(_){println!("once");42}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"literal-byte",
		r#"pub fn main(_){println!("once");b'a'}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"literal-length-read",
		r#"pub fn main(_){println!("once");let x=b"abc";x.len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"literal-statement-only",
		r#"pub fn main(_){println!("once");b"abc";42}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"literal-scrutinee",
		r#"pub fn main(_){println!("once");match b"abc" {b"abc"=>42,_=>0}}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"literal-string",
		r#"pub fn main(_){println!("once");"abc"}"#,
		None,
		None,
		"once\n\"abc\"\n",
		"",
	);
	check(
		"literal-length",
		r#"fn leaf(){let x=b"abc";x.clone()}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"literal-wildcard",
		r#"pub fn main(_){println!("once");let _=b"abc";42}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"literal-same-bad",
		r#"pub fn main(_){println!("once");let _=b"abc";b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-block",
		r#"pub fn main(_){println!("once");{b"abc"}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-method",
		r#"pub fn main(_){println!("once");b"abc".len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"literal-tuple",
		r#"pub fn main(_){println!("once");(b"abc",42)}"#,
		None,
		None,
		"once\n(b\"abc\", 42)\n",
		"",
	);
	check(
		"literal-alias",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=(x);y}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-capture",
		r#"pub fn main(_){println!("once");let f=||b"abc";f()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-dead",
		r#"pub fn main(_){println!("once");if false{let _=b"abc";};b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-branch",
		r#"pub fn main(_){println!("once");if true{b"abc"}else{b"abc"}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-early",
		r#"pub fn main(_){println!("once");if true{return b"abc"};42}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-return-early",
		r#"pub fn main(_){println!("once");if false{return 1};b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-try",
		r#"pub fn main(_){println!("once");Some(1)?;b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-labeled",
		r#"pub fn main(_){println!("once");'a: {42};b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-comparison",
		r#"pub fn main(_){println!("once");b"abc"==b"abc"}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"literal-ctor",
		r#"pub fn main(_){println!("once");std::bytes::Bytes::new()}"#,
		None,
		None,
		"once\nb\"\"\n",
		"",
	);
	check(
		"literal-conversion",
		r#"pub fn main(_){println!("once");let s="abc";s.into_bytes()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-is-empty",
		r#"pub fn main(_){println!("once");let x=b"abc";x.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"literal-index",
		r#"pub fn main(_){println!("once");let x=b"abc";x[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"literal-sibling",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=(x);b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-vec",
		r#"pub fn main(_){println!("once");[b"abc"]}"#,
		None,
		None,
		"once\n[b\"abc\"]\n",
		"",
	);
	check(
		"literal-nonfinal",
		r#"pub fn main(_){println!("once");return b"abc";42}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-const",
		r#"pub fn main(_){println!("once");const X=b"abc";X}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-arg",
		r#"fn sink(n){n}pub fn main(_){println!("once");sink(b"abc")}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-async",
		r#"pub async fn main(_){println!("once");b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-async-helper",
		r#"fn leaf(){b"abc"}pub async fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-len",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"literal-len-forward",
		r#"fn leaf(){b"abc"}fn relay(){leaf()}pub fn main(_){println!("once");relay().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"literal-capacity",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");leaf().capacity()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"literal-bind",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");let v=leaf();println!("after");v}"#,
		None,
		None,
		"once\nafter\nb\"abc\"\n",
		"",
	);
	check(
		"literal-argument",
		r#"fn leaf(){b"abc"}fn sink(n){println!("sink");n}pub fn main(_){println!("once");sink(leaf())}"#,
		None,
		None,
		"once\nsink\nb\"abc\"\n",
		"",
	);
	check(
		"literal-conditional",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");if true{leaf()}else{1}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-extra-call",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");if false{leaf()};leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-token",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");let f=leaf;leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-call-main",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");if false{main(0)};leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-token-main",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");if false{let f=main;};leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-extra-return",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");if false{return 1};leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-label",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");'a: {leaf()}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-label-before",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");'a: {42};leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-wrong-arity",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");leaf(4)}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 50: Wrong number of arguments 1, expected 0\n  fn leaf(){b\"abc\"}pub fn main(_){println!(\"once\");leaf(4)}\n                                                   ^\n",
	);
	check(
		"literal-extra-caller",
		r#"fn leaf(){b"abc"}fn relay(){leaf()}pub fn other(){leaf()}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-forward-token",
		r#"fn leaf(){b"abc"}fn relay(){leaf()}pub fn other(){relay}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-clone-pair-first-leaf",
		r#"fn leaf(){b"abc"}fn other(){let x=b"abc";x.clone()}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-clone-pair-first-other",
		r#"fn leaf(){b"abc"}fn other(){let x=b"abc";x.clone()}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-clone-pair-last-leaf",
		r#"fn other(){let x=b"abc";x.clone()}fn leaf(){b"abc"}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-clone-pair-last-other",
		r#"fn other(){let x=b"abc";x.clone()}fn leaf(){b"abc"}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-match-pair-first-leaf",
		r#"fn leaf(){b"abc"}fn other(){let x=b"abc";match x {b"z"=>42,_=>x}}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-match-pair-first-other",
		r#"fn leaf(){b"abc"}fn other(){let x=b"abc";match x {b"z"=>42,_=>x}}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-match-pair-last-leaf",
		r#"fn other(){let x=b"abc";match x {b"z"=>42,_=>x}}fn leaf(){b"abc"}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-match-pair-last-other",
		r#"fn other(){let x=b"abc";match x {b"z"=>42,_=>x}}fn leaf(){b"abc"}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-direct-pair-first-leaf",
		r#"fn leaf(){b"abc"}fn other(){let x=b"abc";x}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-direct-pair-first-other",
		r#"fn leaf(){b"abc"}fn other(){let x=b"abc";x}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-direct-pair-last-leaf",
		r#"fn other(){let x=b"abc";x}fn leaf(){b"abc"}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-direct-pair-last-other",
		r#"fn other(){let x=b"abc";x}fn leaf(){b"abc"}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-converted-pair-first-leaf",
		r#"fn leaf(){b"abc"}fn other(){let s="abc";let x=s.into_bytes();x}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-converted-pair-first-other",
		r#"fn leaf(){b"abc"}fn other(){let s="abc";let x=s.into_bytes();x}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-converted-pair-last-leaf",
		r#"fn other(){let s="abc";let x=s.into_bytes();x}fn leaf(){b"abc"}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-converted-pair-last-other",
		r#"fn other(){let s="abc";let x=s.into_bytes();x}fn leaf(){b"abc"}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-literal-pair-first-leaf",
		r#"fn leaf(){b"abc"}fn other(){b"d"}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-literal-pair-first-other",
		r#"fn leaf(){b"abc"}fn other(){b"d"}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"d\"\n",
		"",
	);
	check(
		"literal-literal-pair-last-leaf",
		r#"fn other(){b"d"}fn leaf(){b"abc"}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-literal-pair-last-other",
		r#"fn other(){b"d"}fn leaf(){b"abc"}pub fn main(_){println!("once");other()}"#,
		None,
		None,
		"once\nb\"d\"\n",
		"",
	);
	check(
		"literal-cycle",
		r#"fn leaf(){b"abc"}fn a(){if true{panic!("stop")};b()}fn b(){a()}pub fn main(_){println!("once");a()}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Panicked: stop\n  fn leaf(){b\"abc\"}fn a(){if true{panic!(\"stop\")};b()}fn b(){a()}pub fn main(_){println!(\"once\");a()}\n                                  ^\n",
	);
	check(
		"literal-yield",
		r#"fn leaf(){b"abc"}fn relay(){yield 1;leaf()}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\n<::std::ops::generator::Generator>\n",
		"",
	);
	check(
		"literal-yield-body",
		r#"fn leaf(){yield 1;b"abc"}pub fn main(_){println!("once");leaf()}"#,
		None,
		None,
		"once\n<::std::ops::generator::Generator>\n",
		"",
	);
	check(
		"literal-bad-forward",
		r#"fn leaf(){b"abc"}fn relay(){if false{return 1};leaf()}pub fn main(_){println!("once");relay()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"literal-main-alias",
		r#"mod inner{fn leaf(){b"abc"}pub fn work(_){leaf()}pub fn other(){work(0)}}pub use inner::work as main;"#,
		None,
		None,
		"b\"abc\"\n",
		"",
	);
	check(
		"literal-shift-after",
		r#"pub fn main(_){println!("once");f();b"abc"}fn f(){println!("{:x}",255);}"#,
		None,
		None,
		"once\nff\nb\"abc\"\n",
		"",
	);
	check(
		"literal-shift-before",
		r#"fn f(){println!("{:x}",255);}pub fn main(_){println!("once");f();b"abc"}"#,
		None,
		None,
		"once\nff\nb\"abc\"\n",
		"",
	);
	check(
		"literal-earlier",
		r#"pub fn main(_){println!("once");println!("{:x}",255);b"abc"}"#,
		None,
		None,
		"once\nff\nb\"abc\"\n",
		"",
	);

	let text = "abcd".repeat(1025);
	for n in (0..=9).chain([4095, 4096, 4097]) {
		let bytes = &text[..n];
		check(
			&format!("literal-size-{n}"),
			&format!(r#"pub fn main(_){{println!("once");b"{bytes}"}}"#),
			None,
			None,
			&format!("once\nb\"{bytes}\"\n"),
			"",
		);
	}

	// Without the two trailing arguments supplied by run, the other branch must run.
	for (name, source, expected) in [
		(
			"literal-empty-runtime-hit",
			r#"pub fn main(args){println!("once");if args.len()>0{println!("branch")};b"abc"}"#,
			"once\nb\"abc\"\n",
		),
		(
			"literal-empty-runtime-miss",
			r#"pub fn main(args){println!("once");if args.len()==0{println!("branch")};b"abc"}"#,
			"once\nbranch\nb\"abc\"\n",
		),
	] {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		for mode in ["off", "on"] {
			let oracle = file_oracle::fixture(
				"stock",
				env!("CARGO_MANIFEST_DIR"),
				env!("CARGO_BIN_EXE_rnx"),
			);
			let cli = Path::new(env!("CARGO_BIN_EXE_rnx"));
			for (exe, debug) in [(oracle, false), (cli, false), (cli, true)] {
				let mut command = Command::new("/usr/bin/timeout");
				command.args(["--kill-after=2s", "60s"]).arg(exe).args([
					"--color=never",
					"run",
					&format!("--native={mode}"),
					"--budget",
					budget,
				]);
				if debug {
					command.arg("--debug-engine");
				}
				let output = command
					.arg(root.join("main.rn"))
					.stdin(Stdio::null())
					.env("RNX_CONFIG", "")
					.current_dir(&root)
					.output()
					.unwrap();
				assert!(output.status.success(), "{output:?}");
				assert_eq!(output.stdout, expected.as_bytes());
				let selection = if debug {
					format!("rnx: engine=execution native-requested={mode}\n")
				} else {
					String::new()
				};
				assert_eq!(output.stderr, selection.as_bytes());
			}
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	}
}

#[test]
fn literal_return_work_preserves_ordered_effect_prefixes() {
	let root = scratch("literal-return-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){println!("once");let i=0;while i<20{println!("{}",i);i+=1;}b"abc"}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\nb\"abc\"\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn byte_size_queries_match_the_file_oracle() {
	let budget = "2000000";
	let check = |name: &str,
	             source: &str,
	             module: Option<&str>,
	             refusal: Option<&str>,
	             stdout: &str,
	             stderr: &str| {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		if let Some(helper) = module {
			fs::write(root.join("helper.rn"), helper).unwrap();
		}
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(
				reference.status.code(),
				Some(i32::from(!stderr.is_empty())),
				"{name}: {reference:?}"
			);
			assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
			assert_eq!(
				reference.stderr,
				stderr.replace("$ROOT", root.to_str().unwrap()).as_bytes(),
				"{name}"
			);
			assert_eq!(actual, reference, "{name}: {source}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};

	for n in (0..=9).chain([4095, 4096, 4097]) {
		let bytes = "a".repeat(n);
		for method in ["len", "capacity", "is_empty"] {
			let value = if method == "is_empty" {
				(n == 0).to_string()
			} else {
				n.to_string()
			};
			check(
				&format!("size-{method}-{n}"),
				&format!(r#"pub fn main(_){{println!("once");b"{bytes}".{method}()}}"#),
				None,
				None,
				&format!("once\n{value}\n"),
				"",
			);
		}
	}
	check(
		"size-len-binary",
		r#"pub fn main(_){println!("once");(((b"\x00\xff"))).len()}"#,
		None,
		None,
		"once\n2\n",
		"",
	);
	check(
		"size-capacity-binary",
		r#"pub fn main(_){println!("once");(((b"\x00\xff"))).capacity()}"#,
		None,
		None,
		"once\n2\n",
		"",
	);
	check(
		"size-is_empty-binary",
		r#"pub fn main(_){println!("once");(((b"\x00\xff"))).is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-bound0",
		r#"pub fn main(_){println!("once");let x=b"";x.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-clone0",
		r#"pub fn main(_){println!("once");let a=b"";let x=a.clone();x.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-chain0",
		r#"pub fn main(_){println!("once");let a=b"";let b=a.clone();let x=b.clone();x.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-converted0",
		r#"pub fn main(_){println!("once");let s="";let x=s.into_bytes();x.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-converted-clone0",
		r#"pub fn main(_){println!("once");let s="";let b=s.into_bytes();let x=b.clone();x.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-bound1",
		r#"pub fn main(_){println!("once");let x=b"abc";x.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-clone1",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();x.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-chain1",
		r#"pub fn main(_){println!("once");let a=b"abc";let b=a.clone();let x=b.clone();x.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-converted1",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();x.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-converted-clone1",
		r#"pub fn main(_){println!("once");let s="abc";let b=s.into_bytes();let x=b.clone();x.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-grouped",
		r#"pub fn main(_){println!("once");let x=b"";((x)).is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-grow",
		r#"pub fn main(_){println!("once");let x=b"";let c=x.clone();x.push(1);(x.is_empty(),c.is_empty(),x.capacity(),x.len())}"#,
		None,
		None,
		"once\n(false, true, 8, 1)\n",
		"",
	);
	check(
		"size-push",
		r#"pub fn main(_){println!("once");let x=b"";x.push(if x.is_empty(){1}else{2});x.len()}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"size-guard",
		r#"pub fn main(_){println!("once");let x=b"";match x {b"" if x.is_empty()=>1,_=>0}}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"size-and",
		r#"pub fn main(_){println!("once");let x=b"";x.is_empty() && b"a".len()==1u64}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-tuple",
		r#"pub fn main(_){println!("once");let x=b"";(x.is_empty(),b"a".len(),b"a".capacity())}"#,
		None,
		None,
		"once\n(true, 1, 1)\n",
		"",
	);
	check(
		"size-condition",
		r#"pub fn main(_){println!("once");if b"".is_empty(){1}else{2}}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"size-effects",
		r#"pub fn main(_){println!("once");println!("before");let n=b"abc".len();println!("{}",n);b"a".len();println!("after");42}"#,
		None,
		None,
		"once\nbefore\n3\nafter\n42\n",
		"",
	);
	check(
		"size-panic",
		r#"pub fn main(_){println!("once");b"abc".capacity();panic!("stop")}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 51: Panicked: stop\n  pub fn main(_){println!(\"once\");b\"abc\".capacity();panic!(\"stop\")}\n                                                    ^\n",
	);
	check(
		"size-loop",
		r#"pub fn main(_){println!("once");let n=0u64;let i=0;while i<3{n+=b"ab".len();i+=1;}n}"#,
		None,
		None,
		"once\n6\n",
		"",
	);
	check(
		"size-discard",
		r#"pub fn main(_){println!("once");b"a".len();42}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"size-dead",
		r#"pub fn main(_){println!("once");let x=b"";if false{x.is_empty();}42}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"size-reserve",
		r#"pub fn main(_){println!("once");let s=String::with_capacity(42);let x=s.into_bytes();(x.is_empty(),x.capacity())}"#,
		None,
		None,
		"once\n(true, 42)\n",
		"",
	);
	check(
		"size-seal",
		r#"pub fn main(_){println!("once");let x=b"";x.is_empty();x}"#,
		None,
		None,
		"once\nb\"\"\n",
		"",
	);
	check(
		"size-seal-copy",
		r#"pub fn main(_){println!("once");let x=b"";x.is_empty();x.clone()}"#,
		None,
		None,
		"once\nb\"\"\n",
		"",
	);
	check(
		"size-seal-literal",
		r#"pub fn main(_){println!("once");b"".len();b"a"}"#,
		None,
		None,
		"once\nb\"a\"\n",
		"",
	);
	check(
		"size-seal-match",
		r#"pub fn main(_){println!("once");let x=b"";x.is_empty();match x{b"a"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"\"\n",
		"",
	);
	check(
		"size-methods-len",
		r#"pub fn main(_){println!("once");(b"".len(),b"abc".len(),b"\x80\xff".len())}"#,
		None,
		None,
		"once\n(0, 3, 2)\n",
		"",
	);
	check(
		"size-methods-empty",
		r#"pub fn main(_){println!("once");(b"".is_empty(),b"a".is_empty())}"#,
		None,
		None,
		"once\n(true, false)\n",
		"",
	);
	check(
		"size-script",
		r#"fn is_empty(){false}pub fn main(_){println!("once");is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-script-mixed",
		r#"fn is_empty(){false}pub fn main(_){println!("once");let x=b"";(x.is_empty(),is_empty())}"#,
		None,
		None,
		"once\n(true, false)\n",
		"",
	);
	check(
		"size-method",
		r#"struct S;impl S{fn is_empty(self){false}}pub fn main(_){println!("once");S.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-method-mixed",
		r#"struct S;impl S{fn is_empty(self){false}}pub fn main(_){println!("once");let x=b"";(x.is_empty(),S.is_empty())}"#,
		None,
		None,
		"once\n(true, false)\n",
		"",
	);
	check(
		"size-len-cap",
		r#"pub fn main(_){println!("once");let x=b"";(x.len(),x.capacity())}"#,
		None,
		None,
		"once\n(0, 0)\n",
		"",
	);
	check(
		"size-grown",
		r#"pub fn main(_){println!("once");let x=b"";x.push(1);(x.len(),x.capacity())}"#,
		None,
		None,
		"once\n(1, 8)\n",
		"",
	);
	check(
		"size-reserved",
		r#"pub fn main(_){println!("once");let s=String::with_capacity(42);let x=s.into_bytes();(x.len(),x.capacity())}"#,
		None,
		None,
		"once\n(0, 42)\n",
		"",
	);
	check(
		"size-shadow",
		r#"pub fn main(_){println!("once");let x=b"";let x=[];x.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-match",
		r#"pub fn main(_){println!("once");match b"a"{b"a"=>1,_=>0}}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"size-returned",
		r#"pub fn main(_){println!("once");b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"size-vector",
		r#"pub fn main(_){println!("once");[1].is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-string",
		r#"pub fn main(_){println!("once");"abc".is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-sealed",
		r#"fn leaf(){let x=b"abc";x.clone()}fn relay(){leaf()}pub fn main(_){println!("once");relay().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"size-first",
		r#"pub fn main(_){println!("once");let x=b"a";x.first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"size-last",
		r#"pub fn main(_){println!("once");let x=b"a";x.last()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"size-index",
		r#"pub fn main(_){println!("once");let x=b"a";x[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"size-clear",
		r#"pub fn main(_){println!("once");let x=b"a";x.clear();x.len()}"#,
		None,
		None,
		"once\n0\n",
		"",
	);
	check(
		"size-other",
		r#"pub fn main(_){println!("once");let x=b"a";x.pop()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"size-arity",
		r#"pub fn main(_){println!("once");let x=b"a";x.is_empty(1)}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 44: Wrong number of arguments 2, expected 1\n  pub fn main(_){println!(\"once\");let x=b\"a\";x.is_empty(1)}\n                                             ^\n",
	);
	check(
		"size-alias",
		r#"pub fn main(_){println!("once");let x=b"a";let y=(x);y.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-computed",
		r#"pub fn main(_){println!("once");let x=b"a";x.clone().is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-computed-len",
		r#"pub fn main(_){println!("once");let x=b"a";x.clone().len()}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"size-dead-alias",
		r#"pub fn main(_){println!("once");let x=b"a";if false{let y=(x);}x.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-capture",
		r#"pub fn main(_){println!("once");let x=b"a";let f=|| x.is_empty();f()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-host",
		r#"pub fn main(_){println!("once");let x=b"a";dbg!([x]);42}"#,
		None,
		None,
		"once\n[[97]]\n42\n",
		"",
	);
	check(
		"size-veto",
		r#"pub fn main(_){println!("once");let x=b"a";let y=x.clone();let z=y.clone();if false{let q=(z);}x.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-store",
		r#"pub fn main(_){println!("once");let x=b"a";x=b"c";x.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-direct-arity",
		r#"pub fn main(_){println!("once");b"a".len(0)}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Wrong number of arguments 2, expected 1\n  pub fn main(_){println!(\"once\");b\"a\".len(0)}\n                                  ^\n",
	);
	check(
		"size-cap-arity",
		r#"pub fn main(_){println!("once");b"a".capacity(1)}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Wrong number of arguments 2, expected 1\n  pub fn main(_){println!(\"once\");b\"a\".capacity(1)}\n                                  ^\n",
	);
	check(
		"size-computed-convert",
		r#"pub fn main(_){println!("once");let s="a";s.into_bytes().is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-constructor",
		r#"pub fn main(_){println!("once");let x=Bytes::new();x.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-direct-first",
		r#"pub fn main(_){println!("once");b"ab".first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"size-direct-index",
		r#"pub fn main(_){println!("once");b"ab"[1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"size-branch",
		r#"pub fn main(_){println!("once");(if true{b""}else{b"a"}).len()}"#,
		None,
		None,
		"once\n0\n",
		"",
	);
	check(
		"size-literal-clone",
		r#"pub fn main(_){println!("once");b"a".clone().len()}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"size-const",
		r#"const X=b"a";pub fn main(_){println!("once");X.is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-call-len",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");leaf().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"size-call-is_empty",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");leaf().is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-call-capacity",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");leaf().capacity()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"size-sync-main-literal",
		r#"pub fn main(_){println!("once");b"abc".capacity()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"size-async-main-literal",
		r#"pub async fn main(_){println!("once");b"abc".capacity()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"size-sync-helper-literal",
		r#"pub fn main(_){println!("once");f()}fn f(){b"abc".capacity()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"size-async-helper-literal",
		r#"pub async fn main(_){println!("once");f()}fn f(){b"abc".capacity()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"size-sync-main-local",
		r#"pub fn main(_){println!("once");let x=b"";x.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-async-main-local",
		r#"pub async fn main(_){println!("once");let x=b"";x.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-sync-helper-local",
		r#"pub fn main(_){println!("once");f()}fn f(){let x=b"";x.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-async-helper-local",
		r#"pub async fn main(_){println!("once");f()}fn f(){let x=b"";x.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-module",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){b"a".len()}"#),
		None,
		"once\n1\n",
		"",
	);
	check(
		"size-shift-literal-before",
		r#"fn f(){println!("{:x}",255);}pub fn main(_){println!("once");b"abc".len();f();42}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"size-shift-literal-after",
		r#"pub fn main(_){println!("once");b"abc".len();f();42}fn f(){println!("{:x}",255);}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"size-shift-local-before",
		r#"fn f(){println!("{:x}",255);}pub fn main(_){println!("once");let x=b"";x.is_empty();f();42}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"size-shift-local-after",
		r#"pub fn main(_){println!("once");let x=b"";x.is_empty();f();42}fn f(){println!("{:x}",255);}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"size-earlier",
		r#"pub fn main(_){println!("once");println!("{:x}",255);b"abc".len()}"#,
		None,
		None,
		"once\nff\n3\n",
		"",
	);
	check(
		"size-literal-method",
		r#"pub fn main(_){println!("once");b"abc".len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"size-clone-after",
		r#"pub fn main(_){println!("once");let x=b"";x.push(1);let c=x.clone();(x.is_empty(),c.is_empty())}"#,
		None,
		None,
		"once\n(false, false)\n",
		"",
	);
	check(
		"size-two-reads",
		r#"pub fn main(_){println!("once");b"abc".capacity();b"abc".len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"size-bad-seal",
		r#"fn leaf(){let x=b"abc";x.is_empty();x}pub fn main(_){println!("once");leaf().is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-mixed-veto",
		r#"pub fn main(_){println!("once");let x=b"";x.is_empty();x.first()}"#,
		None,
		None,
		"once\nNone\n",
		"",
	);
	check(
		"size-method-arity",
		r#"pub fn main(_){println!("once");b"abc".is_empty(1)}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Wrong number of arguments 2, expected 1\n  pub fn main(_){println!(\"once\");b\"abc\".is_empty(1)}\n                                  ^\n",
	);
	check(
		"size-conversion-control",
		r#"pub fn main(_){println!("once");let s="a";s.into_bytes()}"#,
		None,
		None,
		"once\nb\"a\"\n",
		"",
	);
	check(
		"size-computed-cap",
		r#"pub fn main(_){println!("once");let x=b"a";x.clone().capacity()}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"size-computed-method",
		r#"pub fn main(_){println!("once");let x=b"a";let c=x.clone();c.clone().is_empty()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"size-cross-type",
		r#"pub fn main(_){println!("once");let x=[];let y=x.clone();y.is_empty()}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-arena-equality",
		r#"pub fn main(_){println!("once");b"".len()==0}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-arena-equality-control",
		r#"pub fn main(_){println!("once");let x=b"";x.len()==0}"#,
		None,
		None,
		"once\ntrue\n",
		"",
	);
	check(
		"size-arena-empty",
		r#"pub fn main(){b"".len()==0}"#,
		None,
		None,
		"",
		"runtime error (no source position is available for this fault): Wrong number of arguments 1, expected 0\n",
	);
	check(
		"size-arena-veto",
		r#"pub fn main(){b"".first()}"#,
		None,
		None,
		"",
		"runtime error (no source position is available for this fault): Wrong number of arguments 1, expected 0\n",
	);
	check(
		"size-arena-control",
		r#"pub fn main(){let x=b"";x.len()==0}"#,
		None,
		None,
		"",
		"runtime error (no source position is available for this fault): Wrong number of arguments 1, expected 0\n",
	);
}

#[test]
fn byte_size_work_preserves_ordered_effect_prefixes() {
	let root = scratch("byte-size-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){println!("once");let i=0;while i<20{println!("{}",i);i+=1;}b"abc".len()}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n3\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn byte_end_reads_match_the_file_oracle() {
	let budget = "2000000";
	let check = |name: &str,
	             source: &str,
	             module: Option<&str>,
	             refusal: Option<&str>,
	             stdout: &str,
	             stderr: &str| {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		if let Some(helper) = module {
			fs::write(root.join("helper.rn"), helper).unwrap();
		}
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(
				reference.status.code(),
				Some(i32::from(!stderr.is_empty())),
				"{name}: {reference:?}"
			);
			assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
			assert_eq!(
				reference.stderr,
				stderr.replace("$ROOT", root.to_str().unwrap()).as_bytes(),
				"{name}"
			);
			assert_eq!(actual, reference, "{name}: {source}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};

	for n in (0..=9).chain([4095, 4096, 4097]) {
		let bytes = "a".repeat(n);
		for method in ["first", "last"] {
			let value = if n == 0 { "None" } else { "Some(97)" };
			check(
				&format!("end-{method}-{n}"),
				&format!(r#"pub fn main(_){{println!("once");b"{bytes}".{method}()}}"#),
				None,
				None,
				&format!("once\n{value}\n"),
				"",
			);
		}
	}
	check(
		"end-first-byte0",
		r#"pub fn main(_){println!("once");(((b"\x00"))).first()}"#,
		None,
		None,
		"once\nSome(0)\n",
		"",
	);
	check(
		"end-first-byte128",
		r#"pub fn main(_){println!("once");(((b"\x80"))).first()}"#,
		None,
		None,
		"once\nSome(128)\n",
		"",
	);
	check(
		"end-first-byte255",
		r#"pub fn main(_){println!("once");(((b"\xff"))).first()}"#,
		None,
		None,
		"once\nSome(255)\n",
		"",
	);
	check(
		"end-last-byte0",
		r#"pub fn main(_){println!("once");(((b"\x00"))).last()}"#,
		None,
		None,
		"once\nSome(0)\n",
		"",
	);
	check(
		"end-last-byte128",
		r#"pub fn main(_){println!("once");(((b"\x80"))).last()}"#,
		None,
		None,
		"once\nSome(128)\n",
		"",
	);
	check(
		"end-last-byte255",
		r#"pub fn main(_){println!("once");(((b"\xff"))).last()}"#,
		None,
		None,
		"once\nSome(255)\n",
		"",
	);
	check(
		"end-bound0",
		r#"pub fn main(_){println!("once");let x=b"";(x.first(),x.last())}"#,
		None,
		None,
		"once\n(None, None)\n",
		"",
	);
	check(
		"end-clone0",
		r#"pub fn main(_){println!("once");let a=b"";let x=a.clone();(x.first(),x.last())}"#,
		None,
		None,
		"once\n(None, None)\n",
		"",
	);
	check(
		"end-chain0",
		r#"pub fn main(_){println!("once");let a=b"";let b=a.clone();let x=b.clone();(x.first(),x.last())}"#,
		None,
		None,
		"once\n(None, None)\n",
		"",
	);
	check(
		"end-converted0",
		r#"pub fn main(_){println!("once");let s="";let x=s.into_bytes();(x.first(),x.last())}"#,
		None,
		None,
		"once\n(None, None)\n",
		"",
	);
	check(
		"end-converted-clone0",
		r#"pub fn main(_){println!("once");let s="";let b=s.into_bytes();let x=b.clone();(x.first(),x.last())}"#,
		None,
		None,
		"once\n(None, None)\n",
		"",
	);
	check(
		"end-bound1",
		r#"pub fn main(_){println!("once");let x=b"abc";(x.first(),x.last())}"#,
		None,
		None,
		"once\n(Some(97), Some(99))\n",
		"",
	);
	check(
		"end-clone1",
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();(x.first(),x.last())}"#,
		None,
		None,
		"once\n(Some(97), Some(99))\n",
		"",
	);
	check(
		"end-chain1",
		r#"pub fn main(_){println!("once");let a=b"abc";let b=a.clone();let x=b.clone();(x.first(),x.last())}"#,
		None,
		None,
		"once\n(Some(97), Some(99))\n",
		"",
	);
	check(
		"end-converted1",
		r#"pub fn main(_){println!("once");let s="é";let x=s.into_bytes();(x.first(),x.last())}"#,
		None,
		None,
		"once\n(Some(195), Some(169))\n",
		"",
	);
	check(
		"end-converted-clone1",
		r#"pub fn main(_){println!("once");let s="é";let b=s.into_bytes();let x=b.clone();(x.first(),x.last())}"#,
		None,
		None,
		"once\n(Some(195), Some(169))\n",
		"",
	);
	check(
		"end-grouped",
		r#"pub fn main(_){println!("once");let x=b"";(((x))).first()}"#,
		None,
		None,
		"once\nNone\n",
		"",
	);
	check(
		"end-grow",
		r#"pub fn main(_){println!("once");let x=b"";let c=x.clone();x.push(255);(x.first(),x.last(),c.first(),c.last())}"#,
		None,
		None,
		"once\n(Some(255), Some(255), None, None)\n",
		"",
	);
	check(
		"end-push",
		r#"pub fn main(_){println!("once");let x=b"ab";x.push(x.last().unwrap());(x.first(),x.last(),x.len())}"#,
		None,
		None,
		"once\n(Some(97), Some(98), 3)\n",
		"",
	);
	check(
		"end-save",
		r#"pub fn main(_){println!("once");let x=b"a";let r=x.last();x.push(98);(r,x.last())}"#,
		None,
		None,
		"once\n(Some(97), Some(98))\n",
		"",
	);
	check(
		"end-guard",
		r#"pub fn main(_){println!("once");let x=b"";match x {b"" if x.first().is_none()=>1,_=>0}}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"end-condition",
		r#"pub fn main(_){println!("once");if b"".last().is_none(){1}else{2}}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"end-effects",
		r#"pub fn main(_){println!("once");println!("before");let n=b"abc".first();println!("{:?}",n);b"a".last();println!("after");42}"#,
		None,
		None,
		"once\nbefore\nSome(97)\nafter\n42\n",
		"",
	);
	check(
		"end-panic",
		r#"pub fn main(_){println!("once");b"abc".last();panic!("stop")}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 47: Panicked: stop\n  pub fn main(_){println!(\"once\");b\"abc\".last();panic!(\"stop\")}\n                                                ^\n",
	);
	check(
		"end-loop",
		r#"pub fn main(_){println!("once");let i=0;while i<3{println!("{:?}",b"ab".first());b"c".last();i+=1;}i}"#,
		None,
		None,
		"once\nSome(97)\nSome(97)\nSome(97)\n3\n",
		"",
	);
	check(
		"end-discard",
		r#"pub fn main(_){println!("once");b"a".first();b"".last();42}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"end-dead",
		r#"pub fn main(_){println!("once");let x=b"";if false{x.first();}42}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"end-short",
		r#"pub fn main(_){println!("once");false && b"".first().unwrap()==1u64}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"end-seal",
		r#"pub fn main(_){println!("once");let x=b"";x.first();x}"#,
		None,
		None,
		"once\nb\"\"\n",
		"",
	);
	check(
		"end-seal-copy",
		r#"pub fn main(_){println!("once");let x=b"";x.last();x.clone()}"#,
		None,
		None,
		"once\nb\"\"\n",
		"",
	);
	check(
		"end-seal-literal",
		r#"pub fn main(_){println!("once");b"".first();b"a"}"#,
		None,
		None,
		"once\nb\"a\"\n",
		"",
	);
	check(
		"end-seal-match",
		r#"pub fn main(_){println!("once");let x=b"";x.first();match x{b"a"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"\"\n",
		"",
	);
	check(
		"end-methods-ends",
		r#"pub fn main(_){println!("once");(b"".first(),b"".last(),b"abc".first(),b"abc".last())}"#,
		None,
		None,
		"once\n(None, None, Some(97), Some(99))\n",
		"",
	);
	check(
		"end-unwrap",
		r#"pub fn main(_){println!("once");b"a".first().unwrap()}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"end-unwrap-none",
		r#"pub fn main(_){println!("once");let x=b"";x.last().unwrap()}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 43: Panicked: Called `Option::unwrap()` on a `None` value\n  pub fn main(_){println!(\"once\");let x=b\"\";x.last().unwrap()}\n                                            ^\n",
	);
	check(
		"end-match",
		r#"pub fn main(_){println!("once");match b"a".last(){Some(v)=>v,None=>0}}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"end-match-empty",
		r#"pub fn main(_){println!("once");match b"".first(){Some(v)=>v,None=>0}}"#,
		None,
		None,
		"once\n0\n",
		"",
	);
	check(
		"end-destructure",
		r#"pub fn main(_){println!("once");let (a,b)=(b"ab".first(),b"ab".last());(a,b)}"#,
		None,
		None,
		"once\n(Some(97), Some(98))\n",
		"",
	);
	check(
		"end-try-some",
		r#"pub fn main(_){println!("once");Some(b"a".last()?)}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-try-none",
		r#"pub fn main(_){println!("once");Some(b"".first()?)}"#,
		None,
		None,
		"once\nNone\n",
		"",
	);
	check(
		"end-first",
		r#"pub fn main(_){println!("once");let x=b"a";x.first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-last",
		r#"pub fn main(_){println!("once");let x=b"a";x.last()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-direct-first",
		r#"pub fn main(_){println!("once");b"ab".first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-mixed-veto",
		r#"pub fn main(_){println!("once");let x=b"";x.is_empty();x.first()}"#,
		None,
		None,
		"once\nNone\n",
		"",
	);
	check(
		"end-script",
		r#"fn first(){false}pub fn main(_){println!("once");first()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"end-script-mixed",
		r#"fn first(){false}pub fn main(_){println!("once");let x=b"";(x.first(),first())}"#,
		None,
		None,
		"once\n(None, false)\n",
		"",
	);
	check(
		"end-method",
		r#"struct S;impl S{fn first(self){false}}pub fn main(_){println!("once");S.first()}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"end-method-mixed",
		r#"struct S;impl S{fn first(self){false}}pub fn main(_){println!("once");let x=b"";(x.first(),S.first())}"#,
		None,
		None,
		"once\n(None, false)\n",
		"",
	);
	check(
		"end-sizes",
		r#"pub fn main(_){println!("once");let x=b"";(x.len(),x.capacity(),x.is_empty())}"#,
		None,
		None,
		"once\n(0, 0, true)\n",
		"",
	);
	check(
		"end-shadow",
		r#"pub fn main(_){println!("once");let x=b"";let x=[2];x.first()}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 53: no method `first` on `std::vec::Vec`\n  pub fn main(_){println!(\"once\");let x=b\"\";let x=[2];x.first()}\n                                                      ^\n",
	);
	check(
		"end-match-lit",
		r#"pub fn main(_){println!("once");match b"a"{b"a"=>1,_=>0}}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"end-returned",
		r#"pub fn main(_){println!("once");b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"end-vector",
		r#"pub fn main(_){println!("once");[1].first()}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: no method `first` on `std::vec::Vec`\n  pub fn main(_){println!(\"once\");[1].first()}\n                                  ^\n",
	);
	check(
		"end-vector-last",
		r#"pub fn main(_){println!("once");[1].last()}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: no method `last` on `std::vec::Vec`\n  pub fn main(_){println!(\"once\");[1].last()}\n                                  ^\n",
	);
	check(
		"end-sealed",
		r#"fn leaf(){let x=b"abc";x.clone()}fn relay(){leaf()}pub fn main(_){println!("once");relay().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"end-index",
		r#"pub fn main(_){println!("once");let x=b"a";x[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"end-range",
		r#"pub fn main(_){println!("once");let x=b"a";x[0..1]}"#,
		None,
		None,
		"once\nb\"a\"\n",
		"",
	);
	check(
		"end-assign",
		r#"pub fn main(_){println!("once");let x=b"a";x[0]=1;x.len()}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"end-compound",
		r#"pub fn main(_){println!("once");let x=b"a";x[0]+=1;x.len()}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"end-get",
		r#"pub fn main(_){println!("once");let x=b"a";x.get(0)}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 44: no method `get` on `std::bytes::Bytes`\n  pub fn main(_){println!(\"once\");let x=b\"a\";x.get(0)}\n                                             ^\n",
	);
	check(
		"end-clear",
		r#"pub fn main(_){println!("once");let x=b"a";x.clear();x.len()}"#,
		None,
		None,
		"once\n0\n",
		"",
	);
	check(
		"end-other",
		r#"pub fn main(_){println!("once");let x=b"a";x.pop()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-arity",
		r#"pub fn main(_){println!("once");let x=b"a";x.first(1)}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 44: Wrong number of arguments 2, expected 1\n  pub fn main(_){println!(\"once\");let x=b\"a\";x.first(1)}\n                                             ^\n",
	);
	check(
		"end-alias",
		r#"pub fn main(_){println!("once");let x=b"a";let y=(x);y.last()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-computed",
		r#"pub fn main(_){println!("once");let x=b"a";x.clone().first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-dead-alias",
		r#"pub fn main(_){println!("once");let x=b"a";if false{let y=(x);}x.first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-capture",
		r#"pub fn main(_){println!("once");let x=b"a";let f=|| x.first();f()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-host",
		r#"pub fn main(_){println!("once");let x=b"a";dbg!([x]);42}"#,
		None,
		None,
		"once\n[[97]]\n42\n",
		"",
	);
	check(
		"end-veto",
		r#"pub fn main(_){println!("once");let x=b"a";let y=x.clone();let z=y.clone();if false{let q=(z);}x.first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-store",
		r#"pub fn main(_){println!("once");let x=b"a";x=b"c";x.last()}"#,
		None,
		None,
		"once\nSome(99)\n",
		"",
	);
	check(
		"end-beside",
		r#"pub fn main(_){println!("once");let x=b"a";x.first();x.clear();42}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"end-direct-arity",
		r#"pub fn main(_){println!("once");b"a".last(0)}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Wrong number of arguments 2, expected 1\n  pub fn main(_){println!(\"once\");b\"a\".last(0)}\n                                  ^\n",
	);
	check(
		"end-computed-convert",
		r#"pub fn main(_){println!("once");let s="a";s.into_bytes().last()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-constructor",
		r#"pub fn main(_){println!("once");let x=Bytes::new();x.first()}"#,
		None,
		None,
		"once\nNone\n",
		"",
	);
	check(
		"end-direct-index",
		r#"pub fn main(_){println!("once");b"ab"[1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"end-branch",
		r#"pub fn main(_){println!("once");(if true{b""}else{b"a"}).first()}"#,
		None,
		None,
		"once\nNone\n",
		"",
	);
	check(
		"end-literal-clone",
		r#"pub fn main(_){println!("once");b"a".clone().last()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-conversion",
		r#"pub fn main(_){println!("once");let s="a";s.into_bytes()}"#,
		None,
		None,
		"once\nb\"a\"\n",
		"",
	);
	check(
		"end-const",
		r#"const X=b"a";pub fn main(_){println!("once");X.first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-call-first",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");leaf().first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-call-last",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");leaf().last()}"#,
		None,
		None,
		"once\nSome(99)\n",
		"",
	);
	check(
		"end-sync-main-literal",
		r#"pub fn main(_){println!("once");b"abc".first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-async-main-literal",
		r#"pub async fn main(_){println!("once");b"abc".first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-sync-helper-literal",
		r#"pub fn main(_){println!("once");f()}fn f(){b"abc".first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-async-helper-literal",
		r#"pub async fn main(_){println!("once");f()}fn f(){b"abc".first()}"#,
		None,
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-sync-main-local",
		r#"pub fn main(_){println!("once");let x=b"";x.last()}"#,
		None,
		None,
		"once\nNone\n",
		"",
	);
	check(
		"end-async-main-local",
		r#"pub async fn main(_){println!("once");let x=b"";x.last()}"#,
		None,
		None,
		"once\nNone\n",
		"",
	);
	check(
		"end-sync-helper-local",
		r#"pub fn main(_){println!("once");f()}fn f(){let x=b"";x.last()}"#,
		None,
		None,
		"once\nNone\n",
		"",
	);
	check(
		"end-async-helper-local",
		r#"pub async fn main(_){println!("once");f()}fn f(){let x=b"";x.last()}"#,
		None,
		None,
		"once\nNone\n",
		"",
	);
	check(
		"end-module",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){b"a".last()}"#),
		None,
		"once\nSome(97)\n",
		"",
	);
	check(
		"end-shift-literal-before",
		r#"fn f(){println!("{:x}",255);}pub fn main(_){println!("once");b"abc".first();f();42}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"end-shift-literal-after",
		r#"pub fn main(_){println!("once");b"abc".first();f();42}fn f(){println!("{:x}",255);}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"end-shift-local-before",
		r#"fn f(){println!("{:x}",255);}pub fn main(_){println!("once");let x=b"";x.last();f();42}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"end-shift-local-after",
		r#"pub fn main(_){println!("once");let x=b"";x.last();f();42}fn f(){println!("{:x}",255);}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"end-earlier",
		r#"pub fn main(_){println!("once");println!("{:x}",255);b"abc".first()}"#,
		None,
		None,
		"once\nff\nSome(97)\n",
		"",
	);
	check(
		"end-arena-empty",
		r#"pub fn main(){b"".first()}"#,
		None,
		None,
		"",
		"runtime error (no source position is available for this fault): Wrong number of arguments 1, expected 0\n",
	);
	check(
		"end-arena-bool",
		r#"pub fn main(){b"".first().is_none()}"#,
		None,
		None,
		"",
		"runtime error (no source position is available for this fault): Wrong number of arguments 1, expected 0\n",
	);
	check(
		"end-arena-veto",
		r#"pub fn main(){let x=b"";x.clear();true}"#,
		None,
		None,
		"",
		"runtime error (no source position is available for this fault): Wrong number of arguments 1, expected 0\n",
	);
	check(
		"end-format-length",
		r#"fn leaf(){let x=b"abc";x.clone()}pub fn main(_){println!("once");b"ab".last();println!("{:04} {:03}",7,5);leaf().len()}"#,
		None,
		None,
		"once\n0007 005\n3\n",
		"",
	);
	check(
		"end-mixed-ends",
		r#"pub fn main(_){println!("once");(b"\x00\x80\xff".first(),b"\x00\x80\xff".last())}"#,
		None,
		None,
		"once\n(Some(0), Some(255))\n",
		"",
	);
	check(
		"end-fail-sibling",
		r#"pub fn main(_){println!("once");(b"a".first(),b"".last().unwrap())}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 47: Panicked: Called `Option::unwrap()` on a `None` value\n  pub fn main(_){println!(\"once\");(b\"a\".first(),b\"\".last().unwrap())}\n                                                ^\n",
	);
	check(
		"end-index-fail",
		r#"pub fn main(_){println!("once");let x=b"a";x[4]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 44: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");let x=b\"a\";x[4]}\n                                             ^\n",
	);
	check(
		"end-key-effect",
		r#"pub fn main(_){println!("once");let x=b"a";x[{x.push(98);1}]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"end-key-bool",
		r#"pub fn main(_){println!("once");let x=b"a";x[true]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 44: Expected number type, but found `std::bool`\n  pub fn main(_){println!(\"once\");let x=b\"a\";x[true]}\n                                             ^\n",
	);
	check(
		"end-bogus-arity",
		r#"pub fn main(_){println!("once");let x=b"a";x.last(0)}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 44: Wrong number of arguments 2, expected 1\n  pub fn main(_){println!(\"once\");let x=b\"a\";x.last(0)}\n                                             ^\n",
	);
	check(
		"end-converted-index",
		r#"pub fn main(_){println!("once");let s="a";let x=s.into_bytes();x[0..1]}"#,
		None,
		None,
		"once\nb\"a\"\n",
		"",
	);
}

#[test]
fn byte_end_work_preserves_ordered_effect_prefixes() {
	let root = scratch("byte-end-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){println!("once");let i=0;while i<20{println!("{}",i);i+=1;}b"abc".first()}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\nSome(97)\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn byte_indexes_match_the_file_oracle() {
	let budget = "2000000";
	let check = |name: &str,
	             source: &str,
	             module: Option<&str>,
	             refusal: Option<&str>,
	             stdout: &str,
	             stderr: &str| {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		if let Some(helper) = module {
			fs::write(root.join("helper.rn"), helper).unwrap();
		}
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(
				reference.status.code(),
				Some(i32::from(!stderr.is_empty())),
				"{name}: {reference:?}"
			);
			assert_eq!(reference.stdout, stdout.as_bytes(), "{name}");
			assert_eq!(
				reference.stderr,
				stderr.replace("$ROOT", root.to_str().unwrap()).as_bytes(),
				"{name}"
			);
			assert_eq!(actual, reference, "{name}: {source}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};

	let pattern = "abcdefghijklmnop".repeat(257);
	for n in (1..=9).chain([4095, 4096, 4097]) {
		let bytes = &pattern[..n];
		let lit = format!(r#"((b"{bytes}"))"#);
		let last = n - 1;
		for (part, i) in [("start", 0), ("middle", n / 2), ("end", last)] {
			let value = bytes.as_bytes()[i];
			check(
				&format!("index-{part}-{n}"),
				&format!(r#"pub fn main(_){{println!("once");{lit}[{i}]}}"#),
				None,
				None,
				&format!("once\n{value}\n"),
				"",
			);
		}
		let sum = u64::from(bytes.as_bytes()[0]) + u64::from(bytes.as_bytes()[last]);
		check(
			&format!("index-reuse-{n}"),
			&format!(
				r#"pub fn main(_){{println!("once");let i=0;while i<2{{{lit}[0];i+=1;}}{lit}[0]+{lit}[{last}]}}"#
			),
			None,
			None,
			&format!("once\n{sum}\n"),
			"",
		);
	}
	check(
		"index-byte0",
		r#"pub fn main(_){println!("once");(((b"\x00")))[0]}"#,
		None,
		None,
		"once\n0\n",
		"",
	);
	check(
		"index-byte128",
		r#"pub fn main(_){println!("once");(((b"\x80")))[0]}"#,
		None,
		None,
		"once\n128\n",
		"",
	);
	check(
		"index-byte255",
		r#"pub fn main(_){println!("once");(((b"\xff")))[0]}"#,
		None,
		None,
		"once\n255\n",
		"",
	);
	check(
		"index-bound",
		r#"pub fn main(_){println!("once");let x=b"abc";(((x)))[1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-clone",
		r#"pub fn main(_){println!("once");let o=b"abc";let x=o.clone();(((x)))[1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-chain",
		r#"pub fn main(_){println!("once");let o=b"abc";let c=o.clone();let x=c.clone();(((x)))[1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-converted",
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();(((x)))[1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-utf8",
		r#"pub fn main(_){println!("once");let s="hé";let x=s.into_bytes();(((x)))[1]}"#,
		None,
		None,
		"once\n195\n",
		"",
	);
	check(
		"index-converted-clone",
		r#"pub fn main(_){println!("once");let s="hé";let y=s.into_bytes();let x=y.clone();(((x)))[1]}"#,
		None,
		None,
		"once\n195\n",
		"",
	);
	check(
		"index-local-first",
		r#"pub fn main(_){println!("once");let x=b"abc";x[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-local-last",
		r#"pub fn main(_){println!("once");let x=b"abc";x[2]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-local-length",
		r#"pub fn main(_){println!("once");let x=b"abc";x[3]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[3]}\n                                               ^\n",
	);
	check(
		"index-local-past",
		r#"pub fn main(_){println!("once");let x=b"abc";x[4]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[4]}\n                                               ^\n",
	);
	check(
		"index-local-negative",
		r#"pub fn main(_){println!("once");let x=b"abc";x[-1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[-1]}\n                                               ^\n",
	);
	check(
		"index-local-imax",
		r#"pub fn main(_){println!("once");let x=b"abc";x[9223372036854775807i64]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[9223372036854775807i64]}\n                                               ^\n",
	);
	check(
		"index-local-umax",
		r#"pub fn main(_){println!("once");let x=b"abc";x[18446744073709551615u64]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[18446744073709551615u64]}\n                                               ^\n",
	);
	check(
		"index-local-group",
		r#"pub fn main(_){println!("once");let x=b"abc";x[(((1i64)))]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-unsigned",
		r#"pub fn main(_){println!("once");let x=b"abc";x[2u64]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-local-neg",
		r#"pub fn main(_){println!("once");let x=b"abc";x[-(-1)]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-math",
		r#"pub fn main(_){println!("once");let x=b"abc";x[((1+2)*2-2)/2%3]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-local-umath",
		r#"pub fn main(_){println!("once");let x=b"abc";x[2u64-1u64]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-zero",
		r#"pub fn main(_){println!("once");let x=b"abc";x[1/0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 48: Division by zero in `i64` division (`/`)\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[1/0]}\n                                                 ^\n",
	);
	check(
		"index-local-overflow",
		r#"pub fn main(_){println!("once");let x=b"abc";x[9223372036854775807i64+1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 48: Numerical overflow in `i64` addition (`+`)\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[9223372036854775807i64+1]}\n                                                 ^\n",
	);
	check(
		"index-local-underflow",
		r#"pub fn main(_){println!("once");let x=b"abc";x[0u64-1u64]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 48: Numerical underflow in `u64` subtraction (`-`)\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[0u64-1u64]}\n                                                 ^\n",
	);
	check(
		"index-local-unicode",
		r#"pub fn main(_){println!("once");println!("é");let x=b"abc";x[0]}"#,
		None,
		None,
		"once\né\n97\n",
		"",
	);
	check(
		"index-local-var-local",
		r#"pub fn main(_){println!("once");let x=b"abc";let j=1;x[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-var-chain",
		r#"pub fn main(_){println!("once");let x=b"abc";let i=0;let j=i+1;x[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-var-write",
		r#"pub fn main(_){println!("once");let x=b"abc";let j=0;j=1;x[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-var-compound",
		r#"pub fn main(_){println!("once");let x=b"abc";let j=0;j+=1;x[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-var-unsigned",
		r#"pub fn main(_){println!("once");let x=b"abc";let j=1u64;x[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-var-neg",
		r#"pub fn main(_){println!("once");let x=b"abc";let j=-1;x[j]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 55: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";let j=-1;x[j]}\n                                                        ^\n",
	);
	check(
		"index-local-var-block",
		r#"pub fn main(_){println!("once");let x=b"abc";let j={println!("prior");1};x[j]}"#,
		None,
		None,
		"once\nprior\n98\n",
		"",
	);
	check(
		"index-local-var-method",
		r#"pub fn main(_){println!("once");let x=b"abc";let j=(0).max(1);x[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-err-negative",
		r#"pub fn main(_){println!("once");let x=b"abc";x[-1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[-1]}\n                                               ^\n",
	);
	check(
		"index-local-err-negative-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[-1])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 84: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");f()}fn f(){let x=b\"abc\";println!(\"helper\");(side(),x[-1])}fn side(){println!(\"sibling\");7}\n                                                                                     ^\n",
	);
	check(
		"index-local-err-bounds",
		r#"pub fn main(_){println!("once");let x=b"abc";x[3]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[3]}\n                                               ^\n",
	);
	check(
		"index-local-err-bounds-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[3])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 84: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");f()}fn f(){let x=b\"abc\";println!(\"helper\");(side(),x[3])}fn side(){println!(\"sibling\");7}\n                                                                                     ^\n",
	);
	check(
		"index-local-err-fault",
		r#"pub fn main(_){println!("once");let x=b"abc";x[1/0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 48: Division by zero in `i64` division (`/`)\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[1/0]}\n                                                 ^\n",
	);
	check(
		"index-local-err-fault-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[1/0])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 86: Division by zero in `i64` division (`/`)\n  pub fn main(_){println!(\"once\");f()}fn f(){let x=b\"abc\";println!(\"helper\");(side(),x[1/0])}fn side(){println!(\"sibling\");7}\n                                                                                       ^\n",
	);
	check(
		"index-local-err-overflow",
		r#"pub fn main(_){println!("once");let x=b"abc";x[9223372036854775807i64+1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 48: Numerical overflow in `i64` addition (`+`)\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[9223372036854775807i64+1]}\n                                                 ^\n",
	);
	check(
		"index-local-err-overflow-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[9223372036854775807i64+1])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 86: Numerical overflow in `i64` addition (`+`)\n  pub fn main(_){println!(\"once\");f()}fn f(){let x=b\"abc\";println!(\"helper\");(side(),x[9223372036854775807i64+1])}fn side(){println!(\"sibling\");7}\n                                                                                       ^\n",
	);
	check(
		"index-local-empty-err-negative",
		r#"pub fn main(_){println!("once");let x=b"";x[-1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 43: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");let x=b\"\";x[-1]}\n                                            ^\n",
	);
	check(
		"index-local-empty-err-negative-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[-1])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 81: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");f()}fn f(){let x=b\"\";println!(\"helper\");(side(),x[-1])}fn side(){println!(\"sibling\");7}\n                                                                                  ^\n",
	);
	check(
		"index-local-empty-err-bounds",
		r#"pub fn main(_){println!("once");let x=b"";x[0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 43: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");let x=b\"\";x[0]}\n                                            ^\n",
	);
	check(
		"index-local-empty-err-bounds-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[0])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 81: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");f()}fn f(){let x=b\"\";println!(\"helper\");(side(),x[0])}fn side(){println!(\"sibling\");7}\n                                                                                  ^\n",
	);
	check(
		"index-local-empty-err-fault",
		r#"pub fn main(_){println!("once");let x=b"";x[1/0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 45: Division by zero in `i64` division (`/`)\n  pub fn main(_){println!(\"once\");let x=b\"\";x[1/0]}\n                                              ^\n",
	);
	check(
		"index-local-empty-err-fault-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[1/0])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 83: Division by zero in `i64` division (`/`)\n  pub fn main(_){println!(\"once\");f()}fn f(){let x=b\"\";println!(\"helper\");(side(),x[1/0])}fn side(){println!(\"sibling\");7}\n                                                                                    ^\n",
	);
	check(
		"index-local-empty-err-overflow",
		r#"pub fn main(_){println!("once");let x=b"";x[9223372036854775807i64+1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 45: Numerical overflow in `i64` addition (`+`)\n  pub fn main(_){println!(\"once\");let x=b\"\";x[9223372036854775807i64+1]}\n                                              ^\n",
	);
	check(
		"index-local-empty-err-overflow-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[9223372036854775807i64+1])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 83: Numerical overflow in `i64` addition (`+`)\n  pub fn main(_){println!(\"once\");f()}fn f(){let x=b\"\";println!(\"helper\");(side(),x[9223372036854775807i64+1])}fn side(){println!(\"sibling\");7}\n                                                                                    ^\n",
	);
	check(
		"index-local-reject-block",
		r#"pub fn main(_){println!("once");let x=b"abc";x[{1}]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-reject-method",
		r#"pub fn main(_){println!("once");let x=b"abc";x[(1).abs()]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-reject-nested",
		r#"pub fn main(_){println!("once");let x=b"abc";x[1+{1}]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-local-reject-nestedcall",
		r#"pub fn main(_){println!("once");let x=b"abc";x[1+((1).abs())]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-local-reject-string",
		r#"pub fn main(_){println!("once");let x=b"abc";x["a"]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Expected number type, but found `std::string::String`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[\"a\"]}\n                                               ^\n",
	);
	check(
		"index-local-reject-float",
		r#"pub fn main(_){println!("once");let x=b"abc";x[1.0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Expected number type, but found `std::f64`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[1.0]}\n                                               ^\n",
	);
	check(
		"index-local-reject-boolean",
		r#"pub fn main(_){println!("once");let x=b"abc";x[true]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: Expected number type, but found `std::bool`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x[true]}\n                                               ^\n",
	);
	check(
		"index-local-reject-mixed",
		r#"pub fn main(_){println!("once");let x=b"abc";x[0+1u64]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-reject-bit",
		r#"pub fn main(_){println!("once");let x=b"abc";x[1&1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-reject-range",
		r#"pub fn main(_){println!("once");let x=b"abc";x[..=1]}"#,
		None,
		None,
		"once\nb\"ab\"\n",
		"",
	);
	check(
		"index-local-reject-assign",
		r#"pub fn main(_){println!("once");let x=b"abc";let j=0;x[j=1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 54: Expected number type, but found `std::tuple::Tuple`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";let j=0;x[j=1]}\n                                                       ^\n",
	);
	check(
		"index-local-reject-var-wrong",
		r#"pub fn main(_){println!("once");let x=b"abc";let j=1;j="a";x[j]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 60: Expected number type, but found `std::string::String`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";let j=1;j=\"a\";x[j]}\n                                                             ^\n",
	);
	check(
		"index-local-reject-var-later",
		r#"pub fn main(_){println!("once");let x=b"abc";let j=1;if false{j=1.0;}x[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-reject-var-float",
		r#"pub fn main(_){println!("once");let x=b"abc";let j=1.0;x[j]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 56: Expected number type, but found `std::f64`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";let j=1.0;x[j]}\n                                                         ^\n",
	);
	check(
		"index-local-reject-var-pattern",
		r#"pub fn main(_){println!("once");let x=b"abc";let (j,b)=(0,1);x[j]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-local-for",
		r#"pub fn main(_){println!("once");let x=b"abc";for i in 0..2{println!("{}",x[i]);}42}"#,
		None,
		None,
		"once\n97\n98\n42\n",
		"",
	);
	check(
		"index-local-const",
		r#"const I=1;pub fn main(_){println!("once");let x=b"abc";x[I]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-call",
		r#"fn key(){1}pub fn main(_){println!("once");let x=b"abc";x[key()]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-local-await",
		r#"pub async fn main(_){println!("once");let x=b"abc";x[key().await]}async fn key(){1}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-first",
		r#"pub fn main(_){println!("once");b"abc"[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-literal-last",
		r#"pub fn main(_){println!("once");b"abc"[2]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-literal-length",
		r#"pub fn main(_){println!("once");b"abc"[3]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");b\"abc\"[3]}\n                                  ^\n",
	);
	check(
		"index-literal-past",
		r#"pub fn main(_){println!("once");b"abc"[4]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");b\"abc\"[4]}\n                                  ^\n",
	);
	check(
		"index-literal-negative",
		r#"pub fn main(_){println!("once");b"abc"[-1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");b\"abc\"[-1]}\n                                  ^\n",
	);
	check(
		"index-literal-imax",
		r#"pub fn main(_){println!("once");b"abc"[9223372036854775807i64]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");b\"abc\"[9223372036854775807i64]}\n                                  ^\n",
	);
	check(
		"index-literal-umax",
		r#"pub fn main(_){println!("once");b"abc"[18446744073709551615u64]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");b\"abc\"[18446744073709551615u64]}\n                                  ^\n",
	);
	check(
		"index-literal-group",
		r#"pub fn main(_){println!("once");b"abc"[(((1i64)))]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-unsigned",
		r#"pub fn main(_){println!("once");b"abc"[2u64]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-literal-neg",
		r#"pub fn main(_){println!("once");b"abc"[-(-1)]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-math",
		r#"pub fn main(_){println!("once");b"abc"[((1+2)*2-2)/2%3]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-literal-umath",
		r#"pub fn main(_){println!("once");b"abc"[2u64-1u64]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-zero",
		r#"pub fn main(_){println!("once");b"abc"[1/0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 40: Division by zero in `i64` division (`/`)\n  pub fn main(_){println!(\"once\");b\"abc\"[1/0]}\n                                         ^\n",
	);
	check(
		"index-literal-overflow",
		r#"pub fn main(_){println!("once");b"abc"[9223372036854775807i64+1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 40: Numerical overflow in `i64` addition (`+`)\n  pub fn main(_){println!(\"once\");b\"abc\"[9223372036854775807i64+1]}\n                                         ^\n",
	);
	check(
		"index-literal-underflow",
		r#"pub fn main(_){println!("once");b"abc"[0u64-1u64]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 40: Numerical underflow in `u64` subtraction (`-`)\n  pub fn main(_){println!(\"once\");b\"abc\"[0u64-1u64]}\n                                         ^\n",
	);
	check(
		"index-literal-unicode",
		r#"pub fn main(_){println!("once");println!("é");b"abc"[0]}"#,
		None,
		None,
		"once\né\n97\n",
		"",
	);
	check(
		"index-literal-var-local",
		r#"pub fn main(_){println!("once");let j=1;b"abc"[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-var-chain",
		r#"pub fn main(_){println!("once");let i=0;let j=i+1;b"abc"[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-var-write",
		r#"pub fn main(_){println!("once");let j=0;j=1;b"abc"[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-var-compound",
		r#"pub fn main(_){println!("once");let j=0;j+=1;b"abc"[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-var-unsigned",
		r#"pub fn main(_){println!("once");let j=1u64;b"abc"[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-var-neg",
		r#"pub fn main(_){println!("once");let j=-1;b"abc"[j]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 42: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");let j=-1;b\"abc\"[j]}\n                                           ^\n",
	);
	check(
		"index-literal-var-block",
		r#"pub fn main(_){println!("once");let j={println!("prior");1};b"abc"[j]}"#,
		None,
		None,
		"once\nprior\n98\n",
		"",
	);
	check(
		"index-literal-var-method",
		r#"pub fn main(_){println!("once");let j=(0).max(1);b"abc"[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-err-negative",
		r#"pub fn main(_){println!("once");b"abc"[-1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");b\"abc\"[-1]}\n                                  ^\n",
	);
	check(
		"index-literal-err-negative-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){println!("helper");(side(),b"abc"[-1])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 71: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");f()}fn f(){println!(\"helper\");(side(),b\"abc\"[-1])}fn side(){println!(\"sibling\");7}\n                                                                        ^\n",
	);
	check(
		"index-literal-err-bounds",
		r#"pub fn main(_){println!("once");b"abc"[3]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");b\"abc\"[3]}\n                                  ^\n",
	);
	check(
		"index-literal-err-bounds-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){println!("helper");(side(),b"abc"[3])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 71: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");f()}fn f(){println!(\"helper\");(side(),b\"abc\"[3])}fn side(){println!(\"sibling\");7}\n                                                                        ^\n",
	);
	check(
		"index-literal-err-fault",
		r#"pub fn main(_){println!("once");b"abc"[1/0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 40: Division by zero in `i64` division (`/`)\n  pub fn main(_){println!(\"once\");b\"abc\"[1/0]}\n                                         ^\n",
	);
	check(
		"index-literal-err-fault-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){println!("helper");(side(),b"abc"[1/0])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 78: Division by zero in `i64` division (`/`)\n  pub fn main(_){println!(\"once\");f()}fn f(){println!(\"helper\");(side(),b\"abc\"[1/0])}fn side(){println!(\"sibling\");7}\n                                                                               ^\n",
	);
	check(
		"index-literal-err-overflow",
		r#"pub fn main(_){println!("once");b"abc"[9223372036854775807i64+1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 40: Numerical overflow in `i64` addition (`+`)\n  pub fn main(_){println!(\"once\");b\"abc\"[9223372036854775807i64+1]}\n                                         ^\n",
	);
	check(
		"index-literal-err-overflow-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){println!("helper");(side(),b"abc"[9223372036854775807i64+1])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 78: Numerical overflow in `i64` addition (`+`)\n  pub fn main(_){println!(\"once\");f()}fn f(){println!(\"helper\");(side(),b\"abc\"[9223372036854775807i64+1])}fn side(){println!(\"sibling\");7}\n                                                                               ^\n",
	);
	check(
		"index-literal-empty-err-negative",
		r#"pub fn main(_){println!("once");b""[-1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");b\"\"[-1]}\n                                  ^\n",
	);
	check(
		"index-literal-empty-err-negative-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){println!("helper");(side(),b""[-1])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 71: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");f()}fn f(){println!(\"helper\");(side(),b\"\"[-1])}fn side(){println!(\"sibling\");7}\n                                                                        ^\n",
	);
	check(
		"index-literal-empty-err-bounds",
		r#"pub fn main(_){println!("once");b""[0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");b\"\"[0]}\n                                  ^\n",
	);
	check(
		"index-literal-empty-err-bounds-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){println!("helper");(side(),b""[0])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 71: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");f()}fn f(){println!(\"helper\");(side(),b\"\"[0])}fn side(){println!(\"sibling\");7}\n                                                                        ^\n",
	);
	check(
		"index-literal-empty-err-fault",
		r#"pub fn main(_){println!("once");b""[1/0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 37: Division by zero in `i64` division (`/`)\n  pub fn main(_){println!(\"once\");b\"\"[1/0]}\n                                      ^\n",
	);
	check(
		"index-literal-empty-err-fault-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){println!("helper");(side(),b""[1/0])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 75: Division by zero in `i64` division (`/`)\n  pub fn main(_){println!(\"once\");f()}fn f(){println!(\"helper\");(side(),b\"\"[1/0])}fn side(){println!(\"sibling\");7}\n                                                                            ^\n",
	);
	check(
		"index-literal-empty-err-overflow",
		r#"pub fn main(_){println!("once");b""[9223372036854775807i64+1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 37: Numerical overflow in `i64` addition (`+`)\n  pub fn main(_){println!(\"once\");b\"\"[9223372036854775807i64+1]}\n                                      ^\n",
	);
	check(
		"index-literal-empty-err-overflow-helper",
		r#"pub fn main(_){println!("once");f()}fn f(){println!("helper");(side(),b""[9223372036854775807i64+1])}fn side(){println!("sibling");7}"#,
		None,
		None,
		"once\nhelper\nsibling\n",
		"runtime error at $ROOT/main.rn, line 1, column 75: Numerical overflow in `i64` addition (`+`)\n  pub fn main(_){println!(\"once\");f()}fn f(){println!(\"helper\");(side(),b\"\"[9223372036854775807i64+1])}fn side(){println!(\"sibling\");7}\n                                                                            ^\n",
	);
	check(
		"index-literal-reject-block",
		r#"pub fn main(_){println!("once");b"abc"[{1}]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-reject-method",
		r#"pub fn main(_){println!("once");b"abc"[(1).abs()]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-reject-nested",
		r#"pub fn main(_){println!("once");b"abc"[1+{1}]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-literal-reject-nestedcall",
		r#"pub fn main(_){println!("once");b"abc"[1+((1).abs())]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-literal-reject-string",
		r#"pub fn main(_){println!("once");b"abc"["a"]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Expected number type, but found `std::string::String`\n  pub fn main(_){println!(\"once\");b\"abc\"[\"a\"]}\n                                  ^\n",
	);
	check(
		"index-literal-reject-float",
		r#"pub fn main(_){println!("once");b"abc"[1.0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Expected number type, but found `std::f64`\n  pub fn main(_){println!(\"once\");b\"abc\"[1.0]}\n                                  ^\n",
	);
	check(
		"index-literal-reject-boolean",
		r#"pub fn main(_){println!("once");b"abc"[true]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Expected number type, but found `std::bool`\n  pub fn main(_){println!(\"once\");b\"abc\"[true]}\n                                  ^\n",
	);
	check(
		"index-literal-reject-mixed",
		r#"pub fn main(_){println!("once");b"abc"[0+1u64]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-reject-bit",
		r#"pub fn main(_){println!("once");b"abc"[1&1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-reject-range",
		r#"pub fn main(_){println!("once");b"abc"[..=1]}"#,
		None,
		None,
		"once\nb\"ab\"\n",
		"",
	);
	check(
		"index-literal-reject-assign",
		r#"pub fn main(_){println!("once");let j=0;b"abc"[j=1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 41: Expected number type, but found `std::tuple::Tuple`\n  pub fn main(_){println!(\"once\");let j=0;b\"abc\"[j=1]}\n                                          ^\n",
	);
	check(
		"index-literal-reject-var-wrong",
		r#"pub fn main(_){println!("once");let j=1;j="a";b"abc"[j]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 47: Expected number type, but found `std::string::String`\n  pub fn main(_){println!(\"once\");let j=1;j=\"a\";b\"abc\"[j]}\n                                                ^\n",
	);
	check(
		"index-literal-reject-var-later",
		r#"pub fn main(_){println!("once");let j=1;if false{j=1.0;}b"abc"[j]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-reject-var-float",
		r#"pub fn main(_){println!("once");let j=1.0;b"abc"[j]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 43: Expected number type, but found `std::f64`\n  pub fn main(_){println!(\"once\");let j=1.0;b\"abc\"[j]}\n                                            ^\n",
	);
	check(
		"index-literal-reject-var-pattern",
		r#"pub fn main(_){println!("once");let (j,b)=(0,1);b"abc"[j]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-literal-for",
		r#"pub fn main(_){println!("once");for i in 0..2{println!("{}",b"abc"[i]);}42}"#,
		None,
		None,
		"once\n97\n98\n42\n",
		"",
	);
	check(
		"index-literal-const",
		r#"const I=1;pub fn main(_){println!("once");b"abc"[I]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-call",
		r#"fn key(){1}pub fn main(_){println!("once");b"abc"[key()]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-literal-await",
		r#"pub async fn main(_){println!("once");b"abc"[key().await]}async fn key(){1}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-grow",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();x.push(255);(x[3],c[2],c.len())}"#,
		None,
		None,
		"once\n(255, 99, 3)\n",
		"",
	);
	check(
		"index-push",
		r#"pub fn main(_){println!("once");let x=b"abc";x.push(x[0]);(x[3],x.len())}"#,
		None,
		None,
		"once\n(97, 4)\n",
		"",
	);
	check(
		"index-save",
		r#"pub fn main(_){println!("once");let x=b"abc";let r=x[2];x.push(98);(r,x[3])}"#,
		None,
		None,
		"once\n(99, 98)\n",
		"",
	);
	check(
		"index-guard",
		r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc" if x[1]==98u64=>1,_=>0}}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"index-condition",
		r#"pub fn main(_){println!("once");if b"a"[0]==97u64{1}else{2}}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"index-effects",
		r#"pub fn main(_){println!("once");println!("before");let n=b"abc"[1];println!("{:?}",n);b"a"[0];println!("after");42}"#,
		None,
		None,
		"once\nbefore\n98\nafter\n42\n",
		"",
	);
	check(
		"index-panic",
		r#"pub fn main(_){println!("once");b"abc"[0];panic!("stop")}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 43: Panicked: stop\n  pub fn main(_){println!(\"once\");b\"abc\"[0];panic!(\"stop\")}\n                                            ^\n",
	);
	check(
		"index-loop",
		r#"pub fn main(_){println!("once");let x=b"abc";let i=0;while i<3{println!("{:?}",x[i]);b"c"[0];i+=1;}i}"#,
		None,
		None,
		"once\n97\n98\n99\n3\n",
		"",
	);
	check(
		"index-nested",
		r#"pub fn main(_){println!("once");let x=b"abc";if true{let i=2;x[i]}else{0u64}}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-early",
		r#"pub fn main(_){println!("once");let i=2;let x=b"abc";x[i]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-discard",
		r#"pub fn main(_){println!("once");b"a"[0];b"a"[0];42}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"index-short",
		r#"pub fn main(_){println!("once");false && b""[0]==1u64}"#,
		None,
		None,
		"once\nfalse\n",
		"",
	);
	check(
		"index-seal-local",
		r#"pub fn main(_){println!("once");let x=b"abc";x[0];x}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"index-seal-copy",
		r#"pub fn main(_){println!("once");let x=b"abc";x[1];x.clone()}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"index-seal-literal",
		r#"pub fn main(_){println!("once");b"a"[0];b"a"}"#,
		None,
		None,
		"once\nb\"a\"\n",
		"",
	);
	check(
		"index-seal-match",
		r#"pub fn main(_){println!("once");let x=b"abc";x[0];match x{b"a"=>42,_=>x}}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"index-match",
		r#"pub fn main(_){println!("once");match b"a"[0]{97u64=>1,_=>0}}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"index-destructure",
		r#"pub fn main(_){println!("once");let (a,b)=(b"ab"[0],b"ab"[1]);(a,b)}"#,
		None,
		None,
		"once\n(97, 98)\n",
		"",
	);
	check(
		"index-fail-sibling",
		r#"pub fn main(_){println!("once");(b"a"[0],b""[0])}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 42: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");(b\"a\"[0],b\"\"[0])}\n                                           ^\n",
	);
	check(
		"index-pin-a",
		r#"pub fn main(_){println!("once");let x=b"a";x[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-pin-ab",
		r#"pub fn main(_){println!("once");b"ab"[1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-pin-oob",
		r#"pub fn main(_){println!("once");let x=b"a";x[4]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 44: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");let x=b\"a\";x[4]}\n                                             ^\n",
	);
	check(
		"index-sizes",
		r#"pub fn main(_){println!("once");let x=b"abc";(x.len(),x.capacity(),x.is_empty())}"#,
		None,
		None,
		"once\n(3, 3, false)\n",
		"",
	);
	check(
		"index-ends",
		r#"pub fn main(_){println!("once");let x=b"abc";(x.first(),x.last())}"#,
		None,
		None,
		"once\n(Some(97), Some(99))\n",
		"",
	);
	check(
		"index-shadow",
		r#"pub fn main(_){println!("once");let x=b"abc";let x=[2];x[0]}"#,
		None,
		None,
		"once\n2\n",
		"",
	);
	check(
		"index-match-lit",
		r#"pub fn main(_){println!("once");match b"a"{b"a"=>1,_=>0}}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"index-returned",
		r#"pub fn main(_){println!("once");b"abc"}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"index-vector",
		r#"pub fn main(_){println!("once");[1][0]}"#,
		None,
		None,
		"once\n1\n",
		"",
	);
	check(
		"index-vector-neg",
		r#"pub fn main(_){println!("once");[1][-1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");[1][-1]}\n                                  ^\n",
	);
	check(
		"index-vector-oob",
		r#"pub fn main(_){println!("once");[1][2]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Index out of bounds, the length is `1` but the index is `2`\n  pub fn main(_){println!(\"once\");[1][2]}\n                                  ^\n",
	);
	check(
		"index-vector-fault",
		r#"pub fn main(_){println!("once");[1][1/0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 37: Division by zero in `i64` division (`/`)\n  pub fn main(_){println!(\"once\");[1][1/0]}\n                                      ^\n",
	);
	check(
		"index-vector-string",
		r#"pub fn main(_){println!("once");[1]["a"]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Expected number type, but found `std::string::String`\n  pub fn main(_){println!(\"once\");[1][\"a\"]}\n                                  ^\n",
	);
	check(
		"index-vector-float",
		r#"pub fn main(_){println!("once");[1][1.0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Expected number type, but found `std::f64`\n  pub fn main(_){println!(\"once\");[1][1.0]}\n                                  ^\n",
	);
	check(
		"index-sealed",
		r#"fn leaf(){let x=b"abc";x.clone()}fn relay(){leaf()}pub fn main(_){println!("once");relay().len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"index-effect",
		r#"pub fn main(_){println!("once");let x=b"abc";x[{x.push(100);3}]}"#,
		None,
		None,
		"once\n100\n",
		"",
	);
	check(
		"index-method-effect",
		r#"pub fn main(_){println!("once");let x=b"abc";x[(0).max({x.push(100);3})]}"#,
		None,
		None,
		"once\n100\n",
		"",
	);
	check(
		"index-nested-effect",
		r#"pub fn main(_){println!("once");let x=b"abc";x[1+{x.push(100);2}]}"#,
		None,
		None,
		"once\n100\n",
		"",
	);
	check(
		"index-range",
		r#"pub fn main(_){println!("once");let x=b"abc";x[0..1]}"#,
		None,
		None,
		"once\nb\"a\"\n",
		"",
	);
	check(
		"index-assign",
		r#"pub fn main(_){println!("once");let x=b"abc";x[0]=1;x.len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"index-compound",
		r#"pub fn main(_){println!("once");let x=b"abc";x[0]+=1;x.len()}"#,
		None,
		None,
		"once\n3\n",
		"",
	);
	check(
		"index-get",
		r#"pub fn main(_){println!("once");let x=b"abc";x.get(0)}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 46: no method `get` on `std::bytes::Bytes`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";x.get(0)}\n                                               ^\n",
	);
	check(
		"index-clear",
		r#"pub fn main(_){println!("once");let x=b"abc";x.clear();x.len()}"#,
		None,
		None,
		"once\n0\n",
		"",
	);
	check(
		"index-other",
		r#"pub fn main(_){println!("once");let x=b"abc";x.pop()}"#,
		None,
		None,
		"once\nSome(99)\n",
		"",
	);
	check(
		"index-alias",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=(x);y[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-computed",
		r#"pub fn main(_){println!("once");let x=b"abc";x.clone()[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-dead-alias",
		r#"pub fn main(_){println!("once");let x=b"abc";if false{let y=(x);}x[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-capture",
		r#"pub fn main(_){println!("once");let x=b"abc";let f=|| x[0];f()}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-host",
		r#"pub fn main(_){println!("once");let x=b"abc";dbg!([x]);42}"#,
		None,
		None,
		"once\n[[97, 98, 99]]\n42\n",
		"",
	);
	check(
		"index-veto",
		r#"pub fn main(_){println!("once");let x=b"abc";let y=x.clone();let z=y.clone();if false{let q=(z);}x[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-store",
		r#"pub fn main(_){println!("once");let x=b"abc";x=b"c";x[0]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-beside",
		r#"pub fn main(_){println!("once");let x=b"abc";x[0];x.clear();42}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"index-mixed-clone",
		r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c[true]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 62: Expected number type, but found `std::bool`\n  pub fn main(_){println!(\"once\");let x=b\"abc\";let c=x.clone();c[true]}\n                                                               ^\n",
	);
	check(
		"index-write-lit",
		r#"pub fn main(_){println!("once");b"a"[0]=1;42}"#,
		None,
		None,
		"once\n42\n",
		"",
	);
	check(
		"index-computed-convert",
		r#"pub fn main(_){println!("once");let s="a";s.into_bytes()[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-constructor",
		r#"pub fn main(_){println!("once");let x=Bytes::new();x[0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 52: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");let x=Bytes::new();x[0]}\n                                                     ^\n",
	);
	check(
		"index-branch",
		r#"pub fn main(_){println!("once");(if true{b""}else{b"a"})[0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");(if true{b\"\"}else{b\"a\"})[0]}\n                                  ^\n",
	);
	check(
		"index-literal-clone",
		r#"pub fn main(_){println!("once");b"a".clone()[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-conversion",
		r#"pub fn main(_){println!("once");let s="a";s.into_bytes()}"#,
		None,
		None,
		"once\nb\"a\"\n",
		"",
	);
	check(
		"index-converted-veto",
		r#"pub fn main(_){println!("once");let s="a";let x=s.into_bytes();x[1.0]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 64: Expected number type, but found `std::f64`\n  pub fn main(_){println!(\"once\");let s=\"a\";let x=s.into_bytes();x[1.0]}\n                                                                 ^\n",
	);
	check(
		"index-const",
		r#"const X=b"a";pub fn main(_){println!("once");X[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-call-result",
		r#"fn leaf(){b"abc"}pub fn main(_){println!("once");leaf()[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-argument",
		r#"fn f(i){let x=b"abc";x[i]}pub fn main(_){println!("once");f(1)}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-c16g-0",
		r#"pub fn main(_){println!("once");b"abc"[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-c16g-1",
		r#"pub fn main(_){println!("once");b"abc"[2]}"#,
		None,
		None,
		"once\n99\n",
		"",
	);
	check(
		"index-c16g-2",
		r#"pub fn main(_){println!("once");b"abc"[3]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");b\"abc\"[3]}\n                                  ^\n",
	);
	check(
		"index-c16g-3",
		r#"pub fn main(_){println!("once");b"abc"[-1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Failed to convert value `-1` to integer `usize`\n  pub fn main(_){println!(\"once\");b\"abc\"[-1]}\n                                  ^\n",
	);
	check(
		"index-c16g-4",
		r#"pub fn main(_){println!("once");b"abc"[0..2]}"#,
		None,
		None,
		"once\nb\"ab\"\n",
		"",
	);
	check(
		"index-c16g-5",
		r#"pub fn main(_){println!("once");b"abc"[1..]}"#,
		None,
		None,
		"once\nb\"bc\"\n",
		"",
	);
	check(
		"index-c16g-6",
		r#"pub fn main(_){println!("once");b"abc"[..2]}"#,
		None,
		None,
		"once\nb\"ab\"\n",
		"",
	);
	check(
		"index-c16g-7",
		r#"pub fn main(_){println!("once");b"abc"[..]}"#,
		None,
		None,
		"once\nb\"abc\"\n",
		"",
	);
	check(
		"index-c16g-8",
		r#"pub fn main(_){println!("once");b"abc"[1..=2]}"#,
		None,
		None,
		"once\nb\"bc\"\n",
		"",
	);
	check(
		"index-c16g-9",
		r#"pub fn main(_){println!("once");b"abc"[2..1]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");b\"abc\"[2..1]}\n                                  ^\n",
	);
	check(
		"index-c16g-10",
		r#"pub fn main(_){println!("once");b"abc"[0..4]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Panicked: missing bytes slice\n  pub fn main(_){println!(\"once\");b\"abc\"[0..4]}\n                                  ^\n",
	);
	check(
		"index-c16g-11",
		r#"pub fn main(_){println!("once");b"abc"[true]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Expected number type, but found `std::bool`\n  pub fn main(_){println!(\"once\");b\"abc\"[true]}\n                                  ^\n",
	);
	check(
		"index-c16g-12",
		r#"pub fn main(_){println!("once");b"abc"["x"]}"#,
		None,
		None,
		"once\n",
		"runtime error at $ROOT/main.rn, line 1, column 33: Expected number type, but found `std::string::String`\n  pub fn main(_){println!(\"once\");b\"abc\"[\"x\"]}\n                                  ^\n",
	);
	check(
		"index-c16g-13",
		r#"pub fn main(_){println!("once");b"abc"[..=1]}"#,
		None,
		None,
		"once\nb\"ab\"\n",
		"",
	);
	check(
		"index-c16g-14",
		r#"pub fn main(_){println!("once");b"abc"[3..3]}"#,
		None,
		None,
		"once\nb\"\"\n",
		"",
	);
	check(
		"index-sync-main-literal",
		r#"pub fn main(_){println!("once");b"abc"[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-async-main-literal",
		r#"pub async fn main(_){println!("once");b"abc"[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-sync-helper-literal",
		r#"pub fn main(_){println!("once");f()}fn f(){b"abc"[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-async-helper-literal",
		r#"pub async fn main(_){println!("once");f()}fn f(){b"abc"[0]}"#,
		None,
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-sync-main-local",
		r#"pub fn main(_){println!("once");let x=b"abc";x[1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-async-main-local",
		r#"pub async fn main(_){println!("once");let x=b"abc";x[1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-sync-helper-local",
		r#"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";x[1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-async-helper-local",
		r#"pub async fn main(_){println!("once");f()}fn f(){let x=b"abc";x[1]}"#,
		None,
		None,
		"once\n98\n",
		"",
	);
	check(
		"index-module",
		r#"mod helper;pub fn main(args){println!("once");helper::value()}"#,
		Some(r#"pub fn value(){b"a"[0]}"#),
		None,
		"once\n97\n",
		"",
	);
	check(
		"index-shift-literal-before",
		r#"fn f(){println!("{:x}",255);}pub fn main(_){println!("once");b"abc"[0];f();42}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"index-shift-literal-after",
		r#"pub fn main(_){println!("once");b"abc"[0];f();42}fn f(){println!("{:x}",255);}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"index-shift-local-before",
		r#"fn f(){println!("{:x}",255);}pub fn main(_){println!("once");let x=b"abc";x[1];f();42}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"index-shift-local-after",
		r#"pub fn main(_){println!("once");let x=b"abc";x[1];f();42}fn f(){println!("{:x}",255);}"#,
		None,
		None,
		"once\nff\n42\n",
		"",
	);
	check(
		"index-earlier",
		r#"pub fn main(_){println!("once");println!("{:x}",255);b"abc"[0]}"#,
		None,
		None,
		"once\nff\n97\n",
		"",
	);
	check(
		"index-format-length",
		r#"fn leaf(){let x=b"abc";x.clone()}pub fn main(_){println!("once");b"ab"[1];println!("{:04} {:03}",7,5);leaf().len()}"#,
		None,
		None,
		"once\n0007 005\n3\n",
		"",
	);
}

#[test]
fn byte_index_work_preserves_ordered_effect_prefixes() {
	let root = scratch("byte-index-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){println!("once");let i=0;while i<20{println!("{}",i);i+=1;}b"abc"[0]}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n97\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn byte_mutations_match_the_file_oracle() {
	let budget = "2000000";
	let check = |name: &str,
	             source: &str,
	             module: Option<&str>,
	             refusal: Option<&str>,
	             exit: i32| {
		let root = scratch(&format!("mutation-{name}"));
		fs::write(root.join("main.rn"), source).unwrap();
		if let Some(helper) = module {
			fs::write(root.join("helper.rn"), helper).unwrap();
		}
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(reference.status.code(), Some(exit), "{name}: {reference:?}");
			if name.starts_with("group-") {
				assert!(reference.stdout.is_empty());
				let expected = if name == "group-write" {
					"Cannot assign to expression"
				} else {
					"Unsupported binary expression"
				};
				assert!(
					String::from_utf8_lossy(&reference.stderr)
						.lines()
						.next()
						.unwrap()
						.ends_with(&format!(", line 1, column 46: {expected}"))
				);
			}
			assert_eq!(actual, reference, "{name}: {source}");
			let mut diagnostic = actual;
			if name.ends_with("-unit")
				|| matches!(
					name,
					"literal" | "literalset" | "computed" | "computedset" | "call" | "call-write"
				) {
				assert_eq!(refusal, None);
				assert_eq!(diagnostic.status.code(), Some(0));
				assert!(diagnostic.stderr.is_empty());
				diagnostic.stderr = b"rnx: result=Unit\n".to_vec();
			}
			conditional_number_route(&root, native, budget, refusal, &diagnostic);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	};
	// Check both empty and populated versions of each ownership path.
	for (kind, decl) in [
		("bound", r##"let x=b"abc";"##),
		("copy", r##"let o=b"abc";let x=o.clone();"##),
		(
			"chain",
			r##"let o=b"abc";let c=o.clone();let x=c.clone();"##,
		),
		("conversion", r##"let s="abc";let x=s.into_bytes();"##),
		(
			"conversion-copy",
			r##"let s="abc";let y=s.into_bytes();let x=y.clone();"##,
		),
	] {
		for empty in [false, true] {
			let decl = if empty {
				decl.replace("abc", "")
			} else {
				decl.to_owned()
			};
			let suffix = if empty { "-empty" } else { "" };
			for (tag, tail, status) in [
				(
					"observe",
					"x.clear();(x.len(),x.capacity(),x.is_empty(),x.first(),x.last())",
					0,
				),
				("read", "x.clear();x[0]", 1),
				("seal", "x.clear();x.clear();x", 0),
				(
					"push",
					"x.clear();let c=x.capacity();x.push(128);(c,x.capacity(),x[0])",
					0,
				),
				(
					"cloneafter",
					"x.clear();let z=x.clone();(x.capacity(),z.capacity(),z.len())",
					0,
				),
				("unit", "x.clear()", 0),
				(
					"key-group",
					"x[((1))]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					i32::from(empty),
				),
				(
					"key-signed",
					"x[1i64]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					i32::from(empty),
				),
				(
					"key-unsigned",
					"x[1u64]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					i32::from(empty),
				),
				(
					"key-neg",
					"x[-(-1)]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					i32::from(empty),
				),
				(
					"key-arithmetic",
					"x[((1+2)*2-2)/2%3]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					i32::from(empty),
				),
				(
					"key-uop",
					"x[2u64-1u64]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					i32::from(empty),
				),
				(
					"key-local",
					"let j=1;x[j]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					i32::from(empty),
				),
				(
					"key-first",
					"x[0]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					i32::from(empty),
				),
				(
					"key-last",
					"x[2]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					i32::from(empty),
				),
				(
					"key-length",
					if empty {
						"x[0]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())"
					} else {
						"x[3]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())"
					},
					1,
				),
				(
					"key-past",
					if empty {
						"x[1]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())"
					} else {
						"x[4]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())"
					},
					1,
				),
				(
					"key-negative",
					"x[-1]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					1,
				),
				(
					"key-imax",
					"x[9223372036854775807i64]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					1,
				),
				(
					"key-umax",
					"x[18446744073709551615u64]=255;(x[0],x[1],x[2],x.first(),x.last(),x.len(),x.capacity(),x.is_empty())",
					1,
				),
				("rhs-group", "x[0]=((1));x", i32::from(empty)),
				("rhs-signed", "x[0]=1i64;x", i32::from(empty)),
				("rhs-unsigned", "x[0]=1u64;x", i32::from(empty)),
				("rhs-neg", "x[0]=-(-1);x", i32::from(empty)),
				("rhs-arithmetic", "x[0]=((1+2)*2-2)/2%3;x", i32::from(empty)),
				("rhs-uop", "x[0]=2u64-1u64;x", i32::from(empty)),
				("rhs-local", "let j=1;x[0]=j;x", i32::from(empty)),
				("rhs-zero", "x[0]=0;x", i32::from(empty)),
				("rhs-ascii", "x[0]=127;x", i32::from(empty)),
				("rhs-high", "x[0]=128;x", i32::from(empty)),
				("rhs-last", "x[0]=255;x", i32::from(empty)),
				("rhs-big", "x[0]=256;x", 1),
				("rhs-negative", "x[0]=-1;x", 1),
				("rhs-imax", "x[0]=9223372036854775807i64;x", 1),
				("rhs-umax", "x[0]=18446744073709551615u64;x", 1),
				("rhs-byte", "x[0]=b'z';x", i32::from(empty)),
			] {
				let source = format!(r#"pub fn main(_){{println!("once");{decl}{tail}}}"#);
				check(
					&format!("{kind}{suffix}-{tag}"),
					&source,
					None,
					None,
					status,
				);
			}
		}
	}
	check(
		"prec-0-both",
		r##"pub fn main(_){println!("once");let x=b"";x[1/0]=2/0}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-0-both",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[1/0]=2/0)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-0-rhs",
		r##"pub fn main(_){println!("once");let x=b"";x[-1]=1/0}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-0-rhs",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[-1]=1/0)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-0-negative",
		r##"pub fn main(_){println!("once");let x=b"";x[-1]=256}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-0-negative",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[-1]=256)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-0-bounds",
		r##"pub fn main(_){println!("once");let x=b"";x[0]=256}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-0-bounds",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[0]=256)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-0-value",
		r##"pub fn main(_){println!("once");let x=b"";x[0]=1/0}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-0-value",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[0]=1/0)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-0-key",
		r##"pub fn main(_){println!("once");let x=b"";x[1/0]=1}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-0-key",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[1/0]=1)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-0-overflow",
		r##"pub fn main(_){println!("once");let x=b"";x[9223372036854775807i64+1]=3}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-0-overflow",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[9223372036854775807i64+1]=3)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-0-underflow",
		r##"pub fn main(_){println!("once");let x=b"";x[0]=0u64-1u64}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-0-underflow",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"";println!("helper");(side(),x[0]=0u64-1u64)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-3-both",
		r##"pub fn main(_){println!("once");let x=b"abc";x[1/0]=2/0}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-3-both",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[1/0]=2/0)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-3-rhs",
		r##"pub fn main(_){println!("once");let x=b"abc";x[-1]=1/0}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-3-rhs",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[-1]=1/0)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-3-negative",
		r##"pub fn main(_){println!("once");let x=b"abc";x[-1]=256}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-3-negative",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[-1]=256)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-3-bounds",
		r##"pub fn main(_){println!("once");let x=b"abc";x[3]=256}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-3-bounds",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[3]=256)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-3-value",
		r##"pub fn main(_){println!("once");let x=b"abc";x[3]=1/0}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-3-value",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[3]=1/0)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-3-key",
		r##"pub fn main(_){println!("once");let x=b"abc";x[1/0]=1}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-3-key",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[1/0]=1)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-3-overflow",
		r##"pub fn main(_){println!("once");let x=b"abc";x[9223372036854775807i64+1]=3}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-3-overflow",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[9223372036854775807i64+1]=3)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"prec-3-underflow",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=0u64-1u64}"##,
		None,
		None,
		1,
	);
	check(
		"prec-helper-3-underflow",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";println!("helper");(side(),x[0]=0u64-1u64)}fn side(){println!("sibling");7}"##,
		None,
		None,
		1,
	);
	check(
		"live-clear-copy",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.clear();(x[0],c.len())}"##,
		None,
		None,
		0,
	);
	check(
		"live-clear-origin",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();x.clear();(c[0],x.len())}"##,
		None,
		None,
		0,
	);
	check(
		"live-set-copy",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c[1]=0;(x[1],c[1])}"##,
		None,
		None,
		0,
	);
	check(
		"live-set-origin",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();x[1]=0;(c[1],x[1])}"##,
		None,
		None,
		0,
	);
	check(
		"live-clear-spare",
		r##"pub fn main(_){println!("once");let x=b"abc";x.push(255);x.clear();x.push(65);(x.capacity(),x.first())}"##,
		None,
		None,
		0,
	);
	check(
		"live-group",
		r##"pub fn main(_){println!("once");let x=b"abc";(x)[0]=122;x}"##,
		None,
		None,
		0,
	);
	check(
		"live-clear-group",
		r##"pub fn main(_){println!("once");let x=b"abc";((x)).clear();x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"live-saved",
		r##"pub fn main(_){println!("once");let x=b"abc";let r=x[0];let a=x.first();let b=x.last();x[0]=255;let z=x[0];x.clear();(r,a,b,z,x.len())}"##,
		None,
		None,
		0,
	);
	check(
		"live-loop",
		r##"pub fn main(_){println!("once");let x=b"abc";let i=0;while i<3{x[i]=i+128;i+=1;}x}"##,
		None,
		None,
		0,
	);
	check(
		"live-clear-loop",
		r##"pub fn main(_){println!("once");let x=b"abc";let j=0;while j<3{x.clear();x.push(j);j+=1;}x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"live-locals",
		r##"pub fn main(_){println!("once");let x=b"abc";let i=0;let v=i+1;i+=1;v=130;x[i]=v;x[1]}"##,
		None,
		None,
		0,
	);
	check(
		"live-prior",
		r##"pub fn main(_){println!("once");let x=b"abc";let j={println!("prior");1};x[j]=j;x[j]}"##,
		None,
		None,
		0,
	);
	check(
		"live-shadow",
		r##"pub fn main(_){println!("once");let x=b"abc";{let x=[1];x[0]=9;}x[0]=65;x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"live-sibling",
		r##"pub fn main(_){println!("once");let x=b"abc";(x[0],x[0]=65,x[0],x.clear(),x.len())}"##,
		None,
		None,
		0,
	);
	check(
		"live-sibling-fail",
		r##"pub fn main(_){println!("once");let x=b"abc";(x[0]=120,b""[0])}"##,
		None,
		None,
		1,
	);
	check(
		"live-unit",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=127}"##,
		None,
		None,
		0,
	);
	check(
		"live-match",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=122;match x {b"zbc"=>1,_=>0}}"##,
		None,
		None,
		0,
	);
	check(
		"live-copy-tail",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=1;x.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"live-seal-match",
		r##"pub fn main(_){println!("once");let x=b"abc";x.clear();match x{b"a"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"live-observe",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=255;dbg!(x);x.clear();dbg!(x);x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"live-conditional",
		r##"pub fn main(_){println!("once");let x=b"abc";if false{x[-1]=256;}x[0]=1;x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"live-compound-key",
		r##"pub fn main(_){println!("once");let x=b"abc";let i=0u64;i+=1u64;x[i]=i;x[1]}"##,
		None,
		None,
		0,
	);
	check(
		"live-same-slot",
		r##"pub fn main(_){println!("once");let x=b"abc";let i=0;x[i]=i;x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"live-earlier-local",
		r##"pub fn main(_){println!("once");let j=0;let v=1;let x=b"abc";x[j]=v;x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"live-postclear",
		r##"pub fn main(_){println!("once");let x=b"abc";x.clear();x[0]=255;x}"##,
		None,
		None,
		1,
	);
	check(
		"utf8",
		r##"pub fn main(_){println!("once");let s="hé";let x=s.into_bytes();x[1]=255;let y=x.clone();x.clear();(x.len(),y[1])}"##,
		None,
		None,
		0,
	);
	check(
		"literal",
		r##"pub fn main(_){println!("once");b"abc".clear()}"##,
		None,
		None,
		0,
	);
	check(
		"literalset",
		r##"pub fn main(_){println!("once");b"abc"[0]=1}"##,
		None,
		None,
		0,
	);
	check(
		"computed",
		r##"pub fn main(_){println!("once");let s="abc";s.into_bytes().clear()}"##,
		None,
		None,
		0,
	);
	check(
		"computedset",
		r##"pub fn main(_){println!("once");let s="abc";s.into_bytes()[0]=1}"##,
		None,
		None,
		0,
	);
	check(
		"call",
		r##"fn f(){b"abc"}pub fn main(_){println!("once");f().clear()}"##,
		None,
		None,
		0,
	);
	check(
		"call-write",
		r##"fn f(){b"abc"}pub fn main(_){println!("once");f()[0]=1}"##,
		None,
		None,
		0,
	);
	check(
		"deny-alias",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=(x);y[0]=120;x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-alias-clear",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=(x);y.clear();x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-alias-other",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=(x);x[0]=120;y}"##,
		None,
		None,
		0,
	);
	check(
		"deny-rebind",
		r##"pub fn main(_){println!("once");let x=b"abc";x=b"d";x.clear();x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-capture",
		r##"pub fn main(_){println!("once");let x=b"abc";let f=||x.len();x.clear();f()}"##,
		None,
		None,
		0,
	);
	check(
		"pop",
		r##"pub fn main(_){println!("once");let x=b"abc";x.pop()}"##,
		None,
		None,
		0,
	);
	check(
		"extend",
		r##"pub fn main(_){println!("once");let x=b"abc";x.extend(b"x");x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-truncate",
		r##"pub fn main(_){println!("once");let x=b"abc";x.truncate(1);x}"##,
		None,
		None,
		1,
	);
	check(
		"clear-argument",
		r##"pub fn main(_){println!("once");let x=b"abc";x.clear(1)}"##,
		None,
		None,
		1,
	);
	check(
		"deny-clone",
		r##"pub fn main(_){println!("once");let x=b"abc";x.clone().clear();x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-cloneset",
		r##"pub fn main(_){println!("once");let x=b"abc";x.clone()[0]=120;x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-veto",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x.clone();let z=y.clone();z[0]=x[1];x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-overflow",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=255;x[0]+=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"deny-wrong-reassign",
		r##"pub fn main(_){println!("once");let x=b"abc";let i=0;if false{i=1.0;}x[i]=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-block-effect",
		r##"pub fn main(_){println!("once");let x=b"abc";x[{x.push(100);3}]=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-value-effect",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]={x.push(100);120};x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-other",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=b"c";x[0]=y[0];x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-effect-method",
		r##"pub fn main(_){println!("once");let x=b"abc";x[(0).max({x.push(100);3})]=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-compound-group",
		r##"pub fn main(_){println!("once");let x=b"abc";(x)[0]+=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"deny-conditional",
		r##"pub fn main(_){println!("once");let x=b"abc";(if true{x}else{x})[0]=2;x}"##,
		None,
		None,
		0,
	);
	check(
		"alias-capture-clear",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let f=||y.clear();f();x}"##,
		None,
		None,
		0,
	);
	check(
		"compound-0",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]+=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"compound-1",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]-=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"compound-2",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]*=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"compound-3",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]/=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"compound-4",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]%=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"compound-5",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]&=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"compound-6",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]|=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"compound-7",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]^=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"compound-8",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]<<=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"compound-9",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]>>=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"underflow",
		r##"pub fn main(_){println!("once");let x=b"\x00";x[0]-=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"overflow",
		r##"pub fn main(_){println!("once");let x=b"\xff";x[0]+=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-k-call",
		r##"fn key(){1}pub fn main(_){println!("once");let x=b"abc";x[key()]=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-v-call",
		r##"fn key(){1}pub fn main(_){println!("once");let x=b"abc";x[0]=key();x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-k-block",
		r##"pub fn main(_){println!("once");let x=b"abc";x[{1}]=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-v-block",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]={1};x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-k-nested",
		r##"pub fn main(_){println!("once");let x=b"abc";x[1+{1}]=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-v-nested",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=1+{1};x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-k-method",
		r##"pub fn main(_){println!("once");let x=b"abc";x[(1).abs()]=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-v-method",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=(1).abs();x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-k-neg",
		r##"pub fn main(_){println!("once");let x=b"abc";x[-(1+{1})]=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-v-neg",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=-(1+{1});x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-k-const",
		r##"const I=1;pub fn main(_){println!("once");let x=b"abc";x[I]=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-v-const",
		r##"const I=1;pub fn main(_){println!("once");let x=b"abc";x[0]=I;x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-k-read",
		r##"pub fn main(_){println!("once");let x=b"abc";x[x[1]]=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-v-read",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=x[1];x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-k-length",
		r##"pub fn main(_){println!("once");let x=b"abc";x[x.len()]=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-v-length",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=x.len();x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-k-float",
		r##"pub fn main(_){println!("once");let x=b"abc";x[1.0]=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-v-float",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=1.0;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-k-text",
		r##"pub fn main(_){println!("once");let x=b"abc";x["s"]=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-v-text",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]="s";x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-k-boolean",
		r##"pub fn main(_){println!("once");let x=b"abc";x[true]=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-v-boolean",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=true;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-k-mixed",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0+1u64]=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-v-mixed",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=0+1u64;x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-k-bit",
		r##"pub fn main(_){println!("once");let x=b"abc";x[1&1]=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-v-bit",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=1&1;x}"##,
		None,
		None,
		0,
	);
	check(
		"reject-k-range",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0..1]=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-v-range",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=0..1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-k-assign",
		r##"pub fn main(_){println!("once");let x=b"abc";let i=0;x[i=1]=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-v-assign",
		r##"pub fn main(_){println!("once");let x=b"abc";let i=0;x[0]=i=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-k-badvar",
		r##"pub fn main(_){println!("once");let x=b"abc";let i=1.0;x[i]=1;x}"##,
		None,
		None,
		1,
	);
	check(
		"reject-v-badvar",
		r##"pub fn main(_){println!("once");let x=b"abc";let i=1.0;x[0]=i;x}"##,
		None,
		None,
		1,
	);
	check(
		"constant",
		r##"const X=b"a";pub fn main(_){println!("once");X[0]=1;42}"##,
		None,
		None,
		0,
	);
	check(
		"constant-clear",
		r##"const X=b"a";pub fn main(_){println!("once");X.clear();42}"##,
		None,
		None,
		0,
	);
	check(
		"param",
		r##"fn f(i){let x=b"abc";x[i]=1;x.len()}pub fn main(_){println!("once");f(1)}"##,
		None,
		None,
		0,
	);
	check(
		"control-sizes",
		r##"pub fn main(_){println!("once");let x=b"abc";(x.len(),x.capacity(),x.is_empty())}"##,
		None,
		None,
		0,
	);
	check(
		"control-ends",
		r##"pub fn main(_){println!("once");let x=b"abc";(x.first(),x.last())}"##,
		None,
		None,
		0,
	);
	check(
		"control-read",
		r##"pub fn main(_){println!("once");let x=b"abc";x[1]}"##,
		None,
		None,
		0,
	);
	check(
		"control-push",
		r##"pub fn main(_){println!("once");let x=b"abc";x.push(65);x[3]}"##,
		None,
		None,
		0,
	);
	check(
		"control-self",
		r##"pub fn main(_){println!("once");let x=b"abc";x.push(x);42}"##,
		None,
		None,
		1,
	);
	check(
		"control-direct",
		r##"pub fn main(_){println!("once");let x=b"abc";x}"##,
		None,
		None,
		0,
	);
	check(
		"control-clone",
		r##"pub fn main(_){println!("once");let x=b"abc";x.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"control-match",
		r##"pub fn main(_){println!("once");let x=b"abc";match x {b"z"=>0,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"literal-return",
		r##"pub fn main(_){println!("once");b"a"}"##,
		None,
		None,
		0,
	);
	check(
		"forward",
		r##"fn leaf(){let x=b"abc";x.clone()}fn relay(){leaf()}pub fn main(_){println!("once");relay().len()}"##,
		None,
		None,
		0,
	);
	check(
		"vector-ok",
		r##"pub fn main(_){println!("once");let v=[1,2];v[0]=9;v}"##,
		None,
		None,
		0,
	);
	check(
		"vector-negative",
		r##"pub fn main(_){println!("once");let v=[1,2];v[-1]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"vector-missing",
		r##"pub fn main(_){println!("once");let v=[1,2];v[4]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"vector-float",
		r##"pub fn main(_){println!("once");let v=[1,2];v[1.0]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"vector-string",
		r##"pub fn main(_){println!("once");let v=[1,2];v["k"]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"vector-fault",
		r##"pub fn main(_){println!("once");let v=[1,2];v[1/0]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"vector-bool",
		r##"pub fn main(_){println!("once");let v=[1,2];v[false]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"vector-umax",
		r##"pub fn main(_){println!("once");let v=[1,2];v[18446744073709551615u64]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"vector-rhs",
		r##"pub fn main(_){println!("once");let v=[1,2];v[0]=1/0;v}"##,
		None,
		None,
		1,
	);
	check(
		"vector-group",
		r##"pub fn main(_){println!("once");let v=[1,2];((v))[0]=2;v}"##,
		None,
		None,
		0,
	);
	check(
		"object-ok",
		r##"pub fn main(_){println!("once");let v=#{"k":1};v["k"]=9;v}"##,
		None,
		None,
		0,
	);
	check(
		"object-negative",
		r##"pub fn main(_){println!("once");let v=#{"k":1};v[-1]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"object-missing",
		r##"pub fn main(_){println!("once");let v=#{"k":1};v["z"]=9;v}"##,
		None,
		None,
		0,
	);
	check(
		"object-float",
		r##"pub fn main(_){println!("once");let v=#{"k":1};v[1.0]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"object-string",
		r##"pub fn main(_){println!("once");let v=#{"k":1};v["k"]=9;v}"##,
		None,
		None,
		0,
	);
	check(
		"object-fault",
		r##"pub fn main(_){println!("once");let v=#{"k":1};v[1/0]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"object-bool",
		r##"pub fn main(_){println!("once");let v=#{"k":1};v[false]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"object-umax",
		r##"pub fn main(_){println!("once");let v=#{"k":1};v[18446744073709551615u64]=9;v}"##,
		None,
		None,
		1,
	);
	check(
		"object-rhs",
		r##"pub fn main(_){println!("once");let v=#{"k":1};v["k"]=1/0;v}"##,
		None,
		None,
		1,
	);
	check(
		"object-group",
		r##"pub fn main(_){println!("once");let v=#{"k":1};((v))["k"]=2;v}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-methods-clear",
		r##"pub fn main(_){println!("once");let a=b"abc";a.clear();a}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-mutation-set",
		r##"pub fn main(_){println!("once");let a=b"abc";a[1]=b'z';a}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-mutation-alias-set",
		r##"pub fn main(_){println!("once");let a=b"abc";let b=a;b[0]=b'z';(a,b)}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-mutation-slice-copy",
		r##"pub fn main(_){println!("once");let a=b"abc";let b=a[0..2];b[0]=b'z';(a,b)}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-mutation-set-oob",
		r##"pub fn main(_){println!("once");let a=b"a";a[1]=b'z';a}"##,
		None,
		None,
		1,
	);
	check(
		"c16g-mutation-set-negative",
		r##"pub fn main(_){println!("once");let a=b"a";a[-1]=b'z';a}"##,
		None,
		None,
		1,
	);
	check(
		"c16g-mutation-set-i64",
		r##"pub fn main(_){println!("once");let a=b"a";a[0]=97;a}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-effects-set",
		r##"pub fn main(_){println!("once");let a=b"ab";a[{println!("1");0}]={println!("2");b'z'};a}"##,
		None,
		None,
		0,
	);
	check(
		"pin-9898",
		r##"pub fn main(_){println!("once");let x=b"a";x.clear();x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"pin-10889",
		r##"pub fn main(_){println!("once");let x=b"a";x[0]=1;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"pin-10913",
		r##"pub fn main(_){println!("once");let x=b"a";x.clear();x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"pin-10993",
		r##"pub fn main(_){println!("once");let x=b"a";x.first();x.clear();42}"##,
		None,
		None,
		0,
	);
	check(
		"pin-11209",
		r##"pub fn main(){let x=b"";x.clear();true}"##,
		None,
		None,
		1,
	);
	check(
		"pin-12734",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=1;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"pin-12758",
		r##"pub fn main(_){println!("once");let x=b"abc";x.clear();x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"pin-12830",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0];x.clear();42}"##,
		None,
		None,
		0,
	);
	check(
		"sync-main-clear",
		r##"pub fn main(_){println!("once");let x=b"abc";x.clear();x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"async-main-clear",
		r##"pub async fn main(_){println!("once");let x=b"abc";x.clear();x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"sync-helper-clear",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";x.clear();x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"async-helper-clear",
		r##"pub async fn main(_){println!("once");f()}fn f(){let x=b"abc";x.clear();x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"module-clear",
		r##"mod helper;pub fn main(args){println!("once");helper::value()}"##,
		Some(r##"pub fn value(){let x=b"abc";x.clear();x.len()}"##),
		None,
		0,
	);
	check(
		"shift-clear-before",
		r##"fn f(){println!("{:x}",255);}pub fn main(_){println!("once");let x=b"abc";x.clear();x.len();f();42}"##,
		None,
		None,
		0,
	);
	check(
		"shift-clear-after",
		r##"pub fn main(_){println!("once");let x=b"abc";x.clear();x.len();f();42}fn f(){println!("{:x}",255);}"##,
		None,
		None,
		0,
	);
	check(
		"sync-main-set",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=1;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"async-main-set",
		r##"pub async fn main(_){println!("once");let x=b"abc";x[0]=1;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"sync-helper-set",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";x[0]=1;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"async-helper-set",
		r##"pub async fn main(_){println!("once");f()}fn f(){let x=b"abc";x[0]=1;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"module-set",
		r##"mod helper;pub fn main(args){println!("once");helper::value()}"##,
		Some(r##"pub fn value(){let x=b"abc";x[0]=1;x.len()}"##),
		None,
		0,
	);
	check(
		"shift-set-before",
		r##"fn f(){println!("{:x}",255);}pub fn main(_){println!("once");let x=b"abc";x[0]=1;x.len();f();42}"##,
		None,
		None,
		0,
	);
	check(
		"shift-set-after",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=1;x.len();f();42}fn f(){println!("{:x}",255);}"##,
		None,
		None,
		0,
	);
	check(
		"earlier",
		r##"pub fn main(_){println!("once");println!("{:x}",255);let x=b"abc";x.clear();42}"##,
		None,
		None,
		0,
	);
	check(
		"await-key",
		r##"pub async fn main(_){println!("once");let x=b"abc";x[f().await]=1;x.len()}async fn f(){1}"##,
		None,
		None,
		0,
	);
	check(
		"await-rhs",
		r##"pub async fn main(_){println!("once");let x=b"abc";x[0]=f().await;x.len()}async fn f(){1}"##,
		None,
		None,
		0,
	);
	check(
		"veto-converted",
		r##"pub fn main(_){println!("once");let s="ab";let x=s.into_bytes();x[0]=x[1];42}"##,
		None,
		None,
		0,
	);
	check(
		"veto-copy",
		r##"pub fn main(_){println!("once");let x=b"a";let c=x.clone();let y=c.clone();y[0]={1};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"veto-bind",
		r##"pub fn main(_){println!("once");let x=b"a";x=b"b";x[0]=1;x}"##,
		None,
		None,
		0,
	);
	check(
		"veto-copy-call",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.clear();let z=(c);z}"##,
		None,
		None,
		0,
	);
	check(
		"veto-literal-group",
		r##"pub fn main(_){println!("once");(b"abc")[0]=1;42}"##,
		None,
		None,
		0,
	);
	check(
		"veto-bare",
		r##"pub fn main(_){println!("once");let x=b"";x.pop();true}"##,
		None,
		None,
		0,
	);
	check(
		"write-cleared",
		r##"pub fn main(_){println!("once");let x=b"";x.push(65);x.clear();x.push(128);x[0]=0;x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"converted-independent",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x.clone();y[0]=255;(x[0],y[0])}"##,
		None,
		None,
		0,
	);
	check(
		"group-write",
		r##"pub fn main(_){println!("once");let x=b"abc";(x[0])=122;x}"##,
		None,
		Some("Assignment"),
		1,
	);
	check(
		"group-compound",
		r##"pub fn main(_){println!("once");let x=b"abc";(x[0])+=1;x}"##,
		None,
		Some("Assignment"),
		1,
	);
}

#[test]
fn byte_mutation_work_preserves_ordered_effect_prefixes() {
	let root = scratch("byte-mutation-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){println!("once");let x=b"abc";let i=0;while i<20{println!("{}",i);x[0]=i;i+=1;}x.clear();x.len()}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n0\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn shared_byte_locals_match_the_file_oracle() {
	let budget = "2000000";
	let check =
		|name: &str, source: &str, module: Option<&str>, refusal: Option<&str>, exit: i32| {
			let root = scratch(&format!("share-{name}"));
			fs::write(root.join("main.rn"), source).unwrap();
			if let Some(helper) = module {
				fs::write(root.join("helper.rn"), helper).unwrap();
			}
			for native in [false, true] {
				let mode = if native { "on" } else { "off" };
				let flags = ["--budget", budget];
				let reference = run(
					&root,
					&[],
					true,
					native,
					&flags,
					&format!("{mode}-reference"),
				);
				let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
				assert_eq!(reference.status.code(), Some(exit), "{name}: {reference:?}");
				if name == "deny-hash" {
					assert!(reference.stdout.is_empty());
					assert!(
						String::from_utf8_lossy(&reference.stderr)
							.lines()
							.next()
							.unwrap()
							.ends_with(", line 1, column 54: Missing item ::std::hash::hash")
					);
				}
				assert_eq!(actual, reference, "{name}: {source}");
				let mut diagnostic = actual;
				if name == "error-no-match" {
					diagnostic.stderr = b"rnx: result=Unit\n".to_vec();
				}
				conditional_number_route(&root, native, budget, refusal, &diagnostic);
			}
			fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
		};
	for (kind, init) in [
		("lit", r#"let x=b"abc";"#),
		("converted", r#"let s="abc";let x=s.into_bytes();"#),
		("named", r#"let a=b"abc";let x=a.clone();"#),
	] {
		let mut bindings = init.to_owned();
		for hops in 1..=3 {
			let names = &"xyzw"[..=hops];
			let (prev, next) = (&names[hops - 1..hops], &names[hops..]);
			bindings.push_str(&format!("let {next}={prev};"));
			for (i, writer) in names.chars().enumerate() {
				let label = format!("{kind}-{hops}-{writer}");
				for (tag, operation) in [
					("grow", "@.push(68);"),
					("spare", "@.clear();@.push(68);"),
					("clear", "@.clear();"),
					("set", "@[0]=90;"),
				] {
					let key = format!("{label}-{tag}");
					let body = format!("{bindings}{}", operation.replace('@', &writer.to_string()));
					let test = |suffix: &str, tail: &str, code| {
						let source = format!(r#"pub fn main(_){{println!("once");{body}{tail}}}"#);
						check(&format!("{key}{suffix}"), &source, None, None, code);
					};
					let reads = names
						.chars()
						.map(|a| {
							let index = if tag == "clear" {
								String::new()
							} else {
								format!(",{a}[0]")
							};
							let pattern = format!(
								r#"match {a} {{b""=>1,b"abcD"=>2,b"Zbc"=>3,b"D"=>4,_=>5}}"#
							);
							format!(
								"({a}.len(),{a}.capacity(),{a}.is_empty(),{a}.first(),{a}.last(){index},{pattern})"
							)
						})
						.collect::<Vec<_>>()
						.join(",");
					test("", &format!("({reads})"), 0);
					if tag == "clear" {
						let other = names.as_bytes()[(i + 1) % names.len()] as char;
						test("-missing", &format!("{other}[0]"), 1);
					}
					for peer in names.chars().filter(|&a| a != writer) {
						test(&format!("-direct{peer}"), &peer.to_string(), 0);
						test(
							&format!("-match{peer}"),
							&format!(r#"match {peer} {{b"no"=>0,_=>{peer}}}"#),
							0,
						);
						if kind != "named" {
							test(&format!("-clone{peer}"), &format!("{peer}.clone()"), 0);
						}
					}
				}
				let source = format!(
					r#"pub fn main(_){{println!("once");{bindings}let before={writer}.clone();x.push(68);let after={writer}.clone();before[0]=90;after.clear();{writer}[0]=89;(before[0],before.len(),before.capacity(),after.len(),after.capacity(),x[0],x.len(),x.capacity())}}"#
				);
				check(&format!("{label}-copies"), &source, None, None, 0);
			}
		}
	}
	check(
		"lit-unused",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;42}"##,
		None,
		None,
		0,
	);
	check(
		"lit-empty",
		r##"pub fn main(_){println!("once");let x=b"";let y=x;y.push(68);(x.len(),y.capacity(),x[0])}"##,
		None,
		None,
		0,
	);
	check(
		"lit-shadow",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let x=x;x.clear();y.len()}"##,
		None,
		None,
		0,
	);
	check(
		"lit-nested",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;{let z=y;z.push(68);};x[3]}"##,
		None,
		None,
		0,
	);
	check(
		"lit-sibling",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;{let z=y;z.clear();};{let z=x;z.push(99);};y[0]}"##,
		None,
		None,
		0,
	);
	check(
		"lit-shadow-two",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;{let x=b"Q";let y=x;y.push(3);};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"lit-nested-copy",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;{let z=y;let w=z.clone();w.clear();z[0]=90;};x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"lit-self",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.push(y);42}"##,
		None,
		None,
		1,
	);
	check(
		"lit-match-hit",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;match y {b"abc"=>0,_=>y}}"##,
		None,
		None,
		0,
	);
	check(
		"lit-match-miss",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;match y {b"a"=>0,_=>y}}"##,
		None,
		None,
		0,
	);
	check(
		"lit-before",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let n=x.len();y.push(100);(n,x.len())}"##,
		None,
		None,
		0,
	);
	check(
		"lit-after",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let n={y.clear();42};(n,x.is_empty())}"##,
		None,
		None,
		0,
	);
	check(
		"lit-debug",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[0]=90;dbg!(x);x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"lit-explicit",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;return (y);}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-cross",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x.push(y);42}"##,
		None,
		None,
		1,
	);
	check(
		"lit-veto-other-arm",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;match x {b"a"=>0,_=>y}}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-outside-clone",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;{let c=y.clone();c.len()}}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-dead",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let z=y;if false{[z];};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-dead-parent",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;if false{[x];};y.len()}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-dead-copy",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let c=y.clone();let z=c;if false{[z];};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-clone-tail",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let c=y.clone();let z=c;z.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-rebind",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x=y;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-self-rebind",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x=x;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-assign",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y=b"b";x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-argument",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x.push({x=b"b";99});(x[0],y.len())}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-late",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x[0]={x=b"b";99};(x[0],y[0])}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-group-late",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;(x)[0]={x=b"b";99};(x[0],y[0])}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-key",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x[{x=b"b";0}]=99;(x[0],y[0])}"##,
		None,
		None,
		0,
	);
	check(
		"converted-unused",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;42}"##,
		None,
		None,
		0,
	);
	check(
		"converted-empty",
		r##"pub fn main(_){println!("once");let s="";let x=s.into_bytes();let y=x;y.push(68);(x.len(),y.capacity(),x[0])}"##,
		None,
		None,
		0,
	);
	check(
		"converted-shadow",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;let x=x;x.clear();y.len()}"##,
		None,
		None,
		0,
	);
	check(
		"converted-nested",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;{let z=y;z.push(68);};x[3]}"##,
		None,
		None,
		0,
	);
	check(
		"converted-sibling",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;{let z=y;z.clear();};{let z=x;z.push(99);};y[0]}"##,
		None,
		None,
		0,
	);
	check(
		"converted-shadow-two",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;{let x=b"Q";let y=x;y.push(3);};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"converted-nested-copy",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;{let z=y;let w=z.clone();w.clear();z[0]=90;};x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"converted-self",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;y.push(y);42}"##,
		None,
		None,
		1,
	);
	check(
		"converted-match-hit",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;match y {b"abc"=>0,_=>y}}"##,
		None,
		None,
		0,
	);
	check(
		"converted-match-miss",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;match y {b"a"=>0,_=>y}}"##,
		None,
		None,
		0,
	);
	check(
		"converted-before",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;let n=x.len();y.push(100);(n,x.len())}"##,
		None,
		None,
		0,
	);
	check(
		"converted-after",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;let n={y.clear();42};(n,x.is_empty())}"##,
		None,
		None,
		0,
	);
	check(
		"converted-debug",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;y[0]=90;dbg!(x);x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"converted-explicit",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;return (y);}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-cross",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;x.push(y);42}"##,
		None,
		None,
		1,
	);
	check(
		"converted-veto-other-arm",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;match x {b"a"=>0,_=>y}}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-outside-clone",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;{let c=y.clone();c.len()}}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-dead",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;let z=y;if false{[z];};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-dead-parent",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;if false{[x];};y.len()}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-dead-copy",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;let c=y.clone();let z=c;if false{[z];};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-clone-tail",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;let c=y.clone();let z=c;z.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-rebind",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;x=y;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-self-rebind",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;x=x;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-assign",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;y=b"b";x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-argument",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;x.push({x=b"b";99});(x[0],y.len())}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-late",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;x[0]={x=b"b";99};(x[0],y[0])}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-group-late",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;(x)[0]={x=b"b";99};(x[0],y[0])}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-key",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;x[{x=b"b";0}]=99;(x[0],y[0])}"##,
		None,
		None,
		0,
	);
	check(
		"named-unused",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;42}"##,
		None,
		None,
		0,
	);
	check(
		"named-empty",
		r##"pub fn main(_){println!("once");let a=b"";let x=a.clone();let y=x;y.push(68);(x.len(),y.capacity(),x[0])}"##,
		None,
		None,
		0,
	);
	check(
		"named-shadow",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;let x=x;x.clear();y.len()}"##,
		None,
		None,
		0,
	);
	check(
		"named-nested",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;{let z=y;z.push(68);};x[3]}"##,
		None,
		None,
		0,
	);
	check(
		"named-sibling",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;{let z=y;z.clear();};{let z=x;z.push(99);};y[0]}"##,
		None,
		None,
		0,
	);
	check(
		"named-shadow-two",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;{let x=b"Q";let y=x;y.push(3);};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"named-nested-copy",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;{let z=y;let w=z.clone();w.clear();z[0]=90;};x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"named-self",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;y.push(y);42}"##,
		None,
		None,
		1,
	);
	check(
		"named-match-hit",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;match y {b"abc"=>0,_=>y}}"##,
		None,
		None,
		0,
	);
	check(
		"named-match-miss",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;match y {b"a"=>0,_=>y}}"##,
		None,
		None,
		0,
	);
	check(
		"named-before",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;let n=x.len();y.push(100);(n,x.len())}"##,
		None,
		None,
		0,
	);
	check(
		"named-after",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;let n={y.clear();42};(n,x.is_empty())}"##,
		None,
		None,
		0,
	);
	check(
		"named-debug",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;y[0]=90;dbg!(x);x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"named-explicit",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;return (y);}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-cross",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;x.push(y);42}"##,
		None,
		None,
		1,
	);
	check(
		"named-veto-other-arm",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;match x {b"a"=>0,_=>y}}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-outside-clone",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;{let c=y.clone();c.len()}}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-dead",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;let z=y;if false{[z];};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-dead-parent",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;if false{[x];};y.len()}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-dead-copy",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;let c=y.clone();let z=c;if false{[z];};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-clone-tail",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;let c=y.clone();let z=c;z.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-rebind",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;x=y;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-self-rebind",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;x=x;x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-assign",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;y=b"b";x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-argument",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;x.push({x=b"b";99});(x[0],y.len())}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-late",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;x[0]={x=b"b";99};(x[0],y[0])}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-group-late",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;(x)[0]={x=b"b";99};(x[0],y[0])}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-key",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;x[{x=b"b";0}]=99;(x[0],y[0])}"##,
		None,
		None,
		0,
	);
	check(
		"error-neg",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[-1]}"##,
		None,
		None,
		1,
	);
	check(
		"error-past",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[3]}"##,
		None,
		None,
		1,
	);
	check(
		"error-empty",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x.clear();y[0]}"##,
		None,
		None,
		1,
	);
	check(
		"error-neg-set",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[-1]=0;42}"##,
		None,
		None,
		1,
	);
	check(
		"error-past-set",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[3]=1;42}"##,
		None,
		None,
		1,
	);
	check(
		"error-value",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[0]=256;42}"##,
		None,
		None,
		1,
	);
	check(
		"error-negative",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[0]=-1;42}"##,
		None,
		None,
		1,
	);
	check(
		"error-both",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[-1]=256;42}"##,
		None,
		None,
		1,
	);
	check(
		"error-unsigned",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[0]=18446744073709551615u64;42}"##,
		None,
		None,
		1,
	);
	check(
		"error-divide",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[1/0]=1;42}"##,
		None,
		None,
		1,
	);
	check(
		"error-rhs",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[0]=1/0;42}"##,
		None,
		None,
		1,
	);
	check(
		"error-coerce",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.push(256);42}"##,
		None,
		None,
		1,
	);
	check(
		"error-negative-push",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.push(-1);42}"##,
		None,
		None,
		1,
	);
	check(
		"error-bad-type",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.push("a");42}"##,
		None,
		None,
		1,
	);
	check(
		"error-bad-arg",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.push({println!("arg");1/0});42}"##,
		None,
		None,
		1,
	);
	check(
		"error-no-match",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;match y {b"d"=>1}}"##,
		None,
		None,
		0,
	);
	check(
		"error-sibling",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.clear();1/0}"##,
		None,
		None,
		1,
	);
	check(
		"error-push-self",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.push(y);42}"##,
		None,
		None,
		1,
	);
	check(
		"deny-tuple",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;(x,y)}"##,
		None,
		None,
		0,
	);
	check(
		"deny-vector",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;[y]}"##,
		None,
		None,
		0,
	);
	check(
		"deny-option",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;Some(y)}"##,
		None,
		None,
		0,
	);
	check(
		"deny-object",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;#{b:y}}"##,
		None,
		None,
		0,
	);
	check(
		"deny-closure",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let f=||y.len();f()}"##,
		None,
		None,
		0,
	);
	check(
		"deny-move",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let f=move||x;(is_readable(y),f())}"##,
		None,
		None,
		0,
	);
	check(
		"deny-async",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let f=async {y.len()};42}"##,
		None,
		None,
		0,
	);
	check(
		"deny-computed",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;(if true{x}else{y}).len()}"##,
		None,
		None,
		0,
	);
	check(
		"deny-computed-write",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;(if true{x}else{y})[0]=1;x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"extend-self",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x.extend(y);x.len()}"##,
		None,
		None,
		1,
	);
	check(
		"pop",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.pop()}"##,
		None,
		None,
		0,
	);
	check(
		"deny-vec",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.into_vec()}"##,
		None,
		None,
		0,
	);
	check(
		"deny-compound",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[0]+=1;x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"deny-range",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[0..1]}"##,
		None,
		None,
		0,
	);
	check(
		"deny-compare",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x==y}"##,
		None,
		None,
		0,
	);
	check(
		"deny-hash",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;std::hash::hash(y)}"##,
		None,
		Some("FrontendDiagnostic"),
		1,
	);
	check(
		"deny-format",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;println!("{:?}",y);42}"##,
		None,
		None,
		0,
	);
	check(
		"deny-nested-return",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;{y}}"##,
		None,
		None,
		0,
	);
	check(
		"deny-early-return",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;if true{return y};0}"##,
		None,
		None,
		0,
	);
	check(
		"deny-indexed-value",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x[0]=y[1];x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"deny-inner-key",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x[{y.push(100);3}]=1;x[3]}"##,
		None,
		None,
		0,
	);
	check(
		"deny-discard",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let _=y;42}"##,
		None,
		None,
		0,
	);
	check(
		"deny-unbound-clone",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;{y.clone();};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"init-group",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=(x);y.len()}"##,
		None,
		None,
		0,
	);
	check(
		"init-block",
		r##"pub fn main(_){println!("once");let x=b"abc";let y={x};y.len()}"##,
		None,
		None,
		0,
	);
	check(
		"init-branch",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=if true{x}else{x};y.len()}"##,
		None,
		None,
		0,
	);
	check(
		"pass",
		r##"fn f(v){v.len()}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
		None,
		None,
		0,
	);
	check(
		"constant",
		r##"const X=b"a";pub fn main(_){println!("once");let x=X;let y=x;y.len()}"##,
		None,
		None,
		0,
	);
	check(
		"failed-seal-lit",
		r##"fn f(){let x=b"abc";let y=x;y}pub fn main(_){println!("once");let v=f();v.len()}"##,
		None,
		None,
		0,
	);
	check(
		"original-lit",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"failed-copy-lit",
		r##"fn f(){let x=b"abc";let y=x;y.clone()}pub fn main(_){println!("once");let v=f();v.len()}"##,
		None,
		None,
		0,
	);
	check(
		"forward-lit",
		r##"fn f(){let x=b"abc";let y=x;y.clone()}pub fn main(_){println!("once");f().len()}"##,
		None,
		None,
		0,
	);
	check(
		"forward-direct-lit",
		r##"fn f(){let x=b"abc";let y=x;y}pub fn main(_){println!("once");f()}"##,
		None,
		None,
		0,
	);
	check(
		"failed-seal-converted",
		r##"fn f(){let s="abc";let x=s.into_bytes();let y=x;y}pub fn main(_){println!("once");let v=f();v.len()}"##,
		None,
		None,
		0,
	);
	check(
		"original-converted",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;y.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"failed-copy-converted",
		r##"fn f(){let s="abc";let x=s.into_bytes();let y=x;y.clone()}pub fn main(_){println!("once");let v=f();v.len()}"##,
		None,
		None,
		0,
	);
	check(
		"forward-converted",
		r##"fn f(){let s="abc";let x=s.into_bytes();let y=x;y.clone()}pub fn main(_){println!("once");f().len()}"##,
		None,
		None,
		0,
	);
	check(
		"forward-direct-converted",
		r##"fn f(){let s="abc";let x=s.into_bytes();let y=x;y}pub fn main(_){println!("once");f()}"##,
		None,
		None,
		0,
	);
	check(
		"failed-seal-named",
		r##"fn f(){let a=b"abc";let x=a.clone();let y=x;y}pub fn main(_){println!("once");let v=f();v.len()}"##,
		None,
		None,
		0,
	);
	check(
		"named-alias-tail",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;y.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"loop-outer",
		r##"pub fn main(_){println!("once");let x=b"abc";let i=0;while i<3{let y=x;y.push(i);i+=1;}x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"loop-fresh",
		r##"pub fn main(_){println!("once");let i=0;while i<3{let x=b"abc";let y=x;y.push(i);println!("{}",x.len());i+=1;}i}"##,
		None,
		None,
		0,
	);
	check(
		"shadow",
		r##"pub fn main(_){println!("once");let x=b"abc";let x=x;x[0]=90;x}"##,
		None,
		None,
		0,
	);
	check(
		"nested-only",
		r##"pub fn main(_){println!("once");let x=b"abc";{let y=x;y.clear();};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"if",
		r##"pub fn main(_){println!("once");let x=b"abc";if true{let y=x;y[0]=90;};x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"for",
		r##"pub fn main(_){println!("once");let x=b"abc";for i in 0..3{let y=x;y.push(i);};x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"saved",
		r##"pub fn main(_){println!("once");let x=b"abc";let n=x.len();let y=x;y.clear();(n,x.len())}"##,
		None,
		None,
		0,
	);
	check(
		"inner-push",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.push({x.clear();100});x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"prior",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.push(100);(x.len(),x.capacity(),y.capacity())}"##,
		None,
		None,
		0,
	);
	check(
		"control-literal",
		r##"pub fn main(_){println!("once");b"abc"}"##,
		None,
		None,
		0,
	);
	check(
		"control-clone",
		r##"pub fn main(_){println!("once");let x=b"abc";x.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"control-match",
		r##"pub fn main(_){println!("once");let x=b"abc";match x {b"a"=>1,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"control-direct",
		r##"pub fn main(_){println!("once");let x=b"abc";x}"##,
		None,
		None,
		0,
	);
	check(
		"control-push",
		r##"pub fn main(_){println!("once");let x=b"abc";x.push(x);42}"##,
		None,
		None,
		1,
	);
	check(
		"control-read",
		r##"pub fn main(_){println!("once");let x=b"abc";(x.len(),x.capacity(),x.is_empty(),x.first(),x.last(),x[0],match x {b""=>1,b"abcD"=>2,b"Zbc"=>3,b"D"=>4,_=>5})}"##,
		None,
		None,
		0,
	);
	check(
		"control-mutation",
		r##"pub fn main(_){println!("once");let x=b"abc";x[0]=1;x.clear();x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"control-vector",
		r##"pub fn main(_){println!("once");let x=[0];let y=x;y.push(1);x}"##,
		None,
		None,
		0,
	);
	check(
		"control-string",
		r##"pub fn main(_){println!("once");let x="a";let y=x;y.push('b');x}"##,
		None,
		None,
		0,
	);
	check(
		"control-object",
		r##"pub fn main(_){println!("once");let x=#{a:1};let y=x;y.a=2;x.a}"##,
		None,
		None,
		0,
	);
	check(
		"control-length",
		r##"fn f(){let x=b"abc";x.clone()}pub fn main(_){println!("once");f().len()}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-methods-clone",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let b=a.clone();b.push(b'c');(a,b)}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"scalar-methods-clone",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let b=a.clone();b.push(b'c');(a.len(),b.len(),a[0],b[0])}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-methods-alias",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let b=a;b.push(b'c');(a,b)}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"scalar-methods-alias",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let b=a;b.push(b'c');(a.len(),b.len(),a[0],b[0])}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-methods-independent",
		r##"use std::bytes::Bytes;pub fn main(_){(b"ab",b"ab")}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-mutation-alias-set",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"abc";let b=a;b[0]=b'z';(a,b)}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"scalar-mutation-alias-set",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"abc";let b=a;b[0]=b'z';(a.len(),b.len(),a[0],b[0])}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-observation-nested",
		r##"use std::bytes::Bytes;pub fn main(_){(Some(b"ab"),[b"ab"],#{bytes:b"ab"})}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-observation-capture",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"a";let f=move||{a.push(b'b');a};f()}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-chain-index",
		r##"use std::bytes::Bytes;fn outer(a){inner(a)}fn inner(a){a[9]}pub fn main(_){outer(b"a")}pub fn c16g_reuse(){7}"##,
		None,
		None,
		1,
	);
	check(
		"c16g-chain-mutation",
		r##"use std::bytes::Bytes;fn outer(a){inner(a)}fn inner(a){a.push(256)}pub fn main(_){outer(b"a")}pub fn c16g_reuse(){7}"##,
		None,
		None,
		1,
	);
	check(
		"c16g-identity-container",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let v=[a,a];v[0].push(b'c');(a,v)}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"scalar-independent",
		r##"pub fn main(_){println!("once");let a=b"ab";let b=b"ab";b.clear();(a.len(),b.len())}"##,
		None,
		None,
		0,
	);
	check(
		"sync-main",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[0]=90;x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"async-main",
		r##"pub async fn main(_){println!("once");let x=b"abc";let y=x;y[0]=90;x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"sync-helper",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";let y=x;y[0]=90;x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"async-helper",
		r##"pub async fn main(_){println!("once");f()}fn f(){let x=b"abc";let y=x;y[0]=90;x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"module",
		r##"mod helper;pub fn main(args){println!("once");helper::value()}"##,
		Some(r##"pub fn value(){let x=b"abc";let y=x;y[0]=90;x[0]}"##),
		None,
		0,
	);
	check(
		"shift-lit-before",
		r##"fn f(){println!("{:x}",255);}pub fn main(_){println!("once");let x=b"abc";let y=x;y.len();f();42}"##,
		None,
		None,
		0,
	);
	check(
		"shift-lit-after",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.len();f();42}fn f(){println!("{:x}",255);}"##,
		None,
		None,
		0,
	);
	check(
		"shift-converted-before",
		r##"fn f(){println!("{:x}",255);}pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;y.len();f();42}"##,
		None,
		None,
		0,
	);
	check(
		"shift-converted-after",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;y.len();f();42}fn f(){println!("{:x}",255);}"##,
		None,
		None,
		0,
	);
	check(
		"lib-804",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=x;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-809",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=c;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-844",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();if false{let y=c;};42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-849",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.len();let y=c;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-874",
		r##"pub fn main(_){println!("once");let a=b"a";a.clone();let b=b"b";let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-879",
		r##"pub fn main(_){println!("once");let b=b"b";let a=b"a";a.clone();let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-884",
		r##"pub fn main(_){println!("once");let s="bc";let a=b"a";a.clone();let b=s.into_bytes();let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-889",
		r##"pub fn main(_){println!("once");let s="bc";let b=s.into_bytes();let a=b"a";a.clone();let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-966",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=b"bad";let z=y;match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"lib-973",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=b"bad";let z=y;match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"lib-980",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let t="bad";let y=t.into_bytes();let z=y;match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"lib-987",
		r##"pub fn main(_){println!("once");let x=b"abc";let t="bad";let y=t.into_bytes();let z=y;match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"lib-1032",
		r##"pub fn main(_){println!("once");let x=b"xy";let y=x;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-1067",
		r##"pub fn main(_){println!("once");let x=b"xy";if false{let y=x;};42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-1072",
		r##"pub fn main(_){println!("once");let x=b"xy";x.len();let y=x;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-1077",
		r##"pub fn main(_){println!("once");let x=b"xy";{let y=x;42}}"##,
		None,
		None,
		0,
	);
	check(
		"lib-1082",
		r##"pub fn main(_){println!("once");let x=b"xy";let y=x;let x=b"x";x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"lib-1087",
		r##"pub fn main(_){println!("once");let a=b"a";let b=b"b";let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-1092",
		r##"pub fn main(_){println!("once");let b=b"b";let a=b"a";let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-1097",
		r##"pub fn main(_){println!("once");let s="bc";let a=b"a";let b=s.into_bytes();let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"lib-1102",
		r##"pub fn main(_){println!("once");let s="bc";let b=s.into_bytes();let a=b"a";let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4082",
		r##"pub fn main(_){println!("once");let x=b"xy";let y=x;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4138",
		r##"pub fn main(_){println!("once");let x=b"xy";if false{let y=x;};42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4145",
		r##"pub fn main(_){println!("once");let x=b"xy";x.len();let y=x;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4152",
		r##"pub fn main(_){println!("once");let x=b"xy";{let y=x;42}}"##,
		None,
		None,
		0,
	);
	check(
		"route-4159",
		r##"pub fn main(_){println!("once");let x=b"xy";let y=x;let x=b"x";x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-4166",
		r##"pub fn main(_){println!("once");let a=b"a";let b=b"b";let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4173",
		r##"pub fn main(_){println!("once");let b=b"b";let a=b"a";let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4180",
		r##"pub fn main(_){println!("once");let s="bc";let a=b"a";let b=s.into_bytes();let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4187",
		r##"pub fn main(_){println!("once");let s="bc";let b=s.into_bytes();let a=b"a";let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4690",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=x;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4698",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=c;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4762",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();if false{let y=c;};42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4770",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.len();let y=c;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4850",
		r##"pub fn main(_){println!("once");let a=b"a";a.clone();let b=b"b";let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4858",
		r##"pub fn main(_){println!("once");let b=b"b";let a=b"a";a.clone();let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4866",
		r##"pub fn main(_){println!("once");let s="bc";let a=b"a";a.clone();let b=s.into_bytes();let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-4874",
		r##"pub fn main(_){println!("once");let s="bc";let b=s.into_bytes();let a=b"a";a.clone();let alias=b;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-5279",
		r##"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");let a=b"bad";let alias=a;leaf().len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-5286",
		r##"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");let s="bad";let a=s.into_bytes();let alias=a;leaf().len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-5335",
		r##"fn leaf(){let s="é!";let x=s.into_bytes();x.clone()}pub fn main(_){println!("once");let x=b"bad";let y=x;leaf().len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-5342",
		r##"fn leaf(){let x=b"ab";let a=x;x.clone()}pub fn main(_){println!("once");leaf().len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-5370",
		r##"pub fn main(_){let x=b"bad";let y=x;leaf().len()}fn leaf(){let x=b"ab";x.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"route-5377",
		r##"pub fn main(_){let s="bad";let a=s.into_bytes();let z=a;leaf().len()}fn leaf(){let x=b"ab";x.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"route-6058",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x.push(y);println!("late");42}"##,
		None,
		None,
		1,
	);
	check(
		"route-6066",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.push(y);println!("late");42}"##,
		None,
		None,
		1,
	);
	check(
		"route-6130",
		r##"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};let a=x;a.len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-6138",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;if false {x.push(x)};x.push(65);x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-6146",
		r##"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};let c=x.clone();let y=c;42}"##,
		None,
		None,
		0,
	);
	check(
		"route-6170",
		r##"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};if false{let y=x;};42}"##,
		None,
		None,
		0,
	);
	check(
		"route-6202",
		r##"pub fn main(_){println!("once");let x=b"abc";x.push(x);let y=x;42}"##,
		None,
		None,
		1,
	);
	check(
		"route-6234",
		r##"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};let y=b"bad";let z=y;x.push(65);x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-6242",
		r##"pub fn main(_){println!("once");let s="é!";let x=s.into_bytes();if false {x.push(x)};let t="bad";let y=t.into_bytes();let z=y;x.push(65);x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-6250",
		r##"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};let t="bad";let y=t.into_bytes();let z=y;x.push(65);x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-6258",
		r##"pub fn main(_){println!("once");let s="é!";let x=s.into_bytes();if false {x.push(x)};let y=b"bad";let z=y;x.push(65);x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-6266",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();if false {x.push(x)};let y=b"bad";let z=y;x.push(65);x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-6274",
		r##"pub fn main(_){println!("once");let y=b"bad";let z=y;let x=b"abc";if false {x.push(x)};x.push(65);x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-6282",
		r##"pub fn main(_){println!("once");let t="bad";let y=t.into_bytes();let z=y;let x=b"abc";if false {x.push(x)};x.push(65);x.len()}"##,
		None,
		None,
		0,
	);
	check(
		"route-6939",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"route-6955",
		r##"pub fn main(_){println!("once");let x=b"abc";if false{let a=x;};match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"route-6963",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=c;match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"route-7267",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=b"bad";let z=y;match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"route-7275",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=b"bad";let z=y;match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"route-7283",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let t="bad";let y=t.into_bytes();let z=y;match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"route-7291",
		r##"pub fn main(_){println!("once");let x=b"abc";let t="bad";let y=t.into_bytes();let z=y;match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"route-7299",
		r##"pub fn main(_){println!("once");let y=b"bad";let z=y;let x=b"abc";match x {b"abc"=>42,_=>x}}"##,
		None,
		None,
		0,
	);
	check(
		"route-7768",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y}"##,
		None,
		None,
		0,
	);
	check(
		"route-7784",
		r##"pub fn main(_){println!("once");let x=b"abc";if false{let a=x;};x}"##,
		None,
		None,
		0,
	);
	check(
		"route-7792",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=c;x}"##,
		None,
		None,
		0,
	);
	check(
		"route-7800",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=c;c}"##,
		None,
		None,
		0,
	);
	check(
		"route-7856",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let x=b"b";x}"##,
		None,
		None,
		0,
	);
	check(
		"route-8008",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;x}"##,
		None,
		None,
		0,
	);
	check(
		"route-8024",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;x}"##,
		None,
		None,
		0,
	);
	check(
		"route-8040",
		r##"pub fn main(_){println!("once");let s="abc";let a=s.into_bytes();let x=a.clone();let y=x;x}"##,
		None,
		None,
		0,
	);
	check(
		"route-8144",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=b"bad";let z=y;x}"##,
		None,
		None,
		0,
	);
	check(
		"route-8152",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=b"bad";let z=y;x}"##,
		None,
		None,
		0,
	);
	check(
		"route-8160",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let t="bad";let y=t.into_bytes();let z=y;x}"##,
		None,
		None,
		0,
	);
	check(
		"route-8168",
		r##"pub fn main(_){println!("once");let x=b"abc";let t="bad";let y=t.into_bytes();let z=y;x}"##,
		None,
		None,
		0,
	);
	check(
		"route-8176",
		r##"pub fn main(_){println!("once");let y=b"bad";let z=y;let x=b"abc";x}"##,
		None,
		None,
		0,
	);
	check(
		"route-8256",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let other=c;let y=b"ok";y}"##,
		None,
		None,
		0,
	);
	check(
		"route-8812",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y}"##,
		None,
		None,
		0,
	);
	check(
		"route-8916",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;b"abc"}"##,
		None,
		None,
		0,
	);
	check(
		"route-9922",
		r##"pub fn main(_){println!("once");let x=b"a";let y=x;y.is_empty()}"##,
		None,
		None,
		0,
	);
	check(
		"route-9946",
		r##"pub fn main(_){println!("once");let x=b"a";if false{let y=x;}x.is_empty()}"##,
		None,
		None,
		0,
	);
	check(
		"route-9970",
		r##"pub fn main(_){println!("once");let x=b"a";let y=x.clone();let z=y.clone();if false{let q=z;}x.is_empty()}"##,
		None,
		None,
		0,
	);
	check(
		"route-10937",
		r##"pub fn main(_){println!("once");let x=b"a";let y=x;y.last()}"##,
		None,
		None,
		0,
	);
	check(
		"route-10953",
		r##"pub fn main(_){println!("once");let x=b"a";if false{let y=x;}x.first()}"##,
		None,
		None,
		0,
	);
	check(
		"route-10977",
		r##"pub fn main(_){println!("once");let x=b"a";let y=x.clone();let z=y.clone();if false{let q=z;}x.first()}"##,
		None,
		None,
		0,
	);
	check(
		"route-12774",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[0]}"##,
		None,
		None,
		0,
	);
	check(
		"route-12790",
		r##"pub fn main(_){println!("once");let x=b"abc";if false{let y=x;}x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"route-12814",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x.clone();let z=y.clone();if false{let q=z;}x[0]}"##,
		None,
		None,
		0,
	);
	check(
		"route-13869",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y[0]=120;x}"##,
		None,
		None,
		0,
	);
	check(
		"route-13876",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.clear();x}"##,
		None,
		None,
		0,
	);
	check(
		"route-13883",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x[0]=120;y}"##,
		None,
		None,
		0,
	);
	check(
		"route-14009",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let f=||y.clear();f();x}"##,
		None,
		None,
		0,
	);
	check(
		"route-14569",
		r##"pub fn main(_){println!("once");let a=b"abc";let b=a;b[0]=b'z';(a,b)}"##,
		None,
		None,
		0,
	);
	check(
		"route-14807",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.clear();let z=c;z}"##,
		None,
		None,
		0,
	);
	check(
		"hash-valid",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;std::ops::hash(y)==std::ops::hash(x)}"##,
		None,
		None,
		0,
	);
	check(
		"raw-tail",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=c;y}"##,
		None,
		None,
		0,
	);
	check(
		"copy-provenance",
		r##"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=c;y.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"clear-direct",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.clear();x}"##,
		None,
		None,
		0,
	);
	check(
		"copy-after-clear",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.clear();let z=x.clone();x.push(1);(y.len(),z.len(),z.capacity())}"##,
		None,
		None,
		0,
	);
	check(
		"empty-sibling",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let z=b"";let w=z;w.push(1);(x[0],y[0],z.len(),w.capacity())}"##,
		None,
		None,
		0,
	);
	check(
		"scalar-container",
		r##"pub fn main(_){println!("once");let a=b"ab";let v=[a,a];v[0].push(99);(a.len(),v[1].len())}"##,
		None,
		None,
		0,
	);
	check(
		"scalar-nested",
		r##"pub fn main(_){println!("once");let a=b"ab";let v=(Some(a),[a],#{bytes:a});v.1[0].push(99);a.len()}"##,
		None,
		None,
		0,
	);
	check(
		"scalar-capture",
		r##"pub fn main(_){println!("once");let a=b"a";let f=||a.push(98);f();a.len()}"##,
		None,
		None,
		0,
	);
	check(
		"alias-operand-key",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;x[y]=1;42}"##,
		None,
		None,
		1,
	);
	check(
		"clone-same-name",
		r##"pub fn main(_){println!("once");let x=b"abc";let x=x.clone();let y=x;y.clone()}"##,
		None,
		None,
		0,
	);
	check(
		"ordinary-mixed",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let v=[1];let w=v;w.push(2);y.clear();(x.len(),v.len())}"##,
		None,
		None,
		0,
	);
	check(
		"error-main",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;y.push(256);x.len()}"##,
		None,
		None,
		1,
	);
	check(
		"error-helper",
		r##"pub fn main(_){println!("once");f()}fn f(){let x=b"abc";let y=x;y.push(256);x.len()}"##,
		None,
		None,
		1,
	);
	check(
		"c16g-mutation-self-extend",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"a";a.extend(a);a}pub fn c16g_reuse(){7}"##,
		None,
		None,
		1,
	);
	check(
		"c16g-mutation-consumed",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"a";let b=a;a.into_vec();b.len()}pub fn c16g_reuse(){7}"##,
		None,
		None,
		1,
	);
	check(
		"c16g-mutation-dropped",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"a";drop(a);a.len()}pub fn c16g_reuse(){7}"##,
		None,
		None,
		1,
	);
	check(
		"c16g-observation-call-return",
		r##"use std::bytes::Bytes;fn make(){b"ab"}pub fn main(_){make()}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"c16g-identity-clone-equality",
		r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let b=a.clone();(a==b,a,b)}pub fn c16g_reuse(){7}"##,
		None,
		None,
		0,
	);
	check(
		"scalar-eq",
		r##"pub fn main(_){println!("once");let a=b"ab";let b=a.clone();a==b}"##,
		None,
		None,
		0,
	);
	check(
		"veto-drop",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;drop(y);x.len()}"##,
		None,
		None,
		1,
	);
	check(
		"lit-sibling-identity",
		r##"pub fn main(_){println!("once");let x=b"abc";let n={let y=x;let z=y;z[0]=120;y.len()};(n,x[0])}"##,
		None,
		None,
		0,
	);
	check(
		"lit-alias-clone",
		r##"pub fn main(_){println!("once");let x=b"abc";let y=x;let c=y.clone();let z=c;z.clear();y.push(68);(c.len(),x.len())}"##,
		None,
		None,
		0,
	);
	check(
		"lit-veto-iflet",
		r##"pub fn main(_){println!("once");let x=b"abc";if let y=x{y.len()}else{0}}"##,
		None,
		None,
		0,
	);
	check(
		"converted-sibling-identity",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let n={let y=x;let z=y;z[0]=120;y.len()};(n,x[0])}"##,
		None,
		None,
		0,
	);
	check(
		"converted-alias-clone",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=x;let c=y.clone();let z=c;z.clear();y.push(68);(c.len(),x.len())}"##,
		None,
		None,
		0,
	);
	check(
		"converted-veto-iflet",
		r##"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();if let y=x{y.len()}else{0}}"##,
		None,
		None,
		0,
	);
	check(
		"named-sibling-identity",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let n={let y=x;let z=y;z[0]=120;y.len()};(n,x[0])}"##,
		None,
		None,
		0,
	);
	check(
		"named-alias-clone",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let y=x;let c=y.clone();let z=c;z.clear();y.push(68);(c.len(),x.len())}"##,
		None,
		None,
		0,
	);
	check(
		"named-veto-iflet",
		r##"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();if let y=x{y.len()}else{0}}"##,
		None,
		None,
		0,
	);
}

#[test]
fn shared_byte_work_preserves_ordered_effect_prefixes() {
	let root = scratch("shared-byte-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){println!("once");let x=b"abc";let y=x;let i=0;while i<20{println!("{}",i);y[0]=i;i+=1;}x.clear();y.len()}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n0\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn grouped_locals_match_the_file_oracle() {
	let budget = "2000000";
	let mut checked = 0;
	let mut check = |name: &str, source: &str, refusal: Option<&str>, exit: i32| {
		let root = scratch(&format!("group-{name}"));
		fs::write(root.join("main.rn"), source).unwrap();
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(reference.status.code(), Some(exit), "{name}: {reference:?}");
			assert_eq!(actual, reference, "{name}: {source}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
		checked += 1;
	};

	// X and K stand for the receiver and key. Use the same program for
	// the bare control and each nesting depth. Keep computed keys intact.
	let group = |name: &str, n: usize| format!("{}{name}{}", "(".repeat(n), ")".repeat(n));

	for (name, source, refusal, exit) in [
		(
			"vec-set-AB-none",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[K]={9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-set-AB-x",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[K]={x=[7,8];9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-set-AB-k",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[K]={k=1;9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-set-AB-xk",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[K]={x=[7,8];k=1;9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-add-AB-none",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[K]+={9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-add-AB-x",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[K]+={x=[7,8];9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-add-AB-k",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[K]+={k=1;9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-add-AB-xk",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[K]+={x=[7,8];k=1;9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"obj-set-AB-none",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[K]={9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-set-AB-x",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[K]={x=#{a:7,b:8};9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-set-AB-k",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[K]={k="b";9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-set-AB-xk",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[K]={x=#{a:7,b:8};k="b";9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-add-AB-none",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[K]+={9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-add-AB-x",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[K]+={x=#{a:7,b:8};9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-add-AB-k",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[K]+={k="b";9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-add-AB-xk",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[K]+={x=#{a:7,b:8};k="b";9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"array-set-AB-none",
			r##"pub fn main(_){let x=std::num::Array::from_i64_vec([1,2]);let y=x;let k=0;X[K]={9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"array-set-AB-k",
			r##"pub fn main(_){let x=std::num::Array::from_i64_vec([1,2]);let y=x;let k=0;X[K]={k=1;9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
	] {
		for (a, b) in [
			(0, 0),
			(1, 0),
			(0, 1),
			(1, 1),
			(2, 0),
			(0, 2),
			(2, 2),
			(3, 0),
			(0, 3),
			(3, 3),
		] {
			let src = source
				.replace('X', &group("x", a))
				.replace('K', &group("k", b))
				.replace('Y', &group("y", a));
			let id = name
				.replace("AB", &format!("{a}{b}"))
				.replace('N', &a.to_string());
			check(&id, &src, refusal, exit);
		}
	}

	for (name, source, refusal, exit) in [
		(
			"vec-set-11-xk-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=[1,2];let y=x;let k=0;(x)[(k)]={x=[7,8];k=1;9};(x[0],x[1],y[0],y[1])});n+=1;}n}"##,
			None,
			0,
		),
		(
			"vec-set-11-xk-helper",
			r##"fn f(){let x=[1,2];let y=x;let k=0;(x)[(k)]={x=[7,8];k=1;9};(x[0],x[1],y[0],y[1])} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"vec-set-11-xk-closure",
			r##"pub fn main(_){let f=||{let x=[1,2];let y=x;let k=0;(x)[(k)]={x=[7,8];k=1;9};(x[0],x[1],y[0],y[1])};f()}"##,
			None,
			0,
		),
		(
			"vec-set-11-xk-async",
			r##"pub async fn main(_){let x=[1,2];let y=x;let k=0;(x)[(k)]={x=[7,8];k=1;9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-add-11-xk-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=[1,2];let y=x;let k=0;(x)[(k)]+={x=[7,8];k=1;9};(x[0],x[1],y[0],y[1])});n+=1;}n}"##,
			None,
			0,
		),
		(
			"vec-add-11-xk-helper",
			r##"fn f(){let x=[1,2];let y=x;let k=0;(x)[(k)]+={x=[7,8];k=1;9};(x[0],x[1],y[0],y[1])} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"vec-add-11-xk-closure",
			r##"pub fn main(_){let f=||{let x=[1,2];let y=x;let k=0;(x)[(k)]+={x=[7,8];k=1;9};(x[0],x[1],y[0],y[1])};f()}"##,
			None,
			0,
		),
		(
			"vec-add-11-xk-async",
			r##"pub async fn main(_){let x=[1,2];let y=x;let k=0;(x)[(k)]+={x=[7,8];k=1;9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-read-1-1-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=[1,2];let y=x;let k=0;let v=(x)[{println!("key");x=[7,8];1}];(v,x[0],x[1],y[0],y[1])});n+=1;}n}"##,
			None,
			0,
		),
		(
			"vec-read-1-1-helper",
			r##"fn f(){let x=[1,2];let y=x;let k=0;let v=(x)[{println!("key");x=[7,8];1}];(v,x[0],x[1],y[0],y[1])} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"vec-read-1-1-closure",
			r##"pub fn main(_){let f=||{let x=[1,2];let y=x;let k=0;let v=(x)[{println!("key");x=[7,8];1}];(v,x[0],x[1],y[0],y[1])};f()}"##,
			None,
			0,
		),
		(
			"vec-read-1-1-async",
			r##"pub async fn main(_){let x=[1,2];let y=x;let k=0;let v=(x)[{println!("key");x=[7,8];1}];(v,x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"obj-set-11-xk-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=#{a:1,b:2};let y=x;let k="a";(x)[(k)]={x=#{a:7,b:8};k="b";9};(x.a,x.b,y.a,y.b)});n+=1;}n}"##,
			None,
			0,
		),
		(
			"obj-set-11-xk-helper",
			r##"fn f(){let x=#{a:1,b:2};let y=x;let k="a";(x)[(k)]={x=#{a:7,b:8};k="b";9};(x.a,x.b,y.a,y.b)} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"obj-set-11-xk-closure",
			r##"pub fn main(_){let f=||{let x=#{a:1,b:2};let y=x;let k="a";(x)[(k)]={x=#{a:7,b:8};k="b";9};(x.a,x.b,y.a,y.b)};f()}"##,
			None,
			0,
		),
		(
			"obj-set-11-xk-async",
			r##"pub async fn main(_){let x=#{a:1,b:2};let y=x;let k="a";(x)[(k)]={x=#{a:7,b:8};k="b";9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-add-11-xk-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=#{a:1,b:2};let y=x;let k="a";(x)[(k)]+={x=#{a:7,b:8};k="b";9};(x.a,x.b,y.a,y.b)});n+=1;}n}"##,
			None,
			0,
		),
		(
			"obj-add-11-xk-helper",
			r##"fn f(){let x=#{a:1,b:2};let y=x;let k="a";(x)[(k)]+={x=#{a:7,b:8};k="b";9};(x.a,x.b,y.a,y.b)} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"obj-add-11-xk-closure",
			r##"pub fn main(_){let f=||{let x=#{a:1,b:2};let y=x;let k="a";(x)[(k)]+={x=#{a:7,b:8};k="b";9};(x.a,x.b,y.a,y.b)};f()}"##,
			None,
			0,
		),
		(
			"obj-add-11-xk-async",
			r##"pub async fn main(_){let x=#{a:1,b:2};let y=x;let k="a";(x)[(k)]+={x=#{a:7,b:8};k="b";9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-read-1-1-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=#{a:1,b:2};let y=x;let k="a";let v=(x)[{println!("key");x=#{a:7,b:8};"b"}];(v,x.a,x.b,y.a,y.b)});n+=1;}n}"##,
			None,
			0,
		),
		(
			"obj-read-1-1-helper",
			r##"fn f(){let x=#{a:1,b:2};let y=x;let k="a";let v=(x)[{println!("key");x=#{a:7,b:8};"b"}];(v,x.a,x.b,y.a,y.b)} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"obj-read-1-1-closure",
			r##"pub fn main(_){let f=||{let x=#{a:1,b:2};let y=x;let k="a";let v=(x)[{println!("key");x=#{a:7,b:8};"b"}];(v,x.a,x.b,y.a,y.b)};f()}"##,
			None,
			0,
		),
		(
			"obj-read-1-1-async",
			r##"pub async fn main(_){let x=#{a:1,b:2};let y=x;let k="a";let v=(x)[{println!("key");x=#{a:7,b:8};"b"}];(v,x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"field-set-10-x-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=#{a:1};let y=x;(x).a={x=#{a:7};9};(x.a,y.a)});n+=1;}n}"##,
			None,
			0,
		),
		(
			"field-set-10-x-helper",
			r##"fn f(){let x=#{a:1};let y=x;(x).a={x=#{a:7};9};(x.a,y.a)} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"field-set-10-x-closure",
			r##"pub fn main(_){let f=||{let x=#{a:1};let y=x;(x).a={x=#{a:7};9};(x.a,y.a)};f()}"##,
			None,
			0,
		),
		(
			"field-set-10-x-async",
			r##"pub async fn main(_){let x=#{a:1};let y=x;(x).a={x=#{a:7};9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"field-add-10-x-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=#{a:1};let y=x;(x).a+={x=#{a:7};9};(x.a,y.a)});n+=1;}n}"##,
			None,
			0,
		),
		(
			"field-add-10-x-helper",
			r##"fn f(){let x=#{a:1};let y=x;(x).a+={x=#{a:7};9};(x.a,y.a)} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"field-add-10-x-closure",
			r##"pub fn main(_){let f=||{let x=#{a:1};let y=x;(x).a+={x=#{a:7};9};(x.a,y.a)};f()}"##,
			None,
			0,
		),
		(
			"field-add-10-x-async",
			r##"pub async fn main(_){let x=#{a:1};let y=x;(x).a+={x=#{a:7};9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"tuple-set-10-x-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=(1,2);let y=x;(x).0={x=(7,8);9};(x.0,y.0)});n+=1;}n}"##,
			None,
			0,
		),
		(
			"tuple-set-10-x-helper",
			r##"fn f(){let x=(1,2);let y=x;(x).0={x=(7,8);9};(x.0,y.0)} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"tuple-set-10-x-closure",
			r##"pub fn main(_){let f=||{let x=(1,2);let y=x;(x).0={x=(7,8);9};(x.0,y.0)};f()}"##,
			None,
			0,
		),
		(
			"tuple-set-10-x-async",
			r##"pub async fn main(_){let x=(1,2);let y=x;(x).0={x=(7,8);9};(x.0,y.0)}"##,
			None,
			0,
		),
		(
			"tuple-add-10-x-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=(1,2);let y=x;(x).0+={x=(7,8);9};(x.0,y.0)});n+=1;}n}"##,
			None,
			0,
		),
		(
			"tuple-add-10-x-helper",
			r##"fn f(){let x=(1,2);let y=x;(x).0+={x=(7,8);9};(x.0,y.0)} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"tuple-add-10-x-closure",
			r##"pub fn main(_){let f=||{let x=(1,2);let y=x;(x).0+={x=(7,8);9};(x.0,y.0)};f()}"##,
			None,
			0,
		),
		(
			"tuple-add-10-x-async",
			r##"pub async fn main(_){let x=(1,2);let y=x;(x).0+={x=(7,8);9};(x.0,y.0)}"##,
			None,
			0,
		),
		(
			"struct-set-10-x-loop",
			r##"struct S{a} pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=S{a:1};let y=x;(x).a={x=S{a:7};9};(x.a,y.a)});n+=1;}n}"##,
			None,
			0,
		),
		(
			"struct-set-10-x-helper",
			r##"struct S{a} fn f(){let x=S{a:1};let y=x;(x).a={x=S{a:7};9};(x.a,y.a)} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"struct-set-10-x-closure",
			r##"struct S{a} pub fn main(_){let f=||{let x=S{a:1};let y=x;(x).a={x=S{a:7};9};(x.a,y.a)};f()}"##,
			None,
			0,
		),
		(
			"struct-set-10-x-async",
			r##"struct S{a} pub async fn main(_){let x=S{a:1};let y=x;(x).a={x=S{a:7};9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"struct-add-10-x-loop",
			r##"struct S{a} pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=S{a:1};let y=x;(x).a+={x=S{a:7};9};(x.a,y.a)});n+=1;}n}"##,
			None,
			0,
		),
		(
			"struct-add-10-x-helper",
			r##"struct S{a} fn f(){let x=S{a:1};let y=x;(x).a+={x=S{a:7};9};(x.a,y.a)} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"struct-add-10-x-closure",
			r##"struct S{a} pub fn main(_){let f=||{let x=S{a:1};let y=x;(x).a+={x=S{a:7};9};(x.a,y.a)};f()}"##,
			None,
			0,
		),
		(
			"struct-add-10-x-async",
			r##"struct S{a} pub async fn main(_){let x=S{a:1};let y=x;(x).a+={x=S{a:7};9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"tuple-struct-set-10-x-loop",
			r##"struct S(a); pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=S(1);let y=x;(x).0={x=S(7);9};(x.0,y.0)});n+=1;}n}"##,
			None,
			0,
		),
		(
			"tuple-struct-set-10-x-helper",
			r##"struct S(a); fn f(){let x=S(1);let y=x;(x).0={x=S(7);9};(x.0,y.0)} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"tuple-struct-set-10-x-closure",
			r##"struct S(a); pub fn main(_){let f=||{let x=S(1);let y=x;(x).0={x=S(7);9};(x.0,y.0)};f()}"##,
			None,
			0,
		),
		(
			"tuple-struct-set-10-x-async",
			r##"struct S(a); pub async fn main(_){let x=S(1);let y=x;(x).0={x=S(7);9};(x.0,y.0)}"##,
			None,
			0,
		),
		(
			"tuple-struct-add-10-x-loop",
			r##"struct S(a); pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=S(1);let y=x;(x).0+={x=S(7);9};(x.0,y.0)});n+=1;}n}"##,
			None,
			0,
		),
		(
			"tuple-struct-add-10-x-helper",
			r##"struct S(a); fn f(){let x=S(1);let y=x;(x).0+={x=S(7);9};(x.0,y.0)} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"tuple-struct-add-10-x-closure",
			r##"struct S(a); pub fn main(_){let f=||{let x=S(1);let y=x;(x).0+={x=S(7);9};(x.0,y.0)};f()}"##,
			None,
			0,
		),
		(
			"tuple-struct-add-10-x-async",
			r##"struct S(a); pub async fn main(_){let x=S(1);let y=x;(x).0+={x=S(7);9};(x.0,y.0)}"##,
			None,
			0,
		),
		(
			"array-set-11-k-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=std::num::Array::from_i64_vec([1,2]);let y=x;let k=0;(x)[(k)]={k=1;9};(x[0],x[1],y[0],y[1])});n+=1;}n}"##,
			None,
			0,
		),
		(
			"array-set-11-k-helper",
			r##"fn f(){let x=std::num::Array::from_i64_vec([1,2]);let y=x;let k=0;(x)[(k)]={k=1;9};(x[0],x[1],y[0],y[1])} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"array-set-11-k-closure",
			r##"pub fn main(_){let f=||{let x=std::num::Array::from_i64_vec([1,2]);let y=x;let k=0;(x)[(k)]={k=1;9};(x[0],x[1],y[0],y[1])};f()}"##,
			None,
			0,
		),
		(
			"array-set-11-k-async",
			r##"pub async fn main(_){let x=std::num::Array::from_i64_vec([1,2]);let y=x;let k=0;(x)[(k)]={k=1;9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"control-method",
			r##"pub fn main(_){let x=[1];let y=x;((x)).push({x=[2];9});(x,y)}"##,
			None,
			0,
		),
		(
			"control-field",
			r##"pub fn main(_){let x=#{a:1};let v=(x).a+{x=#{a:7};0};(v,x.a)}"##,
			None,
			0,
		),
		(
			"control-tuple",
			r##"pub fn main(_){let x=(1,2);let v=(x).0+{x=(7,8);0};(v,x.0)}"##,
			None,
			0,
		),
		(
			"control-binary",
			r##"pub fn main(_){let x=1;let v=(x)+{x=7;0};(v,x)}"##,
			None,
			0,
		),
		(
			"control-inner",
			r##"pub fn main(_){let x=[[1]];let y=x;(x)[0][0]={x=[[2]];9};(x,y)}"##,
			None,
			0,
		),
		(
			"control-key-block",
			r##"pub fn main(_){let x=[1,2];let k=0;x[({k})]={k=1;9};x}"##,
			None,
			0,
		),
		(
			"control-key-add",
			r##"pub fn main(_){let x=[1,2];let k=0;x[(k+0)]={k=1;9};x}"##,
			None,
			0,
		),
		(
			"control-target-block",
			r##"pub fn main(_){let x=[1,2];let y=x;({x})[0]={x=[7,8];9};(x,y)}"##,
			None,
			0,
		),
		(
			"control-bytes",
			r##"pub fn main(_){let x=b"abc";(x)[0]}"##,
			None,
			0,
		),
		(
			"control-bytes-set",
			r##"pub fn main(_){let x=b"abc";(x)[0]=122;x}"##,
			None,
			0,
		),
		(
			"control-array-f",
			r##"pub fn main(_){let x=std::num::Array::from_f64_vec([1.0,2.0]);(x)[0]=3.0;x[0]}"##,
			None,
			0,
		),
		(
			"control-array-b",
			r##"pub fn main(_){let x=std::num::Array::from_bool_vec([true,false]);(x)[0]=false;x[0]}"##,
			None,
			0,
		),
		(
			"negative-bytes",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;(x)[0]={x=b"b";99};(x[0],y[0])}"##,
			None,
			0,
		),
		(
			"negative-bytes-read",
			r##"pub fn main(_){println!("once");let x=b"ab";(x)[{x=b"bc";1}]}"##,
			None,
			0,
		),
		(
			"negative-bytes-add",
			r##"pub fn main(_){println!("once");let x=b"abc";(x)[0]+=1;x}"##,
			None,
			0,
		),
		(
			"negative-bytes-key",
			r##"pub fn main(_){println!("once");let x=b"abc";let k=0;x[(k)]={k=1;99};x}"##,
			None,
			0,
		),
		(
			"negative-array",
			r##"pub fn main(_){println!("once");let x=std::num::Array::from_i64_vec([1]);x[0]={x=std::num::Array::from_i64_vec([3]);9};x[0]}"##,
			None,
			0,
		),
		(
			"negative-array-gr",
			r##"pub fn main(_){println!("once");let x=std::num::Array::from_i64_vec([1]);(x)[0]={x=std::num::Array::from_i64_vec([3]);9};x[0]}"##,
			None,
			0,
		),
		(
			"negative-array-add",
			r##"pub fn main(_){println!("once");let x=std::num::Array::from_i64_vec([1]);let k=0;(x)[(k)]+=9;x[0]}"##,
			None,
			0,
		),
		(
			"negative-beside",
			r##"pub fn main(_){println!("once");let x=[1];(x)[0]={x=[2];9};let t=(b"a",x);t}"##,
			None,
			0,
		),
		(
			"depth-read-126",
			r##"pub fn main(_){let x=[1];((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((x))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))[{x=[2];0}]}"##,
			None,
			0,
		),
		(
			"depth-read-127",
			r##"pub fn main(_){let x=[1];(((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((x)))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))[{x=[2];0}]}"##,
			None,
			0,
		),
		(
			"depth-target-126",
			r##"pub fn main(_){let x=[1];((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((x))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))[0]={x=[2];9};x}"##,
			None,
			0,
		),
		(
			"depth-target-127",
			r##"pub fn main(_){let x=[1];(((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((x)))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))[0]={x=[2];9};x}"##,
			None,
			0,
		),
		(
			"depth-key-126",
			r##"pub fn main(_){let x=[1,2];let k=0;x[((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((k))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))]={k=1;9};x}"##,
			None,
			0,
		),
		(
			"depth-key-127",
			r##"pub fn main(_){let x=[1,2];let k=0;x[(((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((k)))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))]={k=1;9};x}"##,
			None,
			0,
		),
		(
			"extra-computed-key-0-main",
			r##"pub fn main(_){let x=[1,2];let k=0;x[{k}]={k=1;9};x}"##,
			None,
			0,
		),
		(
			"extra-computed-key-add-0-main",
			r##"pub fn main(_){let x=[1,2];let k=0;x[k+0]={k=1;9};x}"##,
			None,
			0,
		),
		(
			"extra-array-read-ctx-0-loop",
			r##"pub fn main(_){let n=0;while n<2{println!("{:?}",{let x=std::num::Array::from_i64_vec([1,2]);(x)[1]});n+=1;}n}"##,
			None,
			0,
		),
		(
			"extra-array-read-ctx-0-helper",
			r##"fn f(){let x=std::num::Array::from_i64_vec([1,2]);(x)[1]} pub fn main(_){f()}"##,
			None,
			0,
		),
		(
			"extra-array-read-ctx-0-async",
			r##"pub async fn main(_){let x=std::num::Array::from_i64_vec([1,2]);(x)[1]}"##,
			None,
			0,
		),
		(
			"extra-array-read-ctx-0-closure",
			r##"pub fn main(_){let f=||{let x=std::num::Array::from_i64_vec([1,2]);(x)[1]};f()}"##,
			None,
			0,
		),
	] {
		check(name, source, refusal, exit);
	}

	for (name, source, refusal, exit) in [
		(
			"vec-set-order-N-key",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[{println!("key");x=[3,4];1}]={println!("value");9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-set-order-N-rhs",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[{println!("key");1}]={println!("value");x=[7,8];9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-set-order-N-both",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[{println!("key");x=[3,4];1}]={println!("value");x=[7,8];9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-set-order-N-none",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[{println!("key");1}]={println!("value");9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-add-order-N-key",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[{println!("key");x=[3,4];1}]+={println!("value");9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-add-order-N-rhs",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[{println!("key");1}]+={println!("value");x=[7,8];9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-add-order-N-both",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[{println!("key");x=[3,4];1}]+={println!("value");x=[7,8];9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-add-order-N-none",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;X[{println!("key");1}]+={println!("value");9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-read-N-0",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;let v=X[{println!("key");1}];(v,x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-read-N-1",
			r##"pub fn main(_){let x=[1,2];let y=x;let k=0;let v=X[{println!("key");x=[7,8];1}];(v,x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"vec-read-move-N",
			r##"pub fn main(_){let x=[1,2];let y=x;let f=move || x;Y[0]}"##,
			None,
			1,
		),
		(
			"obj-set-order-N-key",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[{println!("key");x=#{a:3,b:4};"b"}]={println!("value");9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-set-order-N-rhs",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[{println!("key");"b"}]={println!("value");x=#{a:7,b:8};9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-set-order-N-both",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[{println!("key");x=#{a:3,b:4};"b"}]={println!("value");x=#{a:7,b:8};9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-set-order-N-none",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[{println!("key");"b"}]={println!("value");9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-add-order-N-key",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[{println!("key");x=#{a:3,b:4};"b"}]+={println!("value");9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-add-order-N-rhs",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[{println!("key");"b"}]+={println!("value");x=#{a:7,b:8};9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-add-order-N-both",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[{println!("key");x=#{a:3,b:4};"b"}]+={println!("value");x=#{a:7,b:8};9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-add-order-N-none",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";X[{println!("key");"b"}]+={println!("value");9};(x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-read-N-0",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";let v=X[{println!("key");"b"}];(v,x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-read-N-1",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let k="a";let v=X[{println!("key");x=#{a:7,b:8};"b"}];(v,x.a,x.b,y.a,y.b)}"##,
			None,
			0,
		),
		(
			"obj-read-move-N",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let f=move || x;Y["a"]}"##,
			None,
			1,
		),
		(
			"array-set-order-N-none",
			r##"pub fn main(_){let x=std::num::Array::from_i64_vec([1,2]);let y=x;let k=0;X[{println!("key");1}]={println!("value");9};(x[0],x[1],y[0],y[1])}"##,
			None,
			0,
		),
		(
			"short-N",
			r##"pub fn main(_){let x=[1,2];X[1]={x=[3];9};0}"##,
			None,
			1,
		),
		(
			"short-add-N",
			r##"pub fn main(_){let x=[1,2];X[1]+={x=[3];9};0}"##,
			None,
			1,
		),
		(
			"short-read-N",
			r##"pub fn main(_){let x=[1,2];X[{x=[3];1}]}"##,
			None,
			1,
		),
		(
			"wrong-set-N",
			r##"pub fn main(_){let x=[1];X[0]={x=3;9};0}"##,
			None,
			1,
		),
		(
			"wrong-read-N",
			r##"pub fn main(_){let x=[1];X[{x=3;0}]}"##,
			None,
			1,
		),
		(
			"wrong-field-N",
			r##"pub fn main(_){let x=#{a:1};X.a={x=3;9};0}"##,
			None,
			1,
		),
		(
			"short-tuple-N",
			r##"pub fn main(_){let x=(1,2);X.1={x=(3,);9};0}"##,
			None,
			1,
		),
		(
			"key-oob-N",
			r##"pub fn main(_){let x=[1];let k=0;x[K]={k=1;9};x}"##,
			None,
			1,
		),
		(
			"key-type-N",
			r##"pub fn main(_){let x=[1];let k=0;x[K]={k=true;9};x}"##,
			None,
			1,
		),
		(
			"missing-read-N",
			r##"pub fn main(_){let x=#{a:1};X[{x=#{c:2};"a"}]}"##,
			None,
			1,
		),
		(
			"field-add-miss-N",
			r##"pub fn main(_){let x=#{a:1};X.a+={x=#{c:2};9};0}"##,
			None,
			1,
		),
		(
			"obj-add-miss-N",
			r##"pub fn main(_){let x=#{a:1};X["a"]+={x=#{c:2};9};0}"##,
			None,
			1,
		),
		(
			"obj-add-absent-N",
			r##"pub fn main(_){let x=#{a:1};X["b"]+={x=#{c:2};9};0}"##,
			None,
			1,
		),
		(
			"field-insert-N",
			r##"pub fn main(_){let x=#{a:1};X.a={x=#{c:2};9};(x.a,x.c)}"##,
			None,
			0,
		),
		(
			"obj-insert-N",
			r##"pub fn main(_){let x=#{a:1};X["a"]={x=#{c:2};9};(x.a,x.c)}"##,
			None,
			0,
		),
		(
			"key-insert-N",
			r##"pub fn main(_){let x=#{a:1};let k="a";x[K]={k="b";9};(x.a,x.b)}"##,
			None,
			0,
		),
		(
			"key-miss-N",
			r##"pub fn main(_){let x=#{a:1};let k="a";x[K]+={k="b";9};x.a}"##,
			None,
			1,
		),
		(
			"array-short-N",
			r##"pub fn main(_){let x=std::num::Array::from_i64_vec([1]);let k=0;X[K]={k=1;9};x[0]}"##,
			None,
			1,
		),
		(
			"array-read-N",
			r##"pub fn main(_){let x=std::num::Array::from_i64_vec([1,2]);X[1]}"##,
			None,
			0,
		),
		(
			"extra-key-moved-N-main",
			r##"pub fn main(_){let x=#{a:1};let k="a";let j=k;let f=move || j;x[K]=9;x.a}"##,
			None,
			1,
		),
		(
			"extra-key-recover-N-main",
			r##"pub fn main(_){let x=#{a:1,b:2};let k="a";let j=k;let f=move || j;x[K]={k="b";9};(x.a,x.b)}"##,
			None,
			0,
		),
		(
			"extra-target-recover-N-main",
			r##"pub fn main(_){let x=[1];let z=x;let f=move || z;X[0]={x=[2];9};x}"##,
			None,
			0,
		),
		(
			"extra-read-recover-N-main",
			r##"pub fn main(_){let x=[1];let z=x;let f=move || z;X[{x=[2];0}]}"##,
			None,
			0,
		),
		(
			"extra-moved-in-rhs-N-main",
			r##"pub fn main(_){let x=[1];let z=x;X[0]={let f=move || z;9};0}"##,
			None,
			1,
		),
		(
			"extra-key-moved-in-rhs-N-main",
			r##"pub fn main(_){let x=#{a:1};let k="a";let j=k;x[K]={let f=move || j;9};0}"##,
			None,
			1,
		),
		(
			"extra-shadow-N-main",
			r##"pub fn main(_){let x=[1];let k=0;X[K]={let x=[2];let k=1;9};x}"##,
			None,
			0,
		),
		(
			"extra-read-order-N-main",
			r##"pub fn main(_){let x=[1];let y=x;let r=X[{println!("key");x=[2];0}];(r,y,x)}"##,
			None,
			0,
		),
		(
			"extra-before-N-main",
			r##"pub fn main(_){let x=[1];X[{println!("key");x=[2];0}]={println!("value");x=[3];9};x}"##,
			None,
			0,
		),
		(
			"extra-as-expr-N-main",
			r##"pub fn main(_){let x=[1,2];let k=0;let a=X[K]={x=[3,4];k=1;9};(a,x)}"##,
			None,
			0,
		),
		(
			"extra-array-bool-N-main",
			r##"pub fn main(_){let x=std::num::Array::from_bool_vec([true,false]);let k=0;X[K]={k=1;true};(x[0],x[1])}"##,
			None,
			0,
		),
		(
			"extra-array-float-N-main",
			r##"pub fn main(_){let x=std::num::Array::from_f64_vec([1.0,2.0]);let k=0;X[K]={k=1;9.0};(x[0],x[1])}"##,
			None,
			0,
		),
		(
			"extra-array-alias-N-main",
			r##"pub fn main(_){let x=std::num::Array::from_i64_vec([1,2]);let z=x;let k=0;X[K]={k=1;9};(z[0],z[1])}"##,
			None,
			0,
		),
		(
			"extra-object-read-N-main",
			r##"pub fn main(_){let x=#{a:1};X[{x=#{a:2};"a"}]}"##,
			None,
			0,
		),
		(
			"extra-array-refused-read-N-main",
			r##"pub fn main(_){let x=std::num::Array::from_i64_vec([1]);X[{x=std::num::Array::from_i64_vec([3]);0}]}"##,
			None,
			0,
		),
		(
			"extra-array-internal-N-main",
			r##"pub fn main(_){let x=std::num::Array::from_i64_vec([1,2]);let v=X[1];v}"##,
			None,
			0,
		),
		(
			"extra-computed-receiver-N-main",
			r##"pub fn main(_){let x=[1];let y=x;({X})[0]={x=[2];9};(x,y)}"##,
			None,
			0,
		),
		(
			"extra-outer-computed-N-main",
			r##"pub fn main(_){let x=[[1]];let y=x;X[{x=[[2]];0}][0]={x=[[3]];9};(x,y)}"##,
			None,
			0,
		),
		(
			"flow-string-range-N",
			r##"pub fn main(_){let x="abc";let s=X[{x="xyz";0}..2];(s,x)}"##,
			None,
			0,
		),
		(
			"flow-vec-range-N",
			r##"pub fn main(_){let x=[1,2,3];let s=X[{x=[7,8,9];0}..2];(s,x)}"##,
			None,
			0,
		),
		(
			"flow-vec-to-obj-N",
			r##"pub fn main(_){let x=[1,2];X[{x=#{a:7};"a"}]}"##,
			None,
			0,
		),
		(
			"flow-vec-to-obj-set-N",
			r##"pub fn main(_){let x=[1,2];X[{x=#{a:7};"a"}]=9;x.a}"##,
			None,
			0,
		),
		(
			"flow-vec-to-obj-add-N",
			r##"pub fn main(_){let x=[1,2];X[{x=#{a:7};"a"}]+=9;x.a}"##,
			None,
			0,
		),
		(
			"flow-key-before-value-N",
			r##"pub fn main(_){let x=[1,2];let k=0;X[{println!("key");k=1;k}]={println!("value");k=0;x=[7,8];9};(x,k)}"##,
			None,
			0,
		),
		(
			"flow-break-N",
			r##"pub fn main(_){let x=[1];let k=0;loop{X[K]={x=[2];break;9};}x}"##,
			None,
			0,
		),
		(
			"flow-continue-N",
			r##"pub fn main(_){let x=[1];let k=0;let i=0;while i<2{i+=1;X[K]={x=[i];continue;9};}x}"##,
			None,
			0,
		),
	] {
		for (a, b) in [(0, 0), (1, 1), (2, 2), (3, 3)] {
			let src = source
				.replace('X', &group("x", a))
				.replace('K', &group("k", b))
				.replace('Y', &group("y", a));
			let id = name
				.replace("AB", &format!("{a}{b}"))
				.replace('N', &a.to_string());
			check(&id, &src, refusal, exit);
		}
	}

	for (name, source, refusal, exit) in [
		(
			"vec-set-moved-N",
			r##"pub fn main(_){let x=[1,2];let y=x;let f=move || x;Y[0]=9;y[0]}"##,
			None,
			1,
		),
		(
			"vec-add-moved-N",
			r##"pub fn main(_){let x=[1,2];let y=x;let f=move || x;Y[0]+=9;y[0]}"##,
			None,
			1,
		),
		(
			"obj-set-moved-N",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let f=move || x;Y["a"]=9;y["a"]}"##,
			None,
			1,
		),
		(
			"obj-add-moved-N",
			r##"pub fn main(_){let x=#{a:1,b:2};let y=x;let f=move || x;Y["a"]+=9;y["a"]}"##,
			None,
			1,
		),
		(
			"field-set-moved-N",
			r##"pub fn main(_){let x=#{a:1};let y=x;let f=move || x;Y.a=9;y.a}"##,
			None,
			1,
		),
		(
			"field-add-moved-N",
			r##"pub fn main(_){let x=#{a:1};let y=x;let f=move || x;Y.a+=9;y.a}"##,
			None,
			1,
		),
		(
			"tuple-set-moved-N",
			r##"pub fn main(_){let x=(1,2);let y=x;let f=move || x;Y.0=9;y.0}"##,
			None,
			1,
		),
		(
			"tuple-add-moved-N",
			r##"pub fn main(_){let x=(1,2);let y=x;let f=move || x;Y.0+=9;y.0}"##,
			None,
			1,
		),
		(
			"struct-set-moved-N",
			r##"struct S{a} pub fn main(_){let x=S{a:1};let y=x;let f=move || x;Y.a=9;y.a}"##,
			None,
			1,
		),
		(
			"struct-add-moved-N",
			r##"struct S{a} pub fn main(_){let x=S{a:1};let y=x;let f=move || x;Y.a+=9;y.a}"##,
			None,
			1,
		),
		(
			"tuple-struct-set-moved-N",
			r##"struct S(a); pub fn main(_){let x=S(1);let y=x;let f=move || x;Y.0=9;y.0}"##,
			None,
			1,
		),
		(
			"tuple-struct-add-moved-N",
			r##"struct S(a); pub fn main(_){let x=S(1);let y=x;let f=move || x;Y.0+=9;y.0}"##,
			None,
			1,
		),
	] {
		for (a, b) in [(0, 0), (2, 2)] {
			let src = source
				.replace('X', &group("x", a))
				.replace('K', &group("k", b))
				.replace('Y', &group("y", a));
			let id = name
				.replace("AB", &format!("{a}{b}"))
				.replace('N', &a.to_string());
			check(&id, &src, refusal, exit);
		}
	}

	for (name, source, refusal, exit) in [
		(
			"field-set-AB-none",
			r##"pub fn main(_){let x=#{a:1};let y=x;X.a={9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"field-set-AB-x",
			r##"pub fn main(_){let x=#{a:1};let y=x;X.a={x=#{a:7};9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"field-add-AB-none",
			r##"pub fn main(_){let x=#{a:1};let y=x;X.a+={9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"field-add-AB-x",
			r##"pub fn main(_){let x=#{a:1};let y=x;X.a+={x=#{a:7};9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"tuple-set-AB-none",
			r##"pub fn main(_){let x=(1,2);let y=x;X.0={9};(x.0,y.0)}"##,
			None,
			0,
		),
		(
			"tuple-set-AB-x",
			r##"pub fn main(_){let x=(1,2);let y=x;X.0={x=(7,8);9};(x.0,y.0)}"##,
			None,
			0,
		),
		(
			"tuple-add-AB-none",
			r##"pub fn main(_){let x=(1,2);let y=x;X.0+={9};(x.0,y.0)}"##,
			None,
			0,
		),
		(
			"tuple-add-AB-x",
			r##"pub fn main(_){let x=(1,2);let y=x;X.0+={x=(7,8);9};(x.0,y.0)}"##,
			None,
			0,
		),
		(
			"struct-set-AB-none",
			r##"struct S{a} pub fn main(_){let x=S{a:1};let y=x;X.a={9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"struct-set-AB-x",
			r##"struct S{a} pub fn main(_){let x=S{a:1};let y=x;X.a={x=S{a:7};9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"struct-add-AB-none",
			r##"struct S{a} pub fn main(_){let x=S{a:1};let y=x;X.a+={9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"struct-add-AB-x",
			r##"struct S{a} pub fn main(_){let x=S{a:1};let y=x;X.a+={x=S{a:7};9};(x.a,y.a)}"##,
			None,
			0,
		),
		(
			"tuple-struct-set-AB-none",
			r##"struct S(a); pub fn main(_){let x=S(1);let y=x;X.0={9};(x.0,y.0)}"##,
			None,
			0,
		),
		(
			"tuple-struct-set-AB-x",
			r##"struct S(a); pub fn main(_){let x=S(1);let y=x;X.0={x=S(7);9};(x.0,y.0)}"##,
			None,
			0,
		),
		(
			"tuple-struct-add-AB-none",
			r##"struct S(a); pub fn main(_){let x=S(1);let y=x;X.0+={9};(x.0,y.0)}"##,
			None,
			0,
		),
		(
			"tuple-struct-add-AB-x",
			r##"struct S(a); pub fn main(_){let x=S(1);let y=x;X.0+={x=S(7);9};(x.0,y.0)}"##,
			None,
			0,
		),
	] {
		for (a, b) in [(0, 0), (1, 0), (2, 0), (3, 0)] {
			let src = source
				.replace('X', &group("x", a))
				.replace('K', &group("k", b))
				.replace('Y', &group("y", a));
			let id = name
				.replace("AB", &format!("{a}{b}"))
				.replace('N', &a.to_string());
			check(&id, &src, refusal, exit);
		}
	}
	assert_eq!(checked, 632);
}

#[test]
fn grouped_local_work_preserves_ordered_effect_prefixes() {
	let root = scratch("grouped-local-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){println!("once");let x=[1,2];let k=0;let i=0;while i<20{println!("{}",i);(x)[(k)]={x=[1,2];k=1;9};i+=1;}x[1]}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n9\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn byte_argument_work_preserves_ordered_effect_prefixes() {
	let root = scratch("byte-argument-work");
	fs::write(
		root.join("main.rn"),
		r#"fn f(a){let i=0;while i<20{println!("{}",i);a.push(98);i+=1;}a.len()}pub fn main(_){println!("once");let x=b"a";f(x)}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n21\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn byte_arguments_match_the_file_oracle() {
	let budget = "2000000";
	let mut checked = 0;
	let mut check = |name: &str, source: &str, refusal: Option<&str>, exit: i32| {
		let root = scratch(&format!("byte-call-{name}"));
		fs::write(root.join("main.rn"), source).unwrap();
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(reference.status.code(), Some(exit), "{name}: {reference:?}");
			assert_eq!(actual, reference, "{name}: {source}");
			let mut diagnostic = actual;
			if matches!(
				name,
				"push-unit"
					| "unit"
					| "deny-push-var"
					| "deny-push-expr"
					| "deny-group-push"
					| "deny-set"
					| "deny-addset"
					| "exception-script-push"
			) {
				assert_eq!(refusal, None);
				assert_eq!(diagnostic.status.code(), Some(0));
				assert_eq!(diagnostic.stdout, b"once\n");
				assert!(diagnostic.stderr.is_empty());
				diagnostic.stderr = b"rnx: result=Unit\n".to_vec();
			}
			conditional_number_route(&root, native, budget, refusal, &diagnostic);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
		checked += 1;
	};

	for (name, source, refusal, exit) in [
		(
			"lit-1-before-len",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"lit-1-before-read",
			r##"fn f(a){a[0]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"lit-1-before-bounds",
			r##"fn f(a){a[9]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"lit-1-before-push",
			r##"fn f(a){a.push(100);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"lit-1-before-overflow",
			r##"fn f(a){a.push(256)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"lit-1-before-return",
			r##"fn f(a){a}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"lit-1-after-len",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(a){a.len()}"##,
			None,
			0,
		),
		(
			"lit-1-after-read",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(a){a[0]}"##,
			None,
			0,
		),
		(
			"lit-1-after-bounds",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(a){a[9]}"##,
			None,
			1,
		),
		(
			"lit-1-after-push",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(a){a.push(100);a.len()}"##,
			None,
			0,
		),
		(
			"lit-1-after-overflow",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(a){a.push(256)}"##,
			None,
			1,
		),
		(
			"lit-1-after-return",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(a){a}"##,
			None,
			0,
		),
		(
			"lit-2-before-len",
			r##"fn f(v){g(v)}fn g(a){a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"lit-2-before-read",
			r##"fn f(v){g(v)}fn g(a){a[0]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"lit-2-before-bounds",
			r##"fn f(v){g(v)}fn g(a){a[9]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"lit-2-before-push",
			r##"fn f(v){g(v)}fn g(a){a.push(100);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"lit-2-before-overflow",
			r##"fn f(v){g(v)}fn g(a){a.push(256)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"lit-2-before-return",
			r##"fn f(v){g(v)}fn g(a){a}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"lit-2-after-len",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(v){g(v)}fn g(a){a.len()}"##,
			None,
			0,
		),
		(
			"lit-2-after-read",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(v){g(v)}fn g(a){a[0]}"##,
			None,
			0,
		),
		(
			"lit-2-after-bounds",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(v){g(v)}fn g(a){a[9]}"##,
			None,
			1,
		),
		(
			"lit-2-after-push",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(v){g(v)}fn g(a){a.push(100);a.len()}"##,
			None,
			0,
		),
		(
			"lit-2-after-overflow",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(v){g(v)}fn g(a){a.push(256)}"##,
			None,
			1,
		),
		(
			"lit-2-after-return",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(v){g(v)}fn g(a){a}"##,
			None,
			0,
		),
		(
			"local-1-before-len",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"local-1-before-read",
			r##"fn f(a){a[0]}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"local-1-before-bounds",
			r##"fn f(a){a[9]}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			1,
		),
		(
			"local-1-before-push",
			r##"fn f(a){a.push(100);a.len()}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"local-1-before-overflow",
			r##"fn f(a){a.push(256)}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			1,
		),
		(
			"local-1-before-return",
			r##"fn f(a){a}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"local-1-after-len",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(a){a.len()}"##,
			None,
			0,
		),
		(
			"local-1-after-read",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(a){a[0]}"##,
			None,
			0,
		),
		(
			"local-1-after-bounds",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(a){a[9]}"##,
			None,
			1,
		),
		(
			"local-1-after-push",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(a){a.push(100);a.len()}"##,
			None,
			0,
		),
		(
			"local-1-after-overflow",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(a){a.push(256)}"##,
			None,
			1,
		),
		(
			"local-1-after-return",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(a){a}"##,
			None,
			0,
		),
		(
			"local-2-before-len",
			r##"fn f(v){g(v)}fn g(a){a.len()}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"local-2-before-read",
			r##"fn f(v){g(v)}fn g(a){a[0]}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"local-2-before-bounds",
			r##"fn f(v){g(v)}fn g(a){a[9]}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			1,
		),
		(
			"local-2-before-push",
			r##"fn f(v){g(v)}fn g(a){a.push(100);a.len()}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"local-2-before-overflow",
			r##"fn f(v){g(v)}fn g(a){a.push(256)}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			1,
		),
		(
			"local-2-before-return",
			r##"fn f(v){g(v)}fn g(a){a}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"local-2-after-len",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(v){g(v)}fn g(a){a.len()}"##,
			None,
			0,
		),
		(
			"local-2-after-read",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(v){g(v)}fn g(a){a[0]}"##,
			None,
			0,
		),
		(
			"local-2-after-bounds",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(v){g(v)}fn g(a){a[9]}"##,
			None,
			1,
		),
		(
			"local-2-after-push",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(v){g(v)}fn g(a){a.push(100);a.len()}"##,
			None,
			0,
		),
		(
			"local-2-after-overflow",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(v){g(v)}fn g(a){a.push(256)}"##,
			None,
			1,
		),
		(
			"local-2-after-return",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(v){g(v)}fn g(a){a}"##,
			None,
			0,
		),
		(
			"share-1-before-len",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"share-1-before-read",
			r##"fn f(a){a[0]}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"share-1-before-bounds",
			r##"fn f(a){a[9]}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			1,
		),
		(
			"share-1-before-push",
			r##"fn f(a){a.push(100);a.len()}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"share-1-before-overflow",
			r##"fn f(a){a.push(256)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			1,
		),
		(
			"share-1-before-return",
			r##"fn f(a){a}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"share-1-after-len",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(a){a.len()}"##,
			None,
			0,
		),
		(
			"share-1-after-read",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(a){a[0]}"##,
			None,
			0,
		),
		(
			"share-1-after-bounds",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(a){a[9]}"##,
			None,
			1,
		),
		(
			"share-1-after-push",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(a){a.push(100);a.len()}"##,
			None,
			0,
		),
		(
			"share-1-after-overflow",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(a){a.push(256)}"##,
			None,
			1,
		),
		(
			"share-1-after-return",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(a){a}"##,
			None,
			0,
		),
		(
			"share-2-before-len",
			r##"fn f(v){g(v)}fn g(a){a.len()}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"share-2-before-read",
			r##"fn f(v){g(v)}fn g(a){a[0]}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"share-2-before-bounds",
			r##"fn f(v){g(v)}fn g(a){a[9]}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			1,
		),
		(
			"share-2-before-push",
			r##"fn f(v){g(v)}fn g(a){a.push(100);a.len()}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"share-2-before-overflow",
			r##"fn f(v){g(v)}fn g(a){a.push(256)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			1,
		),
		(
			"share-2-before-return",
			r##"fn f(v){g(v)}fn g(a){a}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"share-2-after-len",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(v){g(v)}fn g(a){a.len()}"##,
			None,
			0,
		),
		(
			"share-2-after-read",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(v){g(v)}fn g(a){a[0]}"##,
			None,
			0,
		),
		(
			"share-2-after-bounds",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(v){g(v)}fn g(a){a[9]}"##,
			None,
			1,
		),
		(
			"share-2-after-push",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(v){g(v)}fn g(a){a.push(100);a.len()}"##,
			None,
			0,
		),
		(
			"share-2-after-overflow",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(v){g(v)}fn g(a){a.push(256)}"##,
			None,
			1,
		),
		(
			"share-2-after-return",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(v){g(v)}fn g(a){a}"##,
			None,
			0,
		),
		(
			"caller-push",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";f(x);x.len()}"##,
			None,
			0,
		),
		(
			"caller-set",
			r##"fn f(a){a[0]=122}pub fn main(_){println!("once");let x=b"abc";f(x);x[0]}"##,
			None,
			0,
		),
		(
			"caller-clear",
			r##"fn f(a){a.clear()}pub fn main(_){println!("once");let x=b"abc";f(x);x.len()}"##,
			None,
			0,
		),
		(
			"return-share",
			r##"fn f(a){a}pub fn main(_){println!("once");let x=b"abc";let z=f(x);z.push(100);x.len()}"##,
			None,
			0,
		),
		(
			"return-clone",
			r##"fn f(a){a.clone()}pub fn main(_){println!("once");let x=b"abc";let z=f(x);z.push(100);x.len()}"##,
			None,
			0,
		),
		(
			"rebind-push",
			r##"fn f(a){let y=a;a.push({a=b"b";99});(y.len(),a.len())}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"rebind-set",
			r##"fn f(a){let y=a;a[0]={a=b"b";99};(y[0],a[0])}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"extend-share",
			r##"fn f(a){let y=a;a.extend(y)}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			1,
		),
		(
			"push-self",
			r##"fn f(a){a.push(a)}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			1,
		),
		(
			"mixed",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"abc";(f([1]),f(x))}"##,
			None,
			0,
		),
		(
			"dead",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"abc";if false {f([1]);}f(x)}"##,
			None,
			0,
		),
		(
			"returned-len",
			r##"fn f(a){a}pub fn main(_){println!("once");let x=b"abc";f(x).len()}"##,
			None,
			0,
		),
		(
			"neg-key",
			r##"fn f(a){a[-1]}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			1,
		),
		(
			"local-alias",
			r##"fn f(a){let y=a;y.push(100);a.len()}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"caller-argclone",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let z=x.clone();f(z);x.len()}"##,
			None,
			0,
		),
		(
			"priority",
			r##"fn f(a){a[8]=256}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			1,
		),
		(
			"nonbyte",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");f([1])}"##,
			None,
			0,
		),
		(
			"direct-local",
			r##"fn f(a){a}pub fn main(_){println!("once");let x=b"abc";x}"##,
			None,
			0,
		),
		(
			"old-clone",
			r##"fn f(a){let z=b"xyz";z.clone()}pub fn main(_){println!("once");f(1).len()}"##,
			None,
			0,
		),
		(
			"chain-index",
			r##"use std::bytes::Bytes;fn outer(a){inner(a)}fn inner(a){a[9]}pub fn main(_){outer(b"a")}pub fn c16g_reuse(){7}"##,
			None,
			1,
		),
		(
			"chain-mutation",
			r##"use std::bytes::Bytes;fn outer(a){inner(a)}fn inner(a){a.push(256)}pub fn main(_){outer(b"a")}pub fn c16g_reuse(){7}"##,
			None,
			1,
		),
		(
			"pass",
			r##"fn f(v){v.len()}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"direct-arg",
			r##"fn sink(n){n}pub fn main(_){println!("once");let x=b"abc";sink(x)}"##,
			None,
			0,
		),
		(
			"literal-arg",
			r##"fn sink(n){n}pub fn main(_){println!("once");sink(b"abc")}"##,
			None,
			0,
		),
		(
			"early",
			r##"fn f(a){if a.len()>0 {return false;}a}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"leaf-alt",
			r##"fn f(a){if a.len()>0 {return 5;}a}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"early-return",
			r##"fn f(a){return a;}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"dead-leaf",
			r##"fn f(a){if false {a.push(2);}a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"param-unused",
			r##"fn f(a){42}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"unary",
			r##"fn f(a){a[-1]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"min",
			r##"fn f(a){a[-9223372036854775808i64]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"unsigned",
			r##"fn f(a){a[18446744073709551615u64]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"unsigned-neg",
			r##"fn f(a){a[-1u8]}pub fn main(_){println!("once");f(b"abc")}"##,
			Some("FrontendDiagnostic"),
			1,
		),
		(
			"push-unsigned",
			r##"fn f(a){a.push(256u64)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"push-invalid",
			r##"fn f(a){a.push(256u8)}pub fn main(_){println!("once");f(b"abc")}"##,
			Some("FrontendDiagnostic"),
			1,
		),
		(
			"byte",
			r##"fn f(a){a.push(b'x');a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"line",
			r##"fn f(a){a.push(line!());a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"zero",
			r##"fn f(a){a[0u8]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"num",
			r##"fn f(a){a.push(-1i8)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"group",
			r##"fn f(a){(a).len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"loop",
			r##"fn f(a){let i=0;while i<2 {a.push(1);i+=1;}a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"separate",
			r##"fn f(a){b"def"}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"expr",
			r##"fn f(a){if a.len()>0{a[0]}else{0}}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"print",
			r##"fn f(a){println!("{}",a.len());a}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"forward",
			r##"fn g(a){a}fn f(b){if true {return false;}g(b)}pub fn main(_){f(b"abc")}"##,
			None,
			0,
		),
		(
			"main-early",
			r##"fn f(a){a}pub fn main(args){if args.len()==0 {return false;}f(b"abc")}"##,
			None,
			0,
		),
		(
			"plain-growth",
			r##"pub fn main(_){let x=b"abc";let c=x.capacity();x.push(100);(c,x.capacity())}"##,
			None,
			0,
		),
		(
			"push-spare",
			r##"pub fn main(_){let x=b"abc";x.push(100);let c=x.capacity();x.push(101);(c,x.capacity())}"##,
			None,
			0,
		),
		(
			"conversion",
			r##"fn f(a){a.len()}pub fn main(_){let s="foo";let x=s.into_bytes();f(x)}"##,
			None,
			0,
		),
		(
			"stmt-tail",
			r##"fn f(a){a.push(100)}pub fn main(_){let x=b"abc";f(x);x}"##,
			None,
			0,
		),
		(
			"separate-literal",
			r##"fn f(a){b"def"}pub fn main(_){let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"g-early-leaf",
			r##"fn leaf(a){if false {return 1;} a} pub fn main(_){println!("once");leaf(b"abc")}"##,
			None,
			0,
		),
		(
			"g-early-fwd",
			r##"fn outer(a){if false {return 1;} inner(a)} fn inner(a){a} pub fn main(_){println!("once");outer(b"abc")}"##,
			None,
			0,
		),
		(
			"g-early-main",
			r##"pub fn main(_){println!("once");if false {return 1;} f(b"abc")} fn f(a){a}"##,
			None,
			0,
		),
		(
			"g-early-scalar",
			r##"fn f(a){if false {return 1;} a.len()} pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"g-ret-tail",
			r##"fn f(a){return a;} pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"g-ret-fwd",
			r##"fn outer(a){return inner(a);} fn inner(a){a.len()} pub fn main(_){println!("once");outer(b"abc")}"##,
			None,
			0,
		),
		(
			"g-bytelit",
			r##"fn f(a){a.push(b'd');a.len()} pub fn main(_){println!("once");let x=b"abc";f(x);x}"##,
			None,
			0,
		),
		(
			"g-negpar",
			r##"fn f(a){a[-(1)]} pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"g-impl",
			r##"struct S; impl S {fn len(self){7}} fn f(a){a.len()} pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"g-grouped-recv",
			r##"fn f(a){(a).len()} pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"g-shadow",
			r##"fn f(a){let n=a.len();let a=5;n+a} pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"g-suffix",
			r##"fn f(a){a.push(100u8);a[0u64]} pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"number-0-get",
			r##"fn f(a){a[b'x']}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-0-push",
			r##"fn f(a){a.push(b'x');a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"number-1-get",
			r##"fn f(a){a[-9223372036854775808]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-1-push",
			r##"fn f(a){a.push(-9223372036854775808);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-2-get",
			r##"fn f(a){a[18446744073709551615u64]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-2-push",
			r##"fn f(a){a.push(18446744073709551615u64);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-3-get",
			r##"fn f(a){a[-1i8]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-3-push",
			r##"fn f(a){a.push(-1i8);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-4-get",
			r##"fn f(a){a[256u64]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-4-push",
			r##"fn f(a){a.push(256u64);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-5-get",
			r##"fn f(a){a[-1u8]}pub fn main(_){println!("once");f(b"abc")}"##,
			Some("FrontendDiagnostic"),
			1,
		),
		(
			"number-5-push",
			r##"fn f(a){a.push(-1u8);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			Some("FrontendDiagnostic"),
			1,
		),
		(
			"number-6-get",
			r##"fn f(a){a[256u8]}pub fn main(_){println!("once");f(b"abc")}"##,
			Some("FrontendDiagnostic"),
			1,
		),
		(
			"number-6-push",
			r##"fn f(a){a.push(256u8);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			Some("FrontendDiagnostic"),
			1,
		),
		(
			"number-7-get",
			r##"fn f(a){a[18446744073709551615]}pub fn main(_){println!("once");f(b"abc")}"##,
			Some("FrontendDiagnostic"),
			1,
		),
		(
			"number-7-push",
			r##"fn f(a){a.push(18446744073709551615);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			Some("FrontendDiagnostic"),
			1,
		),
		(
			"number-8-get",
			r##"fn f(a){a[-b'x']}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-8-push",
			r##"fn f(a){a.push(-b'x');a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-9-get",
			r##"fn f(a){a[255u8]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-9-push",
			r##"fn f(a){a.push(255u8);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"number-10-get",
			r##"fn f(a){a[0xff]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-10-push",
			r##"fn f(a){a.push(0xff);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"number-11-get",
			r##"fn f(a){a[- 1]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"number-11-push",
			r##"fn f(a){a.push(- 1);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"grow",
			r##"fn f(a){a.push(100);a.push(101);a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"push-unit",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"dead-valid",
			r##"fn f(a){if false {a.push(256);}a[0]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"siblings",
			r##"fn f(a){(a[0],{println!("side");a.push(100);a.len()},a[3])}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"loop-spec",
			r##"fn f(a){let i=0;while i<2 {if i==0 {a.push(100);}else{a.push(101);}println!("{}",a.len());i+=1;}format!("{:04} {:03}",a[0],a.len())}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"spec-return",
			r##"fn f(a){println!("{:x}",a[0]);a.push(0);println!("{:04}",a.len());a}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"sibling-error",
			r##"fn f(a){(a.len(),{println!("side");a[9]},a.push(256))}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"before-error",
			r##"fn f(a){a.push(98);println!("{}",a.len());a.push(-1);println!("late");a}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"discard",
			r##"fn f(a){a.len();a[0];a.push(100);a}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"push-in-expr",
			r##"fn f(a){(a.push(100),a.len())}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"saved",
			r##"fn f(a){let k=a[0];a.push(1);k}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"order",
			r##"fn f(a){(a.len(),a[2],a.push(0),a.len())}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"scalar-use",
			r##"fn f(a){let n=a.len();if n>2 {a[1]}else{0}}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"shadow",
			r##"fn f(a){a.push(100);let a=[33];a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"spare-twice",
			r##"fn f(a){a.push(1);a.push(2);a}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"unit",
			r##"fn f(a){a.push(100);}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"err",
			r##"fn f(a){Err(a.len())}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"statement-0",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);x.len()}"##,
			None,
			0,
		),
		(
			"statement-1",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);y.len()}"##,
			None,
			0,
		),
		(
			"statement-2",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);x.capacity()}"##,
			None,
			0,
		),
		(
			"statement-3",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);y.capacity()}"##,
			None,
			0,
		),
		(
			"statement-4",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);x.is_empty()}"##,
			None,
			0,
		),
		(
			"statement-5",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);y.is_empty()}"##,
			None,
			0,
		),
		(
			"statement-6",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);x.first()}"##,
			None,
			0,
		),
		(
			"statement-7",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);y.first()}"##,
			None,
			0,
		),
		(
			"statement-8",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);x.last()}"##,
			None,
			0,
		),
		(
			"statement-9",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);y.last()}"##,
			None,
			0,
		),
		(
			"statement-10",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);x[3]}"##,
			None,
			0,
		),
		(
			"statement-11",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);y[3]}"##,
			None,
			0,
		),
		(
			"statement-12",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);x}"##,
			None,
			0,
		),
		(
			"statement-13",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);y}"##,
			None,
			0,
		),
		(
			"statement-14",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);x.clone()}"##,
			None,
			0,
		),
		(
			"statement-15",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);y.clone()}"##,
			None,
			0,
		),
		(
			"statement-16",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);match y {b"abcd"=>42,_=>y}}"##,
			None,
			0,
		),
		(
			"statement-17",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);match x {b"wrong"=>42,_=>x}}"##,
			None,
			0,
		),
		(
			"statement-18",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);x[0]=99;x[0]}"##,
			None,
			0,
		),
		(
			"statement-19",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);y.clear();x.len()}"##,
			None,
			0,
		),
		(
			"statement-20",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);x.push(5);y.len()}"##,
			None,
			0,
		),
		(
			"statement-21",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);return x;}"##,
			None,
			0,
		),
		(
			"statement-22",
			r##"fn f(a){a.push(100)}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y);(x.len(),y.capacity(),x[3])}"##,
			None,
			0,
		),
		(
			"three",
			r##"fn outer(s){println!("outer");middle(s)}pub fn main(_){println!("once");outer(b"")}fn middle(t){println!("middle");inner(t)}fn inner(u){u.push(120);u}"##,
			None,
			0,
		),
		(
			"forward-stmt",
			r##"fn outer(a){inner(a)}fn inner(a){a.push(5)}pub fn main(_){let x=b"";outer(x);(x.capacity(),x.len(),x[0])}"##,
			None,
			0,
		),
		(
			"stmt-error",
			r##"fn f(a){a[9]}pub fn main(_){println!("once");let x=b"abc";f(x);println!("late");42}"##,
			None,
			1,
		),
		(
			"stmt-literal",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");f(b"abc");42}"##,
			None,
			0,
		),
		(
			"module",
			r##"mod m {pub fn f(v){v.len()}}pub fn main(_){m::f(b"a")}"##,
			None,
			0,
		),
		(
			"renamed",
			r##"mod m {pub fn run(_){f(b"a")} fn f(v){v}}pub use m::run as main;"##,
			None,
			0,
		),
		(
			"unused-arg",
			r##"fn f(a){42}pub fn main(_){println!("once");let x=b"";f(x)}"##,
			None,
			0,
		),
		(
			"growth-empty",
			r##"fn f(a){a.push(100);a.len()}pub fn main(_){println!("once");f(b"")}"##,
			None,
			0,
		),
		(
			"escape",
			r##"fn f(a){a}pub fn main(_){println!("once");f(b"\x00\xff\x80")}"##,
			None,
			0,
		),
		(
			"alias-arg",
			r##"fn f(a){a}pub fn main(_){println!("once");let x=b"ab";let y=x;let z=y;f(z)}"##,
			None,
			0,
		),
		(
			"alias-in-main",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"ab";let y=(x);f(y)}"##,
			None,
			0,
		),
		(
			"old-475",
			r##"fn make(){let a=b"x";a.clone()}pub fn main(_){make()}"##,
			None,
			0,
		),
		(
			"old-476",
			r##"fn make(){let a=b"x";a.clone()}pub fn main(_){make().len()}"##,
			None,
			0,
		),
		(
			"old-477",
			r##"pub fn main(_){let x=b"abc";x.push(x);42}"##,
			None,
			1,
		),
		(
			"old-478",
			r##"fn make(){let a=b"x";match a {b"y"=>1,_=>a}}pub fn main(_){make()}"##,
			None,
			0,
		),
		(
			"old-479",
			r##"fn make(){let a=b"x";a}pub fn main(_){make()}"##,
			None,
			0,
		),
		(
			"old-480",
			r##"fn make(){b"x"}pub fn main(_){make()}"##,
			None,
			0,
		),
		(
			"string",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");f("abc")}"##,
			None,
			0,
		),
		(
			"vec",
			r##"fn f(a){a.push(4);a.len()}pub fn main(_){println!("once");f([1])}"##,
			None,
			0,
		),
		(
			"num-arg",
			r##"fn f(a){a+1}pub fn main(_){println!("once");f(5)}"##,
			None,
			0,
		),
		(
			"nonbytes-fwd",
			r##"fn f(a){g(a)}fn g(b){b[0]}pub fn main(_){f([1,2])}"##,
			None,
			0,
		),
		(
			"pop",
			r##"fn f(a){a.pop()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-clone",
			r##"fn f(a){a.clone()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-alias",
			r##"fn f(a){let b=a;b.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-store",
			r##"fn f(a){[a]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-capture",
			r##"fn f(a){let g=move||{a.len()};g()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-hold",
			r##"fn f(a){let g=||a.len();g()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"dead-clear",
			r##"fn f(a){if false {a.clear();}a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-key-var",
			r##"fn f(a){let i=0;a[i]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-push-var",
			r##"fn f(a){let i=0;a.push(i)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-range",
			r##"fn f(a){a[0..1]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-arith",
			r##"fn f(a){a[0+1]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-const",
			r##"fn f(a){const N=0;a[N]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-push-expr",
			r##"fn f(a){a.push(1+1)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-neg-group",
			r##"fn f(a){a.push(-(1))}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"deny-group-key",
			r##"fn f(a){a[(0)]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-group-tail",
			r##"fn f(a){(a)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-group-read",
			r##"fn f(a){(a)[0]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-group-push",
			r##"fn f(a){(a).push(1)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-rebind",
			r##"fn f(a){a=b"c";a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-set",
			r##"fn f(a){a[0]=99}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-addset",
			r##"fn f(a){a[0]+=1}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-direct-return",
			r##"fn f(a){return a;}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-double-neg",
			r##"fn f(a){a[- -1]}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-label",
			r##"fn f(a){'tag: loop {break 'tag;}a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-try",
			r##"fn f(a){let i=Some(1)?;Some(a.len())}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-yield",
			r##"fn f(a){yield a.len();}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-other",
			r##"fn f(a){let x=b"c";a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-capacity",
			r##"fn f(a){a.capacity()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-first",
			r##"fn f(a){a.first()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-dead-capture",
			r##"fn f(a){if false {let g=move||a.len();}a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			Some("FrontendDiagnostic"),
			1,
		),
		(
			"extend-self",
			r##"fn f(a){a.extend(a)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"deny-nested",
			r##"fn f(a){Some(a)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-other-conversion",
			r##"fn f(a){let s="abc";let x=s.into_bytes();a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"deny-method-args",
			r##"fn f(a){a.len(1)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			1,
		),
		(
			"deny-group-scalar-tail",
			r##"fn f(a){(a.len())}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"main-branch",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");if true {f(b"a")}else{42}}"##,
			None,
			0,
		),
		(
			"main-nested-block",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");{f(b"a")}}"##,
			None,
			0,
		),
		(
			"main-loop",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let i=0;while i<1 {f(b"a");i+=1;}42}"##,
			None,
			0,
		),
		(
			"main-expr",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");f(b"a")+1}"##,
			None,
			0,
		),
		(
			"main-bind",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let y=f(b"a");y}"##,
			None,
			0,
		),
		(
			"main-group",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");(f(b"a"))}"##,
			None,
			0,
		),
		(
			"main-return",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");return f(b"a");}"##,
			None,
			0,
		),
		(
			"main-group-lit",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");f((b"a"))}"##,
			None,
			0,
		),
		(
			"main-group-var",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"a";f((x))}"##,
			None,
			0,
		),
		(
			"main-clone",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"a";f(x.clone())}"##,
			None,
			0,
		),
		(
			"main-twice",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"a";f(x);f(x)}"##,
			None,
			0,
		),
		(
			"main-value",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let g=f;f(b"abc")}"##,
			None,
			0,
		),
		(
			"main-second-arg",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");f(b"a",1)}"##,
			None,
			1,
		),
		(
			"main-conversion",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let s="ab";f(s.into_bytes())}"##,
			None,
			0,
		),
		(
			"main-main-value",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let g=main;f(b"a")}"##,
			None,
			0,
		),
		(
			"main-main-call",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");if false {main([]);}f(b"a")}"##,
			None,
			0,
		),
		(
			"main-clone-share",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"a";let y=x.clone();let z=y;f(z)}"##,
			None,
			0,
		),
		(
			"main-conv-share",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let s="a";let x=s.into_bytes();let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"main-wrong-arg",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");f([1]);f(b"a")}"##,
			None,
			0,
		),
		(
			"main-mut-key",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"a";x.push({f(x);1});42}"##,
			None,
			0,
		),
		(
			"main-const",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");const X=b"a";f(X)}"##,
			None,
			0,
		),
		(
			"main-capture",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let g=||f(b"a");g()}"##,
			None,
			0,
		),
		(
			"main-bad-use",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"a";let y=x;let v=[y];f(x)}"##,
			None,
			0,
		),
		(
			"main-async-block",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let v=async {f(b"a")};42}"##,
			None,
			0,
		),
		(
			"exception-stmt-byte",
			r##"fn f(a){a}pub fn main(_){println!("once");let x=b"a";f(x);x.len()}"##,
			None,
			0,
		),
		(
			"exception-multi",
			r##"fn f(x,y){x.len()}pub fn main(_){f(b"a",1)}"##,
			None,
			0,
		),
		(
			"exception-unused",
			r##"fn f(_){42}pub fn main(_){println!("once");let x=b"xy";f(x)}"##,
			None,
			0,
		),
		(
			"exception-pattern",
			r##"fn f((a,b)){a}pub fn main(_){f(b"a")}"##,
			None,
			1,
		),
		(
			"exception-async",
			r##"fn f(a){a.len()}pub async fn main(_){f(b"a")}"##,
			None,
			0,
		),
		(
			"exception-async-fn",
			r##"async fn f(a){a.len()}pub fn main(_){f(b"a")}"##,
			None,
			0,
		),
		(
			"exception-script-push",
			r##"struct S;impl S{fn push(self,x){42}}fn f(a){a.push(2)}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"exception-two-chains",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");f(b"a");g(b"a")}fn g(b){b.len()}"##,
			None,
			0,
		),
		(
			"exception-recursion",
			r##"fn f(a){if false {f(a);}a.len()}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"exception-other-helper",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");g()}fn g(){f(b"abc")}"##,
			None,
			0,
		),
		(
			"exception-forward-use",
			r##"fn f(a){a.len();g(a)}pub fn main(_){println!("once");f(b"abc")}fn g(v){v}"##,
			None,
			0,
		),
		(
			"exception-forward-group",
			r##"fn f(a){g((a))}pub fn main(_){println!("once");f(b"abc")}fn g(v){v}"##,
			None,
			0,
		),
		(
			"exception-forward-arg",
			r##"fn f(a){g(1)}pub fn main(_){println!("once");f(b"abc")}fn g(v){v}"##,
			None,
			0,
		),
		(
			"exception-forward-mixed",
			r##"fn f(a){g(a)}pub fn main(_){println!("once");if false {g(1);}f(b"a")}fn g(v){v}"##,
			None,
			0,
		),
		(
			"exception-nested",
			r##"fn f(a){a}pub fn main(_){println!("once");(f(b"abc"),)}"##,
			None,
			0,
		),
		(
			"exception-main-try",
			r##"fn f(a){a}pub fn main(_){println!("once");let x=Some(1)?;f(b"a")}"##,
			None,
			0,
		),
		(
			"exception-main-label",
			r##"fn f(a){a}pub fn main(_){println!("once");'lbl: loop {break 'lbl;}f(b"a")}"##,
			None,
			0,
		),
		(
			"exception-alias-shadow",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");let x=b"a";let y=x;let x=[1];f(x);y.len()}"##,
			None,
			0,
		),
		(
			"exception-unrelated",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");f(b"a");std::collections::HashMap::new();42}"##,
			None,
			0,
		),
		(
			"exception-mirror",
			r##"fn f(a){a.len()}pub fn main(_){println!("once");f([10]);std::collections::HashMap::new();42}"##,
			None,
			0,
		),
	] {
		check(name, source, refusal, exit);
	}
	assert_eq!(checked, 299);
}

#[test]
fn nested_byte_results_match_the_file_oracle() {
	let budget = "2000000";
	let mut checked = 0;
	let mut check = |name: &str, source: &str, refusal: Option<&str>, exit: i32| {
		let root = scratch(&format!("nested-{name}"));
		fs::write(root.join("main.rn"), source).unwrap();
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let flags = ["--budget", budget];
			let reference = run(
				&root,
				&[],
				true,
				native,
				&flags,
				&format!("{mode}-reference"),
			);
			let actual = run(&root, &[], false, native, &flags, &format!("{mode}-auto"));
			assert_eq!(reference.status.code(), Some(exit), "{name}: {reference:?}");
			if matches!(name, "depth-byte-64-{" | "depth-byte-64-O") {
				assert!(actual.stdout.is_empty());
				let error =
					"error: the value cannot be shown: the value is nested deeper than 64 levels\n";
				assert_eq!(actual.stderr, error.as_bytes());
			}
			assert_eq!(actual, reference, "{name}: {source}");
			conditional_number_route(&root, native, budget, refusal, &actual);
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
		checked += 1;
	};

	fn wrap(i: usize, leaf: &str) -> String {
		let (open, close) = [
			("(", ",)"),
			("[", "]"),
			("#{b:", "}"),
			("Some(", ")"),
			("Ok(", ")"),
			("Err(", ")"),
		][i % 6];
		format!("{open}{leaf}{close}")
	}
	for (i, root) in ["tuple", "vec", "obj", "some", "ok", "err"]
		.iter()
		.enumerate()
	{
		for (kind, pre, v) in [
			("lit", "", r#"b"a""#),
			("local", r#"let x=b"a";"#, "x"),
			("conv", r#"let s="ab";let x=s.into_bytes();"#, "x"),
			("alias", r#"let x=b"a";let y=x;"#, "y"),
			("clone", r#"let x=b"a";let y=x;"#, "y.clone()"),
			("copy", r#"let x=b"a";let c=x.clone();"#, "c"),
			("copyshare", r#"let x=b"a";let c=x.clone();let z=c;"#, "z"),
			("vec", "", "[1]"),
			("str", "", r#""x""#),
			("num", "", "7"),
		] {
			let adjacent = format!(r#"({v},1,"s",[3],#{{b:2}},(),None,P{{code:7}},T(7))"#);
			for (j, tail) in [
				wrap(i, v),
				wrap(i, &wrap(i + 1, v)),
				wrap(i, &wrap(i + 2, &wrap(i + 4, v))),
				wrap(i, &adjacent),
				wrap(4, &wrap(i, v)),
				wrap(5, &wrap(i, v)),
			]
			.iter()
			.enumerate()
			{
				let types = if j == 3 {
					"struct P{code} struct T(a); "
				} else {
					""
				};
				check(
					&format!("{root}-{kind}-{j}"),
					&format!("{types}pub fn main(_){{{pre}{tail}}}"),
					None,
					i32::from(tail.starts_with("Err(")),
				);
			}
		}
	}
	for n in 1..=64 {
		for (kind, value) in [("byte", r#"b"x""#), ("num", "1")] {
			let item = format!("{}{}{}", "(".repeat(n), value, ",)".repeat(n));
			for (suffix, tail) in [
				("{", item.clone()),
				("O", wrap(4, &item)),
				("E", wrap(5, &item)),
			] {
				if suffix != "{" && n < 63 {
					continue;
				}
				check(
					&format!("depth-{kind}-{n}-{suffix}"),
					&format!("pub fn main(_){{{tail}}}"),
					None,
					i32::from(n == 64 || suffix == "E"),
				);
			}
		}
	}
	for n in [4096, 4097, 4101, 5001] {
		for tail in ["x", "Ok(x)", "(x,)", "Err(x)", "Err((x,))"] {
			check(
				&format!("long-{n}-{tail}"),
				&format!(
					r#"pub fn main(_){{let x=b"a";let i=1;while i<{n}{{x.push(97);i+=1;}}{tail}}}"#
				),
				None,
				i32::from(tail.starts_with("Err(")),
			);
		}
	}
	for depth in 0..4 {
		for explicit in [false, true] {
			for group in [false, true] {
				let mut source = String::new();
				for i in 0..=depth {
					let name = if i == depth {
						"pub fn main(_)".to_owned()
					} else {
						format!("fn f{i}()")
					};
					let pre = if i == 0 { r#"let x=b"a";"# } else { "" };
					let mut tail = if i == 0 {
						"(x,)".to_owned()
					} else {
						format!("f{}()", i - 1)
					};
					if group {
						tail = format!("({tail})");
					}
					if explicit {
						tail = format!("return {tail};");
					}
					source.push_str(&format!("{name}{{{pre}{tail}}}"));
				}
				check(
					&format!("chain-{depth}-{explicit}-{group}"),
					&source,
					None,
					0,
				);
			}
		}
	}
	let all = (0..=255).map(|b| format!("\\x{b:02x}")).collect::<String>();
	check(
		"every",
		&format!(r#"pub fn main(_){{(b"{all}",)}}"#),
		None,
		0,
	);
	for (name, source, refusal, exit) in [
		(
			"object-order",
			r##"pub fn main(_){let x=b"a";#{z:{println!("z");x.push(99);0},a:{println!("a");x.clear();1},b:x}}"##,
			None,
			0,
		),
		(
			"object-v",
			r##"pub fn main(_){let x=[1];#{z:{println!("z");x.push(99);0},a:{println!("a");x.clear();1},b:x}}"##,
			None,
			0,
		),
		(
			"object-live",
			r##"pub fn main(_){let x=b"a";#{z:x,a:{x.push(98);42}}}"##,
			None,
			0,
		),
		(
			"distinct",
			r##"pub fn main(_){let x=b"a";let z=b"b";(x,z)}"##,
			None,
			0,
		),
		("again", r##"pub fn main(_){let x=b"a";(x,x,x)}"##, None, 0),
		(
			"aliases",
			r##"pub fn main(_){let x=b"a";let y=x;y.push(0);(x,Some(y),[x])}"##,
			None,
			0,
		),
		(
			"live-copy",
			r##"pub fn main(_){let x=b"a";let y=x;let z=x.clone();y.push(255);Err((x,y,z))}"##,
			None,
			1,
		),
		(
			"push",
			r##"pub fn main(_){let x=b"a";let y=x;(x,y.clone(),{x.push(98);y.push(99);0},y)}"##,
			None,
			0,
		),
		(
			"capacity",
			r##"pub fn main(_){let x=b"a";let y=x;(x,{x.push(97);x.clear();y.push(98);0},y)}"##,
			None,
			0,
		),
		(
			"clear",
			r##"pub fn main(_){let x=b"a";let y=x;(y,{x.clear();1},x)}"##,
			None,
			0,
		),
		(
			"set",
			r##"pub fn main(_){let x=b"a";let y=x;(x,{y[0]=98;1},y)}"##,
			None,
			0,
		),
		(
			"index-error",
			r##"pub fn main(_){let x=b"a";(x,{println!("before");x[8]})}"##,
			None,
			1,
		),
		(
			"late-error",
			r##"pub fn main(_){let x=b"a";(x,{println!("before");1/0})}"##,
			None,
			1,
		),
		(
			"copy-mutations",
			r##"pub fn main(_){let x=b"a";let y=x;let c=y.clone();let d=c;(x,y,c,d,{x.push(98);y.push(99);c.push(100);d.push(101);1})}"##,
			None,
			0,
		),
		("empty", r##"pub fn main(_){(b"",)}"##, None, 0),
		(
			"escapes",
			r##"pub fn main(_){(b"\x00\t\n\"\\'\x7f\xff a",)}"##,
			None,
			0,
		),
		(
			"ok-err",
			r##"pub fn main(_){let x=b"a";Ok(Err((x,)))}"##,
			None,
			0,
		),
		(
			"err-ok",
			r##"pub fn main(_){let x=b"a";Err(Ok((x,)))}"##,
			None,
			1,
		),
		(
			"elision",
			r##"pub fn main(_){Err([b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x",b"x"])}"##,
			None,
			1,
		),
		(
			"total",
			r##"pub fn main(_){let x=b"a";let i=0;while i<1024{x.push(0);i+=1;}Err([x,x,x,x,x])}"##,
			None,
			1,
		),
		(
			"group",
			r##"pub fn main(_){let x=b"a";(((((x)),(x.clone()),(b"b"))))}"##,
			None,
			0,
		),
		(
			"mixed-1-[",
			r##"pub fn main(_){let x=[1];let y=x;(b"a",{x[0]={x=[2,2];99};x},y)}"##,
			None,
			0,
		),
		(
			"mixed-1-.",
			r##"pub fn main(_){let x=[1];let y=x;(b"a",{x.push({x=[2];99});x},y)}"##,
			None,
			0,
		),
		(
			"mixed-3-[",
			r##"pub fn main(_){let x=[1];let y=x;(b"a",{(x)[0]={x=[2,2];99};x},y)}"##,
			None,
			0,
		),
		(
			"mixed-3-.",
			r##"pub fn main(_){let x=[1];let y=x;(b"a",{(x).push({x=[2];99});x},y)}"##,
			None,
			0,
		),
		("control-literal", r##"pub fn main(_){b"abc"}"##, None, 0),
		(
			"control-clone",
			r##"pub fn main(_){let x=b"a";x.clone()}"##,
			None,
			0,
		),
		(
			"control-share",
			r##"pub fn main(_){let x=b"a";let y=x;y}"##,
			None,
			0,
		),
		(
			"control-match",
			r##"pub fn main(_){let x=b"a";match x {b"q"=>1,_=>x}}"##,
			None,
			0,
		),
		(
			"control-match-both",
			r##"pub fn main(_){let x=b"a";match x {b"q"=>b"q",_=>x}}"##,
			None,
			0,
		),
		(
			"control-direct",
			r##"pub fn main(_){let x=b"a";x}"##,
			None,
			0,
		),
		(
			"control-push",
			r##"pub fn main(_){let x=b"a";x.push(x);42}"##,
			None,
			1,
		),
		(
			"control-len",
			r##"pub fn main(_){let x=b"a";x.len()}"##,
			None,
			0,
		),
		(
			"control-mutation",
			r##"pub fn main(_){let x=b"a";x[0]=1;x.clear();x.len()}"##,
			None,
			0,
		),
		(
			"control-forward",
			r##"fn f(){let x=b"a";x} pub fn main(_){f().len()}"##,
			None,
			0,
		),
		(
			"neg-bound",
			r##"pub fn main(_){println!("once");let x=b"a";let t=(x,1);t}"##,
			None,
			0,
		),
		(
			"neg-read",
			r##"pub fn main(_){println!("once");let x=b"a";(x,1).0}"##,
			None,
			0,
		),
		(
			"neg-arg",
			r##"fn f(v){v}pub fn main(_){println!("once");let x=b"a";(f(x),1)}"##,
			None,
			0,
		),
		(
			"neg-passed",
			r##"fn f(v){v}pub fn main(_){println!("once");let x=b"a";f((x,1))}"##,
			None,
			0,
		),
		(
			"neg-match",
			r##"pub fn main(_){println!("once");let x=b"a";(match x {b"q"=>1,_=>x},)}"##,
			None,
			0,
		),
		(
			"neg-match-deep",
			r##"pub fn main(_){println!("once");let x=b"a";Some([(match x {b"q"=>1,_=>x},)])}"##,
			None,
			0,
		),
		(
			"neg-named",
			r##"pub fn main(_){println!("once");let x=b"a";let c=x.clone();(c.clone(),)}"##,
			None,
			0,
		),
		(
			"neg-named-share",
			r##"pub fn main(_){println!("once");let x=b"a";let c=x.clone();let d=c;(d.clone(),)}"##,
			None,
			0,
		),
		(
			"neg-computed",
			r##"pub fn main(_){println!("once");let x=b"a";({x},1)}"##,
			None,
			0,
		),
		(
			"neg-capture",
			r##"pub fn main(_){println!("once");let x=b"a";let f=||x;(f(),)}"##,
			None,
			0,
		),
		(
			"neg-rebind",
			r##"pub fn main(_){println!("once");let x=b"a";x=b"a";(x,)}"##,
			None,
			0,
		),
		(
			"neg-compound",
			r##"pub fn main(_){println!("once");let x=b"a";x[0]+=1;(x,)}"##,
			None,
			0,
		),
		(
			"neg-range",
			r##"pub fn main(_){println!("once");let x=b"a";(x[0..1],)}"##,
			None,
			0,
		),
		(
			"extend-self",
			r##"pub fn main(_){println!("once");let x=b"a";x.extend(x);(x,)}"##,
			None,
			1,
		),
		(
			"pop-and-receiver",
			r##"pub fn main(_){println!("once");let x=b"a";(x.pop(),x)}"##,
			None,
			0,
		),
		(
			"neg-into",
			r##"pub fn main(_){println!("once");let x=b"a";(x.into_vec(),)}"##,
			None,
			0,
		),
		(
			"neg-cmp",
			r##"pub fn main(_){println!("once");let x=b"a";(x==x,x)}"##,
			None,
			0,
		),
		(
			"neg-hash",
			r##"pub fn main(_){println!("once");let x=b"a";(std::hash::hash(x),x)}"##,
			Some("FrontendDiagnostic"),
			1,
		),
		(
			"neg-format",
			r##"pub fn main(_){println!("once");let x=b"a";(format!("{:?}",x),x)}"##,
			None,
			0,
		),
		(
			"neg-receiver",
			r##"pub fn main(_){println!("once");let x=b"a";({x}.len(),x)}"##,
			None,
			0,
		),
		(
			"neg-stored",
			r##"pub fn main(_){println!("once");let x=b"a";let z=[x];(x,)}"##,
			None,
			0,
		),
		(
			"neg-other",
			r##"pub fn main(_){println!("once");let x=b"a";(x,||{yield 1;})}"##,
			None,
			0,
		),
		(
			"neg-extra",
			r##"pub fn main(_){println!("once");let x=b"a";if false{return 1;};(x,)}"##,
			None,
			0,
		),
		(
			"neg-helper",
			r##"fn h(){(b"a",)} pub fn main(_){h().len()}"##,
			None,
			0,
		),
		(
			"neg-call",
			r##"fn h(){b"a"} pub fn main(_){(h(),)}"##,
			None,
			0,
		),
		(
			"neg-conversion",
			r##"pub fn main(_){let s="a";(s.into_bytes(),1)}"##,
			None,
			0,
		),
		(
			"neg-struct",
			r##"struct S{a} pub fn main(_){let x=b"a";(S{a:x},)}"##,
			None,
			0,
		),
		(
			"neg-tuple-struct",
			r##"struct S(a);pub fn main(_){let x=b"a";(S(x),)}"##,
			None,
			0,
		),
		(
			"neg-const",
			r##"const X=b"a";pub fn main(_){(X,)}"##,
			None,
			0,
		),
		("neg-async", r##"pub async fn main(_){(b"a",)}"##, None, 0),
		(
			"neg-async-helper",
			r##"fn h(){(b"a",)} pub async fn main(_){h()}"##,
			None,
			0,
		),
		(
			"held-call-tree",
			r##"pub fn main(_){println!("once");(b"a",{let f=||7;f()})}"##,
			None,
			0,
		),
		(
			"neg-async-block",
			r##"pub fn main(_){println!("once");(b"a",async {1})}"##,
			None,
			0,
		),
		(
			"neg-Some",
			r##"fn Some(v){v.len()} pub fn main(_){let x=b"a";Some(x)}"##,
			None,
			0,
		),
		(
			"neg-Ok",
			r##"fn Ok(v){v.len()} pub fn main(_){let x=b"a";Ok(x)}"##,
			None,
			0,
		),
		(
			"neg-Err",
			r##"fn Err(v){v.len()} pub fn main(_){let x=b"a";Err(x)}"##,
			None,
			0,
		),
		(
			"sample-methods-as-vec",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let v=a.as_vec();a.push(b'c');(a,v)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"sample-methods-pop",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"a";(a.pop(),a.pop(),a)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"sample-methods-remove",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"abc";let r=a.remove(1);(r,a)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"sample-methods-reserve",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"a";a.reserve(8);a.reserve_exact(2);a.shrink_to_fit();(a,a.capacity()>=a.len())}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"sample-methods-clone",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let b=a.clone();b.push(b'c');(a,b)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"sample-methods-alias",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let b=a;b.push(b'c');(a,b)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"sample-methods-independent",
			r##"use std::bytes::Bytes;pub fn main(_){(b"ab",b"ab")}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"sample-mutation-alias-set",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"abc";let b=a;b[0]=b'z';(a,b)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"sample-mutation-slice-copy",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"abc";let b=a[0..2];b[0]=b'z';(a,b)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"sample-observation-nested",
			r##"use std::bytes::Bytes;pub fn main(_){(Some(b"ab"),[b"ab"],#{bytes:b"ab"})}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"sample-identity-container",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let v=[a,a];v[0].push(b'c');(a,v)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"sample-identity-clone-equality",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let b=a.clone();(a==b,a,b)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"prior-0-direct-tuple",
			r##"pub fn main(_){println!("once");let x=b"abc";(x,)}"##,
			None,
			0,
		),
		(
			"prior-1-literal-tuple",
			r##"pub fn main(_){println!("once");(b"abc",42)}"##,
			None,
			0,
		),
		(
			"prior-2-literal-vec",
			r##"pub fn main(_){println!("once");[b"abc"]}"##,
			None,
			0,
		),
		(
			"prior-3-mutation-alias-set",
			r##"pub fn main(_){println!("once");let a=b"abc";let b=a;b[0]=b'z';(a,b)}"##,
			None,
			0,
		),
		(
			"prior-4-tuple",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;(x,y)}"##,
			None,
			0,
		),
		(
			"prior-5-vector",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;[y]}"##,
			None,
			0,
		),
		(
			"prior-6-option",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;Some(y)}"##,
			None,
			0,
		),
		(
			"prior-7-object",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;#{b:y}}"##,
			None,
			0,
		),
		(
			"prior-8-methods-clone",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let b=a.clone();b.push(b'c');(a,b)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"prior-9-methods-alias",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"ab";let b=a;b.push(b'c');(a,b)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"prior-10-methods-independent",
			r##"use std::bytes::Bytes;pub fn main(_){(b"ab",b"ab")}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"prior-11-mutation-alias-set",
			r##"use std::bytes::Bytes;pub fn main(_){let a=b"abc";let b=a;b[0]=b'z';(a,b)}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"prior-12-observation-nested",
			r##"use std::bytes::Bytes;pub fn main(_){(Some(b"ab"),[b"ab"],#{bytes:b"ab"})}pub fn c16g_reuse(){7}"##,
			None,
			0,
		),
		(
			"prior-13-set",
			r##"pub fn main(_){println!("once");let a=b"abc";let b=a;b[0]=b'z';(a,b)}"##,
			None,
			0,
		),
		(
			"prior-14-beside",
			r##"pub fn main(_){println!("once");let x=[1];(x)[0]={x=[2];9};(b"a",x)}"##,
			None,
			0,
		),
		(
			"mirror-neg-shift",
			r##"pub fn main(_){println!("once");(1234,{let f=||7;f()})}"##,
			None,
			0,
		),
		(
			"mirror-neg-other",
			r##"pub fn main(_){println!("once");let x=1234;(x,||{yield 1;})}"##,
			None,
			0,
		),
		(
			"mirror-neg-async-block",
			r##"pub fn main(_){println!("once");(1234,async {1})}"##,
			None,
			0,
		),
		(
			"more-hash",
			r##"pub fn main(_){let x=b"ab";(std::ops::hash(x)==std::ops::hash(x),x)}"##,
			None,
			0,
		),
		(
			"more-match",
			r##"pub fn main(_){let x=b"a";match x {b"q"=>b"q",_=>x}}"##,
			None,
			0,
		),
		(
			"more-closure",
			r##"pub fn main(_){let x=b"a";let f=move ||x;(f(),)}"##,
			None,
			0,
		),
		(
			"held-call-more",
			r##"pub fn main(_){let x=b"q";let f=||42;(x,f())}"##,
			None,
			0,
		),
		(
			"more-length",
			r##"fn f(){let x=b"abc";x.clone()}pub fn main(_){f().len()}"##,
			None,
			0,
		),
		(
			"more-side",
			r##"fn x(){42}pub fn main(_){(b"a",x)}"##,
			None,
			0,
		),
		(
			"more-other",
			r##"pub fn main(_){(b"a",println!("{:x}",255))}"##,
			None,
			0,
		),
		(
			"mirror-more-other",
			r##"pub fn main(_){(1234,println!("{:x}",255))}"##,
			None,
			0,
		),
		(
			"mirror-more-held",
			r##"pub fn main(_){let x=1234;let f=||42;(x,f())}"##,
			None,
			0,
		),
		(
			"r-int",
			r##"pub fn main(_){let x=1;(9,x,{x=2;3},x)}"##,
			None,
			0,
		),
		(
			"r-vec",
			r##"pub fn main(_){let v=[1];(9,v,{v=[2];3},v)}"##,
			None,
			0,
		),
		(
			"r-int-b",
			r##"pub fn main(_){let x=1;(b"a",x,{x=2;3},x)}"##,
			None,
			0,
		),
		(
			"r-vec-b",
			r##"pub fn main(_){let v=[1];(b"a",v,{v=[2];3},v)}"##,
			None,
			0,
		),
		(
			"r-obj-b",
			r##"pub fn main(_){let v=[1];#{z: {v=[3];0}, a: v, b: b"a"}}"##,
			None,
			0,
		),
		(
			"r-vec2-b",
			r##"pub fn main(_){let v=[1];[b"a", v, {v=[2];3}]}"##,
			None,
			0,
		),
		(
			"grouped-err",
			r##"pub fn main(_){let x=b"a";((Err((x,))))}"##,
			None,
			1,
		),
		(
			"return-err",
			r##"pub fn main(_){return (Err(b"a"));}"##,
			None,
			1,
		),
		(
			"forward-err",
			r##"fn h(){let s="ab";let x=s.into_bytes();(Err((x,)))}pub fn main(_){h()}"##,
			None,
			1,
		),
		(
			"relay-err",
			r##"fn h(){let x=b"a";return ((Err(Ok(x))));}fn g(){h()}pub fn main(_){return g();}"##,
			None,
			1,
		),
		(
			"relay-ok-err",
			r##"fn h(){let x=b"a";return ((Ok(Err(x))));}fn g(){h()}pub fn main(_){return g();}"##,
			None,
			0,
		),
	] {
		check(name, source, refusal, exit);
	}
	for (name, source, refusal, exit) in [
		(
			"call-lit-1-before-return",
			r##"fn f(a){a}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"call-lit-1-after-return",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(a){a}"##,
			None,
			0,
		),
		(
			"call-lit-2-before-return",
			r##"fn f(v){g(v)}fn g(a){a}pub fn main(_){println!("once");f(b"abc")}"##,
			None,
			0,
		),
		(
			"call-lit-2-after-return",
			r##"pub fn main(_){println!("once");f(b"abc")}fn f(v){g(v)}fn g(a){a}"##,
			None,
			0,
		),
		(
			"call-local-1-before-return",
			r##"fn f(a){a}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"call-local-1-after-return",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(a){a}"##,
			None,
			0,
		),
		(
			"call-local-2-before-return",
			r##"fn f(v){g(v)}fn g(a){a}pub fn main(_){println!("once");let x=b"abc";f(x)}"##,
			None,
			0,
		),
		(
			"call-local-2-after-return",
			r##"pub fn main(_){println!("once");let x=b"abc";f(x)}fn f(v){g(v)}fn g(a){a}"##,
			None,
			0,
		),
		(
			"call-share-1-before-return",
			r##"fn f(a){a}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"call-share-1-after-return",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(a){a}"##,
			None,
			0,
		),
		(
			"call-share-2-before-return",
			r##"fn f(v){g(v)}fn g(a){a}pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}"##,
			None,
			0,
		),
		(
			"call-share-2-after-return",
			r##"pub fn main(_){println!("once");let x=b"abc";let y=x;f(y)}fn f(v){g(v)}fn g(a){a}"##,
			None,
			0,
		),
		(
			"probe-some-stmt",
			r##"fn f(a){a.push(98);} pub fn main(_){let x=b"a";f(x);Some(x)}"##,
			None,
			0,
		),
		(
			"probe-pair-stmt",
			r##"fn f(a){a.push(98);} pub fn main(_){let x=b"a";let y=x;f(y);(x,y)}"##,
			None,
			0,
		),
		(
			"probe-err-ret",
			r##"fn f(a){a} pub fn main(_){let x=b"a";f(x);Err(x)}"##,
			None,
			1,
		),
		(
			"probe-user-some",
			r##"fn Some(a){a.len()} pub fn main(_){Some(b"abc")}"##,
			None,
			0,
		),
		(
			"probe-cycle",
			r##"pub fn main(_){let v=[];v.push(v);(v,b"a")}"##,
			None,
			0,
		),
		(
			"stmt-Some-x-False",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";let y=x;f(y);Some(x)}"##,
			None,
			0,
		),
		(
			"stmt-Some-x-True",
			r##"pub fn main(_){let x=b"a";let y=x;f(y);Some(x)}fn f(a){a.push(98);}"##,
			None,
			0,
		),
		(
			"user-Somex",
			r##"mod m{pub fn Some(a){a.len()}}pub fn main(_){let x=b"a";m::Some(x)}"##,
			None,
			0,
		),
		(
			"stmt-Some-b_a_-False",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";let y=x;f(y);Some(b"a")}"##,
			None,
			0,
		),
		(
			"stmt-Some-b_a_-True",
			r##"pub fn main(_){let x=b"a";let y=x;f(y);Some(b"a")}fn f(a){a.push(98);}"##,
			None,
			0,
		),
		(
			"user-Someb_a_",
			r##"mod m{pub fn Some(a){a.len()}}pub fn main(_){let x=b"a";m::Some(b"a")}"##,
			None,
			0,
		),
		(
			"param-Somea",
			r##"fn f(a){Some(a)}pub fn main(_){f(b"a")}"##,
			None,
			0,
		),
		(
			"param-Somea.clone()",
			r##"fn f(a){Some(a.clone())}pub fn main(_){f(b"a")}"##,
			None,
			0,
		),
		(
			"stmt-Ok-x-False",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";let y=x;f(y);Ok(x)}"##,
			None,
			0,
		),
		(
			"stmt-Ok-x-True",
			r##"pub fn main(_){let x=b"a";let y=x;f(y);Ok(x)}fn f(a){a.push(98);}"##,
			None,
			0,
		),
		(
			"user-Okx",
			r##"mod m{pub fn Ok(a){a.len()}}pub fn main(_){let x=b"a";m::Ok(x)}"##,
			None,
			0,
		),
		(
			"stmt-Ok-b_a_-False",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";let y=x;f(y);Ok(b"a")}"##,
			None,
			0,
		),
		(
			"stmt-Ok-b_a_-True",
			r##"pub fn main(_){let x=b"a";let y=x;f(y);Ok(b"a")}fn f(a){a.push(98);}"##,
			None,
			0,
		),
		(
			"user-Okb_a_",
			r##"mod m{pub fn Ok(a){a.len()}}pub fn main(_){let x=b"a";m::Ok(b"a")}"##,
			None,
			0,
		),
		(
			"param-Oka",
			r##"fn f(a){Ok(a)}pub fn main(_){f(b"a")}"##,
			None,
			0,
		),
		(
			"param-Oka.clone()",
			r##"fn f(a){Ok(a.clone())}pub fn main(_){f(b"a")}"##,
			None,
			0,
		),
		(
			"stmt-Err-x-False",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";let y=x;f(y);Err(x)}"##,
			None,
			1,
		),
		(
			"stmt-Err-x-True",
			r##"pub fn main(_){let x=b"a";let y=x;f(y);Err(x)}fn f(a){a.push(98);}"##,
			None,
			1,
		),
		(
			"user-Errx",
			r##"mod m{pub fn Err(a){a.len()}}pub fn main(_){let x=b"a";m::Err(x)}"##,
			None,
			0,
		),
		(
			"stmt-Err-b_a_-False",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";let y=x;f(y);Err(b"a")}"##,
			None,
			1,
		),
		(
			"stmt-Err-b_a_-True",
			r##"pub fn main(_){let x=b"a";let y=x;f(y);Err(b"a")}fn f(a){a.push(98);}"##,
			None,
			1,
		),
		(
			"user-Errb_a_",
			r##"mod m{pub fn Err(a){a.len()}}pub fn main(_){let x=b"a";m::Err(b"a")}"##,
			None,
			0,
		),
		(
			"param-Erra",
			r##"fn f(a){Err(a)}pub fn main(_){f(b"a")}"##,
			None,
			1,
		),
		(
			"param-Erra.clone()",
			r##"fn f(a){Err(a.clone())}pub fn main(_){f(b"a")}"##,
			None,
			1,
		),
		(
			"late-write",
			r##"pub fn main(_){let x=b"a";(x,x.push(98),x.len())}"##,
			None,
			0,
		),
		(
			"long-share",
			r##"pub fn main(_){let x=b"a";x.push(98);let y=x;(x,{y.push(99);()},y)}"##,
			None,
			0,
		),
		(
			"helper-err",
			r##"fn f(){return Err((b"a",));}fn g(){f()}pub fn main(_){g()}"##,
			None,
			1,
		),
		(
			"wrong-stmt",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";f(x);f(x);Some(x)}"##,
			None,
			0,
		),
		(
			"outer-distinct",
			r##"pub fn main(_){let x=b"a";let z=b"b";Err((x,z))}"##,
			None,
			1,
		),
		(
			"outer-again",
			r##"pub fn main(_){let x=b"a";Err((x,x,x))}"##,
			None,
			1,
		),
		(
			"outer-aliases",
			r##"pub fn main(_){let x=b"a";let y=x;y.push(0);Err((x,Some(y),[x]))}"##,
			None,
			1,
		),
		(
			"outer-push",
			r##"pub fn main(_){let x=b"a";let y=x;Err((x,y.clone(),{x.push(98);y.push(99);0},y))}"##,
			None,
			1,
		),
		(
			"outer-capacity",
			r##"pub fn main(_){let x=b"a";let y=x;Err((x,{x.push(97);x.clear();y.push(98);0},y))}"##,
			None,
			1,
		),
		(
			"outer-clear",
			r##"pub fn main(_){let x=b"a";let y=x;Err((y,{x.clear();1},x))}"##,
			None,
			1,
		),
		(
			"outer-set",
			r##"pub fn main(_){let x=b"a";let y=x;Err((x,{y[0]=98;1},y))}"##,
			None,
			1,
		),
		(
			"outer-copy-mutations",
			r##"pub fn main(_){let x=b"a";let y=x;let c=y.clone();let d=c;Err((x,y,c,d,{x.push(98);y.push(99);c.push(100);d.push(101);1}))}"##,
			None,
			1,
		),
		(
			"outer-index-error",
			r##"pub fn main(_){let x=b"a";Err((x,{println!("before");x[8]}))}"##,
			None,
			1,
		),
		(
			"outer-late-error",
			r##"pub fn main(_){let x=b"a";Err((x,{println!("before");1/0}))}"##,
			None,
			1,
		),
		("outer-empty", r##"pub fn main(_){Err((b"",))}"##, None, 1),
		(
			"outer-escapes",
			r##"pub fn main(_){Err((b"\x00\t\n\"\\'\x7f\xff a",))}"##,
			None,
			1,
		),
		(
			"outer-late-write",
			r##"pub fn main(_){let x=b"a";Err((x,x.push(98),x.len()))}"##,
			None,
			1,
		),
		(
			"outer-probe-cycle",
			r##"pub fn main(_){let v=[];v.push(v);Err((v,b"a"))}"##,
			None,
			1,
		),
		("check-bare-empty", r##"pub fn main(_){b""}"##, None, 0),
		(
			"check-forward-empty",
			r##"pub fn main(_){let x=b"";x}"##,
			None,
			0,
		),
		("check-ok-unit", r##"pub fn main(_){Ok(())}"##, None, 0),
		(
			"check-signed",
			r##"pub fn main(_){let x=b"a";match x {b"a"=>42,_=>x}}"##,
			None,
			0,
		),
		(
			"check-unsigned",
			r##"pub fn main(_){let x=b"a";match x {b"a"=>42u64,_=>x}}"##,
			None,
			0,
		),
		(
			"check-negative-beside",
			r##"pub fn main(_){println!("once");let x=[1];(x)[0]={x=[2];9};let t=(b"a",x);t}"##,
			None,
			0,
		),
		(
			"group-Somex",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";f(x);return (Some((x)));}"##,
			None,
			0,
		),
		(
			"deny-Somex",
			r##"fn f(a){a}pub fn main(_){let x=b"a";f(x);Some(x)}"##,
			None,
			0,
		),
		(
			"group-Someb_a_",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";f(x);return (Some((b"a")));}"##,
			None,
			0,
		),
		(
			"deny-Someb_a_",
			r##"fn f(a){a}pub fn main(_){let x=b"a";f(x);Some(b"a")}"##,
			None,
			0,
		),
		(
			"group-Okx",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";f(x);return (Ok((x)));}"##,
			None,
			0,
		),
		(
			"deny-Okx",
			r##"fn f(a){a}pub fn main(_){let x=b"a";f(x);Ok(x)}"##,
			None,
			0,
		),
		(
			"group-Okb_a_",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";f(x);return (Ok((b"a")));}"##,
			None,
			0,
		),
		(
			"deny-Okb_a_",
			r##"fn f(a){a}pub fn main(_){let x=b"a";f(x);Ok(b"a")}"##,
			None,
			0,
		),
		(
			"group-Errx",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";f(x);return (Err((x)));}"##,
			None,
			1,
		),
		(
			"deny-Errx",
			r##"fn f(a){a}pub fn main(_){let x=b"a";f(x);Err(x)}"##,
			None,
			1,
		),
		(
			"group-Errb_a_",
			r##"fn f(a){a.push(98);}pub fn main(_){let x=b"a";f(x);return (Err((b"a")));}"##,
			None,
			1,
		),
		(
			"deny-Errb_a_",
			r##"fn f(a){a}pub fn main(_){let x=b"a";f(x);Err(b"a")}"##,
			None,
			1,
		),
		(
			"pin-17903",
			r##"pub fn main(_){println!("once");let x=[1];(x)[0]={x=[2];9};(b"a",x)}"##,
			None,
			0,
		),
	] {
		check(name, source, refusal, exit);
	}
	// A user method named into_bytes can return an ordinary value.
	for (name, source) in [
		(
			"ub-tup",
			r##"struct S{a} impl S{fn into_bytes(self){7}} pub fn main(_){let s=S{a:1};let x=s.into_bytes();(x,1)}"##,
		),
		(
			"ub-some",
			r##"struct S{a} impl S{fn into_bytes(self){7}} pub fn main(_){let s=S{a:1};let x=s.into_bytes();Some(x)}"##,
		),
		(
			"ub-vec",
			r##"struct S{a} impl S{fn into_bytes(self){self.a}} pub fn main(_){let s=S{a:1};let x=s.into_bytes();[x,x]}"##,
		),
		(
			"ub-alias",
			r##"struct S{a} impl S{fn into_bytes(self){self.a}} pub fn main(_){let s=S{a:1};let x=s.into_bytes();let y=x;Ok(y)}"##,
		),
		(
			"ub-whole",
			r##"struct S{a} impl S{fn into_bytes(self){7}} pub fn main(_){let s=S{a:1};let x=s.into_bytes();x}"##,
		),
		(
			"ub-plain",
			r##"struct S{a} impl S{fn into_bytes(self){7}} pub fn main(_){let s=S{a:1};let x=s.into_bytes();x+1}"##,
		),
		(
			"ub-clone",
			r##"struct S{a} impl S{fn clone(self){7}} pub fn main(_){let s=S{a:1};let x=s.clone();(x,1)}"##,
		),
		(
			"ub-param",
			r##"struct S{a} impl S{fn into_bytes(self){7}} fn f(s){let x=s.into_bytes();(x,1)} pub fn main(_){f(S{a:1})}"##,
		),
		(
			"ub-sibling",
			r##"struct S{a} impl S{fn into_bytes(self){7}} pub fn main(_){let s=S{a:1};let x=s.into_bytes();(x,b"a")}"##,
		),
		(
			"ub-tuple-result",
			r##"struct S{a} impl S{fn into_bytes(self){(self.a,7)}} pub fn main(_){let s=S{a:1};let x=s.into_bytes();(x,1)}"##,
		),
	] {
		check(name, source, None, 0);
	}
	assert_eq!(checked, 742);

	for (name, source, exit) in [
		(
			"m-float",
			r##"pub fn main(_){(b"", 1.5, -0.0, 1e300, 0.1+0.2, 1.0/0.0, 0.0/0.0)}"##,
			0,
		),
		(
			"m-int",
			r##"pub fn main(_){(b"", -1, 9223372036854775807, -9223372036854775807-1, 0)}"##,
			0,
		),
		(
			"m-char",
			r##"pub fn main(_){(b"", 'a', '\n', 'é', '\\', '\'')}"##,
			0,
		),
		(
			"m-str",
			r##"pub fn main(_){(b"", "é\t\"\\x", "", "a\nb")}"##,
			0,
		),
		(
			"m-bool",
			r##"pub fn main(_){(b"", true, false, (), None, Some(()))}"##,
			0,
		),
		(
			"m-empty",
			r##"pub fn main(_){(b"", [], #{}, [[]], Some([]))}"##,
			0,
		),
		(
			"m-keys",
			r##"pub fn main(_){#{"a b": b"", "": 1, "z\"q": 2, "é": 3}}"##,
			0,
		),
		(
			"m-wrap",
			r##"pub fn main(_){[b"", Ok(1), Err(2), Some(Err(())), Ok(Some(b"x"))]}"##,
			0,
		),
		("m-fn", r##"fn f(){1} pub fn main(_){(b"", f)}"##, 0),
		(
			"m-float-ctl",
			r##"pub fn main(_){(1, 1.5, -0.0, 1e300, 0.1+0.2, 1.0/0.0, 0.0/0.0)}"##,
			0,
		),
		("m-char-ctl", r##"pub fn main(_){(1, 'a', '\n', 'é')}"##, 0),
		(
			"m-keys-ctl",
			r##"pub fn main(_){#{"a b": 0, "": 1, "z\"q": 2, "é": 3}}"##,
			0,
		),
		("m-fn-ctl", r##"fn f(){1} pub fn main(_){(1, f)}"##, 0),
		(
			"m-cycle",
			r##"pub fn main(_){let v=[1];v.push(v);(b"a",v)}"##,
			0,
		),
		(
			"m-cycle-ctl",
			r##"pub fn main(_){let v=[1];v.push(v);(2,v)}"##,
			0,
		),
		(
			"m-shared",
			r##"pub fn main(_){let v=[1];(b"a",v,[v,v])}"##,
			0,
		),
		(
			"bytes",
			r##"struct P{a} pub fn main(_){(b"a\x00",1.5,"s",'c',[true],#{k:None},P{a:2},Ok(()))}"##,
			0,
		),
		("whole", r##"pub fn main(_){b"a\x00"}"##, 0),
		("ok-err", r##"pub fn main(_){let x=b"a";Ok(Err((x,)))}"##, 0),
		(
			"depth-byte-64-{",
			r##"pub fn main(_){((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((b"x",),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),)}"##,
			1,
		),
		(
			"depth-byte-64-O",
			r##"pub fn main(_){Ok(((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((b"x",),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),),))}"##,
			1,
		),
	] {
		let root = scratch(&format!("tree-colors-{name}"));
		fs::write(root.join("main.rn"), source).unwrap();
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			for color in ["always", "never"] {
				let invoke = |force: bool, debug: bool, role: &str| {
					let mut flags = Vec::new();
					if color == "always" {
						flags.push("--color=always");
					}
					flags.extend(["--budget", budget]);
					if debug {
						flags.push("--debug-engine");
					}
					run(
						&root,
						&[],
						force,
						native,
						&flags,
						&format!("{mode}-{color}-{role}"),
					)
				};
				let expected = invoke(true, false, "reference");
				assert_eq!(expected.status.code(), Some(exit), "{name}");
				assert_eq!(
					invoke(false, false, "auto"),
					expected,
					"{name} {mode} {color}"
				);
				let selected = invoke(false, true, "debug");
				assert_eq!(selected.status, expected.status);
				assert_eq!(selected.stdout, expected.stdout);
				assert_eq!(
					selected.stderr,
					[
						format!("rnx: engine=execution native-requested={mode}\n").as_bytes(),
						&expected.stderr
					]
					.concat()
				);
			}
		}
		fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
	}
}

#[test]
fn nested_byte_work_preserves_ordered_effect_prefixes() {
	let root = scratch("nested-byte-work");
	fs::write(
		root.join("main.rn"),
		r#"pub fn main(_){println!("once");let x=b"a";let i=0;while i<20{println!("{}",i);x.push(98);i+=1;}(x,x)}"#,
	)
	.unwrap();
	for native in [false, true] {
		let mode = if native { "on" } else { "off" };
		let mut halted = false;
		let mut completed = false;
		for n in [12, 60, 200, 4000] {
			let invoke = |force, work: i32, role: &str| {
				let output = run(
					&root,
					&[],
					force,
					native,
					&["--budget", &work.to_string()],
					&format!("{mode}-{work}-{role}"),
				);
				match output.status.code() {
					Some(0) => assert!(output.stderr.is_empty()),
					Some(1) => assert_eq!(
						output.stderr,
						format!("halted: {work} work units exceeded; --budget N raises it\n")
							.as_bytes()
					),
					_ => panic!("{output:?}"),
				}
				assert!(output.stdout.is_empty() || output.stdout.ends_with(b"\n"));
				output
			};
			let reference = invoke(true, n, "reference");
			let actual = invoke(false, n, "auto");
			let larger = invoke(true, 64 * n, "larger");
			conditional_number_route(&root, native, &n.to_string(), None, &actual);
			assert!(larger.status.success());
			assert_eq!(
				larger.stdout,
				b"once\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n(b\"abbbbbbbbbbbbbbbbbbbb\", b\"abbbbbbbbbbbbbbbbbbbb\")\n"
			);
			assert!(actual.stdout.starts_with(&reference.stdout));
			assert!(larger.stdout.starts_with(&actual.stdout));
			if reference.status.success() {
				assert_eq!(actual, reference);
			}
			if actual.status.success() {
				assert_eq!(actual, larger);
				completed = true;
			} else {
				halted = true;
			}
		}
		assert!(halted && completed);
	}
	fs::write(root.join("RESULT.json"), br#"{"status":"PASS"}"#).unwrap();
}

#[test]
fn untyped_byte_names_preserve_the_file_route_and_effects() {
	for (name, source, route, success) in [
		(
			"script-first",
			"struct A {} impl A {fn first(self){7}} struct B {} impl B {fn first(self){8}} fn f(x){x.first()} pub fn main(_) { (f(A {}),f(B {})) }",
			"execution ",
			true,
		),
		(
			"typed-first",
			"fn f(x){x.first::<i64>()} pub fn main(_) { f(1) }",
			"execution ",
			false,
		),
		(
			"first-effects",
			r#"fn f(x) { x.first({println!("effect");1},{println!("second");1}) } pub fn main(_) { f(1) }"#,
			"execution ",
			false,
		),
		(
			"empty-effects",
			r#"fn f(x) { x.is_empty({println!("effect");1},{println!("second");1}) } pub fn main(_) { f(1) }"#,
			"execution ",
			false,
		),
		(
			"byte-receiver",
			r#"fn f(x){x.first()} pub fn main(_){let x=b"a"; f(x)}"#,
			"execution ",
			true,
		),
	] {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(&root, &[], &format!("rnx: engine={route}"), success);
	}
}

#[test]
fn byte_values_flow_through_captures_and_collections() {
	for (name, source, success) in [
		(
			"byte-capture",
			r#"pub fn main(_){let x=b"\x00\xff";let f=|| x;let y=f();y.push(65);(x,[y])}"#,
			true,
		),
		(
			"byte-callback",
			r#"fn apply(f,x){f(x)} pub fn main(_){let x=b""; apply(|y| [y,y],x)}"#,
			true,
		),
		(
			"byte-field",
			r#"pub fn main(_){let o=#{a:b"ab"};o.a[1]}"#,
			true,
		),
		(
			"byte-moved",
			r#"pub fn main(_){let x=b"xy";let y=x;drop(y);println!("before");x.len()}"#,
			false,
		),
		(
			"byte-key",
			r#"pub fn main(_){let x=b"a";println!("before");[1,2][x]}"#,
			false,
		),
	] {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(&root, &[], "rnx: engine=execution ", success);
	}
	for (name, source) in [
		(
			"key-object-1-r",
			r#"pub fn main(_) { let x=#{a:1}; let k="a"; drop(x); drop(k); x[k] }"#,
		),
		(
			"key-object-1-w",
			r#"pub fn main(_) { let x=#{a:1}; let k="a"; drop(x); drop(k); x[k]=1; }"#,
		),
		(
			"key-object-0-r",
			r#"pub fn main(_) { let x=#{a:1}; let k="a"; drop(k); x[k] }"#,
		),
		(
			"key-object-0-w",
			r#"pub fn main(_) { let x=#{a:1}; let k="a"; drop(k); x[k]=1; }"#,
		),
		(
			"key-vec-1-r",
			r#"pub fn main(_) { let x=[1]; let k="a"; drop(x); drop(k); x[k] }"#,
		),
		(
			"key-vec-1-w",
			r#"pub fn main(_) { let x=[1]; let k="a"; drop(x); drop(k); x[k]=1; }"#,
		),
		(
			"key-string-1-w",
			r#"pub fn main(_) { let x="s"; let k="a"; drop(x); drop(k); x[k]=1; }"#,
		),
		(
			"key-number-0-r",
			r#"pub fn main(_) { let x=1; let k="a"; drop(k); x[k] }"#,
		),
		(
			"key-number-0-w",
			r#"pub fn main(_) { let x=1; let k="a"; drop(k); x[k]=1; }"#,
		),
		(
			"key-struct-0-w",
			r#"struct S {a} pub fn main(_) { let x=S{a:1}; let k="a"; drop(k); x[k]=1; }"#,
		),
		(
			"key-struct-1-w",
			r#"struct S {a} pub fn main(_) { let x=S{a:1}; let k="a"; drop(x); drop(k); x[k]=1; }"#,
		),
		(
			"vec-receiver",
			r#"pub fn main(_) {let x=[1];let k="a";drop(x);x[k]=1;}"#,
		),
		(
			"vec-key",
			r#"pub fn main(_) {let x=[1];let k="a";drop(k);x[k]=1;}"#,
		),
		(
			"bytes-receiver",
			r#"pub fn main(_) {let x=b"abc";let k="a";drop(x);x[k]=1;}"#,
		),
		(
			"bytes-key",
			r#"pub fn main(_) {let x=b"abc";let k="a";drop(k);x[k]=1;}"#,
		),
		(
			"bytes-both",
			r#"pub fn main(_) {let x=b"abc";let k="a";drop(k);drop(x);x[k]=1;}"#,
		),
		(
			"tuple-receiver",
			r#"pub fn main(_) {let x=(1,2);let k="a";drop(x);x[k]=1;}"#,
		),
		(
			"tuple-key",
			r#"pub fn main(_) {let x=(1,2);let k="a";drop(k);x[k]=1;}"#,
		),
		(
			"tuple-both",
			r#"pub fn main(_) {let x=(1,2);let k="a";drop(k);drop(x);x[k]=1;}"#,
		),
		(
			"vec-index-9",
			r#"pub fn main(_) {let x=[1];let k=9;x[k]=1;}"#,
		),
		(
			"vec-index-true",
			r#"pub fn main(_) {let x=[1];let k=true;x[k]=1;}"#,
		),
		(
			"vec-index-string",
			r#"pub fn main(_) {let x=[1];let k="ok";x[k]=1;}"#,
		),
	] {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(&root, &[], "rnx: engine=execution ", false);
		for mode in ["off", "on"] {
			let error = fs::read_to_string(root.join(format!("{mode}-auto.stderr"))).unwrap();
			let expected = match name {
				"vec-receiver" | "bytes-receiver" => "Cannot write the value: it has been moved",
				"tuple-receiver" => {
					"The index set operation `std::tuple::Tuple[std::string::String] = std::i64` is not supported"
				}
				"vec-index-9" => "Index out of bounds, the length is `1` but the index is `9`",
				"vec-index-true" => "Expected number type, but found `std::bool`",
				"vec-index-string" => "Expected number type, but found `std::string::String`",
				_ => "Cannot read the value: it has been moved",
			};
			assert!(error.contains(expected), "{name} {error}");
		}
	}
}

#[test]
fn file_and_process_byte_results_use_the_execution_engine() {
	for (case, source) in [
		(
			"binary-file",
			r#"pub fn main(_){let read=fs::read_bytes;let x=read("input")?;let y=x;y[0]=42;(x,y.len())}"#,
		),
		(
			"binary-process",
			r#"pub fn main(_){let r=process::run_bytes("/bin/cat",["input"],#{})?;(r.stdout,r.stderr,r.code)}"#,
		),
	] {
		let root = scratch(case);
		fs::write(root.join("input"), [0, 255, 128, 97]).unwrap();
		fs::write(root.join("main.rn"), source).unwrap();
		verify(&root, &[], "rnx: engine=execution ");
	}
}

#[test]
fn file_close_drains_iterators_in_cycles() {
	for (name, source, success) in [
		(
			"vector-cycle",
			r#"pub fn main(_a) {
let inner=[]; let i=[inner,9].iter(); inner.push(i); println!("x");
}"#,
			true,
		),
		(
			"tuple-cycle",
			r#"pub fn main(_a) {
let inner=[]; let i=(inner,9).iter(); inner.push(i); println!("x");
}"#,
			true,
		),
		(
			"object-cycle",
			r#"pub fn main(_a) {
let inner=[]; let i=#{a:inner}.iter(); inner.push(i); println!("x");
}"#,
			true,
		),
		(
			"split-held",
			r#"pub fn main(_a) {
let s="a,b"; let l=[]; let p=s.split(","); l.push(p); l.push(l); println!("x");
}"#,
			true,
		),
		(
			"chars-held",
			r#"pub fn main(_a) {
let l=[]; let i="abc".chars(); l.push(i); l.push(l); println!("x");
}"#,
			true,
		),
		(
			"crossed-iterators",
			r#"
pub fn main(_) { let a=[];let b=[];let i=[a].iter();let j=(b,1).iter();a.push(j);b.push(i);println!("ok"); }"#,
			true,
		),
		(
			"returned-iterator",
			r#"
pub fn main(_) { let l=[];let i=[l].iter();l.push(i);i }"#,
			true,
		),
		(
			"sort-error",
			r#"pub fn main(_) { let h=[]; let i=[h].iter(); h.push(i); let v=[3,1]; v.sort_by(|a,b| panic!("sort stopped")); }"#,
			false,
		),
		(
			"range-control",
			r#"pub fn main(_a) {
let l=[]; let i=(0..3).iter(); l.push(i); l.push(l); println!("x");
}"#,
			true,
		),
	] {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(&root, &[], "rnx: engine=execution ", success);
	}
}

#[test]
fn iterator_type_values_match_the_file_oracle() {
	for (name, source) in [
		(
			"iterator-type-identities",
			r#"pub fn main(_) {
				let v=std::any::Type::of_val([1,2].iter());
				let t=std::any::Type::of_val((1,2).iter());
				let o=std::any::Type::of_val(#{a:1}.iter());
				let i=std::any::Type::of_val((0..=2u64).iter());
				let u=std::any::Type::of_val((0u64..=2).iter());
				println!("{} {} {} {}", v==t, v==o, i==u, t is std::any::Type);
				println!("{:?}", [v].cmp([o]));
				let list=[v,o,i,u]; list.sort(); println!("{:?}", list);
			}"#,
		),
		(
			"iterator-type-after-capture",
			r#"pub fn main(_) {
				let a=#{a:1}.iter(); let b=a; let f=move || a;
				println!("{}", std::any::type_name_of_val(b));
				println!("{:?}", std::any::Type::of_val(b));
			}"#,
		),
		(
			"iterator-type-after-exhaustion",
			r#"pub fn main(_) {
				let s="a"; let a=s.split(","); a.next(); a.next(); drop(s);
				println!("[{:>30}]", std::any::Type::of_val(a));
			}"#,
		),
		(
			"iterator-type-kept-after-drop",
			r#"pub fn main(_) {
				let a=Some(1).iter(); let t=std::any::Type::of_val(a); drop(a);
				println!("{:?}", #{type_value:t}); println!("{}", std::any::type_name_of_val(t));
			}"#,
		),
	] {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		verify(&root, &[], "rnx: engine=execution ");
	}
}

#[test]
fn shared_methods_match_the_file_oracle() {
	for (name, source, success) in [
		(
			"shared-every-receiver",
			r#"fn empty(x) { x.clear(); x }
			fn first(x) { x.remove(0) }
			fn last(x) { x.pop() }
			pub fn main(_) {
				let v=[1, "a", [2]]; let b=b"abc"; let o=#{a: 1, b: v}; let s=String::from("h\u{e9}");
				v.insert(1, 9); b.insert(3, 255); println!("{:?} {:?} {:?}", v, b, o.insert("c", b));
				println!("{:?} {:?} {:?} {:?}", first(v), first(b), last(v), last(b));
				println!("{:?} {:?} {:?}", o.remove("a"), o.remove("z"), o.len());
				b.reserve(9); s.reserve(9); println!("{} {}", b.capacity()>=b.len()+9, s);
				println!("{:?} {:?} {:?} {:?}", empty(v), empty(b), empty(o), empty(s));
				println!("{:?} {:?}", last(v), last(b));
			}"#,
			true,
		),
		(
			"shared-paths-and-values",
			r#"pub fn main(_) {
				let v=[3, 4]; let o=#{k: 1}; let s=String::from("ab");
				Vec::insert(v, 0, 2); Object::insert(o, "l", 2);
				let pop=Vec::pop; println!("{:?} {:?}", pop(v), v);
				let clear=Object::clear; clear(o); let reserve=String::reserve; reserve(s, 3); String::clear(s);
				println!("{:?} {:?} {:?} {:?}", Vec::remove(v, 0), Object::remove(o, "l"), o, s);
			}"#,
			true,
		),
		(
			"shared-alias-and-loop",
			r#"struct S; impl S { fn pop(self) { 7 } }
			pub fn main(_) {
				let v=[]; let w=v; for i in 0..40 { v.insert(0, i); }
				let n=0; while let Some(x)=w.pop() { n=n*3%1009+x; }
				let f=|x| x.pop(); println!("{} {} {:?} {:?}", n, v.len(), f(S), f(w));
			}"#,
			true,
		),
		(
			"shared-in-a-sort-of-another",
			r#"pub fn main(_) {
				let v=[3, 1, 2]; let w=[5, 6]; let o=#{a: 1};
				v.sort_by(|a, b| { w.clear(); w.insert(0, a); o.insert("b", w.pop()); a.cmp(b) });
				println!("{:?} {:?} {}", v, w, o.len());
			}"#,
			true,
		),
		(
			"shared-pop-in-its-own-sort",
			r#"pub fn main(_) { let v=[3, 1, 2]; println!("once"); v.sort_by(|a, b| { v.pop(); a.cmp(b) }) }"#,
			false,
		),
		(
			"shared-clear-in-its-own-sort",
			r#"fn f(x) { x.clear() } pub fn main(_) { let v=[3, 1, 2]; println!("once"); v.sort_by(|a, b| { f(v); a.cmp(b) }) }"#,
			false,
		),
		(
			"shared-insert-out-of-range",
			r#"pub fn main(_) { println!("once"); let v=[1]; v.insert(3, 0) }"#,
			false,
		),
		(
			"shared-remove-out-of-range",
			r#"fn f(x) { x.remove(5) } pub fn main(_) { println!("once"); f(b"ab") }"#,
			false,
		),
		(
			"shared-insert-no-byte",
			r#"pub fn main(_) { println!("once"); let b=b"ab"; b.insert(0, 256) }"#,
			false,
		),
		(
			"shared-reserve-too-much",
			r#"pub fn main(_) { println!("once"); "ab".reserve(9223372036854775807) }"#,
			false,
		),
		(
			"shared-reserve-unallocatable",
			r#"pub fn main(_) { println!("once"); "ab".reserve(9223372036854775800) }"#,
			false,
		),
		(
			"shared-reserve-exact-unallocatable",
			r#"pub fn main(_) { println!("once"); "ab".reserve_exact(9223372036854775800) }"#,
			false,
		),
		(
			"shared-with-capacity-unallocatable",
			r#"pub fn main(_) { println!("once"); String::with_capacity(9223372036854775807) }"#,
			false,
		),
		(
			"shared-missing",
			r#"fn f(x) { x.pop() } pub fn main(_) { println!("{:?}", f([1])); f(5) }"#,
			false,
		),
	] {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(&root, &[], "rnx: engine=execution ", success);
	}
}

#[test]
fn extend_matches_the_file_oracle() {
	for (name, source, success) in [
		(
			"extend-values",
			r#"struct T { n } impl T { fn extend(self, x) { (self.n, x) } }
			fn add(x, y) { x.extend(y); x }
			pub fn main(_) {
				let v=[1]; let w=v; let i=[7, 8, 9].iter(); i.next();
				for x in [[2, "a"], 0..2, 'a'..='c', (3, [4]), #{k: 5}, Some(6), None, i, "xy".chars(), []] { v.extend(x); }
				println!("{:?} {:?} {}", w, i.next(), v.len());
				println!("{:?} {:?}", add([], w).len(), add(T { n: 1 }, 2));
				println!("{:?} {:?}", add(b"ab", b"cd"), add(b"", b""));
				let b=b"x"; for n in 0..12 { b.extend(b.clone()); } println!("{} {}", b.len(), b[4095]);
				v.extend(v.clone()); let o=#{a: v}; o.a.extend([0]); println!("{} {}", v.len(), v[v.len()-1]);
			}"#,
			true,
		),
		(
			"extend-chains",
			r#"pub fn main(_) {
				let v=[]; let w=[1, 2, 3, 4]; let s="abc".chars(); s.next();
				v.extend(w.iter().map(|x| x*2).filter(|x| x>2)); v.extend(w.iter().rev().take(2).enumerate());
				v.extend(w.iter().chain([5]).skip(3)); v.extend(s.skip(1)); println!("{:?}", v);
				v.clear(); v.extend((0..3).iter().flat_map(|n| { let r=[]; r.extend((0..n).iter().map(|x| x+n)); r }));
				Vec::extend(v, w.iter().filter_map(|x| if x%2==0 { Some([x]) } else { None }));
				let f=Vec::extend; f(v, w); println!("{:?} {:?}", v, f(v, ()));
				v.extend([0].iter().map(|x| { v=[9]; x })); println!("{:?}", v);
			}"#,
			true,
		),
		(
			"extend-in-a-sort",
			r#"pub fn main(_) {
				let v=[3, 1, 2]; let w=[];
				v.sort_by(|a, b| { w.extend([a, b].iter().map(|x| x)); a.cmp(b) });
				println!("{:?} {}", v, w.len()>4);
			}"#,
			true,
		),
		(
			"extend-by-its-sorted-receiver",
			r#"pub fn main(_) { let v=[3, 1, 2]; let w=[]; println!("once"); v.sort_by(|a, b| { w.extend(v); a.cmp(b) }) }"#,
			false,
		),
		(
			"extend-by-itself",
			r#"fn f(x) { x.extend(x) } pub fn main(_) { println!("once"); f([1]) }"#,
			false,
		),
		(
			"extend-by-its-own-chain",
			r#"pub fn main(_) { println!("once"); let v=[]; v.extend(v.iter().map(|x| x)) }"#,
			false,
		),
		(
			"extend-read-in-its-chain",
			r#"pub fn main(_) { println!("once"); let v=[1]; v.extend([1, 2].iter().map(|x| { println!("{}", x); v.len() })) }"#,
			false,
		),
		(
			"extend-by-no-iterator",
			r#"pub fn main(_) { println!("once"); let v=[1]; v.extend("ab") }"#,
			false,
		),
		(
			"extend-bytes-by-a-vector",
			r#"fn f(x, y) { x.extend(y) } pub fn main(_) { f([1], [2]); f(b"a", b"b"); println!("once"); f(b"ab", [1]) }"#,
			false,
		),
		(
			"extend-bytes-by-a-chain",
			r#"pub fn main(_) { println!("once"); b"ab".clone().extend([1].iter().map(|x| { println!("drawn"); x })) }"#,
			false,
		),
		(
			"extend-missing",
			r#"pub fn main(_) { println!("once"); 5.extend([1].iter().map(|x| { println!("drawn"); x })) }"#,
			false,
		),
		(
			"extend-count",
			r#"pub fn main(_) { println!("once"); [1].extend([1].iter().map(|x| { println!("drawn"); x }), 2) }"#,
			false,
		),
		(
			"extend-bad-chain",
			r#"pub fn main(_) { println!("once"); 5.extend([1].iter().skip(-1)) }"#,
			false,
		),
		(
			"for-moved-string",
			r#"pub fn main(_) { println!("once"); let s=String::from("a"); drop(s); for x in s { println!("{}", x); } }"#,
			false,
		),
	] {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(&root, &[], "rnx: engine=execution ", success);
	}
}

#[test]
fn capacity_matches_the_file_oracle() {
	for (name, source, success) in [
		(
			"capacity-values",
			r#"struct T { n } impl T { fn capacity(self) { self.n } }
			fn c(x) { x.capacity() }
			pub fn main(_) {
				for n in [0, 1, 3, 5, 9, 1500] {
					let v=[]; for i in 0..n { v.push(i); }
					let w=v.clone(); w.push(0); let x=Vec::with_capacity(3); x.extend(v);
					let y=[7]; y.resize(n, 0); let z=[7]; z.resize(n, "a"); let i=[1, 2]; i.insert(1, 0);
					println!("{} {} {} {} {} {} {}", c(v), v.clone().capacity(), c(w), c(x), c(y), c(z), c(i));
					v.pop(); println!("{} {}", v.capacity(), c(v[0..v.len()/2])); v.clear(); println!("{}", c(v));
				}
				println!("{} {} {} {}", c([]), c([1]), c([1, 2, 3, 4, 5]), c([[1], [2, 3]][1]));
				let s=String::with_capacity(3); s.push_str("abcd"); let b=b"x"; for n in 0..9 { b.push(n); } let r="ab".clone(); r.reserve(1);
				println!("{} {} {} {} {}", c("abc"), c(s), c(b), c(r), c(s.into_bytes()));
				let o=#{v: [1, 2]}; o.v.push(3); println!("{} {} {}", o.v.capacity(), c(Some([1]).unwrap()), c(T { n: "own" }));
			}"#,
			true,
		),
		(
			"capacity-chains",
			r#"pub fn main(_) {
				for n in [0, 1, 3, 1000, 1024, 1025, 5000] {
					let r=[]; for i in 0..n { r.push(i); }
					let a=(0..n).iter().collect::<Vec>(); let b=r.iter().map(|x| [x]).collect::<Vec>(); let c=r.iter().rev().enumerate().collect::<Vec>();
					let d=r.iter().filter(|x| x%2==0).collect::<Vec>(); let e=(0..n).iter().take(600).collect::<Vec>(); let f=r.iter().skip(2).collect::<Vec>();
					let g=r.iter().chain(0..600).collect::<Vec>(); let h=r.iter().filter(|x| x<2).chain(0..5).collect::<Vec>();
					println!("{} {} {} {} {} {} {} {}", a.capacity(), b.capacity(), c.capacity(), d.capacity(), e.capacity(), f.capacity(), g.capacity(), h.capacity());
				}
				let a="abcdef".chars().collect::<Vec>(); let b="a,b".split(",").collect::<Vec>(); let c=(0..).iter().take(7).collect::<Vec>();
				let d=(0..9).iter().map(|x| "a").collect::<String>(); let e=[1, 2, 3].iter().flat_map(|x| [x, x]).collect::<Vec>();
				println!("{} {} {} {} {}", a.capacity(), b.capacity(), c.capacity(), d.capacity(), e.capacity());
			}"#,
			true,
		),
		(
			"capacity-path",
			r#"fn call(f, x) { f(x) }
			pub fn main(_) { let v=[1, 2]; let f=Vec::capacity; println!("{} {} {}", Vec::capacity(v), f([1, 2, 3, 4, 5]), call(Vec::capacity, v)); f("abc") }"#,
			false,
		),
		(
			"capacity-in-a-sort",
			r#"pub fn main(_) { println!("once"); let v=[3, 1, 2]; let i=v.iter(); i.next(); println!("{}", v.capacity()); let w=[3, 1, 2]; w.sort_by(|a, b| { w.capacity(); a.cmp(b) }) }"#,
			false,
		),
		(
			"capacity-moved",
			r#"pub fn main(_) { println!("once"); let v=[1]; drop(v); v.capacity() }"#,
			false,
		),
		(
			"capacity-missing",
			r#"fn c(x) { x.capacity() } pub fn main(_) { println!("once"); c(5) }"#,
			false,
		),
		(
			"capacity-count",
			r#"pub fn main(_) { println!("once"); [1].capacity({ println!("drawn"); 2 }) }"#,
			false,
		),
		(
			"capacity-overflow",
			r#"pub fn main(_) { println!("once"); println!("{}", Vec::with_capacity(100000).capacity()); Vec::with_capacity(9223372036854775807) }"#,
			false,
		),
	] {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(&root, &[], "rnx: engine=execution ", success);
	}
}

#[test]
fn byte_conversions_match_the_file_oracle() {
	for (name, source, success) in [
		(
			"byte-conversions-round-trip",
			r#"fn bytes(s) { s.as_bytes() }
			pub fn main(_) {
				let make=std::bytes::Bytes::from_vec; let read=String::from_utf8;
				for s in ["", "a\0b", "h\u{e9}\u{20ac}\u{1f600}"] {
					let b=bytes(s); b.push(33); println!("{:?} {:?} {}", b, read(b), s);
				}
				println!("{:?} {:?}", make([104u8, 105, 255]), read(make([104, 105])));
				let t="owned"; let u=t; println!("{:?} {}", t.into_bytes(), is_readable(u));
				let b=Bytes::with_capacity(9); println!("{} {}", b.capacity(), b.len());
			}"#,
			true,
		),
		(
			"byte-conversions-invalid-text",
			r#"pub fn main(_) {
				for b in [b"\x80", b"\xe2\x82", b"\xc0\xaf", b"\xed\xa0\x80", b"\xf4\x90\x80\x80"] {
					let e=match String::from_utf8(b) { Err(e) => e, _ => "text" };
					let other=e; let f=move || is_readable(e);
					println!("{} {}", std::any::type_name_of_val(other), std::any::Type::of_val(other));
					println!("{} {}", is_readable(other), f());
				}
			}"#,
			true,
		),
		(
			"byte-conversions-returned-error",
			r#"pub fn main(_) { String::from_utf8(b"\xff")? }"#,
			false,
		),
		(
			"byte-conversions-bad-element",
			r#"pub fn main(_) { println!("once"); let v=[1, 256, "a"]; Bytes::from_vec(v) }"#,
			false,
		),
		(
			"byte-conversions-bad-capacity",
			r#"pub fn main(_) { println!("once"); Bytes::with_capacity(-1) }"#,
			false,
		),
		(
			"byte-conversions-wrong-type",
			r#"pub fn main(_) { println!("once"); "ab".from_utf8() }"#,
			false,
		),
	] {
		let root = scratch(name);
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(&root, &[], "rnx: engine=execution ", success);
	}
}

#[test]
fn number_formats_match_the_file_oracle() {
	use std::fmt::Write;
	let mut source = String::from("pub fn main(_) {\n");
	// A `u64` has no pointer format.
	for (values, kinds) in [
		(
			"0, 1, -1, 255, i64::MIN, i64::MAX",
			&["x", "X", "b", "p"][..],
		),
		("5u64, u64::MAX", &["x", "X", "b"]),
	] {
		writeln!(source, "for v in [{values}] {{").unwrap();
		for kind in kinds {
			for spec in [
				"", "#", "+", "08", "#010", "+#012", "12", "<12", "^12", ">12", "*^#12", "-<9",
				".3", "70",
			] {
				writeln!(source, "println!(\"[{{:{spec}{kind}}}]\", v);").unwrap();
			}
		}
		source.push_str("}\n");
	}
	source.push('}');
	let root = scratch("number-formats");
	fs::write(root.join("main.rn"), source).unwrap();
	verify(&root, &[], "rnx: engine=execution ");
}

/// The engine names the type and the format, and the place of the value.
#[test]
fn a_number_format_of_another_type_names_both() {
	for (value, name) in [
		("1.5", "std::f64"),
		("true", "std::bool"),
		("\"s\"", "std::string::String"),
		("[1]", "std::vec::Vec"),
		("None", "std::option::Option"),
	] {
		let root = scratch(&format!("number-format-{}", name.replace("::", "-")));
		let source = format!("pub fn main(_) {{ let v = {value}; println!(\"{{:#x}}\", v); }}");
		fs::write(root.join("main.rn"), &source).unwrap();
		let output = run(&root, &[], false, true, &[], "auto");
		let errors = String::from_utf8_lossy(&output.stderr);
		assert_eq!(output.status.code(), Some(1), "{name}: {errors}");
		let message = format!("`{name}` cannot be formatted with `{{:x}}`");
		assert!(errors.contains(&message), "{name}: {errors}");
	}
}

#[test]
fn matched_expressions_and_names_match_the_file_oracle() {
	let prelude = r#"
		struct P { x }
		impl P { fn get(self) { println!("get"); Ok(Some(self.x)) } }
		const K = 5;
		fn ok(x) { println!("ok"); Ok(Some(x)) }
		fn err(x) { println!("err"); Err(x) }
		async fn later(x) { println!("later"); Ok(Some(x)) }
	"#;
	for (name, body) in [
		(
			"match-try",
			"match ok(7)? { Some(x) if x > 6 => x, _ => 1 }",
		),
		("match-try-error", "match err(7)? { Some(x) => x, _ => 1 }"),
		(
			"match-method-try",
			"match (P { x: 3 }).get()? { Some(3) => 30, _ => 1 }",
		),
		(
			"match-await-try",
			"match later(4).await? { Some(x) => x, _ => 1 }",
		),
		("match-constant", "match K { 5 => 50, _ => 1 }"),
		(
			"match-return",
			"match { if K == 5 { return 98; } Some(1) } { Some(x) => x, _ => 1 }",
		),
		(
			"if-let-try",
			"if let Some(x) = ok([1])? { x.push(2); x } else { [] }",
		),
		(
			"while-let-try",
			"let n = 0; while let Some(x) = ok(n)? { n += 1; if x == 3 { break; } } n",
		),
		("names-in-a-tuple", "let (x, x) = (1, 2); x"),
		(
			"names-in-a-list",
			"let [a, [a, b], b] = [1, [2, 3], 4]; (a, b)",
		),
		("names-in-an-object", "let #{a, b: a} = #{a: 1, b: 2}; a"),
		(
			"names-in-a-guard",
			"match [3, 4] { [a, a] if a == 3 => 0, [a, a] if a == 4 => a, _ => 1 }",
		),
		(
			"names-in-a-loop",
			"let n = 0; for (i, i) in [(1, 2), (3, 4)] { n += i; } n",
		),
		("names-in-a-closure", "let f = |(x, x)| x; f((5, 6))"),
		("names-too-few", "let (x, x) = (1,); x"),
	] {
		let root = scratch(name);
		let source = format!(
			"{prelude} async fn body() {{ {body} }}\n\
			 pub async fn main(_) {{ let r = body().await; println!(\"{{:?}}\", r); }}"
		);
		fs::write(root.join("main.rn"), source).unwrap();
		verify_outcome(
			&root,
			&[],
			"rnx: engine=execution ",
			name != "names-too-few",
		);
	}
}

#[test]
fn range_types_and_source_macros_match_the_file_oracle() {
	let mut source = String::from("fn show(x) { print!(\".\"); x }\npub fn main(_) {\n");
	source.push_str("for v in [1, 0..2, 0..=2, 0.., ..2, ..=2, .., (0..2).iter()] {\n");
	for name in [
		"ops::Range",
		"ops::RangeFrom",
		"ops::RangeFull",
		"ops::RangeInclusive",
		"ops::RangeTo",
		"ops::RangeToInclusive",
		"fmt::Formatter",
	] {
		source.push_str(&format!(
			"println!(\"{{}} {{}}\", show(v) is std::{name}, show(v) is not std::{name});\n"
		));
	}
	source.push_str(
		r#"}
		println!("{} {} {}", file!(), line!(), stringify!(foo("x", 1.5)[a] + b));
		println!("{} {}", line!() is u64, stringify!().len());
		match line!() { 2 => println!("two"), n => println!("{}", n) }
		}"#,
	);
	let root = scratch("range-types-and-macros");
	fs::write(root.join("main.rn"), source).unwrap();
	verify(&root, &[], "rnx: engine=execution ");
}
