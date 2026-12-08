//! Memory proof for two shared-index reads after the enclosing pass charge.
use super::writer_prefix::{def, field, induction, integer, offset};
use super::*;
use cranelift_codegen::{
	dominator_tree::DominatorTree,
	flowgraph::ControlFlowGraph,
	ir::{condcodes::IntCC, Block, Value, ValueDef},
};

#[derive(Default)]
pub(super) struct Reads {
	access: Option<(Block, IndexedClamp, Value)>,
	bases: u8,
}

pub(super) fn min_args(f: &ir::Function, value: Value) -> Option<[Value; 2]> {
	let instruction = def(f, value)?;
	(f.dfg.insts[instruction].opcode() == Opcode::Umin)
		.then(|| f.dfg.inst_args(instruction).try_into().ok())
		.flatten()
}

pub(super) fn predecessor_arg(
	f: &ir::Function,
	inst: ir::Inst,
	block: Block,
	arg: usize,
) -> Option<Value> {
	let pool = &f.dfg.value_lists;
	let destination = match &f.dfg.insts[inst] {
		InstructionData::Jump { destination, .. } if destination.block(pool) == block => {
			destination
		}
		InstructionData::Brif { blocks, .. } => {
			match blocks.map(|edge| edge.block(pool) == block) {
				[true, false] => &blocks[0],
				[false, true] => &blocks[1],
				_ => return None,
			}
		}
		_ => return None,
	};
	destination.args(pool).nth(arg)?.as_value()
}

fn charged_from(f: &ir::Function, fuel: Value) -> Option<Value> {
	let inst = def(f, fuel)?;
	if f.dfg.insts[inst].opcode() != Opcode::Iadd {
		return None;
	}
	let [lhs, rhs] = *<&[Value; 2]>::try_from(f.dfg.inst_args(inst)).ok()?;
	if integer(f, rhs) == Some(-1) {
		Some(f.dfg.resolve_aliases(lhs))
	} else {
		(integer(f, lhs) == Some(-1)).then(|| f.dfg.resolve_aliases(rhs))
	}
}

pub(super) fn pass_header(
	f: &ir::Function,
	cfg: &ControlFlowGraph,
	body: Block,
	fuel: Value,
	record: Value,
) -> Option<(Block, Block)> {
	let before = charged_from(f, fuel)?;
	let ValueDef::Param(header, index) = f.dfg.value_def(before) else {
		return None;
	};
	let branch = f.layout.last_inst(header)?;
	let InstructionData::Brif { arg, blocks, .. } = &f.dfg.insts[branch] else {
		return None;
	};
	let InstructionData::IntCompare {
		cond: IntCC::Equal,
		args,
		..
	} = f.dfg.insts[def(f, *arg)?]
	else {
		return None;
	};
	let [lhs, rhs] = args.map(|v| f.dfg.resolve_aliases(v));
	if !((lhs == before && integer(f, rhs) == Some(0))
		|| (rhs == before && integer(f, lhs) == Some(0)))
	{
		return None;
	}
	let nonzero = blocks[1].block(&f.dfg.value_lists);
	let mut preds = cfg.pred_iter(nonzero);
	let dom = DominatorTree::with_function(f, cfg);
	if blocks[0].block(&f.dfg.value_lists) == nonzero
		|| preds.next()?.inst != branch
		|| preds.next().is_some()
		|| !dom.dominates(nonzero, body, &f.layout)
	{
		return None;
	}
	let entry = f.layout.entry_block()?;
	let mut entered = false;
	let mut inner = None;
	for pred in cfg.pred_iter(header) {
		let value = predecessor_arg(f, pred.inst, header, index)?;
		if pred.block == entry && !entered && field(f, value, record, ExitRecord::FUEL) {
			entered = true;
		} else if pred.block != entry && inner.is_none() {
			let inner_fuel = charged_from(f, value)?;
			let ValueDef::Param(scalar, _) = f.dfg.value_def(inner_fuel) else {
				return None;
			};
			if scalar == header || !dom.dominates(scalar, pred.block, &f.layout) {
				return None;
			}
			inner = Some(scalar);
		} else {
			return None;
		}
	}
	entered.then_some((header, inner?))
}

fn limit_field(
	f: &ir::Function,
	cfg: &ControlFlowGraph,
	(outer, inner): (Block, Block),
	value: Value,
	buf: Value,
	limit: i32,
) -> bool {
	if field(f, value, buf, limit) {
		return true;
	}
	// Before optimization the invariant is forwarded through the two
	// existing loop headers. The outer entry edge supplies the frame load.
	let value = f.dfg.resolve_aliases(value);
	let ValueDef::Param(block, outer_index) = f.dfg.value_def(value) else {
		return false;
	};
	let Some(entry) = f.layout.entry_block() else {
		return false;
	};
	if block != outer {
		return false;
	}
	let mut inner_index = None;
	for pred in cfg.pred_iter(outer) {
		let Some(arg) = predecessor_arg(f, pred.inst, outer, outer_index) else {
			return false;
		};
		if pred.block == entry {
			if !field(f, arg, buf, limit) {
				return false;
			}
		} else {
			let ValueDef::Param(block, index) = f.dfg.value_def(f.dfg.resolve_aliases(arg)) else {
				return false;
			};
			if block != inner || inner_index.replace(index).is_some() {
				return false;
			}
		}
	}
	let Some(inner_index) = inner_index else {
		return false;
	};
	let carried = f.dfg.block_params(inner)[inner_index];
	let dom = DominatorTree::with_function(f, cfg);
	let (mut entering, mut repeating) = (0, 0);
	for pred in cfg.pred_iter(inner) {
		let Some(arg) = predecessor_arg(f, pred.inst, inner, inner_index) else {
			return false;
		};
		let expected = if dom.dominates(inner, pred.block, &f.layout) {
			repeating += 1;
			carried
		} else {
			entering += 1;
			value
		};
		if f.dfg.resolve_aliases(arg) != expected {
			return false;
		}
	}
	entering == 2 && repeating == 1
}

fn bound(f: &ir::Function, params: &[Value], body: Block, end: Value, limit: i32) -> Option<Value> {
	let &[buf, rec, _, xlen, _, ylen] = params else {
		return None;
	};
	let [left, right] = min_args(f, end)?;
	let pair = |value| min_args(f, value).map(|args| args.map(|arg| f.dfg.resolve_aliases(arg)));
	let (left, right) = (pair(left)?, pair(right)?);
	let physical = |pair: [Value; 2]| pair == [xlen, ylen] || pair == [ylen, xlen];
	let requested = if physical(left) {
		right
	} else if physical(right) {
		left
	} else {
		return None;
	};
	requested_bound(f, body, requested, buf, rec, limit)
}

pub(super) fn requested_bound(
	f: &ir::Function,
	body: Block,
	[logic, offered]: [Value; 2],
	buf: Value,
	rec: Value,
	limit: i32,
) -> Option<Value> {
	let cfg = ControlFlowGraph::with_function(f);
	for [length, fuel] in [[logic, offered], [offered, logic]] {
		if let Some(header) = pass_header(f, &cfg, body, fuel, rec) {
			if limit_field(f, &cfg, header, length, buf, limit) {
				return Some(fuel);
			}
		}
	}
	None
}

impl Reads {
	pub(super) fn access(
		&mut self,
		f: &ir::Function,
		params: &[Value],
		block: Block,
		address: Value,
		limit: i32,
	) -> bool {
		let &[_, _, x, _, y, _] = params else {
			return false;
		};
		for (role, base) in [(1, x), (2, y)] {
			let Some(clamp) = indexed_clamp(f, address, base, Opcode::Ishl, 3) else {
				continue;
			};
			let Some(offset) = offset(f, address, base) else {
				return false;
			};
			let access = (block, clamp, offset);
			if self.bases & role != 0 {
				return false;
			}
			if let Some(prior) = self.access {
				if prior != access {
					return false;
				}
			} else if bound(f, params, block, clamp.length, limit).is_none()
				|| !dominated_bound(f, block, clamp.condition)
				|| !induction(f, block, clamp)
				|| f.layout
					.block_insts(block)
					.filter(|&inst| {
						matches!(
							f.dfg.insts[inst].opcode(),
							Opcode::Load | Opcode::Store | Opcode::Uload8
						)
					})
					.count()
					!= 2
			{
				return false;
			}
			self.access = Some(access);
			self.bases |= role;
			return true;
		}
		false
	}

	pub(super) fn complete(&self) -> bool {
		self.bases == 3
	}
}

#[cfg(test)]
pub(in crate::experimental_native) fn plants(region: &Region) {
	use cranelift_codegen::{
		cursor::{Cursor, FuncCursor},
		ir::{types, InstBuilder},
	};

	let isa = super::super::lower::isa().unwrap();
	let initial = super::super::lower::build(region, &isa).unwrap();
	let map = AccessMap::of(region);
	assert!(ir(&initial, &map).is_ok());
	let entry = initial.layout.entry_block().unwrap();
	let params = initial.dfg.block_params(entry);
	let &[_, _, x, xlen, _, ylen] = params else {
		unreachable!()
	};
	let limit = map.dot_prefix_limit.unwrap();
	let (load, clamp, fuel) = initial
		.layout
		.blocks()
		.find_map(|block| {
			initial.layout.block_insts(block).find_map(|inst| {
				let InstructionData::Load { arg, .. } = initial.dfg.insts[inst] else {
					return None;
				};
				let clamp = indexed_clamp(&initial, arg, x, Opcode::Ishl, 3)?;
				let fuel = bound(&initial, params, block, clamp.length, limit)?;
				Some((inst, clamp, fuel))
			})
		})
		.expect("prefix x load");
	let [physical, requested] = min_args(&initial, clamp.length).unwrap();
	let [logical, offered] = min_args(&initial, requested).unwrap();
	assert_eq!(min_args(&initial, physical), Some([xlen, ylen]));
	assert_eq!(initial.dfg.resolve_aliases(offered), fuel);
	for (label, at, index, replacement) in [
		("x length", physical, 0, ylen),
		("y length", physical, 1, xlen),
		("fuel", requested, 1, logical),
	] {
		let mut plant = initial.clone();
		plant.dfg.inst_args_mut(def(&initial, at).unwrap())[index] = replacement;
		assert!(
			matches!(ir(&plant, &map), Err(Finding::Memory(_))),
			"{label}"
		);
		std::println!("PLANT omitted {label} rejected");
	}

	let body = initial.layout.inst_block(load).unwrap();
	let cfg = ControlFlowGraph::with_function(&initial);
	let dom = DominatorTree::with_function(&initial, &cfg);
	let (outer, inner) = pass_header(&initial, &cfg, body, fuel, params[1]).unwrap();
	let ValueDef::Param(outer_block, outer_index) =
		initial.dfg.value_def(initial.dfg.resolve_aliases(logical))
	else {
		unreachable!()
	};
	assert_eq!(outer_block, outer);
	let outer_back = cfg
		.pred_iter(outer)
		.find(|pred| pred.block != entry)
		.unwrap()
		.inst;
	let inner_arg = predecessor_arg(&initial, outer_back, outer, outer_index).unwrap();
	let ValueDef::Param(inner_block, inner_index) = initial
		.dfg
		.value_def(initial.dfg.resolve_aliases(inner_arg))
	else {
		unreachable!()
	};
	assert_eq!(inner_block, inner);
	let inner_back = cfg
		.pred_iter(inner)
		.find(|pred| dom.dominates(inner, pred.block, &initial.layout))
		.unwrap()
		.inst;
	for (label, inst, index) in [
		("inner", inner_back, inner_index),
		("outer", outer_back, outer_index),
	] {
		let mut plant = initial.clone();
		let dfg = &mut plant.dfg;
		let InstructionData::Jump { destination, .. } = &mut dfg.insts[inst] else {
			unreachable!()
		};
		let mut at = 0;
		destination.update_args(&mut dfg.value_lists, |value| {
			let replacement = if at == index { xlen.into() } else { value };
			at += 1;
			replacement
		});
		assert!(
			matches!(ir(&plant, &map), Err(Finding::Memory(_))),
			"{label}"
		);
		std::println!("PLANT changed logical limit on the {label} back edge rejected");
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
		let check = cursor.ins().icmp(IntCC::UnsignedLessThan, next, xlen);
		let zero = cursor.ins().iconst(types::I64, 0);
		let safe = cursor.ins().select_spectre_guard(check, next, zero);
		let bytes = cursor.ins().ishl_imm_s(safe, 3);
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
	std::println!("PLANT load off the true edge rejected");
}
