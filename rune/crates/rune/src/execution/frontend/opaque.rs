//! Bounded host-value use proof for the checked session envelope. No runtime lookup.
use super::*;
use crate as rune;
use crate::hir;
use crate::runtime::conversion::Conversion as Shape;

const WORK: usize = 2_000_000;
const NODES: usize = 262_144;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Fact {
	Bottom,
	Plain,
	// A synchronous closure whose captures are verified in a separate body.
	Callable,
	Constructor(Hash),
	Exact(Hash),
	// Every element of this file-local container has this native owner.
	Container(Hash),
	Tree(&'static Shape),
	ResultOfNative(Hash),
	NativeResult(Hash, Hash),
	NativeErrorResult(Hash),
	Maybe,
}
impl Fact {
	fn join(self, other: Self) -> Self {
		match (self, other) {
			(Self::Bottom, v) | (v, Self::Bottom) => v,
			(Self::Plain, Self::Plain) => Self::Plain,
			(Self::Callable, Self::Callable) => Self::Callable,
			(Self::Constructor(a), Self::Constructor(b)) if a == b => Self::Constructor(a),
			(Self::Exact(a), Self::Exact(b)) if a == b => Self::Exact(a),
			(Self::Container(a), Self::Container(b)) if a == b => Self::Container(a),
			(Self::ResultOfNative(a), Self::ResultOfNative(b)) if a == b => Self::ResultOfNative(a),
			(Self::Tree(..), b) if self == b => self,
			(Self::NativeResult(..), b) if self == b => self,
			(Self::NativeErrorResult(a), Self::NativeErrorResult(b)) if a == b => {
				Self::NativeErrorResult(a)
			}
			_ => Self::Maybe,
		}
	}
	fn opaque(self) -> bool {
		!matches!(self, Self::Plain | Self::Bottom)
	}
}

/// A binding of the session that this input restores, with the type its value
/// has. The entry refuses to start on a value of another type.
pub(crate) struct Binding {
	pub(crate) name: String,
	/// A native object's type.
	pub(crate) host: Option<Hash>,
	/// The struct or enum of a script value.
	pub(crate) script: Option<Hash>,
}

/// Constructed only by ProgramDomain from its own checked roots.
pub(crate) struct Envelope {
	pub(crate) bindings: Vec<Binding>,
	pub(crate) delta: Vec<String>,
}

/// Transfer along the sole input of a checked call or pattern projection.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Projection {
	#[default]
	Identity,
	Forward(Hash),
	Capture,
	Pack,
	Field(usize),
	Element,
	Invoke,
	Method(Hash),
	Success,
	Error,
}

pub(crate) fn binary_protocol(op: crate::ast::BinOp) -> Option<&'static crate::runtime::Protocol> {
	use crate::{ast::BinOp, runtime::Protocol};
	Some(match op {
		BinOp::Mul(..) => &Protocol::MUL,
		BinOp::Div(..) => &Protocol::DIV,
		BinOp::Rem(..) => &Protocol::REM,
		BinOp::BitAndAssign(..) => &Protocol::BIT_AND_ASSIGN,
		BinOp::BitOrAssign(..) => &Protocol::BIT_OR_ASSIGN,
		BinOp::BitXorAssign(..) => &Protocol::BIT_XOR_ASSIGN,
		BinOp::SubAssign(..) => &Protocol::SUB_ASSIGN,
		BinOp::Add(..) => &Protocol::ADD,
		BinOp::Sub(..) => &Protocol::SUB,
		BinOp::BitAnd(..) => &Protocol::BIT_AND,
		BinOp::BitOr(..) => &Protocol::BIT_OR,
		BinOp::BitXor(..) => &Protocol::BIT_XOR,
		_ => return None,
	})
}

fn typed_plan(context: &Context, key: Hash) -> Option<&'static crate::runtime::conversion::Call> {
	if context.host(key)?.policy != crate::host::InputPolicy::TypedFile {
		return None;
	}
	context.opaque.typed_call(context.lookup_function(key)?)
}

fn shape_fact(shape: &'static Shape) -> Fact {
	match shape {
		Shape::Any(hash, _) => Fact::Exact(*hash),
		c if c.contains_native() => Fact::Tree(c),
		_ => Fact::Plain,
	}
}

fn typed_fact(context: &Context, key: Hash) -> Option<Fact> {
	use crate::runtime::conversion::Conversion as C;
	let shape = typed_plan(context, key)?.output.success()?;
	if let C::Result(ok, err) = shape {
		if [*ok, *err]
			.iter()
			.any(|v| v.contains_native() && !matches!(v, C::Any(..)))
		{
			return Some(Fact::Tree(shape));
		}
	}
	Some(match *shape {
		C::Any(h, _) => Fact::Exact(h),
		C::Result(ok, err) if ok.is_bytes() => match *err {
			C::Any(e, _) => Fact::NativeErrorResult(e),
			_ => Fact::Plain,
		},
		C::Result(ok, err) => match (*ok, *err) {
			(C::Any(h, _), C::Any(e, _)) => Fact::NativeResult(h, e),
			(C::Any(h, _), _) => Fact::ResultOfNative(h),
			(_, C::Any(e, _)) => Fact::NativeErrorResult(e),
			_ => Fact::Plain,
		},
		_ => shape_fact(shape),
	})
}

// The inactive session handler carries no conversions. Read the original
// only after Context::host confirms its identity against the enrollment.
fn direct_native_result(context: &Context, receiver: Hash, name: Hash) -> bool {
	use crate::runtime::conversion::Conversion;
	let key = Hash::associated_function(receiver, name);
	let Some(owner) = context.opaque.methods.get(&key) else {
		return false;
	};
	owner.hash == receiver
		&& context
			.host(key)
			.is_some_and(|b| b.signature.output == crate::host::HostOutputKind::Direct)
		&& context
			.lookup_function(key)
			.and_then(|h| h.conversion())
			.is_some_and(|p| p.output.success() == Some(&Conversion::Any(receiver, owner.id)))
}

impl Projection {
	fn apply(self, input: Fact, context: &Context) -> Fact {
		match (self, input) {
			(Self::Forward(_), value @ (Fact::Plain | Fact::Exact(_) | Fact::Container(_))) => {
				value
			}
			(Self::Identity, value) => value,
			(Self::Capture, Fact::Exact(_) | Fact::Container(_)) => Fact::Callable,
			(Self::Capture, Fact::Plain) | (Self::Invoke, Fact::Callable) => Fact::Plain,
			(Self::Pack, Fact::Exact(owner)) => Fact::Container(owner),
			(Self::Element | Self::Field(_), Fact::Container(owner)) => Fact::Exact(owner),
			(Self::Element, Fact::Tree(Shape::Vector(v))) => shape_fact(v),
			(Self::Field(i), Fact::Tree(Shape::Tuple(fields))) => {
				fields.get(i).map_or(Fact::Maybe, shape_fact)
			}
			(Self::Success, Fact::Tree(Shape::Result(ok, _))) => shape_fact(ok),
			(Self::Error, Fact::Tree(Shape::Result(_, err))) => shape_fact(err),
			(Self::Method(n), Fact::Tree(Shape::Option(v))) if n == Hash::ident("unwrap") => {
				shape_fact(v)
			}
			(Self::Method(n), Fact::Tree(Shape::Vector(_))) if n == Hash::ident("len") => {
				Fact::Plain
			}
			(Self::Pack | Self::Field(_) | Self::Element, Fact::Plain) => Fact::Plain,
			(_, Fact::Bottom) => Fact::Bottom,
			(Self::Method(name), Fact::Exact(receiver))
				if let Some(native) = context
					.opaque
					.producer_outputs
					.get(&Hash::associated_function(receiver, name)) =>
			{
				Fact::ResultOfNative(native.hash)
			}
			(Self::Invoke, Fact::Constructor(key)) => context
				.opaque
				.factories
				.get(&key)
				.map_or(Fact::Maybe, |t| Fact::ResultOfNative(t.hash)),
			(Self::Invoke, Fact::Plain) => Fact::Plain,
			(Self::Invoke, _) => Fact::Maybe,
			(Self::Method(name), Fact::ResultOfNative(hash)) if name == Hash::ident("unwrap") => {
				Fact::Exact(hash)
			}
			(Self::Method(name), Fact::Exact(receiver))
				if let Some(fact) =
					typed_fact(context, Hash::associated_function(receiver, name)) =>
			{
				fact
			}
			(Self::Success, Fact::NativeResult(hash, _)) => Fact::Exact(hash),
			(Self::Error, Fact::NativeResult(_, hash)) => Fact::Exact(hash),
			(Self::Success, Fact::ResultOfNative(hash)) => Fact::Exact(hash),
			(Self::Error, Fact::ResultOfNative(_)) => Fact::Plain,
			(Self::Method(name), Fact::Exact(receiver))
				if context
					.host(Hash::associated_function(receiver, name))
					.and_then(|b| b.signature.file_method_argument())
					== Some(crate::host::HostType::Bool) =>
			{
				Fact::Exact(receiver)
			}
			(Self::Method(name), Fact::Exact(receiver))
				if direct_native_result(context, receiver, name) =>
			{
				Fact::Exact(receiver)
			}
			(Self::Method(name), Fact::Exact(receiver)) => context
				.opaque
				.method_errors
				.get(&Hash::associated_function(receiver, name))
				.map_or(Fact::Plain, |native| Fact::NativeErrorResult(native.hash)),
			(Self::Method(_), Fact::Plain) => Fact::Plain,
			(Self::Method(_), _) => Fact::Maybe,
			(Self::Success, Fact::NativeErrorResult(_)) => Fact::Plain,
			(Self::Error, Fact::NativeErrorResult(hash)) => Fact::Exact(hash),
			(Self::Pack | Self::Field(_) | Self::Element | Self::Capture | Self::Forward(_), _) => {
				Fact::Maybe
			}
			(_, value) => value,
		}
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypedUse {
	Try,
	Match,
}

struct Node {
	seed: Fact,
	edges: Vec<usize>,
	unwrapped: bool,
	projection: Projection,
	typed_use: Option<TypedUse>,
}
pub(crate) struct Proof {
	facts: Vec<Fact>,
	returned_delta: Option<hir::ExprId>,
}
impl Proof {
	/// The validated entry delta identifies bindings needed after this input.
	/// Only a new move-block site pays this lookup; ordinary inputs allocate
	/// no extra binding map and perform no additional walk.
	pub(crate) fn returned_binding<'hir>(
		&self,
		exprs: &hir::Exprs<'hir>,
		variable: hir::Variable,
	) -> Option<&'hir str> {
		let hir::ExprKind::Object(object) = exprs.get(self.returned_delta?).kind else {
			return None;
		};
		object.assignments.iter().find_map(|field| {
			matches!(exprs.get(field.assign).kind, hir::ExprKind::Variable(v) if v == variable)
				.then_some(field.key.1)
		})
	}
	pub(crate) fn retained_capture(
		&self,
		exprs: &hir::Exprs<'_>,
		captures: &[hir::Variable],
	) -> Result<Option<hir::Variable>> {
		let Some(delta) = self.returned_delta else {
			return Ok(None);
		};
		if captures.is_empty() {
			return Ok(None);
		}
		let hir::ExprKind::Object(object) = exprs.get(delta).kind else {
			return Ok(None);
		};
		let mut captured = crate::alloc::HashSet::new();
		for &variable in captures {
			captured.try_insert(variable)?;
		}
		Ok(object.assignments.iter().find_map(|field| {
			if let hir::ExprKind::Variable(v) = exprs.get(field.assign).kind {
				captured.contains(&v).then_some(v)
			} else {
				None
			}
		}))
	}

	pub(crate) fn is_plain(&self, id: hir::ExprId) -> bool {
		self.facts.get(id.index()) == Some(&Fact::Plain)
	}

	pub(crate) fn exact(&self, id: hir::ExprId) -> Option<Hash> {
		match self.facts.get(id.index()).copied().unwrap_or(Fact::Plain) {
			Fact::Exact(hash) => Some(hash),
			_ => None,
		}
	}
}
fn refusal(kind: Refusal) -> Error {
	Error::refused(kind)
}
fn limit() -> Error {
	refusal(Refusal::OpaqueProofLimit)
}
fn simple(pat: &hir::Pat<'_>) -> Option<hir::Variable> {
	match pat.kind {
		hir::PatKind::Path(hir::PatPathKind::Ident { variable, .. }) => Some(*variable),
		_ => None,
	}
}

fn result_arm(branch: &hir::ExprMatchBranch<'_>) -> Option<(Projection, Option<hir::Variable>)> {
	let hir::PatKind::Sequence(sequence) = branch.pat.pat.kind else {
		return None;
	};
	let hir::PatSequenceKind::Type { hash, variant_hash } = sequence.kind else {
		return None;
	};
	let [inner] = sequence.items else { return None };
	if branch.condition.is_some() || hash != crate::hash_in!(crate, ::std::result::Result) {
		return None;
	}
	let projection = if variant_hash == crate::hash_in!(crate, ::std::result::Result::Ok) {
		Projection::Success
	} else if variant_hash == crate::hash_in!(crate, ::std::result::Result::Err) {
		Projection::Error
	} else {
		return None;
	};
	let variable = simple(inner);
	(variable.is_some() || matches!(inner.kind, hir::PatKind::Ignore))
		.then_some((projection, variable))
}

// Only the immediately enclosing function can provide capture evidence.
// The child consumes the entire ordered list once. Hash, owner and HIR
// variable order must all match, and no evidence may survive sealing.
pub(super) struct Capture {
	pub owner: Hash,
	pub values: Vec<(hir::Variable, Fact)>,
}

#[derive(Default)]
pub(super) struct FileProofs {
	pub captures: crate::hash::Map<Capture>,
	pub identities: crate::hash::Map<()>,
	pub forwards: Vec<(Hash, Location)>,
}

// This intentionally inspects the whole body, including statements. A
// helper with a side effect followed by its argument is not an identity.
pub(super) fn identity(item: &hir::ItemFn<'_>, exprs: &hir::Exprs<'_>) -> bool {
	let [hir::FnArg::Pat(arg)] = item.args else {
		return false;
	};
	let Some(value) = item.body.value else {
		return false;
	};
	item.body.statements.is_empty()
		&& item.body.label.is_none()
		&& matches!(exprs.get(value).kind, hir::ExprKind::Variable(v) if simple(&arg.pat) == Some(v))
}

pub(super) struct Analysis<'a, 'hir> {
	pub owner: Hash,
	pub closures: &'a [(Hash, hir::ExprClosure<'hir>)],
	pub files: &'a mut FileProofs,
	pub function_at: Location,
	pub incoming: Option<Capture>,
	pub missing: Option<Hash>,
}

/// A secondary body shares the arena of the item which created it, but
/// never its authority. Build this map only for a potential host use.
#[derive(Default)]
pub(super) struct Body {
	owned: Vec<bool>,
	work: usize,
}

impl Body {
	#[cold]
	fn collect(
		&mut self,
		exprs: &hir::Exprs<'_>,
		item: &hir::ItemFn<'_>,
		bounded: bool,
	) -> Result<()> {
		if !self.owned.is_empty() {
			return Ok(());
		}
		for _ in exprs.expressions() {
			if bounded && self.owned.len() >= NODES {
				return Err(limit());
			}
			self.owned.try_push(false)?;
		}
		let mut pending = Vec::new();
		super::super::hir_walk::block(&item.body, &mut pending)?;
		while let Some(id) = pending.pop() {
			self.work += 1;
			if bounded && self.work > WORK {
				return Err(limit());
			}
			if self.owned[id.index()] {
				continue;
			}
			self.owned[id.index()] = true;
			super::super::hir_walk::children(exprs.get(id).kind, &mut pending)?;
			if bounded && pending.len() > NODES {
				return Err(limit());
			}
		}
		Ok(())
	}

	pub(super) fn contains(
		&mut self,
		exprs: &hir::Exprs<'_>,
		item: &hir::ItemFn<'_>,
		index: usize,
	) -> Result<bool> {
		self.collect(exprs, item, true)?;
		Ok(self.owned[index])
	}
}

struct Builder<'a, 'hir> {
	exprs: &'a hir::Exprs<'hir>,
	context: &'a Context,
	owned: Vec<bool>,
	nodes: Vec<Node>,
	variables: crate::alloc::HashMap<hir::Variable, usize>,
	bounded: bool,
	work: usize,
	restores: Vec<(hir::ExprId, Fact)>,
	state_uses: Vec<bool>,
	restored: Vec<bool>,
	state: Option<hir::Variable>,
	envelope: Option<(hir::ExprId, hir::ExprId)>,
}
impl Builder<'_, '_> {
	fn charge(&mut self, n: usize) -> Result<()> {
		if !self.bounded {
			return Ok(());
		}
		self.work = self.work.checked_add(n).ok_or_else(limit)?;
		if self.work > WORK {
			return Err(limit());
		}
		Ok(())
	}
	fn node(&mut self, seed: Fact) -> Result<usize> {
		if self.nodes.len() >= NODES {
			return Err(limit());
		}
		let id = self.nodes.len();
		self.nodes.try_push(Node {
			seed,
			edges: Vec::new(),
			unwrapped: false,
			projection: Projection::Identity,
			typed_use: None,
		})?;
		Ok(id)
	}
	fn edge(&mut self, to: usize, from: usize) -> Result<()> {
		self.charge(1)?;
		self.nodes[to].edges.try_push(from)?;
		Ok(())
	}
	fn variable(&mut self, variable: hir::Variable) -> Result<usize> {
		self.charge(1)?;
		if let Some(id) = self.variables.get(&variable) {
			return Ok(*id);
		}
		let id = self.node(Fact::Bottom)?;
		self.variables.try_insert(variable, id)?;
		Ok(id)
	}
	fn local(&mut self, pat: &hir::PatBinding<'_>, rhs: hir::ExprId) -> Result<()> {
		for variable in pat.names {
			let node = self.variable(*variable)?;
			self.edge(node, rhs.index())?;
		}
		Ok(())
	}
	fn block(&mut self, block: &hir::Block<'_>) -> Result<()> {
		for stmt in block.statements {
			if let hir::Stmt::Local(local) = stmt {
				self.local(&local.pat, local.expr)?;
			}
		}
		Ok(())
	}
	fn condition(&mut self, c: &hir::Condition<'_>) -> Result<()> {
		if let hir::Condition::ExprLet(local) = c {
			self.local(&local.pat, local.expr)?;
		}
		Ok(())
	}
	fn tail(&mut self, node: usize, block: &hir::Block<'_>) -> Result<()> {
		self.block(block)?;
		if block.label.is_some() {
			self.nodes[node].seed = Fact::Plain;
		}
		if let Some(value) = block.value {
			self.edge(node, value.index())?;
		} else {
			self.nodes[node].seed = Fact::Plain;
		}
		Ok(())
	}
	fn envelope(&mut self, item: &hir::ItemFn<'_>, contract: &Envelope) -> Result<()> {
		let fail = || refusal(Refusal::OpaqueEnvelope);
		let [hir::FnArg::Pat(arg)] = item.args else {
			return Err(fail());
		};
		let state = simple(&arg.pat).ok_or_else(fail)?;
		self.state = Some(state);
		if item.body.label.is_some() || item.body.statements.len() < contract.bindings.len() + 1 {
			return Err(fail());
		}
		for (stmt, binding) in item.body.statements.iter().zip(&contract.bindings) {
			let name = &binding.name;
			let hir::Stmt::Local(local) = stmt else {
				return Err(fail());
			};
			if !matches!(local.pat.pat.kind, hir::PatKind::Path(hir::PatPathKind::Ident { name:hir::Name::Str(n),.. }) if *n == name.as_str())
			{
				return Err(fail());
			}
			let hir::ExprKind::Index(index) = self.exprs.get(local.expr).kind else {
				return Err(fail());
			};
			if !matches!(self.exprs.get(index.target).kind, hir::ExprKind::Variable(v) if v == state)
				|| !matches!(self.exprs.get(index.index).kind, hir::ExprKind::Lit(hir::Lit::Str(n)) if n == name.as_str())
			{
				return Err(fail());
			}
			self.restores
				.try_push((local.expr, binding.host.map_or(Fact::Plain, Fact::Exact)))?;
			self.state_uses[index.target.index()] = true;
			self.restored[local.expr.index()] = true;
		}
		let pair = item.body.value.ok_or_else(fail)?;
		let hir::ExprKind::Tuple(seq) = self.exprs.get(pair).kind else {
			return Err(fail());
		};
		let [delta, result] = seq.items else {
			return Err(fail());
		};
		let hir::ExprKind::Object(object) = self.exprs.get(*delta).kind else {
			return Err(fail());
		};
		if !matches!(object.kind, hir::ExprObjectKind::Anonymous)
			|| object.assignments.len() != contract.delta.len()
		{
			return Err(fail());
		}
		for (field, name) in object.assignments.iter().zip(&contract.delta) {
			if field.key.1 != name.as_str()
				|| !matches!(
					self.exprs.get(field.assign).kind,
					hir::ExprKind::Variable(_)
				) {
				return Err(fail());
			}
		}
		// The result is the final local, not an arbitrary second expression that
		// can use the state record or smuggle another unchecked envelope.
		let Some(hir::Stmt::Local(last)) = item.body.statements.last() else {
			return Err(fail());
		};
		if !matches!(self.exprs.get(*result).kind,hir::ExprKind::Variable(v) if Some(v) == simple(&last.pat.pat))
		{
			return Err(fail());
		}
		self.envelope = Some((pair, *delta));
		Ok(())
	}
	fn factory_fact(&self, call: hir::Call) -> Fact {
		let hir::Call::Meta { hash } = call else {
			return Fact::Plain;
		};
		if let Some(fact) = typed_fact(self.context, hash) {
			return fact;
		}
		let Some(native) = self.context.opaque.factories.get(&hash) else {
			return Fact::Plain;
		};
		if self.context.host(hash).is_some_and(|binding| {
			binding.signature.output == crate::host::HostOutputKind::OpaqueResultString
		}) {
			Fact::ResultOfNative(native.hash)
		} else {
			Fact::Exact(native.hash)
		}
	}

	fn typed_factory(&self, id: hir::ExprId) -> bool {
		matches!(self.exprs.get(id).kind,hir::ExprKind::Call(c) if matches!(c.call,hir::Call::Meta{hash} if typed_plan(self.context,hash).is_some()))
	}

	fn direct_method(&self, id: hir::ExprId) -> bool {
		matches!(self.exprs.get(id).kind, hir::ExprKind::Call(c) if matches!(c.call, hir::Call::Associated { .. }))
			|| matches!(self.exprs.get(id).kind,hir::ExprKind::Binary(b) if binary_protocol(b.op).is_some())
	}

	fn direct_protocol(&self, owner: Hash, protocol: &'static crate::runtime::Protocol) -> bool {
		let key = Hash::associated_function(owner, protocol);
		self.context
			.opaque
			.methods
			.get(&key)
			.is_some_and(|t| t.hash == owner)
			&& self
				.context
				.host(key)
				.is_some_and(|b| b.signature.output == crate::host::HostOutputKind::Direct)
	}

	fn shape_factory(&self, hash: Hash) -> bool {
		self.context
			.host(hash)
			.is_some_and(|b| b.policy == crate::host::InputPolicy::FileShape)
	}

	fn direct_shape(&self, expr: &hir::Expr<'_>) -> bool {
		matches!(expr.kind, hir::ExprKind::Call(call)
			if matches!(call.call, hir::Call::Meta { hash } if self.shape_factory(hash)))
	}

	/// Only a resolved, exhaustive Ok/Err pair directly consuming a checked
	/// call can reveal a native payload. Guards and nested patterns
	/// retain the ordinary pattern checks.
	fn match_projections(&mut self, m: &hir::ExprMatch<'_>) -> Result<bool> {
		if !self.direct_method(m.expr)
			&& !self.direct_shape(self.exprs.get(m.expr))
			&& !self.typed_factory(m.expr)
		{
			return Ok(false);
		}
		let [first, second] = m.branches else {
			return Ok(false);
		};
		let (Some(a), Some(b)) = (result_arm(first), result_arm(second)) else {
			return Ok(false);
		};
		if a.0 == b.0 {
			return Ok(false);
		}
		for (kind, variable) in [a, b] {
			if let Some(variable) = variable {
				let projection = self.node(Fact::Bottom)?;
				self.nodes[projection].projection = kind;
				self.edge(projection, m.expr.index())?;
				let binding = self.variable(variable)?;
				self.edge(binding, projection)?;
			}
		}
		self.nodes[m.expr.index()].typed_use = Some(TypedUse::Match);
		Ok(true)
	}

	fn graph(&mut self, item: &hir::ItemFn<'_>, file: bool) -> Result<()> {
		self.block(&item.body)?;
		for arg in item.args {
			let hir::FnArg::Pat(arg) = arg;
			for v in arg.names {
				let node = self.variable(*v)?;
				self.nodes[node].seed = Fact::Plain;
			}
		}
		for (i, expr) in self.exprs.expressions().enumerate() {
			if !self.owned[i] {
				self.nodes[i].seed = Fact::Plain;
				continue;
			}
			self.charge(1)?;
			use hir::ExprKind as E;
			match expr.kind {
				E::Variable(v) => {
					let n = self.variable(v)?;
					self.edge(i, n)?;
				}
				E::Group(v) | E::Await(v) => self.edge(i, v.index())?,
				E::Fn(hash) if self.shape_factory(hash) => {
					self.nodes[i].seed = Fact::Constructor(hash);
				}
				E::Try(v) => {
					if let E::Call(call) = self.exprs.get(v).kind {
						if let Fact::ResultOfNative(hash) = self.factory_fact(call.call) {
							self.nodes[v.index()].unwrapped = true;
							self.nodes[i].seed = Fact::Exact(hash);
							continue;
						}
					}
					let mut inner = v;
					while let E::Group(child) = self.exprs.get(inner).kind {
						self.charge(1)?;
						inner = child;
					}
					if self.direct_method(inner)
						|| self.typed_factory(inner)
						|| matches!(self.exprs.get(v).kind, E::Call(call) if matches!(call.call, hir::Call::Var{..} | hir::Call::Expr{..}))
					{
						let mut at = v;
						loop {
							self.nodes[at.index()].typed_use = Some(TypedUse::Try);
							let E::Group(next) = self.exprs.get(at).kind else {
								break;
							};
							at = next;
						}
						self.nodes[i].projection = Projection::Success;
					}
					self.edge(i, v.index())?;
				}
				E::Return(Some(v)) | E::Yield(Some(v)) => self.edge(i, v.index())?,
				E::Assign(a) => {
					if let E::Variable(v) = self.exprs.get(a.lhs).kind {
						let n = self.variable(v)?;
						self.edge(n, a.rhs.index())?;
					}
					self.nodes[i].seed = Fact::Plain;
				}
				E::Block(b) => self.tail(i, b)?,
				E::If(c) => {
					for b in c.branches {
						self.condition(b.condition)?;
						self.tail(i, &b.block)?;
					}
					if let Some(b) = c.fallback {
						self.tail(i, b)?;
					} else {
						self.nodes[i].seed = Fact::Plain;
					}
				}
				E::Match(m) => {
					let projected = self.match_projections(m)?;
					for b in m.branches {
						if !projected {
							self.local(&b.pat, m.expr)?;
						}
						self.edge(i, b.body.index())?;
					}
				}
				E::Loop(l) => {
					if let Some(c) = l.condition {
						self.condition(c)?;
					}
					self.block(&l.body)?;
					self.nodes[i].seed = Fact::Plain;
				}
				E::For(f) => {
					self.local(&f.binding, f.iter)?;
					self.block(&f.body)?;
					self.nodes[i].seed = Fact::Plain;
				}
				E::CallClosure(c) if file && !c.captures.is_empty() => {
					self.nodes[i].projection = Projection::Capture;
					for &var in c.captures {
						let node = self.variable(var)?;
						self.edge(i, node)?;
					}
				}
				E::Call(c) => match c.call {
					hir::Call::Meta { hash }
						if hash == crate::hash_in!(crate, ::std::clone::clone)
							&& c.args.len() == 1 =>
					{
						self.edge(i, c.args[0].index())?;
					}
					hir::Call::Meta { hash }
						if file
							&& c.args.len() == 1
							&& self.context.lookup_function(hash).is_none()
							&& !self.context.opaque.factories.contains_key(&hash)
							&& hash != Hash::type_hash(["main"]) =>
					{
						// Provisional until all source bodies have been observed.
						self.nodes[i].projection = Projection::Forward(hash);
						self.edge(i, c.args[0].index())?;
					}
					hir::Call::Var { name } => {
						let n = self.variable(name)?;
						self.nodes[i].projection = Projection::Invoke;
						self.edge(i, n)?;
					}
					hir::Call::Expr { expr } => {
						self.nodes[i].projection = Projection::Invoke;
						self.edge(i, expr.index())?;
					}
					hir::Call::Associated {
						target,
						hash,
						name_hash,
						..
					} => {
						if hash == name_hash
							&& hash == Hash::ident("unwrap")
							&& c.args.is_empty()
							&& self.direct_shape(self.exprs.get(target))
						{
							self.nodes[target.index()].unwrapped = true;
						}
						self.nodes[i].projection = Projection::Method(hash);
						self.edge(i, target.index())?;
					}
					_ => self.nodes[i].seed = self.factory_fact(c.call),
				},
				E::Binary(b) if file && binary_protocol(b.op).is_some() => {
					self.nodes[i].projection =
						Projection::Method(binary_protocol(b.op).unwrap().hash);
					self.edge(i, b.lhs.index())?;
				}
				E::Index(x)
					if file
						&& matches!(
							self.exprs.get(x.index).kind,
							E::Lit(hir::Lit::Signed(_) | hir::Lit::Unsigned(_))
						) =>
				{
					self.nodes[i].projection = Projection::Element;
					self.edge(i, x.target.index())?;
				}
				E::FieldAccess(f)
					if file
						&& matches!(
							f.expr_field,
							hir::ExprField::Index(_) | hir::ExprField::Ident(_)
						) =>
				{
					self.nodes[i].projection = match f.expr_field {
						hir::ExprField::Index(index) => Projection::Field(index),
						_ => Projection::Element,
					};
					self.edge(i, f.expr.index())?;
				}
				E::Tuple(s) | E::Vec(s) => {
					if file && !s.items.is_empty() {
						self.nodes[i].projection = Projection::Pack;
					} else {
						self.nodes[i].seed = Fact::Plain;
					}
					for v in s.items {
						self.edge(i, v.index())?;
					}
				}
				E::Object(o) => {
					if file
						&& !o.assignments.is_empty()
						&& matches!(o.kind, hir::ExprObjectKind::Anonymous)
					{
						self.nodes[i].projection = Projection::Pack;
					} else {
						self.nodes[i].seed = Fact::Plain;
					}
					for a in o.assignments {
						self.edge(i, a.assign.index())?;
					}
				}
				E::Break(b) => {
					if let Some(v) = b.expr {
						self.edge(i, v.index())?;
					} else {
						self.nodes[i].seed = Fact::Plain;
					}
				}
				// Other host projections are refused below. Restored state
				// reads are seeded separately.
				_ => self.nodes[i].seed = Fact::Plain,
			}
		}
		for (id, fact) in &self.restores {
			self.nodes[id.index()].seed = *fact;
			self.nodes[id.index()].edges.clear();
		}
		Ok(())
	}
	fn solve(&mut self) -> Result<Vec<Fact>> {
		let mut facts = Vec::try_with_capacity(self.nodes.len())?;
		let mut reverse = Vec::try_with_capacity(self.nodes.len())?;
		let mut pending = Vec::new();
		for (i, n) in self.nodes.iter().enumerate() {
			facts.try_push(n.seed)?;
			reverse.try_push(Vec::new())?;
			if n.seed != Fact::Bottom {
				pending.try_push(i)?;
			}
		}
		for (to, node) in self.nodes.iter().enumerate() {
			for &from in &node.edges {
				reverse[from].try_push(to)?;
			}
		}
		// Each fact rises at most twice. Propagate only the new fact along
		// reverse edges instead of rescanning the whole graph each round.
		loop {
			while let Some(from) = pending.pop() {
				self.charge(reverse[from].len() + 1)?;
				for &to in &reverse[from] {
					let next =
						facts[to].join(self.nodes[to].projection.apply(facts[from], self.context));
					if next != facts[to] {
						facts[to] = next;
						pending.try_push(to)?;
					}
				}
			}
			// An unseeded cycle does not establish a native identity. Treat it
			// as unknown and propagate that uncertainty to its dependants too.
			for (i, fact) in facts.iter_mut().enumerate() {
				if *fact == Fact::Bottom {
					*fact = Fact::Maybe;
					pending.try_push(i)?;
				}
			}
			if pending.is_empty() {
				break;
			}
		}
		Ok(facts)
	}
	fn has_checked_native(&self, ty: Hash) -> bool {
		let Some(registered) = self.context.opaque.types.get(&ty) else {
			return false;
		};
		self.context
			.lookup_function(registered.witness_key)
			.is_some_and(|handler| handler.same_allocation(&registered.witness))
	}

	// Names producers and two-borrow methods with a distinct output support a
	// direct, exhaustive match on Result<native, String>.
	fn matchable_file_result(&self, expr: &hir::Expr<'_>, facts: &[Fact]) -> bool {
		let hir::ExprKind::Call(call) = expr.kind else {
			return false;
		};
		let hir::Call::Associated { target, hash, .. } = call.call else {
			return false;
		};
		let Some(Fact::Exact(receiver)) = facts.get(target.index()) else {
			return false;
		};
		let key = Hash::associated_function(*receiver, hash);
		if typed_plan(self.context, key).is_some() {
			return true;
		}
		match self
			.context
			.host(key)
			.and_then(|b| b.signature.file_method_argument())
		{
			Some(crate::host::HostType::OwnedTreeInput) => true,
			Some(crate::host::HostType::OpaqueShared) => self
				.context
				.opaque
				.producer_inputs
				.get(&key)
				.zip(self.context.opaque.producer_outputs.get(&key))
				.is_some_and(|(a, u)| a.hash != u.hash),
			_ => false,
		}
	}

	fn validate(
		&self,
		item: &hir::ItemFn<'_>,
		facts: &[Fact],
		is_entry: bool,
		file_main: bool,
		analysis: &mut Analysis<'_, '_>,
	) -> Result<()> {
		let host = |id: hir::ExprId| facts.get(id.index()).is_some_and(|f| f.opaque());
		let variable = |v: hir::Variable| {
			!facts.is_empty() && self.variables.get(&v).is_none_or(|i| facts[*i].opaque())
		};
		let fail = |span: Span, kind| {
			refusal(kind).at(Location {
				source: 0,
				revision: 0,
				start: span.start.0,
				end: span.end.0,
			})
		};
		let plain = |id, span, kind| {
			if host(id) {
				Err(fail(span, kind))
			} else {
				Ok(())
			}
		};
		let local = |p: &hir::PatBinding<'_>, id, span| {
			if host(id) && simple(&p.pat).is_none() && !matches!(p.pat.kind, hir::PatKind::Ignore) {
				Err(fail(span, Refusal::OpaquePattern))
			} else {
				Ok(())
			}
		};
		let condition = |c: &hir::Condition<'_>| match c {
			hir::Condition::Expr(span, id) => plain(*id, *span, Refusal::OpaqueOperation),
			hir::Condition::ExprLet(l) => plain(l.expr, l.pat.pat.span, Refusal::OpaquePattern),
		};
		let block = |b: &hir::Block<'_>| -> Result<()> {
			for s in b.statements {
				if let hir::Stmt::Local(l) = s {
					local(&l.pat, l.expr, l.span)?;
				}
			}
			Ok(())
		};
		block(&item.body)?;
		let mut capture_work = WORK.saturating_sub(self.work);
		if !is_entry {
			if let Some(v) = item.body.value {
				plain(v, self.exprs.get(v).span, Refusal::OpaqueReturn)?;
			}
		}
		for (i, e) in self.exprs.expressions().enumerate() {
			if !self.owned[i] {
				continue;
			}
			// The opaque Result must be consumed directly at its checked site.
			if matches!(facts.get(i), Some(Fact::ResultOfNative(_)))
				&& !self.nodes[i].unwrapped
				&& self.nodes[i].typed_use != Some(TypedUse::Try)
				&& !(file_main
					&& self.nodes[i].typed_use == Some(TypedUse::Match)
					&& (self.direct_shape(e)
						|| matches!(e.kind,hir::ExprKind::Call(c) if matches!(c.call,hir::Call::Meta{hash} if typed_plan(self.context,hash).is_some()))
						|| self.matchable_file_result(e, facts)))
			{
				return Err(fail(e.span, Refusal::OpaqueOperation));
			}
			if let Some(Fact::Tree(Shape::Result(_, err))) = facts.get(i) {
				let rendered = match err {
					Shape::Any(h, _) => {
						analysis.owner == Hash::type_hash(["main"])
							&& self
								.context
								.opaque
								.types
								.get(h)
								.is_some_and(|r| r.descriptor.display.is_some())
					}
					_ => !err.contains_native(),
				};
				if !file_main
					|| !(self.nodes[i].typed_use == Some(TypedUse::Match)
						|| rendered && self.nodes[i].typed_use == Some(TypedUse::Try))
				{
					return Err(fail(e.span, Refusal::OpaqueOperation));
				}
			}
			if let Some(Fact::NativeErrorResult(error) | Fact::NativeResult(_, error)) =
				facts.get(i)
			{
				let use_site = self.nodes[i].typed_use;
				// Only the public FILE entry renders an escaping Err. A helper
				// could otherwise pass an untracked native value to its caller.
				let rendered = file_main
					&& self.context.opaque.file_dispatch
					&& analysis.owner == Hash::type_hash(["main"])
					&& self
						.context
						.opaque
						.types
						.get(error)
						.is_some_and(|r| r.descriptor.display.is_some());
				if !(use_site == Some(TypedUse::Match)
					|| (is_entry || rendered) && use_site == Some(TypedUse::Try))
				{
					return Err(fail(e.span, Refusal::OpaqueOperation));
				}
				if !self.has_checked_native(*error) {
					return Err(fail(e.span, Refusal::OpaqueReceiver));
				}
			}
			use hir::ExprKind as E;
			let p = |id, kind| plain(id, e.span, kind);
			match e.kind {
				E::Variable(v) if Some(v) == self.state => {
					if !self.state_uses[i] {
						return Err(fail(e.span, Refusal::OpaqueEnvelope));
					}
				}
				E::Fn(hash) if file_main && self.shape_factory(hash) => {
					let native = self
						.context
						.opaque
						.factories
						.get(&hash)
						.ok_or_else(|| fail(e.span, Refusal::OpaqueReceiver))?;
					if !self.has_checked_native(native.hash) {
						return Err(fail(e.span, Refusal::OpaqueReceiver));
					}
				}
				E::Fn(hash)
					if hash == Hash::type_hash(["main"])
						|| self.context.opaque.factories.contains_key(&hash)
						|| self.context.opaque.methods.contains_key(&hash) =>
				{
					return Err(fail(e.span, Refusal::OpaqueIngress));
				}
				E::Call(c) => {
					if matches!(c.call, hir::Call::Meta { hash } if self.context.opaque.producer_outputs.contains_key(&hash))
					{
						return Err(fail(e.span, Refusal::OpaqueReceiver));
					}
					let introduced = match c.call {
						hir::Call::Meta { hash } => {
							if !file_main
								&& self.context.host(hash).is_some_and(|b| {
									b.signature.output == crate::host::HostOutputKind::Direct
										|| b.policy == crate::host::InputPolicy::FileShape
								}) {
								return Err(fail(e.span, Refusal::OpaqueEntry));
							}
							let factory = self.context.opaque.factories.get(&hash);
							if !c.args.is_empty()
								&& factory
									.and_then(|ty| self.context.opaque.types.get(&ty.hash))
									.is_some_and(|r| r.descriptor.display.is_none())
								&& self
									.context
									.host(hash)
									.is_some_and(|b| b.signature.arity == 0)
							{
								return Err(fail(e.span, Refusal::Arity));
							}
							factory.map(|t| t.hash)
						}
						hir::Call::Associated { target, .. } => {
							match facts.get(target.index()).copied().unwrap_or(Fact::Plain) {
								Fact::Exact(h) => Some(h),
								_ => None,
							}
						}
						_ => None,
					};
					if introduced.is_some_and(|ty| !self.has_checked_native(ty)) {
						return Err(fail(e.span, Refusal::OpaqueReceiver));
					}
					let mut typed_args = match c.call {
						hir::Call::Meta { hash } => {
							typed_plan(self.context, hash).map(|plan| plan.arguments)
						}
						_ => None,
					};
					let mut pair_argument = None;
					if let hir::Call::Associated {
						target,
						hash,
						name_hash,
						..
					} = c.call
					{
						if file_main
							&& hash == name_hash
							&& hash == Hash::ident("unwrap")
							&& c.args.is_empty()
							&& self.direct_shape(self.exprs.get(target))
						{
							continue;
						}
						if file_main
							&& hash == name_hash
							&& c.args.is_empty()
							&& (hash == Hash::ident("unwrap")
								&& matches!(
									facts.get(target.index()),
									Some(Fact::Tree(Shape::Option(_)))
								)
								|| hash == Hash::ident("len")
									&& matches!(
										facts.get(target.index()),
										Some(Fact::Tree(Shape::Vector(_)))
									)) {
							continue;
						}
						if host(target) {
							let Fact::Exact(ty) = facts[target.index()] else {
								return Err(fail(e.span, Refusal::OpaqueReceiver));
							};
							let key = Hash::associated_function(ty, hash);
							typed_args = typed_plan(self.context, key)
								.and_then(|plan| plan.arguments.get(1..));
							// Fixed inline families can register direct calls without
							// late dispatch. Both know the registered method name.
							// The installed ABI only promises a receiver refusal.
							if file_main
								&& (self.context.opaque.file_dispatch
									|| self
										.context
										.opaque
										.types
										.get(&ty)
										.is_some_and(|r| r.descriptor.inline.is_some()))
								&& hash == name_hash
								&& !self.context.opaque.methods.contains_key(&key)
								&& !self.context.opaque.factories.contains_key(&key)
								&& self.context.lookup_function(key).is_some()
							{
								analysis.missing = Some(key);
								return Err(fail(e.span, Refusal::Native));
							}
							let arity = match self.context.opaque.producer_outputs.get(&key) {
								Some(output) if self.has_checked_native(output.hash) => {
									if self.context.opaque.file_unary.contains_key(&key) {
										if !file_main {
											return Err(fail(e.span, Refusal::OpaqueEntry));
										}
										0
									} else if let Some(argument) = self
										.context
										.host(key)
										.and_then(|b| b.signature.file_method_argument())
									{
										if !file_main {
											return Err(fail(e.span, Refusal::OpaqueEntry));
										}
										if argument == crate::host::HostType::OpaqueShared {
											pair_argument = Some(
												self.context
													.opaque
													.producer_inputs
													.get(&key)
													.ok_or_else(|| {
														fail(e.span, Refusal::OpaqueArgument)
													})?,
											);
										}
										1
									} else {
										2
									}
								}
								Some(_) => return Err(fail(e.span, Refusal::OpaqueReceiver)),
								None if let Some(binding) =
									self.context.host(key).filter(|b| {
										b.signature.output == crate::host::HostOutputKind::Direct
									}) =>
								{
									if !file_main {
										return Err(fail(e.span, Refusal::OpaqueEntry));
									}
									usize::from(binding.signature.arity)
										.checked_sub(1)
										.ok_or_else(|| fail(e.span, Refusal::Arity))?
								}
								None if self
									.context
									.host(key)
									.and_then(|b| b.signature.file_method_argument())
									== Some(crate::host::HostType::Bool) =>
								{
									if !file_main {
										return Err(fail(e.span, Refusal::OpaqueEntry));
									}
									1
								}
								None => 0,
							};
							if hash != name_hash
								|| c.args.len() != arity
								|| !self
									.context
									.opaque
									.methods
									.get(&key)
									.is_some_and(|t| t.hash == ty)
							{
								return Err(fail(e.span, Refusal::OpaqueReceiver));
							}
						}
					}
					if file_main
						&& matches!(c.call,hir::Call::Meta{hash} if hash==crate::hash_in!(crate,::std::ops::eq))
						&& c.args.len() == 2
						&& matches!(facts.get(c.args[0].index()),Some(Fact::Exact(h)) if facts.get(c.args[1].index())==Some(&Fact::Exact(*h)) && self.direct_protocol(*h,&crate::runtime::Protocol::EQ))
					{
						continue;
					}
					if file_main
						&& matches!(c.call, hir::Call::Meta{hash} if hash == crate::hash_in!(crate, ::std::clone::clone))
						&& c.args.len() == 1
						&& matches!(facts.get(c.args[0].index()),Some(Fact::Exact(owner)) if self.direct_protocol(*owner, &crate::runtime::Protocol::CLONE))
					{
						continue;
					}
					if file_main
						&& matches!(facts.get(i), Some(Fact::Exact(_) | Fact::Container(_)))
					{
						if let Projection::Forward(hash) = self.nodes[i].projection {
							let at = Location {
								start: e.span.start.0,
								end: e.span.end.0,
								..analysis.function_at
							};
							analysis.files.forwards.try_push((hash, at))?;
							continue;
						}
					}
					let drop = matches!(c.call,hir::Call::Meta{hash} if hash==Hash::type_hash(crate::item!(::std::mem::drop)));
					let input = match c.call {
						hir::Call::Meta { hash } => self.context.opaque.producer_inputs.get(&hash),
						_ => pair_argument,
					};
					if let Some(params) = typed_args {
						use crate::runtime::conversion::{Conversion as C, Parameter as P};
						if !file_main || params.len() != c.args.len() {
							return Err(fail(e.span, Refusal::Arity));
						}
						for (a, param) in c.args.iter().zip(params) {
							if matches!(param, P::FromValue(C::Value))
								&& matches!(facts.get(a.index()),Some(Fact::Exact(h)) if self.has_checked_native(*h))
							{
								continue;
							}
							if let P::Shared(C::Any(hash, _))
							| P::Exclusive(C::Any(hash, _))
							| P::FromValue(C::Any(hash, _)) = param
							{
								if !self.has_checked_native(*hash)
									|| facts.get(a.index()) != Some(&Fact::Exact(*hash))
								{
									return Err(fail(e.span, Refusal::OpaqueArgument));
								}
							} else {
								p(*a, Refusal::OpaqueArgument)?;
							}
						}
					} else if let Some(input) = input {
						let [arg] = c.args else {
							return Err(fail(e.span, Refusal::Arity));
						};
						if !self.has_checked_native(input.hash)
							|| facts.get(arg.index()) != Some(&Fact::Exact(input.hash))
						{
							return Err(fail(e.span, Refusal::OpaqueArgument));
						}
					} else if !drop {
						for a in c.args {
							p(*a, Refusal::OpaqueArgument)?;
						}
					}
					match c.call {
						hir::Call::Meta { hash } if hash == Hash::type_hash(["main"]) => {
							return Err(fail(e.span, Refusal::OpaqueEnvelope));
						}
						hir::Call::Var { name }
							if file_main
								&& self.variables.get(&name).is_some_and(|id| {
									matches!(facts[*id], Fact::Constructor(_) | Fact::Callable)
								}) => {}
						hir::Call::Expr { expr }
							if file_main
								&& matches!(
									facts.get(expr.index()),
									Some(Fact::Constructor(_) | Fact::Callable)
								) => {}
						hir::Call::Var { name } if variable(name) => {
							return Err(fail(e.span, Refusal::OpaqueOperation));
						}
						hir::Call::Expr { expr } => p(expr, Refusal::OpaqueOperation)?,
						_ => {}
					}
				}
				E::CallClosure(c) => {
					if c.captures.iter().any(|v| Some(*v) == self.state) {
						return Err(fail(e.span, Refusal::OpaqueEnvelope));
					}
					if !c.captures.iter().any(|v| variable(*v)) {
						continue;
					}
					let reject = || fail(e.span, Refusal::OpaqueCapture);
					if !file_main || c.do_move || facts.get(i) != Some(&Fact::Callable) {
						return Err(reject());
					}
					capture_work = capture_work
						.checked_sub(analysis.closures.len())
						.and_then(|v| v.checked_sub(c.captures.len()))
						.ok_or_else(limit)?;
					if !analysis
						.closures
						.iter()
						.any(|(key, body)| *key == c.hash && body.captures == c.captures)
					{
						return Err(reject());
					}
					let mut values = Vec::try_with_capacity(c.captures.len())?;
					for &v in c.captures {
						let fact = facts[*self.variables.get(&v).ok_or_else(reject)?];
						let (Fact::Exact(ty) | Fact::Container(ty)) = fact else {
							return Err(reject());
						};
						let reg = self.context.opaque.types.get(&ty).ok_or_else(reject)?;
						if reg.descriptor.inline.is_none() {
							capture_work = capture_work
								.checked_sub(self.context.opaque.factories.len())
								.ok_or_else(limit)?;
							if !self
								.context
								.opaque
								.factories
								.iter()
								.any(|(&key, native)| native.hash == ty && self.shape_factory(key))
							{
								return Err(reject());
							}
						}
						values.try_push((v, fact))?;
					}
					let capture = Capture {
						owner: analysis.owner,
						values,
					};
					if analysis
						.files
						.captures
						.try_insert(c.hash, capture)?
						.is_some()
					{
						return Err(reject());
					}
				}
				E::AsyncBlock(c) => {
					if c.captures.iter().any(|v| Some(*v) == self.state) {
						return Err(fail(e.span, Refusal::OpaqueEnvelope));
					}
					if c.captures.iter().any(|v| variable(*v)) {
						return Err(fail(e.span, Refusal::OpaqueCapture));
					}
				}
				// A Pack fact survives the join only if every element is an
				// exact native of the same owner. Writes to elements, container
				// methods, pattern bindings and calls across bodies remain closed.
				E::Tuple(_) | E::Vec(_) | E::Object(_)
					if file_main && matches!(facts.get(i), Some(Fact::Container(_))) => {}
				E::Tuple(s) | E::Vec(s)
					if !self.envelope.is_some_and(|(pair, _)| pair.index() == i) =>
				{
					for v in s.items {
						p(*v, Refusal::OpaqueContainer)?;
					}
				}
				E::Object(o) if !self.envelope.is_some_and(|(_, delta)| delta.index() == i) => {
					for a in o.assignments {
						p(a.assign, Refusal::OpaqueContainer)?;
					}
				}
				E::Assign(a) => {
					if host(a.rhs) && !matches!(self.exprs.get(a.lhs).kind, E::Variable(_)) {
						return Err(fail(e.span, Refusal::OpaqueContainer));
					}
					if !matches!(self.exprs.get(a.lhs).kind, E::Variable(_)) {
						p(a.lhs, Refusal::OpaqueOperation)?;
					}
				}
				E::Binary(b)
					if file_main
						&& matches!(
							b.op,
							crate::ast::BinOp::Eq(..) | crate::ast::BinOp::Neq(..)
						)
						&& matches!(facts.get(b.lhs.index()),Some(Fact::Exact(owner)) if facts.get(b.rhs.index()) == Some(&Fact::Exact(*owner))
						&& self.direct_protocol(*owner, &crate::runtime::Protocol::PARTIAL_EQ)) => {}
				E::Binary(b)
					if file_main
						&& let Some(protocol) = binary_protocol(b.op)
						&& let Some(Fact::Exact(owner)) = facts.get(b.lhs.index())
						&& self.direct_protocol(*owner, protocol)
						&& let Some(plan) = typed_plan(
							self.context,
							Hash::associated_function(*owner, protocol),
						)
						&& match plan.arguments.get(1) {
							Some(crate::runtime::conversion::Parameter::FromValue(
								Shape::Value,
							)) => match facts.get(b.rhs.index()) {
								Some(Fact::Plain) => true,
								Some(Fact::Exact(h)) => self.has_checked_native(*h),
								_ => false,
							},
							_ => facts.get(b.rhs.index()) == Some(&Fact::Exact(*owner)),
						} => {}
				E::Binary(b) => {
					p(b.lhs, Refusal::OpaqueOperation)?;
					p(b.rhs, Refusal::OpaqueOperation)?;
				}
				E::Unary(u) => p(u.expr, Refusal::OpaqueOperation)?,
				E::Index(_) | E::FieldAccess(_)
					if file_main
						&& matches!(
							self.nodes[i].projection,
							Projection::Element | Projection::Field(_)
						)
						&& (matches!(facts.get(i), Some(Fact::Exact(_) | Fact::Tree(_)))
							|| matches!(e.kind,E::FieldAccess(f) if matches!(facts.get(f.expr.index()),Some(Fact::Tree(Shape::Tuple(_)))) && facts.get(i)==Some(&Fact::Plain))) =>
					{}
				E::Index(x) if !self.restored[i] => {
					p(x.target, Refusal::OpaqueOperation)?;
					p(x.index, Refusal::OpaqueOperation)?;
				}
				E::FieldAccess(f) => p(f.expr, Refusal::OpaqueOperation)?,
				E::Format(f) if host(f.value) => {
					let spec = f.spec;
					if spec.format_type == Some(crate::runtime::format::Type::Debug) {
						return Err(fail(e.span, Refusal::OpaqueDebug));
					}
					if !matches!(facts[f.value.index()], Fact::Exact(_)) {
						return Err(fail(e.span, Refusal::OpaqueReceiver));
					}
					if spec.fill.is_some()
						|| spec.align.is_some()
						|| spec.width.is_some()
						|| spec.precision.is_some()
						|| spec.flags.is_some()
						|| spec.format_type.is_some()
					{
						return Err(fail(e.span, Refusal::FormatSpec));
					}
				}
				E::Template(t) => {
					for id in t.exprs {
						let value = match self.exprs.get(*id).kind {
							E::Format(f) => f.value,
							_ => *id,
						};
						if host(value)
							&& !matches!(facts[value.index()], Fact::Exact(ty) if self.context.opaque.types.get(&ty).is_some_and(|r| r.descriptor.display.is_some()))
						{
							return Err(fail(e.span, Refusal::OpaqueOperation));
						}
					}
				}
				E::Range(range) => {
					use hir::ExprRange as R;
					match *range {
						R::RangeFrom { start } => p(start, Refusal::OpaqueOperation)?,
						R::RangeTo { end } | R::RangeToInclusive { end } => {
							p(end, Refusal::OpaqueOperation)?
						}
						R::Range { start, end } | R::RangeInclusive { start, end } => {
							p(start, Refusal::OpaqueOperation)?;
							p(end, Refusal::OpaqueOperation)?;
						}
						R::RangeFull => {}
					}
				}
				E::Try(v)
					if !self.nodes.get(v.index()).is_some_and(|node| {
						node.unwrapped
							|| (node.typed_use == Some(TypedUse::Try)
								&& matches!(
									facts.get(v.index()),
									Some(
										Fact::NativeErrorResult(_)
											| Fact::ResultOfNative(_)
											| Fact::NativeResult(..)
											| Fact::Tree(Shape::Result(..))
									)
								))
					}) =>
				{
					p(v, Refusal::OpaqueOperation)?;
				}
				E::Return(Some(v)) => p(v, Refusal::OpaqueReturn)?,
				E::Break(b) => {
					if let Some(v) = b.expr {
						p(v, Refusal::OpaqueOperation)?;
					}
				}
				E::If(c) => {
					for b in c.branches {
						condition(b.condition)?;
						block(&b.block)?;
					}
					if let Some(b) = c.fallback {
						block(b)?;
					}
				}
				E::Match(m) => {
					if !matches!(
						facts.get(m.expr.index()),
						Some(
							Fact::NativeErrorResult(_)
								| Fact::ResultOfNative(_)
								| Fact::NativeResult(..)
								| Fact::Tree(Shape::Result(..))
						)
					) {
						p(m.expr, Refusal::OpaquePattern)?;
					}
					for b in m.branches {
						if let Some(c) = b.condition {
							p(c, Refusal::OpaqueOperation)?;
						}
					}
				}
				E::Loop(l) => {
					if let Some(c) = l.condition {
						condition(c)?;
					}
					block(&l.body)?;
				}
				E::For(f) => {
					p(f.iter, Refusal::OpaqueOperation)?;
					block(&f.body)?;
				}
				E::Block(b) => block(b)?,
				E::Await(v) | E::Yield(Some(v)) => p(v, Refusal::OpaqueOperation)?,
				_ => {}
			}
		}
		Ok(())
	}
}

pub(super) fn analyze(
	mut body: Body,
	exprs: &hir::Exprs<'_>,
	item: &hir::ItemFn<'_>,
	context: &Context,
	session: Option<(&Envelope, bool)>,
	captures: &[hir::Variable],
	analysis: &mut Analysis<'_, '_>,
) -> Result<Proof> {
	let contract = session.map(|(c, _)| c);
	let is_entry = session.is_some_and(|(_, entry)| entry);
	// No host fact can arise without a verified host binding or an enrolled
	// reference in this input. Still validate the wrapper and state escape.
	let bounded = analysis.incoming.is_some() || contract.is_some_and(|c| c.bindings.iter().any(|b| b.host.is_some()))
		|| exprs.expressions().any(|e| match e.kind {
			hir::ExprKind::Fn(h) => context.opaque.factories.contains_key(&h) || context.opaque.methods.contains_key(&h),
			hir::ExprKind::Type(t) => context.opaque.types.contains_key(&t.into_hash()),
			hir::ExprKind::Call(c) => matches!(c.call, hir::Call::Meta { hash } if context.opaque.factories.contains_key(&hash) || context.opaque.methods.contains_key(&hash)),
			_ => false,
		});
	body.collect(exprs, item, bounded)?;
	let mut b = Builder {
		exprs,
		context,
		owned: body.owned,
		nodes: Vec::new(),
		variables: crate::alloc::HashMap::new(),
		bounded,
		work: body.work,
		restores: Vec::new(),
		state_uses: Vec::new(),
		restored: Vec::new(),
		state: None,
		envelope: None,
	};
	for _ in exprs.expressions() {
		b.state_uses.try_push(false)?;
		b.restored.try_push(false)?;
		if bounded {
			b.node(Fact::Bottom)?;
		}
	}
	if let Some(c) = contract {
		if is_entry {
			b.envelope(item, c)?;
		}
	}
	if !bounded {
		b.validate(item, &[], is_entry, contract.is_none(), analysis)?;
		return Ok(Proof {
			facts: Vec::new(),
			returned_delta: b.envelope.map(|(_, delta)| delta),
		});
	}
	// A file-local closure has no independent authority over its inputs.
	// Seed just the identities certified at its unique creation site.
	for (index, capture) in captures.iter().enumerate() {
		let id = b.variable(*capture)?;
		b.nodes[id].seed = analysis
			.incoming
			.as_ref()
			.map_or(Fact::Plain, |c| c.values[index].1);
	}
	b.graph(item, contract.is_none())?;
	let facts = b.solve()?;
	b.validate(item, &facts, is_entry, contract.is_none(), analysis)?;
	Ok(Proof {
		facts,
		returned_delta: b.envelope.map(|(_, delta)| delta),
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn worklist_propagates_conflicts_and_unseeded_cycles_and_limit_is_named() {
		let expressions = hir::Exprs::default();
		let context = Context::new();
		let mut b = Builder {
			exprs: &expressions,
			context: &context,
			owned: Vec::new(),
			nodes: Vec::new(),
			variables: crate::alloc::HashMap::new(),
			bounded: true,
			work: 0,
			restores: Vec::new(),
			state_uses: Vec::new(),
			restored: Vec::new(),
			state: None,
			envelope: None,
		};
		let a = b.node(Fact::Exact(Hash::new(1))).unwrap();
		let c = b.node(Fact::Plain).unwrap();
		let joined = b.node(Fact::Bottom).unwrap();
		b.edge(joined, a).unwrap();
		b.edge(joined, c).unwrap();
		let cycle = b.node(Fact::Bottom).unwrap();
		b.edge(cycle, cycle).unwrap();
		let dependent = b.node(Fact::Plain).unwrap();
		b.edge(dependent, cycle).unwrap();
		let facts = b.solve().unwrap();
		assert_eq!(facts[joined], Fact::Maybe);
		assert_eq!(facts[dependent], Fact::Maybe);
		assert_eq!(
			b.charge(WORK + 1).unwrap_err().refusal,
			Some(Refusal::OpaqueProofLimit)
		);
	}
}
