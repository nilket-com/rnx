//! Reserved identities and the subset with no execution representation.
//!
//! The excluded types have no builtin payload, constructor or host import
//! representation. Nominal admission also reserves their hashes, including enum
//! parent hashes, so a source declaration in another Context cannot mint one.
//! Roots preserve this invariant across programs: hosts cannot forge a Nominal.
//! Adding a representation for any of these types must first remove its exclusion
//! and implement or refuse every affected dynamic method provider.
use super::error::{Error, Refusal, Result};
use crate::{Hash, TypeHash};

/// Represented builtins first, then the types with no engine value.
pub(super) const RESERVED: [Hash; 22] = [
	crate::runtime::Bytes::HASH,
	crate::runtime::generator::Iter::HASH,
	crate::runtime::Stream::HASH,
	crate::runtime::object::RuneIterKeys::HASH,
	crate::runtime::object::RuneValues::HASH,
	crate::modules::string::Split::<crate::runtime::Function>::HASH,
	crate::modules::iter::Empty::HASH,
	crate::modules::iter::Once::HASH,
	crate::modules::collections::HashMap::HASH,
	crate::modules::collections::HashSet::HASH,
	crate::modules::collections::VecDeque::HASH,
	crate::modules::collections::hash_map::Iter::HASH,
	crate::modules::collections::hash_map::Keys::HASH,
	crate::modules::collections::hash_map::Values::HASH,
	crate::modules::collections::hash_set::Iter::HASH,
	crate::modules::collections::hash_set::Difference::HASH,
	crate::modules::collections::hash_set::Intersection::HASH,
	crate::modules::collections::hash_set::Union::HASH,
	crate::modules::collections::vec_deque::Iter::HASH,
	crate::packed_array::Array::HASH,
	crate::modules::mem::Snapshot::HASH,
	crate::modules::num::array::iterator::ITER_HASH,
];

#[cfg(test)]
const REPRESENTED: usize = RESERVED.len();

#[cfg(test)]
pub(super) fn unreachable(receiver: Hash) -> bool {
	RESERVED[REPRESENTED..].contains(&receiver)
}

/// Reject before looking up or publishing a nominal, even if an earlier
/// descriptor already has the hash. A variant dispatches by its enum's hash.
pub(super) fn check_nominal(hash: u64, enum_hash: u64) -> Result<()> {
	if RESERVED.contains(&Hash::new(hash)) || RESERVED.contains(&Hash::new(enum_hash)) {
		return Err(Error::refused(Refusal::TypeExpr));
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn excluded_receivers_are_disjoint_from_represented_builtins() {
		for receiver in &RESERVED[REPRESENTED..] {
			assert!(!crate::function::methods::RECEIVERS.contains(receiver));
			assert!(unreachable(*receiver));
		}
		assert!(!unreachable(crate::runtime::Bytes::HASH));
		for receiver in RESERVED {
			assert_eq!(
				check_nominal(receiver.into_inner(), 0).unwrap_err().refusal,
				Some(Refusal::TypeExpr)
			);
			assert_eq!(
				check_nominal(1, receiver.into_inner()).unwrap_err().refusal,
				Some(Refusal::TypeExpr)
			);
		}
		assert!(!unreachable(Hash::new(1)));
		check_nominal(1, 0).unwrap();
	}
}

// TypeName::from_type and builtin_hash are exhaustive matches over engine Type
// and diagnostic identities. This additional exhaustive match ties every builtin
// identity (including each iterator family and Type tokens) to the same receiver
// table that dynamic compilation proves over. Nominals come from Query/Context.
#[cfg(test)]
#[test]
fn collection_get_universe_covers_every_diagnostic_receiver_kind() {
	use super::detail::TypeName as T;
	fn covered(name: T) -> bool {
		match name {
			T::Struct(_) => true,
			T::Bytes
			| T::Unit
			| T::Bool
			| T::I64
			| T::U64
			| T::F64
			| T::Char
			| T::Ordering
			| T::String
			| T::Vec
			| T::Tuple
			| T::Object
			| T::Option
			| T::Result
			| T::Range
			| T::RangeInclusive
			| T::VecIter
			| T::RangeIter
			| T::UnsignedRangeIter
			| T::CharRangeIter
			| T::Function
			| T::Type
			| T::RangeFrom
			| T::RangeFull
			| T::RangeToInclusive
			| T::RangeTo
			| T::RangeInclusiveIter
			| T::UnsignedRangeInclusiveIter
			| T::CharRangeInclusiveIter
			| T::RangeFromIter
			| T::UnsignedRangeFromIter
			| T::CharRangeFromIter
			| T::OptionIter
			| T::StringSplit
			| T::CharSplit
			| T::FunctionSplit
			| T::Chars
			| T::Skip
			| T::Take
			| T::ObjectIter
			| T::ObjectKeys
			| T::ObjectValues
			| T::Map
			| T::Filter
			| T::FilterMap
			| T::FlatMap
			| T::Enumerate
			| T::Chain
			| T::Rev
			| T::Peekable
			| T::Once
			| T::Empty
			| T::Array
			| T::ArrayIter
			| T::Snapshot
			| T::HashMap
			| T::HashSet
			| T::VecDeque
			| T::HashMapIter
			| T::HashMapKeys
			| T::HashMapValues
			| T::HashSetIter
			| T::Difference
			| T::Intersection
			| T::Union
			| T::VecDequeIter
			| T::GeneratorIter
			| T::Generator
			| T::GeneratorState
			| T::ControlFlow
			| T::Future
			| T::Stream => name
				.builtin_hash()
				.is_some_and(|hash| crate::function::methods::RECEIVERS.contains(&hash)),
		}
	}
	for name in [
		T::Unit,
		T::Bool,
		T::I64,
		T::U64,
		T::F64,
		T::Char,
		T::Ordering,
		T::String,
		T::Vec,
		T::Tuple,
		T::Object,
		T::Option,
		T::Result,
		T::Range,
		T::RangeInclusive,
		T::VecIter,
		T::RangeIter,
		T::UnsignedRangeIter,
		T::CharRangeIter,
		T::Function,
		T::Type,
		T::RangeFrom,
		T::RangeFull,
		T::RangeToInclusive,
		T::RangeTo,
		T::RangeInclusiveIter,
		T::UnsignedRangeInclusiveIter,
		T::CharRangeInclusiveIter,
		T::RangeFromIter,
		T::UnsignedRangeFromIter,
		T::CharRangeFromIter,
		T::OptionIter,
		T::StringSplit,
		T::CharSplit,
		T::FunctionSplit,
		T::Chars,
		T::Skip,
		T::Take,
		T::ObjectIter,
		T::ObjectKeys,
		T::ObjectValues,
		T::Bytes,
		T::Array,
		T::ArrayIter,
		T::Snapshot,
		T::HashMap,
		T::HashSet,
		T::VecDeque,
		T::HashMapIter,
		T::HashMapKeys,
		T::HashMapValues,
		T::HashSetIter,
		T::Difference,
		T::Intersection,
		T::Union,
		T::VecDequeIter,
		T::GeneratorIter,
		T::Generator,
		T::GeneratorState,
		T::ControlFlow,
		T::Future,
		T::Stream,
	] {
		assert!(covered(name), "{name:?}");
	}
}
