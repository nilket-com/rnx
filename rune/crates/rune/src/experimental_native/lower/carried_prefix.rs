//! Scalar prefix for the exact two-charge running-sum writer.
use super::*;
use crate::experimental_core::region::CollectionAccess;

pub(super) struct CarriedPrefix {
	pub(super) index: u32,
	pub(super) limit: u32,
	pub(super) accumulator: u32,
	pub(super) written: u64,
	pub(super) ones: u64,
	pub(super) units: u64,
}

#[cold]
#[inline(never)]
pub(super) fn analyze(region: &Region) -> Option<CarriedPrefix> {
	let CollectionAccess::WritePair(proof) = region.collection?.access else {
		return None;
	};
	if !proof.carried()
		|| !region.writes_pair()
		|| region.tracked != 0
		|| region.header_node != 0
		|| region.cells() > MAX_REGION_SLOTS
	{
		return None;
	}
	let index = region.slots.binary_search(&proof.index).ok()? as u32;
	let limit = region.slots.binary_search(&proof.limit).ok()? as u32;
	let [header, branch, read, add, tail @ .., back] = region.nodes.as_slice() else {
		return None;
	};
	let NodeOp::Compare {
		float: false,
		out: flag,
		op: Binary::Lt,
		lhs,
		rhs,
	} = header.op
	else {
		return None;
	};
	if (lhs, rhs) != (index, limit)
		|| header.charged.is_none()
		|| header.next != Some(Target::Node(1))
		|| branch.charged.is_some()
		|| branch.next.is_some()
		|| !matches!(branch.op, NodeOp::Branch { condition, yes: Target::Node(2), no: Target::Exit(_) } if condition == flag)
		|| back.charged.is_some()
		|| back.next.is_some()
		|| back.op
			!= (NodeOp::Jump {
				target: Target::Node(0),
			}) {
		return None;
	}

	let NodeOp::Get {
		operand: 1,
		out: element,
		index: at,
		ty: Scalar::F64,
		..
	} = read.op
	else {
		return None;
	};
	let NodeOp::Float {
		out: accumulator,
		op: FloatOp::Add,
		lhs: carried,
		rhs: source,
	} = add.op
	else {
		return None;
	};
	if at != index
		|| (carried, source) != (accumulator, element)
		|| region.entry.get(accumulator as usize) != Some(&EntryClass::Guard(Scalar::F64))
		|| [index, limit]
			.iter()
			.any(|&slot| region.entry.get(slot as usize) != Some(&EntryClass::Guard(Scalar::I64)))
		|| [index, limit, flag, element].contains(&accumulator)
		|| [index, limit, flag].contains(&element)
		|| [index, limit].contains(&flag)
	{
		return None;
	}
	for (i, node) in region.nodes[2..region.nodes.len() - 1].iter().enumerate() {
		if node.next != Some(Target::Node(i as u32 + 3))
			|| node.charged.is_some() != matches!(node.op, NodeOp::Set { .. })
		{
			return None;
		}
	}

	let slot_bit = |slot: u32| (slot < region.cells() as u32).then(|| 1u64 << slot);
	let (index_bit, accumulator_bit, flag_bit, element_bit) = (
		slot_bit(index)?,
		slot_bit(accumulator)?,
		slot_bit(flag)?,
		slot_bit(element)?,
	);
	let mut written = index_bit | accumulator_bit | flag_bit | element_bit;
	let mut ones = flag_bit;
	let mut units = 0;
	let mut stored = false;
	let mut advanced = false;
	for node in tail {
		let (slot, one) = match node.op {
			NodeOp::Set { index: at, new, .. } if !stored && at == index && new == accumulator => {
				stored = true;
				continue;
			}
			NodeOp::Arith {
				out,
				op: Binary::Add,
				lhs,
				rhs,
				..
			} if stored
				&& !advanced
				&& out == index
				&& lhs == index
				&& ones & slot_bit(rhs)? != 0 =>
			{
				advanced = true;
				continue;
			}
			NodeOp::Literal {
				out,
				value: 0,
				ty: Scalar::Unit,
			} => (out, false),
			NodeOp::Literal {
				out,
				value: 1,
				ty: Scalar::I64,
			} => (out, true),
			_ => return None,
		};
		if [index, limit, accumulator].contains(&slot) {
			return None;
		}
		let bit = slot_bit(slot)?;
		written |= bit;
		ones &= !bit;
		units &= !bit;
		if one {
			ones |= bit;
		} else {
			units |= bit;
		}
	}
	if !stored || !advanced || (ones | units) & element_bit == 0 {
		return None;
	}
	Some(CarriedPrefix {
		index,
		limit,
		accumulator,
		written,
		ones,
		units,
	})
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit(
	b: &mut FunctionBuilder<'_>,
	j: ir::Value,
	limit: ir::Value,
	fuel: ir::Value,
	initial: ir::Value,
	(dst, dlen): (ir::Value, ir::Value),
	(src, slen): (ir::Value, ir::Value),
	scalar: Block,
	mem: MemFlagsData,
) -> (ir::Value, ir::Value) {
	let zero = b.ins().iconst(types::I64, 0);
	let available = b.ins().umin(dlen, slen);
	let affordable = b.ins().ushr_imm_s(fuel, 1);
	let requested = b.ins().umin(limit, affordable);
	let end = b.ins().umin(available, requested);
	let start = b.ins().icmp_imm_s(IntCC::Equal, j, 0);
	let positive = b.ins().icmp_imm_s(IntCC::SignedGreaterThan, limit, 0);
	let room = b.ins().icmp_imm_s(IntCC::NotEqual, end, 0);
	let eligible = b.ins().band(start, positive);
	let eligible = b.ins().band(eligible, room);
	let head = b.create_block();
	let body = b.create_block();
	let finish = b.create_block();
	let index = b.append_block_param(head, types::I64);
	let accumulator = b.append_block_param(head, types::F64);
	b.ins()
		.brif(eligible, head, &[zero.into(), initial.into()], scalar, &[]);
	b.switch_to_block(head);
	let within = b.ins().icmp(IntCC::UnsignedLessThan, index, end);
	let safe = b.ins().select_spectre_guard(within, index, zero);
	b.ins().brif(within, body, &[], finish, &[]);
	b.switch_to_block(body);
	let bytes = b.ins().ishl_imm_s(safe, 3);
	let daddr = b.ins().iadd(dst, bytes);
	let saddr = b.ins().iadd(src, bytes);
	let bits = b.ins().load(types::I64, mem, saddr, 0);
	let plain = MemFlagsData::new();
	let value = b.ins().bitcast(types::F64, plain, bits);
	let total = b.ins().fadd(accumulator, value);
	let bits = b.ins().bitcast(types::I64, plain, total);
	b.ins().store(mem, bits, daddr, 0);
	let next = b.ins().iadd_imm_s(index, 1);
	b.ins().jump(head, &[next.into(), total.into()]);
	b.switch_to_block(finish);
	(index, accumulator)
}
