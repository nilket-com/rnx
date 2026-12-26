//! Vec constructor allocation is checked before any store publication.
use super::super::error::{Detail, HostCause, IntTarget, IntValue, MovedAccess};
use super::*;

impl Store {
	pub(crate) fn vec_capacity_argument(&self, value: Value) -> Result<usize> {
		self.usize_argument(value, 0)
	}

	pub(super) fn usize_argument(&self, value: Value, arg: u8) -> Result<usize> {
		let int = IntValue::of(value).ok_or_else(|| {
			let Some(found) = self.diagnostic_type(value) else {
				return err(ErrorKind::InvalidCode);
			};
			err(ErrorKind::Type).with_detail(Detail::NumericArgumentNumber {
				cause: HostCause::ExpectedNumber,
				arg,
				found,
			})
		})?;
		usize::try_from(int.wide()).map_err(|_| {
			err(ErrorKind::IntegerCoercion).with_detail(Detail::NumericArgumentCoerce {
				cause: HostCause::IntegerCoercion,
				arg,
				value: int,
				to: IntTarget::Usize,
			})
		})
	}

	/// The number of elements that the vector has room for.
	#[cold]
	#[inline(never)]
	pub(crate) fn vec_capacity(&mut self, receiver: Value) -> Result<Value> {
		if self.tag(receiver)? != Type::Vec {
			return Err(err(ErrorKind::InvalidCode));
		}
		self.argument(receiver, 0, MovedAccess::Read)?;
		let Value::Heap(handle) = receiver else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::List { values, .. } = self.payload(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		Ok(Value::U64(values.capacity() as u64))
	}

	pub(crate) fn vec_with_capacity(&mut self, capacity: usize) -> Result<Value> {
		// Stock checks the layout of its own Value, independently of store budgets.
		if capacity > isize::MAX as usize / size_of::<crate::runtime::Value>() {
			return Err(err(ErrorKind::Allocation).with_detail(Detail::CapacityOverflow));
		}
		let bytes = growth::Growth::bytes(capacity)?;
		self.admission_room(bytes)?;
		let values =
			Vec::try_with_capacity(capacity).map_err(|_| literal_bytes::buffer_failed(bytes))?;
		self.admit(Payload::List {
			tag: Type::Vec,
			values,
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn room(store: &Store, value: Value) -> usize {
		let Value::Heap(handle) = value else { panic!() };
		let Payload::List {
			tag: Type::Vec,
			values,
		} = store.payload(handle).unwrap()
		else {
			panic!()
		};
		values.capacity()
	}

	#[test]
	fn vec_reservations_are_charged_and_transactional() {
		let value_bytes = size_of::<Value>();
		let mut store = Store::new(Limits {
			entries: 8,
			bytes: 64 * value_bytes,
		})
		.unwrap();
		let value = store.vec_with_capacity(5).unwrap();
		assert_eq!((store.len(value).unwrap(), room(&store, value)), (0, 5));
		assert_eq!(store.payload_bytes(), 5 * value_bytes);
		let large = store.vec_with_capacity(50).unwrap();
		assert_eq!(room(&store, large), 50);
		assert_eq!(store.payload_bytes(), 55 * value_bytes);

		// A reservation is never made smaller. Above the limit of the store, or
		// of the allocator, or of any layout, it fails and changes nothing.
		let before = (store.live_entries(), store.payload_bytes());
		assert_eq!(
			store.vec_with_capacity(10).unwrap_err().kind,
			ErrorKind::StoreCapacity
		);
		assert_eq!(
			rune_alloc::limit::with(9 * value_bytes - 1, || store
				.vec_with_capacity(9)
				.unwrap_err()
				.detail)
			.call(),
			Detail::AllocationFailed {
				bytes: 9 * value_bytes
			}
		);
		assert_eq!(
			store.vec_with_capacity(usize::MAX).unwrap_err().detail,
			Detail::CapacityOverflow
		);
		assert_eq!((store.live_entries(), store.payload_bytes()), before);
		let last = store.vec_with_capacity(9).unwrap();
		assert_eq!(store.payload_bytes(), 64 * value_bytes);
		for value in [last, large, value] {
			store.release(value).unwrap();
		}
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}

	#[test]
	fn vec_argument_conversion_preserves_native_index() {
		let store = Store::new(Limits::default()).unwrap();
		for n in [0, 1, 5000] {
			assert_eq!(
				store.vec_capacity_argument(Value::I64(n)).unwrap(),
				n as usize
			);
			assert_eq!(
				store.vec_capacity_argument(Value::U64(n as u64)).unwrap(),
				n as usize
			);
		}
		for value in [Value::I64(-1), Value::Bool(true), Value::F64(1.0)] {
			let error = store.vec_capacity_argument(value).unwrap_err();
			assert_eq!(error.detail.numeric_argument().unwrap().1, 0);
			assert!(error.refusal.is_none());
		}
	}
}
