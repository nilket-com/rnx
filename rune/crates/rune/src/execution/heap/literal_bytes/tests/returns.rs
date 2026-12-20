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
	check_scalar_entry();
	check_mixed_entry();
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
	check_mixed_seal();
	let held = r#"fn leaf(){let b=b"ab";let c=b.clone();b.clone()} pub fn main(){leaf().len()}"#;
	file(held).unwrap();
	frontend::byte_returns::INVALIDATE_SITE.set(true);
	let error = file(held).err().unwrap();
	assert!(!frontend::byte_returns::INVALIDATE_SITE.get());
	assert_eq!(error.refusal, Some(Refusal::ByteStr));
	let at = error.location.unwrap();
	assert_eq!(&held[at.start as usize..at.end as usize], r#"b"ab""#);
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
	] {
		assert_eq!(file(source).err().unwrap().refusal, Some(Refusal::ByteStr));
	}
}

#[test]
fn byte_return_exits_release_each_frame_in_both_drivers() {
	check_scalar_exits();
	check_mixed_exits();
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

fn check_scalar_entry() {
	use crate::execution::code::{Op, LOCAL_BYTES_LEN};
	// The certified operand precedes all six-word format records.
	// An ordinary Vec length leaves the same pool without that word.
	for (result, certified) in [(r#"let b=b"ab";b.clone()"#, true), ("[1,2,3]", false)] {
		let source = std::format!(
			r#"fn leaf(){{{result}}} pub fn main(){{println!("{{:04}} {{:03}}",7,5);leaf().len()}}"#
		);
		let program = file(&source).unwrap();
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		let f = program.code.function(main).unwrap();
		let mut specs = std::vec::Vec::new();
		let mut lengths = 0;
		for pc in 0..f.len() {
			match f.operation(pc).unwrap() {
				Op::Template {
					args_start,
					args_len,
					..
				} => {
					let parts = &f.args[args_start as usize..(args_start + args_len) as usize];
					specs.extend(
						parts
							.as_chunks::<2>()
							.0
							.iter()
							.filter(|pair| pair[1] >= 2)
							.map(|pair| pair[1] as usize - 2),
					);
				}
				Op::Len { .. } => {
					assert!(!certified);
					lengths += 1;
				}
				Op::Call {
					function: LOCAL_BYTES_LEN,
					args_start,
					args_len: 1,
					..
				} => {
					assert!(certified);
					assert_eq!(args_start as usize + 1, specs[0]);
					lengths += 1;
				}
				_ => (),
			}
		}
		assert_eq!(lengths, 1);
		assert_eq!(specs, [f.args.len() - 12, f.args.len() - 6]);
	}
	for tail in ["relay().len()", "return (relay()).len();"] {
		let source = CHAIN.replace("main(){relay()}", &std::format!("main(){{{tail}}}"));
		let program = file(&source).unwrap();
		assert!(!program.returns_file_bytes());
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		let relay = program.function(Hash::type_hash(["relay"])).unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let mut executor = Executor::new().unwrap();
		for name in ["leaf", "relay", "main"] {
			let id = program.function(Hash::type_hash([name])).unwrap();
			assert_eq!(program.entry_eligible(id), id == main);
			assert!(executor
				.prepare_byte_file(&program, &mut store, id, &[])
				.is_err());
			if id != main {
				assert!(executor.prepare(&program, &mut store, id, &[]).is_err());
				assert_eq!(
					executor
						.invoke(&program, &mut store, id, &[], 500)
						.unwrap_err()
						.error
						.refusal,
					Some(Refusal::Entry)
				);
			}
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}

		// Returning the scalar root must not be what finally drops the copy.
		let f = program.code.function(main).unwrap();
		let mut ops = (0..f.len()).map(|pc| f.operation(pc).unwrap());
		let Some(Op::Call {
			out: slot,
			function,
			..
		}) = ops.next()
		else {
			panic!("{tail}")
		};
		assert_eq!(function, relay);
		let Some(Op::Call {
			out,
			function: LOCAL_BYTES_LEN,
			args_start,
			args_len: 1,
		}) = ops.next()
		else {
			panic!("{tail}")
		};
		assert_eq!(f.args[args_start as usize], slot);
		assert_ne!(out, slot);
		assert!(matches!(ops.next(), Some(Op::Release { value }) if value == slot));
		assert!(matches!(ops.next(), Some(Op::Return { value }) if value == out));
	}
}

fn check_scalar_exits() {
	for sliced in [false, true] {
		for (init, bytes, entries, charge) in [
			(r#"let x=b"abc";"#, b"abc".as_slice(), 2, 6),
			(
				r#"let s="abc";let x=s.into_bytes();"#,
				b"abc".as_slice(),
				3,
				6,
			),
			(r#"let x=b"abc";let c=x.clone();"#, b"abc".as_slice(), 3, 9),
			(r#"let x=b"a";x.push(98);"#, b"ab".as_slice(), 2, 10),
			(r#"let x=b"";"#, b"".as_slice(), 2, 0),
			(r#"let s="";let x=s.into_bytes();"#, b"".as_slice(), 3, 0),
		] {
			let source = std::format!("fn leaf(){{{init}x.clone()}}fn relay(){{return leaf();}}pub fn main(){{relay().len()}}");
			for allowance in 0..=2 {
				let limits = if charge == 0 {
					Limits {
						entries: entries - 1 + allowance,
						bytes: 0,
					}
				} else {
					Limits {
						entries,
						bytes: charge - 1 + allowance,
					}
				};
				let error = (allowance == 0).then_some(ErrorKind::StoreCapacity);
				run_scalar(&source, sliced, limits, error, bytes, entries, charge);
			}
		}
		for error in [
			ErrorKind::Panic,
			ErrorKind::FuelExhausted,
			ErrorKind::Cancelled,
		] {
			let before = if error == ErrorKind::Panic {
				r#"panic!("stop");"#
			} else {
				"loop{};"
			};
			let source = std::format!(
				r#"fn leaf(){{let x=b"abc";dbg!(42);{before}x.clone()}}pub fn main(){{leaf().len()}}"#
			);
			run_scalar(
				&source,
				sliced,
				Limits::default(),
				Some(error),
				b"abc",
				2,
				6,
			);
		}
	}
}

fn run_scalar(
	source: &str,
	sliced: bool,
	limits: Limits,
	expected: Option<ErrorKind>,
	bytes: &[u8],
	entries: usize,
	charge: usize,
) {
	use crate::execution::execute::cancel_at_charge_for_test;
	let program = file(source).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(limits).unwrap();
	let mut executor = Executor::new().unwrap();
	for _ in 0..2 {
		executor.test_output = Some(std::vec::Vec::new());
		TRACE.replace(Some(std::vec::Vec::new()));
		READS.replace(Some(std::vec::Vec::new()));
		let entry = executor.prepare(&program, &mut store, main, &[]).unwrap();
		if expected == Some(ErrorKind::Cancelled) {
			cancel_at_charge_for_test(Some(20));
		}
		let result = if sliced {
			let mut call = entry.start_sliced(200).unwrap();
			loop {
				match call.resume(NonZeroUsize::MIN) {
					SliceOutcome::Limited => continue,
					SliceOutcome::Complete(root) => break Ok(root),
					SliceOutcome::Failed(failure) => break Err(failure),
				}
			}
		} else {
			entry.invoke(200)
		};
		cancel_at_charge_for_test(None);
		let trace = TRACE.take().unwrap();
		let reads = READS.take().unwrap();
		let copies =
			usize::from(source.contains("let c=x.clone()")) + usize::from(expected.is_none());
		assert_eq!(trace.len(), 1 + copies, "{source} {expected:?}");
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		match result {
			Ok(root) => {
				assert_eq!(expected, None);
				assert_eq!(store.import(&root).unwrap(), Value::U64(bytes.len() as u64));
				let copy = &trace[copies];
				assert!(trace[..copies].iter().all(|p| p.handle != copy.handle));
				assert_eq!((copy.live, copy.charged), (entries, charge));
				assert_eq!(copy.bytes, bytes);
				assert_eq!(copy.capacity, bytes.len());
				let mut seen = reads.iter().filter(|r| r.handle == copy.handle);
				let read = seen.next().unwrap();
				assert_eq!(
					(read.live, read.charged, read.len),
					(1, bytes.len(), bytes.len())
				);
				assert!(seen.next().is_none());
				store.root_release(root).unwrap();
			}
			Err(failure) => {
				assert_eq!(Some(failure.error.kind), expected, "{source}");
				assert!(failure.cleanup_error.is_none());
				if expected == Some(ErrorKind::StoreCapacity) {
					let loc = failure.error.location.unwrap();
					let start = source.rfind("x.clone()").unwrap();
					assert_eq!(
						(loc.start as usize, loc.end as usize),
						(start, start + "x.clone()".len())
					);
				}
			}
		}
		let output: &[u8] = if source.contains("dbg!") {
			b"42\n"
		} else {
			b""
		};
		assert_eq!(executor.test_output.as_deref(), Some(output));
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

const MIXED: &str = r#"fn leaf(){let x=b"abc";match x {b"abc"=>42,_=>x}}
 fn relay(){return leaf();} pub fn main(){relay()}"#;

fn check_mixed_entry() {
	use crate::execution::execute::PrepareError;
	let mut executor = Executor::new().unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let program = file(MIXED).unwrap();
	assert!(program.needs_file_observer());
	assert!(!program.returns_file_bytes());
	executor.request_cancel();
	for name in ["leaf", "relay", "main"] {
		let id = program.function(Hash::type_hash([name])).unwrap();
		assert!(!program.entry_eligible(id));
		assert!(matches!(
			executor.prepare(&program, &mut store, id, &[]),
			Err(PrepareError::Refused(Refusal::Entry))
		));
		assert_eq!(
			executor
				.invoke(&program, &mut store, id, &[], 200)
				.unwrap_err()
				.error
				.refusal,
			Some(Refusal::Entry)
		);
		assert!(matches!(
			executor.prepare_byte_file(&program, &mut store, id, &[]),
			Err(PrepareError::Refused(Refusal::Entry))
		));
		if name != "main" {
			assert!(matches!(
				executor.prepare_file_result(&program, &mut store, id, &[]),
				Err(PrepareError::Refused(Refusal::Entry))
			));
		}
	}
	assert!(matches!(
		executor.prepare_file_result(&program, &mut store, u32::MAX, &[]),
		Err(PrepareError::Refused(Refusal::Entry))
	));
	let arg = file(&MIXED.replace("main()", "main(_)")).unwrap();
	assert!(
		matches!(executor.prepare_file_result(&arg,&mut store,arg.byte_file_main.unwrap(),&[]),Err(PrepareError::Invalid(e)) if e.kind==ErrorKind::ArgumentCount)
	);
	for text in [
		"pub fn main(){42}",
		&CHAIN.replace("main(){relay()}", "main(){relay().len()}"),
	] {
		let scalar = file(text).unwrap();
		let id = scalar.function(Hash::type_hash(["main"])).unwrap();
		assert!(!scalar.needs_file_observer());
		assert!(executor
			.prepare_file_result(&scalar, &mut store, id, &[])
			.is_err());
	}
	let id = program.byte_file_main.unwrap();
	let failure = executor
		.prepare_file_result(&program, &mut store, id, &[])
		.unwrap()
		.invoke(200, 0, |_| panic!("pending cancellation"))
		.unwrap_err();
	assert_eq!(failure.error.kind, ErrorKind::Cancelled);
	assert!(failure.cleanup_error.is_none());
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}

fn check_mixed_seal() {
	for extra in [
		"leaf()",
		"relay()",
		"main()",
		"leaf().len()",
		"leaf",
		"relay",
	] {
		let source = std::format!("{MIXED} pub fn other(){{{extra}}}");
		let e = file(&source).err().expect(&source);
		assert_eq!(e.refusal, Some(Refusal::ByteStr));
		let at = e.location.unwrap();
		assert_eq!(&source[at.start as usize..at.end as usize], r#"b"abc""#);
	}
}

fn check_mixed_exits() {
	let long = "z".repeat(4097);
	let literal = std::format!(r#"let x=b"{long}";"#);
	for (init, bytes, entries, charge) in [
		(r#"let x=b"abc";"#, "abc", 1, 3),
		(r#"let s="abc";let x=s.into_bytes();"#, "abc", 2, 3),
		(r#"let a=b"abc";let x=a.clone();"#, "abc", 2, 6),
		(
			r#"let s="abc";let a=s.into_bytes();let x=a.clone();"#,
			"abc",
			3,
			6,
		),
		(
			r#"let a=b"abc";let c=a.clone();let x=c.clone();"#,
			"abc",
			3,
			9,
		),
		(r#"let x=b"a";x.push(98);"#, "ab", 1, 8),
		(r#"let x=b"";"#, "", 1, 0),
		(&literal, &long, 1, 4097),
	] {
		for pattern in [bytes, "xyz"] {
			let body = std::format!(r#"{init}match x {{b"{pattern}"=>-42,_=>x}}"#);
			for source in [
				std::format!("pub fn main(){{{body}}}"),
				std::format!(
					"fn leaf(){{{body}}}fn relay(){{return leaf();}}pub fn main(){{relay()}}"
				),
			] {
				let program = file(&source).unwrap();
				let leaf = program
					.function(Hash::type_hash(["leaf"]))
					.unwrap_or_else(|| program.byte_file_main.unwrap());
				check_match_slots(&program, leaf);
				for sliced in [false, true] {
					check_match_observation(
						&program,
						sliced,
						Limits {
							entries,
							bytes: charge,
						},
						bytes.as_bytes(),
						pattern == bytes,
					);
					let short = if charge == 0 {
						Limits {
							entries: entries - 1,
							bytes: 0,
						}
					} else {
						Limits {
							entries,
							bytes: charge - 1,
						}
					};
					check_match_failure(&program, sliced, short, ErrorKind::StoreCapacity);
				}
			}
		}
	}
	for sliced in [false, true] {
		check_match_callbacks(sliced);
	}
}

fn check_match_slots(program: &frontend::Program, leaf: u32) {
	use crate::execution::code::{
		Op, BIND_LITERAL_BYTES, CLONE_LOCAL_BYTES, MATCH_LITERAL_BYTES, STRING_INTO_LOCAL_BYTES,
	};
	let f = program.code.function(leaf).unwrap();
	let mut binding = None;
	let mut matches = 0;
	let mut copies = 0;
	for pc in 0..f.len() {
		match f.operation(pc).unwrap() {
			Op::Call {
				function: BIND_LITERAL_BYTES | CLONE_LOCAL_BYTES | STRING_INTO_LOCAL_BYTES,
				out,
				..
			} => binding = Some(out),
			Op::Call {
				function: MATCH_LITERAL_BYTES,
				args_start,
				args_len,
				..
			} => {
				matches += 1;
				assert_eq!(args_len, 1);
				assert_eq!(binding, Some(f.args[args_start as usize]));
			}
			Op::Copy { value, .. } if matches != 0 && Some(value) == binding => copies += 1,
			_ => {}
		}
	}
	assert_eq!((matches, copies), (1, 1));
}

fn check_match_observation(
	program: &frontend::Program,
	sliced: bool,
	limits: Limits,
	bytes: &[u8],
	hit: bool,
) {
	use crate::execution::execute::FileResult;
	let mut executor = Executor::new().unwrap();
	let mut store = Store::new(limits).unwrap();
	for limit in [0, 1, 4096, usize::MAX] {
		TRACE.replace(Some(std::vec::Vec::new()));
		READS.replace(Some(std::vec::Vec::new()));
		let entry = executor
			.prepare_file_result(program, &mut store, program.byte_file_main.unwrap(), &[])
			.unwrap();
		let mut calls = 0;
		let observe = |result: FileResult<'_>| {
			calls += 1;
			match result {
				FileResult::Signed(-42) if hit => (),
				FileResult::Bytes(prefix, len) if !hit => {
					assert_eq!(len, bytes.len());
					assert_eq!(prefix, &bytes[..limit.min(len)]);
				}
				_ => panic!("wrong match result"),
			}
		};
		if sliced {
			entry.invoke_sliced_for_test(500, limit, observe)
		} else {
			entry.invoke(500, limit, observe)
		}
		.unwrap()
		.unwrap();
		assert_eq!(calls, 1);
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		let trace = TRACE.take().unwrap();
		let reads = READS.take().unwrap();
		let grown = limits.bytes == 8;
		let initial = if grown { b"a".as_slice() } else { bytes };
		let converted = limits.entries > 1 && limits.bytes < limits.entries * bytes.len();
		let offset = usize::from(converted);
		assert_eq!(trace.len(), limits.entries - offset);
		let mut seen = reads.iter();
		for (i, item) in trace.iter().enumerate() {
			assert_eq!(item.bytes, initial);
			assert_eq!(item.capacity, initial.len());
			assert_eq!(
				(item.live, item.charged),
				(i + 1 + offset, (i + 1) * initial.len())
			);
			assert!(trace[..i]
				.iter()
				.all(|earlier| earlier.handle != item.handle));
			if i + 1 < trace.len() {
				for _ in 0..2 {
					let read = seen.next().unwrap();
					assert_eq!((read.handle, read.len), (item.handle, bytes.len()));
				}
			}
		}
		let handle = trace.last().unwrap().handle;
		let read = seen.next().unwrap();
		assert_eq!(
			(read.handle, read.len, read.live, read.charged),
			(handle, bytes.len(), limits.entries, limits.bytes)
		);
		if !hit {
			let result = seen.next().unwrap();
			assert_eq!(
				(result.handle, result.len, result.live, result.charged),
				(handle, bytes.len(), 1, if grown { 8 } else { bytes.len() })
			);
		}
		assert!(seen.next().is_none());
	}
}

fn check_match_failure(
	program: &frontend::Program,
	sliced: bool,
	limits: Limits,
	expected: ErrorKind,
) {
	use crate::execution::execute::cancel_at_charge_for_test;
	let mut executor = Executor::new().unwrap();
	// Stores require at least one slot. Occupy it when testing zero room.
	let mut store = Store::new(Limits {
		entries: limits.entries.max(1),
		..limits
	})
	.unwrap();
	for _ in 0..2 {
		let held = (limits.entries == 0).then(|| store.materialize_literal_bytes(&[], 0).unwrap());
		executor.test_output = Some(std::vec::Vec::new());
		TRACE.replace(Some(std::vec::Vec::new()));
		let entry = executor
			.prepare_file_result(program, &mut store, program.byte_file_main.unwrap(), &[])
			.unwrap();
		if expected == ErrorKind::Cancelled {
			cancel_at_charge_for_test(Some(20));
		}
		let result = if sliced {
			entry.invoke_sliced_for_test(200, 1, |_| ())
		} else {
			entry.invoke(200, 1, |_| ())
		};
		cancel_at_charge_for_test(None);
		let failure = result.unwrap_err();
		if let Some(held) = held {
			assert_eq!((store.live_entries(), store.payload_bytes()), (1, 0));
			store.release(held).unwrap();
		}
		assert_eq!(failure.error.kind, expected);
		assert!(failure.cleanup_error.is_none());
		let trace = TRACE.take().unwrap();
		if expected != ErrorKind::StoreCapacity {
			assert_eq!(trace.len(), 1);
			assert_eq!(executor.test_output.as_deref(), Some(b"42\n".as_slice()));
			assert!(failure.error.location.is_some());
		}
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

fn check_match_callbacks(sliced: bool) {
	use crate::execution::execute::FileResult;
	for (before, kind) in [
		(r#"panic!("stop");"#, ErrorKind::Panic),
		("x.push(x);", ErrorKind::Type),
		("loop{};", ErrorKind::FuelExhausted),
		("loop{};", ErrorKind::Cancelled),
	] {
		let program =
			file(&MIXED.replace("match x", &std::format!("dbg!(42);{before}match x"))).unwrap();
		check_match_failure(&program, sliced, Limits::default(), kind);
	}
	let mut executor = Executor::new().unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	for (arms, expected) in [
		(r#"b"abc"=>18446744073709551615u64"#, Some(u64::MAX)),
		(r#"b"no"=>-1,b"abc"=>b'A'"#, Some(65)),
		(r#"b"no"=>-1"#, None),
	] {
		let program = file(&MIXED.replace(r#"b"abc"=>42"#, arms)).unwrap();
		let main = program.byte_file_main.unwrap();
		for unwind in [true, false] {
			READS.replace(Some(std::vec::Vec::new()));
			let observed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
				let entry = executor
					.prepare_file_result(&program, &mut store, main, &[])
					.unwrap();
				let callback = |_: FileResult<'_>| {
					assert!(!unwind, "observer unwinds");
					Err::<(), _>("observer error")
				};
				if sliced {
					entry.invoke_sliced_for_test(200, 1, callback)
				} else {
					entry.invoke(200, 1, callback)
				}
				.unwrap()
				.unwrap()
			}));
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			if unwind {
				assert!(observed.is_err());
			} else {
				assert_eq!(observed.unwrap(), Err("observer error"));
			}
			let entry = executor
				.prepare_file_result(&program, &mut store, main, &[])
				.unwrap();
			let check = |result: FileResult<'_>| match result {
				FileResult::Unsigned(n) => assert_eq!(Some(n), expected),
				FileResult::Bytes(b"a", 3) => assert!(expected.is_none()),
				_ => panic!("incorrect result kind"),
			};
			if sliced {
				entry.invoke_sliced_for_test(200, 1, check)
			} else {
				entry.invoke(200, 1, check)
			}
			.unwrap()
			.unwrap();
			assert_eq!(
				READS.take().unwrap().len(),
				2 * (arms.matches("=>").count() + usize::from(expected.is_none()))
			);
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}
