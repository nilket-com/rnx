use super::*;
use crate as rune;
use crate::execution::error::Refusal;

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
fn file_pair_reads_both_inputs_and_keeps_the_replacement_result() {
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
		crate::execution::error::ErrorKind::StoreCapacity
	);
	assert_eq!(CREDIT.load(Ordering::SeqCst), 1023);
	for (drops, arg) in [("drop(m);", 0), ("drop(x);", 1), ("drop(m);drop(x);", 0)] {
		let source = std::format!("{drops}{body}");
		let FileOutcome::Failed { error, .. } = run_one(&files, &source, bytes) else {
			panic!("moved input accepted")
		};
		use crate::execution::error::{Detail, MovedAccess};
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
	assert_eq!(error.kind, crate::execution::error::ErrorKind::InvalidCode);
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
		use crate::execution::heap::ViewKind;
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
		crate::execution::error::ErrorKind::StoreCapacity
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
fn dynamic_method_pins_the_credited_file_handler() {
	let mut context = Context::with_default_modules().unwrap();
	let mut m = Module::with_crate("fixture").unwrap();
	m.file_path_constructor("load", |_: &str| Ok(Sample(2)), |_: &Sample| 16)
		.unwrap();
	m.file_unary_with_credit(
		"double",
		|_: &Sample| -> core::result::Result<Sample, std::string::String> {
			panic!("ordinary handler")
		},
		|v: &Sample, credit| {
			assert!(credit > 0);
			Ok(Ok(Sample(v.0 * 2)))
		},
	)
	.unwrap();
	m.opaque_method::<Sample, _, _>("value", |v: &Sample| v.0, None)
		.unwrap();
	m.file_typed_calls().unwrap();
	let mut installer = Installer::new(&mut context);
	installer.install(m).unwrap();
	let files = installer.finish().unwrap();
	let mut sources = Sources::new();
	sources
		.insert(
			crate::Source::memory(
				r#"
		fn twice(x) { x.double() }
		pub fn main(args) {
			let v = fixture::Sample::load(args[0])?;
			if twice(v)?.value() != 4 { panic!("wrong result"); }
			Ok(())
		}
	"#,
			)
			.unwrap(),
		)
		.unwrap();
	let FileProgram::Checked(main) = files
		.compile(
			&mut sources,
			&context,
			&mut Diagnostics::new(),
			1,
			&mut crate::compile::NoopSourceLoader::default(),
		)
		.unwrap()
	else {
		panic!("ordinary file")
	};
	let mut run = main
		.prepare(&["x".into()], Limits::default(), false)
		.unwrap();
	let outcome = run.drive(10000, |_| true, || false).unwrap();
	run.close().unwrap();
	assert!(matches!(outcome, FileOutcome::Complete));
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
		use crate::execution::{heap::ViewKind, value::Scalar};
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
	use crate::execution::error::{Detail, MovedAccess};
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
		use crate::execution::heap::ViewKind;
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
	use crate::execution::error::ErrorKind;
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
	use crate::execution::error::ErrorKind;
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

#[test]
fn file_scalar_reads_require_one_shared_owner_and_the_original_handler() {
	let mut context = Context::with_default_modules().unwrap();
	let mut module = Module::with_crate("fixture").unwrap();
	module
		.file_path_constructor("load", |_: &str| Ok(Sample(7)), |_: &Sample| 16)
		.unwrap();
	module
		.associated_function("negative", |v: &Sample| -v.0)
		.unwrap();
	module
		.associated_function("positive", |v: &Sample| v.0 > 0)
		.unwrap();
	module
		.associated_function("replace", |v: &mut Sample| {
			v.0 = 0;
			true
		})
		.unwrap();
	module
		.associated_function("extra", |v: &Sample, b: bool| b && v.0 > 0)
		.unwrap();
	module
		.associated_function("copy", |v: &Sample| Sample(v.0))
		.unwrap();
	module
		.associated_function("unsigned", |v: &Sample| v.0 as u64)
		.unwrap();
	module
		.file_scalar_reads::<Sample>(&["negative", "positive"])
		.unwrap();
	for name in ["absent", "replace", "extra", "copy", "unsigned", "negative"] {
		assert!(module.file_scalar_reads::<Sample>(&[name]).is_err());
	}
	assert!(module.file_scalar_reads::<Item>(&["negative"]).is_err());
	let mut installer = Installer::new(&mut context);
	installer.install(module).unwrap();
	let mut files = installer.finish().unwrap();
	let compile = |files: &FileModules| {
		let mut sources = Sources::new();
		sources
			.insert(
				crate::Source::memory(
					r#"pub fn main(args) {
						let x = fixture::Sample::load(args[0])?;
						let y = x;
						if !x.positive() || y.negative() != -7 || !y.positive() {
							panic!("wrong read");
						}
						Ok(())
					}"#,
				)
				.unwrap(),
			)
			.unwrap();
		files.compile(
			&mut sources,
			&context,
			&mut Diagnostics::new(),
			1,
			&mut crate::compile::NoopSourceLoader::default(),
		)
	};
	let FileProgram::Checked(main) = compile(&files).unwrap() else {
		panic!("scalar read escaped FILE checks")
	};
	let mut run = main
		.prepare(&["x".into()], Limits::default(), false)
		.unwrap();
	assert!(matches!(
		run.drive(10000, |_| true, || false).unwrap(),
		FileOutcome::Complete
	));
	run.close().unwrap();

	let key = |name: &str| {
		Hash::associated_function(<Sample as crate::TypeHash>::HASH, Hash::ident(name))
	};
	let wrong = files
		.readers
		.iter()
		.find(|r| r.hash == key("positive"))
		.unwrap()
		.file
		.clone();
	files
		.readers
		.iter_mut()
		.find(|r| r.hash == key("negative"))
		.unwrap()
		.file = wrong;
	assert_eq!(
		compile(&files).err().unwrap().refusal,
		Some(Refusal::OpaqueEntry)
	);
}

#[derive(crate::Any)]
#[rune(item = ::fixture)]
struct Probe(i64);

fn probe_module() -> Module {
	let mut m = Module::with_crate("fixture").unwrap();
	m.ty::<Probe>().unwrap();
	m.function("make", Probe)
		.build_associated::<Probe>()
		.unwrap();
	m.file_group_type::<Probe>().unwrap();
	m
}

fn key_source(body: &str) -> Sources {
	let mut sources = Sources::new();
	let source = std::format!("pub fn main(args) {{ {body} }}");
	sources
		.insert(crate::Source::memory(source.as_str()).unwrap())
		.unwrap();
	sources
}

#[test]
fn file_assignment_helpers_preserve_field_and_tuple_updates() {
	use crate::execution::error::{ErrorClass, ErrorProjection::Class};
	use crate::execution::{heap::ViewKind, value::Scalar};
	use crate::runtime::Protocol;
	use core::sync::atomic::{AtomicI64, Ordering::SeqCst};
	use std::string::ToString;
	use ErrorClass::{AccessConflict, Overflow, TypeMismatch};

	// Inspect the receiver after the failed invocation has released its roots.
	static DROPPED: AtomicI64 = AtomicI64::new(0);
	#[derive(crate::Any)]
	#[rune(item = ::fixture)]
	struct Watched(i64, bool);
	impl Drop for Watched {
		fn drop(&mut self) {
			if self.1 {
				DROPPED.store(self.0, SeqCst);
			}
		}
	}
	let mut m = probe_module();
	m.ty::<Watched>().unwrap();
	m.file_group_type::<Watched>().unwrap();
	m.function("watched", Watched).build().unwrap();
	m.associated_function(&Protocol::SUB_ASSIGN, |a: &mut Watched, b: &Watched| {
		a.0 -= b.0
	})
	.unwrap();
	m.associated_function(
		&Protocol::INDEX_GET,
		|a: &Probe, k: crate::runtime::Value| -> core::result::Result<Probe, i64> {
			Ok(Probe(a.0 + k.as_integer::<i64>().unwrap()))
		},
	)
	.unwrap();
	m.associated_function("value", |a: &Probe| a.0).unwrap();
	// Exercise the VM's actual spelling and protocol selection independently
	// of the checked file's table. Use the same inputs for builtin dispatch.
	macro_rules! pair {
		($binary:ident, $assign:ident, $op:tt, $update:tt, $left:literal, $right:literal, $expected:literal) => {{
			m.associated_function(&Protocol::$binary, |a: &Probe, b: &Probe| Probe(a.0 $op b.0))
				.unwrap();
			m.associated_function(&Protocol::$assign, |a: &mut Probe, b: &Probe| a.0 $update b.0)
				.unwrap();
			(stringify!($op), stringify!($update), $left, $right, $expected)
		}};
	}
	let cases = [
		pair!(ADD, ADD_ASSIGN, +, +=, 5, 2, 7),
		pair!(SUB, SUB_ASSIGN, -, -=, 5, 2, 3),
		pair!(MUL, MUL_ASSIGN, *, *=, 5, 2, 10),
		pair!(DIV, DIV_ASSIGN, /, /=, 5, 2, 2),
		pair!(REM, REM_ASSIGN, %, %=, 5, 2, 1),
		pair!(BIT_AND, BIT_AND_ASSIGN, &, &=, 13, 6, 4),
		pair!(BIT_OR, BIT_OR_ASSIGN, |, |=, 13, 6, 15),
		pair!(BIT_XOR, BIT_XOR_ASSIGN, ^, ^=, 13, 6, 11),
		pair!(SHL, SHL_ASSIGN, <<, <<=, 5, 2, 20),
		pair!(SHR, SHR_ASSIGN, >>, >>=, 5, 2, 1),
	];
	m.file_typed_calls().unwrap();
	let mut context = Context::with_default_modules().unwrap();
	let mut installer = Installer::new(&mut context);
	installer.install(m).unwrap();
	let files = installer.finish().unwrap();

	let compare = |items: &str, body: &str, expected: core::result::Result<i64, ErrorClass>| {
		let text = std::format!("{items} pub fn main(args) {{ {body} }}");
		let sources = || {
			let mut src = Sources::new();
			src.insert(crate::Source::memory(text.as_str()).unwrap())
				.unwrap();
			src
		};
		let check_drop = || {
			if expected == Err(AccessConflict) {
				assert_eq!(DROPPED.swap(0, SeqCst), 5, "{body}");
			}
		};
		let mut diagnostics = Diagnostics::new();
		let mut vm = crate::prepare(&mut sources())
			.with_context(&context)
			.with_diagnostics(&mut diagnostics)
			.build_vm()
			.unwrap_or_else(|e| {
				panic!(
					"VM build failed for {text}\n{e:?}: {:?}",
					diagnostics.diagnostics()
				)
			});
		let reference = vm
			.call(["main"], ((),))
			.map(|v| crate::from_value::<i64>(v).unwrap())
			.map_err(|e| {
				let Class(class) = e.error_class() else {
					panic!("{e:?}")
				};
				let at = e.first_location().unwrap();
				let inst = at.unit.debug_info().unwrap().instruction_at(at.ip).unwrap();
				(
					class,
					e.to_string(),
					inst.source_id.into_index(),
					inst.span.range(),
				)
			});
		drop(vm);
		check_drop();
		assert_eq!(
			reference.as_ref().copied().map_err(|e| e.0),
			expected,
			"{body}: {reference:?}"
		);
		for native in [false, true] {
			let FileProgram::Checked(main) = files
				.compile(
					&mut sources(),
					&context,
					&mut Diagnostics::new(),
					1,
					&mut crate::compile::NoopSourceLoader::default(),
				)
				.unwrap()
			else {
				panic!("expected checked file for {body}")
			};
			let mut run = main.prepare(&[], Limits::default(), native).unwrap();
			let actual = match run.drive(100000, |_| true, || false).unwrap() {
				FileOutcome::Complete => {
					let view = run.result(Default::default()).unwrap();
					let ViewKind::Scalar(Scalar::I64(value)) = view.root().unwrap().kind().unwrap()
					else {
						panic!("expected i64 for {body}")
					};
					Ok(value)
				}
				FileOutcome::Failed { error, message, .. } => {
					let Class(class) = error.error_class() else {
						panic!("{error:?}")
					};
					let at = error.location.unwrap();
					Err((
						class,
						message.to_string(),
						at.source as usize,
						at.start as usize..at.end as usize,
					))
				}
				FileOutcome::Interrupted => panic!("interrupted"),
			};
			run.close().unwrap();
			check_drop();
			assert_eq!(actual, reference, "native={native}, {body}");
		}
	};

	// The registered receiver makes the compiler dispatch even the two
	// integer updates. The host branches must write back the same objects.
	for (binary, op, left, right, n) in cases {
		compare(
			"",
			&std::format!(
				r#"
			let o = #{{n: {left}}};
			let t = ({left}, 1);
			let a = fixture::Probe::make({left});
			let b = fixture::Probe::make({left});
			let p = #{{n: a}};
			let q = (b, 1);
			let rhs = fixture::Probe::make({right});
			let result = a {binary} rhs;
			let number = o.n {binary} {right};
			if result.value() != {n} || number != {n} {{ panic!("incorrect binary result"); }}
			o.n {op} {right};
			t.0 {op} {right};
			p.n {op} rhs;
			q.0 {op} rhs;
			if o.n != {n} || t.0 != {n} || p.n.value() != {n} || q.0.value() != {n} ||
				a.value() != {n} || b.value() != {n} || rhs.value() != {right} {{
				panic!("incorrect writeback");
			}}
			t.0
		"#
			),
			Ok(n),
		);
	}
	// Check the primary diagnostic on both branches of the helper.
	for target in ["o.n", "t.0"] {
		for lhs in ["5", "p"] {
			let body = std::format!(
				"let p = fixture::Probe::make(1);
				let o = #{{n: {lhs}}}; let t = ({lhs}, 1);
				{target} -= true;
				p.value()"
			);
			compare("", &body, Err(TypeMismatch));
		}
		let overflow = std::format!(
			"let p = fixture::Probe::make(1);
			let n = -9223372036854775808;
			let o = #{{n: n}}; let t = (n, 1);
			{target} -= 1;
			p.value()"
		);
		compare("", &overflow, Err(Overflow));
		for rhs in ["a", target] {
			let alias = std::format!(
				"let a = fixture::watched(5, true);
				let o = #{{n: a}}; let t = (a, 1);
				{target} -= {rhs}; 0"
			);
			compare("", &alias, Err(AccessConflict));
		}
	}
	compare(
		"",
		"let o = #{n: fixture::watched(5, true)};
		let rhs = fixture::watched(2, false);
		let i = o.iter(); o.n -= rhs; i.next(); 0",
		Err(AccessConflict),
	);

	// Reading the container itself must behave like reading a second
	// reference to it, even when the native handler rejects that argument.
	for update in ["p.n -= p;", "let alias = p; p.n -= alias;", "q.0 -= q;"] {
		for lhs in ["5", "a"] {
			let body = std::format!(
				"let a = fixture::Probe::make(5);
				let p = #{{n: {lhs}}}; let q = ({lhs}, 1);
				{update} 0"
			);
			compare("", &body, Err(TypeMismatch));
		}
	}
	for (items, body, expected) in [
		// With a local RHS, the first instruction in the branch is the
		// named read or the tuple index literal, both legal jump targets.
		(
			"",
			"let o = #{n: 5}; let t = (7, 1);
			if x > 0 { o.n -= x; }
			while t.0 > x { t.0 -= x; }
			o.n * 10 + t.0",
			31,
		),
		(
			"",
			"let o = #{a: #{n: 5}}; let t = ((0, 7), 1);
			o.a.n -= 2; t.0.1 -= 2; o.a.n * 10 + t.0.1",
			35,
		),
		(
			"struct Counter { n } impl Counter { fn subtract_two(self) { self.n -= 2; } }",
			"let c = Counter { n: 5 }; c.subtract_two(); c.n",
			3,
		),
		(
			"",
			"let o = #{n: 5}; let change = || { o.n -= x; }; change(); o.n",
			3,
		),
		("", "let p = #{n: x}; p.n -= p.n; p.n", 0),
	] {
		let body = std::format!("let x = fixture::Probe::make(2).value(); {body}");
		compare(items, &body, Ok(expected));
	}

	for (items, init, field) in [
		("struct S { n }", "S { n: 5 }", "n"),
		("struct Pair(n);", "Pair(5)", "0"),
		("", "Some(5)", "0"),
		("", "Ok(5)", "0"),
		("", "Err(5)", "0"),
	] {
		let body = std::format!(
			"let p = fixture::Probe::make(2); let s = {init}; s.{field} -= p.value(); s.{field}"
		);
		compare(items, &body, Ok(3));
	}

	compare(
		"",
		"let n = fixture::Probe::make(515).value();
		let o = #{n: n}; let t = (n, 1);
		let i = 0;
		while i < 256 { o.n -= 2; t.0 -= 2; i += 1; }
		o.n + t.0",
		Ok(6),
	);
	compare(
		"fn change(o, t) {
			o.n -= { let n = yield 2; n };
			t.0 -= { let n = yield 2; n };
		}",
		"let p = fixture::Probe::make(2);
		let o = #{n: 5}; let t = (5, 1);
		let g = change(o, t);
		if g.next().unwrap() != 2 { return -1; }
		g.resume(p.value());
		g.resume(3);
		o.n * 10 + t.0",
		Ok(32),
	);

	// SUB, SUB_ASSIGN and INDEX_GET coexist on the native receiver. The
	// same helpers must also handle integers and ordinary vector reads.
	compare(
		"",
		"let a = fixture::Probe::make(7); let b = fixture::Probe::make(2);
		let o = #{n: (a - b).value()}; let t = (a[1].unwrap().value(), 1); let v = [5, 2];
		a -= b; v[0] -= 2;
		for i in 0..2 { o.n -= v[i]; t.0 -= 2; }
		a.value() * 100 + o.n * 10 + t.0",
		Ok(504),
	);
}

#[test]
fn unsupported_file_operators_refuse_before_entry() {
	use crate::runtime::Protocol;
	let mut m = probe_module();
	m.ty::<Item>().unwrap();
	m.function("other", || Item).build().unwrap();
	m.file_group_type::<Item>().unwrap();
	m.associated_function(&Protocol::NEG, |v: &Probe| Probe(-v.0))
		.unwrap();
	m.associated_function(&Protocol::NOT, |v: &Probe| Probe(!v.0))
		.unwrap();
	m.associated_function(&Protocol::INDEX_SET, |v: &mut Probe, _: i64, n: i64| {
		v.0 = n
	})
	.unwrap();
	// Registered, but outside the admitted signatures for each pair.
	m.associated_function(&Protocol::SHL, |v: &Probe, n: i64| Probe(v.0 << n))
		.unwrap();
	m.associated_function(&Protocol::ADD_ASSIGN, |v: &mut Probe, n: i64| v.0 += n)
		.unwrap();
	m.file_typed_calls().unwrap();
	let mut context = Context::with_default_modules().unwrap();
	let mut installer = Installer::new(&mut context);
	installer.install(m).unwrap();
	let files = installer.finish().unwrap();
	let compile = |sources: &mut Sources| {
		files.compile(
			sources,
			&context,
			&mut Diagnostics::new(),
			1,
			&mut crate::compile::NoopSourceLoader::default(),
		)
	};
	// Refusal requires both the instruction and a reachable owner.
	for body in [
		"let a = fixture::Probe::make(5); 0",
		"let other = fixture::other(); let n = 1; let v = [0]; v[0] = -n; !false",
	] {
		assert!(
			matches!(compile(&mut key_source(body)), Ok(FileProgram::Checked(_))),
			"{body}"
		);
	}
	for operation in ["-a", "!a", "a[0] = 3", "a << 1", "a += 1"] {
		let body = std::format!("let a = fixture::Probe::make(5); {operation}; 0");
		let mut sources = key_source(&body);
		let error = compile(&mut sources)
			.err()
			.expect("unbound operator admitted");
		assert_eq!(error.refusal, Some(Refusal::Native), "{body}");
		let at = error
			.location
			.expect("operator refusal needs a source span");
		let source = sources.get(crate::SourceId::new(at.source)).unwrap();
		assert_eq!(
			&source.as_str()[at.start as usize..at.end as usize],
			operation
		);
	}
}

#[test]
fn uncertified_key_protocols_refuse_before_entry() {
	use crate::runtime::{Hasher, Protocol};
	for missing_eq in [false, true] {
		let mut m = probe_module();
		if missing_eq {
			m.associated_function(&Protocol::HASH, |_: &Probe, _: &mut Hasher| ())
				.unwrap();
		} else {
			m.associated_function(&Protocol::HASH, |_: &Probe, _: &mut Hasher| 1i64)
				.unwrap();
			m.associated_function(&Protocol::EQ, |a: &Probe, b: &Probe| a.0 == b.0)
				.unwrap();
		}
		m.file_typed_calls().unwrap();
		let mut context = Context::with_default_modules().unwrap();
		let mut installer = Installer::new(&mut context);
		installer.install(m).unwrap();
		let files = installer.finish().unwrap();
		for body in [
			"std::ops::hash(fixture::Probe::make(1))",
			"let f=std::ops::hash;f(fixture::Probe::make(1))",
			"let m=std::collections::HashMap::new();m.insert(fixture::Probe::make(1),0)",
			"fixture::Probe::make(1)",
			"std::slice::Iter::collect::<std::collections::HashSet>(
			    [fixture::Probe::make(1)].iter())",
			"let collect=std::slice::Iter::collect::<std::collections::HashSet>;
			 collect([fixture::Probe::make(1)].iter())",
			"[fixture::Probe::make(1)].iter().collect::<std::collections::HashSet>()",
		] {
			let err = files
				.compile(
					&mut key_source(body),
					&context,
					&mut Diagnostics::new(),
					1,
					&mut crate::compile::NoopSourceLoader::default(),
				)
				.err()
				.expect(body);
			assert_eq!(err.refusal, Some(Refusal::OpaqueArgument), "{body}");
		}
	}
}

#[test]
fn host_key_handler_counts_and_insertion_hash_on_growth() {
	use crate::execution::{heap::ViewKind, value::Scalar};
	use crate::runtime::{Hasher, Protocol};
	use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};
	static HASH: AtomicUsize = AtomicUsize::new(0);
	static EQ: AtomicUsize = AtomicUsize::new(0);
	static CHANGED: AtomicUsize = AtomicUsize::new(0);
	let mut m = probe_module();
	m.associated_function("change", |x: &mut Probe, v: i64| x.0 = v)
		.unwrap();
	m.associated_function(&Protocol::EQ, |a: &Probe, b: &Probe| {
		EQ.fetch_add(1, SeqCst);
		a.0 == b.0
	})
	.unwrap();
	m.associated_function(&Protocol::HASH, |k: &Probe, h: &mut Hasher| {
		HASH.fetch_add(1, SeqCst);
		if k.0 == 22 {
			CHANGED.fetch_add(1, SeqCst);
		}
		core::hash::Hasher::write_i64(h, k.0);
	})
	.unwrap();
	m.file_typed_calls().unwrap();
	let mut context = Context::with_default_modules().unwrap();
	let mut installer = Installer::new(&mut context);
	installer.install(m).unwrap();
	let files = installer.finish().unwrap();
	let check = |body: &str, native: Option<bool>| {
		HASH.store(0, SeqCst);
		EQ.store(0, SeqCst);
		CHANGED.store(0, SeqCst);
		let mut sources = key_source(body);
		let result = if let Some(native) = native {
			let FileProgram::Checked(main) = files
				.compile(
					&mut sources,
					&context,
					&mut Diagnostics::new(),
					1,
					&mut crate::compile::NoopSourceLoader::default(),
				)
				.unwrap()
			else {
				panic!("ordinary file")
			};
			let mut run = main.prepare(&[], Limits::default(), native).unwrap();
			match run.drive(100000, |_| true, || false).unwrap() {
				FileOutcome::Complete => (),
				FileOutcome::Failed { message, .. } => panic!("{message}"),
				_ => panic!("interrupted"),
			}
			let result = {
				let view = run.result(Default::default()).unwrap();
				let ViewKind::Scalar(Scalar::I64(value)) = view.root().unwrap().kind().unwrap()
				else {
					panic!("expected i64")
				};
				value
			};
			run.close().unwrap();
			result
		} else {
			let mut vm = crate::prepare(&mut sources)
				.with_context(&context)
				.build_vm()
				.unwrap();
			crate::from_value::<i64>(vm.call(["main"], ((),)).unwrap()).unwrap()
		};
		let counts = (
			result,
			HASH.load(SeqCst),
			EQ.load(SeqCst),
			CHANGED.load(SeqCst),
		);
		std::println!("{native:?} (value, HASH, EQ, HASH of 22) {counts:?}");
		counts
	};
	for native in [None, Some(false), Some(true)] {
		for body in [
			"let m=std::collections::HashMap::new();
			 m.insert(fixture::Probe::make(7),42);
			 m.get(fixture::Probe::make(7)).unwrap()",
			"let s=std::collections::HashSet::new();
			 s.insert(fixture::Probe::make(7));
			 if s.contains(fixture::Probe::make(7)){42}else{0}",
		] {
			assert_eq!(check(body, native), (42, 2, 1, 0));
		}
		let (result, hash, _, changed) = check(
			"let m=std::collections::HashMap::new();
			 let k=fixture::Probe::make(11);
			 let alias=k;
			 m.insert(k,42);
			 alias.change(22);
			 for i in 100..132 {m.insert(fixture::Probe::make(i),i);}
			 m.get(fixture::Probe::make(22)).unwrap_or(-1)",
			native,
		);
		// A lookup may collide. Count calls rather than betting on bucket placement.
		if native.is_some() {
			assert_eq!((hash, changed), (34, 1));
		} else {
			assert!(hash > 34 && changed > 1);
			assert_eq!(result, 42);
		}
	}
}
