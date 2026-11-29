//! Prove uses by HIR binding identity, before emitting the initializer. An
//! unrecognized edge is an ordinary read and therefore disqualifies the local.
use super::*;
use crate::alloc::HashSet;
use hir::ExprKind as E;

fn receiver(exprs: &hir::Exprs<'_>, mut id: hir::ExprId) -> Option<hir::Variable> {
	loop {
		match exprs.get(id).kind {
			E::Variable(var) => return Some(var),
			E::Group(inner) => id = inner,
			_ => return None,
		}
	}
}

fn length_only_bindings(
	exprs: &hir::Exprs<'_>,
	block: &hir::Block<'_>,
) -> Result<HashSet<hir::Variable>> {
	let mut forbidden = HashSet::new();
	let mut lengths = HashSet::new();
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
					} if c.args.is_empty() && hash == Hash::ident("len") && hash == name_hash => {
						if let Some(var) = receiver(exprs, target) {
							lengths.try_insert(var)?;
							continue;
						}
					}
					hir::Call::Var { name } => {
						forbidden.try_insert(name)?;
					}
					_ => {}
				}
				super::super::hir_walk::children(kind, &mut pending)?;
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
	lengths.retain(|var| !forbidden.contains(var));
	Ok(lengths)
}

impl Lower<'_, '_> {
	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn bind_literal_bytes(
		&mut self,
		block: &hir::Block<'_>,
		eligible: &mut Option<HashSet<hir::Variable>>,
		id: hir::ExprId,
		var: hir::Variable,
		bytes: &[u8],
		out: u32,
	) -> Result<()> {
		let span = self.exprs.get(id).span;
		if !self.file_locals || !self.context.has_default_modules() {
			return Err(self.refused(span, Refusal::ByteStr));
		}
		let eligible = match eligible {
			Some(set) => set,
			None => eligible.insert(length_only_bindings(self.exprs, block)?),
		};
		if !eligible.contains(&var) {
			return Err(self.refused(span, Refusal::ByteStr));
		}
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

	fn local_bytes_binding(&self, target: hir::ExprId) -> Option<hir::Variable> {
		let var = receiver(self.exprs, target)?;
		let (_, init) = self.text_bindings.iter().rev().find(|(v, _)| *v == var)?;
		matches!(self.exprs.get(*init).kind, E::Lit(hir::Lit::ByteStr(_))).then_some(var)
	}

	pub(super) fn local_bytes_slot(&self, target: hir::ExprId, span: Span) -> Result<Option<u32>> {
		self.local_bytes_binding(target)
			.map(|var| self.variable(var, span))
			.transpose()
	}
}
