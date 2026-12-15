//! Whole-interval admission and owner-thread commit for independent live rows.
use super::super::{CollectionAccess, Exit};
use super::*;
use crate::experimental_native::boundary::NativeRegion;
use crate::packed_array::reduce::parallel;
pub(crate) mod schedule;

type Frame = [i64; MAX_REGION_CELLS];
struct Last {
	frame: Frame,
	record: ExitRecord,
	lo: usize,
	offer: u64,
}

fn descriptor(exits: &[Exit], status: Status, all: u64) -> Option<(u32, Exit)> {
	let mut matches = exits.iter().enumerate().filter(|(_, e)| e.status == status);
	let (id, &e) = matches.next()?;
	if matches.next().is_some()
		|| e.replay.is_some()
		|| e.restore
		|| e.iter_done
		|| e.length.is_some()
		|| e.dynamic != 0
		|| e.floats & (e.units | e.bools) != 0
		|| e.units & e.bools != 0
		|| (e.definite | e.maybe | e.units | e.bools | e.floats) & !all != 0
	{
		return None;
	}
	Some((id as u32, e))
}

#[cfg(test)]
std::thread_local! {
	// Primary tile, secondary malformed tile, injection mode. MAX disables a tile.
	pub(crate) static FAULT: core::cell::Cell<(usize, usize, usize)> =
		const { core::cell::Cell::new((usize::MAX, usize::MAX, 0)) };
	pub(crate) static LOWER: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
	pub(crate) static LAST: core::cell::Cell<Option<ExitRecord>> = const { core::cell::Cell::new(None) };
}

/// None leaves the entire interval to the serial driver. After scheduling,
/// stores are visible and even a failed validation must terminate the call.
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
	let c = r.collection?;
	let (proof, third) = match c.access {
		CollectionAccess::WritePair(p) => (p, None),
		CollectionAccess::WriteThree { source, proof } => (proof, Some(source)),
		_ => return None,
	};
	let Value::I64(limit) = *window.get(proof.limit as usize)? else {
		return None;
	};
	let n = usize::try_from(limit).ok()?;
	let threshold = 1_000_000;
	#[cfg(test)]
	let threshold = if LOWER.get() { 1 } else { threshold };
	#[cfg(test)]
	{
		if staged_tiles::armed()
			|| super::super::cache::armed_writer()
			|| crate::experimental_core::execute::cancel_hook_armed_for_test()
		{
			return None;
		}
	}
	if cancel
		|| n < threshold
		|| r.tracked != 0
		|| r.iter.is_some()
		|| *window.get(proof.index as usize)? != Value::I64(0)
	{
		return None;
	}
	let cells = r.cells();
	let code = native.writer_code(third.is_some(), r.native_cells())?;
	let mut template = [0; MAX_REGION_CELLS];
	let (initial, _) = unbox(r, window, store, cancel, fuel, room, &mut template).ok()?;
	let cost = proof.charges(n)?.checked_add(1)?;
	if initial < cost
		|| proof.charges(1) != Some(2)
		|| cells >= MAX_REGION_CELLS
		|| cells != r.slots.len()
	{
		return None;
	}
	let index = r.slots.binary_search(&proof.index).ok()?;
	let bound = r.slots.binary_search(&proof.limit).ok()?;
	let all = u64::MAX.checked_shr(64 - cells as u32).unwrap_or(0);
	let last = descriptor(&r.exits, Status::Continue, all)?;
	let header = r.header;
	let (id, e) = r
		.exits
		.iter()
		.enumerate()
		.find(|(_, e)| e.status == Status::Fuel && e.pc == header)?;
	let (_, entry) = descriptor(core::slice::from_ref(e), Status::Fuel, all)?;
	let seam = (id as u32, entry);
	let cap = c
		.scratch_bytes
		.min(8 << 20)
		.min(store.native_snapshot_room());
	let width = if n >= 65536 {
		staged_tiles::writer_width::<true>(n, cap)
	} else {
		n.min(if cap >= 131072 { 16384 } else { 1024 })
	};
	if width > cap / 8 {
		return None;
	}
	let dst = *window.get(c.slot as usize)?;
	let x = *window.get(c.second? as usize)?;
	let y = if let Some(slot) = third {
		let y = *window.get(slot as usize)?;
		store.stage_packed_f64_three(dst, x, y, n)?;
		y
	} else {
		store.stage_packed_f64(dst, x, n)?;
		x
	};
	let (out, [xs, ys]) = store.in_place_packed_f64(dst, [x, y], n)?;
	let mut lease = parallel::acquire(n.div_ceil(width))?;
	#[cfg(test)]
	let (bad, also, mode) = FAULT.get();
	let run = |lo: usize, tile: &mut [f64]| {
		let rows = tile.len();
		let hi = lo + rows;
		let final_tile = hi == n;
		// Each row pays twice. Only the last tile can afford the false header.
		let offer = if final_tile {
			initial - 2 * lo as u64
		} else {
			2 * rows as u64
		};
		let mut frame = template;
		frame[index] = 0;
		frame[bound] = rows as i64;
		let mut record = ExitRecord::new(offer);
		let status = code
			.call(
				&mut frame[..cells + 1],
				&mut record,
				tile,
				&xs[lo..hi],
				third.map(|_| &ys[lo..hi]),
			)
			.ok_or(())?;
		#[cfg(test)]
		if lo / width == bad || lo / width == also {
			match if lo / width == also { 0 } else { mode } {
				1 => std::panic!("tile panic"),
				2 => record.exit = u32::MAX,
				3 => record.pc = u32::MAX,
				4 => record.reserved = 1,
				5 => record.written ^= 1,
				6 => record.fuel ^= 1,
				7 => frame[index] = -1,
				8 => frame[cells] = -1,
				9 => record.units = 1,
				10 => record.bools = 1,
				11 => {
					let bits = if final_tile {
						last.1.units | last.1.bools
					} else {
						seam.1.units | seam.1.bools
					};
					frame[bits.trailing_zeros() as usize] = 3;
				}
				_ => record.status = 0,
			}
		}
		let (site, e) = if final_tile { last } else { seam };
		if status != record.status
			|| status != e.status as u32
			|| record.exit != site
			|| record.pc != e.pc
			|| record.reserved != 0
			|| record.bools != 0
			|| record.units != 0
			|| record.written != (e.definite | e.maybe)
			|| record.fuel != if final_tile { initial - cost } else { 0 }
			|| frame[index] != rows as i64
			|| proof.prefix(header, rows, frame[index], frame[cells], offer, &record) != Some(rows)
			|| !canonical_payloads(
				&frame[..cells],
				e.bools & record.written,
				e.units & record.written,
				all,
			) {
			return Err(());
		}
		Ok(final_tile.then_some(Last {
			frame,
			record,
			lo,
			offer,
		}))
	};
	let result = schedule::schedule(out, width, &mut lease, run);
	let mut end = match result {
		Ok(end) => end,
		Err((lo, hi)) => return Some(Err(staged_tiles::live_write_failure(c.slot, lo, hi, fuel))),
	};
	let failure = || staged_tiles::live_write_failure(c.slot, end.lo, n, fuel);
	// The logical last tile supplies every written scalar. Only induction
	// is tile-relative among the cells that the VM commits.
	end.frame[index] = n as i64;
	#[cfg(test)]
	LAST.set(Some(end.record));
	if window[c.slot as usize] != dst {
		return Some(Err(failure()));
	}
	#[cfg(test)]
	if mode == 12 {
		end.record.reserved = 1;
	}
	let Ok(plan) = validate(
		r,
		window,
		store,
		end.offer,
		None,
		&end.frame[..cells],
		&end.record,
		end.record.status,
	) else {
		return Some(Err(failure()));
	};
	#[cfg(test)]
	if mode == 13 {
		return Some(Err(failure()));
	}
	Some(match apply(plan, window, store) {
		Ok(Ok(exit)) => Ok(exit),
		_ => Err(failure()),
	})
}
