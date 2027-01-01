use super::{Context, Diagnostics, FileOutcome, FileProgram, Installer, Limits, Module, Sources};
use crate as rune;
use crate::execution::error::ErrorKind;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

#[derive(crate::Any)]
#[rune(item = ::fixture)]
struct Options(bool);

static MADE: AtomicUsize = AtomicUsize::new(0);
static DROPPED: AtomicUsize = AtomicUsize::new(0);
static LARGE: AtomicBool = AtomicBool::new(false);
impl Drop for Options {
	fn drop(&mut self) {
		DROPPED.fetch_add(1, SeqCst);
	}
}

fn retained(options: &Options) -> usize {
	if options.0 && LARGE.load(SeqCst) {
		2 << 20
	} else {
		8
	}
}

#[rune::function(free, path = Options::new, file_value_factory = retained)]
fn make() -> Options {
	MADE.fetch_add(1, SeqCst);
	Options(false)
}

#[rune::function(instance, path = flag, file_bool_builder)]
fn build(_: &Options, flag: bool) -> Options {
	MADE.fetch_add(1, SeqCst);
	Options(flag)
}

#[test]
fn file_values_keep_their_receiver_and_release_every_owner() {
	let mut context = Context::with_default_modules().unwrap();
	let mut m = Module::with_crate("fixture").unwrap();
	m.ty::<Options>().unwrap();
	m.function_meta(make).unwrap();
	m.function_meta(build).unwrap();
	m.opaque_method::<Options, _, _>("read", |o: &Options| i64::from(o.0), None)
		.unwrap();
	let mut installer = Installer::new(&mut context);
	installer.install(m).unwrap();
	let files = installer.finish().unwrap();
	let compile_with = |body: &str, value: &str| {
		let source = std::format!(
			"struct S{{x}} impl S{{fn probe(self,x){{x.flag(true)}}}} fn probe(x){{x.flag(true)}} {}{}pub {}fn main(args){{{body}}}",
			if body.contains("made") { std::format!("fn made(){{{value}}} ") } else { std::string::String::new() },
			if body.contains("given") { std::format!("fn given(){{let h={value};yield h;}} ") } else { std::string::String::new() },
			crate::execution::domain::host_session_tests::waits(body),
		);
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
	let compile = |body: &str| compile_with(body, "fixture::Options::new()");
	// Each body sees its own host uses. A closure next to the checked
	// factory is fine, a call inside the closure still needs authority.
	let local = "let h=fixture::Options::new();let a=std::num::Array::filled(2,1.0);";
	for tail in [
		"let x=1;drop(h);a.sum() as i64+x",
		"let f=||1;drop(h);a.sum() as i64+f()",
		"let x=2;let f=||{let g=||x;g()};drop(h);f()",
	] {
		let source = std::format!("{local}{tail}");
		let result = compile(&source);
		assert!(
			matches!(result, Ok(FileProgram::Checked(_))),
			"{tail}: {:?}",
			result.err()
		);
	}
	use crate::execution::error::Refusal;
	for tail in [
		// An async main has no checked synchronous file grant.
		"let f=||1;drop(h);async{ f() }.await",
		"let f=||fixture::Options::new();f()",
		"let f=||{let g=||fixture::Options::new();g()};f()",
		"let f=||{let g=fixture::Options::new;g()};f()",
		"let f=||fixture::Options;f()",
	] {
		let err = compile(&std::format!("{local}{tail}")).err().unwrap();
		assert_eq!(err.refusal, Some(Refusal::OpaqueEntry), "{tail}");
	}
	let capture = compile(&std::format!("{local}let f=||h.read();f()"))
		.err()
		.unwrap();
	assert_eq!(capture.refusal, Some(Refusal::OpaqueCapture));
	assert_eq!(MADE.load(SeqCst), 0);
	for invalid in [
		"fixture::Options::new(1);42",
		"let o=fixture::Options::new();o.flag();42",
		"let o=fixture::Options::new();o.flag(true,false);42",
		"let o=fixture::Options::new();o.flag(args[0]);42",
		"let o=fixture::Options::new();let b=true;b=42;o.flag(b);42",
	] {
		assert!(compile(invalid).is_err(), "{invalid}");
	}
	// An argument of the program is no host value, so `flag` is missing there.
	assert!(compile("let o=fixture::Options::new();args[0].flag(true);42").is_ok());
	for way in crate::execution::domain::host_session_tests::WAYS {
		let way = way
			.replace("domain_host::make", "fixture::Options::new")
			.replace(".len()", ".flag(true)");
		let body = std::format!("let h=fixture::Options::new();let r=0;{way}r");
		let refusal = compile(&body).err().and_then(|error| error.refusal);
		assert!(
			refusal.is_some_and(|r| std::format!("{r:?}").starts_with("Opaque")),
			"{way}: {refusal:?}"
		);
		let ordinary = compile_with(&body.replace("fixture::Options::new", "made"), "1");
		assert!(ordinary.is_ok(), "{way}: {:?}", ordinary.err());
	}
	let run = |tail: &str, count, fuel, cancel| {
		let before = MADE.load(SeqCst);
		let source = std::format!("let o=fixture::Options::new();let active=o.flag(true);{tail}");
		let FileProgram::Checked(prog) = compile(&source).unwrap() else {
			panic!("ordinary file")
		};
		let mut vm = prog
			.prepare(
				&[],
				Limits {
					bytes: 1 << 20,
					..Limits::default()
				},
				false,
			)
			.unwrap();
		let outcome = vm
			.drive(fuel, |_| true, || cancel && MADE.load(SeqCst) >= before + 2)
			.unwrap();
		vm.domain.close().unwrap();
		assert_eq!(
			(
				vm.domain.store.live_entries(),
				vm.domain.store.payload_bytes()
			),
			(0, 0),
			"{tail}"
		);
		assert_eq!(MADE.load(SeqCst) - before, count, "{tail}");
		assert_eq!(DROPPED.load(SeqCst), MADE.load(SeqCst), "{tail}");
		outcome
	};
	use crate::execution::heap::packed_array::probes;
	probes::take();
	let sum = r#"
		let a=[std::num::Array::filled(2,3.0)];
		if a[0].sum()!=6.0 {panic!("wrong sum");}
		drop(active);
		Ok(())
	"#;
	assert!(matches!(run(sum, 2, 10000, false), FileOutcome::Complete));
	assert_eq!(probes::take(), (1, 1));
	let before = MADE.load(SeqCst);
	let refusal = compile("let h=fixture::Options::new();std::num::Array::sum(h)")
		.err()
		.unwrap();
	assert_eq!(
		refusal.refusal,
		Some(crate::execution::error::Refusal::OpaqueArgument)
	);
	assert_eq!(MADE.load(SeqCst), before);
	assert_eq!(probes::take(), (0, 0));
	for tail in [
		"drop(o);if active.read()!=1 {panic!(\"builder\");} drop(active);Ok(())",
		"drop(active);if o.read()!=0 {panic!(\"receiver\");} drop(o);Ok(())",
		r#"let a=std::num::Array::filled(2,1.0);let f=||1;if a.sum() as i64+f()!=3 || active.read()!=1 {panic!("closure");} Ok(())"#,
		"return Ok(());",
		"Err(\"propagated\")?;Ok(())",
	] {
		assert!(
			matches!(run(tail, 2, 10000, false), FileOutcome::Complete),
			"{tail}"
		);
	}
	assert!(matches!(
		run(
			"active.flag(false).flag(true);fixture::Options::new();Ok(())",
			5,
			10000,
			false
		),
		FileOutcome::Complete
	));
	assert!(matches!(
		run("panic!(\"later\")", 2, 10000, false),
		FileOutcome::Failed { .. }
	));
	assert!(
		matches!(run("loop {active.read();}",2,2000,false),FileOutcome::Failed{error,..} if error.kind==ErrorKind::FuelExhausted)
	);
	assert!(matches!(
		run("loop {active.read();}", 2, 2000, true),
		FileOutcome::Interrupted
	));
	LARGE.store(true, SeqCst);
	assert!(
		matches!(run("Ok(())",2,10000,false),FileOutcome::Failed{error,..} if error.kind==ErrorKind::StoreCapacity)
	);
}
