//! A complete one-shot execution attempt. Only typed pre-effect refusals return
//! `None` to the caller; every invoked outcome returns its terminal exit status.
use super::*;
use rune::alloc::prelude::TryClone;
use rune::execution::{
	error::{ErrorKind, Location},
	execute::{Executor, Failure, PrepareError},
	frontend::{self, FileEntry, Program},
	heap::{FormatLimits, Limits as StoreLimits, Store, ViewKind, ViewLimits},
	value::{Root, Scalar, Type},
};

mod awaiting;
pub(crate) mod checked;
mod refusal;
use rune::execution::domain::file::{FileModules, FileProgram};

#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
	context: &Context,
	originals: &Sources,
	arguments: &Value,
	debug_source: bool,
	budget: usize,
	options: crate::engine::Options,
	lifecycle: &crate::lifecycle::Lifecycle,
	file_modules: Option<&FileModules>,
	loader: &mut Loader,
) -> Option<i32> {
	let mut store = match Store::new(StoreLimits::default()) {
		Ok(store) => store,
		Err(error) => {
			unplaced("error", &format!("{}: {:?}", error.operation, error.kind));
			return Some(1);
		}
	};
	let result = attempt(
		context,
		originals,
		arguments,
		debug_source,
		budget,
		options,
		lifecycle,
		file_modules,
		loader,
		&mut store,
	);
	if let Err(error) = store.close() {
		unplaced("error", &format!("{}: {:?}", error.operation, error.kind));
		return Some(1);
	}
	result
}

#[allow(clippy::too_many_arguments)]
fn attempt(
	context: &Context,
	originals: &Sources,
	arguments: &Value,
	debug_source: bool,
	budget: usize,
	options: crate::engine::Options,
	lifecycle: &crate::lifecycle::Lifecycle,
	file_modules: Option<&FileModules>,
	loader: &mut Loader,
	store: &mut Store,
) -> Option<i32> {
	// Compilation may expand Sources. The original entry IDs remain the
	// inputs to any legacy attempt, which replays module loads via Loader.
	let copy = || -> Result<Sources, String> {
		let mut sources = Sources::new();
		let mut index = 0u32;
		while let Some(original) = originals.get(rune::SourceId::new(index)) {
			sources
				.insert(original.try_clone().map_err(|e| e.to_string())?)
				.map_err(|e| e.to_string())?;
			index = index.checked_add(1).ok_or("source identity overflow")?;
		}
		Ok(sources)
	};
	let mut sources = match copy() {
		Ok(sources) => sources,
		Err(error) => {
			unplaced("error", &error);
			return Some(1);
		}
	};
	let mut diagnostics = Diagnostics::new();
	let compiled = match file_modules {
		Some(modules) => modules.compile(&mut sources, context, &mut diagnostics, 1, loader),
		None => {
			frontend::compile_file_with_loader(&mut sources, context, &mut diagnostics, 1, loader)
				.map(|(program, mode)| FileProgram::Ordinary(program, mode))
		}
	};
	let (program, mode) = match compiled {
		Ok(FileProgram::Ordinary(program, mode)) => (program, mode),
		Ok(FileProgram::Checked(main)) => {
			return checked::run(main, arguments, debug_source, budget, options, lifecycle);
		}

		Err(error) => {
			if let Some(why) = error.refusal {
				return refusal::compilation(options, why, &error, &sources, loader, &diagnostics);
			}
			options.selected("execution", None);
			unplaced("error", &format!("{}: {:?}", error.operation, error.kind));
			return Some(1);
		}
	};
	let Some(entry) = mode.function(&program) else {
		options.selected("execution", None);
		let hash = rune::Hash::type_hash(["main"]);
		let message = if matches!(mode, FileEntry::Constructor) {
			format!("Missing function with hash `{hash}`")
		} else {
			format!("Missing entry `main` with hash `{hash}`")
		};
		unlocated("runtime error", &message);
		return Some(1);
	};
	let setup = || -> Result<Executor, String> {
		let mut executor = Executor::new().map_err(|e| format!("{}: {:?}", e.operation, e.kind))?;
		let runtime = context.execution_runtime().map_err(|e| e.to_string())?;
		executor
			.set_host_runtime(Some(runtime))
			.map_err(|e| format!("{}: {:?}", e.operation, e.kind))?;
		executor.set_format_limits(FormatLimits::permissive());
		executor.set_native_enabled(options.native);
		Ok(executor)
	};
	let mut executor = match setup() {
		Ok(executor) => executor,
		Err(error) => {
			unplaced("error", &error);
			return Some(1);
		}
	};
	let argv = match argv(store, arguments) {
		Ok(root) => root,
		Err(error) => {
			unplaced("error", &error);
			return Some(1);
		}
	};
	let code = invoke(
		&mut executor,
		&program,
		store,
		entry,
		mode,
		&argv,
		debug_source,
		budget,
		options,
		lifecycle,
	);
	if let Err(error) = store.root_release(argv) {
		unplaced("error", &format!("{:?}", error));
		return Some(1);
	}
	code
}

fn argv(store: &mut Store, arguments: &Value) -> Result<Root, String> {
	let strings = rune::from_value::<Vec<String>>(arguments.clone()).map_err(|e| e.to_string())?;
	let mut roots = Vec::with_capacity(strings.len());
	for string in strings {
		roots.push(
			store
				.root_string(&string)
				.map_err(|e| format!("{}: {:?}", e.operation, e.kind))?,
		);
	}
	let root = store
		.root_list(Type::Vec, &roots.iter().collect::<Vec<_>>())
		.map_err(|e| format!("{}: {:?}", e.operation, e.kind))?;
	for child in roots {
		store.root_release(child).map_err(|e| format!("{e:?}"))?;
	}
	Ok(root)
}

#[allow(clippy::too_many_arguments)]
// Keep Rune's typed failure intact without boxing the invocation result.
#[allow(clippy::result_large_err)]
fn invoke(
	executor: &mut Executor,
	program: &Program,
	store: &mut Store,
	entry: u32,
	mode: FileEntry,
	argv: &Root,
	debug_source: bool,
	budget: usize,
	options: crate::engine::Options,
	lifecycle: &crate::lifecycle::Lifecycle,
) -> Option<i32> {
	let args = [argv];
	use rune::execution::execute::{PreparedFileResult, PreparedInvocation};
	enum Prepared<'a> {
		Ordinary(PreparedInvocation<'a>),
		Bytes(PreparedFileResult<'a>),
	}
	enum Output<'a> {
		Root(Held<'a>),
		Sealed(rune::execution::execute::FileObservation<'a>),
	}
	let preparation = if program.needs_file_observer() {
		executor
			.prepare_file_result(program, store, entry, &args)
			.map(Prepared::Bytes)
	} else {
		executor
			.prepare(program, store, entry, &args)
			.map(Prepared::Ordinary)
	};
	let prepared = match preparation {
		Ok(prepared) => prepared,
		Err(PrepareError::Refused(refusal)) => {
			return refusal::preparation(options, refusal, program.sources());
		}
		Err(PrepareError::Invalid(error)) => {
			options.selected("execution", None);
			located_error(
				"runtime error",
				program,
				error.location,
				&error.message(program).to_string(),
			);
			return Some(1);
		}
	};
	options.selected("execution", None);
	if debug_source {
		for source in program.sources() {
			debug_source_text(&source.name, &source.text);
		}
	}
	let mut driver = match crate::execute::Runtime::new() {
		Ok(driver) => driver,
		Err(error) => {
			unplaced("error", &format!("cannot start the runtime: {error}"));
			return Some(1);
		}
	};
	if let Err(error) = lifecycle.begin() {
		unplaced("error", &error);
		return Some(1);
	}
	let outcome = match prepared {
		Prepared::Bytes(file) => Ok(Some(
			driver.run_sync(|| file.run(budget)).map(Output::Sealed),
		)),
		Prepared::Ordinary(prepared) => if mode.is_async() {
			awaiting::run(&mut driver, prepared, budget)
		} else {
			Ok(Some(driver.run_sync(|| prepared.invoke(budget))))
		}
		.map(|result| {
			result.map(|run| {
				run.map(|root| {
					Output::Root(Held {
						store,
						root: Some(root),
					})
				})
			})
		}),
	};
	if let Err(error) = lifecycle.finish(!matches!(outcome, Ok(Some(Ok(_))))) {
		unplaced("error", &error);
		return Some(1);
	}
	drop(driver);
	let result = match outcome {
		Ok(Some(Ok(result))) => result,
		Ok(Some(Err(error))) => {
			report_failure(&error, program, budget);
			return Some(1);
		}
		Ok(None) => {
			eprintln!("interrupted");
			return Some(130);
		}
		Err(error) => {
			unplaced("error", &error);
			return Some(1);
		}
	};
	let mut fields = Fields::default();
	for source in program.sources() {
		crate::declared::into_fields(&source.text, &mut fields);
	}
	let display = match result {
		Output::Sealed(file) => file
			.observe(|view| materialize(view, &fields, options.debug))
			.map_err(|e| e.operation.to_string())
			.and_then(core::convert::identity),
		Output::Root(mut held) => {
			let display = held
				.store
				.root_view(
					held.root.as_ref().unwrap(),
					ViewLimits {
						nodes: usize::MAX,
						depth: usize::MAX,
					},
				)
				.map_err(|e| format!("{}: {:?}", e.operation, e.kind))
				.and_then(|view| materialize(view, &fields, options.debug));
			if let Err(error) = held.store.root_release(held.root.take().unwrap()) {
				unplaced("error", &format!("{error:?}"));
				return Some(1);
			}
			display
		}
	};
	Some(match display {
		Ok(display) => display.emit(),
		Err(reason) => {
			unplaced("error", &cannot_show(&reason));
			1
		}
	})
}

// A failed lifecycle finish or an unwind still owns the ordinary result.
struct Held<'a> {
	store: &'a mut Store,
	root: Option<Root>,
}

impl Drop for Held<'_> {
	fn drop(&mut self) {
		if let Some(root) = self.root.take() {
			let _ = self.store.root_release(root);
		}
	}
}

fn located_error(kind: &str, program: &Program, location: Option<Location>, message: &str) {
	match location.and_then(|location| {
		program
			.sources()
			.iter()
			.find(|s| s.id == location.source)
			.map(|s| (s, location.start as usize))
	}) {
		Some((source, offset)) => located(kind, &source.name, &source.text, offset, message),
		None => unlocated(kind, message),
	}
}

fn report_failure(error: &Failure, program: &Program, budget: usize) {
	if error.error.kind == ErrorKind::FuelExhausted {
		unplaced("halted", &crate::runner::budget_message(budget));
		return;
	}
	let message = crate::method::named_execution(error, program)
		.unwrap_or_else(|| error.message(program).to_string());
	located_error("runtime error", program, error.error.location, &message);
	if error.remaining_work == Some(0) {
		unplaced(
			"halted",
			&format!(
				"the budget of {budget} work units was exhausted at that point; {} N raises it",
				budget_advice()
			),
		);
	}
}

enum Display {
	Unit(bool),
	Text(String),
	ScriptError(String),
}

impl Display {
	fn emit(self) -> i32 {
		match self {
			Self::Unit(debug) => {
				if debug {
					eprintln!("rnx: result=Unit");
				}
			}
			Self::Text(text) => println!("{text}"),
			Self::ScriptError(text) => {
				unplaced("error", &text);
				return 1;
			}
		}
		0
	}
}

fn show_view(
	view: rune::execution::heap::RootView<'_>,
	fields: &Fields,
	debug: bool,
) -> Result<i32, String> {
	materialize(view, fields, debug).map(Display::emit)
}

fn materialize(
	view: rune::execution::heap::RootView<'_>,
	fields: &Fields,
	debug: bool,
) -> Result<Display, String> {
	let node = view
		.root()
		.map_err(|e| format!("{}: {:?}", e.operation, e.kind))?;
	let kind = node
		.kind()
		.map_err(|e| format!("{}: {:?}", e.operation, e.kind))?;
	let returned = if let ViewKind::Result { ok } = kind {
		let child = node
			.child(0)
			.map_err(|e| format!("{}: {:?}", e.operation, e.kind))?;
		if !ok {
			return Ok(Display::ScriptError(crate::format::execution::error_text(
				child,
				Some(fields),
			)?));
		}
		child
	} else {
		node
	};
	if returned
		.kind()
		.map_err(|e| format!("{}: {:?}", e.operation, e.kind))?
		== ViewKind::Scalar(Scalar::Unit)
	{
		// Only an actual top-level unit gets the debug line.
		return Ok(Display::Unit(
			debug && kind == ViewKind::Scalar(Scalar::Unit),
		));
	}
	let text = crate::format::execution::render(
		returned,
		Some(fields),
		&crate::format::Limits::complete(),
		presentation::stdout(),
	)?;
	Ok(Display::Text(text))
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::sync::{
		Arc as StdArc,
		atomic::{AtomicUsize, Ordering},
	};
	static NEXT: AtomicUsize = AtomicUsize::new(0);
	fn run_text(context: &Context, text: &str, options: crate::engine::Options) -> i32 {
		run_text_with_budget(context, text, options, 100_000)
	}
	fn run_text_with_budget(
		context: &Context,
		text: &str,
		options: crate::engine::Options,
		budget: usize,
	) -> i32 {
		run_files(context, text, None, options, budget)
	}
	fn run_files(
		context: &Context,
		text: &str,
		module: Option<&str>,
		options: crate::engine::Options,
		budget: usize,
	) -> i32 {
		let root = std::env::temp_dir().join(format!(
			"rnx-routing-effects-{}-{}",
			std::process::id(),
			NEXT.fetch_add(1, Ordering::Relaxed)
		));
		std::fs::create_dir(&root).unwrap();
		let path = root.join("main.rn");
		std::fs::write(&path, text).unwrap();
		if let Some(module) = module {
			std::fs::write(root.join("helper.rn"), module).unwrap();
		}
		let lifecycle = crate::lifecycle::Lifecycle::new(false).unwrap();
		let code = super::super::run_loaded::<false>(
			crate::runner::FileContext {
				context,
				lifecycle: &lifecycle,
				modules: None,
			},
			path.to_str().unwrap(),
			rune::to_value(Vec::<String>::new()).unwrap(),
			false,
			budget,
			options,
			Loader::new(),
		);
		lifecycle.close().unwrap();
		std::fs::remove_dir_all(root).unwrap();
		code
	}
	#[test]
	fn refusal_and_terminal_errors_never_repeat_host_or_macro_effects() {
		let mut context = Context::with_default_modules().unwrap();
		let typed = StdArc::new(AtomicUsize::new(0));
		let undeclared = StdArc::new(AtomicUsize::new(0));
		let macros = StdArc::new(AtomicUsize::new(0));
		let mut module = rune::Module::with_crate("probe").unwrap();
		let count = typed.clone();
		module
			.host_function("touch", move || {
				count.fetch_add(1, Ordering::SeqCst);
			})
			.unwrap();
		let count = undeclared.clone();
		module
			.function("legacy", move || {
				count.fetch_add(1, Ordering::SeqCst);
				42i64
			})
			.build()
			.unwrap();
		let count = macros.clone();
		module
			.macro_(
				"once",
				move |_: &mut rune::macros::MacroContext<'_, '_, '_>,
				      input: &rune::macros::TokenStream| {
					count.fetch_add(1, Ordering::SeqCst);
					Ok(input.try_clone()?)
				},
			)
			.unwrap();
		context.install(module).unwrap();
		for native in [false, true] {
			let options = crate::engine::Options {
				native,
				..Default::default()
			};
			for (body, exit, legacy, macro_count) in [
				("probe::touch();42", 0, 0, 0),
				("probe::touch();panic!(\"terminal\")", 1, 0, 0),
				("probe::touch();probe::legacy()", 0, 1, 0),
				("probe::touch();probe::once!(42)", 0, 0, 1),
			] {
				typed.store(0, Ordering::SeqCst);
				undeclared.store(0, Ordering::SeqCst);
				macros.store(0, Ordering::SeqCst);
				assert_eq!(
					run_text(&context, &format!("pub fn main(args){{{body}}}"), options),
					exit
				);
				assert_eq!(typed.load(Ordering::SeqCst), 1, "{body}");
				assert_eq!(undeclared.load(Ordering::SeqCst), legacy, "{body}");
				assert_eq!(macros.load(Ordering::SeqCst), macro_count, "{body}");
			}
			for helper in [
				r#"pub fn work() { probe::touch(); let value = probe::once!(42); let bytes = b"x"; value }"#,
				r#"pub fn work() { probe::touch(); let value = probe::once!(42); let _ = b"x"; value }"#,
			] {
				typed.store(0, Ordering::SeqCst);
				macros.store(0, Ordering::SeqCst);
				assert_eq!(
					run_files(
						&context,
						"mod helper; pub fn main(args) { helper::work() }",
						Some(helper),
						options,
						100_000,
					),
					0
				);
				assert_eq!(typed.load(Ordering::SeqCst), 1);
				assert_eq!(macros.load(Ordering::SeqCst), 1);
			}
		}
	}

	#[test]
	fn routing_budget_preserves_two_way_ordered_mutable_host_effect_prefixes() {
		let mut context = Context::with_default_modules().unwrap();
		let effects = StdArc::new(std::sync::Mutex::new(Vec::<i64>::new()));
		let log = effects.clone();
		let mut module = rune::Module::with_crate("probe").unwrap();
		module
			.host_function("log", move |value: i64| {
				log.lock().unwrap().push(value);
			})
			.unwrap();
		context.install(module).unwrap();
		for body in [
			"let i=0;loop{probe::log(i);i+=1;}",
			"for i in 0..20{probe::log(i);}42",
			"for i in 0..20{probe::log(i);}panic!(\"terminal\")",
		] {
			let source = format!("pub fn main(args){{{body}}}");
			for native in [false, true] {
				for work in [12, 80, 200] {
					let mut observations = Vec::new();
					for (choice, budget) in [
						(crate::engine::EngineChoice::Legacy, work),
						(crate::engine::EngineChoice::Auto, work),
						(crate::engine::EngineChoice::Legacy, work * 64),
					] {
						effects.lock().unwrap().clear();
						let code = run_text_with_budget(
							&context,
							&source,
							crate::engine::Options {
								choice,
								native,
								debug: false,
							},
							budget,
						);
						observations.push((code, effects.lock().unwrap().clone()));
					}
					let [old, new, larger]: [_; 3] = observations.try_into().unwrap();
					assert!(
						new.1.starts_with(&old.1),
						"new execution made less progress: {body}, {work}, native={native}"
					);
					assert!(
						larger.1.starts_with(&new.1),
						"new effects exceed live larger legacy: {body}, {work}, native={native}"
					);
					if old.0 == 0 {
						assert_eq!(new, old, "new stopped after legacy completed");
					}
				}
			}
		}
	}
}
