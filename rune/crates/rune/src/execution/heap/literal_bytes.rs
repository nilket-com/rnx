//! Byte leaves shared by ordinary dispatch and literal instructions.
use super::host_value::HostValue;
use super::parse_number::ParseError;
use super::*;
use crate::execution::error::{Detail, HostCause, IntTarget, IntValue, MovedAccess, TypeName};
use crate::TypeHash;
use core::alloc::Layout;

/// The failure of an allocation of `bytes`, which stock reports by its size.
pub(super) fn buffer_failed(bytes: usize) -> Error {
	err(ErrorKind::Allocation).with_detail(Detail::AllocationFailed { bytes })
}

/// Refuses a buffer that no allocator can give, before the store's limits.
pub(super) fn buffer_size(bytes: usize) -> Result<()> {
	Layout::from_size_align(bytes, BLOCK)
		.map(|_| ())
		.map_err(|_| buffer_failed(bytes))
}

impl Store {
	pub(crate) fn import_host_bytes(&mut self, bytes: &[u8]) -> Result<Value> {
		let mut copy = self.byte_copy_buffer(bytes.len())?;
		copy.try_extend_from_slice(bytes)?;
		self.admit_bytes(copy)
	}

	pub(crate) fn read_byte(&self, receiver: Value, index: usize) -> Result<Value> {
		let byte = self
			.local_bytes(receiver)?
			.get(index)
			.ok_or_else(|| err(ErrorKind::Panic).with_detail(Detail::MissingBytesSlice))?;
		Ok(Value::U64(u64::from(*byte)))
	}

	// Keep Vec and String range reads on their existing inline path.
	#[cold]
	#[inline(never)]
	pub(super) fn byte_range(&mut self, value: Value, index: Value) -> Result<Value> {
		let bytes = self.local_bytes(value)?;
		let Value::Heap(range) = index else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let (start, end, inclusive) = match self.payload(range)? {
			Payload::OtherRange(shape) => (
				shape.start,
				shape.end,
				matches!(shape.tag, Type::RangeInclusive | Type::RangeToInclusive),
			),
			payload => {
				let (start, end) = payload.range_values()?;
				(Some(start), Some(end), false)
			}
		};
		let bound = |value| match super::super::execute::index_value(value) {
			Err(error) if error.detail == Detail::None => {
				Err(error.with_detail(Detail::ExpectedNumber {
					found: self
						.diagnostic_type(value)
						.ok_or_else(|| err(ErrorKind::InvalidCode))?,
				}))
			}
			result => result,
		};
		let start = start.map(&bound).transpose()?.unwrap_or(0);
		let missing = || err(ErrorKind::Panic).with_detail(Detail::MissingBytesSlice);
		let end = match end {
			Some(value) if inclusive => bound(value)?.checked_add(1).ok_or_else(missing)?,
			Some(value) => bound(value)?,
			None => bytes.len(),
		};
		let slice = bytes.get(start..end).ok_or_else(missing)?;
		let mut copy = self.byte_copy_buffer(slice.len())?;
		copy.try_extend_from_slice(slice)?;
		self.admit_bytes(copy)
	}

	#[cold]
	#[inline(never)]
	pub(crate) fn push_byte_or_type_error(&mut self, receiver: Value, input: Value) -> Result<()> {
		if !matches!(receiver, Value::Heap(_)) || self.tag(receiver)? != Type::Bytes {
			return self.push_held(receiver, input);
		}
		// Ordinary calls borrow the receiver even if the argument cannot convert.
		self.local_bytes_mut(receiver)?;
		self.push_local_byte(receiver, input)
	}

	#[cold]
	#[inline(never)]
	pub(super) fn write_byte(&mut self, receiver: Value, key: Value, input: Value) -> Result<()> {
		self.local_bytes_mut(receiver)?;
		let expected_number = |value| match self.diagnostic_type(value) {
			Some(found) => err(ErrorKind::Type).with_detail(Detail::ExpectedNumber { found }),
			None => err(ErrorKind::InvalidCode),
		};
		let at = super::super::execute::index_value(key).map_err(|e| {
			if e.detail == Detail::None {
				expected_number(key)
			} else {
				e
			}
		})?;
		let integer = IntValue::of(input).ok_or_else(|| expected_number(input))?;
		let byte = u8::try_from(integer.wide()).map_err(|_| {
			err(ErrorKind::IntegerCoercion).with_detail(Detail::Coerce {
				value: integer,
				to: IntTarget::U8,
			})
		})?;
		self.set_local_byte(receiver, at, byte)
	}

	pub(super) fn byte_copy_buffer(&self, length: usize) -> Result<Vec<u8>> {
		self.admission_room(length)?;
		#[cfg(test)]
		tests::note_byte_copy();
		Ok(Vec::try_with_capacity(length)?)
	}

	pub(super) fn copy_byte_leaf(&self, source: Value) -> Result<Payload> {
		debug_assert!(self.byte_mark);
		// Check the charge from the live length, then borrow again for the copy.
		let mut copy = self.byte_copy_buffer(self.local_bytes(source)?.len())?;
		copy.try_extend_from_slice(self.local_bytes(source)?)?;
		Ok(Payload::Bytes(copy))
	}

	#[cold]
	#[inline(never)]
	pub(crate) fn materialize_literal_bytes(
		&mut self,
		words: &[u32],
		length: usize,
	) -> Result<Value> {
		// The checked code descriptor bounds the copy by the sealed code budget.
		self.admission_room(length)?;
		let mut bytes = Vec::try_with_capacity(length)?;
		for word in words {
			let take = (length - bytes.len()).min(4);
			bytes.try_extend_from_slice(&word.to_le_bytes()[..take])?;
		}
		let value = self.admit_bytes(bytes)?;
		#[cfg(test)]
		tests::observe(self, value);
		Ok(value)
	}

	/// Transfer ownership to a fresh handle so every alias of the source sees
	/// the same moved String. The backing allocation and its charge stay paired.
	pub(crate) fn string_into_local_bytes(&mut self, source: Value) -> Result<Value> {
		self.typed_argument(source, Type::String, MovedAccess::Take)?;
		let dest = self.take_capture(source)?;
		let Value::Heap(handle) = dest else {
			unreachable!()
		};
		let payload = self.mutable(handle)?;
		let Payload::String(text) = payload else {
			unreachable!()
		};
		*payload = Payload::Bytes(core::mem::take(text).into_bytes());
		self.byte_mark = true;
		#[cfg(test)]
		tests::observe(self, dest);
		Ok(dest)
	}

	pub(super) fn local_bytes_mut(&mut self, receiver: Value) -> Result<&mut Vec<u8>> {
		let Value::Heap(handle) = receiver else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::Bytes(bytes) = self.mutable(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		Ok(bytes)
	}

	pub(crate) fn clear_local_bytes(&mut self, receiver: Value) -> Result<()> {
		// Charge follows capacity, which clear preserves even for an empty leaf.
		self.local_bytes_mut(receiver)?.clear();
		#[cfg(test)]
		tests::observe_mutation(self, receiver, None);
		Ok(())
	}

	pub(crate) fn set_local_byte(&mut self, receiver: Value, index: usize, byte: u8) -> Result<()> {
		let bytes = self.local_bytes_mut(receiver)?;
		let length = bytes.len();
		let dest = bytes.get_mut(index).ok_or_else(|| {
			err(ErrorKind::IndexOutOfBounds).with_detail(Detail::OutOfRange { index, length })
		})?;
		*dest = byte;
		#[cfg(test)]
		tests::observe_mutation(self, receiver, Some(index));
		Ok(())
	}

	fn byte_of(argument: Value) -> Option<u8> {
		u8::try_from(IntValue::of(argument)?.wide()).ok()
	}

	/// Why the native argument `arg` is no byte.
	#[cold]
	fn byte_argument_error(&self, argument: Value, arg: u8) -> Error {
		if let Some(value) = IntValue::of(argument) {
			return err(ErrorKind::IntegerCoercion).with_detail(Detail::NumericArgumentCoerce {
				cause: HostCause::IntegerCoercion,
				arg,
				value,
				to: IntTarget::U8,
			});
		}
		let Some(found) = self.diagnostic_type(argument) else {
			return err(ErrorKind::InvalidCode);
		};
		err(ErrorKind::Type).with_detail(Detail::NumericArgumentNumber {
			cause: HostCause::ExpectedNumber,
			arg,
			found,
		})
	}

	pub(crate) fn push_local_byte(&mut self, receiver: Value, argument: Value) -> Result<()> {
		let Some(byte) = Self::byte_of(argument) else {
			#[cfg(test)]
			if IntValue::of(argument).is_none() {
				tests::observe_rejection(self, receiver, argument);
			}
			return Err(self.byte_argument_error(argument, 1));
		};
		let Value::Heap(handle) = receiver else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::Bytes(bytes) = self.mutable(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		if bytes.len() < bytes.capacity() {
			bytes.try_push(byte)?;
			#[cfg(test)]
			tests::observe_push(self, receiver, true);
			return Ok(());
		}
		// Reserve the charged capacity explicitly so a failed check cannot change the leaf.
		let capacity = bytes
			.len()
			.checked_mul(2)
			.ok_or_else(|| err(ErrorKind::Overflow))?
			.max(8); // Rune Vec<u8> minimum nonzero capacity.
		let total = self.replacement_bytes(handle, capacity);
		#[cfg(test)]
		if total.is_err() {
			// The drivers release all owners while unwinding the failure.
			tests::observe_push(self, receiver, false);
		}
		let total = total?;
		let Payload::Bytes(bytes) = self.mutable(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		bytes.try_reserve_exact(capacity - bytes.len())?;
		bytes.try_push(byte)?;
		self.entry_mut(handle)?.set_charged_bytes(capacity);
		self.bytes = total;
		#[cfg(test)]
		tests::observe_push(self, receiver, true);
		Ok(())
	}

	/// Stock copies the live slice, even if the source has spare capacity.
	#[cfg(test)]
	pub(crate) fn clone_local_bytes(&mut self, source: Value) -> Result<Value> {
		let payload = self.copy_byte_leaf(source)?;
		let result = self.admit(payload)?;
		#[cfg(test)]
		tests::observe(self, result);
		Ok(result)
	}

	pub(crate) fn local_bytes(&self, value: Value) -> Result<&Vec<u8>> {
		let Value::Heap(handle) = value else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::Bytes(bytes) = self.payload(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		#[cfg(test)]
		tests::observe_read(self, handle, bytes.len());
		Ok(bytes)
	}
}

#[cfg(test)]
mod tests;

impl Store {
	/// Native argument conversion checks the receiver before explicit arguments.
	#[cold]
	#[inline(never)]
	pub(crate) fn byte_method(
		&mut self,
		method: crate::function::methods::ByteMethod,
		args: &[Value],
	) -> Result<Value> {
		use crate::function::methods::ByteMethod as M;
		if args.len() != method.arity() as usize || self.tag(args[0])? != Type::Bytes {
			return Err(err(ErrorKind::InvalidCode));
		}
		let receiver = args[0];
		let access = match method {
			M::First | M::Last | M::AsVec | M::Capacity => MovedAccess::Read,
			M::IntoVec => MovedAccess::Take,
			M::Clear
			| M::Extend
			| M::ExtendStr
			| M::Reserve
			| M::ReserveExact
			| M::ShrinkToFit
			| M::Pop
			| M::Insert
			| M::Remove => MovedAccess::Write,
			_ => return Err(err(ErrorKind::InvalidCode)),
		};
		self.argument(receiver, 0, access)?;
		match method {
			M::Clear => {
				self.clear_local_bytes(receiver)?;
				Ok(Value::Unit)
			}
			M::Capacity => Ok(Value::U64(self.local_bytes(receiver)?.capacity() as u64)),
			M::First | M::Last => {
				let bytes = self.local_bytes(receiver)?;
				let byte = if method == M::First {
					bytes.first()
				} else {
					bytes.last()
				}
				.copied();
				self.variant(
					Type::Option,
					byte.is_some(),
					byte.map(|b| Value::U64(u64::from(b))),
				)
			}
			M::AsVec | M::IntoVec => {
				let bytes = self.local_bytes(receiver)?;
				let charge = bytes
					.len()
					.checked_mul(size_of::<Value>())
					.filter(|&n| n <= isize::MAX as usize)
					.ok_or_else(|| {
						err(ErrorKind::Allocation).with_detail(Detail::CapacityOverflow)
					})?;
				self.admission_room(charge)?;
				let mut values = Vec::try_with_capacity(bytes.len())?;
				for &byte in bytes {
					values.try_push(Value::U64(u64::from(byte)))?;
				}
				let value = self.admit(Payload::List {
					tag: Type::Vec,
					values,
				})?;
				if method == M::IntoVec {
					if let Err(error) = self.invalidate(receiver) {
						self.release(value)?;
						return Err(error);
					}
				}
				Ok(value)
			}
			M::Extend => {
				self.bytes_argument(receiver, args[1])?;
				self.resize_bytes(receiver, method, 0, Some(args[1]))
			}
			M::ExtendStr => {
				self.string_argument(args[1], MovedAccess::Read)?;
				self.resize_bytes(receiver, method, 0, Some(args[1]))
			}
			M::Reserve | M::ReserveExact => {
				self.resize_bytes(receiver, method, self.usize_argument(args[1], 1)?, None)
			}
			M::ShrinkToFit => self.resize_bytes(receiver, method, 0, None),
			M::Pop | M::Insert | M::Remove => self.byte_shift(method, args),
			_ => Err(err(ErrorKind::InvalidCode)),
		}
	}

	/// `pop`, `insert` and `remove` of a byte string whose access is checked.
	pub(super) fn byte_shift(
		&mut self,
		method: crate::function::methods::ByteMethod,
		args: &[Value],
	) -> Result<Value> {
		use crate::function::methods::ByteMethod as M;
		let receiver = args[0];
		if method == M::Pop {
			let last = self.local_bytes(receiver)?.last().copied();
			let result = self.variant(
				Type::Option,
				last.is_some(),
				last.map(|byte| Value::U64(u64::from(byte))),
			)?;
			self.local_bytes_mut(receiver)?.pop();
			return Ok(result);
		}
		let index = self.usize_argument(args[1], 1)?;
		let inserted = match method {
			M::Insert => {
				Some(Self::byte_of(args[2]).ok_or_else(|| self.byte_argument_error(args[2], 2))?)
			}
			_ => None,
		};
		let length = self.local_bytes(receiver)?.len();
		if index > length || (inserted.is_none() && index == length) {
			return Err(
				err(ErrorKind::IndexOutOfBounds).with_detail(Detail::OutOfRange { index, length })
			);
		}
		let Some(byte) = inserted else {
			let byte = self.local_bytes_mut(receiver)?.remove(index);
			return Ok(Value::U64(u64::from(byte)));
		};
		// `push_local_byte` is inlined as long as this is its only caller.
		self.push_byte_or_type_error(receiver, Value::U64(u64::from(byte)))?;
		self.local_bytes_mut(receiver)?[index..].rotate_right(1);
		Ok(Value::Unit)
	}

	/// The byte string that `extend` appends, type-checked before its access.
	fn bytes_argument(&mut self, receiver: Value, argument: Value) -> Result<()> {
		if self.tag(argument).ok() != Some(Type::Bytes) {
			let found = self
				.diagnostic_type(argument)
				.ok_or_else(|| err(ErrorKind::InvalidCode))?;
			return Err(
				err(ErrorKind::Type).with_detail(Detail::NumericArgumentType {
					cause: HostCause::ExpectedType,
					arg: 1,
					expected: TypeName::Bytes,
					found,
				}),
			);
		}
		if argument == receiver {
			return Err(
				err(ErrorKind::AccessConflict).with_detail(Detail::ExclusiveArgument {
					access: MovedAccess::Read,
					arg: 1,
				}),
			);
		}
		self.argument(argument, 1, MovedAccess::Read)
	}

	fn resize_bytes(
		&mut self,
		receiver: Value,
		method: crate::function::methods::ByteMethod,
		extra: usize,
		added: Option<Value>,
	) -> Result<Value> {
		use crate::function::methods::ByteMethod as M;
		let Value::Heap(handle) = receiver else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let bytes = self.local_bytes(receiver)?;
		let suffix = match added {
			Some(value) if method == M::Extend => self.local_bytes(value)?.as_slice(),
			Some(value) => self.text(value)?.as_bytes(),
			None => &[],
		};
		let overflow = || err(ErrorKind::Allocation).with_detail(Detail::CapacityOverflow);
		let need = bytes
			.len()
			.checked_add(extra)
			.and_then(|n| n.checked_add(suffix.len()))
			.filter(|&n| n <= isize::MAX as usize)
			.ok_or_else(overflow)?;
		let capacity = match method {
			M::ShrinkToFit => need,
			_ if need <= bytes.capacity() => bytes.capacity(),
			M::ReserveExact => need,
			_ => need.max(bytes.capacity() * 2).max(8),
		};
		if capacity > isize::MAX as usize {
			return Err(overflow());
		}
		if capacity == bytes.capacity() {
			if !suffix.is_empty() {
				// Both handles and access modes are checked above. The two values
				// occupy distinct slots, and the suffix fits without growing the buffer.
				let Some(Value::Heap(source)) = added else {
					return Err(err(ErrorKind::InvalidCode));
				};
				let [dst, src] = self
					.slots
					.get_disjoint_mut([handle.slot as usize, source.slot as usize])
					.map_err(|_| err(ErrorKind::InvalidCode))?;
				let Some(Payload::Bytes(bytes)) =
					dst.entry.as_mut().and_then(|e| e.payload.as_mut())
				else {
					return Err(err(ErrorKind::InvalidCode));
				};
				let suffix = match src.entry.as_ref().and_then(|e| e.payload.as_ref()) {
					Some(Payload::String(text)) => text.as_bytes(),
					Some(Payload::Bytes(bytes)) => bytes.as_slice(),
					_ => return Err(err(ErrorKind::InvalidCode)),
				};
				bytes.try_extend_from_slice(suffix)?;
			}
			return Ok(Value::Unit);
		}
		// Stage the new backing before changing any shared handle or its charge.
		buffer_size(capacity)?;
		let total = self.replacement_bytes(handle, capacity)?;
		let mut replacement =
			Vec::try_with_capacity(capacity).map_err(|_| buffer_failed(capacity))?;
		replacement.try_extend_from_slice(bytes)?;
		replacement.try_extend_from_slice(suffix)?;
		*self.local_bytes_mut(receiver)? = replacement;
		self.entry_mut(handle)?.set_charged_bytes(capacity);
		self.bytes = total;
		Ok(Value::Unit)
	}
}

impl Store {
	pub(super) fn admit_bytes(&mut self, bytes: Vec<u8>) -> Result<Value> {
		let value = self.admit(Payload::Bytes(bytes))?;
		self.byte_mark = true;
		Ok(value)
	}

	// Walk retained edges, including iterator parents. Reading the retained
	// tag directly also covers moved values without borrowing their contents.
	#[cold]
	#[inline(never)]
	pub(crate) fn reject_byte_arguments(&self, args: impl Iterator<Item = Value>) -> Result<()> {
		use crate::alloc::HashSet;
		let mut visited = HashSet::new();
		let mut pending = Vec::new();
		let discover = |value: Value,
		                visited: &mut HashSet<Handle>,
		                pending: &mut Vec<Handle>|
		 -> Result<()> {
			if let Value::Heap(handle) = value {
				if visited.try_insert(handle)? {
					pending.try_push(handle)?;
				}
			}
			Ok(())
		};
		for value in args {
			discover(value, &mut visited, &mut pending)?;
		}
		while let Some(handle) = pending.pop() {
			let payload = self
				.entry(handle)?
				.payload
				.as_ref()
				.ok_or_else(|| err(ErrorKind::InvalidHandle))?;
			if payload.tag() == Type::Bytes {
				return Err(Error::refused(super::super::error::Refusal::Entry));
			}
			for child in payload.admission_children() {
				discover(child, &mut visited, &mut pending)?;
			}
		}
		Ok(())
	}
}

/// Allocators hand out whole blocks of at least this size, so a request that
/// cannot be rounded up to one fails without an attempt. The store's limit
/// comes after this, and the allocator's own failure last.
const BLOCK: usize = 2 * size_of::<usize>();

impl Store {
	/// The first argument of a native function: its type, then its access.
	fn typed_argument(&mut self, value: Value, expected: Type, access: MovedAccess) -> Result<()> {
		if !matches!(value, Value::Heap(_)) || self.tag(value)? != expected {
			let found = self
				.diagnostic_type(value)
				.ok_or_else(|| err(ErrorKind::InvalidCode))?;
			return Err(
				err(ErrorKind::Type).with_detail(Detail::NumericArgumentType {
					cause: HostCause::ExpectedType,
					arg: 0,
					expected: TypeName::from_type(expected),
					found,
				}),
			);
		}
		self.argument(value, 0, access)
	}

	#[cold]
	#[inline(never)]
	pub(crate) fn bytes_with_capacity(&mut self, capacity: Option<Value>) -> Result<Value> {
		let capacity = match capacity {
			Some(value) => self.usize_argument(value, 0)?,
			None => 0,
		};
		if capacity > isize::MAX as usize {
			return Err(err(ErrorKind::Allocation).with_detail(Detail::CapacityOverflow));
		}
		buffer_size(capacity)?;
		self.admission_room(capacity)?;
		let bytes = Vec::try_with_capacity(capacity).map_err(|_| buffer_failed(capacity))?;
		self.admit_bytes(bytes)
	}

	#[cold]
	#[inline(never)]
	pub(crate) fn bytes_from_vec(&mut self, source: Value) -> Result<Value> {
		self.typed_argument(source, Type::Vec, MovedAccess::Take)?;
		// Every name of the vector loses it, also when an element is refused.
		let taken = self.take_capture(source)?;
		let result = self.bytes_of(taken);
		match (result, self.release(taken)) {
			(Ok(value), Ok(())) => Ok(value),
			(Ok(value), Err(error)) => {
				let _ = self.release(value);
				Err(error)
			}
			(Err(error), _) => Err(error),
		}
	}

	fn bytes_of(&mut self, source: Value) -> Result<Value> {
		let Value::Heap(handle) = source else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Payload::List { values, .. } = self.payload(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		self.admission_room(values.len())?;
		let mut bytes = Vec::try_with_capacity(values.len())?;
		for &value in values {
			let integer = IntValue::of(value).ok_or_else(|| match self.diagnostic_type(value) {
				Some(found) => err(ErrorKind::Type).with_detail(Detail::NumericArgumentNumber {
					cause: HostCause::ExpectedNumber,
					arg: 0,
					found,
				}),
				None => err(ErrorKind::InvalidCode),
			})?;
			bytes.try_push(u8::try_from(integer.wide()).map_err(|_| {
				err(ErrorKind::IntegerCoercion).with_detail(Detail::NumericArgumentCoerce {
					cause: HostCause::IntegerCoercion,
					arg: 0,
					value: integer,
					to: IntTarget::U8,
				})
			})?)?;
		}
		self.admit_bytes(bytes)
	}

	#[cold]
	#[inline(never)]
	pub(crate) fn string_as_bytes(&mut self, source: Value) -> Result<Value> {
		self.typed_argument(source, Type::String, MovedAccess::Read)?;
		let mut copy = self.byte_copy_buffer(self.text(source)?.len())?;
		copy.try_extend_from_slice(self.text(source)?.as_bytes())?;
		self.admit_bytes(copy)
	}

	#[cold]
	#[inline(never)]
	pub(crate) fn string_from_utf8(&mut self, source: Value) -> Result<Value> {
		self.typed_argument(source, Type::Bytes, MovedAccess::Read)?;
		let text = core::str::from_utf8(self.local_bytes(source)?).ok();
		let success = text.is_some();
		let child = match text {
			Some(text) => {
				self.admission_room(text.len())?;
				self.string_owned(String::try_from(text)?)?
			}
			None => self.utf8_error()?,
		};
		let result = self.variant(Type::Result, success, Some(child));
		match (result, self.release(child)) {
			(Ok(result), Ok(())) => Ok(result),
			(Ok(result), Err(error)) => {
				let _ = self.release(result);
				Err(error)
			}
			(Err(error), _) => Err(error),
		}
	}

	#[cold]
	#[inline(never)]
	pub(super) fn utf8_error(&mut self) -> Result<Value> {
		let error = HostValue::from_parse_error(ParseError::Utf8 { taken: false });
		self.host_room(error.bytes, 1)?;
		let nominal = super::super::nominal::intern(
			crate::alloc::string::FromUtf8Error::HASH.into_inner(),
			super::formatting::UTF8_ERROR,
		)?;
		self.admit(Payload::Host {
			tag: Type::Host(nominal),
			value: Box::try_new(error).map_err(crate::alloc::Error::from)?,
		})
	}

	#[cold]
	#[inline(never)]
	pub(super) fn utf8_error_taken(&self, handle: Handle) -> Result<bool> {
		match self.payload(handle)? {
			Payload::Host { value, .. } => match value.parse_error() {
				Some(ParseError::Utf8 { taken }) => Ok(*taken),
				_ => Err(err(ErrorKind::InvalidCode)),
			},
			_ => Err(err(ErrorKind::InvalidCode)),
		}
	}

	/// Marks the error as taken for all its names. A second take is an error.
	#[cold]
	#[inline(never)]
	pub(super) fn take_utf8_error(&mut self, handle: Handle) -> Result<()> {
		let Payload::Host { value, .. } = self.mutable(handle)? else {
			return Err(err(ErrorKind::InvalidCode));
		};
		let Some(ParseError::Utf8 { taken }) = value.parse_error_mut() else {
			return Err(err(ErrorKind::InvalidCode));
		};
		if core::mem::replace(taken, true) {
			return Err(err(ErrorKind::AccessConflict).with_detail(Detail::Moved {
				access: MovedAccess::Take,
			}));
		}
		Ok(())
	}
}
