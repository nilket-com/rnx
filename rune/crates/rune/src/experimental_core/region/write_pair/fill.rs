use super::*;
use crate::experimental_core::value::Type;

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
	) -> Result<Option<WritePair>, Stop> {
		let Some((proof, back, test)) = self.write_header(body, header, store, destination, [])?
		else {
			return Ok(None);
		};
		let f = self.f;
		let fixed = [destination, proof.index, proof.limit, test];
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
			if f.instructions()[pc as usize].is_charged() != (pc == store) {
				return Ok(None);
			}
			if pc == back {
				break;
			}
			let op = f.operation(pc as usize)?;
			if pc == store {
				let Some((Op::Set { value, index, new }, out)) = packed_store(f, op)? else {
					return Ok(None);
				};
				if value != destination
					|| index != proof.index
					|| fixed.contains(&out)
					|| [destination, test].contains(&new)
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
				} if pc < store => (out, Definition::Value),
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
				} if pc > store
					&& out == proof.index
					&& lhs == proof.index
					&& slots[rhs as usize].definition == Definition::One
					&& !advanced =>
				{
					advanced = true;
					continue;
				}
				Op::Binary { out, op, .. } | Op::AssignBinary { out, op, .. }
					if pc < store && ARITH.contains(&op) =>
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
					if pc < store =>
				{
					(out, Definition::Value)
				}
				_ => return Ok(None),
			};
			if fixed.contains(&out) {
				return Ok(None);
			}
			for input in reads(op, Scalar::I64)
				.into_iter()
				.flatten()
				.map(|(slot, _)| slot)
				.chain(copy_source(op))
			{
				if input == destination || input == test {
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
