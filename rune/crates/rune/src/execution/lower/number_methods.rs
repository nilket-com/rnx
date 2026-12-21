//! C17c numeric methods, `char::from_i64` and std numeric constants: one
//! certified cold call per site, or a literal.
use super::*;
use crate::function::number::{self as number, Method, Pair, Receiver};

/// Proof recursion depth, as for the other origin proofs.
const DEPTH: usize = 128;

impl Lower<'_, '_> {
	/// Keep an already proven numeric receiver on its direct native path.
	pub(super) fn proven_number_method(
		&self,
		target: hir::ExprId,
		hash: Hash,
		arguments: usize,
	) -> bool {
		let Some(method) = Method::from_hash(hash) else {
			return false;
		};
		method.instance()
			&& arguments + 1 == method.arity() as usize
			&& self
				.number_receiver(target, 0, &mut Vec::new())
				.and_then(|receiver| Pair::new(method, receiver))
				.is_some()
	}

	/// The std numeric constant `hash`, if the context still holds the runtime value.
	pub(super) fn number_constant(&self, hash: Hash) -> Option<Value> {
		let expected = match number::constant(hash)? {
			number::Constant::I64(v) => Value::I64(v),
			number::Constant::U64(v) => Value::U64(v),
			number::Constant::F64(bits) => Value::F64(f64::from_bits(bits)),
		};
		let actual =
			match super::super::constants::read(self.context.get_const_value(hash)?).ok()? {
				super::super::constants::Scalar::Primitive(value) => value,
				super::super::constants::Scalar::Text(_) => return None,
			};
		let same = match (expected, actual) {
			(Value::F64(a), Value::F64(b)) => a.to_bits() == b.to_bits(),
			(a, b) => a == b,
		};
		same.then_some(expected)
	}

	/// A direct read can borrow its receiver across the key only when
	/// evaluating the key cannot run arbitrary code or mutate a binding.
	pub(super) fn byte_index_key(&self, key: hir::ExprId) -> Result<bool> {
		use hir::ExprKind as E;
		let mut pending = Vec::new();
		pending.try_push(key)?;
		while let Some(id) = pending.pop() {
			match self.exprs.get(id).kind {
				E::Lit(hir::Lit::Signed(_) | hir::Lit::Unsigned(_)) | E::Variable(_) => {}
				E::Group(inner) => pending.try_push(inner)?,
				E::Unary(u) if matches!(u.op, crate::ast::UnOp::Neg(_)) => {
					pending.try_push(u.expr)?
				}
				E::Binary(b) if arithmetic(b.op) => {
					pending.try_push(b.lhs)?;
					pending.try_push(b.rhs)?;
				}
				_ => return Ok(false),
			}
		}
		Ok(matches!(
			self.number_receiver(key, 1, &mut Vec::new()),
			Some(Receiver::I64 | Receiver::U64)
		))
	}

	/// The receiver type every evaluation of `id` has when it completes. Locals
	/// count when their initializer and every write have that type; a local
	/// being proven is assumed to have it (each write then preserves it).
	fn number_receiver(
		&self,
		id: hir::ExprId,
		depth: usize,
		assumed: &mut Vec<(hir::Variable, Receiver)>,
	) -> Option<Receiver> {
		if depth >= DEPTH {
			return None;
		}
		use hir::ExprKind as E;
		let scalar = |value| match value {
			Value::I64(_) => Some(Receiver::I64),
			Value::U64(_) => Some(Receiver::U64),
			Value::F64(_) => Some(Receiver::F64),
			Value::Char(_) => Some(Receiver::Char),
			_ => None,
		};
		match self.exprs.get(id).kind {
			E::Lit(hir::Lit::Signed(_)) => Some(Receiver::I64),
			E::Lit(hir::Lit::Unsigned(_)) => Some(Receiver::U64),
			E::Lit(hir::Lit::Float(_)) => Some(Receiver::F64),
			E::Lit(hir::Lit::Char(_)) => Some(Receiver::Char),
			E::Group(inner) => self.number_receiver(inner, depth + 1, assumed),
			// A labeled block can produce its value through `break`.
			E::Block(block) if block.label.is_none() => {
				self.number_receiver(block.value?, depth + 1, assumed)
			}
			E::Const(hash) => match self.constants.get_const_value(hash) {
				Some(constant) => match super::super::constants::read(constant).ok()? {
					super::super::constants::Scalar::Primitive(value) => scalar(value),
					super::super::constants::Scalar::Text(_) => None,
				},
				None => scalar(self.number_constant(hash)?),
			},
			E::Unary(unary) if matches!(unary.op, crate::ast::UnOp::Neg(_)) => {
				match self.number_receiver(unary.expr, depth + 1, assumed)? {
					r @ (Receiver::I64 | Receiver::F64) => Some(r),
					_ => None,
				}
			}
			E::Binary(binary) if arithmetic(binary.op) => {
				let lhs = self.number_receiver(binary.lhs, depth + 1, assumed)?;
				let rhs = self.number_receiver(binary.rhs, depth + 1, assumed)?;
				(lhs == rhs && lhs != Receiver::Char).then_some(lhs)
			}
			E::Call(call) => {
				let hir::Call::Associated {
					target,
					hash,
					name_hash,
				} = call.call
				else {
					return None;
				};
				if hash != name_hash {
					return None;
				}
				let receiver = self.number_receiver(target, depth + 1, assumed)?;
				if let Some(m) = Method::from_hash(hash) {
					Pair::new(m, receiver)?;
					return match m {
						Method::Sqrt
						| Method::Floor
						| Method::Ceil
						| Method::Exp
						| Method::Ln
						| Method::Powi => Some(Receiver::F64),
						Method::ToI64 => Some(Receiver::I64),
						Method::Min
						| Method::Max
						| Method::Pow
						| Method::WrappingPow
						| Method::SaturatingPow
						| Method::WrappingAdd
						| Method::WrappingSub
						| Method::WrappingMul
						| Method::WrappingDiv
						| Method::WrappingRem
						| Method::SaturatingAdd
						| Method::SaturatingSub
						| Method::SaturatingMul
						| Method::WrappingAbs
						| Method::SaturatingAbs
						| Method::Signum => Some(receiver),
						_ => None,
					};
				}
				use crate::function::numeric::Method as Old;
				match (Old::from_hash(hash)?, receiver) {
					(Old::Abs, Receiver::I64 | Receiver::F64) => Some(receiver),
					(Old::Round | Old::Powf, Receiver::F64) => Some(receiver),
					_ => None,
				}
			}
			E::Variable(v) => {
				if let Some((_, r)) = assumed.iter().find(|(x, _)| *x == v) {
					return Some(*r);
				}
				let r = self.number_receiver(self.text_init(v)?, depth + 1, assumed)?;
				assumed.try_push((v, r)).ok()?;
				let kept = self.exprs.expressions().all(|e| match e.kind {
					E::Assign(a) if matches!(self.exprs.get(a.lhs).kind, E::Variable(x) if x == v) => {
						self.number_receiver(a.rhs, depth + 1, assumed) == Some(r)
					}
					E::Binary(b)
						if b.op.is_assign()
							&& matches!(self.exprs.get(b.lhs).kind, E::Variable(x) if x == v) =>
					{
						compound_arithmetic(b.op)
							&& r != Receiver::Char
							&& self.number_receiver(b.rhs, depth + 1, assumed) == Some(r)
					}
					_ => true,
				});
				assumed.retain(|(x, _)| *x != v);
				kept.then_some(r)
			}
			_ => None,
		}
	}

	/// A conditional can supply a shared method's receiver directly. Keep
	/// this local to the call site so it cannot prove a local or a chain.
	fn conditional_number_receiver(&self, target: hir::ExprId) -> Option<Receiver> {
		use hir::ExprKind as E;

		// One exclusive limit covers all expressions (including groups) and
		// arm records. An exhausted walk gives the ordinary unproven result.
		let mut steps = 1..64;
		let ungroup = |mut id, steps: &mut core::ops::Range<usize>| loop {
			steps.next()?;
			match self.exprs.get(id).kind {
				E::Group(inner) => id = inner,
				kind => return Some(kind),
			}
		};
		let E::If(conditional) = ungroup(target, &mut steps)? else {
			return None;
		};
		let fallback = conditional.fallback?;
		let tail = |block: &hir::Block<'_>, steps: &mut core::ops::Range<usize>| {
			if block.label.is_some() {
				return None;
			}
			match ungroup(block.value?, steps)? {
				E::Lit(hir::Lit::Signed(_)) => Some(Receiver::I64),
				E::Lit(hir::Lit::Unsigned(_)) => Some(Receiver::U64),
				E::Lit(hir::Lit::Float(_)) => Some(Receiver::F64),
				_ => None,
			}
		};
		let mut common = None;
		for branch in conditional.branches {
			steps.next()?;
			if !matches!(branch.condition, hir::Condition::Expr(..)) {
				return None;
			}
			let receiver = tail(&branch.block, &mut steps)?;
			if common.is_some_and(|prior| prior != receiver) {
				return None;
			}
			common = Some(receiver);
		}
		steps.next()?;
		let receiver = common?;
		(receiver == tail(fallback, &mut steps)?).then_some(receiver)
	}

	/// Peel whole expression groups. Keep the depth for the scalar
	/// proofs so groups cannot reset their recursion limit.
	fn number_ungroup(&self, mut id: hir::ExprId) -> Option<(hir::ExprId, usize)> {
		for depth in 0..DEPTH {
			match self.exprs.get(id).kind {
				hir::ExprKind::Group(inner) => id = inner,
				_ => return Some((id, depth)),
			}
		}
		None
	}

	/// A vector is shared. Its element kind is stable only if every use
	/// of this binding is a direct integer index and every write keeps it.
	fn indexed_number_receiver(&self, target: hir::ExprId) -> Option<Receiver> {
		use hir::ExprKind as E;

		let (id, depth) = self.number_ungroup(target)?;
		let E::Index(index) = self.exprs.get(id).kind else {
			return None;
		};
		let E::Variable(v) = self.exprs.get(index.target).kind else {
			return None;
		};
		let E::Vec(literal) = self.exprs.get(self.text_init(v)?).kind else {
			return None;
		};

		let scalar = |id| self.number_receiver(id, depth + 1, &mut Vec::new());
		let (&first, rest) = literal.items.split_first()?;
		let kind = scalar(first)?;
		if kind == Receiver::Char || !rest.iter().all(|&item| scalar(item) == Some(kind)) {
			return None;
		}

		let direct = |id| matches!(self.exprs.get(id).kind, E::Variable(x) if x == v);
		// Each variable occurrence precedes its parent in the shared store.
		// Only the index that owns that exact target may consume it.
		let mut pending = crate::alloc::HashSet::new();
		for (position, expr) in self.exprs.expressions().enumerate() {
			let (lhs, rhs, allowed) = match expr.kind {
				E::Variable(x) if x == v => {
					pending.try_insert(position).ok()?.then_some(())?;
					continue;
				}
				E::Index(i) if direct(i.target) => {
					if !pending.remove(&i.target.index())
						|| !matches!(scalar(i.index)?, Receiver::I64 | Receiver::U64)
					{
						return None;
					}
					continue;
				}
				E::Call(c) if matches!(c.call, hir::Call::Var { name } if name == v) => {
					return None
				}
				E::CallClosure(c) if c.captures.contains(&v) => return None,
				E::AsyncBlock(b) if b.captures.contains(&v) => return None,
				E::Assign(a) => (a.lhs, a.rhs, true),
				E::Binary(b) if b.op.is_assign() => (b.lhs, b.rhs, compound_arithmetic(b.op)),
				_ => continue,
			};

			// Look through groups to detect a write. Only a bare index
			// is a supported assignment target.
			let (place, groups) = self.number_ungroup(lhs)?;
			if matches!(self.exprs.get(place).kind, E::Index(i) if direct(i.target))
				&& (groups != 0 || !allowed || scalar(rhs) != Some(kind))
			{
				return None;
			}
		}
		pending.is_empty().then_some(kind)
	}

	#[cold]
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn call_number_method(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		method: Method,
		generic: bool,
		out: u32,
		span: Span,
	) -> Result<()> {
		if method == Method::ToString && !self.context.formatting() {
			return Err(self.refused(span, Refusal::Native));
		}
		// A method turbofish names a parameterized stock hash nothing provides.
		if generic {
			return Err(self.refused(span, Refusal::Method));
		}
		if call.args.len() + 1 != method.arity() as usize {
			return Err(self.refused(span, Refusal::Arity));
		}
		let proven = self
			.number_receiver(target, 0, &mut Vec::new())
			.or_else(|| {
				if method.shared_name() && !self.constants.method_script.closed(method.hash()) {
					self.conditional_number_receiver(target)
						.or_else(|| self.indexed_number_receiver(target))
				} else {
					None
				}
			})
			.and_then(|r| Pair::new(method, r));
		let function = match proven {
			Some(pair) => {
				if !self.context.number_pair(pair) {
					return Err(self.refused(span, Refusal::Method));
				}
				pair.id()
			}
			None => {
				let id = method
					.dynamic_id()
					.ok_or_else(|| self.refused(span, Refusal::Method))?;
				self.transaction
					.number_method(self.context, self.constants, self.pool, method)
					.map_err(|e| e.at(self.location(span)))?;
				id
			}
		};
		let mut ids = Vec::try_with_capacity(call.args.len() + 1)?;
		ids.try_push(target)?;
		for id in call.args {
			ids.try_push(*id)?;
		}
		self.number_call(&ids, function, out, span)
	}

	/// A path call such as `f64::sqrt(x)` or `char::from_i64(i)`.
	#[cold]
	#[inline(never)]
	pub(super) fn call_number_path(
		&mut self,
		call: &hir::ExprCall<'_>,
		pair: Pair,
		out: u32,
		span: Span,
	) -> Result<()> {
		if !self.context.number_pair(pair)
			|| (pair.method() == Method::ToString && !self.context.formatting())
		{
			return Err(self.refused(span, Refusal::Native));
		}
		if call.args.len() != pair.method().arity() as usize {
			return self.host_count_error(call, out, span);
		}
		self.number_call(call.args, pair.id(), out, span)
	}

	fn number_call(
		&mut self,
		ids: &[hir::ExprId],
		function: u32,
		out: u32,
		span: Span,
	) -> Result<()> {
		let args = self.operands(ids)?;
		let (args_start, args_len) = self.function.arguments(&args)?;
		self.emit(
			Op::Call {
				out,
				function,
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(())
	}
}

fn arithmetic(op: crate::ast::BinOp) -> bool {
	matches!(
		op,
		crate::ast::BinOp::Add(_)
			| crate::ast::BinOp::Sub(_)
			| crate::ast::BinOp::Mul(_)
			| crate::ast::BinOp::Div(_)
			| crate::ast::BinOp::Rem(_)
	)
}

fn compound_arithmetic(op: crate::ast::BinOp) -> bool {
	matches!(
		op,
		crate::ast::BinOp::AddAssign(_)
			| crate::ast::BinOp::SubAssign(_)
			| crate::ast::BinOp::MulAssign(_)
			| crate::ast::BinOp::DivAssign(_)
			| crate::ast::BinOp::RemAssign(_)
	)
}
