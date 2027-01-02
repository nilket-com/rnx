//! Constants run like other code, at compile time.
use super::super::frontend;
use rust_alloc::{format, string::String};

std::thread_local! {
	/// One context for all programs of a test, since Miri needs minutes to build it.
	static CONTEXT: crate::Context = crate::Context::with_default_modules().unwrap();
}

fn compile(source: &str) -> (bool, String) {
	let mut sources = crate::Sources::new();
	sources
		.insert(crate::Source::memory(source).unwrap())
		.unwrap();
	let mut diagnostics = crate::Diagnostics::new();
	let error = CONTEXT
		.with(|context| frontend::compile(&mut sources, context, &mut diagnostics, 0))
		.err();
	let ok = error.is_none();
	(ok, format!("{error:?} {:?}", diagnostics.diagnostics()))
}

/// Compiles only if the constant `A` of the items has the value.
fn holds(items: &str, expected: &str) {
	let source = format!(
		"{items} const CHECK = if A == {expected} {{ 0 }} else {{ 1 / 0 }}; pub fn main() {{ CHECK }}"
	);
	let (ok, diagnostics) = compile(&source);
	assert!(ok, "{source}: {diagnostics}");
}

fn fails(items: &str, expected: &str) {
	let source = format!("{items} pub fn main() {{ A }}");
	let (ok, diagnostics) = compile(&source);
	assert!(
		!ok && diagnostics.contains(expected),
		"{source}: {diagnostics}"
	);
}

#[test]
fn only_an_effect_that_is_reached_refuses() {
	let noisy = "const fn noisy(x) { if x { println!(\"now\"); 1 } else { 2 } }";
	for (body, expected) in [
		("noisy(false)", "2"),
		("if false { std::io::println(\"now\"); 1 } else { 2 }", "2"),
		(
			"match 1 { 0 if noisy(true) == 1 => 5, _ => noisy(false) }",
			"2",
		),
		("{ let n = 0; while n > 0 { print!(\"{}\", n); } n }", "0"),
		("{ let f = std::io::dbg; 7 }", "7"),
		("{ let f = std::io::println; 7 }", "7"),
	] {
		holds(&format!("{noisy} const A = {body};"), expected);
	}
	for body in [
		"noisy(true)",
		"{ std::io::println(\"now\"); 1 }",
		"{ std::io::print(\"\"); 1 }",
		"{ let n = 2; while n > 0 { n -= 1; print!(\"{}\", n); } n }",
		"{ dbg!(1); 2 }",
		"{ let f = std::io::dbg; f(1); 7 }",
		"{ let f = std::io::dbg; f(); 7 }",
		"{ let f = [std::io::dbg]; f[0](1, 2); 7 }",
		"{ let f = std::io::println; f(\"now\"); 7 }",
	] {
		fails(
			&format!("{noisy} const A = {body};"),
			"constants with effects",
		);
	}
	// An error before the effect is an error, and so is a panic.
	fails(
		&format!("{noisy} const A = {{ 1 / 0; noisy(true) }};"),
		"zero",
	);
	fails(
		&format!(
			"{noisy} const A = {{ if noisy(false) == 2 {{ panic!(\"mine\") }} noisy(true) }};"
		),
		"mine",
	);
	// So is one next to an effect, or in a print before it prints.
	for (body, expected) in [
		("{ let f = std::io::println; 1 / 0 }", "zero"),
		("{ let f = std::io::dbg; panic!(\"mine\") }", "mine"),
		("{ let f = std::io::println; loop {} }", "budget"),
		("{ println!(\"{:x}\", \"s\"); 1 }", "formatted"),
		("{ println!(\"{}\", 1 / 0); 1 }", "zero"),
	] {
		fails(&format!("const A = {body};"), expected);
	}
}

#[test]
fn patterns() {
	for (body, expected) in [
		("{let (a,b)=(2,3);a+b}", "5"),
		("{let #{a,b}=#{a:2,b:3};a+b}", "5"),
		("{let #{a,..}=#{a:2,b:3};a}", "2"),
		("{let [a,..]=[2,3];a}", "2"),
		("{let [a,b]=[2,3];a+b}", "5"),
		("if let Some(x)=Some(7){x}else{0}", "7"),
		("if let Some(x)=None{x}else{0}", "0"),
		("match Some(7){Some(x) if x<4=>1,Some(x)=>x,None=>0}", "7"),
		("match true {1=>2,_=>9}", "9"),
		(
			"match (Some([2,3]),#{a:4}) {(Some([x,..]),#{a})=>x+a,_=>0}",
			"6",
		),
		("match (){()=>7,_=>0}", "7"),
		("match b'a'{b'a'=>7,_=>0}", "7"),
		("match 'a'{'a'=>7,_=>0}", "7"),
		("match \"abc\"{\"abc\"=>7,_=>0}", "7"),
		("match 2{1 if 1/0==0=>3,_=>7}", "7"),
		("match #{b:2}{#{a,..}=>a,_=>9}", "9"),
		("match [2,3]{[a]=>a,_=>9}", "9"),
		("match (2,3){(a,..)=>a,_=>9}", "2"),
		("match (\"kept\",2){(a,1)=>0,(_,2)=>7,_=>8}", "7"),
	] {
		holds(&format!("const A = {body};"), expected);
	}
	for body in [
		"match 1{2=>0,_=>7}",
		"match true{false=>0,_=>7}",
		"match 'a'{'b'=>0,_=>7}",
		"match \"abc\"{\"abd\"=>0,_=>7}",
		"match 1{()=>0,_=>7}",
		"match (1,){(a,b)=>0,_=>7}",
		"match []{[a,..]=>0,_=>7}",
		"match #{b:1}{#{a,..}=>0,_=>7}",
		"match Some(2){None=>0,Some(1)=>0,_=>7}",
		"match None{Some(x)=>0,_=>7}",
		"match Some([2]){Some([1])=>0,_=>7}",
		"if let Some(1)=Some(2){0}else{7}",
		"match 1{_=>7}",
		"match 1{x=>x+6}",
	] {
		holds(&format!("const A = {body};"), "7");
	}
	for source in [
			"const A=match 7{1=>2};const CHECK=match A{()=>7,_=>1/0};pub fn main(){CHECK}",
			"const A=if let Some(x)=Some(7){x};const CHECK=match A{()=>7,_=>1/0};pub fn main(){CHECK}",
			"const fn f((a,b)){a+b} const A=f((2,3));const CHECK=if A==5{0}else{1/0};pub fn main(){CHECK}",
			"const fn f(){Some(7)} const fn g(){match f(){Some(x)=>x,None=>0}} const A=g();const CHECK=if A==7{0}else{1/0};pub fn main(){CHECK}",
			"const fn f(){match Some(7){Some(x) if {return x;false}=>99,_=>0}}const A=f();const CHECK=if A==7{0}else{1/0};pub fn main(){CHECK}",
			"const fn f(){let x=11;match Some(2){Some(x) if false=>99,_=>x}} const A=f();const CHECK=if A==11{0}else{1/0};pub fn main(){CHECK}",
		"const A=if false{match 7{Ok(x)=>x,_=>0}}else{7};pub fn main(){A}",
		"const A=match 7{_=>7,Ok(x)=>x};pub fn main(){A}",
	] {
		let (ok, diagnostics) = compile(source);
		assert!(ok, "{source}: {diagnostics}");
	}
	for body in [
		"{let (a,b)=(2,);a}",
		"{let (a,b)=true;a}",
		"{let 1=2;7}",
		"{let #{a}=#{a:2,b:3};a}",
	] {
		fails(&format!("const A = {body};"), "pattern did not match");
	}
	fails(
		"const fn f((a,b)){a+b} const A=f((2,));",
		"pattern did not match",
	);
}

#[test]
#[cfg_attr(miri, ignore = "Miri: loops of millions of steps; native CI runs it")]
fn loops() {
	for (body, expected) in [
		(r#"loop {break 7}"#, "7"),
		(r#"{let n=0;while n<3{n+=1;}n}"#, "3"),
		(
			r#"{let v=Some(3);let n=0;while let Some(x)=v{n+=x;v=None;}n}"#,
			"3",
		),
		(r#"{let n=0;for x in 0..4{n+=x;}n}"#, "6"),
		(r#"{let n=0;for x in 0..=4{n+=x;}n}"#, "10"),
		(r#"{let n=0;for x in [1,2,3]{n+=x;}n}"#, "6"),
		(r#"{let n=0;for x in (1,2){n+=x;}n}"#, "3"),
		(r#"{let n=0;for x in Some(7){n+=x;}n}"#, "7"),
		(r#"{let n=0;for x in None{n+=1;}n}"#, "0"),
		(r#"{let n=0;for (a,b) in [(1,2),(3,4)]{n+=a+b;}n}"#, "10"),
		(
			r#"{let n=0;let s=0;while n<5{n+=1;if n==3{continue;}s+=n;}s}"#,
			"12",
		),
		(r#"'outer: loop{loop{break 'outer 7}}"#, "7"),
		(
			r#"{let n=0;'outer: while n<3{n+=1;loop{continue 'outer;}}n}"#,
			"3",
		),
		(r#"while true{break 7}"#, "7"),
		(r#"'out:{break 'out 7}"#, "7"),
		(r#"{let x=1;x+={x=10;2};x}"#, "12"),
		(r#"{let x=5;x*=3;x-=1;x/=2;x%=4;x}"#, "3"),
		(r#"{let n=0;for x in 3..1{n+=1;}n}"#, "0"),
		(r#"{let n=0;for x in 0..{n+=1;if n==3{break;}}n}"#, "3"),
		(r#"{let n=0;for x in 'a'..'d'{n+=1;}n}"#, "3"),
		(
			r#"{let x=11;for x in [2,3]{if x==2{continue;}break;}x}"#,
			"11",
		),
		(
			r#"{let n=0;for x in 9223372036854775807..=9223372036854775807{n+=1;}n}"#,
			"1",
		),
		(r#"{let n=0;for x in (){n+=1;}n}"#, "0"),
		(r#"{let n=0;for x in (0..3){n+=1;}n}"#, "3"),
		(r#"{let n=0;for x in 1u64..3u64{n+=1;}n}"#, "2"),
		(r#"{let n=0;for x in '\u{d7ff}'..='\u{e000}'{n+=1;}n}"#, "2"),
		(r#"{let x=1;x<<=3;x|=2;x^=3;x&=7;x>>=1;x}"#, "0"),
		(r#"{let x=9;while let Some(x)=Some(2){break;}x}"#, "9"),
		(r#"'out: {let x=7;loop{break 'out x}}"#, "7"),
		(
			"{let n=0;for x in 9223372036854775806..{n+=1;break;}n}",
			"1",
		),
		(
			"{let n=0;for x in 18446744073709551614u64..{n+=1;break;}n}",
			"1",
		),
		(r"{let n=0;for x in '\u{10fffe}'..{n+=1;break;}n}", "1"),
		(
			"{let n=0;for x in 18446744073709551615u64..=18446744073709551615u64{n+=1;}n}",
			"1",
		),
		(
			r"{let n=0;for x in '\u{10ffff}'..='\u{10ffff}'{n+=1;}n}",
			"1",
		),
		("{let v=[1,2,3];let n=0;for x in v{v=[9];n+=x;}n}", "6"),
		("{let x=11;for x in [1,2]{x=9;}x}", "11"),
		("{let n=0;loop{n+=1;while {break} {} if n==3{break}}n}", "3"),
		("{let n=0;while {n+=1;if n<3{continue;}false} {} n}", "3"),
		(
			"{let n=0;loop{n+=1;while let Some(x)={break} {} if n==3{break}}n}",
			"3",
		),
		(
			"{let n=0;while let Some(x)={n+=1;if n<3{continue;}None} {} n}",
			"3",
		),
		("{let s=0;for (k,v) in #{z:1,a:2,m:3,b:4}{s+=v;}s}", "10"),
		("{let r=0..3;let n=0;for x in r{n+=x;}n}", "3"),
		("{let a=[1,2];let b=a;b[0]=7;a[0]}", "7"),
		("{let a=#{x:1};a.x+=1;a.x}", "2"),
	] {
		holds(&format!("const A = {body};"), expected);
	}
	for body in [
		"for x in 9223372036854775807..{break;}",
		"for x in 9223372036854775806..{}",
		"for x in 18446744073709551615u64..{break;}",
		"for x in 18446744073709551614u64..{}",
		r"for x in '\u{10ffff}'..{break;}",
		r"for x in '\u{10fffe}'..{}",
	] {
		fails(&format!("const A = {body};"), "Numerical overflow");
	}
	fails("const A=for (a,b) in [(1,)]{};", "pattern did not match");
	fails("const A=for x in \"ab\"{};", "Cannot iterate over");
	fails(
		"const A={let n=0;while n<3{n+=1;1/0;}};",
		"Division by zero",
	);
	fails(
		"const fn f(){break;}const A=loop{f();};",
		"BreakUnsupported",
	);
}

#[test]
fn functions() {
	for (items, expected) in [
			(
				"const fn g(x){x} const fn f(){g(return 7)} const A=f();",
				"7",
			),
			(
				"const fn g(x){let x=x+1;x} const fn f(x){let y=g(2);x+y} const A=f(9);",
				"12",
			),
			(
				"const fn f(){if {return 7;false}{99}else{100}} const A=f();",
				"7",
			),
			("const fn f(){1+{return 7;99}} const A=f();", "7"),
			(
				"const fn g(){return 2} const fn f(){g()+3} const A=f();",
				"5",
			),
			("const fn f(_,x){x+1} const A=f(99,2);", "3"),
			(
				"const fn even(n){if n==0{true}else{odd(n-1)}} const fn odd(n){if n==0{false}else{even(n-1)}} const A=even(8);",
				"true",
			),
			(
				"const fn f(){Some([2,3])} const V=f(); const A=V.0[1];",
				"3",
			),
			("const fn f(){if false{loop{}}else{7}} const A=f();", "7"),
		("const fn f(x){x+1} const A=f(2);", "3"),
		("const fn f(n){if n==0{0}else{1+f(n-1)}} const A=f(100);", "100"),
		("const fn f(){let n=0;loop{while n<5{n+=1;if n==3{return n;}}}} const A=f();", "3"),
		("const fn id(x){x} const A=loop{id(break 7)};", "7"),
		("const fn f(n){if n==0{1}else{f(n-1)+f(n-1)}} const A=f(14);", "16384"),
	] {
		holds(items, expected);
	}
}

/// A call in ordinary code is a value when it can be one and runs otherwise.
#[test]
#[cfg_attr(miri, ignore = "Miri: loops of millions of steps; native CI runs it")]
fn calls_in_ordinary_code() {
	for source in [
		"const fn f(x) { x + 1 } pub fn main() { f(1) }",
		"const fn f(x) { x + 1 } pub fn main() { let a = 1; f(a) }",
		"const fn f(x) { g(x) } const fn g(x) { x + 1 } pub fn main() { let a = 1; f(a) }",
		"const fn f() { println!(\"now\"); 1 } pub fn main() { f() }",
		"const fn f(x) { [1][x] } pub fn main() { f(4) }",
		"const fn f() { loop {} } pub fn main() { f() }",
	] {
		let (ok, diagnostics) = compile(source);
		assert!(ok, "{source}: {diagnostics}");
	}
}

#[test]
fn kinds_of_values() {
	for (body, expected) in [
		("b\"abc\"", "b\"abc\""),
		("i64", "i64"),
		("Vec", "Vec"),
		("1.cmp(2)", "1.cmp(2)"),
		(
			"[b\"a\", Some(#{k: 'c'}), (1u64, 1.5)]",
			"[b\"a\", Some(#{k: 'c'}), (1u64, 1.5)]",
		),
	] {
		holds(&format!("const A = {body};"), expected);
	}
	for (body, name) in [
		("Ok(1)", "Result"),
		("0..3", "Range"),
		("[1].iter()", "Iter"),
	] {
		fails(&format!("const A = {body};"), name);
		fails(
			&format!("const A = {body};"),
			"can't be converted to a constant value",
		);
	}
	fails(
		"struct P { x } const A = P { x: 1 };",
		"can't be converted to a constant value",
	);
	holds("struct P { x } const A = P { x: 1 }.x;", "1");
}

#[test]
fn a_wrong_number_of_arguments() {
	let text = "Wrong number of arguments 1, expected 0";
	fails("const fn f() { 1 } const A = f(1);", text);
	fails(
		"const fn f() { 1 } const fn g() { f(1) } const A = g();",
		text,
	);
	holds(
		"const fn f() { 1 } const A = if false { f(1) } else { 2 };",
		"2",
	);
}

/// A constant that does not end or is too large is an error.
#[test]
#[cfg_attr(miri, ignore = "Miri: loops of millions of steps; native CI runs it")]
fn bounds() {
	fails("const A = loop {};", "budget");
	fails("const fn f() { f() } const A = f();", "");
	fails(
		"const A = { let v = []; for i in 0..70000 { v.push(i); } v };",
		"too large to be a constant",
	);
	fails(
		"const A = { let v = []; for _ in 0..200 { v = [v]; } v };",
		"too large to be a constant",
	);
}

/// A string that occurs often in a value is written each time.
#[test]
#[cfg_attr(miri, ignore = "Miri: loops of millions of steps; native CI runs it")]
fn bytes_of_all_constants() {
	let text = "const fn text(n) { let s = \"0123456789abcdef\"; for _ in 0..n { s = s + s; } s }";
	let same = "let v = []; for _ in 0..4000 { v.push(s); } v }";
	let limit = "limit is 64 MiB";
	fails(
		&format!("{text} const A = {{ let s = text(12); {same};"),
		limit,
	);
	let large = (0..5)
		.map(|n| format!("const B{n} = text(20);"))
		.collect::<String>();
	let used = "[B0.len(), B1.len(), B2.len(), B3.len(), B4.len()]";
	fails(&format!("{text} {large} const A = {used};"), limit);
	holds(&format!("{text} const A = text(20).len();"), "16 * 1048576");
}

/// Work is a poor bound of memory: a string that doubles takes little work.
#[test]
#[cfg_attr(miri, ignore = "Miri: copies of millions of bytes; native CI runs it")]
fn memory_of_one_constant() {
	let text = "const fn text(n) { let s = \"0123456789abcdef\"; for _ in 0..n { s = s + s; } s }";
	fails(
		&format!("{text} const A = text(40).len();"),
		"takes too much memory, limit is 256 MiB",
	);
	// In ordinary code it is left to run.
	let (ok, diagnostics) = compile(&format!(
		"{text} pub fn main() {{ if false {{ text(40).len(); text(40); }} }}"
	));
	assert!(ok, "{diagnostics}");
}

/// What a call in ordinary code takes does not count, only its value does.
#[test]
#[cfg_attr(miri, ignore = "Miri: loops of millions of steps; native CI runs it")]
fn bytes_of_arguments_are_given_back() {
	let text = "const fn text(n) { let s = \"0123456789abcdef\"; for _ in 0..n { s = s + s; } s }";
	let (ok, diagnostics) = compile(&format!(
		"{text} const fn length(s) {{ s.len() }} const A = text(19); const B = text(19); pub fn main() {{ [{} B.len()] }}",
		"length(A), ".repeat(8)
	));
	assert!(ok, "{diagnostics}");
}

/// Calls that take long are left to run, and cost the compiler a fixed amount.
#[test]
#[cfg_attr(miri, ignore = "Miri: loops of millions of steps; native CI runs it")]
fn work_of_all_calls() {
	let calls = "spin();".repeat(2000);
	let (ok, diagnostics) = compile(&format!(
		"const fn spin() {{ loop {{}} }} pub fn main() {{ if false {{ {calls} }} }}"
	));
	assert!(ok, "{diagnostics}");
}

#[test]
fn values_that_stand_alone() {
	use crate as rune;
	use crate::runtime::{ConstValueBuf, Inline, TypeHash};
	let some = crate::Hash::type_hash(crate::item!(::std::option::Option::Some));
	let option = Option::<crate::runtime::Value>::HASH;
	let number = || ConstValueBuf::from(Inline::Signed(1));
	let list = || {
		ConstValueBuf::instance(crate::runtime::Vec::HASH, crate::Hash::EMPTY, [number()]).unwrap()
	};
	assert!(super::stands_alone(&number()));
	assert!(super::stands_alone(&ConstValueBuf::string("a").unwrap()));
	let wrapped = ConstValueBuf::instance(option, some, [number()]).unwrap();
	assert!(super::stands_alone(&wrapped));
	assert!(!super::stands_alone(&list()));
	let wrapped = ConstValueBuf::instance(option, some, [list()]).unwrap();
	assert!(!super::stands_alone(&wrapped));
}

/// An error is put where it happened, or at the call when it happened in
/// another file.
#[test]
fn places_of_errors() {
	let (ok, diagnostics) = compile("const fn f(x,y){x} const A=f(1/0,Some(1)+1);pub fn main(){A}");
	assert!(
		!ok && diagnostics.contains("span: 29:32") && diagnostics.contains("Division by zero"),
		"{diagnostics}"
	);
	let context = crate::Context::with_default_modules().unwrap();
	// The function that failed is named, and not the one that called it. What
	// lowering refuses has the place of the call too.
	for (helpers, parts) in [
		(
			&["const fn f(){1/0}"][..],
			&["in constant function `f`", "Division by zero"][..],
		),
		(
			&["const fn f(){g()}", "const fn g(){1/0}"],
			&["in constant function `g`", "Division by zero"],
		),
		(
			&["const fn f(){const fn g(){1/0} g()}"],
			&["::g`", "Division by zero"],
		),
		(
			&["const fn f(){                                   return 1; 1 = 2;}"],
			&["constant expressions of this form"],
		),
	] {
		let mut sources = crate::Sources::new();
		for source in helpers.iter().chain(&["const A=f();pub fn main(){A}"]) {
			sources
				.insert(crate::Source::new("part", source).unwrap())
				.unwrap();
		}
		let mut diagnostics = crate::Diagnostics::new();
		assert!(frontend::compile(&mut sources, &context, &mut diagnostics, 0).is_err());
		let diagnostics = format!("{:?}", diagnostics.diagnostics());
		let place = format!("source_id: {}", helpers.len());
		for part in [place.as_str(), "span: 8:11"]
			.into_iter()
			.chain(parts.iter().copied())
		{
			assert!(
				diagnostics.contains(part),
				"{helpers:?} {part}: {diagnostics}"
			);
		}
	}
}
