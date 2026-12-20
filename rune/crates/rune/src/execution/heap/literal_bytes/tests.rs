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
		handle,
		bytes: bytes.to_vec(),
		capacity: bytes.capacity(),
		charged: store.payload_bytes(),
		live: store.live_entries(),
	}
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
		"let y=x; y.len()",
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
		"x[0]",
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
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=x;42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();let y=c;42}"#,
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
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();if false{let y=c;};42}"#,
			Refusal::ByteStr,
			r#"b"abc""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"abc";let c=x.clone();c.len();let y=c;42}"#,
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
			r#"pub fn main(_){println!("once");let a=b"a";a.clone();let b=b"b";let alias=b;42}"#,
			Refusal::ByteStr,
			r#"b"b""#,
		),
		(
			r#"pub fn main(_){println!("once");let b=b"b";let a=b"a";a.clone();let alias=b;42}"#,
			Refusal::ByteStr,
			r#"b"b""#,
		),
		(
			r#"pub fn main(_){println!("once");let s="bc";let a=b"a";a.clone();let b=s.into_bytes();let alias=b;42}"#,
			Refusal::Method,
			r#"s.into_bytes()"#,
		),
		(
			r#"pub fn main(_){println!("once");let s="bc";let b=s.into_bytes();let a=b"a";a.clone();let alias=b;42}"#,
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
		assert!(program.returns_file_bytes());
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
		r#"pub fn main(_){println!("once");let x=b"abc";let y=b"bad";let z=y;match x {b"abc"=>42,_=>x}}"#,
		&modules,
		true,
		Refusal::ByteStr,
		r#"b"bad""#,
	);
	check(
		r#"pub fn main(_){println!("once");let s="abc";let x=s.into_bytes();let y=b"bad";let z=y;match x {b"abc"=>42,_=>x}}"#,
		&modules,
		true,
		Refusal::ByteStr,
		r#"b"bad""#,
	);
	check(
		r#"pub fn main(_){println!("once");let a=b"abc";let x=a.clone();let t="bad";let y=t.into_bytes();let z=y;match x {b"abc"=>42,_=>x}}"#,
		&modules,
		true,
		Refusal::Method,
		r#"t.into_bytes()"#,
	);
	check(
		r#"pub fn main(_){println!("once");let x=b"abc";let t="bad";let y=t.into_bytes();let z=y;match x {b"abc"=>42,_=>x}}"#,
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
			r#"pub fn main(_){println!("once");let x=b"xy";let y=x;42}"#,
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
			r#"pub fn main(_){println!("once");let x=b"xy";if false{let y=x;};42}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";x.len();let y=x;42}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";{let y=x;42}}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let x=b"xy";let y=x;let x=b"x";x.len()}"#,
			Refusal::ByteStr,
			r#"b"xy""#,
		),
		(
			r#"pub fn main(_){println!("once");let a=b"a";let b=b"b";let alias=b;42}"#,
			Refusal::ByteStr,
			r#"b"b""#,
		),
		(
			r#"pub fn main(_){println!("once");let b=b"b";let a=b"a";let alias=b;42}"#,
			Refusal::ByteStr,
			r#"b"b""#,
		),
		(
			r#"pub fn main(_){println!("once");let s="bc";let a=b"a";let b=s.into_bytes();let alias=b;42}"#,
			Refusal::Method,
			r#"s.into_bytes()"#,
		),
		(
			r#"pub fn main(_){println!("once");let s="bc";let b=s.into_bytes();let a=b"a";let alias=b;42}"#,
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
