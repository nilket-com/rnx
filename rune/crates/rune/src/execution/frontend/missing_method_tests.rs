use super::*;
use crate::execution::{
	execute::Executor,
	heap::{Limits, Store},
	value::Value,
};
use std::sync::{Arc, Mutex};

fn compile(source: &str, context: &Context) -> Result<Program> {
	let mut sources = Sources::new();
	sources.insert(crate::Source::memory(source)?).unwrap();
	super::compile(&mut sources, context, &mut Diagnostics::new(), 13)
}

fn compile_file(source: &str, context: &Context) -> Result<Program> {
	let mut sources = Sources::new();
	sources.insert(crate::Source::memory(source)?).unwrap();
	super::compile_file(&mut sources, context, &mut Diagnostics::new(), 13).map(|f| f.0)
}

#[test]
fn missing_arguments_and_runtime_context_preflight() {
	use crate::TypeHash;
	let events = Arc::new(Mutex::new(std::vec::Vec::new()));
	let mut context = Context::with_default_modules().unwrap();
	let mut module = crate::Module::with_item(["c13_test"]).unwrap();
	let tape = events.clone();
	module
		.host_function("tap", move |n: i64| -> i64 {
			tape.lock().unwrap().push(n);
			n
		})
		.unwrap();
	context.install(module).unwrap();
	let program = compile("pub fn main(){c13_test::tap(42).unrecognized(c13_test::tap(7),c13_test::tap(8))} pub fn again(){7}", &context).unwrap();
	let runtime = context.execution_runtime().unwrap();
	let mut store = Store::new(Limits {
		entries: 128,
		bytes: 65536,
	})
	.unwrap();
	let mut executor = Executor::new().unwrap();
	executor.set_host_runtime(Some(runtime.clone())).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let failure = executor
		.invoke(&program, &mut store, main, &[], 10000)
		.unwrap_err();
	assert_eq!(*events.lock().unwrap(), [42, 7, 8]);
	let missing = failure.missing_instance_function().unwrap();
	assert_eq!(missing.instance, i64::HASH);
	assert_eq!(
		missing.hash,
		Hash::associated_function(i64::HASH, Hash::ident("unrecognized"))
	);
	assert!(failure.cleanup_error.is_none());
	assert!(executor.is_idle());
	assert_eq!(store.live_entries(), 0);
	events.lock().unwrap().clear();
	let handler = context
		.lookup_function(Hash::type_hash(["c13_test", "tap"]))
		.unwrap()
		.clone();
	context
		.insert_native_fn_by_hash_for_test(missing.hash, handler)
		.unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let mismatch = executor
		.invoke(&program, &mut store, main, &[], 10000)
		.unwrap_err();
	assert_eq!(mismatch.error.kind, ErrorKind::InvalidCode);
	assert!(events.lock().unwrap().is_empty());
	assert_eq!(store.live_entries(), 0);
	executor.set_host_runtime(Some(runtime)).unwrap();
	let root = executor
		.invoke(
			&program,
			&mut store,
			program.function(Hash::type_hash(["again"])).unwrap(),
			&[],
			1000,
		)
		.unwrap();
	store.root_release(root).unwrap();
}

#[test]
fn registered_and_script_names_are_looked_up_at_run_time() {
	let context = Context::with_default_modules().unwrap();
	// A name that some type has is looked up at run time, and `i64` has neither.
	for (source, name) in [
		("pub fn main(){42.keys()}", "keys"),
		(
			"struct Local; impl Local{fn unrecognized(self){23}} pub fn main(){42.unrecognized()}",
			"unrecognized",
		),
		(
			"mod hidden{pub struct Local; impl Local{fn unrecognized(self){23}}} pub fn main(){42.unrecognized()}",
			"unrecognized",
		),
	] {
		use crate::TypeHash;
		let program = compile(source, &context).unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(
				context.execution_runtime().unwrap(),
			))
			.unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		let failure = executor
			.invoke(&program, &mut store, main, &[], 10000)
			.unwrap_err();
		let missing = failure.missing_instance_function().unwrap();
		assert_eq!(
			missing.hash,
			Hash::associated_function(i64::HASH, Hash::ident(name))
		);
		assert!(executor.is_idle());
	}
	assert!(compile(
		"fn unrecognized(){23} pub fn main(){42.unrecognized::<i64>()}",
		&context
	)
	.is_ok());
}

/// A receiver that is not proven never holds a host value, so the methods of
/// a host type change nothing for it. A name of its own is missing.
#[test]
#[cfg_attr(
	miri,
	ignore = "full default-module frontend compilation; opt in explicitly"
)]
fn the_methods_of_a_host_type_refuse_no_program() {
	use crate::runtime::Protocol;
	use crate::TypeHash;
	use core::cmp::Ordering;
	#[derive(crate::Any)]
	#[rune(crate, item = ::missing_test)]
	struct Native;
	let mut names = library_names(&Context::with_default_modules().unwrap());
	names.insert("unrecognized".into());
	for held in [false, true] {
		let mut context = Context::with_default_modules().unwrap();
		let mut module = crate::Module::with_item(["missing_test"]).unwrap();
		if held {
			module.opaque_type::<Native>(|_| 0, |_, _| Ok(())).unwrap();
		} else {
			module.ty::<Native>().unwrap();
		}
		for name in &names {
			module
				.associated_function(&*name.clone().leak(), |_: &Native| 7i64)
				.unwrap();
		}
		for protocol in [&Protocol::CMP, &Protocol::PARTIAL_CMP] {
			module
				.associated_function(protocol, |_: &Native, _: &Native| Ordering::Equal)
				.unwrap();
		}
		context.install(module).unwrap();
		for name in &names {
			for arguments in ARGUMENTS {
				let source =
					std::format!("fn f(x) {{ x.{name}({arguments}) }} pub fn main() {{ f(42) }}");
				let program = compile_file(&source, &context);
				assert!(program.is_ok(), "{name}({arguments}): {:?}", program.err());
			}
		}
		let program = compile("pub fn main(){42.unrecognized()}", &context).unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		let failure = executor
			.invoke(&program, &mut store, main, &[], 10000)
			.unwrap_err();
		let missing = failure.missing_instance_function().unwrap();
		assert_eq!(missing.instance, i64::HASH);
	}
}

#[test]
fn dispatch_proof_is_checked_against_the_runtime_context() {
	use crate::TypeHash;
	// A native function that appears at a proven key after compile refuses
	// the invocation before execution, like any absence proof.
	let mut context = Context::with_default_modules().unwrap();
	let mut module = crate::Module::with_item(["c18b_test"]).unwrap();
	module.host_function("seven", || 7i64).unwrap();
	context.install(module).unwrap();
	let program = compile(
		"struct P{x}impl P{fn twist(self){self.x}}fn f(p){p.twist()}pub fn main(){f(P{x:3})+f(P{x:4})}",
		&context,
	)
	.unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let root = executor
		.invoke(&program, &mut store, main, &[], 10000)
		.unwrap();
	assert_eq!(
		store.import(&root).unwrap(),
		super::super::value::Value::I64(7)
	);
	store.root_release(root).unwrap();
	let handler = context
		.lookup_function(Hash::type_hash(["c18b_test", "seven"]))
		.unwrap()
		.clone();
	context
		.insert_native_fn_by_hash_for_test(
			Hash::associated_function(i64::HASH, Hash::ident("twist")),
			handler,
		)
		.unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let refused = executor
		.invoke(&program, &mut store, main, &[], 10000)
		.unwrap_err();
	assert_eq!(refused.error.kind, ErrorKind::InvalidCode);
	assert!(executor.is_idle());
	assert_eq!(store.live_entries(), 0);
}

#[test]
fn every_builtin_identity_is_a_proven_receiver() {
	use crate::execution::detail::TypeName as T;
	// The instance lookup maps a value to stock's identity through
	// `builtin_hash`; the dispatch proof covers `RECEIVERS`, so every builtin
	// identity must be one. The match keeps this list exhaustive.
	let all = [
		T::Unit,
		T::Bytes,
		T::Bool,
		T::I64,
		T::U64,
		T::F64,
		T::Char,
		T::Ordering,
		T::String,
		T::Vec,
		T::Tuple,
		T::Object,
		T::Option,
		T::Result,
		T::Range,
		T::RangeInclusive,
		T::VecIter,
		T::RangeIter,
		T::UnsignedRangeIter,
		T::CharRangeIter,
		T::Function,
		T::Type,
		T::RangeFrom,
		T::RangeFull,
		T::RangeToInclusive,
		T::RangeTo,
		T::RangeInclusiveIter,
		T::UnsignedRangeInclusiveIter,
		T::CharRangeInclusiveIter,
		T::RangeFromIter,
		T::UnsignedRangeFromIter,
		T::CharRangeFromIter,
		T::OptionIter,
		T::StringSplit,
		T::CharSplit,
		T::FunctionSplit,
		T::Chars,
		T::Skip,
		T::Take,
		T::Array,
		T::ArrayIter,
		T::Snapshot,
		T::HashMap,
		T::HashSet,
		T::VecDeque,
		T::HashMapIter,
		T::HashMapKeys,
		T::HashMapValues,
		T::HashSetIter,
		T::Difference,
		T::Intersection,
		T::Union,
		T::VecDequeIter,
		T::ObjectIter,
		T::ObjectKeys,
		T::ObjectValues,
		T::Future,
		T::Stream,
	];
	for name in all {
		match name {
			T::Bytes
			| T::Unit
			| T::Bool
			| T::I64
			| T::U64
			| T::F64
			| T::Char
			| T::Ordering
			| T::String
			| T::Vec
			| T::Tuple
			| T::Object
			| T::Option
			| T::Result
			| T::Range
			| T::RangeInclusive
			| T::VecIter
			| T::RangeIter
			| T::UnsignedRangeIter
			| T::CharRangeIter
			| T::Function
			| T::Type
			| T::RangeFrom
			| T::RangeFull
			| T::RangeToInclusive
			| T::RangeTo
			| T::RangeInclusiveIter
			| T::UnsignedRangeInclusiveIter
			| T::CharRangeInclusiveIter
			| T::RangeFromIter
			| T::UnsignedRangeFromIter
			| T::CharRangeFromIter
			| T::OptionIter
			| T::StringSplit
			| T::CharSplit
			| T::FunctionSplit
			| T::Chars
			| T::Skip
			| T::Take
			| T::Array
			| T::ArrayIter
			| T::Snapshot
			| T::HashMap
			| T::HashSet
			| T::VecDeque
			| T::HashMapIter
			| T::HashMapKeys
			| T::HashMapValues
			| T::HashSetIter
			| T::Difference
			| T::Intersection
			| T::Union
			| T::VecDequeIter
			| T::ObjectIter
			| T::ObjectKeys
			| T::ObjectValues
			| T::Future
			| T::Stream => (),
			T::Map
			| T::Filter
			| T::FilterMap
			| T::FlatMap
			| T::Enumerate
			| T::Peekable
			| T::Once
			| T::Empty
			| T::Chain
			| T::Rev
			| T::GeneratorIter
			| T::Generator
			| T::GeneratorState
			| T::ControlFlow
			| T::Struct(_) => unreachable!(),
		}
		let hash = name.builtin_hash().unwrap();
		assert!(
			crate::function::methods::RECEIVERS.contains(&hash),
			"{name:?}"
		);
	}
}

#[test]
fn byte_receiver_contexts_and_exact_missing_slots() {
	use crate::execution::execute::ExecutorLimits;
	use crate::modules;
	let mut mini = Context::new();
	for module in [
		modules::cmp::module(),
		modules::clone::module(),
		modules::bytes::module(),
	] {
		mini.install(module.unwrap()).unwrap();
	}
	let mut partial = Context::new();
	for module in [
		modules::iter::module(),
		modules::core::module(),
		modules::cmp::module(),
		modules::clone::module(),
		modules::string::module(),
		modules::bytes::module(),
	] {
		partial.install(module.unwrap()).unwrap();
	}
	let full = Context::with_default_modules().unwrap();
	let empty = Context::new();
	// Zero denotes a Method refusal, None denotes an admitted non-missing call.
	for (call, expected) in [
		(r#"x.is_empty()"#, [Some(2), Some(4), Some(0), Some(4)]),
		(
			r#"x.reserve_exact(1)"#,
			[Some(5), Some(4), Some(5), Some(4)],
		),
		(r#"x.shrink_to_fit()"#, [Some(4), Some(3), Some(4), Some(3)]),
		(r#"x.first()"#, [Some(3), Some(3), Some(3), Some(3)]),
		(r#"x.last()"#, [Some(3), Some(3), Some(3), Some(3)]),
		(r#"x.as_vec()"#, [Some(3), Some(3), Some(3), Some(3)]),
		(r#"x.into_vec()"#, [Some(3), Some(3), Some(3), Some(3)]),
		(r#"x.extend_str("d")"#, [Some(4), Some(4), Some(4), Some(4)]),
		(r#"x.from_vec()"#, [Some(3), Some(3), Some(3), Some(3)]),
		(r#"x.reserve(1)"#, [Some(5), Some(5), Some(5), Some(5)]),
		(r#"x.clear()"#, [Some(4), Some(4), Some(4), Some(4)]),
		(r#"x.capacity()"#, [Some(4), Some(4), Some(4), Some(4)]),
		(r#"x.pop()"#, [Some(4), Some(4), Some(4), Some(4)]),
		(r#"x.extend([1])"#, [Some(6), Some(6), Some(6), Some(6)]),
		(r#"x.keys()"#, [Some(4), Some(3), Some(3), Some(3)]),
		(r#"x.insert(0,1)"#, [Some(6), Some(6), Some(6), Some(6)]),
		(r#"x.remove(1)"#, [Some(5), Some(5), Some(5), Some(5)]),
		(r#"x.new()"#, [Some(4), Some(0), Some(0), Some(3)]),
		(
			r#"x.with_capacity(1)"#,
			[Some(5), Some(0), Some(0), Some(4)],
		),
		(r#"x.len()"#, [Some(2), Some(2), Some(2), Some(2)]),
		(r#"x.push(1)"#, [Some(3), Some(3), Some(3), Some(3)]),
		(r#"x.clone()"#, [None, None, None, None]),
		(r#"x.eq(1)"#, [None, Some(0), Some(0), Some(4)]),
		(r#"x.ne(1)"#, [None, Some(0), Some(0), Some(4)]),
		(r#"x.partial_cmp(1)"#, [None, Some(0), Some(0), Some(5)]),
		(r#"x.lt(1)"#, [None, Some(0), Some(0), Some(4)]),
		(r#"x.le(1)"#, [None, Some(0), Some(0), Some(4)]),
		(r#"x.gt(1)"#, [None, Some(0), Some(0), Some(4)]),
		(r#"x.ge(1)"#, [None, Some(0), Some(0), Some(4)]),
		(r#"x.cmp(1)"#, [None, Some(0), Some(0), Some(5)]),
		(r#"x.min(1)"#, [None, Some(0), Some(0), Some(5)]),
		(r#"x.max(1)"#, [None, Some(0), Some(0), Some(5)]),
	] {
		let text = std::format!("pub fn main(x) {{ {call} }}");
		for ((label, context), trial) in [
			("file", &full),
			("mini", &mini),
			("partial", &partial),
			("empty", &empty),
		]
		.into_iter()
		.zip(expected)
		{
			let result = if label == "file" {
				let mut sources = Sources::new();
				sources
					.insert(Source::memory(text.as_str()).unwrap())
					.unwrap();
				super::compile_file(&mut sources, context, &mut Diagnostics::new(), 1)
					.map(|(p, _)| p)
			} else {
				compile(&text, context)
			};
			if trial == Some(0) {
				assert_eq!(
					result.err().unwrap().refusal,
					Some(Refusal::Method),
					"{label} {call}"
				);
				continue;
			}
			let program = result.unwrap();
			let Some(count) = trial else {
				continue;
			};
			let main = program.function(Hash::type_hash(["main"])).unwrap();
			for slots in [count - 1, count] {
				let mut store = Store::new(Limits {
					entries: 32,
					bytes: 4096,
				})
				.unwrap();
				let arg = store.root_i64(42);
				let mut executor =
					Executor::with_limits(ExecutorLimits { frames: 32, slots }).unwrap();
				executor.set_native_enabled(false);
				executor
					.set_host_runtime(Some(context.execution_runtime().unwrap()))
					.unwrap();
				let failure = executor
					.invoke(&program, &mut store, main, &[&arg], 10000)
					.unwrap_err();
				if slots == count {
					assert!(
						failure.missing_instance_function().is_some(),
						"{label} {call} {:?}",
						failure.error
					);
				} else {
					assert_eq!(
						failure.error.kind,
						ErrorKind::FrameCapacity,
						"{label} {call}"
					);
				}
				assert!(failure.cleanup_error.is_none());
				store.root_release(arg).unwrap();
				assert_eq!(store.live_entries(), 0);
			}
		}
	}
}

#[test]
fn byte_targets_pin_handlers_even_for_direct_calls() {
	use crate::TypeHash;
	let context = Context::with_default_modules().unwrap();
	for name in [
		"is_empty",
		"first",
		"last",
		"as_vec",
		"into_vec",
		"from_vec",
		"extend_str",
		"shrink_to_fit",
		"reserve_exact",
	] {
		let key = Hash::associated_function(crate::runtime::Bytes::HASH, Hash::ident(name));
		let arg = match name {
			"extend_str" => r#""d""#,
			"reserve_exact" => "1",
			_ => "",
		};
		let source = std::format!("pub fn main(x) {{ (x.{name}({arg}), x.{name}({arg})) }}");
		let program = compile(&source, &context).unwrap();
		assert!(program.code.method(key).is_some(), "{name}");
		assert!(!program.code.absent_method(key));
		let mut runtime = context.runtime().unwrap();
		program.code.validate_absence(Some(&runtime)).unwrap();
		let other = Hash::associated_function(crate::runtime::Bytes::HASH, Hash::ident("len"));
		runtime
			.replace_execution_handler(key, context.lookup_function(other).unwrap().clone())
			.unwrap();
		assert_eq!(
			program
				.code
				.validate_absence(Some(&runtime))
				.unwrap_err()
				.kind,
			ErrorKind::InvalidCode
		);
		assert_eq!(
			program
				.code
				.validate_absence(Some(&Context::new().runtime().unwrap()))
				.unwrap_err()
				.kind,
			ErrorKind::InvalidCode
		);
		let mut duplicate = Context::with_default_modules().unwrap();
		let handler = duplicate.lookup_function(key).unwrap().clone();
		assert!(duplicate
			.insert_native_fn_by_hash_for_test(key, handler)
			.is_err());
		assert_eq!(
			compile(&source, &duplicate).err().unwrap().refusal,
			Some(Refusal::Method)
		);
	}
	let program = compile("pub fn main(x){(x.first(),x.first())}", &context).unwrap();
	assert_eq!(program.code.functions(), 2);
	let mut entries = super::Entries::default();
	for i in 1..65_536 {
		super::reserve(&mut entries, Hash::new(i)).unwrap();
	}
	let key = Hash::associated_function(crate::runtime::Bytes::HASH, Hash::ident("first"));
	assert_eq!(super::reserve(&mut entries, key).unwrap(), 65_535);
	assert_eq!(super::reserve(&mut entries, key).unwrap(), 65_535);
	assert_eq!(
		super::reserve(&mut entries, Hash::new(65_537))
			.unwrap_err()
			.refusal,
		Some(Refusal::CodeLimit)
	);
}

/// One expression for each kind of receiver. Some are lowered in a way of
/// their own when they stand directly before a method.
const RECEIVERS: &[&str] = &[
	"std::num::Array::filled(2,1.0)",
	"std::num::Array::filled(2,1.0).iter()",
	"std::mem::snapshot([1]).unwrap()",
	"5",
	"5u64",
	"2.5",
	"true",
	"'a'",
	"\"a b\"",
	"b\"ab\"",
	"(1, 2)",
	"[3, 1]",
	"#{a: 1}",
	"Some(4)",
	"None",
	"Ok(4)",
	"Err(5)",
	"(1..4)",
	"(1..=3)",
	"(1..)",
	"(..3)",
	"(..=3)",
	"(..)",
	"1.cmp(2)",
	"i64",
	"(|x| x)",
	"[3, 1].iter()",
	"Some(4).iter()",
	"#{a: 1}.iter()",
	"(1..4).iter()",
	"(1..=3).iter()",
	"(1..).iter()",
	"\"a b\".chars()",
	"\"a b\".split(\" \")",
	"[3, 1].iter().skip(1)",
	"[3, 1].iter().take(1)",
	"[3, 1].iter().map(|v| v)",
	"[3, 1].iter().filter(|v| true)",
	"[3, 1].iter().filter_map(|v| Some(v))",
	"[3, 1].iter().flat_map(|v| [v])",
	"[3, 1].iter().enumerate()",
	"[3, 1].iter().chain([1])",
	"[3, 1].iter().rev()",
	"[3, 1].iter().peekable()",
	"steps()",
	"steps().iter()",
	"steps().resume(())",
	"later()",
	"\"x\".parse::<i64>()",
	"value(1)",
];

/// The names of the library's methods that the choice at run time serves.
fn library_names(context: &Context) -> std::collections::BTreeSet<std::string::String> {
	use crate::compile::meta::{AssociatedKind, Kind};
	use std::string::ToString;
	// Those without a body.
	const LEFT_OUT: &str = "keys values";
	let names: std::collections::BTreeSet<_> = context
		.file_inventory_metas()
		.iter()
		.filter_map(|meta| match &meta.kind {
			Kind::Function {
				associated: Some(AssociatedKind::Instance(name)),
				parameters: Hash::EMPTY,
				..
			} => Some(name.as_ref().to_string()),
			_ => None,
		})
		.filter(|name| LEFT_OUT.split_whitespace().all(|out| out != name))
		.collect();
	assert!(names.len() > 150, "{}", names.len());
	names
}

const ARGUMENTS: [&str; 4] = ["", "\"a\"", "\"a\", 2", "\"a\", 2, 3"];

#[test]
#[cfg_attr(
	miri,
	ignore = "full default-module frontend compilation; opt in explicitly"
)]
fn every_library_method_takes_every_number_of_arguments() {
	let context = Context::with_default_modules().unwrap();
	let program = |body: &str| {
		std::format!(
			"fn value(x) {{ x }} fn steps() {{ yield 1; }} async fn later() {{ 1 }} \
			pub fn main() {{ {body} }}"
		)
	};
	let mut refused = std::vec::Vec::new();
	for name in &library_names(&context) {
		let calls: std::vec::Vec<_> = RECEIVERS
			.iter()
			.flat_map(|receiver| {
				ARGUMENTS.map(|arguments| std::format!("{receiver}.{name}({arguments});"))
			})
			.collect();
		if compile_file(&program(&calls.concat()), &context).is_err() {
			refused.extend(calls.into_iter().filter_map(|call| {
				let error = compile_file(&program(&call), &context).err()?;
				Some(std::format!("{call} {:?}", error.refusal))
			}));
		}
	}
	assert!(
		refused.is_empty(),
		"{} refused: {refused:#?}",
		refused.len()
	);
}

/// Compiles a file and runs its `main`. An error comes with the method missed.
fn run(source: &str, context: &Context) -> std::result::Result<Value, (ErrorKind, Option<Hash>)> {
	let program = compile_file(source, context).unwrap_or_else(|e| panic!("{source}: {e:?}"));
	let mut store = Store::new(Limits::default()).unwrap();
	let mut executor = Executor::new().unwrap();
	let runtime = context.execution_runtime().unwrap();
	executor.set_host_runtime(Some(runtime)).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	match executor.invoke(&program, &mut store, main, &[], 10000) {
		Ok(root) => Ok(root.value),
		Err(failure) => {
			let missing = failure.missing_instance_function().map(|m| m.hash);
			Err((failure.error.kind, missing))
		}
	}
}

/// An `extend` of a script takes a chain written in the call as a value. The
/// library's own on another receiver still draws it.
#[test]
#[cfg_attr(
	miri,
	ignore = "full default-module frontend compilation; opt in explicitly"
)]
fn an_extend_of_a_script_takes_a_chain() {
	let context = Context::with_default_modules().unwrap();
	let own = |body: &str| {
		let source = std::format!(
			"struct Own; impl Own {{ fn extend(self, a) {{ a.sum::<i64>() }} }} \
			fn any(v) {{ v.extend([1, 2].iter().map(|x| x)) }} pub fn main() {{ {body} }}"
		);
		run(&source, &context).map_err(|e| e.0)
	};
	let count = Err(ErrorKind::ArgumentCount);
	assert_eq!(
		own("Own.extend([1, 2].iter().map(|x| x))"),
		Ok(Value::I64(3))
	);
	assert_eq!(own("any(Own)"), Ok(Value::I64(3)));
	assert_eq!(own("let v = [5]; any(v); v.len()"), Ok(Value::U64(3)));
	assert_eq!(own("Own.extend([1].iter().map(|x| x), 2)"), count);
	assert_eq!(own("let v = []; v.extend([1].iter().map(|x| x), 2)"), count);
}

/// A function and a type value have no tag in the store.
#[test]
#[cfg_attr(
	miri,
	ignore = "full default-module frontend compilation; opt in explicitly"
)]
fn a_function_and_a_type_miss_a_method() {
	use crate::TypeHash;
	let context = Context::with_default_modules().unwrap();
	for name in ["next", "iter", "chars"] {
		for (receiver, hash) in [
			("|x| x", crate::runtime::Function::HASH),
			("i64", crate::runtime::Type::HASH),
		] {
			let source =
				std::format!("fn call(x) {{ x.{name}() }} pub fn main() {{ call({receiver}) }}");
			let missing = Hash::associated_function(hash, Hash::ident(name));
			assert_eq!(
				run(&source, &context),
				Err((ErrorKind::Type, Some(missing))),
				"{source}"
			);
		}
	}
}

#[test]
#[cfg_attr(
	miri,
	ignore = "full default-module frontend compilation; opt in explicitly"
)]
fn the_type_of_a_generator_is_a_value() {
	let context = Context::with_default_modules().unwrap();
	for value in ["steps()", "steps().iter()", "steps().resume(())"] {
		let source = std::format!(
			"fn steps() {{ yield 1; }} pub fn main() {{ let t = std::any::Type::of_val({value}); \
			t == t && t != i64 && format!(\"{{:?}}\", t).starts_with(\"Type(\") }}"
		);
		assert_eq!(run(&source, &context), Ok(Value::Bool(true)), "{source}");
	}
}
