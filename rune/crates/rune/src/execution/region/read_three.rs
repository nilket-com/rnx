//! The mixed packed read entry extends the shared scalar loop proof with
//! three fixed receiver slots. The constructor trace only selects kinds.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReadThree {
	pub(crate) slot: u32,
	pub(crate) kinds: [Scalar; 3],
}

#[cold]
#[inline(never)]
pub(super) fn prove(
	context: &FunctionContext<'_, '_>,
	body: &[u32],
	header: u32,
	roots: [u32; 3],
	third_pc: u32,
) -> Result<Result<Collection, RegionRefusal>, Error> {
	let f = context.f;
	let mut kinds = [Scalar::I64; 3];
	for (slot, kind) in roots.into_iter().zip(&mut kinds) {
		match packed_kind_hint(context, header, slot)? {
			Some(k @ (Scalar::I64 | Scalar::F64)) => *kind = k,
			_ => return Ok(Err(RegionRefusal::CollectionSlot { pc: third_pc })),
		}
	}
	if kinds.iter().filter(|&&kind| kind == Scalar::I64).count() != 1 {
		return Ok(Err(RegionRefusal::CollectionSlot { pc: third_pc }));
	}
	for &pc in body {
		let op = f.operation(pc as usize)?;
		let invalid_use = if let Some(Op::Get { out, value, index }) = packed_read(f, op)? {
			!roots.contains(&value) || roots.contains(&out) || roots.contains(&index)
		} else {
			if matches!(
				op,
				Op::Get { .. }
					| Op::Set { .. }
					| Op::Push { .. }
					| Op::Len { .. }
					| Op::Call {
						function: code::ARRAY_SET | code::ARRAY_LEN,
						..
					}
			) {
				return Ok(Err(RegionRefusal::Op { pc }));
			}
			let (args, fixed) = footprint(f, op)?;
			args.iter()
				.copied()
				.chain(fixed.into_iter().flatten())
				.any(|slot| roots.contains(&slot))
		};
		if invalid_use {
			return Ok(Err(RegionRefusal::CollectionSlot { pc }));
		}
	}
	Ok(Ok(Collection {
		storage: pair::Storage::Packed,
		slot: roots[0],
		second: Some(roots[1]),
		ty: kinds[0],
		access: CollectionAccess::ReadThree(ReadThree {
			slot: roots[2],
			kinds,
		}),
		iteration: false,
		writes: false,
		scratch_bytes: 0,
	}))
}
