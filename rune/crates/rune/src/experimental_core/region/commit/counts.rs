//! Parallel read-only scans. Nothing becomes visible before the checked join.
use super::*;
use crate::experimental_native::{
	boundary::NativeRegion,
	lower::counts::{Bound, Proof},
};
use crate::packed_array::{reduce::parallel, NumericSlice};
mod schedule;
type Frame = [i64; MAX_REGION_CELLS];
#[derive(Clone, Copy)]
struct Output {
	buf: Frame,
	record: ExitRecord,
}
#[cfg(test)]
std::thread_local! {
	pub(crate) static WIDTH:core::cell::Cell<usize>=const{core::cell::Cell::new(0)};
	pub(crate) static BAD:core::cell::Cell<(usize,usize,usize)>=const{core::cell::Cell::new((usize::MAX,usize::MAX,0))};
	pub(crate) static OFFER:core::cell::Cell<usize>=const{core::cell::Cell::new(0)};
	pub(crate) static LAST:core::cell::Cell<Option<ExitRecord>>=const{core::cell::Cell::new(None)};
}
fn slice(a: NumericSlice<'_>, lo: usize, hi: usize) -> Option<NumericSlice<'_>> {
	Some(match a {
		NumericSlice::I64(x) => NumericSlice::I64(x.get(lo..hi)?),
		NumericSlice::F64(x) => NumericSlice::F64(x.get(lo..hi)?),
		_ => return None,
	})
}
#[derive(Clone, Copy)]
struct Scan {
	n: usize,
	passes: i64,
	end: i64,
	cost: u64,
	rows: i64,
}
impl Scan {
	fn admit(proof: Proof, buf: &Frame, fuel: u64, threshold: usize) -> Option<Self> {
		let n = usize::try_from(buf[proof.limit]).ok()?;
		if n < threshold || n == 0 {
			return None;
		}
		let (passes, end, cost) = if let Some((slot, bound)) = proof.outer {
			let end = match bound {
				Bound::Slot(i) => buf[i],
				Bound::Literal(v) => v,
			};
			if buf[slot] < 0 || buf[slot] >= end {
				return None;
			}
			let p = end - buf[slot];
			(
				p,
				end,
				(p as u64).checked_mul(n as u64 + 2)?.checked_add(1)?,
			)
		} else {
			if buf[proof.index] != 0 {
				return None;
			}
			(1, 0, n as u64 + 1)
		};
		let rows = passes.checked_mul(n as i64)?;
		(fuel >= cost && buf[proof.count] <= i64::MAX - rows).then_some(Self {
			n,
			passes,
			end,
			cost,
			rows,
		})
	}
}
#[inline(never)]
pub(crate) fn attempt(
	r: &Region,
	native: &NativeRegion,
	window: &mut [Value],
	store: &mut Store,
	cancel: bool,
	fuel: usize,
	room: Room,
) -> Option<Result<Exited>> {
	let cells = r.cells();
	let (proof, code) = native.count_code(cells)?;
	let (threshold, width) = (1_000_000, 32768);
	#[cfg(test)]
	let (threshold, width) = match WIDTH.get() {
		0 => (threshold, width),
		w => (1, w),
	};
	#[cfg(test)]
	if staged_tiles::armed()
		|| super::super::cache::armed_writer()
		|| crate::experimental_core::execute::cancel_hook_armed_for_test()
		|| INJECT_M1_FAILURE.get()
		|| INJECT_M2_FAILURE.get()
	{
		return None;
	}
	if cancel
		|| !matches!(window.get(r.slots[proof.limit] as usize), Some(Value::I64(n)) if *n >= threshold as i64)
	{
		return None;
	}
	let mut buf = [0; MAX_REGION_CELLS];
	let (fuel, _) = unbox(r, window, store, cancel, fuel, room, &mut buf).ok()?;
	let scan = Scan::admit(proof, &buf, fuel, threshold)?;
	let n = scan.n;
	let c = r.collection?;
	let view = |slot: u32| {
		let a = store.numeric_array(*window.get(slot as usize)?)?;
		if !matches!(
			(a, c.ty),
			(NumericSlice::I64(_), Scalar::I64) | (NumericSlice::F64(_), Scalar::F64)
		) {
			return None;
		}
		slice(a, 0, n)
	};
	let inputs = [view(c.slot)?, view(c.second?)?];
	let exit = *r.exits.get(proof.exit as usize)?;
	let tracked = r.tracked;
	let slot = r.slots[proof.count];
	let failure = |(lo, hi)| {
		Error::new(ErrorKind::InvalidCode, "native count contract violation")
			.with_detail(crate::experimental_core::error::Detail::NativeCountExit { slot, lo, hi })
	};
	#[cfg(test)]
	let (bad, also, mode) = BAD.get();
	let mut lease = parallel::acquire(n.div_ceil(width))?;
	#[cfg(test)]
	let original = window.to_vec();
	#[cfg(test)]
	OFFER.set(fuel as usize);
	let outcome = schedule::run(n, width, &mut lease, proof.count, |lo, hi| {
		let len = hi - lo;
		let mut local = buf;
		local[proof.limit] = len as i64;
		local[proof.count] = 0;
		// Private budgets repeat the headers. Debit the whole call only once below.
		let cost = scan.cost - (n - len) as u64 * scan.passes as u64;
		let mut rec = ExitRecord::new(cost);
		let [a, b] = inputs;
		let returned = code.call(
			&mut local[..cells],
			&mut rec,
			[slice(a, lo, hi)?, slice(b, lo, hi)?],
		)?;
		#[cfg(test)]
		{
			let i = lo / width;
			assert!(!(mode == 1 && bad == i), "range panic");
			if i == bad || i == also {
				rec.reserved = 1
			}
		}
		let partial = local[proof.count];
		let expected = proof.always | if partial > 0 { proof.conditional } else { 0 };
		let fixed = expected & tracked & !exit.dynamic;
		if returned != Status::Continue as u32
			|| rec.status != returned
			|| rec.exit != proof.exit
			|| rec.pc != exit.pc
			|| rec.reserved != 0
			|| rec.fuel != 0
			|| !(0..=scan.passes * len as i64).contains(&partial)
			|| partial % scan.passes != 0
			|| rec.written != expected
			|| expected & exit.definite != exit.definite
			|| expected & !(exit.definite | exit.maybe) != 0
			|| rec.units & rec.bools != 0
			|| (rec.units | rec.bools) & !(tracked & expected) != 0
			|| rec.units & fixed != exit.units & fixed
			|| rec.bools & fixed != exit.bools & fixed
			|| !canonical_payloads(
				&local[..cells],
				rec.bools | (expected & exit.bools),
				rec.units | (expected & exit.units),
				expected,
			)
			|| local[proof.index] != proof.final_index.unwrap_or(len as i64)
			|| proof.outer.is_some_and(|(i, _)| local[i] != scan.end)
		{
			return None;
		}
		Some(Output {
			buf: local,
			record: rec,
		})
	});
	drop(lease);
	#[cfg(test)]
	assert_eq!(original, window);
	let (mut last, hit, total) = match outcome {
		Ok(v) => v,
		Err(range) => return Some(Err(failure(range))),
	};
	let invalid = || Some(Err(failure((0, n))));
	if total > scan.rows || hit.is_some() != (total > 0) {
		return invalid();
	}
	last.buf[proof.limit] = n as i64;
	if proof.final_index.is_none() {
		last.buf[proof.index] = n as i64;
	}
	last.record.fuel = fuel - scan.cost;
	// Invariant inputs give every pass the same last matching ordinal.
	// Unconditional clears still come from the final row.
	if let Some(hit) = hit {
		last.copy_mask(&hit, proof.conditional);
		let Some(count) = buf[proof.count].checked_add(total) else {
			return invalid();
		};
		last.buf[proof.count] = count;
	} else {
		last.buf[proof.count] = buf[proof.count];
	}
	#[cfg(test)]
	if mode == 3 {
		last.record.reserved = 1;
	}
	let Ok(plan) = validate(
		r,
		window,
		store,
		fuel,
		None,
		&last.buf[..cells],
		&last.record,
		last.record.status,
	) else {
		return invalid();
	};
	#[cfg(test)]
	LAST.set(Some(last.record));
	match apply(plan, window, store) {
		Ok(Ok(done)) => Some(Ok(done)),
		_ => invalid(),
	}
}
impl Output {
	fn copy_mask(&mut self, src: &Self, mask: u64) {
		for i in 0..64 {
			if mask & (1 << i) != 0 {
				self.buf[i] = src.buf[i]
			}
		}
		self.record.written |= src.record.written & mask;
		self.record.units = (self.record.units & !mask) | (src.record.units & mask);
		self.record.bools = (self.record.bools & !mask) | (src.record.bools & mask);
	}
}
