//! A bare local copy shares ownership. Prove every use of every name
//! before emitting the initializer, keeping explicit clones independent.
use super::*;
use crate::alloc::{Box, HashMap, HashSet};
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

// Called only after byte_match_arms checked names and literal types.
fn returns_scrutinee(exprs: &hir::Exprs<'_>, m: &hir::ExprMatch<'_>, var: hir::Variable) -> bool {
	let Some((last, literals)) = m.branches.split_last() else {
		return false;
	};
	!literals.is_empty()
		&& matches!(last.pat.pat.kind, hir::PatKind::Ignore)
		&& last.condition.is_none()
		&& receiver(exprs, last.body) == Some(var)
		&& literals.iter().all(|arm| {
			if arm.condition.is_some() || !matches!(arm.pat.pat.kind, hir::PatKind::Lit(_)) {
				return false;
			}
			let mut id = arm.body;
			while let E::Group(inner) = exprs.get(id).kind {
				id = inner;
			}
			matches!(
				exprs.get(id).kind,
				E::Lit(hir::Lit::Signed(_) | hir::Lit::Unsigned(_))
			)
		})
}

pub(super) struct ByteBindings {
	return_origin: Option<hir::Variable>,
	direct: Option<hir::Variable>,
	direct_slot: Option<u32>,
	direct_refusal: Option<Error>,
	eligible: HashSet<hir::Variable>,
	// Direct statement or named initializer ID to receiver expression.
	clones: HashMap<hir::ExprId, hir::ExprId>,
}

fn clone_target(exprs: &hir::Exprs<'_>, id: hir::ExprId) -> Option<hir::ExprId> {
	let E::Call(call) = exprs.get(id).kind else {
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
	(hash == name_hash && hash == Hash::ident("clone") && call.args.is_empty()).then_some(target)
}

// Proof-only data. Each named clone starts its own group. Retain the
// link to its source for vetoes and for the original diagnostic.
#[derive(Default)]
struct ByteUses {
	roots: HashMap<hir::Variable, hir::Variable>,
	shares: HashSet<hir::ExprId>,
	clones: HashMap<hir::ExprId, hir::ExprId>,
	copies: Vec<(hir::Variable, hir::Variable)>,
	eligible: HashSet<hir::Variable>,
}

impl ByteUses {
	// Inspect whole statements before hir_walk flattens a block. Only a
	// share can cross a block boundary. HIR IDs distinguish shadowing.
	fn collect(&mut self, lower: &mut Lower<'_, '_>, block: &hir::Block<'_>) -> Result<()> {
		let mut declared = HashSet::new();
		for stmt in block.statements {
			let (id, dest) = match stmt {
				hir::Stmt::Expr(_, id) => (*id, None),
				hir::Stmt::Local(local) => {
					let hir::PatKind::Path(hir::PatPathKind::Ident { variable, .. }) =
						local.pat.pat.kind
					else {
						continue;
					};
					(local.expr, Some(*variable))
				}
			};
			if let Some(target) = clone_target(lower.exprs, id) {
				if let Some(source) = receiver(lower.exprs, target).filter(|v| declared.contains(v))
				{
					self.clones.try_insert(id, target)?;
					self.eligible.try_insert(source)?;
					if let Some(copy) = dest {
						self.eligible.try_insert(copy)?;
						self.roots.try_insert(copy, copy)?;
						self.copies.try_push((self.roots[&source], copy))?;
					}
				}
			}
			let Some(var) = dest else { continue };
			match lower.exprs.get(id).kind {
				E::Lit(hir::Lit::ByteStr(_)) => {
					self.roots.try_insert(var, var)?;
					self.eligible.try_insert(var)?;
				}
				E::Variable(source) => {
					if let Some(root) = self
						.roots
						.get(&source)
						.copied()
						.or_else(|| lower.byte_copies.contains(&source).then_some(source))
					{
						self.shares.try_insert(id)?;
						self.roots.try_insert(var, root)?;
						self.eligible.try_insert(source)?;
						self.eligible.try_insert(var)?;
					}
				}
				E::Call(_) if lower.conversion_source(id).is_some() => {
					self.roots.try_insert(var, var)?;
				}
				_ => {}
			}
			if self.roots.contains_key(&var) {
				declared.try_insert(var)?;
			}
			lower.text_bindings.try_push((var, id))?;
		}
		Ok(())
	}
}

impl Lower<'_, '_> {
	// During discovery a key can refer to a local following the byte
	// initializer. Only the real scope is available during emission.
	#[inline(never)]
	fn byte_bindings(&mut self, block: &hir::Block<'_>) -> Result<Box<ByteBindings>> {
		let mark = self.text_bindings.len();
		let result = self.prove_byte_bindings(block);
		self.text_bindings.truncate(mark);
		result
	}

	fn prove_byte_bindings(&mut self, block: &hir::Block<'_>) -> Result<Box<ByteBindings>> {
		let uses = self.collect_byte_uses(block)?;
		eligible_byte_bindings(self, block, self.byte_tail, uses)
	}

	#[inline(never)]
	fn collect_byte_uses(&mut self, block: &hir::Block<'_>) -> Result<ByteUses> {
		use super::super::hir_walk;
		let mut uses = ByteUses::default();
		uses.collect(self, block)?;
		let mut pending = Vec::new();
		hir_walk::block(block, &mut pending)?;
		while let Some(id) = pending.pop() {
			let kind = self.exprs.get(id).kind;
			match kind {
				E::Block(b) => uses.collect(self, b)?,
				E::Loop(l) => uses.collect(self, &l.body)?,
				E::For(f) => uses.collect(self, &f.body)?,
				E::If(c) => {
					for branch in c.branches {
						uses.collect(self, &branch.block)?;
					}
					if let Some(b) = c.fallback {
						uses.collect(self, b)?;
					}
				}
				_ => {}
			}
			hir_walk::children(kind, &mut pending)?;
		}
		Ok(uses)
	}
}

fn eligible_byte_bindings(
	lower: &Lower<'_, '_>,
	block: &hir::Block<'_>,
	byte_tail: Option<hir::ExprId>,
	uses: ByteUses,
) -> Result<Box<ByteBindings>> {
	let exprs = lower.exprs;
	let ByteUses {
		roots,
		shares,
		clones,
		copies,
		mut eligible,
	} = uses;
	let root = |v| roots.get(&v).copied().unwrap_or(v);
	let mut forbidden = HashSet::new();
	// A terminal clone must still originate in a literal or conversion.
	let byte_tail = byte_tail.filter(|&id| {
		let source = clone_target(exprs, id)
			.and_then(|target| receiver(exprs, target))
			.map(root);
		!copies.iter().any(|&(_, copy)| Some(copy) == source)
	});
	let mutation_receiver = |target| {
		receiver(exprs, target).filter(|v| roots.contains_key(v) || lower.byte_copies.contains(v))
	};
	let leaf = |id: hir::ExprId| {
		byte_tail.is_some_and(|tail| {
			super::super::frontend::byte_returns::tree_leaf(exprs, tail, id.index())
		})
	};
	// Record the earliest contributing initializer even if the result
	// mentions its last alias first. A named copy has its own root.
	let mut origins = HashSet::new();
	let mut return_origin = None;
	let mut direct = None;
	let mut pending = Vec::new();
	super::super::hir_walk::block(block, &mut pending)?;
	while let Some(id) = pending.pop() {
		if shares.contains(&id) || clones.contains_key(&id) {
			// Only this exact initializer or zero-argument clone was proved.
			continue;
		}
		let kind = exprs.get(id).kind;
		// Never grant a destination the read exception. A group around
		// the receiver is fine, but a grouped destination is not assignable.
		let write = match kind {
			E::Assign(a) => Some((a.lhs, a.rhs, true)),
			E::Binary(b) if b.op.is_assign() => Some((b.lhs, b.rhs, false)),
			_ => None,
		};
		if let Some((mut lhs, rhs, mut plain)) = write {
			while let E::Group(inner) = exprs.get(lhs).kind {
				lhs = inner;
				plain = false;
			}
			if let E::Index(i) = exprs.get(lhs).kind {
				match mutation_receiver(i.target) {
					Some(var)
						if plain
							&& lower.byte_index_key(i.index)?
							&& lower.byte_index_key(rhs)? =>
					{
						eligible.try_insert(var)?;
					}
					_ => pending.try_push(i.target)?,
				}
				pending.try_push(i.index)?;
				pending.try_push(rhs)?;
				continue;
			}
		}
		match kind {
			E::Index(i) if lower.byte_index_key(i.index)? => {
				if let Some(var) = receiver(exprs, i.target) {
					eligible.try_insert(var)?;
				} else {
					pending.try_push(i.target)?;
				}
				pending.try_push(i.index)?;
			}
			E::Variable(var) if roots.contains_key(&var) && leaf(id) => {
				eligible.try_insert(var)?;
				origins.try_insert(root(var))?;
			}
			E::Variable(var) if Some(id) == byte_tail && roots.contains_key(&var) => {
				// Only this read of this binding can return the live handle.
				eligible.try_insert(var)?;
				direct = Some(var);
				return_origin = Some(root(var));
			}
			E::Variable(var) => {
				forbidden.try_insert(root(var))?;
			}
			E::Call(c) => {
				if let Some(var) =
					clone_target(exprs, id).and_then(|target| receiver(exprs, target))
				{
					let original = root(var);
					if roots.contains_key(&var)
						&& !copies.iter().any(|&(_, copy)| copy == original)
						&& leaf(id)
					{
						eligible.try_insert(var)?;
						origins.try_insert(original)?;
						continue;
					}
				}
				if lower
					.transaction
					.byte_calls
					.as_deref()
					.is_some_and(|calls| calls.local_edge(lower.body_hash, id, c, exprs))
				{
					continue;
				}
				match c.call {
					hir::Call::Associated {
						target,
						hash,
						name_hash,
					} if hash == name_hash && hash == Hash::ident("clear") && c.args.is_empty() => {
						if let Some(var) = mutation_receiver(target) {
							eligible.try_insert(var)?;
							continue;
						}
					}
					// Skip the receiver and its exact self-push argument.
					// Walk every other argument, including blocks and aliases.
					hir::Call::Associated {
						target,
						hash,
						name_hash,
					} if hash == name_hash
						&& ((c.args.is_empty()
							&& (hash == Hash::ident("len")
								|| hash == Hash::ident("capacity")
								|| hash == Hash::ident("is_empty")
								|| hash == Hash::ident("first")
								|| hash == Hash::ident("last")
								|| (Some(id) == byte_tail && hash == Hash::ident("clone"))))
							|| (c.args.len() == 1 && hash == Hash::ident("push"))) =>
					{
						if let Some(var) = receiver(exprs, target) {
							eligible.try_insert(var)?;
							for &argument in c.args {
								if receiver(exprs, argument) != Some(var) {
									pending.try_push(argument)?;
								}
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
						forbidden.try_insert(root(name))?;
					}
					_ => {}
				}
				super::super::hir_walk::children(kind, &mut pending)?;
			}
			E::Match(m) => {
				if let Some(var) = receiver(exprs, m.expr).filter(|_| byte_match_arms(exprs, m)) {
					eligible.try_insert(var)?;
					// Only this exact tail may provisionally return the receiver.
					let arms = if Some(id) == byte_tail && returns_scrutinee(exprs, m, var) {
						return_origin = Some(root(var));
						&m.branches[..m.branches.len() - 1]
					} else {
						m.branches
					};
					for arm in arms {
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
					forbidden.try_insert(root(var))?;
				}
			}
			E::AsyncBlock(c) => {
				for &var in c.captures {
					forbidden.try_insert(root(var))?;
				}
			}
			_ => super::super::hir_walk::children(kind, &mut pending)?,
		}
	}
	// Every copy follows its source. Reverse order propagates a veto
	// through any number of copies before the first binding is lowered.
	for &(source, copy) in copies.iter().rev() {
		if return_origin == Some(copy) {
			return_origin = Some(source);
		}
		if origins.contains(&copy) {
			origins.try_insert(source)?;
		}
		if forbidden.contains(&copy) {
			forbidden.try_insert(source)?;
		}
	}
	if !origins.is_empty() {
		return_origin = lower
			.text_bindings
			.iter()
			.find_map(|(v, _)| origins.contains(v).then_some(*v));
		if return_origin.is_none() {
			return Err(Error::new(ErrorKind::InvalidCode, "byte return origin"));
		}
	}
	eligible.retain(|var| !forbidden.contains(&root(*var)));
	Ok(Box::try_new(ByteBindings {
		eligible,
		clones,
		return_origin,
		direct,
		direct_slot: None,
		direct_refusal: None,
	})
	.map_err(crate::alloc::Error::from)?)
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

	// A direct site alone says nothing about the type of the receiver.
	pub(super) fn byte_clone_source(
		&self,
		proof: &ByteBindings,
		id: hir::ExprId,
	) -> Option<hir::Variable> {
		let target = *proof.clones.get(&id)?;
		self.local_bytes_binding(target)
			.filter(|var| proof.eligible.contains(var))
	}

	/// A local copy has no file return producer. Keep the regular clone
	/// arm and its forwarding proof exclusive to the original's sealed tail.
	pub(super) fn emit_local_clone(
		&mut self,
		id: hir::ExprId,
		var: hir::Variable,
		binding: Option<(hir::Variable, u32)>,
	) -> Result<()> {
		let span = self.exprs.get(id).span;
		let source = self.variable(var, span)?;
		let mark = self.next;
		let out = match binding {
			Some((_, out)) => out,
			None => self.slot()?,
		};
		let (args_start, args_len) = self.function.arguments(&[source])?;
		self.enter(id)?;
		let result = self.emit(
			Op::Call {
				out,
				function: super::super::code::CLONE_LOCAL_BYTES,
				args_start,
				args_len,
			},
			span,
		);
		self.depth -= 1;
		result?;
		if let Some((var, _)) = binding {
			self.byte_copies.try_insert(var)?;
		}
		self.pop_to(mark, span)
	}

	#[inline(never)]
	fn bind_byte_share(
		&mut self,
		block: &hir::Block<'_>,
		bindings: &mut Option<Box<ByteBindings>>,
		id: hir::ExprId,
		var: hir::Variable,
		out: u32,
	) -> Result<bool> {
		let proof = match bindings {
			Some(set) => set,
			None => bindings.insert(self.byte_bindings(block)?),
		};
		if !proof.eligible.contains(&var)
			|| self
				.local_bytes_slot(id, self.exprs.get(id).span)?
				.is_none()
		{
			return Err(self.byte_clone_refusal(id)?);
		}
		// inner_variable retains the handle in the fresh destination slot.
		// The last live slot or result owns the final release.
		self.expr_into(id, out)?;
		self.byte_copies.try_insert(var)?;
		if proof.direct == Some(var) {
			proof.direct_slot = Some(out);
		}
		Ok(true)
	}

	#[inline(never)]
	fn bind_byte_clone(
		&mut self,
		bindings: Option<&mut ByteBindings>,
		id: hir::ExprId,
		var: hir::Variable,
		out: u32,
	) -> Result<bool> {
		let Some(proof) = bindings else {
			return Ok(false);
		};
		let Some(source) = self.byte_clone_source(proof, id) else {
			return Ok(false);
		};
		if !proof.eligible.contains(&var) {
			return Err(Error::new(ErrorKind::InvalidCode, "byte copy destination"));
		}
		self.emit_local_clone(id, source, Some((var, out)))?;
		if proof.direct == Some(var) {
			proof.direct_slot = Some(out);
		}
		Ok(true)
	}

	pub(super) fn bind_local_bytes(
		&mut self,
		block: &hir::Block<'_>,
		bindings: &mut Option<Box<ByteBindings>>,
		id: hir::ExprId,
		var: hir::Variable,
		out: u32,
	) -> Result<bool> {
		let expr = *self.exprs.get(id);
		let (source, refusal) = match expr.kind {
			// Ordinary copies must miss before any proof allocation.
			E::Variable(source) if self.byte_copies.contains(&source) => {
				return self.bind_byte_share(block, bindings, id, var, out);
			}
			E::Lit(hir::Lit::ByteStr(_)) => (None, Refusal::ByteStr),
			E::Call(_) => match self.conversion_source(id) {
				Some(source) => (Some(source), Refusal::Method),
				None => return self.bind_byte_clone(bindings.as_deref_mut(), id, var, out),
			},
			_ => return Ok(false),
		};
		if !self.file_locals || !self.context.has_default_modules() {
			return Err(self.refused(expr.span, refusal));
		}
		let proof = match bindings {
			Some(set) => set,
			None => bindings.insert(self.byte_bindings(block)?),
		};
		if !proof.eligible.contains(&var) {
			return Err(self.refused(expr.span, refusal));
		}
		self.note_byte_origin(id);
		if proof.return_origin == Some(var) {
			// A failed seal must point back through all copies to this initializer.
			let at = self.refused(expr.span, refusal);
			self.transaction.byte_return = Some(at);
			proof.direct_refusal = Some(at);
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
		self.byte_copies.try_insert(var)?;
		if proof.direct == Some(var) {
			proof.direct_slot = Some(out);
		}
		Ok(true)
	}

	// Both implicit and explicit returns still have the operand ID here.
	// The ordinary literal arm sees only a copy of the expression.
	#[inline(never)]
	pub(super) fn return_operand(&mut self, id: hir::ExprId) -> Result<u32> {
		let Some(tail) = self.byte_tail else {
			return self.operand(id);
		};
		let literal = self.exprs.get(tail);
		let E::Lit(hir::Lit::ByteStr(bytes)) = literal.kind else {
			return self.operand(id);
		};
		let mut inner = id;
		while let E::Group(next) = self.exprs.get(inner).kind {
			inner = next;
		}
		if inner != tail {
			return self.operand(id);
		}
		let refusal = self.refused(literal.span, Refusal::ByteStr);
		if !self.file_locals
			|| !self.context.has_default_modules()
			|| self.transaction.byte_return.is_some()
		{
			return Err(refusal);
		}

		// Mirror expr and expr_into: groups reuse the result slot, but
		// each consumes one level of the ordinary lowering depth budget.
		let depth = self.depth;
		let mut expr = self.enter(id)?;
		let out = self.slot()?;
		while let E::Group(next) = expr.kind {
			expr = self.enter(next)?;
		}
		self.emit_bytes_binding(bytes, out, expr.span)?;
		self.depth = depth;
		self.pop_to(out + 1, expr.span)?;
		self.transaction.byte_return = Some(refusal);
		Ok(out)
	}

	// The expression passed to inner is a copy. Require the arena ID
	// before granting the literal its one permitted consumer.
	#[inline(never)]
	pub(super) fn tree_literal(&mut self, id: hir::ExprId, out: u32) -> Result<()> {
		let expr = self.exprs.get(id);
		let span = expr.span;
		let E::Lit(hir::Lit::ByteStr(bytes)) = expr.kind else {
			return Err(self.refused(span, Refusal::ByteStr));
		};
		let at = self.refused(span, Refusal::ByteStr);
		if !self.file_locals
			|| !self.context.has_default_modules()
			|| !self.byte_tail.is_some_and(|tail| {
				super::super::frontend::byte_returns::tree_leaf(self.exprs, tail, id.index())
			}) {
			return Err(at);
		}
		self.emit_bytes_binding(bytes, out, span)?;
		self.transaction.byte_return.get_or_insert(at);
		Ok(())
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

	// Reject ordinary receivers before allocating the index proof's work stack.
	fn immediate_literal<'hir>(
		exprs: &hir::Exprs<'hir>,
		mut target: hir::ExprId,
	) -> Option<&'hir [u8]> {
		loop {
			match exprs.get(target).kind {
				E::Group(next) => target = next,
				E::Lit(hir::Lit::ByteStr(bytes)) => return Some(bytes),
				_ => return None,
			}
		}
	}

	fn immediate_bytes(&mut self, target: hir::ExprId, bytes: &[u8]) -> Result<u32> {
		let depth = self.depth;
		let mut expr = self.enter(target)?;
		let slot = self.slot()?;
		while let E::Group(next) = expr.kind {
			expr = self.enter(next)?;
		}
		self.emit_bytes_binding(bytes, slot, expr.span)?;
		self.depth = depth;
		Ok(slot)
	}

	#[inline(never)]
	pub(super) fn assign_byte(
		&mut self,
		index: &hir::ExprIndex,
		rhs: hir::ExprId,
		span: Span,
	) -> Result<bool> {
		use super::super::code::{MATCH_LITERAL_BYTES, SET_TAG};
		// Ordinary assignments must miss before either allocating operand proof.
		let Some(slot) = self.local_bytes_slot(index.target, span)? else {
			return Ok(false);
		};
		if !self.byte_index_key(index.index)? || !self.byte_index_key(rhs)? {
			return Err(self.byte_clone_refusal(index.target)?);
		}
		let mark = self.next;
		// Finish both evaluations before either conversion, even for a negative key.
		let key = self.operand(index.index)?;
		let value = self.operand(rhs)?;
		let out = self.slot()?;
		let (args_start, _) = self.function.arguments(&[slot, key, value, SET_TAG])?;
		self.emit(
			Op::Call {
				out,
				function: MATCH_LITERAL_BYTES,
				args_start,
				args_len: 3,
			},
			span,
		)?;
		self.pop_to(mark, span)?;
		Ok(true)
	}

	#[inline(never)]
	fn clear_local_bytes(&mut self, target: hir::ExprId, out: u32, span: Span) -> Result<bool> {
		use super::super::code::{CLEAR_TAG, MATCH_LITERAL_BYTES};
		let Some(slot) = self.local_bytes_slot(target, span)? else {
			return Ok(false);
		};
		let (args_start, _) = self.function.arguments(&[slot, CLEAR_TAG])?;
		self.emit(
			Op::Call {
				out,
				function: MATCH_LITERAL_BYTES,
				args_start,
				args_len: 1,
			},
			span,
		)?;
		Ok(true)
	}

	#[inline(never)]
	pub(super) fn byte_index(
		&mut self,
		target: hir::ExprId,
		key: hir::ExprId,
		out: u32,
		span: Span,
	) -> Result<bool> {
		use super::super::code::{INDEX_TAG, MATCH_LITERAL_BYTES};
		let mark = self.next;
		let slot = if let Some(slot) = self.local_bytes_slot(target, span)? {
			if !self.byte_index_key(key)? {
				return Err(self.byte_clone_refusal(target)?);
			}
			slot
		} else {
			if !self.file_locals || !self.context.has_default_modules() {
				return Ok(false);
			}
			let Some(bytes) = Self::immediate_literal(self.exprs, target) else {
				return Ok(false);
			};
			if !self.byte_index_key(key)? {
				return Ok(false);
			}
			self.immediate_bytes(target, bytes)?
		};
		let index = self.operand(key)?;
		let (args_start, _) = self.function.arguments(&[slot, index, INDEX_TAG])?;
		self.emit(
			Op::Call {
				out,
				function: MATCH_LITERAL_BYTES,
				args_start,
				args_len: 2,
			},
			span,
		)?;
		self.pop_to(mark, span)?;
		Ok(true)
	}

	// Keep the recursive associated-call frame small. Only a proven local may
	// supply a clone, and only a non-escaping query may borrow an immediate literal.
	#[inline(never)]
	pub(super) fn byte_query_or_clone(
		&mut self,
		target: hir::ExprId,
		hash: Hash,
		out: u32,
		span: Span,
	) -> Result<bool> {
		use super::super::code::{
			CLONE_LOCAL_BYTES, FIRST_BYTE_TAG, LAST_BYTE_TAG, LOCAL_BYTES_CAPACITY,
			LOCAL_BYTES_LEN, MATCH_LITERAL_BYTES,
		};

		if hash == Hash::ident("clear") {
			return self.clear_local_bytes(target, out, span);
		}
		let mut end = None;
		let function = if hash == Hash::ident("len") {
			LOCAL_BYTES_LEN
		} else if hash == Hash::ident("capacity") {
			LOCAL_BYTES_CAPACITY
		} else if hash == Hash::ident("first") {
			end = Some(FIRST_BYTE_TAG);
			MATCH_LITERAL_BYTES
		} else if hash == Hash::ident("last") {
			end = Some(LAST_BYTE_TAG);
			MATCH_LITERAL_BYTES
		} else if hash == Hash::ident("is_empty") {
			MATCH_LITERAL_BYTES
		} else if hash == Hash::ident("clone") {
			CLONE_LOCAL_BYTES
		} else {
			return Ok(false);
		};

		let mark = self.next;
		let slot = if let Some(slot) = self.local_bytes_slot(target, span)? {
			if function == CLONE_LOCAL_BYTES && self.transaction.byte_return.is_none() {
				self.transaction.byte_return = Some(self.byte_clone_refusal(target)?);
			}
			slot
		} else {
			if function == CLONE_LOCAL_BYTES
				|| !self.file_locals
				|| !self.context.has_default_modules()
			{
				return Ok(false);
			}
			let Some(bytes) = Self::immediate_literal(self.exprs, target) else {
				return Ok(false);
			};
			self.immediate_bytes(target, bytes)?
		};

		let (args_start, args_len) = if let Some(tag) = end {
			// The tag follows the sole slot, just like a packed pattern length.
			let (start, _) = self.function.arguments(&[slot, tag])?;
			(start, 1)
		} else {
			let args = self.function.arguments(&[slot])?;
			if function == MATCH_LITERAL_BYTES {
				// The empty pattern follows the slot and needs no second leaf.
				self.function.pack_literal_bytes(b"")?;
			}
			args
		};
		self.emit(
			Op::Call {
				out,
				function,
				args_start,
				args_len,
			},
			span,
		)?;
		self.pop_to(mark, span)?;
		Ok(true)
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
			E::Variable(_) => {
				let slot = self
					.local_bytes_slot(id, expr.span)?
					.filter(|_| byte_match_arms(self.exprs, m));
				if slot.is_none()
					&& self.byte_tail.is_some_and(
						|tail| matches!(self.exprs.get(tail).kind, E::Match(site) if core::ptr::eq(site, m)),
					) {
					if let Some(at) = self.transaction.byte_return {
						return Err(at);
					}
				}
				Ok(slot)
			}
			_ => Ok(None),
		}
	}

	#[inline(never)]
	fn invalid_tree_return(&self, id: hir::ExprId, bindings: &Option<Box<ByteBindings>>) -> bool {
		super::super::frontend::byte_returns::container(self.exprs.get(id).kind)
			&& bindings
				.as_ref()
				.is_some_and(|proof| proof.return_origin.is_some())
			&& self.transaction.byte_return.is_none()
	}

	// Keep the recursive block lowering frame small. An ordinary variable
	// tail has no byte evidence, even when it shadows a byte local.
	#[inline(never)]
	pub(super) fn invalid_direct_return(&self, bindings: &Option<Box<ByteBindings>>) -> bool {
		let Some(id) = self.byte_tail else {
			return false;
		};
		let expr = self.exprs.get(id);
		let E::Variable(var) = expr.kind else {
			return self.invalid_tree_return(id, bindings);
		};
		let marker = self.transaction.byte_return;
		let Some(proof) = bindings else {
			return marker.is_some();
		};
		if marker.is_none() && proof.direct_refusal.is_none() && proof.direct_slot.is_none() {
			return false;
		}
		#[cfg(test)]
		let marker = marker
			.filter(|_| !super::super::frontend::byte_returns::INVALIDATE_DIRECT.replace(false));
		marker.is_none()
			|| marker != proof.direct_refusal
			|| proof.direct != Some(var)
			|| !proof.eligible.contains(&var)
			|| proof.direct_slot.is_none()
			|| self.local_bytes_slot(id, expr.span).ok() != Some(proof.direct_slot)
	}

	pub(super) fn direct_refusal(&self, proof: &Option<Box<ByteBindings>>) -> Result<()> {
		Err(proof
			.as_ref()
			.and_then(|p| p.direct_refusal)
			.or(self.transaction.byte_return)
			.unwrap_or_else(|| Error::new(ErrorKind::InvalidCode, "byte return origin")))
	}

	fn local_bytes_binding(&self, target: hir::ExprId) -> Option<hir::Variable> {
		let var = receiver(self.exprs, target)?;
		self.is_local_bytes(var).then_some(var)
	}

	fn is_local_bytes(&self, var: hir::Variable) -> bool {
		self.byte_copies.contains(&var)
			|| self
				.text_bindings
				.iter()
				.rev()
				.find(|(v, _)| *v == var)
				.is_some_and(|&(_, init)| {
					matches!(self.exprs.get(init).kind, E::Lit(hir::Lit::ByteStr(_)))
						|| self.conversion_source(init).is_some()
				})
	}

	/// Retain the original initializer's diagnostic until all callers are sealed.
	pub(super) fn byte_clone_refusal(&self, target: hir::ExprId) -> Result<Error> {
		let mut var = self
			.local_bytes_binding(target)
			.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "clone receiver"))?;
		// Each initializer refers only to earlier bindings. Preserve the
		// exact original refusal even when a forwarding seal later fails.
		loop {
			let init = self
				.text_init(var)
				.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "clone initializer"))?;
			let expr = self.exprs.get(init);
			if let E::Variable(source) = expr.kind {
				var = source;
			} else if let Some(source) =
				clone_target(self.exprs, init).and_then(|id| receiver(self.exprs, id))
			{
				var = source;
			} else {
				let class = if matches!(expr.kind, E::Lit(hir::Lit::ByteStr(_))) {
					Refusal::ByteStr
				} else {
					Refusal::Method
				};
				return Ok(self.refused(expr.span, class));
			}
		}
	}

	pub(super) fn local_bytes_slot(&self, target: hir::ExprId, span: Span) -> Result<Option<u32>> {
		self.local_bytes_binding(target)
			.map(|var| self.variable(var, span))
			.transpose()
	}
}

use super::super::frontend::byte_returns::{Access, Emission, Receiver};

impl Lower<'_, '_> {
	#[inline(never)]
	fn note_byte_origin(&mut self, id: hir::ExprId) {
		if let Some(calls) = self.transaction.byte_calls.as_deref_mut() {
			calls.origin(self.body_hash, id, self.proofs.sites.len());
		}
	}
	#[inline(never)]
	pub(super) fn record_byte_parameter(&mut self) {
		if let Some(calls) = self.transaction.byte_calls.as_deref_mut() {
			calls.bind(self.body_hash, &self.variables);
		}
	}

	#[inline(never)]
	pub(super) fn emit_length_site(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		out: u32,
		span: Span,
	) -> Result<()> {
		let value = self.operand(target)?;
		let op = Op::Len { out, value };
		let pc = self.emit(op, span)?;
		if let Some(site) = self.length_site.as_deref_mut() {
			site.record(self.exprs, call, target, pc, out, value);
		}
		if let Some(calls) = self.transaction.byte_calls.as_deref_mut() {
			calls.record(
				self.body_hash,
				self.exprs,
				Receiver::Method(call),
				Access::Length,
				pc,
				op,
			);
		}
		Ok(())
	}

	#[inline(never)]
	pub(super) fn emit_get_site(
		&mut self,
		index: &hir::ExprIndex,
		out: u32,
		span: Span,
	) -> Result<()> {
		let value = self.assignment_operand(index.target, span)?;
		let key = self.operand(index.index)?;
		let op = Op::Get {
			out,
			value,
			index: key,
		};
		let pc = self.emit(op, span)?;
		if let Some(calls) = self.transaction.byte_calls.as_deref_mut() {
			calls.record(
				self.body_hash,
				self.exprs,
				Receiver::Index(index),
				Access::Read,
				pc,
				op,
			);
		}
		Ok(())
	}

	#[inline(never)]
	pub(super) fn emit_push_site(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		span: Span,
	) -> Result<()> {
		let slots = self.operands(&[target, call.args[0]])?;
		let op = Op::Push {
			value: slots[0],
			new: slots[1],
		};
		let pc = self.emit(op, span)?;
		if let Some(calls) = self.transaction.byte_calls.as_deref_mut() {
			calls.record(
				self.body_hash,
				self.exprs,
				Receiver::Method(call),
				Access::Push,
				pc,
				op,
			);
		}
		Ok(())
	}

	#[inline(never)]
	pub(super) fn emit_script_site(
		&mut self,
		call: &hir::ExprCall<'_>,
		hash: Hash,
		out: u32,
		span: Span,
	) -> Result<()> {
		let at = self.location(span);
		let function = (self.resolve)(Resolve::Script(hash), at).map_err(|e| e.at(at))?;
		if self.transaction.byte_calls.is_some()
			&& self.emit_byte_edge(call, function, out, span)?
		{
			return Ok(());
		}
		let args = self.operands(call.args)?;
		let (args_start, args_len) = self.function.arguments(&args)?;
		let call = self.transaction.script_call(function, args_len, at)?;
		self.emit(call.op(out, args_start), span)?;
		Ok(())
	}
	#[inline(never)]
	fn emit_byte_edge(
		&mut self,
		call: &hir::ExprCall<'_>,
		function: u32,
		out: u32,
		span: Span,
	) -> Result<bool> {
		let at = self.location(span);
		if let Some((arg, var, root)) = self
			.transaction
			.byte_calls
			.as_deref()
			.and_then(|c| c.actual(self.body_hash, self.exprs, call))
		{
			let (slot, binding) = if let Some(var) = var {
				if root && !self.byte_copies.contains(&var) {
					return Err(self.refused(span, Refusal::ByteStr));
				}
				(self.variable(var, self.exprs.get(arg).span)?, None)
			} else {
				let depth = self.depth;
				let expr = self.enter(arg)?;
				let E::Lit(hir::Lit::ByteStr(bytes)) = expr.kind else {
					return Err(self.refused(span, Refusal::ByteStr));
				};
				let slot = self.slot()?;
				let packed = self.function.pack_literal_bytes(bytes)?;
				// The placeholder owns nothing, but its replacement owns the
				// literal. Schedule the same release even on a discarded call.
				let pc = self.emit(
					Op::Literal {
						out: slot,
						value: Value::Unit,
					},
					expr.span,
				)?;
				self.raise(slot);
				self.depth = depth;
				self.pop_to(slot + 1, expr.span)?;
				if let Some(calls) = self.transaction.byte_calls.as_deref_mut() {
					calls.origin(self.body_hash, arg, self.proofs.sites.len());
				}
				(slot, Some((pc, packed)))
			};
			let (args_start, len) = self.function.arguments(&[slot])?;
			let script = self.transaction.script_call(function, len, at)?;
			let pc = self.emit(script.op(out, args_start), span)?;
			if let Some(calls) = self.transaction.byte_calls.as_deref_mut() {
				calls.emitted(
					self.body_hash,
					Emission {
						pc,
						function,
						out,
						args_start,
						slot,
						binding,
					},
				);
			}
			return Ok(true);
		}
		Ok(false)
	}
}
