//! Direct string operations require the installed provider and a fixed receiver type.
use super::*;
use crate::function::string_builder::Operation;

impl Lower<'_, '_> {
	pub(super) fn proven_string(&self, id: hir::ExprId, fuel: &mut usize) -> bool {
		use hir::ExprKind as E;
		if *fuel == 0 {
			return false;
		}
		*fuel -= 1;
		let Some(expr) = self.exprs.get_checked(id) else {
			return false;
		};
		match expr.kind {
			E::Lit(hir::Lit::Str(_)) | E::Template(_) => true,
			E::Group(id) => self.proven_string(id, fuel),
			E::Block(b) if b.label.is_none() => {
				b.value.is_some_and(|i| self.proven_string(i, fuel))
			}
			E::Binary(b) if matches!(b.op, crate::ast::BinOp::Add(_)) => {
				self.proven_string(b.lhs, fuel) && self.proven_string(b.rhs, fuel)
			}
			E::Call(call) => match call.call {
				hir::Call::Meta { hash } => {
					Operation::constructor(hash).is_some_and(|op| self.context.string_builder(op))
						|| (matches!(hash, STRING_FROM | STRING_FROM_ASSOC)
							&& self.context.string_from())
						|| self.context.host(hash).is_some_and(|binding| {
							binding.signature.output
								== crate::host::HostOutputKind::Scalar(
									crate::host::HostType::String,
								)
						})
				}
				hir::Call::Associated {
					target,
					hash,
					name_hash,
				} if hash == name_hash
					&& hash == Hash::ident("clone")
					&& call.args.is_empty()
					&& !self.constants.method_script.closed(hash) =>
				{
					self.proven_string(target, fuel)
				}
				_ => false,
			},
			E::Variable(v) => {
				self.text_init(v)
					.is_some_and(|i| self.proven_string(i, fuel))
					&& self.exprs.expressions().all(|e| {
						let (mut lhs, rhs) = match e.kind {
							E::Assign(a) => (a.lhs, Some(a.rhs)),
							E::Binary(b)
								if b.op.is_assign()
									&& !matches!(b.op, crate::ast::BinOp::AddAssign(_)) =>
							{
								(b.lhs, None)
							}
							_ => return true,
						};
						let variable = loop {
							match self.exprs.get_checked(lhs).map(|e| &e.kind) {
								Some(E::Group(inner)) => lhs = *inner,
								Some(E::Variable(x)) => break Some(*x),
								Some(_) => break None,
								None => return false,
							}
						};
						variable != Some(v) || rhs.is_some_and(|i| self.proven_string(i, fuel))
					})
			}
			_ => false,
		}
	}

	/// Checks a use of `op`, binds a method whose name other types share, and
	/// gives the operands. None is a path with a wrong count of arguments.
	/// Lowering recurses through the frame of the caller.
	#[cold]
	#[inline(never)]
	fn string_builder_operands(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: Option<hir::ExprId>,
		op: Operation,
		span: Span,
	) -> Result<Option<Vec<hir::ExprId>>> {
		if !self.context.string_builder(op) {
			return Err(self.refused(
				span,
				if target.is_some() {
					Refusal::Method
				} else {
					Refusal::Native
				},
			));
		}
		let count = usize::from(target.is_some()) + call.args.len();
		if count != op.arity() as usize {
			if target.is_none() {
				return Ok(None);
			}
			return Err(self.refused(span, Refusal::Arity));
		}
		let mut ids = Vec::try_with_capacity(count)?;
		if let Some(id) = target {
			if let Some(name) = op.shared_name() {
				let owner = <crate::alloc::String as crate::TypeHash>::HASH;
				let body = super::super::code::NativeBody::Intrinsic(op.id(), op.arity());
				self.bind_shared_method(owner, name, body, span)?;
			}
			ids.try_push(id)?;
		}
		ids.try_extend_from_slice(call.args)?;
		Ok(Some(ids))
	}

	#[cold]
	#[inline(never)]
	pub(super) fn call_string_builder(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: Option<hir::ExprId>,
		op: Operation,
		out: u32,
		span: Span,
	) -> Result<()> {
		let Some(ids) = self.string_builder_operands(call, target, op, span)? else {
			return self.host_count_error(call, out, span);
		};
		let operands = self.operands(&ids)?;
		let (args_start, args_len) = self.function.arguments(&operands)?;
		self.emit(
			Op::Call {
				out,
				function: op.id(),
				args_start,
				args_len,
			},
			span,
		)
		.map(|_| ())
	}
}

const STRING_FROM: Hash = crate::hash_in!(crate, ::std::string::String::from);
const STRING_FROM_ASSOC: Hash = crate::hash_in!(crate, ::std::string::String.from);

// Two independent facts. A node is grounded only through its initializer.
// Writes add veto edges, never a reason to believe an ungrounded cycle.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Node {
	Expr(hir::ExprId),
	Local(hir::Variable),
}

#[derive(Default)]
struct Inputs {
	initialized: bool,
	remaining: usize,
	invalid: bool,
	users: Vec<(Node, bool)>,
}

#[derive(Default)]
struct Graph(crate::alloc::HashMap<Node, Inputs>);

impl Graph {
	fn node(&mut self, key: Node) -> Result<&mut Inputs> {
		if !self.0.contains_key(&key) {
			self.0.try_insert(key, Inputs::default())?;
		}
		Ok(self.0.get_mut(&key).expect("inserted"))
	}

	fn edge(&mut self, user: Node, input: Node, initial: bool) -> Result<()> {
		self.node(input)?.users.try_push((user, initial))?;
		let node = self.node(user)?;
		if initial {
			node.initialized = true;
			node.remaining += 1;
		}
		Ok(())
	}

	fn local(&mut self, block: &hir::Block<'_>) -> Result<()> {
		for stmt in block.statements {
			if let hir::Stmt::Local(local) = stmt {
				if let hir::PatKind::Path(hir::PatPathKind::Ident { variable, .. }) =
					local.pat.pat.kind
				{
					self.edge(Node::Local(*variable), Node::Expr(local.expr), true)?;
				}
			}
		}
		Ok(())
	}

	fn resolve(mut self) -> Result<crate::alloc::HashSet<Node>> {
		let mut stack = Vec::new();
		for (&key, node) in &self.0 {
			if node.initialized && node.remaining == 0 {
				stack.try_push(key)?;
			}
		}
		while let Some(key) = stack.pop() {
			for i in 0..self.0[&key].users.len() {
				let (user, initial) = self.0[&key].users[i];
				if initial {
					let node = self.node(user)?;
					node.remaining -= 1;
					if node.remaining == 0 {
						stack.try_push(user)?;
					}
				}
			}
		}
		for (&key, node) in &mut self.0 {
			if !node.initialized || node.remaining != 0 || node.invalid {
				node.invalid = true;
				stack.try_push(key)?;
			}
		}
		while let Some(key) = stack.pop() {
			for i in 0..self.0[&key].users.len() {
				let user = self.0[&key].users[i].0;
				let node = self.node(user)?;
				if !node.invalid {
					node.invalid = true;
					stack.try_push(user)?;
				}
			}
		}
		let mut known = crate::alloc::HashSet::new();
		for (key, node) in self.0 {
			if !node.invalid {
				known.try_insert(key)?;
			}
		}
		Ok(known)
	}
}

#[derive(Default)]
pub(super) struct ReceiverFacts {
	bytes: crate::alloc::HashSet<Node>,
	strings: crate::alloc::HashSet<Node>,
}

impl Lower<'_, '_> {
	#[inline(never)]
	pub(super) fn receiver_facts(
		&self,
		body: &hir::Block<'_>,
		has_byte_source: bool,
	) -> Result<Option<crate::alloc::Box<ReceiverFacts>>> {
		use hir::ExprKind as E;
		if !self.file_locals || !has_byte_source {
			return Ok(None);
		}
		use crate::function::methods::ByteFunction;
		let conversion = [Hash::ident("into_bytes"), Hash::ident("as_bytes")];
		let mut pending = Vec::new();
		let mut strings = Graph::default();
		let mut bytes = Graph::default();
		let mut conversions = Vec::new();
		for graph in [&mut strings, &mut bytes] {
			graph.local(body)?;
		}
		super::super::hir_walk::block(body, &mut pending)?;
		while let Some(id) = pending.pop() {
			let kind = self.exprs.get(id).kind;
			super::super::hir_walk::children(kind, &mut pending)?;
			let key = Node::Expr(id);
			for graph in [&mut strings, &mut bytes] {
				match kind {
					E::Block(b) => {
						graph.local(b)?;
						if b.label.is_none() {
							if let Some(tail) = b.value {
								graph.edge(key, Node::Expr(tail), true)?;
							}
						}
					}
					E::Loop(l) => graph.local(&l.body)?,
					E::For(f) => graph.local(&f.body)?,
					E::If(c) => {
						for branch in c.branches {
							graph.local(&branch.block)?;
						}
						if let Some(b) = c.fallback {
							graph.local(b)?;
						}
					}
					E::Variable(v) => graph.edge(key, Node::Local(v), true)?,
					E::Group(inner) => graph.edge(key, Node::Expr(inner), true)?,
					_ => {}
				}
			}
			match kind {
				E::Lit(hir::Lit::ByteStr(_)) => bytes.node(key)?.initialized = true,
				E::Lit(hir::Lit::Str(_)) | E::Template(_) => strings.node(key)?.initialized = true,
				E::Binary(b) if matches!(b.op, crate::ast::BinOp::Add(_)) => {
					strings.edge(key, Node::Expr(b.lhs), true)?;
					strings.edge(key, Node::Expr(b.rhs), true)?;
				}
				E::Call(call) => match call.call {
					hir::Call::Meta { hash }
						if ByteFunction::named(hash)
							.is_some_and(|function| function != ByteFunction::FromUtf8) =>
					{
						bytes.node(key)?.initialized = true
					}
					hir::Call::Meta { .. } if self.proven_string(id, &mut 1) => {
						strings.node(key)?.initialized = true
					}
					hir::Call::Associated {
						target,
						hash,
						name_hash,
					} if call.args.is_empty() && hash == name_hash => {
						if conversion.contains(&hash) {
							// Without a script method of this name only a string has
							// one, so the call gives a byte string or fails.
							if !self.constants.method_script.closed(hash) {
								bytes.node(key)?.initialized = true;
							}
							conversions.try_push((key, Node::Expr(target)))?;
						}
						if hash == Hash::ident("clone") {
							bytes.edge(key, Node::Expr(target), true)?;
							if !self.constants.method_script.closed(hash) {
								strings.edge(key, Node::Expr(target), true)?;
							}
						}
					}
					_ => {}
				},
				_ => {}
			}
			let (mut lhs, rhs, append) = match kind {
				E::Assign(a) => (a.lhs, Some(a.rhs), false),
				E::Binary(b) if b.op.is_assign() => {
					(b.lhs, None, matches!(b.op, crate::ast::BinOp::AddAssign(_)))
				}
				_ => continue,
			};
			while let E::Group(inner) = self.exprs.get(lhs).kind {
				lhs = inner;
			}
			if let E::Variable(v) = self.exprs.get(lhs).kind {
				let var = Node::Local(v);
				if let Some(value) = rhs {
					bytes.edge(var, Node::Expr(value), false)?;
					strings.edge(var, Node::Expr(value), false)?;
				} else {
					bytes.node(var)?.invalid = true;
					if !append {
						strings.node(var)?.invalid = true;
					}
				}
			}
		}
		let strings = strings.resolve()?;
		for (key, input) in conversions {
			if strings.contains(&input) {
				bytes.node(key)?.initialized = true;
			}
		}
		Ok(Some(
			crate::alloc::Box::try_new(ReceiverFacts {
				strings,
				bytes: bytes.resolve()?,
			})
			.map_err(crate::alloc::Error::from)?,
		))
	}

	#[inline(never)]
	pub(super) fn byte_receiver_call(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		hash: Hash,
		out: u32,
		span: Span,
	) -> Result<bool> {
		use crate::function::methods::ByteMethod;
		let Some(facts) = self.receiver_facts.as_ref() else {
			return Ok(false);
		};
		let receiver = Node::Expr(target);
		let function = if hash == Hash::ident("into_bytes")
			&& call.args.is_empty()
			&& facts.strings.contains(&receiver)
		{
			self.transaction
				.byte_producer(self.context, true)
				.map_err(|e| e.at(self.location(span)))?;
			super::super::code::STRING_INTO_LOCAL_BYTES
		} else if !facts.bytes.contains(&receiver) {
			return Ok(false);
		} else if hash == Hash::ident("push") && call.args.len() == 1 {
			self.emit_push_site(call, target, span)?;
			self.unit_into(out, span)?;
			return Ok(true);
		} else if !call.args.is_empty() {
			return Ok(false);
		} else if hash == Hash::ident("len") || hash == Hash::ident("clone") {
			let value = self.operand(target)?;
			self.emit(
				if hash == Hash::ident("len") {
					Op::Len { out, value }
				} else {
					Op::Clone {
						out,
						value,
						mode: CloneMode::Associated,
					}
				},
				span,
			)?;
			return Ok(true);
		} else if hash == Hash::ident("capacity") {
			ByteMethod::Capacity.known_id()
		} else if hash == Hash::ident("clear") {
			ByteMethod::Clear.known_id()
		} else {
			return Ok(false);
		};
		let slot = self.operand(target)?;
		let (args_start, args_len) = self.function.arguments(&[slot])?;
		self.emit(
			Op::Call {
				out,
				function,
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(true)
	}
}
