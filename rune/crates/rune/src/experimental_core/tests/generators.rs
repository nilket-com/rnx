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

pub fn held() {
	let abandoned = seq([999], 1);
	let a = seq(10, 2);
	let b = seq(1, 2);
	let sum = a.next().unwrap() + b.next().unwrap();
	println!("consumer");
	while let Some(n) = a.next() { sum += n; }
	sum += b.next().unwrap();
	if a.next().is_some() || a.next().is_some() { panic!("spent"); }
	let empty = seq(5, 0);
	if empty.next().is_some() || empty.next().is_some() { panic!("empty"); }
	sum
}
pub fn held_break() {
	let a = seq(3, 3);
	let n = 0;
	while let Some(x) = a.next() { n = x; break; }
	n
}
pub fn held_return() { let a=seq(4, 3); while let Some(x)=a.next(){return x;} 0 }
fn failing(){let live=[42]; yield live[0]; println!("failed"); panic!("producer-error");}
pub fn held_error(){let a=failing(); a.next(); a.next();}
fn feed(){
    let data=[9];
    let x=yield 1;
    let last=yield x;
    data[0]+last
}
pub fn send() {
    use std::ops::generator::GeneratorState;
    let v=feed();let total=0;
    if let GeneratorState::Yielded(x)=v.resume(77){total+=x;}
    println!("send");
    match v.resume(4){GeneratorState::Yielded(x)=>total+=x,GeneratorState::Complete(_)=>panic!("unexpected")};
    if let GeneratorState::Complete(x)=v.resume(0){total+=x;}
    total
}
pub fn collect_tail(){
    let v=seq(3,3);v.next();println!("collect");
    let tail=v.iter().collect::<Vec>();tail[0]+tail[1]
}
pub fn empty_collect(){seq(3,0).iter().collect::<Vec>().len()}
pub fn collect_error(){failing().iter().collect::<Vec>()}
fn captured(fail) {
    let values=[6,7];
    let add=|x| values[0]+x;
    yield add(1);
    yield (add)(2);
    yield add(3);
    if fail {panic!("producer-error");}
    if add(4)==10 { println!("finished"); }
}
pub fn closure_sum(){let n=0; for x in captured(false){println!("item");n+=x;} n}
pub fn closure_break(){for x in captured(false){return x;} 0}
pub fn closure_error(){for x in captured(true){}}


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
				(
					"closure_sum",
					10000,
					Some(24),
					"item\nitem\nitem\nfinished\n",
				),
				("closure_break", 10000, Some(7), ""),
				("closure_error", 10000, None, ""),
				("early", 10000, Some(3), "producer\n"),
				(
					"held",
					10000,
					Some(24),
					"producer\nproducer\nconsumer\nproducer\ndone\nproducer\ndone\n",
				),
				("send", 10000, Some(14), "send\n"),
				(
					"collect_tail",
					10000,
					Some(9),
					"producer\ncollect\nproducer\nproducer\ndone\n",
				),
				("collect_error", 10000, None, "failed\n"),
				("held_break", 10000, Some(3), "producer\n"),
				("held_return", 10000, Some(4), "producer\n"),
				("held_error", 10000, None, "failed\n"),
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
							let text =
								if matches!(name, "held_error" | "collect_error" | "closure_error")
								{
									"producer-error"
								} else {
									"consumer"
								};
							assert!(SOURCE[at.start as usize..at.end as usize].contains(text));
						}
					}
					_ => ::core::panic!("unexpected outcome for {name}"),
				}
				assert_eq!(ex.test_output.unwrap(), output.as_bytes());
				assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			}
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "exhaustively checks every charged cut")]
fn generator_loop_cancellation_releases_every_live_slot() {
	let p = compile(SOURCE).unwrap();
	for name in ["main", "held", "send", "collect_tail", "closure_sum"] {
		let id = p.function(Hash::type_hash([name])).unwrap();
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
					assert_eq!(
						(store.live_entries(), store.payload_bytes()),
						(0, 0),
						"{name} cut {cut}"
					);
					if done {
						break;
					}
					assert!(cut < 999);
				}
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
		"g().next()",
		"g().resume(())",
		"let v=g(); v.resume(())",
		"let v=g(); match v.resume(()) {_=>1}",
		"let v=g(); let s=v.resume(());dbg!(s);",
		"let v=g(); v.iter().skip(1).collect::<Vec>()",
		"let v=g(); return v",
		"let v=g(); f(v)",
		"let v=g(); [v]",
		"let v=g(); let alias=v; alias.next()",
		"let v=g(); let capture=|| v.next(); capture()",
		"let v=g(); while let Some(x)=v.next(){drive();}",
		"let v=g(); for x in g(){v.next();}",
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
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}

#[test]
#[cfg_attr(miri, ignore = "runs both drivers up to suspension")]
fn hard_fuel_exhaustion_after_yield_matches_the_sliced_location() {
	let p = compile(SOURCE).unwrap();
	for (name, prefix) in [
		("main", b"producer\nconsumer\n".as_slice()),
		("closure_sum", b"item\n".as_slice()),
		("send", b"send\n".as_slice()),
		("collect_tail", b"producer\ncollect\n".as_slice()),
		("held", b"producer\nproducer\nconsumer\n".as_slice()),
	] {
		let id = p.function(Hash::type_hash([name])).unwrap();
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
						SliceOutcome::Complete(_) => {
							::core::panic!("missed the suspended consumer")
						}
					}
				};
				drop(run);
				assert_eq!(failure.error.kind, ErrorKind::FuelExhausted);
				assert!(failure.cleanup_error.is_none());
				assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
				let at = failure.error.location.unwrap();
				if ex.test_output.as_deref() == Some(prefix) {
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
					assert_eq!(ex.test_output.unwrap(), prefix);
					assert_eq!(store.live_entries(), 0);
					witnessed = true;
					break;
				}
			}
			assert!(witnessed);
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "compiles default-module scripts")]
fn implicit_feedback_refuses_observed_yield_at_its_source() {
	for consumer in [
		"for x in g() { dbg!(x); }",
		"let h=g(); h.next(); h.next();",
	] {
		let src=std::format!("fn g(){{let sent=yield 1; yield sent;}} pub fn main(){{println!(\"once\");{consumer}}}");
		let e = compile(&src).err().expect("value-position yield admitted");
		assert_eq!(e.refusal, Some(super::super::error::Refusal::Yield));
		let at = e.location.unwrap();
		assert_eq!(&src[at.start as usize..at.end as usize], "yield 1");
	}
}

#[test]
#[cfg_attr(miri, ignore = "compiles default-module scripts")]
fn generator_closure_requires_an_unescaped_fixed_target() {
	for producer in [
		"yield incoming();",
		"let a=||n; let b=a; yield a();",
		"let a=||n; let other=||a(); yield a();",
		"let a=||n; if false {a=incoming;} yield a();",
		"let a=||n; yield a(); return a;",
		"let a=||drive(n); yield a();",
		"let a=plain; yield a();",
	] {
		let src=std::format!("fn plain(){{1}} fn drive(n){{if n<0 {{for x in gen(plain,n){{return x;}}}} 1}} fn gen(incoming,n){{{producer}}} pub fn main(){{for x in gen(plain,1){{return x;}} 0}}");
		let err = compile(&src)
			.err()
			.unwrap_or_else(|| ::core::panic!("admitted {producer}"));
		assert_eq!(
			err.refusal,
			Some(super::super::error::Refusal::Yield),
			"{producer}"
		);
		let at = err.location.unwrap();
		assert!(at.end > at.start && src.get(at.start as usize..at.end as usize).is_some());
	}
}

#[test]
#[cfg_attr(miri, ignore = "runs both drivers to the collection limit")]
fn generator_collect_obeys_the_store_limit() {
	let p=compile("fn seq(n){let i=0;while i<n {yield i;i+=1;}} pub fn empty(){seq(0).iter().collect::<Vec>().len()} pub fn long(){seq(257).iter().collect::<Vec>().len()}").unwrap();
	for native in [false, true] {
		for sliced in [false, true] {
			for (name, bytes, expected) in [
				("empty", 4096, Some(0)),
				("long", 4096, None),
				("long", 65536, Some(257)),
			] {
				let mut store = Store::new(Limits { entries: 64, bytes }).unwrap();
				let mut ex = Executor::new().unwrap();
				ex.set_native_enabled(native);
				let id = p.function(Hash::type_hash([name])).unwrap();
				let call = ex.prepare(&p, &mut store, id, &[]).unwrap();
				let result = if sliced {
					let mut run = call.start_sliced(100_000).unwrap();
					loop {
						match run.resume(NonZeroUsize::new(13).unwrap()) {
							SliceOutcome::Complete(root) => break Ok(root),
							SliceOutcome::Failed(f) => break Err(f),
							SliceOutcome::Limited => (),
						}
					}
				} else {
					call.invoke(100_000)
				};
				match expected {
					Some(n) => {
						let root = result.unwrap();
						assert_eq!(store.root_scalar(&root).unwrap(), Some(Scalar::U64(n)));
						store.root_release(root).unwrap();
					}
					None => {
						let failure = result.unwrap_err();
						assert_eq!(failure.error.kind, ErrorKind::StoreCapacity);
						assert!(failure.cleanup_error.is_none());
					}
				}
				assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			}
		}
	}
}
