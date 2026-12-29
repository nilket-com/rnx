#[path = "support/legacy_file_oracle.rs"]
mod file_oracle;

use std::{
	path::Path,
	process::{Command, Output},
};

#[path = "harness/scratch.rs"]
mod scratch;
use scratch::Scratch;

fn run(source: &Path, legacy: bool, native: &str) -> Output {
	let binary = if legacy {
		file_oracle::fixture(
			"stock",
			env!("CARGO_MANIFEST_DIR"),
			env!("CARGO_BIN_EXE_rnx"),
		)
	} else {
		Path::new(env!("CARGO_BIN_EXE_rnx"))
	};
	let mut command = Command::new(binary);
	command.args(["run", native]);
	if !legacy {
		command.arg("--debug-engine");
	}
	command.arg(source).output().unwrap()
}

#[test]
fn string_parse_matches_stock_in_file_runs() {
	let source = Scratch::temp_file("numeric-parse", "parse.rn");
	for body in [
		r#"
		let integer = "+42";
		let good = integer.parse::<i64>();
		println!("{} {}", good.is_ok(), good.unwrap());
		println!("{:?} {:?} {:?} {:?} {:?}", " 42 ".parse::<i64>(), "9223372036854775808".parse::<i64>(), "-9223372036854775809".parse::<i64>(), "".parse::<i64>(), "bad".parse::<i64>());
		println!("{}", "-42".parse::<i64>().unwrap());
		if let Err(error) = "x".parse::<i64>() { println!("{} {:?}", error, error); }
		let good = "-2.5e1".parse::<f64>();
		println!("{} {}", good.is_ok(), good.unwrap());
		println!("{:?} {:?} {:?} {:?}", " 2.5 ".parse::<f64>(), "+1e9999".parse::<f64>(), "".parse::<f64>(), "bad".parse::<f64>());
		let bad = "x".parse::<f64>();
		println!("{}", bad.is_err());
		match bad { Ok(_) => panic!("malformed float accepted"), Err(error) => println!("{} {:?}", error, error) };
		Ok(())
		"#,
		r#"println!("entered"); let number = "z".parse::<i64>()?; Ok(number)"#,
		r#"println!("entered"); let number = "z".parse::<f64>()?; Ok(number)"#,
		r#"println!("entered"); "z".parse::<i64>().unwrap()"#,
		r#"println!("entered"); "z".parse::<f64>().unwrap()"#,
		r#"let a = "12\t-2.5".split("\t").collect::<Vec>(); println!("{} {}", a[0].parse::<i64>()?, a[1].parse::<f64>()?); Ok(())"#,
	] {
		std::fs::write(&*source, format!("pub fn main(_) {{ {body} }}")).unwrap();
		for native in ["--native=on", "--native=off"] {
			let stock = run(&source, true, native);
			let candidate = run(&source, false, native);
			assert_eq!(
				stock.status.code(),
				Some(i32::from(body.contains("entered")))
			);
			let route = format!("rnx: engine=execution native-requested={}\n", &native[9..]);
			let diagnostics = candidate
				.stderr
				.strip_prefix(route.as_bytes())
				.unwrap_or_else(|| {
					panic!(
						"candidate did not enter execution: {}",
						String::from_utf8_lossy(&candidate.stderr)
					)
				});
			assert_eq!(
				(candidate.status.code(), &candidate.stdout, diagnostics),
				(stock.status.code(), &stock.stdout, stock.stderr.as_slice()),
				"{body}\nstock={}\nexecution={}",
				String::from_utf8_lossy(&stock.stderr),
				String::from_utf8_lossy(&candidate.stderr),
			);
		}
	}
}

#[test]
fn other_string_parse_targets_are_missing_methods() {
	let source = Scratch::temp_file("other-parse-target", "parse.rn");
	for call in [r#""1".parse::<u64>()"#, r#""1".parse()"#] {
		std::fs::write(
			&*source,
			format!("pub fn main(_) {{ println!(\"entered\"); {call} }}"),
		)
		.unwrap();
		for native in ["--native=on", "--native=off"] {
			let reference = run(&source, true, native);
			let candidate = run(&source, false, native);
			let diagnostics = candidate
				.stderr
				.strip_prefix(
					format!("rnx: engine=execution native-requested={}\n", &native[9..]).as_bytes(),
				)
				.unwrap_or_else(|| {
					panic!(
						"candidate did not enter execution: {}",
						String::from_utf8_lossy(&candidate.stderr)
					)
				});
			assert_eq!(
				reference
					.stdout
					.split(|&byte| byte == b'\n')
					.filter(|line| *line == b"entered")
					.count(),
				1,
			);
			assert_eq!(candidate.stdout, reference.stdout);
			assert_eq!(candidate.status.code(), reference.status.code());
			assert_eq!(diagnostics, reference.stderr);
		}
	}
}

#[test]
fn comparisons_report_the_parse_error_at_the_failing_element() {
	let source = Scratch::temp_file("numeric-parse-compare", "compare.rn");
	for target in ["i64", "f64"] {
		for operation in [
			"[error] == [error]",
			"[1].cmp([error])",
			"(error,) <= (error,)",
			"[\"s\"] == [error]",
			"[[]] == [error]",
			"{ let v = [error, error]; v.sort() }",
		] {
			std::fs::write(
				&*source,
				format!(
					r#"pub fn main(_) {{
						if let Err(error) = "bad".parse::<{target}>() {{
							println!("entered");
							let _ = {operation};
						}}
					}}"#
				),
			)
			.unwrap();
			for native in ["--native=on", "--native=off"] {
				let stock = run(&source, true, native);
				let candidate = run(&source, false, native);
				let route = format!("rnx: engine=execution native-requested={}\n", &native[9..]);
				assert_eq!(stock.status.code(), Some(1));
				assert_eq!(stock.stdout, b"entered\n");
				assert_eq!(candidate.status.code(), stock.status.code());
				assert_eq!(candidate.stdout, stock.stdout);
				assert_eq!(
					candidate.stderr.strip_prefix(route.as_bytes()),
					Some(stock.stderr.as_slice()),
					"{target} {operation} {native}"
				);
			}
		}
	}
}
