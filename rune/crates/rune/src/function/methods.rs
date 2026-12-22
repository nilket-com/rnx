//! Compile-time closure of unsupported method names. Never invokes a handler.
use crate::runtime as rt;
use crate::{hash, Hash, TypeHash};

const ASSOCIATED: u64 = 0x5ea7_7ffb_cdf5_f302;

macro_rules! receivers {
	($($name:ident: $ty:ty),* $(,)?) => {
		$(const $name: u64 = <$ty>::HASH.into_inner();)*
		pub(crate) const RECEIVERS: &[Hash] = &[$(<$ty>::HASH,)*];
		fn represented(receiver: Hash) -> bool {
			matches!(receiver.into_inner(), $($name)|*)
		}
	};
}
receivers! {
	TUPLE: rt::OwnedTuple, BOOL: bool, I64: i64, U64: u64, F64: f64, CHAR: char,
	ORDERING: core::cmp::Ordering, STRING: crate::alloc::String, VEC: rt::Vec,
	OBJECT: rt::Object, OPTION: Option<rt::Value>, RESULT: Result<rt::Value, rt::Value>,
	FUNCTION: rt::Function, TYPE: rt::Type, RANGE: rt::Range, FROM: rt::RangeFrom,
	FULL: rt::RangeFull, INCLUSIVE: rt::RangeInclusive, TO_INCLUSIVE: rt::RangeToInclusive,
	TO: rt::RangeTo, VEC_ITER: rt::slice::Iter, OBJECT_ITER: rt::object::RuneIter,
	OPTION_ITER: crate::modules::option::Iter,
	SIGNED_ITER: rt::range::RangeIter<i64>, UNSIGNED_ITER: rt::range::RangeIter<u64>,
	CHAR_ITER: rt::range::RangeIter<char>,
	SIGNED_INCLUSIVE_ITER: rt::range_inclusive::RangeInclusiveIter<i64>,
	UNSIGNED_INCLUSIVE_ITER: rt::range_inclusive::RangeInclusiveIter<u64>,
	CHAR_INCLUSIVE_ITER: rt::range_inclusive::RangeInclusiveIter<char>,
	SIGNED_FROM_ITER: rt::range_from::RangeFromIter<i64>,
	UNSIGNED_FROM_ITER: rt::range_from::RangeFromIter<u64>,
	CHAR_FROM_ITER: rt::range_from::RangeFromIter<char>,
 CHARS: crate::modules::string::Chars, SKIP:crate::modules::iter::Skip, TAKE:crate::modules::iter::Take,
 SPLIT_STRING: crate::modules::string::Split<crate::alloc::String>,
 SPLIT_CHAR: crate::modules::string::Split<char>,
 BYTES: rt::Bytes,
}

#[derive(Default)]
pub(crate) struct State {
	names: hash::Map<()>,
	all: bool,
}
impl State {
	pub(crate) fn close(&mut self, name: Hash) {
		if !self.all && self.names.try_insert(name, ()).is_err() {
			self.all = true;
		}
	}
	pub(crate) fn close_all(&mut self) {
		self.all = true;
	}
	pub(crate) fn closed(&self, name: Hash) -> bool {
		self.all || self.names.contains_key(&name)
	}
	/// `base` is the associated hash already computed by stock, before parameters.
	pub(crate) fn associated(&mut self, receiver: Hash, base: Hash) {
		if represented(receiver) {
			self.close(Hash::new(
				base.into_inner() ^ receiver.into_inner() ^ ASSOCIATED,
			));
		}
	}
}

/// Script instance functions by `Hash::associated_function(type, name)`, recorded
/// while indexing. A failed insert makes every lookup miss, so no target is guessed.
#[derive(Default)]
pub(crate) struct Instances {
	pub(crate) result_callback_site: bool,
	pub(crate) byte_string: bool,
	items: hash::Map<(Hash, usize)>,
	incomplete: bool,
}
impl Instances {
	/// The complete source index has at least one possible script target.
	pub(crate) fn has_functions(&self) -> bool {
		!self.incomplete && !self.items.is_empty()
	}

	pub(crate) fn insert(&mut self, associated: Hash, item: Hash, parameters: usize) {
		if !self.incomplete
			&& self
				.items
				.try_insert(associated, (item, parameters))
				.is_err()
		{
			self.incomplete = true;
		}
	}
	/// Records that some script instance function may be missing from the map.
	pub(crate) fn mark_incomplete(&mut self) {
		self.incomplete = true;
	}
	/// Whether every script instance function is in the map, so a miss proves
	/// that no script function sits at a key.
	pub(crate) fn complete(&self) -> bool {
		!self.incomplete
	}
	/// The item hash of the script instance function at `associated`.
	pub(crate) fn get(&self, associated: Hash) -> Option<Hash> {
		if self.incomplete {
			return None;
		}
		self.items.get(&associated).map(|&(item, _)| item)
	}

	pub(crate) fn parameters(&self, associated: Hash) -> Option<usize> {
		if self.incomplete {
			return None;
		}
		self.items
			.get(&associated)
			.map(|&(_, parameters)| parameters)
	}
}

/// Only the first nine providers use new intrinsic IDs. IsEmpty shares
/// the existing Object instruction. Other keys are certified for the
/// admission rules that will eventually let byte values reach these sites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum ByteMethod {
	First,
	Last,
	AsVec,
	IntoVec,
	FromVec,
	ExtendStr,
	Reserve,
	ReserveExact,
	ShrinkToFit,
	IsEmpty,
	Len,
	Push,
	Insert,
	Remove,
	Pop,
	Construct,
	WithCapacity,
	Extend,
	Capacity,
	Clear,
	IndexGet,
	IndexSet,
	Clone,
}

impl ByteMethod {
	const FIRST_ID: u32 = 0x8000_3000;
	const CALLS: [Self; 9] = [
		Self::First,
		Self::Last,
		Self::AsVec,
		Self::IntoVec,
		Self::FromVec,
		Self::ExtendStr,
		Self::Reserve,
		Self::ReserveExact,
		Self::ShrinkToFit,
	];

	pub(crate) fn from_id(id: u32) -> Option<Self> {
		Self::CALLS
			.get(id.checked_sub(Self::FIRST_ID)? as usize)
			.copied()
	}

	pub(crate) fn adapter(self) -> Option<u32> {
		if self == Self::IsEmpty {
			return Some(super::object::Method::IsEmpty.id());
		}
		((self as usize) < Self::CALLS.len()).then_some(Self::FIRST_ID + self as u32)
	}

	pub(crate) fn arity(self) -> u32 {
		match self {
			Self::ExtendStr | Self::Reserve | Self::ReserveExact => 2,
			_ => 1,
		}
	}

	pub(crate) fn protocol(self) -> bool {
		matches!(self, Self::IndexGet | Self::IndexSet | Self::Clone)
	}

	pub(crate) fn bit(self) -> u32 {
		1 << self as u32
	}

	#[inline(never)]
	pub(crate) fn provider(key: Hash) -> Option<Self> {
		macro_rules! names {
			($($key:ident => $variant:ident($name:ident)),* $(,)?) => {{
				$(const $key: u64 = crate::hash_in!(crate, ::std::bytes::Bytes.$name).into_inner();)*
				match key.into_inner() {
					$($key => Some(Self::$variant),)*
					GET => Some(Self::IndexGet),
					SET => Some(Self::IndexSet),
					CLONE => Some(Self::Clone),
					_ => None,
				}
			}};
		}
		const BASE: u64 = BYTES ^ ASSOCIATED;
		const GET: u64 = BASE ^ rt::Protocol::INDEX_GET.hash.into_inner();
		const SET: u64 = BASE ^ rt::Protocol::INDEX_SET.hash.into_inner();
		const CLONE: u64 = BASE ^ rt::Protocol::CLONE.hash.into_inner();
		names! {
			FIRST => First(first),
			LAST => Last(last),
			AS_VEC => AsVec(as_vec),
			INTO_VEC => IntoVec(into_vec),
			FROM_VEC => FromVec(from_vec),
			EXTEND_STR => ExtendStr(extend_str),
			RESERVE => Reserve(reserve),
			RESERVE_EXACT => ReserveExact(reserve_exact),
			SHRINK_TO_FIT => ShrinkToFit(shrink_to_fit),
			IS_EMPTY => IsEmpty(is_empty),
			LEN => Len(len),
			PUSH => Push(push),
			INSERT => Insert(insert),
			REMOVE => Remove(remove),
			POP => Pop(pop),
			NEW => Construct(new),
			WITH_CAPACITY => WithCapacity(with_capacity),
			EXTEND => Extend(extend),
			CAPACITY => Capacity(capacity),
			CLEAR => Clear(clear),
		}
	}
}

/// A failed installation can leave functions behind. Only publish bits
/// after the whole module succeeds, and never reopen a conflicting key.
#[derive(Default)]
pub(crate) struct ByteProviders {
	pub(crate) installed: u32,
	seen: u32,
	closed: u32,
}

impl ByteProviders {
	// The named forward and its source protocol can each be replaced alone.
	pub(crate) const ORDER: u32 = 1 << 26;
	pub(crate) const FORWARD: u32 = 1 << 28;
	pub(crate) const NAMED: Hash = crate::hash_in!(crate, ::std::bytes::Bytes.cmp);

	#[inline(never)]
	pub(crate) fn operation(key: Hash) -> u32 {
		const BASE: u64 = BYTES ^ ASSOCIATED;
		const PARTIAL_EQ: u64 = BASE ^ rt::Protocol::PARTIAL_EQ.hash.into_inner();
		const EQ: u64 = BASE ^ rt::Protocol::EQ.hash.into_inner();
		const PARTIAL_CMP: u64 = BASE ^ rt::Protocol::PARTIAL_CMP.hash.into_inner();
		const CMP: u64 = BASE ^ rt::Protocol::CMP.hash.into_inner();
		const DEBUG: u64 = BASE ^ rt::Protocol::DEBUG_FMT.hash.into_inner();
		const NAMED: u64 = ByteProviders::NAMED.into_inner();
		match key.into_inner() {
			PARTIAL_EQ => 1 << 23,
			EQ => 1 << 24,
			PARTIAL_CMP => 1 << 25,
			CMP => Self::ORDER,
			DEBUG => 1 << 27,
			NAMED => Self::FORWARD,
			_ => 0,
		}
	}

	pub(crate) fn touch(&mut self, key: Hash) {
		let bit = ByteMethod::provider(key).map_or_else(|| Self::operation(key), ByteMethod::bit);
		self.closed |= self.seen & bit;
		self.seen |= bit;
	}

	pub(crate) fn close(&mut self, base: Hash) {
		self.closed |=
			ByteMethod::provider(base).map_or_else(|| Self::operation(base), ByteMethod::bit);
	}

	pub(crate) fn open(&self, bit: u32) -> bool {
		self.closed & bit == 0
	}

	pub(crate) fn certified(&self, method: ByteMethod) -> bool {
		self.installed & !self.closed & method.bit() != 0
	}

	pub(crate) fn untouched(&self, key: Hash) -> bool {
		ByteMethod::provider(key).is_none_or(|method| (self.seen | self.closed) & method.bit() == 0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn identity_and_fail_closed() {
		assert_eq!(RECEIVERS.len(), 38);
		for receiver in RECEIVERS {
			assert!(represented(*receiver));
			for name in ["unrecognized", "parse", "next_back"] {
				let hash = Hash::ident(name);
				let mut state = State::default();
				state.associated(*receiver, Hash::associated_function(*receiver, hash));
				assert!(state.closed(hash));
				assert!(!state.closed(Hash::ident("another")));
				state.close_all();
				assert!(state.closed(Hash::ident("another")));
			}
		}
	}
}
