//! `Vec::resize`: a call without a lookup when the receiver is always a vector.
use super::*;
use crate::function::clone;

fn ungroup(exprs: &hir::Exprs<'_>, mut id: hir::ExprId) -> hir::ExprId {
	while let hir::ExprKind::Group(inner) = exprs.get(id).kind {
		id = inner;
	}
	id
}

impl Lower<'_, '_> {
	/// Whether every value that the expression can have is a vector.
	#[cold]
	#[inline(never)]
	fn proven_vec(&self, id: hir::ExprId, depth: usize) -> bool {
		if depth >= 128 {
			return false;
		}
		use hir::ExprKind as E;
		let next = |id| self.proven_vec(id, depth + 1);
		match self.exprs.get(id).kind {
			E::Group(id) => next(id),
			E::Vec(_) => true,
			E::Variable(v) => {
				let names = |id| matches!(self.exprs.get(ungroup(self.exprs, id)).kind, E::Variable(x) if x == v);
				self.text_init(v).is_some_and(next)
					&& self.exprs.expressions().all(|expr| match expr.kind {
						E::Assign(a) if names(a.lhs) => next(a.rhs),
						E::Binary(b) => !(b.op.is_assign() && names(b.lhs)),
						_ => true,
					})
			}
			E::Call(call) => matches!(call.call, hir::Call::Meta { hash }
				if super::vec_constructors::constructor(hash).is_some()),
			E::Block(block) if block.label.is_none() => block.value.is_some_and(next),
			E::If(conditional) => {
				let proven =
					|block: &hir::Block<'_>| block.label.is_none() && block.value.is_some_and(next);
				conditional.fallback.is_some_and(proven)
					&& conditional.branches.iter().all(|b| proven(&b.block))
			}
			_ => false,
		}
	}

	#[cold]
	#[inline(never)]
	pub(super) fn call_vec_resize(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		out: u32,
		span: Span,
	) -> Result<()> {
		if call.args.len() != 2 {
			return Err(self.refused(span, Refusal::Arity));
		}
		if !self.context.vec_resize() {
			return Err(self.refused(span, Refusal::Native));
		}
		if !self.proven_vec(target, 0) {
			return self.call_dynamic_method(call, target, clone::RESIZE_NAME, out, span);
		}
		let values = self.operands(&[target, call.args[0], call.args[1]])?;
		let (args_start, args_len) = self.function.arguments(&values)?;
		self.emit(
			Op::Call {
				out,
				function: super::super::code::VEC_RESIZE,
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(())
	}
}
