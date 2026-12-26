//! Closed collection method provider policy. Registration is constant
//! work; no handler is invoked.
use crate::runtime as rt;
use crate::{Hash, TypeHash};

/// Private module markers: the std module that registers each provider.
pub(crate) mod marker {
	pub(crate) const OBJECT: u8 = 1;
	pub(crate) const VEC: u8 = 2;
	pub(crate) const TUPLE: u8 = 4;
	pub(crate) const STRING: u8 = 8;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Method {
	Get,
	ContainsKey,
	Insert,
	Remove,
	IsEmpty,
	VecGet,
	TupleGet,
	StringGet,
}

/// A receiver family with a certified stock provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
	Object,
	Vec,
	Tuple,
	String,
}

impl Method {
	pub(crate) const ALL: [Self; 8] = [
		Self::Get,
		Self::ContainsKey,
		Self::Insert,
		Self::Remove,
		Self::IsEmpty,
		Self::VecGet,
		Self::TupleGet,
		Self::StringGet,
	];
	const FIRST_ID: u32 = 0x8000_00a0;

	pub(crate) fn from_name(name: &str) -> Option<Self> {
		Some(match name.as_bytes() {
			b"get" => Self::Get,
			b"contains_key" => Self::ContainsKey,
			b"insert" => Self::Insert,
			b"remove" => Self::Remove,
			b"is_empty" => Self::IsEmpty,
			_ => return None,
		})
	}

	/// Selects the independently certified provider for this receiver. Source
	/// spelling still resolves to Get; private provider IDs are never names.
	pub(crate) fn from_provider(name: &str, receiver: Hash) -> Option<Self> {
		let method = Self::from_name(name)?;
		Self::for_receiver(method.hash(), receiver)
	}

	pub(crate) fn for_receiver(name: Hash, receiver: Hash) -> Option<Self> {
		let method = Self::from_hash(name)?;
		if method == Self::Get {
			if receiver == rt::Vec::HASH {
				return Some(Self::VecGet);
			}
			if receiver == rt::OwnedTuple::HASH {
				return Some(Self::TupleGet);
			}
			if receiver == crate::alloc::String::HASH {
				return Some(Self::StringGet);
			}
		}
		Some(method)
	}

	/// `Hash::ident` of the method name, computed at compile time.
	pub(crate) const fn hash(self) -> Hash {
		let associated = match self {
			Self::Get | Self::VecGet | Self::TupleGet | Self::StringGet => {
				crate::hash_in!(crate, ::std::object::Object.get)
			}
			Self::ContainsKey => crate::hash_in!(crate, ::std::object::Object.contains_key),
			Self::Insert => crate::hash_in!(crate, ::std::object::Object.insert),
			Self::Remove => crate::hash_in!(crate, ::std::object::Object.remove),
			Self::IsEmpty => crate::hash_in!(crate, ::std::object::Object.is_empty),
		};
		Hash::new(associated.into_inner() ^ rt::Object::HASH.into_inner() ^ 0x5ea7_7ffb_cdf5_f302)
	}

	pub(crate) fn from_hash(hash: Hash) -> Option<Self> {
		Self::ALL.into_iter().find(|m| m.hash() == hash)
	}

	pub(crate) fn from_id(id: u32) -> Option<Self> {
		Self::ALL
			.get(id.checked_sub(Self::FIRST_ID)? as usize)
			.copied()
	}

	pub(crate) const fn id(self) -> u32 {
		Self::FIRST_ID + self as u32
	}

	pub(crate) const fn bit(self) -> u8 {
		1 << self as u8
	}

	/// Operand count, receiver included.
	pub(crate) const fn arity(self) -> u32 {
		match self {
			Self::IsEmpty => 1,
			Self::Insert => 3,
			Self::Get
			| Self::ContainsKey
			| Self::Remove
			| Self::VecGet
			| Self::TupleGet
			| Self::StringGet => 2,
		}
	}

	/// Whether `family` is a certified provider of this method.
	pub(crate) const fn provided_by(self, family: Family) -> bool {
		match self {
			Self::IsEmpty => true,
			Self::VecGet => matches!(family, Family::Vec),
			Self::TupleGet => matches!(family, Family::Tuple),
			Self::StringGet => matches!(family, Family::String),
			_ => matches!(family, Family::Object),
		}
	}

	/// The provider family of `receiver` for this method, if one is certified.
	pub(crate) fn provider(self, receiver: Hash) -> Option<Family> {
		let family = if receiver == rt::Object::HASH {
			Family::Object
		} else if receiver == rt::Vec::HASH {
			Family::Vec
		} else if receiver == rt::OwnedTuple::HASH {
			Family::Tuple
		} else if receiver == crate::alloc::String::HASH {
			Family::String
		} else {
			return None;
		};
		self.provided_by(family).then_some(family)
	}

	fn required(self) -> u8 {
		[Family::Object, Family::Vec, Family::Tuple, Family::String]
			.into_iter()
			.filter(|family| self.provided_by(*family))
			.fold(0, |bits, family| bits | family_bit(family))
	}
}

const fn family_bit(family: Family) -> u8 {
	match family {
		Family::Object => marker::OBJECT,
		Family::Vec => marker::VEC,
		Family::Tuple => marker::TUPLE,
		Family::String => marker::STRING,
	}
}

/// Certification state. A method is ready only after every certified provider
/// was installed by its std module as a plain instance function and no other
/// registration touched a provider receiver under the same name.
#[derive(Default)]
pub(crate) struct State {
	pending: u8,
	certified: [u8; 8],
	closed: u8,
}

impl State {
	pub(crate) fn begin_module(&mut self, marker: u8) -> u8 {
		core::mem::replace(&mut self.pending, marker)
	}

	pub(crate) fn finish_module(&mut self, marker: u8) {
		self.pending = marker;
	}

	/// Returns the provider bit to certify once the handler is installed.
	pub(crate) fn begin(
		&mut self,
		m: Method,
		receiver: Hash,
		plain: bool,
		trait_hash: Option<Hash>,
	) -> Option<u8> {
		let family = m.provider(receiver)?;
		let bit = family_bit(family);
		if plain && trait_hash.is_none() && self.pending & bit != 0 {
			Some(bit)
		} else {
			self.closed |= m.bit();
			None
		}
	}

	/// A second registration at `hash`, which can be the key of `insert` or
	/// `remove` of an object. Other types share these names.
	pub(crate) fn collision(&mut self, hash: Hash) {
		for m in [Method::Insert, Method::Remove] {
			if Hash::associated_function(rt::Object::HASH, m.hash()) == hash {
				self.closed |= m.bit();
			}
		}
	}

	pub(crate) fn installed(&mut self, m: Method, bit: u8) {
		self.certified[m as usize] |= bit;
	}

	pub(crate) fn ready(&self, m: Method) -> bool {
		self.pending == 0
			&& self.closed & m.bit() == 0
			&& self.certified[m as usize] == m.required()
	}
}

/// The methods of `Vec` and `Object` that write their receiver and share their
/// names with other types, except the two in [`Method`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Mutation {
	VecInsert,
	VecRemove,
	VecPop,
	VecClear,
	ObjectClear,
}

impl Mutation {
	pub(crate) const ALL: [Self; 5] = [
		Self::VecInsert,
		Self::VecRemove,
		Self::VecPop,
		Self::VecClear,
		Self::ObjectClear,
	];
	const FIRST_ID: u32 = 0x8000_0099;

	pub(crate) const fn id(self) -> u32 {
		Self::FIRST_ID + self as u32
	}

	pub(crate) fn from_id(id: u32) -> Option<Self> {
		Self::ALL
			.get(id.checked_sub(Self::FIRST_ID)? as usize)
			.copied()
	}

	/// Operand count, receiver included.
	pub(crate) const fn arity(self) -> u32 {
		match self {
			Self::VecInsert => 3,
			Self::VecRemove => 2,
			Self::VecPop | Self::VecClear | Self::ObjectClear => 1,
		}
	}

	/// The key of the method.
	pub(crate) const fn key(self) -> Hash {
		PAIRS[self as usize].method
	}

	pub(crate) fn associated(key: Hash) -> Option<Self> {
		Self::ALL.into_iter().find(|m| m.key() == key)
	}
}

/// A method whose registration is watched here.
pub(crate) struct Pair {
	pub(crate) method: Hash,
	/// The key of its qualified name.
	pub(crate) item: Hash,
	/// The marker of the module that registers it.
	module: u8,
}

/// The key of `Vec.extend`, which runs as ordinary code.
pub(crate) const VEC_EXTEND: Hash = crate::hash_in!(crate, ::std::vec::Vec.extend);

/// The key of `Vec.capacity`.
pub(crate) const VEC_CAPACITY: Hash = crate::hash_in!(crate, ::std::vec::Vec.capacity);

/// The mutations in their order, then the other methods whose names several
/// types share. `string_builder` runs those of `String`.
pub(crate) const PAIRS: [Pair; 10] = [
	Pair {
		method: crate::hash_in!(crate, ::std::vec::Vec.insert),
		item: crate::hash_in!(crate, ::std::vec::Vec::insert),
		module: marker::VEC,
	},
	Pair {
		method: crate::hash_in!(crate, ::std::vec::Vec.remove),
		item: crate::hash_in!(crate, ::std::vec::Vec::remove),
		module: marker::VEC,
	},
	Pair {
		method: crate::hash_in!(crate, ::std::vec::Vec.pop),
		item: crate::hash_in!(crate, ::std::vec::Vec::pop),
		module: marker::VEC,
	},
	Pair {
		method: crate::hash_in!(crate, ::std::vec::Vec.clear),
		item: crate::hash_in!(crate, ::std::vec::Vec::clear),
		module: marker::VEC,
	},
	Pair {
		method: crate::hash_in!(crate, ::std::object::Object.clear),
		item: crate::hash_in!(crate, ::std::object::Object::clear),
		module: marker::OBJECT,
	},
	Pair {
		method: crate::hash_in!(crate, ::std::string::String.clear),
		item: crate::hash_in!(crate, ::std::string::String::clear),
		module: marker::STRING,
	},
	Pair {
		method: crate::hash_in!(crate, ::std::string::String.reserve),
		item: crate::hash_in!(crate, ::std::string::String::reserve),
		module: marker::STRING,
	},
	Pair {
		method: VEC_EXTEND,
		item: crate::hash_in!(crate, ::std::vec::Vec::extend),
		module: marker::VEC,
	},
	Pair {
		method: VEC_CAPACITY,
		item: crate::hash_in!(crate, ::std::vec::Vec::capacity),
		module: marker::VEC,
	},
	Pair {
		method: crate::hash_in!(crate, ::std::string::String.capacity),
		item: crate::hash_in!(crate, ::std::string::String::capacity),
		module: marker::STRING,
	},
];

/// Whether `name` is one of the names that several types share. A call of one
/// with an unproven receiver finds its target when it runs.
pub(crate) fn shared(name: Hash) -> bool {
	[
		"pop", "clear", "insert", "remove", "reserve", "extend", "capacity",
	]
	.into_iter()
	.any(|shared| Hash::ident(shared) == name)
}

/// A method is certified after its std module installed it once, under both
/// keys, and nothing else registered either key.
#[derive(Default)]
pub(crate) struct Mutations {
	seen: u16,
	closed: u16,
	installed: u16,
}

impl Mutations {
	fn position(method: Hash) -> Option<usize> {
		PAIRS.iter().position(|pair| pair.method == method)
	}

	/// Whether the pairs watched here are methods of `container`.
	pub(crate) fn watches(container: Hash) -> bool {
		const VEC: Hash = rt::Vec::HASH;
		const OBJECT: Hash = rt::Object::HASH;
		const STRING: Hash = crate::alloc::String::HASH;
		matches!(container, VEC | OBJECT | STRING)
	}

	/// A registration of `hash` that is no plain method of its type.
	pub(crate) fn collision(&mut self, hash: Hash) {
		for (at, pair) in PAIRS.iter().enumerate() {
			if hash == pair.method || hash == pair.item {
				self.closed |= 1 << at;
			}
		}
	}

	/// Observes an associated registration before it is installed. `base` has
	/// no parameters; `plain` is an instance function without any.
	pub(crate) fn observe(&mut self, base: Hash, hash: Hash, plain: bool) {
		if hash != base {
			self.collision(hash);
		}
		if let Some(at) = Self::position(base) {
			if self.seen & (1 << at) != 0 || !plain {
				self.closed |= 1 << at;
			}
			self.seen |= 1 << at;
		}
	}

	/// The bit to publish when the whole module is installed.
	pub(crate) fn install(&mut self, base: Hash, module: u8) -> u16 {
		let Some(at) = Self::position(base) else {
			return 0;
		};
		if PAIRS[at].module == module {
			return 1 << at;
		}
		self.closed |= 1 << at;
		0
	}

	pub(crate) fn publish(&mut self, bits: u16) {
		self.installed |= bits;
	}

	/// Whether the method at `key` is certified.
	pub(crate) fn ready(&self, key: Hash) -> bool {
		Self::position(key)
			.is_some_and(|at| self.installed & self.seen & !self.closed & (1 << at) != 0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn hashes_and_ids() {
		for (m, name) in [
			(Method::Get, "get"),
			(Method::ContainsKey, "contains_key"),
			(Method::Insert, "insert"),
			(Method::Remove, "remove"),
			(Method::IsEmpty, "is_empty"),
		] {
			assert_eq!(m.hash(), Hash::ident(name));
			assert_eq!(Method::from_name(name), Some(m));
			assert_eq!(Method::from_hash(Hash::ident(name)), Some(m));
			assert_eq!(Method::from_id(m.id()), Some(m));
		}
		assert_eq!(Method::from_id(Method::StringGet.id() + 1), None);
		assert_eq!(Method::from_id(Method::Get.id() - 1), None);
		assert_eq!(Method::from_name("len"), None);
	}

	#[test]
	fn collection_provider_certificates_are_independent() {
		let mut state = State::default();
		for (marker, hash, method) in [
			(marker::OBJECT, rt::Object::HASH, Method::Get),
			(marker::VEC, rt::Vec::HASH, Method::VecGet),
			(marker::TUPLE, rt::OwnedTuple::HASH, Method::TupleGet),
			(
				marker::STRING,
				crate::alloc::String::HASH,
				Method::StringGet,
			),
		] {
			assert_eq!(Method::from_provider("get", hash), Some(method));
			assert_eq!(method.hash(), Method::Get.hash());
			assert_eq!(Method::from_id(method.id()), Some(method));
			assert!(!state.ready(method));
			state.begin_module(marker);
			let bit = state.begin(method, hash, true, None).unwrap();
			state.installed(method, bit);
			state.finish_module(0);
			assert!(state.ready(method));
		}
		assert!(state
			.begin(Method::VecGet, rt::Vec::HASH, true, None)
			.is_none());
		assert!(!state.ready(Method::VecGet));
		assert!(state.ready(Method::Get));
		assert!(state.ready(Method::TupleGet));
		assert!(state.ready(Method::StringGet));
	}

	#[test]
	fn providers() {
		assert_eq!(Method::Get.provider(rt::Object::HASH), Some(Family::Object));
		assert_eq!(Method::Get.provider(rt::Vec::HASH), None);
		assert_eq!(Method::ContainsKey.provider(rt::OwnedTuple::HASH), None);
		assert_eq!(
			Method::IsEmpty.provider(crate::alloc::String::HASH),
			Some(Family::String)
		);
		assert_eq!(
			Method::IsEmpty.provider(rt::OwnedTuple::HASH),
			Some(Family::Tuple)
		);
		assert_eq!(Method::IsEmpty.provider(rt::Range::HASH), None);
	}

	#[test]
	fn foreign_or_partial_install_is_not_certified() {
		let mut s = State::default();
		s.begin_module(marker::OBJECT);
		for m in Method::ALL
			.into_iter()
			.filter(|m| m.provider(rt::Object::HASH).is_some())
		{
			let bit = s.begin(m, rt::Object::HASH, true, None).unwrap();
			s.installed(m, bit);
		}
		s.finish_module(0);
		assert!(s.ready(Method::Get));
		// Vec, Tuple and String have not installed `is_empty` yet.
		assert!(!s.ready(Method::IsEmpty));
		for (marker, receiver) in [
			(marker::VEC, rt::Vec::HASH),
			(marker::TUPLE, rt::OwnedTuple::HASH),
			(marker::STRING, crate::alloc::String::HASH),
		] {
			s.begin_module(marker);
			// Object get remains a separate certificate from collection get.
			assert!(s.begin(Method::Get, receiver, true, None).is_none());
			let bit = s.begin(Method::IsEmpty, receiver, true, None).unwrap();
			s.installed(Method::IsEmpty, bit);
			s.finish_module(0);
		}
		assert!(s.ready(Method::IsEmpty));
		assert!(s.ready(Method::Get));
		// A registration outside the std module closes the name.
		assert!(s
			.begin(Method::Insert, rt::Object::HASH, true, None)
			.is_none());
		assert!(!s.ready(Method::Insert));
		assert!(s.ready(Method::Remove));
		// A trait or parameterized registration closes it too.
		s.begin_module(marker::VEC);
		assert!(s
			.begin(Method::IsEmpty, rt::Vec::HASH, true, Some(Hash::new(1)))
			.is_none());
		s.finish_module(0);
		assert!(!s.ready(Method::IsEmpty));
		assert!(s
			.begin(Method::Remove, rt::Object::HASH, false, None)
			.is_none());
		assert!(!s.ready(Method::Remove));
	}
}
