//! Shared access to numeric fields of an ordinary Vec. The descriptor cannot
//! be constructed outside this module, and never outlives the store borrow.
use super::{Payload, Scalar, Store, Type, Value};
use core::mem::{align_of, size_of};

#[derive(Clone, Copy)]
pub(crate) struct TaggedView<'a> {
	values: &'a [Value],
	offset: usize,
	kind: Scalar,
}

impl TaggedView<'_> {
	pub(crate) fn kind(self) -> Scalar {
		self.kind
	}
	pub(crate) fn len(self) -> usize {
		self.values.len()
	}
	pub(crate) fn address(self) -> *const u8 {
		self.values.as_ptr().cast::<u8>().wrapping_add(self.offset)
	}
	pub(crate) fn bits(self, index: usize) -> Option<i64> {
		match self.values.get(index)? {
			Value::I64(n) => Some(*n),
			Value::F64(n) => Some(n.to_bits() as i64),
			_ => None,
		}
	}
}

impl Store {
	pub(crate) fn tagged_view(&self, value: Value, kind: Scalar) -> Option<TaggedView<'_>> {
		let Value::Heap(h) = value else { return None };
		let entry = self.entry(h).ok()?;
		if entry.readers != 0 {
			return None;
		}
		let Payload::List {
			tag: Type::Vec,
			values,
		} = entry.payload.as_ref()?
		else {
			return None;
		};
		let stride = size_of::<Value>();
		if !stride.is_power_of_two() || values.len() > isize::MAX as usize / stride {
			return None;
		}
		let field_offset = |v: &Value| {
			let address = match (kind, v) {
				(Scalar::I64, Value::I64(n)) => core::ptr::from_ref(n).addr(),
				(Scalar::F64, Value::F64(n)) => core::ptr::from_ref(n).addr(),
				_ => return None,
			};
			let offset = address.checked_sub(core::ptr::from_ref(v).addr())?;
			(address.is_multiple_of(align_of::<u64>()) && offset.checked_add(8)? <= stride)
				.then_some(offset)
		};
		let (first, rest) = values.split_first()?;
		let offset = field_offset(first)?;
		if !rest.iter().all(|v| field_offset(v) == Some(offset)) {
			return None;
		}
		Some(TaggedView {
			values,
			offset,
			kind,
		})
	}
}
