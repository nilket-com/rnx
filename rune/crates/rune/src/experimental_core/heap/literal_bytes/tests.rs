use super::*;
use crate::experimental_core::{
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
}

std::thread_local! {
	static TRACE: RefCell<Option<std::vec::Vec<Observation>>> = const { RefCell::new(None) };
}

pub(super) fn observe(store: &Store, value: Value) {
	TRACE.with_borrow_mut(|trace| {
		if let Some(trace) = trace {
			let Value::Heap(handle) = value else {
				panic!("expected handle")
			};
			let Some(Payload::Bytes(bytes)) = &store.entry(handle).unwrap().payload else {
				panic!("expected Bytes")
			};
			trace.push(Observation {
				handle,
				bytes: bytes.to_vec(),
				capacity: bytes.capacity(),
				charged: store.payload_bytes(),
			});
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
fn literals_in_value_pattern_and_constant_positions_refuse_before_execution() {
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
	use crate::experimental_core::execute::cancel_at_charge_for_test;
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
			let mut call = entry.start_sliced(30).unwrap();
			loop {
				match call.resume(NonZeroUsize::MIN) {
					SliceOutcome::Limited => continue,
					SliceOutcome::Complete(root) => break Ok(root),
					SliceOutcome::Failed(error) => break Err(error),
				}
			}
		} else {
			entry.invoke(30)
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
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[test]
fn byte_patterns_test_the_slot_at_run_time() {
	use crate::experimental_core::code::{Op, MATCH_LITERAL_BYTES};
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
		"x.push(x)",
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
}

#[test]
fn session_and_its_helpers_do_not_admit_bytes_locals() {
	use crate::experimental_core::domain::ProgramDomain;
	let c = Context::with_default_modules().unwrap();
	for text in [
		r#"pub fn main(s){let x=b"ab";let n=x.len();(#{},n)}"#,
		r#"fn f(){let x=b"ab";x.len()} pub fn main(s){let n=f();(#{},n)}"#,
		r#"fn f(){match b"x" { b"x"=>1,_=>0 }} pub fn main(s){let n=f();(#{},n)}"#,
		r#"pub fn main(s){let x=b"";let n=x.push(1);(#{},n)}"#,
		r#"pub fn main(s){let x=b"";let n=match x { b""=>1,_=>0 };(#{},n)}"#,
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
		assert_eq!(err.refusal, Some(Refusal::ByteStr));
		assert!(err.location.is_some());
	}
}

#[test]
fn push_converts_the_argument_once_and_releases_on_every_exit() {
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
	let mut store = Store::new(one_slot(2)).unwrap();
	let x = store.materialize_literal_bytes(&[97], 1).unwrap();
	store.push_local_byte(x, Value::U64(255)).unwrap();
	assert_eq!(store.payload_bytes(), 2);
	assert_eq!(
		store.push_local_byte(x, Value::I64(0)).unwrap_err().kind,
		ErrorKind::StoreCapacity
	);
	assert_eq!(store.local_bytes(x).unwrap(), b"a\xff");
	assert_eq!(store.payload_bytes(), 2);
	store.release(x).unwrap();
	assert_eq!((store.payload_bytes(), store.live_entries()), (0, 0));
}
