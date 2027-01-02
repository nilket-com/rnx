//! Expressions whose first operand nests deeply, such as a sum of a thousand
//! terms or a long chain of method calls.
//!
//! Lowering recurses once for each level, so it has a bound. The first operand
//! runs before everything else in its expression. A long run of first operands
//! can therefore be lowered in pieces from the inside out, where each piece
//! reads the value of the one before it from a slot.
use super::*;

/// Levels in one piece. The rest of the bound is left to the other operands.
const PIECE: usize = 16;
/// The remaining run is measured at each multiple of this level.
pub(super) const MEASURE: usize = 16;
/// The bound on nested levels. Without optimization an operator takes up to
/// 14 KiB of the machine stack and a method call up to 31 KiB.
pub(super) const LEVELS: usize = 128;
/// Levels that a run leaves to the other operands when it stays whole.
const ROOM: usize = 32;

/// The name under which a piece reads the value of the piece before it.
fn before() -> hir::Variable {
	hir::Variable(core::num::NonZeroU32::MAX.into())
}

/// The operand that `kind` evaluates before anything else.
fn first(kind: hir::ExprKind<'_>) -> Option<hir::ExprId> {
	use hir::ExprKind as E;
	Some(match kind {
		E::Binary(b) if !b.op.is_assign() => b.lhs,
		E::Unary(u) => u.expr,
		E::Group(id) | E::Try(id) | E::Await(id) => id,
		E::Index(i) => i.target,
		E::FieldAccess(f) => f.expr,
		E::Call(call) => match call.call {
			hir::Call::Associated { target, .. } => target,
			hir::Call::Expr { expr } => expr,
			hir::Call::Meta { .. } => *call.args.first()?,
			_ => return None,
		},
		E::Tuple(items) | E::Vec(items) => *items.items.first()?,
		_ => return None,
	})
}

impl<'hir> Lower<'_, 'hir> {
	/// Lower the inner pieces of a run that would pass the bound. The value of
	/// the last one is ready for the lowering of `expr`, which reads it once.
	#[cold]
	#[inline(never)]
	pub(super) fn split_spine(&mut self, expr: &hir::Expr<'hir>) -> Result<()> {
		let mut pieces = Vec::new();
		let (mut kind, mut length, mut last) = (expr.kind, 0, 0);
		while let Some(at) = first(kind) {
			let outer = core::mem::replace(&mut kind, self.exprs.get(at).kind);
			// This is a piece itself, and the value of the one before is near.
			if self.ready.is_some_and(|(ready, _)| ready == at) {
				return Ok(());
			}
			// A group takes no level.
			if matches!(outer, hir::ExprKind::Group(_)) {
				continue;
			}
			// An awaited call is lowered together with its await.
			let awaited = matches!(outer, hir::ExprKind::Await(_));
			length += 1;
			// A local is read in place, and not before the other operands.
			let local = self.assignment_local(at).is_some();
			if !awaited && !local && length - last >= PIECE {
				pieces.try_push(at)?;
				last = length;
			}
		}
		if self.depth + length < LEVELS - ROOM {
			return Ok(());
		}
		if !pieces.is_empty() {
			// The value that is ready would be forgotten, and its code run twice.
			self.spine_read(expr.span)?;
		}
		let mut held = None;
		for piece in pieces.into_iter().rev() {
			let slot = self.expr(piece)?;
			let span = self.exprs.get(piece).span;
			self.spine_read(span)?;
			if let Some(held) = held {
				self.emit(Op::Release { value: held }, span)?;
				self.dirty[held as usize] = false;
			}
			held = Some(slot);
			self.ready = Some((piece, slot));
		}
		Ok(())
	}

	/// A lowering that looks through its operands may pass the value that is
	/// ready. The operand would then run twice, so such a program is refused.
	fn spine_read(&self, span: Span) -> Result<()> {
		if self.ready.is_some() {
			return Err(self.refused(span, Refusal::DepthLimit));
		}
		Ok(())
	}

	/// `expr`, or a read of the slot that holds its value already.
	#[cold]
	#[inline(never)]
	pub(super) fn read_ready(&mut self, span: Span, slot: u32) -> hir::Expr<'hir> {
		self.ready = None;
		self.ready_slot = slot;
		hir::Expr {
			span,
			kind: hir::ExprKind::Variable(before()),
		}
	}

	/// The slot of the piece before, for the name that `read_ready` gives.
	#[cold]
	#[inline(never)]
	pub(super) fn ready_variable(&self, variable: hir::Variable) -> Option<u32> {
		(variable == before()).then_some(self.ready_slot)
	}

	/// After the lowering of `id`: the last piece was read.
	#[cold]
	#[inline(never)]
	pub(super) fn spine_done(&mut self, id: hir::ExprId) -> Result<()> {
		self.spine_read(self.exprs.get(id).span)
	}
}
