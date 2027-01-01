use super::*;
use crate::function::Plain;
use crate::runtime::FunctionHandler;

fn denied() -> Grants<'static> {
	Grants {
		registry: None,
		bytes: false,
		native: &[],
	}
}

fn prepare<'s>(store: &'s Store, args: &[Value]) -> Result<CallGraph<'s>> {
	let mut work = usize::MAX;
	CallGraph::prepare(store, args, denied(), usize::MAX, &mut work)
}

#[test]
fn wide_memory_uses_the_next_slot_and_never_replays() {
	let store = Store::new(Default::default()).unwrap();
	let args = [Value::I64(7); MAX_ARGS];
	for arity in 0..=MAX_ARGS {
		let mut call = prepare(&store, &args[..arity]).unwrap();
		let handler = FunctionHandler::new(move |memory, addr, count, out| {
			assert_eq!(count, arity);
			let slots = memory.slice_at_mut(addr, count)?;
			for v in slots.iter() {
				assert_eq!(v.as_integer::<i64>().unwrap(), 7);
			}
			// Partial drain must not disturb the output or release witnesses.
			if let Some(first) = slots.first_mut() {
				*first = Native::empty();
			}
			memory.store(out, count as i64)?;
			Ok(())
		})
		.unwrap();
		assert!(call.invoke(&handler).is_err());
		assert!(call.call_once(&handler, arity + 1).is_err());
		let value = call.call_once(&handler, arity).unwrap().unwrap().unwrap();
		assert_eq!(value.as_integer::<usize>().unwrap(), arity);
		assert!(call.call_once(&handler, arity).is_err());
	}
	assert!(prepare(&store, &[Value::Unit; MAX_ARGS + 1]).is_err());
}

#[test]
fn typed_five_uses_both_borrow_modes_and_preserves_the_native_backing() {
	use crate as rune;
	use crate::function::{Mut, Ref};
	#[derive(crate::Any)]
	#[rune(item = ::bridge)]
	struct Counter(i64);
	let mut store = Store::new(Default::default()).unwrap();
	let desc = Descriptor::new::<Counter>(|_| size_of::<Counter>(), None).unwrap();
	let counter = store
		.host_value(&Native::new(Counter(1)).unwrap(), desc.clone())
		.unwrap();
	let name = store.root_string("count").unwrap();
	let args = [
		counter,
		name.value,
		Value::I64(2),
		Value::I64(3),
		Value::I64(4),
	];
	assert!(prepare(&store, &args).is_err());
	let other = Descriptor::new::<Counter>(|_| 0, None).unwrap();
	let mut work = MAX_ARGS;
	let wrong = Grants {
		registry: None,
		native: core::slice::from_ref(&other),
		..denied()
	};
	assert!(CallGraph::prepare(&store, &args, wrong, usize::MAX, &mut work).is_err());
	let handler = FunctionHandler::typed::<_, (Mut<Counter>, Ref<str>, i64, i64, i64), Plain>(
		|c: &mut Counter, key: &str, a: i64, b: i64, d: i64| {
			assert_eq!(key, "count");
			c.0 += a + b + d;
			c.0
		},
	)
	.unwrap();
	let mut work = MAX_ARGS;
	let grants = Grants {
		registry: None,
		bytes: false,
		native: core::slice::from_ref(&desc),
	};
	let mut graph = CallGraph::prepare(&store, &args, grants, usize::MAX, &mut work).unwrap();
	let result = graph.invoke(&handler).unwrap().unwrap().unwrap();
	assert_eq!(result.as_integer::<i64>().unwrap(), 10);
	assert!(graph.moved().next().is_none());
	drop(graph);
	assert_eq!(
		store
			.host_snapshot(counter)
			.unwrap()
			.borrow_ref::<Counter>()
			.unwrap()
			.0,
		10
	);
	store.root_release(name).unwrap();
	store.release(counter).unwrap();
}

#[test]
fn native_leases_end_after_return_conversion_failure_and_unwind() {
	use crate as rune;
	use crate::function::{Mut, Ref};

	#[derive(crate::Any)]
	#[rune(item = ::bridge)]
	struct Counter(i64);

	let mut store = Store::new(Default::default()).unwrap();
	let desc = Descriptor::new::<Counter>(|_| size_of::<Counter>(), None).unwrap();
	let counter = store
		.host_value(&Native::new(Counter(3)).unwrap(), desc.clone())
		.unwrap();
	store.retain(counter).unwrap();
	let alias = counter;
	let read = FunctionHandler::typed::<_, (Ref<Counter>, Ref<Counter>), Plain>(
		|a: &Counter, b: &Counter| {
			assert!(core::ptr::eq(a, b));
			a.0 + b.0
		},
	)
	.unwrap();
	let conflict = FunctionHandler::typed::<_, (Mut<Counter>, Ref<Counter>), Plain>(
		|_: &mut Counter, _: &Counter| -> () { panic!("overlapping guards entered the body") },
	)
	.unwrap();
	let unwind = FunctionHandler::typed::<_, (Mut<Counter>,), Plain>(|a: &mut Counter| -> () {
		a.0 += 1;
		panic!("after write")
	})
	.unwrap();
	let write = FunctionHandler::typed::<_, (Mut<Counter>,), Plain>(|a: &mut Counter| {
		a.0 += 1;
		a.0
	})
	.unwrap();
	let invoke = |handler: &FunctionHandler, args: &[Value]| {
		let mut work = 100;
		let mut graph = CallGraph::prepare(
			&store,
			args,
			Grants {
				registry: None,
				native: core::slice::from_ref(&desc),
				bytes: false,
			},
			usize::MAX,
			&mut work,
		)
		.unwrap();
		let outcome = graph.invoke(handler).unwrap();
		let (moves, failure) = graph.finish();
		assert!(failure.is_none());
		assert_eq!(moves.count(), 0);
		assert!(store.host_snapshot(alias).unwrap().is_writable());
		outcome
	};
	let pair = [counter, alias];
	assert_eq!(
		invoke(&read, &pair)
			.unwrap()
			.unwrap()
			.as_integer::<i64>()
			.unwrap(),
		6
	);
	let failure = invoke(&conflict, &pair).unwrap().unwrap_err();
	assert!(matches!(
		failure.error().kind(),
		rt::VmErrorKind::AccessError { .. }
	));
	assert!(failure
		.chain()
		.iter()
		.any(|e| matches!(e.kind(), rt::VmErrorKind::BadArgument { arg: 1 })));
	assert!(invoke(&unwind, &[alias]).is_err());
	// An unwind releases the write lease but does not roll the write back.
	assert_eq!(
		invoke(&write, &[counter])
			.unwrap()
			.unwrap()
			.as_integer::<i64>()
			.unwrap(),
		5
	);
	assert_eq!(
		invoke(&read, &pair)
			.unwrap()
			.unwrap()
			.as_integer::<i64>()
			.unwrap(),
		10
	);
	store.release(alias).unwrap();
	store.release(counter).unwrap();
	assert_eq!((store.payload_bytes(), store.live_entries()), (0, 0));
}

#[test]
fn nested_and_top_level_arguments_share_real_runtime_containers() {
	let mut store = Store::new(Default::default()).unwrap();
	let text = store.root_string("alive").unwrap();
	let list = store.root_list(Type::Vec, &[&text, &text]).unwrap();
	let object = store.root_record(None, &[("xs", &list)]).unwrap();
	let some = store
		.root_variant(Type::Option, true, Some(&object))
		.unwrap();
	let err = store
		.root_variant(Type::Result, false, Some(&some))
		.unwrap();
	let tuple = store.root_list(Type::Tuple, &[&err]).unwrap();
	{
		let args = [
			text.value,
			list.value,
			object.value,
			some.value,
			err.value,
			tuple.value,
			list.value,
		];
		let graph = prepare(&store, &args).unwrap();
		assert_eq!(graph.nodes.len(), 6);
		let tuple = graph.scratch[5].borrow_ref::<rt::OwnedTuple>().unwrap();
		let result = tuple[0].borrow_ref::<NativeResult>().unwrap();
		let partial = (*result)
			.as_ref()
			.unwrap_err()
			.borrow_ref::<Option<Native>>()
			.unwrap();
		let object = (*partial)
			.as_ref()
			.unwrap()
			.borrow_ref::<rt::Object>()
			.unwrap();
		let nested = object.get("xs").unwrap().borrow_ref::<rt::Vec>().unwrap();
		let direct = graph.scratch[6].borrow_ref::<rt::Vec>().unwrap();
		assert!(core::ptr::eq(&*direct, &*nested));
		let s = nested.get(1).unwrap().borrow_string_ref().unwrap();
		assert!(core::ptr::eq(
			&*s,
			&*graph.scratch[0].borrow_string_ref().unwrap()
		));
	}
	for root in [tuple, err, some, object, list, text] {
		store.root_release(root).unwrap();
	}
	assert_eq!(store.live_entries(), 0);
}

#[test]
fn a_failed_later_conversion_or_panic_retains_the_real_move_record() {
	type Text = std::string::String;
	let mut store = Store::new(Default::default()).unwrap();
	let text = store.root_string("taken").unwrap();
	let Value::Heap(h) = text.value else { panic!() };
	let handler = FunctionHandler::typed::<_, (Text, i64), Plain>(|_: Text, _: i64| -> () {
		panic!("native panic")
	})
	.unwrap();
	for (second, panic) in [(text.value, false), (Value::I64(1), true)] {
		let mut graph = prepare(&store, &[text.value, second]).unwrap();
		assert!(graph.call_once(&handler, 1).is_err());
		let ambient =
			crate::Vm::without_runtime(crate::sync::Arc::try_new(crate::Unit::default()).unwrap())
				.unwrap();
		let outcome = ambient.with(|| {
			let result = graph.invoke(&handler).unwrap();
			assert!(Native::from(()).into_type_name().is_ok());
			result
		});
		if panic {
			assert!(outcome.is_err());
		} else {
			assert!(outcome.unwrap().is_err());
		}
		assert!(graph.moved().eq([h]));
	}
	let mut graph = prepare(&store, &[Value::Bool(true), text.value]).unwrap();
	assert!(graph.invoke(&handler).unwrap().unwrap().is_err());
	assert!(graph.moved().next().is_none());
	drop(graph);
	store.root_release(text).unwrap();
}

#[test]
fn nested_takes_clear_children_before_parent_and_all_aliases_observe_the_move() {
	type Text = std::string::String;
	let mut store = Store::new(Default::default()).unwrap();
	let text = store.root_string("taken").unwrap();
	let some = store.root_variant(Type::Option, true, Some(&text)).unwrap();
	let (Value::Heap(h), Value::Heap(parent)) = (text.value, some.value) else {
		panic!()
	};
	let handler = FunctionHandler::typed::<_, (Option<Text>, Text), Plain>(
		|_: Option<Text>, _: Text| -> () { panic!("second argument was moved") },
	)
	.unwrap();
	let mut graph = prepare(&store, &[some.value, text.value]).unwrap();
	assert!(graph.invoke(&handler).unwrap().unwrap().is_err());
	let (mut moves, failure) = graph.finish();
	assert!(failure.is_none());
	assert_eq!(moves.next(), Some(h));
	store.invalidate(text.value).unwrap();
	assert_eq!(moves.next(), Some(parent));
	store.invalidate(some.value).unwrap();
	assert!(moves.next().is_none());
	assert!(store.payload(h).is_err());
	assert!(store.payload(parent).is_err());
	store.root_release(some).unwrap();
	store.root_release(text).unwrap();
	assert_eq!(store.live_entries(), 0);
}

#[test]
fn retained_growth_is_charged_once_and_failure_leaves_the_store_releasable() {
	use crate as rune;
	#[derive(crate::Any)]
	#[rune(item=::bridge)]
	struct Size(usize);
	let mut store = Store::new(super::super::Limits {
		bytes: 16384,
		..Default::default()
	})
	.unwrap();
	let descriptor = Descriptor::new::<Size>(|v| v.0, None).unwrap();
	let arg = store
		.host_value(&Native::new(Size(20)).unwrap(), descriptor)
		.unwrap();
	let before = store.payload_bytes();
	for (size, delta) in [(130, 110), (130, 110), (20, 0)] {
		store
			.host_snapshot(arg)
			.unwrap()
			.borrow_mut::<Size>()
			.unwrap()
			.0 = size;
		store.remeasure_adapter(arg).unwrap();
		assert_eq!(store.payload_bytes(), before + delta);
	}
	store
		.host_snapshot(arg)
		.unwrap()
		.borrow_mut::<Size>()
		.unwrap()
		.0 = 16384;
	assert_eq!(
		store.remeasure_adapter(arg).unwrap_err().kind,
		ErrorKind::StoreCapacity
	);
	assert_eq!(store.payload_bytes(), before - 20 + 16384);
	assert_eq!(
		store
			.host_snapshot(arg)
			.unwrap()
			.borrow_ref::<Size>()
			.unwrap()
			.0,
		16384
	);
	store.release(arg).unwrap();
	assert_eq!((store.payload_bytes(), store.live_entries()), (0, 0));
}

#[test]
fn taking_before_bad_argument_drops_once_and_marks_every_alias() {
	use crate as rune;
	use std::sync::atomic::{AtomicUsize, Ordering};
	static DROPS: AtomicUsize = AtomicUsize::new(0);
	#[derive(crate::Any)]
	#[rune(item=::bridge)]
	struct Taken;
	impl Drop for Taken {
		fn drop(&mut self) {
			DROPS.fetch_add(1, Ordering::SeqCst);
		}
	}
	let desc = Descriptor::new::<Taken>(|_| 8, None).unwrap();
	let mut store = Store::new(Default::default()).unwrap();
	let arg = store
		.host_value(&Native::new(Taken).unwrap(), desc.clone())
		.unwrap();
	store.retain(arg).unwrap();
	let alias = arg;
	let h = FunctionHandler::typed::<_, (Taken, i64), Plain>(|_: Taken, _: i64| -> () {
		panic!("bad second argument entered the body")
	})
	.unwrap();
	let mut work = 100;
	let mut graph = CallGraph::prepare(
		&store,
		&[arg, Value::Bool(true)],
		Grants {
			registry: None,
			native: core::slice::from_ref(&desc),
			bytes: false,
		},
		usize::MAX,
		&mut work,
	)
	.unwrap();
	let error = graph.invoke(&h).unwrap().unwrap().unwrap_err();
	assert!(error
		.chain()
		.iter()
		.any(|cause| matches!(cause.kind(), rt::VmErrorKind::BadArgument { arg: 1 })));
	assert_eq!(DROPS.load(Ordering::SeqCst), 1);
	let (moves, fail) = graph.finish();
	assert!(fail.is_none());
	for moved in moves {
		store.invalidate(Value::Heap(moved)).unwrap();
	}
	assert_eq!(DROPS.load(Ordering::SeqCst), 1);
	let plan = h.conversion().unwrap();
	let failure = CallGraph::prepare_typed(
		&store,
		&[alias, Value::I64(1)],
		plan.arguments,
		Grants {
			registry: None,
			native: core::slice::from_ref(&desc),
			bytes: false,
		},
		usize::MAX,
		&mut work,
	)
	.err()
	.unwrap();
	assert!(matches!(
		failure.detail,
		crate::execution::error::Detail::MovedArgument {
			access: crate::execution::error::MovedAccess::Take,
			arg: 0
		}
	));
	for v in [alias, arg] {
		assert_eq!(
			store.host_snapshot(v).unwrap_err().kind,
			ErrorKind::AccessConflict
		);
		store.release(v).unwrap();
	}
	assert_eq!(DROPS.load(Ordering::SeqCst), 1);
	assert_eq!((store.payload_bytes(), store.live_entries()), (0, 0));
}

#[test]
fn nested_native_aliases_are_remeasured_and_checked_after_projection() {
	use crate as rune;
	#[derive(crate::Any)]
	#[rune(item = ::bridge)]
	struct Growing(usize);
	let mut store = Store::new(Default::default()).unwrap();
	let desc = Descriptor::new::<Growing>(|g| g.0, None).unwrap();
	let owner = store
		.host_value(&Native::new(Growing(8)).unwrap(), desc.clone())
		.unwrap();
	let list = store.list(Type::Vec, &[owner, owner]).unwrap();
	let object = store.record(Type::Object, &[("list", list)]).unwrap();
	let some = store.variant(Type::Option, true, Some(object)).unwrap();
	let handler = FunctionHandler::typed::<_, (Native,), Plain>(|arg: Native| {
		let some = arg.borrow_ref::<Option<Native>>().unwrap();
		let object = (*some)
			.as_ref()
			.unwrap()
			.borrow_ref::<rt::Object>()
			.unwrap();
		let list = object.get("list").unwrap().borrow_ref::<rt::Vec>().unwrap();
		list.get(1).unwrap().borrow_mut::<Growing>().unwrap().0 += 120;
	})
	.unwrap();
	for escape in [false, true] {
		let before = store.payload_bytes();
		let mut work = 100;
		let mut graph = CallGraph::prepare(
			&store,
			&[some],
			Grants {
				native: core::slice::from_ref(&desc),
				..denied()
			},
			usize::MAX,
			&mut work,
		)
		.unwrap();
		graph.invoke(&handler).unwrap().unwrap().unwrap();
		let held = escape.then(|| store.host_snapshot(owner).unwrap());
		let (mut inputs, failure) = graph.complete();
		assert!(failure.is_none());
		inputs.reconcile(&mut store, true).unwrap();
		assert_eq!(inputs.inputs().count(), 1);
		assert_eq!(store.payload_bytes(), before + 120);
		assert_eq!(
			inputs.release(&mut store).err().map(|e| e.kind),
			escape.then_some(ErrorKind::AccessConflict)
		);
		drop(held);
	}
	for v in [some, object, list, owner] {
		store.release(v).unwrap();
	}
	assert_eq!((store.payload_bytes(), store.live_entries()), (0, 0));
}

#[test]
fn dynamic_arguments_cannot_escape_through_a_retained_field() {
	let mut store = Store::new(Default::default()).unwrap();
	let text = store.root_string("kept").unwrap();
	let list = store.root_list(Type::Vec, &[&text]).unwrap();
	let mut graph = prepare(&store, &[list.value]).unwrap();
	let kept = graph.scratch[0]
		.borrow_ref::<rt::Vec>()
		.unwrap()
		.get(0)
		.unwrap()
		.clone();
	let handler = FunctionHandler::typed::<_, (Native,), Plain>(|_: Native| ()).unwrap();
	graph.invoke(&handler).unwrap().unwrap().unwrap();
	let (moves, err) = graph.finish();
	assert_eq!(err.unwrap().kind, ErrorKind::AccessConflict);
	assert_eq!(moves.count(), 0);
	drop(kept);
	let mut graph = prepare(&store, &[list.value]).unwrap();
	graph.invoke(&handler).unwrap().unwrap().unwrap();
	assert!(graph.finish().1.is_none());
	store.root_release(list).unwrap();
	store.root_release(text).unwrap();
	assert_eq!(store.payload_bytes(), 0);
}

#[test]
fn byte_readers_share_a_witness_and_a_mutated_copy_cannot_pass() {
	let mut store = Store::new(Default::default()).unwrap();
	let bytes = store.import_host_bytes(b"one").unwrap();
	for write in [false, true] {
		let handler = FunctionHandler::typed::<_, (Native, Native), Plain>(
			move |first: Native, alias: Native| {
				assert_eq!(first.borrow_ref::<rt::Bytes>().unwrap().as_slice(), b"one");
				if write {
					first.borrow_mut::<rt::Bytes>().unwrap().clear();
				}
				assert_eq!(
					alias
						.borrow_ref::<rt::Bytes>()
						.unwrap()
						.as_slice()
						.is_empty(),
					write
				);
			},
		)
		.unwrap();
		let mut work = 100;
		let mut graph = CallGraph::prepare(
			&store,
			&[bytes, bytes],
			Grants {
				registry: None,
				bytes: true,
				..denied()
			},
			usize::MAX,
			&mut work,
		)
		.unwrap();
		graph.invoke(&handler).unwrap().unwrap().unwrap();
		let (moves, failure) = graph.finish();
		assert_eq!(moves.count(), 0);
		assert_eq!(
			failure.map(|e| e.kind),
			write.then_some(ErrorKind::AccessConflict)
		);
	}
	store.release(bytes).unwrap();
	assert_eq!(store.payload_bytes(), 0);
}

#[test]
fn graph_limits_are_joint_and_precede_dispatch() {
	let mut store = Store::new(Default::default()).unwrap();
	let value = store.import_host_bytes(b"abc").unwrap();
	assert!(prepare(&store, &[value]).is_err());
	let args = [value; MAX_ARGS];
	let grants = || Grants {
		registry: None,
		bytes: true,
		..denied()
	};
	let mut work = MAX_ARGS;
	let graph = CallGraph::prepare(&store, &args, grants(), usize::MAX, &mut work).unwrap();
	assert_eq!(work, 0);
	assert_eq!(graph.nodes.len(), 1);
	let credit = graph.reserved;
	drop(graph);
	let mut work = MAX_ARGS - 1;
	assert!(CallGraph::prepare(&store, &args, grants(), credit, &mut work).is_err());
	let mut work = MAX_ARGS;
	assert!(CallGraph::prepare(&store, &args, grants(), credit - 1, &mut work).is_err());
	store.set_readers_for_test(value, 1);
	let mut work = MAX_ARGS;
	assert!(CallGraph::prepare(&store, &args, grants(), credit, &mut work).is_err());
	store.set_readers_for_test(value, 0);
	store.release(value).unwrap();
	assert!(prepare(&store, &[value]).is_err());
}

#[test]
fn sparse_index_pays_for_holes_only_on_first_growth() {
	let mut store = Store::new(Default::default()).unwrap();
	let first = store.string("first").unwrap();
	let middle = store.string("middle").unwrap();
	let last = store.string("last").unwrap();
	let Value::Heap(handle) = last else { panic!() };
	let holes = handle.slot as usize;
	assert!(holes >= 2);
	let mut short = holes;
	assert!(matches!(
		CallGraph::prepare(&store, &[last], denied(), usize::MAX, &mut short),
		Err(e) if e.kind == ErrorKind::FuelExhausted
	));
	let args = [last, first, last];
	let mut exact = holes + args.len();
	let graph = CallGraph::prepare(&store, &args, denied(), usize::MAX, &mut exact).unwrap();
	assert_eq!(exact, 0);
	assert_eq!(graph.nodes.len(), 2);
	drop(graph);
	for value in [last, middle, first] {
		store.release(value).unwrap();
	}
}

#[test]
fn async_wrapper_is_refused_before_consuming_scratch() {
	let store = Store::new(Default::default()).unwrap();
	let mut graph = prepare(&store, &[Value::I64(9)]).unwrap();
	let handler =
		FunctionHandler::typed::<_, (i64,), crate::function::Async>(|v: i64| async move { v })
			.unwrap();
	assert!(matches!(graph.invoke(&handler), Err(e) if e.kind == ErrorKind::Unsupported));
	assert!(!graph.called);
	assert_eq!(graph.scratch[0].as_integer::<i64>().unwrap(), 9);
}

#[test]
fn repeated_subtree_height_and_cycles_are_checked() {
	let mut store = Store::new(Default::default()).unwrap();
	let pair = store.list(Type::Tuple, &[Value::Unit]).unwrap();
	let mut deep = store.list(Type::Vec, &[pair]).unwrap();
	for _ in 3..rt::MAX_VALUE_DEPTH {
		let next = store.list(Type::Vec, &[deep]).unwrap();
		store.release(deep).unwrap();
		deep = next;
	}
	assert!(prepare(&store, &[pair, deep]).is_ok());
	let outer = store.list(Type::Vec, &[deep]).unwrap();
	assert!(matches!(prepare(&store, &[pair, outer]), Err(e) if e.kind == ErrorKind::ValueDepth));
	for v in [outer, deep, pair] {
		store.release(v).unwrap();
	}
	let cycle = store.list(Type::Vec, &[]).unwrap();
	store.push(cycle, cycle).unwrap();
	assert!(matches!(prepare(&store, &[cycle]), Err(e) if e.kind == ErrorKind::Unsupported));
	use rt::conversion::{Conversion, Parameter};
	let mut work = 32;
	let graph = CallGraph::prepare_typed(
		&store,
		&[cycle, cycle],
		&[Parameter::FromValue(Conversion::Value); 2],
		denied(),
		usize::MAX,
		&mut work,
	)
	.unwrap();
	{
		let outer = graph.scratch[0].borrow_ref::<rt::Vec>().unwrap();
		assert_eq!(
			outer[0].type_info().type_hash(),
			graph.scratch[0].type_hash()
		);
		assert!(matches!(outer[0].as_ref(), rt::Repr::Dynamic(_)));
	}
	assert!(graph.complete().1.is_none());
	store.release(cycle).unwrap();
}

#[test]
fn diagnostic_leaves_are_call_local_even_without_a_store_handle() {
	use rt::conversion::{Conversion, Parameter};
	let mut store = Store::new(Default::default()).unwrap();
	let bytes = store.import_host_bytes(b"x").unwrap();
	for value in [Value::Function { code: 1, id: 0 }, bytes] {
		assert!(prepare(&store, &[value]).is_err());
		let call = || {
			let mut work = usize::MAX;
			CallGraph::prepare_typed(
				&store,
				&[value],
				&[Parameter::FromValue(Conversion::Value)],
				denied(),
				usize::MAX,
				&mut work,
			)
			.unwrap()
		};
		let graph = call();
		assert_eq!(
			graph.scratch[0].type_info().type_hash(),
			store.host_diagnostic_type(value).unwrap().type_hash()
		);
		let retained = graph.scratch[0].clone();
		assert_eq!(graph.complete().1.unwrap().kind, ErrorKind::AccessConflict);
		drop(retained);
		assert!(call().complete().1.is_none());
	}
}
