//! Preparation of a homogeneous float append before publication.
use super::{AppendPrepared, AppendState, BVec, Budget, Growth, Payload, Store, Type, Value, Vec};

impl Store {
	pub(crate) fn float_append_state(&self, value: Value, aliases: usize) -> Option<AppendState> {
		let Value::Heap(h) = value else { return None };
		let e = self.entry(h).ok()?;
		let Payload::List {
			tag: Type::Vec,
			values,
		} = e.payload.as_ref()?
		else {
			return None;
		};
		if e.readers != 0
			|| e.strong
				.checked_add(u32::try_from(aliases).ok()?.checked_add(1)?)
				.is_none()
			|| !self.scalar_release_is_noop()
			|| !values.iter().all(|v| matches!(v, Value::F64(_)))
		{
			return None;
		}
		Some(AppendState {
			value,
			len: values.len(),
			capacity: values.capacity(),
			strong: e.strong,
		})
	}

	pub(crate) fn float_append_snapshot<'b>(
		&self,
		state: AppendState,
		bound: usize,
		budget: &'b Budget,
	) -> Option<BVec<'b, i64>> {
		if bound < state.len {
			return None;
		}
		let Value::Heap(h) = state.value else {
			return None;
		};
		let Payload::List { values, .. } = self.payload(h).ok()? else {
			return None;
		};
		let mut out = BVec::with_capacity(budget, bound.max(1)).ok()?;
		out.resize(bound.max(1), 0).ok()?;
		for (dst, v) in out.iter_mut().zip(values.iter()) {
			let Value::F64(v) = v else { return None };
			*dst = v.to_bits() as i64;
		}
		Some(out)
	}

	pub(crate) fn prepare_float_append(
		&self,
		state: AppendState,
		cells: &[i64],
		added_aliases: usize,
		removed_aliases: usize,
	) -> Option<AppendPrepared> {
		if self.float_append_state(state.value, added_aliases)? != state || cells.len() < state.len
		{
			return None;
		}
		let mut capacity = state.capacity;
		while capacity < cells.len() {
			capacity = Growth::next(capacity).ok()?.capacity;
		}
		let strong = state
			.strong
			.checked_add(u32::try_from(added_aliases).ok()?)?
			.checked_sub(u32::try_from(removed_aliases).ok()?)?;
		if strong == 0 {
			return None;
		}
		let Value::Heap(h) = state.value else {
			return None;
		};
		let mut values = Vec::try_with_capacity(capacity).ok()?;
		// Exact capacity is part of the semantics. A different allocator policy refuses.
		if values.capacity() != capacity {
			return None;
		}
		for &v in cells {
			values.try_push(Value::F64(f64::from_bits(v as u64))).ok()?;
		}
		let charged = Growth::bytes(capacity).ok()?;
		let bytes = self.replacement_bytes(h, charged).ok()?;
		Some(AppendPrepared {
			state,
			values,
			bytes,
			charged,
			strong,
		})
	}
}
