//! A bounded transaction for the existing packed F64 write entries. The native
//! call sees a tile-relative frame and slices. The VM sees only charged work
//! in the original frame and the committed prefix of the live destination.
//! The sealed carried writer can instead store directly. A malformed exit on
//! that route is terminal because none of its live stores can be rolled back.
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
const LIVE_WIDTH: usize = 16_384;

pub(super) fn tile_width(len: usize) -> usize {
	width_for(len, TILE_WIDTH)
}

pub(crate) fn writer_width<const LIVE: bool>(len: usize, capacity: usize) -> usize {
	// Live calls allocate no scratch, but retain the original admission floor.
	// Use the narrow tile when the larger offer would refuse an existing call.
	if LIVE && uses_live(len) && capacity / size_of::<f64>() >= LIVE_WIDTH {
		width_for(len, LIVE_WIDTH)
	} else {
		tile_width(len)
	}
}

fn width_for(len: usize, default: usize) -> usize {
	let width = if applies(len) { default } else { len };
	#[cfg(test)]
	let width = TEST_WIDTH.with(|current| current.get().unwrap_or(width));
	width.min(len)
}

pub(super) fn applies(len: usize) -> bool {
	#[cfg(test)]
	if TEST_WIDTH.with(|width| width.get().is_some_and(|width| len > width)) {
		return true;
	}
	uses_live(len)
}

pub(super) fn uses_live(len: usize) -> bool {
	len >= 65_536
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TileStats {
	pub(crate) calls: usize,
	pub(crate) boundaries: usize,
	pub(crate) staged_bytes: usize,
	pub(crate) copied_out_bytes: usize,
	pub(crate) committed_bytes: usize,
	pub(crate) peak_bytes: usize,
	pub(crate) last_rows: usize,
	pub(crate) bytes_after_release: usize,
}

#[cfg(test)]
std::thread_local! {
	static TEST_WIDTH: core::cell::Cell<Option<usize>> = const { core::cell::Cell::new(None) };
	static CANCEL_SEAM: core::cell::Cell<Option<usize>> = const { core::cell::Cell::new(None) };
	pub(super) static CANCEL_AFTER_TILE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
	pub(super) static STATS: core::cell::RefCell<TileStats> = core::cell::RefCell::default();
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
pub(crate) fn cancel_at_seam_for_test(seam: Option<usize>) {
	CANCEL_SEAM.set(seam);
}

#[cfg(test)]
pub(crate) fn take_tile_stats() -> TileStats {
	STATS.with(|stats| core::mem::take(&mut *stats.borrow_mut()))
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub(super) fn enter<const N: usize, const LIVE: bool>(
	region: &Region,
	writer: Writer,
	window: &mut [Value],
	store: &mut Store,
	fuel: usize,
	room: Room,
	capacity: usize,
	run: impl FnMut(&Region, &mut [i64], &mut ExitRecord, &mut [f64], [&[f64]; N]) -> Option<u32>,
) -> Result<core::result::Result<Exited, Refused>> {
	let width = writer_width::<LIVE>(writer.len, capacity);
	let Ok(limit) = region.slots.binary_search(&writer.proof.limit) else {
		return Ok(Err(Refused::Window));
	};
	let Some((original, _)) = writer.views::<N>(store) else {
		return Ok(Err(Refused::Store));
	};
	if LIVE {
		if width > capacity / size_of::<f64>() {
			return Ok(Err(Refused::Store));
		}
		return run_tiles::<N, LIVE>(
			region,
			&writer,
			limit,
			window,
			store,
			fuel,
			room,
			width,
			&mut [],
			run,
		);
	}
	let budget = budget::Budget::new(capacity);
	let Ok(mut scratch) = budget::BVec::with_capacity(&budget, width) else {
		return Ok(Err(Refused::Store));
	};
	if scratch.copy_reserved(&original[..width]).is_err() {
		return Ok(Err(Refused::Store));
	}
	#[cfg(test)]
	STATS.with(|stats| {
		let mut stats = stats.borrow_mut();
		stats.peak_bytes = stats.peak_bytes.max(budget.peak());
	});
	let result = run_tiles::<N, LIVE>(
		region,
		&writer,
		limit,
		window,
		store,
		fuel,
		room,
		width,
		&mut scratch,
		run,
	);
	drop(scratch);
	#[cfg(test)]
	STATS.with(|stats| stats.borrow_mut().bytes_after_release = budget.used());
	result
}

#[allow(clippy::too_many_arguments)]
fn run_tiles<const N: usize, const LIVE: bool>(
	region: &Region,
	writer: &Writer,
	limit: usize,
	window: &mut [Value],
	store: &mut Store,
	mut fuel: usize,
	room: Room,
	width: usize,
	scratch: &mut [f64],
	mut run: impl FnMut(&Region, &mut [i64], &mut ExitRecord, &mut [f64], [&[f64]; N]) -> Option<u32>,
) -> Result<core::result::Result<Exited, Refused>> {
	let mut lo = 0;
	loop {
		let rows = width.min(writer.len - lo);
		let hi = lo + rows;
		let staged = if LIVE {
			&mut [][..]
		} else {
			&mut scratch[..rows]
		};
		let result = tile::<N, LIVE>(
			region, writer, limit, window, store, fuel, room, lo, hi, staged, &mut run,
		)?;
		match result {
			Ok(exited) if hi < writer.len && exited.status == Status::Fuel && exited.fuel > 0 => {
				lo = hi;
				fuel = exited.fuel;
				#[cfg(test)]
				{
					STATS.with(|stats| stats.borrow_mut().boundaries += 1);
					if CANCEL_AFTER_TILE.with(|flag| flag.replace(false))
						|| CANCEL_SEAM.get() == Some(lo / width)
					{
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

pub(super) fn checkpoint(region: &Region, fuel: usize, rejected_tile: bool) -> Exited {
	Exited {
		status: Status::Replay,
		pc: region.header as usize,
		fuel,
		rejected_tile,
	}
}

#[allow(clippy::too_many_arguments)]
fn tile<const N: usize, const LIVE: bool>(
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
	run: &mut impl FnMut(&Region, &mut [i64], &mut ExitRecord, &mut [f64], [&[f64]; N]) -> Option<u32>,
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
	let returned = if LIVE {
		let mut owners = [writer.source; N];
		if let Some(third) = writer.third {
			owners[1] = third;
		}
		let Some((destination, sources)) =
			store.in_place_packed_f64(writer.destination, owners, writer.len)
		else {
			return Ok(Err(Refused::Store));
		};
		let Some(status) = run(
			region,
			out,
			&mut record,
			&mut destination[lo..hi],
			sources.map(|s| &s[lo..hi]),
		) else {
			return Ok(Err(Refused::Store));
		};
		#[cfg(test)]
		STATS.with(|stats| {
			let mut stats = stats.borrow_mut();
			stats.calls += 1;
			stats.last_rows = hi - lo;
		});
		status
	} else {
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
		let Some(status) = run(
			region,
			out,
			&mut record,
			staged,
			inputs.map(|input| &input[lo..hi]),
		) else {
			return Ok(Err(Refused::Store));
		};
		status
	};

	let invalid = || {
		if LIVE {
			Err(live_write_failure(writer.destination_slot, lo, hi, fuel))
		} else {
			Ok(Err(Refused::InvalidExit))
		}
	};
	let j = out[writer.index];
	let count = writer
		.proof
		.prefix(region.header, hi - lo, j, out[cells], offered, &record);
	let Some(count) = count else {
		return invalid();
	};
	let Some(exit) = region.exits.get(record.exit as usize) else {
		return invalid();
	};
	let expected = exit.definite | if j == 0 { 0 } else { exit.maybe };
	if record.written != expected
		|| (offered < real_fuel
			&& (exit.status != Status::Fuel || exit.pc != region.header || count != hi - lo))
	{
		return invalid();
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
		Err(_) => return invalid(),
	};
	plan.exited.fuel = (real_fuel - (offered - record.fuel)) as usize;
	if window.get(writer.destination_slot as usize) != Some(&writer.destination) {
		return invalid();
	}
	if !LIVE {
		let prefix = &staged[..count];
		if store
			.commit_packed_f64_range(writer.destination, lo, prefix)
			.is_none()
		{
			return invalid();
		}
		#[cfg(test)]
		STATS.with(|stats| stats.borrow_mut().copied_out_bytes += core::mem::size_of_val(prefix));
	}
	#[cfg(test)]
	STATS.with(|stats| {
		stats.borrow_mut().committed_bytes += count * size_of::<f64>();
	});
	match apply(plan, window, store) {
		Ok(Ok(exit)) => Ok(Ok(exit)),
		_ if LIVE => invalid(),
		Ok(Err(_)) => Err(write_back_invariant()),
		Err(error) => Err(error),
	}
}

#[cold]
#[inline(never)]
pub(super) fn live_write_failure(slot: u32, lo: usize, hi: usize, checkpoint_fuel: usize) -> Error {
	use crate::experimental_core::error::Detail;
	Error::new(
		ErrorKind::InvalidCode,
		"native packed write contract violation",
	)
	.with_detail(Detail::NativePackedWriteExit {
		slot,
		lo,
		hi,
		checkpoint_fuel,
	})
}

#[cfg(test)]
#[test]
fn stages_large_intervals_only() {
	assert!(!applies(65_535));
	assert!(applies(65_536));
	assert!(applies((8 << 20) / size_of::<f64>() + 1));
	assert_eq!(writer_width::<true>(65_535, 131_072), 65_535);
	assert_eq!(writer_width::<true>(65_536, 131_071), 1024);
	assert_eq!(writer_width::<true>(65_536, 131_072), 16_384);
	assert_eq!(writer_width::<false>(65_536, 131_072), 1024);
	assert_eq!(tile_width(65_536), 1024);
	set_tile_width_for_test(Some(1024));
	assert_eq!(writer_width::<true>(65_536, 131_072), 1024);
	set_tile_width_for_test(None);
}

#[cfg(all(
	test,
	feature = "native-code",
	target_arch = "x86_64",
	target_os = "linux"
))]
pub(super) fn armed() -> bool {
	TEST_WIDTH.get().is_some() || CANCEL_SEAM.get().is_some() || CANCEL_AFTER_TILE.get()
}
