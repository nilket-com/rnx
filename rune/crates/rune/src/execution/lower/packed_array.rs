use super::super::code::{
	FILLED_ARRAY, FILL_CHUNK, PACK_BOOL, PACK_CHUNK, PACK_F64, PACK_I64, UNPACK_ARRAY, UNPACK_CHUNK,
};
use super::*;

pub(super) fn constructor(hash: Hash) -> Option<u32> {
	match hash {
		crate::hash_in!(crate, ::std::num::Array::from_i64_vec)
		| crate::hash_in!(crate, ::std::num::Array.from_i64_vec) => Some(PACK_I64),
		crate::hash_in!(crate, ::std::num::Array::from_f64_vec)
		| crate::hash_in!(crate, ::std::num::Array.from_f64_vec) => Some(PACK_F64),
		crate::hash_in!(crate, ::std::num::Array::from_bool_vec)
		| crate::hash_in!(crate, ::std::num::Array.from_bool_vec) => Some(PACK_BOOL),
		crate::hash_in!(crate, ::std::num::Array::filled)
		| crate::hash_in!(crate, ::std::num::Array.filled) => Some(FILLED_ARRAY),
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
		let pc = self.emit(
			Op::Call {
				out,
				function,
				args_start,
				args_len,
			},
			span,
		)?;
		if matches!(
			function,
			super::super::code::ARRAY_SUM | super::super::code::ARRAY_DOT
		) {
			self.function.charge_instruction(pc)?;
		}
		Ok(())
	}

	pub(super) fn emit_array_store(
		&mut self,
		array: u32,
		index: u32,
		value: u32,
		span: Span,
	) -> Result<()> {
		let out = self.slot()?;
		// A reused scratch slot can still contain a scalar.
		self.unit_into(out, span)?;
		let (args_start, args_len) = self.function.arguments(&[array, index, value])?;
		let pc = self.emit(
			Op::Call {
				out,
				function: super::super::code::ARRAY_SET,
				args_start,
				args_len,
			},
			span,
		)?;
		self.function.charge_instruction(pc)
	}

	pub(super) fn convert_array(
		&mut self,
		function: u32,
		source: u32,
		out: u32,
		span: Span,
	) -> Result<()> {
		let chunk = if function == UNPACK_ARRAY {
			UNPACK_CHUNK
		} else {
			PACK_CHUNK
		};
		self.emit_array_call(function, &[source], out, span)?;
		self.complete_array(chunk, &[source, out], span)
	}

	fn complete_array(&mut self, chunk: u32, args: &[u32], span: Span) -> Result<()> {
		let done = self.slot()?;
		let back = self.pc();
		self.emit_array_call(chunk, args, done, span)?;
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

	#[cold]
	#[inline(never)]
	fn fill_array(&mut self, args: &[hir::ExprId], out: u32, span: Span) -> Result<()> {
		let args = self.operands(args)?;
		self.emit_array_call(FILLED_ARRAY, &args, out, span)?;
		self.complete_array(FILL_CHUNK, &[args[0], args[1], out], span)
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
					if self.iter_root(call, true, 0) {
						let out = self.slot()?;
						let mark = self.next;
						self.iter_call(call, out, expr.span, true)?;
						self.pop_to(mark, expr.span)?;
						return Ok(Some(out));
					}
					let hir::Call::Meta { hash } = call.call else {
						return Ok(None);
					};
					let Some(function) = constructor(hash) else {
						return Ok(None);
					};
					let arity = if function == FILLED_ARRAY { 2 } else { 1 };
					if call.args.len() != arity {
						return Err(self.refused(expr.span, Refusal::Arity));
					}
					if !self.context.has_default_modules() {
						return Err(self.refused(expr.span, Refusal::Native));
					}
					let out = self.slot()?;
					let mark = self.next;
					if function == FILLED_ARRAY {
						self.fill_array(call.args, out, expr.span)?;
					} else {
						let source = self.operand(call.args[0])?;
						self.convert_array(function, source, out, expr.span)?;
					}
					self.pop_to(mark, expr.span)?;
					return Ok(Some(out));
				}
				_ => return Ok(None),
			}
		}
	}

	// A bare assignment receiver remains a deferred address. A grouped
	// receiver materializes before evaluating the index and right side.
	pub(super) fn array_store_target(&mut self, mut id: hir::ExprId) -> Result<Option<u32>> {
		let start = id;
		while let hir::ExprKind::Group(inner) = self.exprs.get(id).kind {
			id = inner;
		}
		let hir::ExprKind::Variable(variable) = self.exprs.get(id).kind else {
			return Ok(None);
		};
		let Some(slot) = self
			.array_bindings
			.iter()
			.rev()
			.find(|entry| entry.0 == variable)
			.map(|entry| entry.1)
		else {
			return Ok(None);
		};
		if id == start {
			return Ok(Some(slot));
		}
		let out = self.slot()?;
		self.emit(Op::Copy { out, value: slot }, self.exprs.get(start).span)?;
		Ok(Some(out))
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
