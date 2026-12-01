//! A confined call owns its evaluated arguments in private frame slots.
//! One await site can drive the call. Eligible named calls also support select.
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
	local_closures: HashMap<hir::Variable, (u32, Hash)>,
	awaits: HashMap<hir::ExprId, HeldCall>,
	selected: HashMap<hir::Variable, (HeldCall, u32)>,
}

#[derive(Clone, Copy)]
pub(super) enum Use {
	Await(hir::ExprId),
	Select,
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
			E::Select(select) => {
				let pending = if repeats { &mut repeated } else { &mut once };
				let mut distinct = crate::alloc::HashSet::new();
				for &operand in select.exprs {
					if let E::Variable(v) = exprs.get(ungroup(exprs, operand)).kind {
						let legal = distinct.try_insert(v)?
							&& matches!(found.get(&v), None | Some(Use::Select));
						found.try_insert(v, if legal { Use::Select } else { Use::Forbidden })?;
					} else {
						pending.try_push(operand)?;
					}
				}
				for arm in select.branches {
					pending.try_push(arm.body)?;
				}
				if let Some(default) = select.default {
					pending.try_push(default)?;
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
		if !matches!(self.await_policy, AwaitPolicy::File) && !self.is_file_stream_step() {
			return Ok(false);
		}
		let mut confined = true;
		super::super::code::async_callbacks::visit_uses(self.exprs, block, |v, usage| {
			if v == variable {
				confined &= usage.is_some_and(|(n, _)| n == arity);
			}
		})?;
		if !confined {
			return Err(self.refused(expr.span, Refusal::CallClosure));
		}
		let slot = self.async_literal_slot(hash, expr)?;
		// Keep the slot out of ordinary variable lookup. Only the proven await
		// can read it. A yield saves and releases it with the other frame slots.
		self.sites()?
			.local_closures
			.try_insert(variable, (slot, hash))?;
		Ok(true)
	}

	pub(super) fn is_file_stream_step(&self) -> bool {
		matches!(self.await_policy, AwaitPolicy::FileSync)
			&& matches!(
				self.constants.generators.get(&self.body_hash),
				Some((_, crate::runtime::Call::Stream))
			)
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
		let Some(&(value, target)) = sites.local_closures.get(&v) else {
			return Ok(false);
		};
		let args = self.operands(call.args)?;
		let (args_start, args_len) = self.function.arguments(&args)?;
		let pc = self.emit(
			Op::CallValue {
				out,
				value,
				args_start,
				args_len,
			},
			span,
		)?;
		self.transaction
			.generator_closure_call(self.body_hash, pc, target)?;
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
		if matches!(usage, Some(Use::Forbidden))
			|| (matches!(usage, Some(Use::Select))
				&& (matches!(target, Resolve::HeldClosure(_))
					|| !matches!(self.await_policy, AwaitPolicy::File)))
		{
			return Ok(false); // ordinary lowering supplies the located refusal
		}
		let at = self.location(expr.span);
		let function = (self.resolve)(target, at)?;
		let first_slot = self.next;
		let mut args = Vec::try_with_capacity(call.args.len())?;
		for (index, &arg) in call.args.iter().enumerate() {
			// Even a bare local must be snapshotted before it can be rebound.
			let slot = match call.call {
				hir::Call::Meta { hash }
					if matches!(self.await_policy, AwaitPolicy::File | AwaitPolicy::FileSync) =>
				{
					self.named_async_argument(hash, index, arg, true)?
				}
				_ => self.expr(arg)?,
			};
			args.try_push(slot)?;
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
		match usage {
			Some(Use::Await(site)) => {
				self.sites()?.awaits.try_insert(site, call)?;
			}
			Some(Use::Select) => {
				self.transaction.require_select_producer(function, at)?;
				let live = self.slot()?;
				self.emit(
					Op::Literal {
						out: live,
						value: Value::Bool(true),
					},
					expr.span,
				)?;
				self.sites()?.selected.try_insert(*variable, (call, live))?;
			}
			_ => {}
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

	// A fresh operation keeps an exclusive loan until it completes or select
	// exits. A winning arm can use its own stream again. Any other selected
	// stream might still be on loan; leave that case to the ordinary runtime.
	fn select_streams(
		&mut self,
		select: &hir::ExprSelect<'hir>,
		out: u32,
		ends: &mut Vec<u32>,
	) -> Result<()> {
		let mut streams = Vec::try_with_capacity(select.exprs.len())?;
		let mut selected = crate::alloc::HashSet::new();
		for &operand in select.exprs {
			let site = self.exprs.get(ungroup(self.exprs, operand));
			let hir::ExprKind::Call(call) = site.kind else {
				return Err(self.refused(site.span, Refusal::Select));
			};
			let (var, cursor) = self
				.stream_next(call)
				.ok_or_else(|| self.refused(site.span, Refusal::Select))?;
			if !selected.try_insert(var)? {
				return Err(self.refused(site.span, Refusal::Select));
			}
			streams.try_push((var, cursor, site.span))?;
		}
		for ((winner, cursor, site), arm) in streams.into_iter().zip(select.branches) {
			let mut pending = Vec::new();
			pending.try_push(arm.body)?;
			while let Some(id) = pending.pop() {
				let expr = self.exprs.get(id);
				if let hir::ExprKind::Variable(v) = expr.kind {
					if v != winner && selected.contains(&v) {
						return Err(self.refused(expr.span, Refusal::Select));
					}
				}
				hir_walk::children(expr.kind, &mut pending)?;
			}
			let result = self.slot()?;
			self.advance_next(cursor, result, site)?;
			ends.try_push(self.select_arm(arm, result, out)?)?;
		}
		Ok(())
	}

	pub(super) fn select_ready(
		&mut self,
		select: &hir::ExprSelect<'hir>,
		out: u32,
		span: Span,
	) -> Result<()> {
		if !matches!(self.await_policy, AwaitPolicy::File)
			|| select.exprs.is_empty()
			|| select.exprs.len() != select.branches.len()
		{
			return Err(self.refused(span, Refusal::Select));
		}
		let mut ends = Vec::new();
		if matches!(
			self.exprs.get(ungroup(self.exprs, select.exprs[0])).kind,
			hir::ExprKind::Call(call) if self.stream_next(call).is_some()
		) {
			self.select_streams(select, out, &mut ends)?;
		} else {
			for (&operand, arm) in select.exprs.iter().zip(select.branches) {
				let hir::ExprKind::Variable(v) = self.exprs.get(ungroup(self.exprs, operand)).kind
				else {
					return Err(self.refused(span, Refusal::Select));
				};
				let Some((call, live)) = self
					.held_calls
					.as_ref()
					.and_then(|s| s.selected.get(&v))
					.copied()
				else {
					return Err(self.refused(span, Refusal::Select));
				};
				let test = self.emit(Op::Jump { target: 0 }, span)?;
				let yes = self.pc();
				let result = self.slot()?;
				self.drive_saved_call(call, result, self.exprs.get(operand).span)?;
				self.emit(
					Op::Literal {
						out: live,
						value: Value::Bool(false),
					},
					span,
				)?;
				ends.try_push(self.select_arm(arm, result, out)?)?;
				self.function.patch(
					test,
					Op::Branch {
						condition: live,
						yes,
						no: self.pc(),
					},
				)?;
			}
		}
		if let Some(default) = select.default {
			self.expr_into(default, out)?;
		} else {
			self.unit_into(out, span)?;
		}
		let end = self.pc();
		for jump in ends {
			self.function.patch(jump, Op::Jump { target: end })?;
		}
		Ok(())
	}
}
