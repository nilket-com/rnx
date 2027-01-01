//! Retained credit for checked CPU tensor and model producers.
use super::{CTensor, Data, Dense, Mlp, Tensor, from_dense};
use candle_core::{CpuStorage, Storage};
use rnx::rune::{host::OpaqueProducerLimit as Limit, runtime::AnyObj};
use std::{alloc::Layout, ops::Deref, sync::RwLock};

#[repr(C)]
struct ArcAllocation<T> {
	counts: [usize; 2],
	data: T,
}

const fn arc_bytes<T>() -> usize {
	// std::sync::ArcInner has two atomic usize counters before its data.
	Layout::new::<ArcAllocation<T>>().size()
}

// Candle 0.11.0 builds two Arcs, a two-element shape Vec and a stride
// Vec collected through scan (capacity four for the first two strides).
const TENSOR_ARCS: usize =
	arc_bytes::<<CTensor as Deref>::Target>() + arc_bytes::<RwLock<Storage>>();
const METADATA: usize = TENSOR_ARCS + 6 * size_of::<usize>();

// The shape is built with its exact rank as capacity. The contiguous
// stride vector grows from zero to four, then eight, in Candle 0.11.0.
fn metadata(rank: usize) -> Option<usize> {
	let strides = match rank {
		0 => 0,
		1..=4 => 4,
		5..=6 => 8,
		_ => return None,
	};
	Some(TENSOR_ARCS + (rank + strides) * size_of::<usize>())
}

pub(super) fn fill_bytes(
	dims: &[usize],
	dtype: candle_core::DType,
	fill: crate::tensor_ops::Fill,
) -> Result<usize, Limit> {
	let metadata = metadata(dims.len()).ok_or(Limit)?;
	// ones_impl keeps a second layout for const_set while from_storage
	// creates the retained layout. Reserve both through the call.
	let scratch = match fill {
		crate::tensor_ops::Fill::Zeros => 0,
		crate::tensor_ops::Fill::Ones => metadata - TENSOR_ARCS,
	};
	dims.iter()
		.try_fold(1usize, |n, d| n.checked_mul(*d))
		.and_then(|n| n.checked_mul(dtype.size_in_bytes()))
		.and_then(|n| n.checked_add(metadata))
		.and_then(|n| n.checked_add(scratch))
		.ok_or(Limit)
}

pub(super) fn convert(block: &Dense, credit: usize) -> Result<Result<Tensor, String>, Limit> {
	let width = match block.data() {
		Data::F32(_) => size_of::<f32>(),
		Data::F64(_) => size_of::<f64>(),
	};
	let bytes = block
		.rows()
		.checked_mul(block.columns())
		.and_then(|n| n.checked_mul(width))
		.and_then(|n| n.checked_add(METADATA))
		.ok_or(Limit)?;
	if bytes > credit {
		return Err(Limit);
	}
	Ok(from_dense(block))
}

// The first Linear's matmul and bias (and then ReLU) overlap at two hidden buffers.
// The second bias overlaps the hidden activation and both output buffers.
// Store/AnyObj wrappers are reserved by the bridge. Backend scratch is separate.
fn activation_credit(hidden: usize, output: usize) -> Result<usize, Limit> {
	let f32_tensor = |count: usize| {
		count
			.checked_mul(size_of::<f32>())
			.and_then(|b| b.checked_add(METADATA))
			.ok_or(Limit)
	};
	let h = f32_tensor(hidden)?;
	let o = f32_tensor(output)?;
	Ok(h.checked_mul(2).ok_or(Limit)?.max(
		o.checked_mul(2)
			.and_then(|v| v.checked_add(h))
			.ok_or(Limit)?,
	))
}

pub(super) fn forward(
	model: &Mlp,
	input: &Tensor,
	credit: usize,
) -> Result<Result<Tensor, String>, Limit> {
	let (hidden, output) = match super::forward_shape(model, input) {
		Ok(shape) => shape,
		Err(message) => return Ok(Err(message)),
	};
	if activation_credit(hidden, output)? > credit {
		return Err(Limit);
	}
	Ok(super::run_forward(model, input))
}

pub(super) fn tensor_bytes(value: &Tensor) -> usize {
	// The native box stays live after the temporary Result and input packet
	// disappear. Count backing storage, even when looking through a view.
	let (storage, layout) = value.0.storage_and_layout();
	let data = match &*storage {
		Storage::Cpu(CpuStorage::I64(v)) => v.capacity().checked_mul(size_of::<i64>()),
		Storage::Cpu(CpuStorage::U32(v)) => v.capacity().checked_mul(size_of::<u32>()),
		Storage::Cpu(CpuStorage::U8(v)) => Some(v.capacity()),
		Storage::Cpu(CpuStorage::F32(v)) => v.capacity().checked_mul(size_of::<f32>()),
		Storage::Cpu(CpuStorage::F64(v)) => v.capacity().checked_mul(size_of::<f64>()),
		_ => None,
	};
	data.and_then(|n| {
		n.checked_add(metadata(layout.dims().len())? + AnyObj::owned_allocation_bytes::<Tensor>())
	})
	.unwrap_or(usize::MAX)
}

/// Loading constructs four independent contiguous F32 CPU tensors. Their
/// cloned handles in the worker's lookup table are gone at adoption.
pub(super) fn model_bytes(model: &Mlp) -> usize {
	let mut total = AnyObj::owned_allocation_bytes::<Mlp>();
	for layer in [&model.fc1, &model.fc2] {
		let Some(bias) = layer.bias() else {
			return usize::MAX;
		};
		for tensor in [layer.weight(), bias] {
			let (storage, layout) = tensor.storage_and_layout();
			let Storage::Cpu(CpuStorage::F32(values)) = &*storage else {
				return usize::MAX;
			};
			// The loader builds rank-one and rank-two shapes from a slice;
			// the contiguous stride Vec starts with capacity four in both.
			let metadata = TENSOR_ARCS + (layout.dims().len() + 4) * size_of::<usize>();
			total = total
				.saturating_add(values.capacity().saturating_mul(size_of::<f32>()))
				.saturating_add(metadata);
		}
	}
	total
}

#[cfg(test)]
mod tests {
	use super::*;
	use rnx::allocation::{live, peak, reset_peak};
	use std::{process::Command, sync::Arc};

	#[test]
	fn one_buffer_at_exact_credit() {
		// Other lib tests allocate in parallel. Measure in a single-test process.
		const CHILD: &str = "RNX_TEST_CANDLE_EXACT_CREDIT";
		if std::env::var_os(CHILD).is_none() {
			let child = Command::new(std::env::current_exe().unwrap())
				.args([
					"--exact",
					std::thread::current().name().unwrap(),
					"--nocapture",
				])
				.env(CHILD, "1")
				.output()
				.unwrap();
			eprint!("{}", String::from_utf8_lossy(&child.stderr));
			let results = String::from_utf8(child.stdout).unwrap();
			assert!(
				child.status.success() && results.contains("test result: ok. 1 passed;"),
				"{results}"
			);
			return;
		}
		// Verify both sides of the admission boundary and the actual
		// retained layout, including scalar and zero-length storage.
		for dtype in ["f32", "f64", "i64", "u32", "u8"] {
			for rank in 0..=6 {
				for axis in [0usize, 2] {
					let dims = vec![axis; rank];
					let shape = rnx::rune::to_value(dims.clone()).unwrap();
					use crate::tensor_ops::Fill;
					let d = crate::tensor_ops::dtype_from(dtype, "test").unwrap();
					let retained = fill_bytes(&dims, d, Fill::Zeros).unwrap();
					for fill in [Fill::Zeros, Fill::Ones] {
						let required = fill_bytes(&dims, d, fill).unwrap();
						let make = |credit| fill.checked(shape.clone(), dtype, rank, credit);
						assert!(make(required - 1).is_err());
						let tensor = make(required).unwrap().unwrap();
						assert_eq!(tensor.0.dims(), dims);
						let charge = tensor_bytes(&tensor);
						assert_eq!(
							charge,
							retained + AnyObj::owned_allocation_bytes::<Tensor>()
						);
						assert!(fill.checked_like(&tensor, required - 1).is_err());
						let like = fill.checked_like(&tensor, required).unwrap().unwrap();
						assert_eq!(like.0.dims(), dims);
						assert_eq!(like.0.dtype(), d);
						assert_eq!(tensor_bytes(&like), charge);
						let boxed_like = rnx::rune::runtime::Value::new(like).unwrap();
						let held = live().unwrap();
						drop(boxed_like);
						assert_eq!(held - live().unwrap(), charge, "like {dtype} {dims:?}");
						let boxed = rnx::rune::runtime::Value::new(tensor).unwrap();
						let held = live().unwrap();
						drop(boxed);
						assert_eq!(held - live().unwrap(), charge, "{dtype} {dims:?}");
					}
				}
			}
		}
		// Measure what is actually freed once the joined loader has released
		// its transient buffers. The Rune box is added separately at adoption.
		let model = crate::load(concat!(
			env!("CARGO_MANIFEST_DIR"),
			"/../../demos/data/mlp.safetensors"
		))
		.unwrap();
		for batch in [1, 64, 257] {
			let input = Tensor(
				CTensor::from_vec(vec![1f32; batch * 3], (batch, 3), &candle_core::Device::Cpu)
					.unwrap(),
			);
			let needed = activation_credit(batch * 8, batch).unwrap();
			reset_peak();
			let base = peak();
			assert!(forward(&model, &input, needed - 1).is_err());
			assert_eq!(peak(), base, "short credit reached the worker");
			let y = forward(&model, &input, needed).unwrap().unwrap();
			let charge = tensor_bytes(&y);
			let boxed = rnx::rune::runtime::Value::new(y).unwrap();
			let before = live().unwrap();
			drop(boxed);
			assert_eq!(
				before - live().unwrap(),
				charge,
				"forward storage plus native box"
			);
		}
		let expected = model_bytes(&model) - AnyObj::owned_allocation_bytes::<Mlp>();
		let held = live().unwrap();
		drop(model);
		assert_eq!(held - live().unwrap(), expected, "four model tensors");
		for rows in [1, 257, 65536] {
			for width in [4, 8] {
				let n = rows * 2;
				let data = if width == 4 {
					Data::F32(Arc::new((0..n).map(|x| x as f32 - 0.5).collect()))
				} else {
					Data::F64(Arc::new((0..n).map(|x| x as f64 + 0.25).collect()))
				};
				let block = Dense::new(data, rows, 2, vec!["a".into(), "b".into()]).unwrap();
				let charge = n * width + METADATA;
				reset_peak();
				let initial = peak();
				let short = convert(&block, charge - 1);
				assert!(short.is_err());
				assert_eq!(peak(), initial, "short credit allocated");
				let tensor = convert(&block, charge).unwrap().unwrap();
				let retained = live().unwrap() - initial;
				let high = peak() - initial;
				assert_eq!(retained, charge);
				assert_eq!(high, charge);
				assert_eq!(
					tensor_bytes(&tensor),
					charge + AnyObj::owned_allocation_bytes::<Tensor>()
				);
				assert_eq!(tensor.0.dims(), [rows, 2]);
				let (storage, _) = tensor.0.storage_and_layout();
				match (&*storage, block.data()) {
					(Storage::Cpu(CpuStorage::F32(a)), Data::F32(b)) => {
						assert_eq!(a, b.as_ref());
						assert_ne!(a.as_ptr(), b.as_ptr());
					}
					(Storage::Cpu(CpuStorage::F64(a)), Data::F64(b)) => {
						assert_eq!(a, b.as_ref());
						assert_ne!(a.as_ptr(), b.as_ptr());
					}
					_ => panic!("unexpected tensor storage"),
				}
				drop(storage);
				drop(tensor);
				assert_eq!(live().unwrap(), initial);
				eprintln!(
					"{rows}x2, {width} bytes per cell: payload {}, metadata {METADATA}, peak {high}",
					n * width
				);
			}
		}
	}
}
