//! Borrowed Arrow columns and owned output transfer for prepared Rune functions.
//!
//! Owned descriptors, code, plans, scratch and bulk output buffers are checked
//! against the host's configured limits and allocated fallibly. The small owner
//! allocations inside Polars' Buffer/SharedStorage conversion and
//! Series::from_arrow use Polars' infallible allocator behavior. Its try_new
//! constructors validate shapes; they do not catch OOM. The process allocation
//! counter is an additional observation, not an OS memory or peak-RSS bound.
#![deny(warnings, clippy::all)]
// Keep the complete Rune Failure without allocating another error wrapper.
#![allow(clippy::result_large_err)]

use polars::prelude as p;
use polars_arrow::array::{Array, BooleanArray, PrimitiveArray};
use polars_arrow::bitmap::Bitmap;
use polars_arrow::datatypes::ArrowDataType;
use rnx::column::{
	self as host, BitSlice, Chunk, ColumnSlice, ColumnType, ColumnValues, Input, Kernel, Options,
};

mod script;
pub(crate) use script::install;

/// A fully constructed Series and its uncommitted work remainder.
pub struct Applied {
	pub series: p::Series,
	pub remaining_work: usize,
}

/// Scalar failures retain their original typed cause and trace.
#[derive(Debug)]
// Boxing can fail while reporting allocation failure; preserve the full Failure by value.
#[allow(clippy::large_enum_variant)]
pub enum Error {
	Invalid(&'static str),
	Memory,
	Engine(String),
	Arrow(p::PolarsError),
	Scalar(host::Error),
}

impl std::fmt::Display for Error {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Invalid(message) => write!(f, "column: {message}"),
			Self::Memory => write!(f, "column: memory allowance exceeded"),
			Self::Engine(message) => f.write_str(message),
			Self::Arrow(error) => error.fmt(f),
			Self::Scalar(error) => error.fmt(f),
		}
	}
}
impl std::error::Error for Error {}

/// Run on the existing joined engine thread. No input is copied or rechunked,
/// and no descriptor or input owner survives the join. The Rust host explicitly
/// supplies work; this function never reads or commits the caller's TLS budget.
pub fn apply(
	kernel: &mut Kernel,
	series: &[&p::Series],
	options: Options,
	canceled: impl FnMut() -> bool + Send,
) -> Result<Applied, Error> {
	kernel.reset_observation();
	crate::engine::run("column_kernel.map", || {
		apply_joined(kernel, series, options, canceled)
	})
	.map_err(|error| Error::Engine(error.to_string()))?
}

fn physical_dtype(ty: ColumnType) -> p::DataType {
	match ty {
		ColumnType::I8 => p::DataType::Int8,
		ColumnType::I16 => p::DataType::Int16,
		ColumnType::I32 => p::DataType::Int32,
		ColumnType::U8 => p::DataType::UInt8,
		ColumnType::U16 => p::DataType::UInt16,
		ColumnType::U32 => p::DataType::UInt32,
		ColumnType::I64 => p::DataType::Int64,
		ColumnType::F64 => p::DataType::Float64,
		ColumnType::Bool => p::DataType::Boolean,
	}
}
fn primitive<'a, T: polars_arrow::types::NativeType>(
	array: &'a dyn Array,
	error: &'static str,
) -> Result<&'a [T], Error> {
	Ok(array
		.as_any()
		.downcast_ref::<PrimitiveArray<T>>()
		.ok_or(Error::Invalid(error))?
		.values()
		.as_slice())
}
fn borrowed_values(ty: ColumnType, array: &dyn Array) -> Result<ColumnSlice<'_>, Error> {
	Ok(match ty {
		ColumnType::I8 => ColumnSlice::I8(primitive::<i8>(array, "i8 chunk")?),
		ColumnType::I16 => ColumnSlice::I16(primitive::<i16>(array, "i16 chunk")?),
		ColumnType::I32 => ColumnSlice::I32(primitive::<i32>(array, "i32 chunk")?),
		ColumnType::U8 => ColumnSlice::U8(primitive::<u8>(array, "u8 chunk")?),
		ColumnType::U16 => ColumnSlice::U16(primitive::<u16>(array, "u16 chunk")?),
		ColumnType::U32 => ColumnSlice::U32(primitive::<u32>(array, "u32 chunk")?),
		ColumnType::I64 => ColumnSlice::I64(primitive::<i64>(array, "i64 chunk")?),
		ColumnType::F64 => ColumnSlice::F64(primitive::<f64>(array, "f64 chunk")?),
		ColumnType::Bool => ColumnSlice::Bool(bits(
			array
				.as_any()
				.downcast_ref::<BooleanArray>()
				.ok_or(Error::Invalid("bool chunk"))?
				.values(),
		)?),
	})
}

fn apply_joined(
	kernel: &mut Kernel,
	series: &[&p::Series],
	mut options: Options,
	canceled: impl FnMut() -> bool,
) -> Result<Applied, Error> {
	if series.len() != kernel.input_types().len() {
		return Err(Error::Invalid("input arity"));
	}
	let mut room = kernel
		.limits()
		.bytes
		.checked_sub(kernel.retained_bytes())
		.and_then(|n| n.checked_sub(options.adapter_bytes))
		.ok_or(Error::Memory)?;
	let before = room;
	let mut all = [Vec::new(), Vec::new(), Vec::new()];
	for (i, (series, ty)) in series.iter().zip(kernel.input_types()).enumerate() {
		let dtype = physical_dtype(*ty);
		if series.dtype() != &dtype {
			return Err(Error::Invalid(
				"physical input dtype differs from signature",
			));
		}
		let count = series.chunks().len();
		if count
			.checked_mul(size_of::<Chunk<'_>>())
			.is_none_or(|n| n > room)
		{
			return Err(Error::Memory);
		}
		all[i].try_reserve_exact(count).map_err(|_| Error::Memory)?;
		room = room
			.checked_sub(
				all[i]
					.capacity()
					.checked_mul(size_of::<Chunk<'_>>())
					.ok_or(Error::Memory)?,
			)
			.ok_or(Error::Memory)?;
		for array in series.chunks() {
			let values = borrowed_values(*ty, array.as_ref())?;
			let validity = array.validity().map(bits).transpose()?;
			all[i].push(Chunk { values, validity });
		}
	}
	options.adapter_bytes = options
		.adapter_bytes
		.checked_add(before - room)
		.ok_or(Error::Memory)?;
	let mut inputs = [Input {
		ty: ColumnType::I64,
		chunks: &[],
	}; 3];
	for (i, ty) in kernel.input_types().iter().enumerate() {
		inputs[i] = Input {
			ty: *ty,
			chunks: &all[i],
		};
	}
	let output = kernel
		.map(&inputs[..series.len()], options, canceled)
		.map_err(Error::Scalar)?;
	match transfer(output) {
		Ok(output) => Ok(output),
		Err(error) => {
			kernel.discard_output();
			Err(error)
		}
	}
}

fn bits(bitmap: &Bitmap) -> Result<BitSlice<'_>, Error> {
	let (bytes, offset, len) = bitmap.as_slice();
	BitSlice::new(bytes, offset, len).map_err(|_| Error::Invalid("bitmap bounds"))
}

/// Checked constructors move the full owned buffers. Polars' shared-owner
/// metadata allocations use its allocator; try_new validates shape, not OOM.
fn transfer(output: host::Output) -> Result<Applied, Error> {
	#[cfg(test)]
	TRANSFERS.with(|count| count.set(count.get() + 1));
	let validity = output
		.validity
		.map(|bytes| Bitmap::try_new(bytes, output.len))
		.transpose()
		.map_err(Error::Arrow)?;
	let array: Box<dyn Array> = match output.values {
		ColumnValues::I64(values) => {
			if values.len() != output.len {
				return Err(Error::Invalid("output length"));
			}
			Box::new(
				PrimitiveArray::try_new(ArrowDataType::Int64, values.into(), validity)
					.map_err(Error::Arrow)?,
			)
		}
		ColumnValues::F64(values) => {
			if values.len() != output.len {
				return Err(Error::Invalid("output length"));
			}
			Box::new(
				PrimitiveArray::try_new(ArrowDataType::Float64, values.into(), validity)
					.map_err(Error::Arrow)?,
			)
		}
		ColumnValues::Bool(values) => Box::new(
			BooleanArray::try_new(
				ArrowDataType::Boolean,
				Bitmap::try_new(values, output.len).map_err(Error::Arrow)?,
				validity,
			)
			.map_err(Error::Arrow)?,
		),
	};
	let series = p::Series::from_arrow("column".into(), array).map_err(Error::Arrow)?;
	Ok(Applied {
		series,
		remaining_work: output.remaining_work,
	})
}

#[cfg(test)]
thread_local! { static TRANSFERS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn output_owners_keep_the_original_value_and_validity_pointers() {
		let values = vec![1i64, 2, 3, 4];
		let ptr = values.as_ptr();
		let validity = vec![0b1011u8];
		let mask = validity.as_ptr();
		let out = transfer(host::Output {
			values: ColumnValues::I64(values),
			validity: Some(validity),
			len: 4,
			remaining_work: 17,
		})
		.unwrap();
		let array = out.series.chunks()[0]
			.as_any()
			.downcast_ref::<PrimitiveArray<i64>>()
			.unwrap();
		assert_eq!(array.values().as_ptr(), ptr);
		assert_eq!(array.validity().unwrap().as_slice().0.as_ptr(), mask);
		assert_eq!(out.remaining_work, 17);
		let values = vec![0b0010_1101u8; 5];
		let ptr = values.as_ptr();
		let out = transfer(host::Output {
			values: ColumnValues::Bool(values),
			validity: None,
			len: 40,
			remaining_work: 19,
		})
		.unwrap();
		let array = out.series.chunks()[0]
			.as_any()
			.downcast_ref::<BooleanArray>()
			.unwrap();
		assert_eq!(array.values().as_slice().0.as_ptr(), ptr);
	}
	#[test]
	fn malformed_private_output_is_not_published() {
		assert!(
			transfer(host::Output {
				values: ColumnValues::I64(vec![1]),
				validity: None,
				len: 2,
				remaining_work: 0
			})
			.is_err()
		);
		assert!(
			transfer(host::Output {
				values: ColumnValues::Bool(vec![0]),
				validity: None,
				len: 9,
				remaining_work: 0
			})
			.is_err()
		);
		assert!(
			transfer(host::Output {
				values: ColumnValues::I64(vec![1; 9]),
				validity: Some(vec![0]),
				len: 9,
				remaining_work: 0
			})
			.is_err()
		);
	}

	#[test]
	fn output_over_configured_limit_refuses_before_polars_owner_allocation() {
		let limits = host::Limits {
			bytes: 64 * 1024 * 1024,
			..host::Limits::default()
		};
		let mut kernel = Kernel::prepare(
			"pub fn map(x) { x + 1 }",
			"map",
			&[ColumnType::I64],
			ColumnType::I64,
			limits,
		)
		.unwrap();
		// The requested values alone exceed the entire configured allowance by
		// one element. All input construction happens before the observation.
		let input = p::Series::from_arrow(
			"x".into(),
			Box::new(PrimitiveArray::from_vec(vec![1i64; limits.bytes / 8 + 1])),
		)
		.unwrap();
		crate::engine::run("column allocation control", || {
			TRANSFERS.with(|count| count.set(0));
			let options = Options {
				work: usize::MAX,
				executor_limits: host::ExecutorLimits::default(),
				mode: host::Mode::Auto,
				adapter_bytes: 0,
			};
			let result = apply_joined(&mut kernel, &[&input], options, || false);
			assert!(matches!(
				result,
				Err(Error::Scalar(host::Error {
					cause: host::Cause::Memory,
					..
				}))
			));
			assert_eq!(TRANSFERS.with(std::cell::Cell::get), 0);
			assert!(!kernel.last_path().completed);
		})
		.unwrap();
	}
}

/// Explicit consuming output reuse. Plain apply remains fresh.
pub fn apply_reusing(
	kernel: &mut Kernel,
	series: &[&p::Series],
	options: Options,
	previous: p::Series,
	canceled: impl FnMut() -> bool + Send,
) -> Result<Applied, Error> {
	kernel.reset_observation();
	crate::engine::run("column_kernel.map", || {
		apply_joined_reusing(kernel, series, options, previous, canceled)
	})
	.map_err(|error| Error::Engine(error.to_string()))?
}
fn apply_joined_reusing(
	kernel: &mut Kernel,
	series: &[&p::Series],
	mut options: Options,
	previous: p::Series,
	canceled: impl FnMut() -> bool,
) -> Result<Applied, Error> {
	if series.len() != kernel.input_types().len() {
		return Err(Error::Invalid("input arity"));
	}
	let mut room = kernel
		.limits()
		.bytes
		.checked_sub(kernel.retained_bytes())
		.and_then(|n| n.checked_sub(options.adapter_bytes))
		.ok_or(Error::Memory)?;
	let before = room;
	let mut all = [Vec::new(), Vec::new(), Vec::new()];
	for (i, (series, ty)) in series.iter().zip(kernel.input_types()).enumerate() {
		let dtype = physical_dtype(*ty);
		if series.dtype() != &dtype {
			return Err(Error::Invalid(
				"physical input dtype differs from signature",
			));
		}
		let count = series.chunks().len();
		if count
			.checked_mul(size_of::<Chunk<'_>>())
			.is_none_or(|n| n > room)
		{
			return Err(Error::Memory);
		}
		all[i].try_reserve_exact(count).map_err(|_| Error::Memory)?;
		room = room
			.checked_sub(
				all[i]
					.capacity()
					.checked_mul(size_of::<Chunk<'_>>())
					.ok_or(Error::Memory)?,
			)
			.ok_or(Error::Memory)?;
		for array in series.chunks() {
			let values = borrowed_values(*ty, array.as_ref())?;
			let validity = array.validity().map(bits).transpose()?;
			all[i].push(Chunk { values, validity });
		}
	}
	options.adapter_bytes = options
		.adapter_bytes
		.checked_add(before - room)
		.ok_or(Error::Memory)?;
	let mut inputs = [Input {
		ty: ColumnType::I64,
		chunks: &[],
	}; 3];
	for (i, ty) in kernel.input_types().iter().enumerate() {
		inputs[i] = Input {
			ty: *ty,
			chunks: &all[i],
		};
	}
	let output = kernel
		.map_reusing(
			&inputs[..series.len()],
			options,
			recover_f64(previous),
			canceled,
		)
		.map_err(Error::Scalar)?;
	match transfer(output) {
		Ok(output) => Ok(output),
		Err(error) => {
			kernel.discard_output();
			Err(error)
		}
	}
}
/// Recover without adding a shallow clone at any ownership layer.
fn recover_f64(previous: p::Series) -> Option<Vec<f64>> {
	if previous.dtype() != &p::DataType::Float64
		|| previous.chunks().len() != 1
		|| std::sync::Arc::strong_count(&previous.0) != 1
		|| std::sync::Arc::weak_count(&previous.0) != 0
	{
		return None;
	}
	let mut chunks = previous.into_chunks();
	let array = chunks[0]
		.as_any_mut()
		.downcast_mut::<PrimitiveArray<f64>>()?;
	let array = std::mem::replace(array, PrimitiveArray::new_empty(ArrowDataType::Float64));
	let (_, buffer, _) = array.into_inner();
	if buffer.offset() != 0 || buffer.is_sliced() {
		return None;
	}
	buffer.into_mut().right()
}

#[cfg(test)]
mod reuse_tests {
	use super::*;

	fn series(values: Vec<f64>) -> p::Series {
		p::Series::from_arrow("reuse".into(), Box::new(PrimitiveArray::from_vec(values))).unwrap()
	}

	#[test]
	fn exclusive_recovery_and_alias_refusal() {
		let values = vec![1.0, -0.0, f64::from_bits(0x7ff8000000000042)];
		let ptr = values.as_ptr();
		let recovered = recover_f64(series(values)).unwrap();
		assert_eq!(ptr, recovered.as_ptr());
		let original = series(recovered);
		assert!(recover_f64(original.clone()).is_none());
		assert_eq!(original.f64().unwrap().get(0), Some(1.0));
		assert!(recover_f64(original.slice(1, 1)).is_none());
		let recovered = std::thread::spawn(move || recover_f64(original).unwrap())
			.join()
			.unwrap();
		assert_eq!(recovered[2].to_bits(), 0x7ff8000000000042);
	}
}

/// Pass a concrete Arrow fixture across the generated script boundary.
#[cfg(feature = "test-support")]
pub fn fixture_value(series: p::Series) -> rnx::rune::Value {
	rnx::rune::to_value(crate::generated::types::W_polars_core__series__Series(
		series,
	))
	.unwrap()
}
/// Recover the result after the joined worker has returned.
#[cfg(feature = "test-support")]
pub fn fixture_result(value: rnx::rune::Value) -> p::Series {
	rnx::rune::from_value::<crate::generated::types::W_polars_core__series__Series>(value)
		.unwrap()
		.0
}
