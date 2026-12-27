//! Methods of iterators that are values: the adapters that a program keeps,
//! the operations their compiled steps use, and the certificate of each method.
use super::iter_terminal::{trait_provided, Closure, Terminal, DOUBLE_ENDED, ITERATOR};
use crate::modules::iter as std_iter;
use crate::{Hash, TypeHash};

/// An operation of a held adapter. A guard is what [`Operation::Begin`] gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum Operation {
	/// An adapter of its parts and its kind.
	Adapter,
	/// A view of an iterator from its back.
	Rev,
	/// Whether a draw that gave nothing waits for a step.
	Wanted,
	/// The step function that a draw waits for.
	Enter,
	/// Locks the adapter for a step and gives the guard.
	Begin,
	/// The iterator on a side of the adapter, in the direction of the step.
	Side,
	/// Puts an iterator on a side.
	Put,
	/// The function of the adapter.
	Function,
	/// The index of the element that `enumerate` drew.
	Index,
	/// How many elements `skip` and `take` drop before the next one.
	Drops,
	/// What `peekable` gives without a draw.
	Peeked,
	/// What `peekable` gives when a draw found nothing.
	Last,
	/// The element that `peek` keeps, and the keeping of one.
	Peek,
	Keep,
	/// The step made an element, found the end, or made an option of the two.
	Ready,
	End,
	Give,
	/// `size_hint`.
	SizeHint,
	/// The iterator that a comparison waits for.
	Compared,
	/// Goes on with a comparison: a bool, or the comparison that waits again.
	Compare,
	/// `Option.take`.
	OptionTake,
	/// Whether `nth` leaves this iterator as it is, as it does for the iterator
	/// of a vector with no element at the count.
	Stays,
}

impl Operation {
	pub(crate) const FIRST: u32 = 0x8000_3220;
	const ALL: [Self; 22] = [
		Self::Adapter,
		Self::Rev,
		Self::Wanted,
		Self::Enter,
		Self::Begin,
		Self::Side,
		Self::Put,
		Self::Function,
		Self::Index,
		Self::Drops,
		Self::Peeked,
		Self::Last,
		Self::Peek,
		Self::Keep,
		Self::Ready,
		Self::End,
		Self::Give,
		Self::SizeHint,
		Self::Compared,
		Self::Compare,
		Self::OptionTake,
		Self::Stays,
	];

	pub(crate) const fn id(self) -> u32 {
		Self::FIRST + self as u32
	}

	pub(crate) fn from_id(id: u32) -> Option<Self> {
		Self::ALL
			.get(id.checked_sub(Self::FIRST)? as usize)
			.copied()
	}

	/// Operand count.
	pub(crate) const fn arity(self) -> u32 {
		match self {
			Self::Put => 3,
			Self::Adapter | Self::Side | Self::Keep | Self::Ready | Self::Give | Self::Stays => 2,
			_ => 1,
		}
	}
}

/// A method of an iterator that the compiler writes as a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
	Map,
	Filter,
	FilterMap,
	FlatMap,
	Enumerate,
	Chain,
	Skip,
	Take,
	Peekable,
	Rev,
	Peek,
	NextBack,
	Nth,
	NthBack,
	SizeHint,
	IntoIter,
	/// A consumer, by the hash of its call.
	Consumer(Hash),
}

impl Method {
	const NAMED: [(Self, &'static str); 16] = [
		(Self::Map, "map"),
		(Self::Filter, "filter"),
		(Self::FilterMap, "filter_map"),
		(Self::FlatMap, "flat_map"),
		(Self::Enumerate, "enumerate"),
		(Self::Chain, "chain"),
		(Self::Skip, "skip"),
		(Self::Take, "take"),
		(Self::Peekable, "peekable"),
		(Self::Rev, "rev"),
		(Self::Peek, "peek"),
		(Self::NextBack, "next_back"),
		(Self::Nth, "nth"),
		(Self::NthBack, "nth_back"),
		(Self::SizeHint, "size_hint"),
		(Self::IntoIter, "into_iter"),
	];

	/// The method that a call names, with the hash of its type parameters.
	#[cold]
	pub(crate) fn from_hash(hash: Hash) -> Option<Self> {
		if let Some((method, _)) = Self::NAMED
			.into_iter()
			.find(|(_, name)| Hash::ident(name) == hash)
		{
			return Some(method);
		}
		let consumer = Terminal::from_hash(hash)
			.is_some_and(|t| !matches!(t, Terminal::Skip | Terminal::Take))
			|| Closure::from_hash(hash).is_some_and(|c| !c.adapter());
		consumer.then_some(Self::Consumer(hash))
	}

	/// The number of the adapter that the method makes, which its cell keeps.
	pub(crate) fn kind(self) -> Option<u64> {
		Self::NAMED[..9]
			.iter()
			.position(|(method, _)| *method == self)
			.map(|n| n as u64)
	}

	/// Whether every iterator has the method.
	pub(crate) fn everywhere(self) -> bool {
		!matches!(
			self,
			Self::Rev | Self::Peek | Self::NextBack | Self::NthBack
		)
	}
}

/// The iterators that the engine can hold.
pub(crate) const ITERATORS: [Hash; 25] = {
	use crate::modules::{option, string};
	use crate::runtime::{object, range, range_from, range_inclusive, slice};
	[
		slice::Iter::HASH,
		object::RuneIter::HASH,
		option::Iter::HASH,
		range::RangeIter::<i64>::HASH,
		range::RangeIter::<u64>::HASH,
		range::RangeIter::<char>::HASH,
		range_inclusive::RangeInclusiveIter::<i64>::HASH,
		range_inclusive::RangeInclusiveIter::<u64>::HASH,
		range_inclusive::RangeInclusiveIter::<char>::HASH,
		range_from::RangeFromIter::<i64>::HASH,
		range_from::RangeFromIter::<u64>::HASH,
		range_from::RangeFromIter::<char>::HASH,
		string::Chars::HASH,
		string::Split::<crate::alloc::String>::HASH,
		string::Split::<char>::HASH,
		std_iter::Skip::HASH,
		std_iter::Take::HASH,
		std_iter::Map::HASH,
		std_iter::Filter::HASH,
		std_iter::FilterMap::HASH,
		std_iter::FlatMap::HASH,
		std_iter::Enumerate::HASH,
		std_iter::Chain::HASH,
		std_iter::Rev::HASH,
		std_iter::Peekable::HASH,
	]
};

/// Whether `receiver` is an iterator whose method at `name` is the library's.
#[cold]
pub(crate) fn provided(context: &crate::Context, receiver: Hash, name: Hash) -> bool {
	if !ITERATORS.contains(&receiver) || !context.iter_method(super::iter::Name::Next) {
		return false;
	}
	let hash = Hash::associated_function(receiver, name);
	match Method::from_hash(name) {
		None => false,
		// The type's own method, which its module installs once.
		Some(Method::Peek) => {
			receiver == std_iter::Peekable::HASH && context.lookup_function(hash).is_some()
		}
		Some(Method::Rev | Method::NextBack | Method::NthBack) => {
			trait_provided(context, hash, DOUBLE_ENDED)
		}
		Some(_) => trait_provided(context, hash, ITERATOR),
	}
}

/// Whether the library's `Option.map` or `Option.take` is at `receiver` and
/// `name`, which iterators have too.
#[cold]
pub(crate) fn option_method(context: &crate::Context, receiver: Hash, name: Hash) -> bool {
	receiver == Option::<crate::runtime::Value>::HASH
		&& (name == Closure::Map.hash() || name == Terminal::Take.hash())
		&& context
			.lookup_function(Hash::associated_function(receiver, name))
			.is_some()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn operations_and_methods_keep_their_numbers() {
		for (n, operation) in Operation::ALL.into_iter().enumerate() {
			assert_eq!(operation as usize, n);
			assert_eq!(Operation::from_id(operation.id()), Some(operation));
		}
		assert_eq!(
			Operation::from_id(Operation::FIRST + Operation::ALL.len() as u32),
			None
		);
		assert_eq!(Operation::from_id(Operation::FIRST - 1), None);
		for (method, name) in Method::NAMED {
			assert_eq!(Method::from_hash(Hash::ident(name)), Some(method));
		}
		assert_eq!(Method::Peekable.kind(), Some(8));
		assert_eq!(Method::Rev.kind(), None);
	}
}
