use super::*;
use crate::execution::{
	execute::Executor,
	heap::{Limits, Store},
};
use std::sync::{Arc, Mutex};

fn compile(source: &str, context: &Context) -> Result<Program> {
	let mut sources = Sources::new();
	sources.insert(crate::Source::memory(source)?).unwrap();
	super::compile(&mut sources, context, &mut Diagnostics::new(), 13)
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
fn registered_and_script_names_refuse_before_execution() {
	let context = Context::with_default_modules().unwrap();
	for source in [
		"pub fn main(){42.keys()}",
		"pub fn main(){\"x\".parse::<bool>()}",
	] {
		assert_eq!(
			compile(source, &context).err().unwrap().refusal,
			Some(Refusal::Method),
			"{source}"
		);
	}
	// C18b1: a name only script impls define dispatches at run time, and an
	// i64 receiver misses with stock's error.
	for source in [
		"struct Local; impl Local{fn unrecognized(self){23}} pub fn main(){42.unrecognized()}",
		"mod hidden{pub struct Local; impl Local{fn unrecognized(self){23}}} pub fn main(){42.unrecognized()}",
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
			Hash::associated_function(i64::HASH, Hash::ident("unrecognized"))
		);
		assert!(executor.is_idle());
	}
	assert!(compile(
		"fn unrecognized(){23} pub fn main(){42.unrecognized::<i64>()}",
		&context
	)
	.is_ok());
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
		T::Chars,
		T::Skip,
		T::Take,
		T::ObjectIter,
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
			| T::Chars
			| T::Skip
			| T::Take
			| T::ObjectIter
			| T::Future
			| T::Stream => (),
			T::Map
			| T::Filter
			| T::FilterMap
			| T::FlatMap
			| T::Enumerate
			| T::Peekable
			| T::Chain
			| T::Rev
			| T::GeneratorIter
			| T::Generator
			| T::GeneratorState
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
		(r#"x.is_empty()"#, [Some(2), Some(0), Some(0), Some(0)]),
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
		(r#"x.keys()"#, [Some(0), Some(3), Some(3), Some(3)]),
		(r#"x.insert(0,1)"#, [Some(6), Some(6), Some(6), Some(6)]),
		(r#"x.remove(1)"#, [Some(5), Some(5), Some(5), Some(5)]),
		(r#"x.new()"#, [Some(0), Some(0), Some(0), Some(3)]),
		(
			r#"x.with_capacity(1)"#,
			[Some(0), Some(0), Some(0), Some(4)],
		),
		(r#"x.len()"#, [Some(2), Some(2), Some(2), Some(2)]),
		(r#"x.push(1)"#, [Some(3), Some(3), Some(3), Some(3)]),
		(r#"x.clone()"#, [None, None, None, None]),
		(r#"x.eq(1)"#, [Some(0), Some(0), Some(0), Some(4)]),
		(r#"x.ne(1)"#, [Some(0), Some(0), Some(0), Some(4)]),
		(r#"x.partial_cmp(1)"#, [Some(0), Some(0), Some(0), Some(0)]),
		(r#"x.lt(1)"#, [Some(0), Some(0), Some(0), Some(4)]),
		(r#"x.le(1)"#, [Some(0), Some(0), Some(0), Some(4)]),
		(r#"x.gt(1)"#, [Some(0), Some(0), Some(0), Some(4)]),
		(r#"x.ge(1)"#, [Some(0), Some(0), Some(0), Some(4)]),
		(r#"x.cmp(1)"#, [None, Some(0), Some(0), Some(0)]),
		(r#"x.min(1)"#, [Some(0), Some(0), Some(0), Some(0)]),
		(r#"x.max(1)"#, [Some(0), Some(0), Some(0), Some(0)]),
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
	let mut entries = Vec::new();
	for i in 0..65_535 {
		entries.try_push((Hash::new(i), None, None)).unwrap();
	}
	let key = Hash::associated_function(crate::runtime::Bytes::HASH, Hash::ident("first"));
	assert_eq!(super::reserve(&mut entries, key).unwrap(), 65_535);
	assert_eq!(super::reserve(&mut entries, key).unwrap(), 65_535);
	assert_eq!(
		super::reserve(&mut entries, Hash::new(65_536))
			.unwrap_err()
			.refusal,
		Some(Refusal::CodeLimit)
	);
}
