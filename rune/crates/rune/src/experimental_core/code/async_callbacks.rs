//! A file can lower a named asynchronous call before its callee or callers.
//! Seal both ends of each callback parameter together, before publishing code.
use super::*;
use crate::experimental_core::hir_walk;
use crate::{hir, Hash};

#[derive(Default)]
pub(super) struct Callbacks {
	parameters: Vec<Parameter>,
	owners: crate::hash::Map<core::ops::Range<usize>>,
	arguments: Vec<Argument>,
}

struct Parameter {
	function: u32,
	/// Whether all known incoming arguments are closure literals.
	literal: Option<bool>,
	variable: Option<hir::Variable>,
	escapes: bool,
	awaited: Option<(usize, Location)>,
}

struct Argument {
	owner: Hash,
	index: usize,
	// A literal's explicit arity, excluding captured environment slots.
	literal: Option<usize>,
	at: Location,
}

pub(crate) fn ungroup<'hir>(exprs: &hir::Exprs<'hir>, mut id: hir::ExprId) -> hir::Expr<'hir> {
	loop {
		let expr = *exprs.get(id);
		match expr.kind {
			hir::ExprKind::Group(inner) => id = inner,
			_ => return expr,
		}
	}
}

pub(crate) fn variable_callee(exprs: &hir::Exprs<'_>, call: hir::Call) -> Option<hir::Variable> {
	match call {
		hir::Call::Var { name } => Some(name),
		hir::Call::Expr { expr } => match ungroup(exprs, expr).kind {
			hir::ExprKind::Variable(v) => Some(v),
			_ => None,
		},
		_ => None,
	}
}

impl CompileTransaction {
	pub(crate) fn observe_callback_parameters(
		&mut self,
		owner: Hash,
		function: u32,
		exprs: &hir::Exprs<'_>,
		item: &hir::ItemFn<'_>,
		at: Location,
	) -> Result<()> {
		if item.args.is_empty() || owner == Hash::type_hash(["main"]) {
			return Ok(());
		}
		let proof = &mut self.readiness()?.callbacks;
		let parameters = &mut proof.parameters;
		let start = parameters.len();
		for hir::FnArg::Pat(pat) in item.args {
			let (variable, escapes) = match pat.pat.kind {
				hir::PatKind::Path(hir::PatPathKind::Ident { variable, .. }) => {
					(Some(*variable), false)
				}
				hir::PatKind::Ignore => (None, false),
				_ => (None, true),
			};
			parameters.try_push(Parameter {
				function,
				literal: None,
				variable,
				escapes,
				awaited: None,
			})?;
		}
		proof.owners.try_insert(owner, start..parameters.len())?;
		let parameters = &mut parameters[start..];
		let mut pending = Vec::new();
		hir_walk::block(&item.body, &mut pending)?;
		while let Some(id) = pending.pop() {
			use hir::ExprKind as E;
			let expr = exprs.get(id);
			if let E::Await(operand) = expr.kind {
				if let E::Call(c) = ungroup(exprs, operand).kind {
					if let Some(v) = variable_callee(exprs, c.call) {
						if let Some(p) = parameters.iter_mut().find(|p| p.variable == Some(v)) {
							let first = p.awaited.get_or_insert((
								c.args.len(),
								Location {
									start: expr.span.start.0,
									end: expr.span.end.0,
									..at
								},
							));
							p.escapes |= first.0 != c.args.len();
							pending.try_extend_from_slice(c.args)?;
							continue;
						}
					}
				}
			}
			let mut forbid = |v| {
				if let Some(p) = parameters.iter_mut().find(|p| p.variable == Some(v)) {
					p.escapes = true;
				}
			};
			match expr.kind {
				E::Variable(v) => forbid(v),
				E::Call(c) => {
					if let hir::Call::Var { name } = c.call {
						forbid(name);
					}
				}
				E::CallClosure(c) => c.captures.iter().copied().for_each(&mut forbid),
				E::AsyncBlock(b) => b.captures.iter().copied().for_each(&mut forbid),
				_ => {}
			}
			hir_walk::children(expr.kind, &mut pending)?;
		}
		Ok(())
	}

	pub(crate) fn callback_parameter(&self, owner: Hash, v: hir::Variable) -> bool {
		let Some(file) = &self.select else {
			return false;
		};
		let proof = &file.callbacks;
		proof
			.owners
			.get(&owner)
			.and_then(|range| proof.parameters.get(range.clone()))
			.is_some_and(|parameters| {
				parameters
					.iter()
					.any(|p| p.variable == Some(v) && !p.escapes && p.awaited.is_some())
			})
	}

	pub(crate) fn record_callback_argument(
		&mut self,
		owner: Hash,
		index: usize,
		literal: Option<usize>,
		at: Location,
	) -> Result<()> {
		self.readiness()?.callbacks.arguments.try_push(Argument {
			owner,
			index,
			literal,
			at,
		})?;
		Ok(())
	}

	pub(crate) fn seal_callbacks(&mut self, private: &mut Vec<u32>) -> Result<()> {
		let Some(file) = &mut self.select else {
			return Ok(());
		};
		let proof = &mut file.callbacks;
		for a in &proof.arguments {
			let param = proof
				.owners
				.get(&a.owner)
				.and_then(|range| proof.parameters.get_mut(range.clone()))
				.and_then(|params| params.get_mut(a.index));
			let Some(p) = param else {
				if a.literal.is_some() {
					return Err(Error::refused(Refusal::CallClosure).at(a.at));
				}
				continue;
			};
			let literal = a.literal.is_some();
			if *p.literal.get_or_insert(literal) != literal
				|| literal && (p.escapes || p.awaited.is_some_and(|(n, _)| a.literal != Some(n)))
			{
				return Err(Error::refused(Refusal::CallClosure).at(a.at));
			}
		}
		let mut last_private = None;
		for p in &proof.parameters {
			if p.literal == Some(true) {
				if last_private != Some(p.function) {
					private.try_push(p.function)?;
					last_private = Some(p.function);
				}
			} else if let Some((_, at)) = p.awaited {
				return Err(Error::refused(Refusal::Await).at(at));
			}
		}
		Ok(())
	}
}
