//! A file may render an independently cloned Bytes. Keep the proof on resolved
//! script identities until the complete set of bodies and source uses is known.
use super::*;
use crate::hir::{self, ExprKind as E};

#[derive(Default)]
pub(super) struct Returns {
	forward: crate::hash::Map<Hash>,
	pub(super) producers: Vec<(Hash, Error)>,
}

impl Returns {
	/// Only a single unconditional tail can carry the result in this cut.
	pub(super) fn tail(
		&mut self,
		owner: Hash,
		exprs: &hir::Exprs<'_>,
		item: &hir::ItemFn<'_>,
	) -> Result<Option<hir::ExprId>> {
		let body = &item.body;
		let id = match (body.value, body.statements.last()) {
			(Some(id), _) => id,
			(None, Some(hir::Stmt::Expr(_, id)))
				if matches!(exprs.get(*id).kind, E::Return(Some(_))) =>
			{
				*id
			}
			_ => return Ok(None),
		};
		let mut value = id;
		if let E::Return(Some(inner)) = exprs.get(value).kind {
			value = inner;
		}
		while let E::Group(inner) = exprs.get(value).kind {
			value = inner;
		}
		let E::Call(call) = exprs.get(value).kind else {
			return Ok(None);
		};
		let next = match call.call {
			hir::Call::Meta { hash } => Some(hash),
			hir::Call::Associated {
				hash, name_hash, ..
			} if hash == name_hash && hash == Hash::ident("clone") && call.args.is_empty() => None,
			_ => return Ok(None),
		};
		if body.label.is_some()
			|| exprs.expressions().any(|expr| match expr.kind {
				E::Return(_) => !core::ptr::eq(expr, exprs.get(id)),
				E::Try(_) | E::Yield(_) => true,
				_ => false,
			}) {
			return Ok(None);
		}
		if let Some(next) = next {
			self.forward.try_insert(owner, next)?;
			Ok(None)
		} else {
			Ok(Some(value))
		}
	}

	pub(super) fn seal(
		&self,
		sync_file: bool,
		uses: &[Hash],
		entries: &[(Hash, Option<Function>, Option<Location>)],
		internal: &mut Vec<u32>,
	) -> Result<Option<u32>> {
		let Some(&(producer, baseline_refusal)) = self.producers.first() else {
			return Ok(None);
		};
		let refusal = || baseline_refusal;
		if !sync_file || self.producers.len() != 1 {
			return Err(refusal());
		}
		let main = Hash::type_hash(["main"]);
		let mut current = main;
		let mut chain = crate::alloc::HashSet::new();
		loop {
			if !chain.try_insert(current)? {
				return Err(refusal());
			}
			if current == producer {
				break;
			}
			current = *self.forward.get(&current).ok_or_else(refusal)?;
		}

		// Each helper has exactly one incoming source use, its predecessor's
		// resolved tail call. A second use (including a function value) cannot
		// enter this chain. Even main itself must have no script callers.
		let mut incoming = crate::alloc::HashSet::new();
		for &hash in uses {
			if chain.contains(&hash) && (hash == main || !incoming.try_insert(hash)?) {
				return Err(refusal());
			}
		}
		if incoming.len() + 1 != chain.len() {
			return Err(refusal());
		}
		let mut main_id = None;
		for (index, (hash, _, _)) in entries.iter().enumerate() {
			if chain.contains(hash) {
				let id = index as u32;
				if internal.contains(&id) {
					return Err(refusal());
				}
				internal.try_push(id)?;
				if *hash == main {
					main_id = Some(id);
				}
			}
		}
		Ok(Some(main_id.ok_or_else(refusal)?))
	}
}
