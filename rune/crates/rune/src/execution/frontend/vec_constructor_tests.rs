//! Stock constructor outputs, errors and exact provider certification.
use super::*;
use crate::execution::{
	execute::Executor,
	heap::{Limits, Store},
	value::Value,
};
use crate::Module;
use std::string::ToString;

fn compile_source(source: &str, context: &Context) -> Result<Program> {
	let mut sources = Sources::new();
	sources
		.insert(crate::Source::memory(source).unwrap())
		.unwrap();
	super::compile(&mut sources, context, &mut Diagnostics::new(), 20)
}

#[test]
fn vec_constructors_match_stock_and_release_every_reservation() {
	check_vec_mutation_ownership();
	let source = r#"fn make(n){Vec::with_capacity(n)} pub fn main(){
		let empty=Vec::new(); let total=empty.len() as i64;
		for n in [0,1,5,5000]{let v=make(n); v.push(n); total+=v[0];}
		total as i64
	}"#;
	let context = Context::with_default_modules().unwrap();
	let mut sources = Sources::new();
	sources
		.insert(crate::Source::memory(source).unwrap())
		.unwrap();
	let mut stock = crate::prepare(&mut sources)
		.with_context(&context)
		.build_vm()
		.unwrap();
	let expected: i64 = crate::from_value(stock.call(["main"], ()).unwrap()).unwrap();
	assert_eq!(expected, 5006);
	let program = compile_source(source, &context).unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let mut executor = Executor::new().unwrap();
	for _ in 0..2 {
		let root = executor
			.invoke(
				&program,
				&mut store,
				program.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				10000,
			)
			.unwrap();
		assert!(matches!(store.import(&root).unwrap(), Value::I64(got) if got == expected));
		store.root_release(root).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		assert!(executor.is_idle());
	}
}

#[test]
fn vec_constructor_errors_match_stock_messages() {
	for (call, kind) in [
		("Vec::with_capacity(-1)", ErrorKind::IntegerCoercion),
		("Vec::with_capacity(true)", ErrorKind::Type),
		("Vec::with_capacity(1.0)", ErrorKind::Type),
		(
			"Vec::with_capacity(9223372036854775807)",
			ErrorKind::Allocation,
		),
		("Vec::new(1)", ErrorKind::ArgumentCount),
		("Vec::with_capacity()", ErrorKind::ArgumentCount),
	] {
		let source = std::format!("pub fn main(){{{call}}}");
		let context = Context::with_default_modules().unwrap();
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(&source).unwrap())
			.unwrap();
		let mut stock = crate::prepare(&mut sources)
			.with_context(&context)
			.build_vm()
			.unwrap();
		let expected = stock.call(["main"], ()).unwrap_err().to_string();
		let program = compile_source(&source, &context).unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let mut executor = Executor::new().unwrap();
		let failure = executor
			.invoke(
				&program,
				&mut store,
				program.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				1000,
			)
			.unwrap_err();
		assert_eq!(failure.error.kind, kind, "{call}");
		assert!(failure.error.refusal.is_none());
		assert_eq!(failure.message(&program).to_string(), expected, "{call}");
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		assert!(executor.is_idle());
	}
}

#[test]
fn vec_constructor_custom_providers_are_not_certified() {
	check_vec_mutation_providers();
	let mut module = Module::with_crate_item("std", ["vec", "Vec"]).unwrap();
	module.function("new", || 42i64).build().unwrap();
	let mut context = Context::new();
	context.install(module).unwrap();
	assert!(!context.vec_constructor(false));
	assert!(!context.vec_constructor(true));
	let error = compile_source("pub fn main(){std::vec::Vec::new()}", &context)
		.err()
		.unwrap();
	assert_eq!(error.refusal, Some(Refusal::Native));
	assert!(error.location.is_some());
}

#[test]
fn vec_capacity_is_refused() {
	let context = Context::with_default_modules().unwrap();
	let error = compile_source("pub fn main(){Vec::new().capacity()}", &context)
		.err()
		.unwrap();
	assert!(error.refusal.is_some() && error.location.is_some());
}

#[test]
fn vec_constructor_capacity_contract_matches_stock_or_declares_allocator_divergence() {
	let contract: serde_json::Value =
		serde_json::from_str(include_str!("vec_constructor_contract.json")).unwrap();
	let limit = isize::MAX as usize / core::mem::size_of::<crate::runtime::Value>();
	for row in contract["rows"].as_array().unwrap() {
		let arg = match row["capacity"].as_str().unwrap() {
			"stock-layout-limit" => limit.to_string(),
			"stock-layout-limit-plus-one" => (limit + 1).to_string(),
			other => other.to_string(),
		};
		let source = row["source"].as_str().unwrap().replace("$capacity", &arg);
		let context = Context::with_default_modules().unwrap();
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(&source).unwrap())
			.unwrap();
		let mut stock = crate::prepare(&mut sources)
			.with_context(&context)
			.build_vm()
			.unwrap();
		let legacy_result = stock.call(["main"], ());
		if row["classification"] == "Intentional" {
			assert!(matches!(
				legacy_result.as_ref().unwrap_err().error().kind(),
				crate::runtime::VmErrorKind::AllocError { .. }
			));
			assert!(!row["rationale"].as_str().unwrap().is_empty());
		}
		let expected = legacy_result
			.map(|v| crate::from_value::<i64>(v).unwrap())
			.map_err(|e| e.to_string());
		let program = compile_source(&source, &context).unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let mut executor = Executor::new().unwrap();
		let actual = match executor.invoke(
			&program,
			&mut store,
			program.function(Hash::type_hash(["main"])).unwrap(),
			&[],
			1000,
		) {
			Ok(root) => {
				let Value::I64(value) = store.import(&root).unwrap() else {
					panic!()
				};
				store.root_release(root).unwrap();
				Ok(value)
			}
			Err(failure) => {
				assert!(failure.error.refusal.is_none());
				Err(failure.message(&program).to_string())
			}
		};
		match row["classification"].as_str().unwrap() {
			"Intentional" => assert_eq!(actual, Ok(row["fresh"].as_i64().unwrap())),
			"Exact" => {
				assert_eq!(expected, Ok(row["fresh"].as_i64().unwrap()));
				assert_eq!(actual, expected);
			}
			"Exact-error" => {
				assert!(expected.is_err());
				assert_eq!(actual, expected, "{}", row["id"]);
			}
			other => panic!("unknown constructor contract classification: {other}"),
		}
		std::eprintln!(
			"C18B3C_VEC_ORACLE {} {} stock={expected:?} execution={actual:?}",
			row["id"],
			row["classification"]
		);
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		assert!(executor.is_idle());
	}
}

fn check_vec_mutation_providers() {
	use crate::runtime::Vec as RuneVec;

	let mut module = Module::with_crate_item("std", ["vec"]).unwrap();
	module.ty::<RuneVec>().unwrap();
	module
		.associated_function("insert", |_: &mut RuneVec, _: i64, _: i64| 2i64)
		.unwrap();
	module
		.associated_function("remove", |_: &mut RuneVec, _: i64| 7i64)
		.unwrap();
	let mut custom = Context::new();
	custom.install(module).unwrap();
	let empty = Context::new();
	let mut standard = Context::with_default_modules().unwrap();
	for source in [
		"pub fn main(){std::vec::Vec::insert([1],0,9)}",
		"pub fn main(){std::vec::Vec::remove([1],0)}",
		"pub fn main(){std::vec::Vec::insert}",
		"pub fn main(){std::vec::Vec::remove}",
	] {
		compile_source(source, &standard).unwrap();
		for (context, refusal) in [
			(&empty, Refusal::FrontendDiagnostic),
			(&custom, Refusal::Native),
		] {
			let error = compile_source(source, context).err().unwrap();
			assert_eq!(error.refusal, Some(refusal));
			assert!(error.location.is_some());
		}
	}
	let mut duplicate = Module::new();
	duplicate
		.associated_function("insert", |_: &mut RuneVec, _: i64, _: i64| 1i64)
		.unwrap();
	assert!(standard.install(duplicate).is_err());
	let error = compile_source("pub fn main(){Vec::insert}", &standard)
		.err()
		.unwrap();
	assert_eq!(error.refusal, Some(Refusal::Native));
	assert!(error.location.is_some());
	compile_source("pub fn main(){Vec::remove}", &standard).unwrap();
}

fn check_vec_mutation_ownership() {
	let mut store = Store::new(Limits {
		entries: 8,
		bytes: 2 * core::mem::size_of::<Value>(),
	})
	.unwrap();
	let vector = store.vec_with_capacity(2).unwrap();
	let child = store.vec_with_capacity(0).unwrap();
	let bytes = store.payload_bytes();
	let index = Value::I64(0);
	store
		.vec_mutation(vector, index, Some(Value::I64(9)))
		.unwrap();
	store.vec_mutation(vector, index, Some(child)).unwrap();
	assert_eq!(store.payload_bytes(), bytes);
	assert_eq!(store.test_strong(child), 2);
	let before = store.state_for_test();
	let error = store.vec_mutation(vector, index, Some(child)).unwrap_err();
	assert_eq!(error.kind, ErrorKind::StoreCapacity);
	assert_eq!(store.state_for_test(), before);
	assert_eq!(store.test_strong(child), 2);
	store.release(child).unwrap();
	let removed = store.vec_mutation(vector, index, None).unwrap();
	assert_eq!(store.test_strong(removed), 1);
	assert_eq!(store.len(removed).unwrap(), 0);
	assert_eq!(store.payload_bytes(), bytes);
	assert!(matches!(
		store.vec_mutation(vector, index, None).unwrap(),
		Value::I64(9)
	));
	store.release(vector).unwrap();
	store.vec_mutation(removed, index, Some(removed)).unwrap();
	assert_eq!(store.test_strong(removed), 2);
	let owned = store.vec_mutation(removed, index, None).unwrap();
	assert_eq!(store.test_strong(owned), 2);
	store.release(owned).unwrap();
	store.release(removed).unwrap();
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}
