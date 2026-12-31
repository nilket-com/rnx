#[path = "support/legacy_file_oracle.rs"]
mod file_oracle;

#[path = "harness/scratch.rs"]
mod scratch;

use std::{
	fs,
	path::Path,
	process::{Command, Output},
};

fn run(path: &Path, mode: Option<&str>) -> Output {
	let binary = if mode.is_some() {
		Path::new(env!("CARGO_BIN_EXE_rnx"))
	} else {
		file_oracle::fixture(
			"stock",
			env!("CARGO_MANIFEST_DIR"),
			env!("CARGO_BIN_EXE_rnx"),
		)
	};
	let mut cmd = Command::new(binary);
	cmd.args(["--color=never", "run"]);
	if let Some(native) = mode {
		cmd.args([native, "--debug-engine"]);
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
		let stock = run(&path, None);
		assert!(stock.status.success(), "{stock:?}");
		for (flag, mode) in [("--native=off", "off"), ("--native=on", "on")] {
			let got = run(&path, Some(flag));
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
		for engine in [Some("--native=off"), Some("--native=on"), None] {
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
				if engine.is_some() {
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
fn array_uses_preserve_effects_on_the_selected_engine() {
	let path = scratch::Scratch::temp_file("packed-fallback", "main.rn");
	for body in [
		"a[0]+=3;",
		"for value in a {println!(\"{}\",value);}",
		"a.unregistered();",
		"let v=[a];println!(\"{}\",v[0][0]);",
	] {
		fs::write(&*path,format!("pub fn main(_){{println!(\"entered\");let a=std::num::Array::from_i64_vec([1]);println!(\"{{}}\",a[0]);{body}}}")).unwrap();
		let forced = run(&path, None);
		for flag in ["--native=off", "--native=on"] {
			let got = run(&path, Some(flag));
			let (route, diagnostic) = got
				.stderr
				.split_at(got.stderr.iter().position(|&b| b == b'\n').unwrap() + 1);
			assert!(route.starts_with(b"rnx: engine=execution "), "{got:?}");
			let diagnostic: String = std::str::from_utf8(diagnostic)
				.unwrap()
				.split_inclusive('\n')
				.filter(|line| !line.starts_with("rnx: result="))
				.collect();
			assert_eq!(
				(
					got.status.code(),
					got.stdout.as_slice(),
					diagnostic.as_bytes()
				),
				(
					forced.status.code(),
					forced.stdout.as_slice(),
					forced.stderr.as_slice()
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
		let stock = run(&path, None);
		assert!(String::from_utf8_lossy(&stock.stderr).contains(message));
		for (flag, mode) in [("--native=off", "off"), ("--native=on", "on")] {
			let got = run(&path, Some(flag));
			assert_eq!(got.status.code(), Some(1));
			let route = format!("rnx: engine=execution native-requested={mode}\n");
			assert_eq!(
				got.stderr.strip_prefix(route.as_bytes()),
				Some(stock.stderr.as_slice())
			);
		}
	}
}

fn compare_file_routes(path: &Path, code: i32, stdout: &str) -> String {
	let forced = run(path, None);
	assert_eq!(forced.status.code(), Some(code), "{forced:?}");
	assert_eq!(forced.stdout, stdout.as_bytes());
	for mode in ["--native=on", "--native=off"] {
		let checked = run(path, Some(mode));
		assert_eq!(checked.status.code(), Some(code), "{checked:?}");
		assert_eq!(checked.stdout, forced.stdout);
		let err = String::from_utf8(checked.stderr).unwrap();
		assert!(err.starts_with("rnx: engine=execution "), "{err}");
		let diagnostic: String = err
			.split_inclusive('\n')
			.filter(|line| !line.starts_with("rnx: "))
			.collect();
		assert_eq!(diagnostic.as_bytes(), forced.stderr, "{err}");
	}
	String::from_utf8(forced.stderr).unwrap()
}

#[test]
fn parameterized_numeric_and_deque_calls_match_the_file_oracle() {
	let path = scratch::Scratch::temp_file("generic-conversions", "main.rn");
	for (body, code, stdout) in [
		("(42).to::<f64>() as i64", 0, "42\n"),
		("float(42u64) as i64", 0, "42\n"),
		("let f=f64::to::<i64>; f(42.5)", 0, "42\n"),
		("i64::to::<f64>([])", 1, ""),
		("let v=[]; drop(v); u64::to::<f64>(v)", 1, ""),
		("let f=f64::to::<i64>; f()", 1, ""),
		("std::collections::VecDeque::new().from::<Vec>()", 1, ""),
		(
			"std::collections::VecDeque::from::<Vec>([]).len()",
			0,
			"0\n",
		),
	] {
		fs::write(
			&*path,
			format!("fn float(x){{x.to::<f64>()}} pub fn main(_){{{body}}}"),
		)
		.unwrap();
		compare_file_routes(&path, code, stdout);
	}
}

#[test]
fn filled_arrays_have_the_same_file_results_on_both_engines() {
	let path = scratch::Scratch::temp_file("packed-fill", "main.rn");
	for value in ["-9", "-0.0", "true"] {
		for len in ["0", "1", "7", "8", "9", "65537", "[0, 0].len()"] {
			fs::write(
				&*path,
				format!(
					r#"
pub fn main(_) {{
	let a = std::num::Array::filled({len}, {value});
	let copy = a.to_vec();
	let i = 0;
	let equal = 0;
	while i < a.len() {{
		if a[i] == {value} && copy[i] == {value} {{ equal += 1; }}
		i += 1;
	}}
	println!("{{}} {{}} {{}}", a.len(), copy.len(), equal);
}}
"#
				),
			)
			.unwrap();
			let count = if len.starts_with('[') { "2" } else { len };
			compare_file_routes(&path, 0, &format!("{count} {count} {count}\n"));
		}
	}
}

#[test]
fn filled_array_diagnostics_match_and_precede_allocation() {
	let path = scratch::Scratch::temp_file("packed-fill-errors", "main.rn");
	for (len, value, diagnostic) in [
		("-1", "0", "Failed to convert value `-1`"),
		("1.5", "0", "Expected number type, but found `std::f64`"),
		("1152921504606846976", "0.0", "Capacity overflow"),
		("9223372036854775807", "0", "Capacity overflow"),
		(
			"0",
			"[0]",
			"Expected `std::i64`, `std::f64` or `std::bool` for the packed fill value, but found `std::vec::Vec`",
		),
		(
			"1",
			"[0].len()",
			"Expected `std::i64`, `std::f64` or `std::bool` for the packed fill value, but found `std::u64`",
		),
		("-1", "[0].len()", "Failed to convert value `-1`"),
	] {
		fs::write(
			&*path,
			format!(
				"pub fn main(_) {{let a = std::num::Array::filled({len}, {value}); a.len()}}\n"
			),
		)
		.unwrap();
		let error = compare_file_routes(&path, 1, "");
		assert!(error.contains(diagnostic), "{len}, {value}: {error}");
	}
	fs::write(
		&*path,
		r#"pub fn main(_) {
	let n = 2;
	let a = std::num::Array::filled(n, { n = 3; 7 });
	let alias = a;
	alias[1] = 8;
	println!("{} {} {} {}", n, a.len(), a[0], a[1]);
}
"#,
	)
	.unwrap();
	compare_file_routes(&path, 0, "3 2 7 8\n");
}

#[test]
fn plain_stores_are_shared_and_keep_normal_evaluation_order() {
	let path = scratch::Scratch::temp_file("packed-write", "main.rn");
	fs::write(
		&*path,
		r#"
pub fn main(_) {
	let v=[1,2,3,4];
	let a=std::num::Array::from_i64_vec(v);
	let alias=a;
	let j=0;
	alias[j]={j=1; 50};
	(a)[a.len()-1]=70;
	let copy=a.to_vec();
	copy[0]=100;
	v[3]=200;
	println!("{} {} {} {} {} {}", a[0], a[1], alias[1], alias[3], v[3], copy[0]);
	let x=std::num::Array::from_f64_vec([1.0,2.0,3.0,4.0]);
	let y=x;
	let j=0;
	while j < 3 { y[j+1]=2.0*x[j]+y[j]; j+=1; }
	println!("{} {} {} {}", x[0], x[1], x[2], x[3]);
	let j=0;
	while j < 4 { x[j]=x[j]+2.0*y[j]; j+=1; }
	println!("{} {} {} {}", y[0], y[1], y[2], y[3]);
	let m=std::num::Array::from_bool_vec([true,false]);
	m[0]=false; m[1]=true;
	println!("{} {}", m[0], m[1]);
	let f=std::num::Array::from_f64_vec([1.0,-0.0]);
	f[0]=-0.0;
	let x=1.0000000074505806;
	let y=0.9999999925494194;
	f[1]=x*y - 1.0;
	println!("{} {}", f[0], f[1]);
}
"#,
	)
	.unwrap();
	compare_file_routes(
		&path,
		0,
		"1 50 50 70 200 100\n1.0 3.0 9.0 27.0\n3.0 9.0 27.0 81.0\nfalse true\n-0.0 0.0\n",
	);
}

#[test]
fn store_diagnostics_agree_and_follow_operand_and_validation_order() {
	let path = scratch::Scratch::temp_file("packed-write-errors", "main.rn");
	for (setup, store, message) in [
		("", "a[-1]=true;", "Failed to convert value"),
		("", "a[true]=true;", "Expected number"),
		("", "a[a.len()]=true;", "Index out of bounds"),
		("", "a[a.len()+97]=3;", "Index out of bounds"),
		(
			"",
			"a[0]=true;",
			"Expected type `std::i64` but found `std::bool`",
		),
		("", "a[99]={println!(\"rhs\");1/0};", "Division by zero"),
		(
			"let a=std::num::Array::from_i64_vec([]);",
			"a[0]=3;",
			"Index out of bounds",
		),
	] {
		fs::write(
			&*path,
			format!("pub fn main(_) {{let a=std::num::Array::from_i64_vec([1,2]);{setup}{store}}}"),
		)
		.unwrap();
		let expected_out = if store.contains("println!") {
			"rhs\n"
		} else {
			""
		};
		let error = compare_file_routes(&path, 1, expected_out);
		assert!(error.contains(message), "{store}: {error}");
	}
	fs::write(&*path, "pub fn main(_) {let a=std::num::Array::from_i64_vec([]);while false {a[-1]=true;}println!(\"{}\",a.len());}").unwrap();
	compare_file_routes(&path, 0, "0\n");
}

#[test]
fn legacy_fallback_and_forced_legacy_keep_the_visible_store_prefix() {
	let path = scratch::Scratch::temp_file("packed-write-fuel", "main.rn");
	// A constant call runs at compile time even in an untaken branch.
	// An empty print forces fallback without changing the store prefix.
	fs::write(
		&*path,
		r#"
const fn deferred(){std::io::print("");7}
pub fn main(_) {
	let a=std::num::Array::from_i64_vec([1,2,3,4]);
	let b=a;
	let j=0;
	while j < 4 {
		a[j]=10+a[j];
		println!("{}", b[j]);
		j+=1;
	}
	let _keep=[a];
	if false {deferred();}
}
"#,
	)
	.unwrap();
	let full = "11\n12\n13\n14\n";
	let mut lengths = [false; 5];
	let mut completed = false;
	for budget in 1..=128 {
		let invoke = |binary: &Path, native| {
			let mut command = Command::new(binary);
			command.args(["--color=never", "run"]);
			if let Some(mode) = native {
				command.arg(mode);
			}
			command
				.args(["--debug-engine", "--budget"])
				.arg(budget.to_string())
				.arg(&*path)
				.output()
				.unwrap()
		};
		let forced = invoke(
			file_oracle::fixture(
				"stock",
				env!("CARGO_MANIFEST_DIR"),
				env!("CARGO_BIN_EXE_rnx"),
			),
			None,
		);
		let code = forced.status.code().unwrap();
		let out = std::str::from_utf8(&forced.stdout).unwrap();
		assert!(full.starts_with(out), "{budget}: {forced:?}");
		lengths[out.lines().count()] = true;
		for mode in ["--native=on", "--native=off"] {
			let fallback = invoke(Path::new(env!("CARGO_BIN_EXE_rnx")), Some(mode));
			assert_eq!(fallback.status.code(), Some(code));
			assert_eq!(fallback.stdout, forced.stdout);
			let tail = |stderr: &[u8]| {
				let text = std::str::from_utf8(stderr).unwrap();
				assert!(text.starts_with("rnx: engine=legacy"), "{text}");
				text.split_once('\n').unwrap().1.to_owned()
			};
			assert_eq!(tail(&fallback.stderr), tail(&forced.stderr));
		}
		if code == 0 {
			assert_eq!(out, full);
			completed = true;
			break;
		}
		assert_eq!(code, 1, "{forced:?}");
	}
	assert!(
		completed,
		"legacy did not complete within the test budget range"
	);
	assert_eq!(lengths, [true; 5]);
}

#[test]
fn counted_packed_updates_match_stock_through_an_alias_and_on_short_inputs() {
	let path = scratch::Scratch::temp_file("packed-native-prefix", "main.rn");
	for (input, limit, status, output) in [
		("[2.0,4.0,6.0,8.0]", "3", 0, "11.0 22.0 33.0 40.0\n"),
		("[2.0]", "3", 1, ""),
		("[2.0]", "0", 0, "10.0 20.0 30.0 40.0\n"),
	] {
		fs::write(
			&*path,
			format!(
				r#"
pub fn main(_) {{
	let y = std::num::Array::from_f64_vec([10.0,20.0,30.0,40.0]);
	let alias = y;
	let x = std::num::Array::from_f64_vec({input});
	let n = {limit};
	let j = 0;
	while j < n {{
		y[j] = y[j] + 0.5 * x[j];
		j += 1;
	}}
	println!("{{}} {{}} {{}} {{}}", alias[0], alias[1], alias[2], alias[3]);
}}
"#
			),
		)
		.unwrap();
		let diagnostic = compare_file_routes(&path, status, output);
		if status != 0 {
			assert!(diagnostic.contains("Index out of bounds"), "{diagnostic}");
		}
	}
}

#[test]
fn reduction_diagnostics_preserve_effects_and_the_receiver_check() {
	let path = scratch::Scratch::temp_file("packed-reduction", "main.rn");
	for (receiver, call, reason) in [
		("1", "sum()", "Array.sum requires an f64 receiver"),
		("true", "dot(1)", "Array.dot requires an f64 receiver"),
		("1.0", "dot(1)", "Array.dot requires an Array argument"),
		(
			"1.0",
			"dot(std::num::Array::filled(3,true))",
			"Array.dot requires an f64 argument",
		),
		(
			"1.0",
			"dot(std::num::Array::filled(3,1.0))",
			"Array.dot requires equal lengths",
		),
	] {
		fs::write(&*path,format!(r#"pub fn main(_){{let x=std::num::Array::filled(4,{receiver});println!("before");x.{call};println!("after");}}"#)).unwrap();
		for mode in [None, Some("--native=off"), Some("--native=on")] {
			let result = run(&path, mode);
			assert_eq!(result.status.code(), Some(1), "{result:?}");
			assert_eq!(result.stdout, b"before\n");
			let diagnostic = String::from_utf8(result.stderr).unwrap();
			assert!(diagnostic.contains(reason), "{diagnostic}");
			if mode.is_some() {
				let route = "rnx: engine=execution ";
				assert!(diagnostic.starts_with(route), "{diagnostic}");
			}
		}
	}
}
