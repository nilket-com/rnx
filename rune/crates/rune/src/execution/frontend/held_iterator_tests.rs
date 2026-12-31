//! Iterators that a program keeps while they call its functions. What they
//! give is compared with a model over plain vectors, the order of the calls
//! and the errors with fixed cases.
use super::super::code::{Op, NEXT_METHOD};
use super::super::execute::{Executor, ExecutorLimits};
use super::super::heap::{Limits, Store};
use super::Program;
use crate::function::held::Operation;
use crate::{Context, Diagnostics, Hash, Source, Sources};
use std::collections::VecDeque;
use std::format;
use std::string::{String, ToString};
use std::vec::Vec;

fn context() -> Context {
	Context::with_default_modules().unwrap()
}

pub(super) fn compile(source: &str, context: &Context) -> Program {
	let mut sources = Sources::new();
	sources.insert(Source::memory(source).unwrap()).unwrap();
	super::compile_file(&mut sources, context, &mut Diagnostics::new(), 1)
		.unwrap_or_else(|e| panic!("{source}: {e:?}"))
		.0
}

/// The debug text of what `main` returns, or `! ` and the error, the same in
/// both native modes. The store is empty after each run.
pub(super) fn eval(source: &str, context: &Context) -> String {
	let (text, left) = run(source, context);
	assert_eq!(left, (0, 0), "{source}");
	text
}

/// As `eval`, with the entries and bytes that the run left in the store.
fn run(source: &str, context: &Context) -> (String, (usize, usize)) {
	let program = compile(source, context);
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
				format!("! {}", failure.message(&program))
			}
		};
		(text, (store.live_entries(), store.payload_bytes()))
	});
	assert_eq!(plain, native, "{source}");
	plain
}

struct Random(u64);

impl Random {
	fn below(&mut self, n: u64) -> u64 {
		self.0 = self
			.0
			.wrapping_mul(6_364_136_223_846_793_005)
			.wrapping_add(1_442_695_040_888_963_407);
		(self.0 >> 33) % n
	}
}

/// One more adapter around `code`, whose elements are `model`. `exact` tells
/// if the iterator has a `len`, which some need when they are read backward.
fn adapt(random: &mut Random, code: &mut String, model: &mut Vec<i64>, exact: &mut bool) {
	let n = random.below(4) as usize;
	match random.below(if *exact { 10 } else { 7 }) {
		0 => {
			code.push_str(&format!(".map(|x| x * 3 + {n})"));
			model.iter_mut().for_each(|x| *x = *x * 3 + n as i64);
		}
		1 => {
			code.push_str(&format!(".filter(|x| x % 4 != {n})"));
			model.retain(|x| x % 4 != n as i64);
			*exact = false;
		}
		2 => {
			code.push_str(&format!(
				".filter_map(|x| if x % 3 == {n} {{ None }} else {{ Some(x + 1) }})"
			));
			*model = (model.iter())
				.filter_map(|x| (x % 3 != n as i64).then_some(x + 1))
				.collect();
			*exact = false;
		}
		3 => {
			code.push_str(".flat_map(|x| if x % 2 == 0 { [] } else { [x, x + 1] })");
			*model = (model.iter())
				.flat_map(|&x| {
					if x % 2 == 0 {
						Vec::new()
					} else {
						vec![x, x + 1]
					}
				})
				.collect();
			*exact = false;
		}
		4 => {
			code.push_str(".chain([90, 91].iter())");
			model.extend([90, 91]);
		}
		5 => {
			code.push_str(".rev()");
			model.reverse();
		}
		6 => code.push_str(".peekable()"),
		7 => {
			code.push_str(".enumerate().map(|p| p.0 * 100 + p.1)");
			for (i, x) in model.iter_mut().enumerate() {
				*x += i as i64 * 100;
			}
		}
		8 => {
			code.push_str(&format!(".skip({n})"));
			model.drain(..n.min(model.len()));
		}
		_ => {
			code.push_str(&format!(".take({})", n + 3));
			model.truncate(n + 3);
		}
	}
}

#[test]
fn kept_adapters_give_what_the_model_gives() {
	let context = context();
	let mut random = Random(506);
	for _ in 0..40 {
		let mut body = String::new();
		let mut expected = Vec::new();
		for _ in 0..12 {
			let len = random.below(9) as i64;
			let mut model: Vec<i64> = (0..len).collect();
			let mut code = if random.below(2) == 0 {
				format!("{model:?}.iter()")
			} else {
				format!("(0..{len}).iter()")
			};
			let mut exact = true;
			for _ in 0..=random.below(5) {
				adapt(&mut random, &mut code, &mut model, &mut exact);
			}
			let mut model = VecDeque::from(model);
			body.push_str(&format!("let it = {code}; let o = [];\n"));
			let mut out = Vec::new();
			for _ in 0..random.below(8) {
				let (call, given) = match random.below(3) {
					0 => ("next", model.pop_front()),
					1 => ("next_back", model.pop_back()),
					_ => ("nth(1)", {
						model.pop_front();
						model.pop_front()
					}),
				};
				let call = call.trim_end_matches("(1)");
				let argument = if call == "nth" { "1" } else { "" };
				body.push_str(&format!("o.push(it.{call}({argument}));\n"));
				out.push(format!("{given:?}"));
			}
			if exact {
				body.push_str("o.push(it.len());\n");
				out.push(model.len().to_string());
			}
			body.push_str("o.push(it.collect::<Vec>()); r.push(o);\n");
			out.push(format!("{model:?}"));
			expected.push(format!("[{}]", out.join(", ")));
		}
		let source = format!("pub fn main() {{ let r = [];\n{body} r }}");
		assert_eq!(
			eval(&source, &context),
			format!("[{}]", expected.join(", ")),
			"{source}"
		);
	}
}

#[test]
fn steps_run_in_order_and_fail_like_calls() {
	let context = context();
	for (body, expected) in [
		(
			"let it = [[1]].iter().peekable(); let a = it.peek(); let b = it.peek(); a.unwrap().push(2); drop(b); it.next()",
			"Some([1, 2])",
		),
		(
			"let it = [].iter().peekable(); drop(it.peek()); [it.peek(), it.next()]",
			"[None, None]",
		),
		(
			"let it = [1, 2].iter().peekable(); let a = it.peek(); let b = it.peek(); a.take(); o.push([a, b, it.peek()]); it.peek().take(); o.push(it.collect::<Vec>()); o",
			"[[None, Some(1), Some(1)], [1, 2]]",
		),
		(
			"let v = [[1], [2]]; let it = v.iter().map(|n| n).peekable(); let a = it.peek(); if let Some(x) = a { x.push(9); } a.0 = 7; o.push((a, it.next(), v)); o",
			"[(Some(7), Some([1, 9]), [[1, 9], [2]])]",
		),
		(
			"for it in [[1, 2, 3].iter(), (1, 2, 3).iter(), (1..4).iter(), [1, 2, 3].iter().rev(), [1, 2, 3].iter().map(|n| n), [1, 2, 3].iter().skip(0)] { o.push((it.nth(3), it.next(), it.nth_back(9), it.next())); } o",
			"[(None, Some(1), None, None), (None, Some(1), None, None), (None, None, None, None), (None, None, None, None), (None, None, None, None), (None, None, None, None)]",
		),
		(
			"let it = [1, 2, 3].iter(); let sum = 0; while let Some(n) = it.nth(1) { sum += n; } o.push((sum, it.next(), it.nth(0))); o",
			"[(2, Some(3), None)]",
		),
		(
			r#"let it = [1, 2].iter().map(|n| n); for x in it { o.push(format!("{:>3}|{:02}|{:?}|{}", x, x, x, x)); } o.push(format!("{:.2}", 1.0)); o"#,
			r#"["  1|01|1|1", "  2|02|2|2", "1.00"]"#,
		),
		("let it = [1, 2, 3].iter().map(|n| { o.push(n); n }).filter(|n| { o.push(n * 10); n != 2 }); it.next(); o.push(0); it.next(); o", "[1, 10, 0, 2, 20, 3, 30]"),
		("let it = [1, 2].iter().map(|n| { o.push(n); n }); o.push(it.size_hint()); o.push(it.len()); it.next_back(); o", "[(2, Some(2)), 2, 2]"),
		("let it = [1, 2].iter().flat_map(|n| { o.push(n); [n, n].iter().map(|m| { o.push(m * 10); m }) }); it.next(); it.next_back(); it.next(); it.next(); it.next(); o", "[1, 10, 2, 20, 10, 20]"),
		("let it = [1, 2, 3].iter().map(|n| { o.push(n); n }).peekable(); it.peek(); it.peek(); o.push(9); it.next(); it.next_back(); o", "[1, 9, 3]"),
		("let it = [1, 2, 3, 4].iter().map(|n| { o.push(n); n }).skip(1).take(2); it.next(); o.push(0); it.next(); it.next(); o", "[1, 2, 0, 3]"),
		("let it = [1, 2, 3, 4].iter().map(|n| { o.push(n); n }).take(2); it.next_back(); o", "[4, 3, 2]"),
		("let k = 1; let it = [1, 2].iter().map(|n| n + k); k = 10; [it.next(), it.next()]", "[Some(2), Some(3)]"),
		("let s = S { i: [1, 2].iter().map(|n| n + 1) }; [first(s.i), s.i.next(), s.i.next(), s.i.next()]", "[Some(2), Some(3), None, None]"),
		("let a = [1, 2, 3, 4].iter().map(|n| n); let b = a.map(|n| n * 10); [b.next(), a.next(), b.next()]", "[Some(10), Some(2), Some(30)]"),
		("let it = [1, 2, 3].iter().map(|n| n); let c = it.chain(it); [c.next(), c.next(), c.next(), c.next()]", "[Some(1), Some(2), Some(3), None]"),
		("let it = [1, 2, 3].iter().map(|n| n); for x in it { o.push(x); break; } for x in it { o.push(x); } o", "[1, 2, 3]"),
		("let v = [1]; let it = v.iter().map(|n| n); it.next(); it.next(); v.push(2); v", "[1, 2]"),
		("let v = [1]; let it = v.iter().map(|n| n); it.next(); v.push(2); v", "! Cannot write the receiver: it is being read"),
		("let v = [1]; let it = v.iter().map(|n| n); drop(it); v.push(2); v", "[1, 2]"),
		("let v = [1, 2]; let it = v.iter().map(|n| { v.push(n); n }); it.next()", "! Cannot write the receiver: it is being read"),
		(r#"let it = [1, 2].iter().map(|n| { if n == 1 { panic!("one") } n }); it.next()"#, "! Panicked: one"),
		(r#"let it = [1, 2].iter().map(|n| n + "a").enumerate(); it.next()"#, "! Cannot apply `+` to `i64` and `String`"),
		("let it = [1, 2].iter().filter(|n| 1); it.next()", "! Expected type `std::bool` but found `std::i64`"),
		("let it = [1, 2].iter().flat_map(|n| n); it.next()", "! Missing protocol function `INTO_ITER` for `std::i64`"),
		("let it = [1].iter().map(1); it.next()", "! Expected type `std::ops::Function` but found `std::i64`"),
		("let it = [1, 2].iter().filter(|n| true).enumerate(); it.next_back()", "! Missing protocol function `LEN` for `std::iter::Filter`"),
		("let it = [1].iter().filter(|n| true); it.len()", "! Type `std::iter::Filter` has no method named `len`"),
		("let i = [1].iter(); let it = i.map(|n| n); drop(i); it.next()", "! Cannot write the value: it has been moved"),
		("let it = [1]; it.map(|n| n)", "! Type `std::vec::Vec` has no method named `map`"),
		("let it = (1..=2).iter().map(|n| n); [it.next(), it.next(), it.next()]", "[Some(1), Some(2), None]"),
		("let it = (1..=2).iter().map(|n| n); it.next(); it.next(); it.len()", "! Panicked: could not calculate length of range 3..=2"),
		(r#"let it = "aé😀".chars().map(|c| c).rev(); it.collect::<Vec>()"#, "['😀', 'é', 'a']"),
		(r#"let it = "abcde".chars().skip(1).take(3); [it.next_back(), it.next()]"#, "! Missing protocol function `LEN` for `std::string::Chars`"),
		(r#"let it = "a,b".split(",").map(|s| s + "!"); it.collect::<Vec>()"#, r#"["a!", "b!"]"#),
		("let it = #{a: 1}.iter().map(|p| p.1); it.next()", "Some(1)"),
		("let it = [1].iter().map(|n| n); it.into_iter().next()", "Some(1)"),
		("let it = [3, 4].iter().peekable(); [it.next(), it.peek(), it.next(), it.peek()]", "[Some(3), Some(4), Some(4), None]"),
		("let t = [[1, 2], [3]].iter().map(|v| v.iter().map(|n| n * 2)); let i = t.next().unwrap(); [i.next(), i.next(), i.next(), t.next().unwrap().next()]", "[Some(2), Some(4), None, Some(6)]"),
		("[1, 2] == [1, 2].iter().map(|n| { o.push(n); n })", "true"),
		("let e = [1, 2, 3] == [1, 9, 3].iter().map(|n| { o.push(n); n }); o.push(e); o", "[1, 9, false]"),
		("[1, 2] != [1, 2].iter().map(|n| n)", "false"),
		("same([[1], [2]], [[1].iter().map(|n| n), [2].iter().map(|n| n)])", "true"),
		("same([1], [1].iter().map(|n| { o.push(same([n], [n].iter().map(|m| m))); n }))", "true"),
		("let v = [1, 2]; v == [1, 2].iter().map(|n| { v.push(3); n })", "! Cannot write the receiver: it is being read"),
		("let v = [1, 2]; let e = v == [1, 9].iter().map(|n| n); v.push(3); (e, v)", "(false, [1, 2, 3])"),
		("let v = [1, 2]; let e = [v, v] == [v, [1, 2].iter().map(|n| n)]; v.push(3); (e, v)", "(true, [1, 2, 3])"),
		("let v = [1, 2]; [v, v] == [v, [1, 2].iter().map(|n| { v.push(3); n })]", "! Cannot write the receiver: it is being read"),
		("(1, [2]) == (1, [2].iter().map(|n| n))", "true"),
		("#{a: [2]} == #{a: [2].iter().map(|n| n)}", "true"),
		("Some([2]) == Some([2].iter().map(|n| n))", "true"),
		(r#"[1, 2] == [1, 2].iter().map(|n| { if n == 2 { panic!("two") } n })"#, "! Panicked: two"),
		("let it = [1].iter().map(|n| n); it == it", "! Cannot apply `==` to `std::iter::Map` and `std::iter::Map`"),
		("1 == [1].iter().map(|n| n)", "! Cannot apply `==` to `i64` and `std::iter::Map`"),
		("Some(1).map(|n| n + 1)", "Some(2)"),
		("let v = Some(1); let t = v.take(); (v, t)", "(None, Some(1))"),
		("let v = [Some(1), [1].iter()]; v[0].map(|n| n + 1)", "Some(2)"),
		("let r = [Ok(1), Err(2)]; [r[0].map(|n| n + 1), r[1].map(|n| n + 1)]", "[Ok(2), Err(2)]"),
	] {
		let source = format!("{HELPERS}pub fn main() {{ let o = []; {body} }}");
		assert_eq!(eval(&source, &context), expected, "{body}");
	}
}

#[test]
fn iterators_pass_through_functions_and_values() {
	let context = context();
	for (source, expected) in [
		(
			"pub fn main(){[1].iter().map(|x|x) is Vec}",
			"false",
		),
		(
			"fn t(x){Type::of_val(x)} pub fn main(){let i=[1].iter(); let of=[t(i.map(|x|x)),t(i.filter(|x|x)),t(i.filter_map(|x|x)),t(i.flat_map(|x|x)),t(i.enumerate()),t(i.chain([])),t(i.rev()),t(i.peekable()),t(i.skip(0)),t(i.take(0))]; let n=0; for a in 0..10 {for b in 0..10 {if of[a]==of[b] {n+=1;}}} n}",
			"10",
		),
		("fn f(it){it.count()} pub fn main(){f([1].iter().map(|x|x))}", "1"),
		("fn f(it){it.count()} pub fn main(){f([1].iter())}", "1"),
		("fn f(){[1].iter().skip(1)} pub fn main(){f().count()}", "0"),
		("pub fn main(){let it=[1].iter().skip(1);for x in it{}}", "()"),
		("pub fn main(){[1].count()}", "! Type `std::vec::Vec` has no method named `count`"),
		("pub fn main(){[1].iter().into_iter().count()}", "1"),
		("pub fn main(){let it=[1].iter();it.next();it.skip(1).next()}", "None"),
		("pub fn main(){[1].iter().chain([2].iter()).count()}", "2"),
		("fn f(x){x.iter().map(|y|y).rev().count()} pub fn main(){f([1,2])}", "2"),
		("pub fn main(){[1].iter().enumerate().rev().count()}", "1"),
		(r#"pub fn main(){"ab".chars().rev().count()}"#, "2"),
		("pub fn main(){(1..=3).iter().skip(1).rev().count()}", "1"),
		("pub fn main(){[1].iter().rev().rev().count()}", "1"),
		("pub fn main(){[1].iter().map(|x|x).nth(0)}", "Some(1)"),
		("fn consume(it){it.collect::<Vec>()} pub fn main(){consume([1,2].iter())}", "[1, 2]"),
		("pub fn main(){let it=[1].iter();let f=||it.collect::<Vec>();f()}", "[1]"),
		("pub fn main(){let it=[1].iter();let a=#{x:it};a.x.collect::<Vec>()}", "[1]"),
		("fn take(it){it.collect::<Vec>()} pub fn main(){take([1].iter());take(1)}", "! Type `std::i64` has no matching method"),
		("pub fn main(){let x=[1].iter();x=1;x.collect::<Vec>()}", "! Type `std::i64` has no matching method"),
		("pub fn main(){let holder=[[1].iter()];let alias=holder;alias[0]=0;holder[0].collect::<Vec>()}", "! Type `std::i64` has no matching method"),
		("pub fn main(){let holder=#{v:[1].iter()};let f=||holder.v=0;f();holder.v.collect::<Vec>()}", "! Type `std::i64` has no matching method"),
		("struct S; impl S {fn iter(self){1}} pub fn main(){let it=S.iter();it.collect::<Vec>()}", "! Type `std::i64` has no matching method"),
		(r#"fn get(x){x.get(0)} pub fn main(){get("abc".chars().skip(1))}"#, "! Type `std::iter::Skip` has no method named `get`"),
		("pub fn main(){42.next_back()}", "! Type `std::i64` has no method named `next_back`"),
		("struct T { n } impl T { fn extend(self, a) { (self.n, a.next()) } } fn f(x) { x.extend([1].iter().map(|y| y)); x } pub fn main() { f([]) }", "[1]"),
		("struct T { n } impl T { fn extend(self, a) { (self.n, a.next()) } } fn f(x) { x.extend([1].iter().map(|y| y)) } pub fn main() { f(T { n: 1 }) }", "(1, Some(1))"),
		("fn apply(r){r.map(|v|v+1)} pub fn main(){(apply(Ok(1)),apply(Err(9)))}", "(Ok(2), Err(9))"),
		("pub fn main(){let r=match false {true => Ok(1)};r.map(|x|x)}", "! Type `std::tuple::Tuple` has no method named `map`"),
		("struct S(i64); impl S{fn map(self,f){f(self.0)}} fn use_it(v){v.map(|x|x)} pub fn main(){(use_it(S(1)), use_it(Ok(4)))}", "(1, Ok(4))"),
		("fn get(){Some(1)} pub fn main(){get().map(|x|x)}", "Some(1)"),
	] {
		assert_eq!(eval(source, &context), expected, "{source}");
	}
}

#[test]
fn a_view_gives_the_same_wherever_it_is_kept() {
	let context = context();
	for owner in [
		r#""abc".chars()"#,
		r#""a b".split(" ")"#,
		r#""a b".split(' ')"#,
		"[1, 2].iter()",
		"(1..4).iter()",
	] {
		for adapter in ["skip(1)", "take(2)", "skip(1).take(2)"] {
			let cursor = format!("{owner}.{adapter}");
			for consume in [
				"CUR.next()",
				"{ let o = []; for x in CUR { o.push(x); } o }",
			] {
				let direct = consume.replace("CUR", &cursor);
				let direct = eval(&format!("pub fn main() {{ {direct} }}"), &context);
				for (prefix, value) in [
					("fn make() { CURSOR }", "make()"),
					("fn pass(it) { it }", "pass(CURSOR)"),
					("", "[CURSOR][0]"),
					("", "(CURSOR,).0"),
					("", "#{ it: CURSOR }.it"),
					("", "{ let it = CURSOR; let f = || it; f() }"),
					("", "if true { CURSOR } else { CURSOR }"),
					("", "match true { true => CURSOR, _ => CURSOR }"),
				] {
					let body = consume.replace("CUR", value);
					let source =
						format!("{prefix} pub fn main() {{ {body} }}").replace("CURSOR", &cursor);
					assert_eq!(eval(&source, &context), direct, "{source}");
				}
			}
		}
	}
}

/// The vector holds the adapter and the function holds the vector, so the
/// entries of the cycle stay, as on the legacy VM.
#[test]
fn a_step_that_reaches_its_own_adapter_fails_like_a_call() {
	let context = context();
	for (body, expected) in [
		("o.push([1].iter().map(|n| { o[0].next(); n })); first(o[0])", "! Cannot write the receiver: it is being written"),
		("o.push([1].iter().map(|n| { o[0].len(); n })); first(o[0])", "! Cannot read the receiver: it is being written"),
		("o.push([1].iter().map(|n| { o[0] == [1]; n })); [1] == o[0]", "! Cannot apply `==` to `std::iter::Map` and `Vec`"),
		("o.push([1].iter().map(|n| { drop(o[0]); n })); first(o[0])", "! Cannot take the value: it is being written"),
		("o.push([1].iter().map(|n| { drop(o[0]); n }).rev()); first(o[0])", "! Cannot take the value: it is being written"),
		("o.push([1, 2].iter().map(|n| { o.clear(); n })); let it = o[0]; [it.next(), it.next()]", "[Some(1), Some(2)]"),
	] {
		let source = format!("{HELPERS}pub fn main() {{ let o = []; {body} }}");
		assert_eq!(run(&source, &context).0, expected, "{body}");
	}
}

const HELPERS: &str = "struct S { i }\nfn first(i) { i.next() }\nfn same(a, b) { a == b }\n";

#[test]
fn deep_nests_end_in_values_or_ordinary_errors() {
	const DEEP: &str = "! Value is nested too deeply to walk, limit is 64";
	let context = context();
	for depth in [64, 65, 1_000, 100_000] {
		for (call, given) in [
			("it.next()", "Some(1)"),
			("it.next_back()", "Some(2)"),
			("[1, 2] == it", "true"),
			("it.collect::<Vec>()", "[1, 2]"),
			("format!(\"{:?}\", it).len() > 0", "true"),
			("{ drop(it); 1 }", "1"),
			("it.len()", if depth > 64 { DEEP } else { "2" }),
			(
				"it.size_hint()",
				if depth > 64 { DEEP } else { "(2, Some(2))" },
			),
		] {
			let source = format!("pub fn main() {{ let it = [1, 2].iter(); for i in 0..{depth} {{ it = it.map(|n| n); }} {call} }}");
			assert_eq!(eval(&source, &context), given, "{depth} {call}");
		}
	}
}

/// A comparison that waits reads every value that it is inside of, and no
/// other: not the bound of a range before or after the one that it is at, and
/// not an option that it reads as an iterator.
#[test]
fn a_waiting_comparison_reads_what_it_is_inside_of() {
	let context = context();
	let program = |value: &str, plain: &str, held: &str, change: &str, op: &str| {
		format!(
			"struct S{{a}} enum E{{A(a)}} pub fn main(){{ let b=[0]; let v={value}; let it=[1].iter().map(|n|{{ {change}; n }}); let l={plain}; let r={held}; b[0]={}; l{op}r }}",
			if value == "0" { "l" } else { "v" }
		)
	};
	let written = "! Cannot write the receiver: it is being read";
	let taken = "! Cannot take the value: it is being read";
	for (op, equal) in [("==", "true"), ("!=", "false")] {
		for shape in [
			"Some(@)",
			"Ok(@)",
			"Err(@)",
			"[@]",
			"(@,)",
			"#{a:@}",
			"S{a:@}",
			"E::A(@)",
			"(@..2)",
			"(0..@)",
			"(@..=2)",
			"(0..=@)",
			"(@..)",
			"(..@)",
			"(..=@)",
			"Some(Some(@))",
			"Some(@..2)",
		] {
			let source = |change| {
				program(
					"0",
					&shape.replace('@', "[1]"),
					&shape.replace('@', "it"),
					change,
					op,
				)
			};
			assert_eq!(eval(&source("drop(b[0])"), &context), taken, "{shape}");
			assert_eq!(eval(&source("b[0]"), &context), equal, "{shape}");
			if shape.starts_with("Some") {
				assert_eq!(eval(&source("b[0].take()"), &context), written, "{shape}");
			}
		}
		for shape in [
			"[@, %]",
			"(@, %)",
			"#{a: @, b: %}",
			"(@..%)",
			"(@..=%)",
			"Some(@..%)",
			"[(@..%)]",
			"Some((@, %))",
		] {
			let pair = |one: &str, two: &str| shape.replace('@', one).replace('%', two);
			for (value, change) in [
				("[7]", "b[0][0]=7"),
				("[7]", "b[0].push(8)"),
				("Some([7])", "b[0].take()"),
				("#{k:7}", "b[0].clear()"),
			] {
				let after = program(value, &pair("[1]", "v"), &pair("it", "v"), change, op);
				assert_eq!(eval(&after, &context), equal, "{after}");
				let before = program(value, &pair("v", "[1]"), &pair("v", "it"), change, op);
				assert_eq!(eval(&before, &context), equal, "{before}");
			}
			let gone = program("[7]", &pair("v", "[1]"), &pair("v", "it"), "drop(b[0])", op);
			assert_eq!(eval(&gone, &context), equal, "{gone}");
		}
		let option = program("0", "[[1]]", "Some(it)", "b[0]", op);
		assert_eq!(eval(&option, &context), equal);
		for change in ["b[0].take()", "drop(b[0])"] {
			let option = program("0", "[[1]]", "Some(it)", change, op).replace("b[0]=l", "b[0]=r");
			assert_eq!(eval(&option, &context), equal, "{option}");
		}
	}
}

#[test]
fn a_comparison_can_wait_inside_the_step_of_another() {
	let context = context();
	for depth in [1, 1_000, 20_000] {
		let source = format!(
			"fn go(n) {{ if n == 0 {{ return 0; }} let it = [n].iter().map(|x| 1 + go(x - 1)); if [n] == it {{ n }} else {{ -1 }} }} pub fn main() {{ go({depth}) }}"
		);
		assert_eq!(eval(&source, &context), depth.to_string());
	}
}

/// How many draws the program has, and how many of them ask for a step.
fn draws(program: &Program) -> (usize, usize) {
	let asks = |f: &super::super::code::Function, pc: u32| matches!(f.operation(pc as usize), Ok(Op::Call { function, .. }) if function == Operation::Wanted.id());
	let (mut all, mut asked) = (0, 0);
	for id in 0..program.code.functions() {
		let f = program.code.function(id as u32).unwrap();
		for pc in 0..f.len() as u32 {
			let next = match f.operation(pc as usize).unwrap() {
				Op::IterNext { none, .. } => none,
				Op::Call { function, .. } if function == NEXT_METHOD => pc + 1,
				_ => continue,
			};
			all += 1;
			asked += usize::from(asks(f, next));
		}
	}
	(all, asked)
}

#[test]
fn every_draw_asks_for_a_step_only_beside_a_held_adapter() {
	const DRAWS: &str = "fn f(i) { let c = 0; for x in i { c += x; } while let Some(x) = i.next() { c += x; } let v = []; v.extend(i); c + [1, 2].iter().map(|n| n + 1).sum::<i64>() + i.fold(0, |a, b| a + b) }";
	let context = context();
	let plain = compile(
		&format!("{DRAWS} pub fn main() {{ f([1].iter()) }}"),
		&context,
	);
	let (all, asked) = draws(&plain);
	assert!(all >= 4, "{all}");
	assert_eq!(asked, 0);
	let held = compile(
		&format!("{DRAWS} pub fn main() {{ f([1].iter().map(|n| n)) }}"),
		&context,
	);
	let (more, asked) = draws(&held);
	assert!(more > all);
	assert_eq!(asked, more);
}

#[test]
fn any_takes_its_function_before_the_first_step() {
	const NUMBER: &str = "! Expected type `std::ops::Function` but found `std::i64`";
	let context = context();
	for (body, expected) in [
		("let it = [].iter(); it.any(1)", NUMBER),
		("let it = [1].iter(); it.any(1)", NUMBER),
		(
			"let it = [1].iter().peekable(); it.any(())",
			"! Expected type `std::ops::Function` but found `std::tuple::Tuple`",
		),
		(
			"let f = i64::max; let it = [].iter(); it.any(f); f(1, 2)",
			"! Cannot read the value: it has been moved",
		),
		(
			"let it = [1, 2].iter(); let r = it.any(|n| n == 1); (r, it.next())",
			"(true, Some(2))",
		),
		(
			"let f = |n| n > 5; let it = [1].iter(); (it.any(f), it.any(f))",
			"(false, false)",
		),
	] {
		let source = format!("pub fn main() {{ {body} }}");
		assert_eq!(eval(&source, &context), expected, "{body}");
	}
}

/// A struct or a variant of a script is no sequence, whatever it holds.
#[test]
fn a_list_equals_no_script_struct_or_variant() {
	let context = context();
	for (value, name) in [
		("En::B(1)", "En::B"),
		("En::A", "En::A"),
		("T(1)", "T"),
		("U", "U"),
	] {
		for list in ["[1]", "[]"] {
			for form in ["==", "!="] {
				let source = format!(
					"enum En {{ A, B(x) }} struct T(a); struct U; pub fn main() {{ {list} {form} {value} }}"
				);
				let expected = format!("! Missing protocol function `INTO_ITER` for `{name}`");
				assert_eq!(eval(&source, &context), expected, "{source}");
			}
		}
	}
}

#[test]
fn wrapping_paths_wait_for_a_protocol_before_checking_the_source() {
	let ctx = Context::with_default_modules().unwrap();
	for (body, expected) in [
		(
			"let f=std::iter::Map::map; let x=f(1,|v|v); drop(x); 42",
			"42",
		),
		(
			"let v=[1];drop(v);let x=std::iter::Map::map(v,|v|v);drop(x);42",
			"42",
		),
		(
			"let x=std::iter::Peekable::rev([1].iter().filter(|v|true));drop(x);42",
			"42",
		),
		("let i=std::slice::Iter::enumerate(i64);drop(i);42", "42"),
		("let i=std::iter::Map::map(|x|x,|x|x);drop(i);42", "42"),
		("std::iter::FilterMap::size_hint(1)", "(0, None)"),
		(
			"let v=[1];drop(v);let f=std::iter::FilterMap::size_hint;f(v)",
			"(0, None)",
		),
		(
			"let x=std::iter::Map::map([1,2].iter(),|v|v+1);x.collect::<Vec>()",
			"[2, 3]",
		),
	] {
		assert_eq!(
			eval(&format!("pub fn main(){{{body}}}"), &ctx),
			expected,
			"{body}"
		);
	}
	for moved in ["", "drop(v);"] {
		let source = format!("fn g(){{yield 1;}} pub fn main(){{let v=g().iter();{moved}let i=std::slice::Iter::rev(v);i.next()}}");
		let text = eval(&source, &ctx);
		assert!(
			text.starts_with("! ")
				&& text.contains("NEXT_BACK")
				&& text.contains("generator::Iter"),
			"{source} gave {text}"
		);
	}
	for (draw, protocol) in [
		("i.next()", "NEXT"),
		("i.count()", "NEXT"),
		("for v in i { v; }", "NEXT"),
		("i.size_hint()", "SIZE_HINT"),
		("i.collect::<Vec>()", "SIZE_HINT"),
	] {
		let source = format!("pub fn main(){{let i=std::iter::Map::map(1,|v|v);{draw}}}");
		let text = eval(&source, &ctx);
		assert!(
			text.starts_with("! ") && text.contains(protocol) && text.contains("i64"),
			"{source} gave {text}"
		);
	}
}

#[test]
fn a_generator_below_an_adapter_has_no_back() {
	let ctx = Context::with_default_modules().unwrap();
	for draw in [
		"g().iter().map(|x| x).rev().next()",
		"g().iter().map(|x| x).next_back()",
		"g().iter().filter(|x| true).map(|x| x).rev().collect::<Vec>()",
		"[1].iter().chain(g().iter()).rev().next()",
		"{ let v = g().iter(); drop(v); std::slice::Iter::rev(v).next() }",
	] {
		let source = format!("fn g() {{ yield 1; yield 2; }} pub fn main() {{ {draw} }}");
		let text = eval(&source, &ctx);
		assert!(
			text.starts_with("! ")
				&& text.contains("NEXT_BACK")
				&& text.contains("generator::Iter"),
			"{source} gave {text}"
		);
	}
	let twice = "fn g() { yield 1; yield 2; } pub fn main() { \
		std::iter::Rev::rev(std::slice::Iter::rev(g().iter())).collect::<Vec>() }";
	assert_eq!(eval(twice, &ctx), "[1, 2]");
}

#[test]
fn a_named_generator_is_mapped_by_a_path() {
	let ctx = Context::with_default_modules().unwrap();
	for map in [
		"std::iter::Map::map",
		"std::slice::Iter::map",
		"std::ops::generator::Iter::map",
	] {
		for (draw, expected) in [
			("collect::<Vec>()", "[2, 3]"),
			("next()", "Some(2)"),
			("map(|x| x * 2).collect::<Vec>()", "[4, 6]"),
		] {
			let source = format!(
				"fn g() {{ yield 1; yield 2; }} pub fn main() {{ {map}(g().iter(), |x| x + 1).{draw} }}"
			);
			assert_eq!(eval(&source, &ctx), expected, "{source}");
		}
	}
	let both = "fn g() { yield 1; } fn m(x, f) { x.map(f) } pub fn main() { \
		let a = std::iter::Map::map(g().iter(), |x| x + 1).next(); (a, m(Ok(1), |x| x + 1), g().next()) }";
	assert_eq!(eval(both, &ctx), "(Some(2), Ok(2), Some(1))");
}
