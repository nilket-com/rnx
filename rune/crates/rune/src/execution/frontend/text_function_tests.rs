//! The text functions of strings and characters, in every form that names
//! them, against what Rust computes for the same text.
use super::super::error::{Message, Refusal};
use super::super::execute::{Executor, ExecutorLimits};
use super::super::heap::{Limits, Store};
use super::Program;
use crate::function::number::{Method as Number, Receiver, PAIRS};
use crate::function::text::{parse::Target, Method};
use crate::{Context, Diagnostics, Hash, Module, Source, Sources};
use std::format;
use std::string::{String, ToString};
use std::vec::Vec;

const TEXTS: [&str; 14] = [
	"",
	"a",
	" Ab C\t",
	"\u{3000}x\u{3000}",
	"a=b=c",
	"=",
	"==",
	"ΑΣ ΑΣ. ΣΑ Σ",
	"tschüß ŉ ﬃ",
	"İıſK",
	"日本=語",
	"é e\u{301}",
	"😀=😀",
	"12",
];

const NUMBERS: [&str; 16] = [
	"0",
	"-0",
	"+7",
	" 1",
	"",
	"-",
	"9223372036854775807",
	"9223372036854775808",
	"-9223372036854775809",
	"18446744073709551616",
	"1.5",
	"1e400",
	"nan",
	"x",
	"é",
	"xy",
];

fn context() -> Context {
	Context::with_default_modules().unwrap()
}

fn compile(source: &str, context: &Context) -> super::Result<Program> {
	let mut sources = Sources::new();
	sources.insert(Source::memory(source).unwrap()).unwrap();
	super::compile_file(&mut sources, context, &mut Diagnostics::new(), 1).map(|done| done.0)
}

/// The debug text of what `main` returns, or `! ` and the error, the same in
/// both native modes. The store is empty after each run.
fn eval(source: &str, context: &Context) -> String {
	let (text, left) = run(source, context);
	assert_eq!(left, (0, 0), "{source}");
	text
}

/// As `eval`, with the entries and bytes that the run left in the store.
fn run(source: &str, context: &Context) -> (String, (usize, usize)) {
	let program = compile(source, context).unwrap_or_else(|e| panic!("{source}: {e:?}"));
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let [plain, native] = [false, true].map(|native| {
		let mut executor = Executor::with_limits(ExecutorLimits::default()).unwrap();
		executor.set_native_enabled(native);
		let mut store = Store::new(Limits::default()).unwrap();
		let text = match executor.run_values(&program.code, &mut store, main, &[], 100_000_000) {
			Ok(value) => {
				let text = store.format_value(value, true).unwrap().to_string();
				store.release(value).unwrap();
				text
			}
			Err(failure) => {
				assert!(failure.cleanup_error.is_none(), "{source}");
				let message = Message {
					error: &failure.error,
					program: &program,
				};
				format!("! {message}")
			}
		};
		(text, (store.live_entries(), store.payload_bytes()))
	});
	assert_eq!(plain, native, "{source}");
	plain
}

/// `call` as a method of a value whose type is not known, by path and as a
/// value, for each receiver and its other argument in `rows`.
fn forms(owner: &str, name: &str, rows: &[(String, String, String)], context: &Context) {
	let one = rows.iter().all(|(_, argument, _)| argument.is_empty());
	let (parameters, rest) = if one { ("s", "") } else { ("s, a", "a") };
	let comma = if one { "" } else { ", " };
	let cases = rows.iter().map(|(receiver, argument, _)| {
		format!("{{ let s = {receiver}; let a = {}; o.push(method(s{comma}{rest})); o.push({owner}::{name}(s{comma}{rest})); o.push(value(s{comma}{rest})); }}", if one { "()" } else { argument })
	});
	let source = format!(
		"fn method({parameters}) {{ s.{name}({rest}) }}\npub fn main() {{ let o = []; let value = {owner}::{name}; {} o }}",
		cases.collect::<String>()
	);
	let expected = rows
		.iter()
		.flat_map(|(_, _, result)| [result.as_str(); 3])
		.collect::<Vec<_>>();
	assert_eq!(
		eval(&source, context),
		format!("[{}]", expected.join(", ")),
		"{owner}::{name}"
	);
}

fn rows<T: std::fmt::Debug>(f: impl Fn(&'static str) -> T) -> Vec<(String, String, String)> {
	TEXTS
		.iter()
		.map(|&t| (format!("{t:?}"), String::new(), format!("{:?}", f(t))))
		.collect()
}

/// The first 0x3000 characters, and each 97th of all.
const SAMPLE: u32 = 0x3000 + 0x11_0000 / 97;

fn sample(i: u32) -> Option<char> {
	char::from_u32(if i < 0x3000 { i } else { (i - 0x3000) * 97 })
}

#[test]
fn string_functions_give_what_rust_gives() {
	let context = context();
	forms(
		"String",
		"to_lowercase",
		&rows(|t| t.to_lowercase()),
		&context,
	);
	forms(
		"String",
		"to_uppercase",
		&rows(|t| t.to_uppercase()),
		&context,
	);
	forms("String", "trim_end", &rows(|t| t.trim_end()), &context);
	forms("String", "trim", &rows(|t| t.trim()), &context);
	let mut at = Vec::new();
	let mut split = Vec::new();
	let mut contains = Vec::new();
	for t in TEXTS {
		let text = format!("{t:?}");
		for i in 0..=t.len() + 1 {
			let found = t.get(i..).and_then(|rest| rest.chars().next());
			at.push((text.clone(), i.to_string(), format!("{found:?}")));
		}
		for by in ["", "=", "==", "b=", "ΑΣ", "zz"] {
			let result = format!("{:?}", t.split_once(by));
			split.push((text.clone(), format!("{by:?}"), result));
			contains.push((
				text.clone(),
				format!("{by:?}"),
				format!("{:?}", t.contains(by)),
			));
		}
		for by in ['=', '日', 'a'] {
			let result = format!("{:?}", t.split_once(by));
			split.push((text.clone(), format!("{by:?}"), result.clone()));
			split.push((text.clone(), format!("|c| c == {by:?}"), result));
		}
	}
	for part in at.chunks(60) {
		forms("String", "char_at", part, &context);
	}
	for part in split.chunks(60) {
		forms("String", "split_once", part, &context);
	}
	for part in contains.chunks(60) {
		forms("String", "contains", part, &context);
	}
}

#[test]
fn character_functions_give_what_rust_gives() {
	let context = context();
	let tests: [(&str, fn(char) -> bool); 7] = [
		("is_alphabetic", char::is_alphabetic),
		("is_alphanumeric", char::is_alphanumeric),
		("is_control", char::is_control),
		("is_lowercase", char::is_lowercase),
		("is_numeric", char::is_numeric),
		("is_uppercase", char::is_uppercase),
		("is_whitespace", char::is_whitespace),
	];
	for (name, test) in tests {
		let source = format!("fn f(c) {{ c.{name}() }} pub fn main() {{ let n = 0; let g = char::{name}; for i in 0..{SAMPLE} {{ if let Some(c) = char::from_i64(if i < 0x3000 {{ i }} else {{ (i - 0x3000) * 97 }}) {{ if f(c) {{ n += i; }} if g(c) {{ n += i; }} if char::{name}(c) {{ n += i; }} }} }} n }}");
		let expected = (0..SAMPLE)
			.filter(|i| sample(*i).is_some_and(test))
			.map(|i| 3 * u64::from(i))
			.sum::<u64>();
		assert_eq!(eval(&source, &context), expected.to_string(), "{name}");
	}
	let mut digits = Vec::new();
	for c in ['0', '9', 'a', 'z', 'Z', '٣', ' '] {
		for radix in 2..=36 {
			digits.push((
				format!("{c:?}"),
				radix.to_string(),
				format!("{:?}", c.to_digit(radix)),
			));
		}
	}
	for part in digits.chunks(60) {
		forms("char", "to_digit", part, &context);
	}
}

#[test]
fn a_radix_outside_the_range_is_an_error() {
	for (radix, error) in [
		(
			"0",
			"Panicked: to_digit: invalid radix -- radix must be in the range 2 to 36 inclusive",
		),
		(
			"1",
			"Panicked: to_digit: invalid radix -- radix must be in the range 2 to 36 inclusive",
		),
		("37", "Panicked: to_digit: radix is too high (maximum 36)"),
		(
			"4294967295",
			"Panicked: to_digit: radix is too high (maximum 36)",
		),
		("-1", "Failed to convert value `-1` to integer `u32`"),
		(
			"4294967296",
			"Failed to convert value `4294967296` to integer `u32`",
		),
		("1.0", "Expected number type, but found `std::f64`"),
	] {
		assert_eq!(
			eval(
				&format!("pub fn main() {{ 'a'.to_digit({radix}) }}"),
				&context()
			),
			format!("! {error}")
		);
	}
}

#[test]
fn parse_gives_what_rust_gives() {
	let context = context();
	let mut calls = String::new();
	let mut expected = Vec::new();
	for t in NUMBERS {
		calls.push_str(&format!("{{ let s = {t:?}; o.push(i(s)); o.push(f(s)); o.push(c(s)); o.push(String::parse::<i64>(s)); o.push(i64::parse(s)); o.push(u64::parse(s)); o.push(f64::parse(s)); let g = u64::parse; o.push(g(s)); let g = String::parse::<char>; o.push(g(s)); }}"));
		let (i, u, f, c) = (
			format!("{:?}", t.parse::<i64>()),
			format!("{:?}", t.parse::<u64>()),
			format!("{:?}", t.parse::<f64>()),
			format!("{:?}", t.parse::<char>()),
		);
		expected.extend([
			i.clone(),
			f.clone(),
			c.clone(),
			i.clone(),
			i,
			u.clone(),
			f,
			u,
			c,
		]);
	}
	assert_eq!(
		eval(&format!("fn i(s) {{ s.parse::<i64>() }} fn f(s) {{ s.parse::<f64>() }} fn c(s) {{ s.parse::<char>() }} pub fn main() {{ let o = []; {calls} o }}"), &context),
		format!("[{}]", expected.join(", "))
	);
	// The errors print, and have no methods.
	for (source, result) in [
		(
			"match \"ab\".parse::<char>() { Err(e) => `${e}`, _ => () }",
			"\"too many characters in string\"",
		),
		(
			"match \"\".parse::<char>() { Err(e) => `${e}`, _ => () }",
			"\"cannot parse char from empty string\"",
		),
		(
			"match \"ab\".parse::<char>() { Err(e) => e.is_ok(), _ => () }",
			"! Type `std::char::ParseCharError` has no method named `is_ok`",
		),
		(
			"match \"ab\".parse::<i64>() { Err(e) => e.to_string(), _ => () }",
			"! Type `std::num::ParseIntError` has no method named `to_string`",
		),
		(
			"match \"ab\".parse::<f64>() { Err(e) => e.sqrt(), _ => () }",
			"! Type `std::num::ParseFloatError` has no method named `sqrt`",
		),
		(
			"match String::from_utf8(b\"\\xff\") { Err(e) => e.unwrap(), _ => () }",
			"! Type `std::string::FromUtf8Error` has no method named `unwrap`",
		),
	] {
		assert_eq!(
			eval(&format!("pub fn main() {{ {source} }}"), &context),
			result
		);
	}
}

/// Rust's answer for each range of `i64` values around its bounds.
#[test]
fn contains_of_a_range_gives_what_rust_gives() {
	let context = context();
	let kinds: [(&str, &str, fn(i64, i64, i64) -> bool); 6] = [
		("a..b", "Range", |a, b, v| (a..b).contains(&v)),
		("a..=b", "RangeInclusive", |a, b, v| (a..=b).contains(&v)),
		("a..", "RangeFrom", |a, _, v| (a..).contains(&v)),
		("..b", "RangeTo", |_, b, v| (..b).contains(&v)),
		("..=b", "RangeToInclusive", |_, b, v| (..=b).contains(&v)),
		("..", "RangeFull", |_, _, _| true),
	];
	let bounds = [i64::MIN, -1, 0, 1, 3, i64::MAX];
	for (range, name, contains) in kinds {
		let mut calls = String::new();
		let mut expected = Vec::new();
		for a in bounds {
			for b in bounds {
				let b = if b == i64::MIN {
					"i64::MIN".into()
				} else {
					b.to_string()
				};
				let low = if a == i64::MIN {
					"i64::MIN".into()
				} else {
					a.to_string()
				};
				calls.push_str(&format!("{{ let a = {low}; let b = {b}; for v in [i64::MIN, -1, 0, 1, 3, i64::MAX] {{ let r = {range}; o.push(f(r, v)); o.push(std::ops::{name}::contains(r, v)); o.push(g(r, v)); }} }}"));
				let b = if b == "i64::MIN" {
					i64::MIN
				} else {
					b.parse().unwrap()
				};
				for v in bounds {
					expected.extend([if contains(a, b, v) { "true" } else { "false" }; 3]);
				}
			}
		}
		assert_eq!(
			eval(&format!("fn f(r, v) {{ r.contains(v) }} pub fn main() {{ let g = std::ops::{name}::contains; let o = []; {calls} o }}"), &context),
			format!("[{}]", expected.join(", ")),
			"{range}"
		);
	}
	for (source, result) in [
		("(0.0..1.0).contains(0.0 / 0.0)", "false"),
		("(0.5..=1.5).contains(1.5)", "true"),
		("('a'..'c').contains('b')", "true"),
		("(\"a\"..\"c\").contains(\"bz\")", "true"),
		("([1]..[3]).contains([2, 9])", "true"),
		// The start decides first.
		(
			"(0..\"b\").contains(\"a\")",
			"! Cannot apply `PARTIAL_CMP` to `i64` and `String`",
		),
		(
			"(0..3).contains(1.0)",
			"! Expected number type, but found `std::f64`",
		),
		(
			"\"0..3\".contains(1)",
			"! Expected type `std::string::String` but found `std::i64`",
		),
		(
			"let r = 0..3; drop(r); r.contains(1)",
			"! Cannot read the value: it has been moved",
		),
	] {
		assert_eq!(
			eval(&format!("pub fn main() {{ {source} }}"), &context),
			result,
			"{source}"
		);
	}
}

#[test]
fn split_once_calls_its_function_until_it_answers() {
	let context = context();
	for (source, result) in [
		// One call for each character up to the first yes, and none after it.
		("let n = []; let r = \"ab=c=\".split_once(|c| { n.push(c); c == '=' }); (r, n.len())", "(Some((\"ab\", \"c=\")), 3)"),
		("let n = []; let r = \"日本\".split_once(|c| { n.push(c); false }); (r, n.len())", "(None, 2)"),
		("let n = []; let r = \"\".split_once(|c| { n.push(c); true }); (r, n.len())", "(None, 0)"),
		("\"a1\".split_once(char::is_numeric)", "Some((\"a\", \"\"))"),
		("let s = \"x=y\"; \"ax=\".split_once(|c| s.split_once(|d| d == c).is_some())", "Some((\"a\", \"=\"))"),
		// The first error ends the search.
		("let n = []; \"abc\".split_once(|c| { n.push(c); [1][n.len()] })", "! Index out of bounds, the length is `1` but the index is `1`"),
		("\"ab\".split_once(|c| 1)", "! Expected type `std::bool` but found `std::i64`"),
		("\"ab\".split_once(1)", "! Expected type `std::string::String` but found `std::i64`"),
		("1.split_once(|c| true)", "! Type `std::i64` has no method named `split_once`"),
		// The string can be read and not changed.
		("let s = String::from(\"a=b\"); let r = s.split_once(|c| s.len() == 3 && c == '='); s.push('!'); (r, s)", "(Some((\"a\", \"b\")), \"a=b!\")"),
	] {
		let source = format!("pub fn main() {{ {source} }}");
		assert_eq!(eval(&source, &context), result, "{source}");
	}
	let held = eval(
		"pub fn main() { let s = String::from(\"a=b\"); s.split_once(|c| { s.push('z'); true }) }",
		&context,
	);
	assert!(held.starts_with("! Cannot write"), "{held}");
}

/// The function is borrowed for the whole search and still there after it.
#[test]
fn split_once_leaves_its_function_to_the_caller() {
	let context = context();
	let both = "(Some((\"a\", \"b\")), Some((\"c\", \"d\")))";
	for function in [
		"char::is_whitespace",
		"{ let k = ' '; |c| c == k }",
		"|c| c == ' '",
	] {
		for call in [
			"\"a b\".split_once(f), \"c d\".split_once(g)",
			"String::split_once(\"a b\", f), String::split_once(\"c d\", g)",
			"h(\"a b\", f), h(\"c d\", g)",
			"{ let r = \"a b\".split_once(f); g(' '); r }, \"c d\".split_once(f)",
		] {
			for alias in ["f", "[f][0]"] {
				let source = format!("pub fn main() {{ let h = String::split_once; let f = {function}; let g = {alias}; ({call}) }}");
				assert_eq!(eval(&source, &context), both, "{source}");
			}
		}
	}
	for (source, result) in [
		(
			"let f = char::is_whitespace; drop(f); \"a b\".split_once(f)",
			"! Cannot read the value: it has been moved",
		),
		(
			"let k = 'b'; let f = |c| c == k; drop(f); \"\".split_once(f)",
			"! Cannot read the value: it has been moved",
		),
		(
			"let a = [char::is_whitespace]; let r = \"a b\".split_once(a[0]); drop(a[0]); r",
			"Some((\"a\", \"b\"))",
		),
	] {
		let source = format!("pub fn main() {{ {source} }}");
		assert_eq!(eval(&source, &context), result, "{source}");
	}
	// A function that drops itself while it is being called. The list and the
	// function hold each other, so the run leaves both, whatever it calls.
	let cycle = |last: &str| {
		run(&format!("pub fn main() {{ let k = 0; let a = [0]; let f = |c| {{ drop(a[0]); k == 1 }}; a[0] = f; {last} }}"), &context)
	};
	let (text, left) = cycle("\"abc\".split_once(a[0])");
	assert_eq!(text, "! Cannot take the value: it is being read");
	assert_eq!(left, cycle("1").1);
}

/// The executor finds a function by its number alone.
#[test]
fn every_text_and_number_function_has_a_number_of_its_own() {
	use crate::function::{string_builder::Operation, text};
	let mut ids: Vec<u32> = Method::ALL.iter().map(|m| m.id()).collect();
	ids.extend([Target::I64, Target::F64, Target::Char].map(Target::id));
	ids.extend([
		text::SPLITS_BY_FUNCTION,
		text::SPLIT_AT_CHAR,
		text::HOLD_FUNCTION,
		text::SPLIT_OPERAND,
	]);
	ids.extend(PAIRS.iter().map(|pair| pair.id()));
	ids.extend((0x8000_0060..0x8000_0080).filter(|id| Operation::from_id(*id).is_some()));
	let count = ids.len();
	ids.sort_unstable();
	ids.dedup();
	assert_eq!(ids.len(), count);
}

/// Every text function names the type of a receiver that has none.
#[test]
fn a_receiver_without_the_function_is_named() {
	let context = context();
	for (name, arguments) in [
		("trim", ""),
		("trim_end", ""),
		("to_lowercase", ""),
		("to_uppercase", ""),
		("char_at", "0"),
		("starts_with", "\"\""),
		("replace", "\"\", \"\""),
		("split_once", "\"\""),
		("contains", "\"\""),
		("is_numeric", ""),
		("to_digit", "10"),
	] {
		for (receiver, ty) in [
			("|x| x", "std::ops::Function"),
			("String", "std::any::Type"),
			("1", "std::i64"),
			("None", "std::option::Option"),
			("b\"a\"", "std::bytes::Bytes"),
			("S", "S"),
		] {
			assert_eq!(
				eval(&format!("struct S; fn f(r) {{ r.{name}({arguments}) }} pub fn main() {{ f({receiver}) }}"), &context),
				format!("! Type `{ty}` has no method named `{name}`")
			);
		}
	}
}

#[test]
fn a_script_method_of_the_name_runs_beside_the_native_one() {
	let context = context();
	for (name, argument, receiver, native) in [
		("to_uppercase", "", "\"a\"", "\"A\""),
		(
			"split_once",
			"|c| c == '='",
			"\"a=b\"",
			"Some((\"a\", \"b\"))",
		),
		("contains", "1", "0..3", "true"),
		("contains", "\"a\"", "\"cab\"", "true"),
		("is_numeric", "", "'7'", "true"),
		("to_digit", "10", "'7'", "Some(7)"),
	] {
		let parameters = if argument.is_empty() {
			"self"
		} else {
			"self, a"
		};
		assert_eq!(
			eval(&format!("struct S {{ n }} impl S {{ fn {name}({parameters}) {{ self.n }} }} fn f(r) {{ r.{name}({argument}) }} pub fn main() {{ (f(S {{ n: 5 }}), f({receiver})) }}"), &context),
			format!("(5, {native})")
		);
	}
	// A script method has no type parameters, so it is never this one.
	assert_eq!(
		eval("struct S; impl S { fn parse(self) { 5 } } fn f(r) { r.parse::<i64>() } pub fn main() { (S.parse(), f(\"6\")) }", &context),
		"(5, Ok(6))"
	);
}

#[test]
fn a_split_by_its_path_takes_any_delimiter() {
	let context = context();
	for name in ["split", "split_str"] {
		for source in [
			format!("String::{name}(\"a,b\", \",\").collect::<Vec>()"),
			format!("\"a,b\".{name}(',').collect::<Vec>()"),
			format!("let o = []; for x in String::{name}(\"a,b\", ',') {{ o.push(x); }} o"),
		] {
			assert_eq!(
				eval(&format!("pub fn main() {{ {source} }}"), &context),
				"[\"a\", \"b\"]"
			);
		}
		assert_eq!(
			eval(
				&format!("pub fn main() {{ String::{name}(1, \",\") }}"),
				&context
			),
			"! Expected type `std::string::String` but found `std::i64`"
		);
		for source in [
			format!("fn f(d) {{ \"a,b\".{name}(d) }}"),
			format!("fn f(d) {{ String::{name}(\"a,b\", d) }}"),
			format!("fn f(d) {{ let g = String::{name}; g(\"a,b\", d) }}"),
		] {
			for (delimiter, expected) in [
				("\",\"", "[\"a\", \"b\"]"),
				("','", "[\"a\", \"b\"]"),
				("|c| c == ','", "[\"a\", \"b\"]"),
				("|c| 1", "! Expected type `std::bool` but found `std::i64`"),
				(
					"()",
					"! Expected type `std::string::String` but found `std::tuple::Tuple`",
				),
			] {
				let source =
					format!("{source} pub fn main() {{ f({delimiter}).collect::<Vec>() }}");
				assert_eq!(eval(&source, &context), expected, "{source}");
			}
		}
	}
}

/// A result that does not fit leaves the store as it was.
#[test]
fn a_result_without_room_leaves_nothing_behind() {
	let context = context();
	for (call, input) in [
		("s.to_uppercase()", "ŉ".repeat(40)),
		("s.to_lowercase()", "A".repeat(80)),
		("s.trim_end()", "a".repeat(80)),
		("s.split_once('=')", format!("{0}={0}", "a".repeat(40))),
		(
			"s.split_once(|c| c == '=')",
			format!("{0}={0}", "a".repeat(40)),
		),
	] {
		let program = compile(&format!("pub fn main(s) {{ {call} }}"), &context).unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		let mut ran = false;
		for bytes in (input.len()..1200).step_by(8) {
			let mut store = Store::new(Limits {
				bytes,
				..Limits::default()
			})
			.unwrap();
			let Ok(argument) = store.string(&input) else {
				continue;
			};
			let before = (store.live_entries(), store.payload_bytes());
			let executor = Executor::with_limits(ExecutorLimits::default()).unwrap();
			let result =
				executor.run_values(&program.code, &mut store, main, &[argument], 1_000_000);
			if let Ok(value) = result {
				ran = true;
				store.release(value).unwrap();
			}
			assert_eq!(
				(store.live_entries(), store.payload_bytes()),
				before,
				"{call} {bytes}"
			);
		}
		assert!(ran, "{call}");
	}
}

/// A method that another module registers closes the name.
#[test]
fn another_registration_closes_the_name() {
	let standard = context();
	for method in Method::ALL {
		assert!(standard.text_method(method), "{method:?}");
		let mut other = context();
		let mut module = Module::new();
		module
			.associated_function(method.name(), |_: i64| 1i64)
			.unwrap();
		other.install(module).unwrap();
		assert!(!other.text_method(method), "{method:?}");
	}
	for target in Target::ALL {
		assert!(standard.numeric_string_parse(target));
	}
	let mut other = context();
	let mut module = Module::new();
	module
		.associated_function("is_numeric", |_: i64| true)
		.unwrap();
	other.install(module).unwrap();
	assert_eq!(
		compile("pub fn main(c) { c.is_numeric() }", &other)
			.err()
			.unwrap()
			.refusal,
		Some(Refusal::Method)
	);
	assert_eq!(
		PAIRS
			.into_iter()
			.filter(|p| p.method() == Number::Parse)
			.map(|p| p.receiver())
			.collect::<Vec<_>>(),
		[Receiver::I64, Receiver::U64, Receiver::F64]
	);
}

#[test]
fn a_split_by_path_starts_a_chain_as_the_method_does() {
	let context = context();
	for name in ["split", "split_str"] {
		for by in ["\",\"", "','", "d"] {
			for tail in [
				".count()",
				".next()",
				".skip(1).collect::<Vec>()",
				".skip(1).take(1).collect::<Vec>()",
				".collect::<Vec>()",
				".map(|x| x.len()).collect::<Vec>()",
				".filter(|x| x != \"\").count()",
				".chain([1]).collect::<Vec>()",
			] {
				let main = |start: &str| {
					format!("pub fn main() {{ let d = \",\"; let t = \"a,,bc\"; {start}{tail} }}")
				};
				let method = eval(&main(&format!("t.{name}({by})")), &context);
				let path = eval(&main(&format!("String::{name}(t, {by})")), &context);
				assert_eq!(method, path, "{name} {by} {tail}");
			}
			for tail in [
				".all(|x| x.len() < 3)",
				".find(|x| x.len() == 2)",
				".fold(\"\", |a, x| a + x)",
				".reduce(|a, x| a + x)",
			] {
				let main = |start: &str| {
					format!("pub fn main() {{ let d = \",\"; let t = \"a,,bc\"; let i = {start}; i{tail} }}")
				};
				let method = eval(&main(&format!("t.{name}({by})")), &context);
				let path = eval(&main(&format!("String::{name}(t, {by})")), &context);
				assert_eq!(method, path, "{name} {by} {tail}");
			}
			let sum = |start: &str| {
				format!("pub fn main() {{ let d = \",\"; let t = \"a,,bc\"; let n = []; for p in {start} {{ n.push(p); }} n }}")
			};
			assert_eq!(
				eval(&sum(&format!("String::{name}(t, {by})")), &context),
				"[\"a\", \"\", \"bc\"]"
			);
		}
	}
}
