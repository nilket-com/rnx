//! Staged FILE input transport. This does not enroll a binding. The binder
//! must prove effects, native lease modes and growth policy before invocation.
//! Existing checked adapters keep their private packets and four-slot ABI.

use super::owned_input::Budget;
use super::{err, Children, ErrorKind, Handle, Payload, Result, Store, Type, Value};
use crate::alloc::{self, String};
use crate::function::host::opaque::Descriptor;
use crate::runtime::{self as rt, Value as Native};
use crate::sync::Arc;
use core::mem::size_of;
use std::vec::Vec;

// Five for generated functions, up to seven for the raw convolution shims.
// The latter still need a checked plan before they can be selected.
const MAX_ARGS: usize = 7;
type NativeResult = core::result::Result<Native, Native>;
type Outcome = std::thread::Result<core::result::Result<Native, rt::VmError>>;

pub(in crate::execution) struct Grants<'a> {
	// A typed FILE Value argument may hide an adapter in a nested container.
	// Only the exact descriptor installed in this invocation is eligible.
	pub registry: Option<&'a rt::RuntimeContext>,
	pub bytes: bool,
	// Exact descriptors from the owner's sealed registry. A hash match does
	// not authorize a different native type or a replacement inspector.
	pub native: &'a [Arc<Descriptor>],
}

struct Node {
	diagnostic: bool,
	handle: Handle,
	// Zero height marks the current DFS path. Keep the completed value
	// even after the wrapper empties its input slots, to observe real takes.
	witness: Option<Native>,
	height: usize,
}

struct Frame<'s> {
	id: usize,
	children: Children<'s>,
	height: usize,
}

struct Builder<'s, 'a> {
	store: &'s Store,
	typed: bool,
	grants: Grants<'a>,
	budget: Budget,
	// Zero is vacant. A slot has one generation for this immutable borrow.
	// Grow only as far as the highest *validated* slot reached by this call.
	index: Vec<usize>,
	nodes: Vec<Node>,
	leaves: Vec<Native>,

	inline: [Option<usize>; 2],
	stack: Vec<Frame<'s>>,
}

pub(in crate::execution) struct CallGraph<'s> {
	_store: &'s Store,
	count: usize,
	called: bool,
	scratch: [Native; MAX_ARGS + 1],
	nodes: Vec<Node>,
	leaves: Vec<Native>,

	pub reserved: usize,
}

/// The graph allocation outlives its immutable borrow of the Store. Keep
/// distinct native owners alive through moves and result projection.
pub(in crate::execution) struct Completed(Vec<Node>);

impl Completed {
	pub fn inputs(&self) -> impl Iterator<Item = Value> + '_ {
		self.0.iter().map(|node| Value::Heap(node.handle))
	}

	/// Children precede parents. Retain each live native handle before a
	/// taken container releases its edges. No second walk or allocation.
	pub fn reconcile(&mut self, store: &mut Store, inspect: bool) -> Result<()> {
		let mut failure = None;
		self.0.retain(|node| {
			let value = Value::Heap(node.handle);
			if node.diagnostic {
				return false;
			}
			if node.witness.is_some() {
				if let Err(e) = store.invalidate(value) {
					failure.get_or_insert(e);
				}
				return false;
			}
			if !matches!(store.payload(node.handle), Ok(Payload::Host { .. })) {
				return false;
			}
			if let Err(e) = store.retain(value) {
				failure.get_or_insert(e);
				return false;
			}
			true
		});
		if inspect {
			for value in self.inputs() {
				if let Err(e) = store.remeasure_adapter(value) {
					failure.get_or_insert(e);
				}
			}
		}
		failure.map_or(Ok(()), Err)
	}

	/// Drop the projected Rust result before checking for escaped aliases.
	/// Run on failed calls and conversion errors too.
	pub fn release(self, store: &mut Store) -> Result<()> {
		let mut failure = None;
		for input in self.inputs() {
			if !store.host_input_released(input) {
				failure.get_or_insert_with(|| err(ErrorKind::AccessConflict));
			}
			if let Err(e) = store.release(input) {
				failure.get_or_insert(e);
			}
		}
		failure.map_or(Ok(()), Err)
	}
}

fn invalid() -> super::Error {
	err(ErrorKind::InvalidCode)
}

fn bytes<T>(n: usize) -> Result<usize> {
	n.checked_mul(size_of::<T>())
		.ok_or_else(|| err(ErrorKind::Overflow))
}

impl<'s> CallGraph<'s> {
	#[cfg(test)]
	pub fn prepare(
		store: &'s Store,
		args: &[Value],
		grants: Grants<'_>,
		credit: usize,
		work: &mut usize,
	) -> Result<Self> {
		Self::prepare_typed(store, args, &[], grants, credit, work)
	}

	pub fn prepare_typed(
		store: &'s Store,
		args: &[Value],
		params: &[rt::conversion::Parameter],
		grants: Grants<'_>,
		credit: usize,
		work: &mut usize,
	) -> Result<Self> {
		use crate::execution::error::{Detail, MovedAccess};
		use rt::conversion::{Conversion as C, Parameter as P};
		if args.len() > MAX_ARGS {
			return Err(err(ErrorKind::Unsupported));
		}
		let mut builder = Builder {
			store,
			typed: !params.is_empty(),
			grants,
			budget: Budget {
				used: 0,
				limit: credit.min(store.host_remaining_bytes()?),
			},
			index: Vec::new(),
			nodes: Vec::new(),
			leaves: Vec::new(),
			inline: [None, None],
			stack: Vec::new(),
		};
		builder.budget.charge(size_of::<Self>())?;
		let mut scratch = core::array::from_fn(|_| Native::empty());
		for (i, (slot, &root)) in scratch.iter_mut().zip(args).enumerate() {
			builder.walk(root, work).map_err(|e| {
				// The transport reads every node. A moved native root instead
				// reports the access requested by its Rust conversion. Do not
				// relabel a moved descendant or a dynamic Value.
				if !matches!(e.detail, Detail::Moved { .. })
					|| !matches!(store.host_tag(root), Ok((Type::Host(_), false)))
				{
					return e;
				}
				let access = match params.get(i) {
					Some(P::FromValue(C::Any(..))) => MovedAccess::Take,
					Some(P::Exclusive(C::Any(..))) => MovedAccess::Write,
					Some(P::Shared(C::Any(..))) => MovedAccess::Read,
					_ => return e,
				};
				e.with_detail(Detail::MovedArgument {
					arg: i as u8,
					access,
				})
			})?;
			*slot = builder.copy(root)?;
		}
		Ok(Self {
			_store: store,
			count: args.len(),
			called: false,
			scratch,
			nodes: builder.nodes,
			leaves: builder.leaves,
			// Conservative until the call ends, including the index and walk stack.
			reserved: builder.budget.used,
		})
	}

	/// Two independent roots, with no possible mutable edges. Project only
	/// a flat vector of integers. For over-rank inputs even the first
	/// element is irrelevant. Never traverse an arbitrary rejected graph.
	pub fn shape(store: &'s Store, shape: Value, dtype: Value) -> Result<Self> {
		let mut builder = Builder {
			store,
			typed: false,
			grants: Grants {
				registry: None,
				bytes: false,
				native: &[],
			},
			budget: Budget {
				used: 0,
				limit: store.host_remaining_bytes()?,
			},
			index: Vec::new(),
			nodes: Vec::new(),
			leaves: Vec::new(),
			inline: [None, None],
			stack: Vec::new(),
		};
		builder
			.budget
			.charge(size_of::<Self>() + store.producer_wrapper_bytes())?;
		let mut scratch = core::array::from_fn(|_| Native::empty());
		let mut rank = 0;
		scratch[0] = Native::unit();
		if let Value::Heap(handle) = shape {
			if let (Type::Vec, true) = store.host_tag(shape)? {
				let payload = store.payload(handle)?;
				let Payload::List { values, .. } = payload else {
					return Err(invalid());
				};
				rank = values.len();
				if rank <= crate::host::FILE_SHAPE_RANK
					&& values
						.iter()
						.all(|v| matches!(v, Value::I64(_) | Value::U64(_)))
				{
					scratch[0] = builder.materialize(payload)?;
				}
			}
		}
		let Value::Heap(text) = dtype else {
			return Err(invalid());
		};
		let payload @ Payload::String(_) = store.payload(text)? else {
			return Err(invalid());
		};
		scratch[1] = builder.materialize(payload)?;
		scratch[2] = Native::from(rank as u64);
		scratch[3] = Native::from((builder.budget.limit - builder.budget.used) as u64);
		Ok(Self {
			_store: store,
			count: 4,
			called: false,
			scratch,
			nodes: builder.nodes,
			leaves: builder.leaves,
			reserved: builder.budget.used,
		})
	}

	/// The binder must already have approved this typed handler. Raw shims
	/// require their own validator and async calls need a wait policy.
	pub fn invoke(&mut self, handler: &rt::FunctionHandler) -> Result<Outcome> {
		let call = handler
			.conversion()
			.filter(|c| !c.asynchronous)
			.ok_or_else(|| err(ErrorKind::Unsupported))?;
		rt::without_vm(|| self.call_once(handler, call.arguments.len()))
	}

	// Retain all witnesses across errors and unwinds. The caller must
	// reconcile them before publishing an outcome.
	fn call_once(&mut self, handler: &rt::FunctionHandler, arity: usize) -> Result<Outcome> {
		if self.called || arity != self.count {
			return Err(invalid());
		}
		// A call cannot be replayed, including after a partial conversion.
		self.called = true;
		Ok(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
			|| {
				handler.call(
					&mut self.scratch,
					rt::Address::new(0),
					arity,
					rt::Output::keep(arity),
				)?;
				Ok(Native::take(&mut self.scratch[arity]))
			},
		)))
	}

	/// Detach the move evidence from the immutable Store borrow. Consume
	/// children first, before invalidating a parent can free their slots.
	/// Use the existing graph allocation even if the wrapper ran out of memory.
	pub fn complete(mut self) -> (Completed, Option<super::Error>) {
		drop(self.scratch);
		self.nodes.sort_unstable_by_key(|n| n.height);
		let mut failure = None;
		// Drop parent witnesses first. With no parent edges remaining a
		// non-native temporary has exactly one owner, its graph witness.
		// Native operands are the Store's own objects and may also occur
		// in the result. Their last-owner check follows result projection.
		for node in self.nodes.iter_mut().rev() {
			let Some(v) = node.witness.take() else {
				failure.get_or_insert_with(invalid);
				continue;
			};
			if !node.diagnostic && v.snapshot().is_some_and(|s| s.is_moved()) {
				node.witness = Some(v);
				continue;
			}
			// A diagnostic leaf has no children or native payload. Like
			// other temporary objects, it may not escape the host call.
			if node.diagnostic {
				if !matches!(v.as_ref(), rt::Repr::Dynamic(leaf) if leaf.is_last_owner()) {
					failure.get_or_insert_with(|| err(ErrorKind::AccessConflict));
				}
				continue;
			}
			// The opt-in contract permits a cursor to read bytes, never
			// mutate the temporary copy. Check after all guards have dropped
			// on every exit, including a raised error or a panic.
			let original = self._store.payload(node.handle);
			if let Ok(Payload::Bytes(bytes)) = original.as_ref() {
				if !v
					.borrow_ref::<rt::Bytes>()
					.is_ok_and(|data| data.as_slice() == bytes.as_slice())
				{
					failure.get_or_insert_with(|| err(ErrorKind::AccessConflict));
				}
			}
			if !matches!(original, Ok(Payload::Host { .. }))
				&& v.as_any().and_then(|obj| obj.owned_ref_count()) != Some(1)
			{
				failure.get_or_insert_with(|| err(ErrorKind::AccessConflict));
			}
		}
		// Inline values and cycle cuts must outlive all parent containers.
		for v in self.leaves {
			if !matches!(v.as_ref(), rt::Repr::Dynamic(leaf) if leaf.is_last_owner()) {
				failure.get_or_insert_with(|| err(ErrorKind::AccessConflict));
			}
		}
		(Completed(self.nodes), failure)
	}

	#[cfg(test)]
	fn finish(self) -> (impl Iterator<Item = Handle> + use<>, Option<super::Error>) {
		let (completed, failure) = self.complete();
		(
			completed
				.0
				.into_iter()
				.filter(|n| n.witness.is_some())
				.map(|n| n.handle),
			failure,
		)
	}

	#[cfg(test)]
	pub fn moved(&self) -> impl Iterator<Item = Handle> + '_ {
		self.nodes.iter().filter_map(|node| {
			node.witness
				.as_ref()?
				.snapshot()?
				.is_moved()
				.then_some(node.handle)
		})
	}
}

impl<'s> Builder<'s, '_> {
	fn walk(&mut self, root: Value, work: &mut usize) -> Result<()> {
		self.visit(root, work)?;
		while let Some(top) = self.stack.last_mut() {
			if let Some(child) = top.children.next() {
				self.visit(child, work)?;
				continue;
			}
			let Frame { id, height, .. } = self.stack.pop().ok_or_else(invalid)?;
			let payload = self.store.payload(self.nodes[id].handle)?;
			let witness = self.materialize(payload)?;
			self.nodes[id].witness = Some(witness);
			self.nodes[id].height = height;
			self.include(height)?;
		}
		Ok(())
	}

	// A memo hit at greater depth must respect the longest path through
	// that subtree, including scalar leaves.
	fn include(&mut self, height: usize) -> Result<()> {
		if self.stack.len() + height > rt::MAX_VALUE_DEPTH {
			return Err(err(ErrorKind::ValueDepth));
		}
		if let Some(parent) = self.stack.last_mut() {
			parent.height = parent.height.max(height + 1);
		}
		Ok(())
	}

	fn visit(&mut self, value: Value, work: &mut usize) -> Result<()> {
		*work = work
			.checked_sub(1)
			.ok_or_else(|| err(ErrorKind::FuelExhausted))?;
		let Value::Heap(handle) = value else {
			if !self.typed && value.primitive_type().is_none() {
				return Err(err(ErrorKind::Unsupported));
			}
			return self.include(1);
		};
		let payload = self.store.payload(handle)?;
		// Until shared leases can be represented in the native guards, reject
		// any outstanding lease, including one hidden in a nested argument.
		if self.store.entry(handle)?.readers != 0 {
			return Err(err(ErrorKind::AccessConflict));
		}
		let slot = handle.slot as usize;
		if let Some(id) = self.index.get(slot).and_then(|id| id.checked_sub(1)) {
			let node = &self.nodes[id];
			if node.height != 0 {
				return self.include(node.height);
			}
			if !self.typed {
				return Err(err(ErrorKind::Unsupported));
			}
			// Back edge. The wrapper may reject this type but must never
			// receive a native reference cycle. Reuse one inert leaf until
			// walk finishes this ancestor and replaces it with its real value.
			if node.witness.is_none() {
				let leaf = self.remember_leaf(value)?;
				self.nodes[id].witness = Some(leaf);
			}
			return self.include(1);
		}
		if self.stack.len() >= rt::MAX_VALUE_DEPTH {
			return Err(err(ErrorKind::ValueDepth));
		}
		let diagnostic = match payload {
			Payload::String(_)
			| Payload::Object { .. }
			| Payload::List {
				tag: Type::Vec | Type::Tuple,
				..
			}
			| Payload::Variant {
				tag: Type::Option | Type::Result,
				..
			} => false,
			Payload::Bytes(_) if self.grants.bytes => false,
			// Packed arrays and built-in parse errors have no adapter descriptor.
			Payload::Host { value, .. } if value.adapter_descriptor().is_none() => true,
			Payload::Host { value, .. } => {
				let actual = value
					.adapter_descriptor()
					.ok_or_else(|| err(ErrorKind::Unsupported))?;
				let mut allowed = self.grants.registry.is_some_and(|registry| {
					// The sealing pass validated the producer witness against
					// Context before file handlers replaced session handlers.
					registry
						.opaque
						.types
						.get(&actual.hash)
						.is_some_and(|expected| Arc::ptr_eq(actual, &expected.descriptor))
				});
				for descriptor in self.grants.native {
					*work = work
						.checked_sub(1)
						.ok_or_else(|| err(ErrorKind::FuelExhausted))?;
					if Arc::ptr_eq(actual, descriptor) {
						allowed = true;
						break;
					}
				}
				if !value.value()?.is_writable() {
					return Err(err(ErrorKind::AccessConflict));
				}
				!allowed
			}
			_ => true,
		};
		if diagnostic && !self.typed {
			return Err(err(ErrorKind::Unsupported));
		}
		if slot >= self.index.len() {
			// The visit pays for the current slot. Initializing holes below
			// a sparse handle is work too, even if this is the only root.
			let skipped = slot - self.index.len();
			*work = work
				.checked_sub(skipped)
				.ok_or_else(|| err(ErrorKind::FuelExhausted))?;
			let additional = skipped
				.checked_add(1)
				.ok_or_else(|| err(ErrorKind::Overflow))?;
			self.budget.room(&mut self.index, additional)?;
			self.index.resize(slot + 1, 0);
		}
		self.budget.room(&mut self.nodes, 1)?;
		self.budget.room(&mut self.stack, 1)?;
		let id = self.nodes.len();
		self.nodes.push(Node {
			diagnostic,
			handle,
			witness: None,
			height: 0,
		});
		self.index[slot] = id + 1;
		if diagnostic {
			let leaf = self.diagnostic(value)?;
			self.nodes[id].witness = Some(leaf);
			self.nodes[id].height = 1;
			return self.include(1);
		}
		self.stack.push(Frame {
			id,
			children: payload.children(),
			height: 1,
		});
		Ok(())
	}

	// File adapters can reject a script-only value in their own Result.
	// Carry its type through containers without exporting fields, a live
	// function, an iterator cursor or a native handle without a grant.
	#[cold]
	fn diagnostic(&mut self, value: Value) -> Result<Native> {
		use crate::alloc::prelude::*;
		// Bound the temporary name, item, RTTI and empty dynamic sequence.
		self.budget.charge(2048)?;
		let info = match value {
			Value::Heap(h) => match self.store.payload(h)? {
				Payload::Host { value: host, .. } => {
					use super::parse_number::ParseError;
					match host.parse_error() {
						Some(ParseError::Integer(_)) => {
							rt::TypeInfo::any::<core::num::ParseIntError>()
						}
						Some(ParseError::Float(_)) => {
							rt::TypeInfo::any::<core::num::ParseFloatError>()
						}
						Some(ParseError::Char(_)) => {
							rt::TypeInfo::any::<core::char::ParseCharError>()
						}
						Some(ParseError::Utf8 { .. }) => {
							rt::TypeInfo::any::<alloc::string::FromUtf8Error>()
						}
						None if host.adapter_descriptor().is_some() => host.value()?.type_info(),
						None => self.store.host_diagnostic_type(value)?,
					}
				}
				_ => self.store.host_diagnostic_type(value)?,
			},
			_ => self.store.host_diagnostic_type(value)?,
		};
		let name = info.try_to_string()?;
		Ok(Native::empty_struct(Arc::try_new(rt::Rtti {
			variant_index: 0,
			hash: info.type_hash(),
			variant_hash: crate::Hash::EMPTY,
			kind: rt::RttiKind::Empty,
			item: crate::ItemBuf::with_item([name.as_str()])?,
			fields: rt::new_field_map(),
		})?)?)
	}

	fn remember_leaf(&mut self, value: Value) -> Result<Native> {
		self.budget.room(&mut self.leaves, 1)?;
		let leaf = self.diagnostic(value)?;
		self.leaves.push(leaf.clone());
		Ok(leaf)
	}

	fn copy(&mut self, value: Value) -> Result<Native> {
		Ok(match value {
			Value::Unit => Native::unit(),
			Value::Bool(v) => v.into(),
			Value::I64(v) => v.into(),
			Value::U64(v) => v.into(),
			Value::F64(v) => v.into(),
			Value::Char(v) => v.into(),
			Value::Ordering(v) => v.into(),
			Value::Heap(h) => {
				let id = self
					.index
					.get(h.slot as usize)
					.and_then(|i| i.checked_sub(1))
					.ok_or_else(invalid)?;
				self.nodes[id].witness.as_ref().ok_or_else(invalid)?.clone()
			}
			Value::Function { .. } | Value::Type(_) => {
				let i = usize::from(matches!(value, Value::Type(_)));
				if let Some(index) = self.inline[i] {
					return Ok(self.leaves[index].clone());
				}
				self.inline[i] = Some(self.leaves.len());
				self.remember_leaf(value)?
			}
		})
	}

	fn wrapper<T: crate::Any>(&mut self) -> Result<()> {
		self.budget
			.charge(rt::AnyObj::owned_allocation_bytes::<T>())
	}

	fn materialize(&mut self, payload: &Payload) -> Result<Native> {
		Ok(match payload {
			Payload::Host { value, .. } => value.value()?.clone(),
			Payload::String(s) => {
				self.wrapper::<String>()?;
				Native::new(self.budget.text(s)?)?
			}
			Payload::Bytes(data) => {
				self.wrapper::<rt::Bytes>()?;
				self.budget.charge(data.len())?;
				Native::new(rt::Bytes::from_slice(data.as_slice())?)?
			}
			Payload::List { tag, values } => {
				let tuple = *tag == Type::Tuple;
				if tuple {
					self.wrapper::<rt::OwnedTuple>()?;
				} else {
					self.wrapper::<rt::Vec>()?;
				}
				self.budget.charge(bytes::<Native>(values.len())?)?;
				let mut out = alloc::Vec::try_with_capacity(values.len())?;
				for &v in values {
					out.try_push(self.copy(v)?)?;
				}
				if tuple {
					Native::new(rt::OwnedTuple::try_from(out)?)?
				} else {
					Native::new(rt::Vec::from(out))?
				}
			}
			Payload::Object { fields, .. } => {
				self.wrapper::<rt::Object>()?;
				self.budget
					.charge(bytes::<(String, Native)>(fields.len())?)?;
				// ObjectMap's RawTable<usize> uses at most four buckets per
				// entry, one control byte per bucket, alignment and a SIMD tail.
				if !fields.is_empty() {
					self.budget.charge(bytes::<[usize; 4]>(fields.len())?)?;
					self.budget.charge(bytes::<[u8; 4]>(fields.len())?)?;
					self.budget.charge(64)?;
				}
				let mut object = rt::Object::with_capacity(fields.len())?;
				for (k, v) in fields {
					let key = self.budget.text(k)?;
					if object.insert(key, self.copy(*v)?)?.is_some() {
						return Err(invalid());
					}
				}
				Native::new(object)?
			}
			Payload::Variant {
				tag: Type::Option,
				success,
				payload,
			} if *success == payload.is_some() => {
				self.wrapper::<Option<Native>>()?;
				Native::new(payload.map(|v| self.copy(v)).transpose()?)?
			}
			Payload::Variant {
				tag: Type::Result,
				success,
				payload: Some(v),
			} => {
				self.wrapper::<NativeResult>()?;
				Native::new(if *success {
					Ok(self.copy(*v)?)
				} else {
					Err(self.copy(*v)?)
				})?
			}
			_ => return Err(invalid()),
		})
	}
}

#[cfg(test)]
mod tests;
