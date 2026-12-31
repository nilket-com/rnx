//! Iterator chains over direct sources or proven local cursors.
//! The compiler expands adapters and a consumer into charged instructions.
//! Adapter state lives in slots. Only direct sources support `rev`, and
//! only a cursor may be held locally. Storing, passing or returning an
//! adapted chain keeps its earlier refusal.
use super::*;
use crate::execution::error::TypeName;
use crate::function::iter::Name;
use crate::function::iter_terminal::{Closure, Collection, Intrinsic, Number, Terminal, RANGE};

/// Chain recursion bound, as for the other origin proofs.
const DEPTH: usize = 128;

/// The innermost expression of a chain.
#[derive(Clone, Copy)]
enum Source {
	/// A stored cursor whose initializer and assignments prove its origin.
	Held(hir::ExprId),
	/// `receiver.iter()`, lowered as the certified `iter` call.
	Iter(hir::ExprId),
	/// A `std::iter::range(start, end)` call.
	Range(hir::ExprId),
	/// A C14b text iterator call, `chars()` or `split(literal)`, also by path.
	Text(hir::ExprId),
}

/// One adapter call around the chain so far, with its operands.
#[derive(Clone, Copy)]
enum Step {
	Skip(hir::ExprId),
	Take(hir::ExprId),
	Map(hir::ExprId),
	Filter(hir::ExprId),
	FilterMap(hir::ExprId),
	FlatMap(hir::ExprId),
	Enumerate,
	Chain(hir::ExprId),
	Rev,
}

impl Step {
	/// The type of the iterator that this adapter returns.
	fn type_name(self) -> TypeName {
		match self {
			Self::Skip(_) => TypeName::Skip,
			Self::Take(_) => TypeName::Take,
			Self::Map(_) => TypeName::Map,
			Self::Filter(_) => TypeName::Filter,
			Self::FilterMap(_) => TypeName::FilterMap,
			Self::FlatMap(_) => TypeName::FlatMap,
			Self::Enumerate => TypeName::Enumerate,
			Self::Chain(_) => TypeName::Chain,
			Self::Rev => TypeName::Rev,
		}
	}

	/// The name of this adapter's method.
	fn method(self) -> Hash {
		Hash::ident(match self {
			Self::Skip(_) => "skip",
			Self::Take(_) => "take",
			Self::Map(_) => "map",
			Self::Filter(_) => "filter",
			Self::FilterMap(_) => "filter_map",
			Self::FlatMap(_) => "flat_map",
			Self::Enumerate => "enumerate",
			Self::Chain(_) => "chain",
			Self::Rev => "rev",
		})
	}

	/// Whether this is a C17e adapter rather than a C17d `skip`/`take`.
	fn closure(self) -> bool {
		!matches!(self, Self::Skip(_) | Self::Take(_))
	}
}

#[derive(Clone, Copy)]
struct Adapter {
	step: Step,
	span: Span,
}

/// A source and its adapters, innermost first.
struct Chain {
	source: Source,
	adapters: Vec<Adapter>,
}

impl Chain {
	/// Whether the chain has a C17e adapter.
	fn closures(&self) -> bool {
		self.adapters.iter().any(|a| a.step.closure())
	}

	/// Whether the chain reaches a C17e iterator type.
	fn extended(&self) -> bool {
		matches!(self.source, Source::Text(_)) || self.closures()
	}
}

/// A call site with a cold chain lowering.
#[derive(Clone, Copy)]
pub(super) enum Site {
	GeneratorCollect(hir::ExprId, Span),
	/// A `std::iter::range(start, end)` value.
	Range,
	/// The consumer of a direct chain or a bare held cursor.
	Terminal(End, hir::ExprId),
	/// A consumer with at least one adapter over a proven local.
	HeldAdapted(End, hir::ExprId),
	/// A C14b text pipeline method.
	Text(hir::ExprId, crate::function::pipeline::Method),
}

/// What consumes a chain at a call site.
#[derive(Clone, Copy)]
pub(super) enum End {
	Terminal(Terminal),
	/// `next()` after at least one adapter.
	Next,
	/// A C17e consumer that takes a function value.
	Closure(Closure),
}

impl End {
	pub(super) fn from_hash(hash: Hash) -> Option<Self> {
		match (Terminal::from_hash(hash), Closure::from_hash(hash)) {
			(Some(Terminal::Skip | Terminal::Take), _) => None,
			(Some(t), _) => Some(Self::Terminal(t)),
			(_, Some(c)) if !c.adapter() => Some(Self::Closure(c)),
			_ if hash == Name::Next.hash() => Some(Self::Next),
			_ => None,
		}
	}
}

/// An adapter's state after setup, in slots.
#[derive(Clone, Copy)]
enum Layer {
	Skip {
		count: u32,
	},
	Take {
		count: u32,
	},
	Map {
		function: u32,
		input: u32,
	},
	Filter {
		function: u32,
		test: u32,
	},
	FilterMap {
		function: u32,
		input: u32,
		result: u32,
	},
	/// `inner` holds the current result's iterator while `active` is true.
	FlatMap {
		function: u32,
		input: u32,
		result: u32,
		inner: u32,
		active: u32,
	},
	Enumerate {
		count: u32,
		input: u32,
	},
	/// `first` is true until the chain so far is exhausted, then `second`
	/// is drained.
	Chain {
		second: u32,
		first: u32,
	},
}

/// A `rev` window over the source: the offsets `lo..=last` from its front,
/// read back to front, until `empty`.
#[derive(Clone, Copy)]
struct Window {
	empty: u32,
	lo: u32,
	last: u32,
}

/// The evaluated chain: the source iterator, the adapter state and the
/// slots the expansion shares.
struct Setup {
	node: u32,
	layers: Vec<Layer>,
	window: Option<Window>,
	zero: u32,
	one: u32,
	condition: u32,
	/// Whether the source may be the iterator of a packed array, which the
	/// consumer has still to exclude.
	packed: bool,
}

/// A jump to the chain's exhaustion target, patched once it is known.
#[derive(Clone, Copy)]
enum Exhausted {
	Next { pc: u32, out: u32, iterator: u32 },
	Branch { pc: u32, condition: u32, no: u32 },
}

impl<'hir> Lower<'_, 'hir> {
	/// The chain whose outermost call is `id`, if `id` is a direct chain.
	fn chain(&self, id: hir::ExprId) -> Option<Chain> {
		let mut adapters = Vec::new();
		let source = self.chain_into(id, 0, &mut adapters)?;
		let chain = Chain { source, adapters };
		self.direct(&chain).then_some(chain)
	}

	// An iter() source can produce ArrayIter, whose consuming map has
	// a different contract from the general iterator adapter.
	pub(super) fn definite_iterator_chain(&self, id: hir::ExprId) -> bool {
		self.chain(id)
			.is_some_and(|chain| !matches!(chain.source, Source::Iter(_)))
	}

	/// Whether a loop can be the whole chain. Its adapters are held otherwise.
	fn direct(&self, chain: &Chain) -> bool {
		let mut reversed = false;
		for (n, adapter) in chain.adapters.iter().enumerate() {
			match adapter.step {
				Step::Chain(b)
					if self.chain(b).is_some() || self.pipeline_shape(b, 0).is_some() =>
				{
					return false;
				}
				Step::Rev => {
					let below = &chain.adapters[..n];
					let counted = below
						.iter()
						.take_while(|a| matches!(a.step, Step::Skip(_) | Step::Take(_)))
						.count();
					if reversed
						|| matches!(chain.source, Source::Text(_))
						|| !below[counted..].iter().all(|a| {
							matches!(a.step, Step::Map(_) | Step::Filter(_) | Step::FilterMap(_))
						})
						|| (n > 0 && !self.reversible_source(chain.source, counted > 0))
					{
						return false;
					}
					reversed = true;
				}
				_ => (),
			}
		}
		true
	}

	fn chain_into(
		&self,
		id: hir::ExprId,
		depth: usize,
		adapters: &mut Vec<Adapter>,
	) -> Option<Source> {
		if depth >= DEPTH {
			return None;
		}
		use hir::ExprKind as E;
		let expr = self.exprs.get(id);
		match expr.kind {
			E::Group(inner) => self.chain_into(inner, depth + 1, adapters),
			E::Call(c) => match c.call {
				hir::Call::Associated {
					target,
					hash,
					name_hash,
				} => {
					// A script method's result is not a known iterator source.
					if self.static_method(target, hash, name_hash).is_some() {
						return None;
					}
					let step = match (Terminal::from_hash(hash), Closure::from_hash(hash), c.args) {
						(Some(Terminal::Skip), _, &[n]) => Step::Skip(n),
						(Some(Terminal::Take), _, &[n]) => Step::Take(n),
						(_, Some(Closure::Map), &[f]) => Step::Map(f),
						(_, Some(Closure::Filter), &[f]) => Step::Filter(f),
						(_, Some(Closure::FilterMap), &[f]) => Step::FilterMap(f),
						(_, Some(Closure::FlatMap), &[f]) => Step::FlatMap(f),
						(_, Some(Closure::Enumerate), &[]) => Step::Enumerate,
						(_, Some(Closure::Chain), &[b]) => Step::Chain(b),
						(_, Some(Closure::Rev), &[]) => Step::Rev,
						_ if hash == Name::Iter.hash() => {
							return c.args.is_empty().then_some(Source::Iter(id));
						}
						_ => {
							return self
								.pipeline_shape(id, 0)
								.is_some_and(|s| s.len() == 1)
								.then_some(Source::Text(id));
						}
					};
					let source = self.chain_into(target, depth + 1, adapters)?;
					adapters
						.try_push(Adapter {
							step,
							span: expr.span,
						})
						.ok()?;
					Some(source)
				}
				hir::Call::Meta { hash } if hash == RANGE => Some(Source::Range(id)),
				hir::Call::Meta { .. } => self
					.pipeline_shape(id, 0)
					.is_some_and(|s| s.len() == 1)
					.then_some(Source::Text(id)),
				_ => None,
			},
			_ => None,
		}
	}

	/// The chain at `id` if it is direct, has at least one adapter, and, over
	/// a text source, at least one C17e adapter.
	fn adapted_chain(&self, id: hir::ExprId) -> Option<Chain> {
		use hir::ExprKind as E;
		let mut at = id;
		for _ in 0..DEPTH {
			match self.exprs.get(at).kind {
				E::Group(inner) => at = inner,
				E::Call(_) => {
					let chain = self.chain(id)?;
					let text = matches!(chain.source, Source::Text(_));
					return (!chain.adapters.is_empty() && (!text || chain.closures()))
						.then_some(chain);
				}
				_ => return None,
			}
		}
		None
	}

	/// Whether `id` is a direct chain with at least one adapter.
	pub(super) fn adapted(&self, id: hir::ExprId) -> bool {
		self.adapted_chain(id).is_some()
	}

	/// The cold lowering a call site needs, if any. One query keeps the
	/// recursive `call` frame small.
	#[cold]
	#[inline(never)]
	pub(super) fn chain_site(&self, call: &hir::ExprCall<'_>) -> Option<Site> {
		if !self.constants.generators.is_empty() {
			if let Some((src, iter_span)) = self.collect_site(call) {
				return Some(Site::GeneratorCollect(src, iter_span));
			}
		}
		if matches!(call.call, hir::Call::Meta { hash } if hash == RANGE) {
			return Some(Site::Range);
		}
		// A wrong count is an error of the run, which the method's lookup reports.
		let takes = |end| call.args.len() + 1 == Self::terminal_arity(end);
		if let Some((end, target)) = self.terminal_site(call) {
			return takes(end).then_some(Site::Terminal(end, target));
		}
		if let Some(site) = self.held_terminal_site(call) {
			let (Site::Terminal(end, _) | Site::HeldAdapted(end, _)) = site else {
				return Some(site);
			};
			return takes(end).then_some(site);
		}
		self.pipeline_site(call)
			.map(|(target, method)| Site::Text(target, method))
	}

	#[cold]
	#[inline(never)]
	pub(super) fn call_chain_site(
		&mut self,
		call: &hir::ExprCall<'_>,
		site: Site,
		out: u32,
		span: Span,
	) -> Result<()> {
		match site {
			Site::GeneratorCollect(src, iter_span) => {
				self.generator_collect(src, iter_span, out, span)
			}
			Site::Range => self.call_range(call, out, span),
			Site::Terminal(end, target) => {
				let chain = self.chain(target).unwrap_or_else(|| Chain {
					source: Source::Held(target),
					adapters: Vec::new(),
				});
				self.call_terminal(call, end, chain, out, span)
			}
			Site::HeldAdapted(end, target) => {
				let chain = self
					.held_chain(target, end)
					.ok_or_else(|| self.refused(span, Refusal::Method))?;
				self.call_terminal(call, end, chain, out, span)
			}
			Site::Text(target, method) => self.call_pipeline(call, target, method, out, span),
		}
	}

	/// The consumer and the chain at a method call site, if it ends a direct
	/// chain. A text source needs a C17e adapter or consumer, so the C14b
	/// pipeline keeps its own chains. `any` on a bare source stays the C12
	/// small form.
	fn terminal_site(&self, call: &hir::ExprCall<'_>) -> Option<(End, hir::ExprId)> {
		let hir::Call::Associated { target, hash, .. } = call.call else {
			return None;
		};
		let end = End::from_hash(hash)?;
		let direct = match end {
			// The C12 small form keeps `any` on a bare source, except where it
			// refuses a text source (`chars()`, or a `split` with adapters) and
			// where the argument is never a function.
			End::Closure(Closure::Any) => self.chain(target).is_some_and(|c| match c.source {
				Source::Text(id) => {
					!c.adapters.is_empty() || self.pipeline_shape(id, 0).is_some_and(|s| s[0] == 2)
				}
				_ => {
					!c.adapters.is_empty()
						|| call.args.first().is_some_and(|&f| self.never_function(f))
				}
			}),
			End::Next => self.adapted_chain(target).is_some(),
			End::Terminal(_) => self
				.chain(target)
				.is_some_and(|c| !matches!(c.source, Source::Text(_)) || c.closures()),
			End::Closure(_) => self.chain(target).is_some(),
		};
		if direct {
			return Some((end, target));
		}
		if !matches!(
			self.exprs.get(target).kind,
			hir::ExprKind::Variable(_) | hir::ExprKind::Group(_)
		) {
			return None;
		}
		// The small-form and text lowerings keep the sites they already own.
		// Held chars need the closure loop for any, just as direct chars do.
		let eligible = match end {
			End::Next => false,
			End::Closure(Closure::Any) => self
				.pipeline_shape(target, 0)
				.is_some_and(|s| s.as_slice() == [2]),
			End::Terminal(_) => !self.pipeline_is_origin(target),
			End::Closure(_) => true,
		};
		let mut fuel = DEPTH;
		if eligible && self.held_source(target, matches!(end, End::Closure(_)), &mut fuel) {
			return Some((end, target));
		}
		None
	}

	fn held_terminal_site(&self, call: &hir::ExprCall<'_>) -> Option<Site> {
		let hir::Call::Associated {
			target,
			hash,
			name_hash,
		} = call.call
		else {
			return None;
		};
		let end = End::from_hash(hash)?;
		if matches!(end, End::Next)
			|| call.args.len() + 1 != Self::terminal_arity(end)
			|| self.static_method(target, hash, name_hash).is_some()
		{
			return None;
		}
		self.held_chain(target, end)?;
		Some(Site::HeldAdapted(end, target))
	}

	/// A terminal may borrow the current cursor through a local. Keep this
	/// separate from direct chains so `for`, `next` and text keep their sites.
	fn held_chain(&self, mut id: hir::ExprId, end: End) -> Option<Chain> {
		use hir::ExprKind as E;

		// Each adapter can enter a nested NEXT or SIZE_HINT protocol.
		// Arithmetic enters NEXT once more at the consumer itself.
		let arithmetic = matches!(end, End::Terminal(Terminal::Sum(_) | Terminal::Product(_)));
		let limit = crate::runtime::MAX_VALUE_DEPTH - usize::from(arithmetic);
		let mut adapters = Vec::new();
		for _ in 0..DEPTH {
			let expr = self.exprs.get_checked(id)?;
			match expr.kind {
				E::Group(inner) => id = inner,
				E::Variable(_) if !adapters.is_empty() => {
					let mut fuel = DEPTH;
					if !self.held_source(id, false, &mut fuel) {
						return None;
					}
					adapters.reverse();
					let source = Source::Held(id);
					let chain = Chain { source, adapters };
					return self.direct(&chain).then_some(chain);
				}
				E::Call(c) if adapters.len() < limit => {
					let hir::Call::Associated {
						target,
						hash,
						name_hash,
					} = c.call
					else {
						return None;
					};
					if self.static_method(target, hash, name_hash).is_some() {
						return None;
					}
					let step = match (Terminal::from_hash(hash), Closure::from_hash(hash), c.args) {
						(Some(Terminal::Skip), _, &[n]) => Step::Skip(n),
						(Some(Terminal::Take), _, &[n]) => Step::Take(n),
						(_, Some(Closure::Map), &[f]) => Step::Map(f),
						(_, Some(Closure::Filter), &[f]) => Step::Filter(f),
						(_, Some(Closure::FilterMap), &[f]) => Step::FilterMap(f),
						(_, Some(Closure::FlatMap), &[f]) => Step::FlatMap(f),
						(_, Some(Closure::Enumerate), &[]) => Step::Enumerate,
						(_, Some(Closure::Chain), &[b]) => Step::Chain(b),
						_ => return None,
					};
					adapters
						.try_push(Adapter {
							step,
							span: expr.span,
						})
						.ok()?;
					id = target;
				}
				_ => return None,
			}
		}
		None
	}

	/// Whether `id` is a value that can never be a function, so `any` takes
	/// the C17e lowering and its stock argument conversion error.
	fn never_function(&self, id: hir::ExprId) -> bool {
		use hir::ExprKind as E;
		matches!(
			self.exprs.get(id).kind,
			E::Lit(_) | E::Object(_) | E::Vec(_) | E::Tuple(_) | E::Range(_) | E::Template(_)
		)
	}

	/// Certifies every iterator function the chain calls.
	fn chain_proof(&mut self, chain: &Chain, end: End, span: Span) -> Result<()> {
		let extended = chain.extended() || matches!(end, End::Closure(_));
		if let Source::Range(_) = chain.source {
			self.transaction
				.iter_range(self.context)
				.map_err(|e| e.at(self.location(span)))?;
		}
		for adapter in &chain.adapters {
			let at = self.location(adapter.span);
			match adapter.step {
				Step::Skip(_) | Step::Take(_) => {
					let terminal = if let Step::Take(_) = adapter.step {
						Terminal::Take
					} else {
						Terminal::Skip
					};
					self.transaction
						.iter_terminal(self.context, terminal)
						.map_err(|e| e.at(at))?;
					if extended {
						self.transaction
							.iter_extended(self.context, Some(terminal))
							.map_err(|e| e.at(at))?;
					}
				}
				step => {
					let closure = match step {
						Step::Map(_) => Closure::Map,
						Step::Filter(_) => Closure::Filter,
						Step::FilterMap(_) => Closure::FilterMap,
						Step::FlatMap(_) => Closure::FlatMap,
						Step::Enumerate => Closure::Enumerate,
						Step::Chain(_) => Closure::Chain,
						_ => Closure::Rev,
					};
					self.transaction
						.iter_closure(self.context, closure)
						.map_err(|e| e.at(at))?;
				}
			}
		}
		let at = self.location(span);
		match end {
			End::Terminal(terminal) => {
				self.transaction
					.iter_terminal(self.context, terminal)
					.map_err(|e| e.at(at))?;
				if extended {
					self.transaction
						.iter_extended(self.context, Some(terminal))
						.map_err(|e| e.at(at))?;
				}
			}
			// `next` and the for-loop NEXT protocol on Skip and Take, and on the
			// C17e adapters.
			End::Next => {
				self.transaction
					.pipeline_method(
						self.context,
						self.constants,
						self.pool,
						crate::function::pipeline::Method::Next,
					)
					.map_err(|e| e.at(at))?;
				if extended {
					self.transaction
						.iter_extended(self.context, None)
						.map_err(|e| e.at(at))?;
				}
			}
			End::Closure(closure) => self
				.transaction
				.iter_closure(self.context, closure)
				.map_err(|e| e.at(at))?,
		}
		Ok(())
	}

	fn intrinsic(
		&mut self,
		intrinsic: Intrinsic,
		args: &[u32],
		out: u32,
		span: Span,
	) -> Result<()> {
		let (args_start, args_len) = self.function.arguments(args)?;
		self.emit(
			Op::Call {
				out,
				function: intrinsic.id(),
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(())
	}

	/// `std::iter::range(start, end)` as a value: the same iterator as
	/// `(start..end).iter()`, after the stock `i64` argument conversions.
	#[cold]
	#[inline(never)]
	fn call_range(&mut self, call: &hir::ExprCall<'_>, out: u32, span: Span) -> Result<()> {
		self.transaction
			.iter_range(self.context)
			.map_err(|e| e.at(self.location(span)))?;
		if call.args.len() != 2 {
			return self.host_count_error(call, out, span);
		}
		let args = self.operands(call.args)?;
		self.intrinsic(Intrinsic::Range, &args, out, span)
	}

	/// A callback of a direct chain. One that is not written out as a script
	/// function or a constructor goes through the native argument conversion.
	/// The call itself checks the count.
	/// `lacks` is the check of a source that may be a packed iterator.
	fn function_operand(
		&mut self,
		id: hir::ExprId,
		arg: u8,
		lacks: Option<(u32, Option<Hash>)>,
		span: Span,
	) -> Result<u32> {
		use hir::ExprKind as E;
		let mut init = id;
		if let E::Variable(v) = self.exprs.get(id).kind {
			init = self
				.text_init(v)
				.filter(|_| self.text_writes(v, |_| false))
				.unwrap_or(id);
		}
		let hash = match self.exprs.get(init).kind {
			E::Fn(hash) => Some(hash),
			E::CallClosure(closure) => Some(closure.hash),
			_ => None,
		};
		let written = hash.is_some_and(|hash| {
			self.context.lookup_function(hash).is_none()
				&& self.constants.value_shape(hash).is_none_or(
					|shape| matches!(shape.fields, crate::compile::meta::Fields::Unnamed(n) if *n > 0),
				)
		});
		let slot = self.operand(id)?;
		if let Some((node, method)) = lacks {
			self.check_packed(node, method, span)?;
		}
		if written {
			return Ok(slot);
		}
		self.own_callback(slot, arg, span)
	}

	/// Whether the receiver of a `rev` over adapters is statically a source
	/// stock iterates from the back: a Vec, Tuple, `Some` or bounded range
	/// literal, or `std::iter::range`. With a `skip` or `take` below the `rev`
	/// stock also takes its length, so only a Vec or Tuple literal qualifies.
	fn reversible_source(&self, source: Source, counted: bool) -> bool {
		use hir::ExprKind as E;
		let id = match source {
			Source::Range(_) => return !counted,
			Source::Text(_) | Source::Held(_) => return false,
			Source::Iter(id) => id,
		};
		let E::Call(c) = self.exprs.get(id).kind else {
			return false;
		};
		let hir::Call::Associated { target, .. } = c.call else {
			return false;
		};
		let mut at = target;
		for _ in 0..DEPTH {
			match self.exprs.get(at).kind {
				E::Group(inner) => at = inner,
				E::Vec(_) | E::Tuple(_) => return true,
				E::Range(hir::ExprRange::Range { .. } | hir::ExprRange::RangeInclusive { .. }) => {
					return !counted;
				}
				E::Call(c) => {
					return !counted
						&& matches!(c.call, hir::Call::Meta { hash }
						if hash == Hash::type_hash(crate::item!(::std::option::Option::Some)));
				}
				_ => return false,
			}
		}
		false
	}

	/// Whether the iterator `id` may come from a packed array. A source is
	/// excluded only where it is written out or bound to one that is.
	fn packed_iterator(&self, id: hir::ExprId, depth: usize) -> bool {
		use hir::ExprKind as E;
		if depth >= DEPTH {
			return true;
		}
		match self.exprs.get(id).kind {
			E::Group(inner) => self.packed_iterator(inner, depth + 1),
			E::Variable(v) => self.packed_binding(v, |id| self.packed_iterator(id, depth + 1)),
			E::Call(call) => match call.call {
				hir::Call::Associated { target, hash, .. } if hash == Name::Iter.hash() => {
					self.packed_receiver(target, depth + 1)
				}
				hir::Call::Meta { hash } if hash == RANGE => false,
				hir::Call::Associated { .. } | hir::Call::Meta { .. } => {
					self.pipeline_shape(id, 0).is_none()
				}
				_ => true,
			},
			_ => true,
		}
	}

	fn packed_receiver(&self, id: hir::ExprId, depth: usize) -> bool {
		use hir::ExprKind as E;
		if depth >= DEPTH {
			return true;
		}
		match self.exprs.get(id).kind {
			E::Group(inner) => self.packed_receiver(inner, depth + 1),
			E::Variable(v) => self.packed_binding(v, |id| self.packed_receiver(id, depth + 1)),
			E::Vec(_) | E::Tuple(_) | E::Object(_) | E::Range(_) | E::Lit(_) | E::Template(_) => {
				false
			}
			_ => true,
		}
	}

	fn packed_binding(&self, v: hir::Variable, packed: impl Fn(hir::ExprId) -> bool) -> bool {
		self.text_init(v).is_none_or(&packed) || !self.text_writes(v, |id| !packed(id))
	}

	/// The iterator of a packed array has only the `map` of the adapters and no
	/// consumer of a direct chain. The first method that it lacks fails here,
	/// once its arguments are there. Without a method, only a moved one fails.
	#[cold]
	#[inline(never)]
	fn check_packed(&mut self, node: u32, method: Option<Hash>, span: Span) -> Result<()> {
		let pc = self.packed_branch(node, span)?;
		let out = self.slot()?;
		match method {
			Some(method) => self.emit_missing(&[node], method, false, out, span)?,
			None => self.intrinsic(Intrinsic::OwnSource, &[node], out, span)?,
		}
		self.patch_packed(pc)
	}

	/// The code that follows runs only for the iterator of a packed array.
	fn packed_branch(&mut self, node: u32, span: Span) -> Result<(u32, u32)> {
		let condition = self.slot()?;
		self.emit(
			Op::Is {
				out: condition,
				value: node,
				tag: Type::ArrayIter,
				negate: false,
			},
			span,
		)?;
		Ok((self.branch(condition, span)?, condition))
	}

	fn patch_packed(&mut self, (pc, condition): (u32, u32)) -> Result<()> {
		let no = self.pc();
		self.function.patch(
			pc,
			Op::Branch {
				condition,
				yes: pc + 1,
				no,
			},
		)
	}

	/// Evaluates the source, then each adapter's operands in source order.
	fn chain_setup(&mut self, chain: &Chain, span: Span) -> Result<Setup> {
		let node = match chain.source {
			Source::Iter(id) | Source::Text(id) | Source::Held(id) => self.expr(id)?,
			Source::Range(id) => {
				let expr = *self.exprs.get(id);
				let hir::ExprKind::Call(call) = expr.kind else {
					return Err(Error::new(ErrorKind::InvalidCode, "range source"));
				};
				let node = self.slot()?;
				let mark = self.next;
				self.call_range(call, node, expr.span)?;
				self.pop_to(mark, expr.span)?;
				node
			}
		};
		let mut setup = Setup {
			node,
			layers: Vec::try_with_capacity(chain.adapters.len())?,
			window: None,
			zero: 0,
			one: 0,
			condition: 0,
			packed: false,
		};
		setup.packed = match chain.source {
			Source::Iter(id) | Source::Held(id) => self.packed_iterator(id, 0),
			Source::Range(_) | Source::Text(_) => false,
		};
		// A C17d chain keeps its slot order: these follow the counts.
		let closures = chain.closures();
		if closures {
			self.shared_slots(&mut setup, span)?;
		}
		for adapter in &chain.adapters {
			let at = adapter.span;
			// `map` is the one adapter that an array's iterator has. It takes a
			// receiver, which only a binding can have moved.
			let lacks = match adapter.step {
				Step::Map(_) => (setup.packed
					&& setup.layers.is_empty()
					&& matches!(chain.source, Source::Held(_)))
				.then_some((node, None)),
				step => core::mem::take(&mut setup.packed).then(|| (node, Some(step.method()))),
			};
			let layer = match adapter.step {
				Step::Skip(n) | Step::Take(n) => {
					let value = self.operand(n)?;
					if let Some((node, method)) = lacks {
						self.check_packed(node, method, at)?;
					}
					let count = self.slot()?;
					self.intrinsic(Intrinsic::AdapterCount, &[value], count, at)?;
					if let Step::Take(_) = adapter.step {
						Layer::Take { count }
					} else {
						Layer::Skip { count }
					}
				}
				Step::Map(f) => Layer::Map {
					function: self.function_operand(f, 1, lacks, at)?,
					input: self.slot()?,
				},
				Step::Filter(f) => Layer::Filter {
					function: self.function_operand(f, 1, lacks, at)?,
					test: self.slot()?,
				},
				Step::FilterMap(f) => Layer::FilterMap {
					function: self.function_operand(f, 1, lacks, at)?,
					input: self.slot()?,
					result: self.slot()?,
				},
				Step::FlatMap(f) => {
					let function = self.function_operand(f, 1, lacks, at)?;
					let (input, result, inner) = (self.slot()?, self.slot()?, self.slot()?);
					let active = self.literal(Value::Bool(false), at)?;
					Layer::FlatMap {
						function,
						input,
						result,
						inner,
						active,
					}
				}
				Step::Enumerate => {
					if let Some((node, method)) = lacks {
						self.check_packed(node, method, at)?;
					}
					Layer::Enumerate {
						count: self.literal(Value::U64(0), at)?,
						input: self.slot()?,
					}
				}
				Step::Chain(b) => {
					// An iterator argument is a passed iterator; stock converts any
					// other value when `chain` is called.
					if self.chain(b).is_some() || self.pipeline_shape(b, 0).is_some() {
						return Err(self.refused(at, Refusal::Method));
					}
					let value = self.operand(b)?;
					if let Some((node, method)) = lacks {
						self.check_packed(node, method, at)?;
					}
					let second = self.slot()?;
					self.intrinsic(Intrinsic::IntoIter, &[value], second, at)?;
					let first = self.literal(Value::Bool(true), at)?;
					Layer::Chain { second, first }
				}
				Step::Rev => {
					if let Some((node, method)) = lacks {
						self.check_packed(node, method, at)?;
					}
					self.reverse(chain, &mut setup, at)?;
					continue;
				}
			};
			setup.layers.try_push(layer)?;
		}
		if !closures {
			self.shared_slots(&mut setup, span)?;
		}
		Ok(setup)
	}

	fn shared_slots(&mut self, setup: &mut Setup, span: Span) -> Result<()> {
		setup.zero = self.literal(Value::U64(0), span)?;
		setup.one = self.literal(Value::U64(1), span)?;
		setup.condition = self.slot()?;
		Ok(())
	}

	/// `rev`: the source is read back to front. A `skip`/`take` below it
	/// narrows the window from the front, as stock's length-based
	/// `next_back` does; `map`/`filter`/`filter_map` below it apply per
	/// element as their `next_back` does. Anything else stays refused.
	fn reverse(&mut self, chain: &Chain, setup: &mut Setup, span: Span) -> Result<()> {
		let below = setup.layers.len();
		let counted = setup
			.layers
			.iter()
			.take_while(|l| matches!(l, Layer::Skip { .. } | Layer::Take { .. }))
			.count();
		let closures_only = setup.layers[counted..].iter().all(|l| {
			matches!(
				l,
				Layer::Map { .. } | Layer::Filter { .. } | Layer::FilterMap { .. }
			)
		});
		if setup.window.is_some()
			|| !closures_only
			|| matches!(chain.source, Source::Text(_))
			|| (below > 0 && !self.reversible_source(chain.source, counted > 0))
		{
			return Err(self.refused(span, Refusal::Method));
		}
		let empty = self.slot()?;
		self.intrinsic(Intrinsic::RevEmpty, &[setup.node], empty, span)?;
		let last = self.slot()?;
		self.intrinsic(Intrinsic::RevLast, &[setup.node], last, span)?;
		let lo = self.literal(Value::U64(0), span)?;
		let (zero, one, condition) = (setup.zero, setup.one, setup.condition);
		let width = self.slot()?;
		for index in 0..counted {
			// `width` is `last - lo`: the window holds `width + 1` offsets.
			self.emit(
				Op::Binary {
					out: width,
					op: Binary::Sub,
					lhs: last,
					rhs: lo,
				},
				span,
			)?;
			match setup.layers[index] {
				Layer::Skip { count } => {
					self.emit(
						Op::Binary {
							out: condition,
							op: Binary::Gt,
							lhs: count,
							rhs: width,
						},
						span,
					)?;
					let past = self.branch(condition, span)?;
					let keep = self.pc();
					self.emit(
						Op::Binary {
							out: lo,
							op: Binary::Add,
							lhs: lo,
							rhs: count,
						},
						span,
					)?;
					let jump = self.emit(Op::Jump { target: 0 }, span)?;
					let none = self.pc();
					self.emit(
						Op::Literal {
							out: empty,
							value: Value::Bool(true),
						},
						span,
					)?;
					let end = self.pc();
					self.function.patch(
						past,
						Op::Branch {
							condition,
							yes: none,
							no: keep,
						},
					)?;
					self.function.patch(jump, Op::Jump { target: end })?;
				}
				Layer::Take { count } => {
					self.emit(
						Op::Binary {
							out: condition,
							op: Binary::Eq,
							lhs: count,
							rhs: zero,
						},
						span,
					)?;
					let nothing = self.branch(condition, span)?;
					let compare = self.pc();
					// `count - 1 < width`: the window shrinks to `count` offsets.
					self.emit(
						Op::Binary {
							out: count,
							op: Binary::Sub,
							lhs: count,
							rhs: one,
						},
						span,
					)?;
					self.emit(
						Op::Binary {
							out: condition,
							op: Binary::Lt,
							lhs: count,
							rhs: width,
						},
						span,
					)?;
					let shrink = self.branch(condition, span)?;
					let set = self.pc();
					self.emit(
						Op::Binary {
							out: last,
							op: Binary::Add,
							lhs: lo,
							rhs: count,
						},
						span,
					)?;
					let jump = self.emit(Op::Jump { target: 0 }, span)?;
					let none = self.pc();
					self.emit(
						Op::Literal {
							out: empty,
							value: Value::Bool(true),
						},
						span,
					)?;
					let end = self.pc();
					self.function.patch(
						nothing,
						Op::Branch {
							condition,
							yes: none,
							no: compare,
						},
					)?;
					self.function.patch(
						shrink,
						Op::Branch {
							condition,
							yes: set,
							no: end,
						},
					)?;
					self.function.patch(jump, Op::Jump { target: end })?;
				}
				_ => return Err(Error::new(ErrorKind::InvalidCode, "rev window")),
			}
		}
		let mut rest = Vec::try_with_capacity(below - counted)?;
		for layer in &setup.layers[counted..] {
			rest.try_push(*layer)?;
		}
		setup.layers = rest;
		setup.window = Some(Window { empty, lo, last });
		Ok(())
	}

	pub(super) fn literal(&mut self, value: Value, span: Span) -> Result<u32> {
		let out = self.slot()?;
		self.emit(Op::Literal { out, value }, span)?;
		Ok(out)
	}

	fn call_value(&mut self, out: u32, value: u32, args: &[u32], span: Span) -> Result<()> {
		let (args_start, args_len) = self.function.arguments(args)?;
		self.emit(
			Op::CallValue {
				out,
				value,
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(())
	}

	/// The next source element into `out`, or a jump recorded in `exhausted`.
	fn source_next(
		&mut self,
		setup: &Setup,
		out: u32,
		exhausted: &mut Vec<Exhausted>,
		span: Span,
	) -> Result<()> {
		let Some(window) = setup.window else {
			let pc = self.emit(
				Op::IterNext {
					out,
					iterator: setup.node,
					none: 0,
				},
				span,
			)?;
			exhausted.try_push(Exhausted::Next {
				pc,
				out,
				iterator: setup.node,
			})?;
			return Ok(());
		};
		let pc = self.branch(window.empty, span)?;
		exhausted.try_push(Exhausted::Branch {
			pc,
			condition: window.empty,
			no: pc + 1,
		})?;
		self.intrinsic(Intrinsic::RevAt, &[setup.node, window.last], out, span)?;
		self.emit(
			Op::Binary {
				out: setup.condition,
				op: Binary::Eq,
				lhs: window.last,
				rhs: window.lo,
			},
			span,
		)?;
		let at_front = self.branch(setup.condition, span)?;
		let step = self.pc();
		self.emit(
			Op::Binary {
				out: window.last,
				op: Binary::Sub,
				lhs: window.last,
				rhs: setup.one,
			},
			span,
		)?;
		let jump = self.emit(Op::Jump { target: 0 }, span)?;
		let done = self.pc();
		self.emit(
			Op::Literal {
				out: window.empty,
				value: Value::Bool(true),
			},
			span,
		)?;
		let end = self.pc();
		self.function.patch(
			at_front,
			Op::Branch {
				condition: setup.condition,
				yes: done,
				no: step,
			},
		)?;
		self.function.patch(jump, Op::Jump { target: end })
	}

	/// The next element of the chain's first `layers` adapters into `out`, or
	/// a jump recorded in `exhausted`. Each adapter behaves as its stock
	/// `next`: `take` stops without pulling once its count is spent; `skip`
	/// pulls and discards until its count is spent; the function value of a
	/// closure adapter runs once per element it pulls.
	fn chain_next(
		&mut self,
		setup: &Setup,
		layers: usize,
		out: u32,
		exhausted: &mut Vec<Exhausted>,
		span: Span,
	) -> Result<()> {
		let Some(index) = layers.checked_sub(1) else {
			return self.source_next(setup, out, exhausted, span);
		};
		let condition = setup.condition;
		match setup.layers[index] {
			Layer::Take { count } => {
				self.emit(
					Op::Binary {
						out: condition,
						op: Binary::Eq,
						lhs: count,
						rhs: setup.zero,
					},
					span,
				)?;
				let pc = self.branch(condition, span)?;
				let no = self.pc();
				exhausted.try_push(Exhausted::Branch { pc, condition, no })?;
				self.emit(
					Op::Binary {
						out: count,
						op: Binary::Sub,
						lhs: count,
						rhs: setup.one,
					},
					span,
				)?;
				self.chain_next(setup, index, out, exhausted, span)
			}
			Layer::Skip { count } => {
				let top = self.pc();
				self.chain_next(setup, index, out, exhausted, span)?;
				self.emit(
					Op::Binary {
						out: condition,
						op: Binary::Eq,
						lhs: count,
						rhs: setup.zero,
					},
					span,
				)?;
				let pc = self.branch(condition, span)?;
				let discard = self.pc();
				self.emit(Op::Release { value: out }, span)?;
				self.emit(
					Op::Binary {
						out: count,
						op: Binary::Sub,
						lhs: count,
						rhs: setup.one,
					},
					span,
				)?;
				self.emit(Op::Jump { target: top }, span)?;
				let done = self.pc();
				self.function.patch(
					pc,
					Op::Branch {
						condition,
						yes: done,
						no: discard,
					},
				)
			}
			Layer::Map { function, input } => {
				self.chain_next(setup, index, input, exhausted, span)?;
				self.call_value(out, function, &[input], span)?;
				self.emit(Op::Release { value: input }, span)?;
				Ok(())
			}
			Layer::Filter { function, test } => {
				let top = self.pc();
				self.chain_next(setup, index, out, exhausted, span)?;
				self.call_value(test, function, &[out], span)?;
				let pc = self.branch(test, span)?;
				let discard = self.pc();
				self.emit(Op::Release { value: out }, span)?;
				self.emit(Op::Jump { target: top }, span)?;
				let done = self.pc();
				self.function.patch(
					pc,
					Op::Branch {
						condition: test,
						yes: done,
						no: discard,
					},
				)
			}
			Layer::FilterMap {
				function,
				input,
				result,
			} => {
				let top = self.pc();
				self.chain_next(setup, index, input, exhausted, span)?;
				self.call_value(result, function, &[input], span)?;
				self.emit(Op::Release { value: input }, span)?;
				self.intrinsic(Intrinsic::OptionSome, &[result], condition, span)?;
				let pc = self.branch(condition, span)?;
				let none = self.pc();
				self.emit(Op::Release { value: result }, span)?;
				self.emit(Op::Jump { target: top }, span)?;
				let some = self.pc();
				self.emit(
					Op::TupleField {
						out,
						value: result,
						index: setup.zero,
					},
					span,
				)?;
				self.emit(Op::Release { value: result }, span)?;
				self.function.patch(
					pc,
					Op::Branch {
						condition,
						yes: some,
						no: none,
					},
				)
			}
			Layer::FlatMap {
				function,
				input,
				result,
				inner,
				active,
			} => {
				let top = self.pc();
				let pc = self.branch(active, span)?;
				let pull = self.pc();
				let next = self.emit(
					Op::IterNext {
						out,
						iterator: inner,
						none: 0,
					},
					span,
				)?;
				let found = self.emit(Op::Jump { target: 0 }, span)?;
				let drained = self.pc();
				self.emit(Op::Release { value: inner }, span)?;
				self.emit(
					Op::Literal {
						out: active,
						value: Value::Bool(false),
					},
					span,
				)?;
				let fetch = self.pc();
				self.chain_next(setup, index, input, exhausted, span)?;
				self.call_value(result, function, &[input], span)?;
				self.emit(Op::Release { value: input }, span)?;
				self.intrinsic(Intrinsic::IntoIter, &[result], inner, span)?;
				self.emit(Op::Release { value: result }, span)?;
				self.emit(
					Op::Literal {
						out: active,
						value: Value::Bool(true),
					},
					span,
				)?;
				self.emit(Op::Jump { target: top }, span)?;
				let done = self.pc();
				self.function.patch(
					pc,
					Op::Branch {
						condition: active,
						yes: pull,
						no: fetch,
					},
				)?;
				self.function.patch(
					next,
					Op::IterNext {
						out,
						iterator: inner,
						none: drained,
					},
				)?;
				self.function.patch(found, Op::Jump { target: done })
			}
			Layer::Enumerate { count, input } => {
				self.chain_next(setup, index, input, exhausted, span)?;
				let (args_start, args_len) = self.function.arguments(&[count, input])?;
				self.emit(
					Op::List {
						out,
						tag: Type::Tuple,
						args_start,
						args_len,
					},
					span,
				)?;
				self.emit(Op::Release { value: input }, span)?;
				self.emit(
					Op::Binary {
						out: count,
						op: Binary::Add,
						lhs: count,
						rhs: setup.one,
					},
					span,
				)?;
				Ok(())
			}
			Layer::Chain { second, first } => {
				let pc = self.branch(first, span)?;
				let head = self.pc();
				let mut drained = Vec::new();
				self.chain_next(setup, index, out, &mut drained, span)?;
				let found = self.emit(Op::Jump { target: 0 }, span)?;
				// Stock drops the exhausted first part: its iterators, and the
				// leases they hold, end here.
				let fuse = self.pc();
				self.patch_exhausted(&drained, fuse)?;
				self.emit(
					Op::Literal {
						out: first,
						value: Value::Bool(false),
					},
					span,
				)?;
				self.emit(Op::Release { value: setup.node }, span)?;
				for layer in &setup.layers[..index] {
					let held = match *layer {
						Layer::FlatMap { inner, .. } => inner,
						Layer::Chain { second, .. } => second,
						_ => continue,
					};
					self.emit(Op::Release { value: held }, span)?;
				}
				let tail = self.pc();
				let next = self.emit(
					Op::IterNext {
						out,
						iterator: second,
						none: 0,
					},
					span,
				)?;
				exhausted.try_push(Exhausted::Next {
					pc: next,
					out,
					iterator: second,
				})?;
				let done = self.pc();
				self.function.patch(
					pc,
					Op::Branch {
						condition: first,
						yes: head,
						no: tail,
					},
				)?;
				self.function.patch(found, Op::Jump { target: done })
			}
		}
	}

	fn branch(&mut self, condition: u32, span: Span) -> Result<u32> {
		self.emit(
			Op::Branch {
				condition,
				yes: 0,
				no: 0,
			},
			span,
		)
	}

	fn patch_exhausted(&mut self, exhausted: &[Exhausted], target: u32) -> Result<()> {
		for exit in exhausted {
			match *exit {
				Exhausted::Next { pc, out, iterator } => self.function.patch(
					pc,
					Op::IterNext {
						out,
						iterator,
						none: target,
					},
				)?,
				Exhausted::Branch { pc, condition, no } => self.function.patch(
					pc,
					Op::Branch {
						condition,
						yes: target,
						no,
					},
				)?,
			}
		}
		Ok(())
	}

	/// A loop over every element: `body` runs with the element in `element`.
	fn chain_loop(
		&mut self,
		setup: &Setup,
		element: u32,
		span: Span,
		body: &mut dyn FnMut(&mut Self) -> Result<()>,
	) -> Result<()> {
		let mut exhausted = Vec::new();
		let start = self.pc();
		self.chain_next(setup, setup.layers.len(), element, &mut exhausted, span)?;
		body(self)?;
		self.emit(Op::Jump { target: start }, span)?;
		let end = self.pc();
		self.patch_exhausted(&exhausted, end)
	}

	pub(super) fn terminal_arity(end: End) -> usize {
		match end {
			End::Terminal(terminal) => terminal.arity(),
			End::Next => 1,
			End::Closure(closure) => closure.arity(),
		}
	}

	#[cold]
	#[inline(never)]
	fn call_terminal(
		&mut self,
		call: &hir::ExprCall<'_>,
		end: End,
		chain: Chain,
		out: u32,
		span: Span,
	) -> Result<()> {
		self.chain_proof(&chain, end, span)?;
		let mark = self.next;
		let setup = self.chain_setup(&chain, span)?;
		// A consumer with arguments evaluates them first.
		if setup.packed && !matches!(end, End::Closure(_)) {
			let hir::Call::Associated { hash, .. } = call.call else {
				return Err(Error::new(ErrorKind::InvalidCode, "chain consumer"));
			};
			self.check_packed(setup.node, Some(hash), span)?;
		}
		self.terminal_body(
			&setup,
			end,
			matches!(chain.source, Source::Held(_)),
			Some(call),
			out,
			span,
		)?;
		self.pop_to(mark, span)
	}

	/// Lower the same consumer over the incoming materialized cursor in slot zero.
	/// Scratch and locations belong to the generated function. Caller locals and
	/// any held borrow on the receiver are preserved.
	pub(super) fn make_terminal_body(
		&mut self,
		end: End,
		protocol_next: bool,
		span: Span,
	) -> Result<Function> {
		let arity = match end {
			End::Terminal(t) => {
				self.transaction.iter_terminal(self.context, t)?;
				t.arity()
			}
			End::Closure(c) => {
				self.transaction.iter_closure(self.context, c)?;
				c.arity()
			}
			End::Next => return Err(self.refused(span, Refusal::Method)),
		};
		let mut cx = self.callable_frame(arity as u32)?;
		let out = cx.slot()?;
		if protocol_next {
			cx.intrinsic(Intrinsic::RequireNext, &[0], out, span)?;
		}
		let mut setup = Setup {
			node: 0,
			layers: Vec::new(),
			window: None,
			zero: 0,
			one: 0,
			condition: 0,
			packed: false,
		};
		cx.shared_slots(&mut setup, span)?;
		cx.terminal_body(&setup, end, true, None, out, span)?;
		cx.emit(Op::Return { value: out }, span)?;
		cx.function.slots = cx.high;
		cx.function
			.locations
			.fill(super::super::code::TRANSPARENT_SORT_LOCATION);
		Ok(cx.function)
	}

	fn terminal_body(
		&mut self,
		setup: &Setup,
		end: End,
		held: bool,
		call: Option<&hir::ExprCall<'_>>,
		out: u32,
		span: Span,
	) -> Result<()> {
		let element = self.slot()?;
		match end {
			End::Next => {
				let mut exhausted = Vec::new();
				self.chain_next(setup, setup.layers.len(), element, &mut exhausted, span)?;
				self.emit(
					Op::Variant {
						out,
						tag: Type::Option,
						success: true,
						payload: Some(element),
					},
					span,
				)?;
				let jump = self.emit(Op::Jump { target: 0 }, span)?;
				let none = self.pc();
				self.patch_exhausted(&exhausted, none)?;
				self.emit(
					Op::Variant {
						out,
						tag: Type::Option,
						success: false,
						payload: None,
					},
					span,
				)?;
				let after = self.pc();
				self.function.patch(jump, Op::Jump { target: after })?;
			}
			End::Terminal(Terminal::Count) => {
				self.emit(
					Op::Literal {
						out,
						value: Value::U64(0),
					},
					span,
				)?;
				let one = setup.one;
				self.chain_loop(setup, element, span, &mut |cx| {
					cx.emit(
						Op::Binary {
							out,
							op: Binary::Add,
							lhs: out,
							rhs: one,
						},
						span,
					)?;
					Ok(())
				})?;
			}
			End::Terminal(Terminal::Collect(collection)) => {
				self.collect(setup, collection, held, element, out, span)?
			}
			End::Terminal(Terminal::Sum(number)) => {
				self.fold(setup, number, Intrinsic::Sum, element, out, span)?
			}
			End::Terminal(Terminal::Product(number)) => {
				self.fold(setup, number, Intrinsic::Product, element, out, span)?
			}
			End::Terminal(Terminal::Skip | Terminal::Take) => {
				return Err(Error::new(ErrorKind::InvalidCode, "adapter terminal"));
			}
			End::Closure(closure) => {
				if let Some(call) = call {
					self.consume(call, setup, closure, element, out, span)?;
				} else {
					let callback = if closure == Closure::Fold {
						self.emit(Op::Copy { out, value: 1 }, span)?;
						2
					} else {
						1
					};
					let callback = self.own_callback(u32::from(callback), callback, span)?;
					self.consume_callback(setup, closure, element, out, callback, span)?;
				}
			}
		}
		Ok(())
	}

	/// Follow the same local initializer/assignment evidence used for direct
	/// receiver proofs. The terminal consumes the binding, never its initializer.
	/// A field, capture or argument without that evidence keeps its original route.
	fn held_source(&self, id: hir::ExprId, closure: bool, fuel: &mut usize) -> bool {
		use hir::ExprKind as E;
		let Some(next) = fuel.checked_sub(1) else {
			return false;
		};
		*fuel = next;
		let Some(expr) = self.exprs.get_checked(id) else {
			return false;
		};
		match expr.kind {
			E::Group(inner) => self.held_source(inner, closure, fuel),
			E::Variable(v) => {
				self.text_init(v)
					.is_some_and(|init| self.held_source(init, closure, fuel))
					&& self.exprs.expressions().all(|e| {
						let (mut lhs, rhs) = match e.kind {
							E::Assign(a) => (a.lhs, Some(a.rhs)),
							E::Binary(b) if b.op.is_assign() => (b.lhs, None),
							_ => return true,
						};
						loop {
							match self.exprs.get_checked(lhs).map(|e| e.kind) {
								Some(E::Group(inner)) => lhs = inner,
								Some(E::Variable(x)) if v == x => {
									return rhs
										.is_some_and(|id| self.held_source(id, closure, fuel));
								}
								Some(_) => return true,
								None => return false,
							}
						}
					})
			}
			E::Call(call) => match call.call {
				hir::Call::Meta { hash } => {
					hash == RANGE && call.args.len() == 2
						|| closure && self.pipeline_shape(id, 0).is_some_and(|s| s.len() == 1)
				}
				hir::Call::Associated { target, hash, .. }
					if self.opaque.and_then(|p| p.exact(target)).is_none()
						&& !self.constants.method_script.closed(hash) =>
				{
					if hash == Name::Iter.hash() {
						return self.context.iter_method(Name::Iter) && call.args.is_empty();
					}
					closure && self.pipeline_shape(id, 0).is_some_and(|s| s.len() == 1)
				}
				_ => false,
			},
			_ => false,
		}
	}

	/// `fold`, `reduce`, `find`, `any` and `all`: their arguments evaluate
	/// after the chain, as stock's call operands do.
	fn consume(
		&mut self,
		call: &hir::ExprCall<'_>,
		setup: &Setup,
		closure: Closure,
		element: u32,
		out: u32,
		span: Span,
	) -> Result<()> {
		let args = call.args;
		if closure == Closure::Fold {
			self.expr_into(
				*args
					.first()
					.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "fold initializer"))?,
				out,
			)?;
		}
		let f = *args
			.last()
			.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "consumer callback"))?;
		let lacks = match call.call {
			hir::Call::Associated { hash, .. } if setup.packed => Some((setup.node, Some(hash))),
			_ => None,
		};
		let arg = if closure == Closure::Fold { 2 } else { 1 };
		let function = self.function_operand(f, arg, lacks, span)?;
		self.consume_callback(setup, closure, element, out, function, span)
	}

	fn consume_callback(
		&mut self,
		setup: &Setup,
		closure: Closure,
		element: u32,
		out: u32,
		function: u32,
		span: Span,
	) -> Result<()> {
		match closure {
			Closure::Fold => self.chain_loop(setup, element, span, &mut |cx| {
				cx.call_value(out, function, &[out, element], span)?;
				cx.emit(Op::Release { value: element }, span)?;
				Ok(())
			}),
			Closure::Reduce => {
				let acc = self.slot()?;
				let mut empty = Vec::new();
				self.chain_next(setup, setup.layers.len(), acc, &mut empty, span)?;
				self.chain_loop(setup, element, span, &mut |cx| {
					cx.call_value(acc, function, &[acc, element], span)?;
					cx.emit(Op::Release { value: element }, span)?;
					Ok(())
				})?;
				self.emit(
					Op::Variant {
						out,
						tag: Type::Option,
						success: true,
						payload: Some(acc),
					},
					span,
				)?;
				let jump = self.emit(Op::Jump { target: 0 }, span)?;
				let none = self.pc();
				self.patch_exhausted(&empty, none)?;
				self.emit(
					Op::Variant {
						out,
						tag: Type::Option,
						success: false,
						payload: None,
					},
					span,
				)?;
				let after = self.pc();
				self.function.patch(jump, Op::Jump { target: after })
			}
			Closure::Find | Closure::Any | Closure::All => {
				let test = self.slot()?;
				let mut exhausted = Vec::new();
				let start = self.pc();
				self.chain_next(setup, setup.layers.len(), element, &mut exhausted, span)?;
				self.call_value(test, function, &[element], span)?;
				let pc = self.branch(test, span)?;
				let again = self.pc();
				self.emit(Op::Release { value: element }, span)?;
				self.emit(Op::Jump { target: start }, span)?;
				// `find`/`any` stop at the first true; `all` at the first false.
				let stop = self.pc();
				match closure {
					Closure::Find => self.emit(
						Op::Variant {
							out,
							tag: Type::Option,
							success: true,
							payload: Some(element),
						},
						span,
					)?,
					_ => self.emit(
						Op::Literal {
							out,
							value: Value::Bool(closure == Closure::Any),
						},
						span,
					)?,
				};
				let jump = self.emit(Op::Jump { target: 0 }, span)?;
				let none = self.pc();
				self.patch_exhausted(&exhausted, none)?;
				match closure {
					Closure::Find => self.emit(
						Op::Variant {
							out,
							tag: Type::Option,
							success: false,
							payload: None,
						},
						span,
					)?,
					_ => self.emit(
						Op::Literal {
							out,
							value: Value::Bool(closure == Closure::All),
						},
						span,
					)?,
				};
				let after = self.pc();
				self.function.patch(jump, Op::Jump { target: after })?;
				let (yes, no) = if closure == Closure::All {
					(again, stop)
				} else {
					(stop, again)
				};
				self.function.patch(
					pc,
					Op::Branch {
						condition: test,
						yes,
						no,
					},
				)
			}
			_ => Err(Error::new(ErrorKind::InvalidCode, "consumer")),
		}
	}

	/// Collection asks the outer adapter for its size hint before the
	/// first pull. Preserve the observable cursor reads, using the counts
	/// and right iterators already evaluated during setup.
	fn read_hint(&mut self, setup: &Setup, layers: usize, span: Span) -> Result<()> {
		let condition = setup.condition;
		let Some(index) = layers.checked_sub(1) else {
			return self.intrinsic(Intrinsic::ReadCursor, &[setup.node], condition, span);
		};
		match setup.layers[index] {
			Layer::FilterMap { .. } => Ok(()),
			Layer::Take { count } => {
				self.emit(
					Op::Binary {
						out: condition,
						op: Binary::Eq,
						lhs: count,
						rhs: setup.zero,
					},
					span,
				)?;
				let pc = self.branch(condition, span)?;
				let no = self.pc();
				self.read_hint(setup, index, span)?;
				let yes = self.pc();
				self.function.patch(pc, Op::Branch { condition, yes, no })
			}
			Layer::Chain { second, .. } => {
				self.read_hint(setup, index, span)?;
				self.intrinsic(Intrinsic::ReadCursor, &[second], condition, span)
			}
			Layer::Skip { .. }
			| Layer::Map { .. }
			| Layer::Filter { .. }
			| Layer::FlatMap { .. }
			| Layer::Enumerate { .. } => self.read_hint(setup, index, span),
		}
	}

	/// The slot of what the chain promises before the first pull: an iterator
	/// or a number, see `Store::promise`. `None` if it is nothing for every
	/// source.
	fn promise(&mut self, setup: &Setup, span: Span) -> Result<Option<u32>> {
		// A filter promises nothing, so only what follows the last one counts.
		let filter = setup.layers.iter().rposition(|layer| {
			matches!(
				layer,
				Layer::Filter { .. } | Layer::FilterMap { .. } | Layer::FlatMap { .. }
			)
		});
		let mut promise = match (filter, setup.window) {
			(Some(_), _) => None,
			(None, None) => Some(setup.node),
			(None, Some(window)) => {
				let room = self.literal(Value::U64(0), span)?;
				let pc = self.branch(window.empty, span)?;
				let no = self.pc();
				let ends = [window.lo, window.last];
				self.intrinsic(Intrinsic::PromiseWindow, &ends, room, span)?;
				let branch = Op::Branch {
					condition: window.empty,
					yes: self.pc(),
					no,
				};
				self.function.patch(pc, branch)?;
				Some(room)
			}
		};
		for layer in &setup.layers[filter.map_or(0, |at| at + 1)..] {
			let (step, by) = match (*layer, promise) {
				(Layer::Take { count }, Some(_)) => (Intrinsic::PromiseTake, count),
				(Layer::Skip { count }, Some(_)) => (Intrinsic::PromiseSkip, count),
				(Layer::Chain { second, .. }, Some(_)) => (Intrinsic::PromiseChain, second),
				(Layer::Chain { second, .. }, None) => {
					promise = Some(second);
					continue;
				}
				_ => continue,
			};
			if let Some(before) = promise {
				let room = self.slot()?;
				self.intrinsic(step, &[before, by], room, span)?;
				promise = Some(room);
			}
		}
		Ok(promise)
	}

	fn collect(
		&mut self,
		setup: &Setup,
		collection: Collection,
		held: bool,
		element: u32,
		out: u32,
		span: Span,
	) -> Result<()> {
		if held && collection != Collection::String {
			self.read_hint(setup, setup.layers.len(), span)?;
		}
		let (args_start, args_len) = self.function.arguments(&[])?;
		match collection {
			Collection::Vec | Collection::Tuple => {
				let vec = if collection == Collection::Vec {
					out
				} else {
					self.slot()?
				};
				let room = if collection == Collection::Vec {
					self.promise(setup, span)?
				} else {
					None
				};
				if let Some(room) = room {
					self.intrinsic(Intrinsic::Reserved, &[room], vec, span)?;
				} else {
					self.emit(
						Op::List {
							out: vec,
							tag: Type::Vec,
							args_start,
							args_len,
						},
						span,
					)?;
				}
				self.chain_loop(setup, element, span, &mut |cx| {
					cx.emit(
						Op::Push {
							value: vec,
							new: element,
						},
						span,
					)?;
					Ok(())
				})?;
				if collection == Collection::Tuple {
					self.intrinsic(Intrinsic::IntoTuple, &[vec], out, span)?;
				}
			}
			Collection::Object | Collection::String => {
				if collection == Collection::Object {
					self.emit(
						Op::Record {
							out,
							tag: Type::Object,
							args_start,
							args_len,
						},
						span,
					)?;
				} else {
					let text = self.function.string("")?;
					self.emit(Op::String { out, text }, span)?;
				}
				let step = if collection == Collection::Object {
					Intrinsic::Insert
				} else {
					Intrinsic::Append
				};
				let unit = self.slot()?;
				self.chain_loop(setup, element, span, &mut |cx| {
					if held && collection == Collection::String {
						// Stock pushes char fragments into the growing String. Use
						// that allocation policy for the newly admitted cursor.
						let condition = setup.condition;
						cx.emit(
							Op::Is {
								out: condition,
								value: element,
								tag: Type::Char,
								negate: false,
							},
							span,
						)?;
						let branch = cx.branch(condition, span)?;
						let yes = cx.pc();
						cx.emit(
							Op::Push {
								value: out,
								new: element,
							},
							span,
						)?;
						let jump = cx.emit(Op::Jump { target: 0 }, span)?;
						let no = cx.pc();
						cx.intrinsic(step, &[out, element], unit, span)?;
						cx.function
							.patch(branch, Op::Branch { condition, yes, no })?;
						cx.function.patch(jump, Op::Jump { target: cx.pc() })
					} else {
						cx.intrinsic(step, &[out, element], unit, span)
					}
				})?;
			}
		}
		Ok(())
	}

	/// `sum`/`product`: the first element seeds the accumulator in the
	/// turbofish type; an empty chain gives that type's zero or one.
	fn fold(
		&mut self,
		setup: &Setup,
		number: Number,
		step: Intrinsic,
		element: u32,
		out: u32,
		span: Span,
	) -> Result<()> {
		let mut empty = Vec::new();
		self.chain_next(setup, setup.layers.len(), element, &mut empty, span)?;
		self.intrinsic(Intrinsic::Seed(number), &[element], out, span)?;
		self.chain_loop(setup, element, span, &mut |cx| {
			cx.intrinsic(step, &[out, element], out, span)
		})?;
		let jump = self.emit(Op::Jump { target: 0 }, span)?;
		let none = self.pc();
		self.patch_exhausted(&empty, none)?;
		let product = step == Intrinsic::Product;
		let value = match number {
			Number::I64 => Value::I64(i64::from(product)),
			Number::U64 => Value::U64(u64::from(product)),
			Number::F64 => Value::F64(if product { 1.0 } else { 0.0 }),
		};
		self.emit(Op::Literal { out, value }, span)?;
		let after = self.pc();
		self.function.patch(jump, Op::Jump { target: after })
	}

	/// The chain at `id` if it is written in place and has an adapter.
	fn placed_chain(&self, id: hir::ExprId) -> Option<Chain> {
		self.chain(id)
			.filter(|chain| !chain.adapters.is_empty())
			.or_else(|| self.placed_text_chain(id))
	}

	/// `skip` and `take` in place over a text iterator in a local.
	fn placed_text_chain(&self, mut id: hir::ExprId) -> Option<Chain> {
		use hir::ExprKind as E;
		let mut adapters = Vec::new();
		while self.pipeline_shape(id, 0)?.len() > 1 {
			let expr = self.exprs.get(id);
			let c = match expr.kind {
				E::Group(inner) => {
					id = inner;
					continue;
				}
				E::Call(c) => c,
				_ => return None,
			};
			let hir::Call::Associated { target, hash, .. } = c.call else {
				return None;
			};
			let step = match (Terminal::from_hash(hash)?, c.args) {
				(Terminal::Skip, &[n]) => Step::Skip(n),
				(Terminal::Take, &[n]) => Step::Take(n),
				_ => return None,
			};
			let span = expr.span;
			adapters.try_push(Adapter { step, span }).ok()?;
			id = target;
		}
		adapters.reverse();
		let source = Source::Text(id);
		(!adapters.is_empty()).then_some(Chain { source, adapters })
	}

	/// Whether `call` passes a chain written in place to the library's `extend`.
	/// With an `extend` of a script the chain is a value like any other.
	#[cold]
	#[inline(never)]
	pub(super) fn extends_by_chain(&self, call: &hir::ExprCall<'_>, name: Hash) -> bool {
		name == Hash::ident("extend")
			&& !self.constants.method_script.closed(name)
			&& call.args.iter().any(|&id| self.placed_chain(id).is_some())
	}

	/// `extend` with a chain written in place, as a method of `target` or as the
	/// function `path`. The chain is built with the other arguments, before the
	/// method is looked up, and drawn after the vector is held. Nothing here
	/// passes the chain on as a value, and a call with another count of
	/// arguments fails. The iterator of a packed array goes to the ordinary
	/// function, which rejects it.
	#[cold]
	#[inline(never)]
	pub(super) fn extend_by_chain(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: Option<hir::ExprId>,
		path: Option<Hash>,
		out: u32,
		span: Span,
	) -> Result<()> {
		let name = Hash::ident("extend");
		let mark = self.next;
		let mut values = Vec::try_with_capacity(call.args.len() + 1)?;
		let mut last = None;
		for id in target.into_iter().chain(call.args.iter().copied()) {
			let Some(chain) = self.placed_chain(id).filter(|_| !values.is_empty()) else {
				values.try_push(self.expr(id)?)?;
				last = None;
				continue;
			};
			self.chain_proof(&chain, End::Next, span)?;
			let setup = self.chain_setup(&chain, span)?;
			values.try_push(setup.node)?;
			last = chain.adapters.last().map(|a| (setup, a.step.type_name()));
		}
		let [receiver, _] = values[..] else {
			self.extend_count_error(&values, path, name, out, span)?;
			return self.pop_to(mark, span);
		};
		let (setup, found) = last.ok_or_else(|| self.refused(span, Refusal::Method))?;
		let found = match path {
			Some(path) => {
				self.host_callable(path, span)?
					.ok_or_else(|| self.refused(span, Refusal::Method))?;
				Value::Bool(true)
			}
			None => {
				self.shared_method_everywhere(name, span)?;
				let token = self.slot()?;
				self.emit_missing(&values, name, false, token, span)?;
				if setup.packed {
					let pc = self.packed_branch(setup.node, span)?;
					self.call_value(out, token, &values, span)?;
					self.patch_packed(pc)?;
				}
				let index = TypeName::ADAPTERS.iter().position(|&t| t == found);
				Value::U64(index.unwrap_or_default() as u64)
			}
		};
		let found = self.literal(found, span)?;
		let hold = self.slot()?;
		let (args_start, args_len) = self.function.arguments(&[receiver, found])?;
		self.emit(
			Op::Call {
				out: hold,
				function: super::super::code::HOLD_VECTOR,
				args_start,
				args_len,
			},
			span,
		)?;
		if setup.packed && path.is_some() {
			// The function converts its second argument here.
			let pc = self.packed_branch(setup.node, span)?;
			let out = self.slot()?;
			self.intrinsic(Intrinsic::IntoIter, &[setup.node], out, span)?;
			self.patch_packed(pc)?;
		}
		let element = self.slot()?;
		self.chain_loop(&setup, element, span, &mut |cx| {
			let push = Op::Push {
				value: hold,
				new: element,
			};
			cx.emit(push, span)?;
			Ok(())
		})?;
		self.pop_to(mark, span)?;
		self.unit_into(out, span)
	}

	/// `extend_by_chain` for a path. Out of line, since lowering recurses
	/// through the frame of its caller.
	#[cold]
	#[inline(never)]
	pub(super) fn extend_path_by_chain(
		&mut self,
		call: &hir::ExprCall<'_>,
		path: Hash,
		out: u32,
		span: Span,
	) -> Result<bool> {
		self.extend_by_chain(call, None, Some(path), out, span)?;
		Ok(true)
	}

	/// A call of `extend` with a chain and too many arguments. No function that
	/// it can reach takes them, so it always fails.
	fn extend_count_error(
		&mut self,
		values: &[u32],
		path: Option<Hash>,
		name: Hash,
		out: u32,
		span: Span,
	) -> Result<()> {
		let Some(path) = path else {
			self.shared_method_everywhere(name, span)?;
			return self.emit_missing(values, name, true, out, span);
		};
		let callee = self.slot()?;
		if !self.host_value(path, callee, span)? {
			return Err(self.refused(span, Refusal::Method));
		}
		self.call_value(out, callee, values, span)
	}

	/// Admits a call of the method `name` with any receiver.
	fn shared_method_everywhere(&mut self, name: Hash, span: Span) -> Result<()> {
		let at = self.location(span);
		let resolve = &mut *self.resolve;
		self.transaction
			.dynamic_method(
				self.context,
				self.constants,
				self.pool,
				name,
				&mut |item, native| {
					let target = match native {
						Some(body) => Resolve::NativeMethod { hash: item, body },
						None => Resolve::Script(item),
					};
					resolve(target, at)
				},
			)
			.map_err(|e| e.at(at))
	}

	/// `for` over a direct chain with at least one adapter.
	#[cold]
	#[inline(never)]
	pub(super) fn terminal_for(
		&mut self,
		for_: &hir::ExprFor<'hir>,
		out: Option<u32>,
		span: Span,
	) -> Result<()> {
		let chain = self
			.adapted_chain(for_.iter)
			.ok_or_else(|| self.refused(span, Refusal::Method))?;
		self.chain_proof(&chain, End::Next, span)?;
		if let Some(out) = out {
			self.unit_into(out, span)?;
		}
		let vars = self.variables.len();
		let mark = self.next;
		let setup = self.chain_setup(&chain, span)?;
		if setup.packed {
			// The loop reports that it cannot iterate.
			let at = self.exprs.get(for_.iter).span;
			let pc = self.packed_branch(setup.node, at)?;
			let out = self.slot()?;
			self.emit(
				Op::IterStart {
					out,
					value: setup.node,
				},
				at,
			)?;
			self.patch_packed(pc)?;
		}
		let binding = self.slot()?;
		let destructure = !matches!(
			for_.binding.pat.kind,
			hir::PatKind::Ignore | hir::PatKind::Path(hir::PatPathKind::Ident { .. })
		);
		if !destructure {
			self.bind(&for_.binding.pat, binding)?;
		}
		let mut exhausted = Vec::new();
		let start = self.pc();
		self.chain_next(&setup, setup.layers.len(), binding, &mut exhausted, span)?;
		if destructure {
			self.pattern_local(&for_.binding, binding)?;
		}
		self.loops.try_push(Loop {
			label: for_.label.map(String::try_from).transpose()?,
			start: Some(start),
			cleanup: if destructure { binding + 1 } else { self.next },
			out,
			breaks: Vec::new(),
			valued: false,
		})?;
		self.block(&for_.body, Mode::Discard)?;
		if destructure {
			self.pop_to(binding + 1, span)?;
		}
		self.emit(Op::Jump { target: start }, span)?;
		let end = self.pc();
		self.patch_exhausted(&exhausted, end)?;
		let context = self
			.loops
			.pop()
			.ok_or_else(|| self.refused(span, Refusal::LoopControl))?;
		for pc in context.breaks {
			self.function.patch(pc, Op::Jump { target: end })?;
		}
		self.pop_to(mark, span)?;
		self.variables.truncate(vars);
		Ok(())
	}
}
