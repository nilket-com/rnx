use crate as rune;
use crate::packed_array::{Array, Element, Kind, SetError};
use crate::runtime::{Inline, Value, Vec, VmError, VmErrorKind};
use crate::{ContextError, Module};

pub(super) fn install(module: &mut Module) -> Result<(), ContextError> {
	module.ty::<Array>()?;
	module.function_meta(from_i64_vec)?;
	module.function_meta(from_f64_vec)?;
	module.function_meta(from_bool_vec)?;
	module.function_meta(len)?;
	module.function_meta(index_get)?;
	module.function_meta(index_set)?;
	module.function_meta(to_vec)?;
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
