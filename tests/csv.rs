//! Check the actual engine selected, including for failed conversions.
use std::process::Command;

fn both(source: &str, expected: &str) {
	for engine in ["execution", "legacy"] {
		let mut command = Command::new(env!("CARGO_BIN_EXE_rnx"));
		command
			.args(["eval", "--debug-engine"])
			.env("RNX_CONFIG", "");
		if engine == "legacy" {
			command.arg("--engine=legacy");
		}
		let result = command.arg(source).output().unwrap();
		let route = String::from_utf8(result.stderr).unwrap();
		assert!(
			result.status.success() && route.contains(&format!("engine={engine}")),
			"{source}: {route}"
		);
		assert_eq!(
			String::from_utf8(result.stdout).unwrap().trim_end(),
			expected,
			"{source} on {engine}"
		);
	}
}

#[test]
fn explicit_names_keep_the_first_sample_and_headers_are_optional() {
	both(
		r#"let d = std::csv::numbers(["t", "y"], "0,1.5\n1,2e1")?; [d.t,d.y]"#,
		"[[0.0, 1.0], [1.5, 20.0]]",
	);
	both(
		r#"let d = std::csv::numbers([], "t,y\r\n0, \"1\"\r\n") ; d.is_err()"#,
		"true",
	);
	both(
		r#"let d = std::csv::numbers([], "t,y\r\n0,\" 1.5 \"\r\n1,-2.5")?; d.y"#,
		"[1.5, -2.5]",
	);
	both(r#"std::csv::numbers(["x"], "")?.x"#, "[]");
	both(r#"std::csv::numbers([], "x")?.x"#, "[]");
}

#[test]
fn text_round_trips_on_both_engines() {
	both(
		r#"let rows = [["x,y", "a\"b", "α\r\nβ"], ["", " 001 ", "🦀"]]; std::csv::parse(std::csv::stringify(rows)?)? == rows"#,
		"true",
	);
	both(
		r#"std::csv::stringify([["a,b","a\"b",""]])? == "\"a,b\",\"a\"\"b\",\"\"\r\n""#,
		"true",
	);
	both(r#"std::csv::parse("")?"#, "[]");
	both(r#"std::csv::stringify([])? == """#, "true");
}

#[test]
fn invalid_shapes_and_non_finite_numbers_return_errors() {
	for source in [
		r#"std::csv::numbers(["x","x"], "1,2")"#,
		r#"std::csv::numbers([], "x,x\n1,2")"#,
		r#"std::csv::numbers([], "")"#,
		r#"std::csv::numbers([], "x, \n1,2")"#,
		r#"std::csv::numbers(["a"], "1,2")"#,
		r#"std::csv::numbers(["a"], "NaN")"#,
		r#"std::csv::numbers(["a"], "1e999")"#,
		r#"std::csv::numbers(["a","b"], "1,")"#,
		r#"std::csv::numbers([1], "1")"#,
		r#"std::csv::stringify([[]])"#,
		r#"std::csv::stringify([[1]])"#,
		r#"std::csv::stringify([["a"],["b","c"]])"#,
	] {
		both(&format!("{source}.is_err()"), "true");
	}
	both(
		r#"match std::csv::numbers([], "a,b\n1,\n") { Err(e) => e == "CSV record 2, field 2: expected a finite number", _ => false }"#,
		"true",
	);
}
