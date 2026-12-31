//! Values cross ordinary calls and captures. The shared runner compares
//! both executors and checks that all entries and bytes are released.
use super::held_iterator_tests::eval;
use crate::Context;
use std::format;
use std::string::String;

fn run(context: &Context, body: &str) -> String {
	let source = format!(
		"use std::num::{{Array,ArrayIter}};
		use std::mem::snapshot;
		fn pass(x) {{ x }}
		fn hold(x) {{ || x }}
		pub fn main() {{
			let a=Array::from_f64_vec([1.0,2.0]);
			{body}
		}}"
	);
	eval(&source, context)
}

#[test]
fn packed_values_cross_calls_and_share_owners() {
	let context = Context::with_default_modules().unwrap();
	for (body, expected) in [
		("let v=[a]; v[0][1]=7.0; pass(a)[1] as i64", "7"),
		(
			"let f=Array::filled; let b=pass(f(2,3)); let v=[b]; v[0][1]=4; b.to_vec()",
			"[3, 4]",
		),
		("let b=a; b=[7,8]; (b[0],a[1] as i64)", "(7, 2)"),
		("let it=pass(a).iter(); a[0]=9.0; it.sum() as i64", "11"),
		(
			"let it=hold(a.iter())(); let c=it.map(|x|x*2.0).collect(); c[1] as i64",
			"4",
		),
		(
			"let it=pass(a.iter()); it.zip(a).map(|p|p.0+p.1).sum() as i64",
			"6",
		),
		("let it=pass(a.iter()); it.sum_if(|x|x>1.0) as i64", "2"),
		("let f=ArrayIter::sum; f(pass(a.iter())) as i64", "3"),
		("a.dot(pass(a)) as i64", "5"),
		("let t=pass(i64); t.of_val()==Type::of_val(t)", "true"),
	] {
		assert_eq!(run(&context, body), expected, "{body}");
	}
}

#[test]
fn comparisons_name_the_array_on_either_side() {
	let context = Context::with_default_modules().unwrap();
	for (body, expected) in [
		(
			"std::ops::Range::le(1..3, pass(a))",
			"! Expected type `std::ops::Range` but found `std::num::Array`",
		),
		(
			"Vec::eq([1], pass(a))",
			"! Missing protocol function `INTO_ITER` for `std::num::Array`",
		),
		(
			"std::ops::partial_eq(a, ())",
			"! Cannot apply `PARTIAL_EQ` to `std::num::Array` and `std::tuple::Tuple`",
		),
		(
			"std::ops::partial_eq((), a)",
			"! Cannot apply `PARTIAL_EQ` to `std::tuple::Tuple` and `std::num::Array`",
		),
	] {
		assert_eq!(run(&context, body), expected, "{body}");
	}
}

/// The VM and both native modes agree on the message of a failure and on the
/// argument that failed.
fn assert_failure(source: &str, context: &Context) {
	use crate::execution::{
		execute::Executor,
		heap::{Limits, Store},
	};
	use std::string::ToString;
	use std::vec::Vec;
	let mut sources = crate::Sources::new();
	sources
		.insert(crate::Source::memory(source).unwrap())
		.unwrap();
	let mut vm = crate::prepare(&mut sources)
		.with_context(context)
		.build_vm()
		.unwrap();
	let expected = vm.call(["main"], ()).unwrap_err();
	let program = super::held_iterator_tests::compile(source, context);
	let main = program.function(crate::Hash::type_hash(["main"])).unwrap();
	for native in [false, true] {
		let mut store = Store::new(Limits::default()).unwrap();
		let mut executor = Executor::new().unwrap();
		executor.set_native_enabled(native);
		let failure = executor
			.invoke(&program, &mut store, main, &[], 100_000)
			.unwrap_err();
		assert_eq!(
			failure.message(&program).to_string(),
			expected.to_string(),
			"{source}"
		);
		assert_eq!(
			failure
				.invocation_context()
				.map(|c| format!("{c:?}"))
				.collect::<Vec<_>>(),
			expected
				.invocation_context()
				.map(|c| format!("{c:?}"))
				.collect::<Vec<_>>(),
			"{source}"
		);
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

/// Proven receivers and those of a helper fail alike.
#[test]
fn moved_arguments_match_the_vm() {
	let context = Context::with_default_modules().unwrap();
	for body in [
		"drop(a); a.len()",
		"drop(a); a.sum()",
		"drop(a); a.to_vec()",
		"drop(a); a.dot(b)",
		"drop(b); a.dot(b)",
		"drop(v); a.dot(v)",
		"drop(a); a[0]",
		"drop(a); a[0]=1.0",
		"drop(v); Array::from_f64_vec(v)",
		"drop(v); Array::from_i64_vec(v)",
		"drop(v); Array::from_bool_vec(v)",
		"let f=Array::from_f64_vec; drop(v); f(v)",
		"let f=Array::len; drop(a); f(a)",
		"let f=Array::dot; drop(b); f(a,b)",
		"let f=Array::dot; drop(a); f(a,b)",
		"let k=1.0; let f=|x|x+k; drop(f); a.iter().map(f)",
		"let k=1.0; let f=|x|x>k; drop(f); a.iter().sum_if(f)",
	] {
		for helper in [false, true] {
			let call = if helper { "run(a,b,v)" } else { body };
			let source = format!(
				"use std::num::Array;
				fn run(a,b,v) {{ {body} }}
				pub fn main() {{
					let v=[1.0,2.0]; let a=Array::from_f64_vec(v); let b=Array::from_f64_vec(v);
					{call}
				}}"
			);
			assert_failure(&source, &context);
		}
	}
}

/// The iterator of an array has five methods. A direct chain on it fails at the
/// first method that is not there, before any later argument is evaluated.
#[test]
fn a_chain_on_an_array_stops_at_the_first_missing_method() {
	let context = Context::with_default_modules().unwrap();
	let ends = [
		"I.count()",
		"I.next()",
		"I.take(0).count()",
		"I.take(0).next()",
		"I.take(0).collect::<Vec>()",
		"I.take(\"no\").count()",
		"I.skip(1).map({panic!(\"late\"); f}).count()",
		"I.enumerate().count()",
		"I.filter(5).count()",
		"I.filter_map(f).count()",
		"I.flat_map(f).count()",
		"I.chain([1].iter()).count()",
		"I.rev().count()",
		"I.map(f).count()",
		"I.map(f).next()",
		"I.map(f).take(0).count()",
		"I.map(5).count()",
		"I.fold(0,f)",
		"I.fold(panic!(\"first\"),f)",
		"I.reduce(f)",
		"I.find(f)",
		"I.all(f)",
		"I.any(5)",
		"I.map(f).any(f)",
		"I.sum::<f64>()",
		"I.map(f).product::<f64>()",
		"I.collect::<String>()",
		"for x in I {}",
		"for x in I.map(f) {}",
		"for x in I.take(0) {}",
		"let v=[]; v.extend(I)",
		"let v=[]; v.extend(I.map(f))",
		"let v=[]; v.extend(I.take(0))",
		"let v=std::collections::VecDeque::new(); v.extend(I.map(f))",
		"let v=std::bytes::Bytes::new(); v.extend(I.map(f))",
		"Vec::extend([],I.map(f))",
		"Vec::extend(std::collections::VecDeque::new(),I.map(f))",
	];
	for end in ends {
		for (before, iter) in [
			("", "a.iter()"),
			("", "same(a).iter()"),
			("let i=a.iter();", "i"),
			("let i=[1.0].iter(); i=same(a).iter();", "i"),
			("let i=a.iter(); drop(i);", "i"),
			("let i=same(a).iter().map(|x|x);", "i"),
			("let i=if k==1.0 {a.iter()} else {[1.0].iter()};", "i"),
		] {
			let body = end.replace('I', iter);
			assert_failure(
				&format!(
					"use std::mem::drop;
					fn same(x) {{ x }}
					pub fn main() {{
						let a=std::num::Array::filled(2,1.0); let k=1.0; let f=|x|x+k;
						{before} {body}
					}}"
				),
				&context,
			);
		}
	}
}

/// `map` takes the iterator of an array, so the arguments of a later method
/// find it moved.
#[test]
fn a_map_takes_its_iterator_before_later_arguments() {
	let context = Context::with_default_modules().unwrap();
	for use_again in [
		"drop(i)",
		"i.sum()",
		"for x in k {}",
		"panic!(\"{:?}\", std::mem::snapshot(k))",
	] {
		for chain in [
			"i.map(f).map({AGAIN; f}).count()",
			"i.map(f).take({AGAIN; 0}).count()",
			"i.map(f).fold({AGAIN; 0},|x,y|x)",
			"for x in i.map(f).map({AGAIN; f}) {}",
			"[].extend(i.map(f).map({AGAIN; f}))",
		] {
			let body = chain.replace("AGAIN", use_again);
			assert_failure(
				&format!(
					"use std::mem::drop;
					fn f(x) {{ x }}
					pub fn main() {{
						let i=std::num::Array::filled(2,1.0).iter(); let k=i;
						{body}
					}}"
				),
				&context,
			);
		}
	}
}

/// `Vec::extend` by its path takes no other collection, also for a chain
/// that is written in place.
#[test]
fn a_path_to_extend_checks_its_collection() {
	let context = Context::with_default_modules().unwrap();
	for target in ["VecDeque::new()", "HashSet::new()", "HashMap::new()"] {
		assert_failure(
			&format!(
				"use std::collections::{{HashMap,HashSet,VecDeque}};
				pub fn main() {{ Vec::extend({target},[1].iter().map(|x|x)) }}"
			),
			&context,
		);
	}
}

/// A move closure takes a proven array as it takes any other variable, even
/// where it never runs.
#[test]
fn a_moved_array_is_reported_before_the_program_starts() {
	use crate::execution::error::Refusal;
	let context = Context::with_default_modules().unwrap();
	for before in ["let f=move||a;", "if false{let f=move||a;}"] {
		for after in [
			"a.len()",
			"a.sum()",
			"a.dot(b)",
			"b.dot(a)",
			"a[0]",
			"a[0]=1.0",
			"(a)[0]=1.0",
			"a.to_vec()",
			"a.iter().sum()",
			"a.iter().map(|x|x*2.0).collect()",
			"a.iter().sum_if(|x|x>1.0)",
			"b.iter().zip(a.iter()).map(|(x,y)|x*y).sum()",
			"let c=a; c.len()",
		] {
			let source = format!(
				"pub fn main() {{
					let a=std::num::Array::filled(2,1.0); let b=std::num::Array::filled(2,1.0);
					{before} {after}
				}}"
			);
			let mut sources = crate::Sources::new();
			sources
				.insert(crate::Source::memory(&source).unwrap())
				.unwrap();
			let refused =
				super::compile_file(&mut sources, &context, &mut crate::Diagnostics::new(), 0);
			assert_eq!(
				refused.err().and_then(|e| e.refusal),
				Some(Refusal::FrontendDiagnostic),
				"{before} {after}"
			);
		}
	}
}

/// A right input that cannot be fused must send the whole chain through the
/// ordinary methods, before the left input has been evaluated.
#[test]
fn a_zip_takes_a_right_chain_with_ordinary_stages() {
	let context = Context::with_default_modules().unwrap();
	for (body, expected) in [
		(
			"a.iter().zip(a.iter().map(|x|{let y=x; y*2.0}).collect()).map(|(x,y)|x*y).sum() as i64",
			"10",
		),
		(
			"a.iter().zip(a.iter().map(|x|x+0.0).collect().iter().map(|x|{let y=x; y}).collect()).map(|(x,y)|x-y).collect().sum() as i64",
			"0",
		),
		(
			"let log=[]; let note=|n|{log.push(n); Array::from_f64_vec([1.0,2.0])}; \
			 note(1).iter().zip(note(2).iter().map(|x|{log.push(3); x}).collect()).map(|(x,y)|x+y).sum(); log",
			"[1, 2, 3, 3]",
		),
		(
			"a.iter().zip(a.iter().map(|x|{let y=x; y})).map(|(x,y)|x*y).sum()",
			"! Panicked: ArrayIter.zip requires an Array or an unmapped, unzipped ArrayIter",
		),
	] {
		assert_eq!(run(&context, body), expected, "{body}");
	}
}

#[test]
fn array_iter_conversion_and_second_take_match_the_library() {
	let context = Context::with_default_modules().unwrap();
	for (body, expected) in [
		(
			"Array::iter(1)",
			"! Expected `Any` type, but found `std::i64`",
		),
		(
			"let f=Array::iter; f(())",
			"! Expected `Any` type, but found `std::tuple::Tuple`",
		),
		(
			"Array::iter((1,2))",
			"! Expected type `std::num::Array` but found `std::tuple::Tuple`",
		),
		(
			"let i=a.iter(); let j=i; i.zip(j)",
			"! Cannot take the value: it has been moved",
		),
		(
			"let i=a.iter().map(|x|x); i.zip(i)",
			"! Panicked: ArrayIter.zip requires an unmapped, unzipped receiver",
		),
	] {
		assert_eq!(run(&context, body), expected, "{body}");
	}
}

/// A sort holds its vector, which is written and not moved.
#[test]
fn a_snapshot_during_a_sort_is_exclusive() {
	let context = Context::with_default_modules().unwrap();
	for name in ["v", "w"] {
		assert_eq!(
			run(
				&context,
				&format!(
					"let v=[2,1]; let w=v; let o=[];
					v.sort_by(|a,b|{{o.push(std::mem::snapshot({name})); a.cmp(b)}});
					(o[0],std::mem::snapshot({name}))"
				)
			),
			"(Some(Snapshot(-X000000)), Some(Snapshot(--000000)))"
		);
	}
}

#[test]
fn snapshot_records_access_at_the_call() {
	let context = Context::with_default_modules().unwrap();
	let body = r#"
		let v=[1];
		let before=snapshot(v).unwrap();
		let it=v.iter();
		let during=hold(snapshot(v).unwrap())();
		drop(it);
		let after=snapshot(v).unwrap();
		(before.is_writable(), during.shared() as i64, during.is_readable(),
		 during.is_writable(), after.is_writable(), snapshot(1))
	"#;
	assert_eq!(run(&context, body), "(true, 1, true, true, true, None)");
}

#[test]
fn consuming_visits_clean_up_on_errors() {
	let context = Context::with_default_modules().unwrap();
	for (body, message) in [
		("let i=pass(a.iter()); let j=i; i.sum(); j.sum()", "moved"),
		(
			"let i=pass(a.iter()); i.map(|x|{a[0]=9.0; x}).sum()",
			"read",
		),
		(
			"let i=pass(a.iter()); i.map(|x|{panic!(\"stop\")}).collect()",
			"stop",
		),
		(
			"let i=pass(a.iter()); i.map(|x|true).sum()",
			"must return an f64",
		),
		(
			"let i=pass(a.iter()); i.zip(Array::filled(1,1.0))",
			"equal lengths",
		),
		("let i=pass(a.iter()); i.sum_if(|x|1)", "must return a bool"),
	] {
		let text = run(&context, body);
		assert!(
			text.starts_with("! ") && text.contains(message),
			"{body} gave {text}"
		);
	}
}

#[test]
fn free_hash_matches_the_vm_in_one_process() {
	let context = Context::with_default_modules().unwrap();
	for expr in [
		"1",
		"-1",
		"1u64",
		"1.25",
		"-0.0",
		r#""héllo""#,
		r#"b"abc""#,
		"Some([1,2])",
		"None",
		"Ok((1,2))",
		r#"Err("bad")"#,
		r#"[("abc",b"xy"),(42, Some(1))]"#,
		"Key { n: 42 }",
		"Choice::A(7)",
	] {
		let source = format!(
			"struct Key {{ n }} enum Choice {{ A(x) }}
			 pub fn main() {{ let h=std::ops::hash; h({expr}) }}"
		);
		let mut sources = crate::Sources::new();
		sources
			.insert(crate::Source::memory(&source).unwrap())
			.unwrap();
		let mut vm = crate::prepare(&mut sources)
			.with_context(&context)
			.build_vm()
			.unwrap();
		let hash = crate::from_value::<u64>(vm.call(["main"], ()).unwrap()).unwrap();
		assert_eq!(eval(&source, &context), format!("{hash}"), "{expr}");
	}
}

#[test]
fn packed_visit_holds_both_inputs_only_during_callbacks() {
	let context = Context::with_default_modules().unwrap();
	let body = r#"
		let counts=[];
		let left=pass(a.iter());
		let right=pass(a.iter());
		let zipped=left.zip(right);
		let before=snapshot(a).unwrap();
		let result=zipped.map(|p|{
			counts.push(snapshot(a).unwrap().shared() as i64);
			p.0+p.1
		}).sum();
		let after=snapshot(a).unwrap();
		a[0]=7.0;
		(before.shared() as i64, counts, after.shared() as i64, result as i64)
	"#;
	assert_eq!(run(&context, body), "(0, [2, 2], 0, 6)");
}

#[test]
fn packed_long_chain_keeps_captures_and_collects_independent_storage() {
	let context = Context::with_default_modules().unwrap();
	let body = r#"
		let n=1.0;
		let i=pass(a.iter());
		let j=i.map(|x|x+n).map(|x|x+n).map(|x|x+n).map(|x|x+n).map(|x|x+n);
		a[1]=4.0;
		let b=pass(j).collect();
		a[0]=99.0;
		(b[0] as i64,b[1] as i64)
	"#;
	assert_eq!(run(&context, body), "(6, 9)");
}

#[test]
fn of_val_dispatches_by_receiver_and_checks_the_argument_count() {
	let context = Context::with_default_modules().unwrap();
	let source = r#"
		struct Local;
		impl Local { fn of_val(self){ 9 } }
		fn probe(v){ v.of_val() }
		pub fn main(){ (probe(i64)==Type::of_val(i64),probe(Local)) }
	"#;
	assert_eq!(eval(source, &context), "(true, 9)");
	for receiver in ["i64", "pass(i64)"] {
		for (args, given) in [("", 1), ("1", 2), ("1,2", 3), ("1,2,3", 4)] {
			let call = format!("{receiver}.of_val({args})");
			if given == 1 {
				assert_eq!(run(&context, &format!("{call}==Type::of_val(i64)")), "true");
			} else {
				let text = run(&context, &call);
				assert!(
					text.contains(&format!("Wrong number of arguments {given}, expected 1")),
					"{call} gave {text}"
				);
			}
		}
	}
}

#[test]
fn numeric_conversions_by_receiver_path_and_function() {
	let context = Context::with_default_modules().unwrap();
	let source = r#"
		fn float(x) { x.to::<f64>() }
		fn integer(x) { x.to::<i64>() }
		fn apply(f,x) { f(x) }
		pub fn main() {
			let s=i64::to::<f64>;
			let u=u64::to::<f64>;
			let i=f64::to::<i64>;
			(
				(-3).to::<f64>() == -3.0 && (4u64).to::<f64>() == 4.0 && (-2.75).to::<i64>() == -2,
				float(-3) == -3.0 && float(4u64) == 4.0 && integer(-2.75) == -2,
				i64::to::<f64>(3u64) == 3.0 && u64::to::<f64>(4) == 4.0 && f64::to::<i64>(2.75) == 2,
				apply(s,-3) == -3.0 && apply(u,4u64) == 4.0 && apply(i,-2.75) == -2,
				s(9007199254740993) == 9007199254740992.0 && u(18446744073709551615u64) == 18446744073709551616.0,
				i(f64::INFINITY) == 9223372036854775807 && i(-0.0) == 0 && i(f64::NAN) == 0
			)
		}
	"#;
	assert_eq!(
		eval(source, &context),
		"(true, true, true, true, true, true)"
	);
}

#[test]
fn numeric_conversion_argument_errors_are_runtime_errors() {
	let context = Context::with_default_modules().unwrap();
	for (path, method, wrong) in [
		(
			"i64::to::<f64>",
			"(1).to::<f64>",
			"Expected number type, but found `std::vec::Vec`",
		),
		(
			"u64::to::<f64>",
			"(1u64).to::<f64>",
			"Expected number type, but found `std::vec::Vec`",
		),
		(
			"f64::to::<i64>",
			"(1.0).to::<i64>",
			"Expected type `std::f64` but found `std::vec::Vec`",
		),
	] {
		for (body, message) in [
			(format!("{path}([])"), wrong),
			(format!("let f={path}; f([])"), wrong),
			(format!("let v=[]; drop(v); {path}(v)"), wrong),
			(
				format!("let f={path}; let v=[]; drop(v); apply(f,v)"),
				wrong,
			),
			(
				format!("{path}()"),
				"Wrong number of arguments 0, expected 1",
			),
			(
				format!("let f={path}; f()"),
				"Wrong number of arguments 0, expected 1",
			),
			(
				format!("{method}(1)"),
				"Wrong number of arguments 2, expected 1",
			),
			(
				format!("let f={path}; f(1,2)"),
				"Wrong number of arguments 2, expected 1",
			),
		] {
			let source = format!("fn apply(f,x){{ f(x) }} pub fn main(){{ {body} }}");
			let text = eval(&source, &context);
			assert!(
				text.starts_with("! ") && text.contains(message),
				"{body} gave {text}"
			);
		}
	}
	for body in [
		"u64::to::<f64>(-1)",
		"i64::to::<f64>(18446744073709551615u64)",
	] {
		let text = eval(&format!("pub fn main(){{ {body} }}"), &context);
		assert!(
			text.starts_with("! ") && text.contains("Failed to convert value"),
			"{body} gave {text}"
		);
	}
}

#[test]
fn deque_from_vector_checks_argument_zero_for_both_spellings() {
	const WRONG: &str =
		"! Expected type `std::vec::Vec` but found `std::collections::vec_deque::VecDeque`";
	let context = Context::with_default_modules().unwrap();
	for (body, expected) in [
		("VecDeque::new().from::<Vec>()", WRONG),
		("probe(VecDeque::new())", WRONG),
		("let f=VecDeque::from::<Vec>; f(VecDeque::new())", WRONG),
		("VecDeque::from::<Vec>([7]).pop_front()", "Some(7)"),
		("let f=VecDeque::from::<Vec>; f([8]).pop_front()", "Some(8)"),
	] {
		let source = format!("use std::collections::VecDeque; fn probe(q){{ q.from::<Vec>() }} pub fn main(){{ {body} }}");
		assert_eq!(eval(&source, &context), expected, "{body}");
	}
}

#[test]
fn one_helper_observes_each_receiver_after_alias_replacement() {
	let context = Context::with_default_modules().unwrap();
	let source = r#"
		fn read(v) { (v.len() as i64, v[0]) }
		pub fn main() {
			let a=std::num::Array::from_i64_vec([7]);
			let items=[a];
			let alias=items;
			let first=read(items[0]);
			alias[0]=[8,9];
			let second=read(items[0]);
			a[0]=42;
			alias[0]=a;
			(first,second,read(items[0]))
		}
	"#;
	assert_eq!(eval(source, &context), "((1, 7), (2, 8), (1, 42))");
}

#[test]
fn snapshot_representations_match_the_vm() {
	let context = Context::with_default_modules().unwrap();
	// Compare the actual VM and both engine modes to fixed answers. In
	// particular, a function need not have an engine heap entry.
	for (expr, expected) in [
		("hold(1)", "Some(Snapshot(--000000))"),
		("||1", "Some(Snapshot(--000000))"),
		("pass", "Some(Snapshot(--000000))"),
		("(1,2)", "Some(Snapshot(--000000))"),
		("()", "None"),
		("i64", "None"),
	] {
		let source = format!(
			"fn hold(x){{||x}} fn pass(x){{x}}
			 pub fn main(){{let q={expr}; format!(\"{{:?}}\",std::mem::snapshot(q))}}"
		);
		let mut sources = crate::Sources::new();
		sources
			.insert(crate::Source::memory(&source).unwrap())
			.unwrap();
		let mut vm = crate::prepare(&mut sources)
			.with_context(&context)
			.build_vm()
			.unwrap();
		let answer = crate::from_value::<String>(vm.call(["main"], ()).unwrap()).unwrap();
		assert_eq!(answer, expected, "{expr}");
		assert_eq!(eval(&source, &context), format!("{expected:?}"), "{expr}");
	}
}

#[test]
fn saved_snapshots_outlive_their_source_and_its_readers() {
	let context = Context::with_default_modules().unwrap();
	let body = r#"
		let saved=[];
		let views=[];
		{
			let v=[1];
			saved.push(snapshot(v).unwrap());
			let it=v.iter();
			saved.push(snapshot(v).unwrap());
			views.push(format!("{:?}",saved));
			drop(it);
			saved.push(snapshot(v).unwrap());
			views.push(format!("{:?}",saved));
			drop(v);
			saved.push(snapshot(v).unwrap());
			views.push(format!("{:?}",saved));
		}
		views.push(format!("{:?}",saved));
		(views,saved[1].shared() as i64,saved[3].is_readable())
	"#;
	let during = "Snapshot(--000000), Snapshot(--000001)";
	let after = format!("{during}, Snapshot(--000000)");
	let moved = format!("{after}, Snapshot(M-000000)");
	assert_eq!(
		run(&context, body),
		format!(r#"(["[{during}]", "[{after}]", "[{moved}]", "[{moved}]"], 1, false)"#)
	);
}

#[test]
#[cfg_attr(miri, ignore = "compiles the path and held call matrix")]
fn packed_paths_check_zero_through_three_arguments_before_conversion() {
	let context = Context::with_default_modules().unwrap();
	for (path, arity) in [
		("Array::from_i64_vec", 1),
		("Array::from_f64_vec", 1),
		("Array::from_bool_vec", 1),
		("Array::filled", 2),
		("Array::len", 1),
		("Array::sum", 1),
		("Array::dot", 2),
		("Array::iter", 1),
		("Array::to_vec", 1),
		("ArrayIter::map", 2),
		("ArrayIter::zip", 2),
		("ArrayIter::sum", 1),
		("ArrayIter::sum_if", 2),
		("ArrayIter::collect", 1),
		("Snapshot::shared", 1),
		("Snapshot::is_exclusive", 1),
		("Snapshot::is_readable", 1),
		("Snapshot::is_writable", 1),
		("snapshot", 1),
		("i64::to::<f64>", 1),
		("u64::to::<f64>", 1),
		("f64::to::<i64>", 1),
	] {
		// Correct counts have their own typed inputs. At a wrong count
		// the argument type must not mask the arity error.
		for (given, args) in ["", "1", "1,2", "1,2,3"].into_iter().enumerate() {
			if given == arity {
				continue;
			}
			let expected = format!("Wrong number of arguments {given}, expected {arity}");
			for call in [
				format!("{path}({args})"),
				format!("let f={path}; f({args})"),
			] {
				let source = format!(
					"use std::num::{{Array,ArrayIter}}; use std::mem::{{snapshot,Snapshot}};
					pub fn main(){{{call}}}"
				);
				let mut sources = crate::Sources::new();
				sources
					.insert(crate::Source::memory(&source).unwrap())
					.unwrap();
				let mut vm = crate::prepare(&mut sources)
					.with_context(&context)
					.build_vm()
					.unwrap();
				let error = vm.call(["main"], ()).unwrap_err();
				assert_eq!(format!("{error}"), expected, "{call}");
				assert_eq!(eval(&source, &context), format!("! {expected}"), "{call}");
			}
		}
	}
}

#[test]
fn changed_array_provider_stops_before_host_effects_or_reduction() {
	use crate::execution::{
		error::ErrorKind,
		execute::Executor,
		heap::{packed_array::probes, Limits, Store},
		value::Value,
	};
	use crate::TypeHash;
	use crate::{Diagnostics, Hash, Source, Sources};
	use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};
	static CALLS: AtomicUsize = AtomicUsize::new(0);
	let mut context = Context::with_default_modules().unwrap();
	let mut module = crate::Module::with_item(["count"]).unwrap();
	module
		.host_function("mark", || {
			CALLS.fetch_add(1, SeqCst);
		})
		.unwrap();
	context.install(module).unwrap();
	let mut sources = Sources::new();
	sources.insert(Source::memory(
		"fn read(x){x.sum()} pub fn main(){count::mark();read(std::num::Array::filled(2,3.0))}"
	).unwrap()).unwrap();
	let (program, _) =
		super::compile_file(&mut sources, &context, &mut Diagnostics::new(), 1).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let key = Hash::associated_function(crate::packed_array::Array::HASH, Hash::ident("sum"));
	assert!(program.code.method(key).is_some());
	let mut runtime = context.runtime().unwrap();
	let replacement = context
		.lookup_function(Hash::type_hash(["count", "mark"]))
		.unwrap()
		.clone();
	runtime.replace_execution_handler(key, replacement).unwrap();
	let conflict = crate::host::ExecutionRuntime {
		inner: crate::sync::Arc::try_new(runtime).unwrap(),
	};
	let mut s = Store::new(Limits::default()).unwrap();
	let mut e = Executor::new().unwrap();
	for native in [false, true] {
		e.set_native_enabled(native);
		CALLS.store(0, SeqCst);
		probes::take();
		e.set_host_runtime(Some(conflict.clone())).unwrap();
		let failure = e.invoke(&program, &mut s, main, &[], 10000).unwrap_err();
		assert_eq!(failure.error.kind, ErrorKind::InvalidCode);
		assert_eq!(CALLS.load(SeqCst), 0);
		assert_eq!(probes::take(), (0, 0));
		e.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let root = e.invoke(&program, &mut s, main, &[], 10000).unwrap();
		assert_eq!(s.import(&root).unwrap(), Value::F64(6.0));
		assert_eq!(CALLS.load(SeqCst), 1);
		assert_eq!(probes::take(), (1, 1));
		s.root_release(root).unwrap();
		assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
	}
}
