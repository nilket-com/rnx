#[path = "harness/scratch.rs"]
mod scratch;

use std::{
	fs,
	path::Path,
	process::{Command, Output},
};

fn run(path: &Path, route: &str) -> Output {
	let mut cmd = Command::new(env!("CARGO_BIN_EXE_rnx"));
	cmd.args(["--color=never", "run", route]);
	if route != "--engine=legacy" {
		cmd.arg("--debug-engine");
	}
	cmd.arg(path).output().unwrap()
}

#[test]
fn a_file_can_pack_read_alias_and_unpack_each_type() {
	let path = scratch::Scratch::temp_file("packed-array", "main.rn");
	for (kind, first, last) in [
		("i64", "-9", "7"),
		("f64", "-0.25", "1.75"),
		("bool", "false", "true"),
	] {
		let file = format!(
			"pub fn main(_){{let v=[{first},{last}]; let a=std::num::Array::from_{kind}_vec(v); let b=a;let copy=b.to_vec(); v[0]={last};copy[1]={first};println!(\"{{}} {{}} {{}} {{}} {{}}\",a.len(),a[0],b[1],v[0],copy[1]);}}"
		);
		fs::write(&*path, &file).unwrap();
		let stock = run(&path, "--engine=legacy");
		assert!(stock.status.success(), "{stock:?}");
		for (flag, mode) in [("--native=off", "off"), ("--native=on", "on")] {
			let got = run(&path, flag);
			assert!(got.status.success(), "{got:?}");
			assert_eq!(got.stdout, stock.stdout);
			assert_eq!(
				String::from_utf8_lossy(&got.stderr),
				format!("rnx: engine=execution native-requested={mode}\nrnx: result=Unit\n")
			);
		}
	}
}

#[test]
fn array_indices_fail_like_vector_indices_on_each_engine() {
	let path = scratch::Scratch::temp_file("packed-index", "main.rn");
	for index in [
		"-1",
		"2",
		"99",
		"v.len() as i64 - 3",
		"v.len()",
		"v.len() + 97",
	] {
		for engine in ["--native=off", "--native=on", "--engine=legacy"] {
			let mut failures = Vec::new();
			for receiver in ["v", "a"] {
				fs::write(
					&*path,
					format!(
						"pub fn main(_){{let v=[1,2]; let a=std::num::Array::from_i64_vec(v); {receiver}[{index}]}}"
					),
				)
				.unwrap();
				let got = run(&path, engine);
				assert_eq!(got.status.code(), Some(1), "{got:?}");
				let text = String::from_utf8(got.stderr).unwrap();
				if engine != "--engine=legacy" {
					assert!(text.starts_with("rnx: engine=execution "), "{text}");
				}
				let error = text
					.lines()
					.find(|l| l.starts_with("runtime error at "))
					.unwrap();
				assert!(
					error.contains("Failed to convert value")
						|| error.contains("Index out of bounds"),
					"{error}"
				);
				failures.push(error.to_owned());
			}
			assert_eq!(failures[0], failures[1]);
		}
	}
}

#[test]
fn unproven_array_uses_fall_back_before_file_effects() {
	let path = scratch::Scratch::temp_file("packed-fallback", "main.rn");
	for body in [
		"a[0]=3;",
		"for value in a {println!(\"{}\",value);}",
		"a.unregistered();",
		"[a]",
		"let _ = \"1\".parse::<u64>();",
	] {
		fs::write(&*path,format!("pub fn main(_){{println!(\"entered\");let a=std::num::Array::from_i64_vec([1]);println!(\"{{}}\",a[0]);{body}}}")).unwrap();
		let stock = run(&path, "--engine=legacy");
		for flag in ["--native=off", "--native=on"] {
			let got = run(&path, flag);
			let (route, diagnostic) = got
				.stderr
				.split_at(got.stderr.iter().position(|&b| b == b'\n').unwrap() + 1);
			assert!(route.starts_with(b"rnx: engine=legacy refusal="), "{got:?}");
			assert_eq!(
				(got.status.code(), got.stdout.as_slice(), diagnostic),
				(
					stock.status.code(),
					stock.stdout.as_slice(),
					stock.stderr.as_slice()
				)
			);
		}
	}
}

#[test]
fn packing_reports_the_invalid_argument_or_element() {
	let path = scratch::Scratch::temp_file("packed-input", "main.rn");
	for (input, message) in [
		("7", "Expected type `std::vec::Vec` but found `std::i64`"),
		("[1,false]", "wrong array element at index 1"),
	] {
		fs::write(
			&*path,
			format!("pub fn main(_){{let a=std::num::Array::from_i64_vec({input});a.len()}}"),
		)
		.unwrap();
		let stock = run(&path, "--engine=legacy");
		assert!(String::from_utf8_lossy(&stock.stderr).contains(message));
		for (flag, mode) in [("--native=off", "off"), ("--native=on", "on")] {
			let got = run(&path, flag);
			assert_eq!(got.status.code(), Some(1));
			let route = format!("rnx: engine=execution native-requested={mode}\n");
			assert_eq!(
				got.stderr.strip_prefix(route.as_bytes()),
				Some(stock.stderr.as_slice())
			);
		}
	}
}
