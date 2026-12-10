use super::*;
use crate::experimental_core::value::Type;

pub(crate) const MAX_FILL_DESTINATIONS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fill {
	pub(crate) index: u32,
	pub(crate) limit: u32,
	pub(crate) count: usize,
	pub(crate) stores: [u32; MAX_FILL_DESTINATIONS],
	pub(crate) destinations: [u32; MAX_FILL_DESTINATIONS],
}

impl Fill {
	pub(in super::super) fn collection(self) -> Collection {
		Collection {
			slot: self.destinations[0],
			storage: pair::Storage::Packed,
			second: None,
			ty: Scalar::F64,
			writes: true,
			iteration: false,
			access: CollectionAccess::Fill,
			scratch_bytes: cache::MAX_TRANSIENT_ANALYSIS_BYTES,
		}
	}

	pub(crate) fn ordinal(self, pc: u32) -> Option<usize> {
		self.stores[..self.count].binary_search(&pc).ok()
	}

	pub(crate) fn preceding(self, pc: u32, status: Status) -> usize {
		if status == Status::Continue {
			0
		} else {
			self.stores[..self.count].partition_point(|&store| store < pc)
		}
	}

	pub(in super::super) fn charges(self, rows: usize) -> Option<u64> {
		u64::try_from(rows).ok()?.checked_mul(self.count as u64 + 1)
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Definition {
	Entry,
	Unit,
	One,
	Value,
}

#[derive(Clone, Copy)]
struct Slot {
	definition: Definition,
	read_entry: bool,
}

impl budget::AnalysisPod for Slot {}

impl FunctionContext<'_, '_> {
	#[cold]
	#[inline(never)]
	pub(in super::super) fn prove_fill(
		&self,
		body: &[u32],
		header: u32,
		store: u32,
		destination: u32,
	) -> Result<Option<Fill>, Stop> {
		let Some((header_proof, back, test)) =
			self.write_header(body, header, store, destination, [])?
		else {
			return Ok(None);
		};
		let f = self.f;
		if !f.instructions()[header as usize].is_charged()
			|| f.instructions()[header as usize + 1].is_charged()
		{
			return Ok(None);
		}
		let mut proof = Fill {
			index: header_proof.index,
			limit: header_proof.limit,
			count: 0,
			stores: [0; MAX_FILL_DESTINATIONS],
			destinations: [0; MAX_FILL_DESTINATIONS],
		};
		for pc in header + 2..back {
			if let Some((Op::Set { value, .. }, _)) = packed_store(f, f.operation(pc as usize)?)? {
				if proof.count == MAX_FILL_DESTINATIONS
					|| proof.destinations[..proof.count].contains(&value)
					|| [proof.index, proof.limit, test].contains(&value)
					|| packed_kind_hint(self, header, value)? != Some(Scalar::F64)
				{
					return Ok(None);
				}
				proof.stores[proof.count] = pc;
				proof.destinations[proof.count] = value;
				proof.count += 1;
			}
		}
		let destinations = &proof.destinations[..proof.count];
		let fixed =
			|slot| [proof.index, proof.limit, test].contains(&slot) || destinations.contains(&slot);
		let Some(&last_store) = proof.stores[..proof.count].last() else {
			return Ok(None);
		};
		let Some(entry) = self.static_at(header) else {
			return Ok(None);
		};
		let mut slots = BVec::with_capacity(self.budget, f.slots as usize)?;
		for _ in 0..f.slots {
			slots.push(Slot {
				definition: Definition::Entry,
				read_entry: false,
			})?;
		}
		let mut advanced = false;
		for pc in header + 2..=back {
			let ordinal = proof.ordinal(pc);
			if f.instructions()[pc as usize].is_charged() != ordinal.is_some() {
				return Ok(None);
			}
			if pc == back {
				break;
			}
			let op = f.operation(pc as usize)?;
			if let Some(ordinal) = ordinal {
				let Some((Op::Set { value, index, new }, out)) = packed_store(f, op)? else {
					return Ok(None);
				};
				if value != destinations[ordinal]
					|| index != proof.index
					|| fixed(out)
					|| destinations.contains(&new)
					|| new == test
					|| slots[out as usize].definition != Definition::Unit
				{
					return Ok(None);
				}
				let value = &mut slots[new as usize];
				if value.definition == Definition::Entry {
					if entry[new as usize] != Ty::F64 {
						return Ok(None);
					}
					value.read_entry = true;
				}
				continue;
			}

			let (out, definition) = match op {
				Op::Literal {
					out,
					value: Value::I64(1),
				} => (out, Definition::One),
				Op::Literal {
					out,
					value: Value::Unit,
				}
				| Op::Release { value: out } => (out, Definition::Unit),
				Op::Literal {
					out,
					value: Value::I64(_) | Value::F64(_),
				} if pc < last_store => (out, Definition::Value),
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
				} if pc > last_store
					&& out == proof.index
					&& lhs == proof.index
					&& slots[rhs as usize].definition == Definition::One
					&& !advanced =>
				{
					advanced = true;
					continue;
				}
				Op::Binary { out, op, .. } | Op::AssignBinary { out, op, .. }
					if pc < last_store && ARITH.contains(&op) =>
				{
					(out, Definition::Value)
				}
				Op::Unary {
					out,
					op: Unary::Neg,
					..
				}
				| Op::Cast {
					out,
					tag: Type::F64,
					..
				}
				| Op::Copy { out, .. }
					if pc < last_store =>
				{
					(out, Definition::Value)
				}
				_ => return Ok(None),
			};
			if fixed(out) {
				return Ok(None);
			}
			for input in reads(op, Scalar::I64)
				.into_iter()
				.flatten()
				.map(|(slot, _)| slot)
				.chain(copy_source(op))
			{
				if destinations.contains(&input) || input == test {
					return Ok(None);
				}
				let slot = &mut slots[input as usize];
				if slot.definition == Definition::Entry {
					if input != proof.index && !matches!(entry[input as usize], Ty::I64 | Ty::F64) {
						return Ok(None);
					}
					slot.read_entry = true;
				}
			}
			slots[out as usize].definition = definition;
		}
		let invariant = slots
			.iter()
			.all(|s| !s.read_entry || s.definition == Definition::Entry);
		Ok((advanced && invariant).then_some(proof))
	}
}
