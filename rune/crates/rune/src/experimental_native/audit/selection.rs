use super::writer_prefix::{def, field, integer};
use super::*;
use crate::experimental_core::region::{FloatOp, Node, NodeOp, Scalar, MAX_REGION_SLOTS};
use crate::experimental_native::lower::selection::Proof;
use cranelift_codegen::flowgraph::ControlFlowGraph;
use ir::{condcodes::IntCC, Block, BlockCall, Function, Inst, Value};

fn args<const N: usize>(f: &Function, v: Value, code: Opcode) -> Option<[Value; N]> {
	let i = def(f, v)?;
	if f.dfg.insts[i].opcode() != code {
		return None;
	}
	let a: [Value; N] = f.dfg.inst_args(i).try_into().ok()?;
	Some(a.map(|v| f.dfg.resolve_aliases(v)))
}
fn cmp(f: &Function, v: Value, cc: IntCC) -> Option<[Value; 2]> {
	let InstructionData::IntCompare { args, cond, .. } = f.dfg.insts[def(f, v)?] else {
		return None;
	};
	(cond == cc).then(|| args.map(|v| f.dfg.resolve_aliases(v)))
}
fn edge(f: &Function, b: Block) -> Option<(Value, [BlockCall; 2])> {
	match f.dfg.insts[f.layout.last_inst(b)?] {
		InstructionData::Brif { arg, blocks, .. } => Some((arg, blocks)),
		_ => None,
	}
}
fn values(f: &Function, call: BlockCall) -> Option<[Value; 4]> {
	call.args(&f.dfg.value_lists)
		.take(4)
		.map(|v| v.as_value().map(|v| f.dfg.resolve_aliases(v)))
		.collect::<Option<Vec<_>>>()?
		.try_into()
		.ok()
}

// Follow entry values through loop parameters. Every incoming definition
// must be forwarding the same field, including all back edges.
fn origin(f: &Function, cfg: &ControlFlowGraph, v: Value, owner: Value, offset: i32) -> bool {
	let mut work = vec![v];
	let mut seen = Vec::new();
	let mut found = false;
	while let Some(v) = work.pop() {
		let v = f.dfg.resolve_aliases(v);
		if seen.contains(&v) {
			continue;
		}
		seen.push(v);
		if field(f, v, owner, offset) {
			found = true;
			continue;
		}
		let ir::ValueDef::Param(block, index) = f.dfg.value_def(v) else {
			return false;
		};
		for pred in cfg.pred_iter(block) {
			for call in f.dfg.insts[pred.inst]
				.branch_destination(&f.dfg.jump_tables, &f.dfg.exception_tables)
			{
				if call.block(&f.dfg.value_lists) != block {
					continue;
				}
				let Some(value) = call
					.args(&f.dfg.value_lists)
					.nth(index)
					.and_then(|v| v.as_value())
				else {
					return false;
				};
				work.push(value)
			}
		}
	}
	found
}

fn loads(
	f: &Function,
	params: &[Value],
	block: Block,
	index: Value,
	end: Value,
	allowed: &mut Vec<Inst>,
) -> Option<[Value; 3]> {
	let mut lanes = Vec::new();
	for i in f.layout.block_insts(block) {
		let InstructionData::Load {
			opcode: Opcode::Load,
			arg,
			offset,
			..
		} = f.dfg.insts[i]
		else {
			continue;
		};
		let n = lanes.len();
		let value = f.dfg.first_result(i);
		if n >= 3
			|| i32::from(offset) != 0
			|| f.dfg.value_type(value) != if n == 0 { types::I64 } else { types::F64 }
		{
			return None;
		}
		let proof = indexed_clamp(f, arg, params[2 + 2 * n], Opcode::Ishl, 3)?;
		if proof.index != index || proof.length != end {
			return None;
		}
		allowed.push(i);
		lanes.push(value)
	}
	lanes.try_into().ok()
}

// Walk backward through the source's definitions in lockstep with the
// actual CLIF expression. Compare both operands at every generation.
fn expression(
	f: &Function,
	cfg: &ControlFlowGraph,
	body: &[Node],
	expr: Value,
	lanes: [Value; 3],
	buf: Value,
) -> Option<()> {
	let mut want = [None; MAX_REGION_SLOTS];
	let mut started = false;
	for n in body.iter().rev() {
		if !started {
			if let NodeOp::Float { out, lhs, rhs, .. } = n.op {
				if out != lhs {
					return None;
				}
				want[rhs as usize] = Some(expr);
				started = true;
			}
			continue;
		}
		let slot = match n.op {
			NodeOp::Get { out, .. }
			| NodeOp::Float { out, .. }
			| NodeOp::Literal { out, .. }
			| NodeOp::Copy { out, .. } => out,
			_ => return None,
		};
		let Some(v) = want[slot as usize].take() else {
			continue;
		};
		let mut set = |s: u32, v: Value| -> Option<()> {
			let e = &mut want[s as usize];
			if e.is_some_and(|old| old != v) {
				return None;
			}
			*e = Some(v);
			Some(())
		};
		match n.op {
			NodeOp::Get { operand, .. } if v == lanes[operand as usize] => (),
			NodeOp::Literal {
				value,
				ty: Scalar::F64,
				..
			} => {
				if !matches!(f.dfg.insts[def(f,v)?],InstructionData::UnaryIeee64{imm,..} if imm.bits()==value as u64)
				{
					return None;
				}
			}
			NodeOp::Copy { src, .. } => set(src, v)?,
			NodeOp::Float { lhs, rhs, op, .. } => {
				let [x, y] = args(
					f,
					v,
					match op {
						FloatOp::Add => Opcode::Fadd,
						FloatOp::Sub => Opcode::Fsub,
						FloatOp::Mul => Opcode::Fmul,
						_ => return None,
					},
				)?;
				set(lhs, x)?;
				set(rhs, y)?;
			}
			_ => return None,
		}
	}
	for (s, val) in want.into_iter().enumerate() {
		if let Some(v) = val {
			let [bits] = args(f, v, Opcode::Bitcast)?;
			if !origin(f, cfg, bits, buf, 8 * s as i32) {
				return None;
			}
		}
	}
	started.then_some(())
}

pub(super) fn prove(f: &Function, params: &[Value], p: Proof, body: &[Node]) -> Option<Vec<Inst>> {
	let pool = &f.dfg.value_lists;
	let cfg = ControlFlowGraph::with_function(f);
	let hot = f.layout.blocks().find(|&b| {
		f.layout.block_insts(b).any(|i| {
			f.dfg.insts[i].opcode() == Opcode::Bor
				&& f.dfg.value_type(f.dfg.first_result(i)) == types::F64
		})
	})?;
	let [j, old, count, last, ref bases @ ..] = *f.dfg.block_params(hot) else {
		return None;
	};
	let mut incoming = cfg.pred_iter(hot).filter(|e| e.block != hot);
	let pre = incoming.next()?.block;
	let (guard, [start, slow]) = edge(f, pre)?;
	if incoming.next().is_some() || start.block(pool) != hot || slow.block(pool) == hot {
		return None;
	}
	let [zero, seed, delta, none] = values(f, start)?;
	if integer(f, delta) != Some(0) || integer(f, zero) != Some(0) || integer(f, none) != Some(-1) {
		return None;
	}
	let (again, [back, finish]) = edge(f, hot)?;
	let after = finish.block(pool);
	if back.block(pool) != hot || after == hot || cfg.pred_iter(after).count() != 1 {
		return None;
	}
	let [next, total, added, selected] = values(f, back)?;
	let mut inputs = params.to_vec();
	if !bases.is_empty() {
		if bases.len() != 3 {
			return None;
		}
		for (n, &base) in bases.iter().enumerate() {
			if start.args(pool).nth(4 + n)?.as_value() != Some(params[2 + 2 * n])
				|| back.args(pool).nth(4 + n)?.as_value() != Some(base)
			{
				return None;
			}
			inputs[2 + 2 * n] = base;
		}
	}
	let [a, end] = cmp(f, again, IntCC::UnsignedLessThan)?;
	let [index, one] = args(f, next, Opcode::Iadd)?;
	if a != next || index != j || integer(f, one) != Some(1) {
		return None;
	}
	let mut bound = end;
	for len in [params[7], params[5], params[3]] {
		let [min, n] = args(f, bound, Opcode::Umin)?;
		if n != len {
			return None;
		}
		bound = min;
	}
	let [limit, fuel] = args(f, bound, Opcode::Umin)?;
	let [both, room] = args(f, guard, Opcode::Band)?;
	let [hits, ceiling] = cmp(f, room, IntCC::SignedLessThanOrEqual)?;
	let [prior, debit] = args(f, fuel, Opcode::Iadd)?;
	let ir::ValueDef::Param(outer, _) = f.dfg.value_def(prior) else {
		return None;
	};
	let entry = f.layout.entry_block()?;
	let InstructionData::Jump { destination, .. } = f.dfg.insts[f.layout.last_inst(entry)?] else {
		return None;
	};
	let from_entry = |v: Value| {
		let ir::ValueDef::Param(b, i) = f.dfg.value_def(v) else {
			return None;
		};
		if b != outer || destination.block(pool) != outer {
			return None;
		}
		destination.args(pool).nth(i)?.as_value()
	};
	if !origin(f, &cfg, limit, params[0], 8 * p.limit as i32)
		|| integer(f, debit) != Some(-1)
		|| !field(f, from_entry(prior)?, params[1], ExitRecord::FUEL)
		|| !field(f, from_entry(hits)?, params[0], 8 * p.count as i32)
		|| !field(
			f,
			args::<1>(f, from_entry(seed)?, Opcode::Bitcast)?[0],
			params[0],
			8 * p.total as i32,
		) {
		return None;
	}
	let [pos, nonempty] = args(f, both, Opcode::Band)?;
	let [l, z] = cmp(f, pos, IntCC::SignedGreaterThan)?;
	let [e, z2] = cmp(f, nonempty, IntCC::NotEqual)?;

	let [max, span] = args(f, ceiling, Opcode::Isub)?;
	if l != limit
		|| integer(f, z) != Some(0)
		|| e != end
		|| integer(f, z2) != Some(0)
		|| integer(f, max) != Some(i64::MAX)
		|| span != end
	{
		return None;
	}
	let mut allowed = Vec::new();
	let lanes = loads(f, &inputs, hot, j, end, &mut allowed)?;
	loads(f, params, after, selected, end, &mut allowed)?;
	let [keep, current, previous] = args(f, selected, Opcode::Select)?;
	let [s, t] = cmp(f, keep, IntCC::SignedLessThan)?;
	if current != j
		|| previous != last
		|| s != lanes[0]
		|| !origin(f, &cfg, t, params[0], 8 * p.threshold as i32)
	{
		return None;
	}
	let [delta, k] = args(f, added, Opcode::Iadd)?;
	if delta != count || args::<1>(f, k, Opcode::Uextend)? != [keep] {
		return None;
	}
	let [yes, no] = args(f, total, Opcode::Bor)?;
	let [cand, mask] = args(f, yes, Opcode::Band)?;
	let [prior, inverse] = args(f, no, Opcode::Band)?;
	let [neg] = args(f, mask, Opcode::Bitcast)?;
	if prior != old
		|| args::<1>(f, inverse, Opcode::Bnot)? != [mask]
		|| args::<1>(f, neg, Opcode::Ineg)? != [k]
	{
		return None;
	}
	let [acc, expr] = args(f, cand, Opcode::Fadd)?;
	if acc != old {
		return None;
	}
	expression(f, &cfg, body, expr, lanes, params[0])?;
	let InstructionData::Jump { destination, .. } = f.dfg.insts[f.layout.last_inst(after)?] else {
		return None;
	};
	if destination.block(pool) != slow.block(pool) {
		return None;
	}
	let mut matched = [false; 3];
	for (a, b) in slow.args(pool).zip(destination.args(pool)) {
		let (a, b) = (
			f.dfg.resolve_aliases(a.as_value()?),
			f.dfg.resolve_aliases(b.as_value()?),
		);
		if a == fuel && args::<2>(f, b, Opcode::Isub) == Some([fuel, end]) {
			matched[0] = true
		}
		if a == hits && args::<2>(f, b, Opcode::Iadd) == Some([hits, added]) {
			matched[1] = true
		}
		if a == seed && b == total {
			matched[2] = true
		}
	}
	if !matched.into_iter().all(|v| v) {
		return None;
	}
	Some(allowed)
}

// The x64 XmmCmove pseudo contains an embedded conditional jump. A
// selection loop may only end in the unsigned next-row branch.
pub(in crate::experimental_native) fn machine(text: &str) -> bool {
	let mut found = false;
	for block in text.split("\nblock") {
		if !block.lines().any(|l| l.trim_start().starts_with("orpd ")) {
			continue;
		}
		if found {
			return false;
		}
		found = true;
		let mut masks = 0;
		let mut edge = false;
		for line in block.lines().skip(1) {
			let line = line.trim();
			if line.is_empty() {
				continue;
			}
			if edge {
				return false;
			}
			if line.starts_with("andpd ") {
				masks += 1
			}
			if line.starts_with("jb ")
				&& line.contains("; j label")
				&& line.matches(';').count() == 1
			{
				edge = true;
				continue;
			}
			if line.starts_with('j') || line.contains(';') || line.contains("$next") {
				return false;
			}
		}
		if masks != 2 || !edge {
			return false;
		}
	}
	found
}
