use crate::{Hash, TypeHash};

#[derive(Clone, Copy)]
pub(crate) enum Target {
	I64,
	F64,
	Char,
}

impl Target {
	pub(crate) const ALL: [Self; 3] = [Self::I64, Self::F64, Self::Char];
	pub(crate) fn name() -> Hash {
		Hash::ident("parse")
	}

	pub(crate) const fn parameters(self) -> Hash {
		Hash::parameters([match self {
			Self::I64 => i64::HASH,
			Self::F64 => f64::HASH,
			Self::Char => char::HASH,
		}])
	}

	/// The name with its type parameter, as a method site has it.
	pub(crate) fn hash(self) -> Hash {
		Self::name().with_function_parameters(self.parameters())
	}

	pub(crate) fn from_hash(hash: Hash) -> Option<Self> {
		Self::ALL.into_iter().find(|target| hash == target.hash())
	}

	/// The target of `String::parse::<T>`.
	pub(crate) fn from_path(hash: Hash) -> Option<Self> {
		Self::ALL.into_iter().find(|target| {
			hash == Hash::associated_function(crate::alloc::String::HASH, target.hash())
		})
	}

	pub(crate) fn from_id(id: u32) -> Option<Self> {
		Self::ALL.into_iter().find(|target| target.id() == id)
	}

	/// A bit above those of the text methods.
	pub(crate) const fn bit(self) -> u16 {
		1 << (12 + self as u16)
	}

	pub(crate) const fn error_hash(self) -> Hash {
		match self {
			Self::I64 => core::num::ParseIntError::HASH,
			Self::F64 => core::num::ParseFloatError::HASH,
			Self::Char => core::char::ParseCharError::HASH,
		}
	}

	pub(crate) const fn id(self) -> u32 {
		match self {
			Self::I64 => 0x8000_007e,
			Self::F64 => 0x8000_007f,
			Self::Char => 0x8000_3212,
		}
	}
}
