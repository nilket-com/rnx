//! Where a body calls the async closure that a local of it holds.
use super::Result;
use crate::alloc::Vec;
use crate::execution::hir_walk;
use crate::hir;

pub(crate) fn ungroup<'hir>(exprs: &hir::Exprs<'hir>, mut id: hir::ExprId) -> hir::Expr<'hir> {
	loop {
		let expr = *exprs.get(id);
		match expr.kind {
			hir::ExprKind::Group(inner) => id = inner,
			_ => return expr,
		}
	}
}

pub(crate) fn variable_callee(exprs: &hir::Exprs<'_>, call: hir::Call) -> Option<hir::Variable> {
	match call {
		hir::Call::Var { name } => Some(name),
		hir::Call::Expr { expr } => match ungroup(exprs, expr).kind {
			hir::ExprKind::Variable(v) => Some(v),
			_ => None,
		},
		_ => None,
	}
}

/// Only the callee position of an immediately awaited call may read a
/// confined closure. Its arguments, dead branches and nested captures still
/// count as ordinary uses. Variable identities distinguish shadowed names.
pub(crate) fn visit_uses(
	exprs: &hir::Exprs<'_>,
	block: &hir::Block<'_>,
	mut visit: impl FnMut(hir::Variable, Option<(usize, crate::ast::Span)>),
) -> Result<()> {
	use hir::ExprKind as E;
	let mut pending = Vec::new();
	hir_walk::block(block, &mut pending)?;
	while let Some(id) = pending.pop() {
		let expr = exprs.get(id);
		if let E::Await(operand) = expr.kind {
			if let E::Call(call) = ungroup(exprs, operand).kind {
				if let Some(v) = variable_callee(exprs, call.call) {
					visit(v, Some((call.args.len(), expr.span)));
					pending.try_extend_from_slice(call.args)?;
					continue;
				}
			}
		}
		match expr.kind {
			E::Variable(v) => visit(v, None),
			E::Call(c) => {
				if let hir::Call::Var { name } = c.call {
					visit(name, None);
				}
			}
			E::CallClosure(c) => {
				for &v in c.captures {
					visit(v, None);
				}
			}
			E::AsyncBlock(b) => {
				for &v in b.captures {
					visit(v, None);
				}
			}
			_ => {}
		}
		hir_walk::children(expr.kind, &mut pending)?;
	}
	Ok(())
}
