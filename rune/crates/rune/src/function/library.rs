//! Bodies of the library's methods for a receiver that is known at run time
//! only: one intrinsic family, and the names that ordinary instructions serve.
use crate::runtime as rt;
use crate::{Context, Hash, TypeHash};

/// The hash of a method's name, from its hash at a type that has it.
pub(super) const fn name(associated: Hash, receiver: Hash) -> Hash {
	Hash::new(associated.into_inner() ^ receiver.into_inner() ^ 0x5ea7_7ffb_cdf5_f302)
}

const OPTION: Hash = <Option<rt::Value> as TypeHash>::HASH;

macro_rules! names {
	($($constant:ident $(::$part:ident)+.$method:ident, $receiver:expr;)*) => {
		$(const $constant: Hash = name(crate::hash_in!(crate, $(::$part)+.$method), $receiver);)*
	};
}

macro_rules! operations {
	($($variant:ident $name:ident $arity:literal;)*) => {
		/// The intrinsics of this family. The last one checks what a function
		/// returned; the others are methods.
		#[derive(Clone, Copy, Debug, PartialEq, Eq)]
		pub(crate) enum Operation {
			$($variant,)*
			CheckOption,
			/// The library's functions, whose names no receiver leads to.
			PairPartialEq,
			PairEq,
			PairPartialCmp,
			PairCmp,
			PairMin,
			PairMax,
			Writable,
			HashValue,
		}

		impl Operation {
			pub(crate) const ALL: [Self; [$(stringify!($name)),*].len() + 9] = [
				$(Self::$variant,)*
				Self::CheckOption,
				Self::PairPartialEq,
				Self::PairEq,
				Self::PairPartialCmp,
				Self::PairCmp,
				Self::PairMin,
				Self::PairMax,
				Self::Writable,
				Self::HashValue,
			];

			pub(super) fn method(hash: Hash) -> Option<Self> {
				$(
					const $variant: Hash =
						name(crate::hash_in!(crate, ::std::option::Option.$name), OPTION);
				)*
				match hash {
					$(hash if hash == $variant => Some(Self::$variant),)*
					_ => None,
				}
			}

			pub(crate) const fn arity(self) -> u32 {
				match self {
					$(Self::$variant => $arity,)*
					Self::CheckOption | Self::Writable | Self::HashValue => 1,
					Self::PairPartialEq
					| Self::PairEq
					| Self::PairPartialCmp
					| Self::PairCmp
					| Self::PairMin
					| Self::PairMax => 2,
				}
			}
		}
	};
}

#[allow(non_upper_case_globals)]
mod table {
	use super::*;
	operations! {
		Eq eq 2;
		Ne ne 2;
		Lt lt 2;
		Le le 2;
		Gt gt 2;
		Ge ge 2;
		PartialCmp partial_cmp 2;
		Min min 2;
		Max max 2;
		Ok ok 1;
		OkOr ok_or 2;
		Transpose transpose 1;
		Keys keys 1;
		Values values 1;
	}
}
pub(crate) use table::Operation;

impl Operation {
	const FIRST: u32 = crate::execution::code::FIRST_INTRINSIC_ID + 0x3300;

	pub(crate) const fn id(self) -> u32 {
		Self::FIRST + self as u32
	}

	/// The operation of a function of the library, by its path.
	pub(crate) fn function(hash: Hash) -> Option<Self> {
		Some(match hash {
			crate::hash_in!(crate, ::std::ops::hash) => Self::HashValue,
			crate::hash_in!(crate, ::std::ops::partial_eq) => Self::PairPartialEq,
			crate::hash_in!(crate, ::std::ops::eq) => Self::PairEq,
			crate::hash_in!(crate, ::std::ops::partial_cmp) => Self::PairPartialCmp,
			crate::hash_in!(crate, ::std::ops::cmp) => Self::PairCmp,
			crate::hash_in!(crate, ::std::cmp::min) => Self::PairMin,
			crate::hash_in!(crate, ::std::cmp::max) => Self::PairMax,
			crate::hash_in!(crate, ::std::is_writable) => Self::Writable,
			_ => return None,
		})
	}

	pub(crate) fn from_id(id: u32) -> Option<Self> {
		Self::ALL
			.get(id.checked_sub(Self::FIRST)? as usize)
			.copied()
	}
}

/// How the engine runs a method of the library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Body {
	Packed(super::packed::Body),
	Collection(super::collections::Body),
	Operation(Operation),
	Cmp,
	Len,
	Push,
	Clone,
	Iter,
	Next,
	Chars,
	UnwrapOr,
	SortBy,
	/// Functions of a type that has no receiver, called through a value of it.
	EmptyVector,
	WithCapacity,
	From,
	Number(super::numeric::Pair),
	/// Methods that call a function, for an `Option` or a `Result`.
	AndThen,
	OkOrElse,
	UnwrapOrElse,
}

/// The body of `name` for `receiver`, when the context has the library's own.
#[cold]
pub(crate) fn body(context: &Context, receiver: Hash, name: Hash) -> Option<Body> {
	use super::numeric::Pair;
	names! {
		CMP ::std::option::Option.cmp, OPTION;
		LEN ::std::vec::Vec.len, rt::Vec::HASH;
		PUSH ::std::vec::Vec.push, rt::Vec::HASH;
		CLONE ::std::vec::Vec.clone, rt::Vec::HASH;
		SORT_BY ::std::vec::Vec.sort_by, rt::Vec::HASH;
		ITER ::std::vec::Vec.iter, rt::Vec::HASH;
		NEXT ::std::vec::Vec.next, rt::Vec::HASH;
		EMPTY ::std::vec::Vec.new, rt::Vec::HASH;
		WITH_CAPACITY ::std::vec::Vec.with_capacity, rt::Vec::HASH;
		FROM ::std::vec::Vec.from, rt::Vec::HASH;
		FROM_STR ::std::vec::Vec.from_str, rt::Vec::HASH;
		CHARS ::std::vec::Vec.chars, rt::Vec::HASH;
		UNWRAP_OR ::std::option::Option.unwrap_or, OPTION;
		AND_THEN ::std::option::Option.and_then, OPTION;
		OK_OR_ELSE ::std::option::Option.ok_or_else, OPTION;
		UNWRAP_OR_ELSE ::std::option::Option.unwrap_or_else, OPTION;
		ABS ::std::option::Option.abs, OPTION;
		ROUND ::std::option::Option.round, OPTION;
		POWF ::std::option::Option.powf, OPTION;
	}
	if !context.default_function(Hash::associated_function(receiver, name)) {
		return None;
	}
	if let Some(body) = super::packed::method(context, receiver, name) {
		return Some(Body::Packed(body));
	}
	if let Some(body) = super::collections::method(context, receiver, name) {
		return Some(Body::Collection(body));
	}
	let operation = Operation::method(name);
	// A module can give a basic type an order of its own.
	if (name == CMP || matches!(operation, Some(Operation::Min | Operation::Max)))
		&& !context.numeric_method(super::numeric::Method::Cmp)
	{
		return None;
	}
	// A collection has methods of these names as well.
	if matches!(operation, Some(Operation::Keys | Operation::Values))
		&& receiver != rt::Object::HASH
	{
		return None;
	}
	if let Some(operation) = operation {
		return Some(Body::Operation(operation));
	}
	Some(match name {
		CMP => Body::Cmp,
		LEN => Body::Len,
		PUSH => Body::Push,
		CLONE => Body::Clone,
		SORT_BY => Body::SortBy,
		EMPTY => Body::EmptyVector,
		WITH_CAPACITY => Body::WithCapacity,
		FROM | FROM_STR if receiver == crate::alloc::String::HASH => Body::From,
		ITER => Body::Iter,
		NEXT => Body::Next,
		CHARS => Body::Chars,
		UNWRAP_OR => Body::UnwrapOr,
		AND_THEN if receiver == OPTION => Body::AndThen,
		OK_OR_ELSE => Body::OkOrElse,
		UNWRAP_OR_ELSE => Body::UnwrapOrElse,
		ABS if receiver == f64::HASH => Body::Number(Pair::F64Abs),
		ABS if receiver == i64::HASH => Body::Number(Pair::I64Abs),
		ROUND => Body::Number(Pair::F64Round),
		POWF => Body::Number(Pair::F64Powf),
		_ => return None,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn operations_share_no_number_with_another_family() {
		use crate::execution::code::later_text_intrinsic;
		for id in Operation::ALL.map(Operation::id) {
			assert!(crate::function::held::Operation::from_id(id).is_none());
			assert!(crate::function::iter_terminal::Intrinsic::from_id(id).is_none());
			assert!(crate::function::number::Method::from_dynamic_id(id).is_none());
			assert!(crate::function::number::Pair::from_id(id).is_none());
			assert!(crate::function::numeric::Call::from_id(id).is_none());
			assert!(later_text_intrinsic(id).is_none());
		}
	}

	#[test]
	fn operations_keep_their_numbers_and_names() {
		for (at, operation) in Operation::ALL.into_iter().enumerate() {
			assert_eq!(operation.id(), Operation::FIRST + at as u32);
			assert_eq!(Operation::from_id(operation.id()), Some(operation));
		}
		assert_eq!(
			Operation::from_id(Operation::FIRST + Operation::ALL.len() as u32),
			None
		);
		assert_eq!(Operation::from_id(Operation::FIRST - 1), None);
		for (name, operation) in [
			("eq", Operation::Eq),
			("partial_cmp", Operation::PartialCmp),
			("max", Operation::Max),
			("transpose", Operation::Transpose),
		] {
			assert_eq!(Operation::method(Hash::ident(name)), Some(operation));
		}
	}
}
