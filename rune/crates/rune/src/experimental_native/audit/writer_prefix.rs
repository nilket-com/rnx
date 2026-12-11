//! The existing WritePair proof and sealed boundary establish the scalar
//! entry. Match the additional relationship required by a shared clamp.
use super::*;
use cranelift_codegen::ir::{Block, Inst, Value};

#[derive(Default)]
pub(super) struct Prefix {
	clamp: Option<IndexedClamp>,
	accesses: u8,
}

pub(super) fn def(f: &ir::Function, value: Value) -> Option<Inst> {
	f.dfg.value_def(f.dfg.resolve_aliases(value)).inst()
}

pub(super) fn integer(f: &ir::Function, value: Value) -> Option<i64> {
	match f.dfg.insts[def(f, value)?] {
		InstructionData::UnaryImm {
			opcode: Opcode::Iconst,
			imm,
		} => Some(imm.bits()),
		_ => None,
	}
}

pub(super) fn field(f: &ir::Function, value: Value, owner: Value, at: i32) -> bool {
	def(f, value).is_some_and(|i| {
		matches!(f.dfg.insts[i], InstructionData::Load { arg, offset, .. }
			if f.dfg.resolve_aliases(arg) == owner && i32::from(offset) == at)
	})
}

pub(super) fn minimum(
	f: &ir::Function,
	value: Value,
	params: &[Value],
	depth: u8,
	limit: i32,
) -> Option<u8> {
	let &[buf, rec, _, dst_len, _, src_len, ..] = params else {
		return None;
	};
	let value = f.dfg.resolve_aliases(value);
	if value == dst_len {
		return Some(1);
	}
	if value == src_len {
		return Some(2);
	}
	if params.get(7) == Some(&value) {
		return Some(16);
	}
	if field(f, value, buf, limit) {
		return Some(4);
	}
	let inst = def(f, value)?;
	match f.dfg.insts[inst].opcode() {
		Opcode::Ushr => {
			let [fuel, shift] = f.dfg.inst_args(inst).try_into().ok()?;
			(field(f, fuel, rec, ExitRecord::FUEL) && integer(f, shift) == Some(1)).then_some(8)
		}
		Opcode::Umin if depth != 0 => {
			let [a, b] = f.dfg.inst_args(inst).try_into().ok()?;
			let a = minimum(f, a, params, depth - 1, limit)?;
			let b = minimum(f, b, params, depth - 1, limit)?;
			(a & b == 0).then_some(a | b)
		}
		_ => None,
	}
}

pub(super) fn induction(f: &ir::Function, body: Block, clamp: IndexedClamp) -> bool {
	let ir::ValueDef::Param(head, 0) = f.dfg.value_def(clamp.index) else {
		return false;
	};
	let Some(branch) = f.layout.last_inst(head) else {
		return false;
	};
	if !matches!(f.dfg.insts[branch], InstructionData::Brif { arg, .. }
		if f.dfg.resolve_aliases(arg) == clamp.condition)
	{
		return false;
	}
	let Some(edge) = f.layout.last_inst(body) else {
		return false;
	};
	let InstructionData::Jump { destination, .. } = f.dfg.insts[edge] else {
		return false;
	};
	if destination.block(&f.dfg.value_lists) != head {
		return false;
	}
	let Some(increment) = destination
		.args(&f.dfg.value_lists)
		.next()
		.and_then(|arg| arg.as_value())
		.and_then(|v| def(f, v))
	else {
		return false;
	};
	if f.dfg.insts[increment].opcode() != Opcode::Iadd {
		return false;
	}
	let args = f.dfg.inst_args(increment);
	let advances = (f.dfg.resolve_aliases(args[0]) == clamp.index
		&& integer(f, args[1]) == Some(1))
		|| (f.dfg.resolve_aliases(args[1]) == clamp.index && integer(f, args[0]) == Some(1));
	if !advances {
		return false;
	}
	let cfg = cranelift_codegen::flowgraph::ControlFlowGraph::with_function(f);
	let mut back = false;
	let mut start = false;
	for pred in cfg.pred_iter(head) {
		if pred.inst == edge {
			back = !back;
		} else {
			let InstructionData::Brif { blocks, .. } = f.dfg.insts[pred.inst] else {
				return false;
			};
			let pool = &f.dfg.value_lists;
			if start
				|| blocks[0].block(pool) != head
				|| blocks[1].block(pool) == head
				|| blocks[0]
					.args(pool)
					.next()
					.and_then(|arg| arg.as_value())
					.and_then(|v| integer(f, v))
					!= Some(0)
			{
				return false;
			}
			start = true;
		}
	}
	start && back
}

impl Prefix {
	pub(super) fn access(
		&mut self,
		f: &ir::Function,
		params: &[Value],
		block: Block,
		address: Value,
		store: bool,
		limit: i32,
		pair: Option<&super::vector_writer::Proof>,
	) -> bool {
		let Ok(params) = <&[Value; 6]>::try_from(params) else {
			return false;
		};
		let [_, _, dst, _, src, _] = *params;
		let (role, clamp) = if let Some(clamp) = indexed_clamp(f, address, dst, Opcode::Ishl, 3) {
			(if store { 4 } else { 1 }, clamp)
		} else if !store {
			let Some(clamp) = indexed_clamp(f, address, src, Opcode::Ishl, 3) else {
				return false;
			};
			(2, clamp)
		} else {
			return false;
		};
		if self.accesses & role != 0
			|| self.clamp.is_some_and(|seen| seen != clamp)
			|| minimum(f, clamp.length, params, 3, limit) != Some(15)
			|| !dominated_bound(f, block, clamp.condition)
			|| !pair.map_or_else(
				|| induction(f, block, clamp),
				|p| p.tail_body == block && clamp.index == p.index && clamp.length == p.end,
			) {
			return false;
		}
		self.clamp = Some(clamp);
		self.accesses |= role;
		true
	}

	pub(super) fn complete(&self) -> bool {
		self.accesses == 7
	}
}

#[cfg(test)]
pub(in crate::experimental_native) fn prefix_plants(region: &Region) {
	let isa = super::super::lower::isa().unwrap();
	let initial = super::super::lower::build(region, &isa).unwrap();
	let map = AccessMap::of(region);
	assert!(ir(&initial, &map).is_ok());
	let entry = initial.layout.entry_block().unwrap();
	let [_, _, dst, dlen, src, slen] =
		<[Value; 6]>::try_from(initial.dfg.block_params(entry)).unwrap();
	let mut accesses = Vec::new();
	for block in initial.layout.blocks() {
		for inst in initial.layout.block_insts(block) {
			if let InstructionData::Load { arg, .. } = initial.dfg.insts[inst] {
				for base in [dst, src] {
					if let Some(clamp) = indexed_clamp(&initial, arg, base, Opcode::Ishl, 3) {
						if minimum(
							&initial,
							clamp.length,
							initial.dfg.block_params(entry),
							3,
							map.writer_prefix_slots.unwrap().1,
						) == Some(15)
						{
							accesses.push((inst, clamp));
						}
					}
				}
			}
		}
	}
	let [(dest_read, clamp), (source_read, _)] = accesses.as_slice() else {
		std::panic!("expected shared loads")
	};
	let end = def(&initial, clamp.length).unwrap();
	let physical = def(&initial, initial.dfg.inst_args(end)[0]).unwrap();
	for (i, replacement) in [(0, slen), (1, dlen)] {
		let mut plant = initial.clone();
		plant.dfg.inst_args_mut(physical)[i] = replacement;
		assert!(ir(&plant, &map).is_err());
		std::println!("PLANT missing physical length {i} rejected");
	}
	let mut crossed = initial.clone();
	crossed.dfg.inst_args_mut(*source_read)[0] = crossed.dfg.inst_args(*dest_read)[0];
	assert!(ir(&crossed, &map).is_err());
	std::println!("PLANT crossed index operand rejected");

	let mut raw = initial.clone();
	let address = def(&raw, raw.dfg.inst_args(*source_read)[0]).unwrap();
	let scaled = raw
		.dfg
		.inst_args(address)
		.iter()
		.find_map(|&v| def(&raw, v).filter(|i| raw.dfg.insts[*i].opcode() == Opcode::Ishl))
		.unwrap();
	raw.dfg.inst_args_mut(scaled)[0] = clamp.index;
	assert!(ir(&raw, &map).is_err());
	std::println!("PLANT raw index rejected");

	let mut bypass = initial;
	let branch = bypass
		.layout
		.blocks()
		.filter_map(|b| bypass.layout.last_inst(b))
		.find(
			|&i| matches!(bypass.dfg.insts[i], InstructionData::Brif { arg, .. } if arg == clamp.condition),
		)
		.unwrap();
	let InstructionData::Brif { blocks, .. } = &mut bypass.dfg.insts[branch] else {
		unreachable!()
	};
	blocks.swap(0, 1);
	assert!(ir(&bypass, &map).is_err());
	std::println!("PLANT store on wrong guard edge rejected");
}

#[derive(Default)]
pub(super) struct SharedOffset {
	address: Option<(IndexedClamp, Value)>,
	accesses: u8,
}

/// `indexed_clamp` verifies the add and shift; keep the actual offset SSA
/// value as well so the reads and store must share it.
pub(super) fn offset(f: &ir::Function, address: Value, base: Value) -> Option<Value> {
	let [a, b] = f.dfg.inst_args(def(f, address)?).try_into().ok()?;
	let a = f.dfg.resolve_aliases(a);
	let b = f.dfg.resolve_aliases(b);
	if a == base {
		Some(b)
	} else if b == base {
		Some(a)
	} else {
		None
	}
}

impl SharedOffset {
	fn address(f: &ir::Function, address: Value, base: Value) -> Option<(IndexedClamp, Value)> {
		let clamp = indexed_clamp(f, address, base, Opcode::Ishl, 3)?;
		Some((clamp, offset(f, address, base)?))
	}

	pub(super) fn access(
		&mut self,
		f: &ir::Function,
		params: &[Value],
		block: Block,
		address: Value,
		store: bool,
		(limit, pair): (i32, Option<&super::vector_writer::Proof>),
	) -> bool {
		let &[_, _, dst, _, x, _, ref third @ ..] = params else {
			return false;
		};
		let (y, leaves) = match third {
			[] => (None, 15),
			&[y, _] => (Some(y), 31),
			_ => return false,
		};
		let found = if store {
			Self::address(f, address, dst).map(|proof| (4, proof))
		} else {
			Self::address(f, address, x)
				.map(|proof| (1, proof))
				.or_else(|| Self::address(f, address, y?).map(|proof| (2, proof)))
		};
		let Some((role, proof)) = found else {
			return false;
		};
		let (clamp, _) = proof;
		if self.accesses & role != 0
			|| self.address.is_some_and(|seen| seen != proof)
			|| minimum(f, clamp.length, params, 3, limit) != Some(leaves)
			|| !dominated_bound(f, block, clamp.condition)
			|| !pair.map_or_else(
				|| induction(f, block, clamp),
				|p| p.tail_body == block && p.index == clamp.index && p.end == clamp.length,
			) {
			return false;
		}
		self.address = Some(proof);
		self.accesses |= role;
		true
	}

	pub(super) fn complete(&self, has_third: bool) -> bool {
		self.accesses == if has_third { 7 } else { 5 }
	}
}

#[cfg(test)]
pub(in crate::experimental_native) fn fused_plants(region: &Region) {
	use cranelift_codegen::cursor::{Cursor, FuncCursor};
	use cranelift_codegen::ir::{condcodes::IntCC, types, InstBuilder};

	let isa = super::super::lower::isa().unwrap();
	let initial = super::super::lower::build(region, &isa).unwrap();
	let map = AccessMap::of(region);
	assert!(ir(&initial, &map).is_ok());
	let entry = initial.layout.entry_block().unwrap();
	let params: [Value; 8] = initial.dfg.block_params(entry).try_into().unwrap();
	let [_, _, _, dlen, _, xlen, y, ylen] = params;
	let (_, limit) = map.fused_prefix_slots.unwrap();
	let pair = super::vector_writer::prove(&initial, &map).unwrap();
	let (y_load, (clamp, _)) = initial
		.layout
		.block_insts(pair.tail_body)
		.find_map(|inst| {
			let InstructionData::Load { arg, .. } = initial.dfg.insts[inst] else {
				return None;
			};
			let proof = SharedOffset::address(&initial, arg, y)?;
			(minimum(&initial, proof.0.length, &params, 3, limit) == Some(31))
				.then_some((inst, proof))
		})
		.expect("tail y load");

	let end = def(&initial, clamp.length).unwrap();
	let physical = def(&initial, initial.dfg.inst_args(end)[0]).unwrap();
	let two_lengths = def(&initial, initial.dfg.inst_args(physical)[0]).unwrap();
	let requested = def(&initial, initial.dfg.inst_args(end)[1]).unwrap();
	let scalar_limit = initial.dfg.inst_args(requested)[0];
	for (label, at, term, omitted, replacement) in [
		("destination length", two_lengths, 0, dlen, xlen),
		("x length", two_lengths, 1, xlen, dlen),
		("y length", physical, 1, ylen, xlen),
		(
			"fuel",
			requested,
			1,
			initial.dfg.inst_args(requested)[1],
			scalar_limit,
		),
	] {
		assert_eq!(
			initial.dfg.resolve_aliases(initial.dfg.inst_args(at)[term]),
			omitted
		);
		let mut plant = initial.clone();
		plant.dfg.inst_args_mut(at)[term] = replacement;
		assert!(
			matches!(ir(&plant, &map), Err(Finding::Memory(_))),
			"{label}"
		);
		std::println!("PLANT omitted {label} rejected");
	}

	let mut raw = initial.clone();
	let raw_address = {
		let mut cursor = FuncCursor::new(&mut raw).at_inst(y_load);
		let bytes = cursor.ins().ishl_imm_s(clamp.index, 3);
		cursor.ins().iadd(y, bytes)
	};
	raw.dfg.inst_args_mut(y_load)[0] = raw_address;
	assert!(matches!(ir(&raw, &map), Err(Finding::Memory(_))));
	std::println!("PLANT raw index rejected");

	let mut crossed = initial.clone();
	let crossed_address = {
		let mut cursor = FuncCursor::new(&mut crossed).at_inst(y_load);
		let next = cursor.ins().iadd_imm_s(clamp.index, 1);
		let guard = cursor.ins().icmp(IntCC::UnsignedLessThan, next, ylen);
		let zero = cursor.ins().iconst(types::I64, 0);
		let guarded = cursor.ins().select_spectre_guard(guard, next, zero);
		let bytes = cursor.ins().ishl_imm_s(guarded, 3);
		cursor.ins().iadd(y, bytes)
	};
	crossed.dfg.inst_args_mut(y_load)[0] = crossed_address;
	assert!(matches!(ir(&crossed, &map), Err(Finding::Memory(_))));
	std::println!("PLANT crossed index rejected");

	let mut bypass = initial;
	let branch = bypass
		.layout
		.blocks()
		.filter_map(|block| bypass.layout.last_inst(block))
		.find(|&inst| {
			matches!(bypass.dfg.insts[inst], InstructionData::Brif { arg, .. }
			if bypass.dfg.resolve_aliases(arg) == clamp.condition)
		})
		.unwrap();
	let InstructionData::Brif { blocks, .. } = &mut bypass.dfg.insts[branch] else {
		unreachable!()
	};
	blocks.swap(0, 1);
	assert!(matches!(ir(&bypass, &map), Err(Finding::Memory(_))));
	std::println!("PLANT store bypass rejected");
}

#[cfg(test)]
pub(in crate::experimental_native) fn carried_plants(region: &Region) {
	use cranelift_codegen::cursor::{Cursor, FuncCursor};
	use cranelift_codegen::ir::{condcodes::IntCC, types, InstBuilder};

	let isa = super::super::lower::isa().unwrap();
	let initial = super::super::lower::build(region, &isa).unwrap();
	let map = AccessMap::of(region);
	assert!(ir(&initial, &map).is_ok());
	let entry = initial.layout.entry_block().unwrap();
	let params: [Value; 6] = initial.dfg.block_params(entry).try_into().unwrap();
	let [_, _, _, dlen, x, xlen] = params;
	let limit = map.carried_prefix_limit.unwrap();
	let (load, (clamp, _)) = initial
		.layout
		.blocks()
		.find_map(|block| {
			initial.layout.block_insts(block).find_map(|inst| {
				let InstructionData::Load { arg, .. } = initial.dfg.insts[inst] else {
					return None;
				};
				let proof = SharedOffset::address(&initial, arg, x)?;
				(minimum(&initial, proof.0.length, &params, 3, limit) == Some(15))
					.then_some((inst, proof))
			})
		})
		.expect("prefix source load");

	let end = def(&initial, clamp.length).unwrap();
	let physical = def(&initial, initial.dfg.inst_args(end)[0]).unwrap();
	let requested = def(&initial, initial.dfg.inst_args(end)[1]).unwrap();
	let scalar_limit = initial.dfg.inst_args(requested)[0];
	for (label, at, term, omitted, replacement) in [
		("destination length", physical, 0, dlen, xlen),
		("x length", physical, 1, xlen, dlen),
		(
			"fuel",
			requested,
			1,
			initial.dfg.inst_args(requested)[1],
			scalar_limit,
		),
	] {
		assert_eq!(
			initial.dfg.resolve_aliases(initial.dfg.inst_args(at)[term]),
			omitted
		);
		let mut plant = initial.clone();
		plant.dfg.inst_args_mut(at)[term] = replacement;
		assert!(
			matches!(ir(&plant, &map), Err(Finding::Memory(_))),
			"{label}"
		);
		std::println!("PLANT omitted {label} rejected");
	}

	let mut raw = initial.clone();
	let raw_address = {
		let mut cursor = FuncCursor::new(&mut raw).at_inst(load);
		let bytes = cursor.ins().ishl_imm_s(clamp.index, 3);
		cursor.ins().iadd(x, bytes)
	};
	raw.dfg.inst_args_mut(load)[0] = raw_address;
	assert!(matches!(ir(&raw, &map), Err(Finding::Memory(_))));
	std::println!("PLANT raw index rejected");

	let mut crossed = initial.clone();
	let crossed_address = {
		let mut cursor = FuncCursor::new(&mut crossed).at_inst(load);
		let next = cursor.ins().iadd_imm_s(clamp.index, 1);
		let guard = cursor.ins().icmp(IntCC::UnsignedLessThan, next, xlen);
		let zero = cursor.ins().iconst(types::I64, 0);
		let guarded = cursor.ins().select_spectre_guard(guard, next, zero);
		let bytes = cursor.ins().ishl_imm_s(guarded, 3);
		cursor.ins().iadd(x, bytes)
	};
	crossed.dfg.inst_args_mut(load)[0] = crossed_address;
	assert!(matches!(ir(&crossed, &map), Err(Finding::Memory(_))));
	std::println!("PLANT crossed index rejected");

	let mut bypass = initial;
	let branch = bypass
		.layout
		.blocks()
		.filter_map(|block| bypass.layout.last_inst(block))
		.find(|&inst| {
			matches!(bypass.dfg.insts[inst], InstructionData::Brif { arg, .. }
			if bypass.dfg.resolve_aliases(arg) == clamp.condition)
		})
		.unwrap();
	let InstructionData::Brif { blocks, .. } = &mut bypass.dfg.insts[branch] else {
		unreachable!()
	};
	blocks.swap(0, 1);
	assert!(matches!(ir(&bypass, &map), Err(Finding::Memory(_))));
	std::println!("PLANT store bypass rejected");
}
