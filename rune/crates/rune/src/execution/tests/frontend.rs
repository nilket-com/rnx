//! Local source-to-core construction tests, not the reviewed A-E conformance run.

use crate::execution::{
	error::{ErrorKind, Refusal},
	execute::Executor,
	frontend,
	heap::{Limits, Store},
	value::Value,
};
use crate::{Context, Diagnostics, Hash, Source, Sources};
use std::string::ToString;

fn run(text: &str, args: &[Value]) -> Value {
	let context = Context::with_default_modules().unwrap();
	let mut sources = Sources::new();
	sources.insert(Source::memory(text).unwrap()).unwrap();
	let mut diagnostics = Diagnostics::new();
	let program = frontend::compile(&mut sources, &context, &mut diagnostics, 7).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(Limits {
		entries: 256,
		bytes: 65_536,
	})
	.unwrap();
	let result = Executor::new()
		.unwrap()
		.run_values(&program.code, &mut store, main, args, 10_000)
		.unwrap();
	assert_eq!(store.live_entries(), 0);
	result
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_arguments_locals_and_if() {
	assert_eq!(
		run(
			"pub fn main(n) { let x = n + 2; if x > 3 { x * 4 } else { 0 } }",
			&[Value::I64(5)]
		),
		Value::I64(28)
	);
	assert_eq!(
		run(
			"pub fn main(n) { let x = n + 2; if x > 3 { x * 4 } else { 0 } }",
			&[Value::I64(0)]
		),
		Value::I64(0)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn direct_arithmetic_operands_keep_snapshot_and_live_local_rules() {
	assert_eq!(
		run("pub fn main(x) { -x + x }", &[Value::I64(7)]),
		Value::I64(0)
	);
	assert_eq!(
		run(
			"pub fn main() { let x = 3; let y = x + { x = 7; x }; y * 10 + x }",
			&[]
		),
		Value::I64(107)
	);
	assert_eq!(
		run("pub fn main() { let x = 3; ({ x = 7; 2 }) + x }", &[]),
		Value::I64(9)
	);
	assert_eq!(
		run("pub fn main() { let x = 3; x + x; x + 1 }", &[]),
		Value::I64(4)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_forward_and_recursive_functions() {
	assert_eq!(
		run(
			"pub fn main() { add(20, recurse(2)) } fn add(a,b) { a + b } fn recurse(n) { if n == 0 { 20 } else { recurse(n-1) + 1 } }",
			&[]
		),
		Value::I64(42)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn captured_closures_use_hidden_arguments_and_activation_local_scalars() {
	assert_eq!(
		run(
			"pub fn main() { let n = 0; let f = || { n += 1; n }; let a = f(); let b = f(); a * 100 + b * 10 + n }",
			&[]
		),
		Value::I64(110)
	);
	assert_eq!(
		run(
			"fn make(n) { || n } pub fn main() { let f = make(7); f() }",
			&[]
		),
		Value::I64(7)
	);
	assert_eq!(
		run(
			"pub fn main() { let v = [1]; let f = || { v[0] += 1; v[0] }; let a = f(); let b = f(); a * 100 + b * 10 + v[0] }",
			&[]
		),
		Value::I64(233)
	);
	assert_eq!(
		run(
			"pub fn main() { let year = 2024; [2023, 2024, 2025].iter().any(|y| y == year) }",
			&[]
		),
		Value::Bool(true)
	);
	assert_eq!(
		run(
			"pub fn main() { let n = 1; let f = || n; if f is std::ops::Function { 1 } else { 0 } }",
			&[]
		),
		Value::I64(1)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_vector_alias_and_short_circuit() {
	assert_eq!(
		run(
			"pub fn main() { let a = [1,2]; let b = a; b[0] = 42; a[0] }",
			&[]
		),
		Value::I64(42)
	);
	assert_eq!(
		run("pub fn main() { false && (1 / 0 == 0) }", &[]),
		Value::Bool(false)
	);
	assert_eq!(
		run("pub fn main() { true || (1 / 0 == 0) }", &[]),
		Value::Bool(true)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn construction_admits_a_format_constant_indexing_and_a_closure() {
	assert_eq!(
		run("const A=[42];const B=A[0];pub fn main(){B}", &[]),
		Value::I64(42)
	);
	assert_eq!(
		run("pub fn main() { format!(\"{:x}\",42) == \"2a\" }", &[]),
		Value::Bool(true)
	);

	assert_eq!(
		run(
			"pub fn main(){let n=7;let f=||n;f()}\npub fn c11b_reuse(){7}",
			&[]
		),
		Value::I64(7)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_restricted_scalar_constants() {
	assert_eq!(
		run(
			"const A = 20; const B = A + 1; pub fn main() { B * 2 }",
			&[]
		),
		Value::I64(42)
	);
	assert_eq!(
		run("const A = false && (1 / 0 == 0); pub fn main() { A }", &[]),
		Value::Bool(false)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_loops_break_continue_and_labels() {
	assert_eq!(
		run(
			"pub fn main() { let n=0; let sum=0; while n<10 { n+=1; if n==5 { continue; } sum+=n; } sum }",
			&[]
		),
		Value::I64(50)
	);
	assert_eq!(
		run(
			"pub fn main() { let n=0; let result='outer: loop { n+=1; loop { if n==3 { break 'outer 42; } else { continue 'outer; } } }; result }",
			&[]
		),
		Value::I64(42)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_allowlisted_methods_and_type_operations() {
	assert_eq!(
		run(
			"pub fn main() { let a = [1]; let b = a.clone(); b.push(2); a.len()*10+b.len() }",
			&[]
		),
		Value::U64(12)
	);
	assert_eq!(
		run(
			"pub fn main() { let a=\"a\"; let b=a; a+=\"b\"; b==\"ab\" }",
			&[]
		),
		Value::Bool(true)
	);
	assert_eq!(
		run("pub fn main() { (42 as f64) is f64 }", &[]),
		Value::Bool(true)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_bundle_outlives_frontend_and_keeps_revision() {
	let context = Context::with_default_modules().unwrap();
	let mut sources = Sources::new();
	let text = "pub fn main(n) { n / 0 }";
	sources
		.insert(Source::new("cell-2.rn", text).unwrap())
		.unwrap();
	let mut diagnostics = Diagnostics::new();
	let program = frontend::compile(&mut sources, &context, &mut diagnostics, 17).unwrap();
	drop(sources);
	assert_eq!(program.sources[0].name, "cell-2.rn");
	assert_eq!(program.sources[0].text, text);
	assert_eq!(program.sources[0].revision, 17);
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(Limits {
		entries: 32,
		bytes: 4096,
	})
	.unwrap();
	let error = Executor::new()
		.unwrap()
		.run_values(&program.code, &mut store, main, &[Value::I64(42)], 100)
		.unwrap_err();
	assert_eq!(error.error.kind, ErrorKind::DivisionByZero);
	let location = error.error.location.unwrap();
	assert_eq!(location.revision, 17);
	assert_eq!(
		&program.sources[0].text[location.start as usize..location.end as usize],
		"n / 0"
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_range_and_vector_for_cleanup() {
	assert_eq!(
		run(
			"pub fn main() { let sum=0; for n in 0..10 { if n==5 { continue; } sum+=n; } sum }",
			&[]
		),
		Value::I64(40)
	);
	assert_eq!(
		run(
			"pub fn main() { let sum=0; for n in [10,20,12] { sum+=n; } sum }",
			&[]
		),
		Value::I64(42)
	);
	assert_eq!(
		run(
			"pub fn main() { let a=[1,2]; for n in a { break; } a.push(42); a[2] }",
			&[]
		),
		Value::I64(42)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_vector_lease_conflict_unwinds_before_reuse() {
	let context = Context::with_default_modules().unwrap();
	let mut sources = Sources::new();
	sources
		.insert(Source::memory("pub fn main(a) { for n in a { a.push(n); } }").unwrap())
		.unwrap();
	let mut diagnostics = Diagnostics::new();
	let program = frontend::compile(&mut sources, &context, &mut diagnostics, 1).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(Limits {
		entries: 32,
		bytes: 4096,
	})
	.unwrap();
	let value = store
		.list(crate::execution::value::Type::Vec, &[Value::I64(7)])
		.unwrap();
	let failure = Executor::new()
		.unwrap()
		.run_values(&program.code, &mut store, main, &[value], 100)
		.unwrap_err();
	assert_eq!(failure.error.kind, ErrorKind::AccessConflict);
	assert!(failure.cleanup_error.is_none());
	store.push(value, Value::I64(42)).unwrap();
	store.release(value).unwrap();
	assert_eq!(store.live_entries(), 0);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_named_function_tokens_call_the_named_function() {
	assert_eq!(
		run(
			"fn add(a,b) { a+b } pub fn main() { let f=add; f(20,22) }",
			&[]
		),
		Value::I64(42)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_builtin_variants_and_question_propagation() {
	assert_eq!(run("pub fn main() { Ok(42)? }", &[]), Value::I64(42));
	assert_eq!(run("pub fn main() { Some(42)? }", &[]), Value::I64(42));

	for (text, tag, payload) in [
		(
			"fn f() { Err(7)? } pub fn main() { f()?; 42 }",
			crate::execution::value::Type::Result,
			Some(Value::I64(7)),
		),
		(
			"fn f() { None? } pub fn main() { f()?; 42 }",
			crate::execution::value::Type::Option,
			None,
		),
	] {
		let context = Context::with_default_modules().unwrap();
		let mut sources = Sources::new();
		sources.insert(Source::memory(text).unwrap()).unwrap();
		let mut diagnostics = Diagnostics::new();
		let program = frontend::compile(&mut sources, &context, &mut diagnostics, 1).unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		let mut store = Store::new(Limits {
			entries: 32,
			bytes: 4096,
		})
		.unwrap();
		let value = Executor::new()
			.unwrap()
			.run_values(&program.code, &mut store, main, &[], 100)
			.unwrap();
		assert_eq!(store.variant_parts(value).unwrap(), (tag, false, payload));
		store.release(value).unwrap();
		assert_eq!(store.live_entries(), 0);
	}
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_object_and_struct_shared_fields_and_outer_clone() {
	assert_eq!(
		run(
			"struct A { x } struct B { x } pub fn main() { let a=A { x:42 }; (a is A) && (a is not B) }",
			&[]
		),
		Value::Bool(true)
	);
	assert_eq!(
		run(
			"pub fn main() { let a=#{x: 1, inner: [2]}; let b=a; b.x=4; let c=a.clone(); c.x=10; c.inner[0]=3; a.x+a.inner[0]+c.x }",
			&[]
		),
		Value::I64(17)
	);
	assert_eq!(
		run(
			"struct Row { amount, count } pub fn main() { let a=Row { count: 2, amount: 40 }; let b=a; b.count=3; a.amount+a.count }",
			&[]
		),
		Value::I64(43)
	);
	assert_eq!(
		run(
			"pub fn main() { let a=(1,2); let b=a; b.0=40; a.0+a.1 }",
			&[]
		),
		Value::I64(42)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_assignment_preserves_target_and_rhs_evaluation_order() {
	assert_eq!(
		run("pub fn main() { let n=1; n += { n=10; 2 }; n }", &[]),
		Value::I64(12)
	);
	assert_eq!(
		run(
			"pub fn main() { let a=[1]; let b=[2]; let target=a; target[0] = { target=b; 42 }; a[0]*10+b[0] }",
			&[]
		),
		Value::I64(52)
	);

	// A call target is materialized before the RHS and keeps the earlier handle.
	assert_eq!(
		run(
			"fn identity(x) { x } pub fn main() { let a=[1]; let b=[2]; let target=a; identity(target)[0] = { target=b; 42 }; a[0]*10+b[0] }",
			&[]
		),
		Value::I64(422)
	);

	// The source-reviewed adjacent-shape reference follow-up confirms this too.
	assert_eq!(
		run(
			"pub fn main() { let a=#{x:1}; let b=#{x:2}; let target=a; target.x = { target=b; 42 }; a.x*10+b.x }",
			&[]
		),
		Value::I64(52)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn candidate_local_program() {
	assert_eq!(
		run(
			"const A=21; pub fn main() { let r=#{value:A}; helper(r.value)*2 } fn helper(n) { let sum=0; for x in [n] { sum+=x; } sum }",
			&[]
		),
		Value::I64(42)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn a_repeated_name_keeps_its_last_value() {
	for text in [
		"pub fn main() { let (a, a) = (1, 2); a }",
		"pub fn main() { let [a, a] = [1, 2]; a }",
		"pub fn main() { let #{x: a, y: a} = #{y: 2, x: 1}; a }",
		"fn last(a, a) { a } pub fn main() { last(1, 2) }",
		"pub fn main() { let last = |(a, a)| a; last((1, 2)) }",
		"pub fn main() { let n = 0; for (a, a) in [(1, 2)] { n = a; } n }",
		"pub fn main() { match (1, 2) { (a, a) => a } }",
	] {
		assert_eq!(run(text, &[]), Value::I64(2), "{text}");
	}
}

#[test]
fn a_custom_macro_at_the_builtin_path_is_not_trusted() {
	use crate::alloc::prelude::*;
	use std::sync::{
		atomic::{AtomicUsize, Ordering},
		Arc,
	};

	let calls = Arc::new(AtomicUsize::new(0));
	let seen = calls.clone();
	let mut context = Context::new();
	let mut module = crate::Module::with_crate_item("std", ["fmt"]).unwrap();
	module
		.macro_(
			"format",
			move |_: &mut crate::macros::MacroContext<'_, '_, '_>,
			      input: &crate::macros::TokenStream| {
				seen.fetch_add(1, Ordering::SeqCst);
				Ok(input.try_clone()?)
			},
		)
		.unwrap();
	context.install(module).unwrap();
	let mut sources = Sources::new();
	sources
		.insert(Source::memory("pub fn main() { ::std::fmt::format!(\"{}\",42) }").unwrap())
		.unwrap();
	assert!(frontend::compile(&mut sources, &context, &mut Diagnostics::new(), 1).is_err());
	assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn trusted_format_expansion_checks_constant_strings_and_precision() {
	assert_eq!(
		run(r#"const F="{}"; pub fn main(){format!(F,42).len()}"#, &[]),
		Value::U64(2)
	);
	let context = Context::with_default_modules().unwrap();
	for (text, message) in [
		(
			"const F=42; pub fn main() { format!(F,42) }",
			"Expected type `std::string::String` but found `std::i64`",
		),
		(
			"fn f() { \"{}\" } pub fn main() { format!(f(),42) }",
			"cannot be called in a constant context",
		),
		(
			"pub fn main() { format!(\"{:.*}\",2,1.25) }",
			"a precision taken from an argument",
		),
	] {
		let mut sources = Sources::new();
		sources.insert(Source::memory(text).unwrap()).unwrap();
		let mut diagnostics = Diagnostics::new();
		assert!(frontend::compile(&mut sources, &context, &mut diagnostics, 1).is_err());
		assert!(
			diagnostics.diagnostics().iter().any(|d| match d {
				crate::diagnostics::Diagnostic::Fatal(error) => error.to_string().contains(message),
				_ => false,
			}),
			"missing refusal: {message}"
		);
	}
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn deferred_local_index_and_compound_assignment_regressions() {
	check_deferred_lifetimes();
	for (source, expected) in [
		(
			"pub fn main() { let v=[0,0]; let i=0; v[i]={i=1;100}; v[0]*1000+v[1] }",
			100,
		),
		(
			"pub fn main() { let v=[0,0]; let w=[0,0]; let orig=v; let i=0; v[i]={v=w;i=1;100}; orig[0]*1000000+orig[1]*10000+w[0]*1000+w[1] }",
			100,
		),
		(
			"pub fn main() { let v=[1]; let w=[0]; let orig=v; v[0]+={v=w;100}; orig[0]*1000+w[0] }",
			1100,
		),
		(
			"pub fn main() { let o=#{x:1}; let p=#{x:0}; let orig=o; o.x+={o=p;100}; orig.x*1000+p.x }",
			1100,
		),
		(
			"fn key(counter) { counter[0]+=1; 0 } pub fn main() { let n=[0]; let v=[1]; v[key(n)]+=2; n[0]*100+v[0] }",
			103,
		),
		(
			"fn identity(v) { v } pub fn main() { let a=[1]; let b=[0]; let target=a; identity(target)[0]+={target=b;100}; a[0]*1000+b[0] }",
			101000,
		),
	] {
		assert_eq!(run(source, &[]), Value::I64(expected));
	}
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn source_literal_formatting_uses_core_renderer() {
	assert_eq!(
		run(
			"pub fn main() { format!(\"{} {:?}\",42,[1,2]) == \"42 [1, 2]\" }",
			&[]
		),
		Value::Bool(true)
	);
	assert_eq!(
		run(
			"pub fn main() { let x=42; `value=${x}` == \"value=42\" }",
			&[]
		),
		Value::Bool(true)
	);
	assert_eq!(
		run(
			"pub fn main() { format!(\"{:?}\",Some('a')) == \"Some('a')\" }",
			&[]
		),
		Value::Bool(true)
	);
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn all_template_arguments_run_before_a_format_error() {
	let context = Context::with_default_modules().unwrap();
	let mut sources = Sources::new();
	sources
		.insert(Source::memory("pub fn main(n) { format!(\"{} {}\",(),{ n[0]+=1; 1 }) }").unwrap())
		.unwrap();
	let program = frontend::compile(&mut sources, &context, &mut Diagnostics::new(), 7).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let n = store
		.list(crate::execution::value::Type::Vec, &[Value::I64(0)])
		.unwrap();
	let failure = Executor::new()
		.unwrap()
		.run_values(&program.code, &mut store, main, &[n], 1000)
		.unwrap_err();
	assert_eq!(failure.error.kind, ErrorKind::Type);
	assert_eq!(store.get(n, 0).unwrap(), Value::I64(1));
	assert_eq!(store.live_entries(), 1);
	store.release(n).unwrap();
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn named_refusals_keep_source_revision_and_syntax_span() {
	let context = Context::with_default_modules().unwrap();
	for (body, operation, syntax) in [
		("match n { Ok(1.0) => 1, _ => 0 }", "Match", "match"),
		("let f = async { 42 }; 0", "AsyncBlock", "async"),
	] {
		let text = format!("pub fn main(n) {{ {body} }}");
		let mut sources = Sources::new();
		sources.insert(Source::memory(&text).unwrap()).unwrap();
		let mut diagnostics = Diagnostics::new();
		let error = frontend::compile(&mut sources, &context, &mut diagnostics, 91)
			.err()
			.unwrap();
		assert_eq!(error.kind, ErrorKind::Unsupported);
		assert_eq!(error.operation, operation);
		assert_eq!(error.refusal.unwrap().name(), operation);
		let at = error.location.unwrap();
		assert_eq!(at.source, 0);
		assert_eq!(at.revision, 91);
		assert!(
			text[at.start as usize..at.end as usize].contains(syntax),
			"{operation}: {:?}",
			&text[at.start as usize..at.end as usize]
		);
	}
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn unadmitted_native_call_is_refused_at_its_call_site() {
	let mut context = Context::with_default_modules().unwrap();
	let mut module = crate::Module::with_item(["host"]).unwrap();
	module.function("forbidden", || 42i64).build().unwrap();
	context.install(module).unwrap();

	for body in ["host::forbidden()", "let f = host::forbidden; f()"] {
		let text = format!("pub fn main() {{ {body} }}");
		let mut sources = Sources::new();
		sources.insert(Source::memory(&text).unwrap()).unwrap();
		let mut diagnostics = Diagnostics::new();
		let error = frontend::compile(&mut sources, &context, &mut diagnostics, 92)
			.err()
			.unwrap();
		assert_eq!(error.kind, ErrorKind::Unsupported);
		assert_eq!(error.operation, "Native");
		assert_eq!(error.refusal, Some(Refusal::Native));
		let at = error.location.unwrap();
		assert_eq!(at.revision, 92);
		assert!(text[at.start as usize..at.end as usize].contains("host::forbidden"));
	}
}

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: builds a std-module Context and compiles Rune source (minutes per build); native CI runs it; opt in with --ignored"
)]
fn type_tests_on_function_and_type_values_are_boolean() {
	assert_eq!(
		run(
			"pub fn main() { let f = foo; f is i64 } fn foo() { 42 }",
			&[]
		),
		Value::Bool(false)
	);
	assert_eq!(run("pub fn main() { i64 is i64 }", &[]), Value::Bool(false));
	assert_eq!(
		run("pub fn main() { i64 is not i64 }", &[]),
		Value::Bool(true)
	);
}

#[path = "closure_admissions.rs"]
mod closure_admissions;

#[test]
#[cfg_attr(
	miri,
	ignore = "Miri: source frontend; run via the exact constant inventory"
)]
fn materialized_constants_are_independent_and_release_their_storage() {
	assert_eq!(
		run(
			r#"
		const A=[#{a:(1,[2,3])}];
		const B=[A,A];
		const N=20+1;
		const S="x"+"y";
		pub fn main() {
			let x=B;
			x[0][0].a.1.push(4);
			let text=S; text.push('z');
			x[0][0].a.1.len()==3 && x[1][0].a.1.len()==2 &&
			B[0][0].a.1.len()==2 && A[0].a.1.len()==2 &&
			text=="xyz" && S=="xy" && N==21
		}
	"#,
			&[]
		),
		Value::Bool(true)
	);
}

fn grouped_program(text: &str) -> frontend::Program {
	let mut sources = Sources::new();
	sources.insert(Source::memory(text).unwrap()).unwrap();
	frontend::compile(
		&mut sources,
		&Context::with_default_modules().unwrap(),
		&mut Diagnostics::new(),
		7,
	)
	.unwrap()
}

#[derive(Clone, Copy, Debug)]
enum LocalExit {
	Run,
	Fuel(usize),
	Cancel(usize),
	CancelPaused,
	DropPaused,
}

fn check_deferred_lifetimes() {
	use ErrorKind::{AccessConflict, IndexOutOfBounds, Type};
	for (body, expected) in [
		("let x=[1];X[{x=[7];0}]", Ok(7)),
		("let x=[1];let y=x;X[0]={x=[2];9};100*x[0]+y[0]", Ok(901)),
		(
			"let x=[1];let z=x;let f=move || z;X[0]={x=[2];9};x[0]",
			Ok(9),
		),
		(
			"let x=[1];let z=x;let f=move || z;X[0]",
			Err(AccessConflict),
		),
		("let x=[1];X[0]={x=[];9};0", Err(IndexOutOfBounds)),
		("let x=[1];X[0]={x=2;9};0", Err(Type)),
		("let x=(1,2);X.0={x=(4,5);7};x.0", Ok(7)),
		("let x=#{a:2};X.a+={x=#{a:3};9};x.a", Ok(12)),
		("let x=#{a:2};X.a+={x=#{b:3};9};0", Err(IndexOutOfBounds)),
		(
			r#"let x=#{a:1};let k="a";X[K]+={x=#{b:2};k="b";9};x.b"#,
			Ok(11),
		),
		(
			r#"let x=#{a:1};let k="a";X[K]+={k="b";9};0"#,
			Err(IndexOutOfBounds),
		),
		(
			r#"let x=#{a:1};let k="a";let z=k;let f=move || z;X[K]={k="b";9};x.b"#,
			Ok(9),
		),
		("let x=[1];let k=0;loop{X[K]={x=[2];break;9};}x[0]", Ok(2)),
		(
			"let x=[1];let k=0;let i=0;while i<2{i+=1;X[K]={x=[i];continue;9};}x[0]",
			Ok(2),
		),
	] {
		for (receiver, key) in [("x", "k"), ("((x))", "(k)")] {
			let body = body.replace('X', receiver).replace('K', key);
			let source = std::format!("pub fn main(log){{{body}}}");
			let program = grouped_program(&source);
			for sliced in [false, true] {
				assert_eq!(
					run_local_exit(&program, 32, sliced, LocalExit::Run, 0),
					expected,
					"{source}"
				);
			}
		}
	}

	// Keep a third allocation live after rebinding the last owner. An
	// early copy of either the vector or string would need one more entry.
	for (body, cap) in [
		("let x=[1];X[0]={x=[2];let t=[3];t[0]};x[0]", 2),
		(
			r#"let x=#{a:1};let k="a";x[K]={k="b";let t=[3];t[0]};x.b"#,
			3,
		),
	] {
		for (receiver, key) in [("x", "k"), ("(x)", "((k))")] {
			let body = body.replace('X', receiver).replace('K', key);
			let program = grouped_program(&std::format!("pub fn main(log){{{body}}}"));
			for sliced in [false, true] {
				assert_eq!(
					run_local_exit(&program, cap - 1, sliced, LocalExit::Run, 0),
					Err(ErrorKind::StoreCapacity),
					"{body}"
				);
				assert_eq!(
					run_local_exit(&program, cap, sliced, LocalExit::Run, 0),
					Ok(3),
					"{body}"
				);
			}
		}
	}
	for grouped in [false, true] {
		for read in [false, true] {
			check_deferred_charge(grouped, read);
		}
	}
}

fn check_deferred_charge(grouped: bool, read: bool) {
	use crate::execution::code::Op;
	let (x, k) = if grouped { ("(x)", "(k)") } else { ("x", "k") };
	let filler = "1;".repeat(260);
	let body = if read {
		std::format!(r#"{x}[{{log[0]+=1;{filler}x=#{{b:9}};"b"}}]"#)
	} else {
		std::format!(r#"{x}[{k}]={{log[0]+=1;{filler}x=#{{b:2}};k="b";9}};x.b"#)
	};
	let source = std::format!(r#"pub fn main(log){{let x=#{{a:1}};let k="a";{body}}}"#);
	let program = grouped_program(&source);
	let f = program
		.code
		.function(program.function(Hash::type_hash(["main"])).unwrap())
		.unwrap();
	let mut charges = std::vec::Vec::new();
	for pc in 0..f.len() {
		if f.cached_ref(pc).unwrap().charged {
			charges.push(pc);
		}
	}
	assert_eq!(charges, [0, 257]);
	assert!(matches!(
		f.operation(257).unwrap(),
		Op::Literal {
			value: Value::I64(1),
			..
		}
	));
	if grouped {
		for local in if read {
			&["(x)"][..]
		} else {
			&["(x)", "(k)"][..]
		} {
			let start = source.find(local).unwrap() + 1;
			let pc = f
				.locations
				.iter()
				.position(|at| at.start as usize == start && at.end as usize == start + 1)
				.unwrap();
			let Op::Release { value } = f.operation(pc).unwrap() else {
				panic!("expected clean scratch at {pc}")
			};
			assert!(pc < 257);
			assert!((258..f.len())
				.any(|i| matches!(f.operation(i).unwrap(),Op::Release{value:v} if v==value)));
		}
	}
	for sliced in [false, true] {
		for tick in [0, 1] {
			assert_eq!(
				run_local_exit(&program, 16, sliced, LocalExit::Fuel(tick), tick as i64),
				Err(ErrorKind::FuelExhausted)
			);
			assert_eq!(
				run_local_exit(&program, 16, sliced, LocalExit::Cancel(tick), tick as i64),
				Err(ErrorKind::Cancelled)
			);
		}
		assert_eq!(
			run_local_exit(&program, 16, sliced, LocalExit::Run, 1),
			Ok(9)
		);
	}
	for exit in [LocalExit::CancelPaused, LocalExit::DropPaused] {
		assert_eq!(
			run_local_exit(&program, 16, true, exit, 1),
			Err(ErrorKind::Cancelled)
		);
	}
}

fn run_local_exit(
	program: &frontend::Program,
	entries: usize,
	sliced: bool,
	exit: LocalExit,
	writes: i64,
) -> Result<i64, ErrorKind> {
	use crate::execution::{
		execute::{cancel_at_charge_for_test, SliceOutcome},
		value::Type,
	};
	use core::num::NonZeroUsize;
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(Limits {
		entries: entries + 1,
		bytes: 65536,
	})
	.unwrap();
	let root = store.root_list(Type::Vec, &[&store.root_i64(0)]).unwrap();
	let log = store.import(&root).unwrap();
	let bytes = store.payload_bytes();
	let mut executor = Executor::new().unwrap();
	let args = [&root];
	let entry = executor.prepare(program, &mut store, main, &args).unwrap();
	let fuel = if let LocalExit::Fuel(n) = exit {
		n
	} else {
		100
	};
	if let LocalExit::Cancel(tick) = exit {
		cancel_at_charge_for_test(Some(tick));
	}
	let result = if sliced {
		let mut call = entry.start_sliced(fuel).unwrap();
		let mut paused = false;
		loop {
			match call.resume(NonZeroUsize::MIN) {
				SliceOutcome::Limited => {
					paused = true;
					match exit {
						LocalExit::CancelPaused => break Some(Err(call.cancel())),
						LocalExit::DropPaused => break None,
						_ => continue,
					}
				}
				SliceOutcome::Complete(output) => {
					if writes != 0 {
						assert!(paused);
					}
					break Some(Ok(output));
				}
				SliceOutcome::Failed(failure) => break Some(Err(failure)),
			}
		}
	} else {
		Some(entry.invoke(fuel))
	};
	cancel_at_charge_for_test(None);
	let actual = match result {
		Some(Ok(output)) => {
			let Value::I64(n) = store.import(&output).unwrap() else {
				panic!("expected integer")
			};
			store.root_release(output).unwrap();
			Ok(n)
		}
		Some(Err(failure)) => {
			assert!(failure.cleanup_error.is_none());
			if matches!(exit, LocalExit::Run) {
				assert!(failure.error.location.is_some());
			}
			Err(failure.error.kind)
		}
		None => {
			assert!(matches!(exit, LocalExit::DropPaused));
			Err(ErrorKind::Cancelled)
		}
	};
	assert!(executor.is_idle());
	assert_eq!(store.test_strong(log), 1);
	assert_eq!(store.get(log, 0).unwrap(), Value::I64(writes));
	assert_eq!((store.live_entries(), store.payload_bytes()), (1, bytes));
	store.root_release(root).unwrap();
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	let reuse = grouped_program("pub fn main(){42}");
	let result = executor
		.invoke(
			&reuse,
			&mut store,
			reuse.function(Hash::type_hash(["main"])).unwrap(),
			&[],
			1,
		)
		.unwrap();
	assert_eq!(store.import(&result).unwrap(), Value::I64(42));
	store.root_release(result).unwrap();
	assert!(executor.is_idle());
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	actual
}
