//! Frozen legacy oracles and the exact-self admission boundary.
use super::*;
use crate::execution::{
	execute::Executor,
	heap::{Limits, Store},
	value::Value,
};

struct Case {
	name: &'static str,
	source: &'static str,
	value: i64,
	admitted_before: bool,
	admitted_after: bool,
}

const CASES: &[Case] = &[
	Case{name:"capacity",source:"struct S;impl S{fn capacity(self){7}fn run(self){self.capacity()}}pub fn main(){S.run()}",value:7,admitted_before:false,admitted_after:true},
	Case{name:"contains",source:"struct S;impl S{fn contains(self,x){x+1}fn run(self){self.contains(8)}}pub fn main(){S.run()}",value:9,admitted_before:false,admitted_after:true},
	Case{name:"resize",source:"struct S;impl S{fn resize(self,n,x){n+x}fn run(self){self.resize(3,4)}}pub fn main(){S.run()}",value:7,admitted_before:false,admitted_after:true},
	Case{name:"is_empty",source:"struct S;impl S{fn is_empty(self){true}fn run(self){if self.is_empty(){1}else{0}}}pub fn main(){S.run()}",value:1,admitted_before:true,admitted_after:true},
	Case{name:"path_ingress",source:"struct S;impl S{fn capacity(self){7}fn run(self){self.capacity()}}pub fn main(){S::run(S)}",value:7,admitted_before:false,admitted_after:false},
	Case{name:"function_value_ingress",source:"struct S;impl S{fn capacity(self){7}fn run(self){self.capacity()}}pub fn main(){let f=S::run;f(S)}",value:7,admitted_before:false,admitted_after:false},
	Case{name:"reassigned",source:"struct S;impl S{fn capacity(self){7}fn run(self){self=S;self.capacity()}}pub fn main(){S.run()}",value:7,admitted_before:false,admitted_after:false},
	Case{name:"closure",source:"struct S;impl S{fn capacity(self){7}fn run(self){let f=||self.capacity();f()}}pub fn main(){S.run()}",value:7,admitted_before:false,admitted_after:false},
	Case{name:"alias",source:"struct S;impl S{fn capacity(self){7}fn run(self){let s=self;s.capacity()}}pub fn main(){S.run()}",value:7,admitted_before:false,admitted_after:false},
	Case{name:"enum",source:"enum E{A,B}impl E{fn capacity(self){7}fn run(self){self.capacity()}}pub fn main(){E::A.run()+E::B.run()}",value:14,admitted_before:false,admitted_after:true},
	Case{name:"admitted_native_mix",source:"struct S;impl S{fn is_some(self){true}fn run(self){if self.is_some(){1}else{0}}}pub fn main(){S.run()}",value:1,admitted_before:true,admitted_after:true},
	Case{name:"admitted_literal",source:"struct S;impl S{fn capacity(self){7}}pub fn main(){S.capacity()}",value:7,admitted_before:true,admitted_after:true},
];

fn compile_source(source: &str, context: &Context) -> Result<Program> {
	let mut sources = Sources::new();
	sources
		.insert(crate::Source::memory(source).unwrap())
		.unwrap();
	super::compile(&mut sources, context, &mut Diagnostics::new(), 21)
}

#[test]
fn self_receiver_stock_oracles() {
	let context = Context::with_host_capacity_for_test();
	for c in CASES {
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(c.source).unwrap())
			.unwrap();
		let mut vm = crate::prepare(&mut sources)
			.with_context(&context)
			.build_vm()
			.unwrap();
		let value: i64 = crate::from_value(vm.call(["main"], ()).unwrap()).unwrap();
		assert_eq!(value, c.value, "{}", c.name);
	}
}

#[test]
fn self_receiver_frozen_frontier() {
	let context = Context::with_host_capacity_for_test();
	for c in CASES {
		let result = compile_source(c.source, &context);
		// C18b3e's approved additive overlay leaves the frozen CASES intact.
		let progressed = matches!(c.name, "reassigned" | "closure" | "alias");
		assert_eq!(result.is_ok(), c.admitted_after || progressed, "{}", c.name);
		assert!(!c.admitted_before || c.admitted_after);
		if let Ok(program) = result {
			if progressed {
				let run = program.function(Hash::type_hash(["S", "run"])).unwrap();
				let main = program.function(Hash::type_hash(["main"])).unwrap();
				let capacity = program
					.function(Hash::type_hash(["S", "capacity"]))
					.unwrap();
				let mut expected = std::vec![run];
				if c.name == "closure" {
					let closures: std::vec::Vec<_> = (0..program.code.functions() as u32)
						.filter(|&id| {
							id != run
								&& id != main
								&& id != capacity
								&& program.functions[id as usize] != Hash::EMPTY
								&& program.code.function(id).unwrap().parameters == 1
						})
						.collect();
					assert_eq!(closures.len(), 1);
					expected.extend(closures);
				}
				let mut actual: std::vec::Vec<_> =
					program.entry_ineligible.iter().copied().collect();
				expected.sort_unstable();
				actual.sort_unstable();
				assert_eq!(actual, expected, "{}", c.name);
				assert!(program.entry_eligible(main));
				let ids: std::vec::Vec<_> = actual
					.iter()
					.map(
						|&id| serde_json::json!({"id":id,"hash":std::format!("{:?}",program.functions[id as usize])}),
					)
					.collect();
				std::println!(
					"C18E_SELF_POLICY {}",
					serde_json::json!({"case":c.name,"denied":ids})
				);
			}
			if c.admitted_before {
				assert!(
					program.entry_ineligible.is_empty(),
					"{} must keep old lowering",
					c.name
				);
			}
			let mut store = Store::new(Limits::default()).unwrap();
			let mut executor = Executor::new().unwrap();
			let root = executor
				.invoke(
					&program,
					&mut store,
					program.function(Hash::type_hash(["main"])).unwrap(),
					&[],
					10000,
				)
				.unwrap();
			assert!(
				matches!(store.import(&root).unwrap(),Value::I64(v) if v==c.value),
				"{}",
				c.name
			);
			store.root_release(root).unwrap();
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		} else if let Err(error) = result {
			assert_eq!(error.refusal, Some(Refusal::Method), "{}", c.name);
			assert!(error.location.is_some());
			if matches!(c.name, "path_ingress" | "function_value_ingress") {
				let at = error.location.unwrap();
				assert_eq!(
					&c.source[at.start as usize..at.end as usize],
					"self.capacity()"
				);
			}
		}
	}
}

#[test]
fn self_receiver_host_entry_is_refused_without_effects_or_cancellation_consumption() {
	use std::sync::{
		atomic::{AtomicUsize, Ordering},
		Arc,
	};
	let effects = Arc::new(AtomicUsize::new(0));
	let mut context = Context::with_host_capacity_for_test();
	let mut module = crate::Module::with_item(["host"]).unwrap();
	let count = effects.clone();
	module
		.host_function("mark", move || {
			count.fetch_add(1, Ordering::SeqCst);
		})
		.unwrap();
	context.install(module).unwrap();
	let source="struct S;impl S{fn capacity(self){7}fn run(self){host::mark();self.capacity()}}pub fn make(){S}pub fn main(){S.run()}";
	let program = compile_source(source, &context).unwrap();
	let run = program.function(Hash::type_hash(["S", "run"])).unwrap();
	let make = program.function(Hash::type_hash(["make"])).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	assert!(!program.entry_eligible(run));
	assert!(program.entry_eligible(main));
	assert!(!program.entry_eligible(u32::MAX));
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let right = executor
		.invoke(&program, &mut store, make, &[], 1000)
		.unwrap();
	let wrong = store
		.root_list(crate::execution::value::Type::Vec, &[])
		.unwrap();
	let baseline = (store.live_entries(), store.payload_bytes());
	executor.request_cancel();
	for root in [&wrong, &right] {
		for fuel in [0, 1000] {
			let failure = executor
				.invoke(&program, &mut store, run, &[root], fuel)
				.unwrap_err();
			assert_eq!(failure.error.refusal, Some(Refusal::Entry));
			assert!(failure.call_chain.is_empty() && failure.cleanup_error.is_none());
			assert!(executor.is_idle());
			assert_eq!((store.live_entries(), store.payload_bytes()), baseline);
			assert_eq!(effects.load(Ordering::SeqCst), 0);
		}
	}
	let failure = executor
		.invoke(&program, &mut store, main, &[], 1000)
		.unwrap_err();
	assert_eq!(failure.error.kind, ErrorKind::Cancelled);
	assert_eq!(effects.load(Ordering::SeqCst), 0);
	let value = executor
		.invoke(&program, &mut store, main, &[], 1000)
		.unwrap();
	assert!(matches!(store.import(&value).unwrap(), Value::I64(7)));
	assert_eq!(effects.load(Ordering::SeqCst), 1);
	for root in [value, wrong, right] {
		store.root_release(root).unwrap();
	}
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}

#[test]
fn self_receiver_exact_context_override_is_not_bypassed() {
	let mut context = Context::with_host_capacity_for_test();
	let mut module = crate::Module::with_item(["host"]).unwrap();
	module
		.function("override", |_: crate::runtime::Value| 99i64)
		.build()
		.unwrap();
	context.install(module).unwrap();
	let handler = context
		.lookup_function(Hash::type_hash(["host", "override"]))
		.unwrap()
		.clone();
	context
		.insert_native_fn_by_hash_for_test(
			Hash::associated_function(Hash::type_hash(["S"]), Hash::ident("capacity")),
			handler,
		)
		.unwrap();
	let source = CASES[0].source;
	let mut sources = Sources::new();
	sources
		.insert(crate::Source::memory(source).unwrap())
		.unwrap();
	let mut vm = crate::prepare(&mut sources)
		.with_context(&context)
		.build_vm()
		.unwrap();
	assert_eq!(
		crate::from_value::<i64>(vm.call(["main"], ()).unwrap()).unwrap(),
		99
	);
	assert!(
		matches!(compile_source(source,&context),Err(error) if error.refusal==Some(Refusal::Method))
	);
}

#[test]
fn self_receiver_generated_method_values_cannot_escape() {
	let mut context = Context::with_host_capacity_for_test();
	let mut module = crate::Module::with_item(["host"]).unwrap();
	module.host_function("observe", |n: i64| n + 1).unwrap();
	context.install(module).unwrap();
	let program=compile_source("struct S;impl S{fn capacity(self){7}fn run(self){self.capacity()}}fn dispatch(x){x.run()}pub fn main(){host::observe(dispatch(S))}",&context).unwrap();
	let mut lookups = 0;
	for id in 0..program.code.functions() {
		let f = program.code.function(id as u32).unwrap();
		for pc in 0..f.code.len() {
			let super::super::code::Op::Call {
				out: callee,
				function: super::super::code::INSTANCE_METHOD,
				..
			} = f.cached(pc).unwrap().op
			else {
				continue;
			};
			lookups += 1;
			let super::super::code::Op::CallValue {
				value,
				args_start,
				args_len,
				out,
			} = f.cached(pc + 1).unwrap().op
			else {
				panic!("lookup must feed adjacent private call")
			};
			assert_eq!(value, callee);
			assert_ne!(out, callee);
			assert!(
				!f.args[args_start as usize..(args_start + args_len) as usize].contains(&callee)
			);
			assert!(
				matches!(f.cached(pc+2).unwrap().op,super::super::code::Op::Release{value} if value==callee)
			);
		}
	}
	assert!(lookups > 0);
	let mut store = Store::new(Limits::default()).unwrap();
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let root = executor
		.invoke(
			&program,
			&mut store,
			program.function(Hash::type_hash(["main"])).unwrap(),
			&[],
			10000,
		)
		.unwrap();
	assert!(matches!(store.import(&root).unwrap(), Value::I64(8)));
	store.root_release(root).unwrap();
}

#[test]
fn self_receiver_closure_capture_proof_fulfills_the_entry_policy_pin() {
	let context = Context::with_host_capacity_for_test();
	let program = compile_source(
		CASES.iter().find(|c| c.name == "closure").unwrap().source,
		&context,
	)
	.unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let run = program.function(Hash::type_hash(["S", "run"])).unwrap();
	assert!(program.entry_eligible(main));
	assert!(!program.entry_eligible(run));
	assert_eq!(program.entry_ineligible.len(), 2);
	// C18b3d pinned the future capture entry-policy obligation. C18b3e
	// fulfills that forward obligation on the same frozen source.
	let mut program = compile_source("pub fn main(){let n=7;let f=||n;f}", &context).unwrap();
	let closure = (0..program.code.functions() as u32)
		.find(|&id| program.code.function(id).unwrap().parameters == 1)
		.unwrap();
	program.entry_ineligible.try_push(closure).unwrap();
	program.refresh_entry_guard_for_test();
	let mut store = Store::new(Limits::default()).unwrap();
	let wrong = store.root_i64(1);
	let failure = Executor::new()
		.unwrap()
		.invoke(&program, &mut store, closure, &[&wrong], 1000)
		.unwrap_err();
	assert_eq!(failure.error.refusal, Some(Refusal::Entry));
}

#[test]
fn self_receiver_late_and_unreachable_ingresses_disable_the_proof() {
	let context = Context::with_host_capacity_for_test();
	for suffix in [
		"pub fn later(){S::run(1)}",
		"pub fn later(){let f=S::run;f(1)}",
		"pub fn later(){if false {let f=S::run;}0}",
	] {
		let source = std::format!("{} {suffix}", CASES[0].source);
		assert!(
			matches!(compile_source(&source,&context),Err(error) if error.refusal==Some(Refusal::Method) && error.location.is_some()),
			"{suffix}"
		);
	}
}

fn entry_policy_fixture() -> Program {
	use crate::execution::code::{Builder, Function, Op};
	let at = Location::default();
	let mut builder = Builder::default();
	let mut internal = Function::new(1, 1).unwrap();
	internal.push(Op::Return { value: 0 }, at).unwrap();
	builder.push(internal).unwrap();
	let mut entry = Function::new(1, 0).unwrap();
	entry
		.push(
			Op::Literal {
				out: 0,
				value: Value::I64(7),
			},
			at,
		)
		.unwrap();
	entry.push(Op::Return { value: 0 }, at).unwrap();
	builder.push(entry).unwrap();
	let mut program = Program::for_diagnostics_test(builder.finish().unwrap());
	program.entry_ineligible.try_push(0).unwrap();
	program.refresh_entry_guard_for_test();
	program
}

#[test]
fn self_entry_policy_preserves_roots_and_pending_cancel() {
	let program = entry_policy_fixture();
	let mut executor = Executor::new().unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let root = store
		.root_list(crate::execution::value::Type::Vec, &[])
		.unwrap();
	executor.request_cancel();
	for fuel in [0, 1000] {
		let failure = executor
			.invoke(&program, &mut store, 0, &[&root], fuel)
			.unwrap_err();
		assert_eq!(failure.error.refusal, Some(Refusal::Entry));
		assert!(failure.call_chain.is_empty() && executor.is_idle());
		assert_eq!(store.root_len(&root).unwrap(), 0);
		assert_eq!(store.live_entries(), 1);
	}
	let failure = executor
		.invoke(&program, &mut store, 1, &[], 1000)
		.unwrap_err();
	assert_eq!(failure.error.kind, ErrorKind::Cancelled);
	let result = executor.invoke(&program, &mut store, 1, &[], 1000).unwrap();
	assert!(matches!(store.import(&result).unwrap(), Value::I64(7)));
	store.root_release(result).unwrap();
	store.root_release(root).unwrap();
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}

#[test]
fn self_entry_policy_also_covers_future_capture_parameters() {
	// Capture parameters enter as ordinary arguments to an independent ID.
	// A later capture proof must enroll that ID, not just its parent method.
	let program = entry_policy_fixture();
	let store = Store::new(Limits::default()).unwrap();
	let capture = store.root_i64(99);
	let mut destination = Store::new(Limits::default()).unwrap();
	let failure = Executor::new()
		.unwrap()
		.run(&program, &mut destination, 0, &[&capture], 0)
		.unwrap_err();
	assert_eq!(failure.error.refusal, Some(Refusal::Entry));
	assert_eq!(destination.live_entries(), 0);
	assert!(failure.call_chain.is_empty());
}

#[test]
fn self_entry_policy_empty_set_checks_code_only_in_invoke_code() {
	let mut program = entry_policy_fixture();
	program.entry_ineligible.clear();
	program.refresh_entry_guard_for_test();
	assert!(!program.entry_refused(1));
	assert!(!program.entry_refused(u32::MAX));
	assert!(program.entry_eligible(1));
	assert!(!program.entry_eligible(u32::MAX));

	let frontend = include_str!("../frontend.rs");
	let policy = frontend.split("fn entry_refused(").nth(1).unwrap();
	let policy = policy.split("\n\t}").next().unwrap();
	assert!(!policy.contains("self.code"));
	let execute = include_str!("../execute.rs");
	let execute = execute.split("impl Executor {").nth(1).unwrap();
	let invoke = execute.split("pub fn invoke(").nth(1).unwrap();
	let invoke = invoke.split("\n\t}").next().unwrap();
	assert!(invoke.contains("program.formatting.guard() | self.runtime_format_guard"));
	assert!(invoke.contains("self.validate_format_entry("));
	let cold = execute.split("fn validate_format_entry(").nth(1).unwrap();
	let cold = cold.split("\n\t}").next().unwrap();
	let exact_policy = cold.find("program.entry_refused(entry.1)").unwrap();
	assert!(exact_policy < cold.find("store.is_closed()").unwrap());
	assert!(exact_policy < cold.find(".function(function)").unwrap());
	assert!(exact_policy < cold.find("code.host_validation_parts(").unwrap());
	assert!(!invoke.contains("program.code.function") && !invoke.contains("entry_eligible"));

	let mut executor = Executor::new().unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let result = executor.invoke(&program, &mut store, 1, &[], 1000).unwrap();
	assert!(matches!(store.import(&result).unwrap(), Value::I64(7)));
	store.root_release(result).unwrap();
	let failure = executor
		.invoke(&program, &mut store, u32::MAX, &[], 1000)
		.unwrap_err();
	assert_eq!(failure.error.refusal, None);
	assert_eq!(failure.error.kind, ErrorKind::InvalidCode);
	assert!(executor.is_idle());
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}

fn normalized_family_op(program: &Program, op: crate::execution::code::Op) -> std::string::String {
	let raw = std::format!("{op:?}").replace(
		&std::format!("code: {}", program.code.id()),
		"code: PROGRAM",
	);
	let mut out = std::string::String::new();
	let mut rest = raw.as_str();
	while let Some(at) = rest.find("Nominal(") {
		out.push_str(&rest[..at]);
		let tail = &rest[at + 8..];
		let end = tail.find(')').unwrap();
		let id = tail[..end].parse::<u32>().unwrap();
		assert_eq!(
			crate::execution::nominal::hash_copy(crate::execution::value::Nominal(id)),
			Some(Hash::type_hash(["S"]).into_inner())
		);
		out.push_str("Nominal(S)");
		rest = &tail[end + 1..];
	}
	out.push_str(rest);
	out
}

#[test]
fn self_receiver_native_families_preserve_m3_lowering_or_match_stock() {
	let fixtures: serde_json::Value =
		serde_json::from_str(include_str!("self_receiver_families.json")).unwrap();
	let context = Context::with_default_modules().unwrap();
	for row in fixtures["rows"].as_array().unwrap() {
		let source = row["source"].as_str().unwrap();
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(source).unwrap())
			.unwrap();
		let mut vm = crate::prepare(&mut sources)
			.with_context(&context)
			.build_vm()
			.unwrap();
		let legacy = crate::from_value::<i64>(vm.call(["main"], ()).unwrap()).unwrap();
		assert_eq!(legacy, row["stock_expected"].as_i64().unwrap());
		let program = compile_source(source, &context).unwrap();
		let run = program.function(Hash::type_hash(["S", "run"])).unwrap();
		if row["M3"] == "Exact" {
			assert!(program.entry_ineligible.is_empty());
			let ops = (0..program.code.functions())
				.map(|id| {
					let f = program.code.function(id as u32).unwrap();
					(
						std::format!("{:?}", program.functions[id]),
						f.parameters,
						f.slots,
						(0..f.code.len())
							.map(|pc| normalized_family_op(&program, f.cached(pc).unwrap().op))
							.collect::<std::vec::Vec<_>>(),
					)
				})
				.collect::<std::vec::Vec<_>>();
			let contract: serde_json::Value =
				serde_json::from_str(include_str!("self_receiver_contract.json")).unwrap();
			let mut expected = row["normalized_ops"].clone();
			let insertions =
				&contract["0325"]["family_body_insertions"][row["name"].as_str().unwrap()];
			let body = expected[run as usize][3].as_array_mut().unwrap();
			for insertion in insertions.as_array().unwrap().iter().rev() {
				let pc = insertion["at"].as_u64().unwrap() as usize;
				body.splice(pc..pc, insertion["ops"].as_array().unwrap().iter().cloned());
			}
			// The dynamic branch of S::run also needs the ArrayIter::collect
			// body. Keep the exact 0325 instructions for S and pin the new
			// function separately, including its scratch slots and branches.
			if row["name"] == "collect" {
				expected
					.as_array_mut()
					.unwrap()
					.push(contract["packed_values"]["collect"].clone());
			}
			assert_eq!(
				serde_json::to_value(ops).unwrap(),
				expected,
				"{}",
				row["name"]
			);
		} else {
			assert_eq!(row["M3_refusal"], "Method");
			assert_eq!(row["M3_located"], true);
			assert!(program.entry_eligible(run), "{}", row["name"]);
		}
		let mut store = Store::new(Limits::default()).unwrap();
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let root = executor
			.invoke(
				&program,
				&mut store,
				program.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				10000,
			)
			.unwrap();
		assert!(matches!(store.import(&root).unwrap(),Value::I64(value) if value==legacy));
		store.root_release(root).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[test]
fn stale_fixture_policy_is_caught_until_the_cached_tag_is_refreshed() {
	let context = Context::with_default_modules().unwrap();
	let mut program = compile_source("pub fn main(){7}", &context).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	program.entry_ineligible.try_push(main).unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let mut executor = Executor::new().unwrap();
	let stale = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
		let _ = executor.invoke(&program, &mut store, main, &[], 1000);
	}));
	assert!(stale.is_err());
	program.refresh_entry_guard_for_test();
	let failure = executor
		.invoke(&program, &mut store, main, &[], 1000)
		.unwrap_err();
	assert_eq!(failure.error.refusal, Some(Refusal::Entry));
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}

#[test]
fn self_receiver_unrelated_host_name_preserves_script_target() {
	use crate::TypeHash;
	let mut context = Context::with_default_modules().unwrap();
	let mut module = crate::Module::with_item(["host"]).unwrap();
	module.function("sentinel", |_: i64| 99i64).build().unwrap();
	context.install(module).unwrap();
	let handler = context
		.lookup_function(Hash::type_hash(["host", "sentinel"]))
		.unwrap()
		.clone();
	context
		.insert_native_fn_by_hash_for_test(
			Hash::associated_function(i64::HASH, Hash::ident("permute")),
			handler,
		)
		.unwrap();

	let fixture = include_str!("self_receiver_collision.rn");
	let renamed = fixture.replace("permute", "prmtest");
	for (source, expected) in [
		(fixture, 17),
		(renamed.as_str(), 17),
		("pub fn main(){(1).permute()}", 99),
	] {
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(source).unwrap())
			.unwrap();
		let mut vm = crate::prepare(&mut sources)
			.with_context(&context)
			.build_vm()
			.unwrap();
		assert_eq!(
			crate::from_value::<i64>(vm.call(["main"], ()).unwrap()).unwrap(),
			expected
		);
		if expected == 17 {
			let program = compile_source(source, &context).unwrap();
			let mut store = Store::new(Limits::default()).unwrap();
			let mut executor = Executor::new().unwrap();
			executor
				.set_host_runtime(Some(context.execution_runtime().unwrap()))
				.unwrap();
			let main = program.function(Hash::type_hash(["main"])).unwrap();
			let result = executor
				.invoke(&program, &mut store, main, &[], 1000)
				.unwrap();
			assert!(matches!(store.import(&result).unwrap(), Value::I64(17)));
			store.root_release(result).unwrap();
		}
	}
}

#[test]
fn self_receiver_dynamic_ingress_uses_the_actual_receiver_once() {
	use std::sync::{
		atomic::{AtomicUsize, Ordering},
		Arc,
	};
	let calls = Arc::new(AtomicUsize::new(0));
	let effects = calls.clone();
	let mut context = Context::with_default_modules().unwrap();
	let mut module = crate::Module::with_item(["host"]).unwrap();
	module
		.host_function("arg", move || {
			effects.fetch_add(1, Ordering::SeqCst);
			3i64
		})
		.unwrap();
	context.install(module).unwrap();
	let source = "struct S; struct T;
		impl S { fn pick(self,x){10+x} fn run(self){self.pick(host::arg())} }
		impl T { fn pick(self,x){20+x} }
		pub fn right(){S} pub fn wrong(){T}
		pub fn path(){S::run(T)} pub fn indirect(){let f=S::run; f(S)}
		pub fn bad(selfish){S::run(selfish)}";
	let program = compile_source(source, &context).unwrap();
	let id = |name| program.function(Hash::type_hash([name])).unwrap();
	let run = program.function(Hash::type_hash(["S", "run"])).unwrap();
	assert!(program.entry_eligible(run));
	let mut store = Store::new(Limits::default()).unwrap();
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	for (name, expected) in [("right", 13), ("wrong", 23)] {
		let root = executor
			.invoke(&program, &mut store, id(name), &[], 1000)
			.unwrap();
		let result = executor
			.invoke(&program, &mut store, run, &[&root], 1000)
			.unwrap();
		assert!(matches!(store.import(&result).unwrap(), Value::I64(n) if n==expected));
		store.root_release(result).unwrap();
		store.root_release(root).unwrap();
	}
	for (name, expected) in [("path", 23), ("indirect", 13)] {
		let result = executor
			.invoke(&program, &mut store, id(name), &[], 1000)
			.unwrap();
		assert!(matches!(store.import(&result).unwrap(), Value::I64(n) if n==expected));
		store.root_release(result).unwrap();
	}
	assert_eq!(calls.load(Ordering::SeqCst), 4);
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}

#[test]
fn self_receiver_wrong_arity_keeps_runtime_error() {
	let context = Context::with_default_modules().unwrap();
	let program = compile_source(
		"struct S; impl S { fn pick(self,x){x} fn run(self){self.pick()} } pub fn main(){S.run()}",
		&context,
	)
	.unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let failure = executor
		.invoke(&program, &mut store, main, &[], 1000)
		.unwrap_err();
	assert_eq!(failure.error.kind, ErrorKind::ArgumentCount);
}
