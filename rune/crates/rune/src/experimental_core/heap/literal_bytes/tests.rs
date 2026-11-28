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
