//! C6 indexing-completeness controls. Test-only custom loader; public API unchanged.
use super::*;
use crate as rune;
use crate::{Item, Source, SourceId};

struct Loader {
	loads: usize,
	name: &'static str,
}
impl compile::SourceLoader for Loader {
	fn load(
		&mut self,
		_: &Sources,
		_: SourceId,
		item: &Item,
		span: &dyn Spanned,
	) -> compile::Result<Source> {
		if item != crate::item!(foo) {
			return Err(compile::Error::msg(span, "unexpected C6 test module"));
		}
		self.loads += 1;
		Ok(Source::new(
			"foo.rn",
			std::format!(
				"pub struct Foo; impl Foo {{ fn {}(self) {{ 1 }} }}",
				self.name
			),
		)?)
	}
}

fn indexed(text: &str, loader: &mut dyn compile::SourceLoader) -> (Result<Program>, bool) {
	indexed_in(text, loader, Context::with_default_modules().unwrap())
}

fn indexed_in(
	text: &str,
	loader: &mut dyn compile::SourceLoader,
	context: Context,
) -> (Result<Program>, bool) {
	let mut sources = Sources::new();
	sources.insert(Source::memory(text).unwrap()).unwrap();
	let mut diagnostics = Diagnostics::new();
	let mut collector = Collector {
		checked_files: false,
		file_proofs: opaque::FileProofs::default(),
		checked_main: false,
		opaque_session: None,
		file_entry: None,
		file_reexport: None,
		revision: 7,
		entries: super::Entries::default(),
		transaction: CompileTransaction::default(),
		sort_helper: None,
		any_helper: None,
		native_helpers: crate::hash::Map::default(),
		failure: None,
		variable_moved: None,
		invalid_break: None,
		unenrolled_host: None,
		async_host: None,
		script_await: None,
		async_block_value: None,
		retained_async_move: None,
		async_block_control: None,
		source_uses: Vec::new(),
		self_proofs: Vec::new(),
		proofs: receiver_proofs::Proofs::default(),
		proof_entries: Vec::new(),
		makers: Vec::new(),
		yields: Vec::new(),
	};
	let result = compile::compile(
		&mut UnitBuilder::default(),
		&Prelude::with_default_prelude().unwrap(),
		&mut sources,
		&mut Pool::new().unwrap(),
		&context,
		&mut NoopCompileVisitor::new(),
		&mut diagnostics,
		loader,
		&Options::default(),
		&[],
		&Statics::new(),
		&mut DefaultStorage::default(),
		Some(&mut collector),
	);
	if result.is_err() {
		return (
			Err(Error::refused(Refusal::FrontendDiagnostic)),
			diagnostics.has_error(),
		);
	}
	if let Some(error) = collector.failure {
		return (Err(error), false);
	}
	if diagnostics.has_error() {
		// Index-time failures may reserve ids but complete no Function.
		assert!(collector.entries.iter().all(|entry| entry.1.is_none()));
		return (Err(Error::refused(Refusal::FrontendDiagnostic)), true);
	}
	let result = collector.finish(&context, &mut diagnostics);
	if let Err(error) = &result {
		if error.refusal == Some(Refusal::Method) {
			let at = error.location.unwrap();
			assert!(diagnostics.diagnostics().iter().any(|diagnostic| {
				let crate::diagnostics::Diagnostic::Fatal(fatal) = diagnostic else {
					return false;
				};
				fatal.source_id() == crate::SourceId::new(at.source)
					&& fatal
						.as_compile_error()
						.is_some_and(|compile| compile.span() == Span::new(at.start, at.end))
			}));
		}
	}
	// The flag names an indexing failure, as it did before deferred lowering.
	(result, false)
}

/// Whether some function calls the numeric intrinsic of `name` directly.
fn proven(program: &Program, name: &str) -> bool {
	use crate::function::numeric::{Call, Method};
	let method = [Method::Abs, Method::Round, Method::Powf]
		.into_iter()
		.find(|m| m.name() == name)
		.unwrap();
	(0..program.code.functions()).any(|id| {
		let f = program.code.function(id as u32).unwrap();
		f.instructions().iter().any(|i| {
			matches!(f.decode(*i).unwrap(), super::super::code::Op::Call { function, .. }
				if function == Call::method(method).id())
		})
	})
}

#[test]
#[cfg_attr(
	miri,
	ignore = "compiles source and standard Context; native CI checks indexing"
)]
fn script_numeric_names_leave_the_method_to_the_run_in_every_indexing_scope() {
	for name in ["abs", "round", "powf"] {
		for source in [
		"pub struct Foo; impl Foo { fn abs(self) { 1 } } pub fn main(){ (-2.0).abs() }",
		"mod nested { pub struct Foo; impl Foo { fn abs(self) { 1 } } } pub fn main(){ (-2.0).abs() }",
		"fn hidden(){ struct Foo; impl Foo { fn abs(self) { 1 } } } pub fn main(){ (-2.0).abs() }",
		"pub struct Foo; impl Foo { fn abs(x) { x } } pub fn main(){ (-2.0).abs() }",
	] {
		let source = rename(source, name);
		let (result, diagnostic) = indexed(&source, &mut NoopSourceLoader::default());
		assert!(!diagnostic, "{source}");
		assert!(!proven(&result.unwrap(), name), "{source}");
	}
		let (result, diagnostic) = indexed(
			&rename("pub fn main(){ (-2.0).abs() }", name),
			&mut NoopSourceLoader::default(),
		);
		assert!(!diagnostic);
		assert!(proven(&result.unwrap(), name));
	}
}

#[test]
#[cfg_attr(
	miri,
	ignore = "compiles source and standard Context; native CI checks indexing"
)]
fn later_loaded_impl_counts_before_any_lowering() {
	for name in ["abs", "round", "powf"] {
		let mut loader = Loader { loads: 0, name };
		let (result, diagnostic) = indexed(
			&rename("mod foo; pub fn main(){ (-2.0).abs() }", name),
			&mut loader,
		);
		assert_eq!(loader.loads, 1);
		assert!(!diagnostic);
		assert!(!proven(&result.unwrap(), name));
	}
}

#[test]
#[cfg_attr(
	miri,
	ignore = "compiles source and standard Context; native CI checks indexing"
)]
fn failed_impl_indexing_never_yields_partial_numeric_admission() {
	for name in ["abs", "round", "powf"] {
		let (result, diagnostic) = indexed(
			&rename(
				"impl MissingType { fn abs(self) { 1 } } pub fn main(){ (-2.0).abs() }",
				name,
			),
			&mut NoopSourceLoader::default(),
		);
		assert!(diagnostic);
		assert_eq!(
			result.err().unwrap().refusal,
			Some(Refusal::FrontendDiagnostic)
		);
	}
}

fn rename(source: &str, name: &str) -> std::string::String {
	source
		.replace(
			".abs()",
			&std::format!(".{}({})", name, if name == "powf" { "2.0" } else { "" }),
		)
		.replace("fn abs(", &std::format!("fn {name}("))
}

#[test]
fn custom_collector_keeps_unresolved_receiver_sites_as_located_method_refusals() {
	let source = "pub fn main() { \"a b\".uncertified_probe(|c| true) }";
	let mut context = Context::with_default_modules().unwrap();
	let mut module = crate::Module::new();
	module
		.associated_function("uncertified_probe", |_: i64| 1i64)
		.unwrap();
	context.install(module).unwrap();
	let (result, diagnostic) = indexed_in(source, &mut NoopSourceLoader::default(), context);
	assert!(!diagnostic);
	let error = result.err().unwrap();
	assert_eq!(error.kind, ErrorKind::Unsupported);
	assert_eq!(error.refusal, Some(Refusal::Method));
	let at = error.location.unwrap();
	assert_eq!(
		&source[at.start as usize..at.end as usize],
		"\"a b\".uncertified_probe(|c| true)"
	);
}

#[test]
fn invalid_break_marker_belongs_only_to_its_error() {
	let mut collector = Collector {
		checked_files: false,
		file_proofs: opaque::FileProofs::default(),
		checked_main: false,
		opaque_session: None,
		file_entry: None,
		file_reexport: None,
		revision: 7,
		entries: super::Entries::default(),
		transaction: CompileTransaction::default(),
		sort_helper: None,
		any_helper: None,
		native_helpers: crate::hash::Map::default(),
		failure: None,
		variable_moved: None,
		invalid_break: None,
		unenrolled_host: None,
		async_host: None,
		script_await: None,
		async_block_value: None,
		retained_async_move: None,
		async_block_control: None,
		source_uses: Vec::new(),
		self_proofs: Vec::new(),
		proofs: receiver_proofs::Proofs::default(),
		proof_entries: Vec::new(),
		makers: Vec::new(),
		yields: Vec::new(),
	};
	let at = Location {
		source: 2,
		revision: 7,
		start: 10,
		end: 20,
	};
	let other = Location { source: 3, ..at };
	collector.invalid_break = Some(at);
	let unrelated = collector.compile_error(Error::refused(Refusal::Yield).at(at), Span::new(1, 2));
	assert!(!std::format!("{unrelated}").contains("Can only break"));
	assert_eq!(collector.invalid_break, Some(at));
	let wrong_source = collector.compile_error(
		Error::refused(Refusal::FrontendDiagnostic).at(other),
		Span::new(1, 2),
	);
	assert!(!std::format!("{wrong_source}").contains("Can only break"));
	assert_eq!(collector.invalid_break, Some(at));
	let own = collector.compile_error(
		Error::refused(Refusal::FrontendDiagnostic).at(at),
		Span::new(1, 2),
	);
	assert!(std::format!("{own}").contains("Can only break with a value"));
	assert_eq!(own.span(), Span::new(at.start, at.end));
	assert_eq!(collector.invalid_break, None);
}
