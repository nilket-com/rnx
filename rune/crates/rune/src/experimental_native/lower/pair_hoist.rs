use super::*;
use ir::{Opcode, ValueDef};

/// Place the invariant values after e-graph optimization and before register allocation.
pub(in crate::experimental_native) fn apply(f: &mut ir::Function, limit_offset: i32) -> Option<()> {
	let entry = f.layout.entry_block()?;
	let insertion = f.layout.last_inst(entry)?;
	let body = f.layout.blocks().find(|&block| {
		f.layout.block_insts(block).any(|inst| {
			f.dfg.insts[inst].opcode() == Opcode::Fmul
				&& f.dfg.value_type(f.dfg.first_result(inst)) == types::F64X2
		})
	})?;
	// Move only total, pure instructions whose operands already dominate
	// the entry terminator. Leave the per-row guard and address in place.
	let head = match f.dfg.insts[f.layout.last_inst(body)?] {
		ir::InstructionData::Jump { destination, .. } => destination.block(&f.dfg.value_lists),
		_ => return None,
	};
	let instructions: Vec<_> = f
		.layout
		.block_insts(head)
		.chain(f.layout.block_insts(body))
		.collect();
	for inst in instructions {
		if !matches!(
			f.dfg.insts[inst].opcode(),
			Opcode::Iconst
				| Opcode::Band
				| Opcode::Vconst
				| Opcode::Icmp
				| Opcode::SelectSpectreGuard
				| Opcode::Bitcast
				| Opcode::Splat
		) {
			continue;
		}
		let invariant = f
			.dfg
			.inst_args(inst)
			.iter()
			.all(|&arg| match f.dfg.value_def(arg) {
				ValueDef::Param(block, _) => block == entry,
				ValueDef::Result(def, _) => f.layout.inst_block(def) == Some(entry),
				_ => false,
			});
		if invariant {
			f.layout.remove_inst(inst);
			f.layout.insert_inst(inst, insertion);
		}
	}
	// Shorten the lifetime of the frame limit. In these
	// writers the limit comparison precedes exit writes, and the original fuel value
	// stays live through the prefix debit.
	use cranelift_codegen::cursor::{Cursor, FuncCursor};
	let params = f.dfg.block_params(entry);
	let frame = params[0];

	let uses: Vec<_> = f
		.layout
		.blocks()
		.filter(|&b| b != entry && b != body)
		.flat_map(|b| f.layout.block_insts(b))
		.collect();
	for inst in uses {
		let (operand, base, displacement) = match f.dfg.insts[inst] {
			ir::InstructionData::IntCompare {
				cond: IntCC::SignedLessThan,
				..
			} => (1, frame, limit_offset),

			_ => continue,
		};
		let value = f.dfg.inst_args(inst)[operand];
		let ValueDef::Result(load, _) = f.dfg.value_def(value) else {
			continue;
		};
		let ir::InstructionData::Load {
			arg, offset, flags, ..
		} = f.dfg.insts[load]
		else {
			continue;
		};
		if f.layout.inst_block(load) != Some(entry)
			|| arg != base
			|| i32::from(offset) != displacement
		{
			continue;
		}
		let flags = f.dfg.mem_flags[flags];
		let new_value =
			FuncCursor::new(f)
				.at_inst(inst)
				.ins()
				.load(types::I64, flags, base, offset);
		f.dfg.inst_args_mut(inst)[operand] = new_value;
	}
	Some(())
}
