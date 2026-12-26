use super::*;
use crate::execution::value::Scalar;

fn file(source: &str) -> Result<frontend::Program> {
	let mut sources = Sources::new();
	sources.insert(Source::memory(source)?)?;
	let context = Context::with_default_modules().unwrap();
	Ok(frontend::compile_file(&mut sources, &context, &mut Diagnostics::new(), 1)?.0)
}

#[test]
fn clone_drops_spare_capacity_and_is_independent() {
	let mut store = Store::new(Limits::default()).unwrap();
	for (words, len, push) in [
		(&[][..], 0, false),
		(&[97][..], 1, false),
		(&[97][..], 1, true),
	] {
		let source = store.materialize_literal_bytes(words, len).unwrap();
		if push {
			store.push_local_byte(source, Value::U64(98)).unwrap();
		}
		let before = store.local_bytes(source).unwrap().as_slice().to_vec();
		let copy = store.clone_local_bytes(source).unwrap();
		assert_ne!(source, copy);
		store.push_local_byte(source, Value::U64(255)).unwrap();
		assert_eq!(store.local_bytes(copy).unwrap().as_slice(), before);
		assert_eq!(store.local_bytes(copy).unwrap().capacity(), before.len());
		store.release(copy).unwrap();
		store.release(source).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

const CHAIN: &str = r#"fn leaf(){let b=b"a";b.push(98);b.clone()}
	fn relay(){return leaf();} pub fn main(){relay()}"#;

#[test]
fn ordinary_entries_can_observe_forwarded_bytes() {
	for source in [
		CHAIN,
		r#"pub fn main(){b"ab"}"#,
		r#"pub fn main(){"ab".into_bytes()}"#,
		r#"fn id(x){x} pub fn main(){id(b"ab")}"#,
		r#"pub fn main(){let x=b"ab";match x { b"ab"=>x,_=>b""}}"#,
	] {
		for program in [file(source).unwrap(), compile(source).unwrap()] {
			for mode in 0..4 {
				let mut s = Store::new(Limits::default()).unwrap();
				let mut e = Executor::new().unwrap();
				let main = program.function(Hash::type_hash(["main"])).unwrap();
				let result = match mode {
					0 => e.invoke(&program, &mut s, main, &[], 200).unwrap(),
					1 => e
						.invoke_code(&program.code, &mut s, main, &[], 200)
						.unwrap(),
					2 => e
						.prepare(&program, &mut s, main, &[])
						.unwrap()
						.invoke(200)
						.unwrap(),
					_ => {
						let mut work = e
							.prepare(&program, &mut s, main, &[])
							.unwrap()
							.start_sliced(200)
							.unwrap();
						loop {
							match work.resume(NonZeroUsize::MIN) {
								SliceOutcome::Limited => continue,
								SliceOutcome::Complete(root) => break root,
								SliceOutcome::Failed(f) => panic!("{:?}", f.error),
							}
						}
					}
				};
				assert_eq!((s.live_entries(), s.payload_bytes()), (1, 2));
				for limit in [0, 1, 2, usize::MAX] {
					let v = s.root_view(&result, Default::default()).unwrap();
					assert_eq!(
						v.root().unwrap().byte_prefix(limit).unwrap(),
						(&b"ab"[..limit.min(2)], 2)
					);
				}
				s.root_invalidate(&result).unwrap();
				assert!(s
					.root_view(&result, Default::default())
					.unwrap()
					.root()
					.unwrap()
					.byte_prefix(2)
					.is_err());
				s.root_release(result).unwrap();
				assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
			}
		}
	}
}

#[test]
fn forwarded_bytes_can_also_reach_other_callers_and_children() {
	for extra in [
		"leaf().len()",
		"[leaf()]",
		"id(leaf())",
		"{leaf();0}",
		"{let f=leaf;f()}",
		"{let f=relay;f()}",
		"main()",
	] {
		let source =
			std::format!(r#"{CHAIN} fn id(x){{x}} pub fn other(){{println!("marker");{extra}}}"#);
		file(&source).unwrap();
	}
	for expr in ["[x]", "(x,)", "Some(x)", "Err(x)", "Ok(x)", "[x.clone()]"] {
		let program = file(&std::format!(
			r#"pub fn main(){{let x=b"\x00\xff";{expr}}}"#
		))
		.unwrap();
		let mut s = Store::new(Limits::default()).unwrap();
		let root = run(&program, &mut s, &[]).unwrap();
		let view = s.root_view(&root, Default::default()).unwrap();
		let outer = view.root().unwrap();
		assert!(outer.byte_prefix(2).is_err());
		assert_eq!(
			outer.child(0).unwrap().byte_prefix(2).unwrap(),
			(&b"\0\xff"[..], 2)
		);
		s.root_release(root).unwrap();
		assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
	}
}

#[test]
fn byte_return_exits_release_each_frame_in_both_drivers() {
	use crate::execution::execute::cancel_at_charge_for_test;
	for (before, fuel, limit, expected) in [
		("", 200, 10, None),
		("", 200, 9, Some(ErrorKind::StoreCapacity)),
		("panic!(\"stop\");", 200, 20, Some(ErrorKind::Panic)),
		("loop{};", 24, 20, Some(ErrorKind::FuelExhausted)),
		("loop{};", 200, 20, Some(ErrorKind::Cancelled)),
	] {
		let source = CHAIN.replace("b.clone()", &std::format!("{before}b.clone()"));
		let program = file(&source).unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		for sliced in [false, true] {
			let mut executor = Executor::new().unwrap();
			let mut store = Store::new(Limits {
				entries: 4,
				bytes: limit,
			})
			.unwrap();
			let entry = executor.prepare(&program, &mut store, main, &[]).unwrap();
			if expected == Some(ErrorKind::Cancelled) {
				cancel_at_charge_for_test(Some(5));
			}
			let result = if sliced {
				let mut work = entry.start_sliced(fuel).unwrap();
				loop {
					match work.resume(NonZeroUsize::MIN) {
						SliceOutcome::Limited => continue,
						SliceOutcome::Complete(root) => break Ok(root),
						SliceOutcome::Failed(error) => break Err(error),
					}
				}
			} else {
				entry.invoke(fuel)
			};
			cancel_at_charge_for_test(None);
			match result {
				Ok(root) => {
					assert_eq!(expected, None);
					store.root_release(root).unwrap();
				}
				Err(failure) => {
					assert!(failure.cleanup_error.is_none());
					assert_eq!(Some(failure.error.kind), expected);
				}
			}
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}

use crate::execution::{execute::PrepareError, value::Root};

fn run(
	program: &frontend::Program,
	store: &mut Store,
	args: &[&Root],
) -> core::result::Result<Root, ErrorKind> {
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	Executor::new()
		.unwrap()
		.invoke(program, store, main, args, 500)
		.map_err(|failure| {
			assert!(failure.cleanup_error.is_none());
			failure.error.kind
		})
}

fn incompatible_entries(c: &Context, other: &Context, store: &mut Store, root: &Root) {
	for (context, runtime) in [(other, None), (c, Some(other.execution_runtime().unwrap()))] {
		let reader = receiver_program(context, "pub fn main(x){x}");
		let main = reader.function(Hash::type_hash(["main"])).unwrap();
		let mut e = Executor::new().unwrap();
		e.set_host_runtime(runtime).unwrap();
		e.test_output = Some(std::vec::Vec::new());
		e.request_cancel();
		let inputs = [root];
		assert!(matches!(
			e.prepare(&reader, store, main, &inputs),
			Err(PrepareError::Refused(Refusal::Entry))
		));
		for failure in [
			e.invoke(&reader, store, main, &inputs, 50).unwrap_err(),
			e.invoke_code(&reader.code, store, main, &inputs, 50)
				.unwrap_err(),
		] {
			assert_eq!(failure.error.refusal, Some(Refusal::Entry));
			assert!(failure.remaining_work.is_none());
			assert!(failure.cleanup_error.is_none());
		}
		assert!(e.test_output.unwrap().is_empty());
	}
	let ok = receiver_program(c, "pub fn main(x){x}");
	let copy = run(&ok, store, &[root]).unwrap();
	assert_eq!(store.import(root).unwrap(), store.import(&copy).unwrap());
	store.root_release(copy).unwrap();
}

#[test]
fn reachable_bytes_include_shared_moved_captured_and_iterator_values() {
	let c = receiver_context(false);
	let other = Context::new();
	let mut store = Store::new(Limits::default()).unwrap();
	for expr in [
		"x",
		"[x,x]",
		"Some(#{a:(x,)})",
		"|| x",
		"[x].iter()",
		"Some(x).iter()",
	] {
		let program = receiver_program(&c, &std::format!(r#"pub fn main(){{let x=b"ab";{expr}}}"#));
		let root = run(&program, &mut store, &[]).unwrap();
		incompatible_entries(&c, &other, &mut store, &root);
		store.root_release(root).unwrap();
		assert_eq!(store.live_entries(), 0);
	}
	let leaf = prepared_bytes(&mut store, b"abc");
	let list = store.root_list(Type::Vec, &[&leaf, &leaf]).unwrap();
	store.root_invalidate(&leaf).unwrap();
	incompatible_entries(&c, &other, &mut store, &list);
	let value = store.import(&list).unwrap();
	let error = rune_alloc::limit::with(0, || store.reject_byte_arguments([value].into_iter()))
		.call()
		.unwrap_err();
	assert_eq!(error.kind, ErrorKind::Allocation);
	let reader = receiver_program(&other, "pub fn main(x,y){y}");
	let main = reader.function(Hash::type_hash(["main"])).unwrap();
	let foreign = Store::new(Limits::default()).unwrap().root_unit();
	let mut e = Executor::new().unwrap();
	assert_eq!(
		e.invoke(&reader, &mut store, main, &[&list, &foreign], 100)
			.unwrap_err()
			.error
			.kind,
		ErrorKind::InvalidHandle
	);
	store.root_release(list).unwrap();
	store.root_release(leaf).unwrap();
	let unit = store.root_unit();
	store.close().unwrap();
	assert_eq!(
		e.invoke(&reader, &mut store, main, &[&unit, &foreign], 100)
			.unwrap_err()
			.error
			.kind,
		ErrorKind::ClosedStore
	);
}

#[test]
fn caller_vectors_remain_protected_after_every_exit() {
	let c = receiver_context(false);
	let other = Context::new();
	for maker in [r#"b"ab""#, r#""ab".into_bytes()"#] {
		for (tail, error) in [
			("x", None),
			("panic!(\"stop\")", Some(ErrorKind::Panic)),
			("loop{}", Some(ErrorKind::FuelExhausted)),
			("loop{}", Some(ErrorKind::Cancelled)),
		] {
			let source = std::format!("pub fn main(v){{let x={maker};v.push([x,x]);{tail}}}");
			let program = receiver_program(&c, &source);
			let mut store = Store::new(Limits::default()).unwrap();
			let list = store.root_list(Type::Vec, &[]).unwrap();
			if error == Some(ErrorKind::Cancelled) {
				crate::execution::execute::cancel_at_charge_for_test(Some(40));
			}
			let result = run(&program, &mut store, &[&list]);
			crate::execution::execute::cancel_at_charge_for_test(None);
			match result {
				Ok(root) => {
					assert_eq!(error, None);
					incompatible_entries(&c, &other, &mut store, &root);
					store.root_release(root).unwrap();
				}
				Err(kind) => assert_eq!(Some(kind), error),
			}
			assert_eq!(store.root_len(&list).unwrap(), 1);
			incompatible_entries(&c, &other, &mut store, &list);
			store.root_release(list).unwrap();
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}

#[test]
fn store_mark_survives_release_without_rejecting_unrelated_arguments() {
	let reader = receiver_program(&Context::new(), "pub fn main(x){x}");
	for maker in [r#"b"ab""#, r#""ab".into_bytes()"#] {
		let mut s = Store::new(Limits::default()).unwrap();
		assert!(!s.byte_mark);
		let list = s.root_list(Type::Vec, &[]).unwrap();
		let copy = run(&reader, &mut s, &[&list]).unwrap();
		s.root_release(copy).unwrap();
		assert!(!s.byte_mark);
		let root = run(
			&compile(&std::format!("pub fn main(){{{maker}}}")).unwrap(),
			&mut s,
			&[],
		)
		.unwrap();
		assert!(s.byte_mark);
		s.root_release(root).unwrap();
		assert!(s.byte_mark);
		let copy = run(&reader, &mut s, &[&list]).unwrap();
		s.root_release(copy).unwrap();
		s.root_release(list).unwrap();
		assert_eq!(s.live_entries(), 0);
	}
}

#[test]
fn domains_check_retained_byte_producers_and_consumers() {
	use crate::execution::domain::{CrossOutcome, DomainRoot, ProgramDomain};
	fn call(d: &mut ProgramDomain, c: &Context, source: &str, args: &[&DomainRoot]) -> DomainRoot {
		let mut sources = Sources::new();
		sources.insert(Source::memory(source).unwrap()).unwrap();
		let key = d
			.compile_insert(c, &mut sources, &mut Diagnostics::new(), 0)
			.unwrap();
		let main = d.entry(&key, Hash::type_hash(["main"])).unwrap();
		let mut invocation = d.start(&key, main, args, 1000).unwrap();
		loop {
			match invocation.resume(NonZeroUsize::MIN) {
				CrossOutcome::Limited => continue,
				CrossOutcome::Complete(root) => return root,
				CrossOutcome::Failed(error) => panic!("{}", error.message()),
			}
		}
	}
	let c = receiver_context(false);
	let mut d = ProgramDomain::new(
		Default::default(),
		Default::default(),
		c.execution_runtime().unwrap(),
	)
	.unwrap();
	for (maker, caller) in [
		(r#"pub fn main(){|| b"abc"}"#, "pub fn main(f){f().len()}"),
		("pub fn main(){|x| x.len()}", r#"pub fn main(f){f(b"abc")}"#),
	] {
		let held = call(&mut d, &c, maker, &[]);
		let mut sources = Sources::new();
		sources
			.insert(Source::memory("pub fn main(){0}").unwrap())
			.unwrap();
		assert!(d
			.compile_insert(&Context::new(), &mut sources, &mut Diagnostics::new(), 1)
			.is_err());
		let result = call(&mut d, &c, caller, &[&held]);
		assert_eq!(d.scalar(&result).unwrap(), Some(Scalar::U64(3)));
		d.release(result).unwrap();
		d.release(held).unwrap();
	}
	d.close().unwrap();
}

#[test]
fn byte_receiver_facts_follow_initializers_and_all_writes() {
	let context = Context::with_host_capacity_for_test();
	let compile = |source: &str| compile_file(&context, source);
	let mut aliases = std::string::String::from(r#"pub fn main(){let x0=b"a";"#);
	for n in 1..=300 {
		aliases.push_str(&std::format!("let x{n}=x{};", n - 1));
	}
	aliases.push_str("x300.capacity()}");
	let mut s = Store::new(Limits::default()).unwrap();
	let root = run(&compile(&aliases).unwrap(), &mut s, &[]).unwrap();
	assert_eq!(s.import(&root).unwrap(), Value::U64(1));
	s.root_release(root).unwrap();
	for prefix in [
		"",
		"struct S {} impl S {fn len(self){9} fn clone(self){9} fn push(self,n){9}}",
	] {
		for init in [
			r#"b"a""#,
			r#"("a".into_bytes())"#,
			r#"{b"a"}"#,
			r#"b"a".clone()"#,
		] {
			let source=std::format!("{prefix} pub fn main(){{let x={init}; let y=x; x=y.clone(); y.push(2); x.clear(); x.capacity()+y.len()}}");
			let root = run(&compile(&source).unwrap(), &mut s, &[]).unwrap();
			assert_eq!(s.import(&root).unwrap(), Value::U64(3));
			s.root_release(root).unwrap();
			for change in ["x=1;", "if false{x=1;}", "while false{x=1;}"] {
				let source =
					std::format!("{prefix} pub fn main(){{let x={init};{change}x.capacity()}}");
				assert_eq!(
					compile(&source).err().unwrap().refusal,
					Some(Refusal::Method)
				);
			}
		}
	}
	assert_eq!(
		compile(r#"pub fn main(){let x=b"x";||x.capacity()}"#)
			.err()
			.unwrap()
			.refusal,
		Some(Refusal::Method)
	);
	assert_eq!(s.live_entries(), 0);
}

#[test]
fn pattern_checks_type_access_and_byte_limits() {
	for value in ["42", r#""abc""#, "[1,2,3]", "None", "true"] {
		let text = std::format!(r#"pub fn main(){{match {value} {{b"abc"=>1,_=>0}}}}"#);
		assert_leaf_case(&text, Ok(Value::I64(0)), 0, Limits::default());
	}
	for expr in [
		r#"match x {b"abc"=>1,_=>0}"#,
		r#"if let b"abc"=x {1}else{0}"#,
	] {
		let text = std::format!(r#"pub fn main(){{let x=b"abc";{expr}}}"#);
		check_leaf_trace(&text, Ok(Value::I64(1)), 1, one_slot(3), Some(b"abc"), 100);
		assert_leaf_case(&text, Err(ErrorKind::StoreCapacity), 0, one_slot(2));
	}
	let program = compile(r#"pub fn main(x){match x {b"abc"=>1,_=>0}}"#).unwrap();
	let mut s = Store::new(Limits::default()).unwrap();
	let x = prepared_bytes(&mut s, b"abc");
	s.root_invalidate(&x).unwrap();
	let failure = Executor::new()
		.unwrap()
		.invoke(
			&program,
			&mut s,
			program.function(Hash::type_hash(["main"])).unwrap(),
			&[&x],
			100,
		)
		.unwrap_err();
	assert!(failure.error.location.is_some());
	assert!(std::format!("{}", failure.message(&program)).contains("has been moved"));
	s.root_release(x).unwrap();
	assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
}
