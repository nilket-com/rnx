use super::*;
use crate as rune;
use crate::experimental_core::error::Refusal;

#[derive(crate::Any)]
#[rune(item = ::fixture)]
struct Item;

#[derive(crate::Any)]
#[rune(item = ::fixture)]
struct Sample(i64);

static OUTPUT_DROPS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
impl Drop for Sample {
	fn drop(&mut self) {
		if self.0 == 42 {
			OUTPUT_DROPS.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
		}
	}
}

#[test]
fn file_pair_reads_both_inputs_and_keeps_the_new_result() {
	use core::sync::atomic::{AtomicUsize, Ordering};
	static FAILURE: AtomicUsize = AtomicUsize::new(0);
	static CREDIT: AtomicUsize = AtomicUsize::new(0);
	static CALLS: AtomicUsize = AtomicUsize::new(0);
	let mut context = Context::with_default_modules().unwrap();
	let mut module = Module::with_crate("fixture").unwrap();
	module
		.file_path_constructor("load", |_: &str| Ok(Item), |_: &Item| 0)
		.unwrap();
	module
		.file_path_constructor(
			"load",
			|_: &str| Ok(Sample(21)),
			|s: &Sample| {
				if s.0 == 42 && FAILURE.load(Ordering::SeqCst) == 2 {
					2 << 20
				} else {
					16
				}
			},
		)
		.unwrap();
	module
		.file_pair_producer(
			"apply",
			|_: &Item, _: &Sample| -> core::result::Result<Sample, std::string::String> {
				panic!("legacy handler")
			},
			|_: &Item, x: &Sample, credit| {
				CREDIT.store(credit, Ordering::SeqCst);
				if credit < 1024 {
					return Err(crate::host::OpaqueProducerLimit);
				}
				CALLS.fetch_add(1, Ordering::SeqCst);
				if FAILURE.load(Ordering::SeqCst) == 1 {
					return Ok(Err("worker failed".into()));
				}
				Ok(Ok(Sample(x.0 * 2)))
			},
		)
		.unwrap();
	module
		.opaque_method::<Sample, _, _>("value", |x: &Sample| x.0, None)
		.unwrap();
	let mut installer = Installer::new(&mut context);
	installer.install(module).unwrap();
	let mut files = installer.finish().unwrap();
	let compile = |files: &FileModules, body: &str| {
		let source = std::format!("pub fn main(args) {{ let m=fixture::Item::load(args[0])?;let x=fixture::Sample::load(args[0])?; {body} }}");
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(source.as_str()).unwrap())
			.unwrap();
		files.compile(
			&mut sources,
			&context,
			&mut Diagnostics::new(),
			1,
			&mut crate::compile::NoopSourceLoader::default(),
		)
	};
	assert_eq!(
		compile(&files, "let y=m.apply(m)?; y.value()")
			.err()
			.unwrap()
			.refusal,
		Some(Refusal::OpaqueArgument)
	);
	let twice = r#"let y=m.apply(x)?; let z=m.apply(x)?;
		drop(m); drop(x);
		if y.value()!=42 || z.value()!=42 { panic!("output"); } 42"#;
	let FileProgram::Checked(main) = compile(&files, twice).unwrap() else {
		panic!("ordinary file");
	};
	let mut run = main
		.prepare(&["x".into()], Limits::default(), false)
		.unwrap();
	let outcome = run.drive(10000, |_| true, || false).unwrap();
	if let FileOutcome::Failed { message, .. } = outcome {
		panic!("{message}");
	}
	assert!(matches!(outcome, FileOutcome::Complete));
	run.close().unwrap();
	assert_eq!(CALLS.load(Ordering::SeqCst), 2);
	let run_one = |files: &FileModules, body: &str, bytes| {
		let FileProgram::Checked(main) = compile(files, body).unwrap() else {
			panic!("ordinary file")
		};
		let mut run = main
			.prepare(
				&["x".into()],
				Limits {
					bytes,
					..Limits::default()
				},
				false,
			)
			.unwrap();
		let result = run.drive(10000, |_| true, || false).unwrap();
		run.close().unwrap();
		result
	};
	let body = "let y=m.apply(x)?; y.value()";
	let bytes = 1 << 20;
	assert!(matches!(
		run_one(&files, body, bytes),
		FileOutcome::Complete
	));
	let exact = bytes - CREDIT.load(Ordering::SeqCst) + 1024;
	assert!(matches!(
		run_one(&files, body, exact),
		FileOutcome::Complete
	));
	assert_eq!(CREDIT.load(Ordering::SeqCst), 1024);
	let FileOutcome::Failed { error, .. } = run_one(&files, body, exact - 1) else {
		panic!("short credit accepted")
	};
	assert_eq!(
		error.kind,
		crate::experimental_core::error::ErrorKind::StoreCapacity
	);
	assert_eq!(CREDIT.load(Ordering::SeqCst), 1023);
	for (drops, arg) in [("drop(m);", 0), ("drop(x);", 1), ("drop(m);drop(x);", 0)] {
		let source = std::format!("{drops}{body}");
		let FileOutcome::Failed { error, .. } = run_one(&files, &source, bytes) else {
			panic!("moved input accepted")
		};
		use crate::experimental_core::error::{Detail, MovedAccess};
		assert_eq!(
			error.detail,
			Detail::MovedArgument {
				arg,
				access: MovedAccess::Read
			}
		);
	}
	let method = crate::Hash::associated_function(
		<Item as crate::TypeHash>::HASH,
		crate::Hash::ident("apply"),
	);
	let FileProgram::Checked(mut forged) = compile(&files, body).unwrap() else {
		panic!("ordinary file")
	};
	Arc::get_mut(&mut forged.runtime.inner)
		.unwrap()
		.opaque
		.producer_outputs
		.get_mut(&method)
		.unwrap()
		.id = core::any::TypeId::of::<Item>();
	let mut bad = forged
		.prepare(&["x".into()], Limits::default(), false)
		.unwrap();
	let FileOutcome::Failed { error, .. } = bad.drive(10000, |_| true, || false).unwrap() else {
		panic!("forged descriptor admitted")
	};
	assert_eq!(
		error.kind,
		crate::experimental_core::error::ErrorKind::InvalidCode
	);
	bad.close().unwrap();
	assert_eq!(CALLS.load(Ordering::SeqCst), 4);

	let before = OUTPUT_DROPS.load(Ordering::SeqCst);
	FAILURE.store(1, Ordering::SeqCst);
	let FileProgram::Checked(main) = compile(&files, body).unwrap() else {
		panic!("ordinary file")
	};
	let mut failed = main
		.prepare(&["x".into()], Limits::default(), false)
		.unwrap();
	assert!(matches!(
		failed.drive(10000, |_| true, || false).unwrap(),
		FileOutcome::Complete
	));
	{
		use crate::experimental_core::heap::ViewKind;
		let view = failed.result(Default::default()).unwrap();
		let root = view.root().unwrap();
		assert_eq!(root.kind().unwrap(), ViewKind::Result { ok: false });
		assert_eq!(
			root.child(0).unwrap().kind().unwrap(),
			ViewKind::String("worker failed")
		);
	}
	failed.close().unwrap();
	assert_eq!(OUTPUT_DROPS.load(Ordering::SeqCst), before);
	FAILURE.store(2, Ordering::SeqCst);
	let FileOutcome::Failed { error, .. } = run_one(&files, body, bytes) else {
		panic!("oversized output retained")
	};
	assert_eq!(
		error.kind,
		crate::experimental_core::error::ErrorKind::StoreCapacity
	);
	assert_eq!(OUTPUT_DROPS.load(Ordering::SeqCst), before + 1);
	FAILURE.store(0, Ordering::SeqCst);
	assert!(matches!(
		run_one(&files, body, bytes),
		FileOutcome::Complete
	));
	assert_eq!(OUTPUT_DROPS.load(Ordering::SeqCst), before + 2);

	let binding = files.readers.iter_mut().find(|r| r.hash == method).unwrap();
	binding.original = binding.session.clone();
	assert_eq!(
		compile(&files, body).err().unwrap().refusal,
		Some(Refusal::OpaqueEntry)
	);
	assert_eq!(CALLS.load(Ordering::SeqCst), 7);
}

#[test]
fn file_pair_requires_matching_descriptors_in_either_install_order() {
	#[derive(crate::Any)]
	#[rune(item = ::fixture, name = Sample)]
	struct Impostor;
	let mut producer = Module::with_crate("fixture")
		.unwrap()
		.with_unique("producer");
	producer
		.file_path_constructor("load", |_: &str| Ok(Item), |_: &Item| 0)
		.unwrap();
	producer
		.file_pair_producer(
			"apply",
			|_: &Item, _: &Sample| Ok(Sample(0)),
			|_, _, _| Ok(Ok(Sample(0))),
		)
		.unwrap();
	let mut right = Module::with_crate("fixture")
		.unwrap()
		.with_unique("argument");
	right.opaque_type::<Sample>(|_| 8, |_, _| Ok(())).unwrap();
	let mut wrong = Module::with_crate("fixture")
		.unwrap()
		.with_unique("argument");
	wrong.opaque_type::<Impostor>(|_| 8, |_, _| Ok(())).unwrap();
	for first in [true, false] {
		let mut ctx = Context::new();
		let (a, b) = if first {
			(&producer, &right)
		} else {
			(&right, &producer)
		};
		ctx.install(a).unwrap();
		ctx.install(b).unwrap();
		let mut ctx = Context::new();
		let (a, b) = if first {
			(&producer, &wrong)
		} else {
			(&wrong, &producer)
		};
		ctx.install(a).unwrap();
		assert!(matches!(
			ctx.install(b),
			Err(crate::ContextError::OpaqueType { .. })
		));
	}
}

#[test]
fn file_unary_methods_keep_their_receiver_and_handler_identity() {
	use core::sync::atomic::{AtomicUsize, Ordering};
	static CALLS: AtomicUsize = AtomicUsize::new(0);

	let mut context = Context::with_default_modules().unwrap();
	let mut m = Module::with_crate("fixture").unwrap();
	m.file_path_constructor("load", |_: &str| Ok(Item), |_: &Item| 0)
		.unwrap();
	m.file_path_constructor("load", |_: &str| Ok(Sample(2)), |_: &Sample| 16)
		.unwrap();
	m.file_unary_producer("double", |v: &Sample| {
		CALLS.fetch_add(1, Ordering::SeqCst);
		Ok(Sample(2 * v.0))
	})
	.unwrap();
	m.file_unary_producer("increment", |v: &Sample| Ok(Sample(v.0 + 1)))
		.unwrap();
	m.file_unary_producer("abs", |v: &Sample| Ok(Sample(v.0 + 3)))
		.unwrap();
	m.file_unary_producer("round", |v: &Sample| Ok(Sample(v.0 + 4)))
		.unwrap();
	m.file_unary_producer("fail", |_: &Sample| Err("worker failed".into()))
		.unwrap();
	m.opaque_method::<Sample, _, _>("value", |v: &Sample| v.0, None)
		.unwrap();
	let mut installer = Installer::new(&mut context);
	installer.install(m).unwrap();
	let mut files = installer.finish().unwrap();
	let compile = |files: &FileModules, body: &str| {
		let src =
			std::format!("pub fn main(args) {{let x=fixture::Sample::load(args[0])?; {body} }}");
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(&src).unwrap())
			.unwrap();
		files.compile(
			&mut sources,
			&context,
			&mut Diagnostics::new(),
			1,
			&mut crate::compile::NoopSourceLoader::default(),
		)
	};
	for (body, reason) in [
		(
			"let other=fixture::Item::load(args[0])?;other.double()?.value()",
			Refusal::OpaqueReceiver,
		),
		(
			"fixture::Sample::double(x)?.value()",
			Refusal::OpaqueReceiver,
		),
		(
			"let value=if args.len()==1 { -2.5 } else { x }; value.abs()",
			Refusal::OpaqueReturn,
		),
	] {
		assert_eq!(compile(&files, body).err().unwrap().refusal, Some(reason));
	}
	let drive = |body: &str| {
		let FileProgram::Checked(main) = compile(&files, body).unwrap() else {
			panic!("not checked")
		};
		let mut run = main
			.prepare(&["x".into()], Limits::default(), false)
			.unwrap();
		let outcome = run.drive(10000, |_| true, || false).unwrap();
		run.close().unwrap();
		outcome
	};
	assert!(matches!(
		drive(
			"let y=x.double()?.increment()?; if y.value()!=5 || x.value()!=2 {panic!(\"value\");} 0"
		),
		FileOutcome::Complete
	));
	assert!(matches!(
		drive(
			r#"let a=x.abs()?.value(); let b=x.round()?.value();
			if a!=5 || b!=6 || (-2.5).abs()!=2.5 || (-2.5).round()!=-3.0 {
				panic!("dispatch");
			}
			0"#
		),
		FileOutcome::Complete
	));
	let FileProgram::Checked(main) = compile(
		&files,
		"x.abs()?.value(); [(-0.0).abs(), (-0.0).round(), std::f64::NAN.abs(),
			std::f64::NAN.round(), (-2.5).round(), (2.5).round()]",
	)
	.unwrap() else {
		panic!("not checked")
	};
	let mut numeric = main
		.prepare(&["x".into()], Limits::default(), false)
		.unwrap();
	assert!(matches!(
		numeric.drive(10000, |_| true, || false).unwrap(),
		FileOutcome::Complete
	));
	{
		use crate::experimental_core::{heap::ViewKind, value::Scalar};
		let view = numeric.result(Default::default()).unwrap();
		let root = view.root().unwrap();
		for (i, expected) in [
			(-0.0_f64).abs(),
			(-0.0_f64).round(),
			f64::NAN.abs(),
			f64::NAN.round(),
			-3.0,
			3.0,
		]
		.into_iter()
		.enumerate()
		{
			let ViewKind::Scalar(Scalar::F64(actual)) = root.child(i).unwrap().kind().unwrap()
			else {
				panic!("expected float")
			};
			assert_eq!(actual.to_bits(), expected.to_bits());
		}
	}
	numeric.close().unwrap();
	let FileOutcome::Failed { error, .. } = drive("drop(x); x.double()?.value()") else {
		panic!("moved")
	};
	use crate::experimental_core::error::{Detail, MovedAccess};
	assert_eq!(
		error.detail,
		Detail::MovedArgument {
			arg: 0,
			access: MovedAccess::Read
		}
	);
	assert_eq!(CALLS.load(Ordering::SeqCst), 1);
	let FileProgram::Checked(main) = compile(&files, "let y=x.fail()?; y.value()").unwrap() else {
		panic!("not checked")
	};
	let mut run = main
		.prepare(&["x".into()], Limits::default(), false)
		.unwrap();
	assert!(matches!(
		run.drive(10000, |_| true, || false).unwrap(),
		FileOutcome::Complete
	));
	{
		use crate::experimental_core::heap::ViewKind;
		let view = run.result(Default::default()).unwrap();
		let root = view.root().unwrap();
		assert_eq!(root.kind().unwrap(), ViewKind::Result { ok: false });
		assert_eq!(
			root.child(0).unwrap().kind().unwrap(),
			ViewKind::String("worker failed")
		);
	}
	run.close().unwrap();
	let key = |name: &str| {
		Hash::associated_function(<Sample as crate::TypeHash>::HASH, Hash::ident(name))
	};
	let mut missing = crate::alloc::clone::TryClone::try_clone(&context.opaque).unwrap();
	missing.file_unary.remove(&key("double"));
	assert!(missing.validate().is_err());
	let mut forged = crate::alloc::clone::TryClone::try_clone(&context.opaque).unwrap();
	forged.producer_outputs.get_mut(&key("double")).unwrap().id = core::any::TypeId::of::<Item>();
	assert!(forged.validate().is_err());
	let wrong = files
		.readers
		.iter()
		.find(|r| r.hash == key("increment"))
		.unwrap()
		.file
		.clone();
	files
		.readers
		.iter_mut()
		.find(|r| r.hash == key("double"))
		.unwrap()
		.file = wrong;
	assert_eq!(
		compile(&files, "x.double()?.value()")
			.err()
			.unwrap()
			.refusal,
		Some(Refusal::OpaqueEntry)
	);
}

#[test]
fn named_file_method_borrows_its_receiver_and_releases_each_owned_result() {
	use crate::experimental_core::error::ErrorKind;
	use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
	static SOURCE_LIVE: AtomicUsize = AtomicUsize::new(0);
	static CREATED: AtomicUsize = AtomicUsize::new(0);
	static DROPPED: AtomicUsize = AtomicUsize::new(0);
	static OVERSIZED: AtomicBool = AtomicBool::new(false);

	#[derive(crate::Any)]
	#[rune(item = ::fixture)]
	struct Source;
	impl Drop for Source {
		fn drop(&mut self) {
			SOURCE_LIVE.fetch_sub(1, SeqCst);
		}
	}
	#[derive(crate::Any)]
	#[rune(item = ::fixture)]
	struct Output;
	impl Drop for Output {
		fn drop(&mut self) {
			DROPPED.fetch_add(1, SeqCst);
		}
	}

	let mut context = Context::with_default_modules().unwrap();
	let mut module = Module::with_crate("fixture").unwrap();
	module
		.file_path_constructor(
			"load",
			|_: &str| {
				SOURCE_LIVE.fetch_add(1, SeqCst);
				Ok(Source)
			},
			|_: &Source| 12,
		)
		.unwrap();
	module
		.opaque_type::<Output>(
			|_| {
				if OVERSIZED.load(SeqCst) {
					2 << 20
				} else {
					64
				}
			},
			|_, _| Ok(()),
		)
		.unwrap();
	module
		.opaque_method::<Source, _, _>("id", |_: &Source| 3i64, None)
		.unwrap();
	module
		.opaque_method::<Output, _, _>("id", |_: &Output| 7i64, None)
		.unwrap();
	module
		.file_names_producer(
			"export",
			|_: &Source, _: crate::Value| -> core::result::Result<Output, std::string::String> {
				panic!("stock handler")
			},
			|_: &Source, names, _| {
				if !matches!(names.0.as_deref(), Ok([s]) if s == "ok") {
					return Ok(Err("bad names".into()));
				}
				CREATED.fetch_add(1, SeqCst);
				Ok(Ok(Output))
			},
		)
		.unwrap();
	let mut installer = Installer::new(&mut context);
	installer.install(module).unwrap();
	let files = installer.finish().unwrap();
	let compile = |body: &str| {
		let source =
			std::format!("pub fn main(args) {{let s=fixture::Source::load(args[0])?;{body}}}");
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(source.as_str()).unwrap())
			.unwrap();
		files.compile(
			&mut sources,
			&context,
			&mut Diagnostics::new(),
			1,
			&mut crate::compile::NoopSourceLoader::default(),
		)
	};
	for body in [
		"s.export()",
		"s.export([],[])",
		"s.export(s)",
		"let r=s.export([]); match r { Ok(d)=>d.id(), Err(e)=>0 }",
		"match s.export([]) { Ok(d)=>[d], Err(e)=>[] }",
		"match s.export([]) { Ok(d) if true=>d.id(), _=>42 }",
	] {
		assert!(compile(body).is_err(), "{body}");
	}
	let run = |body: &str, fuel, cancel, exported| {
		let before = CREATED.load(SeqCst);
		let FileProgram::Checked(main) = compile(body).unwrap() else {
			panic!("ordinary route")
		};
		let mut vm = main
			.prepare(
				&["input".into()],
				Limits {
					bytes: 1 << 20,
					..Limits::default()
				},
				false,
			)
			.unwrap();
		let outcome = vm
			.drive(fuel, |_| true, || cancel && CREATED.load(SeqCst) > before)
			.unwrap();
		vm.close().unwrap();
		assert_eq!(SOURCE_LIVE.load(SeqCst), 0, "{body}");
		assert_eq!(CREATED.load(SeqCst) - before, exported, "{body}");
		assert_eq!(DROPPED.load(SeqCst), CREATED.load(SeqCst), "{body}");
		outcome
	};
	for body in [
		r#"let d=s.export(["ok"])?;drop(s);if d.id()!=7 {panic!("result");} Ok(())"#,
		r#"let d=s.export(["ok"])?;drop(d);if s.id()!=3 {panic!("source");} return Ok(());"#,
		r#"let d=s.export(["ok"])?;s.export([])?;d.id()"#,
	] {
		assert!(
			matches!(run(body, 10000, false, 1), FileOutcome::Complete),
			"{body}"
		);
	}
	for (name, expected, created) in [("ok", 7, 1), ("bad", 9, 0)] {
		let body = std::format!(
			r#"let n=match s.export(["{name}"]) {{ Ok(d)=>d.id(), Err(e)=>if e=="bad names" {{ 9 }} else {{ 0 }} }}; if n!={expected} {{panic!("wrong arm")}} Ok(())"#
		);
		assert!(matches!(
			run(&body, 10000, false, created),
			FileOutcome::Complete
		));
	}
	let spin = r#"let d=s.export(["ok"])?;loop { d.id(); }"#;
	assert!(matches!(run(spin, 2000, true, 1), FileOutcome::Interrupted));
	assert!(matches!(
		run(spin, 2000, false, 1),
		FileOutcome::Failed { .. }
	));
	assert!(matches!(
		run(
			r#"let d=s.export(["ok"])?; panic!("later");"#,
			10000,
			false,
			1
		),
		FileOutcome::Failed { .. }
	));
	assert!(matches!(
		run("let d=s.export([])?;d.id()", 10000, false, 0),
		FileOutcome::Complete
	));
	OVERSIZED.store(true, SeqCst);
	assert!(
		matches!(run(r#"let d=s.export(["ok"])?; d.id()"#, 10000, false, 1),
		FileOutcome::Failed { error, .. } if error.kind == ErrorKind::StoreCapacity)
	);
}

#[test]
fn independent_pair_result_has_one_owner_on_every_exit() {
	use crate::experimental_core::error::ErrorKind;
	use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
	// Two Frame instances are live across the call. Count each role separately.
	static MADE: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
	static DROPPED: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
	static LARGE: AtomicBool = AtomicBool::new(false);
	#[derive(crate::Any)]
	#[rune(item = ::fixture)]
	struct Frame(usize);
	#[derive(crate::Any)]
	#[rune(item = ::fixture)]
	struct Block;
	impl Drop for Frame {
		fn drop(&mut self) {
			DROPPED[self.0].fetch_add(1, SeqCst);
		}
	}
	impl Drop for Block {
		fn drop(&mut self) {
			DROPPED[1].fetch_add(1, SeqCst);
		}
	}

	let mut context = Context::with_default_modules().unwrap();
	let mut m = Module::with_crate("fixture").unwrap();
	m.file_path_constructor(
		"load",
		|_: &str| {
			MADE[0].fetch_add(1, SeqCst);
			Ok(Frame(0))
		},
		|f: &Frame| {
			if f.0 == 2 && LARGE.load(SeqCst) {
				2 << 20
			} else {
				32
			}
		},
	)
	.unwrap();
	m.file_path_constructor(
		"load",
		|_: &str| {
			MADE[1].fetch_add(1, SeqCst);
			Ok(Block)
		},
		|_: &Block| 32,
	)
	.unwrap();
	m.opaque_method::<Frame, _, _>("id", |f: &Frame| f.0 as i64, None)
		.unwrap();
	m.opaque_method::<Block, _, _>("id", |_: &Block| 1i64, None)
		.unwrap();
	m.file_pair_producer_to(
		"append",
		|_: &Frame, _: &Block| -> core::result::Result<Frame, std::string::String> {
			panic!("legacy handler")
		},
		|frame: &Frame, _: &Block, _| {
			if frame.0 != 0 {
				return Ok(Err("already appended".into()));
			}
			MADE[2].fetch_add(1, SeqCst);
			Ok(Ok(Frame(2)))
		},
	)
	.unwrap();
	let mut installer = Installer::new(&mut context);
	installer.install(m).unwrap();
	let files = installer.finish().unwrap();
	let compile = |body: &str| {
		let source=std::format!("pub fn main(args){{ let f=fixture::Frame::load(args[0])?;let b=fixture::Block::load(args[0])?;{body} }}");
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(source.as_str()).unwrap())
			.unwrap();
		files.compile(
			&mut sources,
			&context,
			&mut Diagnostics::new(),
			1,
			&mut crate::compile::NoopSourceLoader::default(),
		)
	};
	for body in [
		"f.append(f)?.id()",
		"b.append(f)?.id()",
		"f.append()?.id()",
		"f.append(b,b)?.id()",
		"f.append(args[0])?.id()",
	] {
		assert!(compile(body).is_err(), "{body}");
	}
	let run = |tail: &str, fuel, cancel| {
		let before = MADE.each_ref().map(|x| x.load(SeqCst));
		let body = std::format!("let r=f.append(b)?;{tail}");
		let FileProgram::Checked(prog) = compile(&body).unwrap() else {
			panic!("ordinary file")
		};
		let mut vm = prog
			.prepare(
				&["file".into()],
				Limits {
					bytes: 1 << 20,
					..Limits::default()
				},
				false,
			)
			.unwrap();
		let outcome = vm
			.drive(
				fuel,
				|_| true,
				|| cancel && MADE[2].load(SeqCst) > before[2],
			)
			.unwrap();
		vm.domain.close().unwrap();
		assert_eq!(
			(
				vm.domain.store.live_entries(),
				vm.domain.store.payload_bytes()
			),
			(0, 0),
			"{body}"
		);
		for (i, count) in before.into_iter().enumerate() {
			assert_eq!(MADE[i].load(SeqCst), count + 1, "{body}");
			assert_eq!(DROPPED[i].load(SeqCst), count + 1, "{body}");
		}
		outcome
	};
	for order in ["fbr", "frb", "bfr", "brf", "rfb", "rbf"] {
		let mut tail = std::string::String::new();
		for name in order.chars() {
			let want = match name {
				'f' => 0,
				'b' => 1,
				_ => 2,
			};
			tail.push_str(&std::format!(
				"if {name}.id()!={want}{{panic!(\"bad handle\");}} drop({name});"
			));
		}
		tail.push_str("Ok(())");
		assert!(
			matches!(run(&tail, 10000, false), FileOutcome::Complete),
			"{order}"
		);
	}
	for body in ["return Ok(());", "let z=r.append(b)?;z.id()"] {
		assert!(matches!(run(body, 10000, false), FileOutcome::Complete));
	}
	assert!(matches!(
		run("panic!(\"later\")", 10000, false),
		FileOutcome::Failed { .. }
	));
	assert!(matches!(
		run("loop { r.id(); }", 2000, true),
		FileOutcome::Interrupted
	));
	assert!(matches!(
		run("loop { r.id(); }", 2000, false),
		FileOutcome::Failed { error, .. } if error.kind == ErrorKind::FuelExhausted
	));
	LARGE.store(true, SeqCst);
	assert!(
		matches!(run("r.id()",10000,false),FileOutcome::Failed {error,..} if error.kind==ErrorKind::StoreCapacity)
	);
}
