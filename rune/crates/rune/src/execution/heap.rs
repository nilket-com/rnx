//! The execution heap: a bounded, generational [`Store`].
//!
//! Values inside a store refer to each other by handle, never by Rust-owned child trees.
//! Cleanup uses storage reserved before child edges are published, and never grows
//! bookkeeping itself. Reference cycles stay charged until the store is closed or dropped. Hosts reach the store only through [`Root`](super::value::Root)s
//! (see the `root_*` methods).

use super::error::{Error, ErrorKind, Result};
use super::value::{Handle, Type, Value};
use crate::alloc::{Box, String, Vec};
use core::mem::size_of;
use core::sync::atomic::{AtomicU64, Ordering};

mod admission;
mod cloning;
mod collection_get;
mod collections;
mod comparison;
mod formatting;
mod growth;
mod held;
// FILE uses the flat shape projection. General graph transfer is still staged.
#[allow(dead_code)]
pub(super) mod host_graph;
pub(crate) mod host_value;
#[cfg(test)]
mod host_value_tests;
mod hot;
mod indexing;
mod iter_terminals;
mod literal_bytes;
mod number_methods;
mod object_index;
#[cfg(test)]
mod object_index_tests;
mod object_methods;
mod object_storage;
mod opaque;
#[cfg(test)]
mod opaque_tests;
mod owned_output;
pub(super) mod packed_array;
mod packed_values;
mod parse_number;
mod streams;
mod string_builder;
mod vec_constructors;
mod vec_resize;
pub(crate) mod waits;
pub use formatting::FormatLimits;
mod boxed_iterator;
mod programs;
mod ranges;
mod roots;
mod sorting;
#[cfg(test)]
mod sorting_tests;
mod taking;
mod text_methods;
mod text_pipeline;
mod variant_methods;
pub(crate) use variant_methods::VariantOutcome;
mod view;
pub use view::{
	NominalInfo, NominalShape, RootView, ValueIdentity, ValueView, ViewKind, ViewLimits,
};

#[cfg(feature = "native-code")]
pub(crate) mod native;
#[cfg(feature = "native-code")]
mod native_append;
#[cfg(feature = "native-code")]
pub(crate) mod native_methods;

#[cfg(test)]
mod allocation_tests;
#[cfg(test)]
mod children_tests;
#[cfg(test)]
mod default_limits_tests;
#[cfg(test)]
mod growth_tests;
#[cfg(all(test, not(miri)))]
mod prepare_boundary_tests;
#[cfg(test)]
mod range_iterator_tests;
#[cfg(test)]
mod retain_inline_tests;
#[cfg(test)]
mod scalar_release_tests;

static NEXT_STORE: AtomicU64 = AtomicU64::new(1);

const MAX_ENTRIES: usize = (u32::MAX - 1) as usize;
const INITIAL_ENTRIES: usize = 64;
const INITIAL_WORK: usize = 64;
const MAX_BYTES: usize = isize::MAX as usize;
const DEFAULT_ENTRIES: usize = {
	let slots = MAX_BYTES / size_of::<Slot>();
	let free = MAX_BYTES / size_of::<u32>();
	let entries = if MAX_ENTRIES < slots {
		MAX_ENTRIES
	} else {
		slots
	};
	if entries < free {
		entries
	} else {
		free
	}
};
const DEFAULT_BYTES: usize = MAX_BYTES;

/// Capacity limits of a [`Store`].
///
/// Defaults impose no artificial Store limit below the representable maxima.
/// The entry maximum also respects the platform's slot and free-list layouts.
/// Bookkeeping is separate and grows with use; limits never cause proportional
/// preallocation. Pass explicit limits to retain a smaller sandbox budget.
///
/// Store-owned allocations are fallible and fail with Allocation. This does not
/// promise failure at the same physical-memory point as the legacy VM: layouts
/// differ. It does not protect against host-callback, platform, or OS-level
/// allocation failures, including overcommit and OOM kills.
///
/// Generations start at one. After `u32::MAX - 1` final releases a slot reaches
/// the last generation; its next final release permanently retires the slot.
/// Retired slots still count against the entry limit. This bound is finite;
/// generation checking never wraps to reuse an old handle.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
	/// Maximum entry slots, including permanently retired generations (1..=u32::MAX-1).
	pub entries: usize,
	/// Maximum payload bytes charged to live entries (at most isize::MAX).
	pub bytes: usize,
}

impl Default for Limits {
	fn default() -> Self {
		Self {
			entries: DEFAULT_ENTRIES,
			bytes: DEFAULT_BYTES,
		}
	}
}

#[derive(Debug)]
enum Payload {
	// Explicit drop retains dispatch identity, but no value or child storage.
	Moved(Type),
	String(String),
	Variant {
		tag: Type,
		success: bool,
		payload: Option<Value>,
	},
	Range {
		start: i64,
		end: i64,
	},
	ValueRange {
		start: Value,
		end: Value,
	},
	VectorIterator(Iter),
	OptionIterator {
		payload: Option<Value>,
	},
	RangeIterator {
		next: i64,
		end: i64,
	},
	// Interpreter-only, even when mixed bounds coerce to two signed values.
	ValueRangeIterator {
		next: Value,
		end: Value,
	},
	Record {
		tag: Type,
		fields: Vec<(String, Value)>,
	},
	List {
		tag: Type,
		values: Vec<Value>,
	},
	Closure {
		code: u32,
		function: u32,
		captures: Vec<Value>,
	},
	HostFunction {
		code: u32,
		function: u32,
		descriptor: super::code::HostCallable,
	},
	SortGuard(Box<sorting::SortState>),
	OtherRange(Box<ranges::RangeShape>),
	OtherRangeIterator {
		tag: Type,
		state: Box<boxed_iterator::State>,
	},
	Host {
		tag: Type,
		value: Box<host_value::HostValue>,
	},
	Object {
		fields: Vec<(String, Value)>,
		index: Option<Box<object_index::Index>>,
	},
	// Only discard and a compiler-proven local length read can use this leaf.
	Bytes(Vec<u8>),
	Snapshot(crate::runtime::Snapshot),
	Packed {
		parts: Vec<Value>,
		visit: Option<Box<packed_values::Visit>>,
	},
	Collection(Box<collections::Data>),
}

// Child values are inert copies; this iterator never acquires ownership.
// Dispatch the payload once, then walk its selected child storage.
enum Children<'a> {
	Empty,
	One(Option<Value>),
	Two(Option<Value>, Option<Value>),
	Values(core::slice::Iter<'a, Value>),
	Fields(core::slice::Iter<'a, (String, Value)>),
	ParentValues(Option<Value>, core::slice::Iter<'a, Value>),
}

impl Iterator for Children<'_> {
	type Item = Value;

	fn next(&mut self) -> Option<Value> {
		match self {
			Self::Empty => None,
			Self::One(value) => value.take(),
			Self::Two(first, second) => first.take().or_else(|| second.take()),
			Self::Values(values) => values.next().copied(),
			Self::Fields(fields) => fields.next().map(|(_, value)| *value),
			Self::ParentValues(parent, values) => parent.take().or_else(|| values.next().copied()),
		}
	}
}

impl Payload {
	/// Whether this is the error of `String::from_utf8`. Inline up to the
	/// kind of the payload, since every drop asks.
	#[inline(always)]
	fn is_utf8_error(&self) -> bool {
		matches!(self, Self::Host { value, .. } if value.is_utf8_error())
	}

	fn record_fields(&self) -> Result<&Vec<(String, Value)>> {
		match self {
			Self::Object { fields, .. } | Self::Record { fields, .. } => Ok(fields),
			_ => Err(err(ErrorKind::Type)),
		}
	}

	#[inline(always)]
	fn key_position(&self, key: &str) -> Result<Option<usize>> {
		let Self::Object { fields, index } = self else {
			return Err(err(ErrorKind::Type));
		};
		Ok(match index {
			Some(index) => index.position(key, |i| fields[i].0.as_str()),
			None => fields.iter().position(|(name, _)| name.as_str() == key),
		})
	}

	// Object-only helpers. Struct paths keep their direct searches in the caller.
	#[inline(always)]
	fn key_value(&self, key: &str) -> Result<Option<Value>> {
		let Self::Object { fields, .. } = self else {
			return Err(err(ErrorKind::Type));
		};
		Ok(self.key_position(key)?.map(|at| fields[at].1))
	}

	#[cold]
	#[inline(never)]
	fn object_bytes(&self) -> Result<usize> {
		let Self::Object { fields, index } = self else {
			return Err(err(ErrorKind::InvalidCode));
		};
		fields
			.capacity()
			.checked_mul(size_of::<(String, Value)>())
			.and_then(|n| {
				fields
					.iter()
					.try_fold(n, |n, (key, _)| n.checked_add(key.capacity()))
			})
			.and_then(|n| n.checked_add(index.as_ref().map_or(0, |i| i.bytes())))
			.ok_or_else(|| err(ErrorKind::Overflow))
	}

	#[inline(always)]
	fn bytes(&self) -> Result<usize> {
		let bytes = match self {
			Self::Object { .. } => return self.object_bytes(),
			Self::Host { value, .. } => Some(value.bytes),
			Self::Snapshot(_) => Some(size_of::<usize>()),
			Self::Packed { parts, visit } => parts
				.capacity()
				.checked_mul(size_of::<Value>())
				.and_then(|n| {
					n.checked_add(if visit.is_some() {
						size_of::<packed_values::Visit>()
					} else {
						0
					})
				}),
			Self::Collection(data) => Some(data.bytes()),
			Self::Moved(_) => Some(0),
			Self::HostFunction { .. } => {
				Some(2 * size_of::<u32>() + size_of::<super::code::HostCallable>())
			}
			Self::SortGuard(state) => Some(state.bytes()?),
			Self::OtherRange(_) => Some(size_of::<ranges::RangeShape>()),
			// Split reserves its separately boxed state in its cold constructor.
			Self::OtherRangeIterator { .. } => Some(size_of::<boxed_iterator::State>()),
			Self::String(s) => Some(s.capacity()),
			Self::Bytes(bytes) => Some(bytes.capacity()),
			Self::Range { .. } => Some(16),
			Self::ValueRange { .. } | Self::ValueRangeIterator { .. } => {
				Some(2 * size_of::<Value>())
			}
			Self::Variant { .. } => Some(size_of::<Value>()),
			Self::VectorIterator(..) | Self::OptionIterator { .. } | Self::RangeIterator { .. } => {
				Some(size_of::<Value>())
			}
			Self::List { values, .. } => values.capacity().checked_mul(size_of::<Value>()),
			Self::Closure { captures, .. } => captures.capacity().checked_mul(size_of::<Value>()),
			Self::Record { fields, .. } => fields
				.capacity()
				.checked_mul(size_of::<(String, Value)>())
				.and_then(|n| {
					fields
						.iter()
						.try_fold(n, |n, (key, _)| n.checked_add(key.capacity()))
				}),
		};

		bytes.ok_or_else(|| err(ErrorKind::Overflow))
	}

	/// Inert child handles in construction order. They acquire ownership only
	/// when admission retains them; dropping an unpublished payload owns none.
	fn children(&self) -> Children<'_> {
		match self {
			Self::Host { .. } | Self::HostFunction { .. } => Children::Empty,
			Self::OtherRangeIterator { state, .. } => Children::One(state.source.map(Value::Heap)),
			Self::Moved(_)
			| Self::String(_)
			| Self::Bytes(_)
			| Self::Range { .. }
			| Self::RangeIterator { .. }
			| Self::ValueRangeIterator { .. } => Children::Empty,
			Self::Variant { payload, .. } | Self::OptionIterator { payload } => {
				Children::One(*payload)
			}
			Self::VectorIterator(iter) => Children::One(Some(Value::Heap(iter.handle))),
			Self::SortGuard(state) => {
				Children::ParentValues(Some(Value::Heap(state.parent)), state.values.iter())
			}
			Self::Record { fields, .. } | Self::Object { fields, .. } => {
				Children::Fields(fields.iter())
			}
			Self::Snapshot(_) => Children::Empty,
			Self::Packed { parts, .. } => Children::Values(parts.iter()),
			Self::Collection(data) => Children::Values(data.values.iter()),
			Self::List { values, .. } => Children::Values(values.iter()),
			Self::Closure { captures, .. } => Children::Values(captures.iter()),
			Self::ValueRange { start, end } => Children::Two(Some(*start), Some(*end)),
			Self::OtherRange(shape) => Children::Two(shape.start, shape.end),
		}
	}

	/// The type of a boxed iterator lies beside the box, where it is as cheap to
	/// read as that of a list.
	fn boxed(state: Box<boxed_iterator::State>) -> Self {
		Self::OtherRangeIterator {
			tag: state.tag(),
			state,
		}
	}

	#[inline(always)]
	fn tag(&self) -> Type {
		match self {
			Self::Object { .. } => Type::Object,
			Self::Snapshot(_) => Type::Snapshot,
			Self::Packed { .. } => Type::ArrayIter,
			Self::Collection(data) => data.tag,
			Self::Moved(tag) => *tag,
			Self::String(_) => Type::String,
			Self::Bytes(_) => Type::Bytes,
			Self::Range { .. } => Type::Range,
			Self::OtherRange(shape) => shape.tag,
			Self::ValueRange { start, end } => {
				debug_assert!(!matches!((start, end), (Value::I64(_), Value::I64(_))));
				Type::Range
			}
			Self::Variant { tag, .. } => *tag,
			Self::SortGuard(..)
			| Self::VectorIterator(..)
			| Self::OptionIterator { .. }
			| Self::RangeIterator { .. }
			| Self::ValueRangeIterator { .. } => Type::Iterator,
			Self::List { tag, .. }
			| Self::Record { tag, .. }
			| Self::Host { tag, .. }
			| Self::OtherRangeIterator { tag, .. } => *tag,
			Self::Closure { .. } | Self::HostFunction { .. } => Type::Function,
		}
	}
}

struct Entry {
	previous: Option<u32>,
	next: Option<u32>,
	strong: u32,
	readers: u32,
	// Actual admitted buffer capacity; released exactly once, never recomputed
	// from a payload after mutation or invalidation.
	charged_bytes: usize,
	payload: Option<Payload>,
}

impl core::fmt::Debug for Entry {
	fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
		f.debug_struct("Entry")
			.field("previous", &self.previous)
			.field("next", &self.next)
			.field("strong", &self.strong)
			.field("readers", &self.readers)
			.field("charged_bytes", &self.charged_bytes())
			.field("payload", &self.payload)
			.finish()
	}
}

const CLONE_PATH: usize = 1usize << (usize::BITS - 1);
const _: () = assert!(MAX_BYTES < CLONE_PATH);
#[cfg(target_pointer_width = "64")]
const _: () = {
	assert!(size_of::<Entry>() == 72);
	assert!(size_of::<Slot>() == 80);
	assert!(size_of::<Payload>() == 40);
};
impl Entry {
	#[inline(always)]
	fn tag(&self) -> Result<Type> {
		self.payload
			.as_ref()
			.map(Payload::tag)
			.ok_or_else(|| err(ErrorKind::InvalidCode))
	}
	fn charged_bytes(&self) -> usize {
		self.charged_bytes & !CLONE_PATH
	}
	fn set_charged_bytes(&mut self, bytes: usize) {
		debug_assert!(bytes <= MAX_BYTES);
		self.charged_bytes = (self.charged_bytes & CLONE_PATH) | bytes;
	}
	fn clone_path(&self) -> bool {
		self.charged_bytes & CLONE_PATH != 0
	}
	fn set_clone_path(&mut self, active: bool) {
		if active {
			self.charged_bytes |= CLONE_PATH;
		} else {
			self.charged_bytes &= !CLONE_PATH;
		}
	}
}

#[derive(Debug)]
struct Slot {
	generation: u32,
	entry: Option<Entry>,
}

/// An iteration token owns a retained root and holds a logical shared lease.
/// It exposes no Rust borrow and must be closed by the executor on all exits.
#[derive(Debug)]
pub(crate) struct Iter {
	handle: Handle,
	index: usize,
	/// What a step over an object gives.
	part: Part,
}

/// The part of a field that an iterator over an object gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
	Pair,
	Key,
	Value,
}

/// A bounded heap for one runtime (not `Send`), with a process-unique identity.
///
/// Scalars occupy no entry. Strings, vectors, tuples, objects, structs and variants are
/// reference-counted entries, charged against the store's [`Limits`]. Every root a host
/// passes in is checked against the store's identity before it is read or retained.
pub struct Store {
	id: u64,
	closed: bool,
	/// Only the one-member file domain can supply these read-only protocols.
	pub(super) file_protocols: Option<crate::sync::Arc<crate::runtime::RuntimeContext>>,
	pub(super) byte_mark: bool,
	limits: Limits,
	slots: Vec<Slot>,
	free: Vec<u32>,
	work: Vec<Value>,
	// Cold moved-iterator diagnostic identity; never read by heap accessors.
	opaque_names: Vec<(Handle, super::error::TypeName)>,
	opaque_sweep_at: usize,
	// Lazily allocated, parallel to slots. Plain-only stores allocate none.
	// Each marked entry may contain a host value, through children too.
	// Mutation through public Roots cannot insert a marked child, so a
	// false mark remains valid even when plain containers form cycles.
	host_contents: Option<Box<Vec<bool>>>,
	/// Heap child edges held by all admitted payloads (scalars do not count).
	edges: usize,
	first: Option<u32>,
	last: Option<u32>,
	live: usize,
	bytes: usize,
	#[cfg(test)]
	format_capacity_extra: usize,
	// The experiment is local to one runtime. No accidental cross-thread host use.
	_local: core::marker::PhantomData<std::rc::Rc<()>>,
	// Cold entry-admission proof, allocated only by a Struct constructor.
	struct_census: Option<Box<admission::StructCensus>>,
	/// A comparison that waits for script code, until the interpreter takes it.
	waiting: Option<Value>,
}

fn err(kind: ErrorKind) -> Error {
	Error::new(kind, "store")
}

impl Store {
	/// A new, empty store with small initial bookkeeping reservations. Logical
	/// limits are validated without allocating their maxima; any reservation can
	/// fail with Allocation. Payload bytes exclude metadata and allocator overhead.
	pub fn new(limits: Limits) -> Result<Self> {
		if limits.entries == 0
			|| limits.entries > MAX_ENTRIES
			|| limits.bytes > MAX_BYTES
			|| limits
				.entries
				.checked_mul(size_of::<Slot>())
				.is_none_or(|n| n > isize::MAX as usize)
			|| limits
				.entries
				.checked_mul(size_of::<u32>())
				.is_none_or(|n| n > isize::MAX as usize)
		{
			return Err(err(ErrorKind::StoreCapacity));
		}

		let id = NEXT_STORE
			.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
			.map_err(|_| err(ErrorKind::StoreCapacity))?;
		Ok(Self {
			id,
			closed: false,
			file_protocols: None,
			byte_mark: false,
			limits,
			slots: Vec::try_with_capacity(limits.entries.min(INITIAL_ENTRIES))?,
			free: Vec::try_with_capacity(limits.entries.min(INITIAL_ENTRIES))?,
			work: Vec::try_with_capacity(INITIAL_WORK)?,
			opaque_names: Vec::new(),
			opaque_sweep_at: 8,
			host_contents: None,
			edges: 0,
			first: None,
			last: None,
			live: 0,
			bytes: 0,
			#[cfg(test)]
			format_capacity_extra: 0,
			_local: core::marker::PhantomData,
			struct_census: None,
			waiting: None,
		})
	}

	/// Whether [`close`](Self::close) has run.
	pub fn is_closed(&self) -> bool {
		self.closed
	}

	/// The number of live heap entries.
	pub fn live_entries(&self) -> usize {
		self.live
	}

	// Temporary host input copies are bounded by the configured Store byte limit,
	// independently of live payload (they are not published Store entries).
	// Retained identity is not payload readability. Type checks may precede reads.
	pub(crate) fn host_tag(&self, value: Value) -> Result<(Type, bool)> {
		match value {
			Value::Heap(handle) => match self.entry(handle)?.payload.as_ref() {
				Some(Payload::Moved(tag)) => {
					Ok((*tag, self.entry(handle)?.readers == sorting::EXCLUSIVE))
				}
				Some(payload) => Ok((payload.tag(), true)),
				None => Err(err(ErrorKind::InvalidCode)),
			},
			_ => value
				.primitive_type()
				.map(|tag| (tag, true))
				.ok_or_else(|| err(ErrorKind::Type)),
		}
	}

	// Dynamic planning shares the remaining byte budget with its final payload.
	pub(crate) fn host_remaining_bytes(&self) -> Result<usize> {
		if self.closed {
			return Err(err(ErrorKind::ClosedStore));
		}
		Ok(self.limits.bytes.saturating_sub(self.bytes))
	}

	pub(crate) fn host_scratch_room(&self, bytes: usize) -> Result<()> {
		if self.closed {
			return Err(err(ErrorKind::ClosedStore));
		}
		if bytes > self.limits.bytes {
			return Err(err(ErrorKind::StoreCapacity));
		}
		Ok(())
	}
	// Both entry and payload limits precede new output allocation.
	pub(crate) fn host_room(&self, bytes: usize, entries: usize) -> Result<()> {
		if self.closed {
			return Err(err(ErrorKind::ClosedStore));
		}
		let live = self
			.live
			.checked_add(entries)
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		let reusable = self
			.free
			.len()
			.checked_add(self.limits.entries.saturating_sub(self.slots.len()))
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		if bytes > self.limits.bytes.saturating_sub(self.bytes)
			|| live > self.limits.entries
			|| entries > reusable
		{
			return Err(err(ErrorKind::StoreCapacity));
		}
		Ok(())
	}

	/// The payload bytes charged to live entries.
	pub fn payload_bytes(&self) -> usize {
		self.bytes
	}

	/// Retained store bookkeeping modeled from actual capacities. Payload bytes,
	/// allocator overhead, executor buffers and formatting are separate. This
	/// is not a transient allocation peak or RSS ceiling.
	pub fn bookkeeping_bytes(&self) -> Result<usize> {
		self.slots
			.capacity()
			.checked_mul(size_of::<Slot>())
			.and_then(|n| n.checked_add(self.free.capacity().checked_mul(size_of::<u32>())?))
			.and_then(|n| n.checked_add(self.work.capacity().checked_mul(size_of::<Value>())?))
			.and_then(|n| {
				n.checked_add(
					self.opaque_names
						.capacity()
						.checked_mul(size_of::<(Handle, super::error::TypeName)>())?,
				)
			})
			.and_then(|n| {
				n.checked_add(
					self.host_contents
						.as_ref()
						.map_or(0, |marks| size_of::<Vec<bool>>() + marks.capacity()),
				)
			})
			.and_then(|n| {
				n.checked_add(
					self.struct_census
						.as_ref()
						.map_or(0, |_| size_of::<admission::StructCensus>()),
				)
			})
			.ok_or_else(|| err(ErrorKind::Overflow))
	}

	#[cfg_attr(not(test), allow(dead_code))]
	pub(crate) fn reserved_metadata_bytes(&self) -> usize {
		self.slots.capacity() * size_of::<Slot>()
			+ self.free.capacity() * size_of::<u32>()
			+ self.work.capacity() * size_of::<Value>()
			+ self.opaque_names.capacity() * size_of::<(Handle, super::error::TypeName)>()
			+ self
				.host_contents
				.as_ref()
				.map_or(0, |marks| size_of::<Vec<bool>>() + marks.capacity())
			+ self
				.struct_census
				.as_ref()
				.map_or(0, |_| size_of::<admission::StructCensus>())
	}

	fn heap_edge(value: Value) -> usize {
		usize::from(matches!(value, Value::Heap(_)))
	}

	fn payload_edges(payload: &Payload) -> usize {
		match payload {
			Payload::Host { .. }
			| Payload::HostFunction { .. }
			| Payload::Moved(_)
			| Payload::String(_)
			| Payload::Bytes(_)
			| Payload::Range { .. }
			| Payload::RangeIterator { .. }
			| Payload::ValueRangeIterator { .. } => 0,
			Payload::Variant { payload, .. } | Payload::OptionIterator { payload } => {
				payload.map_or(0, Self::heap_edge)
			}
			Payload::OtherRange(shape) => {
				shape.start.map_or(0, Self::heap_edge) + shape.end.map_or(0, Self::heap_edge)
			}
			Payload::VectorIterator(_) => 1,
			Payload::OtherRangeIterator { state, .. } => usize::from(state.source.is_some()),
			Payload::SortGuard(state) => {
				1 + state
					.values
					.iter()
					.filter(|v| matches!(v, Value::Heap(_)))
					.count()
			}
			Payload::Record { fields, .. } | Payload::Object { fields, .. } => fields
				.iter()
				.filter(|(_, value)| matches!(value, Value::Heap(_)))
				.count(),
			Payload::Snapshot(_) => 0,
			Payload::Packed { parts, .. } => parts.iter().copied().map(Self::heap_edge).sum(),
			Payload::Collection(data) => data.values.iter().copied().map(Self::heap_edge).sum(),
			Payload::List { values, .. } => values
				.iter()
				.filter(|value| matches!(value, Value::Heap(_)))
				.count(),
			Payload::Closure { captures, .. } => captures
				.iter()
				.filter(|value| matches!(value, Value::Heap(_)))
				.count(),
			Payload::ValueRange { start, end } => Self::heap_edge(*start) + Self::heap_edge(*end),
		}
	}

	/// Reserve conservative peak ownership before retaining/publishing anything.
	/// W: work.capacity >= pending releases + live child edges + one root.
	#[inline(always)]
	fn reserve_work(&mut self, new_edges: usize, queued: usize) -> Result<()> {
		let needed = self
			.edges
			.checked_add(new_edges)
			.and_then(|n| n.checked_add(self.work.len()))
			.and_then(|n| n.checked_add(queued))
			.and_then(|n| n.checked_add(1))
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		self.work.try_reserve(needed - self.work.len())?;
		self.assert_work();
		Ok(())
	}

	fn assert_work(&self) {
		debug_assert!(self
			.edges
			.checked_add(self.work.len())
			.and_then(|n| n.checked_add(1))
			.is_some_and(|n| n <= self.work.capacity()));
		debug_assert!(self.free.capacity() >= self.slots.len());
	}

	#[inline(always)]
	fn replacement_edges(&mut self, old: Value, new: Value) -> Result<usize> {
		let next = self
			.edges
			.checked_sub(Self::heap_edge(old))
			.and_then(|n| n.checked_add(Self::heap_edge(new)))
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		self.reserve_work(Self::heap_edge(new), Self::heap_edge(old))?;
		Ok(next)
	}

	/// Undo only references acquired for an unpublished payload. Each acquired
	/// heap edge still has its original owner, so this cannot destroy a value,
	/// enqueue cleanup, allocate, or invoke user code (duplicates included).
	fn undo_admission_edges(&mut self, payload: &Payload, retained: usize) {
		for value in payload.children().take(retained) {
			if let Value::Heap(h) = value {
				let entry = self.slots[h.slot as usize]
					.entry
					.as_mut()
					.expect("successfully retained admission edge stays live");
				debug_assert!(entry.strong >= 2);
				entry.strong -= 1;
			}
		}
	}

	fn admit(&mut self, payload: Payload) -> Result<Value> {
		if self.host_contents.is_some() {
			return self.admit_with_host(payload);
		}
		self.admit_inner::<false>(payload)
	}

	#[cold]
	#[inline(never)]
	fn admit_with_host(&mut self, payload: Payload) -> Result<Value> {
		self.admit_inner::<true>(payload)
	}

	// Only stores that have admitted a native object maintain containment marks.
	// Specialization leaves the original admission transaction on the plain path.
	#[inline(always)]
	fn admit_inner<const HOST: bool>(&mut self, payload: Payload) -> Result<Value> {
		if matches!(payload, Payload::Moved(_)) {
			return Err(err(ErrorKind::InvalidCode));
		}
		#[cfg(any(test, debug_assertions))]
		if let Type::Struct(nominal) = payload.tag() {
			assert!(
				self.struct_census
					.as_ref()
					.is_some_and(|census| census.contains(nominal)),
				"Struct payload bypassed the constructor census"
			);
		}
		if self.closed {
			return Err(err(ErrorKind::ClosedStore));
		}

		let charged_bytes = payload.bytes()?;
		let bytes = self
			.bytes
			.checked_add(charged_bytes)
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		if bytes > self.limits.bytes
			|| self.live == self.limits.entries
			|| (self.free.is_empty() && self.slots.len() == self.limits.entries)
		{
			return Err(err(ErrorKind::StoreCapacity));
		}

		// Validate the links and the reusable slot before acquiring any edges.
		if let Some(last) = self.last {
			if self
				.slots
				.get(last as usize)
				.and_then(|s| s.entry.as_ref())
				.is_none_or(|e| e.next.is_some())
			{
				return Err(err(ErrorKind::InvalidHandle));
			}
		}

		let marked = if HOST {
			self.prepare_host_contents(&payload)?
		} else {
			false
		};

		let readers = if let Payload::VectorIterator(iter) = &payload {
			if !matches!(
				self.payload(iter.handle)?.tag(),
				Type::Vec | Type::Tuple | Type::Object
			) {
				return Err(err(ErrorKind::Type));
			}

			Some(
				self.entry(iter.handle)?
					.readers
					.checked_add(1)
					.filter(|n| *n != sorting::EXCLUSIVE)
					.ok_or_else(|| err(ErrorKind::Overflow))?,
			)
		} else {
			None
		};

		let added_edges = Self::payload_edges(&payload);
		let edges = self
			.edges
			.checked_add(added_edges)
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		self.reserve_work(added_edges, 0)?;
		if self.free.is_empty() {
			let needed = self
				.slots
				.len()
				.checked_add(1)
				.ok_or_else(|| err(ErrorKind::StoreCapacity))?;
			self.free.try_reserve(needed - self.free.len())?;
			self.slots.try_reserve(1)?;
		}
		let reused = self.free.last().copied();
		let index = if let Some(index) = reused {
			if self
				.slots
				.get(index as usize)
				.is_none_or(|slot| slot.entry.is_some())
			{
				return Err(err(ErrorKind::InvalidHandle));
			}

			index
		} else {
			let index =
				u32::try_from(self.slots.len()).map_err(|_| err(ErrorKind::StoreCapacity))?;
			// Reserve the empty metadata slot before retaining a child. On failure
			// it is removed; neither live count nor allocation-order links changed.
			self.slots.try_push(Slot {
				generation: 1,
				entry: None,
			})?;
			index
		};

		// No release may be called in this loop: rollback relies on original owners staying live.
		for (retained, value) in payload.children().enumerate() {
			if let Err(error) = self.retain(value) {
				self.undo_admission_edges(&payload, retained);
				if reused.is_none() {
					self.slots.pop();
				}

				return Err(error);
			}
		}

		// No fallible operation remains. No external code ran during preparation,
		// so the validated links, slot, child roots and lease are unchanged.
		if let Payload::VectorIterator(iter) = &payload {
			self.slots[iter.handle.slot as usize]
				.entry
				.as_mut()
				.expect("validated iterator owner stays live")
				.readers = readers.expect("iterator readers checked");
		}

		if reused.is_some() {
			self.free.pop();
		}

		if HOST {
			// prepare_host_contents reserved this slot before acquiring any edges.
			if let Some(marks) = &mut self.host_contents {
				marks[index as usize] = marked;
			}
		}

		self.slots[index as usize].entry = Some(Entry {
			previous: self.last,
			next: None,
			strong: 1,
			readers: 0,
			charged_bytes,
			payload: Some(payload),
		});
		if let Some(last) = self.last {
			self.slots[last as usize]
				.entry
				.as_mut()
				.expect("validated allocation-order tail stays live")
				.next = Some(index);
		} else {
			self.first = Some(index);
		}

		self.last = Some(index);
		self.live += 1;
		self.bytes = bytes;
		self.edges = edges;
		self.assert_work();
		Ok(Value::Heap(Handle {
			slot: index,
			generation: self.slots[index as usize].generation,
		}))
	}

	#[cfg(test)]
	pub(crate) fn host_observe_fields(&self, value: Value) -> Result<&[(String, Value)]> {
		let Value::Heap(handle) = value else {
			return Err(err(ErrorKind::Type));
		};
		let fields = self.payload(handle)?.record_fields()?;
		Ok(fields)
	}

	#[cfg(test)]
	pub(crate) fn host_observe_values(&self, value: Value) -> Result<&[Value]> {
		let Value::Heap(h) = value else {
			return Err(err(ErrorKind::Type));
		};
		match self.payload(h)? {
			Payload::List { values, .. } => Ok(values),
			_ => Err(err(ErrorKind::Type)),
		}
	}

	pub(crate) fn string(&mut self, text: &str) -> Result<Value> {
		if self.closed {
			return Err(err(ErrorKind::ClosedStore));
		}

		if text.len() > self.limits.bytes.saturating_sub(self.bytes) {
			return Err(err(ErrorKind::StoreCapacity));
		}

		let mut s = String::try_with_capacity(text.len())?;
		s.try_push_str(text)?;
		self.admit(Payload::String(s))
	}

	/// Checked String::from copy: refusal by the byte budget precedes allocation.
	pub(crate) fn string_from(&mut self, value: Value) -> Result<Value> {
		if self.closed {
			return Err(err(ErrorKind::ClosedStore));
		}
		// The host converts the argument before borrowing its contents.
		if !self.is_string(value)? {
			return Err(err(ErrorKind::Type));
		}
		let text = self.text(value)?;
		if text.len() > self.limits.bytes.saturating_sub(self.bytes) {
			return Err(err(ErrorKind::StoreCapacity));
		}
		let text = String::try_from(text)?;
		self.string_owned(text)
	}

	/// Admit the renderer's already bounded buffer without a second text copy.
	pub(crate) fn string_owned(&mut self, text: String) -> Result<Value> {
		self.admit(Payload::String(text))
	}

	pub(crate) fn list(&mut self, tag: Type, values: &[Value]) -> Result<Value> {
		self.list_with_room(tag, values, values.len())
	}

	/// The value of a list expression. A vector has the room that pushing its
	/// elements one by one gives, and the other types have their length.
	pub(crate) fn literal_list(&mut self, tag: Type, values: &[Value]) -> Result<Value> {
		let room = if tag == Type::Vec {
			growth::Growth::pushed(values.len())?.capacity
		} else {
			values.len()
		};
		self.list_with_room(tag, values, room)
	}

	#[inline(always)]
	fn list_with_room(&mut self, tag: Type, values: &[Value], room: usize) -> Result<Value> {
		if self.closed {
			return Err(err(ErrorKind::ClosedStore));
		}

		if !matches!(tag, Type::Vec | Type::Tuple | Type::Struct(_)) {
			return Err(err(ErrorKind::Type));
		}
		if let Type::Struct(n) = tag {
			let arity = match super::nominal::shape_copy(n) {
				Some(super::nominal::Shape::Empty) => 0,
				Some(super::nominal::Shape::Tuple(n)) => n as usize,
				_ => return Err(err(ErrorKind::Type)),
			};
			if values.len() != arity {
				return Err(err(ErrorKind::Type));
			}
			self.record_struct_nominal(n)?;
		}

		let bytes = growth::Growth::bytes(room)?;
		if bytes > self.limits.bytes.saturating_sub(self.bytes) {
			return Err(err(ErrorKind::StoreCapacity));
		}

		let mut copy = Vec::try_with_capacity(room)?;
		for &v in values {
			copy.try_push(v)?;
		}

		self.admit(Payload::List { tag, values: copy })
	}

	/// Construct an opaque function value from a compiler-owned tuple of captures.
	/// The tuple is only a construction operand; the closure owns its own edge list.
	pub(crate) fn closure(&mut self, code: u32, function: u32, env: Value) -> Result<Value> {
		if self.closed {
			return Err(err(ErrorKind::ClosedStore));
		}
		let Value::Heap(handle) = env else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::List {
			tag: Type::Tuple,
			values,
		} = self.payload(handle)?
		else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let bytes = values
			.len()
			.checked_mul(size_of::<Value>())
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		if bytes > self.limits.bytes.saturating_sub(self.bytes) {
			return Err(err(ErrorKind::StoreCapacity));
		}
		let mut captures = Vec::try_with_capacity(values.len())?;
		for &value in values {
			captures.try_push(value)?;
		}
		let payload = Payload::Closure {
			code,
			function,
			captures,
		};
		if payload.bytes()? > self.limits.bytes.saturating_sub(self.bytes) {
			return Err(err(ErrorKind::StoreCapacity));
		}
		self.admit(payload)
	}

	/// Mint a function value after the caller validates the code-local target.
	pub(super) fn host_function(
		&mut self,
		code: u32,
		function: u32,
		descriptor: super::code::HostCallable,
	) -> Result<Value> {
		self.admit(Payload::HostFunction {
			code,
			function,
			descriptor,
		})
	}

	pub(crate) fn closure_parts(&self, value: Value) -> Result<(u32, u32, &[Value])> {
		let (owner, id, captures, _) = self.callable_parts(value)?;
		Ok((owner, id, captures))
	}
	#[inline(always)]
	pub(super) fn callable_parts(
		&self,
		value: Value,
	) -> Result<(u32, u32, &[Value], Option<&super::code::HostCallable>)> {
		let Value::Heap(handle) = value else {
			return Err(err(ErrorKind::Type));
		};
		match self.payload(handle)? {
			Payload::Closure {
				code,
				function,
				captures,
			} => Ok((*code, *function, captures, None)),
			Payload::HostFunction {
				code,
				function,
				descriptor,
			} => Ok((*code, *function, &[], Some(descriptor))),
			_ => Err(err(ErrorKind::Type)),
		}
	}

	pub(crate) fn closure_capture(&self, value: Value, index: usize) -> Result<Value> {
		let (_, _, captures) = self.closure_parts(value)?;
		captures
			.get(index)
			.copied()
			.ok_or_else(|| err(ErrorKind::InvalidCode))
	}

	/// Construct only declared fields. No key insertion or implicit protocol call.
	pub(crate) fn record(&mut self, tag: Type, fields: &[(&str, Value)]) -> Result<Value> {
		if self.closed {
			return Err(err(ErrorKind::ClosedStore));
		}

		match tag {
			Type::Object => return self.object_record(fields),
			Type::Struct(nominal) => self.record_struct_nominal(nominal)?,
			_ => return Err(err(ErrorKind::Type)),
		}

		let mut bytes = fields
			.len()
			.checked_mul(size_of::<(String, Value)>())
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		for (i, (key, _)) in fields.iter().enumerate() {
			if fields[..i].iter().any(|(prior, _)| prior == key) {
				return Err(err(ErrorKind::InvalidCode));
			}

			bytes = bytes
				.checked_add(key.len())
				.ok_or_else(|| err(ErrorKind::Overflow))?;
		}

		if bytes > self.limits.bytes.saturating_sub(self.bytes)
			|| self.live == self.limits.entries
			|| (self.free.is_empty() && self.slots.len() == self.limits.entries)
		{
			return Err(err(ErrorKind::StoreCapacity));
		}

		// Allocate every key before acquiring any child root. Later retain failures
		// release only the successfully retained prefix, without recursive cleanup.
		let mut copy = Vec::try_with_capacity(fields.len())?;
		for (key, value) in fields {
			copy.try_push((String::try_from(*key)?, *value))?;
		}

		self.record_owned(tag, copy)
	}

	fn record_owned(&mut self, tag: Type, copy: Vec<(String, Value)>) -> Result<Value> {
		self.admit(Payload::Record { tag, fields: copy })
	}

	pub(crate) fn field(&mut self, value: Value, key: &str) -> Result<Value> {
		let Value::Heap(handle) = value else {
			return Err(err(ErrorKind::Type));
		};

		match self.entry(handle)?.tag()? {
			Type::Object | Type::Struct(_) => (),
			Type::Range => return self.range_field(handle, key),
			Type::RangeFrom
			| Type::RangeFull
			| Type::RangeInclusive
			| Type::RangeToInclusive
			| Type::RangeTo => return self.other_range_field(handle, key),
			_ => return Err(err(ErrorKind::Type)),
		}
		let payload = match self.payload(handle) {
			Ok(payload) => payload,
			Err(error) => return Err(self.field_unread(handle, false, error)),
		};
		match payload {
			Payload::Record { fields, .. } => {
				let value = fields
					.iter()
					.find(|(name, _)| name.as_str() == key)
					.map(|(_, value)| *value)
					.ok_or_else(|| err(ErrorKind::IndexOutOfBounds))?;
				self.retain(value)?;
				Ok(value)
			}
			Payload::Object { .. } => self.object_field(handle, key),
			_ => Err(err(ErrorKind::Type)),
		}
	}

	pub(crate) fn field_get_mut(&mut self, value: Value, key: &str) -> Result<Value> {
		let Value::Heap(handle) = value else {
			return Err(err(if matches!(value, Value::Function { .. }) {
				ErrorKind::Type
			} else {
				ErrorKind::IndexOutOfBounds
			}));
		};
		if !matches!(self.entry(handle)?.tag()?, Type::Object | Type::Struct(_)) {
			return Err(err(ErrorKind::Type));
		}
		if let Err(error) = self.mutable(handle) {
			return Err(self.field_unread(handle, true, error));
		}
		match self.payload(handle)? {
			Payload::Record { tag, fields } => {
				let old = fields
					.iter()
					.find(|(name, _)| name.as_str() == key)
					.map(|(_, value)| *value);
				let old = old.ok_or_else(|| {
					err(if *tag == Type::Object {
						ErrorKind::IndexOutOfBounds
					} else {
						ErrorKind::Type
					})
				})?;
				self.retain(old)?;
				Ok(old)
			}
			Payload::Object { .. } => self.object_field_get_mut(handle, key),
			_ => Err(err(match self.entry(handle)?.tag()? {
				Type::Struct(_) => ErrorKind::IndexOutOfBounds,
				_ => ErrorKind::Type,
			})),
		}
	}

	pub(crate) fn field_set_mut(&mut self, value: Value, key: &str, new: Value) -> Result<()> {
		let Value::Heap(handle) = value else {
			return Err(err(ErrorKind::InvalidCode));
		};
		match self.mutable(handle)? {
			Payload::Record { fields, .. } => {
				let index = fields
					.iter()
					.position(|(name, _)| name.as_str() == key)
					.ok_or_else(|| err(ErrorKind::InvalidCode))?;
				let old = fields[index].1;
				if old == new {
					return Ok(());
				}
				let edges = self.replacement_edges(old, new)?;
				self.retain(new)?;
				let Payload::Record { fields, .. } = self.mutable(handle)? else {
					unreachable!()
				};
				fields[index].1 = new;
				self.edges = edges;
				self.assert_work();
				self.release(old)
			}
			Payload::Object { .. } => self.object_field_set_mut(handle, key, new),
			_ => Err(err(ErrorKind::InvalidCode)),
		}
	}

	pub(crate) fn set_field(&mut self, value: Value, key: &str, new: Value) -> Result<()> {
		let Value::Heap(handle) = value else {
			return Err(err(if matches!(value, Value::Function { .. }) {
				ErrorKind::Type
			} else {
				ErrorKind::IndexOutOfBounds
			}));
		};
		match self.entry(handle)?.tag()? {
			Type::Object | Type::Struct(_) => (),
			Type::Range => return self.set_range_field(handle, key, new),
			Type::RangeFrom
			| Type::RangeFull
			| Type::RangeInclusive
			| Type::RangeToInclusive
			| Type::RangeTo => return self.set_other_range_field(handle, key, new),
			_ => return Err(err(ErrorKind::Type)),
		}
		if let Type::Struct(n) = self.entry(handle)?.tag()? {
			if super::nominal::shape_copy(n) != Some(super::nominal::Shape::Named) {
				return Err(err(ErrorKind::IndexOutOfBounds));
			}
		}
		self.set_key(value, indexing::RecordKey::Static(key), new)
			.map_err(|error| {
				if matches!(error.detail, super::error::Detail::MissingKey { .. }) {
					// The instruction boundary supplies the static FieldRef. This is
					// never a dynamic missing-key diagnostic owned by Failure.
					err(ErrorKind::IndexOutOfBounds)
				} else {
					error
				}
			})
	}

	fn replacement_bytes(&self, h: Handle, charged_bytes: usize) -> Result<usize> {
		let bytes = self
			.bytes
			.checked_sub(self.entry(h)?.charged_bytes())
			.and_then(|n| n.checked_add(charged_bytes))
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		if bytes > self.limits.bytes {
			return Err(err(ErrorKind::StoreCapacity));
		}

		Ok(bytes)
	}

	pub(crate) fn concat_string(&mut self, a: Value, b: Value) -> Result<Value> {
		let left = self.text(a)?;
		let right = self.text(b)?;
		let len = left
			.len()
			.checked_add(right.len())
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		if len > self.limits.bytes.saturating_sub(self.bytes) {
			return Err(err(ErrorKind::StoreCapacity));
		}

		let mut text = String::try_with_capacity(len)?;
		text.try_push_str(left)?;
		text.try_push_str(right)?;
		self.admit(Payload::String(text))
	}

	// The binary heap-pair branch has already matched both handles. Keep its
	// generation-checked tag read at the callsite without changing tag() globally.
	#[inline(always)]
	pub(crate) fn binary_heap_tag(&self, h: Handle) -> Result<Type> {
		self.entry(h)?.tag()
	}
	pub(crate) fn tag(&self, value: Value) -> Result<Type> {
		match value {
			Value::Heap(h) => Ok(self.entry(h)?.tag()?),
			_ => value.primitive_type().ok_or_else(|| err(ErrorKind::Type)),
		}
	}

	/// Check a variant identity after validating only the root handle.
	#[inline(always)]
	pub(crate) fn variant_matches(&self, value: Value, expected: u32) -> Result<bool> {
		let Value::Heap(handle) = value else {
			return Ok(false);
		};
		Ok(match self.entry(handle)?.tag()? {
			Type::Struct(actual) => super::nominal::same_variant_id(actual, expected),
			_ => false,
		})
	}

	/// Concrete builtin identity for diagnostics and held iterator method dispatch.
	pub(crate) fn diagnostic_type(&self, value: Value) -> Option<super::error::TypeName> {
		use super::error::TypeName;
		let Value::Heap(h) = value else {
			return TypeName::primitive(value);
		};
		Some(match self.entry(h).ok()?.payload.as_ref() {
			Some(Payload::OtherRangeIterator { state: cursor, .. }) => cursor.diagnostic_type(),
			Some(Payload::RangeIterator { .. }) => TypeName::RangeIter,
			Some(Payload::ValueRangeIterator {
				next: Value::U64(_),
				..
			}) => TypeName::UnsignedRangeIter,
			Some(Payload::ValueRangeIterator {
				next: Value::Char(_),
				..
			}) => TypeName::CharRangeIter,
			Some(Payload::ValueRangeIterator { .. }) => TypeName::RangeIter,
			Some(Payload::Moved(Type::Iterator)) => self.moved_iterator_name(h)?,
			Some(Payload::Moved(tag)) => TypeName::from_type(*tag),
			Some(Payload::VectorIterator(iter)) => match self.payload(iter.handle).ok()?.tag() {
				Type::Object => match iter.part {
					Part::Pair => TypeName::ObjectIter,
					Part::Key => TypeName::ObjectKeys,
					Part::Value => TypeName::ObjectValues,
				},
				_ => TypeName::VecIter,
			},
			Some(Payload::OptionIterator { .. }) => TypeName::OptionIter,
			_ => TypeName::from_type(self.entry(h).ok()?.tag().ok()?),
		})
	}

	pub(crate) fn text(&self, value: Value) -> Result<&str> {
		match value {
			Value::Heap(h) => match self.payload(h)? {
				Payload::String(s) => Ok(s.as_str()),
				_ => Err(err(ErrorKind::Type)),
			},
			_ => Err(err(ErrorKind::Type)),
		}
	}

	pub(crate) fn len(&self, value: Value) -> Result<usize> {
		match value {
			Value::Unit => Ok(0),
			Value::Heap(h) => match self.payload(h)? {
				Payload::String(s) => Ok(s.len()),
				Payload::Object { fields, .. } => Ok(fields.len()),
				Payload::List {
					tag: Type::Vec | Type::Tuple,
					values,
				} => Ok(values.len()),
				_ => Err(err(ErrorKind::Type)),
			},
			_ => Err(err(ErrorKind::Type)),
		}
	}

	pub(crate) fn get(&mut self, value: Value, index: usize) -> Result<Value> {
		let v = match value {
			Value::Heap(h) => match self.payload(h)? {
				Payload::List { values, .. } => *values
					.get(index)
					.ok_or_else(|| err(ErrorKind::IndexOutOfBounds))?,
				_ => return Err(err(ErrorKind::Type)),
			},

			_ => return Err(err(ErrorKind::Type)),
		};

		self.retain(v)?;
		Ok(v)
	}

	pub(crate) fn set(&mut self, value: Value, index: usize, new: Value) -> Result<()> {
		let Value::Heap(h) = value else {
			return Err(err(ErrorKind::Type));
		};

		let old = match self.mutable(h)? {
			Payload::List { values, .. } if index < values.len() => values[index],
			Payload::List { .. } => return Err(err(ErrorKind::IndexOutOfBounds)),
			_ => return Err(err(ErrorKind::Type)),
		};

		let edges = self.replacement_edges(old, new)?;
		self.retain(new)?;
		let old = match self.mutable(h)? {
			Payload::List { values, .. } => core::mem::replace(&mut values[index], new),
			_ => unreachable!(),
		};

		self.edges = edges;
		self.assert_work();
		self.release(old)
	}

	pub(crate) fn push(&mut self, value: Value, new: Value) -> Result<()> {
		if matches!(value, Value::Heap(_)) && self.tag(value)? == Type::String {
			return self.push_char(value, new);
		}
		let Value::Heap(h) = value else {
			return Err(err(ErrorKind::Type));
		};

		let (len, cap) = match self.mutable(h)? {
			Payload::List {
				tag: Type::Vec,
				values,
			} => (values.len(), values.capacity()),
			_ => return Err(err(ErrorKind::Type)),
		};

		let edges = self
			.edges
			.checked_add(Self::heap_edge(new))
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		self.reserve_work(Self::heap_edge(new), 0)?;

		if len == cap {
			let growth = growth::Growth::next(cap)?;
			self.replacement_bytes(h, growth.bytes)?;
			let mut replacement = Vec::try_with_capacity(growth.capacity)?;
			let Payload::List { values, .. } = self.payload(h)? else {
				unreachable!()
			};

			for &value in values {
				replacement.try_push(value)?;
			}

			replacement.try_push(new)?;
			let charged_bytes = replacement
				.capacity()
				.checked_mul(size_of::<Value>())
				.ok_or_else(|| err(ErrorKind::Overflow))?;
			let bytes = self.replacement_bytes(h, charged_bytes)?;

			// Existing edges transfer to the replacement without another retain.
			// All allocations and accounting checks precede the new edge retain.
			self.retain(new)?;
			let entry = self.entry_mut(h)?;
			entry.payload = Some(Payload::List {
				tag: Type::Vec,
				values: replacement,
			});
			entry.set_charged_bytes(charged_bytes);
			self.bytes = bytes;
			self.edges = edges;
			self.assert_work();
			return Ok(());
		}

		self.retain(new)?;
		match self.mutable(h)? {
			Payload::List { values, .. } => values.try_push(new)?,
			_ => unreachable!(),
		};

		self.edges = edges;
		self.assert_work();
		Ok(())
	}

	/// A qualified insert passes the element as-is, even if it has been moved.
	/// A remove transfers the list's ownership of the element to the caller.
	#[cold]
	#[inline(never)]
	pub(crate) fn vec_mutation(
		&mut self,
		receiver: Value,
		position: Value,
		inserted: Option<Value>,
	) -> Result<Value> {
		use super::error::{Detail, MovedAccess};

		let Value::Heap(handle) = receiver else {
			return Err(err(ErrorKind::InvalidCode));
		};
		if self.tag(receiver)? != Type::Vec {
			return Err(err(ErrorKind::InvalidCode));
		}
		self.argument(receiver, 0, MovedAccess::Write)?;
		let index = self.usize_argument(position, 1)?;
		let length = self.len(receiver)?;
		if index > length || (inserted.is_none() && index == length) {
			return Err(
				err(ErrorKind::IndexOutOfBounds).with_detail(Detail::OutOfRange { index, length })
			);
		}

		if let Some(value) = inserted {
			// Push handles reservation, accounting and the sole new retain.
			// No callbacks or allocations separate publication from rotation.
			self.push(receiver, value)?;
			if index != length {
				let Payload::List { values, .. } =
					self.mutable(handle).expect("live Vec after push")
				else {
					unreachable!()
				};
				values[index..].rotate_right(1);
			}
			return Ok(Value::Unit);
		}

		let edges = self.edges;
		let Payload::List { values, .. } = self.mutable(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let remaining = edges
			.checked_sub(Self::heap_edge(values[index]))
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		let value = values.remove(index);
		self.edges = remaining;
		self.assert_work();
		Ok(value)
	}

	pub(crate) fn variant(
		&mut self,
		tag: Type,
		success: bool,
		payload: Option<Value>,
	) -> Result<Value> {
		if !matches!(
			tag,
			Type::Option | Type::Result | Type::GeneratorState | Type::ControlFlow
		) || tag != Type::Option && payload.is_none()
			|| tag == Type::Option && success != payload.is_some()
		{
			return Err(err(ErrorKind::Type));
		}

		self.admit(Payload::Variant {
			tag,
			success,
			payload,
		})
	}

	/// Read only the variant flag, not its child value or its readability.
	/// Moved, stale and closed parent errors retain the Store's existing domains.
	pub(crate) fn variant_success(&self, value: Value) -> Result<bool> {
		let Value::Heap(h) = value else {
			return Err(err(ErrorKind::InvalidCode));
		};
		match self.payload(h)? {
			Payload::Variant { success, .. } => Ok(*success),
			_ => Err(err(ErrorKind::InvalidCode)),
		}
	}

	pub(crate) fn variant_parts(&self, value: Value) -> Result<(Type, bool, Option<Value>)> {
		let Value::Heap(h) = value else {
			return Err(err(ErrorKind::Type));
		};

		match self.payload(h)? {
			Payload::Variant {
				tag,
				success,
				payload,
			} if matches!(tag, Type::Option | Type::Result) => Ok((*tag, *success, *payload)),
			_ => Err(err(ErrorKind::Type)),
		}
	}

	pub(crate) fn range(&mut self, start: i64, end: i64) -> Result<Value> {
		self.admit(Payload::Range { start, end })
	}

	pub(crate) fn iterator(&mut self, value: Value) -> Result<Value> {
		// Unit is stock's empty tuple and has an empty iterator.
		if value == Value::Unit {
			return self.admit(Payload::OptionIterator { payload: None });
		}
		if let Value::Heap(h) = value {
			// An iterator is its own iterator, as stock's `INTO_ITER`. Identity does
			// not read its payload: a moved iterator is rejected when next tries to
			// advance it, matching stock's site/access.
			let identity = match self.entry(h)?.payload.as_ref() {
				Some(
					Payload::VectorIterator(_)
					| Payload::OptionIterator { .. }
					| Payload::RangeIterator { .. }
					| Payload::ValueRangeIterator { .. }
					| Payload::Moved(Type::Iterator),
				) => true,
				Some(Payload::OtherRangeIterator {
					tag: Type::Iterator,
					..
				}) => true,
				// A generator moves into its iterator, also one that has moved.
				Some(
					Payload::OtherRangeIterator {
						tag: Type::Generator,
						..
					}
					| Payload::Moved(Type::Generator),
				) => {
					return self.generator_iterator(value);
				}
				_ => false,
			};
			if identity {
				self.retain(value)?;
				return Ok(value);
			}
			match self.payload(h)? {
				Payload::Collection(_) => {
					return self
						.collection_iter(value, crate::function::collections::Operation::Iter)
				}
				Payload::Variant {
					tag: Type::Option,
					payload,
					..
				} => {
					return self.admit(Payload::OptionIterator { payload: *payload });
				}
				Payload::ValueRange { start, end } => {
					let (next, end) = self.range_iteration_bounds(*start, *end)?;
					return self.admit(Payload::ValueRangeIterator { next, end });
				}
				Payload::Range { start, end } => {
					return self.admit(Payload::RangeIterator {
						next: *start,
						end: *end,
					});
				}
				Payload::OtherRange(shape) => return self.other_range_iterator(**shape),
				_ => (),
			}
		}

		let Value::Heap(handle) = value else {
			return Err(err(ErrorKind::Type));
		};

		// Admission acquires the retained root and shared lease together only
		// after every capacity and metadata check; no temporary lease escapes.
		self.admit(Payload::VectorIterator(Iter {
			handle,
			index: 0,
			part: Part::Pair,
		}))
	}

	/// `keys` or `values` of an object.
	#[cold]
	#[inline(never)]
	pub(crate) fn object_part(&mut self, object: Value, part: Part) -> Result<Value> {
		let Value::Heap(handle) = object else {
			return Err(err(ErrorKind::InvalidCode));
		};
		if self.payload(handle)?.tag() != Type::Object {
			return Err(err(ErrorKind::InvalidCode));
		}
		self.admit(Payload::VectorIterator(Iter {
			handle,
			index: 0,
			part,
		}))
	}

	/// `().iter()`: stock's slice iterator over the empty tuple. `for` over
	/// `()` keeps the cheaper empty [`Self::iterator`], whose identity no
	/// program can observe.
	#[cold]
	pub(crate) fn unit_iterator(&mut self) -> Result<Value> {
		let tuple = self.list(Type::Tuple, &[])?;
		let iterator = self.iterator(tuple);
		let released = self.release(tuple);
		match (iterator, released) {
			(Ok(iterator), Ok(())) => Ok(iterator),
			(Ok(iterator), Err(error)) => {
				let _ = self.release(iterator);
				Err(error)
			}
			(Err(error), _) => Err(error),
		}
	}

	// Lease-token iteration: exercised by the crate's own tests, not yet by the executor.
	#[cfg_attr(not(test), allow(dead_code))]
	pub(crate) fn begin_iter(&mut self, value: Value) -> Result<Iter> {
		let Value::Heap(h) = value else {
			return Err(err(ErrorKind::Type));
		};

		if self.payload(h)?.tag() != Type::Vec {
			return Err(err(ErrorKind::Type));
		}

		let readers = self
			.entry(h)?
			.readers
			.checked_add(1)
			.filter(|n| *n != sorting::EXCLUSIVE)
			.ok_or_else(|| err(ErrorKind::Overflow))?;
		self.retain(value)?;
		self.entry_mut(h)?.readers = readers;
		Ok(Iter {
			handle: h,
			index: 0,
			part: Part::Pair,
		})
	}

	// Lease-token iteration: exercised by the crate's own tests, not yet by the executor.
	#[cfg_attr(not(test), allow(dead_code))]
	pub(crate) fn next(&mut self, iter: &mut Iter) -> Result<Option<Value>> {
		let len = self.len(Value::Heap(iter.handle))?;
		if iter.index == len {
			return Ok(None);
		}

		let v = self.get(Value::Heap(iter.handle), iter.index)?;
		iter.index += 1;
		Ok(Some(v))
	}

	// Lease-token iteration: exercised by the crate's own tests, not yet by the executor.
	#[cfg_attr(not(test), allow(dead_code))]
	pub(crate) fn end_iter(&mut self, iter: Iter) -> Result<()> {
		let e = self.entry_mut(iter.handle)?;
		e.readers = e
			.readers
			.checked_sub(1)
			.ok_or_else(|| err(ErrorKind::InvalidHandle))?;
		self.release(Value::Heap(iter.handle))
	}

	fn children_room(&self, payload: &Payload) -> Result<()> {
		let count = Self::payload_edges(payload);
		if count > self.edges || count > self.work.capacity().saturating_sub(self.work.len()) {
			// W reserved room before these edges were admitted. Failure here is an
			// invariant error, not permission to allocate during cleanup.
			return Err(err(ErrorKind::InvalidCode));
		}

		Ok(())
	}

	/// Queue every owned heap edge without allocation. The capacity was checked
	/// before taking the payload. A malformed iterator lease reports an error
	/// but must still queue its retained owner root for drainage.
	fn enqueue_children(&mut self, mut payload: Payload) -> Result<()> {
		// Transfer held values back before accounting this guard's detached edges.
		let mut failure = match &mut payload {
			// These adjacent cold discriminants share one cold boundary.
			Payload::SortGuard(_)
			| Payload::OtherRange(_)
			| Payload::OtherRangeIterator { .. }
			| Payload::Host { .. } => self.prepare_boxed_detach(&mut payload)?,
			_ => None,
		};
		// The detached payload no longer holds live edges. Its children become
		// queued releases, without growing the queue or following native recursion.
		self.edges = self
			.edges
			.checked_sub(Self::payload_edges(&payload))
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		self.assert_work();

		if let Payload::VectorIterator(iter) = &payload {
			let result = (|| {
				let entry = self.entry_mut(iter.handle)?;
				entry.readers = entry
					.readers
					.checked_sub(1)
					.ok_or_else(|| err(ErrorKind::InvalidHandle))?;
				Ok(())
			})();
			if let Err(error) = result {
				failure = Some(error);
			}
		}

		for value in payload.children() {
			if matches!(value, Value::Heap(_)) {
				// Preflight and the store-wide edge bound prove spare capacity.
				self.work
					.try_push(value)
					.expect("release work was pre-reserved and checked");
				self.assert_work();
			}
		}

		failure.map_or(Ok(()), Err)
	}

	/// Process one release. Validate retirement bookkeeping before changing a
	/// last reference; malformed handles/links leave this entry untouched.
	fn release_one(&mut self, h: Handle) -> Result<()> {
		let entry = self.entry(h)?;
		let next = entry
			.strong
			.checked_sub(1)
			.ok_or_else(|| err(ErrorKind::InvalidHandle))?;
		if next == 0 && entry.readers != 0 {
			return Err(err(ErrorKind::AccessConflict));
		}

		if next != 0 {
			self.entry_mut(h)?.strong = next;
			return Ok(());
		}

		let previous = entry.previous;
		let following = entry.next;

		if let Some(previous) = previous {
			if self
				.slots
				.get(previous as usize)
				.and_then(|s| s.entry.as_ref())
				.is_none_or(|e| e.next != Some(h.slot))
			{
				return Err(err(ErrorKind::InvalidHandle));
			}
		} else if self.first != Some(h.slot) {
			return Err(err(ErrorKind::InvalidHandle));
		}

		if let Some(following) = following {
			if self
				.slots
				.get(following as usize)
				.and_then(|s| s.entry.as_ref())
				.is_none_or(|e| e.previous != Some(h.slot))
			{
				return Err(err(ErrorKind::InvalidHandle));
			}
		} else if self.last != Some(h.slot) {
			return Err(err(ErrorKind::InvalidHandle));
		}

		let bytes = self
			.bytes
			.checked_sub(entry.charged_bytes())
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		let live = self
			.live
			.checked_sub(1)
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		let generation = self.slots[h.slot as usize].generation.checked_add(1);

		if generation.is_some() && self.free.len() == self.free.capacity() {
			return Err(err(ErrorKind::InvalidCode));
		}

		if let Some(payload) = &entry.payload {
			self.children_room(payload)?;
		}

		// All retirement checks passed. No fallible structural mutation remains.
		let mut entry = self.slots[h.slot as usize]
			.entry
			.take()
			.expect("validated retiring entry");
		if let Some(previous) = previous {
			self.slots[previous as usize]
				.entry
				.as_mut()
				.expect("validated previous link")
				.next = following;
		} else {
			self.first = following;
		}

		if let Some(following) = following {
			self.slots[following as usize]
				.entry
				.as_mut()
				.expect("validated next link")
				.previous = previous;
		} else {
			self.last = previous;
		}

		self.bytes = bytes;
		self.live = live;

		if let Some(generation) = generation {
			self.slots[h.slot as usize].generation = generation;
			self.free
				.try_push(h.slot)
				.expect("retired slot fits reserved free list");
		} // Exhausted generations retire their slot permanently.

		if let Some(payload) = entry.payload.take() {
			self.enqueue_children(payload)?;
		}

		Ok(())
	}

	/// Always finish the queue. An invalid edge must not strand unrelated owned
	/// edges or hide the first error behind a later one; no recursion/allocation.
	fn drain_work(&mut self, mut failure: Option<Error>) -> Result<()> {
		while let Some(value) = self.work.pop() {
			self.assert_work();
			if let Value::Heap(h) = value {
				if let Err(error) = self.release_one(h) {
					if failure.is_none() {
						failure = Some(error);
					}
				}
			}
		}

		failure.map_or(Ok(()), Err)
	}

	/// A host root's release, reporting whether the root's own edge was consumed:
	/// `Err((false, e))` left the entry untouched (closed store, work queue
	/// full, or a last release refused by its retirement checks); `Err((true,
	/// e))` consumed the edge and a later drainage step failed (first error,
	/// everything drainable drained).
	pub(crate) fn release_owned(
		&mut self,
		value: Value,
	) -> core::result::Result<(), (bool, Error)> {
		if self.closed {
			return Err((false, err(ErrorKind::ClosedStore)));
		}

		let Value::Heap(h) = value else {
			return Ok(());
		};

		if self.work.len() == self.work.capacity() {
			return Err((false, err(ErrorKind::InvalidCode)));
		}

		if let Err(error) = self.release_one(h) {
			// release_one validates before changing a last reference and a
			// non-last decrement cannot fail; but a last release can fail AFTER
			// retiring the entry (a malformed lease found while enqueuing its
			// children, whose retained owner root is already queued). Whether
			// the edge was consumed is read off the store, not assumed: a
			// still-live entry means nothing changed; a retired one means the
			// queued edges must drain, keeping this first error.
			if self.slot(h).is_ok() {
				return Err((false, error));
			}

			return self.drain_work(Some(error)).map_err(|error| (true, error));
		}

		self.drain_work(None).map_err(|error| (true, error))
	}

	#[cfg(test)]
	pub(crate) fn zero_readers_for_test(&mut self, value: Value) {
		let Value::Heap(h) = value else {
			panic!("heap value expected");
		};

		self.entry_mut(h).unwrap().readers = 0;
	}
	/// Test hook: set an entry's reader count (the lease `mutable` refuses).
	#[cfg(test)]
	pub(crate) fn set_readers_for_test(&mut self, value: Value, readers: u32) {
		let Value::Heap(h) = value else {
			panic!("heap value expected");
		};
		self.entry_mut(h).unwrap().readers = readers;
	}

	#[cfg(all(test, feature = "native-code"))]
	pub(crate) fn limit_native_room_for_test(&mut self, bytes: usize) {
		self.limits.bytes = self.bytes.checked_add(bytes).unwrap();
	}

	#[cfg(test)]
	pub(crate) fn queued_work_for_test(&self) -> usize {
		self.work.len()
	}

	/// Test hook: move a live slot's generation near exhaustion so retirement
	/// at `u32::MAX` is reachable without `u32::MAX` releases.
	#[cfg(test)]
	pub(crate) fn set_generation_for_test(&mut self, value: Value, generation: u32) -> Value {
		let Value::Heap(h) = value else {
			panic!("heap value expected");
		};

		self.slots[h.slot as usize].generation = generation;
		Value::Heap(Handle {
			slot: h.slot,
			generation,
		})
	}

	#[cfg(test)]
	pub(crate) fn slot_capacity_for_test(&self) -> usize {
		self.slots.capacity()
	}

	#[cfg(test)]
	pub(crate) fn free_slots_for_test(&self) -> usize {
		self.free.len()
	}

	/// D13 test hook: queue a pending release without draining it.
	#[cfg(test)]
	pub(crate) fn push_work_for_test(&mut self, value: Value) {
		self.work.try_push(value).unwrap();
	}

	/// D13 test hook: the store's mutable state and accounting (everything but
	/// the process-unique id, the constant limits and the thread marker).
	#[cfg(test)]
	pub(crate) fn state_for_test(&self) -> std::string::String {
		std::format!(
			"{:?}",
			(
				self.closed,
				&self.slots,
				&self.free,
				&self.work,
				self.first,
				self.last,
				self.live,
				self.bytes,
			)
		)
	}

	/// D13: `release_slot` of a scalar is a no-op exactly while the store is
	/// open and no release work is queued.
	#[inline]
	pub(crate) fn scalar_release_is_noop(&self) -> bool {
		!self.closed && self.work.is_empty()
	}

	/// D13: `release_slot`'s scalar classification. Exhaustive with no
	/// wildcard, so a new `Value` variant must be classified here explicitly.
	#[inline]
	pub(crate) fn is_slot_scalar(value: &Value) -> bool {
		match value {
			Value::Unit
			| Value::Bool(_)
			| Value::I64(_)
			| Value::U64(_)
			| Value::F64(_)
			| Value::Char(_)
			| Value::Ordering(_)
			| Value::Type(_)
			| Value::Function { .. } => true,
			Value::Heap(_) => false,
		}
	}

	/// Executor slot release: skip only the empty scalar case. Closed stores
	/// and queued work still go through the original error/drainage path.
	#[inline]
	pub(crate) fn release_slot(&mut self, value: Value) -> Result<()> {
		let scalar = match value {
			Value::Unit
			| Value::Bool(_)
			| Value::I64(_)
			| Value::U64(_)
			| Value::F64(_)
			| Value::Char(_)
			| Value::Ordering(_)
			| Value::Type(_)
			| Value::Function { .. } => true,
			Value::Heap(_) => false,
		};

		if scalar && !self.closed && self.work.is_empty() {
			Ok(())
		} else {
			self.release(value)
		}
	}

	pub(crate) fn release(&mut self, value: Value) -> Result<()> {
		if self.closed {
			return Err(err(ErrorKind::ClosedStore));
		}

		// Process the initial root directly: enqueueing it would consume W's
		// spare root cell while still requiring that spare in the assertion.
		// Root first, then its children, then prior work preserves LIFO order.
		let failure = if let Value::Heap(h) = value {
			if self.work.len() == self.work.capacity() {
				Some(err(ErrorKind::InvalidCode))
			} else {
				self.release_one(h).err()
			}
		} else {
			None
		};
		self.drain_work(failure)
	}

	pub(crate) fn invalidate(&mut self, value: Value) -> Result<()> {
		let Value::Heap(h) = value else {
			return Ok(());
		};

		let entry = self.entry(h)?;
		if entry.readers != 0 {
			return Err(sorting::conflict(sorting::Access::Take, entry));
		}
		let entry = self.entry(h)?;
		let payload = entry.payload.as_ref().ok_or_else(|| {
			err(ErrorKind::AccessConflict).with_detail(super::error::Detail::Moved {
				access: super::error::MovedAccess::Take,
			})
		})?;
		if matches!(payload, Payload::Moved(_)) {
			return Err(
				err(ErrorKind::AccessConflict).with_detail(super::error::Detail::Moved {
					access: super::error::MovedAccess::Take,
				}),
			);
		}
		if matches!(payload, Payload::SortGuard(_)) {
			return Err(err(ErrorKind::InvalidCode));
		}
		if payload.is_utf8_error() {
			return self.take_utf8_error(h);
		}
		self.children_room(payload)?;
		let bytes = self
			.bytes
			.checked_sub(entry.charged_bytes())
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		let opaque_name = self.prepare_opaque_drop(h)?;
		let entry = self.entry_mut(h)?;
		let tag = entry.tag()?;
		let payload = entry
			.payload
			.replace(Payload::Moved(tag))
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		entry.set_charged_bytes(0);
		if let Some(name) = opaque_name {
			self.opaque_names
				.try_push((h, name))
				.expect("opaque identity was reserved before the move");
		}
		self.bytes = bytes;
		let failure = self.enqueue_children(payload).err();
		self.drain_work(failure)
	}

	/// Closes the store and frees every entry, including cycles and leased entries.
	/// Reports the first host disposal error after freeing the entries. Closing
	/// twice is a no-op. Afterwards every root is refused with [`ErrorKind::ClosedStore`].
	pub fn close(&mut self) -> Result<()> {
		if self.closed {
			return Ok(());
		}

		self.drain().map_or(Ok(()), Err)
	}

	fn drain(&mut self) -> Option<Error> {
		let mut failure = None;
		self.closed = true;
		self.opaque_names.clear();
		self.host_contents = None;
		self.struct_census = None;

		// Handle edges are inert bits. Do not decrement/follow them while draining.
		while let Some(index) = self.last {
			let Some(mut entry) = self.slots[index as usize].entry.take() else {
				break;
			};

			self.last = entry.previous;
			if let Some(Payload::Host { value, .. }) = &mut entry.payload {
				if let Err(error) = value.dispose() {
					failure.get_or_insert(error);
				}
			}

			// Dropping payload buffers follows no heap edge; Value::Heap is plain bits.
			drop(entry);
		}

		self.first = None;
		self.work.clear();
		self.edges = 0;
		self.free.clear();
		self.live = 0;
		self.bytes = 0;
		failure
	}
}

impl Drop for Store {
	fn drop(&mut self) {
		let _ = self.drain();
	}
}

// Synthetic ownership counts are available only to in-crate contract tests.
#[cfg(test)]
impl Store {
	pub(super) fn test_strong(&self, value: Value) -> u32 {
		let Value::Heap(h) = value else {
			panic!("heap expected")
		};

		self.entry(h).unwrap().strong
	}

	pub(super) fn test_set_strong(&mut self, value: Value, count: u32) {
		let Value::Heap(h) = value else {
			panic!("heap expected")
		};

		self.entry_mut(h).unwrap().strong = count;
	}
}

#[cfg(test)]
mod field_iter_tests;
#[cfg(test)]
mod iter_terminal_tests;

#[cfg(test)]
mod iter_adapter_tests;
#[cfg(test)]
mod mutation_tests;
#[cfg(test)]
mod number_method_tests;
#[cfg(test)]
mod object_method_tests;
#[cfg(test)]
mod variant_method_tests;

mod method_cmp;

mod owned_input;

#[cfg(feature = "image-effect-controls")]
mod image_debits {
	use core::cell::Cell;

	std::thread_local! {
		static BYTES: Cell<Option<u64>> = const { Cell::new(None) };
	}

	pub(super) fn commit(bytes: usize) {
		if let Some(total) = BYTES.get() {
			BYTES.set(Some(total.saturating_add(bytes as u64)));
		}
	}

	/// Add committed host-slot bytes from this synchronous image request to its context.
	#[doc(hidden)]
	pub fn count_image_host_debits<R>(counter: &Cell<u64>, run: impl FnOnce() -> R) -> R {
		struct Scope<'a> {
			counter: &'a Cell<u64>,
			previous: Option<u64>,
		}
		impl Drop for Scope<'_> {
			fn drop(&mut self) {
				let bytes = BYTES.replace(self.previous).unwrap_or_default();
				self.counter.set(self.counter.get().saturating_add(bytes));
			}
		}
		let _scope = Scope {
			counter,
			previous: BYTES.replace(Some(0)),
		};
		run()
	}
}
#[cfg(feature = "image-effect-controls")]
#[doc(hidden)]
pub use image_debits::count_image_host_debits;
