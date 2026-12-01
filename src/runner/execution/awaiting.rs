use std::num::NonZeroUsize;

use rune::experimental_core::{
	execute::{Failure, PreparedInvocation, SliceOutcome},
	value::Root,
};

use crate::execute::{Runtime, host_wait_interrupted};

const SLICE: NonZeroUsize = NonZeroUsize::new(1024).unwrap();

/// A file entry uses one budget and one loan of its runtime. `None`
/// means the invocation was interrupted before it settled.
pub(super) fn run(
	driver: &mut Runtime,
	prepared: PreparedInvocation<'_>,
	budget: usize,
) -> Result<Option<Result<Root, Failure>>, String> {
	driver.with_host_wait(|| drive(prepared, budget, crate::host::interrupted))
}

fn drive(
	prepared: PreparedInvocation<'_>,
	budget: usize,
	mut interrupted: impl FnMut() -> bool,
) -> Option<Result<Root, Failure>> {
	let mut invocation = match prepared.start_sliced(budget) {
		Ok(invocation) => invocation,
		Err(error) => return Some(Err(error)),
	};
	loop {
		if interrupted() {
			let _ = invocation.cancel();
			return None;
		}
		match invocation.resume(SLICE) {
			SliceOutcome::Limited => {}
			SliceOutcome::Complete(root) => return Some(Ok(root)),
			SliceOutcome::Failed(_) if host_wait_interrupted() => return None,
			SliceOutcome::Failed(error) => return Some(Err(error)),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use rune::experimental_core::{
		error::{ErrorKind, Refusal},
		execute::{Executor, ExecutorLimits},
		frontend,
		heap::{Limits, Store},
	};
	use rune::{Context, Diagnostics, Hash, Source, Sources};

	fn sources(text: &str) -> Sources {
		let mut sources = Sources::new();
		sources.insert(Source::memory(text).unwrap()).unwrap();
		sources
	}

	#[test]
	fn the_file_policy_is_required_and_does_not_admit_a_private_async_main() {
		let context = Context::with_default_modules().unwrap();
		let mut diagnostics = Diagnostics::new();
		let error = frontend::compile(
			&mut sources("pub async fn main() { 7 }"),
			&context,
			&mut diagnostics,
			1,
		)
		.err()
		.unwrap();
		assert_eq!(error.refusal, Some(Refusal::AsyncFunction));

		let mut diagnostics = Diagnostics::new();
		let error = frontend::compile_file(
			&mut sources("async fn main() { 7 }"),
			&context,
			&mut diagnostics,
			1,
		)
		.err()
		.unwrap();
		assert_eq!(error.refusal, Some(Refusal::AsyncFunction));
	}

	#[test]
	fn file_entry_uses_the_root_convention_and_validates_unused_helpers() {
		let context = Context::with_default_modules().unwrap();
		let (_program, mode) = frontend::compile_file(
			&mut sources("mod nested { pub async fn main() { 7 } } pub fn main() { 9 }"),
			&context,
			&mut Diagnostics::new(),
			1,
		)
		.unwrap();
		assert!(matches!(mode, frontend::FileEntry::Sync));
		for (source, refusal, site) in [
			(
				"async fn f(){7} pub async fn main(){let x=f(); let alias=x; alias.await}",
				Refusal::AwaitRequired,
				"f()",
			),
			(
				"async fn f(){7} pub async fn main(){let x=f(); x.await; x.await}",
				Refusal::AwaitRequired,
				"f()",
			),
			(
				"async fn f(){7} pub async fn main(){let x=f(); for i in 0..2 {x.await;} }",
				Refusal::AwaitRequired,
				"f()",
			),
			(
				"async fn f(){7} pub async fn main(){let x=f(); while x.await == 7 {} }",
				Refusal::AwaitRequired,
				"f()",
			),
			(
				"async fn f(){7} pub async fn main(){let x=f(); let get=|| x; 7}",
				Refusal::AwaitRequired,
				"f()",
			),
			(
				"async fn f(){7} pub fn main(){let x=f(); x}",
				Refusal::AwaitRequired,
				"f()",
			),
			(
				"async fn f(){7} fn pass(x){x} pub async fn main(){let x=f(); pass(x).await}",
				Refusal::AwaitRequired,
				"f()",
			),
			(
				"async fn f(){7} pub async fn main(){let x=f(); select {v=x => v, _=x => 2}}",
				Refusal::AwaitRequired,
				"f()",
			),
			(
				"pub async fn main(){let bad=effect(42); let good=id(7); select {v=bad=>v,v=good=>v}} async fn effect(x){let y=x; y} async fn id(x){x}",
				Refusal::AwaitRequired,
				"effect(42)",
			),
			(
				"async fn id(x){x} pub async fn main(){let bad=id(42); select {v=bad=>v}; bad.await}",
				Refusal::AwaitRequired,
				"id(42)",
			),
			(
				"async fn f(){7} pub async fn main(){let h=f; h().await}",
				Refusal::FutureValue,
				"f",
			),
			(
				"async fn f(){7} pub fn main(){f()}",
				Refusal::AwaitRequired,
				"f()",
			),
			(
				"fn f(){7} pub async fn main(){f().await}",
				Refusal::Await,
				"f()",
			),
			(
				"async fn unused(){(async {7}).await} pub fn main(){7}",
				Refusal::AsyncBlock,
				"async {7}",
			),
			(
				"pub async fn main(){let h=async || 7; let alias=h; alias().await}",
				Refusal::CallClosure,
				"async || 7",
			),
			(
				"async fn stream(){yield 1;} pub fn main(){let _s=stream(); 7}",
				Refusal::Yield,
				"stream()",
			),
			(
				"async fn s(){yield 1;} pub async fn main(){let a=s();let f=a.next();f.await}",
				Refusal::Yield,
				"s()",
			),
			(
				"async fn s(){yield 1;} pub async fn main(){let a=s();let b=a;b.next().await}",
				Refusal::Yield,
				"s()",
			),
			(
				"async fn s(){yield 1;} pub async fn main(){let a=s();select{_=a.next()=>(),_=a.next()=>()}}",
				Refusal::Select,
				"a.next()",
			),
			(
				"async fn f(){7} pub async fn main(){select { x=f() => x }}",
				Refusal::Select,
				"select",
			),
		] {
			let error =
				frontend::compile_file(&mut sources(source), &context, &mut Diagnostics::new(), 1)
					.err()
					.unwrap();
			assert_eq!(error.refusal, Some(refusal), "{source}: {error:?}");
			let at = error.location.unwrap();
			let span = &source[at.start as usize..at.end as usize];
			assert!(span.contains(site), "{source}: {refusal:?} at {span:?}");
		}
	}

	#[test]
	fn named_file_awaits_unwind_every_live_frame() {
		let context = Context::with_default_modules().unwrap();
		for (body, outcome) in [
			("buf", None),
			("1 / 0", Some(ErrorKind::DivisionByZero)),
			("leaf(buf).await", Some(ErrorKind::FrameCapacity)),
		] {
			let source = format!(
				"async fn leaf(arg) {{ let buf=[arg]; {body} }} async fn outer() {{ let pending=leaf([7]); let retained=[1]; pending.await }} pub async fn main() {{ outer().await }}"
			);
			assert_async_cleanup(&context, &source, 1024, 8, outcome);
		}
	}

	#[test]
	fn an_unproved_async_closure_has_a_located_frontend_refusal() {
		let mut context = Context::with_default_modules().unwrap();
		crate::time::install(&mut context).unwrap();
		for (body, refusal, site) in [
			(
				"let f=(async || {time::sleep(1).await?;7})(); f.await",
				Refusal::Await,
				"time::sleep(1).await?",
			),
			(
				"let f=(async || 7)(); f.await; f.await",
				Refusal::CallClosure,
				"async || 7",
			),
			(
				"let f=(async || 7)(); let alias=f; alias.await",
				Refusal::CallClosure,
				"async || 7",
			),
			(
				"let n=7; let f=(async || n)(); f.await",
				Refusal::CallClosure,
				"async || n",
			),
			(
				"let c=async || 7; let f=c(); f.await",
				Refusal::CallClosure,
				"async || 7",
			),
			("pass(async || 7)", Refusal::CallClosure, "async || 7"),
		] {
			let source = format!("pub async fn main(){{{body}}} fn pass(_){{7}}");
			let error =
				frontend::compile_file(&mut sources(&source), &context, &mut Diagnostics::new(), 1)
					.err()
					.unwrap();
			assert_eq!(error.refusal, Some(refusal), "{body}: {error:?}");
			let at = error.location.unwrap();
			assert_eq!(&source[at.start as usize..at.end as usize], site);
		}
	}

	#[test]
	fn async_closure_callbacks_unwind_the_capture_on_every_exit() {
		let context = Context::with_default_modules().unwrap();
		for (body, fuel, frames, outcome) in [
			("[n,x]", 1024, 8, None),
			("1/0", 1024, 8, Some(ErrorKind::DivisionByZero)),
			("loop {}", 64, 8, Some(ErrorKind::FuelExhausted)),
			("[n,x]", 1024, 2, Some(ErrorKind::FrameCapacity)),
		] {
			let source = format!(
				"async fn invoke(cb){{cb([1]).await}} pub async fn main(){{let n=[7]; invoke(async |x|{{let buf=[n,x];{body}}}).await}}"
			);
			assert_async_cleanup(&context, &source, fuel, frames, outcome);
		}
	}

	#[test]
	fn callback_parameters_require_literals_at_every_incoming_call() {
		let context = Context::with_default_modules().unwrap();
		for source in [
			"async fn f(cb){cb(1).await} pub async fn main(){f(async |x| x).await; f(7).await}",
			"async fn f(cb){cb(1).await} pub async fn main(){let unused=f(7); f(async |x| x).await}",
			"async fn f(cb){cb(1).await} pub async fn main(){f(async || 7).await}",
			"async fn f(cb){cb(1).await} pub async fn main(){7}",
			"async fn f(cb){let alias=||cb; cb(1).await} pub async fn main(){f(async |x| x).await}",
			"async fn f(cb){cb(1).await} pub async fn main(){let v=async |x|x; f(v).await}",
		] {
			let err =
				frontend::compile_file(&mut sources(source), &context, &mut Diagnostics::new(), 1)
					.err()
					.expect(source);
			assert!(
				matches!(err.refusal, Some(Refusal::CallClosure | Refusal::Await)),
				"{source}: {err:?}"
			);
			let at = err.location.unwrap();
			assert!(at.end > at.start);
		}
		for body in ["cb(1).await", "7"] {
			let source =
				format!("pub async fn f(cb){{{body}}} pub async fn main(){{f(async |x| x).await}}");
			let (program, _) =
				frontend::compile_file(&mut sources(&source), &context, &mut Diagnostics::new(), 1)
					.unwrap();
			let main = program.function(Hash::type_hash(["main"])).unwrap();
			let f = program.function(Hash::type_hash(["f"])).unwrap();
			assert!(program.entry_eligible(main));
			assert!(!program.entry_eligible(f));
			let mut store = Store::new(Limits::default()).unwrap();
			let value = store.root_i64(7);
			let mut exec = Executor::new().unwrap();
			let failure = exec
				.prepare(&program, &mut store, f, &[&value])
				.err()
				.unwrap();
			assert!(matches!(
				failure,
				rune::experimental_core::execute::PrepareError::Refused(Refusal::Entry)
			));
			store.root_release(value).unwrap();
		}
	}

	#[test]
	fn a_held_async_closure_releases_its_arguments_and_body_frame_on_every_exit() {
		let context = Context::with_default_modules().unwrap();
		for (body, use_site, fuel, frames, outcome) in [
			("arg", "pending.await", 1024, 8, None),
			("1 / 0", "7", 1024, 1, None),
			("arg", "1 / 0", 1024, 8, Some(ErrorKind::DivisionByZero)),
			(
				"1 / 0",
				"pending.await",
				1024,
				8,
				Some(ErrorKind::DivisionByZero),
			),
			(
				"loop {}",
				"pending.await",
				64,
				8,
				Some(ErrorKind::FuelExhausted),
			),
			(
				"arg",
				"pending.await",
				1024,
				1,
				Some(ErrorKind::FrameCapacity),
			),
		] {
			let source = format!(
				"pub async fn main(){{let pending=(async |arg| {{let buf=[arg]; {body}}})([7]);{use_site}}}"
			);
			assert_async_cleanup(&context, &source, fuel, frames, outcome);
		}
	}

	#[test]
	fn ready_select_releases_live_losers_on_every_exit() {
		let context = Context::with_default_modules().unwrap();
		for (body, fuel, frames, outcome) in [
			(
				"let x=select {v=a=>v,v=b=>v}; let y=select {v=b=>v,v=a=>v}; x[0]+y[0]",
				1024,
				8,
				None,
			),
			("select {v=a=>return v,v=b=>return v}", 1024, 8, None),
			(
				"select {_=a=>1/0,_=b=>1/0}",
				1024,
				8,
				Some(ErrorKind::DivisionByZero),
			),
			// The loop shares its finite fuel across repeated drives and exhaustion.
			(
				"loop { select {_=a=>(),_=b=>(),default=>()}; }",
				64,
				8,
				Some(ErrorKind::FuelExhausted),
			),
			// There is only room for main. Eagerly entering either callee fails.
			("if false { select {_=a=>1,_=b=>2}; } 0", 1024, 1, None),
		] {
			let source = format!(
				"async fn id(v){{v}} pub async fn main(){{let a=id([7]); let b=id([8]); {body}}}"
			);
			assert_async_cleanup(&context, &source, fuel, frames, outcome);
		}
	}

	#[test]
	fn stream_local_async_closure_releases_captures_across_yields_and_exits() {
		let context = Context::with_default_modules().unwrap();
		for (result, drain, fuel, frames, error) in [
			(
				"[value,x]",
				"s.next().await; s.next().await; s.next().await",
				1024,
				8,
				None,
			),
			("[value,x]", "s.next().await; 7", 1024, 8, None),
			(
				"1/0",
				"s.next().await; s.next().await",
				1024,
				8,
				Some(ErrorKind::DivisionByZero),
			),
			(
				"loop {}",
				"s.next().await; s.next().await",
				128,
				8,
				Some(ErrorKind::FuelExhausted),
			),
			(
				"[value,x]",
				"s.next().await; s.next().await",
				1024,
				2,
				Some(ErrorKind::FrameCapacity),
			),
		] {
			let source = format!(
				"async fn seq(){{let value=[7];let cb=async |x|{{let held=[x,value];{result}}};yield 1;yield cb([9]).await;}} pub async fn main(){{let s=seq();{drain}}}"
			);
			assert_async_cleanup(&context, &source, fuel, frames, error);
		}
	}

	#[test]
	fn escaping_async_closure_is_refused_at_the_literal() {
		let context = Context::with_default_modules().unwrap();
		for use_site in [
			"cb=async || 8;yield cb().await",
			"let alias=cb;yield alias().await",
			"yield cb",
			"yield 1;return cb",
			"let nested=||cb;yield 1",
			"consume(cb);yield 1",
			"let values=[cb];yield 1",
			"let future=cb();yield future.await",
		] {
			let source = format!(
				"fn consume(_){{}} async fn seq(){{let cb=async || 7;{use_site};}} pub async fn main(){{let s=seq();s.next().await}}"
			);
			let error =
				frontend::compile_file(&mut sources(&source), &context, &mut Diagnostics::new(), 1)
					.err()
					.unwrap();
			assert_eq!(
				error.refusal,
				Some(Refusal::CallClosure),
				"{source}: {error:?}"
			);
			let at = error.location.unwrap();
			assert_eq!(
				&source[at.start as usize..at.end as usize],
				"async || 7",
				"{source}"
			);
		}
	}

	#[test]
	fn stream_await_rejects_transitive_host_waits_at_the_host_site() {
		let mut context = Context::with_default_modules().unwrap();
		crate::time::install(&mut context).unwrap();
		let source = "async fn leaf(){time::sleep(1).await?;7} async fn next(){leaf().await} async fn seq(){yield next().await;} pub async fn main(){let s=seq();s.next().await}";
		let error =
			frontend::compile_file(&mut sources(source), &context, &mut Diagnostics::new(), 1)
				.err()
				.unwrap();
		assert_eq!(error.refusal, Some(Refusal::Await));
		let at = error.location.unwrap();
		assert!(source[at.start as usize..at.end as usize].contains("time::sleep(1)"));
	}

	#[test]
	fn stream_packets_unwind_on_every_exit() {
		let context = Context::with_default_modules().unwrap();
		for (body, fuel, outcome) in [
			("a.next().await; a.next().await; a.next().await", 1024, None),
			(
				"select {_=a.next()=>return 1, _=b.next()=>return 2}",
				1024,
				None,
			),
			(
				"a.next().await; b.next().await; 1/0",
				1024,
				Some(ErrorKind::DivisionByZero),
			),
			(
				"loop { a.next().await; }",
				100,
				Some(ErrorKind::FuelExhausted),
			),
			("a.next().await; 7", 1024, None),
		] {
			let source = format!(
				"async fn seq(v){{let held=[v];yield held[0]; held}} pub async fn main(){{let a=seq([7]);let b=seq([9]);{body}}}"
			);
			assert_async_cleanup(&context, &source, fuel, 8, outcome);
		}
		let exhausted = "use std::ops::generator::GeneratorState; async fn seq(){let arg=yield [1];arg} pub async fn main(){let s=seq();if let GeneratorState::Yielded(v)=s.resume(()).await {v[0];} if let GeneratorState::Complete(v)=s.resume([7]).await {v[0];} if let GeneratorState::Complete(v)=s.resume([8]).await {v[0];}}";
		assert_async_cleanup(
			&context,
			exhausted,
			1024,
			8,
			Some(ErrorKind::AccessConflict),
		);
	}

	fn assert_async_cleanup(
		context: &Context,
		source: &str,
		fuel: usize,
		frames: usize,
		outcome: Option<ErrorKind>,
	) {
		let (program, _) =
			frontend::compile_file(&mut sources(source), context, &mut Diagnostics::new(), 1)
				.unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		for native in [false, true] {
			let mut executor = Executor::with_limits(ExecutorLimits {
				frames,
				..ExecutorLimits::default()
			})
			.unwrap();
			executor.set_native_enabled(native);
			let mut store = Store::new(Limits::default()).unwrap();
			match executor
				.prepare(&program, &mut store, main, &[])
				.unwrap()
				.invoke(fuel)
			{
				Ok(root) => {
					assert_eq!(outcome, None);
					store.root_release(root).unwrap();
				}
				Err(failure) => {
					assert_eq!(Some(failure.error.kind), outcome);
					assert!(failure.cleanup_error.is_none());
				}
			}
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));

			// Visit every suspension boundary, including after the leaf owns
			// its buffer. Abandon and cancel from that same boundary.
			for cut in 0..256 {
				let mut settled = false;
				for cancel in [false, true] {
					let mut invocation = executor
						.prepare(&program, &mut store, main, &[])
						.unwrap()
						.start_sliced(fuel)
						.unwrap();
					let mut result = SliceOutcome::Limited;
					for _ in 0..cut {
						result = invocation.resume(NonZeroUsize::MIN);
						if !matches!(result, SliceOutcome::Limited) {
							break;
						}
					}
					if cancel && matches!(result, SliceOutcome::Limited) {
						let failure = invocation.cancel();
						assert_eq!(failure.error.kind, ErrorKind::Cancelled);
						assert!(failure.cleanup_error.is_none());
					}
					drop(invocation);
					match result {
						SliceOutcome::Complete(root) => {
							assert_eq!(outcome, None);
							store.root_release(root).unwrap();
							settled = true;
						}
						SliceOutcome::Failed(failure) => {
							assert_eq!(Some(failure.error.kind), outcome);
							assert!(failure.cleanup_error.is_none());
							settled = true;
						}
						SliceOutcome::Limited => {}
					}
					assert!(executor.is_idle());
					assert_eq!(
						(store.live_entries(), store.payload_bytes()),
						(0, 0),
						"{source} at {cut}"
					);
				}
				if settled {
					break;
				}
				assert!(cut < 255, "the witness must reach a terminal boundary");
			}
			store.close().unwrap();
		}
	}

	#[test]
	fn abandoned_arguments_are_released_on_scope_exit_and_frame_unwind() {
		let context = Context::with_default_modules().unwrap();
		// A single heap entry must suffice for the second vector after the
		// inner scope ends. Running the abandoned body would divide by zero.
		for (body, fails) in [
			("{ let pending=unused([1]); } [2]", false),
			("let pending=unused([1]); return 7;", false),
			("let pending=unused([1]); 7/0", true),
		] {
			let source = format!("async fn unused(v) {{ 1/0 }} pub fn main() {{ {body} }}");
			let (program, mode) =
				frontend::compile_file(&mut sources(&source), &context, &mut Diagnostics::new(), 1)
					.unwrap();
			assert!(matches!(mode, frontend::FileEntry::Sync));
			let entry = program.function(Hash::type_hash(["main"])).unwrap();
			for native in [false, true] {
				let mut executor = Executor::new().unwrap();
				executor.set_native_enabled(native);
				for sliced in [false, true] {
					let mut store = Store::new(Limits {
						entries: 1,
						..Default::default()
					})
					.unwrap();
					let prepared = executor.prepare(&program, &mut store, entry, &[]).unwrap();
					let result = if sliced {
						drive(prepared, 1024, || false).unwrap()
					} else {
						prepared.invoke(1024)
					};
					match result {
						Ok(root) => {
							assert!(!fails);
							store.root_release(root).unwrap();
						}
						Err(failure) => {
							assert!(fails);
							assert_eq!(failure.error.kind, ErrorKind::DivisionByZero);
							assert!(failure.cleanup_error.is_none());
						}
					}
					assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
					store.close().unwrap();
				}
			}
		}
	}

	#[cfg(unix)]
	#[test]
	fn a_held_call_releases_its_arguments_on_host_wait_interrupt() {
		// SIGINT belongs to the process. Give the witness its own process so
		// concurrent tests neither clear its flag nor receive the interrupt.
		const CHILD: &str = "RNX_TEST_HELD_WAIT_CHILD";
		if std::env::var_os(CHILD).is_none() {
			let test = "runner::execution::awaiting::tests::a_held_call_releases_its_arguments_on_host_wait_interrupt";
			let child = std::process::Command::new(std::env::current_exe().unwrap())
				.args(["--exact", test, "--nocapture"])
				.env(CHILD, "1")
				.output()
				.unwrap();
			assert!(
				child.status.success(),
				"{}",
				String::from_utf8_lossy(&child.stderr)
			);
			assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
			return;
		}
		crate::platform::watch_for_interrupt();
		let mut context = Context::with_default_modules().unwrap();
		let mut module = rune::Module::with_crate("control").unwrap();
		module
			.host_function_await(
				"wait",
				|n: i64| async move { n },
				|n: i64| {
					crate::execute::with_native_wait(async {
						// This poll occurs inside the loan, after the held call entered.
						// SAFETY: raise delivers SIGINT to this thread's installed handler.
						assert_eq!(unsafe { libc::raise(libc::SIGINT) }, 0);
						tokio::time::sleep(std::time::Duration::from_secs(2)).await;
						n
					})
					.map(rune::Value::from)
				},
				rune::host::OutputCertificate {
					nodes: &[rune::host::OutputShape::Scalar(rune::host::HostType::I64)],
					root: 0,
				},
			)
			.unwrap();
		context.install(module).unwrap();
		let source = "async fn leaf(arg){ control::wait(arg[0]).await } pub async fn main(){ let pending=leaf([7]); pending.await }";
		let (program, _) =
			frontend::compile_file(&mut sources(source), &context, &mut Diagnostics::new(), 1)
				.unwrap();
		let entry = program.function(Hash::type_hash(["main"])).unwrap();
		let mut runtime = Runtime::new().unwrap();
		for native in [false, true] {
			let mut executor = Executor::new().unwrap();
			executor
				.set_host_runtime(Some(context.execution_runtime().unwrap()))
				.unwrap();
			executor.set_native_enabled(native);
			for sliced in [false, true] {
				crate::host::clear_interrupt();
				let mut store = Store::new(Limits::default()).unwrap();
				let prepared = executor.prepare(&program, &mut store, entry, &[]).unwrap();
				runtime
					.with_host_wait(|| {
						if sliced {
							assert!(drive(prepared, 1024, crate::host::interrupted).is_none());
						} else {
							let failure = prepared.invoke(1024).unwrap_err();
							assert!(failure.cleanup_error.is_none());
							assert!(host_wait_interrupted());
						}
					})
					.unwrap();
				assert!(crate::host::interrupted());
				assert!(executor.is_idle());
				assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
				store.close().unwrap();
			}
		}
		crate::host::clear_interrupt();
		runtime.drain_shutdown().unwrap();
	}

	#[test]
	fn a_settled_value_or_unrelated_error_wins_over_a_late_interrupt() {
		let context = Context::with_default_modules().unwrap();
		for (source, fails) in [
			(
				"async fn leaf(){7} pub async fn main() { leaf().await }",
				false,
			),
			(
				"async fn leaf(){1/0} pub async fn main() { leaf().await }",
				true,
			),
		] {
			let (program, mode) =
				frontend::compile_file(&mut sources(source), &context, &mut Diagnostics::new(), 1)
					.unwrap();
			assert!(matches!(mode, frontend::FileEntry::Async));
			let entry = program.function(Hash::type_hash(["main"])).unwrap();
			let mut store = Store::new(Limits::default()).unwrap();
			let mut executor = Executor::new().unwrap();
			let prepared = executor.prepare(&program, &mut store, entry, &[]).unwrap();
			let mut checks = 0;
			let outcome = drive(prepared, 1024, || {
				checks += 1;
				checks > 1
			});
			match (outcome, fails) {
				(Some(Ok(root)), false) => store.root_release(root).unwrap(),
				(Some(Err(error)), true) => assert_eq!(error.error.kind, ErrorKind::DivisionByZero),
				_ => panic!("the settled outcome was lost for {source}"),
			}
			assert_eq!(checks, 1, "{source}");
			store.close().unwrap();
		}
	}
}
