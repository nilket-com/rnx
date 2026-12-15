use super::super::{budget, Fill};
use super::{staged_tiles, *};

#[cfg(test)]
std::thread_local! {
	static REFUSE_PUBLICATION: core::cell::Cell<Option<Value>> = const { core::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn refuse_fill_publication_for_test(owner: Value) {
	REFUSE_PUBLICATION.with(|current| current.set(Some(owner)));
}

/// Each fill call gets a disjoint interval from every destination. The scalar
/// induction variable is global and the reported prefixes are tile-local.
#[cfg(test)]
#[inline(never)]
pub(crate) fn enter(
	region: &Region,
	window: &mut [Value],
	store: &mut Store,
	cancel_pending: bool,
	fuel: usize,
	room: Room,
	run: impl FnMut(&Region, &mut [i64], &mut ExitRecord, &mut [&mut [f64]]) -> Option<u32>,
) -> Result<core::result::Result<Exited, Refused>> {
	enter_with(
		region,
		window,
		store,
		cancel_pending,
		fuel,
		room,
		#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
		None,
		run,
	)
}

#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
pub(crate) mod modular;

#[allow(clippy::too_many_arguments)]
pub(crate) fn enter_with(
	region: &Region,
	window: &mut [Value],
	store: &mut Store,
	cancel_pending: bool,
	fuel: usize,
	room: Room,
	#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
	native: Option<&crate::experimental_native::boundary::NativeRegion>,
	run: impl FnMut(&Region, &mut [i64], &mut ExitRecord, &mut [&mut [f64]]) -> Option<u32>,
) -> Result<core::result::Result<Exited, Refused>> {
	let Some(fill) = region.fills() else {
		return Ok(Err(Refused::Window));
	};
	let mut frame = [0; MAX_REGION_CELLS];
	if let Err(refused) = unbox(
		region,
		window,
		store,
		cancel_pending,
		fuel,
		room,
		&mut frame,
	) {
		return Ok(Err(refused));
	}
	let (Some(&Value::I64(0)), Some(&Value::I64(limit))) = (
		window.get(fill.index as usize),
		window.get(fill.limit as usize),
	) else {
		return Ok(Err(Refused::Store));
	};
	let Ok(len) = usize::try_from(limit) else {
		return Ok(Err(Refused::Store));
	};
	if len == 0 {
		return Ok(Err(Refused::Store));
	}
	let Ok(index) = region.slots.binary_search(&fill.index) else {
		return Ok(Err(Refused::Window));
	};
	let writer = Writer {
		#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
		native,
		#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
		frame: &frame,
		region,
		fill,
		index,
		len,
	};
	match fill.count {
		1 => writer.enter::<1>(window, store, fuel, room, run),
		2 => writer.enter::<2>(window, store, fuel, room, run),
		3 => writer.enter::<3>(window, store, fuel, room, run),
		4 => writer.enter::<4>(window, store, fuel, room, run),
		_ => Ok(Err(Refused::Window)),
	}
}

struct Writer<'a> {
	#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
	native: Option<&'a crate::experimental_native::boundary::NativeRegion>,
	#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
	frame: &'a [i64; MAX_REGION_CELLS],
	region: &'a Region,
	fill: Fill,
	index: usize,
	len: usize,
}

impl Writer<'_> {
	fn enter<const N: usize>(
		&self,
		window: &mut [Value],
		store: &mut Store,
		mut fuel: usize,
		room: Room,
		mut run: impl FnMut(&Region, &mut [i64], &mut ExitRecord, &mut [&mut [f64]]) -> Option<u32>,
	) -> Result<core::result::Result<Exited, Refused>> {
		let mut owners = [Value::Unit; N];
		for (&slot, owner) in self.fill.destinations.iter().zip(&mut owners) {
			let Some(&value) = window.get(slot as usize) else {
				return Ok(Err(Refused::Store));
			};
			*owner = value;
		}
		if store.fill_packed_f64(owners, self.len).is_none() {
			return Ok(Err(Refused::Store));
		}
		let live = staged_tiles::uses_live(self.len);
		let width = staged_tiles::tile_width(self.len);
		let capacity = self
			.region
			.collection
			.unwrap()
			.scratch_bytes
			.min(8 << 20)
			.min(store.native_snapshot_room());
		let budget = budget::Budget::new(capacity);
		let Some(scratch_cells) = width.checked_mul(N) else {
			return Ok(Err(Refused::Store));
		};
		if scratch_cells > capacity / size_of::<f64>() {
			return Ok(Err(Refused::Store));
		}
		#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
		if let Some(path) = self
			.native
			.and_then(|native| modular::admit(self, native, fuel))
		{
			if !live && budget::BVec::<f64>::with_capacity(&budget, scratch_cells).is_err() {
				return Ok(Err(Refused::Store));
			}
			return path.run(self, window, store, owners, fuel).map(Ok);
		}
		let mut scratch = budget::BVec::new(&budget);
		if !live && scratch.resize(scratch_cells, 0.0).is_err() {
			return Ok(Err(Refused::Store));
		}
		#[cfg(test)]
		staged_tiles::STATS.with(|stats| {
			let mut stats = stats.borrow_mut();
			stats.peak_bytes = stats.peak_bytes.max(budget.peak());
		});
		let result = (|| {
			let mut lo = 0;
			loop {
				let rows = width.min(self.len - lo);
				let hi = lo + rows;
				let tile = self.tile(
					window,
					store,
					owners,
					fuel,
					room,
					lo,
					hi,
					live,
					&mut scratch,
					&mut run,
				)?;
				match tile {
					Ok(exit)
						if hi < self.len
							&& exit.status == Status::Fuel
							&& exit.pc == self.region.header as usize
							&& exit.fuel > 0 =>
					{
						lo = hi;
						fuel = exit.fuel;
						#[cfg(test)]
						{
							staged_tiles::STATS.with(|stats| stats.borrow_mut().boundaries += 1);
							if staged_tiles::CANCEL_AFTER_TILE.with(|flag| flag.replace(false)) {
								crate::experimental_core::execute::cancel_at_charge_for_test(Some(
									0,
								));
								return Ok(Ok(staged_tiles::checkpoint(self.region, fuel, false)));
							}
						}
					}
					Ok(exit) => return Ok(Ok(exit)),
					Err(refused) if lo == 0 => return Ok(Err(refused)),
					Err(refused) => {
						let invalid = matches!(refused, Refused::Window | Refused::InvalidExit);
						return Ok(Ok(staged_tiles::checkpoint(self.region, fuel, invalid)));
					}
				}
			}
		})();
		drop(scratch);
		#[cfg(test)]
		staged_tiles::STATS.with(|stats| stats.borrow_mut().bytes_after_release = budget.used());
		result
	}

	#[allow(clippy::too_many_arguments)]
	fn tile<const N: usize>(
		&self,
		window: &mut [Value],
		store: &mut Store,
		owners: [Value; N],
		fuel: usize,
		room: Room,
		lo: usize,
		hi: usize,
		live: bool,
		scratch: &mut [f64],
		run: &mut impl FnMut(&Region, &mut [i64], &mut ExitRecord, &mut [&mut [f64]]) -> Option<u32>,
	) -> Result<core::result::Result<Exited, Refused>> {
		let region = self.region;
		let mut storage = [0; MAX_REGION_CELLS];
		let (real_fuel, _) = match unbox(region, window, store, false, fuel, room, &mut storage) {
			Ok(state) => state,
			Err(refused) => return Ok(Err(refused)),
		};
		let Some(frame) = storage.get_mut(..region.native_cells()) else {
			return Ok(Err(Refused::Window));
		};
		let cells = region.cells();
		let rows = hi - lo;
		frame[self.index] = lo as i64;
		let offered = if hi == self.len {
			real_fuel
		} else {
			let Some(tile_fuel) = self.fill.charges(rows) else {
				return Ok(Err(Refused::Window));
			};
			real_fuel.min(tile_fuel)
		};
		let mut record = ExitRecord::new(offered);
		let status = if live {
			let Some(destinations) = store.fill_packed_f64(owners, self.len) else {
				return Ok(Err(Refused::Store));
			};
			run(
				region,
				frame,
				&mut record,
				&mut destinations.map(|dst| &mut dst[lo..hi]),
			)
		} else {
			let mut tiles = scratch.chunks_exact_mut(rows);
			let mut destinations: [&mut [f64]; N] = core::array::from_fn(|_| tiles.next().unwrap());
			run(region, frame, &mut record, &mut destinations)
		};
		let Some(status) = status else {
			return Ok(Err(Refused::Store));
		};
		#[cfg(test)]
		staged_tiles::STATS.with(|stats| {
			let mut stats = stats.borrow_mut();
			stats.calls += 1;
			stats.last_rows = rows;
			if !live {
				stats.staged_bytes += rows * N * size_of::<f64>();
			}
		});

		let invalid = || {
			if live {
				Err(staged_tiles::live_write_failure(
					self.fill.destinations[0],
					lo,
					hi,
					fuel,
				))
			} else {
				Ok(Err(Refused::InvalidExit))
			}
		};
		let Ok(mut plan) = validate(
			region,
			window,
			store,
			offered,
			None,
			&frame[..cells],
			&record,
			status,
		) else {
			return invalid();
		};
		let Some(row) = frame[self.index]
			.checked_sub(lo as i64)
			.and_then(|row| usize::try_from(row).ok())
		else {
			return invalid();
		};
		let exit = &region.exits[record.exit as usize];
		let count = usize::from(exit.fill_prefix);
		let Some(spent) = self.fill.charges(row) else {
			return invalid();
		};
		let spent = match exit.status {
			Status::Fuel if exit.pc == region.header && row <= rows => Some(spent),
			Status::Continue if hi == self.len && row == rows => spent.checked_add(1),
			Status::Fuel | Status::Retry if row < rows && !exit.restore => {
				spent.checked_add(1 + count as u64)
			}
			_ => None,
		};
		let expected = exit.definite | if row == 0 { 0 } else { exit.maybe };
		let prefixes: [usize; N] =
			core::array::from_fn(|ordinal| row + usize::from(ordinal < count));
		if spent != offered.checked_sub(record.fuel)
			|| record.written != expected
			|| prefixes
				.iter()
				.zip(&frame[cells..])
				.any(|(&prefix, &reported)| {
					prefix > rows || i64::try_from(prefix).ok() != Some(reported)
				})
			|| (offered < real_fuel
				&& exit.status != Status::Retry
				&& (exit.status != Status::Fuel || exit.pc != region.header || row != rows))
		{
			return invalid();
		}
		if !live {
			#[cfg(test)]
			let owners = REFUSE_PUBLICATION.with(|current| {
				let mut owners = owners;
				if let Some(owner) = current.take() {
					owners[N - 1] = owner;
				}
				owners
			});
			let Some(destinations) = store.fill_packed_f64(owners, self.len) else {
				return invalid();
			};
			// All publication borrows and all counts have been validated.
			for ((destination, staged), prefix) in destinations
				.into_iter()
				.zip(scratch.chunks_exact(rows))
				.zip(prefixes)
			{
				destination[lo..lo + prefix].copy_from_slice(&staged[..prefix]);
			}
		}
		#[cfg(test)]
		staged_tiles::STATS.with(|stats| {
			stats.borrow_mut().committed_bytes += prefixes.iter().sum::<usize>() * size_of::<f64>();
		});
		plan.exited.fuel = (real_fuel - (offered - record.fuel)) as usize;
		match apply(plan, window, store) {
			Ok(Ok(exit)) => Ok(Ok(exit)),
			_ if live => invalid(),
			Ok(Err(_)) => Err(write_back_invariant()),
			Err(error) => Err(error),
		}
	}
}
