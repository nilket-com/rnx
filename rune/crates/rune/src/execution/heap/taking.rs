//! Transfer heap payload ownership without cloning children; inline values are Copy.
use super::*;
use crate::execution::error::{Detail, MovedAccess};

impl Store {
	/// Host callbacks passed by value transfer their payload. Script functions and
	/// closures keep their existing calling convention.
	pub(crate) fn own_callback(&mut self, value: Value, arg: u8) -> Result<Value> {
		use crate::execution::error::{HostCause, TypeName};
		let found = self
			.diagnostic_type(value)
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		if found != TypeName::Function {
			return Err(
				err(ErrorKind::Type).with_detail(Detail::NumericArgumentType {
					cause: HostCause::ExpectedType,
					arg,
					expected: TypeName::Function,
					found,
				}),
			);
		}
		self.argument(value, arg, MovedAccess::Take)?;
		if let Value::Heap(h) = value {
			if matches!(self.payload(h)?, Payload::HostFunction { .. }) {
				return self.take_capture(value);
			}
		}
		self.retain(value)?;
		Ok(value)
	}
	#[cold]
	#[inline(never)]
	pub(crate) fn take_capture(&mut self, value: Value) -> Result<Value> {
		if self.closed {
			return Err(err(ErrorKind::ClosedStore));
		}
		let Value::Heap(old) = value else {
			return Ok(value);
		};
		let entry = self.entry(old)?;
		if entry.readers != 0 {
			return Err(sorting::conflict(sorting::Access::Take, entry));
		}
		let payload = entry
			.payload
			.as_ref()
			.ok_or_else(|| err(ErrorKind::InvalidCode))?;
		if matches!(payload, Payload::Moved(_)) {
			return Err(err(ErrorKind::AccessConflict).with_detail(Detail::Moved {
				access: MovedAccess::Take,
			}));
		}
		if matches!(payload, Payload::SortGuard(_)) {
			return Err(err(ErrorKind::InvalidCode));
		}
		let tag = payload.tag();
		if payload.is_utf8_error() {
			// The value has no content, so its new owner gets a new entry.
			if self.utf8_error_taken(old)? {
				return self.take_utf8_error(old).map(|()| value);
			}
			let destination = self.utf8_error()?;
			self.take_utf8_error(old)?;
			return Ok(destination);
		}
		let charged = entry.charged_bytes();
		let iterator_name = if tag == Type::Iterator {
			self.prepare_opaque_drop(old)?
		} else {
			None
		};
		// Reserve metadata before mutation. This empty payload has no child edges,
		// byte charge or lease, so admission cannot alter the old payload's owners.
		let destination = self.admit(Payload::List {
			tag: Type::Tuple,
			values: Vec::new(),
		})?;
		let Value::Heap(new) = destination else {
			unreachable!()
		};
		// Admission ran no external code; both entries remain live. Transfer the
		// existing child edges and any iterator lease without retain/release.
		let entry = self.slots[old.slot as usize]
			.entry
			.as_mut()
			.expect("validated capture source");
		let payload = entry
			.payload
			.replace(Payload::Moved(tag))
			.expect("validated capture payload");
		entry.set_charged_bytes(0);
		let entry = self.slots[new.slot as usize]
			.entry
			.as_mut()
			.expect("reserved capture destination");
		entry.payload = Some(payload);
		entry.set_charged_bytes(charged);
		if let Some(name) = iterator_name {
			self.opaque_names
				.try_push((old, name))
				.expect("iterator name was reserved before the capture");
		}
		self.assert_work();
		Ok(destination)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn take_invalidates_aliases_and_transfers_children_without_retain() {
		let mut s = Store::new(Limits {
			entries: 16,
			bytes: 4096,
		})
		.unwrap();
		let child = s.string("held").unwrap();
		let old = s.list(Type::Vec, &[child]).unwrap();
		s.retain(old).unwrap();
		let bytes = s.payload_bytes();
		let new = s.take_capture(old).unwrap();
		assert_ne!(new, old);
		assert_eq!(s.payload_bytes(), bytes);
		assert_eq!(s.len(new).unwrap(), 1);
		assert_eq!(
			s.len(old).unwrap_err().detail,
			Detail::Moved {
				access: MovedAccess::Read
			}
		);
		assert_eq!(
			s.take_capture(old).unwrap_err().detail,
			Detail::Moved {
				access: MovedAccess::Take
			}
		);
		if let Value::Heap(h) = child {
			assert_eq!(s.entry(h).unwrap().strong, 2);
		} else {
			unreachable!()
		}
		s.release(old).unwrap();
		s.release(old).unwrap();
		s.release(new).unwrap();
		s.release(child).unwrap();
		assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
	}
	#[test]
	fn failed_take_lease_or_capacity_preserves_original() {
		let mut s = Store::new(Limits {
			entries: 4,
			bytes: 4096,
		})
		.unwrap();
		let old = s.list(Type::Vec, &[Value::I64(7)]).unwrap();
		let iter = s.iterator(old).unwrap();
		let state = (s.live_entries(), s.payload_bytes());
		assert_eq!(
			s.take_capture(old).unwrap_err().detail,
			Detail::TakeBorrowed
		);
		assert_eq!((s.live_entries(), s.payload_bytes()), state);
		assert_eq!(s.len(old).unwrap(), 1);
		s.release(iter).unwrap();
		let a = s.string("a").unwrap();
		let b = s.string("b").unwrap();
		let c = s.string("c").unwrap();
		let state = (s.live_entries(), s.payload_bytes());
		assert_eq!(
			s.take_capture(old).unwrap_err().kind,
			ErrorKind::StoreCapacity
		);
		assert_eq!((s.live_entries(), s.payload_bytes()), state);
		assert_eq!(s.len(old).unwrap(), 1);
		for v in [a, b, c, old] {
			s.release(v).unwrap();
		}
		assert_eq!(s.live_entries(), 0);
	}
	#[test]
	fn iterator_transfer_preserves_one_lease_and_cursor() {
		let mut s = Store::new(Limits {
			entries: 16,
			bytes: 4096,
		})
		.unwrap();
		let v = s.list(Type::Vec, &[Value::I64(7), Value::I64(8)]).unwrap();
		let old = s.iterator(v).unwrap();
		assert_eq!(s.iterator_next(old).unwrap(), Some(Value::I64(7)));
		let new = s.take_capture(old).unwrap();
		assert_eq!(s.iterator_next(new).unwrap(), Some(Value::I64(8)));
		assert_eq!(s.tag(new).unwrap(), Type::Iterator);
		let name = s.diagnostic_type(old).unwrap();
		let exact = crate::execution::value::Type::of_iterator(name).unwrap();
		let root = s.export(Value::Type(exact));
		let view = s.root_view(&root, ViewLimits::default()).unwrap();
		let node = view.root().unwrap();
		assert_eq!(node.kind().unwrap(), ViewKind::Type(Type::Iterator));
		assert!(node.nominal().unwrap().is_none());
		assert_eq!(
			node.type_name().unwrap(),
			crate::execution::error::TypeName::Type
		);
		assert!(s.iterator_next(old).is_err());
		assert_eq!(
			s.diagnostic_type(old),
			Some(crate::execution::error::TypeName::VecIter)
		);
		if let Value::Heap(h) = v {
			assert_eq!(s.entry(h).unwrap().readers, 1);
		} else {
			unreachable!()
		}
		s.release(old).unwrap();
		s.release(new).unwrap();
		if let Value::Heap(h) = v {
			assert_eq!(s.entry(h).unwrap().readers, 0);
		} else {
			unreachable!()
		}
		s.release(v).unwrap();
		assert_eq!(s.live_entries(), 0);
	}
	#[test]
	fn capture_name_reservation_failure_preserves_the_iterator() {
		let mut s = Store::new(Limits {
			entries: 8,
			bytes: 4096,
		})
		.unwrap();
		let source = s.list(Type::Vec, &[Value::I64(7), Value::I64(8)]).unwrap();
		let iterator = s.iterator(source).unwrap();
		assert_eq!(s.iterator_next(iterator).unwrap(), Some(Value::I64(7)));
		let before = s.state_for_test();
		let error = rune_alloc::limit::with(0, || s.take_capture(iterator))
			.call()
			.unwrap_err();
		assert_eq!(error.kind, ErrorKind::Allocation);
		assert_eq!(s.state_for_test(), before);
		assert_eq!(s.iterator_next(iterator).unwrap(), Some(Value::I64(8)));
		assert_eq!(s.shared_readers(source), Some(1));
		s.release(iterator).unwrap();
		assert_eq!(s.shared_readers(source), Some(0));
		s.release(source).unwrap();
	}

	#[test]
	fn self_edge_stays_an_alias_of_the_moved_original() {
		let mut s = Store::new(Limits {
			entries: 16,
			bytes: 4096,
		})
		.unwrap();
		let old = s.list(Type::Vec, &[]).unwrap();
		s.push(old, old).unwrap();
		let new = s.take_capture(old).unwrap();
		assert_eq!(s.len(new).unwrap(), 1);
		let Value::Heap(h) = new else { unreachable!() };
		let Payload::List { values, .. } = s.payload(h).unwrap() else {
			unreachable!()
		};
		assert_eq!(values.as_slice(), &[old]);
		s.release(new).unwrap();
		s.release(old).unwrap();
		assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
	}
}
