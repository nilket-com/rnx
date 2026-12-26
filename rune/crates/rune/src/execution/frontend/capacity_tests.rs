//! `capacity` is the room of the buffer, and each way to make or change a value
//! leaves the room that its rule gives. The numbers are the rules of this
//! engine and no promise of the language.
use super::super::error::{Detail, Error, ErrorKind};
use super::super::execute::{Executor, ExecutorLimits};
use super::super::heap::{Limits, Store};
use super::super::value::Value;
use super::Program;
use crate::{Context, Diagnostics, Hash, Source, Sources};
use std::vec::Vec;

/// The lengths around each place where a rule can change.
const LENGTHS: [usize; 24] = [
	0, 1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 33, 100, 511, 513, 1023, 1024, 1025, 2048, 2049,
	3000, 5000,
];

/// The first growth of a vector, and of a string or a byte string.
const VEC: usize = 4;
const TEXT: usize = 8;

/// The most elements that `collect` reserves by a promise.
const PROMISE: usize = 1024;

fn compile(source: &str, context: &Context) -> Program {
	let mut sources = Sources::new();
	sources.insert(Source::memory(source).unwrap()).unwrap();
	super::compile_file(&mut sources, context, &mut Diagnostics::new(), 1)
		.unwrap()
		.0
}

fn call(program: &Program, store: &mut Store, n: usize, native: bool) -> Result<Value, Error> {
	run(program, executor(native), store, n)
}

fn executor(native: bool) -> Executor {
	let mut executor = Executor::with_limits(ExecutorLimits::default()).unwrap();
	executor.set_native_enabled(native);
	executor
}

fn run(program: &Program, executor: Executor, store: &mut Store, n: usize) -> Result<Value, Error> {
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	executor
		.run_values(
			&program.code,
			store,
			main,
			&[Value::I64(n as i64)],
			100_000_000,
		)
		.map_err(|failure| failure.error)
}

/// The room after `len` elements were added one by one to `from` elements in
/// `room` places.
fn pushed(first: usize, room: usize, from: usize, len: usize) -> usize {
	(from..from + len).fold(room, |room, len| {
		if len < room {
			room
		} else {
			(2 * room).max(first)
		}
	})
}

/// The room of a vector of `len` elements collected from an iterator that
/// promises at least `least`.
fn collected(least: usize, len: usize) -> usize {
	pushed(VEC, least.min(PROMISE), 0, len)
}

type Rule = fn(usize) -> usize;

/// A way to make `v` from `n`, and the room that it leaves.
const VECTORS: [(&str, Rule); 34] = [
	("let v = Vec::new();", |_| 0),
	("let v = Vec::with_capacity(n);", |n| n),
	("let v = []; for i in 0..n { v.push(i); }", |n| {
		pushed(VEC, 0, 0, n)
	}),
	("let v = []; for i in 0..n { v.push(i as f64); }", |n| {
		pushed(VEC, 0, 0, n)
	}),
	("let v = []; for i in 0..n { v.insert(0, i); }", |n| {
		pushed(VEC, 0, 0, n)
	}),
	(
		"let v = Vec::with_capacity(n); for i in 0..n { v.push(i); } v.push(0);",
		|n| pushed(VEC, n, 0, n + 1),
	),
	("let v = []; v.extend(0..n);", |n| pushed(VEC, 0, 0, n)),
	("let v = []; v.extend((0..n).iter().map(|x| x));", |n| {
		pushed(VEC, 0, 0, n)
	}),
	("let v = []; v.resize(n, 0);", |n| {
		if n == 0 {
			0
		} else {
			n.max(VEC)
		}
	}),
	("let v = [1, 2, 3, 4, 5]; v.resize(5 + n, 0);", |n| {
		if n <= 3 {
			8
		} else {
			(5 + n).max(16)
		}
	}),
	("let v = []; v.resize(n, [0]);", |n| pushed(VEC, 0, 0, n)),
	("let v = (0..n).iter().collect::<Vec>();", |n| {
		collected(n, n)
	}),
	("let v = (1..=n).iter().collect::<Vec>();", |n| {
		collected(n, n)
	}),
	("let v = (0..).iter().take(n).collect::<Vec>();", |n| {
		collected(n, n)
	}),
	("let v = (0..n).iter().rev().collect::<Vec>();", |n| {
		collected(n, n)
	}),
	(
		"let v = (0..n).iter().map(|x| x + 1).collect::<Vec>();",
		|n| collected(n, n),
	),
	("let v = (0..n).iter().enumerate().collect::<Vec>();", |n| {
		collected(n, n)
	}),
	("let v = (0..n).iter().take(n / 2).collect::<Vec>();", |n| {
		collected(n / 2, n / 2)
	}),
	("let v = (0..n).iter().skip(n / 2).collect::<Vec>();", |n| {
		collected(n - n / 2, n - n / 2)
	}),
	("let v = (0..n).iter().skip(n + 1).collect::<Vec>();", |_| 0),
	("let v = (0..n).iter().chain(0..n).collect::<Vec>();", |n| {
		collected(2 * n, 2 * n)
	}),
	(
		"let v = (0..n).iter().filter(|x| true).collect::<Vec>();",
		|n| collected(0, n),
	),
	(
		"let v = (0..n).iter().filter(|x| true).map(|x| x).collect::<Vec>();",
		|n| collected(0, n),
	),
	(
		"let v = (0..n).iter().filter(|x| true).take(n).collect::<Vec>();",
		|n| collected(0, n),
	),
	(
		"let v = (0..n).iter().filter(|x| true).chain(0..n).collect::<Vec>();",
		|n| collected(n, 2 * n),
	),
	(
		"let v = (0..n).iter().filter_map(|x| Some(x)).collect::<Vec>();",
		|n| collected(0, n),
	),
	(
		"let v = (0..n).iter().flat_map(|x| [x, x]).collect::<Vec>();",
		|n| collected(0, 2 * n),
	),
	(
		"let i = (0..n).iter(); if n > 0 { i.next(); } let v = i.collect::<Vec>();",
		|n| collected(n.saturating_sub(1), n.saturating_sub(1)),
	),
	(
		"let w = []; w.extend(0..n); let v = w.iter().collect::<Vec>();",
		|n| collected(n, n),
	),
	("let w = []; w.extend(0..n); let v = w.clone();", |n| n),
	("let w = []; w.extend(0..n); let v = w[0..n / 2];", |n| {
		n / 2
	}),
	(
		"let v = []; v.extend(0..n); v.pop(); v.resize(0, 1);",
		|n| pushed(VEC, 0, 0, n),
	),
	("let v = []; v.extend(0..n); v.clear();", |n| {
		pushed(VEC, 0, 0, n)
	}),
	("let v = []; v.extend(0..n); v.sort();", |n| {
		pushed(VEC, 0, 0, n)
	}),
];

const TEXTS: [(&str, Rule); 11] = [
	("let v = String::new();", |_| 0),
	("let v = String::with_capacity(n);", |n| n),
	("let v = \"\"; for i in 0..n { v.push('a'); }", |n| {
		pushed(TEXT, 0, 0, n)
	}),
	("let v = \"\"; for i in 0..n { v.push_str(\"a\"); }", |n| {
		pushed(TEXT, 0, 0, n)
	}),
	(
		"let v = (0..n).iter().map(|x| 'a').collect::<String>();",
		|n| pushed(TEXT, 0, 0, n),
	),
	(
		"let v = (0..n).iter().map(|x| \"a\").collect::<String>();",
		|n| pushed(TEXT, 0, 0, n),
	),
	(
		"let w = \"\"; for i in 0..n { w.push('a'); } let v = w.clone();",
		|n| n,
	),
	(
		"let w = \"\"; for i in 0..n { w.push('a'); } let v = w.into_bytes();",
		|n| pushed(TEXT, 0, 0, n),
	),
	("let v = b\"\".clone(); for i in 0..n { v.push(1); }", |n| {
		pushed(TEXT, 0, 0, n)
	}),
	(
		"let w = b\"\".clone(); for i in 0..n { w.push(1); } let v = w.clone();",
		|n| n,
	),
	(
		"let w = b\"\".clone(); for i in 0..n { w.push(1); } let v = w.into_vec();",
		|n| n,
	),
];

/// Both ways to ask, with native code off and on.
#[test]
fn every_way_leaves_the_room_of_its_rule() {
	let context = Context::with_default_modules().unwrap();
	for (way, rule) in VECTORS.into_iter().chain(TEXTS) {
		for ask in ["v.capacity()", "ask(v)"] {
			let source =
				std::format!("fn ask(x) {{ x.capacity() }} pub fn main(n) {{ {way} {ask} }}");
			let program = compile(&source, &context);
			for native in [false, true] {
				for n in LENGTHS {
					let mut store = Store::new(Limits::default()).unwrap();
					let room = call(&program, &mut store, n, native).unwrap();
					assert_eq!(room, Value::U64(rule(n) as u64), "{n} {native} {source}");
					assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
				}
			}
		}
	}
}

/// Each way under every store limit, and with memory that ends at every place.
/// It has its room, or it fails and leaves nothing behind.
#[test]
fn every_way_stops_cleanly_at_every_reservation() {
	let context = Context::with_default_modules().unwrap();
	let n = 9;
	for (way, rule) in VECTORS.into_iter().chain(TEXTS) {
		let program = compile(
			&std::format!("pub fn main(n) {{ {way} v.capacity() }}"),
			&context,
		);
		for native in [false, true] {
			for expected in [ErrorKind::StoreCapacity, ErrorKind::Allocation] {
				let mut failures = 0;
				for allowed in 0.. {
					assert!(allowed < 10_000, "{expected:?} never succeeds: {way}");
					let executor = executor(native);
					let of_store = expected == ErrorKind::StoreCapacity;
					let mut store = Store::new(Limits {
						bytes: if of_store { allowed } else { 1 << 20 },
						..Limits::default()
					})
					.unwrap();
					let call = || run(&program, executor, &mut store, n);
					let result = if of_store {
						call()
					} else {
						crate::alloc::limit::with(allowed, call).call()
					};
					assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
					match result {
						Ok(room) => {
							assert_eq!(room, Value::U64(rule(n) as u64), "{allowed} {way}");
							break;
						}
						Err(error) => assert_eq!(error.kind, expected, "{allowed} {way}"),
					}
					failures += 1;
				}
				// A buffer with room is refused at least once.
				assert!(rule(n) == 0 || failures > 0, "{expected:?} {way}");
			}
		}
	}
}

/// A literal has the room of pushing its elements, also when some of them are
/// computed or are vectors.
#[test]
fn a_literal_has_the_room_of_its_pushes() {
	let context = Context::with_default_modules().unwrap();
	for n in LENGTHS.into_iter().filter(|&n| n <= 100) {
		for element in ["1", "1.5", "n", "[n]", "\"a\""] {
			let elements: Vec<&str> = core::iter::repeat_n(element, n).collect();
			let source = std::format!("pub fn main(n) {{ [{}].capacity() }}", elements.join(", "));
			let room = pushed(VEC, 0, 0, n) as u64;
			for native in [false, true] {
				let mut store = Store::new(Limits::default()).unwrap();
				let result = call(&compile(&source, &context), &mut store, 7, native).unwrap();
				assert_eq!(result, Value::U64(room), "{source}");
				assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			}
		}
	}
}

/// What the iterator promises is not what it has. A promise above the limit
/// reserves the limit, and nothing is drawn to find it.
#[test]
fn a_promise_is_limited() {
	let context = Context::with_default_modules().unwrap();
	for (chain, room) in [
		("(0..1000000000000).iter().chain(0..0).take(3)", 3),
		("(0..).iter().chain(0..5).take(2)", 2),
		("(0..).iter().skip(9).take(5)", 5),
		("(0..5).iter().take(1000000000000)", 5),
		("(5..2).iter()", 0),
		("(0..5).iter().skip(1000000000000)", 0),
		("Some(3).iter()", 1),
		("None.iter()", 0),
		("Some(3).iter().chain([1])", 2),
		("('a'..='z').iter()", 26),
		("('\\u{d7ff}'..='\\u{e000}').iter()", 2),
		("#{a: 1, b: 2, c: 3}.iter()", 3),
		("(1, 2, 3).iter().rev().skip(1)", 2),
		(
			"[1, 2, 3].iter().chain([1, 2, 3, 4, 5]).filter(|x| true)",
			8,
		),
		("\"a,b,c\".split(\",\").chain([1])", 4),
	] {
		let source = std::format!("pub fn main(n) {{ {chain}.collect::<Vec>().capacity() }}");
		let program = compile(&source, &context);
		for native in [false, true] {
			let mut store = Store::new(Limits::default()).unwrap();
			let result = call(&program, &mut store, 0, native).unwrap();
			assert_eq!(result, Value::U64(room), "{chain}");
			assert_eq!(store.live_entries(), 0);
		}
	}
	// The first element fails. A store with room for the limit reaches it, and
	// one that lacks a byte does not.
	let program = compile(
		"pub fn main(n) { (0..).iter().map(|x| x / 0).collect::<Vec>() }",
		&context,
	);
	let reached = (0..4096)
		.step_by(8)
		.find(|spare| {
			let mut store = Store::new(Limits {
				entries: 8,
				bytes: PROMISE * core::mem::size_of::<Value>() + spare,
			})
			.unwrap();
			let error = call(&program, &mut store, 0, false).unwrap_err();
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			match error.kind {
				ErrorKind::DivisionByZero => true,
				ErrorKind::StoreCapacity => false,
				kind => panic!("{kind:?}"),
			}
		})
		.unwrap();
	assert!(reached <= 256, "{reached}");
}

/// A reservation that the store or the allocator refuses leaves nothing behind.
#[test]
fn a_refused_reservation_changes_nothing() {
	let context = Context::with_default_modules().unwrap();
	let width = core::mem::size_of::<Value>();
	for (source, room) in [
		("pub fn main(n) { Vec::with_capacity(n).capacity() }", 100),
		("pub fn main(n) { [1, 2, 3, 4, n].capacity() }", 8),
		(
			"pub fn main(n) { let v = [1, 2, 3, n]; v.push(5); v.capacity() }",
			8,
		),
	] {
		let program = compile(source, &context);
		let run = |bytes| {
			let mut store = Store::new(Limits { entries: 8, bytes }).unwrap();
			let result = call(&program, &mut store, 100, false);
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			result
		};
		assert_eq!(run(room * width).unwrap(), Value::U64(room as u64));
		let error = run(room * width - 1).unwrap_err();
		assert_eq!(error.kind, ErrorKind::StoreCapacity, "{source}");
	}
	let program = compile("pub fn main(n) { Vec::with_capacity(n) }", &context);
	for (n, detail) in [
		(
			1usize << 40,
			Detail::AllocationFailed { bytes: width << 40 },
		),
		(usize::MAX >> 2, Detail::CapacityOverflow),
	] {
		let mut store = Store::new(Limits::default()).unwrap();
		let error = crate::alloc::limit::with(1 << 20, || call(&program, &mut store, n, false))
			.call()
			.unwrap_err();
		assert_eq!(error.kind, ErrorKind::Allocation);
		assert_eq!(error.detail, detail);
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}
