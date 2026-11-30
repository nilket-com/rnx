//! A confined named call owns its evaluated arguments in private frame slots.
//! Only the statically unique await site can read those slots.
use super::super::hir_walk;
use super::*;
use crate::alloc::{Box, HashMap};

pub(super) struct HeldCall {
	function: u32,
	args_start: u32,
	args_len: u32,
	first_slot: u32,
}

pub(super) type Sites = HashMap<hir::ExprId, HeldCall>;
// An absent binding is unused. Some(id) is one non-repeating await operand;
// None records any other use, including a capture or a second await.
pub(super) type Uses = HashMap<hir::Variable, Option<hir::ExprId>>;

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
					let site = (!found.contains_key(&v)).then_some(operand);
					found.try_insert(v, site)?;
				} else {
					once.try_push(operand)?;
				}
			}
			E::Variable(v) => {
				found.try_insert(v, None)?;
			}
			E::CallClosure(c) => {
				for &v in c.captures {
					found.try_insert(v, None)?;
				}
			}
			E::AsyncBlock(c) => {
				for &v in c.captures {
					found.try_insert(v, None)?;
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
						found.try_insert(name, None)?;
					}
				}
				hir_walk::children(kind, if repeats { &mut repeated } else { &mut once })?;
			}
		}
	}
	Ok(found)
}

impl Lower<'_, '_> {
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
		let hir::ExprKind::Call(call) = expr.kind else {
			return Ok(false);
		};
		let hir::Call::Meta { hash } = call.call else {
			return Ok(false);
		};
		if !self.constants.async_functions.contains(&hash) {
			return Ok(false);
		}
		let uses = match facts {
			Some(uses) => uses,
			None => facts.insert(uses(self.exprs, block)?),
		};
		let site = match uses.get(variable) {
			Some(None) => return Ok(false), // ordinary lowering supplies the located refusal
			Some(Some(id)) => Some(*id),
			None => None,
		};
		let at = self.location(expr.span);
		let function = (self.resolve)(Resolve::Script(hash), at)?;
		let first_slot = self.next;
		let mut args = Vec::try_with_capacity(call.args.len())?;
		for &arg in call.args {
			// Even a bare local must be snapshotted before it can be rebound.
			args.try_push(self.expr(arg)?)?;
		}
		let (args_start, args_len) = self.function.arguments(&args)?;
		self.transaction
			.require_parameters(function, args_len, at)?;
		if let Some(site) = site {
			let sites = match &mut self.held_calls {
				Some(sites) => sites,
				slot @ None => {
					slot.insert(Box::try_new(Sites::new()).map_err(crate::alloc::Error::from)?)
				}
			};
			sites.try_insert(
				site,
				HeldCall {
					function,
					args_start,
					args_len,
					first_slot,
				},
			)?;
		}
		Ok(true)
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
			.and_then(|sites| sites.get(&operand))
		else {
			return Ok(false);
		};
		let HeldCall {
			function,
			args_start,
			args_len,
			first_slot,
		} = *call;
		let at = self.location(span);
		let call = self.transaction.script_call(function, args_len, at)?;
		self.emit(call.op(out, args_start), span)?;
		for value in (first_slot..first_slot + args_len).rev() {
			if self.dirty[value as usize] {
				self.emit(Op::Release { value }, span)?;
			}
		}
		Ok(true)
	}
}
