//! Float vector transactions. The private native cells carry the exact IEEE bits.
use super::{range_next_reachable, BVec, Budget, Payload, Store, Type, Value, VectorState};

fn float_snapshot<'b>(values: &[Value], budget: &'b Budget) -> Option<BVec<'b, i64>> {
	let mut snapshot = BVec::with_capacity(budget, values.len().max(1)).ok()?;
	if values.is_empty() {
		snapshot.push_reserved(0).ok()?;
	}
	for value in values {
		let Value::F64(v) = value else { return None };
		snapshot.push_reserved(v.to_bits() as i64).ok()?;
	}
	Some(snapshot)
}

impl Store {
	fn float_collection(&self, value: Value) -> Option<&[Value]> {
		let Value::Heap(handle) = value else {
			return None;
		};
		let entry = self.entry(handle).ok()?;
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
		if !values.iter().all(|v| matches!(v, Value::F64(_))) {
			return None;
		}
		Some(values)
	}

	pub(crate) fn indexed_float_snapshot<'b>(
		&self,
		value: Value,
		budget: &'b Budget,
	) -> Option<(BVec<'b, i64>, usize)> {
		let values = self.float_collection(value)?;
		Some((float_snapshot(values, budget)?, values.len()))
	}

	pub(crate) fn float_iterator_snapshot<'b>(
		&self,
		value: Value,
		budget: &'b Budget,
	) -> Option<(BVec<'b, i64>, VectorState)> {
		let state = self.vector_iterator_for_native(value)?;
		let Value::Heap(source) = state.source else {
			return None;
		};
		let Payload::List { values, .. } = self.payload(source).ok()? else {
			return None;
		};
		let copy = float_snapshot(values, budget)?;
		Some((copy, state))
	}

	pub(crate) fn commit_float_snapshot(
		&mut self,
		value: Value,
		snapshot: &[i64],
		iter: Option<(Value, (i64, i64), i64)>,
	) -> bool {
		if !self.scalar_release_is_noop()
			|| self
				.float_collection(value)
				.is_none_or(|v| v.len() != snapshot.len())
		{
			return false;
		}
		if let Some((value, expect, new)) = iter {
			if self.range_iterator_for_native(value) != Some(expect)
				|| !range_next_reachable(expect, new)
			{
				return false;
			}
		}
		if let Some((Value::Heap(h), _, new)) = iter {
			let Some(Payload::RangeIterator { next, .. }) = self.slots[h.slot as usize]
				.entry
				.as_mut()
				.and_then(|e| e.payload.as_mut())
			else {
				unreachable!()
			};
			*next = new;
		}
		let Value::Heap(h) = value else {
			unreachable!()
		};
		let Some(Payload::List { values, .. }) = self.slots[h.slot as usize]
			.entry
			.as_mut()
			.and_then(|e| e.payload.as_mut())
		else {
			unreachable!()
		};
		for (out, &value) in values.iter_mut().zip(snapshot) {
			*out = Value::F64(f64::from_bits(value as u64));
		}
		true
	}
}
