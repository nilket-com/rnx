//! Minimal host-boundary fixtures. No source compiler or std-module installation.
use super::*;
use crate::execution::{
	code::{Builder, Function},
	heap::Limits,
};
use crate::{Context, Hash, Module};

fn location() -> Location {
	Location {
		source: 0,
		revision: 1,
		start: 1,
		end: 2,
	}
}
pub(super) fn code(context: &Context, name: &str, parameters: u32) -> Code {
	let binding = context.host(Hash::type_hash(["tiny", name])).unwrap();
	let mut builder = Builder::default();
	let id = builder.host(binding).unwrap();
	let mut function = Function::new(parameters + 1, parameters).unwrap();
	let indices: std::vec::Vec<_> = (0..parameters).collect();
	let (args_start, args_len) = function.arguments(&indices).unwrap();
	function
		.push(
			Op::Call {
				out: parameters,
				function: id,
				args_start,
				args_len,
			},
			location(),
		)
		.unwrap();
	function
		.push(Op::Return { value: parameters }, location())
		.unwrap();
	builder.push(function).unwrap();
	builder.finish().unwrap()
}
pub(super) fn executor(context: &Context) -> Executor {
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	executor
}
pub(super) fn installed(module: Module) -> Context {
	let mut context = Context::new();
	context.install(module).unwrap();
	context
}

#[test]
#[cfg_attr(miri, ignore = "focused host Miri: exact-name operator run only")]
fn minimal_scalar_memory_call() {
	let mut module = Module::with_item(["tiny"]).unwrap();
	module.host_function("add", |a: i64, b: i64| a + b).unwrap();
	let context = installed(module);
	let code = code(&context, "add", 2);
	let mut executor = executor(&context);
	let mut store = Store::new(Limits::default()).unwrap();
	let a = store.root_i64(2);
	let b = store.root_i64(3);
	let result = executor
		.invoke_code(&code, &mut store, 0, &[&a, &b], 100)
		.unwrap();
	assert_eq!(result.value, Value::I64(5));
	store.root_release(result).unwrap();
	store.root_release(a).unwrap();
	store.root_release(b).unwrap();
	assert_eq!(store.live_entries(), 0);
	assert!(executor.is_idle());
}

#[test]
#[cfg_attr(miri, ignore = "focused host Miri: exact-name operator run only")]
fn minimal_string_alias_memory_call() {
	let mut module = Module::with_item(["tiny"]).unwrap();
	module
		.host_function("cat", |a: &str, b: &str| -> std::string::String {
			assert_eq!(a.as_ptr(), b.as_ptr());
			format!("{a}{b}")
		})
		.unwrap();
	let context = installed(module);
	let code = code(&context, "cat", 2);
	let mut executor = executor(&context);
	let mut store = Store::new(Limits::default()).unwrap();
	let input = store.root_string("x").unwrap();
	let result = executor
		.invoke_code(&code, &mut store, 0, &[&input, &input], 100)
		.unwrap();
	assert_eq!(store.root_text(&result).unwrap(), "xx");
	store.root_release(result).unwrap();
	store.root_release(input).unwrap();
	assert_eq!(store.live_entries(), 0);
	assert!(executor.is_idle());
}

#[test]
#[cfg_attr(miri, ignore = "focused host Miri: exact-name operator run only")]
fn minimal_owned_variants() {
	let mut module = Module::with_item(["tiny"]).unwrap();
	module
		.host_function("o", || -> Option<std::string::String> { Some("x".into()) })
		.unwrap();
	module
		.host_function("e", || -> core::result::Result<i64, std::string::String> {
			Err("y".into())
		})
		.unwrap();
	let context = installed(module);
	let mut executor = executor(&context);
	let mut store = Store::new(Limits::default()).unwrap();
	for (name, tag, flag, text) in [
		("o", Type::Option, true, "x"),
		("e", Type::Result, false, "y"),
	] {
		let code = code(&context, name, 0);
		let root = executor
			.invoke_code(&code, &mut store, 0, &[], 100)
			.unwrap();
		let (actual_tag, actual_flag, child) = store.variant_parts(root.value).unwrap();
		assert_eq!((actual_tag, actual_flag), (tag, flag));
		assert_eq!(store.text(child.unwrap()).unwrap(), text);
		store.root_release(root).unwrap();
		assert_eq!(store.live_entries(), 0);
		assert!(executor.is_idle());
	}
}

#[test]
#[cfg_attr(miri, ignore = "focused host Miri: exact-name operator run only")]
fn minimal_unwind_clears_scratch_and_is_reusable() {
	let mut module = Module::with_item(["tiny"]).unwrap();
	module
		.host_function("panic", |_: &str| -> i64 { panic!("tiny panic") })
		.unwrap();
	module.host_function("ok", || 7i64).unwrap();
	let context = installed(module);
	let failing = code(&context, "panic", 1);
	let good = code(&context, "ok", 0);
	let mut executor = executor(&context);
	let mut store = Store::new(Limits::default()).unwrap();
	let input = store.root_string("x").unwrap();
	let failure = executor
		.invoke_code(&failing, &mut store, 0, &[&input], 100)
		.unwrap_err();
	assert_eq!(failure.error.kind, ErrorKind::Host);
	assert_eq!(failure.error.detail, Detail::HostPanicked);
	assert_eq!(failure.host_message.as_deref(), Some("tiny panic"));
	store.root_release(input).unwrap();
	assert_eq!(store.live_entries(), 0);
	assert!(executor.is_idle());
	let root = executor
		.invoke_code(&good, &mut store, 0, &[], 100)
		.unwrap();
	assert_eq!(root.value, Value::I64(7));
	store.root_release(root).unwrap();
	assert_eq!(store.live_entries(), 0);
}

#[test]
#[cfg_attr(miri, ignore = "focused host Miri: exact-name operator run only")]
fn minimal_identity_mismatch_has_no_effect() {
	use std::sync::{
		atomic::{AtomicUsize, Ordering},
		Arc,
	};
	let calls = Arc::new(AtomicUsize::new(0));
	fn context(calls: Arc<AtomicUsize>) -> Context {
		let mut module = Module::with_item(["tiny"]).unwrap();
		module
			.host_function("f", move || {
				calls.fetch_add(1, Ordering::SeqCst);
				1i64
			})
			.unwrap();
		installed(module)
	}
	let first = context(calls.clone());
	let second = context(calls.clone());
	let code = code(&first, "f", 0);
	let mut executor = executor(&second);
	let mut store = Store::new(Limits::default()).unwrap();
	let failure = executor
		.invoke_code(&code, &mut store, 0, &[], 100)
		.unwrap_err();
	assert_eq!(failure.error.kind, ErrorKind::InvalidCode);
	assert!(failure.error.location.is_none());
	assert_eq!(calls.load(Ordering::SeqCst), 0);
	assert_eq!(store.live_entries(), 0);
	assert!(executor.is_idle());
}

#[test]
#[cfg_attr(miri, ignore = "focused host Miri: exact-name operator run only")]
fn minimal_malformed_shapes_drop_outputs_and_allow_reuse() {
	use std::sync::{
		atomic::{AtomicUsize, Ordering},
		Arc,
	};
	for (which, shape) in [
		(0u8, HostOutputKind::Option(HostType::I64)),
		(1, HostOutputKind::Result(HostType::I64, HostType::I64)),
		(2, HostOutputKind::Scalar(HostType::I64)),
		(3, HostOutputKind::Scalar(HostType::String)),
	] {
		let calls = Arc::new(AtomicUsize::new(0));
		let captured = calls.clone();
		let mut module = Module::with_item(["tiny"]).unwrap();
		module
			.raw_function("bad", move |memory: &mut dyn stock::Memory, _, _, out| {
				captured.fetch_add(1, Ordering::SeqCst);
				match which {
					0 => memory.store(out, "wrong")?,
					1 => memory.store(out, Some(stock::Value::from(1i64)))?,
					2 => memory.store(
						out,
						Some(stock::Value::new(Some(stock::Value::from(1i64)))?),
					)?,
					3 => memory.store(out, 1i64)?,
					_ => unreachable!(),
				}
				Ok(())
			})
			.build()
			.unwrap();
		module.host_function("ok", || 7i64).unwrap();
		let mut context = installed(module);
		context
			.host_for_test(
				Hash::type_hash(["tiny", "bad"]),
				HostSignature {
					arity: 0,
					arguments: [HostType::Unit; 4],
					output: shape,
				},
			)
			.unwrap();
		let bad = code(&context, "bad", 0);
		let good = code(&context, "ok", 0);
		let mut executor = executor(&context);
		let mut store = Store::new(Limits::default()).unwrap();
		let failure = executor
			.invoke_code(&bad, &mut store, 0, &[], 100)
			.unwrap_err();
		assert_eq!(failure.error.kind, ErrorKind::InvalidCode);
		let diagnostic = failure.host_message.as_deref().unwrap();
		assert!(diagnostic.starts_with("tiny::bad"), "{diagnostic}");
		if which != 2 {
			assert!(diagnostic.contains("Expected"), "{diagnostic}");
		}
		assert_eq!(failure.error.location, Some(location()));
		assert!(failure.cleanup_error.is_none());
		assert_eq!(calls.load(Ordering::SeqCst), 1);
		assert!(executor.is_idle());
		assert_eq!(store.live_entries(), 0);
		assert_eq!(store.payload_bytes(), 0);
		let root = executor
			.invoke_code(&good, &mut store, 0, &[], 100)
			.unwrap();
		assert_eq!(root.value, Value::I64(7));
		store.root_release(root).unwrap();
		assert_eq!(store.live_entries(), 0);
		assert_eq!(calls.load(Ordering::SeqCst), 1);
	}
}

#[test]
fn typed_host_conversion_metadata_comes_from_the_real_native_error() {
	use crate::TypeHash;
	use core::cmp::Ordering;
	let mut executor = Executor::new().unwrap();
	let native = i64::from_value(stock::Value::from(Ordering::Less)).unwrap_err();
	let native = stock::VmError::with_error(
		stock::VmError::from(native),
		stock::VmErrorKind::BadArgument { arg: 0 },
	);
	let error = executor.host_error(native);
	assert_eq!(error.kind, ErrorKind::Host);
	assert_eq!(
		error.detail,
		Detail::HostExpectedNumber {
			actual: Ordering::HASH,
			arg: Some(0)
		}
	);
	assert_eq!(
		error.detail.numeric_argument(),
		Some((crate::execution::error::HostCause::ExpectedNumber, 0))
	);
	let native = bool::from_value(stock::Value::from(Ordering::Greater)).unwrap_err();
	let native = stock::VmError::with_error(
		stock::VmError::from(native),
		stock::VmErrorKind::BadArgument { arg: 1 },
	);
	let error = executor.host_error(native);
	assert_eq!(
		error.detail,
		Detail::HostExpectedType {
			expected: bool::HASH,
			actual: Ordering::HASH,
			arg: Some(1)
		}
	);
	assert_eq!(
		error.detail.numeric_argument(),
		Some((crate::execution::error::HostCause::ExpectedType, 1))
	);
	assert_eq!(core::mem::size_of::<Detail>(), 32);
	assert_eq!(core::mem::size_of::<Error>(), 88);
	assert_eq!(core::mem::size_of::<Failure>(), 272);
}

#[test]
fn failure_display_keeps_native_type_and_number_conversion_messages() {
	use crate::execution::frontend::Program;
	use std::string::ToString;
	let mut module = Module::with_item(["tiny"]).unwrap();
	module.host_function("expect_bool", |_: bool| ()).unwrap();
	module.host_function("expect_i64", |_: i64| ()).unwrap();
	let context = installed(module);
	for (name, expected) in [
		(
			"expect_bool",
			"Expected type `std::bool` but found `std::cmp::Ordering`",
		),
		(
			"expect_i64",
			"Expected number type, but found `std::cmp::Ordering`",
		),
	] {
		let program = Program::for_diagnostics_test(code(&context, name, 1));
		let mut executor = executor(&context);
		let mut store = Store::new(Limits::default()).unwrap();
		let input = store.root_ordering(core::cmp::Ordering::Less);
		let failure = executor
			.invoke_code(&program.code, &mut store, 0, &[&input], 100)
			.unwrap_err();
		assert_eq!(failure.host_message.as_deref(), Some(expected));
		assert_eq!(failure.message(&program).to_string(), expected);
		assert!(failure.cleanup_error.is_none());
		store.root_release(input).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		assert!(executor.is_idle());
	}
}

#[test]
fn string_input_owned_rejection_identity_and_effect_once() {
	use crate::host::StringOrRejected;
	use std::sync::{
		atomic::{AtomicUsize, Ordering},
		Arc,
	};
	let effects = Arc::new(AtomicUsize::new(0));
	let seen = effects.clone();
	let mut module = Module::with_item(["tiny"]).unwrap();
	module.host_function_string_input("text", |_: crate::Value| -> core::result::Result<std::string::String, std::string::String> { panic!("legacy must not run") },
        move |v: StringOrRejected| -> core::result::Result<std::string::String, std::string::String> {
            match v.as_str() {
                None => Err("expected text".into()),
                Some(s) => {seen.fetch_add(1,Ordering::SeqCst);Ok(s.into())}
            }
        },None).unwrap();
	let context = installed(module);
	let code = code(&context, "text", 1);
	let mut executor = executor(&context);
	let mut store = Store::new(Limits::default()).unwrap();
	let text = store.root_string("retained").unwrap();
	let number = store.root_i64(7);
	// A nonrepresentable Vec reaches the adapter only as a rejection, not its
	// manufactured empty-Vec witness. Its original graph stays in the store.
	let vector = store.root_list(Type::Vec, &[&text]).unwrap();
	for (input, success, expected) in [
		(&number, false, "expected text"),
		(&vector, false, "expected text"),
		(&text, true, "retained"),
	] {
		let result = executor
			.invoke_code(&code, &mut store, 0, &[input], 100)
			.unwrap();
		let (tag, ok, child) = store.variant_parts(result.value).unwrap();
		assert_eq!((tag, ok), (Type::Result, success));
		assert_eq!(store.text(child.unwrap()).unwrap(), expected);
		store.root_release(result).unwrap();
		assert_eq!(store.root_text(&text).unwrap(), "retained");
	}
	assert_eq!(effects.load(Ordering::SeqCst), 1);
	// Internal negative control bypasses the public typed boundary deliberately.
	executor.configured_host_runtime =
		Some(crate::sync::Arc::try_new(context.runtime().unwrap()).unwrap());
	assert!(executor
		.invoke_code(&code, &mut store, 0, &[&text], 100)
		.is_err());
	assert_eq!(effects.load(Ordering::SeqCst), 1);
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	store.root_release(vector).unwrap();
	store.root_release(number).unwrap();
	store.root_release(text).unwrap();
	assert_eq!(store.live_entries(), 0);
	// All input conversion succeeds, the host effect occurs, then Result import
	// fails because the store has no free entry. No retry is allowed.
	let mut tight = Store::new(Limits {
		entries: 1,
		bytes: 4096,
	})
	.unwrap();
	let input = tight.root_string("x").unwrap();
	assert!(executor
		.invoke_code(&code, &mut tight, 0, &[&input], 100)
		.is_err());
	assert_eq!(effects.load(Ordering::SeqCst), 2);
	assert!(executor.is_idle());
	tight.root_release(input).unwrap();

	assert_eq!(tight.live_entries(), 0);
}

#[test]
fn string_input_failure_cleanup_before_and_after_host_entry() {
	use crate::host::StringOrRejected;
	let mut module = Module::with_item(["tiny"]).unwrap();
	module
		.host_function_string_input(
			"panic",
			|_: crate::Value| 0i64,
			|text: StringOrRejected| -> i64 {
				assert_eq!(text.as_str(), Some("x"));
				panic!("string adapter panic")
			},
			None,
		)
		.unwrap();
	let context = installed(module);
	let code = code(&context, "panic", 1);
	let mut executor = executor(&context);
	for fuel in [0, 100] {
		let mut store = Store::new(Limits {
			entries: 2,
			bytes: 4096,
		})
		.unwrap();
		let input = store.root_string("x").unwrap();
		let before = (store.live_entries(), store.payload_bytes());
		let error = executor
			.invoke_code(&code, &mut store, 0, &[&input], fuel)
			.unwrap_err();
		if fuel == 0 {
			assert_eq!(error.error.kind, ErrorKind::FuelExhausted);
		} else {
			assert_eq!(error.error.detail, Detail::HostPanicked);
			assert_eq!(error.host_message.as_deref(), Some("string adapter panic"));
		}
		assert_eq!(store.root_text(&input).unwrap(), "x");
		assert_eq!((store.live_entries(), store.payload_bytes()), before);
		assert!(executor.is_idle());
		store.root_release(input).unwrap();
		assert_eq!(store.live_entries(), 0);
	}
}

#[test]
fn owned_tree_routes_are_exclusive_and_output_marker_is_rejected() {
	use crate::function::host::HostEnrollment;
	use crate::host::{OutputCertificate, OutputShape, OwnedTreeInput};
	let mut store = Store::new(Limits::default()).unwrap();
	let vec = store.root_list(Type::Vec, &[]).unwrap();
	let tuple = store.root_list(Type::Tuple, &[]).unwrap();
	for &kind in HostType::ALL {
		for value in [
			vec.value,
			tuple.value,
			Value::Function { code: 1, id: 0 },
			Value::Type(Type::I64),
		] {
			let route = input(&store, value, kind);
			if kind == HostType::OwnedTreeInput {
				assert!(matches!(route, Input::Plain));
			} else {
				assert!(matches!(
					route,
					Input::Wrong(_) | Input::Function | Input::TypeValue
				));
			}
		}
	}
	for value in [
		witness(Type::Vec).unwrap(),
		witness(Type::Object).unwrap(),
		witness(Type::Option).unwrap(),
		witness(Type::Result).unwrap(),
	] {
		assert!(OwnedTreeInput::from_value(value).is_err());
	}
	for output in [
		HostOutputKind::Scalar(HostType::OwnedTreeInput),
		HostOutputKind::Option(HostType::OwnedTreeInput),
		HostOutputKind::Result(HostType::OwnedTreeInput, HostType::String),
		HostOutputKind::Result(HostType::String, HostType::OwnedTreeInput),
	] {
		assert!(!HostEnrollment {
			signature: HostSignature {
				arity: 0,
				arguments: [HostType::Unit; 4],
				output
			},
			certificate: None
		}
		.admitted());
	}
	for output in [HostOutputKind::Dynamic, HostOutputKind::ResultDynamicString] {
		assert!(!HostEnrollment {
			signature: HostSignature {
				arity: 0,
				arguments: [HostType::Unit; 4],
				output
			},
			certificate: Some(OutputCertificate {
				nodes: &[
					OutputShape::Result(1, 2),
					OutputShape::Scalar(HostType::OwnedTreeInput),
					OutputShape::Scalar(HostType::String)
				],
				root: 0
			})
		}
		.admitted());
	}
	store.root_release(vec).unwrap();
	store.root_release(tuple).unwrap();
}

#[test]
fn owned_tree_budget_and_panic_cleanup() {
	use crate::host::OwnedTreeInput;
	use std::sync::{
		atomic::{AtomicUsize, Ordering},
		Arc,
	};
	let effects = Arc::new(AtomicUsize::new(0));
	let seen = effects.clone();
	let mut m = Module::with_item(["tiny"]).unwrap();
	m.host_function_tree_input(
		"tree",
		|_: crate::Value| 0i64,
		move |tree: OwnedTreeInput| -> i64 {
			seen.fetch_add(1, Ordering::SeqCst);
			assert!(tree.node(0).is_some());
			panic!("owned packet cleanup");
		},
	)
	.unwrap();
	let context = installed(m);
	let code = code(&context, "tree", 1);
	let mut exec = executor(&context);
	let mut store = Store::new(Limits {
		entries: 100,
		bytes: 1024,
	})
	.unwrap();
	let a = store.root_list(Type::Vec, &[]).unwrap();
	let b = store.root_list(Type::Vec, &[&a, &a]).unwrap();
	let failure = exec
		.invoke_code(&code, &mut store, 0, &[&b], 100)
		.unwrap_err();
	assert_eq!(failure.error.kind, ErrorKind::StoreCapacity);
	assert_eq!(failure.error.operation, "owned host input bytes");
	assert_eq!(effects.load(Ordering::SeqCst), 0);
	assert!(exec.is_idle());
	store.root_release(b).unwrap();
	store.root_release(a).unwrap();
	assert_eq!(store.live_entries(), 0);
	let mut store = Store::new(Limits::default()).unwrap();
	let text = store.root_string("kept").unwrap();
	let list = store.root_list(Type::Vec, &[&text, &text]).unwrap();
	assert!(exec
		.invoke_code(&code, &mut store, 0, &[&list], 100)
		.is_err());
	assert_eq!(effects.load(Ordering::SeqCst), 1);
	assert!(exec.is_idle());
	assert_eq!(store.root_text(&text).unwrap(), "kept");
	store.root_release(list).unwrap();
	store.root_release(text).unwrap();
	assert_eq!(store.live_entries(), 0);
}

#[test]
fn aborting_scalar_return_cleanup_and_recovery() {
	use crate::host::{HostOutput, HostOutputKind, HostType};
	assert_eq!(
		<core::result::Result<std::string::String, stock::VmError> as HostOutput>::SHAPE,
		HostOutputKind::Scalar(HostType::String)
	);
	assert_eq!(
		<core::result::Result<std::string::String, std::string::String> as HostOutput>::SHAPE,
		HostOutputKind::Result(HostType::String, HostType::String)
	);
	let mut module = Module::with_item(["tiny"]).unwrap();
	module
		.host_function(
			"aborting",
			|text: &str| -> core::result::Result<std::string::String, stock::VmError> {
				if text == "stop" {
					Err(stock::VmError::panic("bounded stop"))
				} else {
					Ok(std::string::String::from(text))
				}
			},
		)
		.unwrap();
	let context = installed(module);
	let code = code(&context, "aborting", 1);
	let mut executor = executor(&context);
	let mut store = Store::new(Limits::default()).unwrap();
	let stop = store.root_string("stop").unwrap();
	let good = store.root_string("retained").unwrap();
	let entries = store.live_entries();
	let failure = executor
		.invoke_code(&code, &mut store, 0, &[&stop], 100)
		.unwrap_err();
	assert_eq!(failure.error.kind, ErrorKind::Panic);
	assert_eq!(failure.error.detail, Detail::PanicMessage);
	assert_eq!(failure.panic_message.as_deref(), Some("bounded stop"));
	assert_eq!(store.live_entries(), entries);
	assert_eq!(store.root_text(&stop).unwrap(), "stop");
	let output = executor
		.invoke_code(&code, &mut store, 0, &[&good], 100)
		.unwrap();
	assert_eq!(store.root_text(&output).unwrap(), "retained");
	store.root_release(output).unwrap();
	assert_eq!(store.root_text(&good).unwrap(), "retained");
	store.root_release(stop).unwrap();
	store.root_release(good).unwrap();
	assert_eq!(store.live_entries(), 0);
}
