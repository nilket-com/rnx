//! Audit the guarded load and ordered scalar mask of a filtered sum.
use super::dot_prefix::predecessor_arg;
use super::sum_prefix::bound;
use super::writer_prefix::{def, induction, integer};
use super::*;
use cranelift_codegen::flowgraph::ControlFlowGraph;
use cranelift_codegen::ir::{Block, Inst, Value, ValueDef};

struct Row {
	#[cfg(test)]
	start: Inst,
	#[cfg(test)]
	back: Inst,
	#[cfg(test)]
	head: Block,
	#[cfg(test)]
	compare: Inst,
	#[cfg(test)]
	select: Inst,
}

fn zero_float(f: &ir::Function, value: Value) -> bool {
	def(f, value).is_some_and(|inst| {
		matches!(f.dfg.insts[inst],
			InstructionData::UnaryIeee64 { opcode: Opcode::F64const, imm } if imm.bits() == 0)
	})
}

fn uncast(f: &ir::Function, value: Value, kind: ir::Type) -> Option<Value> {
	let inst = def(f, value)?;
	if f.dfg.insts[inst].opcode() != Opcode::Bitcast || f.dfg.value_type(value) != kind {
		return None;
	}
	Some(f.dfg.resolve_aliases(*f.dfg.inst_args(inst).first()?))
}

fn row(f: &ir::Function, body: Block, load: Inst, clamp: IndexedClamp) -> Option<Row> {
	let ValueDef::Param(head, 0) = f.dfg.value_def(clamp.index) else {
		return None;
	};
	let &[_, sum] = f.dfg.block_params(head) else {
		return None;
	};
	let back = f.layout.last_inst(body)?;
	if !induction(f, body, clamp) {
		return None;
	}
	let final_sum = predecessor_arg(f, back, head, 1)?;
	let add = def(f, final_sum)?;
	if f.dfg.insts[add].opcode() != Opcode::Fadd || f.layout.inst_block(add) != Some(body) {
		return None;
	}
	let [prior, selected] = f.dfg.inst_args(add).try_into().ok()?;
	if f.dfg.resolve_aliases(prior) != sum {
		return None;
	}
	let select = def(f, uncast(f, selected, types::F64)?)?;
	if f.dfg.insts[select].opcode() != Opcode::Select {
		return None;
	}
	let [keep, yes, no] = f.dfg.inst_args(select).try_into().ok()?;
	if f.dfg.value_type(yes) != types::I64 || integer(f, no) != Some(0) {
		return None;
	}
	let compare = def(f, keep)?;
	let InstructionData::FloatCompare {
		cond: FloatCC::GreaterThan,
		args,
		..
	} = f.dfg.insts[compare]
	else {
		return None;
	};
	let [lane, threshold] = args.map(|arg| f.dfg.resolve_aliases(arg));
	let bits = uncast(f, lane, types::F64)?;
	let yes = f.dfg.resolve_aliases(yes);
	if !zero_float(f, threshold)
		|| bits != f.dfg.first_result(load)
		|| (yes != bits && uncast(f, yes, types::I64) != Some(lane))
	{
		return None;
	}

	let cfg = ControlFlowGraph::with_function(f);
	let start = cfg.pred_iter(head).find(|edge| edge.inst != back)?.inst;
	if !zero_float(f, predecessor_arg(f, start, head, 1)?)
		|| cfg.pred_iter(body).next()?.block != head
		|| !taken_bound(f, &cfg, body, clamp.condition)
		|| !f
			.layout
			.block_insts(body)
			.all(|i| match f.dfg.insts[i].opcode() {
				Opcode::Load | Opcode::Store | Opcode::Uload8 => i == load,
				Opcode::Fadd => i == add,
				_ => true,
			}) {
		return None;
	}
	Some(Row {
		#[cfg(test)]
		start,
		#[cfg(test)]
		back,
		#[cfg(test)]
		head,
		#[cfg(test)]
		compare,
		#[cfg(test)]
		select,
	})
}

pub(super) fn access(
	f: &ir::Function,
	params: &[Value],
	body: Block,
	load: Inst,
	address: Value,
	limit: i32,
) -> bool {
	let &[_, _, base, _, _, _] = params else {
		return false;
	};
	let Some(clamp) = indexed_clamp(f, address, base, Opcode::Ishl, 3) else {
		return false;
	};
	bound(f, params, body, clamp.length, limit).is_some() && row(f, body, load, clamp).is_some()
}

#[cfg(test)]
pub(in crate::experimental_native) fn plants(region: &Region) {
	use cranelift_codegen::{
		cursor::{Cursor, FuncCursor},
		ir::InstBuilder,
	};

	let isa = super::super::lower::isa().unwrap();
	let initial = super::super::lower::build(region, &isa).unwrap();
	let map = AccessMap::of(region);
	assert!(ir(&initial, &map).is_ok());
	let limit = map.filtered_prefix_limit.unwrap();
	super::sum_prefix::access_plants(&initial, &map, limit);

	let entry = initial.layout.entry_block().unwrap();
	let params = initial.dfg.block_params(entry);
	let (shape, clamp) = initial
		.layout
		.blocks()
		.find_map(|body| {
			initial.layout.block_insts(body).find_map(|load| {
				let InstructionData::Load { arg, .. } = initial.dfg.insts[load] else {
					return None;
				};
				let clamp = indexed_clamp(&initial, arg, params[2], Opcode::Ishl, 3)?;
				bound(&initial, params, body, clamp.length, limit)?;
				Some((row(&initial, body, load, clamp)?, clamp))
			})
		})
		.expect("masked filtered prefix load");
	let reject = |label: &str, f: &ir::Function| {
		assert!(matches!(ir(f, &map), Err(Finding::Memory(_))), "{label}");
		std::println!("PLANT {label} rejected");
	};

	let mut unordered = initial.clone();
	let InstructionData::FloatCompare { cond, .. } = &mut unordered.dfg.insts[shape.compare] else {
		unreachable!()
	};
	*cond = FloatCC::UnorderedOrGreaterThan;
	reject("unordered predicate", &unordered);

	let mut reversed = initial.clone();
	let InstructionData::FloatCompare { args, .. } = &mut reversed.dfg.insts[shape.compare] else {
		unreachable!()
	};
	args.swap(0, 1);
	reject("reversed predicate", &reversed);

	let mut wrong_seed = initial.clone();
	let negative_zero = FuncCursor::new(&mut wrong_seed)
		.at_inst(shape.start)
		.ins()
		.f64const(-0.0);
	let dfg = &mut wrong_seed.dfg;
	let InstructionData::Brif { blocks, .. } = &mut dfg.insts[shape.start] else {
		unreachable!()
	};
	assert_eq!(blocks[0].block(&dfg.value_lists), shape.head);
	let mut at = 0;
	blocks[0].update_args(&mut dfg.value_lists, |value| {
		let replacement = if at == 1 { negative_zero.into() } else { value };
		at += 1;
		replacement
	});
	reject("negative-zero seed", &wrong_seed);

	let mut wrong_false = initial.clone();
	let sign_bit = FuncCursor::new(&mut wrong_false)
		.at_inst(shape.select)
		.ins()
		.iconst(types::I64, i64::MIN);
	wrong_false.dfg.inst_args_mut(shape.select)[2] = sign_bit;
	reject("negative-zero false arm", &wrong_false);

	let mut swapped_arms = initial.clone();
	swapped_arms.dfg.inst_args_mut(shape.select).swap(1, 2);
	reject("swapped select arms", &swapped_arms);

	let mut wrong_true = initial.clone();
	wrong_true.dfg.inst_args_mut(shape.select)[1] = clamp.index;
	reject("wrong select value", &wrong_true);

	let mut wrong_increment = initial;
	let dfg = &mut wrong_increment.dfg;
	let InstructionData::Jump { destination, .. } = &mut dfg.insts[shape.back] else {
		unreachable!()
	};
	let mut at = 0;
	destination.update_args(&mut dfg.value_lists, |value| {
		let replacement = if at == 0 { clamp.index.into() } else { value };
		at += 1;
		replacement
	});
	reject("wrong back-edge increment", &wrong_increment);
}
