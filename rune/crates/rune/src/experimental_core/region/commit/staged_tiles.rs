//! A bounded transaction for the existing packed F64 write entries. The native
//! call sees a tile-relative frame and slices. The VM sees only charged work
//! in the original frame and the committed prefix of the live destination.
use super::super::{budget, write_pair::WritePair};
use super::*;

pub(super) struct Writer {
	pub(super) proof: WritePair,
	pub(super) index: usize,
	pub(super) len: usize,
	pub(super) destination_slot: u32,
	pub(super) destination: Value,
	pub(super) source: Value,
	pub(super) third: Option<Value>,
}

impl Writer {
	/// The first call checks all three extents against the logical limit, even
	/// if the offered fuel cannot reach the end of the first tile.
	fn views<'s, const N: usize>(&self, store: &'s Store) -> Option<(&'s [f64], [&'s [f64]; N])> {
		let mut inputs = [&[][..]; N];
		let original = if let Some(third) = self.third {
			let (original, both) =
				store.stage_packed_f64_three(self.destination, self.source, third, self.len)?;
			inputs.copy_from_slice(&both);
			original
		} else {
			let (original, input) =
				store.stage_packed_f64(self.destination, self.source, self.len)?;
			inputs[0] = input;
			original
		};
		Some((original, inputs))
	}
}

const TILE_WIDTH: usize = 1024;

pub(super) fn applies(len: usize) -> bool {
	#[cfg(test)]
	if TEST_WIDTH.with(|width| width.get().is_some_and(|width| len > width)) {
		return true;
	}
	len > (8 << 20) / size_of::<f64>()
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TileStats {
	pub(crate) calls: usize,
	pub(crate) boundaries: usize,
	pub(crate) staged_bytes: usize,
	pub(crate) committed_bytes: usize,
	pub(crate) peak_bytes: usize,
	pub(crate) last_rows: usize,
	pub(crate) bytes_after_release: usize,
}

#[cfg(test)]
std::thread_local! {
	static TEST_WIDTH: core::cell::Cell<Option<usize>> = const { core::cell::Cell::new(None) };
	static CANCEL_AFTER_TILE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
	static STATS: core::cell::RefCell<TileStats> = core::cell::RefCell::default();
}

#[cfg(test)]
pub(crate) fn set_tile_width_for_test(width: Option<usize>) {
	assert_ne!(width, Some(0));
	TEST_WIDTH.with(|current| current.set(width));
}

#[cfg(test)]
pub(crate) fn cancel_after_tile_for_test() {
	CANCEL_AFTER_TILE.with(|flag| flag.set(true));
}

#[cfg(test)]
pub(crate) fn take_tile_stats() -> TileStats {
	STATS.with(|stats| core::mem::take(&mut *stats.borrow_mut()))
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub(super) fn enter<const N: usize>(
	region: &Region,
	writer: Writer,
	window: &mut [Value],
	store: &mut Store,
	fuel: usize,
	room: Room,
	capacity: usize,
	run: impl FnMut(&Region, &mut [i64], &mut ExitRecord, &mut [f64], [&[f64]; N]) -> u32,
) -> Result<core::result::Result<Exited, Refused>> {
	let width = TILE_WIDTH;
	#[cfg(test)]
	let width = TEST_WIDTH.with(|current| current.get().unwrap_or(width));
	let width = width.min(writer.len);
	let budget = budget::Budget::new(capacity);
	let Some((original, _)) = writer.views::<N>(store) else {
		return Ok(Err(Refused::Store));
	};
	let Ok(mut scratch) = budget::BVec::with_capacity(&budget, width) else {
		return Ok(Err(Refused::Store));
	};
	if scratch.copy_reserved(&original[..width]).is_err() {
		return Ok(Err(Refused::Store));
	}
	let Ok(limit) = region.slots.binary_search(&writer.proof.limit) else {
		return Ok(Err(Refused::Window));
	};
	#[cfg(test)]
	STATS.with(|stats| {
		let mut stats = stats.borrow_mut();
		stats.peak_bytes = stats.peak_bytes.max(budget.peak());
	});
	let result = run_tiles(
		region,
		&writer,
		limit,
		window,
		store,
		fuel,
		room,
		&mut scratch,
		run,
	);
	drop(scratch);
	#[cfg(test)]
	STATS.with(|stats| stats.borrow_mut().bytes_after_release = budget.used());
	result
}

#[allow(clippy::too_many_arguments)]
fn run_tiles<const N: usize>(
	region: &Region,
	writer: &Writer,
	limit: usize,
	window: &mut [Value],
	store: &mut Store,
	mut fuel: usize,
	room: Room,
	scratch: &mut [f64],
	mut run: impl FnMut(&Region, &mut [i64], &mut ExitRecord, &mut [f64], [&[f64]; N]) -> u32,
) -> Result<core::result::Result<Exited, Refused>> {
	let mut lo = 0;
	loop {
		let rows = scratch.len().min(writer.len - lo);
		let hi = lo + rows;
		let result = tile(
			region,
			writer,
			limit,
			window,
			store,
			fuel,
			room,
			lo,
			hi,
			&mut scratch[..rows],
			&mut run,
		)?;
		match result {
			Ok(exited) if hi < writer.len && exited.fuel > 0 => {
				lo = hi;
				fuel = exited.fuel;
				#[cfg(test)]
				{
					STATS.with(|stats| stats.borrow_mut().boundaries += 1);
					if CANCEL_AFTER_TILE.with(|flag| flag.replace(false)) {
						crate::experimental_core::execute::cancel_at_charge_for_test(Some(0));
						return Ok(Ok(checkpoint(region, fuel, false)));
					}
				}
			}
			Ok(exited) => return Ok(Ok(exited)),
			Err(refused) if lo == 0 => return Ok(Err(refused)),
			Err(refused) => {
				// Earlier writes and their scalar checkpoint are already live.
				let invalid = matches!(refused, Refused::Window | Refused::InvalidExit);
				return Ok(Ok(checkpoint(region, fuel, invalid)));
			}
		}
	}
}

fn checkpoint(region: &Region, fuel: usize, rejected_tile: bool) -> Exited {
	Exited {
		status: Status::Replay,
		pc: region.header as usize,
		fuel,
		rejected_tile,
	}
}

#[allow(clippy::too_many_arguments)]
fn tile<const N: usize>(
	region: &Region,
	writer: &Writer,
	limit: usize,
	window: &mut [Value],
	store: &mut Store,
	fuel: usize,
	room: Room,
	lo: usize,
	hi: usize,
	staged: &mut [f64],
	run: &mut impl FnMut(&Region, &mut [i64], &mut ExitRecord, &mut [f64], [&[f64]; N]) -> u32,
) -> Result<core::result::Result<Exited, Refused>> {
	let mut storage = [0i64; MAX_REGION_CELLS];
	let (real_fuel, _) = match unbox(region, window, store, false, fuel, room, &mut storage) {
		Ok(entry) => entry,
		Err(refused) => return Ok(Err(refused)),
	};
	let cells = region.cells();
	let Some(out) = storage.get_mut(..region.native_cells()) else {
		return Ok(Err(Refused::Window));
	};
	// Each call uses a fresh unboxed frame and starts its store counter at zero.
	out[writer.index] = 0;
	out[limit] = (hi - lo) as i64;
	let offered = if hi == writer.len {
		real_fuel
	} else {
		let Some(charges) = writer.proof.charges(hi - lo) else {
			return Ok(Err(Refused::Window));
		};
		real_fuel.min(charges)
	};

	let mut record = ExitRecord::new(offered);
	let returned = {
		let Some((original, inputs)) = writer.views::<N>(store) else {
			return Ok(Err(Refused::Store));
		};
		if lo != 0 {
			staged.copy_from_slice(&original[lo..hi]);
		}
		#[cfg(test)]
		STATS.with(|stats| {
			let mut stats = stats.borrow_mut();
			stats.calls += 1;
			stats.staged_bytes += core::mem::size_of_val(staged);
			stats.last_rows = staged.len();
		});
		run(
			region,
			out,
			&mut record,
			staged,
			inputs.map(|input| &input[lo..hi]),
		)
	};

	let j = out[writer.index];
	let Some(count) = writer
		.proof
		.prefix(region.header, hi - lo, j, out[cells], offered, &record)
	else {
		return Ok(Err(Refused::InvalidExit));
	};
	let Some(exit) = region.exits.get(record.exit as usize) else {
		return Ok(Err(Refused::InvalidExit));
	};
	let expected = exit.definite | if j == 0 { 0 } else { exit.maybe };
	if record.written != expected
		|| (offered < real_fuel
			&& (exit.status != Status::Fuel || exit.pc != region.header || count != hi - lo))
	{
		return Ok(Err(Refused::InvalidExit));
	}
	// The written mask has been checked at the local index. Only the
	// induction cell ever needs rebasing before applying the plan.
	out[writer.index] = lo as i64 + j;
	let mut plan = match validate(
		region,
		window,
		store,
		offered,
		None,
		&out[..cells],
		&record,
		returned,
	) {
		Ok(plan) => plan,
		Err(refused) => return Ok(Err(refused)),
	};
	plan.exited.fuel = (real_fuel - (offered - record.fuel)) as usize;
	if window.get(writer.destination_slot as usize) != Some(&writer.destination)
		|| store
			.commit_packed_f64_range(writer.destination, lo, &staged[..count])
			.is_none()
	{
		return Ok(Err(Refused::InvalidExit));
	}
	#[cfg(test)]
	STATS.with(|stats| {
		stats.borrow_mut().committed_bytes += core::mem::size_of_val(&staged[..count]);
	});
	match apply(plan, window, store)? {
		Ok(exit) => Ok(Ok(exit)),
		Err(_) => Err(write_back_invariant()),
	}
}

#[cfg(test)]
#[test]
fn stages_large_intervals_only() {
	assert!(!applies((8 << 20) / size_of::<f64>()));
	assert!(applies((8 << 20) / size_of::<f64>() + 1));
}
