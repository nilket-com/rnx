use super::*;
use rune::execution::{
	execute::{Executor, PrepareError},
	frontend,
	heap::{FormatLimits, Limits, Store, ViewLimits},
};

/// A fixed synchronous wrapper: helper items may be written inside it.
const OPENING: &str = "pub fn main() {\n";
/// The most characters of the source that a warning quotes.
const QUOTED: usize = 60;

/// The line of an offset in the wrapped source.
fn line(source: &str, offset: usize) -> usize {
	let offset = offset.saturating_sub(OPENING.len()).min(source.len());
	source.as_bytes()[..offset]
		.iter()
		.filter(|&&b| b == b'\n')
		.count()
		+ 1
}

/// One line of at most `QUOTED` characters. A method call keeps its end, where
/// the method is.
fn quoted(text: &str, method: bool) -> String {
	let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
	let count = text.chars().count();
	if count <= QUOTED {
		text
	} else if method {
		format!("…{}", text.chars().skip(count - QUOTED).collect::<String>())
	} else {
		format!("{}…", text.chars().take(QUOTED).collect::<String>())
	}
}

/// The warning for a form that the engine does not have yet.
fn unsupported(
	source: &str,
	construct: &str,
	refusal: rune::execution::error::Refusal,
	location: Option<rune::execution::error::Location>,
) -> String {
	let place = location.and_then(|at| {
		let start = (at.start as usize).checked_sub(OPENING.len())?;
		let end = (at.end as usize).checked_sub(OPENING.len())?;
		Some((
			source.get(start..end).filter(|s| !s.is_empty())?,
			at.start as usize,
		))
	});
	let (place, quote) = match place {
		Some((text, at)) => (
			format!(" at line {}", line(source, at)),
			match quoted(text, refusal == rune::execution::error::Refusal::Method) {
				// A template has its own.
				quote if quote.contains('`') => format!(": {quote}"),
				quote => format!(": `{quote}`"),
			},
		),
		None => Default::default(),
	};
	format!(
		"cannot run config{place}: {construct} cannot be used in a config yet{quote}; using the default settings"
	)
}

/// A message with the names as the settings file has them. The text of the
/// file is compiled as the body of a function.
fn named(message: &str) -> String {
	message.replace("main::$0::", "")
}

/// The message for a source that the engine does not compile.
fn refused(
	source: &str,
	error: &rune::execution::error::Error,
	diagnostics: &rune::Diagnostics,
) -> String {
	use rune::ast::Spanned;
	use rune::execution::error::Refusal;
	let first = diagnostics.diagnostics().iter().find_map(|d| match d {
		rune::diagnostics::Diagnostic::Fatal(f) => f.as_compile_error(),
		_ => None,
	});
	match (error.refusal, first) {
		(Some(Refusal::FrontendDiagnostic), Some(first)) => match first.execution_refusal() {
			// The evaluator of constants gives a reason, not a name.
			Some(construct) => unsupported(
				source,
				if construct.starts_with("constant ") {
					"this constant expression"
				} else {
					construct
				},
				Refusal::FrontendDiagnostic,
				error.location,
			),
			None => format!(
				"cannot compile config at line {}: {}",
				line(source, first.span().range().start),
				named(&first.to_string())
			),
		},
		(Some(Refusal::Assignment), _) => {
			let at = error.location.map_or(0, |at| at.start as usize);
			format!(
				"cannot compile config at line {}: Cannot assign to expression",
				line(source, at)
			)
		}
		(Some(refusal), first) => {
			let host = first
				.filter(|_| refusal == Refusal::Native)
				.and_then(|e| e.unenrolled_host())
				.map(|item| item.to_string());
			let construct = match &host {
				Some(name) => format!("the function {}", name.trim_start_matches("::")),
				None => crate::session::domain_session::refused_construct(refusal).to_owned(),
			};
			unsupported(source, &construct, refusal, error.location)
		}
		(None, _) => format!(
			"cannot compile config: {}: {:?}",
			error.operation, error.kind
		),
	}
}

pub(super) fn evaluate(source: &str, native: bool) -> Result<(Settings, Vec<String>), String> {
	let context = Context::with_config(false).map_err(|e| e.to_string())?;
	let wrapped = format!("{OPENING}{source}\n}}");
	let mut sources = Sources::new();
	sources
		.insert(Source::memory(&wrapped).map_err(|e| e.to_string())?)
		.map_err(|e| e.to_string())?;
	let mut diagnostics = rune::Diagnostics::new();
	let program = frontend::compile(&mut sources, &context, &mut diagnostics, 1)
		.map_err(|error| refused(source, &error, &diagnostics))?;
	if let Some(refusal) = crate::engine::legacy_alias_entry_refusal(&program, &wrapped) {
		return Err(unsupported(
			source,
			crate::session::domain_session::refused_construct(refusal),
			refusal,
			None,
		));
	}
	let mut store = Store::new(Limits::default())
		.map_err(|error| format!("{}: {:?}", error.operation, error.kind))?;
	let result = (|| {
		let mut executor =
			Executor::new().map_err(|error| format!("{}: {:?}", error.operation, error.kind))?;
		executor
			.set_host_runtime(Some(
				context.execution_runtime().map_err(|e| e.to_string())?,
			))
			.map_err(|error| format!("{}: {:?}", error.operation, error.kind))?;
		executor.set_format_limits(FormatLimits::permissive());
		executor.set_native_enabled(native);
		let entry = program
			.function(rune::Hash::type_hash(["main"]))
			.ok_or("config entry missing")?;
		let prepared = match executor.prepare(&program, &mut store, entry, &[]) {
			Ok(prepared) => prepared,
			Err(PrepareError::Refused(refusal)) => {
				return Err(unsupported(
					source,
					crate::session::domain_session::refused_construct(refusal),
					refusal,
					None,
				));
			}
			Err(PrepareError::Invalid(error)) => {
				return Err(format!(
					"cannot evaluate config: {}",
					named(&error.message(&program).to_string())
				));
			}
		};
		let root = prepared.invoke(BUDGET).map_err(|error| {
			let message = if error.error.kind == rune::execution::error::ErrorKind::FuelExhausted {
				"Exhausted the budget it was given".to_owned()
			} else {
				named(&error.message(&program).to_string())
			};
			format!("cannot evaluate config (budget {BUDGET} work units): {message}")
		})?;
		let settings = (|| {
			let view = store
				.root_view(
					&root,
					ViewLimits {
						nodes: usize::MAX,
						depth: usize::MAX,
					},
				)
				.map_err(|error| format!("{}: {:?}", error.operation, error.kind))?;
			settings(ConfigNode(view.root().map_err(|error| {
				format!("{}: {:?}", error.operation, error.kind)
			})?))
		})();
		store
			.root_release(root)
			.map_err(|error| format!("{error:?}"))?;
		settings
	})();
	store
		.close()
		.map_err(|error| format!("{}: {:?}", error.operation, error.kind))?;
	result
}

#[test]
fn method_warnings_keep_the_end_of_a_long_call() {
	use rune::execution::error::{Location, Refusal};
	let refusal = Refusal::Method;
	for (call, quote) in [
		("(1)\n\t.abs()\n\t.to::<f64>()", "(1) .abs() .to::<f64>()"),
		(
			"(1+2+3+4+5+6+7+8+9+10+11+12+13+14+15+16+17+18+19+20+21+22+23+24+25).to::<f64>()",
			"…10+11+12+13+14+15+16+17+18+19+20+21+22+23+24+25).to::<f64>()",
		),
	] {
		// Test the warning independently of which methods are still refused.
		let prefix = "let a=1;\n";
		let start = (OPENING.len() + prefix.len()) as u32;
		let location = Location {
			start,
			end: start + call.len() as u32,
			..Location::default()
		};
		assert_eq!(
			unsupported(
				&format!("{prefix}{call};"),
				crate::session::domain_session::refused_construct(refusal),
				refusal,
				Some(location)
			),
			format!(
				"cannot run config at line 2: this method call cannot be used in a config yet: `{quote}`; using the default settings"
			),
		);
	}
}
