//! Certified library bodies for packed values, access snapshots and numeric conversions.
use crate::modules::{mem::Snapshot, num::array::iterator::ArrayIter};
use crate::packed_array::Array;
use crate::{Context, Hash, TypeHash};

/// Steps used only by the generated functions below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operation {
	Inspect,
	Shared,
	Exclusive,
	Readable,
	Writable,
	OfType,
	Iter,
	Zip,
	Map,
	StartSum,
	StartFilter,
	StartCollect,
	Left,
	Right,
	Output,
	Append,
	More,
	Row,
	Stage,
	Checked,
	Accept,
	Finish,
	I64ToF64,
	U64ToF64,
	F64ToI64,
}

impl Operation {
	const FIRST: u32 = crate::execution::code::FIRST_INTRINSIC_ID + 0x3500;
	pub(crate) const fn id(self) -> u32 {
		Self::FIRST + self as u32
	}
	pub(crate) fn from_id(id: u32) -> Option<Self> {
		use Operation::*;
		[
			Inspect,
			Shared,
			Exclusive,
			Readable,
			Writable,
			OfType,
			Iter,
			Zip,
			Map,
			StartSum,
			StartFilter,
			StartCollect,
			Left,
			Right,
			Output,
			Append,
			More,
			Row,
			Stage,
			Checked,
			Accept,
			Finish,
			I64ToF64,
			U64ToF64,
			F64ToI64,
		]
		.get(id.checked_sub(Self::FIRST)? as usize)
		.copied()
	}
	pub(crate) const fn arity(self) -> u32 {
		use Operation::*;
		match self {
			Zip | Map | StartFilter | Append => 2,
			Accept => 3,
			Inspect | Shared | Exclusive | Readable | Writable | OfType | Iter | StartSum
			| StartCollect | Left | Right | Output | More | Row | Stage | Checked | Finish
			| I64ToF64 | U64ToF64 | F64ToI64 => 1,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Body {
	I64,
	F64,
	Bool,
	Filled,
	Len,
	ToVec,
	Sum,
	Dot,
	Call(Operation),
	Visit(Operation),
}

// Compute both spellings with the registered target type. A match on
// the receiver alone must never authorize a different specialization.
struct Conversion {
	owner: Hash,
	path: Hash,
	associated: Hash,
	op: Operation,
}

const fn conversion(
	owner: Hash,
	path: Hash,
	associated: Hash,
	target: Hash,
	op: Operation,
) -> Conversion {
	let parameters = Hash::parameters([target]);
	Conversion {
		owner,
		path: path.with_function_parameters(parameters),
		associated: associated.with_function_parameters(parameters),
		op,
	}
}

const CONVERSIONS: [Conversion; 3] = [
	conversion(
		i64::HASH,
		crate::hash_in!(crate, ::std::i64::to),
		crate::hash_in!(crate, ::std::i64.to),
		f64::HASH,
		Operation::I64ToF64,
	),
	conversion(
		u64::HASH,
		crate::hash_in!(crate, ::std::u64::to),
		crate::hash_in!(crate, ::std::u64.to),
		f64::HASH,
		Operation::U64ToF64,
	),
	conversion(
		f64::HASH,
		crate::hash_in!(crate, ::std::f64::to),
		crate::hash_in!(crate, ::std::f64.to),
		i64::HASH,
		Operation::F64ToI64,
	),
];

pub(crate) fn free(context: &Context, hash: Hash) -> Option<Body> {
	if !context.default_function(hash) {
		return None;
	}
	Some(match hash {
		crate::hash_in!(crate, ::std::mem::snapshot) => Body::Call(Operation::Inspect),
		crate::hash_in!(crate, ::std::num::Array::from_i64_vec)
		| crate::hash_in!(crate, ::std::num::Array.from_i64_vec) => Body::I64,
		crate::hash_in!(crate, ::std::num::Array::from_f64_vec)
		| crate::hash_in!(crate, ::std::num::Array.from_f64_vec) => Body::F64,
		crate::hash_in!(crate, ::std::num::Array::from_bool_vec)
		| crate::hash_in!(crate, ::std::num::Array.from_bool_vec) => Body::Bool,
		crate::hash_in!(crate, ::std::num::Array::filled)
		| crate::hash_in!(crate, ::std::num::Array.filled) => Body::Filled,
		_ => {
			return CONVERSIONS
				.iter()
				.find(|c| hash == c.path || hash == c.associated)
				.map(|c| Body::Call(c.op))
		}
	})
}

/// The caller has checked the default registration for this exact key.
pub(super) fn method(context: &Context, owner: Hash, name: Hash) -> Option<Body> {
	use Body::*;
	use Operation::*;
	if owner == crate::runtime::Type::HASH
		&& name == Hash::ident("of_val")
		&& context.any_function(super::pipeline::TYPE_OF_ASSOC)
	{
		return Some(Call(OfType));
	}
	let methods: &[(&str, Body)] = if owner == Array::HASH {
		&[
			("from_i64_vec", I64),
			("from_f64_vec", F64),
			("from_bool_vec", Bool),
			("filled", Filled),
			("len", Len),
			("to_vec", ToVec),
			("iter", Call(Iter)),
			("sum", Sum),
			("dot", Dot),
		]
	} else if owner == ArrayIter::HASH {
		&[
			("map", Call(Map)),
			("zip", Call(Zip)),
			("sum", Visit(StartSum)),
			("sum_if", Visit(StartFilter)),
			("collect", Visit(StartCollect)),
		]
	} else if owner == Snapshot::HASH {
		&[
			("shared", Call(Shared)),
			("is_exclusive", Call(Exclusive)),
			("is_readable", Call(Readable)),
			("is_writable", Call(Writable)),
		]
	} else {
		return CONVERSIONS
			.iter()
			.find(|c| owner == c.owner && name == super::library::name(c.associated, owner))
			.map(|c| Call(c.op));
	};
	methods
		.iter()
		.find_map(|&(key, body)| (Hash::ident(key) == name).then_some(body))
}
