use super::{
	dot_prefix::predecessor_arg,
	writer_prefix::{def, integer},
	Finding,
};
use crate::experimental_core::region::{abi::ExitRecord, Fill, Status, MAX_FILL_DESTINATIONS};
use cranelift_codegen::{
	dominator_tree::DominatorTree,
	flowgraph::ControlFlowGraph,
	ir::{Block, Function, Inst, InstructionData, Opcode, Value, ValueDef},
};
use std::prelude::rust_2021::*;

pub(super) struct Audit {
	proof: Fill,
	stores: [Option<Inst>; MAX_FILL_DESTINATIONS],
	row: Option<Value>,
}

impl Audit {
	pub(super) fn new(proof: Fill) -> Self {
		Self {
			proof,
			stores: [None; MAX_FILL_DESTINATIONS],
			row: None,
		}
	}

	/// The store location binds its bytecode ordinal to one ABI operand.
	pub(super) fn store(
		&mut self,
		f: &Function,
		params: &[Value],
		block: Block,
		inst: Inst,
		address: Value,
	) -> bool {
		let Some(ordinal) = self.proof.ordinal(f.srcloc(inst).bits()) else {
			return false;
		};
		let Some(clamp) =
			super::indexed_clamp(f, address, params[2 + 2 * ordinal], Opcode::Ishl, 3)
		else {
			return false;
		};
		if self.stores[ordinal].is_some()
			|| clamp.length != params[3 + 2 * ordinal]
			|| !super::dominated_bound(f, block, clamp.condition)
		{
			return false;
		}
		let row = f.dfg.resolve_aliases(clamp.index);
		if self.row.is_some_and(|previous| previous != row) {
			return false;
		}
		self.stores[ordinal] = Some(inst);
		self.row = Some(row);
		true
	}

	pub(super) fn verify(&self, f: &Function, entry: Block, record: Value) -> Result<(), Finding> {
		let invalid = |message: &str| Finding::Memory(message.into());
		let Some(row) = self.row else {
			return Err(invalid("missing fill stores"));
		};
		if self.stores[..self.proof.count].iter().any(Option::is_none) {
			return Err(invalid("missing fill store"));
		}
		let ValueDef::Param(header, position) = f.dfg.value_def(row) else {
			return Err(invalid("fill row is not a loop parameter"));
		};
		let cfg = ControlFlowGraph::with_function(f);
		let dom = DominatorTree::with_function(f, &cfg);
		let mut start = None;
		let mut back = None;
		for pred in cfg.pred_iter(header) {
			let Some(input) = predecessor_arg(f, pred.inst, header, position) else {
				return Err(invalid("fill row edge"));
			};
			let ok = if dom.dominates(header, pred.inst, &f.layout) {
				increments(f, row, input) && back.replace(pred.block).is_none()
			} else {
				integer(f, input) == Some(0) && start.replace(pred.block).is_none()
			};
			if !ok {
				return Err(invalid("fill row induction"));
			}
		}
		let (Some(start), Some(back)) = (start, back) else {
			return Err(invalid("fill loop edges"));
		};

		// At each join the already executed store prefix must agree. Only
		// an edge to the header can reset it, after the complete row.
		let mut states = vec![None; f.dfg.num_blocks()];
		let mut pending = vec![(entry, 0)];
		let mut reached_stores = 0;
		while let Some((block, mut count)) = pending.pop() {
			match states[block.as_u32() as usize] {
				Some(expected) if expected == count => continue,
				Some(_) => return Err(invalid("fill prefix disagrees at join")),
				None => states[block.as_u32() as usize] = Some(count),
			}
			let mut exit_pc = None;
			for inst in f.layout.block_insts(block) {
				if let Some(ordinal) = self.stores[..self.proof.count]
					.iter()
					.position(|&store| store == Some(inst))
				{
					if ordinal != count || !dom.dominates(header, inst, &f.layout) {
						return Err(invalid("fill stores out of bytecode order"));
					}
					count += 1;
					reached_stores += 1;
				}
				match f.dfg.insts[inst] {
					InstructionData::Store { args, offset, .. }
						if f.dfg.resolve_aliases(args[1]) == record
							&& i64::from(offset) == i64::from(ExitRecord::PC) =>
					{
						if exit_pc.is_some() {
							return Err(invalid("duplicate fill exit pc"));
						}
						exit_pc = integer(f, args[0]).and_then(|value| u32::try_from(value).ok());
					}
					data if data.opcode() == Opcode::Return => {
						let status = f
							.dfg
							.inst_args(inst)
							.first()
							.and_then(|&value| integer(f, value))
							.and_then(|value| u32::try_from(value).ok())
							.and_then(Status::from_u32);
						let (Some(pc), Some(status)) = (exit_pc, status) else {
							return Err(invalid("fill exit lacks a constant pc or status"));
						};
						if self.proof.preceding(pc, status) != count {
							return Err(invalid("fill exit with wrong store prefix"));
						}
					}
					_ => {}
				}
			}
			for successor in cfg.succ_iter(block) {
				let count = if successor == header {
					if !((block == back && count == self.proof.count)
						|| (block == start && count == 0))
					{
						return Err(invalid("fill header reached with wrong store prefix"));
					}
					0
				} else {
					count
				};
				pending.push((successor, count));
			}
		}
		if reached_stores != self.proof.count {
			return Err(invalid("unreachable fill store"));
		}
		Ok(())
	}
}

fn increments(f: &Function, row: Value, input: Value) -> bool {
	let Some(inst) = def(f, input) else {
		return false;
	};
	if f.dfg.insts[inst].opcode() != Opcode::Iadd {
		return false;
	}
	let [left, right] = f.dfg.inst_args(inst) else {
		return false;
	};
	(f.dfg.resolve_aliases(*left) == row && integer(f, *right) == Some(1))
		|| (f.dfg.resolve_aliases(*right) == row && integer(f, *left) == Some(1))
}
