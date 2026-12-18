//! Only the reviewed installed pair turns a pre-invocation refusal into a
//! terminal diagnostic. The built-in CLI and other installed routes keep their oracle.
use super::*;
use crate::engine::Options;
use rune::execution::{
	error::{Error, Refusal},
	frontend::SourceRecord,
};

pub(super) fn compilation(
	options: Options,
	why: Refusal,
	error: &Error,
	sources: &Sources,
	loader: &Loader,
	diagnostics: &Diagnostics,
) -> Option<i32> {
	#[cfg(all(
		target_os = "linux",
		feature = "project-handoff",
		feature = "engine-image"
	))]
	if crate::image_file::has_pair() {
		if provider_failed() {
			return Some(1);
		}
		let diagnostic = diagnostics.diagnostics().iter().find_map(|entry| {
			let rune::diagnostics::Diagnostic::Fatal(fatal) = entry else {
				return None;
			};
			let compile = fatal.as_compile_error()?;
			use rune::ast::Spanned;
			let offset = compile.span().range().start;
			match error.location {
				Some(at)
					if rune::SourceId::new(at.source) == fatal.source_id()
						&& at.start as usize == offset =>
				{
					Some(compile.to_string())
				}
				None if why == Refusal::FrontendDiagnostic => Some(compile.to_string()),
				_ => None,
			}
		});
		let source = error.location.and_then(|at| {
			loader
				.get(sources, rune::SourceId::new(at.source))
				.map(|source| (source.path.to_string_lossy(), source.text.as_str(), at))
		});
		let entry = loader.texts[0].path.to_string_lossy();
		// Module read errors can reach the compiler as a frontend diagnostic.
		// Keep that I/O failure's original diagnostic class and location.
		if why == Refusal::FrontendDiagnostic && loader.module_read_failed() {
			options.selected("execution", None);
			let message = diagnostic.as_deref().unwrap_or(error.operation);
			if let Some((path, text, at)) = source {
				located("error", &path, text, at.start as usize, message);
			} else {
				unplaced("error", &format!("{entry}: {message}"));
			}
			return Some(1);
		}
		return Some(terminal(
			why,
			error.operation,
			error.location,
			&entry,
			source
				.as_ref()
				.map(|(path, text, _)| (path.as_ref(), *text)),
			diagnostic.as_deref(),
		));
	}
	#[cfg(not(all(
		target_os = "linux",
		feature = "project-handoff",
		feature = "engine-image"
	)))]
	let _ = (sources, loader, diagnostics);
	options.refused(why, error.operation, error.location);
	None
}

pub(super) fn preparation(options: Options, why: Refusal, sources: &[SourceRecord]) -> Option<i32> {
	#[cfg(all(
		target_os = "linux",
		feature = "project-handoff",
		feature = "engine-image"
	))]
	if crate::image_file::has_pair() {
		if provider_failed() {
			return Some(1);
		}
		let name = sources.first().map_or("<file>", |s| s.name.as_str());
		return Some(terminal(why, why.name(), None, name, None, None));
	}
	#[cfg(not(all(
		target_os = "linux",
		feature = "project-handoff",
		feature = "engine-image"
	)))]
	let _ = sources;
	options.refused(why, why.name(), None);
	None
}

#[cfg(all(
	target_os = "linux",
	feature = "project-handoff",
	feature = "engine-image"
))]
fn provider_failed() -> bool {
	use crate::image_file::{check_provider, route_event};
	if let Err(error) = check_provider() {
		route_event("provider_fault", None, Some("project provider"), None);
		unplaced("error", &format!("project provider: {error}"));
		return true;
	}
	false
}

#[cfg(all(
	target_os = "linux",
	feature = "project-handoff",
	feature = "engine-image"
))]
fn terminal(
	why: Refusal,
	reason: &str,
	location: Option<Location>,
	entry: &str,
	source: Option<(&str, &str)>,
	diagnostic: Option<&str>,
) -> i32 {
	use crate::image_file::route_event;
	route_event("compile_refusal", Some(why.name()), Some(reason), location);
	let mut message = format!("execution refused: {}", why.name());
	if reason != why.name() {
		message.push_str(&format!(" ({reason})"));
	}
	if let Some(diagnostic) = diagnostic.filter(|d| *d != reason && *d != why.name()) {
		message.push_str(&format!(": {diagnostic}"));
	}
	if let Some(at) = location {
		message.push_str(&format!(
			" [source {}, revision {}, bytes {}..{}]",
			at.source, at.revision, at.start, at.end
		));
		if let Some((path, text)) = source {
			if let Some(call) = text.get(at.start as usize..at.end as usize)
				&& !call.trim().is_empty()
			{
				let preview: String = call.chars().take(160).collect();
				message.push_str(&format!(" at `{preview}`"));
			}
			located("compile error", path, text, at.start as usize, &message);
			return 1;
		}
	}
	unplaced("compile error", &format!("{entry}: {message}"));
	1
}
