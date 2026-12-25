use super::*;
use crate::execution::{
	error::Refusal,
	execute::{Executor, SliceOutcome},
	frontend,
};
use crate::{Context, Diagnostics, Hash, Source, Sources};
use core::cell::RefCell;
use core::num::NonZeroUsize;

struct Observation {
	owners: u32,
	handle: Handle,
	bytes: std::vec::Vec<u8>,
	capacity: usize,
	charged: usize,
	live: usize,
}

struct Read {
	handle: Handle,
	len: usize,
	live: usize,
	charged: usize,
}

pub(super) fn observe_read(store: &Store, handle: Handle, len: usize) {
	READS.with_borrow_mut(|reads| {
		if let Some(reads) = reads {
			reads.push(Read {
				handle,
				len,
				live: store.live_entries(),
				charged: store.payload_bytes(),
			});
		}
	});
}

std::thread_local! {
 static BYTE_COPIES:core::cell::Cell<usize>=const {core::cell::Cell::new(0)};
}

pub(super) fn note_byte_copy() {
	BYTE_COPIES.with(|n| n.set(n.get() + 1));
}

type Mutation = (Option<usize>, Observation);
std::thread_local! {
	static PUSHES: RefCell<Option<std::vec::Vec<(bool,Observation)>>> = const { RefCell::new(None) };
	static MUTATIONS: RefCell<Option<std::vec::Vec<Mutation>>> = const { RefCell::new(None) };
	static READS: RefCell<Option<std::vec::Vec<Read>>> = const { RefCell::new(None) };
	static TRACE: RefCell<Option<std::vec::Vec<Observation>>> = const { RefCell::new(None) };
	static REJECTIONS: RefCell<Option<std::vec::Vec<Observation>>> = const { RefCell::new(None) };
}

fn snapshot(store: &Store, value: Value) -> Observation {
	let Value::Heap(handle) = value else {
		panic!("expected handle")
	};
	let entry = store.entry(handle).unwrap();
	let Some(Payload::Bytes(bytes)) = &entry.payload else {
		panic!("expected Bytes")
	};
	assert_eq!(entry.charged_bytes(), bytes.capacity());
	Observation {
		owners: entry.strong,
		handle,
		bytes: bytes.to_vec(),
		capacity: bytes.capacity(),
		charged: store.payload_bytes(),
		live: store.live_entries(),
	}
}

pub(super) fn observe_push(store: &Store, value: Value, committed: bool) {
	PUSHES.with_borrow_mut(|trace| {
		if let Some(trace) = trace {
			trace.push((committed, snapshot(store, value)));
		}
	});
}

pub(super) fn observe_mutation(store: &Store, receiver: Value, index: Option<usize>) {
	MUTATIONS.with_borrow_mut(|events| {
		if let Some(events) = events {
			events.push((index, snapshot(store, receiver)));
		}
	});
}

pub(super) fn observe(store: &Store, value: Value) {
	TRACE.with_borrow_mut(|trace| {
		if let Some(trace) = trace {
			trace.push(snapshot(store, value));
		}
	});
}

pub(super) fn observe_rejection(store: &Store, receiver: Value, argument: Value) {
	REJECTIONS.with_borrow_mut(|trace| {
		if let Some(trace) = trace {
			assert_eq!(receiver, argument);
			trace.push(snapshot(store, receiver));
		}
	});
}

fn compile(source: &str) -> Result<frontend::Program> {
	let mut sources = Sources::new();
	sources.insert(Source::memory(source)?).unwrap();
	frontend::compile(
		&mut sources,
		&Context::with_default_modules().unwrap(),
		&mut Diagnostics::new(),
		1,
	)
}

#[test]
fn discard_materializes_charges_and_releases_in_both_drivers() {
	let program =
		compile(r#"fn one() { b"\x00\xffabc"; } pub fn main() { one(); one(); b""; 7 }"#).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	for sliced in [false, true] {
		for budget in [4, 5] {
			let mut executor = Executor::new().unwrap();
			let mut store = Store::new(Limits {
				entries: 1,
				bytes: budget,
			})
			.unwrap();
			TRACE.replace(Some(std::vec::Vec::new()));
			let entry = executor.prepare(&program, &mut store, main, &[]).unwrap();
			let result = if sliced {
				let mut invocation = entry.start_sliced(100).unwrap();
				loop {
					match invocation.resume(NonZeroUsize::MIN) {
						SliceOutcome::Limited => continue,
						SliceOutcome::Complete(root) => break Ok(root),
						SliceOutcome::Failed(error) => break Err(error),
					}
				}
			} else {
				entry.invoke(100)
			};
			let observed = TRACE.take().unwrap();
			if budget == 4 {
				let failure = result.unwrap_err();
				assert_eq!(failure.error.kind, ErrorKind::StoreCapacity);
				assert!(failure.cleanup_error.is_none());
				assert!(observed.is_empty());
			} else {
				let root = result.unwrap();
				assert_eq!(store.import(&root).unwrap(), Value::I64(7));
				store.root_release(root).unwrap();
				assert_eq!(observed.len(), 3);
				assert_eq!(observed[0].bytes, b"\0\xffabc");
				assert_eq!(observed[1].bytes, observed[0].bytes);
				assert!(observed[2].bytes.is_empty());
				for pair in observed.windows(2) {
					assert_ne!(pair[0].handle, pair[1].handle);
				}
				for item in observed {
					assert_eq!(item.charged, item.capacity);
					assert!(item.capacity >= item.bytes.len());
				}
			}
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}

#[test]
fn byte_literals_and_patterns_are_values_but_constants_still_refuse() {
	for source in [
		r#"pub fn main() { b"x" }"#,
		r#"pub fn main() { let _=b"x"; 7 }"#,
		r#"pub fn main(x) { match x { b"x" => 1, _ => 0 } }"#,
	] {
		compile(source).unwrap();
	}
	let source = r#"const X = b"x"; pub fn main() { X }"#;
	let error = compile(source).err().unwrap();
	assert_eq!(error.refusal, Some(Refusal::FrontendDiagnostic));
	let pos = error.location.unwrap();
	assert_eq!(&source[pos.start as usize..pos.end as usize], r#"b"x""#);
}
#[test]
fn length_locals_release_the_materialized_leaf_at_every_exit() {
	check_shared_mutations();
	let cases = [
		(
			r#"pub fn main(){let a={let x=b"";x.len()}; let b={let x=b"ab";x.len()}; let x=b"\xff\x00a"; a+b+x.len()+x.len()}"#,
			Ok(Value::U64(8)),
			3,
		),
		(
			r#"fn f(){let x=b"abc";return x.len()} pub fn main(){f()+f()}"#,
			Ok(Value::U64(6)),
			2,
		),
		(
			r#"fn f(){let x=b"abc";let n=x.len();Err(n)?;Ok(99)} pub fn main(){match f(){Err(n)=>n,_=>0}}"#,
			Ok(Value::U64(3)),
			1,
		),
		(
			r#"pub fn main(){let x=b"abc";x.len();panic!("expected")}"#,
			Err(ErrorKind::Panic),
			1,
		),
		(
			r#"pub fn main(){let x=b"abc";x.len();loop {}}"#,
			Err(ErrorKind::FuelExhausted),
			1,
		),
		(
			r#"pub fn main(){let x=b"abc";x.len();loop {}}"#,
			Err(ErrorKind::Cancelled),
			1,
		),
	];
	for (source, expected, leaves) in cases {
		assert_leaf_case(
			source,
			expected,
			leaves,
			if leaves == 3 {
				one_slot(3)
			} else {
				Limits::default()
			},
		);
	}
}

fn one_slot(bytes: usize) -> Limits {
	Limits { entries: 1, bytes }
}

fn assert_leaf_case(
	source: &str,
	expected: core::result::Result<Value, ErrorKind>,
	leaves: usize,
	limits: Limits,
) {
	check_leaf_trace(source, expected, leaves, limits, None, 30);
}

fn check_leaf_trace(
	source: &str,
	expected: core::result::Result<Value, ErrorKind>,
	leaves: usize,
	limits: Limits,
	bytes: Option<&[u8]>,
	fuel: usize,
) {
	use crate::execution::execute::cancel_at_charge_for_test;
	let program = compile(source).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	for sliced in [false, true] {
		let mut store = Store::new(limits).unwrap();
		let mut executor = Executor::new().unwrap();
		TRACE.replace(Some(std::vec::Vec::new()));
		let entry = executor.prepare(&program, &mut store, main, &[]).unwrap();
		if expected == Err(ErrorKind::Cancelled) {
			cancel_at_charge_for_test(Some(5));
		}
		let result = if sliced {
			let mut call = entry.start_sliced(fuel).unwrap();
			loop {
				match call.resume(NonZeroUsize::MIN) {
					SliceOutcome::Limited => continue,
					SliceOutcome::Complete(root) => break Ok(root),
					SliceOutcome::Failed(error) => break Err(error),
				}
			}
		} else {
			entry.invoke(fuel)
		};
		cancel_at_charge_for_test(None);
		let trace = TRACE.take().unwrap();
		let actual = result
			.map(|root| {
				let v = store.import(&root).unwrap();
				store.root_release(root).unwrap();
				v
			})
			.map_err(|failure| {
				assert!(failure.cleanup_error.is_none());
				failure.error.kind
			});
		assert_eq!(actual, expected, "{source} sliced={sliced}");
		assert_eq!(trace.len(), leaves);
		if let Some(bytes) = bytes {
			for leaf in &trace {
				assert_eq!(leaf.bytes, bytes);
				assert_eq!(
					(leaf.live, leaf.capacity, leaf.charged),
					(1, bytes.len(), bytes.len())
				);
			}
		}
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[test]
fn byte_patterns_test_the_slot_at_run_time() {
	use crate::execution::code::{Op, MATCH_LITERAL_BYTES};
	for source in [
		r#"pub fn main(){ match b"" { b""=>1,_=>0 } }"#,
		r#"pub fn main(){ let x=b"z";match x { b"z"=>1,_=>0 } }"#,
	] {
		let program = compile(source).unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		let f = program.code.function(main).unwrap();
		assert_eq!(
			(0..f.len())
				.filter(|&pc| matches!(
					f.operation(pc).unwrap(),
					Op::Call {
						function: MATCH_LITERAL_BYTES,
						..
					}
				))
				.count(),
			1
		);
		assert_leaf_case(source, Ok(Value::I64(1)), 1, one_slot(1));
	}
}

#[test]
fn byte_pattern_misses_guards_and_exits_release_the_scrutinee() {
	let cases = [
		(
			r#"pub fn main(){let log=0;let x=b"abcd\xff\0";let n=match (x) {
				b"abcd\xff" if {log+=100;true}=>0,
				b"abcd\xfe\0" if {log+=100;true}=>0,
				b"abcd\xff\0" if {log+=1;false}=>0,
				b"abcd\xff\0" if {log+=2;true}=>4,_=>0
			};if log==3 && n==4 {x.len()}else{0u64}}"#,
			Ok(Value::U64(6)),
			1,
			one_slot(6),
		),
		(
			r#"pub fn main(){match b"abc" {b"abd"=>1}}"#,
			Ok(Value::Unit),
			1,
			one_slot(3),
		),
		(
			r#"pub fn main(){let x=b"x";match x {_=>1}}"#,
			Ok(Value::I64(1)),
			1,
			one_slot(1),
		),
		(
			r#"pub fn main(){match b"a" {b"a"=>return 7,_=>0}}"#,
			Ok(Value::I64(7)),
			1,
			one_slot(1),
		),
		(
			r#"fn f(){match b"a" {b"a"=>Err(4)?,_=>0};Ok(0)} pub fn main(){match f(){Err(n)=>n,_=>0}}"#,
			Ok(Value::I64(4)),
			1,
			Limits::default(),
		),
		(
			r#"pub fn main(){match b"a" {b"a"=>panic!("match"),_=>0}}"#,
			Err(ErrorKind::Panic),
			1,
			Limits::default(),
		),
		(
			r#"pub fn main(){match b"a" {b"a"=>loop {},_=>0}}"#,
			Err(ErrorKind::FuelExhausted),
			1,
			one_slot(1),
		),
		(
			r#"pub fn main(){match b"a" {b"a"=>loop {},_=>0}}"#,
			Err(ErrorKind::Cancelled),
			1,
			one_slot(1),
		),
		(
			r#"pub fn main(){match b"abc" {b"abc"=>1,_=>0}}"#,
			Err(ErrorKind::StoreCapacity),
			0,
			one_slot(2),
		),
	];
	for (source, expected, leaves, budget) in cases {
		assert_leaf_case(source, expected, leaves, budget);
	}
}

#[test]
fn length_read_does_not_restrict_subsequent_uses() {
	for tail in [
		"x",
		"let y=(x); y.len()",
		"foo(x)",
		"[x]",
		"(x,)",
		"#{v:x}",
		"|| x",
		"move || x",
		"match x { y=>0 }",
		r#"match x { b"xy"=>0, _=>foo(x) }"#,
		r#"match x { b"never" if foo(x)=>1, _=>2 }"#,
		r#"match x { _=>0, b"xy"=>|| x }"#,
		r#"match x { b"xy"=>0, 1=>0 }"#,
		"x.push({foo(x);1})",
		"x.push()",
		"x.push(1,2)",
		"x.clone()",
		"x.len(1)",
		"x[{0}]",
		"x=b\"\"; 0",
		"x()",
		"if false {foo(x)}; 0",
	] {
		let source =
			std::format!(r#"fn foo(v){{0}} pub fn main(){{let x=b"xy"; x.len(); {tail}}}"#);
		if matches!(tail, "x.push()" | "x.push(1,2)" | "x.len(1)") {
			assert_eq!(
				compile(&source).err().unwrap().refusal,
				Some(Refusal::Method)
			);
		} else {
			compile(&source).unwrap();
		}
	}
}
#[test]
fn session_and_its_helpers_do_not_admit_bytes_locals() {
	use crate::execution::domain::ProgramDomain;
	let c = Context::with_default_modules().unwrap();
	for text in [
		r#"pub fn main(s){let x=b"abc";let n=x;(#{},n)}"#,
		r#"pub fn main(s){let x=b"ab";x.clone();let n=42;(#{},n)}"#,
		r#"pub fn main(s){let x=b"a";let n=x.push(x);(#{},n)}"#,
		r#"fn f(){let t="ab";let x=t.into_bytes();let c=x.clone();c.len()} pub fn main(s){let n=f();(#{},n)}"#,
		r#"pub fn main(s){let x=b"ab";let n=42;(#{},n)}"#,
		r#"fn f(){let x=b"ab";42} pub fn main(s){let n=f();(#{},n)}"#,
		r#"fn f(){let b=b"ab";b.clone()} pub fn main(s){let n=f();(#{},n)}"#,
		r#"fn leaf(){let b=b"ab";b.clone()} fn f(){leaf().len()} pub fn main(s){let n=f();(#{},n)}"#,
		r#"pub fn main(s){let t="abc";let b=t.into_bytes();let n=b.len();(#{},n)}"#,
		r#"pub fn main(s){let x=b"ab";let n=x.len();(#{},n)}"#,
		r#"fn f(){let x=b"ab";x.len()} pub fn main(s){let n=f();(#{},n)}"#,
		r#"fn f(){match b"x" { b"x"=>1,_=>0 }} pub fn main(s){let n=f();(#{},n)}"#,
		r#"pub fn main(s){let x=b"";let n=x.push(1);(#{},n)}"#,
		r#"pub fn main(s){let x=b"";let n=match x { b""=>1,_=>0 };(#{},n)}"#,
		r#"pub fn main(s){let x=b"abc";let n=match x {b"abc"=>42,_=>x};(#{},n)}"#,
	] {
		let mut domain = ProgramDomain::new(
			Default::default(),
			Default::default(),
			c.execution_runtime().unwrap(),
		)
		.unwrap();
		let mut sources = Sources::new();
		sources.insert(Source::memory(text).unwrap()).unwrap();
		let err = domain
			.compile_session(&c, &mut sources, &mut Diagnostics::new(), 0, &[], &[])
			.err()
			.unwrap();
		assert_eq!(
			err.refusal,
			Some(if text.contains("into_bytes") {
				Refusal::Method
			} else {
				Refusal::ByteStr
			})
		);
		assert!(err.location.is_some());
	}
}

#[test]
fn push_converts_the_argument_once_and_releases_on_every_exit() {
	check_self_push();
	let cases = [
		(
			r#"pub fn main(){let x=b"";x.push(255u64)}"#,
			Ok(Value::Unit),
		),
		(
			r#"pub fn main(){let x=b"\xff";let n=0;x.push({n+=1;0});x.push(x.len());match x {b"\xff\0\x02"=>n,_=>0}}"#,
			Ok(Value::I64(1)),
		),
		(
			r#"pub fn main(){let x=b"a";x.push(b'b');return x.len()}"#,
			Ok(Value::U64(2)),
		),
		(
			r#"fn f(){let x=b"";x.push(1u8);Err(4)?;Ok(0)} pub fn main(){match f(){Err(n)=>n,_=>0}}"#,
			Ok(Value::I64(4)),
		),
		(
			r#"pub fn main(){let x=b"a";x.push(0);panic!("stop")}"#,
			Err(ErrorKind::Panic),
		),
		(
			r#"pub fn main(){let x=b"";x.push(1);loop{}}"#,
			Err(ErrorKind::FuelExhausted),
		),
		(
			r#"pub fn main(){let x=b"";x.push(1);loop{}}"#,
			Err(ErrorKind::Cancelled),
		),
	];
	for (source, expected) in cases {
		assert_leaf_case(source, expected, 1, Limits::default());
	}
	for (args, expected) in [
		(
			&[
				"-1",
				"256",
				"256u64",
				"9223372036854775807",
				"18446744073709551615u64",
			][..],
			ErrorKind::IntegerCoercion,
		),
		(
			&["'A'", "1.0", "true", r#""s""#, "()", "[1]", "None"][..],
			ErrorKind::Type,
		),
	] {
		for arg in args {
			let source = std::format!(r#"pub fn main(){{let x=b"";x.push({arg})}}"#);

			assert_leaf_case(&source, Err(expected), 1, Limits::default());
		}
	}
	assert_leaf_case(
		r#"pub fn main(){let x=b"a";x.push(0)}"#,
		Err(ErrorKind::StoreCapacity),
		1,
		one_slot(1),
	);
}

#[test]
fn failed_byte_growth_keeps_contents_and_accounting() {
	let mut store = Store::new(one_slot(8)).unwrap();
	let x = store.materialize_literal_bytes(&[97], 1).unwrap();
	store.push_local_byte(x, Value::U64(255)).unwrap();
	assert_eq!(store.payload_bytes(), 8);
	for _ in 2..8 {
		store.push_local_byte(x, Value::I64(0)).unwrap();
	}
	assert_eq!(
		store.push_local_byte(x, Value::I64(0)).unwrap_err().kind,
		ErrorKind::StoreCapacity
	);
	assert_eq!(
		store.local_bytes(x).unwrap().as_slice(),
		b"a\xff\0\0\0\0\0\0"
	);
	assert_eq!(store.payload_bytes(), 8);
	store.release(x).unwrap();
	assert_eq!((store.payload_bytes(), store.live_entries()), (0, 0));
}

#[test]
fn conversion_moves_the_allocation_and_charge_and_invalidates_string_aliases() {
	let mut store = Store::new(Limits {
		entries: 2,
		bytes: 42,
	})
	.unwrap();
	let mut text = String::try_with_capacity(42).unwrap();
	text.try_push_str("é").unwrap();
	let address = text.as_ptr();
	let source = store.string_owned(text).unwrap();
	store.retain(source).unwrap();
	assert_eq!(store.payload_bytes(), 42);
	let dest = store.string_into_local_bytes(source).unwrap();
	let bytes = store.local_bytes(dest).unwrap();
	assert_eq!(
		(bytes.as_slice(), bytes.capacity(), bytes.as_ptr()),
		("é".as_bytes(), 42, address)
	);
	assert_eq!(store.payload_bytes(), 42);
	assert_eq!(
		store.text(source).unwrap_err().kind,
		ErrorKind::AccessConflict
	);
	store.push_local_byte(dest, Value::U64(0)).unwrap();
	assert_eq!(store.payload_bytes(), 42);
	for v in [source, source, dest] {
		store.release(v).unwrap();
	}
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}

#[test]
fn converted_locals_release_on_return_failure_exhaustion_and_cancellation() {
	for (body, result) in [
		("return b.len()", Ok(Value::U64(2))),
		("let n=b.len(); Err(n)?; Ok(0)", Ok(Value::U64(2))),
		("b.len();panic!(\"stop\")", Err(ErrorKind::Panic)),
		("b.len();loop{}", Err(ErrorKind::FuelExhausted)),
		("b.len();loop{}", Err(ErrorKind::Cancelled)),
	] {
		let source=std::format!("fn f(){{let s=\"ab\";let b=s.into_bytes();{body}}} pub fn main(){{match f(){{Err(n)=>n, other=>other}}}}");
		assert_leaf_case(&source, result, 1, Limits::default());
	}
}

#[test]
fn conversion_takes_any_string_and_the_result_can_escape() {
	let c = Context::with_default_modules().unwrap();
	for source in [
		r#"fn f(s){let b=s.into_bytes();b.len()} pub fn main(){f("abc")}"#,
		r#"pub fn main(){let s=7;s="abc";let b=s.into_bytes();b.len()}"#,
	] {
		let (mut store, value) = run_file(&c, source);
		assert_eq!(value.unwrap(), Value::U64(3), "{source}");
		assert_eq!(store.live_entries(), 0);
		let _ = &mut store;
	}
	for tail in [
		"b",
		"dbg!([b]);b.len()",
		"|| b.len()",
		"b.clone()",
		"[b]",
		"Some(b)",
	] {
		compile(&std::format!(
			r#"pub fn main(){{let s="abc";let b=s.into_bytes();{tail}}}"#
		))
		.unwrap();
	}
	compile(r#"pub fn main(){"abc".into_bytes()}"#).unwrap();
}
#[test]
fn converted_and_literal_debug_bytes_obey_output_limits_in_both_drivers() {
	let cases = [
		(
			r#"let s=String::new();let b=s.into_bytes();dbg!(b,b.len(),b.capacity());match b{b""=>1,_=>0}"#,
			"[]\n0\n0\n",
		),
		(
			r#"let s="é";let b=s.into_bytes();dbg!(b,b.len(),b.capacity());match b{b"\xc3\xa9"=>1,_=>0}"#,
			"[195, 169]\n2\n2\n",
		),
		(
			r#"let s=String::with_capacity(42);s.push('a');let alias=s;let b=s.into_bytes();b.push(98);dbg!(b,b.len(),b.capacity(),is_readable(alias));match b{b"ab"=>1,_=>0}"#,
			"[97, 98]\n2\n42\nfalse\n",
		),
		(
			r#"let s=String::with_capacity(42);s.push('a');s.shrink_to_fit();let b=s.into_bytes();dbg!(b,b.len(),b.capacity());b.push(98);dbg!(b.capacity());match b{b"ab"=>1,_=>0}"#,
			"[97]\n1\n1\n8\n",
		),
		(r#"let b=b"\xff";dbg!(b,b.capacity());1"#, "[255]\n1\n"),
	];
	for (body, output) in cases {
		let source = std::format!("pub fn main(){{{body}}}");
		let program = compile(&source).unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		for sliced in [false, true] {
			for limited in [false, true] {
				let mut executor = Executor::new().unwrap();
				executor.test_output = Some(std::vec::Vec::new());
				if limited {
					executor.set_format_limits(FormatLimits {
						bytes: 1,
						..Default::default()
					});
				}
				let mut store = Store::new(Limits::default()).unwrap();
				let entry = executor.prepare(&program, &mut store, main, &[]).unwrap();
				let result = if sliced {
					let mut run = entry.start_sliced(200).unwrap();
					loop {
						match run.resume(NonZeroUsize::MIN) {
							SliceOutcome::Limited => continue,
							SliceOutcome::Complete(root) => break Ok(root),
							SliceOutcome::Failed(err) => break Err(err),
						}
					}
				} else {
					entry.invoke(200)
				};
				if limited {
					assert_eq!(result.unwrap_err().error.kind, ErrorKind::FormatLimit);
					assert_eq!(executor.test_output.as_deref(), Some(b"".as_slice()));
				} else {
					let root = result.unwrap();
					assert_eq!(store.import(&root).unwrap(), Value::I64(1));
					store.root_release(root).unwrap();
					assert_eq!(executor.test_output.as_deref(), Some(output.as_bytes()));
				}
				assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			}
		}
	}
}
fn check_self_push_error(error: &Error) {
	use crate::execution::error::{Detail, HostCause, TypeName};
	assert_eq!(error.kind, ErrorKind::Type);
	assert_eq!(
		error.detail,
		Detail::NumericArgumentNumber {
			cause: HostCause::ExpectedNumber,
			arg: 1,
			found: TypeName::Bytes,
		}
	);
}

fn check_self_push() {
	let mut store = Store::new(one_slot(1)).unwrap();
	let x = store.materialize_literal_bytes(&[97], 1).unwrap();
	let before = snapshot(&store, x);
	check_self_push_error(&store.push_local_byte(x, x).unwrap_err());
	let after = snapshot(&store, x);
	assert_eq!(before.handle, after.handle);
	assert_eq!(before.bytes, b"a");
	assert_eq!(after.bytes, before.bytes);
	for item in [before, after] {
		assert_eq!((item.capacity, item.live, item.charged), (1, 1, 1));
	}
	store.release(x).unwrap();

	REJECTIONS.replace(Some(std::vec::Vec::new()));
	assert_leaf_case(
		r#"pub fn main(){let x=b"a";let y=x;x.push(y)}"#,
		Err(ErrorKind::Type),
		1,
		one_slot(1),
	);
	let rejected = REJECTIONS.take().unwrap();
	assert_eq!(rejected.len(), 2);
	for item in rejected {
		assert_eq!(item.bytes, b"a");
	}
}

fn check_shared_mutations() {
	for writer in ["x", "y", "z"] {
		let source = std::format!(
			r#"pub fn main(){{let x=b"abc";let y=x;let z=y;{writer}.push(68);x[0]=99;y.clear();z.push(65);x[0]}}"#
		);
		for (budget, expected) in [(7, Err(ErrorKind::StoreCapacity)), (8, Ok(Value::U64(65)))] {
			PUSHES.replace(Some(std::vec::Vec::new()));
			MUTATIONS.replace(Some(std::vec::Vec::new()));
			READS.replace(Some(std::vec::Vec::new()));
			assert_leaf_case(&source, expected, 1, one_slot(budget));
			let writes = MUTATIONS.take().unwrap();
			let pushes = PUSHES.take().unwrap();
			let reads = READS.take().unwrap();
			if budget == 7 {
				assert_eq!(pushes.len(), 2);
				assert!(writes.is_empty());
				for (ok, event) in pushes {
					assert!(!ok);
					assert_eq!(event.bytes, b"abc");
				}
			} else {
				assert_eq!((pushes.len(), writes.len()), (4, 4));
				for (w, p) in writes
					.as_chunks::<2>()
					.0
					.iter()
					.zip(pushes.as_chunks::<2>().0)
				{
					assert_eq!((w[0].0, w[1].0), (Some(0), None));
					assert_eq!(w[0].1.bytes, b"cbcD");
					assert!(w[1].1.bytes.is_empty());
					assert_eq!(p[1].1.bytes, b"A");
					for e in [&w[0].1, &w[1].1, &p[0].1, &p[1].1] {
						assert_eq!(e.handle, w[0].1.handle);
						assert!(e.owners >= 3);
						assert_eq!((e.charged, e.live, e.capacity), (8, 1, 8));
					}
				}
				assert!(reads.iter().any(|e| e.len == 1
					&& e.live == 1
					&& e.charged == 8
					&& e.handle == writes[0].1.handle));
			}
		}
	}
}

mod returns;

fn receiver_context(partial: bool) -> Context {
	use crate::modules;
	if !partial {
		return Context::with_default_modules().unwrap();
	}
	let mut c = Context::new();
	for module in [
		modules::iter::module(),
		modules::core::module(),
		modules::cmp::module(),
		modules::clone::module(),
		modules::string::module(),
		modules::bytes::module(),
	] {
		c.install(module.unwrap()).unwrap();
	}
	c
}

fn receiver_program(context: &Context, text: &str) -> frontend::Program {
	let mut sources = Sources::new();
	sources.insert(Source::memory(text).unwrap()).unwrap();
	frontend::compile(&mut sources, context, &mut Diagnostics::new(), 1).unwrap()
}

fn prepared_bytes(store: &mut Store, bytes: &[u8]) -> crate::execution::value::Root {
	let mut word = [0; 4];
	word[..bytes.len()].copy_from_slice(bytes);
	let value = store
		.materialize_literal_bytes(&[u32::from_le_bytes(word)], bytes.len())
		.unwrap();
	store.export(value)
}

#[test]
fn byte_methods_on_shared_roots_follow_argument_order() {
	let full = receiver_context(false);
	let partial = receiver_context(true);
	// Forced VM results with a retained alias. Each row fixes input length,
	// post-call bytes and capacity (or moved access), and the first error.
	#[rustfmt::skip]
 let cases = [
		("is_empty", "empty", 0, "[]/0", "ok"),
		("is_empty", "one", 1, "[122]/1", "ok"),
		("is_empty", "full", 3, "[97, 98, 99]/3", "ok"),
		("is_empty", "spare", 3, "[97, 98, 99]/53", "ok"),
		("is_empty", "moved", 3, "Cannot read the value: it has been moved", "Cannot read the value: it has been moved"),
		("is_empty", "arity", 3, "[97, 98, 99]/3", "Wrong number of arguments 4, expected 1"),
		("is_empty", "moved-arity", 3, "Cannot read the value: it has been moved", "Wrong number of arguments 4, expected 1"),
		("reserve_exact", "empty", 0, "[]/1", "ok"),
		("reserve_exact", "one", 1, "[122]/2", "ok"),
		("reserve_exact", "full", 3, "[97, 98, 99]/4", "ok"),
		("reserve_exact", "spare", 3, "[97, 98, 99]/53", "ok"),
		("reserve_exact", "moved", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("reserve_exact", "arity", 3, "[97, 98, 99]/3", "Wrong number of arguments 4, expected 2"),
		("reserve_exact", "moved-arity", 3, "Cannot read the value: it has been moved", "Wrong number of arguments 4, expected 2"),
		("reserve_exact", "wrong", 3, "[97, 98, 99]/3", "Expected number type, but found `std::bool`"),
		("reserve_exact", "moved-wrong", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("reserve_exact", "neg", 3, "[97, 98, 99]/3", "Failed to convert value `-1` to integer `usize`"),
		("reserve_exact", "moved-neg", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("reserve_exact", "huge", 3, "[97, 98, 99]/3", "Capacity overflow"),
		("reserve_exact", "moved-huge", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("reserve_exact", "utf8", 3, "[97, 98, 99]/3", "Expected number type, but found `std::string::String`"),
		("reserve_exact", "moved-utf8", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("reserve_exact", "zero", 3, "[97, 98, 99]/3", "ok"),
		("reserve_exact", "grow", 3, "[97, 98, 99]/53", "ok"),
		("shrink_to_fit", "empty", 0, "[]/0", "ok"),
		("shrink_to_fit", "one", 1, "[122]/1", "ok"),
		("shrink_to_fit", "full", 3, "[97, 98, 99]/3", "ok"),
		("shrink_to_fit", "spare", 3, "[97, 98, 99]/3", "ok"),
		("shrink_to_fit", "moved", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("shrink_to_fit", "arity", 3, "[97, 98, 99]/3", "Wrong number of arguments 4, expected 1"),
		("shrink_to_fit", "moved-arity", 3, "Cannot read the value: it has been moved", "Wrong number of arguments 4, expected 1"),
		("first", "empty", 0, "[]/0", "ok"),
		("first", "one", 1, "[122]/1", "ok"),
		("first", "full", 3, "[97, 98, 99]/3", "ok"),
		("first", "spare", 3, "[97, 98, 99]/53", "ok"),
		("first", "moved", 3, "Cannot read the value: it has been moved", "Cannot read the value: it has been moved"),
		("first", "arity", 3, "[97, 98, 99]/3", "Wrong number of arguments 4, expected 1"),
		("first", "moved-arity", 3, "Cannot read the value: it has been moved", "Wrong number of arguments 4, expected 1"),
		("last", "empty", 0, "[]/0", "ok"),
		("last", "one", 1, "[122]/1", "ok"),
		("last", "full", 3, "[97, 98, 99]/3", "ok"),
		("last", "spare", 3, "[97, 98, 99]/53", "ok"),
		("last", "moved", 3, "Cannot read the value: it has been moved", "Cannot read the value: it has been moved"),
		("last", "arity", 3, "[97, 98, 99]/3", "Wrong number of arguments 4, expected 1"),
		("last", "moved-arity", 3, "Cannot read the value: it has been moved", "Wrong number of arguments 4, expected 1"),
		("as_vec", "empty", 0, "[]/0", "ok"),
		("as_vec", "one", 1, "[122]/1", "ok"),
		("as_vec", "full", 3, "[97, 98, 99]/3", "ok"),
		("as_vec", "spare", 3, "[97, 98, 99]/53", "ok"),
		("as_vec", "moved", 3, "Cannot read the value: it has been moved", "Cannot read the value: it has been moved"),
		("as_vec", "arity", 3, "[97, 98, 99]/3", "Wrong number of arguments 4, expected 1"),
		("as_vec", "moved-arity", 3, "Cannot read the value: it has been moved", "Wrong number of arguments 4, expected 1"),
		("into_vec", "empty", 0, "Cannot read the value: it has been moved", "ok"),
		("into_vec", "one", 1, "Cannot read the value: it has been moved", "ok"),
		("into_vec", "full", 3, "Cannot read the value: it has been moved", "ok"),
		("into_vec", "spare", 3, "Cannot read the value: it has been moved", "ok"),
		("into_vec", "moved", 3, "Cannot read the value: it has been moved", "Cannot take the value: it has been moved"),
		("into_vec", "arity", 3, "[97, 98, 99]/3", "Wrong number of arguments 4, expected 1"),
		("into_vec", "moved-arity", 3, "Cannot read the value: it has been moved", "Wrong number of arguments 4, expected 1"),
		("into_vec", "moved-read", 3, "Cannot read the value: it has been moved", "Cannot read the value: it has been moved"),
		("extend_str", "empty", 0, "[100]/8", "ok"),
		("extend_str", "one", 1, "[122, 100]/8", "ok"),
		("extend_str", "full", 3, "[97, 98, 99, 100]/8", "ok"),
		("extend_str", "spare", 3, "[97, 98, 99, 100]/53", "ok"),
		("extend_str", "moved", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("extend_str", "arity", 3, "[97, 98, 99]/3", "Wrong number of arguments 4, expected 2"),
		("extend_str", "moved-arity", 3, "Cannot read the value: it has been moved", "Wrong number of arguments 4, expected 2"),
		("extend_str", "wrong", 3, "[97, 98, 99]/3", "Expected type `std::string::String` but found `std::i64`"),
		("extend_str", "moved-wrong", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("extend_str", "neg", 3, "[97, 98, 99]/3", "Expected type `std::string::String` but found `std::i64`"),
		("extend_str", "moved-neg", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("extend_str", "huge", 3, "[97, 98, 99]/3", "Expected type `std::string::String` but found `std::u64`"),
		("extend_str", "moved-huge", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("extend_str", "utf8", 3, "[97, 98, 99, 195, 169, 206, 187]/8", "ok"),
		("extend_str", "moved-utf8", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("extend_str", "moved-arg", 3, "[97, 98, 99]/3", "Cannot read the value: it has been moved"),
		("from_vec", "empty", 0, "[]/0", "Expected type `std::vec::Vec` but found `std::bytes::Bytes`"),
		("from_vec", "one", 1, "[122]/1", "Expected type `std::vec::Vec` but found `std::bytes::Bytes`"),
		("from_vec", "full", 3, "[97, 98, 99]/3", "Expected type `std::vec::Vec` but found `std::bytes::Bytes`"),
		("from_vec", "spare", 3, "[97, 98, 99]/53", "Expected type `std::vec::Vec` but found `std::bytes::Bytes`"),
		("from_vec", "moved", 3, "Cannot read the value: it has been moved", "Expected type `std::vec::Vec` but found `std::bytes::Bytes`"),
		("from_vec", "arity", 3, "[97, 98, 99]/3", "Wrong number of arguments 4, expected 1"),
		("from_vec", "moved-arity", 3, "Cannot read the value: it has been moved", "Wrong number of arguments 4, expected 1"),
		("reserve", "empty", 0, "[]/8", "ok"),
		("reserve", "one", 1, "[122]/8", "ok"),
		("reserve", "full", 3, "[97, 98, 99]/8", "ok"),
		("reserve", "spare", 3, "[97, 98, 99]/53", "ok"),
		("reserve", "moved", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("reserve", "arity", 3, "[97, 98, 99]/3", "Wrong number of arguments 4, expected 2"),
		("reserve", "moved-arity", 3, "Cannot read the value: it has been moved", "Wrong number of arguments 4, expected 2"),
		("reserve", "wrong", 3, "[97, 98, 99]/3", "Expected number type, but found `std::bool`"),
		("reserve", "moved-wrong", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("reserve", "neg", 3, "[97, 98, 99]/3", "Failed to convert value `-1` to integer `usize`"),
		("reserve", "moved-neg", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("reserve", "huge", 3, "[97, 98, 99]/3", "Capacity overflow"),
		("reserve", "moved-huge", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("reserve", "utf8", 3, "[97, 98, 99]/3", "Expected number type, but found `std::string::String`"),
		("reserve", "moved-utf8", 3, "Cannot read the value: it has been moved", "Cannot write the value: it has been moved"),
		("reserve", "zero", 3, "[97, 98, 99]/3", "ok"),
		("reserve", "grow", 3, "[97, 98, 99]/53", "ok"),
	];
	for (name, case, len, state, expected) in cases {
		let context = if name == "reserve" { &partial } else { &full };
		let reserve = matches!(name, "reserve" | "reserve_exact");
		let extend = name == "extend_str";
		let moved = case == "moved"
			|| matches!(
				case,
				"moved-arity" | "moved-wrong" | "moved-neg" | "moved-huge" | "moved-utf8"
			);
		let kind = case.strip_prefix("moved-").unwrap_or(case);
		let arity = kind == "arity";
		let prefix = if name == "is_empty" && (arity || case == "one") {
			"struct Other {} impl Other {fn is_empty(self){false}} "
		} else {
			""
		};
		let (params, operands) = if arity {
			("x", "1,2,3")
		} else if extend || reserve {
			("x,a", "a")
		} else {
			("x", "")
		};
		let call = std::format!("x.{name}({operands})");
		let text = std::format!("{prefix}pub fn main({params}) {{ {call} }}");
		let program = receiver_program(context, &text);
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		for sliced in [false, true] {
			let mut store = Store::new(Limits {
				entries: 16,
				bytes: 512,
			})
			.unwrap();
			let bytes: &[u8] = match len {
				0 => b"",
				1 => b"z",
				3 => b"abc",
				_ => panic!(),
			};
			let receiver = prepared_bytes(&mut store, bytes);
			let alias = store.root_retain(&receiver).unwrap();
			let value = store.import(&receiver).unwrap();
			if case == "spare" {
				store
					.byte_method(
						crate::function::methods::ByteMethod::ReserveExact,
						&[value, Value::U64(50)],
					)
					.unwrap();
			}
			if moved {
				store.root_invalidate(&receiver).unwrap();
			}
			let arg = if arity || !(reserve || extend) {
				None
			} else {
				Some(match kind {
					"wrong" if !extend => store.root_bool(true),
					"neg" => store.root_i64(-1),
					"huge" => store.root_u64(u64::MAX),
					"utf8" => store.root_string("éλ").unwrap(),
					"zero" => store.root_i64(0),
					"grow" => store.root_u64(50),
					"arg" => {
						let arg = store.root_string("abc").unwrap();
						store.root_invalidate(&arg).unwrap();
						arg
					}
					"wrong" => store.root_i64(1),
					_ if extend => store.root_string("d").unwrap(),
					_ => store.root_i64(1),
				})
			};
			let mut inputs = std::vec![&receiver];
			if let Some(arg) = &arg {
				inputs.push(arg);
			}
			let mut executor = Executor::new().unwrap();
			executor
				.set_host_runtime(Some(context.execution_runtime().unwrap()))
				.unwrap();
			let entry = executor
				.prepare(&program, &mut store, main, &inputs)
				.unwrap();
			let outcome = if sliced {
				let mut invocation = entry.start_sliced(200).unwrap();
				loop {
					match invocation.resume(NonZeroUsize::MIN) {
						SliceOutcome::Limited => continue,
						SliceOutcome::Complete(root) => break Ok(root),
						SliceOutcome::Failed(error) => break Err(error),
					}
				}
			} else {
				entry.invoke(200)
			};
			match outcome {
				Err(failure) => {
					let at = failure.error.location.unwrap();
					let start = text.find(&call).unwrap();
					assert_eq!(
						(at.start as usize, at.end as usize),
						(start, start + call.len()),
						"{name} {case}"
					);
					assert_eq!(
						std::format!("{}", failure.message(&program)),
						expected,
						"{name} {case}"
					);
					if !arity && (moved || kind != "huge" || extend) {
						let index = u8::from(!moved && name != "from_vec");
						assert_eq!(failure.error.detail.numeric_argument().unwrap().1, index);
					}
					assert!(failure.cleanup_error.is_none());
				}
				Ok(root) => {
					if case != "moved-read" {
						assert_eq!(expected, "ok", "{name} {case}");
					}
					let result = store.import(&root).unwrap();
					match name {
						"first" | "last" => {
							let byte = if name == "first" {
								bytes.first()
							} else {
								bytes.last()
							};
							assert_eq!(
								store.variant_parts(result).unwrap(),
								(
									Type::Option,
									byte.is_some(),
									byte.map(|&b| Value::U64(u64::from(b)))
								)
							);
						}
						"as_vec" | "into_vec" => {
							let Value::Heap(h) = result else { panic!() };
							let Payload::List {
								tag: Type::Vec,
								values,
							} = store.payload(h).unwrap()
							else {
								panic!()
							};
							assert_eq!(
								(values.len(), values.capacity()),
								(bytes.len(), bytes.len())
							);
							for (&b, &v) in bytes.iter().zip(values) {
								assert_eq!(v, Value::U64(u64::from(b)));
							}
						}
						"is_empty" => assert_eq!(result, Value::Bool(bytes.is_empty())),
						_ => assert_eq!(result, Value::Unit),
					}
					store.root_release(root).unwrap();
				}
			}
			if let Some(arg) = arg {
				store.root_release(arg).unwrap();
			}
			store.root_release(receiver).unwrap();
			let shared = store.import(&alias).unwrap();
			assert_eq!(store.live_entries(), 1);
			if state.starts_with("Cannot") {
				let failure = store.local_bytes(shared).unwrap_err();
				assert_eq!(failure.kind, ErrorKind::AccessConflict);
				assert_eq!(std::format!("{}", failure.message(&program)), state);
				assert_eq!(store.payload_bytes(), 0);
			} else {
				let observed = store.local_bytes(shared).unwrap();
				assert_eq!(
					std::format!("{:?}/{}", observed.as_slice(), observed.capacity()),
					state,
					"{name} {case}"
				);
				assert_eq!(store.payload_bytes(), observed.capacity());
			}
			store.root_release(alias).unwrap();
			assert!(executor.is_idle());
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}

#[test]
fn byte_adapter_limits_and_halts_preserve_the_shared_value() {
	use crate::execution::execute::cancel_at_charge_for_test;
	let full = receiver_context(false);
	let partial = receiver_context(true);
	check_append_growth(&full);
	for (expr, peak, entries) in [
		("first()", 19, 2),
		("last()", 19, 2),
		("as_vec()", 51, 2),
		("into_vec()", 51, 2),
		("reserve_exact(1)", 4, 1),
		("reserve(1)", 8, 1),
		("extend_str(a)", 9, 2),
		("shrink_to_fit()", 3, 1),
		("is_empty()", 3, 1),
	] {
		let context = if expr == "reserve(1)" {
			&partial
		} else {
			&full
		};
		let append = expr.starts_with("extend");
		let params = if append { "x,a" } else { "x" };
		// A separate function entry provides a charged stop after the method returns.
		let text =
			std::format!("fn done() {{ 0 }} pub fn main({params}) {{ let r=x.{expr}; done(); r }}");
		let program = receiver_program(context, &text);
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		for sliced in [false, true] {
			let mut before = false;
			let mut after = false;
			for (limit, slots, cancel) in [
				(peak - 1, entries, None),
				(peak, entries, None),
				(peak, entries - 1, None),
			]
			.into_iter()
			.chain((0..18).map(|n| (peak, entries, Some(n))))
			{
				let store = Store::new(Limits {
					entries: slots,
					bytes: limit,
				});
				if slots == 0 {
					assert_eq!(store.err().unwrap().kind, ErrorKind::StoreCapacity);
					continue;
				}
				let mut store = store.unwrap();
				if limit < 3 {
					assert_eq!(
						store
							.materialize_literal_bytes(&[0x636261], 3)
							.unwrap_err()
							.kind,
						ErrorKind::StoreCapacity
					);
					continue;
				}
				let root = prepared_bytes(&mut store, b"abc");
				let alias = store.root_retain(&root).unwrap();
				let mut inputs = std::vec![&root];
				let arg = if append {
					if slots < 2 {
						assert_eq!(
							store.root_string("d").unwrap_err().kind,
							ErrorKind::StoreCapacity
						);
						store.root_release(root).unwrap();
						store.root_release(alias).unwrap();
						continue;
					}
					Some(store.root_string("d").unwrap())
				} else {
					None
				};
				if let Some(arg) = &arg {
					inputs.push(arg);
				}
				let mut executor = Executor::new().unwrap();
				executor
					.set_host_runtime(Some(context.execution_runtime().unwrap()))
					.unwrap();
				let entry = executor
					.prepare(&program, &mut store, main, &inputs)
					.unwrap();
				cancel_at_charge_for_test(cancel);
				let result = if sliced {
					let mut invocation = entry.start_sliced(200).unwrap();
					loop {
						match invocation.resume(NonZeroUsize::MIN) {
							SliceOutcome::Limited => continue,
							SliceOutcome::Complete(root) => break Ok(root),
							SliceOutcome::Failed(error) => break Err(error),
						}
					}
				} else {
					entry.invoke(200)
				};
				cancel_at_charge_for_test(None);
				let current = store.local_bytes(store.import(&alias).unwrap());
				let committed = match current {
					Ok(b) => b.capacity() > 3,
					Err(e) => {
						assert_eq!(e.kind, ErrorKind::AccessConflict);
						assert_eq!(expr, "into_vec()");
						true
					}
				};
				if let Ok(b) = current {
					assert_eq!(
						b.as_slice(),
						if committed && append {
							&b"abcd"[..]
						} else {
							&b"abc"[..]
						}
					);
				}
				let fits = limit == peak && slots == entries;
				match result {
					Ok(v) => {
						assert!(fits, "{expr}");
						if append || expr.starts_with("reserve") || expr == "into_vec()" {
							assert!(committed);
						}
						store.root_release(v).unwrap();
					}
					Err(f) => {
						assert!(f.cleanup_error.is_none());
						if fits {
							assert!(cancel.is_some());
							assert_eq!(f.error.kind, ErrorKind::Cancelled);
							let at = f.error.location.unwrap();
							let post = &text[at.start as usize..at.end as usize] == "0";
							let effect =
								append || expr.starts_with("reserve") || expr == "into_vec()";
							assert_eq!(committed, post && effect, "{expr}");
							before |= !post;
							after |= post;
						} else {
							assert_eq!(f.error.kind, ErrorKind::StoreCapacity, "{expr}");
							assert!(!committed);
						}
					}
				}
				if let Some(arg) = arg {
					store.root_release(arg).unwrap();
				}
				store.root_release(alias).unwrap();
				store.root_release(root).unwrap();
				assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			}
			assert!(before && after, "{expr}");
		}
	}
}

fn check_append_growth(context: &Context) {
	let program = receiver_program(context, "pub fn main(x,s) { x.extend_str(s) }");
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let mut store = Store::new(Limits {
		entries: 2,
		bytes: 4097,
	})
	.unwrap();
	let root = prepared_bytes(&mut store, b"abc");
	let arg = store.root_string("d").unwrap();
	let alias = store.root_retain(&root).unwrap();
	let value = store.import(&alias).unwrap();
	let mut replacements = 0;
	for i in 0..4000 {
		let backing = store.local_bytes(value).unwrap();
		let (address, capacity) = (backing.as_ptr(), backing.capacity());
		let result = executor
			.prepare(&program, &mut store, main, &[&root, &arg])
			.unwrap()
			.invoke(200)
			.unwrap();
		store.root_release(result).unwrap();
		let bytes = store.local_bytes(value).unwrap();
		assert_eq!(bytes.len(), i + 4);
		if bytes.len() <= capacity {
			assert_eq!(bytes.as_ptr(), address);
			assert_eq!(bytes.capacity(), capacity);
		} else {
			assert_ne!(bytes.as_ptr(), address);
			assert_eq!(bytes.capacity(), (2 * capacity).max(8));
			replacements += 1;
		}
		assert_eq!(store.payload_bytes(), bytes.capacity() + 1);
	}
	assert_eq!(replacements, 10); // 8 through 4096, doubling at each growth.
	let bytes = store.local_bytes(value).unwrap();
	assert_eq!(&bytes[..3], b"abc");
	assert!(bytes[3..].iter().all(|&v| v == b'd'));
	for entry in [alias, arg, root] {
		store.root_release(entry).unwrap();
	}
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}

#[test]
fn string_operations_reject_byte_arguments() {
	let context = Context::with_default_modules().unwrap();
	for (source, column, expected) in [
		(
			r#"fn f(x,y) { let s="abc"; s.push(x); s } pub fn main(x,y) { f(x,y) }"#,
			26,
			"Expected type `std::char` but found `std::bytes::Bytes`",
		),
		(
			r#"fn f(x,y) { let s="abc"; s += x; s } pub fn main(x,y) { f(x,y) }"#,
			26,
			"Expected type `std::string::String` but found `std::bytes::Bytes`",
		),
		(
			r#"fn f(x,y) { "abc"[x] } pub fn main(x,y) { f(x,y) }"#,
			13,
			"The index get operation `std::string::String[std::bytes::Bytes]` is not supported",
		),
	] {
		let mut sources = Sources::new();
		sources.insert(Source::memory(source).unwrap()).unwrap();
		let program = frontend::compile_file(&mut sources, &context, &mut Diagnostics::new(), 1)
			.unwrap()
			.0;
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		for sliced in [false, true] {
			let mut store = Store::new(Limits::default()).unwrap();
			let x = prepared_bytes(&mut store, b"abc");
			let y = prepared_bytes(&mut store, b"abd");
			let mut executor = Executor::new().unwrap();
			executor
				.set_host_runtime(Some(context.execution_runtime().unwrap()))
				.unwrap();
			let args = [&x, &y];
			let entry = executor.prepare(&program, &mut store, main, &args).unwrap();
			let failure = if sliced {
				let mut invocation = entry.start_sliced(200).unwrap();
				loop {
					match invocation.resume(NonZeroUsize::MIN) {
						SliceOutcome::Limited => continue,
						SliceOutcome::Failed(e) => break e,
						SliceOutcome::Complete(_) => panic!("{source}"),
					}
				}
			} else {
				entry.invoke(200).expect_err(source)
			};
			assert_eq!(
				std::format!("{}", failure.message(&program)),
				expected,
				"{source}"
			);
			assert_eq!(failure.error.location.unwrap().start + 1, column);
			assert!(failure.cleanup_error.is_none());
			for (root, bytes) in [(x, b"abc"), (y, b"abd")] {
				let value = store.import(&root).unwrap();
				assert_eq!(store.local_bytes(value).unwrap().as_slice(), bytes);
				store.root_release(root).unwrap();
			}
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}
// Prepared byte operation fixtures use byte-free helpers and retained roots.
// Each row gives the VM result or diagnostic at a one-based column and
// both post-call states (live bytes/capacity, or the moved-read error).
fn observed_byte_result(store: &Store, value: Value) -> std::string::String {
	use std::format;
	match value {
		Value::Bool(v) => format!("{v}"),
		Value::I64(v) => format!("{v}"),
		Value::U64(v) => format!("{v}"),
		Value::Type(Type::Bytes) => std::string::String::from("<::std::any::Type>"),
		Value::Ordering(order) => format!("{order:?}"),
		Value::Heap(h) => match store.payload(h).unwrap() {
			Payload::Bytes(v) => format!(
				"b\"{}\"",
				std::string::String::from_utf8(v.as_slice().escape_ascii().collect()).unwrap()
			),
			Payload::String(s) => format!("{:?}", s.as_str()),
			Payload::List { tag, values } => {
				let items = values
					.iter()
					.map(|&v| observed_byte_result(store, v))
					.collect::<std::vec::Vec<_>>()
					.join(", ");
				match tag {
					Type::Tuple => format!("({items})"),
					Type::Vec => format!("[{items}]"),
					_ => panic!("wrong sequence"),
				}
			}
			Payload::Object { fields, .. } => {
				assert_eq!(fields.len(), 1);
				format!(
					"{{{:?}: {}}}",
					fields[0].0.as_str(),
					observed_byte_result(store, fields[0].1)
				)
			}
			Payload::Variant {
				tag,
				success,
				payload: Some(v),
			} => {
				let name = match (tag, success) {
					(Type::Option, true) => "Some",
					(Type::Result, true) => "Ok",
					(Type::Result, false) => "Err",
					_ => panic!("unexpected variant"),
				};
				format!("{name}({})", observed_byte_result(store, *v))
			}
			_ => panic!("unexpected payload"),
		},
		_ => panic!("unexpected result {value:?}"),
	}
}

#[test]
fn untyped_byte_operations_match_retained_vm_observations() {
	type ByteCase = (
		&'static str,
		&'static str,
		&'static [u8],
		&'static [u8],
		&'static str,
		&'static str,
		u32,
		&'static str,
	);
	let context = Context::with_default_modules().unwrap();
	#[rustfmt::skip]
	static CASES:&[ByteCase]=&[
		("len-abc", "fn f(x,y) { x.len() } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "3"),
		("len-empty", "fn f(x,y) { x.len() } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 0, "0"),
		("len-one", "fn f(x,y) { x.len() } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 0, "1"),
		("len-high", "fn f(x,y) { x.len() } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "3"),
		("push-abc", "fn f(x,y) { { x.push(100); x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 100]/8", "[97, 98, 100]/3", 0, "b\"abcd\""),
		("push-empty", "fn f(x,y) { { x.push(100); x } } pub fn main(x,y) { f(x,y) }", b"", b"a", "[100]/8", "[97]/1", 0, "b\"d\""),
		("push-one", "fn f(x,y) { { x.push(100); x } } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97, 100]/8", "[97]/1", 0, "b\"ad\""),
		("push-high", "fn f(x,y) { { x.push(100); x } } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128, 100]/8", "[128]/1", 0, "b\"\\xff\\x00\\x80d\""),
		("push_bad-abc", "fn f(x,y) { { x.push(300); x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 15, "Failed to convert value `300` to integer `u8`"),
		("get-abc", "fn f(x,y) { x[1] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "98"),
		("get-empty", "fn f(x,y) { x[1] } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 13, "Panicked: missing bytes slice"),
		("get-one", "fn f(x,y) { x[1] } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 13, "Panicked: missing bytes slice"),
		("get-high", "fn f(x,y) { x[1] } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "0"),
		("get_oob-abc", "fn f(x,y) { x[9] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Panicked: missing bytes slice"),
		("range-abc", "fn f(x,y) { x[0..2] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"ab\""),
		("range_open-abc", "fn f(x,y) { x[1..] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"bc\""),
		("range_oob-abc", "fn f(x,y) { x[2..9] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Panicked: missing bytes slice"),
		("set-abc", "fn f(x,y) { { x[0] = 65; x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[65, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"Abc\""),
		("set-empty", "fn f(x,y) { { x[0] = 65; x } } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 15, "Index out of bounds, the length is `0` but the index is `0`"),
		("set-one", "fn f(x,y) { { x[0] = 65; x } } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[65]/1", "[97]/1", 0, "b\"A\""),
		("set-high", "fn f(x,y) { { x[0] = 65; x } } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[65, 0, 128]/3", "[128]/1", 0, "b\"A\\x00\\x80\""),
		("set_bad-abc", "fn f(x,y) { { x[0] = 300; x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 15, "Failed to convert value `300` to integer `u8`"),
		("set_key-abc", "fn f(x,y) { { x[\"a\"] = 1; x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 15, "Expected number type, but found `std::string::String`"),
		("clone-abc", "fn f(x,y) { x.clone() } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"abc\""),
		("clone-empty", "fn f(x,y) { x.clone() } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 0, "b\"\""),
		("clone-one", "fn f(x,y) { x.clone() } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 0, "b\"a\""),
		("clone-high", "fn f(x,y) { x.clone() } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "b\"\\xff\\x00\\x80\""),
		("tuple_clone-abc", "fn f(x,y) { (x, 1).clone() } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "(b\"abc\", 1)"),
		("eq-abc", "fn f(x,y) { x == y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "false"),
		("eq-empty", "fn f(x,y) { x == y } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 0, "false"),
		("eq-one", "fn f(x,y) { x == y } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 0, "true"),
		("eq-high", "fn f(x,y) { x == y } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "false"),
		("lt-abc", "fn f(x,y) { x < y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "true"),
		("eq_str-abc", "fn f(x,y) { x == \"abc\" } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected type `std::bytes::Bytes` but found `std::string::String`"),
		("eq_vec-abc", "fn f(x,y) { x == [97] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected type `std::bytes::Bytes` but found `std::vec::Vec`"),
		("vec_eq-abc", "fn f(x,y) { [97, 98, 99] == x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Missing protocol function `INTO_ITER` for `std::bytes::Bytes`"),
		("cmp-abc", "fn f(x,y) { x.cmp(y) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "Less"),
		("cmp-empty", "fn f(x,y) { x.cmp(y) } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 0, "Less"),
		("cmp-one", "fn f(x,y) { x.cmp(y) } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 0, "Equal"),
		("cmp-high", "fn f(x,y) { x.cmp(y) } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "Greater"),
		("sort-abc", "fn f(x,y) { let v=[y,x];v.sort();v } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "[b\"abc\", b\"abd\"]"),
		("sort-empty", "fn f(x,y) { let v=[y,x];v.sort();v } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 0, "[b\"\", b\"a\"]"),
		("sort-one", "fn f(x,y) { let v=[y,x];v.sort();v } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 0, "[b\"a\", b\"a\"]"),
		("sort-high", "fn f(x,y) { let v=[y,x];v.sort();v } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "[b\"\\x80\", b\"\\xff\\x00\\x80\"]"),
		("debug-abc", "fn f(x,y) { format!(\"{:?}\", x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "\"[97, 98, 99]\""),
		("debug-empty", "fn f(x,y) { format!(\"{:?}\", x) } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 0, "\"[]\""),
		("debug-one", "fn f(x,y) { format!(\"{:?}\", x) } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 0, "\"[97]\""),
		("debug-high", "fn f(x,y) { format!(\"{:?}\", x) } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "\"[255, 0, 128]\""),
		("debug_nested-abc", "fn f(x,y) { format!(\"{:?}\", [x]) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "\"[[97, 98, 99]]\""),
		("display-abc", "fn f(x,y) { format!(\"{}\", x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 27, "`std::bytes::Bytes` cannot be formatted with `{}`"),
		("display-empty", "fn f(x,y) { format!(\"{}\", x) } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 27, "`std::bytes::Bytes` cannot be formatted with `{}`"),
		("display-one", "fn f(x,y) { format!(\"{}\", x) } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 27, "`std::bytes::Bytes` cannot be formatted with `{}`"),
		("display-high", "fn f(x,y) { format!(\"{}\", x) } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 27, "`std::bytes::Bytes` cannot be formatted with `{}`"),
		("for-abc", "fn f(x,y) { { for i in x { } } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 24, "Cannot iterate over `std::bytes::Bytes`"),
		("iter-abc", "fn f(x,y) { x.iter() } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Type `std::bytes::Bytes` has no method named `iter`"),
		("key-abc", "fn f(x,y) { { let m = #{}; m[x] = 1; m } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 28, "The index set operation `std::object::Object[std::bytes::Bytes] = std::i64` is not supported"),
		("concat-abc", "fn f(x,y) { x + x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Cannot apply `+` to `std::bytes::Bytes` and `std::bytes::Bytes`"),
		("host-abc", "fn f(x,y) { \"abc\".contains(x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected type `std::string::String` but found `std::bytes::Bytes`"),
		("obj-abc", "fn f(x,y) { { let o = #{a: x}; o.a.push(1); o } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 1]/8", "[97, 98, 100]/3", 0, "{\"a\": b\"abc\\x01\"}"),
		("closure-abc", "fn f(x,y) { { let f = || x.len(); f() } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "3"),
		("type_of-abc", "fn f(x,y) { std::any::type_name_of_val(x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "\"::std::bytes::Bytes\""),
		("range_rev-abc", "fn f(x,y) { x[2..1] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Panicked: missing bytes slice"),
		("range_inc-abc", "fn f(x,y) { x[0..=1] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"ab\""),
		("range_to-abc", "fn f(x,y) { x[..2] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"ab\""),
		("range_full-abc", "fn f(x,y) { x[..] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"abc\""),
		("range_full-empty", "fn f(x,y) { x[..] } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 0, "b\"\""),
		("range_full-one", "fn f(x,y) { x[..] } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 0, "b\"a\""),
		("range_full-high", "fn f(x,y) { x[..] } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "b\"\\xff\\x00\\x80\""),
		("range_neg-abc", "fn f(x,y) { x[-1..2] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Failed to convert value `-1` to integer `usize`"),
		("get_neg-abc", "fn f(x,y) { x[-1] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Failed to convert value `-1` to integer `usize`"),
		("get_str-abc", "fn f(x,y) { x[\"a\"] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::string::String`"),
		("get_float-abc", "fn f(x,y) { x[1.0] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::f64`"),
		("set_neg-abc", "fn f(x,y) { { x[-1] = 1; x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 15, "Failed to convert value `-1` to integer `usize`"),
		("set_oob-abc", "fn f(x,y) { { x[9] = 1; x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 15, "Index out of bounds, the length is `3` but the index is `9`"),
		("set_range-abc", "fn f(x,y) { { x[0..1] = 1; x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 15, "Expected number type, but found `std::ops::Range`"),
		("set_str-abc", "fn f(x,y) { { x[0] = \"a\"; x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 15, "Expected number type, but found `std::string::String`"),
		("compound-abc", "fn f(x,y) { { x[0] += 1; x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[98, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"bbc\""),
		("compound-empty", "fn f(x,y) { { x[0] += 1; x } } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 15, "Panicked: missing bytes slice"),
		("compound-one", "fn f(x,y) { { x[0] += 1; x } } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[98]/1", "[97]/1", 0, "b\"b\""),
		("compound-high", "fn f(x,y) { { x[0] += 1; x } } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 15, "Failed to convert value `256` to integer `u8`"),
		("compound_over-abc", "fn f(x,y) { { x[0] += 200; x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 15, "Failed to convert value `297` to integer `u8`"),
		("push_self-abc", "fn f(x,y) { { x.push(x); x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 15, "Expected number type, but found `std::bytes::Bytes`"),
		("push_neg-abc", "fn f(x,y) { { x.push(-1); x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 15, "Failed to convert value `-1` to integer `u8`"),
		("push_char-abc", "fn f(x,y) { { x.push('a'); x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 15, "Expected number type, but found `std::char`"),
		("push_u8-abc", "fn f(x,y) { { x.push(7u8); x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 7]/8", "[97, 98, 100]/3", 0, "b\"abc\\x07\""),
		("share_range-abc", "fn f(x,y) { { let y = x[0..2]; y.push(1); (x, y) } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "(b\"abc\", b\"ab\\x01\")"),
		("share_clone-abc", "fn f(x,y) { { let y = x.clone(); y.push(1); (x, y) } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "(b\"abc\", b\"abc\\x01\")"),
		("alias-abc", "fn f(x,y) { { let y = x; y.push(1); x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 1]/8", "[97, 98, 100]/3", 0, "b\"abc\\x01\""),
		("vec_clone_share-abc", "fn f(x,y) { { let v = [x]; let w = v.clone(); w[0].push(1); v } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 1]/8", "[97, 98, 100]/3", 0, "[b\"abc\\x01\"]"),
		("some_clone-abc", "fn f(x,y) { { let v = Some(x); let w = v.clone(); w?.push(1); v } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "Some(b\"abc\")"),
		("ne-abc", "fn f(x,y) { x != y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "true"),
		("nested_eq-abc", "fn f(x,y) { [x] == [y] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "false"),
		("tuple_lt-abc", "fn f(x,y) { (x, 1) < (y, 0) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "true"),
		("obj_eq-abc", "fn f(x,y) { #{a: x} == #{a: y} } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "false"),
		("cmp_bad-abc", "fn f(x,y) { x.cmp(\"a\") } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected type `std::bytes::Bytes` but found `std::string::String`"),
		("str_cmp-abc", "fn f(x,y) { \"a\".cmp(x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected type `std::string::String` but found `std::bytes::Bytes`"),
		("str_eq-abc", "fn f(x,y) { \"abc\" == x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected type `std::string::String` but found `std::bytes::Bytes`"),
		("int_eq-abc", "fn f(x,y) { 1 == x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Cannot apply `==` to `i64` and `std::bytes::Bytes`"),
		("sort_mixed-abc", "fn f(x,y) { { let v = [y, \"a\"]; v.sort(); v } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 33, "Expected type `std::bytes::Bytes` but found `std::string::String`"),
		("high-abc", "fn f(x,y) { x < y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "true"),
		("prefix-abc", "fn f(x,y) { x > y } pub fn main(x,y) { f(x,y) }", b"abc", b"ab", "[97, 98, 99]/3", "[97, 98]/2", 0, "true"),
		("debug_w-abc", "fn f(x,y) { format!(\"{:>20?}\", x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "\"[97, 98, 99]\""),
		("dbg_t-abc", "fn f(x,y) { format!(\"{:?}\", (x, Some(x))) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "\"([97, 98, 99], Some([97, 98, 99]))\""),
		("moved_get-abc", "fn f(x,y) { { let y = x; drop(y); x[0] } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 35, "Cannot read the value: it has been moved"),
		("moved_set-abc", "fn f(x,y) { { let y = x; drop(y); x[-1] = 256; x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 35, "Cannot write the value: it has been moved"),
		("moved_eq-abc", "fn f(x,y) { { let y = x; drop(y); x == x } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 35, "Cannot read the value: it has been moved"),
		("moved_clone-abc", "fn f(x,y) { { let y = x; drop(y); x.clone() } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 35, "Cannot read the value: it has been moved"),
		("moved_cmp-abc", "fn f(x,y) { { let y = x; drop(y); x.cmp(x) } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 35, "Cannot read the value: it has been moved"),
		("moved_push-abc", "fn f(x,y) { { let y = x; drop(y); x.push(300) } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 35, "Cannot write the value: it has been moved"),
		("tup0-abc", "fn f(x,y) { x.0 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "The tuple index get 0 operation is not supported on `std::bytes::Bytes`"),
		("call-abc", "fn f(x,y) { x(1) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Type `std::bytes::Bytes` cannot be called since it's not a function"),
		("neg-abc", "fn f(x,y) { -x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Cannot apply `-` to `std::bytes::Bytes`"),
		("if-abc", "fn f(x,y) { { if x { 1 } else { 2 } } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 18, "Expected type `std::bool` but found `std::bytes::Bytes`"),
		("cast-abc", "fn f(x,y) { x as i64 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Type `std::bytes::Bytes` cannot be converted with `as`, which only converts between `i64`, `u64` and `f64`"),
		("destr-abc", "fn f(x,y) { { let [a, ..] = x; a } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 19, "Panicked: pattern did not match"),
		("q-abc", "fn f(x,y) { x? } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Type `std::bytes::Bytes` is not supported as try operand"),
		("sum-abc", "fn f(x,y) { { let v = [x]; v.iter().map(|y| y.len()).collect::<Vec>() } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "[3]"),
		("is_readable-abc", "fn f(x,y) { is_readable(x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "true"),
		("drop-abc", "fn f(x,y) { { drop(x); 1 } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 0, "1"),
		("globalclone-abc", "fn f(x,y) { std::clone::clone(x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"abc\""),
		("globalclone-empty", "fn f(x,y) { std::clone::clone(x) } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 0, "b\"\""),
		("globalclone-one", "fn f(x,y) { std::clone::clone(x) } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 0, "b\"a\""),
		("globalclone-high", "fn f(x,y) { std::clone::clone(x) } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "b\"\\xff\\x00\\x80\""),
		("getmethod-abc", "fn f(x,y) { x.get(1) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Type `std::bytes::Bytes` has no method named `get`"),
		("miss-abc", "fn f(x,y) { match x { [a,..]=>a,_=>0 } } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "0"),
		("typeid-abc", "fn f(x,y) { std::any::Type::of_val(x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "<::std::any::Type>"),
		("setcopy-abc", "fn f(x,y) { x[0]=x[1];x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[98, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"bbc\""),
		("range_end-abc", "fn f(x,y) { x[..=1] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"ab\""),
		("bad_range-abc", "fn f(x,y) { x[0..=999] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Panicked: missing bytes slice"),
		("range_write-abc", "fn f(x,y) { x[0..]+=1 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Cannot apply `+=` to `std::bytes::Bytes` and `i64`"),
		("bool_key-abc", "fn f(x,y) { x[true] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bool`"),
		("val_key-abc", "fn f(x,y) { x[y] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bytes::Bytes`"),
		("val_rhs-abc", "fn f(x,y) { x[0]=y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bytes::Bytes`"),
		("revkey-abc", "fn f(x,y) { [1][x] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bytes::Bytes`"),
		("int_rhs-abc", "fn f(x,y) { 3 + x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Cannot apply `+` to `i64` and `std::bytes::Bytes`"),
		("bool_rhs-abc", "fn f(x,y) { false == x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Cannot apply `==` to `bool` and `std::bytes::Bytes`"),
		("movcmp_rhs-abc", "fn f(x,y) { let z=y;drop(z);x.cmp(y) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "Cannot read the value: it has been moved", 29, "Cannot read the value: it has been moved"),
		("movdisp-abc", "fn f(x,y) { let z=x;drop(z);format!(\"{}\",x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 42, "`std::bytes::Bytes` cannot be formatted with `{}`"),
		("movdbg-abc", "fn f(x,y) { let z=x;drop(z);format!(\"{:?}\",x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 44, "Cannot read the value: it has been moved"),
		("alias_cmp-abc", "fn f(x,y) { x.cmp(x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "Equal"),
		("alias_sort-abc", "fn f(x,y) { let v=[x,x];v.sort();v } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "[b\"abc\", b\"abc\"]"),
		("sortby-abc", "fn f(x,y) { let v=[y,x];v.sort_by(|a,b|a.cmp(b));v } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "[b\"abc\", b\"abd\"]"),
		("sortby-empty", "fn f(x,y) { let v=[y,x];v.sort_by(|a,b|a.cmp(b));v } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 0, "[b\"\", b\"a\"]"),
		("sortby-one", "fn f(x,y) { let v=[y,x];v.sort_by(|a,b|a.cmp(b));v } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 0, "[b\"a\", b\"a\"]"),
		("sortby-high", "fn f(x,y) { let v=[y,x];v.sort_by(|a,b|a.cmp(b));v } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "[b\"\\x80\", b\"\\xff\\x00\\x80\"]"),
		("sorttree-abc", "fn f(x,y) { let v=[(x,1),(y,0)]; v.sort();v } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "[(b\"abc\", 1), (b\"abd\", 0)]"),
		("sort_bad-abc", "fn f(x,y) { let v=[y,x,1];v.sort();v } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 27, "Expected type `std::bytes::Bytes` but found `std::i64`"),
		("cloneok-abc", "fn f(x,y) { let a=Ok(x);let b=a.clone();b.unwrap().push(2);a } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "Ok(b\"abc\")"),
		("cloneerr-abc", "fn f(x,y) { let a=Err(x);let b=a.clone();b.unwrap_err().push(2);a } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 42, "Type `std::result::Result` has no method named `unwrap_err`"),
		("clonepair-abc", "fn f(x,y) { let a=(x,x);let b=a.clone();b.0.push(2);(a,b) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "((b\"abc\", b\"abc\"), (b\"abc\\x02\", b\"abc\"))"),
		("clonepair-empty", "fn f(x,y) { let a=(x,x);let b=a.clone();b.0.push(2);(a,b) } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 0, "((b\"\", b\"\"), (b\"\\x02\", b\"\"))"),
		("clonepair-one", "fn f(x,y) { let a=(x,x);let b=a.clone();b.0.push(2);(a,b) } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 0, "((b\"a\", b\"a\"), (b\"a\\x02\", b\"a\"))"),
		("clonepair-high", "fn f(x,y) { let a=(x,x);let b=a.clone();b.0.push(2);(a,b) } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "((b\"\\xff\\x00\\x80\", b\"\\xff\\x00\\x80\"), (b\"\\xff\\x00\\x80\\x02\", b\"\\xff\\x00\\x80\"))"),
		("objshare-abc", "fn f(x,y) { let v=#{a:x};let w=v.clone();w.a.push(3);v } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 3]/8", "[97, 98, 100]/3", 0, "{\"a\": b\"abc\\x03\"}"),
		("capture-abc", "fn f(x,y) { let a=x;let f=|| a.push(1);f();x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 1]/8", "[97, 98, 100]/3", 0, "b\"abc\\x01\""),
		("dbg-abc", "fn f(x,y) { dbg!(x);x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"abc\""),
		("orderpush-abc", "fn f(x,y) { let a=x;x.push({x=y;33});(a,x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 33]/8", "[97, 98, 100]/3", 0, "(b\"abc!\", b\"abd\")"),
		("orderread-abc", "fn f(x,y) { let a=x;(x)[{x=y;2}] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "100"),
		("orderwrite-abc", "fn f(x,y) { let a=x;x[0]={x=y;90};(x,a) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[90, 98, 100]/3", 0, "(b\"Zbd\", b\"abc\")"),
		("ordercomp-abc", "fn f(x,y) { let a=x;x[0]+={x=y;1};(x,a) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[98, 98, 100]/3", 0, "(b\"bbd\", b\"abc\")"),
		("keyeffect-abc", "fn f(x,y) { x[{x.push(77);3}] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 77]/8", "[97, 98, 100]/3", 0, "77"),
		("rhsfail-abc", "fn f(x,y) { x[9]={x.push(11);300} } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 11]/8", "[97, 98, 100]/3", 13, "Failed to convert value `300` to integer `u8`"),
		("rhsfail_comp-abc", "fn f(x,y) { x[9]+={x.push(11);300} } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 11]/8", "[97, 98, 100]/3", 13, "Panicked: missing bytes slice"),
		("clone_nested-abc", "fn f(x,y) { (Some(x),Ok(y),[x],#{k:y}).clone() } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "(Some(b\"abc\"), Ok(b\"abd\"), [b\"abc\"], {\"k\": b\"abd\"})"),
		("debug_tree-abc", "fn f(x,y) { format!(\"{:?}\",(Some(x),Err(y),[x],#{k:y})) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "\"(Some([97, 98, 99]), Err([97, 98, 100]), [[97, 98, 99]], {\\\"k\\\": [97, 98, 100]})\""),
		("iterbytes-abc", "fn f(x,y) { let a=0;for b in [x,y]{a+=b.len();}a } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "6"),
		("range_nested-abc", "fn f(x,y) { (x..y).clone() } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Type `std::ops::Range` has no method named `clone`"),
		("cmp_nested-abc", "fn f(x,y) { (x,1).cmp((y,2)) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "Less"),
		("vectorne-abc", "fn f(x,y) { [97]!=x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Missing protocol function `INTO_ITER` for `std::bytes::Bytes`"),
		("samenested-abc", "fn f(x,y) { [x]==[x] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "true"),
		("neg_key_moved-abc", "fn f(x,y) { let a=x;drop(a);x[-1] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 29, "Failed to convert value `-1` to integer `usize`"),
		("bool_key_moved-abc", "fn f(x,y) { let a=x;drop(a);x[true] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 29, "Expected number type, but found `std::bool`"),
		("str_key_moved-abc", "fn f(x,y) { let a=x;drop(a);x[\"a\"] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 29, "Cannot read the value: it has been moved"),
		("movrange-abc", "fn f(x,y) { let z=x;drop(z);x[..] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 29, "Cannot read the value: it has been moved"),
		("movlen-abc", "fn f(x,y) { let z=x;drop(z);x.len() } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 29, "Cannot read the value: it has been moved"),
		("movcompound-abc", "fn f(x,y) { let z=x;drop(z);x[-1]+=256 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 29, "Failed to convert value `-1` to integer `usize`"),
		("set_high-abc", "fn f(x,y) { x[9]=300 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Failed to convert value `300` to integer `u8`"),
		("comp_high-abc", "fn f(x,y) { x[9]+=300 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Panicked: missing bytes slice"),
		("local_nested-abc", "fn f(x,y) { let a=(x,y);a.0[0]=a.1[0];a } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "(b\"abc\", b\"abd\")"),
		("alias_write-abc", "fn f(x,y) { let a=x;a[0]=120;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[120, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"xbc\""),
		("aliaslen-abc", "fn f(x,y) { let a=x;a.push(7);x.len() } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 7]/8", "[97, 98, 100]/3", 0, "4"),
		("aliaslen-empty", "fn f(x,y) { let a=x;a.push(7);x.len() } pub fn main(x,y) { f(x,y) }", b"", b"a", "[7]/8", "[97]/1", 0, "1"),
		("aliaslen-one", "fn f(x,y) { let a=x;a.push(7);x.len() } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97, 7]/8", "[97]/1", 0, "2"),
		("aliaslen-high", "fn f(x,y) { let a=x;a.push(7);x.len() } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128, 7]/8", "[128]/1", 0, "4"),
		("aliasget-abc", "fn f(x,y) { let a=x;a[0]=44;x[0] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[44, 98, 99]/3", "[97, 98, 100]/3", 0, "44"),
		("aliasget-empty", "fn f(x,y) { let a=x;a[0]=44;x[0] } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 21, "Index out of bounds, the length is `0` but the index is `0`"),
		("aliasget-one", "fn f(x,y) { let a=x;a[0]=44;x[0] } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[44]/1", "[97]/1", 0, "44"),
		("aliasget-high", "fn f(x,y) { let a=x;a[0]=44;x[0] } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[44, 0, 128]/3", "[128]/1", 0, "44"),
		("aliasrange-abc", "fn f(x,y) { let a=x;let b=a[..];a.push(7);b } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 7]/8", "[97, 98, 100]/3", 0, "b\"abc\""),
		("aliasrange-empty", "fn f(x,y) { let a=x;let b=a[..];a.push(7);b } pub fn main(x,y) { f(x,y) }", b"", b"a", "[7]/8", "[97]/1", 0, "b\"\""),
		("aliasrange-one", "fn f(x,y) { let a=x;let b=a[..];a.push(7);b } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97, 7]/8", "[97]/1", 0, "b\"a\""),
		("aliasrange-high", "fn f(x,y) { let a=x;let b=a[..];a.push(7);b } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128, 7]/8", "[128]/1", 0, "b\"\\xff\\x00\\x80\""),
		("aliasdebug-abc", "fn f(x,y) { let a=x;a.push(7);format!(\"{:?}\",x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 7]/8", "[97, 98, 100]/3", 0, "\"[97, 98, 99, 7]\""),
		("aliasdebug-empty", "fn f(x,y) { let a=x;a.push(7);format!(\"{:?}\",x) } pub fn main(x,y) { f(x,y) }", b"", b"a", "[7]/8", "[97]/1", 0, "\"[7]\""),
		("aliasdebug-one", "fn f(x,y) { let a=x;a.push(7);format!(\"{:?}\",x) } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97, 7]/8", "[97]/1", 0, "\"[97, 7]\""),
		("aliasdebug-high", "fn f(x,y) { let a=x;a.push(7);format!(\"{:?}\",x) } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128, 7]/8", "[128]/1", 0, "\"[255, 0, 128, 7]\""),
		("nativeprobe-abc", "fn f(x,y) { let i=0;let n=0;while i<4096 {n+=x[0];i+=1;}n } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "397312"),
		("ord0-abc", "fn f(x,y) { x == y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "false"),
		("ord1-abc", "fn f(x,y) { x != y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "true"),
		("ord2-abc", "fn f(x,y) { x < y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "true"),
		("ord2-empty", "fn f(x,y) { x < y } pub fn main(x,y) { f(x,y) }", b"", b"a", "[]/0", "[97]/1", 0, "true"),
		("ord2-one", "fn f(x,y) { x < y } pub fn main(x,y) { f(x,y) }", b"a", b"a", "[97]/1", "[97]/1", 0, "false"),
		("ord2-high", "fn f(x,y) { x < y } pub fn main(x,y) { f(x,y) }", b"\xff\x00\x80", b"\x80", "[255, 0, 128]/3", "[128]/1", 0, "false"),
		("ord3-abc", "fn f(x,y) { x <= y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "true"),
		("ord4-abc", "fn f(x,y) { x > y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "false"),
		("ord5-abc", "fn f(x,y) { x >= y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "false"),
		("compound0-abc", "fn f(x,y) { x[0] += 1;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[98, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"bbc\""),
		("compound1-abc", "fn f(x,y) { x[0] -= 1;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[96, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"`bc\""),
		("compound2-abc", "fn f(x,y) { x[0] *= 1;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"abc\""),
		("compound3-abc", "fn f(x,y) { x[0] /= 1;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"abc\""),
		("compound4-abc", "fn f(x,y) { x[0] %= 1;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[0, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"\\x00bc\""),
		("compound5-abc", "fn f(x,y) { x[0] &= 1;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[1, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"\\x01bc\""),
		("compound6-abc", "fn f(x,y) { x[0] |= 1;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"abc\""),
		("compound7-abc", "fn f(x,y) { x[0] ^= 1;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[96, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"`bc\""),
		("compound8-abc", "fn f(x,y) { x[0] <<= 1;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[194, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"\\xc2bc\""),
		("compound9-abc", "fn f(x,y) { x[0] >>= 1;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[48, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"0bc\""),
		("keyval171-abc", "fn f(x,y) { x[0]=300 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Failed to convert value `300` to integer `u8`"),
		("keyval172-abc", "fn f(x,y) { x[0]=y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bytes::Bytes`"),
		("keyval173-abc", "fn f(x,y) { x[-1]=300 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Failed to convert value `-1` to integer `usize`"),
		("keyval174-abc", "fn f(x,y) { x[-1]=y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Failed to convert value `-1` to integer `usize`"),
		("keyval175-abc", "fn f(x,y) { x[true]=300 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bool`"),
		("keyval176-abc", "fn f(x,y) { x[true]=y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bool`"),
		("keyval177-abc", "fn f(x,y) { x[1.0]=300 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::f64`"),
		("keyval178-abc", "fn f(x,y) { x[1.0]=y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::f64`"),
		("keyval179-abc", "fn f(x,y) { x[\"k\"]=300 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::string::String`"),
		("keyval180-abc", "fn f(x,y) { x[\"k\"]=y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::string::String`"),
		("keyval181-abc", "fn f(x,y) { x[y]=300 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bytes::Bytes`"),
		("keyval182-abc", "fn f(x,y) { x[y]=y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bytes::Bytes`"),
		("keyval183-abc", "fn f(x,y) { x[0..1]=300 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::ops::Range`"),
		("keyval184-abc", "fn f(x,y) { x[0..1]=y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::ops::Range`"),
		("bare_key-abc", "fn f(x,y) { x[{x=y;2}] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "100"),
		("late_key-abc", "fn f(x,y) { let a=0;x[a]={a=1;32};x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 32, 99]/3", "[97, 98, 100]/3", 0, "b\"a c\""),
		("prefixeq-abc", "fn f(x,y) { x==y } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "false"),
		("aliasgetm-abc", "fn f(x,y) { let a=x;drop(a);x[0] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 29, "Cannot read the value: it has been moved"),
		("aliassortm-abc", "fn f(x,y) { let a=x;drop(a);let v=[x,y];v.sort();v } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 41, "Cannot read the value: it has been moved"),
		("aliasrangefail-abc", "fn f(x,y) { let a=x;drop(a);x[..0] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 29, "Cannot read the value: it has been moved"),
		("aliasclonefail-abc", "fn f(x,y) { let a=x;drop(a);(y,x).clone() } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 29, "Cannot read the value: it has been moved"),
		("early-abc", "fn f(x,y) { let z=0; let a=x; (x)[{z+=1;x=y;2}]+=1;(a,x,z) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 101]/3", 0, "(b\"abc\", b\"abe\", 1)"),
		("getatend-abc", "fn f(x,y) { x[3..3] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"\""),
		("emptyinc-abc", "fn f(x,y) { x[1..=0] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"\""),
		("nonnumbound-abc", "fn f(x,y) { x[true..] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bool`"),
		("getinclmax-abc", "fn f(x,y) { x[..=18446744073709551615u64] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Panicked: missing bytes slice"),
		("samekey-abc", "fn f(x,y) { x[x] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bytes::Bytes`"),
		("selfwrite-abc", "fn f(x,y) { x[0]=x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Expected number type, but found `std::bytes::Bytes`"),
		("keyread-abc", "fn f(x,y) { let v=#{};v[x] } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 23, "The index get operation `std::object::Object[std::bytes::Bytes]` is not supported"),
		("getmissing-abc", "fn f(x,y) { x.get(0) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 13, "Type `std::bytes::Bytes` has no method named `get`"),
		("readsame-abc", "fn f(x,y) { let a=x;a[0]=x[1];a } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[98, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"bbc\""),
		("getpair-abc", "fn f(x,y) { (x[0],x.len()) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "(97, 3)"),
		("writekey-abc", "fn f(x,y) { x[{x.push(33);3}]=99;x } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 99]/8", "[97, 98, 100]/3", 0, "b\"abcc\""),
		("selfnested-abc", "fn f(x,y) { let a=x;(a,x).clone() } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "(b\"abc\", b\"abc\")"),
		("eqmovwrong-abc", "fn f(x,y) { let a=x;drop(a);x==12 } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "Cannot read the value: it has been moved", "[97, 98, 100]/3", 29, "Cannot read the value: it has been moved"),
		("latepush-abc", "fn f(x,y) { let a=x;(x).push({x=y;33});(a,x) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 33]/8", "[97, 98, 100]/3", 0, "(b\"abc!\", b\"abd\")"),
		("capture2-abc", "fn f(x,y) { let a=x;let g=||a[1];x=y;g() } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "98"),
		("debug_obj-abc", "fn f(x,y) { format!(\"{:?}\",#{k:x}) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "\"{\\\"k\\\": [97, 98, 99]}\""),
		("debug_res-abc", "fn f(x,y) { format!(\"{:?}\",Ok(x)) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "\"Ok([97, 98, 99])\""),
		("mixed_sort-abc", "fn f(x,y) { let v=[\"a\",x];v.sort();v } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 27, "Expected type `std::string::String` but found `std::bytes::Bytes`"),
		("nested_cmp-abc", "fn f(x,y) { [Some(x)].cmp([Some(y)]) } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "Less"),
		("nativevec-abc", "fn f(x,y) { let n=0;let i=0;while i<4096 {n+=x.len();i+=1;}n } pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "12288"),
		("gen-abc", "fn g(x){yield x;yield x;} fn f(x,y){let a=0;for z in g(x){a+=z.len();}a} pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "6"),
		("async-abc", "async fn f(x,y){x} pub async fn main(x,y) { f(x,y).await }", b"abc", b"abd", "[97, 98, 99]/3", "[97, 98, 100]/3", 0, "b\"abc\""),
		("asyncop-abc", "async fn echo(x){x} async fn f(x,y){let z=echo(x).await;z.push(66);z} pub async fn main(x,y) { f(x,y).await }", b"abc", b"abd", "[97, 98, 99, 66]/8", "[97, 98, 100]/3", 0, "b\"abcB\""),
		("nominal-abc", "struct S{v} fn f(x,y){let s=S{v:x};s.v.push(100);s.v} pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 100]/8", "[97, 98, 100]/3", 0, "b\"abcd\""),
		("tuple_struct-abc", "struct T(a); fn f(x,y){let s=T(x);s.0.push(100);s.0} pub fn main(x,y) { f(x,y) }", b"abc", b"abd", "[97, 98, 99, 100]/8", "[97, 98, 100]/3", 0, "b\"abcd\""),
	];
	for &(name, source, left, right, after_left, after_right, column, expected) in CASES {
		let mut sources = Sources::new();
		sources.insert(Source::memory(source).unwrap()).unwrap();
		let program = frontend::compile_file(&mut sources, &context, &mut Diagnostics::new(), 1)
			.unwrap()
			.0;
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		let helper = program.function(Hash::type_hash(["f"])).unwrap();
		let body = program.code.function(helper).unwrap();
		use crate::execution::code::Op;
		let operation = name.split_once('-').unwrap().0;
		assert!(
			(0..body.instructions().len()).any(|pc| {
				let op = body.operation(pc).unwrap();
				match operation {
					"get" | "range" => matches!(op, Op::Get { .. }),
					"push" => matches!(op, Op::Push { .. }),
					"len" => matches!(op, Op::Len { .. }),
					"set" => matches!(op, Op::Set { .. }),
					"eq" => matches!(op, Op::Binary { .. }),
					"clone" | "globalclone" => matches!(op, Op::Clone { .. }),
					"debug" => matches!(op, Op::Template { .. }),
					"cmp" | "sort" => matches!(op, Op::Call { .. }),
					_ => true,
				}
			}),
			"{name}"
		);
		for sliced in [true, false] {
			// File async entries require the resumable driver.
			if !sliced && source.contains("pub async") {
				continue;
			}
			let mut store = Store::new(Limits::default()).unwrap();
			let x = prepared_bytes(&mut store, left);
			let y = prepared_bytes(&mut store, right);
			let mut executor = Executor::new().unwrap();
			executor.test_output = Some(std::vec::Vec::new());
			executor
				.set_host_runtime(Some(context.execution_runtime().unwrap()))
				.unwrap();
			let args = [&x, &y];
			let entry = executor.prepare(&program, &mut store, main, &args).unwrap();
			let result = if sliced {
				let mut invocation = entry.start_sliced(500000).unwrap();
				if name.starts_with("async") || name == "gen-abc" {
					assert!(matches!(
						invocation.resume(NonZeroUsize::MIN),
						SliceOutcome::Limited
					));
				}
				loop {
					match invocation.resume(NonZeroUsize::MIN) {
						SliceOutcome::Limited => continue,
						SliceOutcome::Failed(e) => break Err(e),
						SliceOutcome::Complete(root) => break Ok(root),
					}
				}
			} else {
				entry.invoke(500000)
			};
			let (actual_column, actual) = match result {
				Err(failure) => {
					assert!(failure.cleanup_error.is_none());
					(
						failure.error.location.unwrap().start + 1,
						std::format!("{}", failure.message(&program)),
					)
				}
				Ok(root) => {
					let value = store.import(&root).unwrap();
					let result = observed_byte_result(&store, value);
					store.root_release(root).unwrap();
					(0, result)
				}
			};
			assert_eq!(
				(actual_column, actual.as_str()),
				(column, expected),
				"{name} sliced={sliced} {source}"
			);
			let side = if name == "dbg-abc" {
				"[97, 98, 99]\n"
			} else {
				""
			};
			assert_eq!(
				executor.test_output.as_deref(),
				Some(side.as_bytes()),
				"{name}"
			);
			for (root, state) in [(x, after_left), (y, after_right)] {
				let observed = match store.local_bytes(store.import(&root).unwrap()) {
					Ok(bytes) => std::format!("{:?}/{}", bytes.as_slice(), bytes.capacity()),
					Err(e) => {
						assert_eq!(e.kind, ErrorKind::AccessConflict);
						std::format!("{}", e.message(&program))
					}
				};
				assert_eq!(observed, state, "{name}");
				store.root_release(root).unwrap();
			}
			assert_eq!(
				(store.live_entries(), store.payload_bytes()),
				(0, 0),
				"{name}"
			);
		}
	}
}

#[test]
fn ordinary_byte_storage_checks_room_before_allocating() {
	use rune_alloc::limit;
	for (operation, extra) in [
		("push", 5),
		("clone", 3),
		("range", 2),
		("debug", 12),
		("sort", 88 + 4 * size_of::<usize>()),
	] {
		let mut store = Store::new(Limits::default()).unwrap();
		let root = prepared_bytes(&mut store, b"abc");
		let value = store.import(&root).unwrap();
		let other = match operation {
			"range" => store.range(1, 3).unwrap(),
			"sort" => store.list(Type::Vec, &[value, value]).unwrap(),
			_ => Value::Unit,
		};
		let initial = (store.live_entries(), store.payload_bytes());
		let address = store.local_bytes(value).unwrap().as_ptr();
		let perform = |s: &mut Store| match operation {
			"push" => s
				.push_byte_or_type_error(value, Value::I64(100))
				.map(|()| Value::Unit),
			"range" => s.dynamic_get(value, other),
			"debug" => s
				.format_template_parts(
					core::iter::once(Ok((value, true))),
					&FormatLimits::default(),
				)
				.map(|text| {
					assert_eq!(text.as_str(), "[97, 98, 99]");
					Value::Unit
				}),
			"sort" => s.sort_begin(other),
			_ => s.clone_value(value),
		};
		store.limits.bytes = initial.1 + extra - 1;
		// A reserve before rejection would report Allocation under this budget.
		let e = limit::with(0, || perform(&mut store)).call().unwrap_err();
		assert_eq!(e.kind, ErrorKind::StoreCapacity, "{operation}");
		let bytes = store.local_bytes(value).unwrap();
		assert_eq!(
			(bytes.as_slice(), bytes.capacity(), bytes.as_ptr()),
			(b"abc".as_slice(), 3, address)
		);
		assert_eq!((store.live_entries(), store.payload_bytes()), initial);
		store.limits.bytes += 1;
		let result = perform(&mut store).unwrap();
		if operation != "debug" {
			assert_eq!(store.payload_bytes(), initial.1 + extra);
		}
		if operation == "range" || operation == "clone" {
			let copy = store.local_bytes(result).unwrap();
			assert_eq!(copy.as_slice(), &b"abc"[3 - extra..]);
			assert_eq!(copy.capacity(), extra);
			assert_ne!(copy.as_ptr(), address);
		}
		store.release(result).unwrap();
		store.release(other).unwrap();
		assert_eq!(
			store.payload_bytes(),
			if operation == "push" { 8 } else { 3 }
		);
		store.root_release(root).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[test]
fn ordinary_byte_clone_rolls_back_children_and_copies_err_payload() {
	let mut s = Store::new(Limits::default()).unwrap();
	let x = prepared_bytes(&mut s, b"abc");
	let y = prepared_bytes(&mut s, b"abd");
	let a = s.import(&x).unwrap();
	let b = s.import(&y).unwrap();
	let err = s.variant(Type::Result, false, Some(a)).unwrap();
	let copy = s.clone_value(err).unwrap();
	let (Type::Result, false, Some(child)) = s.variant_parts(copy).unwrap() else {
		panic!("lost Err child")
	};
	assert_ne!(child, a);
	s.push_byte_or_type_error(child, Value::U64(1)).unwrap();
	assert_eq!(s.local_bytes(a).unwrap().as_slice(), b"abc");
	s.release(copy).unwrap();
	s.release(err).unwrap();
	let pair = s.list(Type::Tuple, &[a, b]).unwrap();
	let initial = (s.live_entries(), s.payload_bytes());
	// One traversal frame, two scratch children, the two copied leaves,
	// and the final pair. Only the leaves and pair survive the walk.
	let extra = super::super::cloning::frame_size_for_test() + 4 * size_of::<Value>() + 6;
	// At the first leaf there is room for the traversal scratch but not
	// its byte payload. At the final pair the leaves must roll back.
	s.limits.bytes =
		initial.1 + super::super::cloning::frame_size_for_test() + 2 * size_of::<Value>() + 2;
	let start = BYTE_COPIES.get();
	assert_eq!(
		s.clone_value(pair).unwrap_err().kind,
		ErrorKind::StoreCapacity
	);
	assert_eq!(BYTE_COPIES.get(), start);
	assert_eq!((s.live_entries(), s.payload_bytes()), initial);
	s.limits.bytes = initial.1 + extra - 1;
	assert_eq!(
		s.clone_value(pair).unwrap_err().kind,
		ErrorKind::StoreCapacity
	);
	assert_eq!((s.live_entries(), s.payload_bytes()), initial);
	assert_eq!(BYTE_COPIES.get(), start + 2);
	assert_eq!(s.local_bytes(a).unwrap().as_slice(), b"abc");
	assert_eq!(s.local_bytes(b).unwrap().as_slice(), b"abd");
	s.limits.bytes += 1;
	let copy = s.clone_value(pair).unwrap();
	assert_eq!(s.payload_bytes(), initial.1 + 2 * size_of::<Value>() + 6);
	s.release(copy).unwrap();
	s.root_invalidate(&y).unwrap();
	let moved = (s.live_entries(), s.payload_bytes());
	assert_eq!(
		s.clone_value(pair).unwrap_err().kind,
		ErrorKind::AccessConflict
	);
	assert_eq!((s.live_entries(), s.payload_bytes()), moved);
	s.release(pair).unwrap();
	s.root_release(x).unwrap();
	s.root_release(y).unwrap();
	assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
}

#[test]
fn ordinary_byte_scalar_access_does_not_allocate() {
	use rune_alloc::limit;
	let mut s = Store::new(Limits::default()).unwrap();
	let words = std::vec![0x80808080;16384];
	let bytes = s.materialize_literal_bytes(&words, 65536).unwrap();
	let other = s.clone_value(bytes).unwrap();
	let pointer = s.local_bytes(bytes).unwrap().as_ptr();
	let range = s.range(65534, 65536).unwrap();
	s.limits.bytes = s.payload_bytes() + 2;
	limit::with(0, || {
		for at in 0..4000 {
			let key = Value::I64(at * 13);
			assert_eq!(s.iterator_method_len(bytes).unwrap(), 65536);
			assert_eq!(s.dynamic_get(bytes, key).unwrap(), Value::U64(128));
			s.dynamic_set(bytes, key, Value::I64(128)).unwrap();
		}
		assert_eq!(
			s.protocol_cmp(bytes, other).unwrap(),
			core::cmp::Ordering::Equal
		);
		for at in [65535, 0] {
			s.dynamic_set(bytes, Value::I64(at), Value::U64(255))
				.unwrap();
			assert_eq!(
				s.protocol_cmp(bytes, other).unwrap(),
				core::cmp::Ordering::Greater
			);
		}
	})
	.call();
	let copy = s.dynamic_get(bytes, range).unwrap();
	assert_eq!(s.local_bytes(copy).unwrap().as_slice(), &[128, 255]);
	assert_eq!(s.local_bytes(bytes).unwrap().as_ptr(), pointer);
	for v in [copy, range, other, bytes] {
		s.release(v).unwrap();
	}
	assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
}

#[test]
fn ordinary_byte_push_doubles_capacity_through_the_driver() {
	let context = Context::with_default_modules().unwrap();
	let program = receiver_program(&context, "pub fn main(x) { x.push(100); x.len() }");
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut s = Store::new(Limits::default()).unwrap();
	let root = prepared_bytes(&mut s, b"");
	let v = s.import(&root).unwrap();
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	for length in 1usize..=4000 {
		let result = executor
			.prepare(&program, &mut s, main, &[&root])
			.unwrap()
			.invoke(100)
			.unwrap();
		assert_eq!(s.import(&result).unwrap(), Value::U64(length as u64));
		s.root_release(result).unwrap();
		let bytes = s.local_bytes(v).unwrap();
		assert_eq!(
			(bytes.len(), bytes.capacity()),
			(length, length.next_power_of_two().max(8))
		);
		assert_eq!(s.payload_bytes(), bytes.capacity());
	}
	assert!(s.local_bytes(v).unwrap().iter().all(|&b| b == 100));
	s.root_release(root).unwrap();
	assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
}

#[test]
fn byte_append_loop_rechecks_the_receiver_before_effects() {
	let context = Context::with_default_modules().unwrap();
	let program = receiver_program(
		&context,
		"fn f(x,n){let i=0;while i<n{x.push(1);i+=1;}i} pub fn main(x,n){f(x,n)}",
	);
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut s = Store::new(Limits::default()).unwrap();
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let vector = s.root_list(Type::Vec, &[&s.root_i64(1)]).unwrap();
	let bytes = prepared_bytes(&mut s, b"abc");
	#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
	use crate::execution::region::cache;
	#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
	{
		cache::clear_for_test();
		cache::enable_for_test(true);
	}
	let run =
		|executor: &mut Executor, s: &mut Store, root: &crate::execution::value::Root, count| {
			let n = s.root_i64(count);
			let result = executor
				.prepare(&program, s, main, &[root, &n])
				.unwrap()
				.invoke(500000)
				.unwrap();
			assert_eq!(s.import(&result).unwrap(), Value::I64(count));
			s.root_release(result).unwrap();
		};
	run(&mut executor, &mut s, &vector, 4096);
	assert_eq!(s.root_len(&vector).unwrap(), 4097);
	#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
	let prior = cache::regions_for_test(program.code.id()).unwrap();
	run(&mut executor, &mut s, &bytes, 1);
	assert_eq!(
		s.local_bytes(s.import(&bytes).unwrap()).unwrap().as_slice(),
		b"abc\x01"
	);
	#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
	{
		let later = cache::regions_for_test(program.code.id()).unwrap();
		cache::clear_for_test();
		cache::enable_for_test(false);
		assert!(
			prior.iter().zip(&later).any(|(a, b)| a.entries > 0
				&& a.entries == b.entries
				&& b.refused_tag + b.refused_store > a.refused_tag + a.refused_store),
			"{prior:?} {later:?}"
		);
	}
	s.root_release(vector).unwrap();
	s.root_release(bytes).unwrap();
	assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
}

#[test]
fn byte_sort_failure_preserves_the_input_multiset() {
	let context = Context::with_default_modules().unwrap();
	let program = receiver_program(&context, "pub fn main(v){v.sort()}");
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	for sliced in [true, false] {
		let mut store = Store::new(Limits::default()).unwrap();
		let x = prepared_bytes(&mut store, b"abc");
		let y = prepared_bytes(&mut store, b"abd");
		let one = store.root_i64(1);
		let vector = store.root_list(Type::Vec, &[&y, &x, &one]).unwrap();
		let initial = (store.live_entries(), store.payload_bytes());
		let mut executor = Executor::new().unwrap();
		executor
			.set_host_runtime(Some(context.execution_runtime().unwrap()))
			.unwrap();
		let args = [&vector];
		let entry = executor.prepare(&program, &mut store, main, &args).unwrap();
		let failure = if sliced {
			let mut task = entry.start_sliced(5000).unwrap();
			loop {
				match task.resume(NonZeroUsize::MIN) {
					SliceOutcome::Limited => continue,
					SliceOutcome::Complete(_) => panic!("mixed sort"),
					SliceOutcome::Failed(e) => break e,
				}
			}
		} else {
			entry.invoke(5000).err().unwrap()
		};
		assert_eq!(
			std::format!("{}", failure.message(&program)),
			"Expected type `std::bytes::Bytes` but found `std::i64`"
		);
		assert!(failure.cleanup_error.is_none());
		assert_eq!((store.live_entries(), store.payload_bytes()), initial);
		let mut expected = [&x, &y, &one].map(|r| Some(store.import(r).unwrap()));
		for i in 0..3 {
			let child = store.root_get(&vector, i).unwrap();
			let value = store.import(&child).unwrap();
			let position = expected.iter().position(|v| *v == Some(value)).unwrap();
			expected[position] = None;
			store.root_release(child).unwrap();
		}
		for root in [vector, x, y] {
			store.root_release(root).unwrap();
		}
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[test]
fn byte_mutation_waits_for_matching_runtime() {
	let context = Context::with_default_modules().unwrap();
	let different = Context::with_default_modules().unwrap();
	let program = receiver_program(&context, "pub fn main(x){x.push(100);x.first()}");
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut s = Store::new(Limits::default()).unwrap();
	let x = prepared_bytes(&mut s, b"abc");
	let value = s.import(&x).unwrap();
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(different.execution_runtime().unwrap()))
		.unwrap();
	assert!(executor.prepare(&program, &mut s, main, &[&x]).is_err());
	assert_eq!(s.local_bytes(value).unwrap().as_slice(), b"abc");
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let result = executor
		.prepare(&program, &mut s, main, &[&x])
		.unwrap()
		.invoke(200)
		.unwrap();
	assert_eq!(s.local_bytes(value).unwrap().as_slice(), b"abcd");
	s.root_release(result).unwrap();
	s.root_release(x).unwrap();
	assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
}

#[test]
fn ordinary_byte_operations_release_temporaries_at_both_halt_boundaries() {
	use crate::execution::execute::cancel_at_charge_for_test;
	let context = Context::with_default_modules().unwrap();
	for expr in [
		"x.push(100)",
		"x[1]=100",
		"x.clone()",
		"x[1..]",
		"(x,x).clone()",
		"format!(\"{:?}\",x)",
		"{let v=[x,x];v.sort();v}",
	] {
		let source =
			std::format!("fn done(){{0}} pub fn main(x){{let result={expr};done();result}}");
		let program = receiver_program(&context, &source);
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		for sliced in [true, false] {
			let mut seen = [false; 3];
			for cancel in 0..16 {
				let mut s = Store::new(Limits::default()).unwrap();
				let x = prepared_bytes(&mut s, b"abc");
				let mut executor = Executor::new().unwrap();
				executor
					.set_host_runtime(Some(context.execution_runtime().unwrap()))
					.unwrap();
				let args = [&x];
				let entry = executor.prepare(&program, &mut s, main, &args).unwrap();
				cancel_at_charge_for_test(Some(cancel));
				let result = if sliced {
					let mut task = entry.start_sliced(5000).unwrap();
					loop {
						match task.resume(NonZeroUsize::MIN) {
							SliceOutcome::Limited => continue,
							SliceOutcome::Complete(r) => break Ok(r),
							SliceOutcome::Failed(e) => break Err(e),
						}
					}
				} else {
					entry.invoke(5000)
				};
				cancel_at_charge_for_test(None);
				let stage = match result {
					Ok(r) => {
						s.root_release(r).unwrap();
						2
					}
					Err(e) => {
						assert!(e.cleanup_error.is_none());
						assert_eq!(e.error.kind, ErrorKind::Cancelled);
						let at = e.error.location.unwrap();
						usize::from(&source[at.start as usize..at.end as usize] == "0")
					}
				};
				seen[stage] = true;
				let expected: &[u8] = match (expr, stage) {
					("x.push(100)", 1 | 2) => b"abcd",
					("x[1]=100", 1 | 2) => b"adc",
					_ => b"abc",
				};
				let bytes = s.local_bytes(s.import(&x).unwrap()).unwrap();
				assert_eq!(bytes.as_slice(), expected, "{expr} {stage}");
				assert_eq!((s.live_entries(), s.payload_bytes()), (1, bytes.capacity()));
				s.root_release(x).unwrap();
				assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
				if stage == 2 {
					break;
				}
			}
			assert_eq!(seen, [true; 3], "{expr}");
		}
	}
}

fn compile_file(context: &Context, text: &str) -> Result<frontend::Program> {
	let mut sources = Sources::new();
	sources.insert(Source::memory(text)?).unwrap();
	frontend::compile_file(&mut sources, context, &mut Diagnostics::new(), 1)
		.map(|(program, _)| program)
}

/// Runs `main` with an empty store. The caller owns the value.
fn run_file(context: &Context, text: &str) -> (Store, Result<Value>) {
	let program = compile_file(context, text).expect(text);
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let result = executor
		.invoke(&program, &mut store, main, &[], 1000)
		.map_err(|failure| {
			assert!(failure.cleanup_error.is_none(), "{text}");
			failure.error
		})
		.map(|root| store.import(&root).unwrap());
	(store, result)
}

/// The accounts of a store that a failed operation must leave as they were.
fn accounts(store: &Store) -> (usize, usize) {
	(store.live_entries(), store.payload_bytes())
}

#[test]
fn byte_conversions_have_the_same_capacity_in_every_form() {
	let c = Context::with_default_modules().unwrap();
	let text = r#"let s=String::with_capacity(42);s.push('a');"#;
	for (make, expression, method, path, capacity) in [
		("", "Bytes::new()", None, "Bytes::new", 0),
		(
			"",
			"Bytes::with_capacity(9)",
			None,
			"Bytes::with_capacity",
			9,
		),
		(
			"let s=[1,2,3];",
			"Bytes::from_vec(s)",
			None,
			"Bytes::from_vec",
			3,
		),
		(
			text,
			"String::as_bytes(s)",
			Some("as_bytes"),
			"String::as_bytes",
			1,
		),
		(
			text,
			"String::into_bytes(s)",
			Some("into_bytes"),
			"String::into_bytes",
			42,
		),
	] {
		let argument = expression
			.split_once('(')
			.map(|(_, rest)| rest.trim_end_matches(')'))
			.unwrap();
		let mut sources = std::vec![
			std::format!("pub fn main(){{{make}{expression}}}"),
			std::format!("pub fn main(){{{make}let f={path};f({argument})}}"),
		];
		if let Some(method) = method {
			sources.push(std::format!("pub fn main(){{{make}s.{method}()}}"));
			sources.push(std::format!(
				"fn go(x){{x.{method}()}} pub fn main(){{{make}go(s)}}"
			));
		}
		for source in sources {
			let (mut store, value) = run_file(&c, &source);
			let value = value.unwrap();
			assert_eq!(
				store.local_bytes(value).unwrap().capacity(),
				capacity,
				"{source}"
			);
			assert_eq!(accounts(&store), (1, capacity), "{source}");
			store.release(value).unwrap();
			assert_eq!(accounts(&store), (0, 0));
		}
	}
}

#[test]
fn byte_capacity_errors_keep_their_order() {
	use crate::execution::error::Detail;
	const LARGEST: usize = isize::MAX as usize;
	let last_block = LARGEST + 1 - 2 * size_of::<usize>();
	// The default limit is the largest `isize`, so nothing is over it here.
	let default = Limits::default();
	let partly = Limits {
		entries: 4,
		bytes: 200,
	};
	for (limits, held) in [
		(default, 0),
		(default, 100),
		(one_slot(8), 0),
		(partly, 100),
	] {
		let mut store = Store::new(limits).unwrap();
		let other = (held != 0).then(|| {
			let text = String::try_with_capacity(held).unwrap();
			store.string_owned(text).unwrap()
		});
		let before = accounts(&store);
		let mut ask = |value| {
			let error = store.bytes_with_capacity(Some(value)).unwrap_err();
			assert_eq!(accounts(&store), before);
			(error.kind, error.detail)
		};
		assert_eq!(ask(Value::I64(-1)).0, ErrorKind::IntegerCoercion);
		assert_eq!(ask(Value::F64(1.0)).0, ErrorKind::Type);
		assert_eq!(
			ask(Value::U64(LARGEST as u64 + 1)),
			(ErrorKind::Allocation, Detail::CapacityOverflow)
		);
		for bytes in [LARGEST, last_block + 1] {
			assert_eq!(
				ask(Value::U64(bytes as u64)),
				(ErrorKind::Allocation, Detail::AllocationFailed { bytes })
			);
		}
		if limits.bytes < LARGEST {
			for bytes in [last_block, limits.bytes - held + 1] {
				assert_eq!(ask(Value::U64(bytes as u64)).0, ErrorKind::StoreCapacity);
			}
		}
		// Room in the store, and an allocator that refuses.
		assert_eq!(
			rune_alloc::limit::with(7, || ask(Value::U64(8))).call(),
			(ErrorKind::Allocation, Detail::AllocationFailed { bytes: 8 })
		);
		if let Some(other) = other {
			store.release(other).unwrap();
		}
		assert_eq!(accounts(&store), (0, 0));
	}
}

#[test]
fn failed_byte_conversions_leave_the_store_as_it_was() {
	#[derive(Clone, Copy, Debug, PartialEq)]
	enum Case {
		FromVec,
		AsBytes,
		IntoBytes,
		Valid,
		Invalid,
	}
	let source = |store: &mut Store, case| match case {
		Case::FromVec => store.list(Type::Vec, &[Value::I64(65); 6]).unwrap(),
		Case::AsBytes | Case::IntoBytes => store.string("abcdef").unwrap(),
		Case::Valid | Case::Invalid => {
			let last = if case == Case::Valid { b'f' } else { 0xff };
			let words = [
				u32::from_le_bytes(*b"abcd"),
				u32::from_le_bytes([b'e', last, 0, 0]),
			];
			store.materialize_literal_bytes(&words, 6).unwrap()
		}
	};
	let convert = |store: &mut Store, case, value| match case {
		Case::FromVec => store.bytes_from_vec(value),
		Case::AsBytes => store.string_as_bytes(value),
		Case::IntoBytes => store.string_into_local_bytes(value),
		Case::Valid | Case::Invalid => store.string_from_utf8(value),
	};
	for case in [
		Case::FromVec,
		Case::AsBytes,
		Case::IntoBytes,
		Case::Valid,
		Case::Invalid,
	] {
		let mut store = Store::new(Limits::default()).unwrap();
		let value = source(&mut store, case);
		let held = accounts(&store);
		let result = convert(&mut store, case, value).unwrap();
		let after = accounts(&store);
		store.release(result).unwrap();
		store.release(value).unwrap();
		assert_eq!(accounts(&store), (0, 0), "{case:?}");
		// One byte or one entry less than the result needs.
		let takes = matches!(case, Case::FromVec | Case::IntoBytes);
		let mut refused = 0;
		for limits in [
			Limits {
				entries: after.0 - 1,
				bytes: Limits::default().bytes,
			},
			Limits {
				entries: 8,
				bytes: after.1.max(held.1) - 1,
			},
		] {
			if limits.entries < held.0 || limits.bytes < held.1 {
				continue;
			}
			let mut store = Store::new(limits).unwrap();
			let value = source(&mut store, case);
			if let Err(error) = convert(&mut store, case, value) {
				refused += 1;
				assert_eq!(error.kind, ErrorKind::StoreCapacity, "{case:?}");
				if !takes {
					assert_eq!(accounts(&store), held, "{case:?}");
				}
				store.release(value).unwrap();
				assert_eq!(accounts(&store), (0, 0), "{case:?}");
			}
		}
		assert!(refused > 0 || case == Case::IntoBytes, "{case:?}");
		let mut failed = 0;
		for budget in 0..4096 {
			let mut store = Store::new(Limits::default()).unwrap();
			let value = source(&mut store, case);
			let result =
				rune_alloc::limit::with(budget, || convert(&mut store, case, value)).call();
			let done = result.is_ok();
			match result {
				Ok(result) => store.release(result).unwrap(),
				Err(error) => {
					failed += 1;
					assert_eq!(error.kind, ErrorKind::Allocation, "{case:?} {budget}");
					if !takes {
						assert_eq!(accounts(&store), held, "{case:?} {budget}");
					}
				}
			}
			store.release(value).unwrap();
			assert_eq!(accounts(&store), (0, 0), "{case:?} {budget}");
			if done {
				break;
			}
			assert!(budget < 4095, "{case:?}");
		}
		assert!(failed > 0 || case == Case::IntoBytes, "{case:?}");
	}
}

#[test]
fn the_utf8_error_is_shared_and_keeps_its_type_once_taken() {
	let mut store = Store::new(Limits::default()).unwrap();
	let error = store.utf8_error().unwrap();
	let Value::Heap(handle) = error else {
		panic!("an entry of the store")
	};
	let one = accounts(&store);
	assert_eq!(one.0, 1);
	store.retain(error).unwrap();
	let name = store.diagnostic_type(error);
	assert!(store.is_readable(error).unwrap());
	assert!(!store.utf8_error_taken(handle).unwrap());

	// A closure gets an entry of its own, and the old names lose theirs.
	let captured = store.take_capture(error).unwrap();
	assert_ne!(captured, error);
	assert_eq!(accounts(&store), (2, 2 * one.1));
	assert!(store.is_readable(captured).unwrap());
	// `taken` is the state for writing as well: neither is left.
	assert!(!store.is_readable(error).unwrap());
	assert!(store.utf8_error_taken(handle).unwrap());
	assert_eq!(store.diagnostic_type(error), name);
	for again in [
		store.invalidate(error).unwrap_err(),
		store.take_capture(error).unwrap_err(),
	] {
		assert_eq!(again.kind, ErrorKind::AccessConflict);
	}

	store.invalidate(captured).unwrap();
	assert!(!store.is_readable(captured).unwrap());
	assert_eq!(store.diagnostic_type(captured), name);
	assert_eq!(accounts(&store), (2, 2 * one.1));

	// A cycle through a vector ends with the store's own cleanup.
	let list = store.list(Type::Vec, &[captured]).unwrap();
	for value in [captured, error, error, list] {
		store.release(value).unwrap();
	}
	assert_eq!(accounts(&store), (0, 0));

	let c = Context::with_default_modules().unwrap();
	for (body, expected) in [
		("let f=e;drop(f);is_readable(e)", Value::Bool(false)),
		("let f=move||is_readable(e);f()", Value::Bool(true)),
		(
			"let v=[e];v.push(v);drop(e);is_readable(v[0])",
			Value::Bool(false),
		),
	] {
		let source = std::format!(
			r#"pub fn main(){{let e=match String::from_utf8(b"\xff"){{Err(e)=>e,_=>0}};{body}}}"#
		);
		assert_eq!(run_file(&c, &source).1.unwrap(), expected, "{source}");
	}
	let (_, copied) = run_file(
		&c,
		r#"pub fn main(){let e=match String::from_utf8(b"\xff"){Err(e)=>e,_=>0};e.clone()}"#,
	);
	assert!(copied.is_err());
}

#[test]
fn a_session_refuses_every_byte_function() {
	use crate::execution::domain::ProgramDomain;
	let c = Context::with_default_modules().unwrap();
	for (body, refusal) in [
		("Bytes::new()", Refusal::Native),
		("Bytes::with_capacity(4)", Refusal::Native),
		("Bytes::from_vec([1])", Refusal::Native),
		("String::from_utf8(1)", Refusal::Native),
		("String::as_bytes(\"a\")", Refusal::Native),
		("String::into_bytes(\"a\")", Refusal::Native),
		("let f=Bytes::new;1", Refusal::Native),
		("let f=String::from_utf8;1", Refusal::Native),
		("\"a\".as_bytes()", Refusal::Method),
		("\"a\".into_bytes()", Refusal::Method),
		("s.as_bytes()", Refusal::Method),
		("s.into_bytes()", Refusal::Method),
	] {
		let text = std::format!("fn f(s){{{body}}} pub fn main(s){{let n=f(1);(#{{}},n)}}");
		let mut domain = ProgramDomain::new(
			Default::default(),
			Default::default(),
			c.execution_runtime().unwrap(),
		)
		.unwrap();
		let mut sources = Sources::new();
		sources.insert(Source::memory(&text).unwrap()).unwrap();
		let err = domain
			.compile_session(&c, &mut sources, &mut Diagnostics::new(), 0, &[], &[])
			.expect_err(&text);
		assert_eq!(err.refusal, Some(refusal), "{text}");
		assert!(err.location.is_some());
	}
}
