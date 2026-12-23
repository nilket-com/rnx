//! Output certificates are declarations, never inferred from output samples.
use super::*;
use crate::execution::{
	error::Refusal,
	execute::Executor,
	frontend,
	heap::{Limits, Store},
};
use crate::{Context, Diagnostics, Module, Source, Sources};
fn compile(context: &Context, source: &str) -> crate::execution::error::Result<frontend::Program> {
	let mut sources = Sources::new();
	sources.insert(Source::memory(source).unwrap()).unwrap();
	frontend::compile(&mut sources, context, &mut Diagnostics::new(), 1)
}
fn value() -> crate::Value {
	crate::Value::from(7i64)
}
#[test]
fn undeclared_and_unimportable_outputs_refuse_before_host_effects() {
	use std::sync::{
		atomic::{AtomicUsize, Ordering},
		Arc,
	};
	let calls = Arc::new(AtomicUsize::new(0));
	let mut module = Module::new();
	let count = calls.clone();
	module
		.host_function("undeclared", move || {
			count.fetch_add(1, Ordering::SeqCst);
			value()
		})
		.unwrap();
	let count = calls.clone();
	module
		.host_function_with_output(
			"mixed",
			move || {
				count.fetch_add(1, Ordering::SeqCst);
				value()
			},
			OutputCertificate {
				nodes: &[
					OutputShape::Union(&[1, 2]),
					OutputShape::Scalar(HostType::I64),
					OutputShape::Unsupported(Hash::EMPTY),
				],
				root: 0,
			},
		)
		.unwrap();
	for (name, certificate) in [
		(
			"bad_index",
			OutputCertificate {
				nodes: &[OutputShape::Vec(1)],
				root: 0,
			},
		),
		(
			"bad_root",
			OutputCertificate {
				nodes: &[],
				root: 0,
			},
		),
		(
			"empty_union",
			OutputCertificate {
				nodes: &[OutputShape::Union(&[])],
				root: 0,
			},
		),
	] {
		module
			.host_function_with_output(name, value, certificate)
			.unwrap();
	}
	module
		.host_function_with_output(
			"wrong_result",
			|| -> Result<crate::Value, std::string::String> { Ok(value()) },
			OutputCertificate {
				nodes: &[OutputShape::Scalar(HostType::I64)],
				root: 0,
			},
		)
		.unwrap();
	let mut context = Context::new();
	context.install(module).unwrap();
	for name in [
		"undeclared",
		"mixed",
		"bad_index",
		"bad_root",
		"empty_union",
		"wrong_result",
	] {
		assert!(context.lookup_function(Hash::type_hash([name])).is_some());
		assert!(context.host(Hash::type_hash([name])).is_none());
		for args in ["", "1"] {
			let err = compile(&context, &std::format!("pub fn main(){{{name}({args})}}"))
				.err()
				.unwrap();
			assert_eq!(err.refusal, Some(Refusal::Native));
		}
	}
	assert_eq!(calls.load(Ordering::SeqCst), 0);
}
#[test]
fn certified_dynamic_and_typed_outputs_remain_exact() {
	let mut module = Module::new();
	module
		.host_function_with_output(
			"dynamic",
			value,
			OutputCertificate {
				nodes: &[OutputShape::Scalar(HostType::I64)],
				root: 0,
			},
		)
		.unwrap();
	module.host_function("typed", || 9i64).unwrap();
	module
		.host_function_with_output(
			"json",
			|| -> Result<crate::Value, std::string::String> { Ok(crate::Value::unit()) },
			OutputCertificate::JSON_RESULT,
		)
		.unwrap();
	let mut context = Context::new();
	context.install(module).unwrap();
	let program = compile(&context, "pub fn main(){dynamic()+typed()}").unwrap();
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let root = executor
		.invoke(
			&program,
			&mut store,
			program.function(Hash::type_hash(["main"])).unwrap(),
			&[],
			100,
		)
		.unwrap();
	assert_eq!(root.value, crate::execution::value::Value::I64(16));
	store.root_release(root).unwrap();
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	assert!(compile(&context, "pub fn main(){json()}").is_ok());
}
#[test]
fn recursive_shape_graph_checks_every_union_alternative() {
	const GRAPH: &[OutputShape] = &[
		OutputShape::Vec(0),
		OutputShape::Tuple(&[0, 2]),
		OutputShape::Ordering,
		OutputShape::Object(1),
		OutputShape::Option(3),
		OutputShape::Result(4, 2),
		OutputShape::Union(&[0, 1, 2, 3, 4, 5]),
	];
	assert!(OutputCertificate {
		nodes: GRAPH,
		root: 6
	}
	.importable());
	assert!(OutputCertificate::JSON_RESULT.certifies(HostOutputKind::ResultDynamicString));
	assert!(!OutputCertificate::JSON_RESULT.certifies(HostOutputKind::Scalar(HostType::I64)));
}

#[test]
fn concrete_owned_outputs_require_certificates_and_release_imports() {
	use std::sync::{
		atomic::{AtomicUsize, Ordering},
		Arc,
	};
	const LIST: OutputCertificate = OutputCertificate {
		nodes: &[OutputShape::Scalar(HostType::String), OutputShape::Vec(0)],
		root: 1,
	};
	const RESULT_LIST: OutputCertificate = OutputCertificate {
		nodes: &[
			OutputShape::Scalar(HostType::String),
			OutputShape::Vec(0),
			OutputShape::Result(1, 0),
		],
		root: 2,
	};
	const OPTIONAL: OutputCertificate = OutputCertificate {
		nodes: &[
			OutputShape::Scalar(HostType::String),
			OutputShape::Option(0),
			OutputShape::Result(1, 0),
		],
		root: 2,
	};
	let calls = Arc::new(AtomicUsize::new(0));
	let mut module = Module::new();
	let count = calls.clone();
	module
		.host_function("uncertified", move || {
			count.fetch_add(1, Ordering::SeqCst);
			std::vec![std::string::String::from("x")]
		})
		.unwrap();
	module
		.host_function_with_output("list", || std::vec![std::string::String::from("x")], LIST)
		.unwrap();
	module
		.host_function_with_output(
			"result_list",
			|| -> Result<std::vec::Vec<std::string::String>, std::string::String> {
				Ok(std::vec![std::string::String::from("x")])
			},
			RESULT_LIST,
		)
		.unwrap();
	module
		.host_function_with_output(
			"optional",
			|some: bool| -> Result<Option<std::string::String>, std::string::String> {
				Ok(some.then(|| std::string::String::from("x")))
			},
			OPTIONAL,
		)
		.unwrap();
	module
		.host_function_with_output(
			"failed",
			|| -> Result<Option<std::string::String>, std::string::String> {
				Err(std::string::String::from("expected"))
			},
			OPTIONAL,
		)
		.unwrap();
	let mut context = Context::with_default_modules().unwrap();
	context.install(module).unwrap();
	assert_eq!(
		compile(&context, "pub fn main(){uncertified()}")
			.err()
			.unwrap()
			.refusal,
		Some(Refusal::Native)
	);
	assert_eq!(calls.load(Ordering::SeqCst), 0);
	for source in [
		"pub fn main(){list()[0]==\"x\"}",
		"pub fn main(){result_list().unwrap()[0]==\"x\"}",
		"pub fn main(){optional(true).unwrap().unwrap()==\"x\"}",
		"pub fn main(){optional(false).unwrap().is_none()}",
		"pub fn main(){failed().is_err()}",
	] {
		let program = compile(&context, source).unwrap();
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let root = executor
			.invoke(
				&program,
				&mut store,
				program.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				1000,
			)
			.unwrap();
		assert_eq!(root.value, crate::execution::value::Value::Bool(true));
		store.root_release(root).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[test]
fn owned_output_effect_once_and_failed_conversion_releases_nothing_twice() {
	use std::sync::{
		atomic::{AtomicUsize, Ordering},
		Arc,
	};
	let calls = Arc::new(AtomicUsize::new(0));
	let count = calls.clone();
	let mut module = Module::new();
	module
		.host_function_with_output(
			"effect",
			move |_: i64| {
				count.fetch_add(1, Ordering::SeqCst);
				std::vec![std::string::String::from("owned")]
			},
			OutputCertificate {
				nodes: &[OutputShape::Scalar(HostType::String), OutputShape::Vec(0)],
				root: 1,
			},
		)
		.unwrap();
	let mut context = Context::with_default_modules().unwrap();
	context.install(module).unwrap();
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	for (source, bytes, expected_calls, success) in [
		("pub fn main(){effect(false)}", 1024, 0, false),
		("pub fn main(){effect(0)}", 0, 1, false),
		("pub fn main(){effect(0)}", 1024, 2, true),
	] {
		let program = compile(&context, source).unwrap();
		let mut store = Store::new(Limits { entries: 64, bytes }).unwrap();
		let result = executor.invoke(
			&program,
			&mut store,
			program.function(Hash::type_hash(["main"])).unwrap(),
			&[],
			1000,
		);
		assert_eq!(result.is_ok(), success);
		assert_eq!(calls.load(Ordering::SeqCst), expected_calls);
		if let Ok(root) = result {
			store.root_release(root).unwrap();
		}
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

const BINARY: OutputCertificate = OutputCertificate {
	nodes: &[
		OutputShape::Result(1, 2),
		OutputShape::Bytes,
		OutputShape::Scalar(HostType::String),
	],
	root: 0,
};

fn binary_result() -> Result<crate::Value, std::string::String> {
	Ok(crate::Value::new(crate::runtime::Bytes::from_slice(b"abc").unwrap()).unwrap())
}

#[test]
fn producer_certificate_is_checked_at_installation() {
	use OutputShape as S;
	const ERR: S = S::Scalar(HostType::String);
	const ROOT: S = S::Result(1, 2);
	let invalid: &[&'static [S]] = &[
		&[],
		&[S::Bytes],
		&[ROOT, S::Bytes],
		&[ROOT, S::Bytes, S::Bytes],
		&[ROOT, S::Scalar(HostType::I64), ERR],
		&[ROOT, S::Bytes, ERR, S::Object(4)],
		&[ROOT, S::Bytes, ERR, S::Fields(&[("a", 1), ("a", 2)])],
		&[ROOT, S::Bytes, ERR, S::Fields(&[("a", 4)])],
		&[ROOT, S::Bytes, ERR, S::Union(&[])],
		&[ROOT, S::Bytes, ERR, S::Union(&[4]), S::Union(&[3])],
		&[ROOT, S::Bytes, ERR, S::Union(&[1; 65])],
		&[ROOT, S::Bytes, ERR, S::Tuple(&[1; 65])],
		&[
			ROOT,
			S::Bytes,
			ERR,
			S::Fields(&[(
				"abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklm",
				1,
			)]),
		],
		&[ROOT, S::Bytes, ERR, S::Scalar(HostType::OwnedTreeInput)],
		&[ROOT, S::Bytes, ERR, S::Unsupported(Hash::EMPTY)],
	];
	for &nodes in invalid {
		let mut m = Module::new();
		m.host_function_producer(
			"source",
			value,
			binary_result,
			OutputCertificate { nodes, root: 0 },
		)
		.unwrap();
		let mut c = Context::new();
		c.install(m).unwrap();
		assert!(c.lookup_function(Hash::type_hash(["source"])).is_some());
		assert!(c.host(Hash::type_hash(["source"])).is_none(), "{nodes:?}");
	}
	const fn nodes<const N: usize>() -> [S; N] {
		let mut v = [S::Bytes; N];
		v[0] = ROOT;
		v[2] = ERR;
		v
	}
	const FULL: [S; 64] = nodes();
	const LARGE: [S; 65] = nodes();
	for (nodes, ok) in [(&FULL[..], true), (&LARGE[..], false)] {
		assert_eq!(OutputCertificate { nodes, root: 0 }.valid_producer(), ok);
	}
	assert!(!OutputCertificate {
		root: usize::MAX,
		..BINARY
	}
	.valid_producer());
	assert!(OutputCertificate {
		nodes: &[ROOT, S::Union(&[3]), ERR, S::Union(&[1, 4]), S::Bytes],
		root: 0
	}
	.valid_producer());
}

#[test]
fn producer_permission_belongs_to_one_installed_adapter() {
	use std::sync::{
		atomic::{AtomicUsize, Ordering},
		Arc,
	};
	let calls = Arc::new(AtomicUsize::new(0));
	let install = |mode| {
		let mut m = Module::new();
		let count = calls.clone();
		let call = move || {
			count.fetch_add(1, Ordering::SeqCst);
			binary_result()
		};
		match mode {
			0 => {
				m.function("produce", call).build().unwrap();
			}
			1 => {
				m.host_function_with_output("produce", call, BINARY)
					.unwrap();
			}
			_ => {
				m.host_function_producer("produce", value, call, BINARY)
					.unwrap();
			}
		}
		let mut c = Context::with_default_modules().unwrap();
		c.install(m).unwrap();
		c
	};
	let source = "pub fn main(){produce()}";
	let original = install(2);
	let program = compile(&original, source).unwrap();
	let mut executor = Executor::new().unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let main = Hash::type_hash(["main"]);
	for mode in 0..3 {
		let other = install(mode);
		executor
			.set_host_runtime(Some(other.execution_runtime().unwrap()))
			.unwrap();
		assert!(executor
			.invoke(
				&program,
				&mut store,
				program.function(main).unwrap(),
				&[],
				100
			)
			.unwrap_err()
			.remaining_work
			.is_none());
		assert_eq!(calls.load(Ordering::SeqCst), 0);
		let own = compile(&other, source);
		if mode < 2 {
			assert_eq!(own.err().unwrap().refusal, Some(Refusal::Native));
		} else {
			let own = own.unwrap();
			let root = executor
				.invoke(&own, &mut store, own.function(main).unwrap(), &[], 100)
				.unwrap();
			store.root_release(root).unwrap();
			assert_eq!(calls.load(Ordering::SeqCst), 1);
		}
	}
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}
