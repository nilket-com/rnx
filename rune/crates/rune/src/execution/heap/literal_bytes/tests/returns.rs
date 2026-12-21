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
	check_argument_seal();
	check_mixed_entry();
	check_direct_entry();
	check_literal_entry();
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
	check_direct_seal();
	check_literal_seal();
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
		r#"pub fn main(){let b=b"ab";let c=b.clone();c.clone()}"#,
		r#"pub fn main(){let b=b"ab";let c=b.clone();return c.clone()}"#,
	] {
		assert_eq!(file(source).err().unwrap().refusal, Some(Refusal::ByteStr));
	}
}

#[test]
fn byte_return_exits_release_each_frame_in_both_drivers() {
	check_scalar_exits();
	check_argument_exits();
	check_mixed_exits();
	check_direct_exits();
	check_literal_exits();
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

const DIRECT: &str = r#"fn leaf(){let x=b"abc";x}fn relay(){return leaf();}pub fn main(){relay()}"#;

fn check_direct_entry() {
	use crate::execution::execute::PrepareError;
	let mut executor = Executor::new().unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let program = file(DIRECT).unwrap();
	assert!(program.needs_file_observer() && program.returns_file_bytes());
	let main = program.byte_file_main.unwrap();
	assert_eq!(program.function(Hash::type_hash(["main"])), Some(main));
	for bytes in [false, true] {
		executor.request_cancel();
		for id in ["leaf", "relay", "main"]
			.map(|name| program.function(Hash::type_hash([name])).unwrap())
			.into_iter()
			.chain([u32::MAX])
		{
			assert!(!program.entry_eligible(id));
			if id != u32::MAX {
				assert!(matches!(
					executor.prepare(&program, &mut store, id, &[]),
					Err(PrepareError::Refused(Refusal::Entry))
				));
				assert_eq!(
					executor
						.invoke(&program, &mut store, id, &[], 500)
						.unwrap_err()
						.error
						.refusal,
					Some(Refusal::Entry)
				);
			} else {
				assert!(
					matches!(executor.prepare(&program,&mut store,id,&[]),Err(PrepareError::Invalid(e)) if e.kind==ErrorKind::InvalidCode)
				);
			}
			if id != main {
				assert!(matches!(
					executor.prepare_file_result(&program, &mut store, id, &[]),
					Err(PrepareError::Refused(Refusal::Entry))
				));
				assert!(matches!(
					executor.prepare_byte_file(&program, &mut store, id, &[]),
					Err(PrepareError::Refused(Refusal::Entry))
				));
			}
		}
		let arg = file(&DIRECT.replace("main()", "main(_)")).unwrap();
		let id = arg.byte_file_main.unwrap();
		assert!(
			matches!(executor.prepare_file_result(&arg,&mut store,id,&[]),Err(PrepareError::Invalid(e)) if e.kind==ErrorKind::ArgumentCount)
		);
		assert!(
			matches!(executor.prepare_byte_file(&arg,&mut store,id,&[]),Err(PrepareError::Invalid(e)) if e.kind==ErrorKind::ArgumentCount)
		);
		let driver = DirectDriver {
			bytes,
			sliced: false,
		};
		let failure = driver
			.run(&program, &mut executor, &mut store, 1, |_, _| {
				panic!("pending cancellation")
			})
			.unwrap_err();
		assert_eq!(failure.error.kind, ErrorKind::Cancelled);
		assert!(failure.cleanup_error.is_none());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		driver
			.run(&program, &mut executor, &mut store, 1, |prefix, len| {
				assert_eq!(prefix, b"a");
				assert_eq!(len, 3);
			})
			.unwrap()
			.unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
	for source in [
		"pub fn main(){let x=42;x}",
		"fn f(x){x}pub fn main(){f(42)}",
		r#"pub fn main(){let x=b"a";let n=42;n}"#,
		r#"pub fn main(){let x=b"a";let c=x.clone();let c=42;c}"#,
	] {
		let scalar = file(source).unwrap();
		let id = scalar.function(Hash::type_hash(["main"])).unwrap();
		assert!(scalar.entry_eligible(id));
		assert!(!scalar.needs_file_observer() && !scalar.returns_file_bytes());
		let root = executor.invoke(&scalar, &mut store, id, &[], 500).unwrap();
		assert_eq!(store.import(&root).unwrap(), Value::I64(42));
		store.root_release(root).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

fn check_direct_seal() {
	use frontend::byte_returns::INVALIDATE_DIRECT;
	for (source, reason, span) in [
		(DIRECT, Refusal::ByteStr, r#"b"abc""#),
		(
			r#"pub fn main(){let s="abc";let x=s.into_bytes();let c=x.clone();return c;}"#,
			Refusal::Method,
			"s.into_bytes()",
		),
	] {
		INVALIDATE_DIRECT.set(true);
		let err = file(source).err().unwrap();
		assert!(!INVALIDATE_DIRECT.get());
		assert_eq!(err.refusal, Some(reason));
		let at = err.location.unwrap();
		assert_eq!(&source[at.start as usize..at.end as usize], span);
		assert!(file(source).unwrap().returns_file_bytes());
	}
}

#[derive(Clone, Copy)]
struct DirectDriver {
	bytes: bool,
	sliced: bool,
}

impl DirectDriver {
	#[allow(clippy::result_large_err)]
	fn run<T>(
		self,
		program: &frontend::Program,
		executor: &mut Executor,
		store: &mut Store,
		limit: usize,
		observe: impl FnOnce(&[u8], usize) -> T,
	) -> core::result::Result<Result<T>, crate::execution::execute::Failure> {
		use crate::execution::execute::FileResult;
		let main = program.byte_file_main.unwrap();
		if self.bytes {
			let entry = executor
				.prepare_byte_file(program, store, main, &[])
				.unwrap();
			if self.sliced {
				entry.invoke_sliced_for_test(500, limit, observe)
			} else {
				entry.invoke(500, limit, observe)
			}
		} else {
			let entry = executor
				.prepare_file_result(program, store, main, &[])
				.unwrap();
			let check = |result: FileResult<'_>| match result {
				FileResult::Bytes(prefix, len) => observe(prefix, len),
				_ => panic!("expected bytes"),
			};
			if self.sliced {
				entry.invoke_sliced_for_test(500, limit, check)
			} else {
				entry.invoke(500, limit, check)
			}
		}
	}

	fn failure(self, program: &frontend::Program, limits: Limits, kind: ErrorKind) {
		use crate::execution::execute::cancel_at_charge_for_test;
		let mut store = Store::new(Limits {
			entries: limits.entries.max(1),
			..limits
		})
		.unwrap();
		let mut executor = Executor::new().unwrap();
		for _ in 0..2 {
			let held =
				(limits.entries == 0).then(|| store.materialize_literal_bytes(&[], 0).unwrap());
			executor.test_output = Some(std::vec::Vec::new());
			TRACE.replace(Some(std::vec::Vec::new()));
			if kind == ErrorKind::Cancelled {
				cancel_at_charge_for_test(Some(20));
			}
			let result = self.run(program, &mut executor, &mut store, 1, |_, _| {
				panic!("unexpected observation")
			});
			cancel_at_charge_for_test(None);
			let failure = result.unwrap_err();
			assert_eq!(failure.error.kind, kind);
			assert!(failure.cleanup_error.is_none());
			let trace = TRACE.take().unwrap();
			if kind != ErrorKind::StoreCapacity {
				assert_eq!(trace.len(), 1);
				assert!(failure.error.location.is_some());
				assert_eq!(executor.test_output.as_deref(), Some(b"42\n".as_slice()));
			}
			if let Some(value) = held {
				assert_eq!((store.live_entries(), store.payload_bytes()), (1, 0));
				store.release(value).unwrap();
			}
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}

	fn callbacks(self) {
		for (before, kind) in [
			(r#"panic!("stop");"#, ErrorKind::Panic),
			("x.push(x);", ErrorKind::Type),
			("loop{};", ErrorKind::FuelExhausted),
			("loop{};", ErrorKind::Cancelled),
		] {
			let program =
				file(&DIRECT.replace(";x}", &std::format!(";dbg!(42);{before}x}}"))).unwrap();
			self.failure(&program, Limits::default(), kind);
		}
		let program = file(DIRECT).unwrap();
		let mut executor = Executor::new().unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		for unwind in [true, false] {
			let mut calls = 0;
			let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
				self.run(&program, &mut executor, &mut store, 1, |_, _| {
					calls += 1;
					assert!(!unwind, "observer unwinds");
					Err::<(), _>("observer error")
				})
				.unwrap()
				.unwrap()
			}));
			assert_eq!(calls, 1);
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			if unwind {
				assert!(result.is_err());
			} else {
				assert_eq!(result.unwrap(), Err("observer error"));
			}
			self.run(&program, &mut executor, &mut store, 3, |prefix, _| {
				assert_eq!(prefix, b"abc")
			})
			.unwrap()
			.unwrap();
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}

struct DirectCase<'a> {
	body: &'a str,
	initial: &'a [&'a [u8]],
	selected: usize,
	result: &'a [u8],
	limits: Limits,
}

impl DirectCase<'_> {
	fn slots(&self, program: &frontend::Program) {
		use crate::execution::code::{
			Op, BIND_LITERAL_BYTES, CLONE_LOCAL_BYTES, STRING_INTO_LOCAL_BYTES,
		};
		let leaf = program
			.function(Hash::type_hash(["leaf"]))
			.unwrap_or_else(|| program.byte_file_main.unwrap());
		let f = program.code.function(leaf).unwrap();
		let mut slots = std::vec::Vec::new();
		let mut clones = 0;
		let mut conversions = 0;
		let mut returned = false;
		for pc in 0..f.len() {
			match f.operation(pc).unwrap() {
				Op::Call { function, out, .. }
					if matches!(
						function,
						BIND_LITERAL_BYTES | CLONE_LOCAL_BYTES | STRING_INTO_LOCAL_BYTES
					) =>
				{
					slots.push(out);
					clones += usize::from(function == CLONE_LOCAL_BYTES);
					conversions += usize::from(function == STRING_INTO_LOCAL_BYTES);
				}
				Op::Copy { out, value } if slots.get(self.selected) == Some(&value) => {
					slots[self.selected] = out
				}
				Op::Return { value } if !returned => {
					assert_eq!(Some(&value), slots.get(self.selected));
					returned = true;
				}
				_ => {}
			}
		}
		assert!(returned);
		assert_eq!(slots.len(), self.initial.len());
		assert_eq!(clones, self.body.matches(".clone()").count());
		assert_eq!(conversions, self.body.matches(".into_bytes()").count());
	}

	fn observe(&self, program: &frontend::Program, driver: DirectDriver) {
		let mut executor = Executor::new().unwrap();
		let mut store = Store::new(self.limits).unwrap();
		for limit in [0, 1, 4096, usize::MAX] {
			TRACE.replace(Some(std::vec::Vec::new()));
			READS.replace(Some(std::vec::Vec::new()));
			let mut calls = 0;
			driver
				.run(program, &mut executor, &mut store, limit, |prefix, len| {
					calls += 1;
					assert_eq!(len, self.result.len());
					assert_eq!(prefix, &self.result[..limit.min(len)]);
				})
				.unwrap()
				.unwrap();
			assert_eq!(calls, 1);
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			let trace = TRACE.take().unwrap();
			let reads = READS.take().unwrap();
			let mut seen = reads.iter();
			let mut charge = 0;
			assert_eq!(trace.len(), self.initial.len());
			for (i, item) in trace.iter().enumerate() {
				let initial = self.initial[i];
				charge += initial.len();
				assert_eq!(item.bytes, initial);
				assert_eq!(item.capacity, initial.len());
				assert_eq!(
					(item.live, item.charged),
					(i + 1 + self.limits.entries - trace.len(), charge)
				);
				assert!(trace[..i].iter().all(|other| other.handle != item.handle));
				if i < self.body.matches(".clone()").count() {
					for _ in 0..2 {
						let read = seen.next().unwrap();
						assert_eq!((read.handle, read.len), (item.handle, initial.len()));
					}
				}
			}
			let read = seen.next().unwrap();
			let capacity = if self.result.len() > self.initial[self.selected].len() {
				8
			} else {
				self.result.len()
			};
			assert_eq!(
				(read.handle, read.len, read.live, read.charged),
				(trace[self.selected].handle, self.result.len(), 1, capacity)
			);
			assert!(seen.next().is_none());
		}
		let mut short = self.limits;
		if short.bytes == 0 {
			short.entries -= 1;
		} else {
			short.bytes -= 1;
		}
		driver.failure(program, short, ErrorKind::StoreCapacity);
	}
}

fn check_direct_exits() {
	let long = "z".repeat(4097);
	let literal = std::format!(r#"let x=b"{long}";x"#);
	let pair = r#"let x=b"abc";let y=b"def";x.push(49);y.push(50);"#;
	let abc: &[u8] = b"abc";
	let single = &[abc][..];
	let double = &[abc, abc][..];
	let both = &[abc, b"def"][..];
	for (body, initial, selected, result, entries, bytes) in [
		(r#"let x=b"abc";x"#, single, 0, abc, 1, 3),
		(
			r#"let s="abc";let x=s.into_bytes();(x)"#,
			single,
			0,
			abc,
			2,
			3,
		),
		(r#"let a=b"abc";let x=a.clone();x"#, double, 1, abc, 2, 6),
		(
			r#"let s="abc";let a=s.into_bytes();let x=a.clone();return x;"#,
			double,
			1,
			abc,
			3,
			6,
		),
		(
			r#"let a=b"abc";let c=a.clone();let x=c.clone();x"#,
			&[abc, abc, abc][..],
			2,
			abc,
			3,
			9,
		),
		(
			r#"let x=b"a";x.push(98);x"#,
			&[b"a".as_slice()][..],
			0,
			b"ab",
			1,
			8,
		),
		(
			r#"let a=b"abc";let x=a.clone();x.push(0);x.push(255);x"#,
			double,
			1,
			b"abc\x00\xff",
			2,
			11,
		),
		(&std::format!("{pair}x"), both, 0, b"abc1", 2, 16),
		(&std::format!("{pair}y"), both, 1, b"def2", 2, 16),
		(r#"let x=b"";x"#, &[b"".as_slice()][..], 0, b"", 1, 0),
		(
			&literal,
			&[long.as_bytes()][..],
			0,
			long.as_bytes(),
			1,
			4097,
		),
	] {
		let case = DirectCase {
			body,
			initial,
			selected,
			result,
			limits: Limits { entries, bytes },
		};
		for source in [
			std::format!("pub fn main(){{{body}}}"),
			std::format!("fn leaf(){{{body}}}fn relay(){{return leaf();}}pub fn main(){{relay()}}"),
		] {
			let program = file(&source).unwrap();
			case.slots(&program);
			for bytes in [false, true] {
				for sliced in [false, true] {
					case.observe(&program, DirectDriver { bytes, sliced });
				}
			}
		}
	}
	for bytes in [false, true] {
		for sliced in [false, true] {
			DirectDriver { bytes, sliced }.callbacks();
		}
	}
}

const LITERAL: &str = r#"fn leaf(){return ((b"abc"));}fn relay(){leaf()}pub fn main(){relay()}"#;

fn check_literal_entry() {
	use crate::execution::execute::PrepareError;
	let program = file(LITERAL).unwrap();
	assert!(program.needs_file_observer() && program.returns_file_bytes());
	let main = program.byte_file_main.unwrap();
	assert_eq!(program.function(Hash::type_hash(["main"])), Some(main));
	let arg = file(&LITERAL.replace("main()", "main(_)")).unwrap();
	let mut executor = Executor::new().unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	for bytes in [false, true] {
		executor.test_output = Some(std::vec::Vec::new());
		executor.request_cancel();
		for id in ["main", "relay", "leaf"]
			.map(|name| program.function(Hash::type_hash([name])).unwrap())
			.into_iter()
			.chain([u32::MAX])
		{
			assert!(!program.entry_eligible(id));
			if id != u32::MAX {
				assert!(matches!(
					executor.prepare(&program, &mut store, id, &[]),
					Err(PrepareError::Refused(Refusal::Entry))
				));
				assert_eq!(
					executor
						.invoke(&program, &mut store, id, &[], 500)
						.unwrap_err()
						.error
						.refusal,
					Some(Refusal::Entry)
				);
			} else {
				assert!(
					matches!(executor.prepare(&program,&mut store,id,&[]),Err(PrepareError::Invalid(e)) if e.kind == ErrorKind::InvalidCode)
				);
			}
			if id != main {
				assert!(matches!(
					executor.prepare_byte_file(&program, &mut store, id, &[]),
					Err(PrepareError::Refused(Refusal::Entry))
				));
				assert!(matches!(
					executor.prepare_file_result(&program, &mut store, id, &[]),
					Err(PrepareError::Refused(Refusal::Entry))
				));
			}
		}
		let id = arg.byte_file_main.unwrap();
		assert!(
			matches!(executor.prepare_byte_file(&arg,&mut store,id,&[]),Err(PrepareError::Invalid(e)) if e.kind == ErrorKind::ArgumentCount)
		);
		assert!(
			matches!(executor.prepare_file_result(&arg,&mut store,id,&[]),Err(PrepareError::Invalid(e)) if e.kind == ErrorKind::ArgumentCount)
		);
		let driver = DirectDriver {
			bytes,
			sliced: false,
		};
		let failure = driver
			.run(&program, &mut executor, &mut store, 1, |_, _| {
				panic!("cancelled")
			})
			.unwrap_err();
		assert_eq!(failure.error.kind, ErrorKind::Cancelled);
		assert!(failure.cleanup_error.is_none());
		assert_eq!(executor.test_output.as_deref(), Some(b"".as_slice()));
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		driver
			.run(&program, &mut executor, &mut store, 1, |prefix, len| {
				assert_eq!(prefix, b"a");
				assert_eq!(len, 3);
			})
			.unwrap()
			.unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

fn check_literal_seal() {
	use frontend::byte_returns::INVALIDATE_LITERAL;
	let simple = r#"pub fn main() { b"x" }"#;
	assert_eq!(
		compile(simple).err().unwrap().refusal,
		Some(Refusal::ByteStr)
	);
	for source in [simple, LITERAL, r#"pub fn main(){b"abc";b"abc"}"#] {
		INVALIDATE_LITERAL.set(true);
		let error = file(source).err().unwrap();
		assert!(!INVALIDATE_LITERAL.get());
		assert_eq!(error.refusal, Some(Refusal::ByteStr));
		let at = error.location.unwrap();
		let start = source.rfind("b\"").unwrap();
		assert_eq!(at.start as usize, start);
		assert_eq!(
			at.end as usize,
			start + source[start + 2..].find('"').unwrap() + 3
		);
		assert!(file(source).unwrap().returns_file_bytes());
	}
	// The called producer lowers first, even when declared second.
	for (source, start, end) in [
		(
			r#"fn leaf(){b"abc"}fn other(){b"d"}pub fn main(_){println!("once");other()}"#,
			28,
			32,
		),
		(
			r#"fn other(){b"d"}fn leaf(){b"abc"}pub fn main(_){println!("once");leaf()}"#,
			26,
			32,
		),
		(r#"fn leaf(){b"abc"}pub fn main(){leaf().len()}"#, 10, 16),
	] {
		let err = file(source).err().unwrap();
		assert_eq!(err.refusal, Some(Refusal::ByteStr));
		let at = err.location.unwrap();
		assert_eq!((at.start, at.end), (start, end));
	}
}

fn literal_value(literal: &str, result: &[u8]) {
	use crate::execution::code::{Op, BIND_LITERAL_BYTES};
	for source in [
		std::format!("pub fn main() {{ {literal} }}"),
		std::format!(
			"fn leaf(){{return (({literal}));}}fn relay(){{leaf()}}pub fn main(){{relay()}}"
		),
	] {
		let program = file(&source).unwrap();
		let case = DirectCase {
			body: literal,
			initial: &[result],
			selected: 0,
			result,
			limits: Limits {
				entries: 1,
				bytes: result.len(),
			},
		};
		case.slots(&program);
		let leaf = program
			.function(Hash::type_hash(["leaf"]))
			.unwrap_or_else(|| program.byte_file_main.unwrap());
		let code = program.code.function(leaf).unwrap();
		let mut bound = None;
		for pc in 0..code.len() {
			match code.operation(pc).unwrap() {
				Op::Call {
					function: BIND_LITERAL_BYTES,
					out,
					args_len,
					..
				} => {
					assert_eq!(args_len, 0);
					assert!(bound.replace(out).is_none());
				}
				Op::Return { value } => {
					assert_eq!(Some(value), bound);
					break;
				}
				_ => {}
			}
		}
		for bytes in [false, true] {
			for sliced in [false, true] {
				case.observe(&program, DirectDriver { bytes, sliced });
			}
		}
	}
}

fn check_literal_exits() {
	let text = "abcd".repeat(1025);
	for n in (0..=9).chain([4095, 4096, 4097]) {
		literal_value(&std::format!(r#"b"{}""#, &text[..n]), &text.as_bytes()[..n]);
	}
	for (literal, result) in [
		(r#"b"x""#, b"x".as_slice()),
		(r#"b"\x00\xff\x80""#, b"\x00\xff\x80"),
		(r#"b"é""#, b"\xc3\xa9"),
		(r#"b"\xc3\xa9""#, b"\xc3\xa9"),
		(r#"b"é\n""#, b"\xe9\n"),
	] {
		literal_value(literal, result);
	}
	for bytes in [false, true] {
		for sliced in [false, true] {
			let driver = DirectDriver { bytes, sliced };
			literal_siblings(driver);
			literal_failures(driver);
		}
	}
}

fn literal_siblings(driver: DirectDriver) {
	for (before, entries, bytes) in [
		(r#"b"abc";"#, 1, 3),
		(r#"let x=b"abc";"#, 2, 6),
		(r#"let x=b"abc";x.push(100);"#, 2, 11),
		(r#"let x=b"abc";let y=x.clone();y.push(100);"#, 3, 14),
	] {
		let source = std::format!(r#"pub fn main(){{{before}b"abc"}}"#);
		let program = file(&source).unwrap();
		let mut store = Store::new(Limits { entries, bytes }).unwrap();
		let mut executor = Executor::new().unwrap();
		for limit in [0, 1, 4096, usize::MAX] {
			TRACE.replace(Some(std::vec::Vec::new()));
			READS.replace(Some(std::vec::Vec::new()));
			let mut calls = 0;
			driver
				.run(&program, &mut executor, &mut store, limit, |prefix, len| {
					calls += 1;
					assert_eq!(len, 3);
					assert_eq!(prefix, &b"abc"[..limit.min(3)]);
				})
				.unwrap()
				.unwrap();
			assert_eq!(calls, 1);
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			let trace = TRACE.take().unwrap();
			let reads = READS.take().unwrap();
			assert_eq!(trace.len(), entries.max(2));
			for (i, item) in trace.iter().enumerate() {
				assert_eq!(item.bytes, b"abc");
				assert_eq!(item.capacity, 3);
				assert!(trace[..i].iter().all(|other| other.handle != item.handle));
				let expected = if i + 1 == trace.len() {
					(entries, bytes)
				} else {
					(i + 1, 3 * (i + 1))
				};
				assert_eq!((item.live, item.charged), expected);
			}
			let mut seen = reads.iter();
			if entries == 3 {
				for _ in 0..2 {
					let read = seen.next().unwrap();
					assert_eq!((read.handle, read.len), (trace[0].handle, 3));
				}
			}
			let read = seen.next().unwrap();
			assert_eq!(
				(read.handle, read.len, read.live, read.charged),
				(trace.last().unwrap().handle, 3, 1, 3)
			);
			assert!(seen.next().is_none());
		}
		driver.failure(
			&program,
			Limits {
				entries,
				bytes: bytes - 1,
			},
			ErrorKind::StoreCapacity,
		);
	}
}

fn literal_failures(driver: DirectDriver) {
	for (before, kind) in [
		(r#"panic!("stop");"#, ErrorKind::Panic),
		("x.push(x);", ErrorKind::Type),
		("loop{};", ErrorKind::FuelExhausted),
		("loop{};", ErrorKind::Cancelled),
	] {
		let source = std::format!(
			r#"fn leaf(){{let x=b"abc";dbg!(42);{before}b"abc"}}pub fn main(){{leaf()}}"#
		);
		driver.failure(&file(&source).unwrap(), Limits::default(), kind);
	}
	let program = file(LITERAL).unwrap();
	let mut executor = Executor::new().unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	for unwind in [true, false] {
		let mut calls = 0;
		let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
			driver
				.run(&program, &mut executor, &mut store, 1, |_, _| {
					calls += 1;
					assert!(!unwind, "observer unwinds");
					Err::<(), _>("observer error")
				})
				.unwrap()
				.unwrap()
		}));
		assert_eq!(calls, 1);
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		if unwind {
			assert!(result.is_err());
		} else {
			assert_eq!(result.unwrap(), Err("observer error"));
		}
		driver
			.run(&program, &mut executor, &mut store, 3, |prefix, _| {
				assert_eq!(prefix, b"abc")
			})
			.unwrap()
			.unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

fn check_argument_seal() {
	use frontend::byte_returns::CALL_FAULT;
	for body in [r#"f(b"abc")"#, r#"let x=b"abc";let y=x;f(y)"#] {
		let source = std::format!(
			r#"fn f(x){{g(x)}}fn g(a){{format!("{{:04}} {{:03}}",a.len(),a[0])}}pub fn main(){{{body}}}"#
		);
		file(&source).unwrap();
		for fault in 1..=13 {
			CALL_FAULT.set(fault);
			let error = file(&source).err().unwrap();
			assert_eq!(CALL_FAULT.get(), 0);
			assert_eq!(error.refusal, Some(Refusal::ByteStr));
			let at = error.location.unwrap();
			assert_eq!(&source[at.start as usize..at.end as usize], r#"b"abc""#);
		}
		file(&source).unwrap();
	}
	for tail in ["v", "v.len()"] {
		for body in [
			r#"f(b"a")"#,
			r#"let x=b"a";f(x)"#,
			r#"let x=b"a";let y=x;f(y)"#,
		] {
			let source = std::format!("fn f(v){{{tail}}}pub fn main(args){{{body}}}");
			assert_eq!(
				compile(&source).err().unwrap().refusal,
				Some(Refusal::ByteStr)
			);
			let mut sources = Sources::new();
			sources.insert(Source::memory(&source).unwrap()).unwrap();
			assert_eq!(
				frontend::compile_file(&mut sources, &Context::new(), &mut Diagnostics::new(), 1)
					.err()
					.unwrap()
					.refusal,
				Some(Refusal::ByteStr)
			);
		}
	}
	for (tail, bytes) in [("v", true), ("v.len()", false)] {
		let source = std::format!(r#"fn g(v){{{tail}}}fn f(x){{g(x)}}pub fn main(){{f(b"abc")}}"#);
		let program = file(&source).unwrap();
		let mut store = Store::new(one_slot(8)).unwrap();
		let mut executor = Executor::new().unwrap();
		assert_eq!(program.returns_file_bytes(), bytes);
		let arg = store.root_i64(0);
		for name in ["f", "g", "main"] {
			let id = program.function(Hash::type_hash([name])).unwrap();
			let main = name == "main";
			let values = [&arg];
			let args = if main { &[][..] } else { &values[..] };
			assert_eq!(program.entry_eligible(id), main && !bytes);
			assert_eq!(
				executor
					.prepare_file_result(&program, &mut store, id, args)
					.is_ok(),
				main && bytes
			);
			assert_eq!(
				executor
					.prepare_byte_file(&program, &mut store, id, args)
					.is_ok(),
				main && bytes
			);
			if !main || bytes {
				assert!(executor.prepare(&program, &mut store, id, args).is_err());
				assert_eq!(
					executor
						.invoke(&program, &mut store, id, args, 200)
						.unwrap_err()
						.error
						.refusal,
					Some(Refusal::Entry)
				);
			}
		}
		store.root_release(arg).unwrap();
	}
}

const SHARED_ARGUMENT: &str = r#"fn leaf(a){a.push(100);a.push(101);a.len()}fn relay(v){leaf(v)}pub fn main(){let x=b"abc";let y=x;relay(y);x.len()}"#;

fn check_argument_exits() {
	use crate::execution::execute::ExecutorLimits;
	check_argument_errors();
	let program = file(SHARED_ARGUMENT).unwrap();
	let id = |name| program.function(Hash::type_hash([name])).unwrap();
	let main = id("main");
	let slots = ["main", "relay", "leaf"]
		.iter()
		.map(|name| program.code.function(id(*name)).unwrap().slots as usize)
		.sum::<usize>();
	for sliced in [false, true] {
		for (frames, slots, bytes, expected) in [
			(3, slots, 8, None),
			(2, slots, 8, Some(ErrorKind::FrameCapacity)),
			(3, slots - 1, 8, Some(ErrorKind::FrameCapacity)),
			(3, slots, 7, Some(ErrorKind::StoreCapacity)),
		] {
			let mut executor = Executor::with_limits(ExecutorLimits { frames, slots }).unwrap();
			let mut store = Store::new(one_slot(bytes)).unwrap();
			for _ in 0..2 {
				TRACE.replace(Some(std::vec::Vec::new()));
				PUSHES.replace(Some(std::vec::Vec::new()));
				READS.replace(Some(std::vec::Vec::new()));
				let entry = executor.prepare(&program, &mut store, main, &[]).unwrap();
				let result = if sliced {
					let mut call = entry.start_sliced(200).unwrap();
					loop {
						match call.resume(NonZeroUsize::MIN) {
							SliceOutcome::Limited => continue,
							SliceOutcome::Complete(root) => break Ok(root),
							SliceOutcome::Failed(e) => break Err(e),
						}
					}
				} else {
					entry.invoke(200)
				};
				let trace = TRACE.take().unwrap();
				let pushes = PUSHES.take().unwrap();
				let reads = READS.take().unwrap();
				assert_eq!(trace.len(), 1);
				let handle = trace[0].handle;
				match result {
					Ok(root) => {
						assert_eq!(expected, None);
						assert_eq!(store.import(&root).unwrap(), Value::U64(5));
						store.root_release(root).unwrap();
						assert_eq!(pushes.len(), 2);
						for (i, (ok, event)) in pushes.iter().enumerate() {
							assert!(*ok);
							assert_eq!(
								(
									event.handle,
									event.owners,
									event.capacity,
									event.charged,
									event.live
								),
								(handle, 4, 8, 8, 1)
							);
							assert_eq!(event.bytes, &b"abcde"[..4 + i]);
						}
						assert_eq!(reads.len(), 2);
						for read in reads {
							assert_eq!((read.handle, read.len, read.charged), (handle, 5, 8));
						}
					}
					Err(failure) => {
						assert_eq!(Some(failure.error.kind), expected);
						assert!(failure.cleanup_error.is_none());
					}
				}
				assert!(executor.is_idle());
				assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			}
		}
		for bytes in [true, false] {
			let driver = DirectDriver { bytes, sliced };
			let mut executor = Executor::new().unwrap();
			let mut store = Store::new(one_slot(8)).unwrap();
			for (initial, expected) in [("abc", b"abcde".as_slice()), ("", b"de".as_slice())] {
				let source = std::format!(
					r#"fn leaf(a){{a.push(100);a.push(101);a}}fn relay(x){{leaf(x)}}fn outer(y){{relay(y)}}pub fn main(){{outer(b"{initial}")}}"#
				);
				let chain = file(&source).unwrap();
				for unwind in [true, false] {
					PUSHES.replace(Some(std::vec::Vec::new()));
					let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
						driver
							.run(&chain, &mut executor, &mut store, 8, |value, len| {
								assert_eq!((value, len), (expected, expected.len()));
								assert!(!unwind, "observer unwinds");
								Err::<(), _>("observer error")
							})
							.unwrap()
							.unwrap()
					}));
					if unwind {
						assert!(result.is_err());
					} else {
						assert_eq!(result.unwrap(), Err("observer error"));
					}
					let pushes = PUSHES.take().unwrap();
					assert_eq!(pushes.len(), 2);
					assert_eq!(pushes[0].1.owners, 4);
					assert_eq!(pushes[0].1.handle, pushes[1].1.handle);
					assert_eq!(pushes[1].1.charged, 8);
					assert!(executor.is_idle());
					assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
				}
			}
		}
	}

	check_argument_boundaries(&program, &[(83, 89, 0), (55, 62, 0), (18, 21, 0)]);
	// These ordinary calls put charges before mutation, between the pushes,
	// after growth and back in main. The straight chain charges only at entry.
	let with_calls = file(r#"fn before(){0}fn between(){1}fn grown(){2}fn back(){3}fn leaf(a){a.push(100);between();a.push(101);grown();a.len()}fn relay(v){leaf(v)}pub fn main(){let x=b"abc";let y=x;before();relay(y);back();x.len()}"#).unwrap();
	check_argument_boundaries(
		&with_calls,
		&[
			(155, 161, 0),
			(12, 13, 0),
			(127, 134, 0),
			(72, 75, 0),
			(27, 28, 1),
			(40, 41, 2),
			(52, 53, 2),
		],
	);
}

fn check_argument_boundaries(program: &frontend::Program, stops: &[(u32, u32, usize)]) {
	use crate::execution::execute::cancel_at_charge_for_test;
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(one_slot(8)).unwrap();
	let mut executor = Executor::new().unwrap();
	let check_pushes = |count| {
		PUSHES.with_borrow(|trace| {
			let pushes = trace.as_ref().unwrap();
			assert_eq!(pushes.len(), count);
			for (i, (ok, event)) in pushes.iter().enumerate() {
				assert!(*ok);
				assert_eq!(event.handle, pushes[0].1.handle);
				assert_eq!(
					(event.owners, event.capacity, event.charged, event.live),
					(4, 8, 8, 1)
				);
				assert_eq!(event.bytes, &b"abcde"[..4 + i]);
			}
		});
	};
	for sliced in [false, true] {
		for cancel in [false, true] {
			for n in 0..=stops.len() {
				PUSHES.replace(Some(std::vec::Vec::new()));
				let entry = executor.prepare(program, &mut store, main, &[]).unwrap();
				cancel_at_charge_for_test(cancel.then_some(n));
				let fuel = if cancel { 200 } else { n };
				let mut pauses = 0;
				let result = if sliced {
					let mut call = entry.start_sliced(fuel).unwrap();
					loop {
						match call.resume(NonZeroUsize::MIN) {
							SliceOutcome::Limited => {
								pauses += 1;
								check_pushes(stops[pauses].2);
							}
							SliceOutcome::Complete(root) => break Ok(root),
							SliceOutcome::Failed(e) => break Err(e),
						}
					}
				} else {
					entry.invoke(fuel)
				};
				cancel_at_charge_for_test(None);
				if sliced {
					assert_eq!(pauses, n.min(stops.len() - 1));
				}
				if let Some(&(start, end, count)) = stops.get(n) {
					let failure = result.unwrap_err();
					assert!(failure.cleanup_error.is_none());
					assert_eq!(
						failure.error.kind,
						if cancel {
							ErrorKind::Cancelled
						} else {
							ErrorKind::FuelExhausted
						}
					);
					let at = failure.error.location.unwrap();
					assert_eq!((at.start, at.end), (start, end));
					check_pushes(count);
				} else {
					let root = result.unwrap();
					assert_eq!(store.import(&root).unwrap(), Value::U64(5));
					store.root_release(root).unwrap();
					check_pushes(2);
				}
				PUSHES.take();
				assert!(executor.is_idle());
				assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			}
		}
	}
	// Drop a fresh invocation at each reachable suspension and reuse its store.
	for n in 1..stops.len() {
		PUSHES.replace(Some(std::vec::Vec::new()));
		let entry = executor.prepare(program, &mut store, main, &[]).unwrap();
		let mut call = entry.start_sliced(200).unwrap();
		for &(_, _, count) in &stops[1..=n] {
			assert!(matches!(
				call.resume(NonZeroUsize::MIN),
				SliceOutcome::Limited
			));
			check_pushes(count);
		}
		drop(call);
		check_pushes(stops[n].2);
		PUSHES.take();
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

fn check_argument_errors() {
	for (tail, kind) in [
		("a[-1]", ErrorKind::IntegerCoercion),
		("a[9]", ErrorKind::Panic),
		("a.push(256)", ErrorKind::IntegerCoercion),
		("a.push(-b'x')", ErrorKind::Type),
		("(a.len(),a[9],a.push(256))", ErrorKind::Panic),
		(r#"a.push(1);panic!("stop")"#, ErrorKind::Panic),
	] {
		let source = std::format!(r#"fn f(a){{{tail}}}pub fn main(){{f(b"abc")}}"#);
		exercise_index(
			&file(&source).unwrap(),
			Limits::default(),
			Err(kind),
			QueryExit::Run,
			None,
			None,
			|trace, _| assert_eq!(trace.len(), 1),
		);
	}
	exercise_index(
		&file(SHARED_ARGUMENT).unwrap(),
		Limits {
			entries: 0,
			bytes: 8,
		},
		Err(ErrorKind::StoreCapacity),
		QueryExit::Run,
		None,
		None,
		|trace, _| assert!(trace.is_empty()),
	);
	// A discarded literal must be gone before a second entry can fit.
	let source = r#"fn f(a){a.len()}pub fn main(){f(b"abc");let y=b"a";y.len()}"#;
	exercise_index(
		&file(source).unwrap(),
		one_slot(3),
		Ok(Value::U64(1)),
		QueryExit::Run,
		None,
		None,
		|trace, _| {
			assert_eq!(trace.len(), 2);
			assert_ne!(trace[0].handle, trace[1].handle);
		},
	);
}
