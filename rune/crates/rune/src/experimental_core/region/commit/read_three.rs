//! Entry for the mixed, read-only packed capability. The live array borrows
//! end before the validated scalar prefix is published.
use super::*;
use crate::experimental_core::region::pair::{Operand, Storage};
use crate::packed_array::NumericSlice;

#[inline(never)]
pub(crate) fn enter(
	region: &Region,
	window: &mut [Value],
	store: &mut Store,
	cancel_pending: bool,
	fuel: usize,
	room: Room,
	run: impl FnOnce(&Region, &mut [i64], &mut ExitRecord, [NumericSlice<'_>; 3]) -> u32,
) -> Result<core::result::Result<Exited, Refused>> {
	let mut storage = [0i64; MAX_REGION_CELLS];
	let (fuel, iter) = match unbox(
		region,
		window,
		store,
		cancel_pending,
		fuel,
		room,
		&mut storage,
	) {
		Ok(entry) => entry,
		Err(refused) => return Ok(Err(refused)),
	};
	let Some(collection) = region.collection else {
		return Ok(Err(Refused::Window));
	};
	let (Some(second), Some(read)) = (collection.second, collection.read_three()) else {
		return Ok(Err(Refused::Window));
	};
	let slots = [collection.slot, second, read.slot];
	let views = core::array::from_fn::<_, 3, _>(|i| {
		let slot = slots[i];
		let view = store.numeric_array(*window.get(slot as usize)?)?;
		Operand::Packed(view).address(Storage::Packed, read.kinds[i])?;
		Some(view)
	});
	let [Some(first), Some(second), Some(third)] = views else {
		let failed = views
			.iter()
			.position(Option::is_none)
			.expect("view refused");
		return Ok(Err(Refused::Tag {
			slot: slots[failed],
		}));
	};
	let buf = &mut storage[..region.cells()];
	let mut record = ExitRecord::new(fuel);
	let returned = run(region, buf, &mut record, [first, second, third]);
	match validate(region, window, store, fuel, iter, buf, &record, returned) {
		Ok(plan) => apply(plan, window, store),
		Err(refused) => Ok(Err(refused)),
	}
}
