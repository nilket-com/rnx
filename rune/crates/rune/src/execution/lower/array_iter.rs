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

/// `root.iter()`, then an optional zip, then the maps from last to first.
struct Chain {
	id: hir::ExprId,
	root: hir::ExprId,
	maps: Vec<hir::ExprId>,
	right: Option<hir::ExprId>,
}

impl<'hir> Lower<'_, 'hir> {
	pub(super) fn plain(&self, mut id: hir::ExprId) -> hir::Expr<'hir> {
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
		if !self.file_locals
			|| !self.context.has_default_modules()
			|| self.depth + depth >= spine::LEVELS
		{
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
		self.packed_source(root, depth)
	}

	fn packed_source(&self, root: hir::ExprId, depth: usize) -> bool {
		match self.plain(root).kind {
			E::Variable(v) => self.array_bindings.iter().any(|(var, _)| *var == v),
			E::Call(c) => match c.call {
				hir::Call::Meta { hash } => packed_array::constructor(hash).is_some_and(|op| {
					c.args.len()
						== if op == super::super::code::FILLED_ARRAY {
							2
						} else {
							1
						}
				}),
				_ => self.iter_root(c, true, depth + 1),
			},
			_ => false,
		}
	}

	fn packed_chain(&self, call: &hir::ExprCall<'_>, collect: bool) -> Option<Chain> {
		let mut id = method(call, if collect { "collect" } else { "sum" }, 0)?;
		let mut maps = Vec::new();
		while let Some((next, c)) = self.adapter(id, "map", 1) {
			maps.try_push(c.args[0]).ok()?;
			id = next
		}
		let right = self.adapter(id, "zip", 1).map(|(next, c)| {
			id = next;
			c.args[0]
		});
		let (root, _) = self.adapter(id, "iter", 0)?;
		Some(Chain {
			id,
			root,
			maps,
			right,
		})
	}

	/// Plan the stages of a chain, or give `None` where they or the right
	/// input need the ordinary calls. Nothing has been emitted at this point.
	fn plan_chain(
		&self,
		chain: &Chain,
		collect: bool,
		span: Span,
		pending: &mut Vec<(hir::Variable, Span, bool, bool)>,
	) -> Result<Option<Site>> {
		if let Some(right) = chain.right {
			let value = self.adapter(right, "iter", 0).map_or(right, |p| p.0);
			if chain.maps.is_empty() || !self.packed_source(value, 0) || !self.fused(value)? {
				return Ok(None);
			}
		}
		match self.plan_stages(&chain.maps, collect, chain.right.is_some(), span, pending) {
			Ok(site) => Ok(Some(site)),
			Err(e) if e.refusal == Some(Refusal::CallClosure) => Ok(None),
			Err(e) => Err(e),
		}
	}

	/// Whether every collected chain inside a proven source can be fused.
	fn fused(&self, source: hir::ExprId) -> Result<bool> {
		let expr = self.plain(source);
		let E::Call(call) = expr.kind else {
			return Ok(true);
		};
		let Some(chain) = self.packed_chain(call, true) else {
			return Ok(true);
		};
		Ok(self
			.plan_chain(&chain, true, expr.span, &mut Vec::new())?
			.is_some()
			&& self.fused(chain.root)?)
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
		let chain = self.packed_chain(call, collect).ok_or_else(bad)?;
		let mut pending = Vec::new();
		let Some(mut site) = self.plan_chain(&chain, collect, span, &mut pending)? else {
			return Ok(false);
		};
		let Chain {
			id, root, right, ..
		} = chain;
		let mark = self.next;
		let Some(left) = self.array_operand(root)? else {
			return Ok(false);
		};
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
		for (v, at, take, first) in pending {
			let src = self.variable(v, at)?;
			let slot = self.slot()?;
			if take {
				self.emit_array_call(super::super::code::CAPTURE_TAKE, &[src], slot, at)?;
				self.moved.try_push((v, at))?;
			} else {
				self.emit(
					Op::Copy {
						out: slot,
						value: src,
					},
					at,
				)?;
			}
			if first {
				args.try_push(slot)?;
			}
		}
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
	// Validate every stage before emitting any operand, capture or move.
	// Other closures use the ordinary consuming iterator methods.
	fn plan_stages(
		&self,
		maps: &[hir::ExprId],
		collect: bool,
		zip: bool,
		span: Span,
		pending: &mut Vec<(hir::Variable, Span, bool, bool)>,
	) -> Result<Site> {
		let bad = || Error::refused(Refusal::CallClosure);
		let mut site = Site {
			start: 0,
			pc: 0,
			collect,
			zip,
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
				if !self.iter_capture_allowed(v, span) {
					return Err(bad());
				}
				pending.try_push((v, e.span, take, !captures.contains(&v)))?;
				if !captures.contains(&v) {
					if captures.len() == 8 {
						return Err(bad());
					}
					captures.try_push(v)?;
				}
			}
			let result = self.stage_expr(&mut site, closure.body, params, input, &captures, 0)?;
			input = site.nodes.len() as u8;
			site.nodes
				.try_push((Node::Stage(result), self.location(span)))?;
		}
		site.captures = captures.len();
		Ok(site)
	}

	fn iter_capture_allowed(&self, v: hir::Variable, span: Span) -> bool {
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
		!self.exprs.expressions().any(|expr| {
			if expr.span.start < start {
				return false;
			}
			let lhs = match expr.kind {
				E::Assign(a) => a.lhs,
				E::Binary(b) if b.op.is_assign() => b.lhs,
				_ => return false,
			};
			matches!(self.plain(lhs).kind,E::Variable(w) if w==v)
		})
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
		if !self.file_locals || !self.context.has_default_modules() || self.depth >= spine::LEVELS {
			return Ok(false);
		}
		if !self.packed_source(root, 0) {
			return Ok(false);
		}
		let e = self.plain(call.args[0]);
		let (hash, take) = match e.kind {
			E::Fn(h) => (h, false),
			E::CallClosure(c) => (c.hash, c.do_move),
			_ => return Ok(false),
		};
		let Some((_, cl)) = self.closures.iter().find(|(h, _)| *h == hash) else {
			return Ok(false);
		};
		let [hir::FnArg::Pat(p)] = cl.args else {
			return Ok(false);
		};
		let Some(param) = binding(&p.pat) else {
			return Ok(false);
		};
		let body = self.plain(cl.body);
		let E::Binary(expr) = body.kind else {
			return Ok(false);
		};
		if expr.op.is_assign() {
			return Ok(false);
		}
		let Some(op) = binary_op(expr.op).filter(|o| {
			matches!(
				o,
				Binary::Lt | Binary::Le | Binary::Gt | Binary::Ge | Binary::Eq | Binary::Ne
			)
		}) else {
			return Ok(false);
		};
		let (a, b) = (self.plain(expr.lhs), self.plain(expr.rhs));
		let (other, l, r) = match (a.kind, b.kind) {
			(E::Variable(v), _) if v == param => (b, 0, 1),
			(_, E::Variable(v)) if v == param => (a, 1, 0),
			_ => return Ok(false),
		};
		let mut capture = None;
		let threshold = match other.kind {
			E::Lit(hir::Lit::Float(x)) if cl.captures.is_empty() => Node::Constant(x),
			E::Unary(u) if matches!(u.op, UnOp::Neg(..)) && cl.captures.is_empty() => {
				let E::Lit(hir::Lit::Float(x)) = self.plain(u.expr).kind else {
					return Ok(false);
				};
				Node::Constant(-x)
			}
			E::Variable(v) if v != param && cl.captures == [v] => {
				if !self.iter_capture_allowed(v, span) {
					return Ok(false);
				}
				capture = Some((v, e.span, take));
				Node::Capture(0)
			}
			_ => return Ok(false),
		};
		let mark = self.next;
		let Some(left) = self.array_operand(root)? else {
			return Ok(false);
		};
		let guard = self.slot()?;
		self.emit_array_call(ITER_KIND, &[left], guard, self.plain(id).span)?;
		let mut args = Vec::new();
		args.try_push(left)?;
		if let Some((v, at, take)) = capture {
			let src = self.variable(v, at)?;
			let slot = self.slot()?;
			if take {
				self.emit_array_call(super::super::code::CAPTURE_TAKE, &[src], slot, at)?;
				self.moved.try_push((v, at))?;
			} else {
				self.emit(
					Op::Copy {
						out: slot,
						value: src,
					},
					at,
				)?;
			}
			args.try_push(slot)?;
		}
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
