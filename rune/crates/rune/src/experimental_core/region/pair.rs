//! Read-only operands for the six-argument region entry. A compiled entry
//! accepts only operands with the storage and scalar kind used by its IR audit.
use super::{footprint, Error, Function, Op, Scalar, Value};
use crate::experimental_core::heap::native::TaggedView;
use crate::packed_array::NumericSlice;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Storage {
	Snapshot,
	Packed,
	Tagged,
	/// Sealed native call only. The primary slice is staged and exclusive.
	StagedF64,
}

impl Storage {
	pub(crate) fn shift(self) -> u32 {
		match self {
			Self::Snapshot | Self::Packed | Self::StagedF64 => 3,
			Self::Tagged => core::mem::size_of::<Value>().trailing_zeros(),
		}
	}
}

#[derive(Clone, Copy)]
pub(crate) enum Operand<'a> {
	Packed(NumericSlice<'a>),
	Tagged(TaggedView<'a>),
}

impl Operand<'_> {
	pub(crate) fn len(self) -> usize {
		match self {
			Self::Packed(v) => v.len(),
			Self::Tagged(v) => v.len(),
		}
	}

	pub(crate) fn bits(self, index: usize) -> Option<i64> {
		match self {
			Self::Packed(NumericSlice::Bool(view)) => view.bit(index),
			Self::Packed(NumericSlice::I64(v)) => v.get(index).copied(),
			Self::Packed(NumericSlice::F64(v)) => v.get(index).map(|n| n.to_bits() as i64),
			Self::Tagged(v) => v.bits(index),
		}
	}

	pub(crate) fn address(self, storage: Storage, kind: Scalar) -> Option<*const u8> {
		if let (Storage::Packed, Scalar::Bool, Self::Packed(NumericSlice::Bool(view))) =
			(storage, kind, self)
		{
			// Length is in bits at the ABI. The sealed slice validated its backing byte count.
			return (self.len() != 0 && self.len() <= isize::MAX as usize).then(|| view.address());
		}
		if self.len() == 0 || self.len() > isize::MAX as usize >> storage.shift() {
			return None;
		}
		match (storage, kind, self) {
			(Storage::Packed, Scalar::I64, Self::Packed(NumericSlice::I64(v))) => {
				Some(v.as_ptr().cast())
			}
			(Storage::Packed, Scalar::F64, Self::Packed(NumericSlice::F64(v))) => {
				Some(v.as_ptr().cast())
			}
			(Storage::Tagged, ty, Self::Tagged(v)) if v.kind() == ty => Some(v.address()),
			_ => None,
		}
	}
}

/// Both owners have already appeared in Get operations. Check the *whole* loop:
/// even an unrelated push could mutate one of the borrowed lists through an alias.
pub(super) fn invalid_use(
	f: &Function,
	body: &[u32],
	owners: [u32; 2],
	bound: Option<super::length::Condition>,
) -> Result<Option<u32>, Error> {
	for &pc in body {
		let op = f.operation(pc as usize)?;
		let ok = match op {
			Op::Get { out, index, value } => {
				owners.contains(&value) && !owners.contains(&out) && !owners.contains(&index)
			}
			Op::Len { out, value } => {
				bound.is_some_and(|b| b.pc == pc)
					&& owners.contains(&value)
					&& !owners.contains(&out)
			}
			Op::Set { .. } | Op::Push { .. } | Op::Call { .. } | Op::IterNext { .. } => false,
			_ => {
				let (args, fixed) = footprint(f, op)?;
				!args
					.iter()
					.copied()
					.chain(fixed.into_iter().flatten())
					.any(|s| owners.contains(&s))
			}
		};
		if !ok {
			return Ok(Some(pc));
		}
	}
	Ok(None)
}
