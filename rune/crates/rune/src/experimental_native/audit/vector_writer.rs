//! Validate the wide row against the sealed writer's operand roles, physical
//! lengths, charge budget and the two consecutive induction values.
use super::writer_prefix::{def, field, integer, minimum};
use super::*;
use cranelift_codegen::flowgraph::ControlFlowGraph;
use ir::{condcodes::IntCC, Block, BlockCall, Function, Inst, Value};

pub(super) struct Proof {
	pub(super) pair_head: Block,
	pub(super) tail_head: Block,
	pub(super) tail_body: Block,
	pub(super) finish: Block,
	pub(super) index: Value,
	pub(super) end: Value,
	pub(super) allowed: Vec<Inst>,
}

fn branch(f: &Function, block: Block) -> Option<(Value, [BlockCall; 2])> {
	match f.dfg.insts[f.layout.last_inst(block)?] {
		InstructionData::Brif { arg, blocks, .. } => Some((arg, blocks)),
		_ => None,
	}
}

// Only the second edge of the exact exit test may reach wide memory.
fn fall_through(f: &Function, cfg: &ControlFlowGraph, body: Block, guard: Value) -> bool {
	let mut preds = cfg.pred_iter(body);
	let Some(pred) = preds.next() else {
		return false;
	};
	let pool = &f.dfg.value_lists;
	preds.next().is_none()
		&& matches!(f.dfg.insts[pred.inst],InstructionData::Brif{arg,blocks,..}
		if f.dfg.resolve_aliases(arg)==guard && blocks[1].block(pool)==body && blocks[0].block(pool)!=body)
}

fn jump(f: &Function, block: Block) -> Option<BlockCall> {
	match f.dfg.insts[f.layout.last_inst(block)?] {
		InstructionData::Jump { destination, .. } => Some(destination),
		_ => None,
	}
}

fn arg(f: &Function, edge: BlockCall) -> Option<Value> {
	edge.args(&f.dfg.value_lists).next()?.as_value()
}

fn op<const N: usize>(f: &Function, v: Value, code: Opcode) -> Option<[Value; N]> {
	let inst = def(f, v)?;
	(f.dfg.insts[inst].opcode() == code).then_some(())?;
	f.dfg.inst_args(inst).try_into().ok()
}

fn relation(f: &Function, value: Value, cond: IntCC) -> Option<[Value; 2]> {
	match f.dfg.insts[def(f, value)?] {
		InstructionData::IntCompare {
			cond: actual, args, ..
		} if actual == cond => Some(args),
		_ => None,
	}
}

fn plus(f: &Function, v: Value, base: Value, offset: i64) -> bool {
	op(f, v, Opcode::Iadd).is_some_and(|[a, b]| {
		(a == base && integer(f, b) == Some(offset)) || (b == base && integer(f, a) == Some(offset))
	})
}

fn stack_offset(f: &Function, v: Value) -> Option<i32> {
	let InstructionData::StackAddr {
		stack_slot, offset, ..
	} = f.dfg.insts[def(f, v)?]
	else {
		return None;
	};
	let slot = &f.sized_stack_slots[stack_slot];
	(f.sized_stack_slots.len() == 1
		&& slot.kind == ir::StackSlotKind::ExplicitSlot
		&& slot.size == 16)
		.then_some(i32::from(offset))
}

fn vector_address(
	f: &Function,
	v: Value,
	end: Value,
	guard: Value,
	row: Value,
) -> Option<(Value, Value)> {
	let args = op::<2>(f, v, Opcode::Iadd)?;
	let (pointer, offset) = if op::<2>(f, args[0], Opcode::Ishl).is_some() {
		(args[1], args[0])
	} else {
		(args[0], args[1])
	};
	let [condition, base, scratch] = op(f, pointer, Opcode::SelectSpectreGuard)?;
	let [bound, two] = relation(f, condition, IntCC::UnsignedGreaterThanOrEqual)?;
	let [index, shift] = op(f, offset, Opcode::Ishl)?;
	let [cmp, zero, selected] = op(f, index, Opcode::SelectSpectreGuard)?;
	(bound == end
		&& integer(f, two) == Some(2)
		&& stack_offset(f, scratch) == Some(0)
		&& integer(f, shift) == Some(3)
		&& cmp == guard
		&& selected == row
		&& integer(f, zero) == Some(0))
	.then_some((base, offset))
}

fn coefficient_matches(
	f: &Function,
	v: Value,
	frame: Value,
	coefficient: super::super::lower::VectorCoefficient,
) -> bool {
	if let Some(bits) = coefficient.literal {
		return def(f, v).is_some_and(
			|inst| matches!(f.dfg.insts[inst],InstructionData::UnaryIeee64{imm,..} if imm.bits()==bits),
		);
	}
	op::<1>(f, v, Opcode::Bitcast).is_some_and(|[load]| field(f, load, frame, coefficient.offset))
}

fn reconstructed_product(
	f: &Function,
	block: Block,
	row: Value,
	params: &[Value],
	coefficient: super::super::lower::VectorCoefficient,
) -> Option<Inst> {
	let handoff = jump(f, block)?;
	for result in handoff
		.args(&f.dfg.value_lists)
		.filter_map(|arg| arg.as_value())
	{
		let Some([a, b]) = op(f, result, Opcode::Fmul) else {
			continue;
		};
		if !coefficient_matches(f, a, params[0], coefficient) {
			continue;
		}
		let [loaded] = op(f, b, Opcode::Bitcast)?;
		let read = def(f, loaded)?;
		let InstructionData::Load {
			arg: addr,
			offset,
			flags,
			..
		} = f.dfg.insts[read]
		else {
			return None;
		};
		if f.layout.inst_block(read) != Some(block)
			|| i32::from(offset) != 0
			|| f.dfg.value_type(loaded) != types::I64
			|| f.dfg.mem_flags[flags].trap_code().is_some()
		{
			return None;
		}
		let clamp = indexed_clamp(f, addr, params[4], Opcode::Ishl, 3)?;
		if clamp.length != params[5] || !plus(f, clamp.index, row, -1) {
			return None;
		}
		return Some(read);
	}
	None
}

pub(super) fn prove(f: &Function, map: &AccessMap) -> Option<Proof> {
	let (slots, fused) = match (map.writer_prefix_slots, map.fused_prefix_slots) {
		(Some(slots), None) => (slots, false),
		(None, Some(slots)) => (slots, true),
		_ => return None,
	};
	let (index_offset, limit) = slots;
	let entry = f.layout.entry_block()?;
	let params = f.dfg.block_params(entry);
	if params.len() != if fused { 8 } else { 6 } {
		return None;
	}
	let pool = &f.dfg.value_lists;
	let (eligible, start) = branch(f, entry)?;
	let head = start[0].block(pool);
	let &[row] = f.dfg.block_params(head) else {
		return None;
	};
	let (guard, edges) = branch(f, head)?;
	// The only induction values are zero and successive even rows.
	// An admitted row has row + 2 <= rounded <= end, so it cannot
	// wrap. The original end still bounds the scalar remainder.
	let [rounded, at] = relation(f, guard, IntCC::UnsignedLessThanOrEqual)?;
	let [a, b] = op(f, rounded, Opcode::Band)?;
	let (end, mask) = if integer(f, a) == Some(-2) {
		(b, a)
	} else {
		(a, b)
	};
	if at != row
		|| integer(f, mask) != Some(-2)
		|| [row, rounded, end, mask]
			.into_iter()
			.any(|v| f.dfg.value_type(v) != types::I64)
	{
		return None;
	}
	let [initial, nonempty] = op(f, eligible, Opcode::Band)?;
	let [zero_index, positive] = op(f, initial, Opcode::Band)?;
	let [index_value, zero] = relation(f, zero_index, IntCC::Equal)?;
	let [limit_value, z] = relation(f, positive, IntCC::SignedGreaterThan)?;
	let [tested_end, zero_end] = relation(f, nonempty, IntCC::NotEqual)?;
	if tested_end != end
		|| [zero, z, zero_end]
			.into_iter()
			.any(|v| integer(f, v) != Some(0))
		|| !field(f, limit_value, params[0], limit)
		|| !field(f, index_value, params[0], index_offset)
	{
		return None;
	}
	let body = edges[1].block(pool);
	let bridge = edges[0].block(pool);
	let back = jump(f, body)?;
	let cfg = ControlFlowGraph::with_function(f);
	if integer(f, arg(f, start[0])?) != Some(0)
		|| minimum(f, end, params, 3, limit) != Some(if fused { 31 } else { 15 })
		|| !fall_through(f, &cfg, body, guard)
		|| cfg.pred_iter(head).count() != 2
		|| back.block(pool) != head
		|| !plus(f, arg(f, back)?, row, 2)
		|| cfg.pred_iter(bridge).count() != 1
	{
		return None;
	}
	let tail = jump(f, bridge)?;
	let tail_head = tail.block(pool);
	let &[index] = f.dfg.block_params(tail_head) else {
		return None;
	};
	let (test, exits) = branch(f, tail_head)?;
	let tail_body = exits[0].block(pool);
	let finish = exits[1].block(pool);
	let next = jump(f, tail_body)?;
	if arg(f, tail)? != row
		|| relation(f, test, IntCC::UnsignedLessThan)? != [index, end]
		|| cfg.pred_iter(tail_head).count() != 2
		|| !taken_bound(f, &cfg, tail_body, test)
		|| next.block(pool) != tail_head
		|| !plus(f, arg(f, next)?, index, 1)
		|| cfg.pred_iter(finish).count() != 1
		|| jump(f, finish)?.block(pool) != start[1].block(pool)
	{
		return None;
	}
	if fused
		&& !axpy::valid_handoff(
			f,
			start[1],
			jump(f, finish)?,
			index,
			params[0],
			params[1],
			index_offset,
		) {
		return None;
	}
	let mut allowed = Vec::new();
	let mut loads = Vec::new();
	let mut vector_store = None;
	let mut common_offset = None;
	let mut initialized = 0;
	for block in f.layout.blocks() {
		for inst in f.layout.block_insts(block) {
			let data = f.dfg.insts[inst];
			match data {
				InstructionData::StackAddr { .. }
					if block == entry
						&& matches!(stack_offset(f, f.dfg.first_result(inst)), Some(0 | 8)) =>
				{
					allowed.push(inst)
				}
				InstructionData::Store {
					args: [v, address],
					offset,
					flags,
					..
				} if stack_offset(f, address).is_some() => {
					let at = stack_offset(f, address)?;
					if block != entry
						|| !matches!(at, 0 | 8)
						|| i32::from(offset) != 0
						|| f.dfg.value_type(v) != types::I64
						|| integer(f, v) != Some(0)
						|| f.dfg.mem_flags[flags].trap_code().is_some()
					{
						return None;
					}
					initialized |= if at == 0 { 1 } else { 2 };
					allowed.push(inst);
				}
				InstructionData::Load {
					arg, offset, flags, ..
				} if f.dfg.value_type(f.dfg.first_result(inst)) == types::F64X2 => {
					if block != body
						|| i32::from(offset) != 0
						|| f.dfg.mem_flags[flags].aligned()
						|| f.dfg.mem_flags[flags].trap_code().is_some()
					{
						return None;
					}
					let (base, off) = vector_address(f, arg, end, guard, row)?;
					if common_offset.replace(off).is_some_and(|v| v != off) {
						return None;
					}
					loads.push((base, f.dfg.first_result(inst)));
					allowed.push(inst);
				}
				InstructionData::Store {
					args: [v, address],
					offset,
					flags,
					..
				} if f.dfg.value_type(v) == types::F64X2 => {
					let (base, off) = vector_address(f, address, end, guard, row)?;
					if block != body
						|| base != params[2]
						|| common_offset != Some(off)
						|| i32::from(offset) != 0
						|| f.dfg.mem_flags[flags].aligned()
						|| f.dfg.mem_flags[flags].trap_code().is_some()
						|| vector_store.replace(v).is_some()
					{
						return None;
					}
					allowed.push(inst);
				}
				_ => {}
			}
		}
	}
	if initialized != 3 || loads.len() != 2 {
		return None;
	}
	let input = |base| loads.iter().find(|(b, _)| *b == base).map(|(_, v)| *v);
	let sum = vector_store?;
	let [left, right] = op(f, sum, Opcode::Fadd)?;
	let (product, addend) = if fused { (left, right) } else { (right, left) };
	let [a, b] = op(f, product, Opcode::Fmul)?;
	if fused {
		let x = input(params[4])?;
		let y = input(params[6])?;
		if [a, b, addend] != [x, y, x] || f.dfg.constants.len() != 0 {
			return None;
		}
	} else {
		if b != input(params[4])? || addend != input(params[2])? {
			return None;
		}
		let inst = def(f, a)?;
		if map.vector_coefficient?.product {
			allowed.push(reconstructed_product(
				f,
				finish,
				index,
				params,
				map.vector_coefficient?,
			)?);
		}
		let coefficient = map.vector_coefficient?;
		let pooled = map.optimized && coefficient.literal.is_some();
		if f.dfg.constants.len() != usize::from(pooled) {
			return None;
		}
		if pooled {
			let InstructionData::UnaryConst {
				opcode: Opcode::Vconst,
				constant_handle,
				..
			} = f.dfg.insts[inst]
			else {
				return None;
			};
			let bits = coefficient.literal?.to_le_bytes();
			let (_, data) = f
				.dfg
				.constants
				.iter()
				.find(|(handle, _)| **handle == constant_handle)?;
			if data.as_slice() != [bits, bits].concat() {
				return None;
			}
		} else {
			let [scalar] = op(f, a, Opcode::Splat)?;
			if !coefficient_matches(f, scalar, params[0], coefficient) {
				return None;
			}
		}
		allowed.push(inst);
	}
	allowed.push(def(f, product)?);
	allowed.push(def(f, sum)?);
	Some(Proof {
		pair_head: head,
		tail_head,
		tail_body,
		finish,
		index,
		end,
		allowed,
	})
}

mod pair_listing;
#[cfg(test)]
pub(in crate::experimental_native) use pair_listing::{
	fixture as listing_fixture, plants as listing_plants,
};

pub(in crate::experimental_native) fn machine(
	code: &[u8],
	listing: &str,
	coefficient: Option<super::super::lower::VectorCoefficient>,
) -> bool {
	if pair_listing::check(listing, coefficient).is_none() {
		return false;
	}
	let mut reads = listing
		.lines()
		.map(str::trim)
		.filter(|line| line.contains("(%rip)"));
	let Some(bits) = coefficient
		.and_then(|c| c.literal)
		.filter(|&bits| bits != 0)
	else {
		return reads.next().is_none();
	};
	if !reads
		.next()
		.is_some_and(|line| line.starts_with("movupd (%rip), %xmm"))
		|| reads.next().is_some()
	{
		return false;
	}
	pool_matches(code, bits)
}

fn pool_matches(code: &[u8], bits: u64) -> bool {
	let expected = bits.to_le_bytes();
	let mut matched = 0;
	for (start, &byte) in code.iter().enumerate() {
		if byte != 0x66 {
			continue;
		}
		let mut p = start + 1;
		if matches!(code.get(p), Some(0x40..=0x4f)) {
			p += 1;
		}
		if code.get(p..p + 2) != Some(&[0x0f, 0x10])
			|| !code.get(p + 2).is_some_and(|b| b & 0xc7 == 5)
		{
			continue;
		}
		let Some(disp) = code.get(p + 3..p + 7).and_then(|s| s.try_into().ok()) else {
			continue;
		};
		let Some(at) = (p + 7).checked_add_signed(i32::from_le_bytes(disp) as isize) else {
			continue;
		};
		if code.get(at..at + 8) == Some(expected.as_slice())
			&& code.get(at + 8..at + 16) == Some(expected.as_slice())
		{
			matched += 1
		}
	}
	matched == 1
}

#[cfg(test)]
pub(in crate::experimental_native) fn plants(region: &Region, case: &str) {
	use cranelift_codegen::{
		control::ControlPlane,
		cursor::{Cursor, FuncCursor},
		ir::InstBuilder,
		Context,
	};
	let isa = super::super::lower::isa().unwrap();
	let map = AccessMap::of(region);
	let mut ctx = Context::for_function(super::super::lower::build(region, &isa).unwrap());
	for form in ["original", "optimized"] {
		if form == "optimized" {
			ctx.optimize(&*isa, &mut ControlPlane::default()).unwrap();
			let (_, limit) = map.writer_prefix_slots.or(map.fused_prefix_slots).unwrap();
			super::super::lower::pair_hoist::apply(&mut ctx.func, limit).unwrap();
		}
		let map = if form == "optimized" {
			map.optimized()
		} else {
			map
		};
		let f = &ctx.func;
		ir(f, &map).unwrap_or_else(|e| std::panic!("{case}/{form} positive control: {e:?}"));
		assert!(axpy::live(f, &map), "{case}/{form} positive live writer");
		let p = prove(f, &map).unwrap();
		let reject = |plant: Function, label: &str| {
			assert!(ir(&plant, &map).is_err(), "{case}/{form} accepted {label}");
			assert!(
				!axpy::live(&plant, &map),
				"{case}/{form} live accepted {label}"
			);
			std::println!("PASS {case}/{form} {label}");
		};
		let entry = f.layout.entry_block().unwrap();
		let params = f.dfg.block_params(entry);
		let row = f.dfg.block_params(p.pair_head)[0];
		let (guard, edges) = branch(f, p.pair_head).unwrap();
		let body = edges[1].block(&f.dfg.value_lists);
		let seed = f.layout.last_inst(entry).unwrap();
		let mut bad_seed = f.clone();
		let one = FuncCursor::new(&mut bad_seed)
			.at_inst(seed)
			.ins()
			.iconst(types::I64, 1);
		let dfg = &mut bad_seed.dfg;
		let InstructionData::Brif { blocks, .. } = &mut dfg.insts[seed] else {
			unreachable!()
		};
		blocks[0].update_args(&mut dfg.value_lists, |_| one.into());
		reject(bad_seed, "nonzero pair seed");

		let mut bad_stride = f.clone();
		let step = def(f, arg(f, jump(f, body).unwrap()).unwrap()).unwrap();
		let stride = FuncCursor::new(&mut bad_stride)
			.at_inst(step)
			.ins()
			.iconst(types::I64, 1);
		let pos = f
			.dfg
			.inst_args(step)
			.iter()
			.position(|&x| x != row)
			.unwrap();
		bad_stride.dfg.inst_args_mut(step)[pos] = stride;
		reject(bad_stride, "wrong pair stride");

		let mut bypass = f.clone();
		let extra = bypass.dfg.make_block();
		bypass.layout.append_block(extra);
		FuncCursor::new(&mut bypass)
			.at_bottom(extra)
			.ins()
			.jump(body, &[]);
		reject(bypass, "guard bypass predecessor");

		let mut shortened = f.clone();
		let tail_cmp = def(f, branch(f, p.tail_head).unwrap().0).unwrap();
		let mut cursor = FuncCursor::new(&mut shortened).at_inst(tail_cmp);
		let mask = cursor.ins().iconst(types::I64, -2);
		let even = cursor.ins().band(p.end, mask);
		shortened.dfg.inst_args_mut(tail_cmp)[1] = even;
		reject(shortened, "even scalar tail bound");

		let clamp = f
			.layout
			.blocks()
			.flat_map(|b| f.layout.block_insts(b))
			.find(|&i| {
				f.dfg.insts[i].opcode() == Opcode::SelectSpectreGuard
					&& f.dfg.inst_args(i)[0] == guard
			})
			.unwrap();
		let mut mismatch = f.clone();
		let different = FuncCursor::new(&mut mismatch).at_inst(clamp).ins().icmp(
			IntCC::UnsignedLessThan,
			row,
			p.end,
		);
		mismatch.dfg.inst_args_mut(clamp)[0] = different;
		reject(mismatch, "mismatched pair guard");
		let mut swapped = f.clone();
		swapped.dfg.inst_args_mut(clamp).swap(1, 2);
		reject(swapped, "swapped index select");
		let mut nonzero = f.clone();
		let one = FuncCursor::new(&mut nonzero)
			.at_inst(clamp)
			.ins()
			.iconst(types::I64, 1);
		nonzero.dfg.inst_args_mut(clamp)[1] = one;
		reject(nonzero, "nonzero exit index");
		let mut early = f.clone();
		early.layout.remove_inst(clamp);
		early.layout.insert_inst(clamp, seed);
		assert!(cranelift_codegen::verify_function(&early, &*isa).is_err());
		std::println!("PASS {case}/{form} non-dominating hoist");
		let mut extra = f.clone();
		extra.dfg.constants.insert(vec![0xaa; 16].into());
		reject(extra, "extra vector pool entry");
		if map.optimized && map.vector_coefficient.is_some_and(|c| c.literal.is_some()) {
			let (&handle, data) = f.dfg.constants.iter().next().unwrap();
			let mut absent = f.clone();
			absent.dfg.constants.clear();
			reject(absent, "missing vector pool entry");
			let mut wrong_bits = data.as_slice().to_vec();
			wrong_bits[8] ^= 1;
			let mut wrong = f.clone();
			wrong.dfg.constants.clear();
			wrong.dfg.constants.set(handle, wrong_bits.into());
			reject(wrong, "second lane differs from scalar literal");
		}
		let cmp = def(f, guard).unwrap();
		let mut weak = f.clone();
		weak.dfg.inst_args_mut(cmp)[0] = p.end;
		reject(weak, "weak upper bound");
		let rounded = f.dfg.inst_args(cmp)[0];
		let mask_inst = def(f, rounded).unwrap();
		let mask_slot = f
			.dfg
			.inst_args(mask_inst)
			.iter()
			.position(|&v| integer(f, v) == Some(-2))
			.unwrap();
		for (ty, bits, label) in [
			(types::I64, -4, "wrong pair mask"),
			(types::I32, -2, "narrow pair mask"),
		] {
			let mut bad = f.clone();
			let replacement = FuncCursor::new(&mut bad)
				.at_inst(mask_inst)
				.ins()
				.iconst(ty, bits);
			bad.dfg.inst_args_mut(mask_inst)[mask_slot] = replacement;
			reject(bad, label);
		}
		let mut wrong = f.clone();
		if let InstructionData::Brif { blocks, .. } =
			&mut wrong.dfg.insts[f.layout.last_inst(p.pair_head).unwrap()]
		{
			blocks.swap(0, 1);
		}
		reject(wrong, "wide access on exit edge");
		let mut leaves = vec![p.end];
		while let Some(v) = leaves.pop() {
			if let Some([a, b]) = op(f, v, Opcode::Umin) {
				for (i, leaf) in [a, b].into_iter().enumerate() {
					if op::<2>(f, leaf, Opcode::Umin).is_some() {
						leaves.push(leaf);
						continue;
					}
					let mut missing = f.clone();
					missing.dfg.inst_args_mut(def(f, v).unwrap())[i] = [b, a][i];
					reject(missing, &format!("omitted minimum leaf {leaf}"));
				}
			}
		}
		let mut outside = map;
		outside.writer_prefix_slots = None;
		outside.fused_prefix_slots = None;
		assert!(ir(f, &outside).is_err());
		let mut substitution = None;
		let fused_prefix = map.fused_prefix_slots.is_some();
		let mut pair_loads = Vec::new();
		let first = f.layout.first_inst(entry).unwrap();
		let mut outside_body = f.clone();
		FuncCursor::new(&mut outside_body)
			.at_inst(first)
			.ins()
			.load(
				types::F64X2,
				ir::MemFlagsData::new().with_notrap(),
				params[2],
				0,
			);
		reject(outside_body, "wide load outside pair loop");
		for inst in f.layout.block_insts(body) {
			match f.dfg.insts[inst] {
				InstructionData::Load { arg, flags, .. }
					if f.dfg.value_type(f.dfg.first_result(inst)) == types::F64X2 =>
				{
					let mut aligned = f.clone();
					let fl = aligned
						.dfg
						.mem_flags
						.insert_unchecked(f.dfg.mem_flags[flags].with_aligned());
					if let InstructionData::Load { flags, .. } = &mut aligned.dfg.insts[inst] {
						*flags = fl
					}
					reject(aligned, "assumed 16-byte alignment");
					let args = op::<2>(f, arg, Opcode::Iadd).unwrap();
					let pointer = *args
						.iter()
						.find(|&&v| op::<3>(f, v, Opcode::SelectSpectreGuard).is_some())
						.unwrap();
					let offset = *args.iter().find(|&&v| v != pointer).unwrap();
					let mut raw = f.clone();
					raw.dfg.inst_args_mut(def(f, offset).unwrap())[0] = row;
					reject(raw, "raw pair index");
					let mut short = f.clone();
					let sel = def(f, pointer).unwrap();
					short.dfg.inst_args_mut(sel)[2] = f.dfg.inst_args(sel)[1];
					let role = if f.dfg.inst_args(sel)[1] == params[4] {
						"x"
					} else if fused_prefix {
						"y"
					} else {
						"destination"
					};
					reject(short, &format!("{role} short-view bypass absent"));
					pair_loads.push((inst, pointer, offset));
					substitution = Some(f.dfg.first_result(inst));
				}
				_ if fused_prefix && f.dfg.insts[inst].opcode() == Opcode::Fmul => {
					let mut swapped = f.clone();
					swapped.dfg.inst_args_mut(inst).swap(0, 1);
					reject(swapped, "swapped multiply operands");
				}
				_ if f.dfg.insts[inst].opcode() == Opcode::Fadd => {
					let mut swapped = f.clone();
					swapped.dfg.inst_args_mut(inst).swap(0, 1);
					reject(swapped, "swapped add operands");
					let [a, b] = f.dfg.inst_args(inst) else {
						unreachable!()
					};
					let mut fused = f.clone();
					let [lhs, rhs, addend] = if fused_prefix {
						let [x, y] = op(f, *a, Opcode::Fmul).unwrap();
						[x, y, *b]
					} else {
						[*a, *b, substitution.unwrap()]
					};
					let value = FuncCursor::new(&mut fused)
						.at_inst(inst)
						.ins()
						.fma(lhs, rhs, addend);
					let store = f
						.layout
						.block_insts(body)
						.find(|&i| f.dfg.insts[i].opcode() == Opcode::Store)
						.unwrap();
					fused.dfg.inst_args_mut(store)[0] = value;
					reject(fused, "FMA");
				}
				_ => {}
			}
		}
		if fused_prefix {
			let [(x, x_base, offset), (y, _, _)] = pair_loads.as_slice() else {
				unreachable!()
			};
			let x = *x;
			let y = *y;
			let add = f
				.layout
				.block_insts(body)
				.find(|&i| f.dfg.insts[i].opcode() == Opcode::Fadd)
				.unwrap();
			let store = f
				.layout
				.block_insts(body)
				.find(|&i| f.dfg.insts[i].opcode() == Opcode::Store)
				.unwrap();
			let dest = f.dfg.inst_args(store)[1];

			let mut y_add = f.clone();
			y_add.dfg.inst_args_mut(add)[1] = f.dfg.first_result(y);
			reject(y_add, "add uses y instead of x");

			let mut crossed = f.clone();
			let mut cursor = FuncCursor::new(&mut crossed).at_inst(x);
			let next = cursor.ins().iadd_imm_s(row, 1);
			let zero = cursor.ins().iconst(types::I64, 0);
			let next = cursor.ins().select_spectre_guard(guard, zero, next);
			let shifted = cursor.ins().ishl_imm_s(next, 3);
			let address = cursor.ins().iadd(*x_base, shifted);
			crossed.dfg.inst_args_mut(x)[0] = address;
			reject(crossed, "x load at a different index");

			let mut source_store = f.clone();
			source_store.dfg.inst_args_mut(store)[1] = f.dfg.inst_args(x)[0];
			reject(source_store, "wide store to a source");

			let mut dest_load = f.clone();
			FuncCursor::new(&mut dest_load).at_inst(store).ins().load(
				types::F64X2,
				ir::MemFlagsData::new().with_notrap(),
				dest,
				0,
			);
			reject(dest_load, "load from z in the pair body");

			let dst_base = op::<2>(f, dest, Opcode::Iadd)
				.unwrap()
				.into_iter()
				.find(|v| v != offset)
				.unwrap();
			let dst_select = def(f, dst_base).unwrap();
			let mut raw_dst = f.clone();
			raw_dst.dfg.inst_args_mut(dst_select)[2] = params[2];
			reject(raw_dst, "z short-view bypass absent");

			let bridge = edges[0].block(&f.dfg.value_lists);
			for (block, index, label) in [
				(bridge, 0, "wrong pair-to-tail index"),
				(p.finish, 1, "wrong completed-row handoff"),
				(p.finish, 0, "wrong fuel handoff"),
			] {
				let mut wrong = f.clone();
				let jump = f.layout.last_inst(block).unwrap();
				let zero = FuncCursor::new(&mut wrong)
					.at_inst(jump)
					.ins()
					.iconst(types::I64, 0);
				let mut arg = 0;
				let dfg = &mut wrong.dfg;
				let InstructionData::Jump { destination, .. } = &mut dfg.insts[jump] else {
					unreachable!()
				};
				destination.update_args(&mut dfg.value_lists, |value| {
					arg += 1;
					if arg - 1 == index {
						zero.into()
					} else {
						value
					}
				});
				reject(wrong, label);
			}
		}
		if let Some(coeff) = map.vector_coefficient.filter(|c| c.product) {
			let read = reconstructed_product(f, p.finish, p.index, params, coeff).unwrap();
			let addr = f.dfg.inst_args(read)[0];
			let clamp = indexed_clamp(f, addr, params[4], Opcode::Ishl, 3).unwrap();
			let mut lane = f.clone();
			let add = def(f, clamp.index).unwrap();
			let minus_two = FuncCursor::new(&mut lane)
				.at_inst(add)
				.ins()
				.iconst(types::I64, -2);
			let i = f
				.dfg
				.inst_args(add)
				.iter()
				.position(|&a| integer(f, a) == Some(-1))
				.unwrap();
			lane.dfg.inst_args_mut(add)[i] = minus_two;
			reject(lane, "penultimate row at handoff");
			let mul = f
				.layout
				.block_insts(p.finish)
				.find(|&i| f.dfg.insts[i].opcode() == Opcode::Fmul)
				.unwrap();
			let mut wrong_operand = f.clone();
			wrong_operand.dfg.inst_args_mut(mul)[1] = f.dfg.inst_args(mul)[0];
			reject(wrong_operand, "coefficient used as handoff source");
			let mut sum = f.clone();
			if let InstructionData::Binary { opcode, .. } = &mut sum.dfg.insts[mul] {
				*opcode = Opcode::Fadd
			}
			reject(sum, "sum at product handoff");
		}
	}
}

#[test]
fn axpy_literal_pool_lanes() {
	let coefficient = 0.5f64.to_bits();
	let mut code = vec![0x66, 0x0f, 0x10, 0x0d, 0, 0, 0, 0];
	code.extend_from_slice(&coefficient.to_le_bytes());
	code.extend_from_slice(&coefficient.to_le_bytes());
	assert!(pool_matches(&code, coefficient));
	for len in 0..code.len() {
		assert!(!pool_matches(&code[..len], coefficient));
	}
	code[16] ^= 1;
	assert!(!pool_matches(&code, coefficient));
}
