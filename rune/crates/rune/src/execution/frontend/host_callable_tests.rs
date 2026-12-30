use super::vector_sort_and_held::check;
use super::*;

#[test]
fn by_value_callbacks_take_the_payload_on_hit_and_miss_but_comparators_borrow() {
	for source in [
		"pub fn main(){let f=Vec::len;let g=f;let r=Ok([1,2]).map(f);if std::is_readable(g){0}else{r.unwrap() as i64}}",
		"pub fn main(){let f=Vec::len;let g=f;let r=Result::map(Err(4),f);if std::is_readable(g){0}else{match r{Err(x)=>x,_=>0}}}",
		"pub fn main(){let f=Vec::len;let g=f;let r=[[3]].iter().map(f).collect::<Vec>();if std::is_readable(g){0}else{r[0] as i64}}",
		"pub fn main(){let f=i64::cmp;let g=f;let v=[2,1];v.sort_by(f);if std::is_readable(g){v[0]}else{0}}",
		"pub fn main(){let f=Vec::len;let g=f.clone();drop(f);if std::is_readable(f){0}else{g([1,2]) as i64}}",
	] {
		check(source);
	}
}

#[test]
fn qualified_receivers_include_unit_and_concrete_iterator_generics() {
	for source in [
		"pub fn main(){std::tuple::Tuple::len(()) as i64}",
		"pub fn main(){let f=i64::clone;f(-3)}",
		"pub fn main(){let f=std::ops::RangeIter::<u64>::next;f((1u64..3u64).iter()).unwrap() as i64}",
		"pub fn main(){let f=std::string::Split::<char>::count;f(\"x.y\".split('.')) as i64}",
		"pub fn main(){let f=Vec::cmp;if f([1],[2])==std::cmp::Ordering::Less{1}else{0}}",
		"pub fn main(){let f=String::push;let s=String::new();f(s,'é');s.len() as i64}",
	] {
		check(source);
	}
}

#[test]
fn a_function_value_of_a_method_needs_no_known_argument() {
	for source in [
		"pub fn main(){let f=Vec::resize;let v=[1];f(v,3,0);v.len() as i64}",
		"pub fn main(){let f=String::split;f(\"a,b\",\",\").count() as i64}",
		"pub fn main(){let f=std::slice::Iter::map;f([1,2].iter(),|x|x+1).sum::<i64>()}",
		"pub fn main(){let f=std::string::Chars::skip;f(\"abc\".chars(),1).count() as i64}",
		"pub fn main(){let f=std::string::Split::<char>::take;f(\"a.b.c\".split('.'),2).count() as i64}",
		"pub fn main(){let f=std::iter::Skip::count;f([1,2,3].iter().skip(1)) as i64}",
		"pub fn main(){let f=std::iter::Take::collect::<Vec>;f([4,5,6].iter().take(2))[1]}",
		"pub fn main(){let f=std::iter::Map::sum::<i64>;f([4,5].iter().map(|x|x*2))}",
		"pub fn main(){std::iter::Rev::collect::<Vec>([4,5].iter().rev())[0]}",
	] {
		check(source);
	}
}
#[test]
fn host_functions_in_mixed_containers_callbacks_and_path_calls() {
	for source in [
		"fn id(x){x} pub fn main(){let n=2;let fs=[i64::abs,id,|x|x+n];let total=0;for f in fs {total+=f(-3)} total}",
		"pub fn main(){let f=Some;f(5).unwrap()}",
		"pub fn main(){let f=Vec::len;let v=[1,2];f(v) as i64+Vec::len(v) as i64}",
		"pub fn main(){[[0],[1,2]].iter().map(Vec::len).sum::<u64>() as i64}",
		"fn apply(f){[[2,3]].iter().map(f).sum::<u64>() as i64} pub fn main(){apply(Vec::len)}",
		"pub fn main(){let fs=[Vec::len];[[1,2]].iter().map(fs[0]).sum::<u64>() as i64}",
		"pub fn main(){let v=[3,1,2];let sort=Vec::sort;sort(v); v[0]}",
		"pub fn main(){use std::slice::Iter;let f=Iter::collect::<Vec>; f([4,5].iter())[0]}",
		"pub fn main(){use std::slice::Iter;let f=Iter::fold; f([4,5].iter(),0,|a,b|a+b)}",
	] {
		check(source);
	}
}

#[test]
fn iterator_callback_conversion_reports_the_native_argument_index() {
	use crate::execution::{
		execute::Executor,
		heap::{Limits, Store},
	};
	use crate::runtime::InvocationContext::BadArgument;
	use std::string::ToString;

	for (source, arg) in [
		("pub fn main(){[1].iter().filter(None).count()}", 1),
		("pub fn main(){let f=[None];[1].iter().fold(0,f[0])}", 2),
		(
			"pub fn main(){let f=std::slice::Iter::fold;f([1].iter(),0,None)}",
			2,
		),
		(
			"pub fn main(){let f=Vec::len;let g=f;drop(f);[[2]].iter().map(g).count()}",
			1,
		),
	] {
		let context = Context::with_default_modules().unwrap();
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(source).unwrap())
			.unwrap();
		let mut vm = crate::prepare(&mut sources)
			.with_context(&context)
			.build_vm()
			.unwrap();
		let stock = vm.call(["main"], ()).unwrap_err();
		let program = super::compile(&mut sources, &context, &mut Diagnostics::new(), 30).unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let mut executor = Executor::new().unwrap();
		let failure = executor
			.invoke(
				&program,
				&mut store,
				program.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				100000,
			)
			.unwrap_err();
		assert_eq!(
			failure.message(&program).to_string(),
			stock.to_string(),
			"{source}"
		);
		assert!(
			failure.invocation_context().eq(stock.invocation_context()),
			"{source}"
		);
		assert!(
			failure.invocation_context().eq([BadArgument { arg }]),
			"{source}"
		);
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[test]
fn qualified_reduction_over_an_open_cursor_obeys_the_work_budget() {
	use crate::execution::{
		error::ErrorKind,
		execute::Executor,
		heap::{Limits, Store},
	};
	const FUEL: usize = 256;
	let context = Context::with_default_modules().unwrap();
	for body in [
		"std::object::Iter::sum::<i64>((0..).iter())",
		"let f=std::object::Iter::sum::<i64>; f((0..).iter())",
	] {
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(std::format!("pub fn main(){{{body}}}")).unwrap())
			.unwrap();
		let mut vm = crate::prepare(&mut sources)
			.with_context(&context)
			.build_vm()
			.unwrap();
		let error = crate::runtime::budget::with(FUEL, || vm.call(["main"], ()))
			.call()
			.unwrap_err();
		assert!(error.is_budget_exhausted());
		let program = super::compile(&mut sources, &context, &mut Diagnostics::new(), 30).unwrap();
		for native in [false, true] {
			let mut store = Store::new(Limits::default()).unwrap();
			let mut executor = Executor::new().unwrap();
			executor.set_native_enabled(native);
			let failure = executor
				.invoke(
					&program,
					&mut store,
					program.function(Hash::type_hash(["main"])).unwrap(),
					&[],
					FUEL,
				)
				.unwrap_err();
			assert_eq!(failure.error.kind, ErrorKind::FuelExhausted);
			assert!(executor.is_idle());
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}

#[test]
fn reduction_failure_consumes_the_failing_item_and_leaves_the_tail() {
	use crate::execution::{
		execute::Executor,
		heap::{Limits, Store},
		value::Value,
	};
	use std::string::ToString;

	let context = Context::with_default_modules().unwrap();
	for (items, path) in [
		("[1, false, 37]", "std::object::Iter::sum::<i64>"),
		(
			"[9223372036854775807, 2, 37]",
			"std::object::Iter::product::<i64>",
		),
		("[-1, 37]", "std::object::Iter::product::<u64>"),
	] {
		for body in [
			std::format!("{path}(it)"),
			std::format!("let f={path}; f(it)"),
		] {
			let mut sources = Sources::new();
			let source = std::format!(
				"pub fn make(){{{items}.iter()}} pub fn consume(it){{{body}}} pub fn tail(it){{std::slice::Iter::next(it).unwrap()}}"
			);
			sources
				.insert(crate::Source::memory(source).unwrap())
				.unwrap();
			let mut vm = crate::prepare(&mut sources)
				.with_context(&context)
				.build_vm()
				.unwrap();
			let cursor = vm.call(["make"], ()).unwrap();
			let error = vm.call(["consume"], (cursor.clone(),)).unwrap_err();
			let tail = vm
				.call(["tail"], (cursor,))
				.unwrap()
				.as_integer::<i64>()
				.unwrap();
			assert_eq!(tail, 37);
			let program =
				super::compile(&mut sources, &context, &mut Diagnostics::new(), 30).unwrap();
			let id = |name: &str| program.function(Hash::type_hash([name])).unwrap();
			for native in [false, true] {
				let mut store = Store::new(Limits::default()).unwrap();
				let mut executor = Executor::new().unwrap();
				executor.set_native_enabled(native);
				let cursor = executor
					.invoke(&program, &mut store, id("make"), &[], 1000)
					.unwrap();
				let failure = executor
					.invoke(&program, &mut store, id("consume"), &[&cursor], 1000)
					.unwrap_err();
				assert_eq!(failure.message(&program).to_string(), error.to_string());
				let result = executor
					.invoke(&program, &mut store, id("tail"), &[&cursor], 1000)
					.unwrap();
				assert!(matches!(store.import(&result).unwrap(), Value::I64(n) if n == tail));
				store.root_release(result).unwrap();
				store.root_release(cursor).unwrap();
				assert!(executor.is_idle());
				assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			}
		}
	}
}

/// The text that `main` returns, or the message and the source text of its
/// error, on the legacy VM and in both native modes of the engine.
fn same_text(source: &str, context: &Context) {
	use crate::execution::{
		execute::Executor,
		heap::{Limits, Store},
	};
	use std::string::{String, ToString};
	let mut sources = Sources::new();
	sources
		.insert(crate::Source::memory(source).unwrap())
		.unwrap();
	let mut vm = crate::prepare(&mut sources)
		.with_context(context)
		.build_vm()
		.unwrap_or_else(|e| panic!("{source}: {e:?}"));
	let expected = match vm.call(["main"], ()) {
		Ok(value) => crate::from_value::<String>(value).unwrap(),
		Err(error) => {
			let at = error.first_location().unwrap();
			let debug = at.unit.debug_info().unwrap();
			let span = debug.instruction_at(at.ip).unwrap().span.range();
			let text = &source[span];
			std::format!("{} at {text}", error.into_kind())
		}
	};
	let program = super::compile(&mut sources, context, &mut Diagnostics::new(), 30)
		.unwrap_or_else(|e| panic!("{source}: {e:?}"));
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	for native in [false, true] {
		let mut store = Store::new(Limits::default()).unwrap();
		let mut executor = Executor::new().unwrap();
		executor.set_native_enabled(native);
		let found = match executor.run_values(&program.code, &mut store, main, &[], 100_000) {
			Ok(value) => {
				let text = store.format_value(value, false).unwrap().to_string();
				store.release(value).unwrap();
				text
			}
			Err(failure) => {
				assert!(failure.cleanup_error.is_none(), "{source}");
				let at = failure.error.location.expect("a located error");
				let text = &source[at.start as usize..at.end as usize];
				let message = std::format!("{} at {text}", failure.error.message(&program));
				// The VM itself does not know the name of a missing method.
				match message.split_once(" method named `") {
					Some((head, rest)) => {
						let (_, tail) = rest.split_once('`').unwrap();
						std::format!("{head} matching method{tail}")
					}
					None => message,
				}
			}
		};
		assert_eq!(found, expected, "{source}");
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

/// Each expression in turn, after `setup`, as the text of `{:?}`.
fn same_values(setup: &str, expressions: &[&str]) {
	let context = Context::with_default_modules().unwrap();
	for expression in expressions {
		let source = std::format!(
			"struct S {{ x }} struct T(a, b); struct E; fn gone() {{ let o = [1]; drop(o); o }} \
			 pub fn main() {{ {setup} let r = {expression}; format!(\"{{:?}}\", r) }}"
		);
		same_text(&source, &context);
	}
}

#[test]
#[cfg_attr(miri, ignore = "compiles many programs")]
fn a_library_method_by_its_path_is_the_method() {
	same_values(
		"let v = [3, 1, 2]; let o = #{a: 1, b: 2};",
		&[
			"Option::ok_or(None, 1)",
			"Option::ok_or(1, 1)",
			"Option::ok_or(None)",
			"Option::ok_or(gone(), 1)",
			"Result::and_then(Ok(1), |x| Err(x))",
			"String::lt(\"a\", \"b\")",
			"i64::max(1, 2)",
			"Vec::is_empty(v)",
			"Vec::iter(v).rev().collect::<Vec>()",
			"std::iter::Rev::next(v.iter().rev())",
			"std::iter::Rev::next(v.iter())",
			"std::iter::Map::map(v.iter(), |x| x + 1).collect::<Vec>()",
			"std::iter::Map::into_iter(v)",
			"std::iter::Map::into_iter(gone())",
			"std::iter::Map::into_iter()",
			"{ let f = std::iter::Rev::into_iter; [f(1), f(v.iter()).count()] }",
			"std::iter::Skip::collect::<Vec>(v.iter().skip(1))",
			"std::iter::Filter::sum::<i64>(v.iter().filter(|x| x > 1))",
			"std::iter::Filter::sum::<i64>(1)",
			"[[1, 2], [3]].iter().map(Vec::len).collect::<Vec>()",
			"[Some(1), None].iter().map(Option::is_some).collect::<Vec>()",
			"{ let f = Vec::get; [f(v, 2), f(v, 9)] }",
			"{ let f = Vec::get; f(v) }",
			"std::object::Object::keys(o).collect::<Vec>()",
			"std::bytes::Bytes::len(b\"ab\")",
		],
	);
}

#[test]
#[cfg_attr(miri, ignore = "compiles many programs")]
fn the_free_comparisons_compare_like_elements() {
	let values = [
		"1",
		"2.5",
		"f64::NAN",
		"\"a\"",
		"()",
		"[1]",
		"[[1], 2]",
		"(1, \"a\")",
		"Some(1)",
		"#{a: 1}",
		"S { x: 1 }",
		"0..2",
		"gone()",
	];
	let mut calls = std::vec::Vec::new();
	for name in ["eq", "partial_eq", "cmp", "partial_cmp"] {
		for left in values {
			for right in values {
				calls.push(std::format!("std::ops::{name}({left}, {right})"));
			}
		}
	}
	let calls = calls.iter().map(|call| call.as_str());
	same_values("", &calls.collect::<std::vec::Vec<_>>());
	same_values(
		"let a = [1]; let b = [2];",
		&[
			"std::cmp::min(a, b)",
			"std::cmp::max(a, b)",
			"std::cmp::max(1, \"a\")",
			"std::ops::eq((1,), ([1], 2))",
			"std::ops::cmp(1)",
			"{ let f = std::ops::cmp; f(a, b) }",
			"[is_writable(a), is_writable(gone())]",
		],
	);
}

#[test]
#[cfg_attr(miri, ignore = "compiles many programs")]
fn the_keys_and_values_of_an_object_are_iterators() {
	same_values(
		"let o = #{b: 1, a: [2]};",
		&[
			"o.keys().collect::<Vec>()",
			"o.values().collect::<Vec>()",
			"o.keys().len()",
			"o.values().size_hint()",
			"o.keys().map(|k| k.len()).sum::<u64>()",
			"{ let k = o.keys(); [k.next(), k.next(), k.next(), k.next()] }",
			"{ let r = []; for k in o.keys() { r.push(k); } r }",
			"{ let v = o.values(); v.next(); v.next().unwrap().push(3); o.a }",
			"{ let k = o.keys(); o.c = 3; k.next() }",
			"{ let k = o.keys(); for _ in k {} o.c = 3; o }",
			"o.keys().rev()",
			"o.keys(1)",
			"[1].keys()",
			"{ let k = o.keys(); k is std::object::Keys }",
		],
	);
}

#[test]
#[cfg_attr(miri, ignore = "compiles many programs")]
fn an_error_names_the_type_before_the_moved_value() {
	same_values(
		"let g = gone();",
		&[
			"g == 1",
			"1 == g",
			"g == g",
			"[1] == g",
			"g < g",
			"g + 1",
			"1 + g",
			"g - 1",
			"!g",
			"g(1)",
			"g?",
			"\"a\" + g",
			"panic(g)",
			"(1..2) == g",
			"g as i64",
			"g.is_some()",
			"g.is_err()",
			"g.unwrap()",
			"g.unwrap_or(1)",
			"g.expect(\"a\")",
			"{ let o = Some(1); drop(o); o.unwrap() }",
			"{ let o = Some(1); drop(o); o.is_ok() }",
			"{ let o = Ok(1); drop(o); o.unwrap_or(1) }",
			"{ let s = \"a b\".split(\" \"); drop(s); s.skip(1).next() }",
			"{ let s = \"a b\".chars(); drop(s); let t = s.take(1); 1 }",
			"{ let s = \"a\"; drop(s); s + 1 }",
			"{ let s = \"a\"; drop(s); panic(s) }",
			"{ let s = \"a\"; drop(s); s += 1 }",
			"{ let s = \"a\"; drop(s); s += g }",
			"{ let s = \"a\"; s += g }",
			"{ let s = [\"a\"]; drop(s[0]); s[0] += 1 }",
			"{ let s = \"a\"; drop(s); s.0 }",
			"{ let s = \"a\"; drop(s); s.0 = 1 }",
			"{ let s = #{a: 1}; drop(s); s.0 = 1 }",
			"{ let s = 1..3; drop(s); s.0 = 1 }",
			"{ let s = Some(1); drop(s); s.0 = 1 }",
			"{ let s = std::ops::ControlFlow::Break(1); drop(s); s.0 = 1 }",
			"{ let s = std::ops::ControlFlow::Break(1); s.0 = 1 }",
			"{ let s = std::ops::ControlFlow::Break(1); [s.0, 2] }",
			"{ let s = std::ops::ControlFlow::Break(1); s[0] }",
			"{ let s = std::ops::ControlFlow::Break(1); drop(s); s[0] }",
			"{ let s = \"a\"; drop(s); s[0] }",
			"print(g)",
			"String::from(g)",
		],
	);
}

#[test]
#[cfg_attr(miri, ignore = "compiles many programs")]
fn a_field_that_a_type_does_not_have_is_missing_before_and_after_a_move() {
	let mut programs = std::vec::Vec::new();
	for value in [
		"std::ops::ControlFlow::Break(1)",
		"std::ops::ControlFlow::Continue(1)",
		"T(1, 2)",
		"E",
		"\"a\"",
		"#{a: 1}",
		"Some(1)",
		"(1, 2)",
	] {
		for access in ["v.0", "v.1", "v.5", "v.0 += 1", "v.1 += 1", "v.5 += 1"] {
			programs.push(std::format!("{{ let v = {value}; {access} }}"));
			programs.push(std::format!("{{ let v = {value}; drop(v); {access} }}"));
		}
	}
	for value in ["T(1, 2)", "E"] {
		for access in ["v.a", "v.a += 1", "v.a = 1"] {
			programs.push(std::format!("{{ let v = {value}; {access} }}"));
			programs.push(std::format!("{{ let v = {value}; drop(v); {access} }}"));
		}
	}
	let programs: std::vec::Vec<&str> = programs.iter().map(|p| p.as_str()).collect();
	same_values("", &programs);
}

#[test]
#[cfg_attr(miri, ignore = "compiles many programs")]
fn a_cast_to_a_type_that_is_no_number_fails_when_it_runs() {
	for target in [
		"Vec",
		"String",
		"bool",
		"S",
		"std::slice::Iter",
		"std::iter::Map",
	] {
		same_values(
			"let g = gone();",
			&[
				&std::format!("1 as {target}"),
				&std::format!("2.5 as {target}"),
				&std::format!("\"a\" as {target}"),
				&std::format!("[1].iter() as {target}"),
				&std::format!("g as {target}"),
				&std::format!("if false {{ 1 as {target} }} else {{ 2 }}"),
			],
		);
	}
}

#[test]
#[cfg_attr(miri, ignore = "compiles many programs")]
fn a_clone_of_a_closure_outlives_the_closure() {
	same_values(
		"let a = [1]; let f = |x| { a.push(x); a.len() };",
		&[
			"{ let g = f.clone(); drop(f); [g(2), g(3)] }",
			"{ let g = std::clone::clone(f); [g(2), f(3), a.len()] }",
			"{ let g = f.clone(); drop(g); f(2) }",
		],
	);
}

#[test]
#[cfg_attr(miri, ignore = "compiles many programs")]
fn iterators_and_control_flow_of_the_library() {
	same_values(
		"use std::ops::ControlFlow;",
		&[
			"std::iter::once(1).chain(std::iter::empty()).collect::<Vec>()",
			"std::iter::once([1]).next_back()",
			"std::iter::empty().next()",
			"ControlFlow::Break(1)",
			"match ControlFlow::Continue(2) { ControlFlow::Continue(x) => x, _ => 0 }",
			"ControlFlow::Break(1).0",
			"ControlFlow::Break(1).1",
			"[4].iter().nth(gone())",
			"{ let i = [4].iter(); drop(i); i.nth(0) }",
			"{ let i = [4].iter().filter(|x| true); drop(i); i.len() }",
		],
	);
}

#[test]
#[cfg_attr(miri, ignore = "compiles many programs")]
fn a_number_operator_by_its_path_converts_its_receiver() {
	let mut programs = std::vec::Vec::new();
	for ty in ["i64", "u64"] {
		for name in ["lt", "le", "gt", "ge", "eq", "ne", "partial_cmp"] {
			for receiver in ["1", "-1", "2u64", "18446744073709551615u64", "1.5", "\"a\""] {
				for other in ["1", "1u64", "\"a\"", "gone()"] {
					programs.push(std::format!("{ty}::{name}({receiver}, {other})"));
				}
			}
			programs.push(std::format!("{ty}::{name}(gone(), 1)"));
			programs.push(std::format!("{{ let f = {ty}::{name}; f(1u64, 1) }}"));
		}
	}
	same_values(
		"",
		&programs.iter().map(|p| &**p).collect::<std::vec::Vec<_>>(),
	);
}
