use crate::experimental_core::{
	error::ErrorKind,
	execute::{Executor, SliceOutcome},
	frontend::{self, Program},
	heap::{Limits, Store},
	value::Scalar,
};
use crate::{Context, Diagnostics, Hash, Source, Sources};
use core::num::NonZeroUsize;

fn compile(src: &str) -> Result<Program, super::super::error::Error> {
	let context = Context::with_default_modules().unwrap();
	let mut sources = Sources::new();
	sources.insert(Source::memory(src).unwrap()).unwrap();
	frontend::compile(&mut sources, &context, &mut Diagnostics::new(), 1)
}

const SOURCE: &str = r#"
fn seq(x, n) {
	let live = [x];
	let i = 0;
	while i < n {
		println!("producer");
		yield live[0] + i;
		i += 1;
	}
	println!("done");
}
pub fn main() {
	let sum = 0;
	for x in seq(7, 2) { println!("consumer"); sum += x; }
	for x in seq(1, 2) { sum += x; break; }
	for x in seq(1, 0) { panic!("unexpected"); }
	if false { for x in seq(1, 3) { panic!("unreached"); } }
	sum
}
pub fn early() { for x in seq(3, 3) { return x; } 0 }
pub fn broken() { for x in seq(1, 3) { panic!("consumer"); } }
"#;

#[test]
#[cfg_attr(
	miri,
	ignore = "compiles default-module scripts and exercises each driver"
)]
fn generator_loop_lifetime_and_effect_order() {
	let p = compile(SOURCE).unwrap();
	assert!(!p.entry_eligible(p.function(Hash::type_hash(["seq"])).unwrap()));
	for native in [false, true] {
		for sliced in [false, true] {
			for (name, fuel, value, output) in [
				(
					"main",
					10000,
					Some(16),
					"producer\nconsumer\nproducer\nconsumer\ndone\nproducer\ndone\n",
				),
				("early", 10000, Some(3), "producer\n"),
				("broken", 10000, None, "producer\n"),
				("main", 1, None, ""),
			] {
				let mut store = Store::new(Limits::default()).unwrap();
				let mut ex = Executor::new().unwrap();
				ex.set_native_enabled(native);
				ex.test_output = Some(std::vec::Vec::new());
				let id = p.function(Hash::type_hash([name])).unwrap();
				let prepared = ex.prepare(&p, &mut store, id, &[]).unwrap();
				let result = if sliced {
					let mut s = prepared.start_sliced(fuel).unwrap();
					loop {
						match s.resume(NonZeroUsize::MIN) {
							SliceOutcome::Limited => (),
							SliceOutcome::Complete(root) => break Ok(root),
							SliceOutcome::Failed(failure) => break Err(failure),
						}
					}
				} else {
					prepared.invoke(fuel)
				};
				match (value, result) {
					(Some(n), Ok(root)) => {
						assert_eq!(store.root_scalar(&root).unwrap(), Some(Scalar::I64(n)));
						store.root_release(root).unwrap();
					}
					(None, Err(f)) => {
						assert!(f.cleanup_error.is_none());
						if fuel == 1 {
							assert_eq!(f.error.kind, ErrorKind::FuelExhausted);
						} else {
							assert_eq!(f.error.kind, ErrorKind::Panic);
							let at = f.error.location.unwrap();
							assert!(SOURCE[at.start as usize..at.end as usize].contains("consumer"));
						}
					}
					_ => ::core::panic!("unexpected outcome for {name}"),
				}
				assert_eq!(ex.test_output.unwrap(), output.as_bytes());
				assert_eq!(store.live_entries(), 0);
			}
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "exhaustively checks every charged cut")]
fn generator_loop_cancellation_releases_every_live_slot() {
	let p = compile(SOURCE).unwrap();
	let id = p.function(Hash::type_hash(["main"])).unwrap();
	for native in [false, true] {
		for cancel in [false, true] {
			for cut in 0..1000 {
				let mut store = Store::new(Limits::default()).unwrap();
				let mut ex = Executor::new().unwrap();
				ex.set_native_enabled(native);
				ex.test_output = Some(std::vec::Vec::new());
				let mut s = ex
					.prepare(&p, &mut store, id, &[])
					.unwrap()
					.start_sliced(10000)
					.unwrap();
				let mut root = None;
				if let Some(slice) = NonZeroUsize::new(cut) {
					match s.resume(slice) {
						SliceOutcome::Limited => (),
						SliceOutcome::Complete(r) => root = Some(r),
						SliceOutcome::Failed(f) => ::core::panic!("{f:?}"),
					}
				}
				if cancel && root.is_none() {
					assert_eq!(s.cancel().error.kind, ErrorKind::Cancelled);
				}
				drop(s);
				let done = root.is_some();
				if let Some(r) = root {
					store.root_release(r).unwrap();
				}
				assert_eq!(store.live_entries(), 0, "cut {cut}");
				if done {
					break;
				}
				assert!(cut < 999);
			}
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "compiles multiple default-module scripts")]
fn generator_loop_refuses_other_ingresses() {
	for body in [
		"let x=g(); for i in x {}",
		"return g();",
		"f(g())",
		"g().iter().collect::<Vec>()",
		"g().next()",
		"g().resume(())",
		"let f=g; for i in f() {}",
		"let f=|| {yield 1;}; for x in f() {}",
		"for i in g() { for j in g() {} }",
		"for i in g() { drive(); }",
	] {
		let src=std::format!("fn g(){{yield 1;}} fn f(x){{x}} fn drive(){{for x in g(){{}}}} pub fn main(){{println!(\"once\");{body}}}");
		let err = compile(&src)
			.err()
			.unwrap_or_else(|| ::core::panic!("admitted {body}"));
		assert!(err.location.is_some(), "{err:?}: {body}");
	}
}

#[test]
#[cfg_attr(
	miri,
	ignore = "compiles default modules to locate the charged step boundary"
)]
fn generator_created_then_abandoned_before_first_next() {
	let p=compile("fn gen(x){ println!(\"producer\"); yield x; } fn arg(){ println!(\"argument\"); [1,2] } pub fn main(){for x in gen(arg()) {} }").unwrap();
	let id = p.function(Hash::type_hash(["main"])).unwrap();
	let step = p.function(Hash::type_hash(["gen"])).unwrap();
	let mut ex = Executor::new().unwrap();
	ex.test_output = Some(std::vec::Vec::new());
	let mut store = Store::new(Limits::default()).unwrap();
	let mut run = ex
		.prepare(&p, &mut store, id, &[])
		.unwrap()
		.start_sliced(10000)
		.unwrap();
	while !run.before_call(step) {
		assert!(matches!(
			run.resume(NonZeroUsize::MIN),
			SliceOutcome::Limited
		));
	}
	drop(run);
	assert_eq!(ex.test_output.unwrap(), b"argument\n");
	assert_eq!(store.live_entries(), 0);
}

#[test]
#[cfg_attr(miri, ignore = "runs both drivers up to suspension")]
fn hard_fuel_exhaustion_after_yield_matches_the_sliced_location() {
	let p = compile(SOURCE).unwrap();
	let id = p.function(Hash::type_hash(["main"])).unwrap();
	for native in [false, true] {
		// Find the cut after the first consumer effect while a live vector
		// is held. The consumed hard budget is identical across drivers.
		let mut witnessed = false;
		for fuel in 1..500 {
			let mut store = Store::new(Limits::default()).unwrap();
			let mut ex = Executor::new().unwrap();
			ex.set_native_enabled(native);
			ex.test_output = Some(std::vec::Vec::new());
			let mut run = ex
				.prepare(&p, &mut store, id, &[])
				.unwrap()
				.start_sliced(fuel)
				.unwrap();
			let failure = loop {
				match run.resume(NonZeroUsize::MIN) {
					SliceOutcome::Limited => (),
					SliceOutcome::Failed(f) => break f,
					SliceOutcome::Complete(_) => ::core::panic!("missed the suspended consumer"),
				}
			};
			drop(run);
			assert_eq!(failure.error.kind, ErrorKind::FuelExhausted);
			assert!(failure.cleanup_error.is_none());
			assert_eq!(store.live_entries(), 0);
			let at = failure.error.location.unwrap();
			if ex.test_output.as_deref() == Some(b"producer\nconsumer\n") {
				let mut ex = Executor::new().unwrap();
				ex.set_native_enabled(native);
				ex.test_output = Some(std::vec::Vec::new());
				let failure = ex
					.prepare(&p, &mut store, id, &[])
					.unwrap()
					.invoke(fuel)
					.unwrap_err();
				assert_eq!(failure.error.kind, ErrorKind::FuelExhausted);
				assert_eq!(failure.error.location, Some(at));
				assert!(failure.cleanup_error.is_none());
				assert_eq!(ex.test_output.unwrap(), b"producer\nconsumer\n");
				assert_eq!(store.live_entries(), 0);
				witnessed = true;
				break;
			}
		}
		assert!(witnessed);
	}
}
