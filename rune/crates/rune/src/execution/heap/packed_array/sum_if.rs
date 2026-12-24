use super::*;
use crate::execution::{array_iter::Comparison, error::Location};

pub(super) fn checked(
	s: &Store,
	x: &[f64],
	op: Comparison,
	reverse: bool,
	t: Value,
	at: Location,
	fuel: &mut usize,
) -> Result<f64> {
	let mut tree = reduce::Tree::new();
	let mut any = false;
	for chunk in x.chunks(reduce::CHUNK) {
		debit_chunk(fuel, chunk.len())?;
		let mut lanes = [-0.; 8];
		for (j, &v) in chunk.iter().enumerate() {
			let (a, b) = if reverse {
				(t, Value::F64(v))
			} else {
				(Value::F64(v), t)
			};
			let keep = if let (Value::F64(a), Value::F64(b)) = (a, b) {
				match op {
					Comparison::Lt => a < b,
					Comparison::Le => a <= b,
					Comparison::Gt => a > b,
					Comparison::Ge => a >= b,
					Comparison::Eq => a == b,
					Comparison::Ne => a != b,
				}
			} else {
				let Value::Bool(keep) = s
					.compare_read_only(op.binary(), a, b)
					.map_err(|e| e.at(at))?
				else {
					return Err(err(ErrorKind::InvalidCode));
				};
				keep
			};
			any |= keep;
			lanes[j % 8] += if keep { v } else { -0. };
		}
		tree.push(reduce::finish(lanes));
	}
	Ok(if any { tree.result() } else { 0. })
}

#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
pub(crate) use fast::native;
#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
pub(crate) mod fast {
	use super::*;
	use crate::native_backend::boundary::sum_if::{dispatch, select};
	use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
	use reduce::parallel;
	use std::panic::{catch_unwind, AssertUnwindSafe};
	#[cfg(test)]
	std::thread_local! {
		pub(crate) static FORCE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
		pub(crate) static DENY: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
	}

	pub(crate) fn mapped(
		x: &[f64],
		eval: &(impl Fn(&[f64]) -> (f64, bool) + Sync),
	) -> Result<Option<(f64, bool)>> {
		let (size, units) = parallel::layout(x.len().div_ceil(reduce::CHUNK));
		let mut flags = std::vec::Vec::new();
		#[cfg(test)]
		if DENY.get() {
			return Ok(None);
		}
		if flags.try_reserve_exact(units).is_err() {
			return Ok(None);
		}
		flags.resize_with(units, || AtomicBool::new(false));
		let group = |lo: usize, hi: usize| {
			let mut tree = reduce::Tree::new();
			let mut kept = false;
			for block in x[lo..hi].chunks(reduce::CHUNK) {
				let (v, hit) = eval(block);
				tree.push(v);
				kept |= hit;
			}
			// The indexed numeric slot assigns one writer per flag. Read only after joins.
			flags[lo / (size * reduce::CHUNK)].store(kept, Relaxed);
			tree.result()
		};
		Ok(parallel::mapped(x, None, Some(&group))
			.map_err(failure)?
			.map(|v| {
				let any = flags.iter().fold(false, |a, b| a | b.load(Relaxed));
				(v, any)
			}))
	}

	pub(crate) fn native(
		x: &[f64],
		op: Comparison,
		rev: bool,
		t: f64,
		eligible: bool,
		fuel: &mut usize,
	) -> Result<f64> {
		#[cfg(test)]
		let portable = FORCE.get();
		#[cfg(not(test))]
		let portable = false;
		let kernel = select(op, rev, portable);
		let eval = |block: &[f64]| dispatch(kernel, block, t);
		if eligible && *fuel >= x.len() && parallel::large(x.len()) {
			if let Some((v, any)) = mapped(x, &eval)? {
				*fuel -= x.len();
				return Ok(if any { v } else { 0. });
			}
		}
		let mut tree = reduce::Tree::new();
		let mut any = false;
		for block in x.chunks(reduce::CHUNK) {
			debit_chunk(fuel, block.len())?;
			let (v, kept) = catch_unwind(AssertUnwindSafe(|| eval(block)))
				.map_err(|_| failure("Array reduction participant panicked"))?;
			tree.push(v);
			any |= kept;
		}
		Ok(if any { tree.result() } else { 0. })
	}
}
