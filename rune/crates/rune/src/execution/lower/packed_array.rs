use super::super::code::{
	ARRAY_DOT, ARRAY_LEN, ARRAY_SUM, FILLED_ARRAY, FILL_CHUNK, PACK_BOOL, PACK_CHUNK, PACK_F64,
	PACK_I64, UNPACK_ARRAY, UNPACK_CHUNK,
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

	// Ordinary lookup can return an array. Only a proven binding or a
	// constructor also qualifies for the specialized operations here.
	pub(super) fn array_operand(&mut self, mut id: hir::ExprId) -> Result<Option<u32>> {
		if !self.file_locals {
			return Ok(None);
		}
		loop {
			let expr = *self.exprs.get(id);
			match expr.kind {
				hir::ExprKind::Group(inner) => id = inner,
				hir::ExprKind::Variable(v) => return self.proven_array(v, expr.span),
				hir::ExprKind::Call(call) => {
					if self.iter_root(call, true, 0) {
						let out = self.slot()?;
						let mark = self.next;
						if !self.iter_call(call, out, expr.span, true)? {
							self.next = out;
							return Ok(None);
						}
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
						return Ok(None);
					}
					if !self.context.default_function(hash) {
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

	/// The slot of a proven binding. The ordinary lookup reports a variable
	/// that a move closure has taken.
	fn proven_array(&self, variable: hir::Variable, span: Span) -> Result<Option<u32>> {
		if !self.array_bindings.iter().any(|(v, _)| *v == variable) {
			return Ok(None);
		}
		self.variable(variable, span).map(Some)
	}

	/// The operations on an array whose receiver is proven here.
	#[inline(never)]
	pub(super) fn call_array(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		name: Hash,
		out: u32,
		span: Span,
	) -> Result<bool> {
		let is = |text| name == Hash::ident(text);
		let known = match call.args {
			[] => is("sum") || is("len") || is("to_vec"),
			[_] => is("dot"),
			_ => false,
		};
		if !known {
			return Ok(false);
		}
		let Some(array) = self.array_operand(target)? else {
			return Ok(false);
		};
		if let [other] = call.args {
			let rhs = self.operand(*other)?;
			self.emit_array_call(ARRAY_DOT, &[array, rhs], out, span)?;
		} else if is("to_vec") {
			self.convert_array(UNPACK_ARRAY, array, out, span)?;
		} else {
			let id = if is("sum") { ARRAY_SUM } else { ARRAY_LEN };
			self.emit_array_call(id, &[array], out, span)?;
		}
		Ok(true)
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
		let Some(slot) = self.proven_array(variable, self.exprs.get(id).span)? else {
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
		self.bind(&local.pat.pat, slot)?;
		// A write in any branch or loop invalidates this slot as a proof.
		let rebound = self.exprs.expressions().any(|expr| {
			let lhs = match expr.kind {
				hir::ExprKind::Assign(a) => a.lhs,
				hir::ExprKind::Binary(b) if b.op.is_assign() => b.lhs,
				_ => return false,
			};
			matches!(self.plain(lhs).kind, hir::ExprKind::Variable(v) if v == *variable)
		});
		if !rebound {
			self.array_bindings.try_push((*variable, slot))?;
		}
		Ok(true)
	}
}
