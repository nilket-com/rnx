//! The packed Bool prefix proves one complete byte per iteration.
use super::*;
use cranelift_codegen::{
	flowgraph::ControlFlowGraph,
	ir::{condcodes::IntCC, Block, BlockCall, Inst, Value, ValueDef},
};

fn resolve(f: &ir::Function, v: Value) -> Value {
	f.dfg.resolve_aliases(v)
}

fn def(f: &ir::Function, v: Value) -> Option<Inst> {
	f.dfg.value_def(resolve(f, v)).inst()
}

fn constant(f: &ir::Function, v: Value) -> Option<i64> {
	match f.dfg.insts[def(f, v)?] {
		InstructionData::UnaryImm {
			opcode: Opcode::Iconst,
			imm,
		} => Some(imm.bits()),
		_ => None,
	}
}

fn binary(f: &ir::Function, v: Value, opcode: Opcode) -> Option<[Value; 2]> {
	let inst = def(f, v)?;
	(f.dfg.insts[inst].opcode() == opcode).then_some(())?;
	let [a, b] = f.dfg.inst_args(inst).try_into().ok()?;
	Some([resolve(f, a), resolve(f, b)])
}

fn branch(f: &ir::Function, inst: Inst) -> Option<(Value, [BlockCall; 2])> {
	match f.dfg.insts[inst] {
		InstructionData::Brif { arg, blocks, .. } => Some((resolve(f, arg), blocks)),
		_ => None,
	}
}

fn compare(f: &ir::Function, v: Value, kind: IntCC) -> Option<[Value; 2]> {
	match f.dfg.insts[def(f, v)?] {
		InstructionData::IntCompare { cond, args, .. } if cond == kind => {
			Some(args.map(|v| resolve(f, v)))
		}
		_ => None,
	}
}

fn edge_arg(f: &ir::Function, call: BlockCall, i: usize) -> Option<Value> {
	call.args(&f.dfg.value_lists)
		.nth(i)?
		.as_value()
		.map(|v| resolve(f, v))
}

fn block(f: &ir::Function, call: BlockCall) -> Block {
	call.block(&f.dfg.value_lists)
}

fn frame_bound(
	f: &ir::Function,
	cfg: &ControlFlowGraph,
	v: Value,
	frame: Value,
	offset: i32,
) -> bool {
	let mut seen = Vec::new();
	let mut pending = vec![v];
	let mut from_frame = false;
	while let Some(v) = pending.pop() {
		let v = resolve(f, v);
		if seen.contains(&v) {
			continue;
		}
		seen.push(v);
		match f.dfg.value_def(v) {
			ValueDef::Result(inst, _) => match f.dfg.insts[inst] {
				InstructionData::Load {
					arg, offset: at, ..
				} if resolve(f, arg) == frame
					&& i32::from(at) == offset
					&& f.dfg.value_type(v) == types::I64 =>
				{
					from_frame = true;
				}
				_ => return false,
			},
			ValueDef::Param(owner, i) => {
				let mut parents = cfg.pred_iter(owner).peekable();
				if parents.peek().is_none() {
					return false;
				}
				for parent in parents {
					let destinations = f.dfg.insts[parent.inst]
						.branch_destination(&f.dfg.jump_tables, &f.dfg.exception_tables);
					for &edge in destinations {
						if block(f, edge) == owner {
							let Some(value) = edge_arg(f, edge, i) else {
								return false;
							};
							pending.push(value);
						}
					}
				}
			}
			_ => return false,
		}
	}
	from_frame
}

fn minimum_terms(f: &ir::Function, root: Value, want: [Value; 3], depth: u8) -> Option<u8> {
	if let Some(i) = want.iter().position(|&v| v == root) {
		return Some(1 << i);
	}
	if depth == 0 {
		return None;
	}
	let [a, b] = binary(f, root, Opcode::Umin)?;
	let a = minimum_terms(f, a, want, depth - 1)?;
	let b = minimum_terms(f, b, want, depth - 1)?;
	(a & b == 0).then_some(a | b)
}

fn constant_rhs(f: &ir::Function, v: Value, op: Opcode, rhs: i64) -> Option<Value> {
	let [a, b] = binary(f, v, op)?;
	(constant(f, b) == Some(rhs)).then_some(a)
}

fn software_popcount(f: &ir::Function, count: Value, byte: Value) -> Option<()> {
	let a = constant_rhs(f, count, Opcode::Band, 15)?;
	let [nibble, high] = binary(f, a, Opcode::Iadd)?;
	(constant_rhs(f, high, Opcode::Ushr, 4)? == nibble).then_some(())?;
	let [low, high] = binary(f, nibble, Opcode::Iadd)?;
	let pairs = constant_rhs(f, low, Opcode::Band, 51)?;
	let shifted = constant_rhs(f, high, Opcode::Band, 51)?;
	(constant_rhs(f, shifted, Opcode::Ushr, 2)? == pairs).then_some(())?;
	let [loaded, odd] = binary(f, pairs, Opcode::Isub)?;
	(loaded == byte).then_some(())?;
	let shifted = constant_rhs(f, odd, Opcode::Band, 85)?;
	(constant_rhs(f, shifted, Opcode::Ushr, 1)? == byte).then_some(())
}

#[derive(Clone, Copy)]
struct BytePrefix {
	limit: Value,
	clamp: IndexedClamp,
}

fn inspect(
	f: &ir::Function,
	at: Block,
	load: Inst,
	params: &[Value],
	offset: i32,
) -> Option<BytePrefix> {
	let &[frame, _, base, bit_len, _, _] = params else {
		return None;
	};
	let address = resolve(f, *f.dfg.inst_args(load).first()?);
	let [a, b] = binary(f, address, Opcode::Iadd)?;
	let guarded = if a == base {
		b
	} else if b == base {
		a
	} else {
		return None;
	};
	let select = def(f, guarded)?;
	(f.dfg.insts[select].opcode() == Opcode::SelectSpectreGuard).then_some(())?;
	let [guard, index, zero] = f.dfg.inst_args(select).try_into().ok()?;
	let guard = resolve(f, guard);
	let [index_test, bytes] = compare(f, guard, IntCC::UnsignedLessThan)?;
	(index_test == resolve(f, index) && constant(f, zero) == Some(0)).then_some(())?;
	let limit = constant_rhs(f, bytes, Opcode::Ushr, 3)?;

	let ValueDef::Param(head, 0) = f.dfg.value_def(index_test) else {
		return None;
	};
	let [_, total_ones] = f.dfg.block_params(head) else {
		return None;
	};
	let (condition, [yes, no]) = branch(f, f.layout.last_inst(head)?)?;
	(condition == guard && block(f, yes) == at && block(f, no) != at).then_some(())?;
	let cfg = ControlFlowGraph::with_function(f);
	taken_bound(f, &cfg, at, guard).then_some(())?;

	let back = f.layout.last_inst(at)?;
	let InstructionData::Jump { destination, .. } = f.dfg.insts[back] else {
		return None;
	};
	(block(f, destination) == head
		&& constant_rhs(f, edge_arg(f, destination, 0)?, Opcode::Iadd, 1)? == index_test)
		.then_some(())?;
	let [total, count] = binary(f, edge_arg(f, destination, 1)?, Opcode::Iadd)?;
	(total == *total_ones).then_some(())?;
	software_popcount(f, count, f.dfg.first_result(load))?;

	let mut entry = cfg.pred_iter(head).filter(|pred| pred.inst != back);
	let setup = entry.next()?;
	entry.next().is_none().then_some(())?;
	let (_, [enter, fallback]) = branch(f, setup.inst)?;
	(block(f, enter) == head
		&& block(f, fallback) != head
		&& constant(f, edge_arg(f, enter, 0)?) == Some(0)
		&& constant(f, edge_arg(f, enter, 1)?) == Some(0))
	.then_some(())?;

	// The scalar header's first branch tests its offered fuel for zero.
	// Its incoming argument on the skip-prefix edge identifies the same
	// local fuel that must participate in the prefix's byte bound.
	let scalar = block(f, fallback);
	let (no_fuel, _) = branch(f, f.layout.last_inst(scalar)?)?;
	let [tested, zero] = compare(f, no_fuel, IntCC::Equal)?;
	let ValueDef::Param(owner, i) = f.dfg.value_def(tested) else {
		return None;
	};
	(owner == scalar && constant(f, zero) == Some(0)).then_some(())?;
	let fuel = edge_arg(f, fallback, i)?;

	let mut guard_pred = cfg.pred_iter(setup.block);
	let gate = guard_pred.next()?;
	guard_pred.next().is_none().then_some(())?;
	let (condition, [enabled, other]) = branch(f, gate.inst)?;
	(block(f, enabled) == setup.block && block(f, other) != setup.block).then_some(())?;
	let [_, positive] = binary(f, condition, Opcode::Band)?;
	let [bound, zero] = compare(f, positive, IntCC::SignedGreaterThan)?;
	(constant(f, zero) == Some(0) && frame_bound(f, &cfg, bound, frame, offset)).then_some(())?;
	(minimum_terms(f, limit, [bound, bit_len, fuel], 2) == Some(7)).then_some(())?;
	Some(BytePrefix {
		limit,
		clamp: IndexedClamp {
			condition: guard,
			index: index_test,
			length: bytes,
		},
	})
}

pub(super) fn access(
	f: &ir::Function,
	block: Block,
	inst: Inst,
	params: &[Value],
	offset: i32,
) -> bool {
	inspect(f, block, inst, params, offset).is_some()
}

#[cfg(test)]
pub(in crate::experimental_native) fn plants(region: &Region) {
	use cranelift_codegen::cursor::{Cursor, FuncCursor};
	use cranelift_codegen::ir::{types, InstBuilder};
	let isa = super::super::lower::isa().unwrap();
	let initial = super::super::lower::build(region, &isa).unwrap();
	let map = AccessMap::of(region);
	assert!(ir(&initial, &map).is_ok());
	let entry = initial.layout.entry_block().unwrap();
	let params: [Value; 6] = initial.dfg.block_params(entry).try_into().unwrap();
	let offset = map.count_prefix_bound.unwrap();
	let (load, proof) = initial
		.layout
		.blocks()
		.find_map(|block| {
			initial.layout.block_insts(block).find_map(|inst| {
				(initial.dfg.insts[inst].opcode() == Opcode::Uload8)
					.then(|| inspect(&initial, block, inst, &params, offset))
					.flatten()
					.map(|proof| (inst, proof))
			})
		})
		.unwrap();
	let address = def(&initial, initial.dfg.inst_args(load)[0]).unwrap();
	let limit = def(&initial, proof.limit).unwrap();
	let logical = def(&initial, initial.dfg.inst_args(limit)[0]).unwrap();
	assert_eq!(initial.dfg.insts[limit].opcode(), Opcode::Umin);
	assert_eq!(initial.dfg.insts[logical].opcode(), Opcode::Umin);
	assert_eq!(
		resolve(&initial, initial.dfg.inst_args(logical)[1]),
		params[3]
	);
	let base_at = initial
		.dfg
		.inst_args(address)
		.iter()
		.position(|&v| resolve(&initial, v) == params[2])
		.unwrap();
	let guarded_at = 1 - base_at;

	let mut wrong_base = initial.clone();
	wrong_base.dfg.inst_args_mut(address)[base_at] = params[4];
	assert!(ir(&wrong_base, &map).is_err());
	std::println!("PLANT wrong base rejected");

	let mut wrong_length = initial.clone();
	wrong_length.dfg.inst_args_mut(logical)[1] = params[5];
	assert!(ir(&wrong_length, &map).is_err());
	std::println!("PLANT wrong length rejected");

	let mut raw = initial.clone();
	raw.dfg.inst_args_mut(address)[guarded_at] = proof.clamp.index;
	assert!(ir(&raw, &map).is_err());
	std::println!("PLANT missing clamp rejected");

	let mut unfueled = initial.clone();
	let term = unfueled.dfg.inst_args(limit)[0];
	unfueled.dfg.inst_args_mut(limit)[1] = term;
	assert!(ir(&unfueled, &map).is_err());
	std::println!("PLANT omitted fuel rejected");

	let mut rounded = initial;
	let rounded_bits = {
		let mut cursor = FuncCursor::new(&mut rounded).at_inst(logical);
		let seven = cursor.ins().iconst(types::I64, 7);
		cursor.ins().iadd(params[3], seven)
	};
	rounded.dfg.inst_args_mut(logical)[1] = rounded_bits;
	assert!(ir(&rounded, &map).is_err());
	std::println!("PLANT rounded-up physical bound rejected");
}
