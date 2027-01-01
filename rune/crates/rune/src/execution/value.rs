//! Values of the execution core, as a host sees them: [`Root`]s, [`Scalar`]s and [`Type`]s.
//!
//! Internally values are plain tagged slots, with explicit store-mediated retain and
//! release for handles. Inside the core a value belongs to exactly one store by construction, so a
//! handle carries no owner: the owner check happens once, at the sealed host
//! boundary ([`Root`]), never on the executor's path. `Value` is 16 bytes.

/// An entry of one store. Crate-private fields: nothing outside the crate can
/// construct or inspect one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Handle {
	pub(crate) slot: u32,
	pub(crate) generation: u32,
}

/// A nominal type identity: an index into the crate-private, process-wide
/// interner. Same hash, same identity, in every program and store.
/// Private field: a host cannot fabricate one.
///
/// The table is global to the process and append-only: an identity is never reclaimed,
/// even after every program and store that used it is gone. It holds at most 4,096
/// identities, with names of at most 256 bytes and at most 256 KiB of names in total for
/// the life of the process. A compile that needs a new identity once the table is full is
/// refused with [`Refusal::TypeTable`](crate::execution::error::Refusal::TypeTable).
///
/// ```compile_fail
/// let _ = rune::execution::value::Nominal(0);
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Nominal(pub(crate) u32);
impl PartialEq for Nominal {
	fn eq(&self, other: &Self) -> bool {
		self.0 == other.0 || super::nominal::same_type(*self, *other)
	}
}
impl Eq for Nominal {}

/// The type of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
	/// `()`.
	Unit,
	/// `bool`.
	Bool,
	/// `i64`.
	I64,
	/// `u64`.
	U64,
	/// `f64`.
	F64,
	/// `char`.
	Char,
	/// `std::cmp::Ordering`.
	Ordering,
	/// `String`.
	String,
	/// `Vec`.
	Vec,
	/// A tuple.
	Tuple,
	/// An anonymous object (`#{...}`).
	Object,
	/// A struct declared by a script, identified by its interned [`Nominal`].
	Struct(Nominal),
	/// `Option`.
	Option,
	/// `Result`.
	Result,
	/// A range.
	Range,
	/// An iterator.
	Iterator,
	/// A capturing function value.
	Function,
	/// An unbounded range with a start (`start..`).
	RangeFrom,
	/// A range without endpoints (`..`).
	RangeFull,
	/// A range including both endpoints (`start..=end`).
	RangeInclusive,
	/// An inclusive upper bound (`..=end`).
	RangeToInclusive,
	/// An exclusive upper bound (`..end`).
	RangeTo,
	/// An enrolled native object. Its fields are never visible to the engine.
	Host(Nominal),
	/// A mutable sequence of bytes.
	Bytes,
	/// The iterator type `VecIter`, only ever held by a type value.
	VecIter,
	/// The iterator type `ObjectIter`, only ever held by a type value.
	ObjectIter,
	/// `std::object::Keys`, only ever held by a type value.
	ObjectKeys,
	/// `std::object::Values`, only ever held by a type value.
	ObjectValues,
	/// The iterator type `OptionIter`, only ever held by a type value.
	OptionIter,
	/// The iterator type `RangeIter`, only ever held by a type value.
	RangeIter,
	/// The iterator type `UnsignedRangeIter`, only ever held by a type value.
	UnsignedRangeIter,
	/// The iterator type `CharRangeIter`, only ever held by a type value.
	CharRangeIter,
	/// The iterator type `RangeFromIter`, only ever held by a type value.
	RangeFromIter,
	/// The iterator type `UnsignedRangeFromIter`, only ever held by a type value.
	UnsignedRangeFromIter,
	/// The iterator type `CharRangeFromIter`, only ever held by a type value.
	CharRangeFromIter,
	/// The iterator type `RangeInclusiveIter`, only ever held by a type value.
	RangeInclusiveIter,
	/// The iterator type `UnsignedRangeInclusiveIter`, only ever held by a type value.
	UnsignedRangeInclusiveIter,
	/// The iterator type `CharRangeInclusiveIter`, only ever held by a type value.
	CharRangeInclusiveIter,
	/// The iterator type `StringSplit`, only ever held by a type value.
	StringSplit,
	/// The iterator type `CharSplit`, only ever held by a type value.
	CharSplit,
	/// A split by a function, only ever held by a type value.
	FunctionSplit,
	/// The iterator type `Chars`, only ever held by a type value.
	Chars,
	/// The iterator type `Skip`, only ever held by a type value.
	Skip,
	/// The iterator type `Take`, only ever held by a type value.
	Take,
	/// The iterator type `Map`, only ever held by a type value.
	Map,
	/// The iterator type `Filter`, only ever held by a type value.
	Filter,
	/// The iterator type `FilterMap`, only ever held by a type value.
	FilterMap,
	/// The iterator type `FlatMap`, only ever held by a type value.
	FlatMap,
	/// The iterator type `Enumerate`, only ever held by a type value.
	Enumerate,
	/// The iterator type `Chain`, only ever held by a type value.
	Chain,
	/// The iterator type `Rev`, only ever held by a type value.
	Rev,
	/// The iterator type `Peekable`, only ever held by a type value.
	Peekable,
	/// `std::ops::generator::Iter`, only ever held by a type value.
	GeneratorIter,
	/// `std::ops::generator::Generator`.
	Generator,
	/// `std::ops::generator::GeneratorState`.
	GeneratorState,
	/// `std::ops::ControlFlow`.
	ControlFlow,
	/// `std::iter::Once`, only ever held by a type value.
	Once,
	/// `std::iter::Empty`, only ever held by a type value.
	Empty,
	/// `std::future::Future`.
	Future,
	/// `std::stream::Stream`.
	Stream,
	/// `std::num::Array`.
	Array,
	/// `std::num::ArrayIter`.
	ArrayIter,
	/// `std::mem::Snapshot`.
	Snapshot,
	/// `std::collections::hash_map::HashMap`.
	HashMap,
	/// `std::collections::hash_set::HashSet`.
	HashSet,
	/// `std::collections::vec_deque::VecDeque`.
	VecDeque,
	/// `std::collections::hash_map::Iter`.
	HashMapIter,
	/// `std::collections::hash_map::Keys`.
	HashMapKeys,
	/// `std::collections::hash_map::Values`.
	HashMapValues,
	/// `std::collections::hash_set::Iter`.
	HashSetIter,
	/// `std::collections::hash_set::Difference`.
	Difference,
	/// `std::collections::hash_set::Intersection`.
	Intersection,
	/// `std::collections::hash_set::Union`.
	Union,
	/// `std::collections::vec_deque::Iter`.
	VecDequeIter,
}

impl Type {
	/// The type value of an iterator with this name.
	pub(crate) fn of_iterator(name: super::error::TypeName) -> Option<Self> {
		use super::error::TypeName as N;
		Some(match name {
			N::VecIter => Self::VecIter,
			N::ObjectIter => Self::ObjectIter,
			N::ObjectKeys => Self::ObjectKeys,
			N::ObjectValues => Self::ObjectValues,
			N::OptionIter => Self::OptionIter,
			N::RangeIter => Self::RangeIter,
			N::UnsignedRangeIter => Self::UnsignedRangeIter,
			N::CharRangeIter => Self::CharRangeIter,
			N::RangeFromIter => Self::RangeFromIter,
			N::UnsignedRangeFromIter => Self::UnsignedRangeFromIter,
			N::CharRangeFromIter => Self::CharRangeFromIter,
			N::RangeInclusiveIter => Self::RangeInclusiveIter,
			N::UnsignedRangeInclusiveIter => Self::UnsignedRangeInclusiveIter,
			N::CharRangeInclusiveIter => Self::CharRangeInclusiveIter,
			N::StringSplit => Self::StringSplit,
			N::CharSplit => Self::CharSplit,
			N::FunctionSplit => Self::FunctionSplit,
			N::Chars => Self::Chars,
			N::Skip => Self::Skip,
			N::Take => Self::Take,
			N::Map => Self::Map,
			N::Filter => Self::Filter,
			N::FilterMap => Self::FilterMap,
			N::FlatMap => Self::FlatMap,
			N::Enumerate => Self::Enumerate,
			N::Chain => Self::Chain,
			N::Rev => Self::Rev,
			N::Peekable => Self::Peekable,
			N::Once => Self::Once,
			N::Empty => Self::Empty,
			N::HashMapIter => Self::HashMapIter,
			N::HashMapKeys => Self::HashMapKeys,
			N::HashMapValues => Self::HashMapValues,
			N::HashSetIter => Self::HashSetIter,
			N::Difference => Self::Difference,
			N::Intersection => Self::Intersection,
			N::Union => Self::Union,
			N::VecDequeIter => Self::VecDequeIter,
			N::GeneratorIter => Self::GeneratorIter,
			_ => return None,
		})
	}

	/// The type value of the iterator that `hash` names.
	#[cold]
	pub(crate) fn iterator_of_hash(hash: crate::Hash) -> Option<Self> {
		const ALL: [Type; 39] = [
			Type::VecIter,
			Type::ObjectIter,
			Type::ObjectKeys,
			Type::ObjectValues,
			Type::OptionIter,
			Type::RangeIter,
			Type::UnsignedRangeIter,
			Type::CharRangeIter,
			Type::RangeFromIter,
			Type::UnsignedRangeFromIter,
			Type::CharRangeFromIter,
			Type::RangeInclusiveIter,
			Type::UnsignedRangeInclusiveIter,
			Type::CharRangeInclusiveIter,
			Type::StringSplit,
			Type::CharSplit,
			Type::FunctionSplit,
			Type::Chars,
			Type::Skip,
			Type::Take,
			Type::Map,
			Type::Filter,
			Type::FilterMap,
			Type::FlatMap,
			Type::Enumerate,
			Type::Chain,
			Type::Rev,
			Type::Peekable,
			Type::Once,
			Type::Empty,
			Type::HashMapIter,
			Type::HashMapKeys,
			Type::HashMapValues,
			Type::HashSetIter,
			Type::Difference,
			Type::Intersection,
			Type::Union,
			Type::VecDequeIter,
			Type::GeneratorIter,
		];
		ALL.into_iter().find(|tag| {
			tag.iterator_name()
				.is_some_and(|name| name.builtin_hash() == Some(hash))
		})
	}

	/// The exact iterator name, when this is the type value of an iterator.
	pub(crate) fn iterator_name(self) -> Option<super::error::TypeName> {
		use super::error::TypeName as N;
		Some(match self {
			Self::VecIter => N::VecIter,
			Self::ObjectIter => N::ObjectIter,
			Self::ObjectKeys => N::ObjectKeys,
			Self::ObjectValues => N::ObjectValues,
			Self::OptionIter => N::OptionIter,
			Self::RangeIter => N::RangeIter,
			Self::UnsignedRangeIter => N::UnsignedRangeIter,
			Self::CharRangeIter => N::CharRangeIter,
			Self::RangeFromIter => N::RangeFromIter,
			Self::UnsignedRangeFromIter => N::UnsignedRangeFromIter,
			Self::CharRangeFromIter => N::CharRangeFromIter,
			Self::RangeInclusiveIter => N::RangeInclusiveIter,
			Self::UnsignedRangeInclusiveIter => N::UnsignedRangeInclusiveIter,
			Self::CharRangeInclusiveIter => N::CharRangeInclusiveIter,
			Self::StringSplit => N::StringSplit,
			Self::CharSplit => N::CharSplit,
			Self::FunctionSplit => N::FunctionSplit,
			Self::Chars => N::Chars,
			Self::Skip => N::Skip,
			Self::Take => N::Take,
			Self::Map => N::Map,
			Self::Filter => N::Filter,
			Self::FilterMap => N::FilterMap,
			Self::FlatMap => N::FlatMap,
			Self::Enumerate => N::Enumerate,
			Self::Chain => N::Chain,
			Self::Rev => N::Rev,
			Self::Peekable => N::Peekable,
			Self::Once => N::Once,
			Self::Empty => N::Empty,
			Self::HashMapIter => N::HashMapIter,
			Self::HashMapKeys => N::HashMapKeys,
			Self::HashMapValues => N::HashMapValues,
			Self::HashSetIter => N::HashSetIter,
			Self::Difference => N::Difference,
			Self::Intersection => N::Intersection,
			Self::Union => N::Union,
			Self::VecDequeIter => N::VecDequeIter,
			Self::GeneratorIter => N::GeneratorIter,
			_ => return None,
		})
	}
}

/// The executor's slot value. A `Heap` variant can only be produced by a
/// `Store`, because no `Handle` can be constructed or read outside the crate
/// (see [`Handle`]); `Function` carries the identity of the program it
/// indexes. A `Value` never crosses the host boundary: `Executor::invoke`
/// and every `Store` method a host can call take and return [`Root`]s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Value {
	Unit,
	Bool(bool),
	I64(i64),
	U64(u64),
	F64(f64),
	Char(char),
	/// A `std::cmp::Ordering`.
	Ordering(core::cmp::Ordering),
	Heap(Handle),
	Function {
		code: u32,
		id: u32,
	},
	Type(Type),
}

impl Value {
	/// Heap tags require generation validation by the store, not a blind tag read.
	pub(crate) fn primitive_type(self) -> Option<Type> {
		Some(match self {
			Self::Unit => Type::Unit,
			Self::Bool(_) => Type::Bool,
			Self::I64(_) => Type::I64,
			Self::U64(_) => Type::U64,
			Self::F64(_) => Type::F64,
			Self::Char(_) => Type::Char,
			Self::Ordering(_) => Type::Ordering,
			_ => return None,
		})
	}
}

/// A scalar read back through the host boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scalar {
	/// `()`.
	Unit,
	/// A `bool`.
	Bool(bool),
	/// An `i64`.
	I64(i64),
	/// A `u64`.
	U64(u64),
	/// An `f64`.
	F64(f64),
	/// A `char`.
	Char(char),
	/// A `std::cmp::Ordering`.
	Ordering(core::cmp::Ordering),
}

/// The host's owned reference to a value of one store: the only way a value
/// crosses the boundary. Affine: not `Copy`, not `Clone`; `Store::root_release`
/// consumes it and `Store::root_retain` makes an independently counted owner.
/// Private fields: a host can neither read the brand nor forge one.
///
/// Release is manual. Dropping a `Root` without
/// [`Store::root_release`](crate::execution::heap::Store::root_release) does not
/// release its reference: a heap entry it owns stays live and charged against the store's
/// [`Limits`](crate::execution::heap::Limits) until the store is closed or dropped,
/// which frees every entry. Scalar roots own no entry.
///
/// ```compile_fail
/// fn f(r: rune::execution::value::Root) -> u64 { r.store }
/// ```
///
/// ```compile_fail
/// fn f(r: &rune::execution::value::Root) -> rune::execution::value::Root { r.clone() }
/// ```
///
/// ```compile_fail
/// fn f(r: rune::execution::value::Root) -> (rune::execution::value::Root, rune::execution::value::Root) { (r, r) }
/// ```
///
/// ```compile_fail
/// fn f(s: &mut rune::execution::heap::Store, r: rune::execution::value::Root) {
///     s.root_release(r).unwrap();
///     s.root_len(&r).unwrap();
/// }
/// ```
///
/// ```compile_fail
/// fn f(s: &rune::execution::heap::Store, r: &rune::execution::value::Root) {
///     s.import(r).unwrap();
/// }
/// ```
///
/// ```compile_fail
/// fn f(s: &rune::execution::heap::Store, v: rune::execution::value::Value) -> rune::execution::value::Root {
///     s.export(v)
/// }
/// ```
#[derive(Debug)]
pub struct Root {
	pub(crate) store: u64,
	pub(crate) value: Value,
}

/// Why `root_release` refused before consuming the reference: the unchanged
/// owned root comes back so the only owner is not lost.
#[derive(Debug)]
pub enum ReleaseError {
	/// Refused before the root's edge was released (closed, foreign or retired
	/// store entry, or a last release rejected by its retirement checks): the
	/// unchanged root is returned.
	Refused {
		/// The unchanged root, still owned by the caller.
		root: Root,
		/// Why the release was refused.
		error: super::error::Error,
	},
	/// The edge was released and a later drainage step failed: the root is consumed.
	Failed(super::error::Error),
}

impl Type {
	pub(crate) fn nominal(self) -> Option<Nominal> {
		match self {
			Self::Struct(n) | Self::Host(n) => Some(n),
			_ => None,
		}
	}
}
