//! Stock index dispatch, with separate read, write and mutable-place rules.
use super::{err, Payload, Store};
use crate::execution::{
	error::{Detail, Error, ErrorKind, Result, TypeName},
	value::{Type, Value},
};

/// Static keys borrow the Program; dynamic keys are resolved only while the
/// Store is immutably borrowed, before the insertion transaction mutates it.
pub(super) enum RecordKey<'p> {
	Static(&'p str),
	Dynamic(Value),
}

impl RecordKey<'_> {
	#[inline(always)]
	pub(super) fn borrow<'a>(&'a self, store: &'a Store) -> Result<&'a str> {
		match self {
			Self::Static(key) => Ok(key),
			Self::Dynamic(key) => store.text(*key),
		}
	}
}

// Function values had no store tag before protocol dispatch was expanded.
// Preserve their public error operation metadata on unsupported reads/writes.
fn unsupported(value: Value) -> Error {
	Error::new(
		ErrorKind::Type,
		if matches!(value, Value::Function { .. }) {
			"store"
		} else {
			"execute"
		},
	)
}

impl Store {
	#[cold]
	#[inline(never)]
	pub(super) fn object_dynamic_get(
		&mut self,
		value: Value,
		handle: super::Handle,
		index: Value,
	) -> Result<Value> {
		let Some(old) = self.payload(handle)?.key_value(self.text(index)?)? else {
			return Err(err(ErrorKind::IndexOutOfBounds).with_detail(
				super::super::error::Detail::MissingKey {
					target: self.index_type(value)?,
				},
			));
		};
		self.retain(old)?;
		Ok(old)
	}

	#[inline(always)]
	fn index_tag(&self, value: Value) -> Result<Option<Type>> {
		Ok(match value {
			Value::Heap(h) => Some(self.entry(h)?.tag()?),
			_ => value.primitive_type(),
		})
	}

	fn index_type(&self, value: Value) -> Result<TypeName> {
		if let Value::Heap(h) = value {
			self.entry(h)?;
		}
		self.diagnostic_type(value)
			.ok_or_else(|| err(ErrorKind::InvalidCode))
	}
	fn missing_integer(&self, value: Value, index: usize) -> Result<Error> {
		Ok(
			err(ErrorKind::IndexOutOfBounds).with_detail(Detail::MissingInteger {
				target: self.index_type(value)?,
				index,
			}),
		)
	}
	fn tuple_get_error(&self, value: Value, index: usize) -> Result<Error> {
		Ok(unsupported(value).with_detail(Detail::TupleIndexGet {
			target: self.index_type(value)?,
			index,
		}))
	}
	pub(crate) fn tuple_get(&mut self, value: Value, index: usize) -> Result<Value> {
		self.numbered::<true>(value, index)
	}
	/// A `ControlFlow` has its value as a field, not at an index.
	fn numbered<const FIELD: bool>(&mut self, value: Value, index: usize) -> Result<Value> {
		let found = match value {
			Value::Unit => return Err(self.missing_integer(value, index)?),
			Value::Heap(h) => {
				match self.entry(h)?.tag()? {
					Type::ControlFlow if !FIELD || index != 0 => {
						return Err(self.tuple_get_error(value, index)?)
					}
					Type::Vec
					| Type::Tuple
					| Type::Option
					| Type::Result
					| Type::GeneratorState
					| Type::ControlFlow
					| Type::String => (),
					Type::Struct(_) => return self.tuple_struct_get(value, h, index),
					_ => return Err(self.tuple_get_error(value, index)?),
				}
				match self.payload(h)? {
					Payload::List { values, .. } => *values.get(index).ok_or_else(|| {
						err(ErrorKind::IndexOutOfBounds).with_detail(Detail::OutOfRange {
							index,
							length: values.len(),
						})
					})?,
					Payload::Variant { tag, payload, .. } => match (index, payload) {
						(0, Some(found)) => *found,
						_ if *tag == Type::ControlFlow => {
							return Err(self.tuple_get_error(value, index)?)
						}
						_ => return Err(self.missing_integer(value, index)?),
					},
					Payload::Record {
						tag: Type::Struct(_),
						..
					} => return Err(self.missing_integer(value, index)?),
					_ => return Err(self.tuple_get_error(value, index)?),
				}
			}
			_ => return Err(self.tuple_get_error(value, index)?),
		};
		self.retain(found)?;
		Ok(found)
	}

	#[cold]
	#[inline(never)]
	fn tuple_struct_get(
		&mut self,
		value: Value,
		handle: super::Handle,
		index: usize,
	) -> Result<Value> {
		let payload = match self.payload(handle) {
			Ok(payload) => payload,
			Err(error) => {
				// Nominal types without integer fields fail dispatch before any
				// moved/leased payload access, as the stock index path does.
				if error.kind == ErrorKind::AccessConflict {
					if let Type::Struct(nominal) = self.entry(handle)?.tag()? {
						let missing = match super::super::nominal::shape_copy(nominal) {
							Some(
								super::super::nominal::Shape::Named
								| super::super::nominal::Shape::Empty,
							) => true,
							Some(super::super::nominal::Shape::Tuple(arity)) => {
								index >= arity as usize
							}
							None => false,
						};
						if missing {
							return Err(self.missing_integer(value, index)?);
						}
					}
				}
				return Err(error);
			}
		};
		let old = match payload {
			Payload::List {
				tag: Type::Struct(_),
				values,
			} => values.get(index).copied(),
			_ => None,
		};
		let Some(old) = old else {
			return Err(self.missing_integer(value, index)?);
		};
		self.retain(old)?;
		Ok(old)
	}
	/// Resolve mutable access BEFORE looking up the element or doing arithmetic.
	pub(crate) fn tuple_get_mut(&mut self, value: Value, index: usize) -> Result<Value> {
		let Value::Heap(h) = value else {
			return Err(self.tuple_get_error(value, index)?);
		};
		if let Err(error) = self.mutable(h) {
			return Err(self.numbered_unread(value, h, index, error));
		}
		let old = match self.payload(h)? {
			Payload::List { tag, values } => match values.get(index) {
				Some(found) => *found,
				None if matches!(tag, Type::Struct(_)) => {
					return Err(self.missing_integer(value, index)?)
				}
				None => {
					return Err(
						err(ErrorKind::IndexOutOfBounds).with_detail(Detail::OutOfRange {
							index,
							length: values.len(),
						}),
					)
				}
			},
			Payload::Variant { tag, payload, .. } => match (index, payload) {
				_ if *tag == Type::ControlFlow => return Err(self.tuple_get_error(value, index)?),
				(0, Some(found)) => *found,
				_ => return Err(self.missing_integer(value, index)?),
			},
			Payload::Record {
				tag: Type::Struct(_),
				..
			} => return Err(self.missing_integer(value, index)?),
			_ => return Err(self.tuple_get_error(value, index)?),
		};
		self.retain(old)?;
		Ok(old)
	}
	/// A type without the numbered field says so before its value is found to
	/// have moved.
	#[cold]
	#[inline(never)]
	fn numbered_unread(
		&mut self,
		value: Value,
		handle: super::Handle,
		index: usize,
		error: Error,
	) -> Error {
		if self.payload(handle).is_ok() {
			return error;
		}
		if matches!(self.tag(value), Ok(Type::String | Type::ControlFlow)) {
			return self.tuple_get_error(value, index).unwrap_or(error);
		}
		match self.numbered::<true>(value, index) {
			Err(missing) if missing.kind != ErrorKind::AccessConflict => missing,
			_ => error,
		}
	}

	/// The same for a named field of a struct that has none. The kinds are those
	/// of a live value.
	#[cold]
	#[inline(never)]
	pub(super) fn field_unread(&self, handle: super::Handle, write: bool, error: Error) -> Error {
		use super::super::nominal::{shape_copy, Shape};
		let tag = self.entry(handle).and_then(|entry| entry.tag());
		match tag {
			Ok(Type::Struct(nominal))
				if error.kind == ErrorKind::AccessConflict
					&& matches!(shape_copy(nominal), Some(Shape::Empty | Shape::Tuple(_))) =>
			{
				err(if write {
					ErrorKind::IndexOutOfBounds
				} else {
					ErrorKind::Type
				})
			}
			_ => error,
		}
	}

	pub(crate) fn tuple_set(&mut self, value: Value, index: usize, new: Value) -> Result<()> {
		match self.tuple_write(value, index, new) {
			Ok(()) => Ok(()),
			Err(error) => Err(self.tuple_set_error(value, error)?),
		}
	}

	/// Whether the type has fields to write is checked before the value is found
	/// to have moved.
	#[cold]
	#[inline(never)]
	fn tuple_set_error(&self, value: Value, error: Error) -> Result<Error> {
		use super::super::nominal::{shape_copy, Shape};
		let fields = match self.index_tag(value)? {
			Some(Type::Vec | Type::Tuple | Type::Option | Type::Result) => true,
			Some(Type::Struct(nominal)) => matches!(shape_copy(nominal), Some(Shape::Tuple(_))),
			_ => false,
		};
		if fields {
			return Ok(error);
		}
		Ok(unsupported(value).with_detail(Detail::TupleIndexSet {
			target: self.index_type(value)?,
		}))
	}

	#[inline(always)]
	fn tuple_write(&mut self, value: Value, index: usize, written: Value) -> Result<()> {
		let unsupported = |this: &Self| -> Result<Error> {
			Ok(unsupported(value).with_detail(Detail::TupleIndexSet {
				target: this.index_type(value)?,
			}))
		};
		let Value::Heap(h) = value else {
			return Err(unsupported(self)?);
		};
		let replaced = match self.mutable(h)? {
			Payload::List { values, .. } => values.get(index).copied(),
			Payload::Variant {
				tag,
				success,
				payload,
			} => {
				let accepted = match *tag {
					Type::Option => index == 0,
					Type::Result => index == usize::from(!*success),
					_ => false,
				};
				if accepted {
					*payload
				} else {
					None
				}
			}
			_ => None,
		};
		let Some(replaced) = replaced else {
			return Err(unsupported(self)?);
		};
		self.replace_tuple_place(value, index, replaced, written)
	}
	pub(crate) fn tuple_set_mut(&mut self, value: Value, index: usize, new: Value) -> Result<()> {
		let Value::Heap(h) = value else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let old = match self.mutable(h)? {
			Payload::List { values, .. } => *values
				.get(index)
				.ok_or_else(|| err(ErrorKind::InvalidCode))?,
			Payload::Variant {
				payload: Some(old), ..
			} if index == 0 => *old,
			_ => return Err(err(ErrorKind::InvalidCode)),
		};
		self.replace_tuple_place(value, index, old, new)
	}
	fn replace_tuple_place(
		&mut self,
		value: Value,
		index: usize,
		old: Value,
		new: Value,
	) -> Result<()> {
		// An in-place string append already updated this same value.
		if old == new {
			return Ok(());
		}
		let Value::Heap(h) = value else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let edges = self.replacement_edges(old, new)?;
		self.retain(new)?;
		match self.mutable(h)? {
			Payload::List { values, .. } => values[index] = new,
			Payload::Variant { payload, .. } => *payload = Some(new),
			_ => unreachable!(),
		}
		self.edges = edges;
		self.assert_work();
		self.release(old)
	}
	pub(crate) fn dynamic_get(&mut self, value: Value, index: Value) -> Result<Value> {
		if matches!(
			self.index_tag(index)?,
			Some(
				Type::Range
					| Type::RangeFrom
					| Type::RangeFull
					| Type::RangeInclusive
					| Type::RangeToInclusive
					| Type::RangeTo
			)
		) && matches!(self.index_tag(value)?, Some(Type::Vec | Type::String))
		{
			return self.range_index(value, index);
		}
		if matches!(
			index,
			Value::Unit
				| Value::Bool(_)
				| Value::Char(_)
				| Value::I64(_)
				| Value::U64(_)
				| Value::F64(_)
				| Value::Type(_)
		) {
			let i = super::super::execute::index_value(index).map_err(|e| {
				if e.detail == Detail::None {
					e.with_detail(Detail::ExpectedNumber {
						found: self.index_type(index).unwrap_or(TypeName::Tuple),
					})
				} else {
					e
				}
			})?;
			return match self.numbered::<false>(value, i) {
				Err(e) if matches!(e.detail, Detail::TupleIndexGet { .. }) => {
					let target = self.index_type(value)?;
					if target == TypeName::Array {
						return self
							.array_operation(super::super::code::ARRAY_INDEX, &[value, index]);
					}
					if matches!(target, TypeName::HashMap | TypeName::VecDeque) {
						return self.collection_index(value, index, None);
					}
					if target == TypeName::Bytes {
						return self.read_byte(value, i);
					}
					Err(e.with_detail(Detail::IndexTarget {
						target,
						index: self.index_type(index)?,
					}))
				}
				result => result,
			};
		}
		let string_key = self.index_tag(index)? == Some(Type::String);
		if string_key
			&& match self.index_tag(value)? {
				Some(Type::Object) => true,
				Some(Type::Struct(n)) => {
					matches!(
						super::super::nominal::shape_copy(n),
						Some(super::super::nominal::Shape::Named)
					)
				}
				_ => false,
			} {
			let Value::Heap(h) = value else {
				unreachable!()
			};
			let key = self.text(index)?;
			return match self.payload(h)? {
				Payload::Record { fields, .. } => {
					let Some(old) = fields
						.iter()
						.find(|(name, _)| name.as_str() == key)
						.map(|(_, old)| *old)
					else {
						return Err(err(ErrorKind::IndexOutOfBounds).with_detail(
							Detail::MissingKey {
								target: self.index_type(value)?,
							},
						));
					};
					self.retain(old)?;
					Ok(old)
				}
				Payload::Object { .. } => self.object_dynamic_get(value, h, index),
				_ => unreachable!(),
			};
		}
		if string_key {
			self.text(index)?;
		}
		if let Value::Heap(h) = value {
			if matches!(self.index_tag(value)?, Some(Type::String | Type::Vec)) {
				self.payload(h)?;
			}
		}
		if self.index_tag(value)? == Some(Type::Vec) {
			return Err(Error::new(ErrorKind::Type, "execute").with_detail(
				Detail::ExpectedNumber {
					found: self.index_type(index)?,
				},
			));
		}
		if self.index_tag(value)? == Some(Type::Array) {
			return self.array_operation(super::super::code::ARRAY_INDEX, &[value, index]);
		}
		if matches!(self.index_tag(value)?, Some(Type::HashMap | Type::VecDeque)) {
			return self.collection_index(value, index, None);
		}

		if self.index_tag(value)? == Some(Type::Bytes) {
			// Heap keys enter INDEX_GET before conversion, unlike inline indices.
			if matches!(
				self.index_tag(index)?,
				Some(
					Type::Range
						| Type::RangeFrom
						| Type::RangeFull
						| Type::RangeInclusive
						| Type::RangeToInclusive
						| Type::RangeTo
				)
			) {
				return self.byte_range(value, index);
			}
			self.local_bytes(value)?;
			return Err(err(ErrorKind::Type).with_detail(Detail::ExpectedNumber {
				found: self.index_type(index)?,
			}));
		}
		Err(unsupported(value).with_detail(Detail::IndexTarget {
			target: self.index_type(value)?,
			index: self.index_type(index)?,
		}))
	}
	pub(crate) fn dynamic_set(&mut self, value: Value, index: Value, new: Value) -> Result<()> {
		if self.index_tag(index)? == Some(Type::String) {
			if matches!(
				value,
				Value::Unit
					| Value::Bool(_)
					| Value::Char(_)
					| Value::I64(_)
					| Value::U64(_)
					| Value::F64(_)
					| Value::Type(_)
			) {
				self.text(index)?;
				return Err(
					err(ErrorKind::IndexOutOfBounds).with_detail(Detail::MissingKey {
						target: self.index_type(value)?,
					}),
				);
			}
			if match self.index_tag(value)? {
				Some(Type::Object) => true,
				Some(Type::Struct(n)) => {
					matches!(
						super::super::nominal::shape_copy(n),
						Some(super::super::nominal::Shape::Named)
					)
				}
				_ => false,
			} {
				return match self.set_key(value, RecordKey::Dynamic(index), new) {
					Ok(()) => Ok(()),
					Err(error) => {
						// The VM reads the key before borrowing the receiver for writing.
						self.text(index)?;
						Err(error)
					}
				};
			}
			self.text(index)?;
		}
		if self.index_tag(value)? == Some(Type::Vec) {
			let Value::Heap(h) = value else {
				unreachable!()
			};
			// The write check already gives us the list and its length.
			let length = match self.mutable(h)? {
				Payload::List {
					tag: Type::Vec,
					values,
				} => Some(values.len()),
				_ => None,
			};
			let i = super::super::execute::index_value(index).map_err(|e| {
				if e.detail == Detail::None {
					e.with_detail(Detail::ExpectedNumber {
						found: self.diagnostic_type(index).expect("validated index"),
					})
				} else {
					e
				}
			})?;
			let length = length.ok_or_else(|| err(ErrorKind::Type))?;
			return self.set(value, i, new).map_err(|e| {
				if e.kind == ErrorKind::IndexOutOfBounds {
					e.with_detail(Detail::OutOfRange { index: i, length })
				} else {
					e
				}
			});
		}
		if self.index_tag(value)? == Some(Type::Array) {
			return self.array_set(value, index, new);
		}
		if matches!(self.index_tag(value)?, Some(Type::HashMap | Type::VecDeque)) {
			return self.collection_index(value, index, Some(new)).map(|_| ());
		}

		if self.index_tag(value)? == Some(Type::Bytes) {
			return self.write_byte(value, index, new);
		}
		Err(err(ErrorKind::Type).with_detail(Detail::IndexSet {
			target: self.index_type(value)?,
			index: self.index_type(index)?,
			value: self.index_type(new)?,
		}))
	}
	pub(super) fn set_key(&mut self, value: Value, key: RecordKey<'_>, new: Value) -> Result<()> {
		let Value::Heap(h) = value else {
			unreachable!()
		};
		self.mutable(h)?;
		let text = key.borrow(self)?;
		match self.payload(h)? {
			Payload::Record { fields, .. } => {
				if let Some(i) = fields.iter().position(|(name, _)| name.as_str() == text) {
					let old = fields[i].1;
					let edges = self.replacement_edges(old, new)?;
					self.retain(new)?;
					let Payload::Record { fields, .. } = self.mutable(h)? else {
						unreachable!()
					};
					fields[i].1 = new;
					self.edges = edges;
					self.assert_work();
					return self.release(old);
				}
				Err(
					err(ErrorKind::IndexOutOfBounds).with_detail(Detail::MissingKey {
						target: self.index_type(value)?,
					}),
				)
			}
			Payload::Object { .. } => self.object_set_key(h, key, new),
			_ => unreachable!(),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use rune_alloc::limit;

	fn state(s: &Store) -> (usize, usize, usize, std::string::String) {
		(s.live, s.bytes, s.edges, std::format!("{:?}", s.slots))
	}
	fn check(s: &Store) {
		let actual: usize = s
			.slots
			.iter()
			.filter_map(|slot| slot.entry.as_ref())
			.filter_map(|entry| entry.payload.as_ref())
			.map(Store::payload_edges)
			.sum();
		assert_eq!(s.edges, actual);
		s.assert_work();
		assert!(s.work.is_empty());
	}
	#[test]
	fn object_insert_allocation_failures_preserve_payload_and_ownership() {
		let mut successes = 0;
		let mut failures = 0;
		for budget in 0..160 {
			let mut s = Store::new(super::super::Limits::default()).unwrap();
			let object = s.record(Type::Object, &[]).unwrap();
			let key = s.string("new-key").unwrap();
			let child = s.string("owned-child").unwrap();
			let before = state(&s);
			let result = limit::with(budget, || s.dynamic_set(object, key, child)).call();
			match result {
				Ok(()) => {
					successes += 1;
					let found = s.dynamic_get(object, key).unwrap();
					assert_eq!(found, child);
					s.release(found).unwrap();
				}
				Err(e) => {
					failures += 1;
					assert_eq!(e.kind, ErrorKind::Allocation);
					assert_eq!(state(&s), before);
				}
			}
			check(&s);
			s.release(child).unwrap();
			s.release(key).unwrap();
			limit::with(0, || s.release(object).unwrap()).call();
			assert_eq!((s.live, s.bytes, s.edges), (0, 0, 0));
		}
		assert!(successes > 0 && failures > 0);
	}
	#[test]
	fn object_insert_growth_and_cycles_keep_the_release_work_invariant() {
		let mut s = Store::new(super::super::Limits::default()).unwrap();
		let object = s.record(Type::Object, &[]).unwrap();
		for n in 0..100 {
			let key = s.string(&std::format!("key{n}")).unwrap();
			let child = s.string("child").unwrap();
			s.dynamic_set(object, key, child).unwrap();
			s.release(key).unwrap();
			s.release(child).unwrap();
			check(&s);
		}
		assert_eq!(s.edges, 100);
		limit::with(0, || s.release(object).unwrap()).call();
		assert_eq!((s.live, s.bytes, s.edges), (0, 0, 0));
		let object = s.record(Type::Object, &[]).unwrap();
		let key = s.string("cycle").unwrap();
		s.dynamic_set(object, key, object).unwrap();
		s.release(key).unwrap();
		s.release(object).unwrap();
		check(&s);
		limit::with(0, || s.close().unwrap()).call();
		assert_eq!((s.live, s.bytes, s.edges), (0, 0, 0));
	}
	#[test]
	fn object_insert_byte_limit_failure_preserves_existing_fields() {
		let mut s = Store::new(super::super::Limits::default()).unwrap();
		let object = s.record(Type::Object, &[("x", Value::I64(1))]).unwrap();
		let key = s.string("new").unwrap();
		s.limits.bytes = s.bytes;
		let before = state(&s);
		assert_eq!(
			s.dynamic_set(object, key, object).unwrap_err().kind,
			ErrorKind::StoreCapacity
		);
		assert_eq!(state(&s), before);
		check(&s);
		s.release(key).unwrap();
		s.release(object).unwrap();
	}
	#[test]
	fn result_plain_write_and_compound_place_have_different_indices() {
		let mut s = Store::new(super::super::Limits::default()).unwrap();
		let value = s
			.variant(Type::Result, false, Some(Value::I64(10)))
			.unwrap();
		assert_eq!(s.tuple_get(value, 0).unwrap(), Value::I64(10));
		assert_eq!(
			s.tuple_set(value, 0, Value::I64(3)).unwrap_err().kind,
			ErrorKind::Type
		);
		s.tuple_set(value, 1, Value::I64(3)).unwrap();
		assert_eq!(s.tuple_get_mut(value, 0).unwrap(), Value::I64(3));
		s.tuple_set_mut(value, 0, Value::I64(13)).unwrap();
		assert_eq!(s.tuple_get(value, 0).unwrap(), Value::I64(13));
		assert!(matches!(
			s.tuple_get_mut(value, 1).unwrap_err().detail,
			Detail::MissingInteger { index: 1, .. }
		));
		s.release(value).unwrap();
		check(&s);
	}
	#[test]
	fn mutable_tuple_lookup_checks_reader_lease_before_bounds_or_arithmetic() {
		let mut s = Store::new(super::super::Limits::default()).unwrap();
		let value = s.list(Type::Vec, &[Value::I64(1)]).unwrap();
		s.set_readers_for_test(value, 1);
		let before = state(&s);
		for index in [0, 99] {
			assert_eq!(
				s.tuple_get_mut(value, index).unwrap_err().detail,
				Detail::WriteBorrowed
			);
		}
		assert_eq!(state(&s), before);
		s.set_readers_for_test(value, 0);
		s.release(value).unwrap();
		check(&s);
	}
}
