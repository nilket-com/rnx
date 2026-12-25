//! C17b Object methods and `is_empty`: one certified cold call per site.
use super::*;
use crate::execution::code::NativeBody;
use crate::function::object::Method;

impl Lower<'_, '_> {
	/// Whether `id` always evaluates to an anonymous Object: an object literal,
	/// or a local whose initializer and every assignment are Object-origin.
	/// Parameters, fields, elements and call results are never proven.
	fn object_origin(&self, id: hir::ExprId, depth: usize) -> bool {
		if depth >= 128 {
			return false;
		}
		use hir::ExprKind as E;
		match self.exprs.get(id).kind {
			E::Object(object) => matches!(object.kind, hir::ExprObjectKind::Anonymous),
			E::Group(inner) => self.object_origin(inner, depth + 1),
			// A labeled block can produce its value through `break`.
			E::Block(block) if block.label.is_none() => block
				.value
				.is_some_and(|value| self.object_origin(value, depth + 1)),
			E::Variable(v) => {
				self.text_init(v)
					.is_some_and(|init| self.object_origin(init, depth + 1))
					&& self.text_writes(v, |rhs| self.object_origin(rhs, depth + 1))
			}
			_ => false,
		}
	}

	/// Whether a call of a shared name finds its target when it runs. It is
	/// known here for a string or an object with the right count of arguments.
	/// Out of line, since lowering recurses through the caller's frame.
	#[cold]
	#[inline(never)]
	pub(super) fn finds_shared_method_later(
		&self,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		name: Hash,
	) -> bool {
		use crate::function::{object, string_builder::Operation};
		if !object::shared(name) {
			return false;
		}
		let count = call.args.len() + 1;
		let string = Operation::method(name)
			.is_some_and(|op| count == op.arity() as usize && self.proven_string(target, &mut 128));
		let object = Method::from_hash(name).is_some_and(|method| {
			count == method.arity() as usize && self.object_origin(target, 0)
		});
		!string && !object
	}

	/// Binds a use of the shared method `name` of `owner`, whose target is
	/// known here, to its registration. Another name needs no evidence.
	#[cold]
	#[inline(never)]
	pub(super) fn bind_shared_method(
		&mut self,
		owner: Hash,
		name: Hash,
		body: NativeBody,
		span: Span,
	) -> Result<()> {
		if !crate::function::object::shared(name) {
			return Ok(());
		}
		let hash = Hash::associated_function(owner, name);
		let at = self.location(span);
		let target = (self.resolve)(Resolve::NativeMethod { hash, body }, at)?;
		self.transaction
			.shared_method(self.context, hash, name, target)
			.map_err(|error| error.at(at))
	}

	#[cold]
	#[inline(never)]
	pub(super) fn call_object_method(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		method: Method,
		out: u32,
		span: Span,
	) -> Result<()> {
		if call.args.len() + 1 != method.arity() as usize {
			return Err(self.refused(span, Refusal::Arity));
		}
		let proven = self.object_origin(target, 0);
		if method == Method::Get && !proven {
			return self.call_collection_get(call, target, out, span);
		}
		self.prove_object_method(method, proven, span)?;
		let mut ids = Vec::try_with_capacity(call.args.len() + 1)?;
		ids.try_push(target)?;
		for id in call.args {
			ids.try_push(*id)?;
		}
		let args = self.operands(&ids)?;
		let (args_start, args_len) = self.function.arguments(&args)?;
		self.emit(
			Op::Call {
				out,
				function: method.id(),
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(())
	}
	#[inline(never)]
	fn prove_object_method(&mut self, method: Method, proven: bool, span: Span) -> Result<()> {
		let at = self.location(span);
		let resolve = &mut *self.resolve;
		self.transaction
			.object_method(
				self.context,
				self.constants,
				self.pool,
				method,
				proven,
				&mut |hash, body| resolve(Resolve::NativeMethod { hash, body }, at),
			)
			.map_err(|e| e.at(at))?;
		if proven {
			let owner = <crate::runtime::Object as crate::TypeHash>::HASH;
			let body = NativeBody::Intrinsic(method.id(), method.arity());
			self.bind_shared_method(owner, method.hash(), body, span)?;
		}
		Ok(())
	}
	/// Unknown get receivers require total native coverage before any operands
	/// are lowered. A user implementation or foreign host provider refuses the
	/// site; execution can never discover a compilation refusal after effects.
	#[cold]
	#[inline(never)]
	fn call_collection_get(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		out: u32,
		span: Span,
	) -> Result<()> {
		let name = Method::Get.hash();
		if self.constants.method_script.closed(name)
			|| !self.transaction.supports_dynamic_method(
				self.context,
				self.constants,
				self.pool,
				name,
			) {
			return Err(self.refused(span, Refusal::Method));
		}
		self.call_dynamic_method(call, target, name, out, span)
	}
}
