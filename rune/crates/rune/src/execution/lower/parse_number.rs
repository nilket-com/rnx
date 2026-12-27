use super::*;
use crate::function::text::parse::Target;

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
		if !call.args.is_empty() {
			return Err(self.refused(span, Refusal::Arity));
		}
		self.transaction
			.text_parse(self.context, self.constants, self.pool, parse)
			.map_err(|e| e.at(self.location(span)))?;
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
}
