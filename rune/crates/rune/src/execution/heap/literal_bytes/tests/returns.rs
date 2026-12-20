use super::*;

fn file(source: &str) -> Result<frontend::Program> {
	let mut sources = Sources::new();
	sources.insert(Source::memory(source)?)?;
	let context = Context::with_default_modules().unwrap();
	Ok(frontend::compile_file(&mut sources, &context, &mut Diagnostics::new(), 1)?.0)
}

#[test]
fn clone_drops_spare_capacity_and_is_independent() {
	let mut store = Store::new(Limits::default()).unwrap();
	for (words, len, push) in [
		(&[][..], 0, false),
		(&[97][..], 1, false),
		(&[97][..], 1, true),
	] {
		let source = store.materialize_literal_bytes(words, len).unwrap();
		if push {
			store.push_local_byte(source, Value::U64(98)).unwrap();
		}
		let before = store.local_bytes(source).unwrap().as_slice().to_vec();
		let copy = store.clone_local_bytes(source).unwrap();
		assert_ne!(source, copy);
		store.push_local_byte(source, Value::U64(255)).unwrap();
		assert_eq!(store.local_bytes(copy).unwrap().as_slice(), before);
		assert_eq!(store.local_bytes(copy).unwrap().capacity(), before.len());
		store.release(copy).unwrap();
		store.release(source).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

const CHAIN: &str = r#"fn leaf(){let b=b"a";b.push(98);b.clone()}
	fn relay(){return leaf();} pub fn main(){relay()}"#;

#[test]
fn only_file_observation_can_receive_the_forwarded_clone() {
	let program = file(CHAIN).unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let mut executor = Executor::new().unwrap();
	for name in ["leaf", "relay", "main"] {
		let id = program.function(Hash::type_hash([name])).unwrap();
		assert!(!program.entry_eligible(id));
		assert!(executor.prepare(&program, &mut store, id, &[]).is_err());
		assert_eq!(
			executor
				.invoke(&program, &mut store, id, &[], 500)
				.unwrap_err()
				.error
				.refusal,
			Some(Refusal::Entry)
		);
		if name != "main" {
			assert!(executor
				.prepare_byte_file(&program, &mut store, id, &[])
				.is_err());
		}
	}
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	TRACE.replace(Some(std::vec::Vec::new()));
	let prepared = executor
		.prepare_byte_file(&program, &mut store, main, &[])
		.unwrap();
	let observed = prepared
		.invoke(500, 1, |prefix, len| (prefix.to_vec(), len))
		.unwrap()
		.unwrap();
	assert_eq!(observed, (b"a".to_vec(), 2));
	let trace = TRACE.take().unwrap();
	assert_eq!(trace.len(), 2);
	assert_ne!(trace[0].handle, trace[1].handle);
	assert_eq!((trace[1].capacity, trace[1].charged), (2, 10));
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	assert!(compile(CHAIN).err().unwrap().location.is_some());

	// A held copy and the sealed result are separate admissions.
	let source = CHAIN.replace("b.clone()", "let c=b.clone();b.clone()");
	let program = file(&source).unwrap();
	let main = program.byte_file_main.unwrap();
	for sliced in [false, true] {
		TRACE.replace(Some(std::vec::Vec::new()));
		let entry = executor
			.prepare_byte_file(&program, &mut store, main, &[])
			.unwrap();
		if sliced {
			let mut call = entry.for_slicing_test().start_sliced(500).unwrap();
			loop {
				match call.resume(NonZeroUsize::MIN) {
					SliceOutcome::Limited => continue,
					SliceOutcome::Complete(root) => {
						drop(call);
						store.root_release(root).unwrap();
						break;
					}
					SliceOutcome::Failed(e) => panic!("{e:?}"),
				}
			}
		} else {
			let bytes = entry
				.invoke(500, 2, |prefix, _| prefix.to_vec())
				.unwrap()
				.unwrap();
			assert_eq!(bytes, b"ab");
		}
		let trace = TRACE.take().unwrap();
		assert_eq!(trace.len(), 3);
		for (i, item) in trace.iter().enumerate().skip(1) {
			assert_eq!(item.bytes, b"ab");
			assert_eq!(
				(item.live, item.capacity, item.charged),
				(i + 1, 2, 8 + 2 * i)
			);
			assert!(trace[..i].iter().all(|prev| prev.handle != item.handle));
		}
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[test]
fn every_caller_must_forward_and_the_original_stays_local() {
	for extra in [
		"leaf().len()",
		"[leaf()]",
		"id(leaf())",
		"{leaf(); 0}",
		"{let f=leaf;f()}",
		"{let f=relay;f()}",
		"main()",
	] {
		let source =
			std::format!(r#"{CHAIN} fn id(x){{x}} pub fn other(){{println!("marker"); {extra}}}"#);
		let err = file(&source).err().expect(&source);
		assert_eq!(err.refusal, Some(Refusal::ByteStr), "{source}: {err:?}");
		assert!(err.location.is_some());
	}
	for source in [
		r#"pub fn main(){let b=b"ab";b}"#,
		r#"pub fn main(){let b=b"ab";let c=b.clone();c}"#,
		r#"pub fn main(){let b=b"ab";let c=b.clone();c.clone()}"#,
		r#"pub fn main(){let b=b"ab";let c=b.clone();return c.clone()}"#,
		r#"fn leaf(){let b=b"ab";let c=b.clone();b.clone()} pub fn main(){leaf().len()}"#,
	] {
		assert_eq!(file(source).err().unwrap().refusal, Some(Refusal::ByteStr));
	}
}

#[test]
fn byte_return_exits_release_each_frame_in_both_drivers() {
	for (before, fuel, limit, expected) in [
		("", 200, 20, None),
		("", 200, 8, Some(ErrorKind::StoreCapacity)),
		("panic!(\"stop\");", 200, 20, Some(ErrorKind::Panic)),
		("loop{};", 24, 20, Some(ErrorKind::FuelExhausted)),
		("loop{};", 200, 20, Some(ErrorKind::Cancelled)),
	] {
		let source = CHAIN.replace("b.clone()", &std::format!("{before}b.clone()"));
		let program = file(&source).unwrap();
		let main = program.byte_file_main.unwrap();
		for sliced in [false, true] {
			let mut executor = Executor::new().unwrap();
			let mut store = Store::new(Limits {
				entries: 4,
				bytes: limit,
			})
			.unwrap();
			let entry = executor
				.prepare_byte_file(&program, &mut store, main, &[])
				.unwrap();
			if expected == Some(ErrorKind::Cancelled) {
				crate::execution::execute::cancel_at_charge_for_test(Some(5));
			}
			let outcome = if sliced {
				let mut call = entry.for_slicing_test().start_sliced(fuel).unwrap();
				loop {
					match call.resume(NonZeroUsize::MIN) {
						SliceOutcome::Limited => {}
						SliceOutcome::Complete(root) => {
							drop(call);
							store.root_release(root).unwrap();
							break None;
						}
						SliceOutcome::Failed(e) => break Some(e.error.kind),
					}
				}
			} else {
				entry
					.invoke(fuel, 2, |_, _| ())
					.map(|res| res.unwrap())
					.err()
					.map(|e| e.error.kind)
			};
			crate::execution::execute::cancel_at_charge_for_test(None);
			assert_eq!(outcome, expected, "sliced={sliced} {source}");
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}
