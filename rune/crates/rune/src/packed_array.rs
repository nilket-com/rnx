//! Owned primitive storage shared by column results and the standard numeric Array.
use crate as rune;
use crate::rust_alloc::vec::Vec;

/// Owned initialized primitive buffers. Boolean padding bits are zero.
#[derive(Debug)]
pub enum ColumnValues {
	/// Signed integers.
	I64(Vec<i64>),
	/// Binary64 floats.
	F64(Vec<f64>),
	/// Bits, least significant bit first.
	Bool(Vec<u8>),
}

impl ColumnValues {
	#[cfg(feature = "execution")]
	pub(crate) fn capacity_bytes(&self) -> usize {
		match self {
			Self::I64(v) => v.capacity() * 8,
			Self::F64(v) => v.capacity() * 8,
			Self::Bool(v) => v.capacity(),
		}
	}
}

#[derive(Clone, Copy)]
pub(crate) enum Element {
	I64(i64),
	F64(f64),
	Bool(bool),
}

impl Element {
	pub(crate) fn kind(self) -> Kind {
		match self {
			Self::I64(_) => Kind::I64,
			Self::F64(_) => Kind::F64,
			Self::Bool(_) => Kind::Bool,
		}
	}
}

#[derive(Clone, Copy)]
pub(crate) enum Kind {
	I64,
	F64,
	Bool,
}

impl Kind {
	pub(crate) fn bytes(self, n: usize) -> Option<usize> {
		match self {
			Self::I64 | Self::F64 => n.checked_mul(8),
			Self::Bool => Some(n.div_ceil(8)),
		}
	}

	pub(crate) fn fill_bytes(self, n: usize) -> crate::alloc::Result<usize> {
		self.bytes(n)
			.filter(|&bytes| bytes <= isize::MAX as usize)
			.ok_or(crate::alloc::Error::CapacityOverflow)
	}
}

/// Shared views are valid only for the duration of the native invocation.
#[cfg(feature = "native-code")]
#[derive(Clone, Copy)]
pub(crate) enum NumericSlice<'a> {
	Bool(BitSlice<'a>),
	I64(&'a [i64]),
	F64(&'a [f64]),
}

#[cfg(feature = "native-code")]
#[derive(Clone, Copy)]
pub(crate) struct BitSlice<'a> {
	bytes: &'a [u8],
	len: usize,
}

#[cfg(feature = "native-code")]
impl BitSlice<'_> {
	#[cfg(test)]
	pub(crate) fn from_bytes_for_test(bytes: &[u8], len: usize) -> BitSlice<'_> {
		assert_eq!(bytes.len(), len.div_ceil(8));
		BitSlice { bytes, len }
	}

	pub(crate) fn address(self) -> *const u8 {
		self.bytes.as_ptr()
	}

	pub(crate) fn bit(self, index: usize) -> Option<i64> {
		(index < self.len).then(|| i64::from((self.bytes[index / 8] >> (index % 8)) & 1))
	}
}

#[cfg(feature = "native-code")]
impl NumericSlice<'_> {
	pub(crate) fn len(self) -> usize {
		match self {
			Self::I64(v) => v.len(),
			Self::F64(v) => v.len(),
			Self::Bool(view) => view.len,
		}
	}
}
pub(crate) enum SetError {
	OutOfRange { length: usize },
	WrongKind(Kind),
}

/// An owned, homogeneous array initialized from an ordinary numeric vector.
#[derive(crate::Any, Debug)]
#[rune(item = ::std::num)]
pub(crate) struct Array {
	values: ColumnValues,
	len: usize,
}

impl Array {
	pub(crate) fn reserve(
		kind: Kind,
		n: usize,
	) -> Result<Self, crate::rust_alloc::collections::TryReserveError> {
		fn buffer<T>(n: usize) -> Result<Vec<T>, crate::rust_alloc::collections::TryReserveError> {
			let mut v = Vec::new();
			v.try_reserve_exact(n)?;
			#[cfg(feature = "execution")]
			crate::experimental_column_primitives::advise_huge_capacity(&mut v);
			Ok(v)
		}
		let values = match kind {
			Kind::I64 => ColumnValues::I64(buffer(n)?),
			Kind::F64 => ColumnValues::F64(buffer(n)?),
			Kind::Bool => ColumnValues::Bool(buffer(n.div_ceil(8))?),
		};
		Ok(Self { values, len: 0 })
	}

	#[cfg(feature = "execution")]
	pub(crate) fn capacity_bytes(&self) -> usize {
		self.values.capacity_bytes()
	}
	pub(crate) fn len(&self) -> usize {
		self.len
	}

	/// Extend a private, reserved array through `end` without reallocating.
	pub(crate) fn fill_to(&mut self, end: usize, value: Element) -> Option<()> {
		if end < self.len {
			return None;
		}
		match (&mut self.values, value) {
			(ColumnValues::I64(values), Element::I64(value)) if end <= values.capacity() => {
				values.resize(end, value);
			}
			(ColumnValues::F64(values), Element::F64(value)) if end <= values.capacity() => {
				values.resize(end, value);
			}
			(ColumnValues::Bool(bytes), Element::Bool(value))
				if end.div_ceil(8) <= bytes.capacity() =>
			{
				let fill = if value { u8::MAX } else { 0 };
				if !self.len.is_multiple_of(8) {
					bytes[self.len / 8] |= fill << (self.len % 8);
				}
				bytes.resize(end.div_ceil(8), fill);
				if !end.is_multiple_of(8) {
					bytes[end / 8] &= (1 << (end % 8)) - 1;
				}
			}
			_ => return None,
		}
		self.len = end;
		Some(())
	}

	// Only called while filling previously reserved, unpublished storage.
	pub(crate) fn append(&mut self, value: Option<Element>) -> Result<(), usize> {
		match (&mut self.values, value) {
			(ColumnValues::I64(v), Some(Element::I64(x))) if v.len() < v.capacity() => v.push(x),
			(ColumnValues::F64(v), Some(Element::F64(x))) if v.len() < v.capacity() => v.push(x),
			(ColumnValues::Bool(v), Some(Element::Bool(x))) => {
				if self.len.is_multiple_of(8) {
					if v.len() == v.capacity() {
						return Err(self.len);
					}
					v.push(0);
				}
				if x {
					v[self.len / 8] |= 1 << (self.len % 8);
				}
			}
			_ => return Err(self.len),
		}
		self.len += 1;
		Ok(())
	}

	#[cfg(feature = "native-code")]
	pub(crate) fn numeric_slice(&self) -> Option<NumericSlice<'_>> {
		match &self.values {
			ColumnValues::I64(v) => Some(NumericSlice::I64(v)),
			ColumnValues::F64(v) => Some(NumericSlice::F64(v)),
			ColumnValues::Bool(bytes) => {
				(bytes.len() == self.len.div_ceil(8)).then_some(NumericSlice::Bool(BitSlice {
					bytes,
					len: self.len,
				}))
			}
		}
	}

	#[cfg(feature = "native-code")]
	pub(crate) fn f64_slice_mut(&mut self) -> Option<&mut [f64]> {
		let ColumnValues::F64(values) = &mut self.values else {
			return None;
		};
		Some(values)
	}

	#[cfg(feature = "native-code")]
	pub(crate) fn publish_f64_prefix(&mut self, prefix: &[f64]) -> Option<()> {
		let ColumnValues::F64(values) = &mut self.values else {
			return None;
		};
		values.get_mut(..prefix.len())?.copy_from_slice(prefix);
		Some(())
	}

	#[cfg(feature = "native-code")]
	pub(crate) fn publish_f64_range(&mut self, start: usize, prefix: &[f64]) -> Option<()> {
		let ColumnValues::F64(values) = &mut self.values else {
			return None;
		};
		values
			.get_mut(start..)?
			.get_mut(..prefix.len())?
			.copy_from_slice(prefix);
		Some(())
	}

	pub(crate) fn set_element(
		&mut self,
		index: usize,
		element: Option<Element>,
	) -> Result<(), SetError> {
		if index >= self.len {
			return Err(SetError::OutOfRange { length: self.len });
		}

		match &mut self.values {
			ColumnValues::I64(values) => {
				let Some(Element::I64(value)) = element else {
					return Err(SetError::WrongKind(Kind::I64));
				};
				values[index] = value;
			}
			ColumnValues::F64(values) => {
				let Some(Element::F64(value)) = element else {
					return Err(SetError::WrongKind(Kind::F64));
				};
				values[index] = value;
			}
			ColumnValues::Bool(values) => {
				let Some(Element::Bool(value)) = element else {
					return Err(SetError::WrongKind(Kind::Bool));
				};
				let mask = 1 << (index % 8);
				let byte = &mut values[index / 8];
				*byte = (*byte & !mask) | (u8::from(value) * mask);
			}
		}

		Ok(())
	}

	pub(crate) fn element(&self, i: usize) -> Option<Element> {
		if i >= self.len {
			return None;
		}
		Some(match &self.values {
			ColumnValues::I64(v) => Element::I64(v[i]),
			ColumnValues::F64(v) => Element::F64(v[i]),
			ColumnValues::Bool(v) => Element::Bool(v[i / 8] & (1 << (i % 8)) != 0),
		})
	}
}

#[cfg(test)]
#[test]
fn filled_true_array_keeps_tail_padding_zero() {
	for len in [0, 1, 7, 8, 9, 65_537] {
		let mut array = Array::reserve(Kind::Bool, len).unwrap();
		array.fill_to(len.min(7), Element::Bool(true)).unwrap();
		array.fill_to(len, Element::Bool(true)).unwrap();
		let ColumnValues::Bool(bytes) = array.values else {
			unreachable!()
		};
		assert_eq!(bytes.len(), len.div_ceil(8));
		for bit in 0..bytes.len() * 8 {
			assert_eq!(bytes[bit / 8] & (1 << (bit % 8)) != 0, bit < len);
		}
	}
}

#[cfg(test)]
#[test]
fn boolean_writes_keep_neighbor_and_padding_bits() {
	for len in [7, 8, 9] {
		let mut array = Array::reserve(Kind::Bool, len).unwrap();
		for _ in 0..len {
			array.append(Some(Element::Bool(true))).unwrap();
		}
		for index in 0..len {
			for value in [false, true] {
				array
					.set_element(index, Some(Element::Bool(value)))
					.ok()
					.unwrap();
				let ColumnValues::Bool(bytes) = &array.values else {
					unreachable!()
				};
				for bit in 0..bytes.len() * 8 {
					assert_eq!(
						bytes[bit / 8] & (1 << (bit % 8)) != 0,
						bit < len && (bit != index || value)
					);
				}
			}
		}
	}
}

#[cfg(all(test, feature = "execution"))]
#[test]
fn numeric_array_reservation_preserves_capacity_and_contents() {
	// Miri exercises the same reserve/fill transitions with small buffers.
	let boundary = if cfg!(miri) { 16 } else { 4 * 1024 * 1024 / 8 };
	for len in [boundary - 1, boundary, boundary + 1] {
		for value in [Element::F64(-1.25), Element::I64(-37)] {
			let mut array = Array::reserve(value.kind(), len).unwrap();
			let capacity = array.capacity_bytes();
			assert!(capacity >= len * 8);
			assert_eq!(array.len(), 0);
			assert!(array.element(0).is_none());
			array.fill_to(len, value).unwrap();
			assert_eq!(array.capacity_bytes(), capacity);
			assert_eq!(array.len(), len);
			assert!(array.element(len).is_none());
			match (&array.values, value) {
				(ColumnValues::F64(values), Element::F64(x)) => {
					assert_eq!(values.len(), len);
					assert!(values.iter().all(|&v| v == x));
				}
				(ColumnValues::I64(values), Element::I64(x)) => {
					assert_eq!(values.len(), len);
					assert!(values.iter().all(|&v| v == x));
				}
				_ => unreachable!(),
			}
		}
	}
}

#[cfg(all(test, feature = "execution"))]
#[test]
fn bool_array_reservation_uses_byte_boundaries_and_preserves_padding() {
	let bytes = if cfg!(miri) { 4 } else { 4 * 1024 * 1024 };
	for (len, requested) in [
		(8 * (bytes - 1), bytes - 1),
		(8 * (bytes - 1) + 1, bytes),
		(8 * bytes - 1, bytes),
		(8 * bytes, bytes),
		(8 * bytes + 1, bytes + 1),
	] {
		let mut array = Array::reserve(Kind::Bool, len).unwrap();
		let capacity = array.capacity_bytes();
		assert!(capacity >= requested);
		assert_eq!(array.len(), 0);
		assert!(array.element(0).is_none());
		array.fill_to(len, Element::Bool(true)).unwrap();
		assert_eq!(array.len(), len);
		assert_eq!(array.capacity_bytes(), capacity);
		assert!(matches!(array.element(len - 1), Some(Element::Bool(true))));
		assert!(array.element(len).is_none());
		let ColumnValues::Bool(values) = &array.values else {
			unreachable!()
		};
		assert_eq!(values.len(), requested);
		let (last, full_bytes) = values.split_last().unwrap();
		assert!(full_bytes.iter().all(|&v| v == u8::MAX));
		assert_eq!(*last, u8::MAX >> ((8 - len % 8) % 8));
	}
}

pub(crate) mod reduce;
#[cfg(all(test, feature = "execution"))]
pub(crate) mod reduction_reference;

#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
impl Array {
	pub(crate) fn iter_write(
		&mut self,
		code: crate::experimental_native::boundary::IterCode<'_>,
		x: &[f64],
		y: &[f64],
		c: &[f64; 8],
		width: usize,
		lease: Option<&mut reduce::parallel::Lease<'_>>,
	) -> Result<(), ()> {
		let ColumnValues::F64(v) = &mut self.values else {
			return Err(());
		};
		code.collect(x, y, c, v, width, lease)?;
		self.len = v.len();
		Ok(())
	}
}
