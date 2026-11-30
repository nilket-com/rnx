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
				"async fn f(){7} pub async fn main(){let x=f(); x.await}",
				Refusal::AwaitRequired,
				"f()",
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
				"pub async fn main(){let h=async || 7; h().await}",
				Refusal::CallClosure,
				"async || 7",
			),
			(
				"async fn stream(){yield 1;} pub fn main(){let _s=stream(); 7}",
				Refusal::Yield,
				"yield 1",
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
				"async fn leaf(arg) {{ let buf=[arg]; {body} }} async fn outer() {{ leaf([7]).await }} pub async fn main() {{ outer().await }}"
			);
			let (program, _) =
				frontend::compile_file(&mut sources(&source), &context, &mut Diagnostics::new(), 1)
					.unwrap();
			let main = program.function(Hash::type_hash(["main"])).unwrap();
			for native in [false, true] {
				let mut executor = Executor::with_limits(ExecutorLimits {
					frames: 8,
					..ExecutorLimits::default()
				})
				.unwrap();
				executor.set_native_enabled(native);
				let mut store = Store::new(Limits::default()).unwrap();
				// Visit every suspension boundary, including after the leaf owns
				// its buffer. Abandon and cancel from that same boundary.
				for cut in 0..256 {
					let mut settled = false;
					for cancel in [false, true] {
						let mut invocation = executor
							.prepare(&program, &mut store, main, &[])
							.unwrap()
							.start_sliced(1024)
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
							"{body} at {cut}"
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
