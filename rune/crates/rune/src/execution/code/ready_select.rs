//! A caller can be lowered before the body of its named producer. Check every
//! select obligation against the resolved function id before sealing the file.
use super::*;
use crate::alloc::{Box, HashSet};
use crate::hir;

#[derive(Default)]
pub(super) struct Readiness {
	pub(super) callbacks: async_callbacks::Callbacks,
	producers: HashSet<u32>,
	required: Vec<(u32, Location)>,
}

fn returns_first_poll(exprs: &hir::Exprs<'_>, item: &hir::ItemFn<'_>) -> bool {
	use hir::ExprKind as E;
	let (mut id, statement) = match (item.body.statements, item.body.value) {
		([], Some(id)) => (id, false),
		([hir::Stmt::Expr(_, id)], None) => (*id, true),
		_ => return false,
	};
	let mut returned = false;
	loop {
		let Some(expr) = exprs.get_checked(id) else {
			return false;
		};
		match expr.kind {
			E::Group(inner) => id = inner,
			E::Return(Some(inner)) if !returned => {
				returned = true;
				id = inner;
			}
			_ if statement && !returned => return false,
			E::Lit(_) => return true,
			E::Tuple(tuple) => return tuple.items.is_empty(),
			E::Variable(v) => return item.args.iter().any(|hir::FnArg::Pat(arg)| {
				matches!(arg.pat.kind, hir::PatKind::Path(hir::PatPathKind::Ident { variable, .. }) if *variable == v)
			}),
			_ => return false,
		}
	}
}

impl CompileTransaction {
	pub(super) fn readiness(&mut self) -> Result<&mut Readiness> {
		Ok(match &mut self.select {
			Some(proof) => proof,
			slot @ None => {
				slot.insert(Box::try_new(Readiness::default()).map_err(crate::alloc::Error::from)?)
			}
		})
	}

	pub(crate) fn observe_select_producer(
		&mut self,
		id: u32,
		exprs: &hir::Exprs<'_>,
		item: &hir::ItemFn<'_>,
	) -> Result<()> {
		if returns_first_poll(exprs, item) {
			self.readiness()?.producers.try_insert(id)?;
		}
		Ok(())
	}

	pub(crate) fn require_select_producer(&mut self, id: u32, at: Location) -> Result<()> {
		self.readiness()?.required.try_push((id, at))?;
		Ok(())
	}

	pub(crate) fn check_select_producers(&self) -> Result<()> {
		if let Some(proof) = &self.select {
			for (id, at) in &proof.required {
				if !proof.producers.contains(id) {
					return Err(Error::refused(Refusal::AwaitRequired).at(*at));
				}
			}
		}
		Ok(())
	}
}
