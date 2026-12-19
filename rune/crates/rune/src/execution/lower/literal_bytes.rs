//! Prove uses by HIR binding identity, before emitting the initializer. An
//! unrecognized edge is an ordinary read and therefore disqualifies the local.
use super::*;
use crate::alloc::HashSet;
use hir::ExprKind as E;

const DEBUG: Hash = crate::hash!(::std::io::dbg);

fn receiver(exprs: &hir::Exprs<'_>, mut id: hir::ExprId) -> Option<hir::Variable> {
	loop {
		match exprs.get(id).kind {
			E::Variable(var) => return Some(var),
			E::Group(inner) => id = inner,
			_ => return None,
		}
	}
}

fn byte_match_arms(exprs: &hir::Exprs<'_>, m: &hir::ExprMatch<'_>) -> bool {
	m.branches.iter().all(|arm| {
		arm.pat.names.is_empty()
			&& match arm.pat.pat.kind {
				hir::PatKind::Ignore => true,
				hir::PatKind::Lit(id) => matches!(
					exprs.get_checked(id).map(|e| e.kind),
					Some(E::Lit(hir::Lit::ByteStr(_)))
				),
				_ => false,
			}
	})
}

fn eligible_byte_bindings(
	exprs: &hir::Exprs<'_>,
	block: &hir::Block<'_>,
	clone_tail: Option<hir::ExprId>,
) -> Result<HashSet<hir::Variable>> {
	let mut forbidden = HashSet::new();
	let mut eligible = HashSet::new();
	// A direct literal needs no read. A conversion still needs an
	// approved one. The same forbidden uses veto either source below.
	for statement in block.statements {
		let hir::Stmt::Local(local) = statement else {
			continue;
		};
		let hir::PatKind::Path(hir::PatPathKind::Ident { variable, .. }) = local.pat.pat.kind
		else {
			continue;
		};
		if matches!(exprs.get(local.expr).kind, E::Lit(hir::Lit::ByteStr(_))) {
			eligible.try_insert(*variable)?;
		}
	}
	let mut pending = Vec::new();
	super::super::hir_walk::block(block, &mut pending)?;
	while let Some(id) = pending.pop() {
		let kind = exprs.get(id).kind;
		match kind {
			E::Variable(var) => {
				forbidden.try_insert(var)?;
			}
			E::Call(c) => {
				match c.call {
					// Skip only this exact receiver edge. The same binding in
					// an argument, nested body or another call is still visited.
					hir::Call::Associated {
						target,
						hash,
						name_hash,
					} if hash == name_hash
						&& ((c.args.is_empty()
							&& (hash == Hash::ident("len")
								|| hash == Hash::ident("capacity")
								|| (Some(id) == clone_tail && hash == Hash::ident("clone"))))
							|| (c.args.len() == 1 && hash == Hash::ident("push"))) =>
					{
						if let Some(var) = receiver(exprs, target) {
							eligible.try_insert(var)?;
							for &argument in c.args {
								pending.try_push(argument)?;
							}
							continue;
						}
					}
					hir::Call::Meta { hash: DEBUG } => {
						for &argument in c.args {
							if let Some(var) = receiver(exprs, argument) {
								eligible.try_insert(var)?;
							} else {
								pending.try_push(argument)?;
							}
						}
						continue;
					}
					hir::Call::Var { name } => {
						forbidden.try_insert(name)?;
					}
					_ => {}
				}
				super::super::hir_walk::children(kind, &mut pending)?;
			}
			E::Match(m) => {
				if let Some(var) = receiver(exprs, m.expr).filter(|_| byte_match_arms(exprs, m)) {
					eligible.try_insert(var)?;
					// Exempt only the scrutinee. Even an unreachable arm can capture or return it.
					for arm in m.branches {
						if let Some(id) = arm.condition {
							pending.try_push(id)?;
						}
						pending.try_push(arm.body)?;
					}
				} else {
					super::super::hir_walk::children(kind, &mut pending)?;
				}
			}
			E::CallClosure(c) => {
				for &var in c.captures {
					forbidden.try_insert(var)?;
				}
			}
			E::AsyncBlock(c) => {
				for &var in c.captures {
					forbidden.try_insert(var)?;
				}
			}
			_ => super::super::hir_walk::children(kind, &mut pending)?,
		}
	}
	eligible.retain(|var| !forbidden.contains(var));
	Ok(eligible)
}

impl Lower<'_, '_> {
	fn conversion_source(&self, id: hir::ExprId) -> Option<hir::Variable> {
		let E::Call(call) = self.exprs.get(id).kind else {
			return None;
		};
		let hir::Call::Associated {
			target,
			hash,
			name_hash,
		} = call.call
		else {
			return None;
		};
		if hash != name_hash || hash != Hash::ident("into_bytes") || !call.args.is_empty() {
			return None;
		}
		let var = receiver(self.exprs, target)?;
		self.proven_string(target, &mut 128).then_some(var)
	}

	pub(super) fn bind_local_bytes(
		&mut self,
		block: &hir::Block<'_>,
		eligible: &mut Option<HashSet<hir::Variable>>,
		id: hir::ExprId,
		var: hir::Variable,
		out: u32,
	) -> Result<bool> {
		let expr = *self.exprs.get(id);
		let (source, refusal) = match expr.kind {
			E::Lit(hir::Lit::ByteStr(_)) => (None, Refusal::ByteStr),
			E::Call(_) => match self.conversion_source(id) {
				Some(source) => (Some(source), Refusal::Method),
				None => return Ok(false),
			},
			_ => return Ok(false),
		};
		if !self.file_locals || !self.context.has_default_modules() {
			return Err(self.refused(expr.span, refusal));
		}
		let eligible = match eligible {
			Some(set) => set,
			None => eligible.insert(eligible_byte_bindings(self.exprs, block, self.clone_tail)?),
		};
		if !eligible.contains(&var) {
			return Err(self.refused(expr.span, refusal));
		}
		if let Some(source) = source {
			let slot = self.variable(source, expr.span)?;
			let (args_start, args_len) = self.function.arguments(&[slot])?;
			self.emit(
				Op::Call {
					out,
					function: super::super::code::STRING_INTO_LOCAL_BYTES,
					args_start,
					args_len,
				},
				expr.span,
			)?;
		} else if let E::Lit(hir::Lit::ByteStr(bytes)) = expr.kind {
			self.emit_bytes_binding(bytes, out, expr.span)?;
		}
		Ok(true)
	}

	fn emit_bytes_binding(&mut self, bytes: &[u8], out: u32, span: Span) -> Result<()> {
		let args_start = self.function.pack_literal_bytes(bytes)?;
		self.emit(
			Op::Call {
				out,
				function: super::super::code::BIND_LITERAL_BYTES,
				args_start,
				args_len: 0,
			},
			span,
		)?;
		Ok(())
	}

	pub(super) fn byte_match_root(&mut self, m: &hir::ExprMatch<'_>) -> Result<Option<u32>> {
		if !self.file_locals || !self.context.has_default_modules() {
			return Ok(None);
		}
		let mut id = m.expr;
		let mut groups = 0;
		while let E::Group(inner) = self.exprs.get(id).kind {
			groups += 1;
			if self.depth + groups >= 128 {
				return Ok(None); // pattern_root reports the existing depth refusal.
			}
			id = inner;
		}
		let expr = *self.exprs.get(id);
		match expr.kind {
			E::Lit(hir::Lit::ByteStr(bytes)) if byte_match_arms(self.exprs, m) => {
				let slot = self.slot()?;
				self.emit_bytes_binding(bytes, slot, expr.span)?;
				Ok(Some(slot))
			}
			E::Variable(_) => Ok(self
				.local_bytes_slot(id, expr.span)?
				.filter(|_| byte_match_arms(self.exprs, m))),
			_ => Ok(None),
		}
	}

	fn local_bytes_binding(&self, target: hir::ExprId) -> Option<hir::Variable> {
		let var = receiver(self.exprs, target)?;
		let (_, init) = self.text_bindings.iter().rev().find(|(v, _)| *v == var)?;
		(matches!(self.exprs.get(*init).kind, E::Lit(hir::Lit::ByteStr(_)))
			|| self.conversion_source(*init).is_some())
		.then_some(var)
	}

	/// Retain the original initializer's diagnostic until all callers are sealed.
	pub(super) fn byte_clone_refusal(&self, target: hir::ExprId) -> Result<Error> {
		let var = self
			.local_bytes_binding(target)
			.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "clone receiver"))?;
		let (_, init) = self
			.text_bindings
			.iter()
			.rev()
			.find(|(v, _)| *v == var)
			.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "clone initializer"))?;
		let expr = self.exprs.get(*init);
		let class = if matches!(expr.kind, E::Lit(hir::Lit::ByteStr(_))) {
			Refusal::ByteStr
		} else {
			Refusal::Method
		};
		Ok(self.refused(expr.span, class))
	}

	pub(super) fn local_bytes_slot(&self, target: hir::ExprId, span: Span) -> Result<Option<u32>> {
		self.local_bytes_binding(target)
			.map(|var| self.variable(var, span))
			.transpose()
	}
}
