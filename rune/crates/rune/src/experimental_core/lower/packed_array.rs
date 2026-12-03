use super::super::code::{PACK_BOOL, PACK_CHUNK, PACK_F64, PACK_I64, UNPACK_ARRAY, UNPACK_CHUNK};
use super::*;

pub(super) fn constructor(hash: Hash) -> Option<u32> {
	match hash {
		crate::hash_in!(crate, ::std::num::Array::from_i64_vec)
		| crate::hash_in!(crate, ::std::num::Array.from_i64_vec) => Some(PACK_I64),
		crate::hash_in!(crate, ::std::num::Array::from_f64_vec)
		| crate::hash_in!(crate, ::std::num::Array.from_f64_vec) => Some(PACK_F64),
		crate::hash_in!(crate, ::std::num::Array::from_bool_vec)
		| crate::hash_in!(crate, ::std::num::Array.from_bool_vec) => Some(PACK_BOOL),
		_ => None,
	}
}

impl Lower<'_, '_> {
	pub(super) fn emit_array_call(
		&mut self,
		function: u32,
		args: &[u32],
		out: u32,
		span: Span,
	) -> Result<()> {
		let (args_start, args_len) = self.function.arguments(args)?;
		self.emit(
			Op::Call {
				out,
				function,
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(())
	}

	pub(super) fn convert_array(
		&mut self,
		function: u32,
		source: u32,
		out: u32,
		span: Span,
	) -> Result<()> {
		self.emit_array_call(function, &[source], out, span)?;
		let done = self.slot()?;
		let back = self.pc();
		let chunk = if function == UNPACK_ARRAY {
			UNPACK_CHUNK
		} else {
			PACK_CHUNK
		};
		self.emit_array_call(chunk, &[source, out], done, span)?;
		self.emit(
			Op::Branch {
				condition: done,
				yes: self.pc() + 1,
				no: back,
			},
			span,
		)?;
		Ok(())
	}

	// Private array slots are deliberately absent from ordinary variable lookup.
	// Only these reads and a binding-to-binding copy can expose a slot.
	pub(super) fn array_operand(&mut self, mut id: hir::ExprId) -> Result<Option<u32>> {
		if !self.file_locals {
			return Ok(None);
		}
		loop {
			let expr = *self.exprs.get(id);
			match expr.kind {
				hir::ExprKind::Group(inner) => id = inner,
				hir::ExprKind::Variable(v) => {
					return Ok(self
						.array_bindings
						.iter()
						.rev()
						.find(|(var, _)| *var == v)
						.map(|x| x.1))
				}
				hir::ExprKind::Call(call) => {
					let hir::Call::Meta { hash } = call.call else {
						return Ok(None);
					};
					let Some(function) = constructor(hash) else {
						return Ok(None);
					};
					let [arg] = call.args else {
						return Err(self.refused(expr.span, Refusal::Arity));
					};
					if !self.context.has_default_modules() {
						return Err(self.refused(expr.span, Refusal::Native));
					}
					let out = self.slot()?;
					let mark = self.next;
					let source = self.operand(*arg)?;
					self.convert_array(function, source, out, expr.span)?;
					self.pop_to(mark, expr.span)?;
					return Ok(Some(out));
				}
				_ => return Ok(None),
			}
		}
	}

	pub(super) fn bind_array(&mut self, local: &hir::Local<'_>, slot: u32) -> Result<bool> {
		let hir::PatKind::Path(hir::PatPathKind::Ident { variable, .. }) = local.pat.pat.kind
		else {
			return Ok(false);
		};
		let mark = self.next;
		let Some(value) = self.array_operand(local.expr)? else {
			return Ok(false);
		};
		let span = self.exprs.get(local.expr).span;
		self.emit(Op::Copy { out: slot, value }, span)?;
		self.pop_to(mark, span)?;
		self.array_bindings.try_push((*variable, slot))?;
		Ok(true)
	}
}
