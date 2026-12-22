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
	check_local_clones();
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
fn literals_in_value_pattern_and_constant_positions_refuse_before_execution() {
	check_byte_binding_contexts();
	for (source, refusal, span) in [
		(r#"pub fn main() { b"x" }"#, Refusal::ByteStr, r#"b"x""#),
		(
			r#"pub fn main() { let _ = b"x"; 7 }"#,
			Refusal::ByteStr,
			r#"b"x""#,
		),
		(
			r#"pub fn main(x) { match x { b"x" => 1, _ => 0 } }"#,
			Refusal::Match,
			r#"match x { b"x" => 1, _ => 0 }"#,
		),
		(
			r#"const X = b"x"; pub fn main() { X }"#,
			Refusal::FrontendDiagnostic,
			r#"b"x""#,
		),
	] {
		let err = compile(source)
			.err()
			.expect("expected compile-time refusal");
		assert_eq!(err.kind, ErrorKind::Unsupported);
		assert_eq!(err.refusal, Some(refusal));
		let loc = err.location.expect("located refusal");
		assert_eq!(&source[loc.start as usize..loc.end as usize], span);
	}
}

#[test]
fn length_locals_release_the_materialized_leaf_at_every_exit() {
	check_byte_indexes();
	check_byte_mutations();
	check_shared_bytes();
	check_end_reads();
	check_size_queries();
	check_unused_byte_lifetimes();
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

fn check_single_charge(
	source: &str,
	expected: core::result::Result<Value, ErrorKind>,
	bytes: &[u8],
	leaves: usize,
	limits: Limits,
) {
	check_leaf_trace(source, expected, leaves, limits, Some(bytes), 200);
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
fn a_length_read_cannot_authorize_any_other_use_of_its_binding() {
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
		let err = compile(&source).err().expect("escape must refuse");
		let loc = err.location.unwrap();
		assert_eq!(
			(err.refusal, &source[loc.start as usize..loc.end as usize]),
			(Some(Refusal::ByteStr), r#"b"xy""#),
			"{tail}"
		);
	}
	compile(r#"fn foo(v){0} pub fn main(){let x=b"xy"; x.len(); x.push(x)}"#).unwrap();
	compile(r#"fn foo(v){0} pub fn main(){let x=b"xy"; x.len(); x[0]}"#).unwrap();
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
fn only_a_proven_local_string_and_its_checked_uses_admit_conversion() {
	for source in [
		r#"pub fn main(s){let b=s.into_bytes();b.len()}"#,
		r#"pub fn main(){let b="abc".into_bytes();b.len()}"#,
		r#"pub fn main(){let s="abc";s.into_bytes()}"#,
		r#"pub fn main(){let s="abc";s=7;let b=s.into_bytes();b.len()}"#,
		r#"pub fn main(){let s="abc";let b=s.into_bytes();b}"#,
		r#"pub fn main(){let s="abc";let b=s.into_bytes();dbg!([b]);b.len()}"#,
		r#"pub fn main(){let s="abc";let b=s.into_bytes();let f=::std::io::dbg;f(b)}"#,
		r#"pub fn main(){let s="abc";let b=s.into_bytes();|| b.len()}"#,
		r#"pub fn main(){let s="abc";let b=s.into_bytes();b.clone()}"#,
	] {
		let err = compile(source).err().expect(source);
		assert_eq!(err.kind, ErrorKind::Unsupported, "{source}");
		assert!(err.location.is_some(), "{source}");
	}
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

fn check_byte_binding_contexts() {
	fn check(source: &str, context: &Context, file: bool, expected: Refusal, span: &str) {
		let mut sources = Sources::new();
		sources.insert(Source::memory(source).unwrap()).unwrap();
		let diagnostics = &mut Diagnostics::new();
		let error = if file {
			frontend::compile_file(&mut sources, context, diagnostics, 1).err()
		} else {
			frontend::compile(&mut sources, context, diagnostics, 1).err()
		}
		.expect(source);
		assert_eq!(error.refusal, Some(expected), "{source}");
		let loc = error.location.unwrap();
		let start = source.find(span).unwrap();
		assert_eq!(
			(loc.start as usize, loc.end as usize),
			(start, start + span.len()),
			"{source}"
		);
	}

	let clones = r#"pub fn main(){let x=b"x";x.clone();let c=x.clone();c.len()}"#;
	compile(clones).unwrap();
	check(clones, &Context::new(), false, Refusal::ByteStr, r#"b"x""#);
	let modules = Context::with_default_modules().unwrap();
	let direct = r#"fn leaf(){let x=b"ab";x.clone()}pub fn main(_){println!("once");leaf().len()}"#;
	check(direct, &modules, false, Refusal::ByteStr, r#"b"ab""#);
	let mut sources = Sources::new();
	sources.insert(Source::memory(direct).unwrap()).unwrap();
	frontend::compile_file(&mut sources, &modules, &mut Diagnostics::new(), 1).unwrap();
	for (source, reason, span) in [
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let _=x.clone();42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";x.clone().len()}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"fn f(_){42}pub fn main(_){println!("once");let x=b"abc";f(x.clone())}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";{x.clone()};42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";if true{x.clone()}else{x.clone()}}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";{x.clone();};42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";{let c=x.clone();c.len()}}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let f=|| x.clone();42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";if false{x.clone(1)};42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";(x.clone());42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";if true{return x.clone()};42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=(x);42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=(c);42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=[c];42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c=1;42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"fn f(_){42}pub fn main(_){println!("once");let x=b"abc";let c=x.clone();f(c)}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let f=|| c.len();f()}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let f=async {c.len()};42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();if false{c()};42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();if false{let y=(c);};42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.len();let y=(c);42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.clone()}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.clone().len()}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let c=x.clone();c.clone()}"#,
			Refusal::Method,
			r#"s.into_bytes()"#,
		),
		(
			r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();42}"#,
			Refusal::Method,
			r#"s.into_bytes()"#,
		),
		(
			r#"pub fn main(_){println!("once");let a=b"a";a.clone();let b=b"b";let alias=(b);42}"#,
			Refusal::ByteStr,
			r#"b"b""#,
		),
		(
			r#"pub fn main(_){println!("once");let b=b"b";let a=b"a";a.clone();let alias=(b);42}"#,
			Refusal::ByteStr,
			r#"b"b""#,
		),
		(
			r#"pub fn main(_){println!("once");let s="bc";let a=b"a";a.clone();let b=s.into_bytes();let alias=(b);42}"#,
			Refusal::Method,
			r#"s.into_bytes()"#,
		),
		(
			r#"pub fn main(_){println!("once");let s="bc";let b=s.into_bytes();let a=b"a";a.clone();let alias=(b);42}"#,
			Refusal::Method,
			r#"s.into_bytes()"#,
		),
	] {
		for file in [false, true] {
			check(source, &modules, file, reason, span);
		}
	}

	let direct = r#"pub fn main(_){println!("once");let x=b"abc";match x {b"abc"=>42,_=>x}}"#;
	for (source, refusal, span) in [
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();return c}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let d=c.clone();return d}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let c=x.clone();let d=c.clone();return d}"#,
			Refusal::Method,
			r#"s.into_bytes()"#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";return x}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"fn foo(v){0} pub fn main(){let x=b"xy"; x.len(); x}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(){let s="abc";let b=s.into_bytes();b}"#,
			Refusal::Method,
			"s.into_bytes()",
		),
		(
			r#"pub fn main(s){let x=b"abc";x}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(){let x=b"ab";x}"#,
			Refusal::ByteStr,
			r#"b"ab""#,
		),
		(
			r#"pub fn main(){let x=b"ab";let c=x.clone();c}"#,
			Refusal::ByteStr,
			r#"b"ab""#,
		),
	] {
		check(source, &modules, false, refusal, span);
		let mut sources = Sources::new();
		sources.insert(Source::memory(source).unwrap()).unwrap();
		let (program, _) =
			frontend::compile_file(&mut sources, &modules, &mut Diagnostics::new(), 1).unwrap();
		assert!(program.needs_file_observer());
	}
	check(
		r#"pub fn main(_){let x=b"abc";x}"#,
		&Context::new(),
		true,
		Refusal::ByteStr,
		r#"b"abc""#,
	);
	check(direct, &modules, false, Refusal::ByteStr, r#"b"abc""#);
	let mut sources = Sources::new();
	sources.insert(Source::memory(direct).unwrap()).unwrap();
	frontend::compile_file(&mut sources, &modules, &mut Diagnostics::new(), 1).unwrap();
	check(
		r#"pub fn main(_){println!("once");let x=b"abc";let y=b"bad";let z=(y);match x {b"abc"=>42,_=>x}}"#,
		&modules,
		true,
		Refusal::ByteStr,
		r#"b"bad""#,
	);
	check(
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=b"bad";let z=(y);match x {b"abc"=>42,_=>x}}"#,
		&modules,
		true,
		Refusal::ByteStr,
		r#"b"bad""#,
	);
	check(
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let t="bad";let y=t.into_bytes();let z=(y);match x {b"abc"=>42,_=>x}}"#,
		&modules,
		true,
		Refusal::Method,
		r#"t.into_bytes()"#,
	);
	check(
		r#"pub fn main(_){println!("once");let x=b"abc";let t="bad";let y=t.into_bytes();let z=(y);match x {b"abc"=>42,_=>x}}"#,
		&modules,
		true,
		Refusal::Method,
		r#"t.into_bytes()"#,
	);
	let plain = r#"pub fn main(){let x=b"x";42}"#;
	compile(plain).unwrap();
	check(plain, &Context::new(), false, Refusal::ByteStr, r#"b"x""#);

	let push =
		r#"pub fn main(_){println!("once");let x=b"abc";if false {x.push(x)};x.push(65);42}"#;
	let live = r#"pub fn main(_){let x=b"a";x.push(x);42}"#;
	let pending = r#"pub async fn main(_){println!("once");let x=b"abc";if false {x.push(x)};x.push(65);x.len()}"#;
	compile(push).unwrap();
	check(live, &Context::new(), false, Refusal::ByteStr, r#"b"a""#);
	check(pending, &modules, false, Refusal::AsyncFunction, pending);
	for text in [push, live, pending] {
		let mut sources = Sources::new();
		sources.insert(Source::memory(text).unwrap()).unwrap();
		frontend::compile_file(&mut sources, &modules, &mut Diagnostics::new(), 1).unwrap();
	}
	let context = Context::with_default_modules().unwrap();
	let asynchronous = r#"pub async fn main(_){let x=b"ab";println!("once");42}"#;
	check(
		asynchronous,
		&context,
		false,
		Refusal::AsyncFunction,
		asynchronous,
	);
	// In the mixed cases only the forbidden initializer may be blamed,
	// including when a direct literal used to hide a conversion refusal.
	for (source, reason, span) in [
		(
			r#"pub fn main(_){println!("once");let _=b"abc";42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();42}"#,
			Refusal::Method,
			r#"s.into_bytes()"#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";let y=(x);42}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";let y=[x];42}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";x=1;42}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"fn f(_){42}pub fn main(_){println!("once");let x=b"xy";f(x)}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";let f=|| x.len();f()}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";let f=async {x.len()};42}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";if false{x()};42}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";if false{let y=(x);};42}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";x.len();let y=(x);42}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";{let y=(x);42}}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";let y=(x);let x=b"x";x.len()}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let a=b"a";let b=b"b";let alias=(b);42}"#,
			Refusal::ByteStr,
			r#"b"b""#,
		),
		(
			r#"pub fn main(_){println!("once");let b=b"b";let a=b"a";let alias=(b);42}"#,
			Refusal::ByteStr,
			r#"b"b""#,
		),
		(
			r#"pub fn main(_){println!("once");let s="bc";let a=b"a";let b=s.into_bytes();let alias=(b);42}"#,
			Refusal::Method,
			r#"s.into_bytes()"#,
		),
		(
			r#"pub fn main(_){println!("once");let s="bc";let b=s.into_bytes();let a=b"a";let alias=(b);42}"#,
			Refusal::Method,
			r#"s.into_bytes()"#,
		),
	] {
		for file in [false, true] {
			check(source, &context, file, reason, span);
		}
	}
}

fn check_unused_byte_lifetimes() {
	for (source, expected) in [
		(r#"pub fn main(){let x=b"abc";42}"#, Ok(Value::I64(42))),
		(
			r#"pub fn main(){let x=b"abc";return 42}"#,
			Ok(Value::I64(42)),
		),
		(
			r#"fn f(){let x=b"abc";Err(42)?;Ok(0)} pub fn main(){match f(){Err(n)=>n,_=>0}}"#,
			Ok(Value::I64(42)),
		),
		(
			r#"pub fn main(){let x=b"abc";panic!("expected")}"#,
			Err(ErrorKind::Panic),
		),
		(
			r#"pub fn main(){let x=b"abc";loop {}}"#,
			Err(ErrorKind::FuelExhausted),
		),
		(
			r#"pub fn main(){let x=b"abc";loop {}}"#,
			Err(ErrorKind::Cancelled),
		),
	] {
		check_single_charge(source, expected, b"abc", 1, Limits::default());
	}
	for (source, data) in [
		(r#"pub fn main(){let x=b"";42}"#, b"".as_slice()),
		(
			r#"pub fn main(){let x=b"a\0\xff";42}"#,
			b"a\0\xff".as_slice(),
		),
	] {
		check_single_charge(source, Ok(Value::I64(42)), data, 1, one_slot(data.len()));
	}
	check_single_charge(
		r#"pub fn main(){let i=0;while i<3{let x=b"a";i+=1;}42}"#,
		Ok(Value::I64(42)),
		b"a",
		3,
		one_slot(1),
	);
	let source = r#"pub fn main(){let a=b"ab";let b=b"xyz";dbg!(42);42}"#;
	let program = compile(source).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	for sliced in [false, true] {
		for bytes in [4, 5, 6] {
			let mut store = Store::new(Limits { entries: 2, bytes }).unwrap();
			let mut executor = Executor::new().unwrap();
			executor.test_output = Some(std::vec::Vec::new());
			TRACE.replace(Some(std::vec::Vec::new()));
			let entry = executor.prepare(&program, &mut store, main, &[]).unwrap();
			let result = if sliced {
				let mut call = entry.start_sliced(200).unwrap();
				loop {
					match call.resume(NonZeroUsize::MIN) {
						SliceOutcome::Limited => continue,
						SliceOutcome::Complete(root) => break Ok(root),
						SliceOutcome::Failed(error) => break Err(error),
					}
				}
			} else {
				entry.invoke(200)
			};
			let trace = TRACE.take().unwrap();
			let first = &trace[0];
			assert_eq!(first.bytes, b"ab");
			assert_eq!((first.live, first.capacity, first.charged), (1, 2, 2));
			if bytes == 4 {
				let failure = result.unwrap_err();
				assert_eq!(failure.error.kind, ErrorKind::StoreCapacity);
				assert!(failure.cleanup_error.is_none());
				let loc = failure.error.location.unwrap();
				assert_eq!(&source[loc.start as usize..loc.end as usize], r#"b"xyz""#);
				assert_eq!(trace.len(), 1);
				assert_eq!(executor.test_output.as_deref(), Some(b"".as_slice()));
			} else {
				let root = result.unwrap();
				assert_eq!(store.import(&root).unwrap(), Value::I64(42));
				store.root_release(root).unwrap();
				assert_eq!(trace.len(), 2);
				let second = &trace[1];
				assert_ne!(first.handle, second.handle);
				assert_eq!(second.bytes, b"xyz");
				assert_eq!((second.live, second.capacity, second.charged), (2, 3, 5));
				assert_eq!(executor.test_output.as_deref(), Some(b"42\n".as_slice()));
			}
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}

fn run_local_clones(
	source: &str,
	limits: Limits,
	sliced: bool,
	expected: Option<ErrorKind>,
	output: &[u8],
) -> std::vec::Vec<Observation> {
	use crate::execution::execute::cancel_at_charge_for_test;

	let program = compile(source).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(limits).unwrap();
	let mut executor = Executor::new().unwrap();
	executor.test_output = Some(std::vec::Vec::new());
	TRACE.replace(Some(std::vec::Vec::new()));
	let entry = executor.prepare(&program, &mut store, main, &[]).unwrap();
	if expected == Some(ErrorKind::Cancelled) {
		cancel_at_charge_for_test(Some(12));
	}
	let outcome = if sliced {
		let mut call = entry.start_sliced(200).unwrap();
		loop {
			match call.resume(NonZeroUsize::MIN) {
				SliceOutcome::Limited => continue,
				SliceOutcome::Complete(root) => break Ok(root),
				SliceOutcome::Failed(error) => break Err(error),
			}
		}
	} else {
		entry.invoke(200)
	};
	cancel_at_charge_for_test(None);
	let trace = TRACE.take().unwrap();
	match outcome {
		Ok(root) => {
			assert_eq!(expected, None, "{source}");
			assert_eq!(store.import(&root).unwrap(), Value::I64(42));
			store.root_release(root).unwrap();
		}
		Err(failure) => {
			assert_eq!(
				Some(failure.error.kind),
				expected,
				"{source} sliced={sliced}"
			);
			assert!(failure.cleanup_error.is_none());
			if expected == Some(ErrorKind::StoreCapacity) {
				let loc = failure.error.location.unwrap();
				let start = source.rfind("x.clone()").unwrap();
				assert_eq!(
					(loc.start as usize, loc.end as usize),
					(start, start + "x.clone()".len())
				);
			}
		}
	}
	assert_eq!(executor.test_output.as_deref(), Some(output), "{source}");
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	trace
}

fn check_local_clones() {
	for sliced in [false, true] {
		for (init, data, entries) in [
			(r#"let x=b"abc";"#, b"abc".as_slice(), 2),
			(r#"let s="abc";let x=s.into_bytes();"#, b"abc".as_slice(), 3),
			(r#"let x=b"";"#, b"".as_slice(), 2),
			(r#"let s="";let x=s.into_bytes();"#, b"".as_slice(), 3),
		] {
			let n = data.len();
			for binding in ["", "let c="] {
				let source = std::format!("pub fn main(){{{init}{binding}x.clone();dbg!(42);42}}");
				for short in [true, false] {
					let slots = entries - usize::from(short && n == 0);
					let bytes = 2 * n - usize::from(short && n != 0);
					let limits = Limits {
						entries: slots,
						bytes,
					};
					let failure = short.then_some(ErrorKind::StoreCapacity);
					let trace = run_local_clones(
						&source,
						limits,
						sliced,
						failure,
						if short { b"" } else { b"42\n" },
					);
					assert_eq!(trace.len(), if short { 1 } else { 2 });
					for (i, item) in trace.iter().enumerate() {
						assert_eq!(item.bytes, data);
						assert_eq!(
							(item.live, item.capacity, item.charged),
							(entries - 1 + i, n, n * (i + 1))
						);
					}
					if !short {
						assert_ne!(trace[0].handle, trace[1].handle);
					}
				}
				if n != 0 {
					let limits = Limits {
						entries,
						bytes: 2 * n + 1,
					};
					assert_eq!(
						run_local_clones(&source, limits, sliced, None, b"42\n").len(),
						2
					);
				}
			}
			// A second copy fits only after a statement temporary has gone away.
			let limits = Limits {
				entries,
				bytes: 2 * n,
			};
			let twice = std::format!("pub fn main(){{{init}x.clone();x.clone();42}}");
			let trace = run_local_clones(&twice, limits, sliced, None, b"");
			assert_eq!(trace.len(), 3);
			for item in &trace[1..] {
				assert_eq!((item.live, item.charged), (entries, n * 2));
			}
			let overlap = twice.replacen("x.clone()", "let c=x.clone()", 1);
			let trace = run_local_clones(
				&overlap,
				limits,
				sliced,
				Some(ErrorKind::StoreCapacity),
				b"",
			);
			assert_eq!(trace.len(), 2);
		}

		let two = r#"pub fn main(){let x=b"abc";let a=x.clone();let b=x.clone();42}"#;
		let trace = run_local_clones(
			two,
			Limits {
				entries: 3,
				bytes: 9,
			},
			sliced,
			None,
			b"",
		);
		assert_eq!(trace.len(), 3);
		for (i, item) in trace.iter().enumerate() {
			assert_eq!((item.live, item.charged), (i + 1, 3 * (i + 1)));
			assert!(trace[..i].iter().all(|p| p.handle != item.handle));
		}
		for (changed, unchanged) in [("c", "x"), ("x", "c")] {
			let source = std::format!(
				r#"pub fn main(){{let x=b"a";x.push(98);let c=x.clone();{changed}.push(99);dbg!({changed});dbg!({unchanged});42}}"#
			);
			let trace = run_local_clones(
				&source,
				Limits::default(),
				sliced,
				None,
				b"[97, 98, 99]\n[97, 98]\n",
			);
			assert_eq!(trace.len(), 2);
			assert_ne!(trace[0].handle, trace[1].handle);
			assert_eq!(trace[1].bytes, b"ab");
			assert_eq!(
				(trace[1].live, trace[1].capacity, trace[1].charged),
				(2, 2, 10)
			);
		}
		let scoped =
			r#"pub fn main(){let i=0;while i<3{let x=b"a";let c=x.clone();i+=1;}let y=b"ab";42}"#;
		let trace = run_local_clones(
			scoped,
			Limits {
				entries: 2,
				bytes: 2,
			},
			sliced,
			None,
			b"",
		);
		assert_eq!(trace.len(), 7);
		assert_eq!((trace[6].live, trace[6].charged), (1, 2));
		for (body, expected) in [
			("return 42", None),
			("Err(42)?;Ok(0)", None),
			(r#"panic!("stop")"#, Some(ErrorKind::Panic)),
			("loop{}", Some(ErrorKind::FuelExhausted)),
			("loop{}", Some(ErrorKind::Cancelled)),
		] {
			let source = std::format!(
				r#"fn f(){{let x=b"abc";let c=x.clone();{body}}} pub fn main(){{match f(){{Err(n)=>n,other=>other}}}}"#
			);
			let trace = run_local_clones(&source, Limits::default(), sliced, expected, b"");
			assert_eq!(trace.len(), 2, "{source}");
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
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));

	assert_leaf_case(
		r#"pub fn main(){let x=b"a";if false{x.push(x)};x.push(98);x.len()}"#,
		Ok(Value::U64(2)),
		1,
		one_slot(8),
	);
	for sliced in [false, true] {
		for kind in [ErrorKind::Cancelled, ErrorKind::FuelExhausted] {
			REJECTIONS.replace(Some(std::vec::Vec::new()));
			let trace = run_local_clones(
				r#"pub fn main(){let x=b"abc";dbg!(42);loop{};x.push(x);dbg!(99);42}"#,
				one_slot(3),
				sliced,
				Some(kind),
				b"42\n",
			);
			assert_eq!(trace.len(), 1);
			assert!(REJECTIONS.take().unwrap().is_empty());
		}
	}

	for (init, data, capacity, entries, bytes) in [
		(r#"let x=b"abc";"#, b"abc".as_slice(), 3, 1, 3),
		(
			r#"let s="abc";let x=s.into_bytes();"#,
			b"abc".as_slice(),
			3,
			2,
			3,
		),
		(
			r#"let a=b"abc";let x=a.clone();"#,
			b"abc".as_slice(),
			3,
			2,
			6,
		),
		(r#"let x=b"";"#, b"".as_slice(), 0, 1, 0),
		(r#"let x=b"a";x.push(98);"#, b"ab".as_slice(), 8, 1, 8),
	] {
		for push in ["x.push(x)", "(x).push((x))", "x.push({x.push(x);1})"] {
			let source = std::format!("pub fn main(){{{init}dbg!(42);{push};dbg!(99);42}}");
			let span = if push.contains('{') {
				"x.push(x)"
			} else {
				push
			};
			let program = compile(&source).unwrap();
			check_push_operands(&program, push);
			for limits in [Limits { entries, bytes }, Limits::default()] {
				for sliced in [false, true] {
					let mut store = Store::new(limits).unwrap();
					let mut executor = Executor::new().unwrap();
					let mut last = None;
					for _ in 0..2 {
						let rejected = run_self_push(
							&program,
							&mut store,
							&mut executor,
							sliced,
							&source,
							span,
						);
						assert_ne!(last, Some(rejected.handle));
						last = Some(rejected.handle);
						assert_eq!(rejected.bytes, data);
						assert_eq!(rejected.capacity, capacity);
						assert_eq!((rejected.live, rejected.charged), (entries, bytes));
					}
				}
			}
		}
	}
}

fn check_push_operands(program: &frontend::Program, push: &str) {
	use crate::execution::code::{
		Op, BIND_LITERAL_BYTES, CLONE_LOCAL_BYTES, LOCAL_BYTES_PUSH, STRING_INTO_LOCAL_BYTES,
	};
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let f = program.code.function(main).unwrap();
	let mut binding = None;
	let mut pushes = std::vec::Vec::new();
	for pc in 0..f.len() {
		match f.operation(pc).unwrap() {
			Op::Call {
				function: BIND_LITERAL_BYTES | STRING_INTO_LOCAL_BYTES | CLONE_LOCAL_BYTES,
				out,
				..
			} => binding = Some(out),
			Op::Call {
				function: LOCAL_BYTES_PUSH,
				args_start,
				args_len,
				..
			} => {
				assert_eq!(args_len, 2);
				let start = args_start as usize;
				let slot = binding.unwrap();
				assert_eq!(f.args[start], slot);
				pushes.push((pc, slot, f.args[start + 1]));
			}
			_ => {}
		}
	}
	// A nested push is evaluated before the outer call. A legal growth precedes both.
	if push.contains('{') {
		pushes.pop().unwrap();
	}
	let (pc, slot, argument) = pushes.pop().unwrap();
	if push.starts_with('(') {
		assert_ne!(slot, argument);
		assert!(
			matches!(f.operation(pc - 1).unwrap(), Op::Copy { out, value } if out == argument && value == slot)
		);
	} else {
		assert_eq!(slot, argument);
	}
}

fn run_self_push(
	program: &frontend::Program,
	store: &mut Store,
	executor: &mut Executor,
	sliced: bool,
	source: &str,
	span: &str,
) -> Observation {
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	executor.test_output = Some(std::vec::Vec::new());
	TRACE.replace(Some(std::vec::Vec::new()));
	REJECTIONS.replace(Some(std::vec::Vec::new()));
	let entry = executor.prepare(program, store, main, &[]).unwrap();
	let failure = if sliced {
		let mut call = entry.start_sliced(200).unwrap();
		loop {
			match call.resume(NonZeroUsize::MIN) {
				SliceOutcome::Limited => continue,
				SliceOutcome::Complete(_) => panic!("{source}"),
				SliceOutcome::Failed(error) => break error,
			}
		}
	} else {
		entry.invoke(200).unwrap_err()
	};
	check_self_push_error(&failure.error);
	let loc = failure.error.location.unwrap();
	let start = source.find(span).unwrap();
	assert_eq!(
		(loc.start as usize, loc.end as usize),
		(start, start + span.len()),
		"{source}"
	);
	assert!(failure.cleanup_error.is_none());
	assert_eq!(executor.test_output.as_deref(), Some(b"42\n".as_slice()));
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	let [rejected]: [Observation; 1] = REJECTIONS.take().unwrap().try_into().ok().unwrap();
	let admitted = TRACE.take().unwrap();
	assert_eq!(
		admitted.len(),
		1 + usize::from(source.contains("a.clone()"))
	);
	assert_eq!(admitted.last().unwrap().handle, rejected.handle);
	if let [original, copy] = admitted.as_slice() {
		assert_ne!(original.handle, copy.handle);
	}
	rejected
}

mod returns;

#[derive(Clone, Copy)]
enum QueryExit {
	Run,
	Fuel(usize),
	Cancel(usize),
	CancelPaused,
	DropPaused,
}

// Keep the two drivers independent up to the terminal result. A zero entry
// allowance means the caller already holds the only slot in this store.
fn exercise_query(
	program: &frontend::Program,
	limits: Limits,
	expected: core::result::Result<Value, ErrorKind>,
	exit: QueryExit,
	pause: Option<(u32, usize)>,
	check: impl Fn(&[Observation], &[Read]),
) {
	use crate::execution::execute::cancel_at_charge_for_test;
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let reuse = compile("pub fn main(){42}").unwrap();
	for sliced in [false, true] {
		if !sliced && matches!(exit, QueryExit::CancelPaused | QueryExit::DropPaused) {
			continue;
		}
		let mut store = Store::new(Limits {
			entries: limits.entries.max(1),
			..limits
		})
		.unwrap();
		let held = (limits.entries == 0).then(|| store.materialize_literal_bytes(&[], 0).unwrap());
		let mut executor = Executor::new().unwrap();
		TRACE.replace(Some(std::vec::Vec::new()));
		READS.replace(Some(std::vec::Vec::new()));
		let entry = executor.prepare(program, &mut store, main, &[]).unwrap();
		let fuel = if let QueryExit::Fuel(n) = exit {
			n
		} else {
			200
		};
		if let QueryExit::Cancel(n) = exit {
			cancel_at_charge_for_test(Some(n));
		}
		let result = if sliced {
			let mut call = entry.start_sliced(fuel).unwrap();
			if let Some((target, count)) = pause {
				assert!(matches!(
					call.resume(NonZeroUsize::MIN),
					SliceOutcome::Limited
				));
				assert!(call.before_call(target));
				assert_eq!(call.remaining_work(), fuel - 1);
				TRACE.with_borrow(|trace| assert_eq!(trace.as_ref().unwrap().len(), count));
				READS.with_borrow(|reads| assert!(reads.as_ref().unwrap().is_empty()));
			}
			match exit {
				QueryExit::CancelPaused => Some(Err(call.cancel())),
				QueryExit::DropPaused => None,
				_ => loop {
					match call.resume(NonZeroUsize::MIN) {
						SliceOutcome::Limited => continue,
						SliceOutcome::Complete(root) => break Some(Ok(root)),
						SliceOutcome::Failed(failure) => break Some(Err(failure)),
					}
				},
			}
		} else {
			Some(entry.invoke(fuel))
		};
		cancel_at_charge_for_test(None);
		let trace = TRACE.take().unwrap();
		let reads = READS.take().unwrap();
		check(&trace, &reads);
		if let Some(result) = result {
			let actual = result
				.map(|root| {
					let value = store.import(&root).unwrap();
					store.root_release(root).unwrap();
					value
				})
				.map_err(|failure| {
					assert!(failure.cleanup_error.is_none());
					if failure.error.kind == ErrorKind::Panic {
						assert!(failure.error.location.is_some());
					}
					failure.error.kind
				});
			assert_eq!(actual, expected, "sliced={sliced}");
		} else {
			assert!(matches!(exit, QueryExit::DropPaused));
		}
		if let Some(value) = held {
			store.release(value).unwrap();
		}
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		let root = executor
			.invoke(
				&reuse,
				&mut store,
				reuse.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				10,
			)
			.unwrap();
		assert_eq!(store.import(&root).unwrap(), Value::I64(42));
		store.root_release(root).unwrap();
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

fn check_query_leaf(leaf: &Observation, read: &Read, bytes: &[u8], live: usize, charge: usize) {
	assert_eq!(leaf.bytes, bytes);
	assert_eq!(
		(leaf.live, leaf.capacity, leaf.charged),
		(live, bytes.len(), charge)
	);
	assert_eq!(read.handle, leaf.handle);
	assert_eq!(
		(read.live, read.len, read.charged),
		(live, bytes.len(), charge)
	);
}

fn check_query_tick(method: &str, target: u32, value: Value, sibling: bool) {
	use crate::execution::code::{Op, BIND_LITERAL_BYTES, MATCH_LITERAL_BYTES};
	// A charge at the first instruction and the next gap boundary
	// isolate the live receiver without adding a test-only instruction.
	let count = 1 + usize::from(sibling);
	let prefix = if sibling { r#"let x=b"abc";"# } else { "" };
	let filler = "1;".repeat(257 - count);
	let program = compile(&std::format!(
		r#"pub fn main(){{{prefix}{filler}b"abc".{method}()}}"#
	))
	.unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let f = program.code.function(main).unwrap();
	assert!(f.cached_ref(0).unwrap().charged);
	assert!(!f.cached_ref(256).unwrap().charged);
	assert!(f.cached_ref(257).unwrap().charged);
	let Op::Call {
		function: BIND_LITERAL_BYTES,
		out: slot,
		args_start,
		args_len: 0,
	} = f.operation(256).unwrap()
	else {
		panic!("missing receiver")
	};
	let start = args_start as usize;
	assert_eq!(
		&f.args[start..start + 2],
		&[3, u32::from_le_bytes(*b"abc\0")]
	);
	let Op::Call {
		function,
		args_start,
		args_len: 1,
		out,
	} = f.operation(257).unwrap()
	else {
		panic!("missing query")
	};
	assert_ne!(out, slot);
	assert_eq!(function, target);
	assert_eq!(f.args[args_start as usize], slot);
	if target == MATCH_LITERAL_BYTES {
		assert_eq!(f.args[args_start as usize + 1], 0);
	}
	assert!(matches!(f.operation(258).unwrap(),Op::Release{value} if value==slot));
	let limits = Limits {
		entries: count,
		bytes: 3 * count,
	};
	for (exit, error) in [
		(QueryExit::Fuel(0), ErrorKind::FuelExhausted),
		(QueryExit::Cancel(0), ErrorKind::Cancelled),
	] {
		exercise_query(&program, limits, Err(error), exit, None, |t, r| {
			assert!(t.is_empty() && r.is_empty())
		});
	}
	for (exit, expected) in [
		(QueryExit::Run, Ok(value)),
		(QueryExit::Fuel(1), Err(ErrorKind::FuelExhausted)),
		(QueryExit::Cancel(1), Err(ErrorKind::Cancelled)),
		(QueryExit::CancelPaused, Err(ErrorKind::Cancelled)),
		(QueryExit::DropPaused, Err(ErrorKind::Cancelled)),
	] {
		exercise_query(
			&program,
			limits,
			expected,
			exit,
			Some((target, count)),
			|t, r| {
				assert_eq!(t.len(), count);
				for (i, leaf) in t.iter().enumerate() {
					assert_eq!(leaf.bytes, b"abc");
					assert_eq!(
						(leaf.live, leaf.capacity, leaf.charged),
						(i + 1, 3, 3 * (i + 1))
					);
				}
				assert_eq!(r.len(), usize::from(expected.is_ok()));
				if expected.is_ok() {
					check_query_leaf(&t[count - 1], &r[0], b"abc", count, count * 3);
				}
			},
		);
	}
}

fn check_size_queries() {
	use crate::execution::code::{
		byte_pattern_descriptor, LOCAL_BYTES_CAPACITY, LOCAL_BYTES_LEN, MATCH_LITERAL_BYTES,
	};
	for (pool, start, count) in [
		(&[1][..], 0, 1),
		(&[1, 5, 0], 0, 1),
		(&[1, 0], 0, 2),
		(&[1, 0], u32::MAX, 1),
	] {
		assert_eq!(
			byte_pattern_descriptor(pool, start, count)
				.unwrap_err()
				.kind,
			ErrorKind::InvalidCode
		);
	}
	for (method, target) in [
		("len", LOCAL_BYTES_LEN),
		("capacity", LOCAL_BYTES_CAPACITY),
		("is_empty", MATCH_LITERAL_BYTES),
	] {
		let expected = |n: usize| {
			if target == MATCH_LITERAL_BYTES {
				Value::Bool(n == 0)
			} else {
				Value::U64(n as u64)
			}
		};
		for sibling in [false, true] {
			check_query_tick(method, target, expected(3), sibling);
		}
		for n in (0..=9).chain([4095, 4096, 4097]) {
			let text = "a".repeat(n);
			let program =
				compile(&std::format!(r#"pub fn main(){{b"{text}".{method}()}}"#)).unwrap();
			exercise_query(
				&program,
				one_slot(n),
				Ok(expected(n)),
				QueryExit::Run,
				None,
				|t, r| {
					assert_eq!((t.len(), r.len()), (1, 1));
					check_query_leaf(&t[0], &r[0], text.as_bytes(), 1, n);
				},
			);
			let short = if n == 0 {
				Limits {
					entries: 0,
					bytes: 0,
				}
			} else {
				one_slot(n - 1)
			};
			exercise_query(
				&program,
				short,
				Err(ErrorKind::StoreCapacity),
				QueryExit::Run,
				None,
				|t, r| assert!(t.is_empty() && r.is_empty()),
			);
		}
		let program = compile(&std::format!(
			r#"pub fn main(){{((b"\xff\x00a")).{method}()}}"#
		))
		.unwrap();
		exercise_query(
			&program,
			one_slot(3),
			Ok(expected(3)),
			QueryExit::Run,
			None,
			|t, r| {
				assert_eq!((t.len(), r.len()), (1, 1));
				check_query_leaf(&t[0], &r[0], b"\xff\x00a", 1, 3);
			},
		);
	}
	check_query_siblings();
	check_query_contexts();
}

fn check_query_siblings() {
	for (body, result, count) in [
		(r#"b"abc".len()+b"abc".capacity()"#, Value::U64(6), 2),
		(
			r#"let i=0;while i<3{b"abc".is_empty();i+=1;}i"#,
			Value::I64(3),
			3,
		),
		(r#"false && b"abc".is_empty()"#, Value::Bool(false), 0),
	] {
		let program = compile(&std::format!("pub fn main(){{{body}}}")).unwrap();
		exercise_query(
			&program,
			one_slot(3),
			Ok(result),
			QueryExit::Run,
			None,
			|t, r| {
				assert_eq!((t.len(), r.len()), (count, count));
				for (leaf, read) in t.iter().zip(r) {
					check_query_leaf(leaf, read, b"abc", 1, 3);
				}
				for pair in t.windows(2) {
					assert_ne!(pair[0].handle, pair[1].handle);
				}
			},
		);
	}
	let siblings = compile(r#"pub fn main(){let x=b"abc";b"abc".len()+x.len()}"#).unwrap();
	exercise_query(
		&siblings,
		one_slot(6),
		Err(ErrorKind::StoreCapacity),
		QueryExit::Run,
		None,
		|t, r| {
			assert_eq!((t.len(), r.len()), (1, 0));
			assert_eq!((t[0].live, t[0].charged), (1, 3));
		},
	);
	for (body, charge, sum) in [
		(r#"b"abc".len()+x.len()"#, 3, 6),
		(r#"x.push(1);b"abc".len()+x.len()"#, 8, 7),
	] {
		let program = compile(&std::format!(r#"pub fn main(){{let x=b"abc";{body}}}"#)).unwrap();
		exercise_query(
			&program,
			Limits {
				entries: 2,
				bytes: charge + 3,
			},
			Ok(Value::U64(sum)),
			QueryExit::Run,
			None,
			|t, r| {
				assert_eq!((t.len(), r.len()), (2, 2));
				check_query_leaf(&t[1], &r[0], b"abc", 2, charge + 3);
				assert_eq!(r[1].handle, t[0].handle);
				assert_eq!(
					(r[1].live, r[1].charged, r[1].len),
					(1, charge, sum as usize - 3)
				);
			},
		);
	}
	let panic = compile(r#"pub fn main(){let x=b"abc";b"abc".capacity();panic!("stop")}"#).unwrap();
	exercise_query(
		&panic,
		Limits::default(),
		Err(ErrorKind::Panic),
		QueryExit::Run,
		None,
		|t, r| {
			assert_eq!((t.len(), r.len()), (2, 1));
			check_query_leaf(&t[1], &r[0], b"abc", 2, 6);
		},
	);
	let cloned = compile(
		r#"pub fn main(){let x=b"";let c=x.clone();x.push(1);!x.is_empty() && c.is_empty()}"#,
	)
	.unwrap();
	exercise_query(
		&cloned,
		Limits {
			entries: 2,
			bytes: 8,
		},
		Ok(Value::Bool(true)),
		QueryExit::Run,
		None,
		|t, r| {
			assert_eq!((t.len(), r.len()), (2, 4));
			assert_ne!(t[0].handle, t[1].handle);
			for read in &r[..2] {
				check_query_leaf(&t[0], read, b"", 1, 0);
			}
			for (i, read) in r[2..].iter().enumerate() {
				assert_eq!(read.handle, t[i].handle);
				assert_eq!((read.live, read.charged, read.len), (2, 8, 1 - i));
			}
		},
	);
	let reserved=compile(r#"pub fn main(){let s=String::with_capacity(42);let x=s.into_bytes();if x.is_empty(){x.capacity()}else{0u64}}"#).unwrap();
	exercise_query(
		&reserved,
		Limits {
			entries: 2,
			bytes: 42,
		},
		Ok(Value::U64(42)),
		QueryExit::Run,
		None,
		|t, r| {
			assert_eq!((t.len(), r.len()), (1, 2));
			assert_eq!((t[0].capacity, t[0].charged), (42, 42));
			for read in r {
				assert_eq!((read.handle, read.len, read.charged), (t[0].handle, 0, 42));
			}
		},
	);
}

fn check_query_contexts() {
	use crate::execution::domain::ProgramDomain;
	let context = Context::with_default_modules().unwrap();
	for (body, reason) in [
		(r#"b"abc".capacity()"#, Refusal::Method),
		(r#"let x=b"";x.is_empty()"#, Refusal::ByteStr),
	] {
		for helper in [false, true] {
			let (expr, tail) = if helper {
				("f()", std::format!("fn f(){{{body}}}"))
			} else {
				(body, std::string::String::new())
			};
			let mut sources = Sources::new();
			sources
				.insert(Source::memory(std::format!("pub fn main(s){{{expr}}}{tail}")).unwrap())
				.unwrap();
			let err = frontend::compile(&mut sources, &Context::new(), &mut Diagnostics::new(), 1)
				.err()
				.unwrap();
			assert_eq!(err.refusal, Some(Refusal::ByteStr));
			let mut domain = ProgramDomain::new(
				Default::default(),
				Default::default(),
				context.execution_runtime().unwrap(),
			)
			.unwrap();
			let mut sources = Sources::new();
			sources
				.insert(
					Source::memory(std::format!(
						"pub fn main(s){{let n={{{expr}}};(#{{}},n)}}{tail}"
					))
					.unwrap(),
				)
				.unwrap();
			let err = domain
				.compile_session(&context, &mut sources, &mut Diagnostics::new(), 0, &[], &[])
				.err()
				.unwrap();
			assert_eq!(err.refusal, Some(reason));
		}
	}
}

// A copied byte must outlive the receiver without retaining its handle.
struct EndObservation {
	result: Value,
	live: usize,
	charged: usize,
}

std::thread_local! {
	static ENDS: RefCell<Option<std::vec::Vec<EndObservation>>> = const { RefCell::new(None) };
}

impl Store {
	pub(in crate::execution) fn observe_byte_option(&self, result: Value) {
		ENDS.with_borrow_mut(|ends| {
			if let Some(ends) = ends {
				ends.push(EndObservation {
					result,
					live: self.live_entries(),
					charged: self.payload_bytes(),
				});
			}
		});
	}
}

const WRAPPER: usize = size_of::<Value>();

fn exercise_end(
	program: &frontend::Program,
	limits: Limits,
	expected: core::result::Result<Option<u8>, ErrorKind>,
	exit: QueryExit,
	paused_after_read: Option<bool>,
	check: impl Fn(&[Observation], &[Read], &[EndObservation]),
) {
	use crate::execution::{code::MATCH_LITERAL_BYTES, execute::cancel_at_charge_for_test};
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let reuse = compile("pub fn main(){42}").unwrap();
	for sliced in [false, true] {
		if !sliced && matches!(exit, QueryExit::CancelPaused | QueryExit::DropPaused) {
			continue;
		}
		let mut store = Store::new(Limits {
			entries: limits.entries.max(1),
			..limits
		})
		.unwrap();
		let held = (limits.entries == 0).then(|| store.materialize_literal_bytes(&[], 0).unwrap());
		let mut executor = Executor::new().unwrap();
		TRACE.replace(Some(std::vec::Vec::new()));
		READS.replace(Some(std::vec::Vec::new()));
		ENDS.replace(Some(std::vec::Vec::new()));
		let entry = executor.prepare(program, &mut store, main, &[]).unwrap();
		if let QueryExit::Cancel(n) = exit {
			cancel_at_charge_for_test(Some(n));
		}
		let fuel = if let QueryExit::Fuel(n) = exit {
			n
		} else {
			200
		};
		let outcome = if sliced {
			let mut call = entry.start_sliced(fuel).unwrap();
			if let Some(after) = paused_after_read {
				assert!(matches!(
					call.resume(NonZeroUsize::MIN),
					SliceOutcome::Limited
				));
				assert_eq!(call.before_call(MATCH_LITERAL_BYTES), !after);
				assert_eq!(call.remaining_work(), fuel - 1);
				TRACE.with_borrow(|t| assert!(!t.as_ref().unwrap().is_empty()));
				READS.with_borrow(|r| assert_eq!(r.as_ref().unwrap().len(), usize::from(after)));
				ENDS.with_borrow(|w| assert_eq!(w.as_ref().unwrap().len(), usize::from(after)));
			}
			match exit {
				QueryExit::CancelPaused => Some(Err(call.cancel())),
				QueryExit::DropPaused => None,
				_ => loop {
					match call.resume(NonZeroUsize::MIN) {
						SliceOutcome::Limited => continue,
						SliceOutcome::Complete(root) => break Some(Ok(root)),
						SliceOutcome::Failed(err) => break Some(Err(err)),
					}
				},
			}
		} else {
			Some(entry.invoke(fuel))
		};
		cancel_at_charge_for_test(None);
		let ends = ENDS.take().unwrap();
		check(&TRACE.take().unwrap(), &READS.take().unwrap(), &ends);
		match outcome {
			Some(Ok(root)) => {
				let byte = expected.unwrap();
				let result = store.import(&root).unwrap();
				assert_eq!(result, ends.last().unwrap().result);
				assert_eq!(
					store.variant_parts(result).unwrap(),
					(
						Type::Option,
						byte.is_some(),
						byte.map(|b| Value::U64(u64::from(b)))
					)
				);
				assert_eq!((store.live_entries(), store.payload_bytes()), (1, WRAPPER));
				store.root_release(root).unwrap();
			}
			Some(Err(failure)) => {
				assert!(failure.cleanup_error.is_none());
				assert_eq!(expected, Err(failure.error.kind), "sliced={sliced}");
				if failure.error.kind == ErrorKind::Panic {
					assert!(failure.error.location.is_some());
				}
			}
			None => assert!(matches!(exit, QueryExit::DropPaused)),
		}
		if let Some(leaf) = held {
			store.release(leaf).unwrap();
		}
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		let root = executor
			.invoke(
				&reuse,
				&mut store,
				reuse.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				10,
			)
			.unwrap();
		assert_eq!(store.import(&root).unwrap(), Value::I64(42));
		store.root_release(root).unwrap();
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

fn check_end_peak(t: &[Observation], r: &[Read], w: &[EndObservation], bytes: &[u8], count: usize) {
	let cost = count * bytes.len();
	assert_eq!((t.len(), r.len(), w.len()), (count, 1, 1));
	check_query_leaf(&t[count - 1], &r[0], bytes, count, cost);
	assert_eq!((w[0].live, w[0].charged), (count + 1, cost + WRAPPER));
}

fn check_end_limits(method: &str, text: &str, bytes: &[u8]) {
	let program = compile(&std::format!(r#"pub fn main(){{b"{text}".{method}()}}"#)).unwrap();
	let n = bytes.len();
	let peak = Limits {
		entries: 2,
		bytes: n + WRAPPER,
	};
	let byte = if method == "first" {
		bytes.first()
	} else {
		bytes.last()
	};
	exercise_end(
		&program,
		peak,
		Ok(byte.copied()),
		QueryExit::Run,
		None,
		|t, r, w| check_end_peak(t, r, w, bytes, 1),
	);
	for (limits, receiver) in [
		(Limits { entries: 0, ..peak }, false),
		(
			Limits {
				bytes: n.saturating_sub(1),
				..peak
			},
			false,
		),
		(Limits { entries: 1, ..peak }, true),
		(
			Limits {
				bytes: peak.bytes - 1,
				..peak
			},
			true,
		),
	] {
		if n == 0 && limits.bytes == 0 {
			continue;
		}
		exercise_end(
			&program,
			limits,
			Err(ErrorKind::StoreCapacity),
			QueryExit::Run,
			None,
			|t, r, w| {
				assert!(w.is_empty());
				if receiver {
					assert_eq!((t.len(), r.len()), (1, 1));
					check_query_leaf(&t[0], &r[0], bytes, 1, n);
				} else {
					assert!(t.is_empty() && r.is_empty());
				}
			},
		);
	}
}

fn check_end_boundary(method: &str, tag: u32, after: bool, sibling: bool) {
	use crate::execution::code::{Op, BIND_LITERAL_BYTES, MATCH_LITERAL_BYTES};
	let count = 1 + usize::from(sibling);
	let prefix = if sibling { r#"let x=b"abc";"# } else { "" };
	let bind = 256 - usize::from(after);
	let filler = "1;".repeat(bind - usize::from(sibling));
	let program = compile(&std::format!(
		r#"pub fn main(){{{prefix}{filler}b"abc".{method}()}}"#
	))
	.unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let f = program.code.function(main).unwrap();
	for pc in 0..=bind + 2 {
		assert_eq!(f.cached_ref(pc).unwrap().charged, pc == 0 || pc == 257);
	}
	let Op::Call {
		function: BIND_LITERAL_BYTES,
		out: slot,
		args_start,
		args_len: 0,
	} = f.operation(bind).unwrap()
	else {
		panic!("missing receiver")
	};
	let start = args_start as usize;
	assert_eq!(
		&f.args[start..start + 2],
		&[3, u32::from_le_bytes(*b"abc\0")]
	);
	let Op::Call {
		function: MATCH_LITERAL_BYTES,
		args_start,
		args_len: 1,
		out,
	} = f.operation(bind + 1).unwrap()
	else {
		panic!("missing read")
	};
	assert_ne!(out, slot);
	let start = args_start as usize;
	assert_eq!(&f.args[start..start + 2], &[slot, tag]);
	assert!(matches!(f.operation(bind+2).unwrap(),Op::Release{value} if value==slot));
	let limits = Limits {
		entries: count + 1,
		bytes: count * 3 + WRAPPER,
	};
	for (exit, error) in [
		(QueryExit::Fuel(0), ErrorKind::FuelExhausted),
		(QueryExit::Cancel(0), ErrorKind::Cancelled),
	] {
		exercise_end(&program, limits, Err(error), exit, None, |t, r, w| {
			assert!(t.is_empty() && r.is_empty() && w.is_empty())
		});
	}
	let expected = Some(if method == "first" { b'a' } else { b'c' });
	for (exit, want) in [
		(QueryExit::Run, Ok(expected)),
		(QueryExit::Fuel(1), Err(ErrorKind::FuelExhausted)),
		(QueryExit::Cancel(1), Err(ErrorKind::Cancelled)),
		(QueryExit::CancelPaused, Err(ErrorKind::Cancelled)),
		(QueryExit::DropPaused, Err(ErrorKind::Cancelled)),
	] {
		exercise_end(&program, limits, want, exit, Some(after), |t, r, w| {
			assert_eq!(t.len(), count);
			if after || want.is_ok() {
				check_end_peak(t, r, w, b"abc", count);
			} else {
				assert!(r.is_empty() && w.is_empty());
			}
		});
	}
}

fn check_end_reads() {
	use crate::execution::code::{FIRST_BYTE_TAG, LAST_BYTE_TAG};
	for (method, tag) in [("first", FIRST_BYTE_TAG), ("last", LAST_BYTE_TAG)] {
		for n in (0..=9).chain([4095, 4096, 4097]) {
			let text = "a".repeat(n);
			check_end_limits(method, &text, text.as_bytes());
		}
		for b in [0u8, 128, 255] {
			check_end_limits(method, &std::format!(r"\x{b:02x}"), &[b]);
		}
		for after in [false, true] {
			for sibling in [false, true] {
				check_end_boundary(method, tag, after, sibling);
			}
		}
		let mut program = compile(&std::format!(r#"pub fn main(){{b"abc".{method}()}}"#)).unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		program.code.corrupt_byte_read_for_test(main);
		exercise_end(
			&program,
			Limits::default(),
			Err(ErrorKind::InvalidCode),
			QueryExit::Run,
			None,
			|t, r, w| {
				assert_eq!(t.len(), 1);
				assert!(r.is_empty() && w.is_empty());
			},
		);
	}
	check_end_siblings();
	check_end_contexts();
}

fn check_end_siblings() {
	let saved = compile(r#"pub fn main(){let x=b"abc";let end=x.last();x.push(1);end}"#).unwrap();
	for (bytes, want) in [
		(WRAPPER + 8, Ok(Some(b'c'))),
		(WRAPPER + 7, Err(ErrorKind::StoreCapacity)),
	] {
		exercise_end(
			&saved,
			Limits { entries: 2, bytes },
			want,
			QueryExit::Run,
			None,
			|t, r, w| check_end_peak(t, r, w, b"abc", 1),
		);
	}
	let cloned =
		compile(r#"pub fn main(){let x=b"";let y=x.clone();x.push(255);y.first()}"#).unwrap();
	exercise_end(
		&cloned,
		Limits {
			entries: 3,
			bytes: 8 + WRAPPER,
		},
		Ok(None),
		QueryExit::Run,
		None,
		|t, r, w| {
			assert_eq!((t.len(), r.len(), w.len()), (2, 3, 1));
			for read in &r[..2] {
				check_query_leaf(&t[0], read, b"", 1, 0);
			}
			assert_eq!((t[1].live, t[1].capacity, t[1].charged), (2, 0, 0));
			assert_ne!(t[0].handle, t[1].handle);
			assert_eq!(r[2].handle, t[1].handle);
			assert_eq!((r[2].live, r[2].len, r[2].charged), (2, 0, 8));
			assert_eq!((w[0].live, w[0].charged), (3, 8 + WRAPPER));
		},
	);
	let repeated=compile(r#"pub fn main(){false && b"".first().unwrap()==1u64;let i=0;while i<3{b"abc".last();i+=1;}b"abc".first()}"#).unwrap();
	exercise_end(
		&repeated,
		Limits {
			entries: 2,
			bytes: 3 + WRAPPER,
		},
		Ok(Some(97)),
		QueryExit::Run,
		None,
		|t, r, w| {
			assert_eq!((t.len(), r.len(), w.len()), (4, 4, 4));
			for i in 0..4 {
				check_query_leaf(&t[i], &r[i], b"abc", 1, 3);
				assert_eq!((w[i].live, w[i].charged), (2, 3 + WRAPPER));
			}
		},
	);
	let panic = compile(r#"pub fn main(){(b"a".first(),b"".last().unwrap())}"#).unwrap();
	for (limits, want, results) in [
		(Limits::default(), ErrorKind::Panic, 2),
		(
			Limits {
				entries: 2,
				bytes: 2 * WRAPPER,
			},
			ErrorKind::StoreCapacity,
			1,
		),
	] {
		exercise_end(
			&panic,
			limits,
			Err(want),
			QueryExit::Run,
			None,
			|t, r, w| {
				assert_eq!((t.len(), r.len(), w.len()), (2, 2, results));
				check_query_leaf(&t[0], &r[0], b"a", 1, 1);
				check_query_leaf(&t[1], &r[1], b"", 2, WRAPPER);
				if results == 2 {
					assert_eq!((w[1].live, w[1].charged), (3, 2 * WRAPPER));
				}
			},
		);
	}
}

fn check_end_contexts() {
	use crate::execution::domain::ProgramDomain;
	let context = Context::with_default_modules().unwrap();
	for (body, reason) in [
		(r#"b"abc".first()"#, Refusal::ByteStr),
		(r#"let x=b"";x.last()"#, Refusal::ByteStr),
	] {
		for helper in [false, true] {
			let (expr, tail) = if helper {
				("f()", std::format!("fn f(){{{body}}}"))
			} else {
				(body, std::string::String::new())
			};
			let mut sources = Sources::new();
			sources
				.insert(Source::memory(std::format!("pub fn main(s){{{expr}}}{tail}")).unwrap())
				.unwrap();
			let err = frontend::compile(&mut sources, &Context::new(), &mut Diagnostics::new(), 1)
				.err()
				.unwrap();
			assert_eq!(err.refusal, Some(Refusal::ByteStr));
			let mut domain = ProgramDomain::new(
				Default::default(),
				Default::default(),
				context.execution_runtime().unwrap(),
			)
			.unwrap();
			let mut sources = Sources::new();
			sources
				.insert(
					Source::memory(std::format!(
						"pub fn main(s){{let n={{{expr}}};(#{{}},n)}}{tail}"
					))
					.unwrap(),
				)
				.unwrap();
			let err = domain
				.compile_session(&context, &mut sources, &mut Diagnostics::new(), 0, &[], &[])
				.err()
				.unwrap();
			assert_eq!(err.refusal, Some(reason));
		}
	}
}

fn exercise_index(
	program: &frontend::Program,
	limits: Limits,
	expected: core::result::Result<Value, ErrorKind>,
	exit: QueryExit,
	pause: Option<bool>,
	diagnostic: Option<(&str, &str, &str)>,
	check: impl Fn(&[Observation], &[Read]),
) {
	use crate::execution::execute::cancel_at_charge_for_test;
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let reuse = compile("pub fn main(){42}").unwrap();
	for sliced in [false, true] {
		if !sliced && matches!(exit, QueryExit::CancelPaused | QueryExit::DropPaused) {
			continue;
		}
		let mut store = Store::new(Limits {
			entries: limits.entries.max(1),
			..limits
		})
		.unwrap();
		let held = (limits.entries == 0).then(|| store.materialize_literal_bytes(&[], 0).unwrap());
		let mut executor = Executor::new().unwrap();
		TRACE.replace(Some(std::vec::Vec::new()));
		READS.replace(Some(std::vec::Vec::new()));
		let entry = executor.prepare(program, &mut store, main, &[]).unwrap();
		let fuel = if let QueryExit::Fuel(n) = exit {
			n
		} else {
			200
		};
		if let QueryExit::Cancel(n) = exit {
			cancel_at_charge_for_test(Some(n));
		}
		let result = if sliced {
			let mut call = entry.start_sliced(fuel).unwrap();
			if let Some(after) = pause {
				assert!(matches!(
					call.resume(NonZeroUsize::MIN),
					SliceOutcome::Limited
				));
				assert_eq!(
					call.before_call(crate::execution::code::MATCH_LITERAL_BYTES),
					!after
				);
				assert_eq!(call.remaining_work(), fuel - 1);
				TRACE.with_borrow(|trace| assert!(!trace.as_ref().unwrap().is_empty()));
				READS.with_borrow(|reads| {
					assert_eq!(reads.as_ref().unwrap().len(), usize::from(after))
				});
			}
			match exit {
				QueryExit::CancelPaused => Some(Err(call.cancel())),
				QueryExit::DropPaused => None,
				_ => loop {
					match call.resume(NonZeroUsize::MIN) {
						SliceOutcome::Limited => continue,
						SliceOutcome::Complete(root) => break Some(Ok(root)),
						SliceOutcome::Failed(failure) => break Some(Err(failure)),
					}
				},
			}
		} else {
			Some(entry.invoke(fuel))
		};
		cancel_at_charge_for_test(None);
		let trace = TRACE.take().unwrap();
		let reads = READS.take().unwrap();
		check(&trace, &reads);
		if let Some(result) = result {
			let actual = result
				.map(|root| {
					let value = store.import(&root).unwrap();
					store.root_release(root).unwrap();
					value
				})
				.map_err(|failure| {
					assert!(failure.cleanup_error.is_none());
					if let Some((source, extent, message)) = diagnostic {
						let at = failure.error.location.unwrap();
						let start = source.rfind(extent).unwrap();
						assert_eq!(
							(at.start as usize, at.end as usize),
							(start, start + extent.len())
						);
						assert_eq!(std::format!("{}", failure.message(program)), message);
					}
					failure.error.kind
				});
			assert_eq!(actual, expected, "sliced={sliced}");
		} else {
			assert!(matches!(exit, QueryExit::DropPaused));
		}
		if let Some(value) = held {
			store.release(value).unwrap();
		}
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		let root = executor
			.invoke(
				&reuse,
				&mut store,
				reuse.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				10,
			)
			.unwrap();
		assert_eq!(store.import(&root).unwrap(), Value::I64(42));
		store.root_release(root).unwrap();
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

fn check_index_boundary(after: bool, sibling: bool) {
	use crate::execution::code::{Op, BIND_LITERAL_BYTES, MATCH_LITERAL_BYTES};
	let count = 1 + usize::from(sibling);
	let prefix = if sibling { r#"let x=b"abc";"# } else { "" };
	let bind = 255 - usize::from(after);
	let filler = "1;".repeat(bind - usize::from(sibling));
	let program = compile(&std::format!(
		r#"pub fn main(){{{prefix}{filler}b"abc"[0]}}"#
	))
	.unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let f = program.code.function(main).unwrap();
	for pc in 0..=bind + 3 {
		assert_eq!(f.cached_ref(pc).unwrap().charged, pc == 0 || pc == 257);
	}
	let Op::Call {
		function: BIND_LITERAL_BYTES,
		out: slot,
		args_start,
		args_len: 0,
	} = f.operation(bind).unwrap()
	else {
		panic!("missing receiver")
	};
	let start = args_start as usize;
	assert_eq!(
		&f.args[start..start + 2],
		&[3, u32::from_le_bytes(*b"abc\0")]
	);
	let Op::Call {
		function: MATCH_LITERAL_BYTES,
		args_start,
		args_len: 2,
		out,
	} = f.operation(bind + 2).unwrap()
	else {
		panic!("missing read")
	};
	assert_ne!(out, slot);
	let start = args_start as usize;
	let Op::Literal {
		out: key,
		value: Value::I64(0),
	} = f.operation(bind + 1).unwrap()
	else {
		panic!("missing key")
	};
	assert_ne!(key, slot);
	assert_ne!(key, out);
	assert_eq!(
		&f.args[start..start + 3],
		&[slot, key, crate::execution::code::INDEX_TAG]
	);
	assert!(matches!(f.operation(bind+3).unwrap(),Op::Release{value} if value==slot));
	let limits = Limits {
		entries: count,
		bytes: count * 3,
	};
	for (exit, error) in [
		(QueryExit::Fuel(0), ErrorKind::FuelExhausted),
		(QueryExit::Cancel(0), ErrorKind::Cancelled),
	] {
		exercise_index(&program, limits, Err(error), exit, None, None, |t, r| {
			assert!(t.is_empty() && r.is_empty())
		});
	}
	let expected = Value::U64(97);
	for (exit, want) in [
		(QueryExit::Run, Ok(expected)),
		(QueryExit::Fuel(1), Err(ErrorKind::FuelExhausted)),
		(QueryExit::Cancel(1), Err(ErrorKind::Cancelled)),
		(QueryExit::CancelPaused, Err(ErrorKind::Cancelled)),
		(QueryExit::DropPaused, Err(ErrorKind::Cancelled)),
	] {
		exercise_index(&program, limits, want, exit, Some(after), None, |t, r| {
			assert_eq!(t.len(), count);
			if after || want.is_ok() {
				assert_eq!(r.len(), 1);
				check_query_leaf(&t[count - 1], &r[0], b"abc", count, count * 3);
			} else {
				assert!(r.is_empty());
			}
		});
	}
}

fn check_index_contexts() {
	use crate::execution::domain::ProgramDomain;
	let context = Context::with_default_modules().unwrap();
	for (body, reason) in [
		(r#"b"abc"[1]"#, Refusal::ByteStr),
		(r#"let x=b"abc";x[0]"#, Refusal::ByteStr),
	] {
		for helper in [false, true] {
			let (expr, tail) = if helper {
				("f()", std::format!("fn f(){{{body}}}"))
			} else {
				(body, std::string::String::new())
			};
			let mut sources = Sources::new();
			sources
				.insert(Source::memory(std::format!("pub fn main(s){{{expr}}}{tail}")).unwrap())
				.unwrap();
			let err = frontend::compile(&mut sources, &Context::new(), &mut Diagnostics::new(), 1)
				.err()
				.unwrap();
			assert_eq!(err.refusal, Some(Refusal::ByteStr));
			let mut domain = ProgramDomain::new(
				Default::default(),
				Default::default(),
				context.execution_runtime().unwrap(),
			)
			.unwrap();
			let mut sources = Sources::new();
			sources
				.insert(
					Source::memory(std::format!(
						"pub fn main(s){{let n={{{expr}}};(#{{}},n)}}{tail}"
					))
					.unwrap(),
				)
				.unwrap();
			let err = domain
				.compile_session(&context, &mut sources, &mut Diagnostics::new(), 0, &[], &[])
				.err()
				.unwrap();
			assert_eq!(err.refusal, Some(reason));
		}
	}
}

fn check_index_peak(text: &str, bytes: &[u8]) {
	let n = bytes.len();
	let program = compile(&std::format!(r#"pub fn main(){{((b"{text}"))[0]}}"#)).unwrap();
	let peak = Limits {
		entries: 1,
		bytes: n,
	};
	let expected = bytes
		.first()
		.map(|&v| Value::U64(u64::from(v)))
		.ok_or(ErrorKind::Panic);
	exercise_query(&program, peak, expected, QueryExit::Run, None, |t, r| {
		assert_eq!((t.len(), r.len()), (1, 1));
		check_query_leaf(&t[0], &r[0], bytes, 1, n);
	});
	for limits in [
		Some(Limits { entries: 0, ..peak }),
		n.checked_sub(1).map(|bytes| Limits { bytes, ..peak }),
	]
	.into_iter()
	.flatten()
	{
		exercise_query(
			&program,
			limits,
			Err(ErrorKind::StoreCapacity),
			QueryExit::Run,
			None,
			|t, r| assert!(t.is_empty() && r.is_empty()),
		);
	}
}

fn check_index_errors() {
	for text in ["", "abc"] {
		let n = text.len();
		for local in [false, true] {
			let lit = std::format!(r#"b"{text}""#);
			let decl = if local {
				std::format!("let x={lit};")
			} else {
				std::string::String::new()
			};
			let target = if local { "x" } else { &lit };
			for (key, kind, message, reads) in [
				(
					"1/0",
					ErrorKind::DivisionByZero,
					"Division by zero in `i64` division (`/`)",
					0,
				),
				(
					"9223372036854775807i64+1",
					ErrorKind::Overflow,
					"Numerical overflow in `i64` addition (`+`)",
					0,
				),
				(
					"0u64-1u64",
					ErrorKind::Overflow,
					"Numerical underflow in `u64` subtraction (`-`)",
					0,
				),
				(
					"-1",
					ErrorKind::IntegerCoercion,
					"Failed to convert value `-1` to integer `usize`",
					0,
				),
				(
					if n == 0 { "0" } else { "3" },
					ErrorKind::Panic,
					"Panicked: missing bytes slice",
					1,
				),
			] {
				let index = std::format!("{target}[{key}]");
				let source = std::format!("pub fn main(){{{decl}{index}}}");
				let extent = if matches!(kind, ErrorKind::Panic | ErrorKind::IntegerCoercion) {
					&index
				} else {
					key
				};
				exercise_index(
					&compile(&source).unwrap(),
					Limits {
						entries: 1,
						bytes: n,
					},
					Err(kind),
					QueryExit::Run,
					None,
					Some((&source, extent, message)),
					|t, r| {
						assert_eq!((t.len(), r.len()), (1, reads));
						assert_eq!((t[0].live, t[0].charged), (1, n));
						if reads == 1 {
							check_query_leaf(&t[0], &r[0], text.as_bytes(), 1, n);
						}
					},
				);
			}
		}
	}
}

fn check_byte_indexes() {
	check_index_contexts();
	check_index_errors();
	for n in (0..=9).chain([4095, 4096, 4097]) {
		let text = "a".repeat(n);
		check_index_peak(&text, text.as_bytes());
	}
	for byte in [0u8, 128, 255] {
		check_index_peak(&std::format!(r"\x{byte:02x}"), &[byte]);
	}
	for after in [false, true] {
		for sibling in [false, true] {
			check_index_boundary(after, sibling);
		}
	}
	// The helper starts above a live caller. Corrupt each slot to the
	// first index past its window as well as checking maximal words.
	for (function, source, words) in [
		("main", r#"pub fn main(){b"abc"[0]}"#, 3),
		(
			"read",
			r#"pub fn read(){b"abc"[0]} pub fn main(){read()}"#,
			2,
		),
	] {
		for word in 0..words {
			let mut program = compile(source).unwrap();
			let id = program.function(Hash::type_hash([function])).unwrap();
			program
				.code
				.corrupt_byte_index_for_test(id, word, function == "read");
			exercise_query(
				&program,
				Limits::default(),
				Err(ErrorKind::InvalidCode),
				QueryExit::Run,
				None,
				|t, r| {
					assert_eq!(t.len(), 1);
					assert!(r.is_empty());
				},
			);
		}
	}
	let repeat = compile(
		r#"pub fn main(){false && b""[0]==0u64;let i=0;while i<3{b"abc"[i];i+=1;}b"abc"[2]}"#,
	)
	.unwrap();
	exercise_query(
		&repeat,
		Limits {
			entries: 1,
			bytes: 3,
		},
		Ok(Value::U64(99)),
		QueryExit::Run,
		None,
		|t, r| {
			assert_eq!((t.len(), r.len()), (4, 4));
			for i in 0..4 {
				check_query_leaf(&t[i], &r[i], b"abc", 1, 3);
			}
		},
	);
	let fail = compile(r#"pub fn main(){let x=b"abc";(b"abc"[1],b""[0])}"#).unwrap();
	exercise_query(
		&fail,
		Limits {
			entries: 2,
			bytes: 6,
		},
		Err(ErrorKind::Panic),
		QueryExit::Run,
		None,
		|t, r| {
			assert_eq!((t.len(), r.len()), (3, 2));
			check_query_leaf(&t[1], &r[0], b"abc", 2, 6);
			check_query_leaf(&t[2], &r[1], b"", 2, 3);
		},
	);
	let saved = compile(r#"pub fn main(){let x=b"abc";let b=x[2];x.push(x[0]);b+x[3]}"#).unwrap();
	exercise_query(
		&saved,
		Limits {
			entries: 1,
			bytes: 8,
		},
		Ok(Value::U64(196)),
		QueryExit::Run,
		None,
		|t, r| {
			assert_eq!((t.len(), r.len()), (1, 3));
			for read in &r[..2] {
				check_query_leaf(&t[0], read, b"abc", 1, 3);
			}
			assert_eq!((r[2].handle, r[2].len, r[2].charged), (t[0].handle, 4, 8));
		},
	);
	let copied =
		compile(r#"pub fn main(){let s="hé";let y=s.into_bytes();let x=y.clone();x[1]}"#).unwrap();
	exercise_query(
		&copied,
		Limits::default(),
		Ok(Value::U64(195)),
		QueryExit::Run,
		None,
		|t, r| {
			assert_eq!((t.len(), r.len()), (2, 3));
			assert_ne!(t[0].handle, t[1].handle);
			for read in &r[..2] {
				assert_eq!((read.handle, read.charged), (t[0].handle, t[0].capacity));
			}
			// The moved String retains a slot but no payload.
			assert_eq!((t[0].live, t[0].charged), (2, t[0].capacity));
			check_query_leaf(&t[1], &r[2], "hé".as_bytes(), 3, t[0].capacity + 3);
		},
	);
}

fn check_byte_mutations() {
	check_mutation_limits();
	check_mutation_faults();
	for count in [1, 3] {
		for after in [false, true] {
			for sibling in [false, true] {
				check_mutation_boundary(count, after, sibling, false);
				if count == 3 && !after {
					check_mutation_boundary(count, after, sibling, true);
				}
			}
		}
		let body = if count == 1 { "x.clear()" } else { "x[0]=1" };
		for helper in [false, true] {
			let (name, source) = if helper {
				(
					"write",
					std::format!(
						r#"pub fn main(){{write()}} pub fn write(){{let x=b"abc";{body}}}"#
					),
				)
			} else {
				(
					"main",
					std::format!(r#"pub fn main(){{let x=b"abc";{body}}}"#),
				)
			};
			for word in 0..=count {
				for overlap in [false, true] {
					if overlap && word == count {
						continue;
					}
					let mut program = compile(&source).unwrap();
					let id = program.function(Hash::type_hash([name])).unwrap();
					program
						.code
						.corrupt_mutation_for_test(id, count, word, overlap);
					MUTATIONS.replace(Some(std::vec::Vec::new()));
					exercise_query(
						&program,
						one_slot(3),
						Err(ErrorKind::InvalidCode),
						QueryExit::Run,
						None,
						|t, r| {
							assert_eq!(t.len(), 1);
							assert!(r.is_empty());
						},
					);
					assert!(MUTATIONS.take().unwrap().is_empty());
				}
			}
		}
	}
}

fn mutations(
	body: &str,
	limits: Limits,
	expected: core::result::Result<Value, ErrorKind>,
	check: impl Fn(&[Observation], &[Read], &[Mutation]),
) {
	let source = std::format!("pub fn main(){{{body}}}");
	let program = compile(&source).unwrap_or_else(|e| panic!("{source}: {e:?}"));
	MUTATIONS.replace(Some(std::vec::Vec::new()));
	exercise_query(&program, limits, expected, QueryExit::Run, None, |t, r| {
		let events = MUTATIONS.replace(Some(std::vec::Vec::new())).unwrap();
		check(t, r, &events);
	});
	MUTATIONS.take();
}

fn check_mutation_limits() {
	use ErrorKind::StoreCapacity;
	for byte in [0, 128, 255] {
		let body = std::format!(r#"let x=b"abc";x[0]={byte};x[0]={byte};x[0]"#);
		mutations(&body, one_slot(3), Ok(Value::U64(byte)), |t, r, m| {
			assert_eq!((t.len(), r.len(), m.len()), (1, 1, 2));
			for (index, event) in m {
				assert_eq!(
					(*index, event.handle, event.capacity),
					(Some(0), t[0].handle, 3)
				);
				check_query_leaf(event, &r[0], &[byte as u8, 98, 99], 1, 3);
			}
		});
	}
	for (body, entries, bytes, n) in [
		(r#"let x=b"";x.clear()"#, 1, 0, 0),
		(r#"let x=b"abc";x[0]=1"#, 1, 3, 0),
		(r#"let x=b"abc";let c=x.clone();c.clear()"#, 2, 6, 1),
		(
			r#"let x=b"abc";let c=x.clone();let d=c.clone();d[0]=1"#,
			3,
			9,
			2,
		),
		(
			r#"let s=String::with_capacity(42);s.push('a');let x=s.into_bytes();x[0]=1"#,
			2,
			42,
			0,
		),
	] {
		mutations(
			body,
			Limits { entries, bytes },
			Ok(Value::Unit),
			|t, _, m| {
				assert_eq!((t.len(), m.len()), (n + 1, 1));
				let event = &m[0].1;
				assert_eq!((event.live, event.charged), (entries, bytes));
				assert_eq!((event.handle, event.capacity), (t[n].handle, t[n].capacity));
				for earlier in &t[..n] {
					assert_ne!(event.handle, earlier.handle);
				}
			},
		);
		for limits in [
			Some(Limits {
				entries: entries - 1,
				bytes,
			}),
			bytes.checked_sub(1).map(|bytes| Limits { entries, bytes }),
		]
		.into_iter()
		.flatten()
		{
			mutations(body, limits, Err(StoreCapacity), |_, _, m| {
				assert!(m.is_empty())
			});
		}
	}
	for (text, capacity) in [("", 0), ("abc", 3)] {
		let body = std::format!(r#"let x=b"{text}";x.clear();x.clear();x.push(128);x[0]"#);
		let peak = if capacity == 0 { 8 } else { capacity };
		mutations(&body, one_slot(peak), Ok(Value::U64(128)), |t, r, m| {
			assert_eq!((t.len(), m.len(), r.len()), (1, 2, 1));
			assert_eq!(t[0].bytes, text.as_bytes());
			for (index, event) in m {
				assert_eq!(
					(*index, event.handle, event.capacity),
					(None, t[0].handle, capacity)
				);
				assert!(event.bytes.is_empty());
				assert_eq!((event.live, event.charged), (1, capacity));
			}
			assert_eq!(
				(r[0].handle, r[0].live, r[0].charged, r[0].len),
				(t[0].handle, 1, peak, 1)
			);
		});
	}
	mutations(
		r#"let x=b"";x.clear();x.push(128)"#,
		one_slot(7),
		Err(StoreCapacity),
		|_, _, m| {
			assert_eq!((m.len(), m[0].1.live, m[0].1.charged), (1, 1, 0));
		},
	);
	mutations(
		r#"let x=b"abc";x.push(1);x.clear();x.push(2);x[0]"#,
		one_slot(8),
		Ok(Value::U64(2)),
		|t, r, m| {
			assert_eq!((m.len(), m[0].1.capacity, m[0].1.charged), (1, 8, 8));
			assert_eq!((r[0].handle, r[0].charged), (t[0].handle, 8));
		},
	);
	mutations(
		r#"let x=b"abc";x.clear();let y=x.clone();y.len()"#,
		Limits {
			entries: 2,
			bytes: 3,
		},
		Ok(Value::U64(0)),
		|t, _, m| {
			assert_eq!(
				(t.len(), m.len(), t[1].capacity, t[1].charged),
				(2, 1, 0, 3)
			);
		},
	);
	mutations(
		r#"let x=b"abc";let c=x.clone();let saved=x[0];x[0]=255;c.clear();saved+x[0]+c.len()"#,
		Limits {
			entries: 2,
			bytes: 6,
		},
		Ok(Value::U64(352)),
		|t, _, m| {
			assert_eq!((m.len(), t.len()), (2, 2));
			for i in 0..2 {
				assert_eq!(m[i].1.handle, t[i].handle);
				assert_eq!((m[i].1.live, m[i].1.charged), (2, 6));
			}
			assert_ne!(t[0].handle, t[1].handle);
		},
	);
	mutations(
		r#"let x=b"abc";let c=x.clone();x[0]=255;c[0]"#,
		Limits {
			entries: 2,
			bytes: 6,
		},
		Ok(Value::U64(97)),
		|t, r, m| {
			assert_eq!(m[0].1.handle, t[0].handle);
			assert_eq!(r.last().unwrap().handle, t[1].handle);
		},
	);
}

fn check_mutation_faults() {
	use ErrorKind::{DivisionByZero, IndexOutOfBounds, IntegerCoercion, Overflow, Panic};
	for (body, extent, kind, message, writes) in [
		(
			"x[1/0]=2/0",
			"1/0",
			DivisionByZero,
			"Division by zero in `i64` division (`/`)",
			0,
		),
		(
			"x[-1]=1/0",
			"1/0",
			DivisionByZero,
			"Division by zero in `i64` division (`/`)",
			0,
		),
		(
			"x[-1]=256",
			"x[-1]=256",
			IntegerCoercion,
			"Failed to convert value `-1` to integer `usize`",
			0,
		),
		(
			"x[3]=256",
			"x[3]=256",
			IntegerCoercion,
			"Failed to convert value `256` to integer `u8`",
			0,
		),
		(
			"x[3]=0",
			"x[3]=0",
			IndexOutOfBounds,
			"Index out of bounds, the length is `3` but the index is `3`",
			0,
		),
		(
			"x[9223372036854775807i64+1]=0",
			"9223372036854775807i64+1",
			Overflow,
			"Numerical overflow in `i64` addition (`+`)",
			0,
		),
		(
			"x[0]=0u64-1u64",
			"0u64-1u64",
			Overflow,
			"Numerical underflow in `u64` subtraction (`-`)",
			0,
		),
		(
			"x.clear();x[0]",
			"x[0]",
			Panic,
			"Panicked: missing bytes slice",
			1,
		),
		(
			"x.clear();x[0]=1",
			"x[0]=1",
			IndexOutOfBounds,
			"Index out of bounds, the length is `0` but the index is `0`",
			1,
		),
		(
			"(x[0]=1,1/0)",
			"1/0",
			DivisionByZero,
			"Division by zero in `i64` division (`/`)",
			1,
		),
		(
			"(1/0,x[0]=1)",
			"1/0",
			DivisionByZero,
			"Division by zero in `i64` division (`/`)",
			0,
		),
	] {
		let source = std::format!(r#"pub fn main(){{let x=b"abc";{body}}}"#);
		MUTATIONS.replace(Some(std::vec::Vec::new()));
		exercise_index(
			&compile(&source).unwrap(),
			one_slot(3),
			Err(kind),
			QueryExit::Run,
			None,
			Some((&source, extent, message)),
			|t, _| {
				assert_eq!(t.len(), 1);
				assert_eq!(
					MUTATIONS.replace(Some(std::vec::Vec::new())).unwrap().len(),
					writes
				);
			},
		);
		MUTATIONS.take();
	}
}

fn check_mutation_boundary(count: usize, after: bool, sibling: bool, fail: bool) {
	use crate::execution::code::{Op, BIND_LITERAL_BYTES, CLEAR_TAG, MATCH_LITERAL_BYTES, SET_TAG};
	let pc = 257 - usize::from(after);
	let bind = pc - count;
	let prefix = if sibling { r#"let y=b"abc";"# } else { "" };
	let filler = "1;".repeat(bind - usize::from(sibling));
	let body = if count == 1 {
		"x.clear();x.len()"
	} else if fail {
		"x[3]=128;x.len()"
	} else {
		"x[0]=128;x.len()"
	};
	let source = std::format!(r#"pub fn main(){{{prefix}{filler}let x=b"abc";{body}}}"#);
	let program = compile(&source).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let f = program.code.function(main).unwrap();
	for i in 0..=257 {
		assert_eq!(f.cached_ref(i).unwrap().charged, i == 0 || i == 257);
	}
	let Op::Call {
		function: BIND_LITERAL_BYTES,
		out: slot,
		..
	} = f.operation(bind).unwrap()
	else {
		panic!("missing local")
	};
	let Op::Call {
		function: MATCH_LITERAL_BYTES,
		args_len,
		args_start,
		out,
	} = f.operation(pc).unwrap()
	else {
		panic!("missing mutation")
	};
	assert_eq!(args_len as usize, count);
	let words = &f.args[args_start as usize..][..=count];
	assert_eq!(words[0], slot);
	assert!(!words[..count].contains(&out));
	if count == 1 {
		assert_eq!(words[1], CLEAR_TAG);
	} else {
		assert_eq!(words[3], SET_TAG);
		for (i, n) in [(1, if fail { 3 } else { 0 }), (2, 128)] {
			assert!(
				matches!(f.operation(bind+i).unwrap(),Op::Literal{out,value:Value::I64(v)} if out==words[i] && v==n)
			);
		}
	}
	let entries = 1 + usize::from(sibling);
	let limits = Limits {
		entries,
		bytes: 3 * entries,
	};
	let completed = if fail {
		Err(ErrorKind::IndexOutOfBounds)
	} else {
		Ok(Value::U64(if count == 1 { 0 } else { 3 }))
	};
	let check = |changed: bool| {
		TRACE.with_borrow(|trace| {
			MUTATIONS.with_borrow(|events| {
				let t = trace.as_ref().unwrap();
				let m = events.as_ref().unwrap();
				assert_eq!(t.len(), entries);
				assert_eq!(m.len(), usize::from(changed));
				{
					let original = &t[entries - 1];
					assert_eq!(original.bytes, b"abc");
					assert_eq!((original.live, original.charged), (entries, 3 * entries));
					if changed {
						let (index, event) = &m[0];
						assert_eq!(event.handle, original.handle);
						assert_eq!(
							(event.capacity, event.live, event.charged),
							(3, entries, 3 * entries)
						);
						assert_eq!(*index, (count == 3).then_some(0));
						assert_eq!(
							event.bytes.as_slice(),
							if count == 1 { &[][..] } else { &[128, 98, 99] }
						);
					}
				}
			})
		});
	};
	for (exit, result, bound, changed) in [
		(
			QueryExit::Fuel(0),
			Err(ErrorKind::FuelExhausted),
			false,
			false,
		),
		(
			QueryExit::Cancel(0),
			Err(ErrorKind::Cancelled),
			false,
			false,
		),
		(
			QueryExit::Fuel(1),
			Err(ErrorKind::FuelExhausted),
			true,
			after,
		),
		(QueryExit::Cancel(1), Err(ErrorKind::Cancelled), true, after),
		(QueryExit::Run, completed, true, !fail),
	] {
		MUTATIONS.replace(Some(std::vec::Vec::new()));
		exercise_query(&program, limits, result, exit, None, |t, _| {
			assert_eq!(t.len(), if bound { entries } else { 0 });
			assert_eq!(
				MUTATIONS.replace(Some(std::vec::Vec::new())).unwrap().len(),
				usize::from(changed)
			);
		});
		MUTATIONS.take();
	}
	let reuse = compile("pub fn main(){42}").unwrap();
	for exit in [
		QueryExit::Run,
		QueryExit::CancelPaused,
		QueryExit::DropPaused,
	] {
		let mut executor = Executor::new().unwrap();
		let mut store = Store::new(limits).unwrap();
		MUTATIONS.replace(Some(std::vec::Vec::new()));
		TRACE.replace(Some(std::vec::Vec::new()));
		let entry = executor.prepare(&program, &mut store, main, &[]).unwrap();
		let mut call = entry.start_sliced(10).unwrap();
		assert!(matches!(
			call.resume(NonZeroUsize::MIN),
			SliceOutcome::Limited
		));
		assert_eq!(call.remaining_work(), 9);
		assert_eq!(call.before_call(MATCH_LITERAL_BYTES), !after);
		check(after);
		match exit {
			QueryExit::DropPaused => drop(call),
			QueryExit::CancelPaused => {
				let error = call.cancel();
				drop(call);
				assert!(error.cleanup_error.is_none());
				assert_eq!(error.error.kind, ErrorKind::Cancelled);
			}
			_ => match call.resume(NonZeroUsize::MIN) {
				SliceOutcome::Complete(root) => {
					drop(call);
					assert_eq!(Ok(store.import(&root).unwrap()), completed);
					store.root_release(root).unwrap();
				}
				SliceOutcome::Failed(failure) => {
					drop(call);
					assert!(failure.cleanup_error.is_none());
					assert_eq!(Err(failure.error.kind), completed);
				}
				SliceOutcome::Limited => panic!("unexpected extra charge"),
			},
		}
		check(after || (!fail && matches!(exit, QueryExit::Run)));
		TRACE.take();
		MUTATIONS.take();
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		let root = executor
			.invoke(
				&reuse,
				&mut store,
				reuse.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				10,
			)
			.unwrap();
		assert_eq!(store.import(&root).unwrap(), Value::I64(42));
		store.root_release(root).unwrap();
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

fn check_shared_bytes() {
	check_shared_lifetimes();
	check_shared_returns();
	for sibling in [false, true] {
		for stage in 0..=2 {
			check_shared_boundary(stage, sibling, false);
			if stage < 2 {
				check_shared_boundary(stage, sibling, true);
			}
		}
	}
	for writer in ["x", "y", "z"] {
		let source = std::format!(
			r#"pub fn main(){{let x=b"abc";let y=x;let z=y;{writer}.push(68);x[0]=99;y.clear();z.push(65);x[0]}}"#
		);
		let program = compile(&source).unwrap();
		for (bytes, expected) in [(8, Ok(Value::U64(65))), (7, Err(ErrorKind::StoreCapacity))] {
			PUSHES.replace(Some(std::vec::Vec::new()));
			MUTATIONS.replace(Some(std::vec::Vec::new()));
			exercise_query(
				&program,
				one_slot(bytes),
				expected,
				QueryExit::Run,
				None,
				|t, r| {
					let pushes = PUSHES.replace(Some(std::vec::Vec::new())).unwrap();
					let writes = MUTATIONS.replace(Some(std::vec::Vec::new())).unwrap();
					assert_eq!(t.len(), 1);
					let handle = t[0].handle;
					let check = |event: &Observation, contents: &[u8], capacity| {
						assert_eq!((event.handle, event.live, event.owners), (handle, 1, 3));
						assert_eq!(event.bytes, contents);
						assert_eq!((event.charged, event.capacity), (capacity, capacity));
					};
					if bytes == 7 {
						// Snapshot before terminal cleanup. No successful push or write.
						assert!(r.is_empty() && writes.is_empty());
						assert_eq!(pushes.len(), 1);
						assert!(!pushes[0].0);
						check(&pushes[0].1, b"abc", 3);
					} else {
						assert_eq!((pushes.len(), writes.len()), (2, 2));
						assert!(pushes.iter().all(|p| p.0));
						check(&pushes[0].1, b"abcD", 8);
						assert_eq!((writes[0].0, writes[1].0), (Some(0), None));
						check(&writes[0].1, b"cbcD", 8);
						check(&writes[1].1, b"", 8);
						check(&pushes[1].1, b"A", 8);
						assert_eq!(r.last().unwrap().handle, handle);
					}
				},
			);
			MUTATIONS.take();
			PUSHES.take();
		}
	}

	for (body, entries, bytes, length) in [
		(r#"let x=b"";let y=x;y.push(65);x.len()"#, 1, 8, 1),
		(
			r#"let x=b"abc";let y=x;let c=y.clone();let z=c;z[0]=88;y.push(68);c.len()"#,
			2,
			11,
			3,
		),
		(
			r#"let x=b"abc";let y=x;y.push(68);let c=x.clone();let z=c;x.clear();z.len()"#,
			2,
			12,
			4,
		),
		(
			r#"let x=b"abc";let y=x;x.clear();let c=y.clone();let z=c;y.push(68);z.len()"#,
			2,
			3,
			0,
		),
		(
			r#"let x=b"abc";let c=x.clone();let y=c;y.clear();x.len()"#,
			2,
			6,
			3,
		),
		(
			r#"let s=String::with_capacity(42);s.push('a');let x=s.into_bytes();let y=x;y.clear();y.push(65);x.len()"#,
			2,
			42,
			1,
		),
	] {
		mutations(
			body,
			Limits { entries, bytes },
			Ok(Value::U64(length)),
			|t, r, _| {
				let read = r.last().unwrap();
				assert_eq!((read.live, read.charged), (entries, bytes));
				if t.len() == 2 {
					assert_ne!(t[0].handle, t[1].handle);
					assert_eq!(t[1].capacity, t[1].bytes.len());
					assert_eq!(read.handle, t[usize::from(bytes != 6)].handle);
				} else {
					assert_eq!(t.len(), 1);
					assert_eq!(read.handle, t[0].handle);
				}
			},
		);
		for limits in [
			Limits {
				entries: entries - 1,
				bytes,
			},
			Limits {
				entries,
				bytes: bytes - 1,
			},
		] {
			mutations(body, limits, Err(ErrorKind::StoreCapacity), |_, _, _| {});
		}
	}
	for (tail, error, events) in [
		("y.push(y)", ErrorKind::Type, 0),
		("y.push(256)", ErrorKind::IntegerCoercion, 0),
		(r#"y.push("a")"#, ErrorKind::Type, 0),
		("y.push(1/0)", ErrorKind::DivisionByZero, 0),
		("y[-1]", ErrorKind::IntegerCoercion, 0),
		("y.clear();x[0]", ErrorKind::Panic, 1),
		("y[0]=256", ErrorKind::IntegerCoercion, 0),
		("y[3]=0", ErrorKind::IndexOutOfBounds, 0),
		("y[1/0]=0", ErrorKind::DivisionByZero, 0),
		("y[0]=1/0", ErrorKind::DivisionByZero, 0),
		("(y.clear(),1/0)", ErrorKind::DivisionByZero, 1),
		("(1/0,y.clear())", ErrorKind::DivisionByZero, 0),
	] {
		let body = std::format!(r#"let x=b"abc";let y=x;{tail}"#);
		PUSHES.replace(Some(std::vec::Vec::new()));
		mutations(&body, Limits::default(), Err(error), |t, _, m| {
			assert_eq!((t.len(), m.len()), (1, events));
			PUSHES.with_borrow(|v| assert!(v.as_ref().unwrap().is_empty()));
		});
		PUSHES.take();
	}
}

fn check_shared_lifetimes() {
	for clone_first in [true, false] {
		let mut store = Store::new(Limits {
			entries: 2,
			bytes: 6,
		})
		.unwrap();
		let source = store.materialize_literal_bytes(&[0x636261], 3).unwrap();
		store.retain(source).unwrap();
		let alias = source;
		let copy = store.clone_local_bytes(alias).unwrap();
		store.retain(copy).unwrap();
		// Each group has two owners and an independent three-byte leaf.
		store.set_local_byte(alias, 0, 90).unwrap();
		assert_eq!(store.local_bytes(source).unwrap().as_slice(), b"Zbc");
		assert_eq!(store.local_bytes(copy).unwrap().as_slice(), b"abc");
		let (first, last) = if clone_first {
			(copy, source)
		} else {
			(source, copy)
		};
		for value in [first, last] {
			assert_eq!(store.test_strong(value), 2);
			store.release(value).unwrap();
			assert_eq!(store.test_strong(value), 1);
			assert_eq!((store.live_entries(), store.payload_bytes()), (2, 6));
		}
		store.release(first).unwrap();
		assert_eq!(
			store.local_bytes(first).unwrap_err().kind,
			ErrorKind::InvalidHandle
		);
		assert_eq!((store.live_entries(), store.payload_bytes()), (1, 3));
		assert_eq!(
			store.local_bytes(last).unwrap().as_slice(),
			if clone_first { b"Zbc" } else { b"abc" }
		);
		store.release(last).unwrap();
		assert_eq!(
			store.local_bytes(last).unwrap_err().kind,
			ErrorKind::InvalidHandle
		);
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
	for (body, n, events) in [
		(
			r#"let x=b"abc";{let y=x;y[0]=90;};x.clear();x.len()"#,
			0,
			&[2, 1][..],
		),
		(r#"let x=b"abc";let x=x;let y=x;y[0]=90;x[0]"#, 90, &[3][..]),
		(
			r#"let x=b"abc";let i=0;while i<2{let y=x;y[0]=i;i+=1;}x[0]"#,
			1,
			&[2, 2][..],
		),
	] {
		mutations(body, one_slot(3), Ok(Value::U64(n)), |t, r, m| {
			assert_eq!(t.len(), 1);
			assert_eq!(m.len(), events.len());
			for ((_, e), &owners) in m.iter().zip(events) {
				assert_eq!(
					(e.owners, e.handle, e.live, e.charged),
					(owners, t[0].handle, 1, 3)
				);
			}
			assert_eq!(r.last().unwrap().handle, t[0].handle);
		});
	}
	mutations(
		r#"let i=0;while i<2{let x=b"abc";let y=x;y.clear();i+=1;}i"#,
		one_slot(3),
		Ok(Value::I64(2)),
		|t, _, m| {
			assert_eq!((t.len(), m.len()), (2, 2));
			assert_ne!(t[0].handle, t[1].handle);
			for i in 0..2 {
				assert_eq!(m[i].1.handle, t[i].handle);
			}
		},
	);
}

fn check_shared_returns() {
	use frontend::byte_returns::INVALIDATE_DIRECT;
	for (body, reason, span, limits) in [
		(
			r#"let x=b"abc";let y=x;y"#,
			Refusal::ByteStr,
			r#"b"abc""#,
			one_slot(3),
		),
		(
			r#"let x=b"abc";let c=x.clone();let y=c;y"#,
			Refusal::ByteStr,
			r#"b"abc""#,
			Limits {
				entries: 2,
				bytes: 6,
			},
		),
		(
			r#"let s="abc";let x=s.into_bytes();let y=x;return y;"#,
			Refusal::Method,
			"s.into_bytes()",
			Limits {
				entries: 2,
				bytes: 3,
			},
		),
	] {
		let source = std::format!("pub fn main(){{{body}}}");
		let file = || {
			let mut sources = Sources::new();
			sources.insert(Source::memory(&source).unwrap()).unwrap();
			frontend::compile_file(
				&mut sources,
				&Context::with_default_modules().unwrap(),
				&mut Diagnostics::new(),
				1,
			)
		};
		INVALIDATE_DIRECT.set(true);
		let err = file().err().unwrap();
		assert!(!INVALIDATE_DIRECT.get());
		assert_eq!(err.refusal, Some(reason));
		let loc = err.location.unwrap();
		assert_eq!(&source[loc.start as usize..loc.end as usize], span);
		let program = file().unwrap().0;
		for sliced in [false, true] {
			let mut executor = Executor::new().unwrap();
			let mut store = Store::new(limits).unwrap();
			TRACE.replace(Some(std::vec::Vec::new()));
			READS.replace(Some(std::vec::Vec::new()));
			let entry = executor
				.prepare_file_result(&program, &mut store, program.byte_file_main.unwrap(), &[])
				.unwrap();
			entry
				.run_for_test(500, sliced)
				.unwrap()
				.observe(|view| {
					let (prefix, len) = view.root().unwrap().byte_prefix(3).unwrap();
					assert_eq!(prefix, b"abc");
					assert_eq!(len, 3);
				})
				.unwrap();
			let t = TRACE.take().unwrap();
			let r = READS.take().unwrap();
			let final_read = r.last().unwrap();
			assert_eq!(final_read.handle, t.last().unwrap().handle);
			assert_eq!((final_read.live, final_read.charged), (1, 3));
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			assert!(executor.is_idle());
		}
	}
}

// Stage 0 stops before the retain, 1 before the write, 2 after it.
fn check_shared_boundary(stage: usize, sibling: bool, fail: bool) {
	use crate::execution::code::{Op, BIND_LITERAL_BYTES, MATCH_LITERAL_BYTES, SET_TAG};
	let after = stage == 2;
	let bind = 257 - [1, 2, 5][stage];
	let prefix = if sibling { r#"let z=b"abc";"# } else { "" };
	let filler = "1;".repeat(bind - usize::from(sibling));
	let key = if fail { 3 } else { 0 };
	let source =
		std::format!(r#"pub fn main(){{{prefix}{filler}let x=b"abc";let y=x;y[{key}]=128;x[0]}}"#);
	let program = compile(&source).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let f = program.code.function(main).unwrap();
	for i in 0..=257 {
		assert_eq!(f.cached_ref(i).unwrap().charged, i == 0 || i == 257);
	}
	let Op::Call {
		function: BIND_LITERAL_BYTES,
		out: slot,
		..
	} = f.operation(bind).unwrap()
	else {
		panic!("missing binding")
	};
	let Op::Copy { value, out: alias } = f.operation(bind + 1).unwrap() else {
		panic!("missing retain")
	};
	assert_eq!(value, slot);
	assert_ne!(alias, slot);
	let Op::Call {
		function: MATCH_LITERAL_BYTES,
		args_start,
		args_len: 3,
		out,
	} = f.operation(bind + 4).unwrap()
	else {
		panic!("missing write")
	};
	let words = &f.args[args_start as usize..][..4];
	assert_eq!((words[0], words[3]), (alias, SET_TAG));
	assert!(!words[..3].contains(&out));
	let entries = 1 + usize::from(sibling);
	let limits = Limits {
		entries,
		bytes: 3 * entries,
	};
	let completed = if fail {
		Err(ErrorKind::IndexOutOfBounds)
	} else {
		Ok(Value::U64(128))
	};
	let check = |changed: bool| {
		TRACE.with_borrow(|trace| {
			MUTATIONS.with_borrow(|events| {
				let t = trace.as_ref().unwrap();
				let m = events.as_ref().unwrap();
				assert_eq!(t.len(), entries);
				let source = &t[entries - 1];
				assert_eq!(
					(source.owners, source.live, source.charged),
					(1, entries, 3 * entries)
				);
				assert_eq!(m.len(), usize::from(changed));
				if changed {
					let (index, e) = &m[0];
					assert_eq!(*index, Some(0));
					assert_eq!(
						(e.handle, e.owners, e.live, e.charged),
						(source.handle, 2, entries, 3 * entries)
					);
					assert_eq!(e.bytes, [128, 98, 99]);
				}
			});
		});
	};
	for (exit, result, bound, changed) in [
		(
			QueryExit::Fuel(0),
			Err(ErrorKind::FuelExhausted),
			false,
			false,
		),
		(
			QueryExit::Cancel(0),
			Err(ErrorKind::Cancelled),
			false,
			false,
		),
		(
			QueryExit::Fuel(1),
			Err(ErrorKind::FuelExhausted),
			true,
			after,
		),
		(QueryExit::Cancel(1), Err(ErrorKind::Cancelled), true, after),
		(QueryExit::Run, completed, true, !fail),
	] {
		MUTATIONS.replace(Some(std::vec::Vec::new()));
		exercise_query(&program, limits, result, exit, None, |t, _| {
			assert_eq!(t.len(), if bound { entries } else { 0 });
			assert_eq!(
				MUTATIONS.replace(Some(std::vec::Vec::new())).unwrap().len(),
				usize::from(changed)
			);
		});
		MUTATIONS.take();
	}
	let reuse = compile("pub fn main(){42}").unwrap();
	for exit in [
		QueryExit::Run,
		QueryExit::CancelPaused,
		QueryExit::DropPaused,
	] {
		let mut executor = Executor::new().unwrap();
		let mut store = Store::new(limits).unwrap();
		MUTATIONS.replace(Some(std::vec::Vec::new()));
		TRACE.replace(Some(std::vec::Vec::new()));
		let entry = executor.prepare(&program, &mut store, main, &[]).unwrap();
		let mut call = entry.start_sliced(10).unwrap();
		assert!(matches!(
			call.resume(NonZeroUsize::MIN),
			SliceOutcome::Limited
		));
		assert_eq!(call.remaining_work(), 9);
		assert!(!call.before_call(MATCH_LITERAL_BYTES));
		check(after);
		match exit {
			QueryExit::DropPaused => drop(call),
			QueryExit::CancelPaused => {
				let error = call.cancel();
				drop(call);
				assert!(error.cleanup_error.is_none());
				assert_eq!(error.error.kind, ErrorKind::Cancelled);
			}
			_ => match call.resume(NonZeroUsize::MIN) {
				SliceOutcome::Complete(root) => {
					drop(call);
					assert_eq!(Ok(store.import(&root).unwrap()), completed);
					store.root_release(root).unwrap();
				}
				SliceOutcome::Failed(failure) => {
					drop(call);
					assert!(failure.cleanup_error.is_none());
					assert_eq!(Err(failure.error.kind), completed);
				}
				SliceOutcome::Limited => panic!("unexpected extra charge"),
			},
		}
		check(after || (!fail && matches!(exit, QueryExit::Run)));
		TRACE.take();
		MUTATIONS.take();
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		let root = executor
			.invoke(
				&reuse,
				&mut store,
				reuse.function(Hash::type_hash(["main"])).unwrap(),
				&[],
				10,
			)
			.unwrap();
		assert_eq!(store.import(&root).unwrap(), Value::I64(42));
		store.root_release(root).unwrap();
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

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
