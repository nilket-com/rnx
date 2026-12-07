//! Assemble the rnx executable with trusted native Rune extensions.
//!
//! Call [`main_with`] once from your executable's `main`. Use [`rune`] for
//! adapter types so they share rnx's pinned Rune version. All normal CLI,
//! REPL and worker behavior is retained; only serving contexts load extensions.
//! With the default `count-allocations` feature this library supplies the
//! process's global allocator. The executable must not supply a second one.
#[cfg(test)]
#[path = "verification/clock.rs"]
mod clock_properties;
#[cfg(all(test, feature = "cross-verification"))]
mod verification;

#[cfg(all(test, feature = "cross-verification"))]
fn main() {
	if let Err(error) = verification::main() {
		eprintln!("cross verification: {error}");
		std::process::exit(1);
	}
}

pub use rune;
pub mod column;
mod dep_startup;
mod dep_transition;
#[cfg(unix)]
mod dep_wire;
mod extensions;
mod lifecycle;
pub mod present;
#[cfg(test)]
mod routing_inventory;
pub use extensions::Extensions;
pub use lifecycle::Scope;
pub use present::{Output, Presenters};

use rune::runtime::Value;
use rune::{Context, Source, Sources, Vm};
use std::sync::Arc;
mod complete;
mod config;
mod declared;
#[cfg(all(windows, feature = "test-support"))]
mod delivery_control;
mod engine;
mod env;
mod execute;
mod format;
mod fs;
mod fs_platform;
mod host;
mod host_input;
mod http;
#[cfg(feature = "http-server")]
mod http_server;
mod inspect;
pub mod interchange;
mod source_fmt;
/// Record 0129: the allocator's peak of tracked live bytes, and its reset to
/// the current figure; record 0131 adds the live figure itself (`None`
/// without `count-allocations`). Only with `allocation-peak`.
#[cfg(feature = "allocation-peak")]
pub mod allocation {
	pub use crate::memory::{live, peak, reset_peak};
}
mod io;
mod json;
mod kernel_name;
mod memory;
mod method;
mod path;
mod platform;
mod presentation;
mod process;
// Record 0025's gate 5 mechanism control. Only where the mechanism it
// gates exists, and only under `test-support`: an ordinary build has no
// such module and no such command.
#[cfg(feature = "engine-image")]
#[doc(hidden)]
pub mod image_file;
#[cfg(all(
	target_arch = "x86_64",
	target_os = "linux",
	target_env = "gnu",
	feature = "project-file-bundle"
))]
#[doc(hidden)]
pub mod installed_file;
#[cfg(all(windows, feature = "test-support"))]
mod pipe_control;
mod program;
#[cfg(all(target_os = "linux", feature = "project-handoff"))]
mod project_handoff;
mod repl;
#[cfg(feature = "test-support")]
mod rnx_test;
mod runner;
#[cfg(feature = "server-runtime")]
pub mod server;
mod session;
mod terminal;
mod text;
mod time;
mod web;
mod worker;
mod worker_transport;

// Installed for the whole process: the ceiling is enforced against what this
// counts. A build without the feature enforces no ceiling and says so.
#[cfg(feature = "count-allocations")]
#[global_allocator]
static ALLOCATOR: memory::Counting = memory::Counting;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Register the core host APIs and preserve interrupt setup for every caller.
/// The pure config evaluator deliberately does not call this function.
fn install_core(context: &mut Context) -> Result<Vec<host::HostFunction>> {
	install_core_with_dense(context, true)
}

fn install_core_with_dense(
	context: &mut Context,
	stock_dense: bool,
) -> Result<Vec<host::HostFunction>> {
	platform::watch_for_interrupt();
	let mut functions = json::install(context)?;
	functions.extend(io::install(context)?);
	// record 0129: the neutral block adapters exchange numbers through
	if stock_dense {
		functions.extend(interchange::install(context)?);
	}
	functions.extend(process::install(context)?);
	functions.extend(web::install(context)?);
	#[cfg(feature = "test-support")]
	functions.extend(rnx_test::install(context)?);
	Ok(functions)
}

fn compile(context: &Context, source: &str) -> Result<rune::Unit> {
	let mut sources = Sources::new();
	sources.insert(Source::memory(source)?)?;
	let mut diagnostics = rune::Diagnostics::new();
	let result = rune::prepare(&mut sources)
		.with_context(context)
		.with_diagnostics(&mut diagnostics)
		.build();
	match result {
		Ok(unit) => Ok(unit),
		Err(error) => Err(format!("{error}: {diagnostics:?}\nGenerated source:\n{source}").into()),
	}
}

fn call(context: &Context, source: &str, state: Value) -> Result<Value> {
	let unit = compile(context, source)?;
	let mut vm = Vm::new(
		rune::sync::Arc::try_new(context.runtime()?)?,
		rune::sync::Arc::try_new(unit)?,
	);
	rune::runtime::budget::with(2_000_000, || vm.call(["main"], (state,)))
		.call()
		.map_err(|e| e.to_string().into())
}

/// This build. `0.0.0` means no release has happened, which is record 0026's
/// decision rather than an unset field.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The Rune this build is compiled against: the fork's crate version and the
/// Git revision the manifest pins. Written here rather than read from the
/// crate, which exposes no such constant, so a gate reads the manifest's `rev`
/// and the lockfile's version and refuses to let them drift apart.
const RUNE_VERSION: &str = env!("RNX_ENGINE_IDENTITY");

/// What rnx does, for someone who asked or who mistyped.
const USAGE: &str = "\
rnx — a Rune scripting environment

  rnx                       a session, the same as `rnx repl`
  rnx repl                  a session: line editing, history, `:help`
  rnx run [flags] FILE ...  run a file's `main`; arguments after FILE are its
  rnx serve [flags] FILE    serve a Rune HTTP/1 handler; `rnx serve --help`
  rnx fmt [flags] FILE...   format Rune source with tabs; `rnx fmt --help`
  rnx eval SOURCE           evaluate one expression and exit
  rnx selfcheck             assert this build's own invariants and report
  rnx version               this build, and the Rune it is pinned to
  rnx help                  this

Flags for `repl`: --engine=auto|legacy|execution (default: legacy; execution is synchronous and sticky).\nFlags for `eval`, before SOURCE: --budget N, --engine=legacy, --native=on|off, --debug-engine (fresh eval uses interpreted slices).\nFlags for `run`, before the file: --budget N (work units), --debug-source, --engine=legacy, --native=on|off (default: on), --debug-engine (requested policy).";

/// Run rnx's normal CLI with the supplied trusted native extensions.
///
/// Version, help, selfcheck and the pure settings evaluator do not invoke
/// builders. Serving contexts invoke each builder once and retain modules
/// across session resets. As with the stock executable, some dispatch paths
/// exit the process; ordinary returns preserve Rust's `Termination` behavior.
pub fn main_with(extensions: Extensions) -> std::result::Result<(), Box<dyn std::error::Error>> {
	run_cli(extensions, None)
}

/// Stock binary only: replace this process for automatically selected files.
#[doc(hidden)]
pub fn main_with_installed_files(launch: fn(bool) -> std::io::Result<()>) -> Result<()> {
	run_cli(Extensions::none(), Some(launch))
}

/// Entry used by generated Linux applications that embed a project file bundle.
#[cfg(all(target_os = "linux", feature = "project-handoff"))]
#[doc(hidden)]
pub fn main_with_project_files(
	extensions: Extensions,
	launch: fn(bool) -> std::io::Result<()>,
) -> Result<()> {
	if project_handoff::resume_requested(launch)? {
		return main_inner::<false>(extensions, false, None, true);
	}
	run_cli(extensions, Some(launch))
}

/// Fixed file entry for the test-owned legacy oracle.
#[cfg(feature = "legacy-file-oracle")]
#[doc(hidden)]
pub fn main_with_legacy_file_oracle(extensions: Extensions) -> Result<()> {
	main_inner::<true>(extensions, false, None, false)
}

fn run_cli(extensions: Extensions, launch: Option<fn(bool) -> std::io::Result<()>>) -> Result<()> {
	if let Some(status) = source_fmt::dispatch() {
		std::process::exit(status);
	}
	let probe = dep_startup::Probe::take()?;
	let result = main_inner::<false>(extensions, probe.is_some(), launch, false);
	if let Some(probe) = probe {
		probe.finish(result)
	} else {
		dep_transition::finish(result)
	}
}
fn main_inner<const FILE_ORACLE: bool>(
	extensions: Extensions,
	startup: bool,
	launch: Option<fn(bool) -> std::io::Result<()>>,
	file_only: bool,
) -> Result<()> {
	#[cfg(feature = "test-support")]
	let _config_reads = config::ReadReport;
	let mut args = match env::command_line(std::env::args_os().skip(usize::from(file_only))) {
		Ok(args) => args,
		Err(message) => {
			eprintln!("{}", format::terminal_safe(&message));
			terminal::exit(2);
		}
	};
	let mut mode = None;
	let mut splash = true;
	loop {
		if args.first().is_some_and(|s| s == "--no-splash") {
			splash = false;
		} else if let Some(flag) = args.first().and_then(|a| a.strip_prefix("--color=")) {
			mode = Some(match flag {
				"auto" => presentation::Mode::Auto,
				"always" => presentation::Mode::Always,
				"never" => presentation::Mode::Never,
				_ => {
					eprintln!(
						"rnx: --color takes auto, always, or never, not `{}`",
						format::terminal_safe(flag)
					);
					terminal::exit(2);
				}
			});
		} else {
			break;
		}
		args.remove(0);
	}

	let file = args.first().is_some_and(|arg| arg == "run");
	if (file_only || FILE_ORACLE) && !file {
		return Err("installed file entry requires run".into());
	}

	if startup
		&& !(args.is_empty()
			|| (args.first().is_some_and(|s| s == "repl")
				&& args.len() <= 2
				&& args.get(1).is_none_or(|s| {
					matches!(
						s.as_str(),
						"--engine=auto" | "--engine=legacy" | "--engine=execution"
					)
				}))) {
		return Err("startup probe requires session mode".into());
	}
	// Answered before a context exists, because neither needs one and the
	// context is three quarters of what a trivial command costs: record 0030
	// measured 4.2 ms for `version` against 0.56 ms for a binary that exits
	// at once, and all of the difference was `with_default_modules`. Commands
	// requiring no execution Context belong before setup; source formatting
	// dispatches even earlier so its worker never builds a runtime or Context.

	#[cfg(feature = "project-sources")]
	if args.first().is_some_and(|s| s == "project-source-version") {
		if args.len() != 1 {
			return Err("project-source-version takes no arguments".into());
		}
		println!("{{\"format\":1}}");
		return Ok(());
	}
	if args
		.first()
		.is_some_and(|s| s == "version" || s == "--version" || s == "-V")
	{
		// Both halves, because either alone leaves a question open: which rnx
		// this is, and which Rune it embeds. Record 0001 pins an exact Rune and
		// asks each release to say which one (since record 0185 a fork
		// revision); this is where a person or a script reads it without
		// unpacking the binary.
		println!("rnx {VERSION}");
		println!("rune {RUNE_VERSION}");
		return Ok(());
	}
	if args
		.first()
		.is_some_and(|s| s == "help" || s == "--help" || s == "-h")
	{
		// An explicit question deserves an answer rather than an error.
		presentation::initialize(mode.unwrap_or(presentation::Mode::Auto));
		println!("{}", presentation::help(USAGE));
		return Ok(());
	}
	if args.first().is_some_and(|s| s == "serve") {
		#[cfg(feature = "http-server")]
		return http_server::main(&args[1..], extensions);
		#[cfg(not(feature = "http-server"))]
		return Err("serve requires this build's http-server feature".into());
	}
	// Take and seal inherited endpoints before constructing a session/context.
	let worker_transport = if args.first().is_some_and(|s| s == "worker") {
		mode = Some(presentation::Mode::Never);
		match worker::Transport::from_args(&args) {
			Ok(t) => Some(t),
			Err((code, message)) => {
				eprintln!("{message}");
				std::process::exit(code);
			}
		}
	} else {
		None
	};

	if file && let Some(launch) = launch {
		let request = FileOptions::parse::<FILE_ORACLE>(&args[1..])?;
		launch(request.engine.choice == engine::EngineChoice::Legacy)?;
	}
	let settings = if args.is_empty() || args.first().is_some_and(|s| s == "repl") {
		config::load()
	} else {
		config::Settings::default()
	};
	presentation::set_palette(settings.palette);
	presentation::initialize(mode.or(settings.mode).unwrap_or(presentation::Mode::Auto));
	splash = splash && settings.splash.unwrap_or(true);
	// HTTP uses the same lifecycle as extensions, even in the stock executable.
	// Keep activation after version/help and pure settings evaluation.
	let lifecycle = lifecycle::Lifecycle::new(true)?;
	let result = serve::<FILE_ORACLE>(
		args,
		extensions,
		worker_transport,
		splash,
		&lifecycle,
		startup,
	);
	lifecycle.close()?;
	result
}
struct FileOptions<'a> {
	path: &'a str,
	arguments: &'a [String],
	debug_source: bool,
	engine: engine::Options,
	budget: usize,
	#[cfg(feature = "project-sources")]
	source_map: Option<&'a str>,
}
impl<'a> FileOptions<'a> {
	fn parse<const FILE_ORACLE: bool>(arguments: &'a [String]) -> Result<Self> {
		let mut rest = arguments;
		let mut debug_source = false;
		let mut engine = engine::Options::default();
		if FILE_ORACLE {
			engine.choice = engine::EngineChoice::Legacy;
		}
		#[cfg(feature = "project-sources")]
		let mut source_map = None;
		let mut budget = runner::BUDGET;
		loop {
			if let Some(option) = rest.first().and_then(|arg| arg.strip_prefix("--engine=")) {
				if FILE_ORACLE {
					return Err("the legacy file oracle takes no engine flag".into());
				}
				engine.choice = match option {
					"execution" => {
						return Err("--engine=execution is available only with rnx repl".into());
					}
					"legacy" => engine::EngineChoice::Legacy,
					_ => return Err("--engine takes only `legacy`".into()),
				};
				rest = &rest[1..];
				continue;
			}
			if let Some(option) = rest.first().and_then(|arg| arg.strip_prefix("--native=")) {
				engine.native = match option {
					"on" => true,
					"off" => false,
					_ => return Err("--native takes `on` or `off`".into()),
				};
				rest = &rest[1..];
				continue;
			}
			if rest.first().is_some_and(|arg| arg == "--debug-engine") {
				engine.debug = true;
				rest = &rest[1..];
				continue;
			}
			#[cfg(feature = "project-sources")]
			if rest.first().is_some_and(|a| a == "--source-map") {
				if source_map.is_some() {
					return Err("run accepts only one --source-map".into());
				}
				source_map = Some(rest.get(1).ok_or("--source-map needs a file")?.as_str());
				rest = &rest[2..];
				continue;
			}
			if rest.first().is_some_and(|a| a == runner::DEBUG_SOURCE) {
				debug_source = true;
				rest = &rest[1..];
				continue;
			}
			if rest.first().is_some_and(|a| a == runner::BUDGET_HINT) {
				match rest.get(1).map(String::as_str) {
					Some("project") => runner::launched_by_project(),
					_ => return Err(format!("{} takes only `project`", runner::BUDGET_HINT).into()),
				}
				rest = &rest[2..];
				continue;
			}
			if rest.first().is_some_and(|a| a == runner::BUDGET_FLAG) {
				// Refused here, before the file is read or compiled, so a bad
				// value cannot be mistaken for something the script did.
				let value = rest.get(1).ok_or_else(|| {
					format!("{} needs a count of work units", runner::BUDGET_FLAG)
				})?;
				// A number too large for `usize` fails to parse, and
				// `usize::MAX` is outside the range on purpose: it is Rune's
				// sentinel for no budget at all, so accepting it would remove
				// the bound rather than raise it.
				budget = value
					.parse::<usize>()
					.ok()
					.filter(|n| (1..=runner::LARGEST_BUDGET).contains(n))
					.ok_or_else(|| {
						format!(
							"{} takes a whole number of work units from 1 to {}, not `{value}`",
							runner::BUDGET_FLAG,
							runner::LARGEST_BUDGET
						)
					})?;
				rest = &rest[2..];
				continue;
			}
			break;
		}
		let path = rest.first().ok_or("run needs a file")?;
		Ok(Self {
			path,
			arguments: &rest[1..],
			debug_source,
			engine,
			budget,
			#[cfg(feature = "project-sources")]
			source_map,
		})
	}
}
fn file_arguments(context: &mut Context, args: Vec<String>) -> Result<Value> {
	let snapshot: Arc<[String]> = args.into();
	let arguments = rune::to_value(snapshot.to_vec())?;
	env::install(context, snapshot)?;
	Ok(arguments)
}

fn serving_context(
	lifecycle: &lifecycle::Lifecycle,
	stock_dense: bool,
) -> Result<(Context, Vec<host::HostFunction>, http::State)> {
	let mut context = Context::with_default_modules()?;
	let mut host_functions = install_core_with_dense(&mut context, stock_dense)?;
	host_functions.extend(fs::install(&mut context)?);
	host_functions.extend(path::install(&mut context)?);
	host_functions.extend(time::install(&mut context)?);
	host_functions.extend(text::install(&mut context)?);
	let http = http::State::default();
	host_functions.extend(http::install(&mut context, &http, lifecycle.scope("http"))?);
	Ok((context, host_functions, http))
}

fn serve<const FILE_ORACLE: bool>(
	args: Vec<String>,
	extensions: Extensions,
	worker_transport: Option<worker::Transport>,
	splash: bool,
	lifecycle: &lifecycle::Lifecycle,
	startup: bool,
) -> Result<()> {
	if args.is_empty() || args.first().is_some_and(|a| a == "repl") {
		dep_transition::installed(extensions.names());
	}
	let mut extensions = Some(extensions);
	#[cfg(feature = "test-support")]
	source_fmt::CONTEXTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
	#[cfg(not(all(
		target_os = "linux",
		feature = "project-handoff",
		feature = "engine-image"
	)))]
	let stock_dense = true;
	#[cfg(all(
		target_os = "linux",
		feature = "project-handoff",
		feature = "engine-image"
	))]
	let stock_dense = !image_file::has_pair();
	let (mut context, mut host_functions, http) = serving_context(lifecycle, stock_dense)?;
	// File arguments are selected below, after the existing run flags. All
	// other entry points have an empty script-argument snapshot.
	if !args.first().is_some_and(|arg| arg == "run") {
		host_functions.extend(env::install(&mut context, Arc::from([]))?);
	}
	let serves_without_run = args.is_empty()
		|| args
			.first()
			.is_some_and(|arg| matches!(arg.as_str(), "repl" | "eval" | "worker"));
	let mut presenters = present::Presenters::default();
	if serves_without_run {
		let installed = install_extensions(extensions.take().unwrap(), &mut context, lifecycle);
		host_functions.extend(installed.functions);
		presenters = installed.presenters;
		#[cfg(feature = "test-support")]
		rnx_test::present(&mut presenters)?;
	}
	if startup {
		crate::memory::record_baseline();
		if args.get(1).is_some_and(|a| a == "--engine=execution") {
			let mut session =
				session::domain_session::DomainSession::new(context, session::DEFAULT_CEILING)?
					.with_http(http)
					.with_lifecycle(lifecycle.clone())
					.with_presenters(presenters);
			let result = session.eval_rendered("40+2", &format::Limits::default());
			let closed = session.close();
			if result? != Some("42".into()) {
				return Err("execution startup result mismatch".into());
			}
			closed?;
		} else {
			engine::startup(&context, lifecycle)?;
		}
		return Ok(());
	}
	if let Some(transport) = worker_transport {
		// Fatal transport errors are not script stderr or a successful cell.
		if worker::run(transport, context, http, lifecycle.clone(), presenters).is_err() {
			terminal::exit(1);
		}
		return Ok(());
	}

	// Answered before anything else, because it is not a Rune command at
	// all: it drives a pipe of its own and reports what a stop did to a
	// write blocked in the kernel.
	#[cfg(all(windows, feature = "test-support"))]
	if args.first().is_some_and(|s| s == pipe_control::COMMAND) {
		return pipe_control::run(args.get(1).map(String::as_str));
	}
	if args.first().is_some_and(|s| s == "eval") {
		let mut at = 1;
		let mut eval_options = engine::Options::default();
		let mut eval_budget = None;
		while let Some(arg) = args.get(at) {
			match arg.as_str() {
				"--debug-engine" => eval_options.debug = true,
				"--engine=execution" => {
					return Err("--engine=execution is available only with rnx repl".into());
				}
				"--engine=legacy" => eval_options.choice = engine::EngineChoice::Legacy,
				"--native=on" => eval_options.native = true,
				"--native=off" => eval_options.native = false,
				"--budget" => {
					at += 1;
					eval_budget = Some(
						args.get(at)
							.ok_or("--budget needs a number")?
							.parse::<usize>()?,
					);
				}
				_ => break,
			}
			at += 1;
		}
		let source = args.get(at).ok_or("eval needs source")?.clone();
		host::running_a_script();
		let mut session = session::Session::new(context)?
			.with_http(http.clone())
			.with_lifecycle(lifecycle.clone());
		if let Some(budget) = eval_budget {
			session.set_budget(budget);
		}
		match session.eval_one_shot(&source, eval_options) {
			Ok(session::EvalValue::Fresh(value)) => {
				if let Err(message) = value.show(&session.fields()) {
					eprintln!("{}", presentation::error(&format!("error: {message}")));
					terminal::exit(1);
				}
			}
			// What a returned value means is decided in one place, so `eval`
			// and `run` cannot disagree about what a failure is. The renderer
			// stays each entry point's own; record 0018 decision 4 says why.
			Ok(session::EvalValue::Legacy(value)) => match runner::returned(&value) {
				Ok(value) => {
					if !runner::is_unit(&value) {
						// A shell entry point renders the whole value or reports
						// why it could not, in the same words `run` uses.
						match format::render_complete_styled(
							&value,
							Some(&session.fields()),
							presentation::stdout(),
						) {
							Ok(text) => println!("{text}"),
							Err(reason) => {
								eprintln!(
									"{}",
									presentation::error(&format!(
										"error: {}",
										runner::cannot_show(&reason)
									))
								);
								terminal::exit(1);
							}
						}
					}
				}
				Err(error) => {
					// The same reporter `run` uses. Bare means without quotes and
					// without a wrapper; it does not mean unescaped, and it does
					// not mean unbounded.
					runner::report_error(&error, Some(&session.fields()));
					terminal::exit(1);
				}
			},
			Err(failure) => {
				eprintln!("{}", failure.presented());
				// 130 is what a shell reports for a process Ctrl-C ended, so a
				// script around rnx reads an interrupted eval the same way.
				terminal::exit(if matches!(failure, session::Failure::Interrupted) {
					130
				} else {
					1
				});
			}
		}
		return Ok(());
	}
	// A session is what someone typing `rnx` almost always wants, and it works
	// whether standard input is a terminal or a pipe.
	if args.is_empty() || args.first().is_some_and(|s| s == "repl") {
		let engine = match args.get(1).map(String::as_str) {
			None | Some("--engine=auto" | "--engine=legacy") => {
				session::interactive::EngineChoice::Legacy
			}
			Some("--engine=execution") => session::interactive::EngineChoice::Execution,
			Some(other) => return Err(format!("unsupported REPL option: {other}").into()),
		};
		if args.len() > 2 {
			return Err("unexpected additional REPL arguments".into());
		}

		return repl::run(
			context,
			host_functions,
			http,
			splash,
			lifecycle.clone(),
			presenters,
			engine,
		);
	}
	if args.first().is_some_and(|s| s == "run") {
		// Flags are read only before the script path. Everything after the
		// path is the script's, verbatim, so an argument that happens to read
		// like a flag reaches the script instead of changing rnx's behavior.
		let FileOptions {
			path,
			arguments,
			debug_source,
			engine,
			budget,
			#[cfg(feature = "project-sources")]
			source_map,
		} = FileOptions::parse::<FILE_ORACLE>(&args[1..])?;
		#[cfg(all(target_os = "linux", feature = "project-handoff"))]
		if let Some(resume) = project_handoff::take_resume() {
			if resume.budget != budget || resume.loader.texts[0].path != std::path::Path::new(path)
			{
				return Err("project handoff entry or budget mismatch".into());
			}
			let arguments = file_arguments(&mut context, arguments.to_vec())?;
			extensions
				.take()
				.unwrap()
				.install_file(&mut context, lifecycle)?;
			host::running_a_script();
			let code = runner::legacy_file(
				&context,
				lifecycle,
				arguments,
				debug_source,
				budget,
				resume.sources,
				resume.loader,
			);
			terminal::exit(code);
		}
		#[cfg(feature = "project-sources")]
		let loader = if let Some(map) = source_map {
			program::Loader::mapped(std::path::Path::new(map), std::path::Path::new(path))
				.map_err(|e| format::terminal_safe(&e))?
		} else {
			program::Loader::new()
		};
		let _title = terminal::Title::new(&format!("rnx {path}"));
		let arguments = file_arguments(&mut context, arguments.to_vec())?;
		#[cfg(not(all(
			target_os = "linux",
			feature = "project-handoff",
			feature = "engine-image"
		)))]
		let pair_modules: Option<rune::experimental_core::domain::file::FileModules> = None;
		#[cfg(all(
			target_os = "linux",
			feature = "project-handoff",
			feature = "engine-image"
		))]
		let pair_modules = image_file::install_pair(&mut context)?;
		let file_modules = if let Some(modules) = pair_modules {
			modules
		} else {
			match extensions
				.take()
				.unwrap()
				.install_file(&mut context, lifecycle)
			{
				Ok(modules) => modules,
				Err(message) => {
					eprintln!("error: {}", format::terminal_safe(&message));
					terminal::exit(1)
				}
			}
		};
		#[cfg(not(feature = "project-sources"))]
		let loader = program::Loader::new();
		let code = runner::run_loaded(
			runner::FileContext {
				context: &context,
				lifecycle,
				modules: Some(&file_modules),
			},
			path,
			arguments,
			debug_source,
			budget,
			engine,
			loader,
		);
		#[cfg(all(
			target_os = "linux",
			feature = "project-handoff",
			feature = "engine-image"
		))]
		image_file::check_provider()?;
		terminal::exit(code);
	}
	// Anything that is not a command says so. Falling through to the
	// self-check is how a typo used to print a page of diagnostics and exit 0.
	if args.first().is_none_or(|s| s != "selfcheck") {
		// Escaped, because it is text from outside: record 0019's rule is that
		// everything rnx prints on its own behalf goes through here, and a
		// mistyped command is no exception — `rnx $'bad\033[2J'` cleared the
		// terminal before this did.
		eprintln!(
			"rnx: `{}` is not a command\n\n{USAGE}",
			format::terminal_safe(&args[0])
		);
		terminal::exit(2);
	}
	// The self-check: it asserts what it prints, and calls the process and
	// session checks, so a broken invariant fails here rather than being
	// reported. Record 0024 gave it a name; before that it was what `rnx`
	// did when it was given nothing to do.
	let state = call(
		&context,
		r#"
        struct Boxed { value }
        fn helper() { 10 }
        pub fn main(_) {
            let shared = [1];
            let closure = || helper() + shared[0];
            #{shared, closure, instance: Boxed {value: 7}, function: helper}
        }
    "#,
		Value::empty(),
	)?;
	let result = call(
		&context,
		r#"
        struct Boxed { value }
        fn helper() { 20 }
        impl Boxed { fn read(self) { self.value } }
        pub fn main(state) {
            let c = state.closure; let f = state.function;
            (c(), f(), helper(), state.instance.value,
             state.instance is Boxed, state.instance.read())
        }
    "#,
		state.clone(),
	)?;
	assert_eq!(json::stringify(&result)?, "[11,10,20,7,true,7]");
	println!(
		"retained closure/function, new function, old struct field/type/method: {}",
		json::stringify(&result)?
	);
	assert!(compile(&context, "pub fn main(s) { let x = ; }").is_err());
	let result = call(
		&context,
		"pub fn main(s) { let c = s.closure; c() }",
		state.clone(),
	)?;
	assert_eq!(json::stringify(&result)?, "11");
	println!("after compile failure: {result:?}");
	let failure = call(
		&context,
		"pub fn main(s) { s.shared.push(2); panic!(\"after mutation\"); }",
		state.clone(),
	);
	println!("runtime failure: {}", failure.unwrap_err());
	println!(
		"shared object after failed input: {}",
		json::stringify(&call(
			&context,
			"pub fn main(s) { s.shared }",
			state.clone()
		)?)?
	);
	for (name, source) in [
		(
			"changed struct shape",
			"struct Boxed { other, value } pub fn main(s) { (s.instance is Boxed, s.instance.value) }",
		),
		(
			"new field on old instance",
			"struct Boxed { other, value } pub fn main(s) { s.instance.other }",
		),
		(
			"old closure without declarations",
			"pub fn main(s) { s.shared[0] = 5; let c = s.closure; c() }",
		),
	] {
		match call(&context, source, state.clone()) {
			Ok(value) => println!("{name}: {}", json::stringify(&value)?),
			Err(e) => println!("{name}: {e}"),
		}
	}
	host::process_checks(&context)?;
	session::checks()?;
	Ok(())
}

fn install_extensions(
	extensions: Extensions,
	context: &mut Context,
	lifecycle: &lifecycle::Lifecycle,
) -> extensions::Installed {
	match extensions.install_with(context, lifecycle) {
		Ok(installed) => installed,
		Err(message) => {
			eprintln!("error: {}", format::terminal_safe(&message));
			terminal::exit(1);
		}
	}
}

#[cfg(test)]
mod namespace_tests {
	#[test]
	fn core_inventory_has_domain_names_and_no_host_crate() {
		let mut context = rune::Context::with_default_modules().unwrap();
		let functions = super::install_core(&mut context).unwrap();
		let mut names: Vec<_> = functions.iter().map(|f| f.path.as_str()).collect();
		names.sort();
		let mut expected = vec![
			"web::escape_html",
			"web::decode_component",
			"web::parse_form",
			"web::response",
			"web::html",
			"web::text",
			"json::parse",
			"json::stringify",
			"io::stdin",
			"io::eprint",
			"process::exit",
			"process::run",
			"process::run_bytes",
			"interchange::Dense",
			"interchange::Dense::shape",
			"interchange::Dense::names",
			"interchange::Dense::dtype",
		];
		#[cfg(feature = "test-support")]
		expected.extend([
			"rnx_test::test_shutdown_task",
			"rnx_test::test_pending",
			"rnx_test::test_allocation_peak",
			"rnx_test::test_reset_allocation_peak",
			"rnx_test::test_presented",
			"rnx_test::test_broken",
			"rnx_test::test_loud",
		]);
		expected.sort();
		assert_eq!(names, expected);
		for name in names {
			assert!(
				super::compile(&context, &format!("pub fn main() {{ {name} }}")).is_ok(),
				"{name}"
			);
		}
		for name in [
			"json_parse",
			"json_stringify",
			"stdin",
			"eprint",
			"exit",
			"process",
			"process_bytes",
			"process_bytes_input",
			"test_pending",
			"test_allocation_peak",
			"test_reset_allocation_peak",
		] {
			assert!(
				super::compile(&context, &format!("pub fn main() {{ host::{name} }}")).is_err(),
				"host::{name} survived"
			);
		}
		#[cfg(not(feature = "test-support"))]
		assert!(super::compile(&context, "pub fn main() { rnx_test::test_pending }").is_err());
	}
}
