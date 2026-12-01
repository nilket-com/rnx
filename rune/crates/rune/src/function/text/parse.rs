use crate::{Hash, TypeHash};

#[derive(Clone, Copy)]
pub(crate) enum Target {
	I64,
	F64,
}

impl Target {
	pub(crate) const ALL: [Self; 2] = [Self::I64, Self::F64];
	pub(crate) fn name() -> Hash {
		Hash::ident("parse")
	}

	pub(crate) const fn parameters(self) -> Hash {
		Hash::parameters([match self {
			Self::I64 => i64::HASH,
			Self::F64 => f64::HASH,
		}])
	}

	pub(crate) fn from_hash(hash: Hash) -> Option<Self> {
		Self::ALL
			.into_iter()
			.find(|target| hash == Self::name().with_function_parameters(target.parameters()))
	}

	pub(crate) const fn error_hash(self) -> Hash {
		match self {
			Self::I64 => core::num::ParseIntError::HASH,
			Self::F64 => core::num::ParseFloatError::HASH,
		}
	}

	pub(crate) const fn id(self) -> u32 {
		0x8000_007e + self as u32
	}
}
