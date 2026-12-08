//! One guarded read after the enclosing pass charge, on the primary packed view.
use super::dot_prefix::{min_args, requested_bound};
use super::writer_prefix::induction;
use super::*;
use cranelift_codegen::ir::{Block, Value};

pub(super) fn bound(
	f: &ir::Function,
	params: &[Value],
	body: Block,
	end: Value,
	limit: i32,
) -> Option<Value> {
	// The existing packed ABI passes the same one-owner view through both
	// roles. Bind its primary base to its primary length even in this case.
	let &[buf, rec, _, length, _, _] = params else {
		return None;
	};
	let [left, right] = min_args(f, end)?.map(|arg| f.dfg.resolve_aliases(arg));
	let requested = if left == length {
		right
	} else if right == length {
		left
	} else {
		return None;
	};
	requested_bound(f, body, min_args(f, requested)?, buf, rec, limit)
}

pub(super) fn access(
	f: &ir::Function,
	params: &[Value],
	body: Block,
	address: Value,
	limit: i32,
) -> bool {
	let &[_, _, base, _, _, _] = params else {
		return false;
	};
	let Some(clamp) = indexed_clamp(f, address, base, Opcode::Ishl, 3) else {
		return false;
	};
	bound(f, params, body, clamp.length, limit).is_some()
		&& dominated_bound(f, body, clamp.condition)
		&& induction(f, body, clamp)
		&& f.layout
			.block_insts(body)
			.filter(|&inst| {
				matches!(
					f.dfg.insts[inst].opcode(),
					Opcode::Load | Opcode::Store | Opcode::Uload8
				)
			})
			.count()
			== 1
}

#[cfg(test)]
pub(in crate::experimental_native) fn plants(region: &Region) {
	let isa = super::super::lower::isa().unwrap();
	let initial = super::super::lower::build(region, &isa).unwrap();
	let map = AccessMap::of(region);
	assert!(ir(&initial, &map).is_ok());
	access_plants(&initial, &map, map.sum_prefix_limit.unwrap());
}

#[cfg(test)]
pub(super) fn access_plants(initial: &ir::Function, map: &AccessMap, limit: i32) {
	use super::dot_prefix::{pass_header, predecessor_arg};
	use super::writer_prefix::def;
	use cranelift_codegen::{
		cursor::{Cursor, FuncCursor},
		dominator_tree::DominatorTree,
		flowgraph::ControlFlowGraph,
		ir::{types, InstBuilder, ValueDef},
	};

	let entry = initial.layout.entry_block().unwrap();
	let params = initial.dfg.block_params(entry);
	let &[_, rec, base, length, other, _] = params else {
		unreachable!()
	};
	let (load, clamp, fuel) = initial
		.layout
		.blocks()
		.find_map(|block| {
			initial.layout.block_insts(block).find_map(|inst| {
				let InstructionData::Load { arg, .. } = initial.dfg.insts[inst] else {
					return None;
				};
				let clamp = indexed_clamp(initial, arg, base, Opcode::Ishl, 3)?;
				let fuel = bound(initial, params, block, clamp.length, limit)?;
				Some((inst, clamp, fuel))
			})
		})
		.expect("sum prefix load");

	let reject = |label: &str, f: &ir::Function| {
		assert!(matches!(ir(f, map), Err(Finding::Memory(_))), "{label}");
		std::println!("PLANT {label} rejected");
	};
	let [physical, requested] = min_args(initial, clamp.length).unwrap();
	let [logical, offered] = min_args(initial, requested).unwrap();
	assert_eq!(physical, length);
	assert_eq!(
		initial.dfg.resolve_aliases(offered),
		initial.dfg.resolve_aliases(fuel)
	);
	for (label, at, index, replacement) in [
		("omitted physical length", clamp.length, 0, logical),
		("omitted fuel", requested, 1, logical),
	] {
		let mut plant = initial.clone();
		plant.dfg.inst_args_mut(def(initial, at).unwrap())[index] = replacement;
		reject(label, &plant);
	}

	let body = initial.layout.inst_block(load).unwrap();
	let cfg = ControlFlowGraph::with_function(initial);
	let dom = DominatorTree::with_function(initial, &cfg);
	let (outer, inner) = pass_header(initial, &cfg, body, fuel, rec).unwrap();
	let ValueDef::Param(block, outer_index) =
		initial.dfg.value_def(initial.dfg.resolve_aliases(logical))
	else {
		unreachable!()
	};
	assert_eq!(block, outer);
	let outer_back = cfg
		.pred_iter(outer)
		.find(|p| p.block != entry)
		.unwrap()
		.inst;
	let inner_arg = predecessor_arg(initial, outer_back, outer, outer_index).unwrap();
	let ValueDef::Param(block, inner_index) = initial
		.dfg
		.value_def(initial.dfg.resolve_aliases(inner_arg))
	else {
		unreachable!()
	};
	assert_eq!(block, inner);
	let inner_back = cfg
		.pred_iter(inner)
		.find(|p| dom.dominates(inner, p.block, &initial.layout))
		.unwrap()
		.inst;
	for (label, inst, index) in [
		(
			"changed logical limit on the inner back edge",
			inner_back,
			inner_index,
		),
		(
			"changed logical limit on the outer back edge",
			outer_back,
			outer_index,
		),
	] {
		let mut plant = initial.clone();
		let dfg = &mut plant.dfg;
		let InstructionData::Jump { destination, .. } = &mut dfg.insts[inst] else {
			unreachable!()
		};
		let mut at = 0;
		destination.update_args(&mut dfg.value_lists, |value| {
			let replacement = if at == index { length.into() } else { value };
			at += 1;
			replacement
		});
		reject(label, &plant);
	}

	for (label, base, clamped) in [("wrong base", other, true), ("raw index", base, false)] {
		let mut plant = initial.clone();
		let address = {
			let mut cursor = FuncCursor::new(&mut plant).at_inst(load);
			let index = if clamped {
				let zero = cursor.ins().iconst(types::I64, 0);
				cursor
					.ins()
					.select_spectre_guard(clamp.condition, clamp.index, zero)
			} else {
				clamp.index
			};
			let bytes = cursor.ins().ishl_imm_s(index, 3);
			cursor.ins().iadd(base, bytes)
		};
		plant.dfg.inst_args_mut(load)[0] = address;
		reject(label, &plant);
	}

	let mut bypass = initial.clone();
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
	reject("load off the true edge", &bypass);
}
