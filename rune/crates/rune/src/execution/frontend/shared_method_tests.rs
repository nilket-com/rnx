//! The methods that several types share: evidence, limits, growth.
use super::super::error::{Detail, ErrorKind, Refusal, Result};
use super::super::execute::{Executor, ExecutorLimits};
use super::super::heap::{Limits, Store};
use super::super::value::{Type, Value};
use super::Program;
use crate::function::methods::ByteMethod;
use crate::function::object::{Mutation, VEC_CAPACITY, VEC_EXTEND};
use crate::{Context, Diagnostics, Hash, Module, Source, Sources, TypeHash};
use std::vec::Vec;

const VEC: Hash = crate::runtime::Vec::HASH;
const OBJECT: Hash = crate::runtime::Object::HASH;
const BYTES: Hash = crate::runtime::Bytes::HASH;
const STRING: Hash = crate::alloc::String::HASH;

/// Every pair of a type and a name with the arguments of a call, and the type
/// as a path when the engine has that form.
const PAIRS: [(Hash, &str, &str, Option<&str>); 20] = [
	(VEC, "pop", "", Some("Vec")),
	(VEC, "clear", "", Some("Vec")),
	(VEC, "insert", "0, 1", Some("Vec")),
	(VEC, "remove", "0", Some("Vec")),
	(OBJECT, "clear", "", Some("Object")),
	(OBJECT, "insert", "\"a\", 1", Some("Object")),
	(OBJECT, "remove", "\"a\"", Some("Object")),
	(STRING, "clear", "", Some("String")),
	(STRING, "reserve", "1", Some("String")),
	(BYTES, "pop", "", None),
	(BYTES, "clear", "", None),
	(BYTES, "insert", "0, 1", None),
	(BYTES, "remove", "0", None),
	(BYTES, "reserve", "1", None),
	(VEC, "extend", "[1]", Some("Vec")),
	(VEC, "extend", CHAIN, Some("Vec")),
	(BYTES, "extend", "b\"c\"", None),
	(VEC, "capacity", "", Some("Vec")),
	(STRING, "capacity", "", Some("String")),
	(BYTES, "capacity", "", None),
];

/// A chain in place, which is an argument of the method and of the path.
const CHAIN: &str = "[1].iter().map(|y| y)";

fn compile(source: &str, context: &Context) -> Result<Program> {
	let mut sources = Sources::new();
	sources.insert(Source::memory(source).unwrap()).unwrap();
	super::compile_file(&mut sources, context, &mut Diagnostics::new(), 1)
		.map(|(program, _)| program)
}

/// The forms of one pair: with an unknown receiver, as a path, as a value.
fn forms(name: &str, args: &str, path: Option<&str>) -> Vec<std::string::String> {
	let mut forms = std::vec![std::format!("pub fn main(x) {{ x.{name}({args}) }}")];
	if let Some(ty) = path {
		let comma = if args.is_empty() { "" } else { ", " };
		forms.push(std::format!(
			"pub fn main(x) {{ {ty}::{name}(x{comma}{args}) }}"
		));
		if args != CHAIN {
			forms.push(std::format!(
				"pub fn main(x) {{ let f = {ty}::{name}; f(x{comma}{args}) }}"
			));
		}
	}
	forms
}

#[test]
fn every_use_is_bound_to_its_registration() {
	let context = Context::with_default_modules().unwrap();
	let foreign = context
		.lookup_function(Hash::associated_function(BYTES, Hash::ident("len")))
		.unwrap();
	for (ty, name, args, path) in PAIRS {
		let key = Hash::associated_function(ty, Hash::ident(name));
		for source in forms(name, args, path) {
			let program = compile(&source, &context).unwrap();
			assert!(program.code.method(key).is_some(), "{source}");
			let mut runtime = context.runtime().unwrap();
			program.code.validate_absence(Some(&runtime)).unwrap();
			runtime
				.replace_execution_handler(key, foreign.clone())
				.unwrap();
			let error = program.code.validate_absence(Some(&runtime));
			assert_eq!(error.unwrap_err().kind, ErrorKind::InvalidCode, "{source}");
		}
	}
	// Another method of a byte string does not concern a program without one.
	let program = compile("pub fn main() { [1, 2].pop() }", &context).unwrap();
	let mut runtime = context.runtime().unwrap();
	runtime
		.replace_execution_handler(
			Hash::associated_function(BYTES, Hash::ident("first")),
			foreign.clone(),
		)
		.unwrap();
	program.code.validate_absence(Some(&runtime)).unwrap();
}

/// A runtime with another handler is refused before the first effect, for every
/// receiver and form. With its own runtime the same program runs.
#[test]
fn a_refused_runtime_calls_no_host_function() {
	use std::sync::atomic::{AtomicUsize, Ordering};
	let calls = std::sync::Arc::new(AtomicUsize::new(0));
	let mut module = Module::with_item(["shared_method_test"]).unwrap();
	let counter = calls.clone();
	module
		.host_function("tap", move || -> i64 {
			counter.fetch_add(1, Ordering::SeqCst);
			0
		})
		.unwrap();
	let mut context = Context::with_default_modules().unwrap();
	context.install(module).unwrap();
	let foreign = context
		.lookup_function(Hash::associated_function(BYTES, Hash::ident("len")))
		.unwrap();
	let mut checked = 0;
	for (ty, name, args, path) in PAIRS {
		let receiver = match ty {
			VEC => "[1, 2]",
			OBJECT => "#{a: 1}",
			STRING => "String::from(\"ab\")",
			_ => "b\"ab\"",
		};
		for form in forms(name, args, path) {
			let source = form.replace(
				"main(x) {",
				&std::format!("main() {{ shared_method_test::tap(); let x = {receiver};"),
			);
			let program = compile(&source, &context).unwrap();
			let main = program.function(Hash::type_hash(["main"])).unwrap();
			let mut store = Store::new(Limits::default()).unwrap();
			let mut executor = Executor::with_limits(ExecutorLimits::default()).unwrap();
			let mut other = context.runtime().unwrap();
			other
				.replace_execution_handler(
					Hash::associated_function(ty, Hash::ident(name)),
					foreign.clone(),
				)
				.unwrap();
			executor
				.set_host_runtime(Some(crate::host::ExecutionRuntime {
					inner: crate::sync::Arc::try_new(other).unwrap(),
				}))
				.unwrap();
			let refused = executor
				.invoke(&program, &mut store, main, &[], 10_000)
				.unwrap_err();
			assert_eq!(refused.error.kind, ErrorKind::InvalidCode, "{source}");
			assert_eq!(calls.load(Ordering::SeqCst), 0, "{source}");
			assert!(executor.is_idle());
			assert_eq!(store.live_entries(), 0);
			executor
				.set_host_runtime(Some(context.execution_runtime().unwrap()))
				.unwrap();
			let root = executor
				.invoke(&program, &mut store, main, &[], 10_000)
				.unwrap();
			store.root_release(root).unwrap();
			assert_eq!(calls.swap(0, Ordering::SeqCst), 1, "{source}");
			assert_eq!(store.live_entries(), 0);
			checked += 1;
		}
	}
	assert_eq!(checked, 20 + 2 * 13 - 1);
}

/// A program without an absence is not checked against its runtime. So a use
/// whose type is known records one, that of the method on a tuple.
#[test]
fn a_known_type_depends_on_one_absence() {
	let tuple = crate::runtime::OwnedTuple::HASH;
	for (_, name, args, path) in PAIRS {
		for source in &forms(name, args, path)[1..] {
			for (ty, accepted) in [(tuple, false), (i64::HASH, true)] {
				let mut context = Context::with_default_modules().unwrap();
				let program = compile(source, &context).unwrap();
				let foreign = context
					.lookup_function(Hash::associated_function(BYTES, Hash::ident("len")))
					.unwrap()
					.clone();
				let added = Hash::associated_function(ty, Hash::ident(name));
				assert_eq!(program.code.absent_method(added), !accepted, "{source}");
				context
					.insert_native_fn_by_hash_for_test(added, foreign)
					.unwrap();
				let runtime = context.runtime().unwrap();
				let checked = program.code.validate_absence(Some(&runtime));
				assert_eq!(checked.is_ok(), accepted, "{source}");
			}
		}
	}
}

/// A second registration of the method `name` of `ty`.
fn duplicate(ty: Hash, name: &'static str) -> Module {
	let mut module = Module::new();
	register(&mut module, ty, name);
	module
}

fn register(module: &mut Module, ty: Hash, name: &'static str) {
	match ty {
		VEC => module.associated_function(name, |_: &crate::runtime::Vec| 1i64),
		OBJECT => module.associated_function(name, |_: &crate::runtime::Object| 1i64),
		STRING => module.associated_function(name, |_: &crate::alloc::String| 1i64),
		_ => module.associated_function(name, |_: &crate::runtime::Bytes| 1i64),
	}
	.map(|_| ())
	.unwrap();
}

#[test]
fn a_second_registration_refuses_every_use() {
	for (ty, name, args, path) in PAIRS {
		let mut context = Context::with_default_modules().unwrap();
		assert!(context.install(duplicate(ty, name)).is_err());
		for source in forms(name, args, path) {
			let error = compile(&source, &context).err().unwrap();
			assert!(
				matches!(error.refusal, Some(Refusal::Method | Refusal::Native)),
				"{source}"
			);
		}
	}
}

/// The method, the path and the value all resolve to the key of the method. A
/// function at the key of the qualified name fails to install and leaves that
/// registration alone. Those that `Mutations` watches close all the same.
#[test]
fn a_function_at_the_qualified_name_replaces_no_target() {
	for (ty, name, args, path) in PAIRS {
		let Some(path) = path else {
			continue;
		};
		let parent = path.to_ascii_lowercase();
		let mut module = Module::with_crate_item("std", [parent.as_str(), path]).unwrap();
		module.function(name, || 1i64).build().unwrap();
		let mut context = Context::with_default_modules().unwrap();
		let key = Hash::associated_function(ty, Hash::ident(name));
		let original = context.lookup_function(key).unwrap().clone();
		assert!(context.install(module).is_err(), "{path}::{name}");
		assert!(original.same_allocation(context.lookup_function(key).unwrap()));
		// `object` closes `insert` and `remove` by the key of the method alone.
		let closed = ty != OBJECT || name == "clear";
		for source in forms(name, args, Some(path)) {
			assert_eq!(compile(&source, &context).is_err(), closed, "{source}");
		}
	}
}

#[test]
fn an_installation_that_stops_between_the_keys_is_no_evidence() {
	use crate::modules as m;
	let standard = Context::with_default_modules().unwrap();
	let foreign = standard
		.lookup_function(Hash::associated_function(BYTES, Hash::ident("len")))
		.unwrap();
	let keys = Mutation::ALL.into_iter().map(Mutation::key);
	for key in keys.chain([VEC_EXTEND, VEC_CAPACITY]) {
		let method = Mutation::associated(key);
		let mut context = Context::new();
		for module in [
			m::iter::module(),
			m::core::module(),
			m::cmp::module(),
			m::any::module(),
			m::clone::module(),
			m::num::module(),
			m::hash::module(),
			m::string::module(),
			m::bytes::module(),
			m::option::module(),
		] {
			context.install(module.unwrap()).unwrap();
		}
		// The qualified name is installed before the method, which fails here.
		context
			.insert_native_fn_by_hash_for_test(key, foreign.clone())
			.unwrap();
		let object = context.install(m::object::module().unwrap()).is_ok();
		let vector = context.install(m::vec::module().unwrap()).is_ok();
		assert_eq!(
			(object, vector),
			match method {
				Some(Mutation::ObjectClear) => (false, true),
				_ => (true, false),
			}
		);
		assert_eq!(context.mutation(key), None, "{method:?}");
		let Some(method) = method else {
			assert!(!context.vec_extend() || !context.vec_capacity());
			for (ty, name, args, path) in PAIRS {
				if ty == VEC && Hash::associated_function(ty, Hash::ident(name)) == key {
					for source in forms(name, args, path) {
						assert!(compile(&source, &context).is_err(), "{source}");
					}
				}
			}
			continue;
		};
		let (name, args) = match method {
			Mutation::VecInsert => ("insert", "0, 1"),
			Mutation::VecRemove => ("remove", "0"),
			Mutation::VecPop => ("pop", ""),
			Mutation::VecClear | Mutation::ObjectClear => ("clear", ""),
		};
		let source = std::format!("pub fn main(x) {{ x.{name}({args}) }}");
		let error = compile(&source, &context).err().unwrap();
		assert_eq!(error.refusal, Some(Refusal::Method), "{method:?}");
	}
}

/// A method of `i64` whose key is the key of `method`.
fn conflicting(method: Hash) -> Module {
	let mut protocol = crate::runtime::Protocol::ADD;
	let own = Hash::associated_function(i64::HASH, Hash::EMPTY);
	protocol.hash = Hash::new(method.into_inner() ^ own.into_inner());
	assert_eq!(Hash::associated_function(i64::HASH, protocol.hash), method);
	let mut module = Module::new();
	module
		.associated_function(
			&*std::boxed::Box::leak(protocol.into()),
			|_: i64, _: i64| 1i64,
		)
		.unwrap();
	module
}

/// A method of another type can have the key of a pair. After the standard
/// module it fails to install, and before it the standard module does.
#[test]
fn another_type_at_the_key_refuses_every_use() {
	use crate::modules as m;
	for (ty, name, args, path) in PAIRS {
		let key = Hash::associated_function(ty, Hash::ident(name));
		let mut after = Context::with_default_modules().unwrap();
		let original = after.lookup_function(key).unwrap().clone();
		assert!(after.install(conflicting(key)).is_err());
		assert!(original.same_allocation(after.lookup_function(key).unwrap()));
		let mut before = context_without(ty);
		before.install(conflicting(key)).unwrap();
		let standard = match ty {
			VEC => m::vec::module(),
			OBJECT => m::object::module(),
			STRING => m::string::module(),
			_ => m::bytes::module(),
		};
		assert!(before.install(standard.unwrap()).is_err());
		for context in [&after, &before] {
			for source in forms(name, args, path) {
				let error = compile(&source, context).err().expect(&source);
				assert!(error.refusal.is_some(), "{source}");
			}
		}
	}
}

/// The order of installation of the default context, without its collections.
fn context_without(omitted: Hash) -> Context {
	use crate::modules as m;
	let mut context = Context::new();
	for (ty, module) in [
		(Hash::EMPTY, m::iter::module()),
		(Hash::EMPTY, m::core::module()),
		(Hash::EMPTY, m::cmp::module()),
		(Hash::EMPTY, m::any::module()),
		(Hash::EMPTY, m::clone::module()),
		(Hash::EMPTY, m::num::module()),
		(Hash::EMPTY, m::hash::module()),
		(STRING, m::string::module()),
		(BYTES, m::bytes::module()),
		(OBJECT, m::object::module()),
		(Hash::EMPTY, m::option::module()),
		(VEC, m::vec::module()),
	] {
		if ty != omitted {
			context.install(module.unwrap()).unwrap();
		}
	}
	context
}

/// The host has its own module for the type in place of the standard one.
#[test]
fn a_replaced_provider_refuses_every_use() {
	let mut checked = 0;
	for (ty, name, args, path) in PAIRS {
		let (parent, own) = match ty {
			VEC => ("vec", "Vec"),
			OBJECT => ("object", "Object"),
			STRING => ("string", "String"),
			_ => ("bytes", "Bytes"),
		};
		let mut module = Module::with_crate_item("std", [parent]).unwrap();
		match ty {
			VEC => module.ty::<crate::runtime::Vec>().map(|_| ()),
			OBJECT => module.ty::<crate::runtime::Object>().map(|_| ()),
			STRING => module.ty::<crate::alloc::String>().map(|_| ()),
			_ => module.ty::<crate::runtime::Bytes>().map(|_| ()),
		}
		.unwrap();
		register(&mut module, ty, name);
		let mut context = context_without(ty);
		context.install(module).unwrap();
		assert!(context
			.lookup_function(Hash::associated_function(ty, Hash::ident(name)))
			.is_some());
		let path = path.map(|_| std::format!("std::{parent}::{own}"));
		for source in forms(name, args, path.as_deref()) {
			let error = compile(&source, &context).err().expect(&source);
			assert!(
				matches!(error.refusal, Some(Refusal::Method | Refusal::Native)),
				"{source}"
			);
			checked += 1;
		}
	}
	assert_eq!(checked, 20 + 2 * 13 - 1);
}

/// None of these names gives a byte string, so only the method itself counts.
#[test]
fn another_method_of_a_byte_string_does_not_matter() {
	let mut context = Context::with_default_modules().unwrap();
	assert!(context.install(duplicate(BYTES, "first")).is_err());
	for (ty, name, args, _) in PAIRS {
		// The argument of `Bytes.extend` is itself a byte string.
		let admitted = ty != BYTES || name != "extend";
		let source = &forms(name, args, None)[0];
		assert_eq!(compile(source, &context).is_ok(), admitted, "{source}");
	}
	assert!(compile("pub fn main(x) { x.first() }", &context).is_err());
}

/// A type without the method is no obstacle: its values get the error of a
/// missing method. The path has nothing to name.
#[test]
fn a_missing_provider_refuses_the_path_alone() {
	for (ty, name, args, path) in PAIRS {
		let context = context_without(ty);
		let [method, paths @ ..] = &forms(name, args, path)[..] else {
			unreachable!()
		};
		if args == CHAIN || (name == "extend" && ty == BYTES) {
			// This context lacks the provider of the argument too.
			assert!(compile(method, &context).is_err());
			continue;
		}
		let others = PAIRS.iter().any(|pair| pair.1 == name && pair.0 != ty);
		assert!(others);
		let program = compile(method, &context).unwrap();
		let runtime = context.runtime().unwrap();
		program.code.validate_absence(Some(&runtime)).unwrap();
		let supplied = Context::with_default_modules().unwrap().runtime().unwrap();
		let error = program.code.validate_absence(Some(&supplied));
		assert_eq!(error.unwrap_err().kind, ErrorKind::InvalidCode, "{method}");
		for source in paths {
			assert!(compile(source, &context).is_err(), "{source}");
		}
	}
}

#[test]
fn a_host_method_of_a_shared_name() {
	// On a builtin type that has no such method: the site refuses.
	let mut context = Context::with_default_modules().unwrap();
	let mut module = Module::new();
	module.associated_function("pop", |_: i64| 1i64).unwrap();
	context.install(module).unwrap();
	let source = "pub fn main(x) { x.pop() }";
	let error = compile(source, &context).err().unwrap();
	assert_eq!(error.refusal, Some(Refusal::Method));
	compile("pub fn main(x) { x.clear() }", &context).unwrap();
	// On a type that no value of the engine has: nothing changes.
	let mut context = Context::with_default_modules().unwrap();
	let mut module = Module::new();
	module
		.associated_function("pop", |_: &crate::modules::collections::VecDeque| 1i64)
		.unwrap();
	context.install(module).unwrap();
	compile(source, &context).unwrap();
}

fn state(store: &Store, value: Value) -> (usize, usize, usize) {
	(
		store.live_entries(),
		store.payload_bytes(),
		store.len(value).unwrap(),
	)
}

#[test]
fn a_full_store_leaves_the_receiver_as_it_was() {
	let child = |store: &mut Store| store.vec_with_capacity(0).unwrap();
	for filled in [false, true] {
		let mut store = Store::new(Limits {
			entries: 2,
			bytes: 4096,
		})
		.unwrap();
		let vector = store.vec_with_capacity(4).unwrap();
		if filled {
			store.push(vector, Value::I64(7)).unwrap();
		}
		let filler = child(&mut store);
		let before = state(&store, vector);
		let args = [vector, Value::Unit, Value::Unit];
		let error = store.mutation(Mutation::VecPop, &args).unwrap_err();
		assert_eq!(error.kind, ErrorKind::StoreCapacity);
		assert_eq!(state(&store, vector), before);
		store.release(filler).unwrap();
		let popped = store.mutation(Mutation::VecPop, &args).unwrap();
		assert_eq!(store.variant_success(popped).unwrap(), filled);
		assert_eq!(store.len(vector).unwrap(), 0);
		store.release(popped).unwrap();
		store.release(vector).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));

		let mut store = Store::new(Limits {
			entries: 2,
			bytes: 4096,
		})
		.unwrap();
		let bytes = store
			.import_host_bytes(if filled { b"a" } else { b"" })
			.unwrap();
		let filler = child(&mut store);
		let before = (store.live_entries(), store.payload_bytes());
		let error = store.byte_method(ByteMethod::Pop, &[bytes]).unwrap_err();
		assert_eq!(error.kind, ErrorKind::StoreCapacity);
		assert_eq!((store.live_entries(), store.payload_bytes()), before);
		assert_eq!(store.local_bytes(bytes).unwrap().len(), usize::from(filled));
		store.release(filler).unwrap();
		store.release(bytes).unwrap();
	}
}

#[test]
fn a_byte_insert_that_cannot_grow_changes_nothing() {
	let mut store = Store::new(Limits {
		entries: 4,
		bytes: 9,
	})
	.unwrap();
	let bytes = store.import_host_bytes(b"abcdefgh").unwrap();
	let args = [bytes, Value::I64(0), Value::I64(1)];
	let error = store.byte_method(ByteMethod::Insert, &args).unwrap_err();
	assert_eq!(error.kind, ErrorKind::StoreCapacity);
	assert_eq!(store.local_bytes(bytes).unwrap().as_slice(), b"abcdefgh");
	assert_eq!(store.payload_bytes(), 8);
	store.release(bytes).unwrap();
	let mut roomy = Store::new(Limits {
		entries: 4,
		bytes: 64,
	})
	.unwrap();
	let bytes = roomy.import_host_bytes(b"abcdefgh").unwrap();
	let args = [bytes, Value::I64(3), Value::I64(b'z' as i64)];
	let error =
		crate::alloc::limit::with(0, || roomy.byte_method(ByteMethod::Insert, &args)).call();
	assert_eq!(error.unwrap_err().kind, ErrorKind::Allocation);
	assert_eq!(roomy.local_bytes(bytes).unwrap().as_slice(), b"abcdefgh");
	roomy.byte_method(ByteMethod::Insert, &args).unwrap();
	assert_eq!(roomy.local_bytes(bytes).unwrap().as_slice(), b"abczdefgh");
	let removed = roomy.byte_method(ByteMethod::Remove, &args[..2]).unwrap();
	assert_eq!(removed, Value::U64(u64::from(b'z')));
	roomy.release(bytes).unwrap();
	assert_eq!((roomy.live_entries(), roomy.payload_bytes()), (0, 0));
}

#[test]
fn clear_credits_what_it_frees_and_survives_a_cycle() {
	let mut store = Store::new(Limits::default()).unwrap();
	let vector = store.vec_with_capacity(4).unwrap();
	let empty = store.payload_bytes();
	let child = store.vec_with_capacity(8).unwrap();
	store.push(vector, child).unwrap();
	store.release(child).unwrap();
	store.push(vector, vector).unwrap();
	assert_eq!(store.live_entries(), 2);
	let args = [vector, Value::Unit, Value::Unit];
	store.mutation(Mutation::VecClear, &args).unwrap();
	assert_eq!((store.live_entries(), store.payload_bytes()), (1, empty));
	assert_eq!(store.test_strong(vector), 1);
	store.release(vector).unwrap();
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}

#[test]
fn a_deep_vector_is_cleared_without_recursion() {
	let mut store = Store::new(Limits::default()).unwrap();
	let mut top = store.vec_with_capacity(1).unwrap();
	for _ in 0..100_000 {
		let next = store.vec_with_capacity(1).unwrap();
		store.push(next, top).unwrap();
		store.release(top).unwrap();
		top = next;
	}
	assert_eq!(store.live_entries(), 100_001);
	let args = [top, Value::Unit, Value::Unit];
	store.mutation(Mutation::VecClear, &args).unwrap();
	assert_eq!(store.live_entries(), 1);
	store.release(top).unwrap();
}

#[test]
fn errors_keep_their_order() {
	let mut store = Store::new(Limits::default()).unwrap();
	let bytes = store.import_host_bytes(b"abc").unwrap();
	let call = |store: &mut Store, index, value| {
		store
			.byte_method(
				ByteMethod::Insert,
				&[bytes, Value::I64(index), Value::I64(value)],
			)
			.map_err(|error| error.kind)
	};
	assert_eq!(call(&mut store, -1, 256), Err(ErrorKind::IntegerCoercion));
	assert_eq!(call(&mut store, 9, 256), Err(ErrorKind::IntegerCoercion));
	assert_eq!(call(&mut store, 9, 1), Err(ErrorKind::IndexOutOfBounds));
	let error = store
		.byte_method(ByteMethod::Reserve, &[bytes, Value::I64(i64::MAX)])
		.unwrap_err();
	assert_eq!(error.detail, Detail::CapacityOverflow);
	store.release(bytes).unwrap();
}

#[test]
fn a_program_with_every_pair_leaves_nothing_behind() {
	let context = Context::with_default_modules().unwrap();
	let source = r#"
		fn go(v, w) { v.insert(0, w); v.insert(1, 9); let r = v.remove(0); (v.pop(), r) }
		fn end(v) { v.clear(); v.reserve(3); v }
		pub fn main() {
			let v = [1, 2]; go(v, v); go(b"ab", 7); end(b"ab"); end(String::from("ab"));
			let o = #{a: v}; o.clear(); v.clear(); v.len() == 0 && o.len() == 0
		}
	"#;
	let program = compile(source, &context).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let executor = Executor::with_limits(ExecutorLimits::default()).unwrap();
	let result = executor
		.run_values(&program.code, &mut store, main, &[], 100_000)
		.unwrap();
	assert_eq!(result, Value::Bool(true));
	assert_eq!(store.live_entries(), 0);
}

/// The programs of the two tests below: `extend` with values, with chains in
/// place, as a method, as a path and as a value, and of a byte string.
const EXTENDS: &str = r#"
	fn step(v, w) {
		v.extend(w);
		v.extend(w.iter().map(|x| [x]));
		Vec::extend(v, (8, 9));
		Vec::extend(v, w.iter().skip(1).enumerate());
		let f = Vec::extend;
		f(v, #{a: 1});
	}
	pub fn main(v) {
		step(v, [1, "s", [2]]);
		let b = b"ab".clone();
		b.extend(b"cdefghijkl");
		(v.len(), b.len()) == (11, 12)
	}
"#;

/// Whatever stops the program, the vector is no longer held, it has the first
/// elements of the whole result, and nothing else is left.
#[test]
fn an_interrupted_extend_gives_the_vector_back() {
	#[derive(Clone, Copy, Debug, PartialEq)]
	enum Limit {
		Work,
		Slots,
		Frames,
		Entries,
		Bytes,
		Allocations,
	}
	let context = Context::with_default_modules().unwrap();
	let program = compile(EXTENDS, &context).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let empty = {
		let mut store = Store::new(Limits::default()).unwrap();
		let arg = store.root_list(Type::Vec, &[]).unwrap();
		let bytes = store.payload_bytes();
		store.root_release(arg).unwrap();
		bytes
	};
	let run = |limit: Limit, allowed: usize, native: bool| {
		let at = |which, normal| if limit == which { allowed } else { normal };
		// The argument takes one entry and its bytes from the limits.
		let mut store = Store::new(Limits {
			entries: at(Limit::Entries, 1000) + 1,
			bytes: at(Limit::Bytes, 1 << 20) + empty,
		})
		.unwrap();
		let arg = store.root_list(Type::Vec, &[]).unwrap();
		let limits = ExecutorLimits {
			frames: at(Limit::Frames, 32),
			slots: at(Limit::Slots, 256),
		};
		let Ok(mut executor) = Executor::with_limits(limits) else {
			store.root_release(arg).unwrap();
			return None;
		};
		executor.set_native_enabled(native);
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let work = at(Limit::Work, 10_000);
		let mut call = || {
			let result = executor.invoke(&program, &mut store, main, &[&arg], work);
			result.map_err(|failure| (failure.error.kind, failure.cleanup_error.is_none()))
		};
		let result = if limit == Limit::Allocations {
			crate::alloc::limit::with(allowed, call).call()
		} else {
			call()
		};
		let kind = match result {
			Ok(root) => {
				assert_eq!(store.root_format(&root, true).unwrap(), "true");
				store.root_release(root).unwrap();
				None
			}
			Err((kind, clean)) => {
				assert!(clean);
				Some(kind)
			}
		};
		assert!(executor.is_idle());
		let text = store.root_format(&arg, true).unwrap();
		let len = store.root_len(&arg).unwrap();
		store.root_release(arg).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		Some((kind, len, std::string::String::from(text.as_str())))
	};
	let whole = run(Limit::Work, 10_000, false).unwrap();
	assert_eq!((whole.0, whole.1), (None, 11));
	for (limit, expected, step) in [
		(Limit::Work, ErrorKind::FuelExhausted, 1),
		(Limit::Slots, ErrorKind::FrameCapacity, 1),
		(Limit::Frames, ErrorKind::FrameCapacity, 1),
		(Limit::Entries, ErrorKind::StoreCapacity, 1),
		(Limit::Bytes, ErrorKind::StoreCapacity, 8),
		(Limit::Allocations, ErrorKind::Allocation, 1),
	] {
		for native in [false, true] {
			let mut lengths = std::collections::BTreeSet::new();
			for allowed in (0..).step_by(step) {
				assert!(allowed < 10_000, "{limit:?} never succeeds");
				let Some((kind, len, text)) = run(limit, allowed, native) else {
					continue;
				};
				let Some(kind) = kind else {
					assert_eq!((len, &text), (whole.1, &whole.2));
					break;
				};
				assert_eq!(kind, expected, "{limit:?} {allowed}");
				let shown = text.strip_suffix(']').unwrap();
				assert!(whole.2.starts_with(shown), "{limit:?} {allowed} {text}");
				lengths.insert(len);
			}
			// Work ends at every length, and the others at least at the first.
			assert!(lengths.contains(&0), "{limit:?}");
			assert!(limit != Limit::Work || lengths.len() == 12, "{lengths:?}");
		}
	}
}

/// The closure of a chain fails, or touches the vector that it fills.
#[test]
fn a_failure_in_a_chain_keeps_the_elements_before_it() {
	let context = Context::with_default_modules().unwrap();
	for (call, shown) in [
		("v.extend([1, 2, 0].iter().map(|x| 6 / x))", "[6, 3]"),
		("Vec::extend(v, [1, 2, 0].iter().map(|x| 6 / x))", "[6, 3]"),
		("v.extend([4].iter().map(|x| v.len()))", "[]"),
		(
			"v.extend([4, 5].iter().map(|x| if x == 4 { x } else { v.push(1) }))",
			"[4]",
		),
	] {
		let source = std::format!("pub fn main(v) {{ {call} }}");
		let program = compile(&source, &context).unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		for native in [false, true] {
			let mut store = Store::new(Limits::default()).unwrap();
			let arg = store.root_list(Type::Vec, &[]).unwrap();
			let mut executor = Executor::with_limits(ExecutorLimits::default()).unwrap();
			executor.set_native_enabled(native);
			let result = executor.invoke(&program, &mut store, main, &[&arg], 10_000);
			assert!(result.unwrap_err().cleanup_error.is_none(), "{call}");
			assert_eq!(store.root_format(&arg, true).unwrap(), shown, "{call}");
			store.root_release(arg).unwrap();
			assert_eq!(store.live_entries(), 0);
		}
	}
}

/// The method of a script could keep the chain, which has no value of its own.
#[test]
fn a_script_method_of_the_name_refuses_a_chain_alone() {
	let context = Context::with_default_modules().unwrap();
	let own = "struct T { n } impl T { fn extend(self, a) { (self.n, a) } }";
	for (call, admitted) in [
		("x.extend([1])", true),
		("x.extend([1].iter())", true),
		("x.extend([1].iter().map(|y| y))", false),
		("Vec::extend(x, [1].iter().map(|y| y))", false),
	] {
		let source = std::format!("{own} pub fn main(x) {{ {call} }}");
		assert_eq!(compile(&source, &context).is_ok(), admitted, "{call}");
	}
}
