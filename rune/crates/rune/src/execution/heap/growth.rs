//! The room of a vector: one policy for `push`, interpreted and native, for every
//! other growth, and for literals. `Vec::capacity` shows it to scripts.
use super::{err, ErrorKind, Result, Value};
use core::mem::size_of;

#[derive(Clone, Copy, Debug)]
pub(super) struct Growth {
	pub(super) capacity: usize,
	pub(super) bytes: usize,
}

impl Growth {
	/// The room that the first growth of an empty vector gives.
	const FIRST: usize = 4;

	/// The growth for one more element.
	#[inline(always)]
	pub(super) fn next(capacity: usize) -> Result<Self> {
		let capacity = capacity
			.checked_mul(2)
			.ok_or_else(|| err(ErrorKind::Overflow))?
			.max(Self::FIRST);
		let bytes = Self::bytes(capacity)?;
		Ok(Self { capacity, bytes })
	}

	/// The growth to at least `needed` elements in one step.
	pub(super) fn to(capacity: usize, needed: usize) -> Result<Self> {
		let capacity = capacity.saturating_mul(2).max(Self::FIRST).max(needed);
		let bytes = Self::bytes(capacity)?;
		Ok(Self { capacity, bytes })
	}

	/// The room that pushing `len` elements one by one gives an empty vector.
	pub(super) fn pushed(len: usize) -> Result<Self> {
		let capacity = if len == 0 {
			0
		} else {
			len.checked_next_power_of_two()
				.ok_or_else(|| err(ErrorKind::Overflow))?
				.max(Self::FIRST)
		};
		let bytes = Self::bytes(capacity)?;
		Ok(Self { capacity, bytes })
	}

	#[inline(always)]
	pub(super) fn bytes(capacity: usize) -> Result<usize> {
		capacity
			.checked_mul(size_of::<Value>())
			.ok_or_else(|| err(ErrorKind::Overflow))
	}

	/// Additional live allocation at the replacement's allocation point. The old
	/// payload has not been dropped yet. The allocator applies this same peak by
	/// charging the new allocation before releasing the old one.
	#[cfg(feature = "native-code")]
	pub(super) fn peak(self, old_capacity: usize, original: usize) -> Option<usize> {
		Self::bytes(old_capacity)
			.ok()?
			.checked_add(self.bytes)?
			.checked_sub(Self::bytes(original).ok()?)
	}
}
