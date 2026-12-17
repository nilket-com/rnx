//! The fixed-destination writer with zero or one mutable floating-point live-in.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
	Unknown,
	F64,
	Unit,
	One,
}

#[derive(Clone, Copy)]
struct Fact {
	origin: Origin,
	read_entry: bool,
	writes: u8,
}

impl budget::AnalysisPod for Fact {}

fn read_f64(facts: &mut [Fact], slot: u32) -> Result<bool, Stop> {
	let fact = facts.get_mut(slot as usize).ok_or_else(invalid)?;
	if fact.origin != Origin::F64 {
		return Ok(false);
	}
	fact.read_entry |= fact.writes == 0;
	Ok(true)
}

#[cold]
#[inline(never)]
pub(super) fn prove<const N: usize>(
	context: &FunctionContext<'_, '_>,
	header: u32,
	back: u32,
	test: u32,
	destination: u32,
	sources: [u32; N],
	proof: WritePair,
) -> Result<Option<WritePair>, Stop> {
	let index = proof.index;
	let fixed = |slot| {
		slot == destination || slot == index || slot == proof.limit || sources.contains(&slot)
	};
	let f = context.f;
	// The predecessor ends in the initial zero assignment to the index. Use
	// its types for the first iteration and prove the one mutable live-in
	// still has that type on the back edge.
	let Some(entry) = context.static_at(header - 1) else {
		return Ok(None);
	};
	let mut facts = BVec::with_capacity(context.budget, entry.len())?;
	for (slot, ty) in entry.iter().enumerate() {
		let origin = if *ty == Ty::F64 && slot as u32 != test && !fixed(slot as u32) {
			Origin::F64
		} else {
			Origin::Unknown
		};
		facts.push(Fact {
			origin,
			read_entry: false,
			writes: 0,
		})?;
	}

	let mut read_sources = [false; N];
	let mut advanced = false;
	let mut repeated = false;
	for pc in header + 2..back {
		let instruction = f.instructions().get(pc as usize).ok_or_else(invalid)?;
		if instruction.is_charged()
			&& pc != proof.store
			&& !(proof.after_store_charge && pc == proof.store + 1)
		{
			return Ok(None);
		}
		let op = f.operation(pc as usize)?;
		let get = |slot: u32| facts.get(slot as usize).copied().ok_or_else(invalid);
		let (out, origin) = match op {
			Op::Literal {
				out,
				value: Value::I64(1),
			} if pc > proof.store => (out, Origin::One),
			Op::Literal {
				out,
				value: Value::Unit,
			} => (out, Origin::Unit),
			Op::Release { value: out } if get(out)?.writes != 0 => (out, Origin::Unit),
			Op::Literal {
				out,
				value: Value::F64(_),
			} if pc < proof.store => (out, Origin::F64),
			Op::Binary {
				out,
				op: Binary::Add,
				lhs,
				rhs,
			}
			| Op::AssignBinary {
				out,
				op: Binary::Add,
				lhs,
				rhs,
			} if pc > proof.store
				&& !advanced
				&& out == index
				&& lhs == index
				&& get(rhs)?.origin == Origin::One =>
			{
				advanced = true;
				continue;
			}
			Op::Binary { out, op, lhs, rhs } | Op::AssignBinary { out, op, lhs, rhs }
				if pc < proof.store && float_binary(op) && !COMPARE.contains(&op) =>
			{
				if !read_f64(&mut facts, lhs)? || !read_f64(&mut facts, rhs)? {
					return Ok(None);
				}
				(out, Origin::F64)
			}
			Op::Unary {
				out,
				op: Unary::Neg,
				value,
			}
			| Op::Copy { out, value }
				if pc < proof.store =>
			{
				if !read_f64(&mut facts, value)? {
					return Ok(None);
				}
				(out, Origin::F64)
			}
			Op::Call { .. } if pc == proof.store => {
				let Some((
					Op::Set {
						value,
						index: at,
						new,
					},
					out,
				)) = packed_store(f, op)?
				else {
					return Ok(None);
				};
				let new = get(new)?;
				if value != destination
					|| at != index
					|| new.origin != Origin::F64
					|| new.writes == 0
					|| fixed(out)
					|| get(out)?.origin != Origin::Unit
				{
					return Ok(None);
				}
				// ARRAY_SET's result slot is already unit. The projected store
				// does not write it into the scalar continuation.
				continue;
			}
			Op::Call { .. } if pc < proof.store => {
				let Some(Op::Get {
					out,
					value,
					index: at,
				}) = packed_read(f, op)?
				else {
					return Ok(None);
				};
				let Some(i) = sources.iter().position(|&source| source == value) else {
					return Ok(None);
				};
				repeated |= read_sources[i];
				if at != index {
					return Ok(None);
				}
				read_sources[i] = true;
				(out, Origin::F64)
			}
			_ => return Ok(None),
		};
		if fixed(out) || out == test {
			return Ok(None);
		}
		let fact = facts.get_mut(out as usize).ok_or_else(invalid)?;
		fact.origin = origin;
		fact.writes = fact.writes.saturating_add(1);
	}

	let mut carried = facts
		.iter()
		.filter(|fact| fact.read_entry && fact.writes != 0);
	if !advanced || !read_sources.into_iter().all(|read| read) {
		return Ok(None);
	}
	// An entry read is sticky even if its value dies before the store.
	// Repeated reads are new only for independent single-source loops.
	let family = match carried.next() {
		Some(carry)
			if N == 1
				&& !repeated
				&& carry.writes == 1
				&& carry.origin == Origin::F64
				&& carried.next().is_none() =>
		{
			Family::Carried
		}
		Some(_) => return Ok(None),
		None if proof.after_store_charge && N == 1 => return Ok(None),
		None if proof.after_store_charge => Family::Staged,
		None => Family::Independent,
	};
	Ok(Some(WritePair { family, ..proof }))
}
