//! ADR 0510: a module file beside a session.
//!
//! `mod name;` in an input reads its file once, with the lookup of `run`, and
//! is retained as the inline module `mod name { ... }`. Later inputs compile
//! that text, not the file, so an edited file changes nothing until the
//! declaration is entered again.
use super::*;
use std::path::{Path, PathBuf};

/// The most bytes the files of one input may hold together. Every later input
/// compiles them again, so this is far below the allowance of a program.
const ALLOWANCE: usize = 256 * 1024;
/// How deep modules may nest. A linked directory could otherwise repeat.
const DEPTH: usize = 16;

/// A file that an input read, with the text it had then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ModuleFile {
	pub name: String,
	pub text: String,
}

/// One retained input and the module files it read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Input {
	pub text: String,
	pub files: Vec<ModuleFile>,
}
impl From<&str> for Input {
	fn from(text: &str) -> Self {
		Self {
			text: text.to_owned(),
			files: Vec::new(),
		}
	}
}
impl Input {
	pub fn bytes(&self) -> usize {
		let files = self.files.iter().map(|f| f.name.len() + f.text.len());
		self.text.len() + files.sum::<usize>()
	}
	/// The text that a position is in, and its file's name if it is in one.
	pub fn source(&self, at: At) -> Option<(&str, Option<&str>)> {
		match at.file {
			None => Some((&self.text, None)),
			Some(index) => self
				.files
				.get(index)
				.map(|file| (file.text.as_str(), Some(file.name.as_str()))),
		}
	}
}

/// A byte offset in an input's own text, or in a file it read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct At {
	pub file: Option<usize>,
	pub offset: usize,
}
impl From<usize> for At {
	fn from(offset: usize) -> Self {
		Self { file: None, offset }
	}
}

/// A module declaration with every file it names in place.
pub(super) struct Module {
	pub source: String,
	/// Where each piece of `source` came from.
	pub map: SourceMap,
	/// The structs and enums inside, by path.
	pub types: Types,
}

/// A type that values of a session can have, as it was declared.
#[derive(Clone, PartialEq)]
pub(super) struct Shape {
	/// Its words, see `words`.
	pub source: String,
	/// The source is that of a function, a constant or the `impl` blocks of
	/// one type, with a type somewhere in it. Such a type has a path like
	/// `f::$0::A`, which counts the blocks around it, so any change of the
	/// source can give the path of one type to another.
	pub inside: bool,
}

pub(super) type Types = BTreeMap<String, Shape>;

/// The text that `types` holds.
pub(super) fn bytes(types: &Types) -> usize {
	types
		.iter()
		.map(|(path, shape)| path.len() + shape.source.len())
		.sum()
}

/// The types declared in a body.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Inside {
	None,
	/// Their paths follow from the text around them.
	Placed,
	/// One is in an `impl` block of the body. Its path starts with that of the
	/// receiver, which an import can change while this text stays the same.
	Unplaced,
}

/// Why a type in an `impl` block is refused.
pub(super) const UNPLACED: &str = "a session accepts a type in the body of a method only if the `impl` block names a struct or enum declared beside it in the module; move the type out of the method";

/// Find the structs and enums in `source`. A template's expressions arrive as
/// tokens too. Text that does not lex could hold anything.
pub(super) fn inside(source: &str) -> Inside {
	let mut parser = rune::parse::Parser::new(source, SourceId::empty(), false);
	let mut found = Inside::None;
	let mut depth = 0usize;
	// The depths of the `impl` blocks around a token; one that is still to
	// open has none.
	let mut blocks: Vec<Option<usize>> = Vec::new();
	loop {
		// The end is an error to `parse`, so it is asked for first.
		match parser.is_eof() {
			Ok(true) => return found,
			Ok(false) => (),
			Err(_) => return Inside::Unplaced,
		}
		let Ok(token) = parser.parse::<ast::Token>() else {
			return Inside::Unplaced;
		};
		match token.kind {
			ast::Kind::Impl => blocks.push(None),
			ast::Kind::Struct | ast::Kind::Enum if blocks.is_empty() => found = Inside::Placed,
			ast::Kind::Struct | ast::Kind::Enum => return Inside::Unplaced,
			ast::Kind::Open(delimiter) => {
				depth += 1;
				if delimiter == ast::Delimiter::Brace
					&& let Some(block @ None) = blocks.last_mut()
				{
					*block = Some(depth);
				}
			}
			ast::Kind::Close(_) => {
				if blocks.last() == Some(&Some(depth)) {
					blocks.pop();
				}
				depth = depth.saturating_sub(1);
			}
			_ => (),
		}
	}
}

/// The tokens of a declaration, each with its kind and length. The text alone
/// would not do: a template's literal can spell the tokens of a struct. Spaces,
/// comments and a comma before a closing delimiter do not change a type, and a
/// formatter moves them; `(x,)` and `(x)` differ, but not in the types around
/// them. Text that does not lex is compared as it is.
fn words(source: &str) -> String {
	let mut parser = rune::parse::Parser::new(source, SourceId::empty(), false);
	let mut words = String::new();
	let mut comma = false;
	loop {
		match parser.is_eof() {
			Ok(true) => return words,
			Ok(false) => (),
			Err(_) => return format!("?{source}"),
		}
		let Ok(token) = parser.parse::<ast::Token>() else {
			return format!("?{source}");
		};
		if comma && !matches!(token.kind, ast::Kind::Close(_)) {
			words.push_str(",\n");
		}
		comma = token.kind == ast::Kind::Comma;
		if !comma {
			let text = source.get(token.span.range()).unwrap_or_default();
			let kind = match token.kind {
				// this kind holds its place in the text
				ast::Kind::Number(_) => "Number".to_owned(),
				kind => format!("{kind:?}"),
			};
			words.push_str(&format!("{kind} {} {text}\n", text.len()));
		}
	}
}

impl Module {
	/// Any other declaration: one piece of an input, and at most one type.
	pub fn plain(name: &str, source: &str, is_type: bool, input: usize, offset: usize) -> Self {
		let mut generated = Generated::new();
		generated.user(source, input, offset);
		let mut types = Types::new();
		if is_type || inside(source) != Inside::None {
			types.insert(
				name.to_owned(),
				Shape {
					source: words(source),
					inside: !is_type,
				},
			);
		}
		Self {
			source: generated.text,
			map: generated.map,
			types,
		}
	}
}

/// The modules an input declares, by the byte where each declaration starts.
pub(super) type Modules = BTreeMap<usize, Module>;

/// Read the module files that `input` declares, from `directory`. The files
/// are returned beside a failure too, because its position can be in one.
/// An input that does not parse declares nothing here; the caller reports it.
pub(super) fn read(
	input: &str,
	number: usize,
	directory: &Path,
) -> (Vec<ModuleFile>, std::result::Result<Modules, Fault>) {
	let mut reader = Reader {
		files: Vec::new(),
		loader: crate::program::Loader::with_limit(ALLOWANCE),
		number,
	};
	let modules = reader.input(input, directory);
	(reader.files, modules)
}

/// The text a syntax tree's spans index. `before` bytes of it are not the
/// user's: an input is parsed inside a brace.
#[derive(Clone, Copy)]
struct Text<'a> {
	text: &'a str,
	file: Option<usize>,
	before: usize,
}
impl Text<'_> {
	fn at(&self, offset: usize) -> At {
		At {
			file: self.file,
			offset: offset.saturating_sub(self.before),
		}
	}
}

/// Why the modules of an input could not be read.
pub(super) struct Fault {
	pub message: String,
	pub at: At,
	/// A session's own rule, and not an error in the text.
	pub refused: bool,
}
impl From<(String, At)> for Fault {
	fn from((message, at): (String, At)) -> Self {
		Self {
			message,
			at,
			refused: false,
		}
	}
}

struct Reader {
	files: Vec<ModuleFile>,
	loader: crate::program::Loader,
	number: usize,
}
struct Output {
	generated: Generated,
	types: Types,
}
impl Reader {
	fn input(&mut self, input: &str, directory: &Path) -> std::result::Result<Modules, Fault> {
		let mut modules = Modules::new();
		let wrapped = format!("{{{input}\n}}");
		let Ok(block) = rune::parse::parse_all::<ast::Block>(&wrapped, SourceId::empty(), false)
		else {
			return Ok(modules);
		};
		let text = Text {
			text: &wrapped,
			file: None,
			before: 1,
		};
		for statement in &block.statements {
			if let ast::Stmt::Item(ast::Item::Mod(item), _) = statement {
				let mut out = Output {
					generated: Generated::new(),
					types: Types::new(),
				};
				self.module(item, text, directory, &mut Vec::new(), &mut out)?;
				modules.insert(
					item.span().range().start - 1,
					Module {
						source: out.generated.text,
						map: out.generated.map,
						types: out.types,
					},
				);
			}
		}
		Ok(modules)
	}

	/// Copy a part of a text, remembering where it was.
	fn copy(&self, text: Text<'_>, range: std::ops::Range<usize>, out: &mut Output) {
		if !range.is_empty() {
			let at = text.at(range.start);
			out.generated.user(&text.text[range], self.number, at);
		}
	}

	fn module(
		&mut self,
		item: &ast::ItemMod,
		text: Text<'_>,
		directory: &Path,
		path: &mut Vec<String>,
		out: &mut Output,
	) -> std::result::Result<(), Fault> {
		let span = item.span().range();
		if path.len() == DEPTH {
			return Err((
				format!("modules nest deeper than {DEPTH}"),
				text.at(span.start),
			)
				.into());
		}
		let name = &text.text[item.name.span().range()];
		path.push(name.to_owned());
		match &item.body {
			ast::ItemModBody::InlineBody(body) => {
				let open = body.open.span().range().end;
				let close = body.close.span().range();
				self.copy(text, span.start..open, out);
				self.items(&body.file, text, open..close.start, directory, path, out)?;
				self.copy(text, close, out);
			}
			ast::ItemModBody::EmptyBody(semicolon) => {
				self.copy(text, span.start..semicolon.span().range().start, out);
				let base = path
					.iter()
					.fold(directory.to_owned(), |p, name| p.join(name));
				let (name, body) = self
					.loader
					.module(&base)
					.map_err(|message| (message, text.at(span.start)))?;
				let index = self.files.len();
				self.files.push(ModuleFile {
					name: shown(name, directory),
					text: body.clone(),
				});
				let inner = Text {
					text: &body,
					file: Some(index),
					before: 0,
				};
				let file: ast::File = rune::parse::parse_all(&body, SourceId::empty(), false)
					.map_err(|e| (e.to_string(), inner.at(e.span().range().start)))?;
				out.generated.raw(" {\n");
				self.items(&file, inner, 0..body.len(), directory, path, out)?;
				out.generated.raw("\n}");
			}
			_ => return Err(("unsupported module body".to_owned(), text.at(span.start)).into()),
		}
		path.pop();
		Ok(())
	}

	/// The items of a module, with the modules among them read in turn.
	fn items(
		&mut self,
		file: &ast::File,
		text: Text<'_>,
		range: std::ops::Range<usize>,
		directory: &Path,
		path: &mut Vec<String>,
		out: &mut Output,
	) -> std::result::Result<(), Fault> {
		let mut done = range.start;
		let module = path.join("::");
		let name = |ident: &ast::Ident| &text.text[ident.span().range()];
		// Rune refuses an import of a name that the module declares, so these
		// names mean these types whatever the imports are.
		let declared: BTreeSet<&str> = file
			.items
			.iter()
			.filter_map(|(item, _)| match item {
				ast::Item::Struct(item) => Some(name(&item.ident)),
				ast::Item::Enum(item) => Some(name(&item.name)),
				_ => None,
			})
			.collect();
		for (item, _) in &file.items {
			let mut span = item.span().range();
			let refused = || {
				Err(Fault {
					message: UNPLACED.to_owned(),
					at: text.at(item.span().range().start),
					refused: true,
				})
			};
			let (path, is_inside) = match item {
				ast::Item::Mod(module) => {
					self.copy(text, done..span.start, out);
					self.module(module, text, directory, path, out)?;
					done = span.end;
					continue;
				}
				ast::Item::Struct(item) => {
					// The derived span ends before the delimiter that closes
					// the fields, or before both if there are none.
					span.end = match &item.body {
						ast::Fields::Named(fields) => fields.close.span().range().end,
						ast::Fields::Unnamed(fields) => fields.close.span().range().end,
						_ => span.end,
					};
					(format!("{module}::{}", name(&item.ident)), false)
				}
				ast::Item::Enum(item) => (format!("{module}::{}", name(&item.name)), false),
				ast::Item::Impl(item) => {
					let body = item.open.span().range().end..item.close.span().range().start;
					match inside(&text.text[body]) {
						Inside::None => continue,
						Inside::Placed => (),
						Inside::Unplaced => return refused(),
					}
					let receiver = &text.text[item.path.span().range()];
					if !declared.contains(receiver) {
						return refused();
					}
					(format!("impl {module}::{receiver}"), true)
				}
				_ => match (inside(&text.text[span.clone()]), item) {
					(Inside::None, _) => continue,
					(Inside::Placed, ast::Item::Fn(item)) => {
						(format!("{module}::{}", name(&item.name)), true)
					}
					(Inside::Placed, ast::Item::Const(item)) => {
						(format!("{module}::{}", name(&item.name)), true)
					}
					_ => return refused(),
				},
			};
			out.types
				.entry(path)
				.or_insert(Shape {
					source: String::new(),
					inside: is_inside,
				})
				.source
				.push_str(&words(&text.text[span]));
		}
		self.copy(text, done..range.end, out);
		Ok(())
	}
}

/// A file as a person would name it: from the session's directory.
fn shown(path: PathBuf, directory: &Path) -> String {
	path.strip_prefix(directory)
		.unwrap_or(&path)
		.display()
		.to_string()
}

#[cfg(test)]
mod tests;
