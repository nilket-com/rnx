//! A file may observe a byte tree, literal, local, clone, clone length or match. Keep the proof
//! on resolved script identities until all bodies and source uses are known.
use super::super::code::{Op, LOCAL_BYTES_LEN};
use super::*;
use crate as rune;
use crate::alloc::Box;
use crate::hir::{self, ExprKind as E};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Producer {
	Clone,
	Match,
	Direct,
	Literal,
	Tree,
}
// A file result may cross only these constructor edges. The arena stores
// children before parents, so a single forward scan can follow a leaf
// back to the root without recursion or allocating a traversal stack.
fn constructor(call: &hir::ExprCall<'_>) -> bool {
	let hir::Call::Meta { hash } = call.call else {
		return false;
	};
	call.args.len() == 1
		&& (hash == Hash::type_hash(crate::item!(::std::option::Option::Some))
			|| hash == Hash::type_hash(crate::item!(::std::result::Result::Ok))
			|| hash == Hash::type_hash(crate::item!(::std::result::Result::Err)))
}

pub(in crate::execution) fn container(kind: E<'_>) -> bool {
	match kind {
		E::Tuple(_) | E::Vec(_) => true,
		E::Object(obj) => matches!(obj.kind, hir::ExprObjectKind::Anonymous),
		E::Call(c) => constructor(c),
		_ => false,
	}
}

pub(in crate::execution) fn tree_leaf(
	exprs: &hir::Exprs<'_>,
	tail: hir::ExprId,
	mut index: usize,
) -> bool {
	if index >= tail.index() || !container(exprs.get(tail).kind) {
		return false;
	}
	for (parent, expr) in exprs
		.expressions()
		.enumerate()
		.take(tail.index() + 1)
		.skip(index + 1)
	{
		let contains = match expr.kind {
			E::Group(child) => child.index() == index,
			E::Tuple(seq) | E::Vec(seq) => seq.items.iter().any(|id| id.index() == index),
			E::Object(obj) if matches!(obj.kind, hir::ExprObjectKind::Anonymous) => {
				obj.assignments.iter().any(|f| f.assign.index() == index)
			}
			E::Call(c) if constructor(c) => c.args[0].index() == index,
			_ => false,
		};
		if contains {
			index = parent;
		}
	}
	index == tail.index()
}

#[inline(never)]
pub(super) fn literal_leaf<'a, 'hir>(
	exprs: &'a hir::Exprs<'hir>,
	tail: hir::ExprId,
) -> Option<&'a hir::Expr<'hir>> {
	if !container(exprs.get(tail).kind) {
		return None;
	}
	exprs
		.expressions()
		.enumerate()
		.take(tail.index())
		.find_map(|(i, e)| {
			(matches!(e.kind, E::Lit(hir::Lit::ByteStr(_))) && tree_leaf(exprs, tail, i))
				.then_some(e)
		})
}

// Only a screen. The whole-block proof still has to establish the
// conversion receiver, every use of each binding and clone provenance.
fn byte_source<'hir>(exprs: &hir::Exprs<'hir>, body: &hir::Block<'_>, mut kind: E<'hir>) -> bool {
	let mut prior = body.statements;
	loop {
		match kind {
			E::Lit(hir::Lit::ByteStr(_)) => return true,
			E::Variable(var) => {
				let Some((i, init)) = prior.iter().enumerate().rev().find_map(|(i, stmt)| {
					let hir::Stmt::Local(local) = stmt else {
						return None;
					};
					let hir::PatKind::Path(hir::PatPathKind::Ident { variable, .. }) =
						local.pat.pat.kind
					else {
						return None;
					};
					(*variable == var).then_some((i, local.expr))
				}) else {
					return false;
				};
				prior = &prior[..i];
				kind = exprs.get(init).kind;
			}
			E::Call(c) if c.args.is_empty() => {
				let hir::Call::Associated {
					hash,
					name_hash,
					mut target,
				} = c.call
				else {
					return false;
				};
				if hash != name_hash {
					return false;
				}
				if hash == Hash::ident("into_bytes") {
					return prior.len() != body.statements.len();
				}
				if hash != Hash::ident("clone") {
					return false;
				}
				while let E::Group(inner) = exprs.get(target).kind {
					target = inner;
				}
				kind = exprs.get(target).kind;
				if !matches!(kind, E::Variable(_)) {
					return false;
				}
			}
			_ => return false,
		}
	}
}

#[inline(never)]
fn has_tree(exprs: &hir::Exprs<'_>, body: &hir::Block<'_>, tail: hir::ExprId) -> bool {
	container(exprs.get(tail).kind)
		&& exprs.expressions().any(|expr| match expr.kind {
			E::Lit(hir::Lit::ByteStr(_)) => true,
			E::Call(c) => {
				matches!(c.call,hir::Call::Associated{hash,..} if hash==Hash::ident("into_bytes"))
			}
			_ => false,
		})
		&& exprs
			.expressions()
			.enumerate()
			.take(tail.index())
			.any(|(i, e)| byte_source(exprs, body, e.kind) && tree_leaf(exprs, tail, i))
}

#[derive(Default)]
pub(super) struct Returns {
	forward: crate::hash::Map<(Hash, bool)>,
	length: Option<Box<LengthSite>>,
	pub(super) producers: Vec<(Hash, Error, Producer)>,
}

/// Only the resolved main can consume the last return. HIR identifiers
/// are local to that body. Keep no borrowed expression after lowering.
pub(in crate::execution) struct LengthSite {
	owner: Hash,
	callee: Hash,
	expression: hir::ExprId,
	target: hir::ExprId,
	emitted: Option<(u32, u32, u32)>,
	duplicate: bool,
	prefix: usize,
	descriptors: Vec<u32>,
}

#[cfg(test)]
std::thread_local! {
	pub(in crate::execution) static INVALIDATE_DIRECT: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
	pub(in crate::execution) static INVALIDATE_LITERAL: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
	pub(in crate::execution) static INVALIDATE_SITE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

impl LengthSite {
	pub(in crate::execution) fn record(
		&mut self,
		exprs: &hir::Exprs<'_>,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		pc: u32,
		out: u32,
		value: u32,
	) {
		if self.target != target
			|| !matches!(exprs.get(self.expression).kind, E::Call(site) if core::ptr::eq(site, call))
		{
			return;
		}
		#[cfg(test)]
		let pc = if INVALIDATE_SITE.replace(false) {
			u32::MAX
		} else {
			pc
		};
		if self.emitted.replace((pc, out, value)).is_some() {
			self.duplicate = true;
		}
	}

	pub(in crate::execution) fn record_formats(
		&mut self,
		prefix: usize,
		specs: &[(u32, [u32; 6])],
	) -> Result<()> {
		self.prefix = prefix;
		for &(index, _) in specs {
			self.descriptors.try_push(index)?;
		}
		Ok(())
	}

	/// A generic length costs no argument word. Add the certified call's
	/// operand only once the entire file proves that this value is Bytes.
	fn patch(&self, function: &mut Function, refusal: Error) -> Result<()> {
		let (pc, out, value) = self.emitted.ok_or(refusal)?;
		let Ok(Op::Len {
			out: dest,
			value: src,
		}) = function.operation(pc as usize)
		else {
			return Err(refusal);
		};
		if self.duplicate || (dest, src) != (out, value) {
			return Err(refusal);
		}

		// Template spec records must remain a suffix. Every recorded fixup
		// points into the prefix and encodes the record's offset plus two.
		let mut offset = self.prefix;
		let mut previous = None;
		for &index in &self.descriptors {
			let index = index as usize;
			if index >= self.prefix
				|| previous.is_some_and(|p| p >= index)
				|| function.args.get(index).map(|&v| v as usize) != offset.checked_add(2)
			{
				return Err(refusal);
			}
			offset = offset.checked_add(6).ok_or(refusal)?;
			previous = Some(index);
		}
		if offset != function.args.len() {
			return Err(refusal);
		}
		let preserve = |error: Error| {
			if error.kind == ErrorKind::Allocation {
				error
			} else {
				refusal
			}
		};
		let args_start = u32::try_from(self.prefix).map_err(|_| refusal)?;
		function.arguments(&[value]).map_err(preserve)?;
		function.args[self.prefix..].rotate_right(1);
		for &index in &self.descriptors {
			let spec = &mut function.args[index as usize];
			*spec = spec.checked_add(1).ok_or(refusal)?;
		}
		function
			.patch(
				pc,
				Op::Call {
					out,
					function: LOCAL_BYTES_LEN,
					args_start,
					args_len: 1,
				},
			)
			.map_err(preserve)
	}
}

impl Returns {
	pub(super) fn length_for(&mut self, owner: Hash) -> Option<&mut LengthSite> {
		self.length
			.as_deref_mut()
			.filter(|site| site.owner == owner)
	}

	/// Only a single unconditional tail can carry the result in this cut.
	pub(super) fn tail(
		&mut self,
		owner: Hash,
		is_main: bool,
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
		let tree = has_tree(exprs, body, value);
		if !tree
			&& !matches!(
				exprs.get(value).kind,
				E::Call(_) | E::Match(_) | E::Variable(_) | E::Lit(hir::Lit::ByteStr(_))
			) {
			return Ok(None);
		};
		if body.label.is_some()
			|| exprs.expressions().any(|expr| match expr.kind {
				E::Return(_) => !core::ptr::eq(expr, exprs.get(id)),
				E::Try(_) | E::Yield(_) => true,
				_ => false,
			}) {
			return Ok(None);
		}
		// Older clone and length certificates allow labels in earlier
		// statements. Keep that distinction on each forwarding edge.
		let labeled = exprs.expressions().any(|expr| match expr.kind {
			E::Block(b) => b.label.is_some(),
			E::Loop(l) => l.label.is_some(),
			E::For(f) => f.label.is_some(),
			_ => false,
		});
		let E::Call(call) = exprs.get(value).kind else {
			return Ok((!labeled).then_some(value));
		};
		match call.call {
			hir::Call::Meta { hash } => {
				self.forward.try_insert(owner, (hash, labeled))?;
				if tree && !labeled {
					return Ok(Some(value));
				}
			}
			hir::Call::Associated {
				hash, name_hash, ..
			} if hash == name_hash && hash == Hash::ident("clone") && call.args.is_empty() => {
				return Ok(Some(value))
			}
			hir::Call::Associated {
				hash,
				name_hash,
				target,
			} if is_main
				&& hash == name_hash
				&& hash == Hash::ident("len")
				&& call.args.is_empty() =>
			{
				let mut receiver = target;
				while let E::Group(inner) = exprs.get(receiver).kind {
					receiver = inner;
				}
				let E::Call(receiver) = exprs.get(receiver).kind else {
					return Ok(None);
				};
				let hir::Call::Meta { hash: callee } = receiver.call else {
					return Ok(None);
				};
				self.length = Some(
					Box::try_new(LengthSite {
						owner,
						callee,
						expression: value,
						target,
						emitted: None,
						duplicate: false,
						prefix: 0,
						descriptors: Vec::new(),
					})
					.map_err(crate::alloc::Error::from)?,
				);
			}
			_ => (),
		}
		Ok(None)
	}

	pub(super) fn seal(
		&self,
		sync_file: bool,
		main: Hash,
		uses: &[Hash],
		entries: &mut [(Hash, Option<Function>, Option<Location>)],
		transaction: &CompileTransaction,
		internal: &mut Vec<u32>,
	) -> Result<Option<u32>> {
		// A return literal used to refuse during lowering, before any deferred
		// producer. Preserve lowering order within each kind.
		let first = |kind| self.producers.iter().find(|p| p.2 == kind);
		let Some(&(producer, baseline_refusal, kind)) = first(Producer::Tree)
			.or_else(|| first(Producer::Literal))
			.or_else(|| first(Producer::Direct))
			.or_else(|| first(Producer::Match))
			.or_else(|| self.producers.first())
		else {
			return Ok(None);
		};
		let strict = kind != Producer::Clone;
		let refusal = || baseline_refusal;
		if !sync_file || self.producers.len() != 1 {
			return Err(refusal());
		}
		// Preserve the refusal that preceded the final arity check.
		if (strict || self.length.is_some())
			&& transaction
				.wrong_parameters(|id| entries.get(id as usize)?.1.as_ref().map(|f| f.parameters))
				.is_some()
		{
			return Err(refusal());
		}
		let mut current = main;
		let mut chain = crate::alloc::HashSet::new();
		if let Some(site) = &self.length {
			if strict || site.owner != main {
				return Err(refusal());
			}
			chain.try_insert(main)?;
			current = site.callee;
		}
		loop {
			if !chain.try_insert(current)? {
				return Err(refusal());
			}
			if current == producer {
				break;
			}
			let &(next, labeled) = self.forward.get(&current).ok_or_else(refusal)?;
			if strict && labeled {
				return Err(refusal());
			}
			current = next;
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
		let mut found = 0;
		for (index, (hash, function, _)) in entries.iter().enumerate() {
			if chain.contains(hash) {
				let id = index as u32;
				if internal.contains(&id) || function.is_none() {
					return Err(refusal());
				}
				found += 1;
				if *hash == main {
					main_id = Some(id);
					if self.length.is_some() {
						continue;
					}
				}
				// A slice append avoids another try_push instantiation in this unit.
				internal.try_extend_from_slice(&[id])?;
			}
		}
		let id = main_id.ok_or_else(refusal)?;
		if found != chain.len() {
			return Err(refusal());
		}
		if let Some(site) = &self.length {
			site.patch(
				entries[id as usize].1.as_mut().ok_or_else(refusal)?,
				baseline_refusal,
			)?;
			return Ok(None);
		}
		Ok(Some(id))
	}
}

// Only lowering owns these summaries. In particular no generic instruction
// acquires byte semantics, even temporarily in a published Program.
use super::super::code::{BIND_LITERAL_BYTES, INDEX_TAG, LOCAL_BYTES_PUSH, MATCH_LITERAL_BYTES};
use super::super::hir_walk;
use super::super::value::Value;

#[derive(Default)]
pub(in crate::execution) struct ByteCalls {
	bodies: Vec<Body>,
	root: Option<Root>,
}

struct Root {
	owner: Hash,
	initializer: hir::ExprId,
	refusal: Error,
	strict: bool,
	earlier: bool,
	checkpoint: Option<usize>,
}

struct Body {
	owner: Hash,
	id: u32,
	at: Location,
	formal: Option<hir::Variable>,
	bound: bool,
	edge: Option<Edge>,
	returns_bytes: bool,
	sites: Vec<Site>,
	prefix: Option<usize>,
	descriptors: Vec<u32>,
}

#[derive(Clone, Copy)]
struct Edge {
	expression: hir::ExprId,
	argument: hir::ExprId,
	argument_at: Location,
	variable: Option<hir::Variable>,
	callee: Hash,
	at: Location,
	tail: bool,
	emission: Option<Emission>,
}

#[derive(Clone, Copy)]
pub(in crate::execution) struct Emission {
	pub(in crate::execution) pc: u32,
	pub(in crate::execution) function: u32,
	pub(in crate::execution) out: u32,
	pub(in crate::execution) args_start: u32,
	pub(in crate::execution) slot: u32,
	pub(in crate::execution) binding: Option<(u32, u32)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::execution) enum Access {
	Length,
	Read,
	Push,
}

pub(in crate::execution) enum Receiver<'a> {
	Method(&'a hir::ExprCall<'a>),
	Index(&'a hir::ExprIndex),
}

struct Site {
	expression: hir::ExprId,
	at: Location,
	access: Access,
	emitted: Option<(u32, Op)>,
}

fn location(body: Location, span: Span) -> Location {
	Location {
		start: span.start.0,
		end: span.end.0,
		..body
	}
}

fn edge(exprs: &hir::Exprs<'_>, id: hir::ExprId, at: Location, tail: bool) -> Option<Edge> {
	let expr = exprs.get(id);
	let E::Call(c) = expr.kind else { return None };
	let hir::Call::Meta { hash } = c.call else {
		return None;
	};
	// The local proof already handles the built-in debug sink.
	use crate as rune;
	if hash == crate::hash!(::std::io::dbg) {
		return None;
	}
	let &[argument] = c.args else { return None };
	let variable = match exprs.get(argument).kind {
		E::Variable(var) => Some(var),
		E::Lit(hir::Lit::ByteStr(_)) => None,
		_ => return None,
	};
	Some(Edge {
		expression: id,
		argument,
		argument_at: location(at, exprs.get(argument).span),
		variable,
		callee: hash,
		at: location(at, expr.span),
		tail,
		emission: None,
	})
}

// Walk only backwards through earlier plain declarations. A name in
// another scope or a conversion/clone is never a literal origin.
fn origin(exprs: &hir::Exprs<'_>, edge: &Edge, prior: &[hir::Stmt<'_>]) -> Option<hir::ExprId> {
	let mut id = edge.argument;
	for stmt in prior.iter().rev() {
		let E::Variable(var) = exprs.get(id).kind else {
			break;
		};
		if let hir::Stmt::Local(local) = stmt {
			if matches!(local.pat.pat.kind,hir::PatKind::Path(hir::PatPathKind::Ident{variable,..}) if *variable==var)
			{
				id = local.expr;
			}
		}
	}
	matches!(exprs.get(id).kind, E::Lit(hir::Lit::ByteStr(_))).then_some(id)
}

fn strict_body(exprs: &hir::Exprs<'_>, body: &hir::Block<'_>) -> bool {
	body.label.is_none()
		&& !exprs.expressions().any(|expr| match expr.kind {
			E::Return(_) | E::Try(_) | E::Yield(_) => true,
			E::Block(b) => b.label.is_some(),
			E::Loop(l) => l.label.is_some(),
			E::For(f) => f.label.is_some(),
			_ => false,
		})
}

// HIR can fold a numeric minus (including -0). Check the
// token itself too, so a second sign or a macro result cannot pass.
fn integer(exprs: &hir::Exprs<'_>, id: hir::ExprId, text: &str) -> bool {
	let mut e = exprs.get(id);
	let negated = if let E::Unary(u) = e.kind {
		if !matches!(u.op, crate::ast::UnOp::Neg(_)) {
			return false;
		}
		e = exprs.get(u.expr);
		true
	} else {
		false
	};
	if !matches!(e.kind, E::Lit(hir::Lit::Signed(_) | hir::Lit::Unsigned(_))) {
		return false;
	}
	let Some(token) = text.get(e.span.start.0 as usize..e.span.end.0 as usize) else {
		return false;
	};
	// The parser can fold a numeric minus across whitespace, even in - 0.
	if let (false, Some(rest)) = (negated, token.strip_prefix('-')) {
		return rest
			.trim_start()
			.as_bytes()
			.first()
			.is_some_and(u8::is_ascii_digit);
	}
	token.starts_with("b'") || token.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

impl Body {
	fn helper(
		&mut self,
		exprs: &hir::Exprs<'_>,
		item: &hir::ItemFn<'_>,
		text: &str,
	) -> Result<bool> {
		let [hir::FnArg::Pat(pat)] = item.args else {
			return Ok(false);
		};
		let hir::PatKind::Path(hir::PatPathKind::Ident { variable, .. }) = pat.pat.kind else {
			return Ok(false);
		};
		let formal = *variable;
		self.formal = Some(formal);
		let body = &item.body;
		if !strict_body(exprs, body)
			|| body
				.value
				.is_some_and(|id| matches!(exprs.get(id).kind, E::Group(_)))
		{
			return Ok(false);
		}
		let bare = |id| matches!(exprs.get(id).kind,E::Variable(v) if v==formal);
		self.returns_bytes = body.value.is_some_and(bare);
		self.edge = body
			.value
			.and_then(|id| edge(exprs, id, self.at, true))
			.filter(|e| e.variable == Some(formal));
		let mut pending = Vec::new();
		hir_walk::block(body, &mut pending)?;
		while let Some(id) = pending.pop() {
			let expr = exprs.get(id);
			if self.edge.is_some_and(|e| e.expression == id)
				|| (self.returns_bytes && Some(id) == body.value)
			{
				continue;
			}
			let lhs = match expr.kind {
				E::Assign(a) => Some(a.lhs),
				E::Binary(b) if b.op.is_assign() => Some(b.lhs),
				_ => None,
			};
			if let Some(mut lhs) = lhs {
				while let E::Group(next) = exprs.get(lhs).kind {
					lhs = next;
				}
				if matches!(exprs.get(lhs).kind,E::Index(i) if bare(i.target)) {
					return Ok(false);
				}
			}
			let access = match expr.kind {
				E::Variable(v) if v == formal => return Ok(false),
				E::Lit(hir::Lit::ByteStr(_)) => return Ok(false),
				E::CallClosure(c) if c.captures.contains(&formal) => return Ok(false),
				E::AsyncBlock(c) if c.captures.contains(&formal) => return Ok(false),
				E::Index(i) if bare(i.target) && integer(exprs, i.index, text) => {
					Some(Access::Read)
				}
				E::Call(c) => match c.call {
					hir::Call::Var { name } if name == formal => return Ok(false),
					hir::Call::Associated { name_hash, .. }
						if name_hash == Hash::ident("into_bytes") =>
					{
						return Ok(false)
					}
					hir::Call::Associated {
						target,
						hash,
						name_hash,
					} if bare(target) && hash == name_hash => match c.args {
						[] if hash == Hash::ident("len") => Some(Access::Length),
						[arg] if hash == Hash::ident("push") && integer(exprs, *arg, text) => {
							Some(Access::Push)
						}
						_ => return Ok(false),
					},
					_ => None,
				},
				_ => None,
			};
			if let Some(access) = access {
				if self.edge.is_some() {
					return Ok(false);
				}
				self.sites.try_push(Site {
					expression: id,
					at: location(self.at, expr.span),
					access,
					emitted: None,
				})?;
			} else {
				hir_walk::children(expr.kind, &mut pending)?;
			}
		}
		Ok(true)
	}
}

impl Collector {
	#[inline(never)]
	#[allow(clippy::too_many_arguments)]
	pub(super) fn observe_byte_calls(
		&mut self,
		owner: Hash,
		tail: Option<hir::ExprId>,
		id: u32,
		at: Location,
		text: &str,
		exprs: &hir::Exprs<'_>,
		item: &hir::ItemFn<'_>,
	) -> Result<()> {
		let mut body = Body {
			owner,
			id,
			at,
			formal: None,
			bound: false,
			edge: None,
			returns_bytes: false,
			sites: Vec::new(),
			prefix: None,
			descriptors: Vec::new(),
		};
		let mut root = None;
		if self.is_file_main(owner) {
			let block = &item.body;
			let statements = block.statements;
			for (i, stmt) in statements
				.iter()
				.enumerate()
				.filter_map(|(i, s)| match s {
					hir::Stmt::Expr(_, id) => Some((i, *id)),
					_ => None,
				})
				.chain(block.value.map(|v| (statements.len(), v)))
			{
				// A sealed result constructor is data, not another call chain.
				if Some(stmt) == tail
					&& matches!(exprs.get(stmt).kind, E::Call(c) if constructor(c))
				{
					continue;
				}
				let Some(edge) = edge(exprs, stmt, at, i == statements.len()) else {
					continue;
				};
				let Some(initializer) = origin(exprs, &edge, &statements[..i]) else {
					continue;
				};
				if root.is_some() {
					return Ok(());
				}
				body.edge = Some(edge);
				root = Some(Root {
					owner,
					initializer,
					refusal: Error::refused(Refusal::ByteStr)
						.at(location(at, exprs.get(initializer).span)),
					strict: edge.tail && strict_body(exprs, block),
					earlier: self.failure.is_some(),
					checkpoint: None,
				});
			}
			if root.is_none() {
				return Ok(());
			}
		} else if !body.helper(exprs, item, text)? {
			return Ok(());
		}
		let calls = match &mut self.transaction.byte_calls {
			Some(calls) => calls,
			slot @ None => {
				slot.insert(Box::try_new(ByteCalls::default()).map_err(crate::alloc::Error::from)?)
			}
		};
		if root.is_some() {
			calls.root = root;
		}
		calls.bodies.try_push(body)?;
		Ok(())
	}
}

impl ByteCalls {
	fn body(&self, hash: Hash) -> Option<&Body> {
		self.bodies.last().filter(|b| b.owner == hash)
	}
	fn current(&mut self, hash: Hash) -> Option<&mut Body> {
		self.bodies.last_mut().filter(|b| b.owner == hash)
	}
	pub(in crate::execution) fn bind(&mut self, hash: Hash, variables: &[(hir::Variable, u32)]) {
		if let Some(body) = self.current(hash) {
			body.bound = body.formal.is_none_or(|v| variables == [(v, 0)]);
		}
	}
	pub(in crate::execution) fn formats(
		&mut self,
		hash: Hash,
		prefix: usize,
		specs: &[(u32, [u32; 6])],
	) -> Result<()> {
		if let Some(body) = self.current(hash) {
			body.prefix = Some(prefix);
			for &(index, _) in specs {
				body.descriptors.try_push(index)?;
			}
		}
		Ok(())
	}
	pub(in crate::execution) fn origin(&mut self, hash: Hash, id: hir::ExprId, checkpoint: usize) {
		if let Some(r) = self
			.root
			.as_mut()
			.filter(|r| r.owner == hash && r.initializer == id)
		{
			r.checkpoint = Some(checkpoint);
		}
	}
	pub(in crate::execution) fn local_edge(
		&self,
		hash: Hash,
		id: hir::ExprId,
		call: &hir::ExprCall<'_>,
		exprs: &hir::Exprs<'_>,
	) -> bool {
		self.body(hash).is_some_and(|b| {
			b.formal.is_none()
				&& b.edge.is_some_and(|e| {
					e.expression == id && e.variable.is_some() && e.matches(exprs, call)
				})
		})
	}
	pub(in crate::execution) fn actual(
		&self,
		hash: Hash,
		exprs: &hir::Exprs<'_>,
		call: &hir::ExprCall<'_>,
	) -> Option<(hir::ExprId, Option<hir::Variable>, bool)> {
		let body = self.body(hash)?;
		let edge = body.edge.filter(|e| e.matches(exprs, call))?;
		Some((edge.argument, edge.variable, body.formal.is_none()))
	}
	pub(in crate::execution) fn emitted(&mut self, hash: Hash, event: Emission) {
		if let Some(body) = self.current(hash) {
			if let Some(e) = &mut body.edge {
				if e.emission.replace(event).is_some() {
					body.bound = false;
				}
			}
		}
	}
	pub(in crate::execution) fn record(
		&mut self,
		hash: Hash,
		exprs: &hir::Exprs<'_>,
		receiver: Receiver<'_>,
		access: Access,
		pc: u32,
		op: Op,
	) {
		let Some(body) = self.current(hash) else {
			return;
		};
		for site in &mut body.sites {
			if access == site.access
				&& match (&receiver, exprs.get(site.expression).kind) {
					(Receiver::Method(call), E::Call(c)) => core::ptr::eq(*call, c),
					(Receiver::Index(index), E::Index(i)) => core::ptr::eq(*index, i),
					_ => false,
				}
				&& site.emitted.replace((pc, op)).is_some()
			{
				body.bound = false;
			}
		}
	}
}

impl Edge {
	fn matches(&self, exprs: &hir::Exprs<'_>, call: &hir::ExprCall<'_>) -> bool {
		matches!(exprs.get(self.expression).kind,E::Call(c) if core::ptr::eq(c,call))
			&& call.args == [self.argument]
			&& matches!(call.call,hir::Call::Meta{hash} if hash==self.callee)
	}
}

impl ByteCalls {
	// This check also works with incomplete emission. An unrelated lowering
	// error must not hide an earlier rejection of an invalid chain.
	fn chain(&self, main: Hash, uses: &[Hash]) -> Option<&Body> {
		let root = self.root.as_ref()?;
		if root.owner != main || uses.contains(&main) {
			return None;
		}
		let mut current = main;
		for _ in 0..self.bodies.len() {
			let mut found = self.bodies.iter().filter(|b| b.owner == current);
			let body = found.next()?;
			if found.next().is_some() || (body.formal.is_none() != (current == main)) {
				return None;
			}
			if current != main && uses.iter().filter(|&&h| h == current).count() != 1 {
				return None;
			}
			let Some(edge) = body.edge else {
				return (!body.returns_bytes || root.strict).then_some(body);
			};
			current = edge.callee;
		}
		None
	}
}

impl Collector {
	pub(super) fn restore_byte_refusal(&mut self, diagnostics: bool) {
		let Some(calls) = self.transaction.byte_calls.as_deref() else {
			return;
		};
		let Some(root) = &calls.root else { return };
		let Some(checkpoint) = root.checkpoint else {
			return;
		};
		if root.earlier
			|| self
				.failure
				.is_some_and(|e| e.kind == ErrorKind::Allocation)
		{
			return;
		}
		if calls
			.chain(self.file_main_hash(), &self.source_uses)
			.is_none()
			|| (diagnostics && self.failure.is_none())
			|| !matches!(self.file_entry, Some(FileEntry::Sync))
		{
			self.failure = Some(root.refusal);
			self.proofs.failure_after = Some(checkpoint);
		}
	}

	pub(super) fn seal_byte_calls(&mut self, internal: &mut Vec<u32>) -> Result<()> {
		let Some(calls) = self.transaction.byte_calls.take() else {
			return Ok(());
		};
		let Some(root) = &calls.root else {
			return Ok(());
		};
		let refusal = root.refusal;
		let main = self.file_main_hash();
		if root.checkpoint.is_none()
			|| self.checked_main
			|| self.checked_files
			|| !matches!(self.file_entry, Some(FileEntry::Sync))
			|| self
				.transaction
				.wrong_parameters(|id| {
					self.entries
						.get(id as usize)?
						.1
						.as_ref()
						.map(|f| f.parameters)
				})
				.is_some()
		{
			return Err(refusal);
		}
		#[cfg(test)]
		let calls = {
			let mut calls = calls;
			calls.corrupt();
			calls
		};
		let leaf = calls.chain(main, &self.source_uses).ok_or(refusal)?;
		let mut current = main;
		let mut path = Vec::new();
		loop {
			let body = calls
				.bodies
				.iter()
				.find(|b| b.owner == current)
				.ok_or(refusal)?;
			let id = body.id;
			let (name, function, _) = self.entries.get(id as usize).ok_or(refusal)?;
			let function = function.as_ref().ok_or(refusal)?;
			if *name != current
				|| !body.bound
				|| body.at.revision != self.revision
				|| internal.contains(&id)
				|| self.transaction.callable_ids.values().any(|&v| v == id)
				|| (current != main && function.parameters != 1)
			{
				return Err(refusal);
			}
			body.validate(function, refusal)?;
			path.try_push(body)?;
			let Some(edge) = body.edge else { break };
			let event = edge.emission.ok_or(refusal)?;
			let callee = calls
				.bodies
				.iter()
				.find(|b| b.owner == edge.callee)
				.ok_or(refusal)?;
			if callee.id != event.function {
				return Err(refusal);
			}
			current = edge.callee;
		}

		// Check the reverse relation too. A second caller without a source
		// record must never be able to supply an untyped argument.
		for (id, (_, function, _)) in self.entries.iter().enumerate() {
			let f = function.as_ref().ok_or(refusal)?;
			for pc in 0..f.len() {
				let Op::Call { function: dest, .. } = f.operation(pc)? else {
					continue;
				};
				if let Some(i) = path.iter().position(|b| b.id == dest) {
					let previous = path.get(i.checked_sub(1).ok_or(refusal)?).ok_or(refusal)?;
					if previous.id as usize != id
						|| previous
							.edge
							.and_then(|e| e.emission)
							.is_none_or(|e| e.pc as usize != pc)
					{
						return Err(refusal);
					}
				}
			}
		}
		if leaf.returns_bytes {
			if !self.byte_returns.producers.is_empty() {
				return Err(refusal);
			}
			for b in &path[..path.len() - 1] {
				if self.byte_returns.forward.get(&b.owner).copied()
					!= b.edge.map(|e| (e.callee, false))
				{
					return Err(refusal);
				}
			}
			self.byte_returns
				.producers
				.try_push((leaf.owner, refusal, Producer::Direct))?;
		} else {
			for body in &path[1..] {
				internal.try_push(body.id)?;
			}
		}
		for body in path {
			let f = self.entries[body.id as usize].1.as_mut().ok_or(refusal)?;
			body.patch(f, refusal).map_err(|e| {
				if e.kind == ErrorKind::Allocation {
					e
				} else {
					refusal
				}
			})?;
		}
		Ok(())
	}
}

impl Body {
	fn validate(&self, f: &Function, err: Error) -> Result<()> {
		let prefix = self.prefix.ok_or(err)?;
		let mut offset = prefix;
		let mut previous = None;
		for &word in &self.descriptors {
			let i = word as usize;
			if i >= prefix
				|| previous.is_some_and(|p| p >= word)
				|| f.args.get(i).map(|&v| v as usize) != offset.checked_add(2)
			{
				return Err(err);
			}
			previous = Some(word);
			offset = offset.checked_add(6).ok_or(err)?;
		}
		if offset != f.args.len() {
			return Err(err);
		}
		let in_body = |at: Location| {
			at.source == self.at.source
				&& at.revision == self.at.revision
				&& at.start >= self.at.start
				&& at.end <= self.at.end
		};
		if let Some(edge) = self.edge {
			let e = edge.emission.ok_or(err)?;
			let pc = e.pc as usize;
			if !in_body(edge.at)
				|| f.locations.get(pc) != Some(&edge.at)
				|| e.out == e.slot
				|| e.out >= f.slots
				|| e.slot >= f.slots
				|| e.args_start as usize >= prefix
				|| f.args.get(e.args_start as usize) != Some(&e.slot)
				|| !matches!(f.operation(pc),Ok(Op::Call{function,out,args_start,args_len:1}) if (function,out,args_start)==(e.function,e.out,e.args_start))
				|| self.formal.is_some() && e.slot != 0
				|| edge.variable.is_none() != e.binding.is_some()
			{
				return Err(err);
			}
			if let Some((bind, packed)) = e.binding {
				if bind.checked_add(1) != Some(e.pc)
					|| f.locations.get(bind as usize) != Some(&edge.argument_at)
					|| !matches!(f.operation(pc+1),Ok(Op::Release{value}) if value==e.slot)
					|| !matches!(f.operation(bind as usize),Ok(Op::Literal{out,value:Value::Unit}) if out==e.slot)
					|| super::super::code::literal_bytes_descriptor(&f.args[..prefix], packed, 0)
						.is_err()
				{
					return Err(err);
				}
			}
			if edge.tail {
				let mut next = pc + 1;
				while matches!(f.operation(next),Ok(Op::Release{value}) if value!=e.out) {
					next += 1;
				}
				if !matches!(f.operation(next),Ok(Op::Return{value}) if value==e.out) {
					return Err(err);
				}
			} else if !matches!(f.operation(pc+1+usize::from(e.binding.is_some())),Ok(Op::Release{value}) if value==e.out)
			{
				return Err(err);
			}
		}
		if self.returns_bytes
			&& !matches!(
				f.operation(f.len().saturating_sub(1)),
				Ok(Op::Return { value: 0 })
			) {
			return Err(err);
		}
		let mut extra = 0usize;
		for (i, site) in self.sites.iter().enumerate() {
			let (pc, op) = site.emitted.ok_or(err)?;
			if !in_body(site.at)
				|| f.locations.get(pc as usize) != Some(&site.at)
				|| self.sites[..i]
					.iter()
					.any(|s| s.emitted.is_some_and(|(p, _)| p == pc))
			{
				return Err(err);
			}
			let actual = f.operation(pc as usize).map_err(|_| err)?;
			extra += match (site.access, op, actual) {
				(Access::Length, Op::Len { out, value: 0 }, Op::Len { out: d, value: 0 })
					if out == d && out > 0 && out < f.slots =>
				{
					1
				}
				(
					Access::Read,
					Op::Get {
						out,
						value: 0,
						index,
					},
					Op::Get {
						out: d,
						value: 0,
						index: k,
					},
				) if (out, index) == (d, k)
					&& out != index
					&& index > 0
					&& out > 0
					&& out < f.slots
					&& index < f.slots =>
				{
					3
				}
				(
					Access::Push,
					Op::Push {
						value,
						new: byte_slot,
					},
					Op::Push { value: v, new: n },
				) if (value, byte_slot) == (v, n)
					&& value != byte_slot
					&& value < f.slots
					&& byte_slot < f.slots
					&& byte_slot != 0
					&& f.slots < 65536 =>
				{
					if value != 0 {
						// A unary operand snapshots the receiver. A statement releases
						// it immediately, while a value writes its unit result first.
						if !matches!(pc.checked_sub(3).and_then(|p| f.operation(p as usize).ok()), Some(Op::Copy { out, value: 0 }) if out == value)
						{
							return Err(err);
						}
						let next = pc as usize + 1;
						match f.operation(next) {
							Ok(Op::Release { value: v }) if v == value => (),
							Ok(Op::Literal {
								out,
								value: Value::Unit,
							}) if out != 0
								&& out < value
								&& out != byte_slot
								&& f.locations.get(next) == Some(&site.at)
								&& matches!(f.operation(next + 1), Ok(Op::Release { value: v }) if v == value) => {}
							_ => return Err(err),
						}
					}
					2
				}
				_ => return Err(err),
			};
		}
		if f.args.len().checked_add(extra).is_none_or(|v| v > 1 << 22) {
			return Err(err);
		}
		Ok(())
	}

	fn patch(&self, f: &mut Function, err: Error) -> Result<()> {
		if let Some(e) = self.edge.and_then(|e| e.emission) {
			if let Some((pc, args_start)) = e.binding {
				f.patch(
					pc,
					Op::Call {
						out: e.slot,
						function: BIND_LITERAL_BYTES,
						args_start,
						args_len: 0,
					},
				)?;
			}
		}
		let unit = f.slots;
		let prefix = self.prefix.ok_or(err)?;
		let args_before = f.args.len();
		for site in &self.sites {
			let (pc, op) = site.emitted.ok_or(err)?;
			let start = prefix + (f.args.len() - args_before);
			let (out, function, args_len) = match op {
				Op::Len { out, value } => {
					f.arguments(&[value])?;
					(out, LOCAL_BYTES_LEN, 1)
				}
				Op::Get { out, value, index } => {
					f.arguments(&[value, index, INDEX_TAG])?;
					(out, MATCH_LITERAL_BYTES, 2)
				}
				Op::Push {
					value,
					new: byte_slot,
				} => {
					f.slots = unit + 1;
					f.arguments(&[value, byte_slot])?;
					(unit, LOCAL_BYTES_PUSH, 2)
				}
				_ => return Err(err),
			};
			f.patch(
				pc,
				Op::Call {
					out,
					function,
					args_start: start as u32,
					args_len,
				},
			)?;
		}
		let extra = f.args.len() - args_before;
		f.args[prefix..].rotate_right(extra);
		for &index in &self.descriptors {
			f.args[index as usize] += extra as u32;
		}
		Ok(())
	}
}

#[cfg(test)]
std::thread_local! {
 pub(in crate::execution) static CALL_FAULT:core::cell::Cell<u8>=const{core::cell::Cell::new(0)};
}

#[cfg(test)]
impl ByteCalls {
	fn corrupt(&mut self) {
		let fault = CALL_FAULT.replace(0);
		if fault == 0 {
			return;
		}
		let body = self.bodies.iter_mut().find(|b| b.formal.is_none()).unwrap();
		let edge = body.edge.as_mut().unwrap();
		let event = edge.emission.as_mut().unwrap();
		match fault {
			1 => edge.emission = None,
			2 => event.pc += 1,
			3 => event.function = body.id,
			4 => event.slot = event.out,
			5 => event.args_start = u32::MAX,
			6 => event.out = event.slot,
			7 => edge.at.revision += 1,
			8 => edge.at.source += 1,
			9 => edge.callee = body.owner,
			10 => {
				self.bodies
					.iter_mut()
					.find(|b| b.formal.is_some())
					.unwrap()
					.bound = false
			}
			11 => {
				self.bodies
					.iter_mut()
					.find(|b| !b.descriptors.is_empty())
					.unwrap()
					.descriptors[0] = u32::MAX
			}
			12 => {
				self.bodies
					.iter_mut()
					.find(|b| !b.sites.is_empty())
					.unwrap()
					.sites[0]
					.emitted = None
			}
			13 => {
				let sites = &mut self
					.bodies
					.iter_mut()
					.find(|b| !b.sites.is_empty())
					.unwrap()
					.sites;
				sites[0].emitted = sites[1].emitted;
			}
			_ => panic!("unknown byte call fault"),
		}
	}
}
