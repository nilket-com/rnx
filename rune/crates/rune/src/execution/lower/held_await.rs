//! A confined call owns its evaluated arguments in private frame slots.
//! One await site can drive the call. `select` takes any futures.
use super::super::hir_walk;
use super::*;
use crate::alloc::{Box, HashMap};

#[derive(Clone, Copy)]
struct HeldCall {
	function: u32,
	args_start: u32,
	args_len: u32,
	first_slot: u32,
}

#[derive(Default)]
pub(super) struct Sites {
	local_closures: HashMap<hir::Variable, u32>,
	awaits: HashMap<hir::ExprId, HeldCall>,
}

#[derive(Clone, Copy)]
pub(super) enum Use {
	Await(hir::ExprId),
	Forbidden,
}

pub(super) type Uses = HashMap<hir::Variable, Use>;

fn ungroup(exprs: &hir::Exprs<'_>, mut id: hir::ExprId) -> hir::ExprId {
	while let hir::ExprKind::Group(inner) = exprs.get(id).kind {
		id = inner;
	}
	id
}

fn uses(exprs: &hir::Exprs<'_>, block: &hir::Block<'_>) -> Result<Uses> {
	use hir::ExprKind as E;
	let mut found = Uses::new();
	let mut once = Vec::new();
	let mut repeated = Vec::new();
	hir_walk::block(block, &mut once)?;
	while let Some((id, repeats)) = once
		.pop()
		.map(|id| (id, false))
		.or_else(|| repeated.pop().map(|id| (id, true)))
	{
		let kind = exprs.get(id).kind;
		match kind {
			E::Await(operand) if !repeats => {
				if let E::Variable(v) = exprs.get(ungroup(exprs, operand)).kind {
					let site = if found.contains_key(&v) {
						Use::Forbidden
					} else {
						Use::Await(operand)
					};
					found.try_insert(v, site)?;
				} else {
					once.try_push(operand)?;
				}
			}
			E::Variable(v) => {
				found.try_insert(v, Use::Forbidden)?;
			}
			E::CallClosure(c) => {
				for &v in c.captures {
					found.try_insert(v, Use::Forbidden)?;
				}
			}
			E::AsyncBlock(c) => {
				for &v in c.captures {
					found.try_insert(v, Use::Forbidden)?;
				}
			}
			E::Loop(_) => hir_walk::children(kind, &mut repeated)?,
			E::For(f) => {
				(if repeats { &mut repeated } else { &mut once }).try_push(f.iter)?;
				hir_walk::block(&f.body, &mut repeated)?;
			}
			_ => {
				if let E::Call(c) = kind {
					if let hir::Call::Var { name } = c.call {
						found.try_insert(name, Use::Forbidden)?;
					}
				}
				hir_walk::children(kind, if repeats { &mut repeated } else { &mut once })?;
			}
		}
	}
	Ok(found)
}

impl<'hir> Lower<'_, 'hir> {
	fn bind_async_literal(
		&mut self,
		block: &hir::Block<'_>,
		variable: hir::Variable,
		expr: hir::Expr<'hir>,
		hash: Hash,
		arity: usize,
	) -> Result<bool> {
		if !matches!(self.await_policy, AwaitPolicy::File) {
			return Ok(false);
		}
		let mut confined = true;
		super::super::code::async_callbacks::visit_uses(self.exprs, block, |v, usage| {
			if v == variable {
				confined &= usage.is_some_and(|(n, _)| n == arity);
			}
		})?;
		if !confined {
			return Ok(false);
		}
		let slot = self.async_literal_slot(hash, expr)?;
		// Keep the slot out of ordinary variable lookup. Only the proven await
		// can read it. A yield saves and releases it with the other frame slots.
		self.sites()?.local_closures.try_insert(variable, slot)?;
		Ok(true)
	}

	pub(super) fn await_local_closure(
		&mut self,
		call: &hir::ExprCall<'_>,
		out: u32,
		span: Span,
	) -> Result<bool> {
		let Some(sites) = &self.held_calls else {
			return Ok(false);
		};
		let Some(v) = super::super::code::async_callbacks::variable_callee(self.exprs, call.call)
		else {
			return Ok(false);
		};
		let Some(&value) = sites.local_closures.get(&v) else {
			return Ok(false);
		};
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

	pub(super) fn bind_held_call(
		&mut self,
		local: &hir::Local<'_>,
		block: &hir::Block<'_>,
		facts: &mut Option<Uses>,
	) -> Result<bool> {
		let hir::PatKind::Path(hir::PatPathKind::Ident { variable, .. }) = local.pat.pat.kind
		else {
			return Ok(false);
		};
		let expr = self.exprs.get(ungroup(self.exprs, local.expr));
		if let Some((hash, arity)) = self.async_literal(expr.kind) {
			return self.bind_async_literal(block, *variable, *expr, hash, arity);
		}
		let hir::ExprKind::Call(call) = expr.kind else {
			return Ok(false);
		};
		let target = match call.call {
			hir::Call::Meta { hash } if self.constants.async_functions.contains(&hash) => {
				if self.miscounted(hash, call.args.len()) {
					return Ok(false);
				}
				Resolve::Script(hash)
			}
			hir::Call::Expr { expr } => {
				let hir::ExprKind::Fn(hash) = self.exprs.get(ungroup(self.exprs, expr)).kind else {
					return Ok(false);
				};
				if !self.secondary.iter().any(|(h, p)| {
					*h == hash
						&& matches!(
							p,
							super::super::frontend::SecondaryPolicy::HeldAsyncClosure { .. }
						)
				}) {
					return Ok(false);
				}
				Resolve::HeldClosure(hash)
			}
			_ => return Ok(false),
		};
		let uses = match facts {
			Some(uses) => uses,
			None => facts.insert(uses(self.exprs, block)?),
		};
		let usage = uses.get(variable).copied();
		if matches!(usage, Some(Use::Forbidden)) {
			return Ok(false); // ordinary lowering supplies the located refusal
		}
		let at = self.location(expr.span);
		let function = (self.resolve)(target, at)?;
		let first_slot = self.next;
		let mut args = Vec::try_with_capacity(call.args.len())?;
		for &arg in call.args {
			// Even a bare local must be snapshotted before it can be rebound.
			args.try_push(self.expr(arg)?)?;
		}
		let (args_start, args_len) = self.function.arguments(&args)?;
		self.transaction
			.require_parameters(function, args_len, at)?;
		let call = HeldCall {
			function,
			args_start,
			args_len,
			first_slot,
		};
		if let Some(Use::Await(site)) = usage {
			self.sites()?.awaits.try_insert(site, call)?;
		}
		Ok(true)
	}

	fn sites(&mut self) -> Result<&mut Sites> {
		Ok(match &mut self.held_calls {
			Some(sites) => sites,
			slot @ None => {
				slot.insert(Box::try_new(Sites::default()).map_err(crate::alloc::Error::from)?)
			}
		})
	}

	pub(super) fn drive_held_call(
		&mut self,
		operand: hir::ExprId,
		out: u32,
		span: Span,
	) -> Result<bool> {
		let Some(call) = self
			.held_calls
			.as_ref()
			.and_then(|sites| sites.awaits.get(&operand))
			.copied()
		else {
			return Ok(false);
		};
		self.drive_saved_call(call, out, span)?;
		Ok(true)
	}

	fn drive_saved_call(&mut self, call: HeldCall, out: u32, span: Span) -> Result<()> {
		let HeldCall {
			function,
			args_start,
			args_len,
			first_slot,
		} = call;
		let at = self.location(span);
		let call = self.transaction.script_call(function, args_len, at)?;
		self.emit(call.op(out, args_start), span)?;
		for value in (first_slot..first_slot + args_len).rev() {
			if self.dirty[value as usize] {
				self.emit(Op::Release { value }, span)?;
			}
		}
		Ok(())
	}

	/// Selects from any futures. A value that no pattern of its arm matches ends
	/// its future, and the others are selected from again.
	pub(super) fn select(
		&mut self,
		select: &hir::ExprSelect<'hir>,
		out: u32,
		span: Span,
	) -> Result<()> {
		if !matches!(self.await_policy, AwaitPolicy::File)
			|| select.exprs.len() != select.branches.len()
		{
			return Err(self.refused(span, Refusal::Select));
		}
		let mark = self.next;
		let at = self.location(span);
		let mut args = Vec::try_with_capacity(select.exprs.len() + 2)?;
		for function in [Resolve::WaitTask, Resolve::WaitOne] {
			let id = (self.resolve)(function, at)?;
			let slot = self.slot()?;
			let value = Value::Function { code: 0, id };
			self.emit(Op::Literal { out: slot, value }, span)?;
			args.try_push(slot)?;
		}
		for operand in self.operands(select.exprs)? {
			args.try_push(operand)?;
		}
		let (args_start, args_len) = self.function.arguments(&args)?;
		let first = self.slot()?;
		let test = self.slot()?;
		let number = self.slot()?;
		let again = self.pc();
		self.emit(
			Op::Call {
				out: first,
				function: crate::function::held::Operation::Select.id(),
				args_start,
				args_len,
			},
			span,
		)?;
		self.emit(
			Op::Is {
				out: test,
				value: first,
				tag: Type::Unit,
				negate: false,
			},
			span,
		)?;
		let none = self.emit(Op::Jump { target: 0 }, span)?;
		let some = self.pc();
		let mut ends = Vec::new();
		for (n, arm) in select.branches.iter().enumerate() {
			let value = Value::I64(0);
			self.emit(Op::Literal { out: number, value }, span)?;
			self.emit(
				Op::TupleField {
					out: test,
					value: first,
					index: number,
				},
				span,
			)?;
			let value = Value::I64(n as i64);
			self.emit(Op::Literal { out: number, value }, span)?;
			self.emit(
				Op::Binary {
					out: test,
					op: Binary::Eq,
					lhs: test,
					rhs: number,
				},
				span,
			)?;
			let other = self.emit(Op::Jump { target: 0 }, span)?;
			let yes = self.pc();
			let result = self.slot()?;
			let value = Value::I64(1);
			self.emit(Op::Literal { out: number, value }, span)?;
			self.emit(
				Op::TupleField {
					out: result,
					value: first,
					index: number,
				},
				span,
			)?;
			self.emit(Op::Release { value: first }, span)?;
			ends.try_push(self.select_arm(arm, result, out)?)?;
			// No pattern matched.
			self.emit(Op::Jump { target: again }, span)?;
			self.function.patch(
				other,
				Op::Branch {
					condition: test,
					yes,
					no: self.pc(),
				},
			)?;
		}
		self.function.patch(
			none,
			Op::Branch {
				condition: test,
				yes: self.pc(),
				no: some,
			},
		)?;
		match select.default {
			Some(default) => self.expr_into(default, out)?,
			None => self.unit_into(out, span)?,
		}
		let end = self.pc();
		for jump in ends {
			self.function.patch(jump, Op::Jump { target: end })?;
		}
		self.pop_to(mark, span)
	}
}
