use crate::execution::{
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
pub fn stored(){
    let v=[seq(3,2),feed()];let total=0;
    for x in v[0].clone() {total+=x;}
    let i=v[0].iter().map(|x|x+1);
    println!("stored");
    total+=i.next().unwrap();
    v[1].resume(0);v[1].resume([5]);
    if let std::ops::generator::GeneratorState::Complete(x)=v[1].resume(2){total+=x;}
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
					"stored",
					10000,
					Some(22),
					"producer\nproducer\ndone\nstored\nproducer\n",
				),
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
	for name in [
		"main",
		"held",
		"send",
		"collect_tail",
		"closure_sum",
		"stored",
	] {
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

/// The debug text of what `main` gives, native code off and on and in slices.
fn shown(source: &str) -> std::string::String {
	let p = compile(source).unwrap_or_else(|e| ::core::panic!("{e:?}: {source}"));
	let id = p.function(Hash::type_hash(["main"])).unwrap();
	let mut texts = std::vec::Vec::new();
	for (native, sliced) in [(false, false), (true, false), (false, true)] {
		let mut store = Store::new(Limits::default()).unwrap();
		let mut ex = Executor::new().unwrap();
		ex.set_native_enabled(native);
		ex.test_output = Some(std::vec::Vec::new());
		let call = ex.prepare(&p, &mut store, id, &[]).unwrap();
		let result = if sliced {
			let mut run = call.start_sliced(1_000_000).unwrap();
			loop {
				match run.resume(NonZeroUsize::MIN) {
					SliceOutcome::Limited => (),
					SliceOutcome::Complete(root) => break Ok(root),
					SliceOutcome::Failed(failure) => break Err(failure),
				}
			}
		} else {
			call.invoke(1_000_000)
		};
		let mut text = std::string::String::from_utf8(ex.test_output.take().unwrap()).unwrap();
		match result {
			Ok(root) => store.root_release(root).unwrap(),
			Err(failure) => {
				assert!(failure.cleanup_error.is_none());
				text.push_str(&std::format!("{:?}", failure.error.kind));
			}
		}
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		texts.push(text);
	}
	assert!(texts.iter().all(|text| *text == texts[0]), "{texts:?}");
	texts.swap_remove(0)
}

#[test]
#[cfg_attr(miri, ignore = "compiles multiple default-module scripts")]
fn a_generator_is_a_value() {
	for (body, text) in [
		("let x=g(3); for i in x {print!(\"{i} \");}", "0 1 2 "),
		("print!(\"{:?}\", f(g(3)).next());", "Some(0)"),
		("let a=g(3); a.next(); let b=a.clone(); a.next(); print!(\"{:?} {:?}\", a.next(), b.next());", "Some(2) None"),
		("let a=[g(2),g(3)]; for x in a {print!(\"{} \",x.iter().count());}", "2 3 "),
		("print!(\"{:?}\", g(4).iter().skip(1).map(|x|x*2).collect::<Vec>());", "[2, 4, 6]"),
		("let a=g(1); let c=||a.next(); print!(\"{:?} {:?}\",c(),c());", "Some(0) None"),
		("let v=g(1); print!(\"{:?} {:?}\", v.resume(()), v.resume(()));", "Yielded(0) Complete(9)"),
		("let k=g; for i in k(2) {print!(\"{i} \");}", "0 1 "),
		("let k=|n| {yield n; yield n+1;}; for i in k(5) {print!(\"{i} \");}", "5 6 "),
		("for i in g(2) { for j in g(2) {print!(\"{i}{j} \");} }", "00 01 10 11 "),
		("let v=[]; v.extend(g(3)); print!(\"{:?}\", v);", "[0, 1, 2]"),
	] {
		let source = std::format!(
			"fn g(n){{for i in 0..n {{yield i;}} 9}} fn f(x){{x}} pub fn main(){{{body}}}"
		);
		assert_eq!(shown(&source), text, "{body}");
	}
}

/// Unlike an option, a copy of a state shares the value, also one that has no
/// copy or that has moved.
#[test]
#[cfg_attr(miri, ignore = "compiles default-module scripts")]
fn a_copy_of_a_state_shares_its_value() {
	for (body, text) in [
		(
			"let s=Yielded([1]); let c=s.clone(); c.0.push(2); print!(\"{s:?} {c:?}\");",
			"Yielded([1, 2]) Yielded([1, 2])",
		),
		(
			"let s=Some(Complete([1])); let c=s.clone(); c.unwrap().0.push(2); print!(\"{s:?}\");",
			"Some(Complete([1, 2]))",
		),
		(
			"let s=Yielded(g()); let c=s.clone(); print!(\"{:?} {:?}\", s.0.next(), c.0.next());",
			"Some(1) Some(2)",
		),
		(
			"let s=Yielded(1..5); let c=s.clone(); print!(\"{:?}\", s==c);",
			"true",
		),
		(
			"let v=[1]; let s=Yielded(v); drop(v); let c=s.clone(); print!(\"made\");",
			"made",
		),
	] {
		let source = std::format!(
			"use std::ops::generator::GeneratorState::{{Yielded, Complete}}; fn g(){{yield 1; yield 2;}} pub fn main(){{{body}}}"
		);
		assert_eq!(shown(&source), text, "{body}");
	}
}

/// A draw from a value that has moved says so.
#[test]
#[cfg_attr(miri, ignore = "compiles default-module scripts")]
fn a_moved_generator_or_adapter_says_so() {
	for body in [
		"let a=g(); drop(a); a.resume(());",
		"let a=g(); let i=a.iter(); a.resume(());",
		"let a=g(); for _ in a {} a.next();",
		"let a=[1].iter().map(|x|x).peekable(); drop(a); a.peek();",
	] {
		let source = std::format!("fn g(){{yield 1; yield 2;}} pub fn main(){{{body}}}");
		assert_eq!(shown(&source), "AccessConflict", "{body}");
	}
}

/// A copy shares what the locals refer to, such as the iterator of a loop. The
/// locals move between the frame and the generator, so a copy needs its
/// own, and a frame that grows between two stops needs more room for them.
#[test]
#[cfg_attr(miri, ignore = "compiles default-module scripts")]
fn copies_of_a_generator_share_no_locals() {
	let source = "fn g(){let a=[1]; yield 0; let b=[2]; let c=[3]; yield a[0]; let d=[4]; yield b[0]+c[0]; a.push(5); d[0]+a.len()} pub fn main(){let all=[]; let x=g(); for _ in 0..4 {all.push(x.clone()); x.next();} for y in all {let v=[]; while let Some(n)=y.next() {v.push(n);} print!(\"{v:?} \");}}";
	assert_eq!(shown(source), "[0, 1, 5] [1, 5] [5] [] ");
}

#[test]
#[cfg_attr(miri, ignore = "compiles default-module scripts")]
fn a_failed_body_ends_its_generator() {
	let source = "fn g(v){for n in v {if n==2 {[][5];} yield n;}} pub fn main(){let v=[1,2,3]; let a=g(v); a.next(); a.next();}";
	assert_eq!(shown(source), "IndexOutOfBounds");
}

/// A body reads `()` after `next` and the value of `resume` after `resume`.
#[test]
#[cfg_attr(miri, ignore = "compiles default-module scripts")]
fn a_body_reads_the_value_of_its_yield() {
	let g = "fn g(){let s=yield 1; print!(\"{s:?} \"); let s=yield 2; print!(\"{s:?} \");}";
	for (body, text) in [
		("for x in g() {}", "() () "),
		("let a=g(); a.next(); a.resume(7); a.next();", "7 () "),
		(
			"let a=[g()]; a[0].next(); a[0].resume([8]); a[0].resume(9);",
			"[8] 9 ",
		),
	] {
		assert_eq!(
			shown(&std::format!("{g} pub fn main(){{{body}}}")),
			text,
			"{body}"
		);
	}
}

#[test]
#[cfg_attr(miri, ignore = "compiles default-module scripts")]
fn only_the_bodies_of_generators_are_steps() {
	let p = compile("fn g(){yield 1;} fn f(x){x} pub fn main(){for x in f(g()) {}}").unwrap();
	for (name, step) in [("g", true), ("f", false), ("main", false)] {
		// The entry of `g` is its constructor, if a program can name it.
		let id = p.function(Hash::type_hash([name])).unwrap();
		assert_eq!(p.code.is_step(id), step, "{name}");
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
fn a_generator_calls_any_closure() {
	for (producer, text) in [
		("yield incoming();", "1 "),
		("let a=||n; let b=a; yield b();", "4 "),
		("let a=||n; let other=||a(); yield other();", "4 "),
		("let a=||n; if true {a=incoming;} yield a();", "1 "),
		("let a=||drive(n); yield a();", "8 "),
	] {
		let source = std::format!("fn plain(){{1}} fn drive(n){{let c=0; for x in twice(n){{c+=x;}} c}} fn twice(n){{yield n; yield n;}} fn gen(incoming,n){{{producer}}} pub fn main(){{for x in gen(plain,4){{print!(\"{{x}} \");}}}}");
		assert_eq!(shown(&source), text, "{producer}");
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

/// A state is matched like any other value, also where the compiler sees every
/// use of the generator.
#[test]
#[cfg_attr(miri, ignore = "compiles default-module scripts")]
fn a_state_takes_any_pattern() {
	let head = "use std::ops::generator::GeneratorState as S; enum User{Yielded(field)} fn g(){yield [1,2]; yield 3; 9}";
	for make in ["g()", "[g()][0]"] {
		for (body, text) in [
			("if let S::Yielded([x,y])=a.resume(()) {print!(\"{x} {y}\");}", "1 2"),
			("if let User::Yielded(x)=a.resume(()) {print!(\"{x:?}\");} else {print!(\"no\");}", "no"),
			("if let x=a.resume(()) {print!(\"{x:?}\");}", "Yielded([1, 2])"),
			("for _ in 0..3 {match a.resume(()) {S::Yielded(3)=>print!(\"three \"), S::Complete(x)=>print!(\"end {x}\"), x=>print!(\"{x:?} \")}}", "Yielded([1, 2]) three end 9"),
			("match a.resume(()) {_=>print!(\"any\")}", "any"),
		] {
			let source = std::format!("{head} pub fn main(){{let a={make}; {body}}}");
			assert_eq!(shown(&source), text, "{source}");
		}
	}
}
