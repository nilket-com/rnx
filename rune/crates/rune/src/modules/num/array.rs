use crate as rune;
use crate::packed_array::{Array, Element, Kind, SetError};
use crate::runtime::{Inline, Value, Vec, VmError, VmErrorKind};
use crate::{ContextError, Module};

pub(crate) mod iterator;

pub(super) fn install(module: &mut Module) -> Result<(), ContextError> {
	#[cfg(feature = "execution")]
	{
		module.iter |= crate::function::iter::marker::COLLECTION;
	}
	module.ty::<Array>()?;
	module.function_meta(from_i64_vec)?;
	module.function_meta(from_f64_vec)?;
	module.function_meta(from_bool_vec)?;
	module.function_meta(filled)?;
	module.function_meta(len)?;
	module.function_meta(sum)?;
	module.function_meta(dot)?;
	module.function_meta(index_get)?;
	module.function_meta(index_set)?;
	module.function_meta(to_vec)?;
	iterator::install(module)?;
	Ok(())
}

fn pack(input: &Vec, kind: Kind) -> Result<Array, VmError> {
	let mut array = Array::reserve(kind, input.len()).map_err(VmError::panic)?;
	for value in input.iter() {
		let element = match value.as_inline() {
			Some(Inline::Signed(x)) => Some(Element::I64(*x)),
			Some(Inline::Float(x)) => Some(Element::F64(*x)),
			Some(Inline::Bool(x)) => Some(Element::Bool(*x)),
			_ => None,
		};
		array.append(element).map_err(|index| {
			VmError::panic(crate::rust_alloc::format!(
				"wrong array element at index {index}"
			))
		})?;
	}
	Ok(array)
}

#[rune::function(free, path = Array::from_i64_vec)]
fn from_i64_vec(input: &Vec) -> Result<Array, VmError> {
	pack(input, Kind::I64)
}

#[rune::function(free, path = Array::from_f64_vec)]
fn from_f64_vec(input: &Vec) -> Result<Array, VmError> {
	pack(input, Kind::F64)
}

#[rune::function(free, path = Array::from_bool_vec)]
fn from_bool_vec(input: &Vec) -> Result<Array, VmError> {
	pack(input, Kind::Bool)
}

/// Allocate a packed array and initialize every element to the given scalar.
#[rune::function(free, path = Array::filled)]
fn filled(len: usize, value: Value) -> Result<Array, VmError> {
	let element = match value.as_inline() {
		Some(Inline::Signed(x)) => Element::I64(*x),
		Some(Inline::Float(x)) => Element::F64(*x),
		Some(Inline::Bool(x)) => Element::Bool(*x),
		_ => {
			return Err(VmError::new(VmErrorKind::ExpectedArrayFill {
				actual: value.type_info(),
			}))
		}
	};
	let kind = element.kind();
	kind.fill_bytes(len).map_err(VmError::new)?;
	let mut array = Array::reserve(kind, len).map_err(VmError::panic)?;
	array
		.fill_to(len, element)
		.expect("reserved array for fill");
	Ok(array)
}

#[rune::function(instance)]
fn len(array: &Array) -> usize {
	array.len()
}

fn scalar(value: Element) -> Value {
	match value {
		Element::I64(n) => Value::from(n),
		Element::F64(n) => Value::from(n),
		Element::Bool(b) => Value::from(b),
	}
}

#[rune::function(instance, protocol = INDEX_GET)]
fn index_get(array: &Array, index: usize) -> Result<Value, VmError> {
	array.element(index).map(scalar).ok_or_else(|| {
		VmError::new(VmErrorKind::OutOfRange {
			index: index.into(),
			length: array.len().into(),
		})
	})
}

#[rune::function(instance, protocol = INDEX_SET)]
fn index_set(array: &mut Array, index: usize, value: Value) -> Result<(), VmError> {
	let element = match value.as_inline() {
		Some(Inline::Signed(x)) => Some(Element::I64(*x)),
		Some(Inline::Float(x)) => Some(Element::F64(*x)),
		Some(Inline::Bool(x)) => Some(Element::Bool(*x)),
		_ => None,
	};

	array
		.set_element(index, element)
		.map_err(|error| match error {
			SetError::OutOfRange { length } => VmError::new(VmErrorKind::OutOfRange {
				index: index.into(),
				length: length.into(),
			}),
			SetError::WrongKind(Kind::I64) => VmError::expected::<i64>(value.type_info()),
			SetError::WrongKind(Kind::F64) => VmError::expected::<f64>(value.type_info()),
			SetError::WrongKind(Kind::Bool) => VmError::expected::<bool>(value.type_info()),
		})
}

#[rune::function(instance)]
fn to_vec(array: &Array) -> Result<Vec, VmError> {
	let mut result = Vec::with_capacity(array.len())?;
	for i in 0..array.len() {
		result.push(scalar(array.element(i).expect("valid array index")))?;
	}
	Ok(result)
}

/// Sum the elements of an `f64` array. Other array kinds raise an error.
///
/// Arithmetic rounds to binary64 after every operation, to nearest with
/// ties to even and gradual underflow. Each consecutive chunk of up to 4096
/// terms starts eight accumulators at `-0.0`. Term `j` within the chunk adds
/// to accumulator `j % 8` in input order. The chunk returns
/// `((a0 + a1) + (a2 + a3)) + ((a4 + a5) + (a6 + a7))`.
/// A single chunk gives the result. For multiple chunks, split off the
/// largest power of two strictly below the chunk count, reduce both parts
/// recursively and add their results, left first. Empty input gives `+0.0`.
/// NaN results are equivalent regardless of payload.
///
/// Cancellation can change more than the last bit. For example, summing
/// `[1e16, 1.0, -1e16, 1.0]` gives `0.0` here and `1.0` in a left-to-right loop.
/// Write a loop when you need source order.
/// Large arrays may use several threads with the same arithmetic order.
#[rune::function(instance)]
fn sum(array: &Array) -> Result<f64, VmError> {
	let x = array.reduction_input(false).map_err(VmError::panic)?;
	crate::packed_array::reduce::dispatch(x, None, &mut x.len(), true)
		.map_err(VmError::panic)
		.map(|result| result.expect("full budget"))
}

/// Multiply corresponding elements and sum the separately rounded products.
/// Multiplication and addition never fuse. Both arrays must contain `f64`
/// values and have equal lengths. An array can be paired with itself.
///
/// Arithmetic rounds to binary64 after every operation, to nearest with
/// ties to even and gradual underflow. Each consecutive chunk of up to 4096
/// terms starts eight accumulators at `-0.0`. Term `j` within the chunk adds
/// to accumulator `j % 8` in input order. The chunk returns
/// `((a0 + a1) + (a2 + a3)) + ((a4 + a5) + (a6 + a7))`.
/// A single chunk gives the result. For multiple chunks, split off the
/// largest power of two strictly below the chunk count, reduce both parts
/// recursively and add their results, left first. Empty input gives `+0.0`.
/// NaN results are equivalent regardless of payload.
///
/// Cancellation can change more than the last bit. For example, the dot product
/// of `[1e16, 1.0, -1e16, 1.0]` and four `1.0` values gives `0.0` here and
/// `1.0` in a left-to-right loop.
/// Write a loop when you need source order.
/// Large arrays may use several threads with the same arithmetic order.
#[rune::function(instance)]
fn dot(array: &Array, other: Value) -> Result<f64, VmError> {
	let x = array.reduction_input(true).map_err(VmError::panic)?;
	let other = other
		.borrow_ref::<Array>()
		.map_err(|_| VmError::panic(crate::packed_array::reduce::DOT_ARGUMENT))?;
	let y = other.dot_input(x.len()).map_err(VmError::panic)?;
	crate::packed_array::reduce::dispatch(x, Some(y), &mut x.len(), true)
		.map_err(VmError::panic)
		.map(|result| result.expect("full budget"))
}

#[cfg(test)]
#[test]
fn filled_floats_keep_their_bits_through_index_and_unpack() {
	let context = crate::Context::with_default_modules().unwrap();
	let source = r#"
pub fn main(value) {
	let a = std::num::Array::filled(9, value);
	([a[0],a[1],a[2],a[3],a[4],a[5],a[6],a[7],a[8]], a.to_vec())
}
"#;
	for bits in [(-0.0f64).to_bits(), 0x7ff8_0000_0000_0042] {
		let (indexed, unpacked): (Vec, Vec) =
			crate::tests::run(&context, source, (f64::from_bits(bits),), false).unwrap();
		for buffer in [indexed, unpacked] {
			assert_eq!(buffer.len(), 9);
			for value in buffer.iter() {
				assert!(matches!(value.as_inline(), Some(Inline::Float(x)) if x.to_bits() == bits));
			}
		}
	}
}
