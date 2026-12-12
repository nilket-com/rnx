//! Structural two-charge proof for a packed fused writer.
use super::*;
use crate::experimental_core::region::CollectionAccess;

pub(super) struct FusedPrefix {
	pub(super) index: u32,
	pub(super) limit: u32,
	pub(super) written: u64,
	pub(super) ones: u64,
	pub(super) units: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Last {
	Entry,
	Index,
	One,
	Unit,
	FirstX,
	Y,
	SecondX,
	Product,
	Sum,
}

#[cold]
#[inline(never)]
pub(super) fn analyze(region: &Region) -> Option<FusedPrefix> {
	let CollectionAccess::WriteThree { proof, .. } = region.collection?.access else {
		return None;
	};
	if !region.writes_three()
		|| region.tracked != 0
		|| region.header_node != 0
		|| region.cells() > MAX_REGION_SLOTS
	{
		return None;
	}
	let index = region.slots.binary_search(&proof.index).ok()? as u32;
	let limit = region.slots.binary_search(&proof.limit).ok()? as u32;
	if index == limit
		|| [index, limit]
			.iter()
			.any(|&id| region.entry.get(id as usize) != Some(&EntryClass::Guard(Scalar::I64)))
	{
		return None;
	}

	let [header, branch, body @ .., back] = region.nodes.as_slice() else {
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
		|| flag == index
		|| flag == limit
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

	let mut last = [Last::Entry; MAX_REGION_SLOTS];
	let last = last.get_mut(..region.cells())?;
	*last.get_mut(index as usize)? = Last::Index;
	*last.get_mut(flag as usize)? = Last::One;
	let mut reads = [0; 2];
	let mut product = false;
	let mut sum = false;
	let mut stored = false;
	let mut advanced = false;
	for (i, node) in body.iter().enumerate() {
		if node.next != Some(Target::Node(i as u32 + 3))
			|| node.charged.is_some() != matches!(node.op, NodeOp::Set { .. })
		{
			return None;
		}
		let (out, value) = match node.op {
			NodeOp::Get {
				operand: 1,
				out,
				index: at,
				ty: Scalar::F64,
				..
			} if at == index && !stored && reads[0] == 0 => {
				reads[0] = 1;
				(out, Last::FirstX)
			}
			NodeOp::Get {
				operand: 2,
				out,
				index: at,
				ty: Scalar::F64,
				..
			} if at == index && !stored && reads[1] == 0 => {
				reads[1] = 1;
				(out, Last::Y)
			}
			NodeOp::Get {
				operand: 1,
				out,
				index: at,
				ty: Scalar::F64,
				..
			} if at == index && !stored && reads == [1, 1] && product => {
				reads[0] = 2;
				(out, Last::SecondX)
			}
			NodeOp::Float {
				out,
				op: FloatOp::Mul,
				lhs,
				rhs,
			} if !stored
				&& !product
				&& *last.get(lhs as usize)? == Last::FirstX
				&& *last.get(rhs as usize)? == Last::Y =>
			{
				product = true;
				(out, Last::Product)
			}
			NodeOp::Float {
				out,
				op: FloatOp::Add,
				lhs,
				rhs,
			} if !stored
				&& !sum
				&& *last.get(lhs as usize)? == Last::Product
				&& *last.get(rhs as usize)? == Last::SecondX =>
			{
				sum = true;
				(out, Last::Sum)
			}
			NodeOp::Set { index: at, new, .. }
				if !stored && at == index && *last.get(new as usize)? == Last::Sum =>
			{
				stored = true;
				continue;
			}
			NodeOp::Literal {
				out,
				value: 0,
				ty: Scalar::Unit,
			} => (out, Last::Unit),
			NodeOp::Literal {
				out,
				value: 1,
				ty: Scalar::I64,
			} => (out, Last::One),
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
				&& *last.get(rhs as usize)? == Last::One =>
			{
				advanced = true;
				(out, Last::Index)
			}
			_ => return None,
		};
		if out == limit || (out == index && value != Last::Index) {
			return None;
		}
		*last.get_mut(out as usize)? = value;
	}
	if !stored || !advanced || reads != [2, 1] {
		return None;
	}

	let mut written = 0;
	let mut ones = 0;
	let mut units = 0;
	for (slot, &value) in last.iter().enumerate() {
		let bit = 1_u64 << slot;
		match value {
			Last::Entry => continue,
			Last::Index => {}
			Last::One => ones |= bit,
			Last::Unit => units |= bit,
			// This subset has no surviving F64 temporaries.
			_ => return None,
		}
		written |= bit;
	}
	Some(FusedPrefix {
		index,
		limit,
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
	[(dst, dlen), (x, xlen), (y, ylen)]: [(ir::Value, ir::Value); 3],
	scalar: Block,
	mem: MemFlagsData,
) -> ir::Value {
	let zero = b.ins().iconst(types::I64, 0);
	let available = b.ins().umin(dlen, xlen);
	let available = b.ins().umin(available, ylen);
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
	let pairs = b.create_block();
	let pair_body = b.create_block();
	let tail = b.create_block();
	let index = b.append_block_param(head, types::I64);
	let pair_index = b.append_block_param(pairs, types::I64);
	let wide = types::F64X2;
	let memory = MemFlagsData::new().with_notrap();
	// A singleton slice cannot supply two fallback lanes. Give a
	// mispredicted pair a private, initialized two-cell scratch view.
	let slot = b.create_sized_stack_slot(ir::StackSlotData::new(
		ir::StackSlotKind::ExplicitSlot,
		16,
		3,
	));
	let scratch = b.ins().stack_addr(types::I64, slot, 0);
	b.ins().stack_store(types::I64, zero, slot, 0);
	b.ins().stack_store(types::I64, zero, slot, 8);
	let room_for_pair = b
		.ins()
		.icmp_imm_s(IntCC::UnsignedGreaterThanOrEqual, end, 2);
	let pair_dst = b.ins().select_spectre_guard(room_for_pair, dst, scratch);
	let pair_x = b.ins().select_spectre_guard(room_for_pair, x, scratch);
	let pair_y = b.ins().select_spectre_guard(room_for_pair, y, scratch);
	b.ins().brif(eligible, pairs, &[zero.into()], scalar, &[]);
	b.switch_to_block(pairs);
	let even_end = b.ins().band_imm_s(end, -2);
	let done_pair = b
		.ins()
		.icmp(IntCC::UnsignedLessThanOrEqual, even_end, pair_index);
	let safe_pair = b.ins().select_spectre_guard(done_pair, zero, pair_index);
	b.ins().brif(done_pair, tail, &[], pair_body, &[]);
	b.switch_to_block(pair_body);
	let pair_offset = b.ins().ishl_imm_s(safe_pair, 3);
	let address_dst = b.ins().iadd(pair_dst, pair_offset);
	let address_x = b.ins().iadd(pair_x, pair_offset);
	let address_y = b.ins().iadd(pair_y, pair_offset);
	let lanes_x = b.ins().load(wide, memory, address_x, 0);
	let lanes_y = b.ins().load(wide, memory, address_y, 0);
	let products = b.ins().fmul(lanes_x, lanes_y);
	let sums = b.ins().fadd(products, lanes_x);
	b.ins().store(memory, sums, address_dst, 0);
	let next_pair = b.ins().iadd_imm_s(pair_index, 2);
	b.ins().jump(pairs, &[next_pair.into()]);
	b.switch_to_block(tail);
	b.ins().jump(head, &[pair_index.into()]);
	b.switch_to_block(head);
	let within = b.ins().icmp(IntCC::UnsignedLessThan, index, end);
	let safe = b.ins().select_spectre_guard(within, index, zero);
	b.ins().brif(within, body, &[], finish, &[]);
	b.switch_to_block(body);
	let bytes = b.ins().ishl_imm_s(safe, 3);
	let daddr = b.ins().iadd(dst, bytes);
	let xaddr = b.ins().iadd(x, bytes);
	let yaddr = b.ins().iadd(y, bytes);
	let a = b.ins().load(types::I64, mem, xaddr, 0);
	let c = b.ins().load(types::I64, mem, yaddr, 0);
	let plain = MemFlagsData::new();
	let a = b.ins().bitcast(types::F64, plain, a);
	let c = b.ins().bitcast(types::F64, plain, c);
	let product = b.ins().fmul(a, c);
	let sum = b.ins().fadd(product, a);
	let bits = b.ins().bitcast(types::I64, plain, sum);
	b.ins().store(mem, bits, daddr, 0);
	let next = b.ins().iadd_imm_s(index, 1);
	b.ins().jump(head, &[next.into()]);
	b.switch_to_block(finish);
	index
}
