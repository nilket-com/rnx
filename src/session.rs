//! The persistent session: an AST-based adapter over upstream Rune.
//!
//! Each input is compiled into a fresh unit that receives the published
//! bindings, runs once, and returns the new bindings. Declarations are
//! retained as source and recompiled into every later unit. The session owns
//! a source map per unit so diagnostics point at the input a person typed.
use super::Result;
use rune::alloc::prelude::TryClone as _;
use rune::ast::Spanned;
use rune::runtime::{Unit, VmError};
use rune::sync::{Arc, Weak};
use rune::{Context, Source, SourceId, Sources, Vm, ast, runtime::Value};
use std::collections::{BTreeMap, BTreeSet};

/// Instructions per input before the session halts it: a safety net of about
/// ten seconds of pure Rune execution, not the way to stop an input; Ctrl-C
/// is, at every slice boundary.
pub const BUDGET: usize = 2_000_000_000;
/// The ceiling on tracked live allocation request bytes, unless configured
/// otherwise. Generous enough that ordinary work never meets it, small
/// enough that a runaway session stops before the machine notices.
pub const DEFAULT_CEILING: usize = 512 * 1024 * 1024;
const DEFAULT_STORE_BYTES: usize = 512 * 1024 * 1024;

fn execution_store_limits() -> rune::execution::heap::Limits {
	rune::execution::heap::Limits {
		bytes: DEFAULT_STORE_BYTES,
		..Default::default()
	}
}
/// Longest accepted input.
pub const INPUT_CAP: usize = 32 * 1024;

/// A position in an input a person typed: input number (1-based), line and
/// column (1-based, in characters).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
	/// Stable source index, never a display number.
	pub input: usize,
	number: InputNumber,
	pub line: usize,
	pub column: usize,
	/// The text of that line, for the diagnostic.
	pub text: String,
	/// ADR 0510: the module file that line is in, when it is not in the input
	/// itself. `input` is then the input that read the file.
	pub file: Option<String>,
}
impl Origin {
	/// The place as a person names it: an input by its number, a file by its name.
	fn place(&self) -> String {
		let source = match &self.file {
			Some(file) => crate::format::terminal_safe(file),
			None => format!("input {}", self.number),
		};
		format!("{source}, line {}, column {}", self.line, self.column)
	}
}

/// A presentation label resolved against the current numbering. Source maps
/// and retained declarations never contain this type.
#[derive(Clone, Debug, PartialEq, Eq)]
struct InputNumber {
	position: usize,
	older_numbering: Option<usize>,
}
impl std::fmt::Display for InputNumber {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "{}", self.position)?;
		if let Some(numbering) = self.older_numbering {
			write!(f, " of numbering {numbering}")?;
		}
		Ok(())
	}
}

#[derive(Debug)]
pub enum Failure {
	/// The input was refused by the adapter before compilation.
	Refused(String),
	/// A compile error. The origin is `None` only when the position could not
	/// be mapped to user text; the message says so.
	Compile {
		message: String,
		origin: Option<Origin>,
	},
	/// A runtime error, positioned at the instruction that raised it.
	Runtime {
		message: String,
		origin: Option<Origin>,
	},
	/// An execution input returned an error before producing its session envelope.
	Returned(String),
	/// Ctrl-C was observed at a slice boundary.
	Interrupted,
	/// The instruction budget for one input ran out.
	Budget(usize),
	/// Tracked live allocation request bytes are at or above the ceiling;
	/// only `:reset` and inspection work until a reset samples below it.
	OverCeiling { live: usize, ceiling: usize },
}
impl std::fmt::Display for Failure {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Failure::Refused(m) => write!(f, "refused: {m}"),
			Failure::Compile { message, origin } => located(f, "error", message, origin),
			Failure::Runtime { message, origin } => located(f, "runtime error", message, origin),
			Failure::Returned(message) => write!(f, "error: {message}"),
			Failure::Interrupted => write!(f, "interrupted"),
			Failure::Budget(n) => write!(f, "halted: {n} instructions exceeded"),
			Failure::OverCeiling { live, ceiling } => write!(
				f,
				"tracked live allocation request bytes {live} are at or above the ceiling of {ceiling}; :reset to continue"
			),
		}
	}
}
impl Failure {
	pub fn presented(&self) -> String {
		// Display remains plain for callers and tests. Source/caret spans are
		// identified from the structured failure, not guessed from its text.
		let text = self.to_string();
		let located = matches!(
			self,
			Self::Compile {
				origin: Some(_),
				..
			} | Self::Runtime {
				origin: Some(_),
				..
			}
		);
		if !located {
			return crate::presentation::error(&text).into_owned();
		}
		let first = text.find('\n').unwrap_or(text.len());
		let caret_start = text.rfind('\n').map_or(text.len(), |at| at + 1);
		crate::presentation::paint(
			&text,
			&[
				crate::presentation::Span {
					range: 0..first,
					style: crate::presentation::Style::Error,
				},
				crate::presentation::Span {
					range: caret_start..text.len(),
					style: crate::presentation::Style::Caret,
				},
			],
			crate::presentation::stderr(),
		)
		.into_owned()
	}
}
impl std::error::Error for Failure {}
fn located(
	f: &mut std::fmt::Formatter<'_>,
	kind: &str,
	message: &str,
	origin: &Option<Origin>,
) -> std::fmt::Result {
	// Everything printed here is escaped: the message, which may quote a
	// script's own text, and the excerpt, which is the input as written.
	let message = crate::format::terminal_safe(message);
	match origin {
		Some(o) => {
			// The reported column is a position in the source, counted in
			// characters. The caret is placed separately, by the display width
			// of the escaped prefix actually printed, which is the same rule
			// the file runner uses.
			writeln!(f, "{kind} at {}: {message}", o.place())?;
			writeln!(f, "  {}", crate::format::terminal_safe(&o.text))?;
			let prefix: String = o.text.chars().take(o.column.saturating_sub(1)).collect();
			let columns = crate::format::display_width(&crate::format::terminal_safe(&prefix));
			write!(f, "  {}^", " ".repeat(columns))
		}
		None => write!(
			f,
			"{kind} (position not in your input; :debug shows the generated source): {message}"
		),
	}
}

/// Whether an input is finished. Decided on the original text: parsing
/// stops at the input's end for an incomplete input, whatever the error's
/// span starts at (an unterminated string spans from its opening quote).
#[derive(Debug, PartialEq, Eq)]
pub enum Completeness {
	Complete,
	Incomplete,
}
/// The closed list of incomplete inputs, each recognized by the shape of the
/// first parse error on the original text, never by its message:
/// - an expected-token error whose actual token is end of input, and a bare
///   unexpected end of input: a zero-width span at the input's end;
/// - an unterminated string, template, or block comment: a span that reaches
///   the input's end and keeps reaching it when the input grows, because the
///   lexer consumes to the end of whatever it is given;
/// - an open bracket, brace, or parenthesis: the same expected-token error at
///   the end, since the original text has no wrapper to supply a closer.
/// - (record 0144) an open macro call: Rune reports an unterminated macro
///   call's first error as a zero-width span at its opening delimiter, not at
///   the end; it is incomplete when that delimiter, counted by Rune's own
///   tokens, is still open at the input's end.
///
/// A real token at the end, such as the `;` of `let x = ;`, keeps its span
/// when the input grows, so it is a diagnostic.
pub fn completeness(input: &str) -> Completeness {
	let Some(span) = first_error_span(input) else {
		return Completeness::Complete;
	};
	// Rune places the end-of-input error before trailing comments and
	// whitespace, so the error is at the end when only trivia follows it.
	let end = span.range().end;
	if end < input.len() && !only_trivia(&input[end..]) {
		return if span.range().is_empty()
			&& (open_to_the_end(&input[end..])
				|| delimiter_before(input, end).is_some_and(|at| open_to_the_end(&input[at..])))
		{
			Completeness::Incomplete
		} else {
			Completeness::Complete
		};
	}
	if span.range().is_empty() {
		return Completeness::Incomplete;
	}
	let grown = format!("{input}\n");
	match first_error_span(&grown) {
		Some(s) if s.range().start == span.range().start && s.range().end >= grown.len() => {
			Completeness::Incomplete
		}
		_ => Completeness::Complete,
	}
}
/// Record 0150: after a block-ended statement (`for`, `if`, `while`, a bare
/// block), Rune places an open macro call's zero-width error one token
/// inside its opening delimiter rather than at it (measured: `{ 1; }\n
/// println!("{} a",` errs at the quote, one past the `(`). The position of
/// that delimiter: the single `(`, `[` or `{` found by skipping whitespace
/// backwards from `at`, if there is one.
fn delimiter_before(input: &str, at: usize) -> Option<usize> {
	let before = input.get(..at)?.trim_end();
	before.ends_with(['(', '[', '{']).then(|| before.len() - 1)
}
/// Whether `text` starts with an opening delimiter that its tokens leave
/// open at the end. Delimiter kinds are kept on a stack: a closer that does
/// not match the innermost open delimiter, at any depth, is a real error. A
/// lexing error (an unterminated string or comment inside the call) counts
/// as open only when its span reaches the end of `text`.
fn open_to_the_end(text: &str) -> bool {
	let mut parser = rune::parse::Parser::new(text, SourceId::empty(), false);
	let mut open: Vec<ast::Delimiter> = Vec::new();
	loop {
		match parser.is_eof() {
			Ok(true) => return !open.is_empty(),
			Ok(false) => {}
			Err(e) => return !open.is_empty() && e.span().range().end >= text.len(),
		}
		let token = match parser.parse::<ast::Token>() {
			Ok(t) => t,
			Err(e) => return !open.is_empty() && e.span().range().end >= text.len(),
		};
		match token.kind {
			ast::Kind::Open(d) => open.push(d),
			// a matching closer; the outermost closing means the call ends
			ast::Kind::Close(d) if open.last() == Some(&d) => {
				open.pop();
				if open.is_empty() {
					return false;
				}
			}
			// a mismatched closer, or text that didn't start with a delimiter
			ast::Kind::Close(_) => return false,
			_ if open.is_empty() => return false,
			_ => {}
		}
	}
}
fn only_trivia(text: &str) -> bool {
	matches!(
		rune::parse::Parser::new(text, SourceId::empty(), false).is_eof(),
		Ok(true)
	)
}
fn first_error_span(input: &str) -> Option<ast::Span> {
	let mut parser = rune::parse::Parser::new(input, SourceId::empty(), false);
	loop {
		match parser.is_eof() {
			Ok(true) => return None,
			Ok(false) => {}
			Err(e) => return Some(e.span()),
		}
		if let Err(e) = parser.parse::<ast::Stmt>() {
			return Some(e.span());
		}
	}
}

struct Declaration {
	/// Record 0150: the kind, recorded from the parsed item when it was
	/// entered ("function", "const", "struct", "enum" or "module"), never inferred
	/// from its text.
	kind: &'static str,
	source: String,
	/// Input number the declaration was last entered in, and its offset there.
	input: usize,
	offset: usize,
	/// Where each piece of `source` was written.
	map: SourceMap,
	/// The structs and enums it declares, by path.
	types: modules::Types,
	/// Field names for a struct, in declaration order; used by the formatter.
	fields: Vec<String>,
}

impl Declaration {
	/// The text it holds, and the map of it.
	fn bytes(&self) -> usize {
		self.source.len() + self.map.bytes() + modules::bytes(&self.types)
	}
}

/// One contiguous piece of generated source with a known origin.
#[derive(Clone, Debug)]
struct Segment {
	start: usize,
	end: usize,
	input: usize,
	at: At,
}
#[derive(Clone, Debug, Default)]
pub struct SourceMap {
	segments: Vec<Segment>,
}
impl SourceMap {
	fn locate(&self, generated: usize) -> Option<(usize, At)> {
		self.segments
			.iter()
			.find(|s| s.start <= generated && generated < s.end)
			.map(|s| {
				let offset = s.at.offset + (generated - s.start);
				(s.input, At { offset, ..s.at })
			})
	}
	fn bytes(&self) -> usize {
		self.segments.len() * std::mem::size_of::<Segment>()
	}
}

/// A generated source under construction, recording origins as it grows.
struct Generated {
	text: String,
	map: SourceMap,
}
impl Generated {
	fn new() -> Self {
		Self {
			text: String::new(),
			map: SourceMap::default(),
		}
	}
	fn raw(&mut self, s: &str) {
		self.text.push_str(s);
	}
	fn user(&mut self, s: &str, input: usize, at: impl Into<At>) {
		let start = self.text.len();
		self.text.push_str(s);
		self.map.segments.push(Segment {
			start,
			end: self.text.len(),
			input,
			at: at.into(),
		});
	}
	/// A text that has a map of its own.
	fn mapped(&mut self, s: &str, map: &SourceMap) {
		let before = self.text.len();
		self.text.push_str(s);
		self.map
			.segments
			.extend(map.segments.iter().map(|segment| Segment {
				start: before + segment.start,
				end: before + segment.end,
				..segment.clone()
			}));
	}
}

/// One input's bookkeeping. The unit is held weakly, so it lives exactly as
/// long as something can still call into it; the map is small and goes when
/// the entry is pruned, because a map whose unit nothing can call can never
/// be consulted.
struct Retained {
	unit: Weak<Unit>,
	map: SourceMap,
}

pub(crate) enum EvalValue {
	Legacy(Value),
	Fresh(Box<one_shot::FreshValue>),
}

pub(crate) mod domain_session;
pub(crate) mod interactive;
mod modules;
mod one_shot;
use modules::{At, Input, Module};
pub(crate) mod remedy;

pub struct Session {
	/// The compile-time context, owned, so an input cannot be compiled
	/// against one context and run against another, and so no caller can
	/// modify it between inputs. The runtime is built from it per input:
	/// sharing one is refused by Rune 0.14.1 and by 0.14.2, for the reason
	/// recorded in
	/// `plans/0006_what_a_retained_value_pins.md`.
	context: Context,
	declarations: BTreeMap<String, Declaration>,
	/// The types of inputs that ran and failed. Nothing declares them any
	/// more, but a value of one can be alive in a vector or an object that
	/// an earlier input made.
	strays: modules::Types,
	/// The modules in Rune, brought by an extension, that an input has used.
	/// A value of one can be alive, and its methods are in the module.
	scripts: Vec<rune::ItemBuf>,
	names: BTreeSet<String>,
	/// The published bindings, name to value, held on this side rather than
	/// inside a Rune object. Publishing a delta into a `BTreeMap` cannot
	/// fail, so an input either publishes all of its delta or none of it;
	/// every fallible step happens before anything is committed.
	state: BTreeMap<String, Value>,
	inputs: Vec<Input>,
	/// Where module files are found: empty, for the current directory.
	directory: std::path::PathBuf,
	/// Number of admitted inputs before each :renumber. The initial zero
	/// boundary is implicit, so ordinary sessions allocate nothing here.
	numberings: Vec<usize>,
	units: Vec<Retained>,
	last_generated: String,
	ceiling: usize,
	/// Latched once a sample finds the figure at or above the ceiling. Only a
	/// fresh session, from `:reset`, can start unlatched, and its first sample
	/// latches it again if the figure is still there.
	over_ceiling: bool,
	budget: usize,
	/// Record 0032: one runtime for the session's whole life, across inputs
	/// and across `:reset`.
	runtime: super::execute::Runtime,
	http: crate::http::State,
	lifecycle: crate::lifecycle::Lifecycle,
	/// Record 0068: native presenters owned with this context. Reset keeps
	/// them, as it keeps the installed extensions; dropping the session drops
	/// them with the context.
	presenters: crate::present::Presenters,
}
impl Session {
	pub fn with_lifecycle(mut self, lifecycle: crate::lifecycle::Lifecycle) -> Self {
		self.lifecycle = lifecycle;
		self
	}
	/// Read module files from here and not from the process's directory.
	#[cfg(test)]
	pub(crate) fn in_directory(mut self, directory: &std::path::Path) -> Self {
		self.directory = directory.to_owned();
		self
	}
	pub fn with_presenters(mut self, presenters: crate::present::Presenters) -> Self {
		self.presenters = presenters;
		self
	}
	/// Present a top-level result through its native presenter, if one is
	/// registered for its concrete type. Never runs script code.
	pub fn present(
		&self,
		value: &Value,
		limit: usize,
	) -> Option<std::result::Result<String, String>> {
		self.presenters.present(value, limit)
	}
	/// Record 0159: the optional HTML form of a top-level result, asked for
	/// only by the notebook worker; `None` unless it rendered whole and passed
	/// the allowlist.
	pub fn present_html(&self, value: &Value) -> Option<String> {
		self.presenters.present_html(value)
	}
	#[cfg(test)]
	pub(crate) fn presenter_count(&self) -> usize {
		self.presenters.len()
	}
	pub fn lifecycle_failed(&self) -> bool {
		self.lifecycle.failed()
	}
	/// Terminal boundary: admission has ended and this session owns its runtime.
	pub fn close(&self) -> std::result::Result<(), String> {
		let revoked = self.lifecycle.close();
		self.http.cancel();
		let drained = self.runtime.drain_shutdown();
		revoked.and(drained)
	}
	pub fn with_http(mut self, http: crate::http::State) -> Self {
		self.http = http;
		self
	}
	pub fn new(context: Context) -> Result<Self> {
		Self::with_ceiling(context, DEFAULT_CEILING)
	}
	pub fn with_ceiling(context: Context, ceiling: usize) -> Result<Self> {
		Ok(Self {
			context,
			declarations: BTreeMap::new(),
			strays: modules::Types::new(),
			scripts: Vec::new(),
			names: BTreeSet::new(),
			state: BTreeMap::new(),
			inputs: Vec::new(),
			directory: Default::default(),
			numberings: Vec::new(),
			units: Vec::new(),
			last_generated: String::new(),
			ceiling,
			over_ceiling: false,
			budget: BUDGET,
			runtime: super::execute::Runtime::new()?,
			http: crate::http::State::default(),
			lifecycle: crate::lifecycle::Lifecycle::default(),
			presenters: crate::present::Presenters::default(),
		})
	}
	/// Next admitted input's display position. Refusals before admission do
	/// not grow `inputs`, so the same number remains on the next prompt.
	pub fn next_number(&self) -> usize {
		self.inputs.len() - self.numberings.last().copied().unwrap_or(0) + 1
	}
	pub fn renumber(&mut self) {
		self.numberings.push(self.inputs.len());
	}
	fn input_number(&self, index: usize) -> InputNumber {
		// Strictly less: a boundary counts inputs already admitted. Repeated
		// boundaries select the LAST numbering for the next input, without
		// changing the numbering any older source belongs to.
		let epoch = self
			.numberings
			.partition_point(|&boundary| boundary < index);
		let base = epoch.checked_sub(1).map_or(0, |i| self.numberings[i]);
		InputNumber {
			position: index - base,
			older_numbering: (epoch != self.numberings.len()).then_some(epoch + 1),
		}
	}
	/// The generated source of the most recent input, for `:debug`.
	pub fn last_generated(&self) -> &str {
		&self.last_generated
	}
	/// Bytes of the text and maps the session retains: the inputs, the
	/// declaration sources, and the source map of each entry. The units
	/// themselves are held weakly and are not counted here; the values a
	/// binding holds are not counted either. Record 0005's figure is the
	/// measured one, and this is a named component of it.
	pub fn retained_bytes(&self) -> usize {
		self.inputs.iter().map(Input::bytes).sum::<usize>()
			+ self
				.declarations
				.values()
				.map(Declaration::bytes)
				.sum::<usize>()
			+ modules::bytes(&self.strays)
			+ self.units.iter().map(|u| u.map.bytes()).sum::<usize>()
	}
	/// Instructions one input may spend before it is halted.
	pub fn set_budget(&mut self, budget: usize) {
		self.budget = budget;
	}
	/// Empty the session, keeping the compile-time context: a reset clears
	/// what the session holds, not the interpreter it runs on. The startup
	/// reference point is the process's, never re-recorded.
	pub fn reset(&mut self) {
		if let Err(error) = self.reset_fallible() {
			eprintln!("{error}");
		}
	}
	/// Logical reset: revoke operations and release the client without driving
	/// unrelated runtime work. Lifecycle cleanup failure still retires the worker.
	pub fn reset_fallible(&mut self) -> std::result::Result<(), String> {
		let cleanup = self.lifecycle.clear();
		self.declarations.clear();
		self.strays.clear();
		self.scripts.clear();
		self.names.clear();
		self.state.clear();
		self.inputs.clear();
		self.numberings.clear();
		self.units.clear();
		self.last_generated.clear();
		self.over_ceiling = false;
		self.http.cancel();
		cleanup
	}
	pub fn ceiling(&self) -> usize {
		self.ceiling
	}
	/// Whether evaluation is refused because a sample found the figure at or
	/// above the ceiling.
	pub fn over_ceiling(&self) -> bool {
		self.over_ceiling
	}
	/// Take one sample of tracked live allocation request bytes and latch the
	/// refusal if it is at or above the ceiling. Returns the figure, or `None`
	/// in a build with accounting compiled out, where no ceiling is enforced.
	pub fn sample(&mut self) -> Option<usize> {
		let live = super::memory::live()?;
		if live >= self.ceiling {
			self.over_ceiling = true;
		}
		Some(live)
	}
	/// How many entries the session keeps. After pruning this is the number
	/// of units something can still call, plus the one just registered.
	pub fn retained_units(&self) -> usize {
		self.units.len()
	}
	/// How many of those entries still have a live unit, for the gate that
	/// units are released rather than merely held weakly.
	#[cfg(test)]
	pub fn live_units(&self) -> usize {
		self.units
			.iter()
			.filter(|entry| entry.unit.strong_count() > 0)
			.count()
	}
	/// How many bindings are published. The count of published names, which
	/// the session already keeps, so asking costs nothing.
	pub fn binding_count(&self) -> usize {
		self.names.len()
	}
	/// Visit published bindings in name order until `visit` returns false,
	/// and report how many were visited. Nothing is cloned and no binding
	/// past the caller's stopping point is looked up, so a caller that shows
	/// a few does work for a few. Reading a value is structural: nothing is
	/// evaluated.
	pub fn visit_bindings(&self, mut visit: impl FnMut(&str, &Value) -> bool) -> usize {
		let mut visited = 0;
		for (name, value) in &self.state {
			visited += 1;
			if !visit(name, value) {
				break;
			}
		}
		visited
	}
	/// One published binding's value, or `None` if the session has no such
	/// binding.
	pub fn binding(&self, name: &str) -> Option<Value> {
		self.state.get(name).cloned()
	}
	/// One retained declaration: its kind and the source last entered for it.
	pub fn declaration(&self, name: &str) -> Option<(&'static str, &str)> {
		let declaration = self.declarations.get(name)?;
		Some((declaration.kind, declaration.source.as_str()))
	}
	/// Published binding names, for completion.
	pub fn binding_names(&self) -> Vec<String> {
		self.names.iter().cloned().collect()
	}
	/// Retained declaration names, for completion.
	pub fn declaration_names(&self) -> Vec<String> {
		self.declarations.keys().cloned().collect()
	}
	/// The session's declarations as field-name candidates for the renderer.
	/// Built fresh: a session holds few declarations, and a stale copy is a
	/// defect waiting to happen.
	pub fn fields(&self) -> crate::declared::Fields {
		let mut fields = crate::declared::Fields::default();
		for declaration in self.declarations.values() {
			if !declaration.types.is_empty() {
				// Read from the declaration's own text by the one walker, so a
				// struct, a struct inside it, and an enum's variants are all
				// found the same way here as in a file.
				crate::declared::into_fields(&declaration.source, &mut fields);
			}
		}
		fields
	}

	pub fn eval(&mut self, input: &str) -> std::result::Result<Value, Failure> {
		self.eval_with_armed(input, |_| Ok::<(), std::convert::Infallible>(()))
			.unwrap()
	}
	/// Admission is shared with the REPL. The callback runs after the flag is
	/// cleared and source retained, but before a single instruction executes.
	pub fn eval_with_armed<E>(
		&mut self,
		input: &str,
		on_armed: impl FnOnce(usize) -> std::result::Result<(), E>,
	) -> std::result::Result<std::result::Result<Value, Failure>, E> {
		let result = self
			.eval_input(input, on_armed, None)?
			.map(|value| match value {
				EvalValue::Legacy(value) => value,
				EvalValue::Fresh(_) => unreachable!("persistent session does not select fresh"),
			});
		if let Err(message) = self.lifecycle.finish(result.is_err()) {
			self.http.cancel();
			return Ok(Err(Failure::Runtime {
				message,
				origin: None,
			}));
		}

		Ok(result)
	}
	/// One-shot entry only: never routes an existing persistent session.
	pub(crate) fn eval_one_shot(
		&mut self,
		input: &str,
		options: crate::engine::Options,
	) -> std::result::Result<EvalValue, Failure> {
		if !self.inputs.is_empty() || !self.state.is_empty() {
			return Err(Failure::Refused(
				"one-shot eval requires an unused session".into(),
			));
		}
		let result = self
			.eval_input(
				input,
				|_| Ok::<(), std::convert::Infallible>(()),
				Some(options),
			)
			.unwrap();
		if let Err(message) = self.lifecycle.finish(result.is_err()) {
			self.http.cancel();
			return Err(Failure::Runtime {
				message,
				origin: None,
			});
		}
		result
	}

	fn eval_input<E>(
		&mut self,
		input: &str,
		on_armed: impl FnOnce(usize) -> std::result::Result<(), E>,
		options: Option<crate::engine::Options>,
	) -> std::result::Result<std::result::Result<EvalValue, Failure>, E> {
		if self.over_ceiling {
			return Ok(Err(Failure::OverCeiling {
				live: super::memory::live().unwrap_or(0),
				ceiling: self.ceiling,
			}));
		}
		if input.len() > INPUT_CAP {
			return Ok(Err(Failure::Refused(format!(
				"input exceeds {INPUT_CAP} bytes"
			))));
		}
		super::host::clear_interrupt();
		self.inputs.push(input.into());
		let number = self.inputs.len();
		on_armed(number)?;
		let result = self.eval_inner(input, number, options);
		if result.is_err() {
			// A failed input publishes nothing, but its text stays so an origin
			// recorded against it (there is none) could never dangle.
		}
		Ok(result)
	}

	fn eval_inner(
		&mut self,
		input: &str,
		number: usize,
		options: Option<crate::engine::Options>,
	) -> std::result::Result<EvalValue, Failure> {
		let (files, modules) = modules::read(input, number, &self.directory);
		self.inputs[number - 1].files = files;
		let modules = modules.map_err(|fault| {
			if fault.refused {
				self.refused_at(&fault.message, number, fault.at)
			} else {
				self.compile_failure(fault.message, Some((number, fault.at)))
			}
		})?;
		let prepared = prepare_input(
			input,
			number,
			&Held {
				declarations: &self.declarations,
				strays: &self.strays,
				names: &self.names,
			},
			modules,
			|message, at| self.compile_failure(message, at.map(|(i, o)| (i, o.into()))),
			|message, input, offset| self.refused_at(message, input, offset),
		)?;
		let referenced = prepared.referenced.iter().map(String::as_str).collect();
		let restored = self.restored(&referenced)?;
		let synchronous = prepared.generate(false);
		let (generated, awaits, (compiled, scripts)) = match self.compile(&synchronous) {
			Ok(unit) => (synchronous, false, unit),
			Err(refused) => {
				let asynchronous = prepared.generate(true);
				match self.compile(&asynchronous) {
					Ok(unit) => (asynchronous, true, unit),
					// Both wrappers were refused. Refused in the same words,
					// the input's error has nothing to do with awaiting: the
					// synchronous wrapper is the one to report and the one
					// `:debug` shows, exactly as before this record. Refused
					// differently, the synchronous refusal was about the
					// await and the async attempt is the honest report.
					Err(refused_again) => {
						let (failure, text) = if refused_again.to_string() == refused.to_string() {
							(refused, synchronous.text)
						} else {
							(refused_again, asynchronous.text)
						};
						self.last_generated = text;
						return Err(failure);
					}
				}
			}
		};
		let PreparedInput {
			declarations,
			names,
			..
		} = prepared;
		self.last_generated = generated.text.clone();
		if let Some(options) = options {
			if !awaits && options.choice != crate::engine::EngineChoice::Legacy {
				if let Some(result) = self.try_fresh_eval(&generated, options) {
					return result.map(|value| {
						self.declarations = declarations;
						self.names = names;
						EvalValue::Fresh(Box::new(value))
					});
				}
			} else {
				options.selected("legacy", if awaits { Some("Await") } else { None });
			}
		}
		let unit = Arc::try_new(compiled).map_err(|e| Failure::Refused(e.to_string()))?;
		// Entries whose unit nothing can call any more go before this input's
		// entry is registered, so the bookkeeping stays proportional to the
		// units still reachable rather than to the number of inputs.
		self.units.retain(|entry| entry.unit.strong_count() > 0);
		// The entry is registered before the unit runs: a failed or interrupted
		// input can still leave a closure over this unit reachable through a
		// shared handle, and an error inside it must map to this input.
		self.units.push(Retained {
			unit: Arc::downgrade(&unit),
			map: generated.map,
		});
		self.scripts = scripts;
		hold_types(&mut self.strays, &self.declarations, &declarations);
		let output = self.execute(&unit, restored, awaits)?;
		let (delta, value): (Value, Value) =
			rune::from_value(output).map_err(|e| Failure::Runtime {
				message: e.to_string(),
				origin: None,
			})?;
		// Publish bindings and declarations only after a successful run. Values
		// are shared handles: mutations on a failed input remain visible.
		// The delta is merged entry by entry, so a binding this input never
		// mentioned keeps its value and its identity untouched.
		self.merge(delta)?;
		release_types(&mut self.strays, &declarations);
		self.declarations = declarations;
		self.names = names;
		Ok(EvalValue::Legacy(value))
	}

	/// Merge one input's published delta into the session's state. Entries the
	/// delta does not name are left exactly as they were, handle included.
	/// The reading half is fallible and happens first; the writing half is a
	/// `BTreeMap` insert, which cannot fail, so the delta is published whole
	/// or not at all.
	fn merge(&mut self, delta: Value) -> std::result::Result<(), Failure> {
		let entries: Vec<(String, Value)> = {
			let object =
				delta
					.borrow_ref::<rune::runtime::Object>()
					.map_err(|e| Failure::Runtime {
						message: e.to_string(),
						origin: None,
					})?;
			object
				.iter()
				.map(|(name, value)| (name.to_string(), value.clone()))
				.collect()
		};
		for (name, value) in entries {
			self.state.insert(name, value);
		}
		Ok(())
	}
	fn compile(
		&self,
		generated: &Generated,
	) -> std::result::Result<(Unit, Vec<rune::ItemBuf>), Failure> {
		let refused = |e: rune::alloc::Error| Failure::Refused(e.to_string());
		let mut sources = Sources::new()
			.with_scripts(&self.scripts)
			.map_err(refused)?;
		sources
			.insert(Source::memory(&generated.text).map_err(|e| Failure::Refused(e.to_string()))?)
			.map_err(|e| Failure::Refused(e.to_string()))?;
		let mut diagnostics = rune::Diagnostics::new();
		let built = rune::prepare(&mut sources)
			.with_context(&self.context)
			.with_diagnostics(&mut diagnostics)
			.build();
		match built {
			Ok(unit) => {
				let scripts = sources.scripts().iter().map(|item| item.try_clone());
				Ok((
					unit,
					scripts
						.collect::<std::result::Result<_, _>>()
						.map_err(refused)?,
				))
			}
			Err(error) => {
				let first = diagnostics.diagnostics().iter().find_map(|d| match d {
					rune::diagnostics::Diagnostic::Fatal(fatal) => {
						fatal.as_compile_error().map(|e| {
							// An offset in a module of an extension is none in the input.
							let own = fatal.source_id() == SourceId::new(0);
							(e.to_string(), own.then(|| e.span().range().start))
						})
					}
					_ => None,
				});
				match first {
					Some((message, offset)) => {
						let origin = offset
							.and_then(|at| generated.map.locate(at))
							.and_then(|(i, o)| self.origin(i, o));
						Err(Failure::Compile { message, origin })
					}
					None => Err(Failure::Compile {
						message: error.to_string(),
						origin: None,
					}),
				}
			}
		}
	}

	/// The object an input receives: only the bindings it may reference,
	/// built before anything runs, so a failure here publishes nothing.
	fn restored(&self, referenced: &BTreeSet<&str>) -> std::result::Result<Value, Failure> {
		let fault = |message: String| Failure::Refused(message);
		let mut object = rune::runtime::Object::with_capacity(referenced.len())
			.map_err(|e| fault(e.to_string()))?;
		for name in referenced {
			let Some(value) = self.state.get(*name) else {
				continue;
			};
			let key = rune::alloc::String::try_from(*name).map_err(|e| fault(e.to_string()))?;
			object
				.insert(key, value.clone())
				.map_err(|e| fault(e.to_string()))?;
		}
		rune::to_value(object).map_err(|e| fault(e.to_string()))
	}
	fn execute(
		&self,
		unit: &Arc<Unit>,
		state: Value,
		awaits: bool,
	) -> std::result::Result<Value, Failure> {
		// A runtime per input. Sharing one across units is what this cut set
		// out to do and cannot: see the record.
		let runtime = Arc::try_new(
			self.context
				.runtime()
				.map_err(|e| Failure::Refused(e.to_string()))?,
		)
		.map_err(|e| Failure::Refused(e.to_string()))?;
		let mut vm = Vm::new(runtime, unit.clone());
		self.lifecycle.begin().map_err(|message| Failure::Runtime {
			message,
			origin: None,
		})?;
		let outcome = if awaits {
			super::execute::drive_async(
				&self.runtime,
				&mut vm,
				["main"],
				(state,),
				self.budget,
				super::execute::WhenInterrupted::Abandon,
			)
		} else {
			super::execute::slice_sync(&mut vm, ["main"], (state,), self.budget)
		};
		match outcome {
			super::execute::Outcome::Complete(value) => Ok(value),
			super::execute::Outcome::Interrupted => Err(Failure::Interrupted),
			super::execute::Outcome::Budget => Err(Failure::Budget(self.budget)),
			super::execute::Outcome::Yielded => Err(Failure::Runtime {
				message: "unexpected yield".into(),
				origin: None,
			}),
			super::execute::Outcome::Failed { error, exhausted } => {
				let mut failure = self.runtime_failure(error);
				// Beside the error, never in place of it.
				if exhausted && let Failure::Runtime { message, .. } = &mut failure {
					message.push_str(&format!(
						"; the budget of {} instructions was exhausted at that point",
						self.budget
					));
				}
				Err(failure)
			}
		}
	}

	/// Every unit that ever ran is retained with its map, so the unit an
	/// error names is found by identity whichever input produced it.
	fn runtime_failure(&self, error: VmError) -> Failure {
		let message = error.to_string();
		let place = error.first_location().and_then(|location| {
			// The unit that raised the error is alive, because the error holds
			// it; an entry whose weak reference no longer upgrades belongs to a
			// unit nothing can call and so cannot be this one.
			let map = self
				.units
				.iter()
				.find(|r| {
					r.unit
						.upgrade()
						.is_some_and(|unit| Arc::ptr_eq(&unit, &location.unit))
				})
				.map(|r| &r.map)?;
			// The innermost place in an input: an error in a module of an
			// extension is placed at the call of it. Only the frames of this
			// unit, since the map is its own.
			let at = error
				.logical_frames()
				.take(1 + location.frames.len())
				.filter_map(|frame| frame.location)
				.find(|at| at.source_id == SourceId::new(0))?;
			map.locate(at.span.range().start)
		});
		let origin = place.and_then(|(input, at)| self.origin(input, at));
		// Prove the name against the call site's retained input, never the
		// caller's input or a display number. Unplaced errors remain untouched.
		let named = place
			.and_then(|(input, at)| self.inputs.get(input.checked_sub(1)?)?.source(at))
			.and_then(|(source, _)| crate::method::named(&error, source));
		let message = named.unwrap_or(message);
		Failure::Runtime { message, origin }
	}

	fn compile_failure(&self, message: String, at: Option<(usize, At)>) -> Failure {
		let origin = at.and_then(|(i, o)| self.origin(i, o));
		Failure::Compile { message, origin }
	}
	fn refused_at(&self, message: &str, input: usize, at: impl Into<At>) -> Failure {
		match self.origin(input, at.into()) {
			Some(o) => Failure::Refused(format!("{message} ({})", o.place())),
			None => Failure::Refused(message.to_owned()),
		}
	}
	/// Line and column of a byte offset in a retained input.
	fn origin(&self, input: usize, at: At) -> Option<Origin> {
		let (text, file) = self.inputs.get(input.checked_sub(1)?)?.source(at)?;
		let (line, column, line_text) = position(text, at.offset);
		Some(Origin {
			input,
			number: self.input_number(input),
			line,
			column,
			text: line_text,
			file: file.map(str::to_owned),
		})
	}
}
fn struct_fields(item: &ast::ItemStruct, source: &str) -> Vec<String> {
	match &item.body {
		ast::Fields::Named(braced) => braced
			.iter()
			.map(|(field, _)| source[field.name.span().range()].to_owned())
			.collect(),
		_ => Vec::new(),
	}
}
fn valid_name(name: &str) -> std::result::Result<(), String> {
	if name == "main" || name.starts_with("__rnx_") {
		return Err(format!("`{name}` is reserved by the session"));
	}
	Ok(())
}
fn bindings(
	pat: &ast::Pat,
	source: &str,
	names: &mut BTreeSet<String>,
) -> std::result::Result<(), String> {
	match pat {
		ast::Pat::Path(p)
			if p.path.global.is_none() && p.path.rest.is_empty() && p.path.trailing.is_none() =>
		{
			if let ast::PathSegment::Ident(ident) = &p.path.first {
				let name = &source[ident.span().range()];
				valid_name(name)?;
				names.insert(name.into());
			} else {
				return Err("unsupported binding path".into());
			}
		}
		ast::Pat::Tuple(p) => {
			for (pat, _) in p.items.iter() {
				bindings(pat, source, names)?;
			}
		}
		ast::Pat::Vec(p) => {
			for (pat, _) in p.items.iter() {
				bindings(pat, source, names)?;
			}
		}
		ast::Pat::Object(p) => {
			for (pat, _) in p.items.iter() {
				bindings(pat, source, names)?;
			}
		}
		ast::Pat::Binding(p) => bindings(&p.pat, source, names)?,
		ast::Pat::Ignore(_) | ast::Pat::Rest(_) | ast::Pat::Lit(_) => (),
		_ => return Err("unsupported binding pattern".into()),
	}
	Ok(())
}

/// The spike's session checks, kept as the regression floor for the
/// session rules. `render` is the session formatter.
pub fn checks() -> Result<()> {
	let render = |v: &Value| super::format::render(v, None, &super::format::Limits::default());
	let mut context = Context::with_default_modules()?;
	super::install_core(&mut context)?;
	super::fs::install(&mut context)?;
	let mut session = Session::new(context)?;
	for (input, expected) in [
		(
			"let (x, y) = (2, 3); let shared = [1]; let effects = []; fn f() { 10 } struct Boxed { value } let old = f; let c = || f() + shared[0]; let b = Boxed { value: 7 }; x + y",
			"5",
		),
		(
			"effects.push(1); fn f() { 20 } (old(), f(), c(), b.value, b is Boxed)",
			"(10, 20, 11, 7, true)",
		),
		(
			"let x = x + 5; let [left, right] = [8,9]; let #{a: renamed} = #{a: 4}; (x,y,left,right,renamed,effects.len())",
			"(7, 3, 8, 9, 4, 1)",
		),
	] {
		let value = session.eval(input)?;
		let actual = render(&value);
		assert_eq!(actual, expected);
		println!("session: {actual}");
	}
	assert!(session.eval("fn f() { 99 } let broken = ;").is_err());
	assert!(
		session
			.eval("shared.push(2); let x = 99; let new_name = 1; panic!(\"partial\");")
			.is_err()
	);
	assert!(session.eval("new_name").is_err());
	let value = session.eval("(x, shared, f(), effects.len())")?;
	assert_eq!(render(&value), "(7, [1, 2], 20, 1)");
	println!("after compile/runtime failures: {}", render(&value));
	assert!(session.eval("struct Boxed { other }").is_err());
	println!("changed type declaration: refused until reset");
	session.set_budget(2_000_000);
	let error = session.eval("while true {} ").unwrap_err();
	assert!(matches!(error, Failure::Budget(_)));
	println!("infinite loop: {error}");
	assert_eq!(render(&session.eval("x")?), "7");
	let effect_path = std::env::temp_dir().join(format!(
		"rnx-effect-{}-{}",
		std::process::id(),
		std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)?
			.as_nanos()
	));
	let quoted = serde_json::to_string(&effect_path.to_string_lossy())?;
	assert!(
		session
			.eval(&format!(
				"fs::write_new({quoted}, \"once\")?; panic!(\"after external write\");"
			))
			.is_err()
	);
	assert_eq!(std::fs::read_to_string(&effect_path)?, "once");
	assert_eq!(render(&session.eval("x")?), "7");
	assert_eq!(std::fs::read_to_string(&effect_path)?, "once");
	std::fs::remove_file(effect_path)?;
	println!("external write before runtime failure survives; later input does not replay it");
	let mut context = Context::with_default_modules()?;
	super::install_core(&mut context)?;
	super::fs::install(&mut context)?;
	let mut reset = Session::new(context)?;
	assert!(reset.eval("x").is_err());
	let start = std::time::Instant::now();
	for _ in 0..100 {
		session.eval("let x = x + 1; x")?;
	}
	assert_eq!(render(&session.eval("x")?), "107");
	println!(
		"100 incremental inputs (compile + execute): {:?}",
		start.elapsed()
	);
	Ok(())
}

struct PreparedInput {
	declarations: BTreeMap<String, Declaration>,
	names: BTreeSet<String>,
	referenced: Vec<String>,
	delta_names: Vec<String>,
	number: usize,
	statements: Vec<(String, usize)>,
	result: (String, usize),
	result_is_user: bool,
	delta: String,
}
impl PreparedInput {
	fn generate(&self, awaits: bool) -> Generated {
		let Self {
			declarations,
			referenced,
			statements,
			number,
			result,
			result_is_user,
			delta,
			..
		} = self;
		let mut generated = Generated::new();
		for declaration in declarations.values() {
			generated.mapped(&declaration.source, &declaration.map);
			generated.raw("\n");
		}
		generated.raw(if awaits {
			"pub async fn main(__rnx_state) {\n"
		} else {
			"pub fn main(__rnx_state) {\n"
		});
		for name in referenced {
			generated.raw(&format!("let {name} = __rnx_state[\"{name}\"];\n"));
		}
		for (text, offset) in statements {
			generated.user(text, *number, *offset);
			generated.raw("\n");
		}
		generated.raw("let __rnx_result = (");
		if *result_is_user {
			generated.user(&result.0, *number, result.1);
		} else {
			generated.raw(&result.0);
		}
		generated.raw(");\n(#{");
		generated.raw(delta);
		generated.raw("}, __rnx_result)\n}");
		generated
	}
}

/// Why another declaration of the name of `kept` is refused, if it is. A value of
/// a type in `kept` may be alive, and its fields are found by the type's path. A
/// module or a function may gain types; a struct or enum is what it was.
fn changed_type(kept: &Declaration, kind: &str, types: &modules::Types) -> Option<String> {
	let lost = kept
		.types
		.iter()
		.find(|(path, shape)| types.get(*path) != Some(*shape));
	let gained = matches!(kind, "struct" | "enum")
		.then(|| {
			types
				.iter()
				.find(|(path, _)| !kept.types.contains_key(*path))
		})
		.flatten();
	let (path, shape) = lost.or(gained)?;
	Some(changed_shape(path, shape))
}

/// The same for a type of an input that ran and failed. It may be missing here,
/// since nothing declares it, but it may not become another type.
fn changed_stray(strays: &modules::Types, types: &modules::Types) -> Option<String> {
	types.iter().find_map(|(path, shape)| {
		let stray = strays.get(path)?;
		(stray != shape).then(|| changed_shape(path, stray))
	})
}

/// `shape` is the older one: the new declaration may be of any kind.
fn changed_shape(path: &str, shape: &modules::Shape) -> String {
	if shape.inside {
		format!("`{path}` was declared with a type in its body; :reset before redeclaring it")
	} else {
		format!("`{path}` is a type whose shape changed; :reset before redeclaring it")
	}
}

/// Before an input runs: remember the types that it adds, since it can store a
/// value of one and fail after that.
fn hold_types(
	strays: &mut modules::Types,
	kept: &BTreeMap<String, Declaration>,
	proposed: &BTreeMap<String, Declaration>,
) {
	for (name, declaration) in proposed {
		let before = kept.get(name).map(|kept| &kept.types);
		for (path, shape) in &declaration.types {
			if before.is_none_or(|types| !types.contains_key(path)) {
				strays.insert(path.clone(), shape.clone());
			}
		}
	}
}

/// After it succeeded: its declarations hold their types from now on.
fn release_types(strays: &mut modules::Types, declared: &BTreeMap<String, Declaration>) {
	strays.retain(|path, _| !declared.values().any(|d| d.types.contains_key(path)));
}

/// What a session holds when an input is prepared.
struct Held<'a> {
	declarations: &'a BTreeMap<String, Declaration>,
	strays: &'a modules::Types,
	names: &'a BTreeSet<String>,
}

fn prepare_input(
	input: &str,
	number: usize,
	held: &Held<'_>,
	mut modules: modules::Modules,
	compile_failure: impl Fn(String, Option<(usize, usize)>) -> Failure,
	refused_at: impl Fn(&str, usize, usize) -> Failure,
) -> std::result::Result<PreparedInput, Failure> {
	let &Held {
		declarations,
		strays,
		names: existing_names,
	} = held;
	// The wrapper is one byte of `{` before the input; wrapped offsets map
	// to input offsets by subtracting it.
	let wrapped = format!("{{{input}\n}}");
	let block: ast::Block =
		rune::parse::parse_all(&wrapped, SourceId::empty(), false).map_err(|e| {
			compile_failure(
				e.to_string(),
				Some((number, e.span().range().start.saturating_sub(1))),
			)
		})?;
	let slice = |span: ast::Span| &wrapped[span.range()];
	let mut declarations: BTreeMap<String, Declaration> = declarations
		.iter()
		.map(|(k, d)| {
			(
				k.clone(),
				Declaration {
					kind: d.kind,
					source: d.source.clone(),
					input: d.input,
					offset: d.offset,
					map: d.map.clone(),
					types: d.types.clone(),
					fields: d.fields.clone(),
				},
			)
		})
		.collect();
	let mut names = existing_names.clone();
	// Statements: (text, offset in input).
	let mut statements: Vec<(String, usize)> = Vec::new();
	let mut result: (String, usize) = ("()".to_owned(), 0);
	let mut result_is_user = false;
	for (index, statement) in block.statements.iter().enumerate() {
		// ItemStruct's derived span omits its closing delimiter in 0.14.1, and
		// in 0.14.2, whose `ast/item_struct.rs` is byte-identical.
		// Use parsed statement boundaries, never a textual brace scanner.
		let start = statement.span().range().start;
		let end = block
			.statements
			.get(index + 1)
			.map(|s| s.span().range().start)
			.unwrap_or(block.close.span().range().start);
		let statement_source = &wrapped[start..end];
		// The body of every input has the same path, so types in statements
		// of two inputs could not be told apart.
		if !matches!(statement, ast::Stmt::Item(..))
			&& modules::inside(statement_source) != modules::Inside::None
		{
			return Err(refused_at(
				"a session accepts a struct or enum as a declaration of its own, not inside of a statement",
				number,
				start - 1,
			));
		}
		match statement {
			ast::Stmt::Item(item, _) => {
				let mut module = None;
				let (name, is_type, kind, fields) = match item {
					ast::Item::Fn(f) => (slice(f.name.span()), false, "function", Vec::new()),
					// record 0150: a const is a retained, non-type
					// declaration, like a function
					ast::Item::Const(c) => (slice(c.name.span()), false, "const", Vec::new()),
					ast::Item::Struct(s) => (
						slice(s.ident.span()),
						true,
						"struct",
						struct_fields(s, &wrapped),
					),
					ast::Item::Enum(e) => (slice(e.name.span()), true, "enum", Vec::new()),
					ast::Item::Mod(m) => {
						// read before this, with its files in place
						module = modules.remove(&(item.span().range().start - 1));
						(slice(m.name.span()), false, "module", Vec::new())
					}
					_ => {
						return Err(refused_at(
							"a session accepts fn, const, struct, enum, and mod declarations; imports, macro declarations, and impl blocks work in files and modules",
							number,
							start - 1,
						));
					}
				};
				valid_name(name).map_err(Failure::Refused)?;
				let trimmed = statement_source.trim_end();
				let leading = statement_source.len() - statement_source.trim_start().len();
				let offset = start + leading - 1;
				if module.is_none() && modules::inside(trimmed) == modules::Inside::Unplaced {
					return Err(refused_at(modules::UNPLACED, number, start - 1));
				}
				let Module { source, map, types } = module.unwrap_or_else(|| {
					Module::plain(name, trimmed.trim_start(), is_type, number, offset)
				});
				if let Some(changed) = declarations
					.get(name)
					.and_then(|kept| changed_type(kept, kind, &types))
					.or_else(|| changed_stray(strays, &types))
				{
					return Err(refused_at(&changed, number, start - 1));
				}
				declarations.insert(
					name.to_owned(),
					Declaration {
						kind,
						source,
						input: number,
						offset,
						map,
						types,
						fields,
					},
				);
			}
			ast::Stmt::Local(local) => {
				bindings(&local.pat, &wrapped, &mut names).map_err(Failure::Refused)?;
				statements.push((statement_source.to_owned(), start - 1));
			}
			ast::Stmt::Expr(expr) if index + 1 == block.statements.len() => {
				result = (slice(expr.span()).to_owned(), expr.span().range().start - 1);
				result_is_user = true;
			}
			ast::Stmt::Semi(_) | ast::Stmt::Expr(_) => {
				let mut text = statement_source.to_owned();
				if matches!(statement, ast::Stmt::Expr(_)) {
					text.push(';');
				}
				statements.push((text, start - 1));
			}
			_ => return Err(refused_at("unsupported statement", number, start - 1)),
		}
	}
	// Restore only what this input may reference, so the prelude follows
	// the input rather than the session.
	let referenced = mentioned(input, existing_names);
	// Publish a delta: the names this input restored, which it may have
	// reassigned, and the names it declared. A name it never mentioned is
	// absent, and the session leaves its entry, and its identity, alone.
	let declared: Vec<&str> = names
		.iter()
		.filter(|name| !existing_names.contains(*name))
		.map(String::as_str)
		.collect();
	let delta = referenced
		.iter()
		.copied()
		.chain(declared)
		.collect::<BTreeSet<&str>>()
		.into_iter()
		.collect::<Vec<_>>()
		.join(",");
	// Record 0032: the wrapper is `async` only for an input that needs
	// one, so every other input keeps the wrapper, the path and the
	// slices it always had. Which one an input needs is asked of the
	// compiler rather than guessed from the text — a string holding
	// `.await` is not an await, and `select` awaits without writing the
	// word — because Rune refuses both outside an async function. The
	// synchronous wrapper is compiled first; a refusal sends the input to
	// the async wrapper, and that attempt's outcome is the input's,
	// success or failure, so an input that awaits and is also wrong is
	// told what is wrong with it rather than that it awaited.

	let referenced = referenced.into_iter().map(str::to_owned).collect();
	let delta_names = delta
		.split(',')
		.filter(|s| !s.is_empty())
		.map(str::to_owned)
		.collect();
	Ok(PreparedInput {
		declarations,
		names,
		referenced,
		delta_names,
		number,
		statements,
		result,
		result_is_user,
		delta,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn context() -> Context {
		let mut context = Context::with_default_modules().unwrap();
		crate::install_core(&mut context).unwrap();
		crate::fs::install(&mut context).unwrap();
		context
	}

	#[test]
	fn incomplete_inputs_are_the_closed_list() {
		for input in [
			"fn f() {",
			"fn f() {\n  let a = 1;",
			"let xs = [",
			"let x =",
			"let x = \"unterminated",
			"let x = 1; /* open comment",
			"foo(",
			"if x {",
			"let t = (1,",
			"let o = #{a: 1,",
			// A `let` needs its `;` in Rune; without it the parser wants more.
			"let s = \"closed\"",
			// A trailing line comment doesn't finish an open block (0134's
			// examples pasted line by line).
			"fn f() {\n  let a = 1;  // note",
			"fn f() {\n  let a = 1; // note\n",
			// Record 0144: a macro call open at the end (Rune reports it at
			// the opening delimiter, not the end).
			"pub fn run(args) {\n    println!(\"{} and {}\",",
			"pub fn run(args) {\n    println!(\"{} and {}\",\n        1, 2",
			"println!(\"{}\",",
			"fn f() {\n    let s = format!(\"{}\",\n        1",
			"fn f() {\n    let v = vec![1,\n        2",
			"m!{ 1,",
			"fn f() {\n    foo(format!(\"{}\",",
			"fn f() {\n    println!(\"{}\", // the argument follows",
			"fn f() {\n    println!(\"unterminated",
			"println!([1, 2], {3},",
			// Record 0150: the same after a block-ended statement, where Rune
			// puts the zero-width error one token inside the delimiter
			"fn f() {\n    for r in [1] { r; }\n    println!(\"{} a\",",
			"fn f() {\n    if true { 1; }\n    println!(\"{} a\",",
			"fn f() {\n    while false { }\n    println!(\"{} a\",",
			"fn f() {\n    loop { break; }\n    println!(\"{} a\",",
			"fn f() {\n    { 1; }\n    println!(\"{} a\",",
			"fn f() {\n    for r in [1] { r; }\n    let s = format!(\"{}\",",
			"fn f() {\n    if true { 1; }\n    let v = vec![1,",
			"fn f() {\n    while false { }\n    println!{ 1,",
			"fn f() {\n    for r in [1] { r; }\n    println!(\n        \"{} a\",",
			"fn f() {\n    for r in [1] { r; }\n    foo(format!(\"{}\",",
		] {
			assert_eq!(completeness(input), Completeness::Incomplete, "{input:?}");
		}
	}

	#[test]
	fn complete_inputs_include_invalid_ones() {
		for input in [
			"let x = ;",
			"foo())",
			"foo \"abc\"",
			"let a = 1; let b = 2;",
			"fn f() { 1 }",
			"x + 1",
			"struct S { a }",
			"[1, 2, 3]",
			"let = 5;",
			"1 +* 2;",
			// Trivia after a real error doesn't hide it.
			"let x = ; // note",
			// Record 0144: macro calls that close, or a real error first.
			"println!(\"a {}\", 1);",
			"fn f() {\n    println!(\"a {}\",\n        1);\n}",
			"println!(\"a\"));",
			"println!(\"a\"];",
			"let = 1; println!(",
			// nested mismatches of every kind are real errors
			"println!([1}",
			"println!([1)",
			"println!({1]",
			"println!({1)",
			"println!((1]",
			"println!((1}",
			// Record 0150: after a block-ended statement, still complete: a
			// finished call, an extra closer, every mismatched closer, a
			// real error before the call
			"fn f() {\n    for r in [1] { r; }\n    println!(\"{} a\",\n        1);\n}",
			"fn f() {\n    for r in [1] { r; }\n    println!(\"a\"));",
			"fn f() {\n    for r in [1] { r; }\n    println!([1}",
			"fn f() {\n    for r in [1] { r; }\n    println!([1)",
			"fn f() {\n    for r in [1] { r; }\n    println!({1]",
			"fn f() {\n    for r in [1] { r; }\n    println!({1)",
			"fn f() {\n    for r in [1] { r; }\n    println!((1]",
			"fn f() {\n    for r in [1] { r; }\n    println!((1}",
			"fn f() {\n    for r in [1] { r; }\n    let = 1; println!(",
		] {
			assert_eq!(completeness(input), Completeness::Complete, "{input:?}");
		}
	}

	#[test]
	fn compile_error_maps_to_the_typed_line_and_column() {
		let mut session = Session::new(context()).unwrap();
		let failure = session
			.eval("let a = 1;\nlet b = +* 2;\nlet c = 3;")
			.unwrap_err();
		match failure {
			Failure::Compile {
				origin: Some(o), ..
			} => {
				assert_eq!((o.input, o.line, o.column), (1, 2, 9));
				assert_eq!(o.text, "let b = +* 2;");
			}
			other => panic!("{other:?}"),
		}
	}

	#[test]
	fn runtime_error_in_an_older_definition_reports_that_input() {
		let mut session = Session::new(context()).unwrap();
		session
			.eval("fn boom(x) {\n  panic!(\"bad {}\", x)\n}")
			.unwrap();
		session.eval("let y = 2;").unwrap();
		let failure = session.eval("boom(y)").unwrap_err();
		match failure {
			Failure::Runtime {
				message,
				origin: Some(o),
			} => {
				assert!(message.contains("bad 2"), "{message}");
				assert_eq!((o.input, o.line, o.column), (1, 2, 3));
				assert_eq!(o.text, "  panic!(\"bad {}\", x)");
			}
			other => panic!("{other:?}"),
		}
	}

	#[test]
	fn runtime_error_through_a_retained_closure_reports_the_closure_input() {
		let mut session = Session::new(context()).unwrap();
		session.eval("let c = |v| v.missing_method();").unwrap();
		session.eval("let z = 1;").unwrap();
		let failure = session.eval("c(z)").unwrap_err();
		match failure {
			Failure::Runtime {
				origin: Some(o), ..
			} => assert_eq!((o.input, o.line), (1, 1)),
			other => panic!("{other:?}"),
		}
	}

	#[test]
	fn every_refusal_and_failure_reports_user_text_never_generated_text() {
		let mut session = Session::new(context()).unwrap();
		session.eval("let keep = 1;").unwrap();
		for input in [
			"let x = ;",
			"use std::fmt;",
			"impl Foo { fn f() {} }",
			"macro_rules! m { () => {} }",
			"fn main() { 1 }",
			"let __rnx_x = 1;",
			"let q = 1 / 0;",
			"nonexistent_fn()",
			"let v = [1]; v[9]",
			"panic!(\"p\")",
		] {
			let failure = session.eval(input).unwrap_err();
			let text = failure.to_string();
			assert!(!text.contains("__rnx_state"), "{input}: {text}");
			assert!(!text.contains("not in your input"), "{input}: {text}");
			if let Failure::Compile { origin, .. } | Failure::Runtime { origin, .. } = &failure {
				assert!(origin.is_some(), "{input}: {text}");
			}
		}
		assert_eq!(
			rune::from_value::<i64>(session.eval("keep").unwrap()).unwrap(),
			1
		);
	}

	#[test]
	fn a_closure_retained_by_a_failed_input_still_maps_to_that_input() {
		let mut session = Session::new(context()).unwrap();
		session.eval("let saved = [];").unwrap();
		assert!(
			session
				.eval("saved.push(|| panic!(\"retained failure\")); panic!(\"outer\");")
				.is_err()
		);
		let failure = session.eval("let f = saved[0]; f()").unwrap_err();
		match failure {
			Failure::Runtime {
				message,
				origin: Some(o),
			} => {
				assert!(message.contains("retained failure"), "{message}");
				assert_eq!((o.input, o.line), (2, 1));
			}
			other => panic!("{other:?}"),
		}
	}

	#[test]
	fn over_the_ceiling_refuses_evaluation_but_not_inspection() {
		// A ceiling of one byte: any sample is at or above it, so the latch
		// trips without depending on what the rest of the process allocated.
		let mut session = Session::with_ceiling(context(), 1).unwrap();
		session.eval("let a = 1;").unwrap();
		// Unlatched until a sample says so: the ceiling is not checked during
		// an input, only after one.
		assert!(!session.over_ceiling());
		if crate::memory::ACCOUNTED {
			assert!(session.sample().is_some());
			assert!(session.over_ceiling());
		} else {
			assert!(session.sample().is_none());
			assert!(!session.over_ceiling());
		}
		let result = session.eval("a");
		if crate::memory::ACCOUNTED {
			let failure = result.unwrap_err();
			assert!(
				matches!(failure, Failure::OverCeiling { .. }),
				"{failure:?}"
			);
			// The latch holds without re-testing, and inspection still answers.
			assert!(session.eval("a").is_err());
		} else {
			assert_eq!(rune::from_value::<i64>(result.unwrap()).unwrap(), 1);
			assert!(!session.over_ceiling());
		}
		assert!(session.retained_bytes() > 0);
		assert!(!session.last_generated().is_empty());
	}
}

#[cfg(test)]
mod retention_tests {
	use super::*;

	fn session() -> Session {
		let mut context = Context::with_default_modules().unwrap();
		crate::install_core(&mut context).unwrap();
		crate::fs::install(&mut context).unwrap();
		let mut session = Session::new(context).unwrap();
		session.set_budget(usize::MAX);
		session
	}

	#[test]
	fn a_unit_nothing_can_call_is_released_and_its_entry_pruned() {
		let mut session = session();
		for i in 0..100 {
			session.eval(&format!("let x = {i};")).unwrap();
		}
		// Every unit has been released, the last one included: the session
		// holds only weak references, so a unit dies with the evaluation that
		// made it unless a value keeps it alive. One entry remains, the one
		// the last input registered, and the next input prunes it.
		assert_eq!(session.live_units(), 0, "live units");
		assert_eq!(session.retained_units(), 1, "entries");
	}

	#[test]
	fn a_unit_something_can_still_call_is_kept() {
		let mut session = session();
		for i in 0..20 {
			session.eval(&format!("let c{i} = || {i};")).unwrap();
		}
		// Each closure keeps its own unit reachable, so nothing is pruned.
		assert_eq!(session.live_units(), 20, "live units");
		assert_eq!(session.retained_units(), 20, "entries");
		// Dropping the closures by rebinding releases them again.
		for i in 0..20 {
			session.eval(&format!("let c{i} = 0;")).unwrap();
		}
		assert_eq!(
			session.live_units(),
			0,
			"live units after the closures went"
		);
	}

	#[test]
	fn a_closure_kept_by_a_failed_input_keeps_its_unit_and_its_position() {
		let mut session = session();
		session.eval("let saved = [];").unwrap();
		// The input registers its entry, stores a closure through a shared
		// handle, and then fails. The closure is still callable.
		assert!(
			session
				.eval("saved.push(|| panic!(\"from the failed input\")); panic!(\"outer\");")
				.is_err()
		);
		assert_eq!(
			session.live_units(),
			1,
			"the stored closure should keep the failed input's unit alive"
		);
		let failure = session.eval("let f = saved[0]; f()").unwrap_err();
		match failure {
			Failure::Runtime {
				message,
				origin: Some(origin),
			} => {
				assert!(message.contains("from the failed input"), "{message}");
				assert_eq!(origin.input, 2, "the closure's defining input");
			}
			other => panic!("{other:?}"),
		}
	}

	#[test]
	fn every_ordinary_runtime_error_finds_its_position() {
		let mut session = session();
		session
			.eval("fn thrower() {\n  panic!(\"deep\")\n}")
			.unwrap();
		session.eval("let held = || thrower();").unwrap();
		for input in [
			"panic!(\"here\")",
			"thrower()",
			"held()",
			"let v = []; v[3]",
		] {
			let failure = session.eval(input).unwrap_err();
			match failure {
				Failure::Runtime {
					origin: Some(_), ..
				} => {}
				other => panic!("{input}: no position: {other:?}"),
			}
		}
	}

	#[test]
	fn a_missing_entry_reports_the_position_as_unavailable() {
		let mut session = session();
		session.eval("fn thrower() { panic!(\"x\") }").unwrap();
		session.eval("let held = || thrower();").unwrap();
		// The defensive path: the entry is gone although the unit lives. This
		// cannot happen in ordinary execution, which the test above covers.
		session.units.clear();
		let failure = session.eval("held()").unwrap_err();
		match failure {
			Failure::Runtime { origin: None, .. } => {}
			other => panic!("expected an unavailable position, got {other:?}"),
		}
		assert!(failure_text(&failure).contains("position not in your input"));
	}

	fn failure_text(failure: &Failure) -> String {
		failure.to_string()
	}

	#[test]
	fn a_reset_keeps_the_context_and_empties_the_session() {
		let mut session = session();
		session.eval("let c = || 1;").unwrap();
		session.eval("let d = || 2;").unwrap();
		assert_eq!(session.binding_count(), 2);
		session.reset();
		assert_eq!(session.binding_count(), 0);
		assert_eq!(session.retained_units(), 0);
		// The context survives, so the session still evaluates afterwards.
		assert_eq!(
			rune::from_value::<i64>(session.eval("1 + 1").unwrap()).unwrap(),
			2
		);
	}
}

/// The line and column of a byte offset in `text`, both counted from one,
/// with that line's text. The column counts characters, not bytes, so a
/// line with characters outside ASCII before the offset still reports the
/// column a person would count. Shared with the file runner so the session
/// and `run` report the same place for the same source.
pub fn position(text: &str, offset: usize) -> (usize, usize, String) {
	let offset = offset.min(text.len());
	let line_start = text[..offset].rfind('\n').map(|i| i + 1).unwrap_or(0);
	let line = text[..line_start].matches('\n').count() + 1;
	let column = text[line_start..offset].chars().count() + 1;
	let line_text = text[line_start..].lines().next().unwrap_or("").to_owned();
	(line, column, line_text)
}

/// Every published name an input may reference. Sound over-approximation:
/// identifier tokens wherever they appear, plus the leading identifier of
/// each `{...}` group inside a string literal, because `format!("{x}")`
/// reads `x` without `x` ever being an identifier token. Deliberately not
/// completion's scan, which suppresses strings, comments, and template
/// interpolations; every one of those suppressions would be a defect here.
fn mentioned<'a>(input: &str, published: &'a BTreeSet<String>) -> BTreeSet<&'a str> {
	let mut found = BTreeSet::new();
	if published.is_empty() {
		return found;
	}
	let everything = || {
		published
			.iter()
			.map(String::as_str)
			.collect::<BTreeSet<_>>()
	};
	let mut parser = rune::parse::Parser::new(input, SourceId::empty(), false);
	loop {
		match parser.parse::<ast::Token>() {
			Ok(token) if matches!(token.kind, ast::Kind::Eof) => break,
			Ok(token) => {
				let text = &input[token.span.range()];
				match token.kind {
					ast::Kind::Ident(_) => {
						if let Some(name) = published.get(text) {
							found.insert(name.as_str());
						}
					}
					// A string literal's own text, braces and all. Templates
					// arrive as identifier tokens instead, already covered.
					ast::Kind::Str(_) => {
						// The formatter reads the decoded string, so the scan must
						// too. An escape this decoder does not recognize means the
						// contents are unknown, and an unknown string could name
						// anything: restore everything rather than miss a capture.
						let Some(decoded) = decode(text) else {
							return everything();
						};
						for group in format_captures(&decoded) {
							if let Some(name) = published.get(group) {
								found.insert(name.as_str());
							}
						}
					}
					_ => {}
				}
			}
			// A partial lex still yields what it read; the caller compiles
			// next and reports any real error with a position.
			Err(_) => break,
		}
	}
	found
}
/// A string literal decoded far enough to find its format captures, or
/// `None` when an escape appears that this decoder does not recognize. Rune
/// decodes the literal before the formatter reads it, so `"\\u{7b}x}"` is
/// `{x}` and captures `x`; scanning the raw text would miss it. Rune's own
/// decoder is crate-private, so this one mirrors the escapes its lexer
/// accepts and refuses to guess at anything else.
fn decode(text: &str) -> Option<String> {
	let mut out = String::with_capacity(text.len());
	let mut chars = text.chars();
	while let Some(c) = chars.next() {
		if c != '\\' {
			out.push(c);
			continue;
		}
		match chars.next()? {
			'n' => out.push('\n'),
			'r' => out.push('\r'),
			't' => out.push('\t'),
			'0' => out.push('\0'),
			'\\' => out.push('\\'),
			'\'' => out.push('\''),
			'"' => out.push('"'),
			// Two hex digits, at most 0x7f, as the lexer requires.
			'x' => {
				let mut value = 0u32;
				for _ in 0..2 {
					value = value * 16 + chars.next()?.to_digit(16)?;
				}
				out.push(char::from_u32(value)?);
			}
			// `u{HEX}`, the form that can hide an opening brace.
			'u' => {
				if chars.next()? != '{' {
					return None;
				}
				let mut value = 0u32;
				loop {
					match chars.next()? {
						'}' => break,
						digit => value = value.checked_mul(16)?.checked_add(digit.to_digit(16)?)?,
					}
				}
				out.push(char::from_u32(value)?);
			}
			// An escape this decoder does not know. The caller restores
			// everything rather than miss a capture.
			_ => return None,
		}
	}
	Some(out)
}
/// The name part of each `{...}` group in decoded text: everything from the
/// brace to the first `}` or `:`, which are what end a format argument's
/// name. The caller looks the result up among the published names, so this
/// needs no view on what characters an identifier may contain, and a name
/// like `café` is found without knowing Rune's identifier rules.
fn format_captures(text: &str) -> Vec<&str> {
	let mut names = Vec::new();
	let mut rest = text;
	while let Some(open) = rest.find('{') {
		let after = &rest[open + 1..];
		// `{{` is a literal brace and captures nothing; skipping both is what
		// lets `{{{name}}}`, a literal brace beside a capture, still be seen.
		if after.starts_with('{') {
			rest = &after[1..];
			continue;
		}
		let end = after.find(|c| c == '}' || c == ':').unwrap_or(after.len());
		if end > 0 {
			names.push(&after[..end]);
		}
		rest = &after[end.min(after.len())..];
		if rest.is_empty() {
			break;
		}
		rest = &rest[rest.char_indices().nth(1).map_or(rest.len(), |(i, _)| i)..];
	}
	names
}

#[cfg(test)]
mod prelude_tests {
	use super::*;

	fn session() -> Session {
		let mut context = Context::with_default_modules().unwrap();
		crate::install_core(&mut context).unwrap();
		crate::fs::install(&mut context).unwrap();
		let mut session = Session::new(context).unwrap();
		session.set_budget(usize::MAX);
		session
	}
	fn shown(session: &mut Session, input: &str) -> String {
		let value = session.eval(input).unwrap();
		crate::format::render(
			&value,
			Some(&session.fields()),
			&crate::format::Limits::default(),
		)
	}

	#[test]
	fn the_generated_source_follows_the_input_not_the_session() {
		let mut wide = session();
		for i in 0..100 {
			wide.eval(&format!("let n{i:03} = {i};")).unwrap();
		}
		wide.eval("n000 + n099").unwrap();
		let with_hundred = wide.last_generated().len();

		let mut narrow = session();
		narrow.eval("let n000 = 0;").unwrap();
		narrow.eval("let n099 = 99;").unwrap();
		narrow.eval("n000 + n099").unwrap();
		let with_two = narrow.last_generated().len();

		assert_eq!(
			with_hundred, with_two,
			"the same input generated {with_hundred} bytes against a hundred names \
			 and {with_two} against two"
		);
		// Two restoring lines and a delta of two, whatever the session holds.
		assert_eq!(wide.last_generated().matches("__rnx_state[").count(), 2);
	}

	#[test]
	fn assignment_shadowing_and_destructuring_publish_correctly() {
		let mut session = session();
		session.eval("let a = 1; let b = 2; let c = 3;").unwrap();
		// Assignment to a restored name.
		session.eval("a = 10;").unwrap();
		assert_eq!(shown(&mut session, "a"), "10");
		// Shadowing a restored name.
		session.eval("let b = b + 40;").unwrap();
		assert_eq!(shown(&mut session, "b"), "42");
		// Destructuring, publishing new names.
		session.eval("let [d, e] = [4, 5];").unwrap();
		assert_eq!(shown(&mut session, "(c, d, e)"), "(3, 4, 5)");
		// A name no input has mentioned for many inputs is untouched.
		for _ in 0..20 {
			session.eval("let filler = 0;").unwrap();
		}
		assert_eq!(shown(&mut session, "(a, b, c, d, e)"), "(10, 42, 3, 4, 5)");
	}

	#[test]
	fn aliases_keep_one_shared_handle_across_a_narrowed_prelude() {
		let mut session = session();
		session.eval("let original = [1];").unwrap();
		session.eval("let alias = original;").unwrap();
		// Many inputs that mention neither, so neither is restored.
		for _ in 0..10 {
			session.eval("let other = 0;").unwrap();
		}
		// Mutate through one name, read through the other.
		session.eval("alias.push(2);").unwrap();
		assert_eq!(shown(&mut session, "original"), "[1, 2]");
		session.eval("original.push(3);").unwrap();
		assert_eq!(shown(&mut session, "alias"), "[1, 2, 3]");
	}

	#[test]
	fn a_closure_captures_a_restored_binding_and_keeps_seeing_it() {
		let mut session = session();
		session.eval("let counter = [0];").unwrap();
		session.eval("let bump = || counter.push(1);").unwrap();
		for _ in 0..10 {
			session.eval("let unrelated = 0;").unwrap();
		}
		session.eval("bump(); bump();").unwrap();
		assert_eq!(shown(&mut session, "counter"), "[0, 1, 1]");
	}

	#[test]
	fn a_failed_input_publishes_no_rebinding_and_keeps_its_mutation() {
		let mut session = session();
		session.eval("let shared = [1]; let scalar = 1;").unwrap();
		assert!(
			session
				.eval("shared.push(2); scalar = 99; let fresh = 5; panic!(\"stop\");")
				.is_err()
		);
		// The mutation through the shared handle stands; the rebinding does not.
		assert_eq!(shown(&mut session, "shared"), "[1, 2]");
		assert_eq!(shown(&mut session, "scalar"), "1");
		assert!(session.eval("fresh").is_err());
	}

	#[test]
	fn a_format_capture_restores_the_binding_it_names() {
		let mut session = session();
		session.eval("let captured = 7;").unwrap();
		for _ in 0..10 {
			session.eval("let noise = 0;").unwrap();
		}
		// `captured` appears only inside a string literal, never as an
		// identifier token, and must still be restored.
		assert_eq!(shown(&mut session, "format!(\"{captured}\")"), "\"7\"");
		assert_eq!(
			shown(&mut session, "format!(\"{captured:?} and {captured}\")"),
			"\"7 and 7\""
		);
		session.eval("println!(\"{captured}\");").unwrap();
	}

	#[test]
	fn a_template_interpolation_restores_the_binding_it_names() {
		let mut session = session();
		session.eval("let inside = 3;").unwrap();
		for _ in 0..5 {
			session.eval("let noise = 0;").unwrap();
		}
		assert_eq!(shown(&mut session, "`v ${inside}`"), "\"v 3\"");
	}

	#[test]
	fn the_scan_over_approximates_rather_than_missing_a_name() {
		let published: BTreeSet<String> =
			["a", "b", "unused"].iter().map(|s| s.to_string()).collect();
		// Identifier tokens.
		assert_eq!(mentioned("a + 1", &published), ["a"].into_iter().collect());
		// A format capture inside a string.
		assert_eq!(
			mentioned("format!(\"{b}\")", &published),
			["b"].into_iter().collect()
		);
		// A plain string that merely looks like one: over-approximated, which
		// costs a restoring line and nothing else.
		assert_eq!(
			mentioned("\"{a}\"", &published),
			["a"].into_iter().collect()
		);
		// A comment mentions nothing, because it is not a token.
		assert!(mentioned("// a b unused\n1", &published).is_empty());
		// Nothing published, nothing scanned.
		assert!(mentioned("a + b", &BTreeSet::new()).is_empty());
	}
}

#[cfg(test)]
mod escape_tests {
	use super::*;

	fn published() -> BTreeSet<String> {
		["x", "y"].iter().map(|s| s.to_string()).collect()
	}

	#[test]
	fn a_capture_hidden_behind_an_escape_is_still_found() {
		let published = published();
		// `\u{7b}` decodes to `{`, so the formatter reads `{x}`. Scanning the
		// raw text would see `{7b}` and miss `x`.
		assert_eq!(
			mentioned("format!(\"\\u{7b}x}\")", &published),
			["x"].into_iter().collect()
		);
		// The same through a hex escape.
		assert_eq!(
			mentioned("format!(\"\\x7bx}\")", &published),
			["x"].into_iter().collect()
		);
		// `{{x}}` is a literal `{x}`, not a capture, so nothing is restored.
		assert!(mentioned("format!(\"{{x}}\")", &published).is_empty());
		// `{{{x}}}` is a literal brace beside a real capture of `x`, which the
		// scan must still see.
		assert_eq!(
			mentioned("format!(\"{{{x}}}\")", &published),
			["x"].into_iter().collect()
		);
	}

	#[test]
	fn an_unrecognized_escape_restores_everything() {
		let published = published();
		// `\q` is not an escape Rune's lexer accepts, so what the string holds
		// is unknown; the scan restores every published name rather than risk
		// missing a capture.
		assert_eq!(
			mentioned("format!(\"\\q\")", &published),
			["x", "y"].into_iter().collect()
		);
	}

	#[test]
	fn ordinary_escapes_decode_without_widening() {
		let published = published();
		// A newline escape decodes and names nothing.
		assert!(mentioned("format!(\"a\\nb\")", &published).is_empty());
		// And still finds a real capture beside it.
		assert_eq!(
			mentioned("format!(\"a\\nb {y}\")", &published),
			["y"].into_iter().collect()
		);
	}

	#[test]
	fn the_decoder_matches_the_escapes_the_lexer_accepts() {
		assert_eq!(decode("a\\nb").as_deref(), Some("a\nb"));
		assert_eq!(decode("\\t\\r\\0").as_deref(), Some("\t\r\0"));
		assert_eq!(decode("\\\\").as_deref(), Some("\\"));
		assert_eq!(decode("\\\"").as_deref(), Some("\""));
		assert_eq!(decode("\\x7b").as_deref(), Some("{"));
		assert_eq!(decode("\\u{7b}").as_deref(), Some("{"));
		assert_eq!(decode("\\u{1F4AF}").as_deref(), Some("\u{1F4AF}"));
		// Unknown or malformed: the caller widens rather than guesses.
		assert_eq!(decode("\\q"), None);
		assert_eq!(decode("\\u7b"), None);
		assert_eq!(decode("\\x7"), None);
		assert_eq!(decode("trailing\\"), None);
	}
}

#[cfg(test)]
mod unicode_capture_tests {
	use super::*;

	fn published() -> BTreeSet<String> {
		["café", "a", "ab", "ünïcødé"]
			.iter()
			.map(|s| s.to_string())
			.collect()
	}

	#[test]
	fn a_capture_naming_a_unicode_binding_is_found() {
		let published = published();
		// Written literally.
		assert_eq!(
			mentioned("format!(\"{café}\")", &published),
			["café"].into_iter().collect()
		);
		// Written as an escape, which decodes to the same name.
		assert_eq!(
			mentioned("format!(\"{caf\\u{e9}}\")", &published),
			["café"].into_iter().collect()
		);
		// With a format spec after the name.
		assert_eq!(
			mentioned("format!(\"{café:?}\")", &published),
			["café"].into_iter().collect()
		);
		// A name of nothing but non-ASCII letters.
		assert_eq!(
			mentioned("format!(\"{ünïcødé}\")", &published),
			["ünïcødé"].into_iter().collect()
		);
	}

	#[test]
	fn a_longer_name_is_not_shadowed_by_its_own_prefix() {
		let published = published();
		// `a` is published and is a prefix of `ab`; the capture is `ab`.
		assert_eq!(
			mentioned("format!(\"{ab}\")", &published),
			["ab"].into_iter().collect()
		);
		assert_eq!(
			mentioned("format!(\"{a}\")", &published),
			["a"].into_iter().collect()
		);
	}

	#[test]
	fn a_group_naming_nothing_published_restores_nothing() {
		let published = published();
		assert!(mentioned("format!(\"{0}\")", &published).is_empty());
		assert!(mentioned("format!(\"{}\", 1)", &published).is_empty());
		assert!(mentioned("format!(\"{unknown}\")", &published).is_empty());
	}
}

#[cfg(test)]
mod position_tests {
	use super::position;

	#[test]
	fn a_column_counts_characters_not_bytes() {
		// A tab is one character.
		let text = "fn main() {\n\t\tlet x = ;\n}";
		let offset = text.find(';').unwrap();
		assert_eq!(position(text, offset), (2, 11, "\t\tlet x = ;".to_owned()));
		// Characters outside ASCII count as one each, not as their bytes.
		let text = "fn main() {\n\tlet café = ;\n}";
		let offset = text.find(';').unwrap();
		assert_eq!(position(text, offset), (2, 13, "\tlet café = ;".to_owned()));
	}

	#[test]
	fn an_offset_past_the_end_lands_on_the_last_line() {
		let text = "one\ntwo";
		assert_eq!(position(text, 9999), (2, 4, "two".to_owned()));
	}

	#[test]
	fn the_first_character_is_line_one_column_one() {
		assert_eq!(position("abc", 0), (1, 1, "abc".to_owned()));
	}
}

#[cfg(test)]
mod numbering_tests {
	use super::*;
	fn session() -> Session {
		Session::new(Context::with_default_modules().unwrap()).unwrap()
	}
	#[test]
	fn renumber_preserves_sources_and_labels_retained_closures_by_their_own_numbering() {
		let mut s = session();
		for text in [
			"let x = 7;",
			"let v = [x];",
			"fn kept(n) { n + 1 }",
			"let c = |v| v.missing_method();",
		] {
			s.eval(text).unwrap();
		}
		let sources = s.inputs.clone();
		let generated = s.last_generated().to_owned();
		let retained = s.retained_bytes();
		s.renumber();
		assert_eq!(s.next_number(), 1);
		assert_eq!(s.inputs, sources);
		assert_eq!(s.last_generated(), generated);
		assert_eq!(s.retained_bytes(), retained);
		assert!(s.declaration("kept").is_some());
		assert_eq!(
			crate::format::render(
				&s.binding("v").unwrap(),
				None,
				&crate::format::Limits::default()
			),
			"[7]"
		);
		let failure = s.eval("c(1)").unwrap_err();
		assert!(
			failure.to_string().contains("input 4 of numbering 1"),
			"{failure}"
		);
		if let Failure::Runtime {
			origin: Some(o), ..
		} = failure
		{
			assert_eq!(o.input, 4, "storage index remains unchanged");
		} else {
			panic!("expected located runtime error");
		}
		let failure = s.eval("let x = ;").unwrap_err();
		assert!(failure.to_string().contains("input 2, "), "{failure}");
		assert!(!failure.to_string().contains("numbering"));
	}
	#[test]
	fn repeated_boundaries_and_three_generations_do_not_relabel_old_sources() {
		let mut s = session();
		s.eval("let a = |v| v.missing_method();").unwrap();
		s.renumber();
		s.eval("let b = |v| v.missing_method();").unwrap();
		s.renumber();
		s.eval("let c = |v| v.missing_method();").unwrap();
		for (call, label) in [
			("a(1)", "input 1 of numbering 1"),
			("b(1)", "input 1 of numbering 2"),
			("c(1)", "input 1,"),
		] {
			let e = s.eval(call).unwrap_err();
			assert!(e.to_string().contains(label), "{e}");
		}
		s.renumber();
		s.renumber();
		assert_eq!(s.next_number(), 1);
		let e = s.eval("let broken = ;").unwrap_err();
		assert!(e.to_string().contains("input 1,"), "{e}");
		assert!(!e.to_string().contains("numbering"));
		let e = s.eval("c(1)").unwrap_err();
		assert!(e.to_string().contains("input 1 of numbering 3"), "{e}");
		s.reset();
		assert_eq!(s.next_number(), 1);
		assert_eq!(s.binding_count(), 0);
		assert!(s.numberings.is_empty());
		let e = s.eval("a(1)").unwrap_err();
		assert!(e.to_string().contains("input 1,"), "{e}");
		assert!(!e.to_string().contains("numbering"));
	}
	#[test]
	fn admission_not_success_spends_the_next_number() {
		let mut s = session();
		s.renumber();
		s.renumber();
		let e = s.eval(&"x".repeat(INPUT_CAP + 1)).unwrap_err();
		assert!(matches!(e, Failure::Refused(_)));
		assert_eq!(s.next_number(), 1);
		s.over_ceiling = true;
		assert!(matches!(s.eval("1"), Err(Failure::OverCeiling { .. })));
		assert_eq!(s.next_number(), 1);
		s.over_ceiling = false;
		for text in ["()", "let x = 1;", ":bogus", "let broken = ;"] {
			let before = s.next_number();
			let _ = s.eval(text);
			assert_eq!(s.next_number(), before + 1);
		}
	}
}

#[cfg(test)]
mod method_naming_tests {
	use super::*;
	fn session() -> Session {
		Session::new(Context::with_default_modules().unwrap()).unwrap()
	}
	#[test]
	fn an_unmapped_retained_error_preserves_the_linked_diagnostic_despite_a_caller_decoy() {
		let mut s = session();
		s.eval("let old = |v| v.missing();").unwrap();
		s.units.clear();
		let failure = s.eval("if false { 1.decoy(); } old(1)").unwrap_err();
		match failure {
			Failure::Runtime {
				message,
				origin: None,
			} => {
				assert_eq!(message, "Type `std::i64` has no method named `missing`");
				assert!(!message.contains("decoy"));
			}
			other => panic!("{other:?}"),
		}
	}
	#[test]
	fn the_exhaustion_clause_follows_the_proved_name() {
		let mut s = session();
		// Find the instruction at which the actual VM fault spends the guard.
		// The bounded search tolerates wrapper instruction-count changes.
		let mut found = false;
		for budget in 1..100 {
			s.set_budget(budget);
			let failure = s
				.eval("async { 1 }.await.missing()")
				.unwrap_err()
				.to_string();
			if failure.contains("was exhausted at that point") && failure.contains("no method") {
				assert!(failure.contains(&format!("no method `missing` on `std::i64`; the budget of {budget} instructions was exhausted at that point")), "{failure}");
				found = true;
				break;
			}
		}
		assert!(
			found,
			"no coincident missing-method fault and exhaustion in 1..100"
		);
	}
}

#[cfg(test)]
mod const_tests {
	//! Record 0150: `const` items as session declarations.
	use super::*;
	fn session() -> Session {
		Session::new(Context::with_default_modules().unwrap()).unwrap()
	}
	fn int(v: Value) -> i64 {
		rune::from_value(v).unwrap()
	}

	#[test]
	fn the_exact_u7_prefix_is_incomplete() {
		let text = include_str!("../probes/0150/u7_prefix.rn");
		assert_eq!(completeness(text.trim_end()), Completeness::Incomplete);
	}

	#[test]
	fn a_const_is_retained_and_used_later() {
		let mut s = session();
		s.eval("const GREETING = \"hello\";").unwrap();
		s.eval("const N = 40;").unwrap();
		// at the top level, and inside a function declared later
		assert_eq!(
			rune::from_value::<String>(s.eval("GREETING").unwrap()).unwrap(),
			"hello"
		);
		s.eval("fn more() { N + 2 }").unwrap();
		assert_eq!(int(s.eval("more()").unwrap()), 42);
		// a const using another const
		s.eval("const M = N * 2;").unwrap();
		assert_eq!(int(s.eval("M").unwrap()), 80);
		// inspection reports the recorded kind, whatever the text starts with
		assert_eq!(s.declaration("N").unwrap().0, "const");
		s.eval("pub const P = 1;").unwrap();
		assert_eq!(s.declaration("P").unwrap().0, "const");
		assert_eq!(s.declaration("more").unwrap().0, "function");
		s.eval("pub struct Point { x }").unwrap();
		assert_eq!(s.declaration("Point").unwrap().0, "struct");
		s.eval("enum E { A }").unwrap();
		assert_eq!(s.declaration("E").unwrap().0, "enum");
		// redeclared with a new value: replaced
		s.eval("const N = 1;").unwrap();
		assert_eq!(int(s.eval("more()").unwrap()), 3);
		// :reset clears it
		s.reset();
		assert!(s.declaration("N").is_none());
		assert!(s.eval("N").is_err());
	}

	#[test]
	fn a_failed_const_redeclaration_keeps_the_previous_one_and_errors_keep_their_origin() {
		let mut s = session();
		s.eval("const A = 1;").unwrap();
		s.eval("const C = A + 1;").unwrap();
		assert_eq!(int(s.eval("C").unwrap()), 2);
		// redeclaring A as a string makes the retained C fail to compile
		let e = s.eval("const A = \"x\";").unwrap_err().to_string();
		// the previous, working A (and C) are kept: publication is transactional
		assert_eq!(int(s.eval("A").unwrap()), 1);
		assert_eq!(int(s.eval("C").unwrap()), 2);
		// the error is located in the retained C, at its own origin: input 2,
		// line 1, where `A + 1` starts (column 11), not at the redeclaration
		assert!(e.contains("at input 2, line 1, column 11"), "{e}");
	}

	#[test]
	fn reserved_names_and_type_shapes_still_apply() {
		let mut s = session();
		let e = s.eval("const main = 1;").unwrap_err().to_string();
		assert!(e.contains("reserved"), "{e}");
		let e = s.eval("const __rnx_x = 1;").unwrap_err().to_string();
		assert!(e.contains("reserved"), "{e}");
		// a const may not silently replace a type
		s.eval("struct S { a }").unwrap();
		let e = s.eval("const S = 1;").unwrap_err().to_string();
		assert!(e.contains("is a type whose shape changed"), "{e}");
		// the other item kinds are still refused, with the new message
		for item in ["use std::string::String;", "impl S { fn f(self) {} }"] {
			let e = s.eval(item).unwrap_err().to_string();
			assert!(
				e.contains("a session accepts fn, const, struct, enum, and mod declarations"),
				"{item}: {e}"
			);
		}
	}
}

#[cfg(test)]
mod native_budget_tests {
	use super::Session;
	#[test]
	fn a_sliced_session_never_retries_a_failed_native_iterator() {
		let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
		let observed = calls.clone();
		let mut module = rune::Module::new();
		module
			.function("mark", move || {
				observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
			})
			.build()
			.unwrap();
		let mut context = rune::Context::with_default_modules().unwrap();
		context.install(module).unwrap();
		let mut session = Session::new(context).unwrap();
		session.set_budget(50_000);
		let error = session
			.eval("mark(); (0..).iter().count()")
			.unwrap_err()
			.to_string();
		assert_eq!(
			calls.load(std::sync::atomic::Ordering::SeqCst),
			1,
			"side effect was repeated"
		);
		assert!(error.contains("50000"), "{error}");
		assert!(error.contains("budget"), "{error}");
		session.eval("1 + 1").unwrap();
		assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
	}
}

#[cfg(test)]
pub(crate) mod parity;

#[cfg(test)]
pub(crate) mod host_enrollment;
