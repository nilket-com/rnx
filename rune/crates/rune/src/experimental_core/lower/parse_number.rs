use super::*;
use crate::{function::text::parse::Target, TypeHash};

impl Lower<'_, '_> {
	#[cold]
	#[inline(never)]
	pub(super) fn call_numeric_parse(
		&mut self,
		call: &hir::ExprCall<'_>,
		receiver: hir::ExprId,
		parse: Target,
		out: u32,
		span: Span,
	) -> Result<()> {
		if !call.args.is_empty()
			|| !self.context.numeric_string_parse(parse)
			|| !(self.proven_string(receiver, &mut 128) || self.split_field(receiver))
		{
			return Err(self.refused(span, Refusal::Method));
		}
		let value = self.operand(receiver)?;
		let (args_start, args_len) = self.function.arguments(&[value])?;
		self.emit(
			Op::Call {
				out,
				function: parse.id(),
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(())
	}

	// A collected Split produces a fresh Vec of Strings. This proof only uses
	// that fact when the binding has no uses beyond indexed reads at parse sites.
	fn split_field(&self, receiver: hir::ExprId) -> bool {
		use hir::ExprKind as E;
		let Some(E::Index(index)) = self.exprs.get_checked(receiver).map(|expr| &expr.kind) else {
			return false;
		};
		let Some(E::Variable(variable)) =
			self.exprs.get_checked(index.target).map(|expr| &expr.kind)
		else {
			return false;
		};
		let Some(init) = self
			.text_init(*variable)
			.and_then(|id| self.exprs.get_checked(id))
		else {
			return false;
		};
		let E::Call(call) = init.kind else {
			return false;
		};
		let hir::Call::Associated {
			target,
			hash,
			name_hash,
		} = call.call
		else {
			return false;
		};
		if name_hash != Hash::ident("collect")
			|| hash
				!= name_hash.with_function_parameters(Hash::parameters([crate::runtime::Vec::HASH]))
			|| !call.args.is_empty()
			|| !self
				.pipeline_shape(target, 0)
				.is_some_and(|shape| matches!(shape.first(), Some(0 | 1)))
		{
			return false;
		}
		self.exprs.expressions().all(|expr| match expr.kind {
			E::Variable(v) if v == *variable => self.exprs.expressions().any(|site| {
				let E::Call(call) = site.kind else { return false };
				let hir::Call::Associated { target, hash, name_hash } = call.call else { return false };
				name_hash == Target::name()
					&& Target::from_hash(hash).is_some()
					&& call.args.is_empty()
					&& matches!(self.exprs.get_checked(target).map(|e| &e.kind),
						Some(E::Index(read)) if self.exprs.get_checked(read.target).is_some_and(|use_| core::ptr::eq(use_, expr)))
			}),
			E::CallClosure(closure) => !closure.captures.contains(variable),
			E::AsyncBlock(block) => !block.captures.contains(variable),
			E::Call(call) => !matches!(call.call, hir::Call::Var { name } if name == *variable),
			_ => true,
		})
	}
}
