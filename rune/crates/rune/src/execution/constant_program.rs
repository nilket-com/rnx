//! Evaluates a constant as a program of its own, while the program that
//! contains it is being compiled.

use super::{
	code::EFFECT_LOCATION,
	error::{ErrorKind, Refusal},
	execute::{Executor, Failure},
	frontend::Collector,
	heap::{Limits, Store, ValueView, ViewKind, ViewLimits},
	value::{Scalar, Type},
};
use core::{cell::Cell, mem::size_of};

use crate as rune;
use crate::alloc::borrow::TryToOwned;
use crate::alloc::{Box, Vec};
use crate::ast::Span;
use crate::compile::{self, ItemId, Pool};
use crate::hir;
use crate::query::QueryInner;
use crate::runtime::{
	self, ConstBuilder, ConstNodeKind, ConstValue, ConstValueBuf, Inline, TypeHash,
};
use crate::{Context, Diagnostics, Hash, SourceId};

/// The work that one constant may take. The run of the program is not charged.
const WORK: usize = 10_000_000;
/// The work spent on a call in ordinary code before it is left to run there:
/// a short try, and a long one if it did not end.
const CALL_WORK: [usize; 2] = [20_000, 2_000_000];
/// The work spent on all such calls of a program.
const ALL_CALLS_WORK: usize = 40_000_000;
/// The values that one constant may hold, and how deep they may nest.
const VALUES: usize = 65_536;
const DEPTH: usize = 128;
/// The bytes that the values of all constants of a program may take.
const BYTES: usize = 64 << 20;
/// The bytes that one constant may hold at a time while it is evaluated.
const HEAP: usize = 256 << 20;
/// The body of the constant itself. No item has such a hash.
const ENTRY: Hash = Hash::new(1);

/// What the compiler knows about the program around the constant.
#[derive(Clone, Copy)]
pub(crate) struct Around<'a, 'hir> {
	pub(crate) query: &'a QueryInner<'hir>,
	pub(crate) pool: &'a Pool,
	pub(crate) context: &'a Context,
	pub(crate) work: usize,
}

impl<'a, 'hir> Around<'a, 'hir> {
	pub(crate) fn new(query: &'a QueryInner<'hir>, pool: &'a Pool, context: &'a Context) -> Self {
		Self {
			query,
			pool,
			context,
			work: WORK,
		}
	}
}

const UNSUPPORTED: &str = "constant expressions of this form";

fn refused(span: Span, construct: &'static str) -> compile::Error {
	compile::Error::new(span, compile::ErrorKind::ExecutionRefusal { construct })
}

fn message(span: Span, error: impl core::fmt::Display) -> compile::Error {
	compile::Error::msg(span, error)
}

fn fault(span: Span, error: super::error::Error) -> compile::Error {
	message(span, format_args!("{}: {:?}", error.operation, error.kind))
}

/// Evaluates an expression.
pub(crate) fn expression(
	around: Around<'_, '_>,
	source: SourceId,
	exprs: &hir::Exprs<'_>,
	id: hir::ExprId,
) -> compile::Result<ConstValueBuf> {
	let expr = exprs.get(id);
	if let hir::ExprKind::Lit(lit) = expr.kind {
		if let Some(value) = literal(lit).map_err(|e| message(expr.span, e))? {
			return Ok(value);
		}
	}
	let body = hir::Block {
		span: expr.span,
		label: None,
		statements: &[],
		value: Some(id),
		drop: &[],
	};
	block(around, source, exprs, &body)
}

/// Evaluates a block.
pub(crate) fn block(
	around: Around<'_, '_>,
	source: SourceId,
	exprs: &hir::Exprs<'_>,
	block: &hir::Block<'_>,
) -> compile::Result<ConstValueBuf> {
	evaluate(around, source, exprs, block, Vec::new())
}

/// The value of a call in ordinary code. Only a value that stands alone will
/// do: two parts of a larger one can be the same list, and the keys of an
/// object have the order in which the call wrote them.
pub(super) fn known_call(
	mut around: Around<'_, '_>,
	source: SourceId,
	exprs: &hir::Exprs<'_>,
	id: ItemId,
	args: &[hir::ExprId],
	span: Span,
) -> Option<ConstValueBuf> {
	let (bytes, spent) = (&around.query.constant_bytes, &around.query.known_call_work);
	let before = bytes.get();
	let run = |around| {
		let mut values = Vec::try_with_capacity(args.len())?;
		for &argument in args {
			values.try_push(expression(around, source, exprs, argument)?)?;
		}
		// The arguments are gone after the call. Only its value is kept.
		bytes.set(before);
		call(around, source, id, values, span)
	};
	for work in CALL_WORK {
		// A run that ends does not tell what it took, so each try counts whole.
		let total = spent.get() + work;
		if total > ALL_CALLS_WORK {
			return None;
		}
		spent.set(total);
		around.work = work;
		match run(around) {
			Ok(value) if stands_alone(&value) => return Some(value),
			Ok(_) => break,
			Err(error) => match error.into_kind() {
				compile::ErrorKind::ConstBudgetExceeded { .. } => bytes.set(before),
				_ => break,
			},
		}
	}
	bytes.set(before);
	None
}

fn stands_alone(mut value: &ConstValue) -> bool {
	loop {
		if !matches!(value.kind(), ConstNodeKind::Instance { .. }) {
			return !matches!(value.kind(), ConstNodeKind::Object { .. });
		}
		if !matches!(super::constants::option_shape(value), Ok(Some(_))) {
			return false;
		}
		let Some(payload) = value.fields().get(0) else {
			return true;
		};
		value = payload;
	}
}

/// Calls a `const fn` with values that are already known.
fn call(
	around: Around<'_, '_>,
	source: SourceId,
	id: ItemId,
	arguments: Vec<ConstValueBuf>,
	span: Span,
) -> compile::Result<ConstValueBuf> {
	let no_room = || message(span, "no room for the arguments of a constant call");
	let arena = hir::Arena::new();
	let mut exprs = hir::Exprs::new();
	let mut args = arena.alloc_iter(arguments.len()).map_err(|_| no_room())?;
	for index in 0..arguments.len() {
		let kind = hir::ExprKind::Const(Hash::new(index as u64));
		let id = exprs.insert(hir::Expr { span, kind })?;
		args.write(id).map_err(|_| no_room())?;
	}
	let call = hir::ExprCall {
		call: hir::Call::ConstFn { id },
		args: args.finish(),
	};
	let kind = hir::ExprKind::Call(arena.alloc(call).map_err(|_| no_room())?);
	let value = exprs.insert(hir::Expr { span, kind })?;
	let body = hir::Block {
		span,
		label: None,
		statements: &[],
		value: Some(value),
		drop: &[],
	};
	evaluate(around, source, &exprs, &body, arguments)
}

fn literal(lit: hir::Lit<'_>) -> Result<Option<ConstValueBuf>, runtime::RuntimeError> {
	Ok(Some(match lit {
		hir::Lit::Bool(v) => ConstValueBuf::from(Inline::Bool(v)),
		hir::Lit::Signed(v) => ConstValueBuf::from(Inline::Signed(v)),
		hir::Lit::Unsigned(v) => ConstValueBuf::from(Inline::Unsigned(v)),
		hir::Lit::Float(v) => ConstValueBuf::from(Inline::Float(v)),
		hir::Lit::Char(v) => ConstValueBuf::from(Inline::Char(v)),
		hir::Lit::Str(v) => ConstValueBuf::string(v)?,
		_ => return Ok(None),
	}))
}

fn evaluate(
	around: Around<'_, '_>,
	source: SourceId,
	exprs: &hir::Exprs<'_>,
	body: &hir::Block<'_>,
	arguments: Vec<ConstValueBuf>,
) -> compile::Result<ConstValueBuf> {
	let Around {
		query,
		pool,
		context,
		work,
	} = around;
	let (file, span) = (source, body.span);
	let mut collector = Collector::for_constant(arguments);
	let lower = |collector: &mut Collector, hash, source, parts: (&_, &_)| {
		let result = collector.lower_constant_function(hash, source, parts, query, pool, context);
		result.map_err(|error| {
			let at = error.location.map(|at| Span::new(at.start, at.end));
			let error = match error.refusal {
				None | Some(Refusal::FrontendDiagnostic) => collector.compile_error(error, span),
				Some(_) => refused(at.unwrap_or(span), UNSUPPORTED),
			};
			// Only the file of the constant can be pointed at.
			if source == file {
				error
			} else {
				compile::Error::new(span, error.into_kind())
			}
		})
	};
	let entry = hir::ItemFn {
		span,
		args: &[],
		body: *body,
	};
	lower(&mut collector, ENTRY, source, (exprs, &entry))?;
	let mut functions = Vec::new();
	while let Some(hash) = collector.unwritten() {
		let Some(function) = query.constant_function_named(pool, hash) else {
			let Some(item) = pool.item_for_hash(hash) else {
				return Err(refused(span, "constant calls of this function"));
			};
			let item = item.try_to_owned()?;
			return Err(compile::Error::new(
				span,
				compile::ErrorKind::NotConstFn { item },
			));
		};
		let source = function.item_meta.location.source_id;
		functions.try_push((hash, source, function.hir.span))?;
		lower(&mut collector, hash, source, function.parts())?;
	}

	let mut program = collector
		.finish(context, &mut Diagnostics::new())
		.map_err(|error| match error.refusal {
			Some(_) => refused(span, UNSUPPORTED),
			None => fault(span, error),
		})?;
	// Only an effect that is reached matters.
	program.stop_at_effects().map_err(|e| fault(span, e))?;
	let function = program
		.function(ENTRY)
		.ok_or_else(|| message(span, "constant without a body"))?;
	let limits = Limits {
		bytes: HEAP,
		..Limits::default()
	};
	let mut store = Store::new(limits).map_err(|e| fault(span, e))?;
	let mut executor = Executor::new().map_err(|e| fault(span, e))?;
	let root = match executor.invoke(&program, &mut store, function, &[], work) {
		Ok(root) => root,
		Err(failure) if failure.error.location == Some(EFFECT_LOCATION) => {
			return Err(refused(span, "constants with effects"));
		}
		Err(failure) if failure.error.kind == ErrorKind::FuelExhausted => {
			let kind = compile::ErrorKind::ConstBudgetExceeded { budget: work };
			return Err(compile::Error::new(span, kind));
		}
		Err(failure) if failure.error.kind == ErrorKind::StoreCapacity => {
			let text = "The constant takes too much memory, limit is 256 MiB";
			return Err(place(&failure, text, source, span, &functions, pool));
		}
		Err(failure) => {
			let text = failure.message(&program);
			return Err(place(&failure, text, source, span, &functions, pool));
		}
	};
	let limits = ViewLimits {
		nodes: VALUES,
		depth: DEPTH,
	};
	let view = store.root_view(&root, limits);
	let view = view.map_err(|e| fault(span, e))?;
	let mut builder = ConstBuilder::new();
	write(
		&view.root().map_err(|e| fault(span, e))?,
		&mut builder,
		&query.constant_bytes,
		span,
	)?;
	let value = builder.build().map_err(|e| message(span, e))?;
	store
		.root_release(root)
		.map_err(|_| message(span, "the value of a constant was not released"))?;
	Ok(value)
}

/// Puts an error where it happened. Only the file of the constant can be
/// pointed at, so an error in another file is put at the call that led there,
/// with the name of the function that failed.
fn place(
	failure: &Failure,
	text: impl core::fmt::Display,
	source: SourceId,
	span: Span,
	functions: &[(Hash, SourceId, Span)],
	pool: &Pool,
) -> compile::Error {
	let file = source.into_index() as u32;
	let mut inner = None;
	for at in failure.error.location.iter().chain(&failure.call_chain) {
		if at.source != file {
			inner = inner.or(Some(at));
			continue;
		}
		let span = Span::new(at.start, at.end);
		let called = inner.and_then(|at| {
			let holds = |(_, source, span): &&(Hash, SourceId, Span)| {
				source.into_index() as u32 == at.source
					&& (span.start.0..=span.end.0).contains(&at.start)
			};
			// A function can lie in another one.
			let length = |(_, _, span): &&(Hash, SourceId, Span)| span.end.0 - span.start.0;
			let (hash, ..) = functions.iter().filter(holds).min_by_key(length)?;
			pool.item_for_hash(*hash)
		});
		return match called {
			Some(name) => message(span, format_args!("in constant function `{name}`: {text}")),
			None => message(span, text),
		};
	}
	message(span, text)
}

/// Appends a value and everything in it. A string that occurs twice is written
/// twice, so the bytes are counted here and not by the store.
fn write(
	value: &ValueView<'_, '_>,
	builder: &mut ConstBuilder,
	bytes: &Cell<usize>,
	span: Span,
) -> compile::Result<()> {
	let take = |more: usize| match bytes.get().checked_add(more).filter(|n| *n <= BYTES) {
		Some(total) => {
			bytes.set(total);
			Ok(())
		}
		None => Err(message(
			span,
			"The constants of this program are too large, limit is 64 MiB",
		)),
	};
	take(size_of::<ConstNodeKind>())?;
	let too_large = |error: super::error::Error| match error.kind {
		ErrorKind::FormatLimit => message(
			span,
			"Value is too large to be a constant, limit is 65536 values and 128 levels",
		),
		_ => fault(span, error),
	};
	let leaf = |builder: &mut ConstBuilder, kind| -> compile::Result<()> {
		builder.leaf(kind).map_err(|e| message(span, e))
	};
	let instance = |hash, variant_hash, fields: usize| ConstNodeKind::Instance {
		hash,
		variant_hash,
		fields: fields as u32,
	};
	let (kind, children) = match value.kind().map_err(too_large)? {
		ViewKind::Scalar(scalar) => {
			let inline = match scalar {
				Scalar::Unit => Inline::Unit,
				Scalar::Bool(v) => Inline::Bool(v),
				Scalar::I64(v) => Inline::Signed(v),
				Scalar::U64(v) => Inline::Unsigned(v),
				Scalar::F64(v) => Inline::Float(v),
				Scalar::Char(v) => Inline::Char(v),
				Scalar::Ordering(v) => Inline::Ordering(v),
			};
			return leaf(builder, ConstNodeKind::Inline(inline));
		}
		ViewKind::String(text) => {
			take(text.len())?;
			let text = Box::try_from(text)?;
			return leaf(builder, ConstNodeKind::String(text));
		}
		ViewKind::Opaque(Type::Bytes) => {
			let (data, _) = value.byte_prefix(usize::MAX).map_err(too_large)?;
			take(data.len())?;
			return leaf(builder, ConstNodeKind::Bytes(Box::try_from(data)?));
		}
		ViewKind::List {
			tag: Type::Vec,
			len,
		} => (instance(runtime::Vec::HASH, Hash::EMPTY, len), len),
		ViewKind::List {
			tag: Type::Tuple,
			len,
		} => (instance(runtime::OwnedTuple::HASH, Hash::EMPTY, len), len),
		ViewKind::Option { some } => {
			let hash = Option::<runtime::Value>::HASH;
			let variant = Hash::type_hash(if some {
				crate::item!(::std::option::Option::Some)
			} else {
				crate::item!(::std::option::Option::None)
			});
			let fields = usize::from(some);
			(instance(hash, variant, fields), fields)
		}
		ViewKind::Object { len } => {
			let mut keys = Vec::try_with_capacity(len)?;
			for index in 0..len {
				let key = value.field_name(index).map_err(too_large)?;
				take(size_of::<Box<str>>() + key.len())?;
				keys.try_push((Box::<str>::try_from(key)?, index))?;
			}
			keys.sort();
			let mut names = Vec::try_with_capacity(len)?;
			let mut order = Vec::try_with_capacity(len)?;
			for (name, index) in keys {
				names.try_push(name)?;
				order.try_push(index)?;
			}
			let keys = names.try_into_boxed_slice()?;
			let at = builder
				.open(ConstNodeKind::Object { keys })
				.map_err(|e| message(span, e))?;
			for index in order {
				write(
					&value.child(index).map_err(too_large)?,
					builder,
					bytes,
					span,
				)?;
			}
			builder.close(at);
			return Ok(());
		}
		ViewKind::Type(_) => {
			let hash = value.type_value().map_err(too_large)?;
			let hash = hash.ok_or_else(|| message(span, "a type value without a type"))?;
			let value = Inline::Type(runtime::Type::new(hash));
			return leaf(builder, ConstNodeKind::Inline(value));
		}
		_ => {
			let name = value.type_name().map_err(too_large)?;
			return Err(message(
				span,
				format_args!("Type `{name}` can't be converted to a constant value"),
			));
		}
	};
	let at = builder.open(kind).map_err(|e| message(span, e))?;
	for index in 0..children {
		write(
			&value.child(index).map_err(too_large)?,
			builder,
			bytes,
			span,
		)?;
	}
	builder.close(at);
	Ok(())
}

#[cfg(test)]
mod tests;
