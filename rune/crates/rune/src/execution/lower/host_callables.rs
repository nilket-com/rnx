//! A qualified host item resolves once. The resulting function has its original
//! argument contract even when the caller stores it or passes it to script code.
use super::super::{code, error::TypeName};
use super::*;

pub(crate) enum Body {
	Generated(crate::alloc::Box<Function>),
	Intrinsic(u32, u32),
	Operation(Op, u32),
	Sort(u32),
	SortBy,
	Extend,
	SplitOnce,
	TypedCmp(Type),
	TypeOf(Type),
	Debug,
}

/// An empty object. Its capacity, if it is given one, is checked as the one of a
/// vector.
fn object_constructor(arity: u32) -> Result<Function> {
	let at = code::TRANSPARENT_SORT_LOCATION;
	let mut f = Function::new(arity + 1, arity)?;
	if arity != 0 {
		let (args_start, args_len) = f.arguments(&[0])?;
		let function = code::VEC_WITH_CAPACITY;
		f.push(
			Op::Call {
				out: arity,
				function,
				args_start,
				args_len,
			},
			at,
		)?;
		f.push(Op::Release { value: arity }, at)?;
	}
	let (args_start, args_len) = f.arguments(&[])?;
	f.push(
		Op::Record {
			out: arity,
			tag: Type::Object,
			args_start,
			args_len,
		},
		at,
	)?;
	f.push(Op::Return { value: arity }, at)?;
	Ok(f)
}

impl Body {
	pub(in crate::execution) fn function(self) -> Result<Function> {
		let at = code::TRANSPARENT_SORT_LOCATION;
		match self {
			Self::Generated(function) => Ok(crate::alloc::Box::into_inner(function)),
			Self::Intrinsic(id, arity) => native_method_function(id, arity),
			Self::Sort(cmp) => sorting::merge_function(Some(cmp)),
			Self::SortBy => sorting::merge_function(None),
			Self::Extend => sorting::extend_function(),
			Self::SplitOnce => sorting::split_once_function(),
			Self::Operation(op, arity) => {
				let mut f = Function::new(arity + 1, arity)?;
				f.push(op, at)?;
				f.push(Op::Return { value: arity }, at)?;
				Ok(f)
			}
			Self::TypedCmp(tag) | Self::TypeOf(tag) => {
				let cmp = matches!(self, Self::TypedCmp(_));
				let arity = if cmp { 2 } else { 1 };
				let mut f = Function::new(arity + 2, arity)?;
				f.push(
					Op::Literal {
						out: arity,
						value: Value::Type(tag),
					},
					at,
				)?;
				let args: &[u32] = if cmp { &[0, 1, 2] } else { &[0, 1] };
				let (args_start, args_len) = f.arguments(args)?;
				f.push(
					Op::Call {
						out: arity + 1,
						function: if cmp {
							code::QUALIFIED_CMP
						} else {
							code::ANY_TYPE_OF
						},
						args_start,
						args_len,
					},
					at,
				)?;
				f.push(Op::Return { value: arity + 1 }, at)?;
				Ok(f)
			}
			Self::Debug => {
				// Dispatch passes all actual operands to debug_lines.
				let mut f = Function::new(1, 0)?;
				f.push(Op::Return { value: 0 }, at)?;
				Ok(f)
			}
		}
	}
}

impl Lower<'_, '_> {
	/// File boolean builders keep unknown argument types on the pre-effect route.
	pub(super) fn proven_file_bool(&self, id: hir::ExprId, fuel: &mut usize) -> bool {
		use hir::ExprKind as E;
		let Some(left) = fuel.checked_sub(1) else {
			return false;
		};
		*fuel = left;
		let Some(expr) = self.exprs.get_checked(id) else {
			return false;
		};
		match expr.kind {
			E::Lit(hir::Lit::Bool(_)) => true,
			E::Group(inner) => self.proven_file_bool(inner, fuel),
			E::Binary(b) => matches!(
				b.op,
				crate::ast::BinOp::Eq(_)
					| crate::ast::BinOp::Neq(_)
					| crate::ast::BinOp::Lt(_)
					| crate::ast::BinOp::Lte(_)
					| crate::ast::BinOp::Gt(_)
					| crate::ast::BinOp::Gte(_)
					| crate::ast::BinOp::Is(_)
					| crate::ast::BinOp::IsNot(_)
			),
			E::Variable(v) => {
				self.text_init(v)
					.is_some_and(|i| self.proven_file_bool(i, fuel))
					&& self.exprs.expressions().all(|e| {
						let mut target = match e.kind {
							E::Assign(a) => a.lhs,
							E::Binary(b) if b.op.is_assign() => b.lhs,
							_ => return true,
						};
						loop {
							match self.exprs.get_checked(target).map(|e| &e.kind) {
								Some(E::Group(inner)) => {
									if *fuel == 0 {
										return false;
									}
									*fuel -= 1;
									target = *inner;
								}
								Some(E::Variable(w)) => return *w != v,
								Some(_) => return true,
								None => return false,
							}
						}
					})
			}
			_ => false,
		}
	}

	/// A newly admitted path uses the same argument conversion and call-site
	/// diagnostics as a value. Existing specialized calls take this branch only
	/// when their static argument count would previously have refused the site.
	#[cold]
	pub(super) fn call_host_path(
		&mut self,
		call: &hir::ExprCall<'_>,
		out: u32,
		span: Span,
	) -> Result<bool> {
		let hir::Call::Meta { hash } = call.call else {
			return Ok(false);
		};
		if hash == crate::function::object::VEC_EXTEND
			&& self.extends_by_chain(call, Hash::ident("extend"))
		{
			return self.extend_path_by_chain(call, hash, out, span);
		}
		if let Some(function) = crate::function::methods::ByteFunction::named(hash) {
			let (id, arity) = function.intrinsic();
			if arity as usize == call.args.len() {
				if !self.byte_function(function, hash, span)? {
					return Ok(false);
				}
				let args = self.operands(call.args)?;
				let (args_start, args_len) = self.function.arguments(&args)?;
				self.emit(
					Op::Call {
						out,
						function: id,
						args_start,
						args_len,
					},
					span,
				)?;
				return Ok(true);
			}
		}
		if let Some(operation) = self.library_function(hash) {
			if operation.arity() as usize == call.args.len() {
				// The callable binds the program to this registration.
				self.host_callable(hash, span)?;
				let args = self.operands(call.args)?;
				let (args_start, args_len) = self.function.arguments(&args)?;
				self.emit(
					Op::Call {
						out,
						function: operation.id(),
						args_start,
						args_len,
					},
					span,
				)?;
				return Ok(true);
			}
		}
		if let Some(method) = crate::function::text::Method::split_path(hash) {
			if self.call_split_path(call, method, out, span)? {
				return Ok(true);
			}
		}
		let value = self.slot()?;
		if !self.host_value(hash, value, span)? {
			return Ok(false);
		}
		let args = self.operands(call.args)?;
		let (args_start, args_len) = self.function.arguments(&args)?;
		self.emit(
			Op::CallValue {
				out,
				value,
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(true)
	}

	/// The operation of a function that is still the library's own.
	fn library_function(&self, hash: Hash) -> Option<crate::function::library::Operation> {
		crate::function::library::Operation::function(hash)
			.filter(|_| self.context.default_function(hash))
	}

	/// Binds the program to the registration of `function` under `hash`, so that
	/// a runtime with another one is refused before anything runs. False when
	/// the context's own is not the standard one, and in a session.
	fn byte_function(
		&mut self,
		function: crate::function::methods::ByteFunction,
		hash: Hash,
		span: Span,
	) -> Result<bool> {
		if !self.file_locals || !function.certified(self.context) {
			return Ok(false);
		}
		let at = self.location(span);
		let (id, arity) = function.intrinsic();
		let body = code::NativeBody::Intrinsic(id, arity);
		let target = (self.resolve)(Resolve::NativeMethod { hash, body }, at)?;
		self.transaction
			.byte_function(self.context, hash, target)
			.map_err(|e| e.at(at))?;
		Ok(true)
	}

	#[cold]
	pub(super) fn host_count_error(
		&mut self,
		call: &hir::ExprCall<'_>,
		out: u32,
		span: Span,
	) -> Result<()> {
		if self.call_host_path(call, out, span)? {
			Ok(())
		} else {
			Err(self.refused(span, Refusal::Arity))
		}
	}

	#[cold]
	pub(super) fn host_callable(&mut self, hash: Hash, span: Span) -> Result<Option<u32>> {
		self.check_byte_host(hash, span)?;
		Ok(Some(
			if let Some(&id) = self.transaction.callable_ids.get(&hash) {
				id
			} else {
				let Some(handler) = self.context.lookup_function(hash) else {
					return Ok(None);
				};
				let identity = handler.debug_identity();
				let Some((body, receiver)) = self.host_body(hash, span)? else {
					return Ok(None);
				};
				let descriptor = code::HostCallable {
					identity,
					variadic_debug: matches!(body, Body::Debug),
					// Only certified wrapping paths defer the protocol check.
					receiver: receiver.filter(|ty| {
						!ty.builtin_hash().is_some_and(|owner| {
							crate::function::held::takes_any_iterator(self.context, owner, hash)
						})
					}),
				};
				let at = self.location(span);
				let id = (self.resolve)(Resolve::HostCallable(body), at)?;
				self.transaction.register_callable(hash, id, descriptor)?;
				id
			},
		))
	}

	#[cold]
	pub(super) fn host_value(&mut self, hash: Hash, out: u32, span: Span) -> Result<bool> {
		let Some(id) = self.host_callable(hash, span)? else {
			return Ok(false);
		};
		let key = self.slot()?;
		self.emit(
			Op::Literal {
				out: key,
				value: Value::U64(u64::from(id)),
			},
			span,
		)?;
		let (args_start, args_len) = self.function.arguments(&[key])?;
		self.emit(
			Op::Call {
				out,
				function: code::HOST_FUNCTION_CREATE,
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(true)
	}

	fn host_body(&mut self, hash: Hash, span: Span) -> Result<Option<(Body, Option<TypeName>)>> {
		use crate::function::{number, numeric, string_builder};
		use Body::{Intrinsic, Operation};
		if let Some(body) = crate::function::packed::free(self.context, hash) {
			let f = super::packed_values::function(body)?;
			return Ok(Some((
				Body::Generated(crate::alloc::Box::try_new(f).map_err(crate::alloc::Error::from)?),
				None,
			)));
		}
		if let Some(body) = crate::function::collections::constructor(self.context, hash) {
			let f = super::collections::function(body)?;
			let f = crate::alloc::Box::try_new(f).map_err(crate::alloc::Error::from)?;
			return Ok(Some((Body::Generated(f), None)));
		}
		let builtin = match hash {
			crate::hash_in!(crate, ::std::io::dbg)
				if self.context.stdio_dbg() && self.context.formatting() =>
			{
				Some(Body::Debug)
			}
			crate::hash_in!(crate, ::std::io::println)
				if self.context.stdio_println() && self.context.formatting() =>
			{
				Some(Operation(Op::Print { value: 0 }, 1))
			}
			crate::hash_in!(crate, ::std::io::print)
				if self.context.stdio_print() && self.context.formatting() =>
			{
				Some(Intrinsic(code::PRINT_RAW, 1))
			}
			crate::hash_in!(crate, ::std::panic) if self.context.panic() => {
				Some(Operation(Op::Panic { value: 0 }, 1))
			}
			crate::hash_in!(crate, ::std::mem::drop) if self.context.has_default_modules() => {
				Some(Operation(Op::Drop { value: 0 }, 1))
			}
			crate::hash_in!(crate, ::std::clone::clone) if self.context.has_default_modules() => {
				Some(Operation(
					Op::Clone {
						out: 1,
						value: 0,
						mode: CloneMode::Global,
					},
					1,
				))
			}
			_ if self.context.string_copy(hash) == Some(true) => {
				Some(Operation(Op::StringFrom { out: 1, value: 0 }, 1))
			}
			crate::hash_in!(crate, ::std::option::Option::Some)
				if self.context.has_default_modules() =>
			{
				Some(Operation(
					Op::Variant {
						out: 1,
						tag: Type::Option,
						success: true,
						payload: Some(0),
					},
					1,
				))
			}
			crate::hash_in!(crate, ::std::result::Result::Ok)
			| crate::hash_in!(crate, ::std::result::Result::Err)
				if self.context.has_default_modules() =>
			{
				Some(Operation(
					Op::Variant {
						out: 1,
						tag: Type::Result,
						success: hash == crate::hash_in!(crate, ::std::result::Result::Ok),
						payload: Some(0),
					},
					1,
				))
			}
			_ if hash == crate::hash_in!(crate, ::std::iter::once)
				&& self.context.default_function(hash) =>
			{
				Some(Intrinsic(crate::function::held::Operation::Once.id(), 1))
			}
			_ if hash == crate::hash_in!(crate, ::std::iter::empty)
				&& self.context.default_function(hash) =>
			{
				Some(Intrinsic(crate::function::held::Operation::Empty.id(), 0))
			}
			_ if self.context.has_default_modules() && held::generator_state(hash).is_some() => {
				held::generator_state(hash).map(|state| Intrinsic(state.id(), 1))
			}
			_ => None,
		};
		if let Some(body) = builtin {
			let string_arg = self.context.string_copy(hash).is_some()
				|| matches!(
					hash,
					crate::hash_in!(crate, ::std::io::println)
						| crate::hash_in!(crate, ::std::io::print)
						| crate::hash_in!(crate, ::std::panic)
				);
			return Ok(Some((body, string_arg.then_some(TypeName::String))));
		}
		if let Some(operation) = self.library_function(hash) {
			let body = Intrinsic(operation.id(), operation.arity());
			return Ok(Some((body, None)));
		}
		if let Some(function) = crate::function::methods::ByteFunction::named(hash) {
			let (id, arity) = function.intrinsic();
			return Ok(self
				.byte_function(function, hash, span)?
				.then_some((Intrinsic(id, arity), None)));
		}
		if let Some(cap) = vec_constructors::constructor(hash) {
			return Ok(self.context.vec_constructor(cap).then_some((
				Intrinsic(
					if cap {
						code::VEC_WITH_CAPACITY
					} else {
						code::VEC_NEW
					},
					u32::from(cap),
				),
				None,
			)));
		}
		if let Some(op) = string_builder::Operation::constructor(hash) {
			return Ok(self
				.context
				.string_builder(op)
				.then_some((Intrinsic(op.id(), op.arity()), None)));
		}
		if let Some(pair) = numeric::Pair::from_item(hash) {
			return Ok(self.context.numeric_direct(pair).then_some((
				Intrinsic(numeric::Call::direct(pair).id(), pair.method().arity()),
				None,
			)));
		}
		if let Some(pair) = number::Pair::from_item(hash) {
			return Ok((self.context.number_pair(pair)
				&& (pair.method() != number::Method::ToString || self.context.formatting()))
			.then_some((Intrinsic(pair.id(), pair.method().arity()), None)));
		}
		if self.context.any_function(hash) {
			use crate::function::pipeline;
			let body = if hash == pipeline::TYPE_NAME {
				self.check_type_names(span)?;
				Intrinsic(code::ANY_TYPE_NAME, 1)
			} else if hash == pipeline::IS_READABLE {
				Intrinsic(crate::function::variant::Operation::Readable.id(), 1)
			} else if pipeline::any_kind(hash) == Some(true) {
				Body::TypeOf(Type::Struct(self.metatype(span)?))
			} else {
				return Ok(None);
			};
			return Ok(Some((body, None)));
		}
		if self.is_join(hash) {
			let at = self.location(span);
			let maker = (self.resolve)(Resolve::Join, at)?;
			let function = held::call_through(1, maker)?;
			let body = Body::Generated(
				crate::alloc::Box::try_new(function).map_err(crate::alloc::Error::from)?,
			);
			return Ok(Some((body, None)));
		}
		if hash == crate::function::iter_terminal::RANGE {
			self.transaction.iter_range(self.context)?;
			return Ok(Some((
				Intrinsic(crate::function::iter_terminal::Intrinsic::Range.id(), 2),
				None,
			)));
		}
		if let Some(pair) = numeric::Pair::ALL.into_iter().find(|p| {
			p.method() == numeric::Method::Cmp
				&& (p.associated() == hash || p.item() == hash)
				&& self.context.numeric_direct(*p)
		}) {
			use numeric::Pair::*;
			let tag = match pair {
				I64Cmp => Type::I64,
				U64Cmp => Type::U64,
				F64Cmp => Type::F64,
				StringCmp => Type::String,
				_ => return Ok(None),
			};
			return Ok(Some((Body::TypedCmp(tag), None)));
		}
		if let Some(binding) = self.context.host(hash) {
			use crate::function::host::{HostOutputKind as O, HostType};
			let s = binding.signature;
			if self.context.host_is_wait_adapter(hash) {
				if !self.holds_futures() {
					return Ok(None);
				}
				let at = self.location(span);
				let id = self.transaction.host(binding).map_err(|e| e.at(at))?;
				let maker = (self.resolve)(Resolve::HostFuture(id), at)?;
				let function = held::host_starter(u32::from(s.arity), id, maker)?;
				let body = Body::Generated(
					crate::alloc::Box::try_new(function).map_err(crate::alloc::Error::from)?,
				);
				return Ok(Some((body, None)));
			}
			if binding.policy == crate::host::InputPolicy::FileShape
				&& self.file_locals
				&& (self.opaque.is_some() || self.sealed_file && self.context.opaque.file_dispatch)
			{
				let id = self
					.transaction
					.host(binding)
					.map_err(|e| e.at(self.location(span)))?;
				return Ok(Some((Intrinsic(id, u32::from(s.arity)), None)));
			}
			if !s.arguments.contains(&HostType::OpaqueShared)
				&& !matches!(
					s.output,
					O::Direct | O::OpaqueOwned | O::OpaqueResultString | O::ScalarResultNative(_)
				) {
				let id = self
					.transaction
					.host(binding)
					.map_err(|e| e.at(self.location(span)))?;
				return Ok(Some((Intrinsic(id, u32::from(s.arity)), None)));
			}
			return Ok(None);
		}
		if let Some(target) = crate::function::text::parse::Target::from_path(hash) {
			return Ok(self
				.context
				.numeric_string_parse(target)
				.then_some((Intrinsic(target.id(), 1), Some(TypeName::String))));
		}
		self.associated_host_body(hash, span)
	}

	fn associated_host_body(
		&mut self,
		hash: Hash,
		span: Span,
	) -> Result<Option<(Body, Option<TypeName>)>> {
		use crate::function::{iter::Name, object, text, variant};
		let Some(item) = self
			.context
			.lookup_meta_by_hash(hash)
			.find_map(|m| match m.kind {
				crate::compile::meta::Kind::Function {
					associated: Some(crate::compile::meta::AssociatedKind::Instance(_)),
					..
				} => m.item.as_deref(),
				_ => None,
			})
		else {
			return Ok(None);
		};
		let Some(parent) = item.parent() else {
			return Ok(None);
		};
		let Some(name) = item.last().and_then(|n| n.as_str()) else {
			return Ok(None);
		};
		let key = Hash::ident(name);
		let named_owner = Hash::type_hash(parent);
		use crate::function::iter_terminal::Terminal;
		let Some(ty) = [
			TypeName::Vec,
			TypeName::Tuple,
			TypeName::Range,
			TypeName::RangeFrom,
			TypeName::RangeInclusive,
			TypeName::RangeFull,
			TypeName::RangeTo,
			TypeName::RangeToInclusive,
			TypeName::Function,
			TypeName::Bool,
			TypeName::Char,
			TypeName::Ordering,
			TypeName::Type,
			TypeName::String,
			TypeName::Object,
			TypeName::Option,
			TypeName::Result,
			TypeName::VecIter,
			TypeName::ObjectIter,
			TypeName::ObjectKeys,
			TypeName::ObjectValues,
			TypeName::OptionIter,
			TypeName::RangeIter,
			TypeName::UnsignedRangeIter,
			TypeName::CharRangeIter,
			TypeName::RangeInclusiveIter,
			TypeName::UnsignedRangeInclusiveIter,
			TypeName::CharRangeInclusiveIter,
			TypeName::RangeFromIter,
			TypeName::UnsignedRangeFromIter,
			TypeName::CharRangeFromIter,
			TypeName::Chars,
			TypeName::StringSplit,
			TypeName::CharSplit,
			TypeName::FunctionSplit,
			TypeName::I64,
			TypeName::U64,
			TypeName::F64,
			TypeName::Bytes,
			TypeName::Skip,
			TypeName::Take,
			TypeName::Map,
			TypeName::Filter,
			TypeName::FilterMap,
			TypeName::FlatMap,
			TypeName::Enumerate,
			TypeName::Chain,
			TypeName::Rev,
			TypeName::Peekable,
			TypeName::Once,
			TypeName::Empty,
			TypeName::Array,
			TypeName::ArrayIter,
			TypeName::Snapshot,
			TypeName::HashMap,
			TypeName::HashSet,
			TypeName::VecDeque,
			TypeName::HashMapIter,
			TypeName::HashMapKeys,
			TypeName::HashMapValues,
			TypeName::HashSetIter,
			TypeName::Difference,
			TypeName::Intersection,
			TypeName::Union,
			TypeName::VecDequeIter,
			TypeName::GeneratorIter,
			TypeName::Generator,
			TypeName::GeneratorState,
			TypeName::ControlFlow,
			TypeName::Stream,
		]
		.into_iter()
		.find(|t| {
			t.builtin_hash().is_some_and(|owner| {
				(owner == named_owner
					|| self
						.context
						.lookup_meta_by_hash(owner)
						.any(|m| m.item.as_deref() == Some(parent)))
					&& (Hash::associated_function(owner, key) == hash
						|| (name == "collect"
							&& crate::function::collections::collect_path(owner, hash).is_some())
						|| Terminal::ALL
							.into_iter()
							.any(|term| Hash::associated_function(owner, term.hash()) == hash))
			})
		}) else {
			return Ok(None);
		};
		let owner = ty
			.builtin_hash()
			.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "associated receiver"))?;
		let iterator = matches!(
			ty,
			TypeName::VecIter
				| TypeName::HashMapIter
				| TypeName::HashMapKeys
				| TypeName::HashMapValues
				| TypeName::HashSetIter
				| TypeName::Difference
				| TypeName::Intersection
				| TypeName::Union
				| TypeName::VecDequeIter
				| TypeName::ObjectIter
				| TypeName::ObjectKeys
				| TypeName::ObjectValues
				| TypeName::OptionIter
				| TypeName::RangeIter
				| TypeName::UnsignedRangeIter
				| TypeName::CharRangeIter
				| TypeName::RangeInclusiveIter
				| TypeName::UnsignedRangeInclusiveIter
				| TypeName::CharRangeInclusiveIter
				| TypeName::RangeFromIter
				| TypeName::UnsignedRangeFromIter
				| TypeName::CharRangeFromIter
				| TypeName::Chars
				| TypeName::CharSplit
				| TypeName::FunctionSplit
				| TypeName::StringSplit
		);
		let adapter = matches!(
			ty,
			TypeName::Skip
				| TypeName::Take
				| TypeName::Map
				| TypeName::Filter
				| TypeName::FilterMap
				| TypeName::FlatMap
				| TypeName::Enumerate
				| TypeName::Chain
				| TypeName::Rev
				| TypeName::Peekable
				| TypeName::Once
				| TypeName::Empty
				| TypeName::GeneratorIter
		);
		// The library's own `into_iter` gives back whatever it gets.
		if name == "into_iter"
			&& crate::function::held::takes_any_iterator(self.context, owner, hash)
		{
			return Ok(Some((
				Body::Operation(Op::Copy { out: 1, value: 0 }, 1),
				None,
			)));
		}
		if ty.default_size_hint() && name == "size_hint" && self.context.default_function(hash) {
			let op = crate::function::held::Operation::DefaultHint;
			return Ok(Some((Body::Intrinsic(op.id(), op.arity()), None)));
		}
		if name == "rev" && crate::function::held::takes_any_iterator(self.context, owner, hash) {
			let op = crate::function::held::Operation::ReversePath;
			return Ok(Some((Body::Intrinsic(op.id(), op.arity()), None)));
		}
		if iterator || adapter {
			use crate::function::iter_terminal::{Closure, Terminal};
			if let Some(method) = crate::function::collections::collect_path(owner, hash) {
				return self.dispatched_body((ty, owner), method, span);
			}
			let end = Terminal::ALL
				.into_iter()
				.filter(|t| match t {
					Terminal::Collect(_) | Terminal::Sum(_) | Terminal::Product(_) => true,
					Terminal::Skip | Terminal::Take => false,
					_ => iterator,
				})
				.find(|t| Hash::associated_function(owner, t.hash()) == hash)
				.map(iter_terminals::End::Terminal)
				.or_else(|| {
					Closure::from_hash(key)
						.filter(|c| {
							iterator
								&& !c.adapter()
								&& Hash::associated_function(owner, c.hash()) == hash
						})
						.map(iter_terminals::End::Closure)
				});
			if let Some(end) = end {
				let next =
					matches!(
						end,
						iter_terminals::End::Terminal(Terminal::Sum(_) | Terminal::Product(_))
					) && crate::function::iter_terminal::iterator_provider(self.context, hash);
				let body = self.make_terminal_body(end, next, span)?;
				return Ok(Some((
					Body::Generated(
						crate::alloc::Box::try_new(body).map_err(crate::alloc::Error::from)?,
					),
					(!next).then_some(ty),
				)));
			}
		}
		if matches!(ty, TypeName::Option | TypeName::Result)
			&& matches!(name, "unwrap" | "expect")
			&& !self.context.formatting()
		{
			return Ok(None);
		}

		let body = match (ty, name) {
			(TypeName::Vec, "insert" | "remove" | "pop" | "clear")
			| (TypeName::Object, "clear") => {
				let Some(method) = self.context.mutation(hash) else {
					return Ok(None);
				};
				Body::Intrinsic(method.id(), method.arity())
			}
			(TypeName::Vec, "sort")
				if self.context.default_sort(
					self.constants
						.items
						.keys()
						.map(|id| self.pool.item_type_hash(*id)),
				) =>
			{
				let body = code::NativeBody::Intrinsic(
					crate::function::numeric::Call::ProtocolCmp.id(),
					2,
				);
				let at = self.location(span);
				let cmp = (self.resolve)(
					Resolve::NativeMethod {
						hash: crate::runtime::Protocol::CMP.hash,
						body,
					},
					at,
				)?;
				Body::Sort(cmp)
			}
			(
				TypeName::Vec
				| TypeName::Tuple
				| TypeName::Option
				| TypeName::Result
				| TypeName::Range
				| TypeName::RangeFrom
				| TypeName::RangeFull
				| TypeName::RangeInclusive
				| TypeName::RangeTo
				| TypeName::RangeToInclusive,
				"cmp",
			) if self.context.has_default_modules()
				&& self
					.context
					.numeric_method(crate::function::numeric::Method::Cmp) =>
			{
				Body::Intrinsic(code::METHOD_CMP, 2)
			}
			(TypeName::Vec, "sort_by") if self.context.sort_by() => Body::SortBy,
			(TypeName::Vec, "extend") if self.context.vec_extend() => Body::Extend,
			(TypeName::Vec, "capacity") if self.context.vec_capacity() => {
				Body::Intrinsic(code::VEC_CAPACITY, 1)
			}
			(TypeName::Vec | TypeName::Object | TypeName::String | TypeName::Tuple, "len")
				if self.context.has_default_modules() =>
			{
				Body::Operation(Op::Len { out: 1, value: 0 }, 1)
			}
			(TypeName::Vec | TypeName::String, "push") if self.context.has_default_modules() => {
				Body::Operation(Op::Push { value: 0, new: 1 }, 2)
			}
			(TypeName::I64 | TypeName::U64, "clone")
				if crate::function::clone::integer_alias(self.context, owner, hash) =>
			{
				use crate::function::iter_terminal::Intrinsic as I;
				let conversion = if ty == TypeName::I64 {
					I::CloneI64
				} else {
					I::CloneU64
				};
				return Ok(Some((Body::Intrinsic(conversion.id(), 1), None)));
			}
			(TypeName::I64 | TypeName::U64 | TypeName::F64, "clone")
				if self.context.has_default_modules() =>
			{
				Body::Operation(
					Op::Clone {
						out: 1,
						value: 0,
						mode: CloneMode::Associated,
					},
					1,
				)
			}
			(_, "clone")
				if crate::function::clone::Provider::ALL
					.into_iter()
					.any(|p| p.receiver() == owner && self.context.clone_provider(p)) =>
			{
				Body::Operation(
					Op::Clone {
						out: 1,
						value: 0,
						mode: CloneMode::Associated,
					},
					1,
				)
			}
			(_, "iter")
				if crate::function::iter::Provider::ALL
					.into_iter()
					.any(|p| p.name() == Name::Iter && p.container() == owner)
					&& self.context.iter_method(Name::Iter) =>
			{
				Body::Intrinsic(code::ITER_METHOD, 1)
			}
			(_, "next") if iterator && self.context.iter_method(Name::Next) => {
				Body::Intrinsic(code::NEXT_METHOD, 1)
			}
			_ => {
				if let Some(callback) =
					variant::Callback::associated(hash).filter(|&c| self.context.result_callback(c))
				{
					let mut cx = self.callable_frame(2)?;
					let out = cx.slot()?;
					cx.result_callback(&[0, 1], callback, out, span)?;
					cx.emit(Op::Return { value: out }, span)?;
					cx.function.slots = cx.high;
					cx.function.locations.fill(code::TRANSPARENT_SORT_LOCATION);
					Body::Generated(
						crate::alloc::Box::try_new(cx.function)
							.map_err(crate::alloc::Error::from)?,
					)
				} else if let Some(m) = crate::function::string_builder::Operation::method(key)
					.filter(|&m| ty == TypeName::String && self.context.string_builder(m))
				{
					Body::Intrinsic(m.id(), m.arity())
				} else if let Some(m) = [
					crate::function::pipeline::Method::Chars,
					crate::function::pipeline::Method::Unwrap,
				]
				.into_iter()
				.find(|&m| {
					m.hash() == key
						&& m.provider(owner).is_some()
						&& self.context.pipeline_method(m)
				}) {
					Body::Intrinsic(m.id(), m.arity() as u32)
				} else if let Some(m) = variant::Method::from_hash(key)
					.filter(|m| m.provider(owner).is_some() && self.context.variant_method(*m))
				{
					Body::Intrinsic(m.id(), m.arity())
				} else if let Some(m) = object::Method::for_receiver(key, owner)
					.filter(|m| m.provider(owner).is_some() && self.context.object_method(*m))
				{
					Body::Intrinsic(m.id(), m.arity())
				} else if let Some(m) = text::Method::from_hash(key).filter(|m| {
					(ty == TypeName::String || (*m == text::Method::Contains && text::range(owner)))
						&& !m.splits()
						&& self.context.text_method(*m)
				}) {
					if m == text::Method::SplitOnce {
						Body::SplitOnce
					} else {
						Body::Intrinsic(m.id(), m.arity())
					}
				} else if ty == TypeName::Object && matches!(name, "new" | "with_capacity") {
					// Functions of the type, which have no receiver.
					if !self.context.default_function(hash) {
						return Ok(None);
					}
					let body = object_constructor(u32::from(name != "new"))?;
					return Ok(Some((
						Body::Generated(
							crate::alloc::Box::try_new(body).map_err(crate::alloc::Error::from)?,
						),
						None,
					)));
				} else {
					return self.dispatched_body((ty, owner), key, span);
				}
			}
		};
		let native = match body {
			Body::Intrinsic(id, arity) => Some(code::NativeBody::Intrinsic(id, arity)),
			Body::Extend => Some(code::NativeBody::Extend),
			Body::SplitOnce => Some(code::NativeBody::SplitOnce),
			_ => None,
		};
		if let Some(native) = native {
			self.bind_shared_method(owner, key, native, span)?;
		}
		Ok(Some((body, Some(ty))))
	}
}

impl<'hir> Lower<'_, 'hir> {
	/// The body that a method call runs for this receiver, behind a function
	/// of its own: the check of the receiver belongs to the path alone.
	#[cold]
	#[inline(never)]
	fn dispatched_body(
		&mut self,
		(ty, owner): (TypeName, Hash),
		name: Hash,
		span: Span,
	) -> Result<Option<(Body, Option<TypeName>)>> {
		use crate::function::held::Method;
		use code::NativeBody as N;
		let nominals = self
			.constants
			.items
			.keys()
			.map(|id| self.pool.item_type_hash(*id));
		let Some(native) =
			code::native_method(self.context, owner, name, self.file_locals, nominals)
		else {
			return Ok(None);
		};
		let split = crate::function::text::Method::from_hash(name).filter(|m| m.splits());
		let (arity, target) = match native {
			N::Intrinsic(_, arity) if split.is_some() => match split {
				Some(method) => (arity, Some(self.split_function(method, span)?)),
				None => return Ok(None),
			},
			N::Iterator => {
				let arity = match Method::from_hash(name) {
					Some(
						Method::Map
						| Method::Filter
						| Method::FilterMap
						| Method::FlatMap
						| Method::Chain
						| Method::Skip
						| Method::Take
						| Method::Nth
						| Method::NthBack
						| Method::Resume,
					) => 2,
					Some(Method::Consumer(hash)) => match iter_terminals::End::from_hash(hash) {
						Some(iter_terminals::End::Terminal(t)) => t.arity() as u32,
						Some(iter_terminals::End::Closure(c)) => c.arity() as u32,
						_ => 1,
					},
					_ => 1,
				};
				(arity, self.prepare(name, span)?.iterator)
			}
			N::OptionMethod => {
				let map = name == crate::function::iter_terminal::Closure::Map.hash();
				(1 + u32::from(map), self.prepare(name, span)?.option)
			}
			N::ResultMap => (2, self.prepare(name, span)?.result),
			N::Library(body) => {
				use crate::function::{iter_terminal::Intrinsic as I, library::Body as B};
				let conversion = match (ty, body) {
					(TypeName::I64, B::Operation(operation)) => Some((I::CloneI64, operation)),
					(TypeName::U64, B::Operation(operation)) => Some((I::CloneU64, operation)),
					_ => None,
				};
				// The library takes an integer of any width and converts it.
				let (function, ty) = match conversion {
					Some((conversion, operation)) => {
						(held::converted(conversion.id(), operation)?, None)
					}
					// Array::iter converts Shared<Array>. Its body must distinguish
					// a missing Any representation from a wrong native type.
					None if matches!(
						body,
						B::Packed(crate::function::packed::Body::Call(
							crate::function::packed::Operation::Iter
						))
					) =>
					{
						(super::library_function(body)?, None)
					}
					None => (super::library_function(body)?, Some(ty)),
				};
				let function =
					crate::alloc::Box::try_new(function).map_err(crate::alloc::Error::from)?;
				return Ok(Some((Body::Generated(function), ty)));
			}
			N::Intrinsic(id, arity) => return Ok(Some((Body::Intrinsic(id, arity), Some(ty)))),
			N::Sort | N::Extend | N::SplitOnce | N::Generated(_) => return Ok(None),
		};
		let Some(target) = target else {
			return Ok(None);
		};
		let path = Hash::associated_function(owner, name);
		let function = if crate::function::held::takes_any_iterator(self.context, owner, path) {
			held::wrap(arity, target)?
		} else {
			held::call_through(arity, target)?
		};
		let function = crate::alloc::Box::try_new(function).map_err(crate::alloc::Error::from)?;
		Ok(Some((Body::Generated(function), Some(ty))))
	}

	pub(super) fn callable_frame(&mut self, arity: u32) -> Result<Lower<'_, 'hir>> {
		let mut cx = Lower {
			closures: &[],
			secondary: &[],
			resume_points: Vec::new(),
			generator_locals: None,
			array_bindings: Vec::new(),
			held_calls: None,
			file_locals: false,
			function: Function::new(arity.max(1), arity)?,
			next: 0,
			high: 0,
			depth: 0,
			ready: None,
			ready_slot: 0,
			variables: Vec::new(),
			moved: Vec::new(),
			dirty: Vec::new(),
			format_specs: Vec::new(),
			text_bindings: Vec::new(),
			receiver_facts: None,
			loops: Vec::new(),
			opaque: None,
			sealed_file: false,
			self_binding: None,
			body_hash: Hash::EMPTY,
			moved_error: self.moved_error,
			invalid_break: self.invalid_break,
			self_proof: self.self_proof,
			exprs: self.exprs,
			resolve: self.resolve,
			context: self.context,
			constants: self.constants,
			pool: self.pool,
			transaction: self.transaction,
			proofs: self.proofs,
			source: self.source,
			revision: self.revision,
			await_policy: AwaitPolicy::Refuse,
		};
		for _ in 0..arity {
			let slot = cx.slot()?;
			cx.raise(slot);
		}
		Ok(cx)
	}
}
