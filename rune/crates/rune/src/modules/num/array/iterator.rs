use crate as rune;
use crate::alloc::Vec;
use crate::packed_array::{reduce, Array, Element, Kind};
use crate::runtime::{Function, Inline, Shared, TypeHash, Value, VmError};
use crate::{ContextError, Module};

pub(super) fn install(module: &mut Module) -> Result<(), ContextError> {
	module.ty::<ArrayIter>()?;
	module.function_meta(iter)?;
	module.function_meta(zip)?;
	module.function_meta(map)?;
	module.function_meta(sum)?;
	module.function_meta(sum_if)?;
	module.function_meta(collect)?;
	Ok(())
}

/// Exact-length iteration over one or two packed f64 arrays.
/// Each operation consumes the iterator. Only sum, sum_if and collect run its stages.
#[derive(crate::Any)]
#[rune(item = ::std::num, dismantle)]
pub(crate) struct ArrayIter {
	left: Shared<Array>,
	right: Option<Shared<Array>>,
	stages: Vec<Function>,
}

#[cfg(feature = "execution")]
pub(crate) const ITER_HASH: crate::Hash = ArrayIter::HASH;

impl crate::runtime::Dismantle for ArrayIter {
	fn dismantle(&mut self, out: &mut crate::runtime::Handover<'_>) {
		out.consume_all(self.stages.iter_mut());
	}
}

pub(crate) const RECEIVER: &str = "Array.iter requires an f64 receiver";
pub(crate) const PLAIN: &str = "ArrayIter.zip requires an unmapped, unzipped receiver";
pub(crate) const OTHER: &str = "ArrayIter.zip requires an Array or an unmapped, unzipped ArrayIter";
pub(crate) const ARGUMENT: &str = "ArrayIter.zip requires an f64 argument";
pub(crate) const LENGTH: &str = "ArrayIter.zip requires equal lengths";
pub(crate) const PAIR: &str = "ArrayIter.zip requires a map before sum or collect";
pub(crate) const RESULT: &str = "ArrayIter.map must return an f64";

/// Keep a shared handle. Changes to the array remain visible until the terminal runs.
#[rune::function(instance)]
fn iter(left: Shared<Array>) -> Result<ArrayIter, VmError> {
	input(&*left.borrow_ref()?, RECEIVER)?;
	Ok(ArrayIter {
		left,
		right: None,
		stages: Vec::new(),
	})
}

fn input<'a>(array: &'a Array, message: &'static str) -> Result<&'a [f64], VmError> {
	array
		.reduction_input(false)
		.map_err(|_| VmError::panic(message))
}

impl ArrayIter {
	fn plain(&self) -> bool {
		self.stages.is_empty() && self.right.is_none()
	}

	fn visit(&self, mut push: impl FnMut(f64) -> Result<(), VmError>) -> Result<(), VmError> {
		if self.right.is_some() && self.stages.is_empty() {
			return Err(VmError::panic(PAIR));
		}
		let left = self.left.borrow_ref()?;
		let right = self.right.as_ref().map(Shared::borrow_ref).transpose()?;
		let x = input(&left, RECEIVER)?;
		let y = right.as_ref().map(|r| input(r, ARGUMENT)).transpose()?;
		for (i, &a) in x.iter().enumerate() {
			crate::runtime::budget::permit()?;
			let mut value = a;
			for (j, stage) in self.stages.iter().enumerate() {
				let result = match (j, y) {
					(0, Some(b)) => stage.call::<Value>(((a, b[i]),))?,
					_ => stage.call::<Value>((value,))?,
				};
				let Some(Inline::Float(v)) = result.as_inline() else {
					return Err(VmError::panic(RESULT));
				};
				value = *v;
			}
			push(value)?;
		}
		Ok(())
	}
}

/// Pair two plain inputs of equal length. The first map receives one tuple.
#[rune::function(instance)]
fn zip(mut this: ArrayIter, other: Value) -> Result<ArrayIter, VmError> {
	if !this.plain() {
		return Err(VmError::panic(PLAIN));
	}
	let right = match other.type_hash() {
		Array::HASH => other.into_shared::<Array>()?,
		ArrayIter::HASH => {
			let it = other.downcast::<ArrayIter>()?;
			if !it.plain() {
				return Err(VmError::panic(OTHER));
			}
			it.left
		}
		_ => return Err(VmError::panic(OTHER)),
	};
	{
		let y = right.borrow_ref()?;
		if input(&y, ARGUMENT)?.len() != this.left.borrow_ref()?.len() {
			return Err(VmError::panic(LENGTH));
		}
	}
	this.right = Some(right);
	Ok(this)
}

/// Append a stage returning an f64. Stages run in order on each row.
#[rune::function(instance)]
fn map(mut this: ArrayIter, stage: Function) -> Result<ArrayIter, VmError> {
	this.stages.try_push(stage)?;
	Ok(this)
}

/// Sum the mapped rows in the same eight-lane chunk order as Array.sum.
#[rune::function(instance)]
fn sum(this: ArrayIter) -> Result<f64, VmError> {
	let mut tree = reduce::Tree::new();
	let mut lanes = [-0.0; 8];
	let mut row = 0;
	this.visit(|v| {
		lanes[row % 8] += v;
		row += 1;
		if row == reduce::CHUNK {
			tree.push(reduce::finish(lanes));
			lanes = [-0.0; 8];
			row = 0;
		}
		Ok(())
	})?;
	if row != 0 {
		tree.push(reduce::finish(lanes));
	}
	Ok(tree.result())
}

/// Sum values for which the predicate returns true. It must return a bool.
/// Stages and predicate run in row order, with the inputs borrowed for reading.
/// A zipped pair requires a map first. Rejected rows keep their positions in
/// the eight-lane sum tree. No matches gives +0.0. Otherwise the sign of zero
/// is preserved and NaN payloads are unspecified. A native comparison may
/// share helpers under the same participant limit as Array.sum.
#[rune::function(instance)]
fn sum_if(this: ArrayIter, p: Function) -> Result<f64, VmError> {
	let mut tree = reduce::Tree::new();
	let mut lanes = [-0.; 8];
	let mut row = 0;
	let mut any = false;
	this.visit(|v| {
		let result = p.call::<Value>((v,))?;
		let Some(Inline::Bool(keep)) = result.as_inline() else {
			return Err(VmError::panic(
				"ArrayIter.sum_if predicate must return a bool",
			));
		};
		if *keep {
			lanes[row % 8] += v;
			any = true;
		}
		row += 1;
		if row == reduce::CHUNK {
			tree.push(reduce::finish(lanes));
			lanes = [-0.; 8];
			row = 0;
		}
		Ok(())
	})?;
	if row != 0 {
		tree.push(reduce::finish(lanes));
	}
	Ok(if any { tree.result() } else { 0. })
}

/// Collect mapped rows into an independent packed f64 array.
#[rune::function(instance)]
fn collect(this: ArrayIter) -> Result<Array, VmError> {
	if this.right.is_some() && this.stages.is_empty() {
		return Err(VmError::panic(PAIR));
	}
	let mut out =
		Array::reserve(Kind::F64, this.left.borrow_ref()?.len()).map_err(VmError::panic)?;
	this.visit(|v| {
		out.append(Some(Element::F64(v)))
			.expect("reserved one slot per row");
		Ok(())
	})?;
	Ok(out)
}

#[cfg(test)]
pub(crate) mod tests;
