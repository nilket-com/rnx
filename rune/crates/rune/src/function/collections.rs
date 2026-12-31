//! Constructor, method and collection target identities.
use crate::modules::collections::{HashMap, HashSet, VecDeque};
use crate::{Context, Hash, TypeHash};

macro_rules! operations {
	($($name:ident $arity:literal;)*) => {
		#[derive(Clone, Copy, Debug, PartialEq, Eq)]
		pub(crate) enum Operation { $($name,)* }
		impl Operation {
			const FIRST:u32 = crate::execution::code::FIRST_INTRINSIC_ID + 0x3400;
			pub(crate) const fn id(self)->u32 {Self::FIRST + self as u32}
			pub(crate) fn from_id(id:u32)->Option<Self>{
				const ALL:&[Operation]=&[$(Operation::$name,)*];
				ALL.get(id.checked_sub(Self::FIRST)? as usize).copied()
			}
			pub(crate) const fn arity(self)->u32{ match self { $(Self::$name => $arity,)* } }
		}
	}
}
operations! {
	Map 0; Set 0; Deque 0;
	MapCapacity 1; SetCapacity 1; DequeCapacity 1;
	MapHint 1; SetHint 1; DequeHint 1;
	SetFrom 1; DequeFrom 1; FromVector 1;
	Len 1; Capacity 1; IsEmpty 1; Clear 1;
	MapInsert 3; SetInsert 2; DequeInsert 3;
	Get 2; Contains 2; Remove 2;
	Iter 1; Keys 1; Values 1;
	Difference 2; Intersection 2; Union 2;
	Front 1; Back 1; PushBack 2; PushFront 2; PopBack 1; PopFront 1;
	Reserve 2; RotateLeft 2; RotateRight 2;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Body {
	Call(Operation),
	Build(Operation),
	Extend,
	Clone,
}
pub(crate) fn collect(name: Hash) -> Option<Operation> {
	use Operation::*;
	const COLLECT: Hash = super::library::name(
		crate::hash_in!(crate, ::std::vec::Vec.collect),
		crate::runtime::Vec::HASH,
	);
	const fn target(hash: Hash) -> Hash {
		COLLECT.with_function_parameters(Hash::parameters([hash]))
	}
	const TARGETS: [(Hash, Operation); 3] = [
		(target(HashMap::HASH), MapHint),
		(target(HashSet::HASH), SetHint),
		(target(VecDeque::HASH), DequeHint),
	];
	TARGETS
		.into_iter()
		.find_map(|(hash, op)| (name == hash).then_some(op))
}

use Body::{Build, Call};
use Operation::*;

/// A path and a dot call use the same body. A constructor takes no receiver.
struct Entry {
	owner: Hash,
	name: Hash,
	path: Hash,
	body: Body,
	associated: bool,
}

macro_rules! table {
	($($module:ident::$ty:ident {$($name:ident => $body:expr,)*})*) => {
		const ENTRIES:&[Entry]=&[$($(Entry {
			owner:$ty::HASH,
			name:super::library::name(crate::hash_in!(crate,::std::vec::Vec.$name),crate::runtime::Vec::HASH),
			path:crate::hash_in!(crate,::std::collections::$module::$ty::$name),
			body:$body,
			associated:matches!($body, Build(_)|Call(Map|Set|Deque|MapCapacity|SetCapacity|DequeCapacity)),
		},)*)*];
	};
}

table! {
	hash_map::HashMap {
		clone=>Body::Clone,
		new=>Call(Map),with_capacity=>Call(MapCapacity),from_iter=>Build(Map),
		len=>Call(Len),capacity=>Call(Capacity),is_empty=>Call(IsEmpty),
		insert=>Call(MapInsert),remove=>Call(Remove),clear=>Call(Clear),extend=>Body::Extend,
		get=>Call(Get),contains_key=>Call(Contains),
		iter=>Call(Iter),keys=>Call(Keys),values=>Call(Values),
	}
	hash_set::HashSet {
		clone=>Body::Clone,
		new=>Call(Set),with_capacity=>Call(SetCapacity),from_iter=>Build(SetFrom),
		len=>Call(Len),capacity=>Call(Capacity),is_empty=>Call(IsEmpty),
		insert=>Call(SetInsert),remove=>Call(Remove),clear=>Call(Clear),extend=>Body::Extend,
		contains=>Call(Contains),iter=>Call(Iter),difference=>Call(Difference),
		union=>Call(Union),intersection=>Call(Intersection),
	}
	vec_deque::VecDeque {
		new=>Call(Deque),with_capacity=>Call(DequeCapacity),from_iter=>Build(DequeFrom),
		len=>Call(Len),capacity=>Call(Capacity),reserve=>Call(Reserve),
		insert=>Call(DequeInsert),remove=>Call(Remove),extend=>Body::Extend,iter=>Call(Iter),
		front=>Call(Front),back=>Call(Back),push_front=>Call(PushFront),push_back=>Call(PushBack),
		pop_front=>Call(PopFront),pop_back=>Call(PopBack),
		rotate_left=>Call(RotateLeft),rotate_right=>Call(RotateRight),
	}
}

/// A typed collection terminal named through an iterator type.
pub(crate) fn collect_path(receiver: Hash, path: Hash) -> Option<Hash> {
	let name = super::library::name(path, receiver);
	collect(name).map(|_| name)
}

const VECTOR_PARAMETERS: Hash = Hash::parameters([crate::runtime::Vec::HASH]);
const FROM_VECTOR: Hash = crate::hash_in!(crate, ::std::collections::vec_deque::VecDeque.from)
	.with_function_parameters(VECTOR_PARAMETERS);

#[cold]
pub(super) fn method(context: &Context, receiver: Hash, name: Hash) -> Option<Body> {
	if let Some(op) = collect(name) {
		let key = Hash::associated_function(receiver, name);
		return (super::held::ITERATORS.contains(&receiver)
			&& super::iter_terminal::trait_provided(context, key, super::iter_terminal::ITERATOR))
		.then_some(Build(op));
	}
	if ![HashMap::HASH, HashSet::HASH, VecDeque::HASH].contains(&receiver) {
		return None;
	}
	if receiver == VecDeque::HASH && name == super::library::name(FROM_VECTOR, receiver) {
		// The receiver occupies argument zero, which must be a vector.
		return Some(Call(FromVector));
	}
	ENTRIES
		.iter()
		.find(|e| e.owner == receiver && e.name == name)
		.map(|e| e.body)
}

#[cold]
pub(crate) fn constructor(context: &Context, hash: Hash) -> Option<Body> {
	if !context.default_function(hash) {
		return None;
	}
	if hash == FROM_VECTOR
		|| hash
			== crate::hash_in!(crate, ::std::collections::vec_deque::VecDeque::from)
				.with_function_parameters(VECTOR_PARAMETERS)
	{
		return Some(Call(FromVector));
	}
	let e = ENTRIES
		.iter()
		.find(|e| hash == e.path || hash == Hash::associated_function(e.owner, e.name))?;
	e.associated.then_some(e.body)
}
