use super::{
	dot_prefix::predecessor_arg,
	writer_prefix::{def, integer},
};
use cranelift_codegen::{
	dominator_tree::DominatorTree,
	flowgraph::ControlFlowGraph,
	ir::{Block, Function, Opcode, Value, ValueDef},
};

/// The address uses the zero-based store counter. A back edge can advance the
/// counter only after passing the sole destination store.
pub(super) fn row_induction(f: &Function, store: Block, row: Value) -> bool {
	let ValueDef::Param(header, position) = f.dfg.value_def(row) else {
		return false;
	};
	let cfg = ControlFlowGraph::with_function(f);
	let dom = DominatorTree::with_function(f, &cfg);
	if !dom.dominates(header, store, &f.layout) {
		return false;
	}
	let mut start = false;
	let mut back = false;
	for pred in cfg.pred_iter(header) {
		let Some(input) = predecessor_arg(f, pred.inst, header, position) else {
			return false;
		};
		if dom.dominates(header, pred.inst, &f.layout) {
			if back || !dom.dominates(store, pred.inst, &f.layout) || !increments(f, row, input) {
				return false;
			}
			back = true;
		} else {
			if start || integer(f, input) != Some(0) {
				return false;
			}
			start = true;
		}
	}
	start && back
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
