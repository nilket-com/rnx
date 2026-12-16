use super::super::array_iter::{Node, Site};
use super::super::code::{ITER_FIRST, ITER_KIND, ITER_ZIP};
use super::*;
use crate::runtime::TypeHash;
use hir::ExprKind as E;

fn method(call: &hir::ExprCall<'_>, name: &str, n: usize) -> Option<hir::ExprId> {
	let hir::Call::Associated {
		target,
		hash,
		name_hash,
		..
	} = call.call
	else {
		return None;
	};
	(hash == Hash::ident(name) && name_hash == hash && call.args.len() == n).then_some(target)
}

fn binding(p: &hir::Pat<'_>) -> Option<hir::Variable> {
	let hir::PatKind::Path(hir::PatPathKind::Ident { variable, .. }) = p.kind else {
		return None;
	};
	Some(*variable)
}

impl<'hir> Lower<'_, 'hir> {
	fn plain(&self, mut id: hir::ExprId) -> hir::Expr<'hir> {
		loop {
			let e = *self.exprs.get(id);
			if let E::Group(inner) = e.kind {
				id = inner
			} else {
				return e;
			}
		}
	}
	fn adapter(
		&self,
		id: hir::ExprId,
		name: &str,
		n: usize,
	) -> Option<(hir::ExprId, &'hir hir::ExprCall<'hir>)> {
		let E::Call(c) = self.plain(id).kind else {
			return None;
		};
		Some((method(c, name, n)?, c))
	}
	pub(super) fn iter_root(&self, call: &hir::ExprCall<'_>, collect: bool, depth: usize) -> bool {
		if !self.file_locals || !self.context.has_default_modules() || self.depth + depth >= 128 {
			return false;
		}
		let Some(mut id) = method(call, if collect { "collect" } else { "sum" }, 0) else {
			return false;
		};
		for _ in 0..4 {
			if let Some((next, _)) = self.adapter(id, "map", 1) {
				id = next
			} else {
				break;
			}
		}
		if let Some((next, _)) = self.adapter(id, "zip", 1) {
			id = next
		}
		let Some((root, _)) = self.adapter(id, "iter", 0) else {
			return false;
		};
		match self.plain(root).kind {
			E::Variable(v) => self.array_bindings.iter().any(|(var, _)| *var == v),
			E::Call(c) => match c.call {
				hir::Call::Meta { hash } => packed_array::constructor(hash).is_some(),
				_ => self.iter_root(c, true, depth + 1),
			},
			_ => false,
		}
	}
	#[inline(never)]
	pub(super) fn iter_call(
		&mut self,
		call: &hir::ExprCall<'_>,
		out: u32,
		span: Span,
		collect: bool,
	) -> Result<bool> {
		if !self.iter_root(call, collect, 0) {
			return Ok(false);
		}
		let bad = || Error::refused(Refusal::CallClosure);
		let mut id = method(call, if collect { "collect" } else { "sum" }, 0).ok_or_else(bad)?;
		let mut maps = Vec::new();
		while let Some((next, c)) = self.adapter(id, "map", 1) {
			maps.try_push(c.args[0])?;
			id = next
		}
		let right = self.adapter(id, "zip", 1).map(|(next, c)| {
			id = next;
			c.args[0]
		});
		if right.is_some() && maps.is_empty() {
			return Err(self.refused(span, Refusal::CallClosure));
		}
		let (root, _) = self.adapter(id, "iter", 0).ok_or_else(bad)?;
		let mark = self.next;
		let left = self.array_operand(root)?.ok_or_else(bad)?;
		let guard = self.slot()?;
		self.emit_array_call(ITER_KIND, &[left], guard, self.plain(id).span)?;
		let mut args = Vec::new();
		args.try_push(left)?;
		if let Some(r) = right {
			let iter = self.adapter(r, "iter", 0);
			let rhs = self
				.array_operand(iter.map_or(r, |x| x.0))?
				.ok_or_else(bad)?;
			if iter.is_some() {
				self.emit_array_call(ITER_KIND, &[rhs], guard, self.plain(r).span)?
			}
			self.emit_array_call(ITER_ZIP, &[left, rhs], guard, span)?;
			args.try_push(rhs)?;
		}
		let mut site = Site {
			start: 0,
			pc: 0,
			collect,
			zip: right.is_some(),
			captures: 0,
			ops: 0,
			nodes: Vec::new(),
		};
		site.nodes.try_push((Node::X, self.location(span)))?;
		if site.zip {
			site.nodes.try_push((Node::Y, self.location(span)))?
		}
		let mut captures = Vec::new();
		let mut input = 0;
		for (stage, &map) in maps.iter().rev().enumerate() {
			let e = self.plain(map);
			let (hash, take) = match e.kind {
				E::Fn(h) => (h, false),
				E::CallClosure(c) => (c.hash, c.do_move),
				_ => return Err(bad()),
			};
			let closure = self
				.closures
				.iter()
				.find(|(h, _)| *h == hash)
				.ok_or_else(bad)?
				.1;
			let [hir::FnArg::Pat(p)] = closure.args else {
				return Err(bad());
			};
			let params = if site.zip && stage == 0 {
				let hir::PatKind::Sequence(seq) = p.pat.kind else {
					return Err(bad());
				};
				if !matches!(seq.kind,hir::PatSequenceKind::Sequence{hash,count:2,is_open:false} if hash==crate::runtime::OwnedTuple::HASH)
				{
					return Err(bad());
				}
				let [a, b] = seq.items else { return Err(bad()) };
				(
					binding(a).ok_or_else(bad)?,
					Some(binding(b).ok_or_else(bad)?),
				)
			} else {
				(binding(&p.pat).ok_or_else(bad)?, None)
			};
			for &v in closure.captures {
				let src = self.variable(v, e.span)?;
				self.check_iter_capture(v, span)?;
				let slot = self.slot()?;
				if take {
					self.emit_array_call(super::super::code::CAPTURE_TAKE, &[src], slot, e.span)?;
					self.moved.try_push((v, e.span))?;
				} else {
					self.emit(
						Op::Copy {
							out: slot,
							value: src,
						},
						e.span,
					)?;
				}
				if !captures.contains(&v) {
					if captures.len() == 8 {
						return Err(bad());
					}
					captures.try_push(v)?;
					args.try_push(slot)?;
				}
			}
			let result = self.stage_expr(&mut site, closure.body, params, input, &captures, 0)?;
			input = site.nodes.len() as u8;
			site.nodes
				.try_push((Node::Stage(result), self.location(e.span)))?;
		}
		site.captures = captures.len();
		let (args_start, args_len) = self.function.arguments(&args)?;
		site.start = args_start;
		site.pc = self.emit(
			Op::Call {
				out,
				function: ITER_FIRST + args_len - 1,
				args_start,
				args_len,
			},
			span,
		)?;
		self.function.charge_instruction(site.pc)?;
		self.function.iter_sites.try_push(site)?;
		self.pop_to(mark, span)?;
		Ok(true)
	}
	fn check_iter_capture(&self, v: hir::Variable, span: Span) -> Result<()> {
		let bad = || Error::refused(Refusal::CallClosure);
		let start = self
			.exprs
			.expressions()
			.filter(|e| {
				matches!(e.kind, E::Loop(_) | E::For(_))
					&& e.span.start <= span.start
					&& e.span.end >= span.end
			})
			.map(|e| e.span.start)
			.min()
			.unwrap_or(span.start);
		if self.exprs.expressions().any(|expr| {
			if expr.span.start < start {
				return false;
			}
			let lhs = match expr.kind {
				E::Assign(a) => a.lhs,
				E::Binary(b) if b.op.is_assign() => b.lhs,
				_ => return false,
			};
			matches!(self.plain(lhs).kind,E::Variable(w) if w==v)
		}) {
			return Err(bad());
		}

		Ok(())
	}

	#[inline(never)]
	pub(super) fn sum_if_call(
		&mut self,
		call: &hir::ExprCall<'_>,
		out: u32,
		span: Span,
	) -> Result<bool> {
		let Some(id) = method(call, "sum_if", 1) else {
			return Ok(false);
		};
		let Some((root, _)) = self.adapter(id, "iter", 0) else {
			return Ok(false);
		};
		if !self.file_locals || !self.context.has_default_modules() || self.depth >= 128 {
			return Ok(false);
		}
		let mark = self.next;
		let Some(left) = self.array_operand(root)? else {
			return Ok(false);
		};
		let bad = || Error::refused(Refusal::CallClosure);
		let guard = self.slot()?;
		self.emit_array_call(ITER_KIND, &[left], guard, self.plain(id).span)?;
		let e = self.plain(call.args[0]);
		let (hash, take) = match e.kind {
			E::Fn(h) => (h, false),
			E::CallClosure(c) => (c.hash, c.do_move),
			_ => return Err(bad()),
		};
		let cl = self
			.closures
			.iter()
			.find(|(h, _)| *h == hash)
			.ok_or_else(bad)?
			.1;
		let [hir::FnArg::Pat(p)] = cl.args else {
			return Err(bad());
		};
		let param = binding(&p.pat).ok_or_else(bad)?;
		let body = self.plain(cl.body);
		let E::Binary(expr) = body.kind else {
			return Err(bad());
		};
		if expr.op.is_assign() {
			return Err(bad());
		}
		let op = binary_op(expr.op)
			.filter(|o| {
				matches!(
					o,
					Binary::Lt | Binary::Le | Binary::Gt | Binary::Ge | Binary::Eq | Binary::Ne
				)
			})
			.ok_or_else(bad)?;
		let (a, b) = (self.plain(expr.lhs), self.plain(expr.rhs));
		let (other, l, r) = match (a.kind, b.kind) {
			(E::Variable(v), _) if v == param => (b, 0, 1),
			(_, E::Variable(v)) if v == param => (a, 1, 0),
			_ => return Err(bad()),
		};
		let mut args = Vec::new();
		args.try_push(left)?;
		let threshold = match other.kind {
			E::Lit(hir::Lit::Float(x)) if cl.captures.is_empty() => Node::Constant(x),
			E::Unary(u) if matches!(u.op, UnOp::Neg(..)) && cl.captures.is_empty() => {
				let E::Lit(hir::Lit::Float(x)) = self.plain(u.expr).kind else {
					return Err(bad());
				};
				Node::Constant(-x)
			}
			E::Variable(v) if v != param && cl.captures == [v] => {
				self.check_iter_capture(v, span)?;
				let src = self.variable(v, e.span)?;
				let slot = self.slot()?;
				if take {
					self.emit_array_call(super::super::code::CAPTURE_TAKE, &[src], slot, e.span)?;
					self.moved.try_push((v, e.span))?;
				} else {
					self.emit(
						Op::Copy {
							out: slot,
							value: src,
						},
						e.span,
					)?;
				}
				args.try_push(slot)?;
				Node::Capture(0)
			}
			_ => return Err(bad()),
		};
		let mut nodes = Vec::new();
		nodes.try_push((Node::X, self.location(span)))?;
		nodes.try_push((threshold, self.location(other.span)))?;
		nodes.try_push((Node::Binary(op, l, r), self.location(body.span)))?;
		let (args_start, args_len) = self.function.arguments(&args)?;
		let pc = self.emit(
			Op::Call {
				out,
				function: ITER_FIRST + args_len - 1,
				args_start,
				args_len,
			},
			span,
		)?;
		self.function.charge_instruction(pc)?;
		self.function.iter_sites.try_push(Site {
			start: args_start,
			pc,
			collect: false,
			zip: false,
			captures: args.len() - 1,
			ops: 1,
			nodes,
		})?;
		self.pop_to(mark, span)?;
		Ok(true)
	}

	fn stage_expr(
		&self,
		site: &mut Site,
		id: hir::ExprId,
		params: (hir::Variable, Option<hir::Variable>),
		input: u8,
		captures: &[hir::Variable],
		depth: usize,
	) -> Result<u8> {
		let e = self.plain(id);
		let bad = || self.refused(e.span, Refusal::CallClosure);
		if depth > 32 {
			return Err(bad());
		}
		let node = match e.kind {
			E::Variable(v) if v == params.0 => return Ok(input),
			E::Variable(v) if Some(v) == params.1 => return Ok(1),
			E::Variable(v) => {
				Node::Capture(captures.iter().position(|&w| w == v).ok_or_else(bad)? as u8)
			}
			E::Lit(hir::Lit::Float(x)) => Node::Constant(x),
			E::Unary(u) if matches!(u.op, UnOp::Neg(..)) => {
				site.ops += 1;
				Node::Neg(self.stage_expr(site, u.expr, params, input, captures, depth + 1)?)
			}
			E::Binary(b) if !b.op.is_assign() => {
				let op = binary_op(b.op)
					.filter(|o| matches!(o, Binary::Add | Binary::Sub | Binary::Mul | Binary::Div))
					.ok_or_else(bad)?;
				site.ops += 1;
				let a = self.stage_expr(site, b.lhs, params, input, captures, depth + 1)?;
				let b = self.stage_expr(site, b.rhs, params, input, captures, depth + 1)?;
				Node::Binary(op, a, b)
			}
			_ => return Err(bad()),
		};
		if site.ops > 32 {
			return Err(bad());
		}
		let index = site.nodes.len() as u8;
		site.nodes.try_push((node, self.location(e.span)))?;
		Ok(index)
	}
}
