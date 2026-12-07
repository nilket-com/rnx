//! Internal file entry used only by the startup-linked engine image.
use std::{
	cell::RefCell,
	fmt::{self, Write},
	path::Path,
};

use crate::{engine::Options, lifecycle::Lifecycle, program::Loader, runner::execution};
use rune::{Context, ContextError, Sources};

pub enum Outcome {
	Complete,
	Refused,
	Failed,
}
pub struct Diagnostic {
	bytes: Vec<u8>,
	capacity: usize,
	needed: usize,
}
impl Diagnostic {
	pub fn bytes(&self) -> &[u8] {
		&self.bytes
	}
	pub fn needed(&self) -> usize {
		self.needed
	}
}
impl Write for Diagnostic {
	fn write_str(&mut self, s: &str) -> fmt::Result {
		self.needed = self.needed.saturating_add(s.len());
		let take = s.len().min(self.capacity - self.bytes.len());
		self.bytes.extend_from_slice(&s.as_bytes()[..take]);
		Ok(())
	}
}
thread_local! { static REPORT: RefCell<Option<Diagnostic>> = const { RefCell::new(None) }; }
thread_local! { static STOCK_STREAM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
pub(crate) fn diagnostic(line: fmt::Arguments<'_>) -> bool {
	if STOCK_STREAM.get() {
		eprintln!("{line}");
		return true;
	}
	REPORT.with_borrow_mut(|slot| {
		if let Some(report) = slot {
			let _ = writeln!(report, "{line}");
			true
		} else {
			false
		}
	})
}
struct Restore;
impl Drop for Restore {
	fn drop(&mut self) {
		REPORT.take();
	}
}

pub fn run(
	path: &Path,
	native: bool,
	debug: bool,
	fuel: usize,
	context: fn() -> Result<Context, ContextError>,
	capacity: usize,
) -> Result<(Outcome, Diagnostic), &'static str> {
	if REPORT.with_borrow(Option::is_some) {
		return Err("reentrant file invocation");
	}
	REPORT.set(Some(Diagnostic {
		bytes: Vec::new(),
		capacity,
		needed: 0,
	}));
	let _restore = Restore;
	let invoke = || -> Result<Option<i32>, Box<dyn std::error::Error>> {
		let context = context()?;
		let mut loader = Loader::new();
		let mut sources = Sources::new();
		sources.insert(loader.entry(path)?)?;
		let args = rune::to_value(Vec::<String>::new())?;
		let lifecycle = Lifecycle::new(false)?;
		let result = execution::run(
			&context,
			&sources,
			&args,
			false,
			fuel,
			Options {
				native,
				debug,
				..Options::default()
			},
			&lifecycle,
			None,
			&mut loader,
		);
		lifecycle.close()?;
		Ok(result)
	};
	let outcome = match invoke() {
		Ok(None) => Outcome::Refused,
		Ok(Some(0)) => Outcome::Complete,
		Ok(Some(code)) => {
			if !REPORT.with_borrow(|r| r.as_ref().is_some_and(|v| v.needed > 0)) {
				diagnostic(format_args!("execution exited with status {code}"));
			}
			Outcome::Failed
		}
		Err(error) => {
			diagnostic(format_args!("{error}"));
			Outcome::Failed
		}
	};
	Ok((outcome, REPORT.take().ok_or("missing file diagnostic")?))
}

/// Open the checked file entry and retain its loader for any module reads.
pub fn checked_sources(path: &Path) -> Result<(Sources, impl rune::compile::SourceLoader), String> {
	let mut sources = Sources::new();
	let mut loader = crate::program::Loader::new();
	sources
		.insert(loader.entry(path)?)
		.map_err(|error| error.to_string())?;
	Ok((sources, loader))
}

/// Render a checked terminal result once, through the CLI's own source and
/// value formatters. REPORT can copy the retained diagnostic without effects.
pub fn checked_result(
	file: &rune::experimental_core::domain::file::FileRun,
	outcome: rune::experimental_core::domain::file::FileOutcome,
	budget: usize,
) -> (i32, Diagnostic) {
	REPORT.set(Some(Diagnostic {
		bytes: Vec::new(),
		capacity: 262_144,
		needed: 0,
	}));
	let _restore = Restore;
	let code = execution::checked::render_outcome(file, outcome, budget, false);
	(code, REPORT.take().expect("scoped image report"))
}

/// Product file entry for a dedicated CLI process. A refusal precedes script
/// effects. Once execution begins the returned code is terminal.
pub fn product_file(
	path: &str,
	args: Vec<String>,
	native: bool,
	debug: bool,
	debug_source: bool,
	fuel: usize,
	provider: Option<Vec<rune::Module>>,
) -> crate::Result<Option<i32>> {
	use crate::{host, presentation, runner, terminal};
	struct Stream;
	impl Drop for Stream {
		fn drop(&mut self) {
			STOCK_STREAM.set(false);
		}
	}
	STOCK_STREAM.set(true);
	let _stream = Stream;
	presentation::initialize(presentation::Mode::Auto);
	let lifecycle = Lifecycle::new(true)?;
	let result = (|| {
		let (mut context, _, _http) = crate::serving_context(&lifecycle, provider.is_none())?;
		let _title = terminal::Title::new(&format!("rnx {path}"));
		let arguments = crate::file_arguments(&mut context, args)?;
		#[cfg(feature = "image-effect-controls")]
		let paired = provider.is_some();
		let mut installer = rune::experimental_core::domain::file::Installer::new(&mut context);
		for module in provider.into_iter().flatten() {
			installer.install(module)?;
		}
		let modules = installer
			.finish()
			.map_err(|error| format!("file extensions: {:?}", error.kind))?;
		#[cfg(feature = "image-effect-controls")]
		if paired {
			let (mut stock, _, _http) = crate::serving_context(&lifecycle, true)?;
			crate::file_arguments(&mut stock, vec![])?;
			let expected = stock.image_stock_surface();
			let actual = context.image_stock_surface();
			if expected != actual {
				let first = expected
					.iter()
					.zip(&actual)
					.position(|(a, b)| a != b)
					.unwrap_or(expected.len().min(actual.len()));
				return Err(format!(
					"stock surface differs at {first}: {:?} vs {:?}",
					expected.get(first),
					actual.get(first)
				)
				.into());
			}
		}
		rune::experimental_core::domain::file::initialize_image_thread();
		host::running_a_script();
		let mut loader = Loader::new();
		let Some(sources) = runner::file_sources(&mut loader, path) else {
			return Ok(Some(1));
		};
		loader.record_module_reads();
		Ok(execution::run(
			&context,
			&sources,
			&arguments,
			debug_source,
			fuel,
			Options {
				native,
				debug,
				..Options::default()
			},
			&lifecycle,
			Some(&modules),
			&mut loader,
		))
	})();
	lifecycle.close()?;
	result
}

/// A launcher callback borrows one complete JSON route event for this call.
pub type RouteObserver = extern "C" fn(*const u8, usize);
thread_local! {
	static ROUTE_OBSERVER: std::cell::Cell<Option<RouteObserver>> = const { std::cell::Cell::new(None) };
}

pub(crate) fn route_event(
	route: &str,
	category: Option<&str>,
	reason: Option<&str>,
	location: Option<rune::experimental_core::error::Location>,
) {
	let observer = ROUTE_OBSERVER.get();
	if observer.is_none() {
		return;
	}
	let event = serde_json::json!({"route":route,"category":category,"reason":reason,"location":location.map(|at| serde_json::json!({"source":at.source,"revision":at.revision,"start":at.start,"end":at.end}))});
	if let Some(report) = observer {
		let bytes = event.to_string();
		report(bytes.as_ptr(), bytes.len());
	}
}

/// Startup-linked, process-owning stock file entry. The shared file runner
/// retains the original Sources and Loader through a pre-effect refusal.
pub fn installed_file(observer: Option<RouteObserver>) -> crate::Result<()> {
	struct Restore;
	impl Drop for Restore {
		fn drop(&mut self) {
			ROUTE_OBSERVER.set(None);
		}
	}
	ROUTE_OBSERVER.set(observer);
	let _restore = Restore;
	rune::experimental_core::domain::file::initialize_image_thread();
	crate::main_inner::<false>(crate::Extensions::none(), false, None, true)
}

#[cfg(all(target_os = "linux", feature = "project-handoff"))]
mod project {
	use super::*;
	use std::os::fd::RawFd;

	struct Pair {
		modules: Option<Vec<rune::Module>>,
		check: fn() -> Result<(), String>,
	}
	thread_local! {static PAIR: RefCell<Option<Pair>> = const {RefCell::new(None)};}

	pub(crate) fn has_pair() -> bool {
		PAIR.with_borrow(Option::is_some)
	}

	pub(crate) fn check_provider() -> crate::Result<()> {
		PAIR.with_borrow(|slot| slot.as_ref().map(|pair| (pair.check)()).transpose())?;
		Ok(())
	}

	pub(crate) fn install_pair(
		context: &mut Context,
	) -> crate::Result<Option<rune::experimental_core::domain::file::FileModules>> {
		let Some(modules) =
			PAIR.with_borrow_mut(|slot| slot.as_mut().and_then(|pair| pair.modules.take()))
		else {
			return Ok(None);
		};
		let mut installer = rune::experimental_core::domain::file::Installer::new(context);
		for module in modules {
			installer.install(module)?;
		}
		Ok(Some(installer.finish().map_err(|error| {
			format!("file extensions: {:?}", error.kind)
		})?))
	}

	pub fn installed_pair(
		modules: Vec<rune::Module>,
		target: RawFd,
		observer: Option<RouteObserver>,
		check: fn() -> Result<(), String>,
	) -> crate::Result<()> {
		// The supported launcher ABI still passes its executable descriptor.
		// The file image no longer retains it for a continuation.
		if target < 3 || unsafe { libc::fcntl(target, libc::F_GETFD) } < 0 {
			return Err("invalid project executable descriptor".into());
		}
		PAIR.set(Some(Pair {
			modules: Some(modules),
			check,
		}));
		let outcome = installed_file(observer);
		PAIR.take();
		outcome
	}
	#[cfg(test)]
	mod tests {
		use super::*;
		use serde_json::{Value, json};

		thread_local! {
			static EVENTS: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
		}

		extern "C" fn observe(bytes: *const u8, len: usize) {
			// The route callback lends the event only during this call.
			let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };
			let event = serde_json::from_slice(bytes).unwrap_or(Value::Null);
			EVENTS.with_borrow_mut(|events| events.push(event));
		}

		#[test]
		fn provider_fault_takes_precedence_over_a_compile_refusal() {
			let mut loader = Loader::new();
			let mut sources = Sources::new();
			sources
				.insert(
					loader
						.memory("refused.rn", "pub fn main(_) { 1 + }")
						.unwrap(),
				)
				.unwrap();
			let context = Context::with_default_modules().unwrap();
			let lifecycle = Lifecycle::new(false).unwrap();
			ROUTE_OBSERVER.set(Some(observe));
			REPORT.set(Some(Diagnostic {
				bytes: Vec::new(),
				capacity: 4096,
				needed: 0,
			}));
			PAIR.set(Some(Pair {
				modules: None,
				check: || Err("planted provider fault".into()),
			}));

			let exit = execution::run(
				&context,
				&sources,
				&rune::runtime::Value::empty(),
				false,
				1_000_000,
				Options::default(),
				&lifecycle,
				None,
				&mut loader,
			);

			PAIR.take();
			ROUTE_OBSERVER.set(None);
			let diagnostics = REPORT.take().unwrap();
			let diagnostic = std::str::from_utf8(diagnostics.bytes()).unwrap();
			assert_eq!(exit, Some(1));
			assert!(diagnostic.contains("error: project provider: planted provider fault"));
			assert!(!diagnostic.contains("compile error"));
			assert_eq!(
				EVENTS.take(),
				[json!({
					"route": "provider_fault",
					"category": null,
					"reason": "project provider",
					"location": null,
				})]
			);
		}
	}
}
#[cfg(all(target_os = "linux", feature = "project-handoff"))]
pub use project::installed_pair;
#[cfg(all(target_os = "linux", feature = "project-handoff"))]
pub(crate) use project::{check_provider, has_pair, install_pair};
