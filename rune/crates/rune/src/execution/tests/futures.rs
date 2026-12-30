//! Stacks that wait: every way out of a program leaves an empty store.
use crate::execution::{
	error::ErrorKind,
	execute::{Executor, Failure, PrepareError, SliceOutcome},
	frontend::{self, Program},
	heap::{Limits, Store},
	value::Root,
};
use crate::host::{HostType, OutputCertificate, OutputShape};
use crate::{Context, Diagnostics, Hash, Module, Source, Sources, Value};
use core::future::{poll_fn, Future};
use core::num::NonZeroUsize;
use core::pin::Pin;
use core::task::{Context as Poller, Poll, Waker};
use rune_alloc::limit;

/// Work that wakes itself needs no runtime: it is polled until it ends.
fn drive(mut work: Pin<&mut dyn Future<Output = ()>>) -> Result<(), crate::runtime::VmError> {
	for _ in 0..1000 {
		if work
			.as_mut()
			.poll(&mut Poller::from_waker(Waker::noop()))
			.is_ready()
		{
			return Ok(());
		}
	}
	Err(crate::runtime::VmError::panic("the work never ends"))
}

/// A host function that is ready at the poll after `n` others.
async fn later(n: i64) -> Result<Value, crate::runtime::VmError> {
	let mut left = n;
	poll_fn(|cx| {
		if left == 0 {
			return Poll::Ready(());
		}
		left -= 1;
		cx.waker().wake_by_ref();
		Poll::Pending
	})
	.await;
	Ok(Value::from(n))
}

fn context() -> Context {
	let mut context = Context::with_default_modules().unwrap();
	let mut module = Module::with_crate("wait").unwrap();
	module
		.host_function_await(
			"later",
			|n: i64| async move { n },
			later,
			OutputCertificate {
				nodes: &[OutputShape::Scalar(HostType::I64)],
				root: 0,
			},
			drive,
		)
		.unwrap();
	context.install(module).unwrap();
	context
}

const HEAD: &str = "use std::future::join;
async fn w(n, x) { let held = [x]; wait::later(n).await; held[0] }
async fn deep(n) { if n == 0 { w(2, 0).await } else { let held = [n]; deep(n - 1).await + held[0] } }
async fn count(n) { for i in 0..n { let held = [i]; wait::later(1).await; yield held[0]; } }
async fn bad(n) { wait::later(n).await; [][n] }
";

/// Each body, and the error it ends with.
const BODIES: [(&str, Option<ErrorKind>); 14] = [
	("w(3, [1]).await", None),
	("join([w(3, [1]), w(1, [2]), deep(4)]).await", None),
	("join((w(1, 1), join([w(2, 2), deep(2)]), async { 3 })).await", None),
	("select { a = w(5, [1]) => a, b = w(1, [2]) => b }", None),
	("let a = w(5, 1); let b = w(1, 2); let first = select { v = a => v, v = b => v }; first + a.await", None),
	("let a = w(5, 1); select { _ = a => (), _ = w(1, 2) => () } drop(a); 7", None),
	("let kept = [w(5, [1])]; select { _ = kept[0] => (), _ = w(1, 2) => () } kept", None),
	("let s = [count(3)]; let sum = 0; while let Some(x) = s[0].next().await { sum += x; } sum", None),
	("let s = count(3); select { _ = s.next() => (), _ = async { 1 } => () } s.next().await", None),
	("let s = [count(2), count(3)]; join([s[0].next(), s[1].next()]).await", None),
	("let s = count(3); { let f = s.next(); select { _ = f => (), _ = async { 1 } => () } } s", None),
	("select { _ = join([w(4, 1), deep(3)]) => 1, _ = async { join([w(1, 2)]).await } => 2 }", None),
	("join([w(9, [1]), deep(5), bad(2)]).await", Some(ErrorKind::IndexOutOfBounds)),
	("let a = w(9, [1]); select { _ = a => (), _ = bad(1) => () }", Some(ErrorKind::IndexOutOfBounds)),
];

fn compile(context: &Context, body: &str) -> Program {
	let mut sources = Sources::new();
	let source = std::format!("{HEAD}pub async fn main() {{ {body} }}");
	sources.insert(Source::memory(source).unwrap()).unwrap();
	frontend::compile_file(&mut sources, context, &mut Diagnostics::new(), 1)
		.unwrap()
		.0
}

/// The store gives back everything once the result is released.
fn settle(mut store: Store, end: Result<Root, Failure>) -> Option<ErrorKind> {
	let kind = match end {
		Ok(root) => {
			store.root_release(root).unwrap();
			None
		}
		Err(failure) => {
			assert!(failure.cleanup_error.is_none(), "{failure:?}");
			Some(failure.error.kind)
		}
	};
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	kind
}

/// The error that a whole run ends with.
fn whole(executor: &mut Executor, program: &Program) -> Option<ErrorKind> {
	let id = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = match Store::new(Limits::default()) {
		Ok(store) => store,
		Err(e) => return Some(e.kind),
	};
	let end = match executor.prepare(program, &mut store, id, &[]) {
		Ok(ready) => ready.invoke(100_000),
		Err(PrepareError::Invalid(e)) => return Some(e.kind),
		Err(e) => panic!("{e:?}"),
	};
	settle(store, end)
}

/// Stops a run after `at` instructions, by dropping or by cancelling it.
fn stopped(executor: &mut Executor, program: &Program, at: usize, cancel: bool) -> bool {
	let id = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let mut run = executor
		.prepare(program, &mut store, id, &[])
		.unwrap()
		.start_sliced(100_000)
		.unwrap();
	let mut result = SliceOutcome::Limited;
	for _ in 0..at {
		if !matches!(result, SliceOutcome::Limited) {
			break;
		}
		result = run.resume(NonZeroUsize::MIN);
	}
	let end = match result {
		SliceOutcome::Complete(root) => Some(Ok(root)),
		SliceOutcome::Failed(failure) => Some(Err(failure)),
		SliceOutcome::Limited if cancel => {
			let failure = run.cancel();
			assert_eq!(failure.error.kind, ErrorKind::Cancelled);
			Some(Err(failure))
		}
		SliceOutcome::Limited => None,
	};
	drop(run);
	match end {
		Some(end) => settle(store, end) == Some(ErrorKind::Cancelled),
		None => {
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			true
		}
	}
}

fn executor(context: &Context, native: bool) -> Executor {
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	executor.set_native_enabled(native);
	executor
}

#[test]
fn every_way_out_releases_the_stacks_that_wait() {
	let context = context();
	for (body, expected) in BODIES {
		let program = compile(&context, body);
		for native in [false, true] {
			assert_eq!(
				whole(&mut executor(&context, native), &program),
				expected,
				"{body}"
			);
		}
		let mut executor = executor(&context, false);
		for cancel in [false, true] {
			let mut at = 0;
			while stopped(&mut executor, &program, at, cancel) {
				at += 1;
			}
			assert!(at > 1, "{body}: {at}");
			// The executor that was stopped runs the whole program.
			assert_eq!(whole(&mut executor, &program), expected, "{body}");
		}
	}
}

#[test]
fn a_failed_allocation_ends_the_program_and_releases_the_stacks() {
	let context = context();
	for (body, expected) in BODIES {
		let program = compile(&context, body);
		let mut refused = 0;
		let mut budget = 0;
		loop {
			let mut executor = executor(&context, false);
			let ended = limit::with(budget, || whole(&mut executor, &program)).call();
			if ended == expected {
				break;
			}
			// A host function that finds no memory reports an error of its own.
			let kinds = [Some(ErrorKind::Allocation), Some(ErrorKind::Host)];
			assert!(kinds.contains(&ended), "{body} at {budget}: {ended:?}");
			refused += 1;
			budget += 8;
		}
		assert!(refused > 10, "{body}: {refused}");
	}
}

/// The functions that a program needs once, such as those of `join`, `select`
/// and of a result's methods, are not taken for one another.
#[test]
fn the_functions_of_a_program_are_told_apart() {
	let context = context();
	let method = "let r = (|x, f| x.and_then(f))(Ok(1), |x| Ok(x + 1)); assert!(r == Ok(2));";
	let mapped = "let r = (|x, f| x.map(f))(Ok(1), |x| x + 1); assert!(r == Ok(2));";
	let join = "let j = std::future::join([w(1, 3), w(2, 4)]).await; assert!(j == [3, 4]);";
	let select = "let s = select { x = w(1, 5) => x, }; assert!(s == 5);";
	let stream = "let c = count(2); assert!(c.next().await == Some(0));";
	let parts = [method, mapped, join, select, stream];
	for a in parts {
		for b in parts {
			let body = std::format!("{{ {a} }} {{ {b} }}");
			let program = compile(&context, &body);
			assert_eq!(
				whole(&mut executor(&context, false), &program),
				None,
				"{body}"
			);
		}
	}
}
