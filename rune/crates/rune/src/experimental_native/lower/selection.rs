//! One proved prefix per outer pass. No observation point within a row.
use super::dot_prefix::{comparison, increments, literal};
use super::*;
use crate::experimental_core::region::{pair::Storage, Node};
use ir::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::experimental_native) struct Proof {
	pub limit: u32,
	pub threshold: u32,
	pub count: u32,
	pub total: u32,
	pub index: u32,
	pub flag: u32,
	pub one: u32,
	pub scratch: u32,
	pub end: usize,
}

#[cold]
pub(in crate::experimental_native) fn analyze(r: &Region) -> Option<Proof> {
	let c = r.collection?;
	if r.reads_three()?.kinds != [Scalar::I64, Scalar::F64, Scalar::F64]
		|| c.second.is_none()
		|| c.storage != Storage::Packed
		|| c.writes
		|| c.iteration
		|| r.iter.is_some()
		|| !r.sites.is_empty()
		|| r.header_node != 0
		|| r.entry.len() > 64
	{
		return None;
	}
	let [bound, test, outer, seed, header, inner, get, predicate, clear, arm, ..] =
		r.nodes.as_slice()
	else {
		return None;
	};
	let (pf, pass, bound_slot) = comparison(test)?;
	let (flag, index, limit) = comparison(header)?;
	let (one, scratch, threshold) = comparison(predicate)?;
	let NodeOp::Branch {
		condition,
		yes: Target::Node(10),
		no: Target::Node(join),
	} = arm.op
	else {
		return None;
	};
	let tail = r.nodes.get(join as usize..)?;
	let [inc, step, back, pass_one, pass_step, done, repeat] = tail else {
		return None;
	};
	if !matches!(bound.op,NodeOp::Literal{out,ty:Scalar::I64,..} if out==index)
		|| bound_slot != index
		|| literal(seed, Scalar::I64, 0)? != index
		|| !matches!(outer.op,NodeOp::Branch{condition,yes:Target::Node(3),no:Target::Exit(_)} if condition==pf)
		|| !matches!(inner.op,NodeOp::Branch{condition,yes:Target::Node(6),no:Target::Node(target)} if condition==flag && target==join+3)
		|| !matches!(get.op,NodeOp::Get{operand:0,out,index:j,ty:Scalar::I64,..} if out==scratch && j==index)
		|| literal(clear, Scalar::Unit, 0)? != scratch
		|| condition != one
		|| literal(inc, Scalar::I64, 1)? != one
		|| !increments(step, index, one)
		|| !matches!(
			back.op,
			NodeOp::Jump {
				target: Target::Node(4)
			}
		)
		|| literal(pass_one, Scalar::I64, 1)? != flag
		|| !increments(pass_step, pass, flag)
		|| literal(done, Scalar::Unit, 0)? != index
		|| !matches!(
			repeat.op,
			NodeOp::Jump {
				target: Target::Node(0)
			}
		) {
		return None;
	}
	let mut end = join as usize;
	if matches!(r.nodes.get(end.checked_sub(1)?)?.op,NodeOp::Jump{target:Target::Node(t)} if t==join)
	{
		end -= 1
	}
	let body = r.nodes.get(10..end)?;
	for (i, n) in r.nodes.iter().enumerate() {
		let next = if matches!(n.op, NodeOp::Branch { .. } | NodeOp::Jump { .. }) {
			None
		} else {
			Some(Target::Node(i as u32 + 1))
		};
		if n.next != next || n.charged.is_some() != matches!(i, 0 | 4) {
			return None;
		}
		if let NodeOp::Get { retry, .. }
		| NodeOp::Arith {
			retry: Some(retry), ..
		} = n.op
		{
			let e = r.exits.get(retry as usize)?;
			if e.pc != n.pc || e.status != Status::Retry || e.restore || e.replay.is_some() {
				return None;
			}
		}
	}
	let mut slots = 0u64;
	for s in [pass, limit, threshold, index, pf, flag, one, scratch] {
		let expected = if [pass, limit, threshold].contains(&s) {
			EntryClass::Guard(Scalar::I64)
		} else {
			EntryClass::Scalar
		};
		if *r.entry.get(s as usize)? != expected || slots & (1 << s) != 0 {
			return None;
		}
		slots |= 1 << s;
	}
	let mut total = None;
	let mut count = None;
	let mut lanes = 0;
	// Only reads defined on this row or invariant guarded inputs may
	// contribute to the arm. Check for reads of the accumulator again
	// once its slot is known.
	let mut floats = 0u64;
	let mut literal_one = None;
	for node in body {
		let out = match node.op {
			NodeOp::Float {
				out,
				op: FloatOp::Add,
				lhs,
				rhs,
			} if lhs == out && total.is_none() && count.is_none() => {
				if *r.entry.get(out as usize)? != EntryClass::Guard(Scalar::F64)
					|| floats & (1u64.checked_shl(rhs)?) == 0
				{
					return None;
				}
				total = Some(out);
				continue;
			}
			NodeOp::Arith { out, rhs, .. }
				if count.is_none()
					&& total.is_some()
					&& increments(node, out, rhs)
					&& literal_one == Some(rhs) =>
			{
				if *r.entry.get(out as usize)? != EntryClass::Guard(Scalar::I64)
					|| slots & (1 << out) != 0
				{
					return None;
				}
				count = Some(out);
				continue;
			}
			NodeOp::Literal {
				ty: Scalar::Unit,
				value: 0,
				out,
			} => out,
			NodeOp::Literal {
				ty: Scalar::I64,
				value: 1,
				out,
			} if total.is_some() && count.is_none() => {
				literal_one = Some(out);
				floats &= !1u64.checked_shl(out)?;
				require_temp(r, out, slots, scratch)?;
				continue;
			}
			NodeOp::Get {
				operand: op @ (1 | 2),
				out,
				index: j,
				ty: Scalar::F64,
				..
			} if j == index && total.is_none() => {
				lanes |= 1 << op;
				out
			}
			NodeOp::Literal {
				ty: Scalar::F64,
				out,
				..
			} if total.is_none() => out,
			NodeOp::Float {
				out,
				op: FloatOp::Mul | FloatOp::Add | FloatOp::Sub,
				lhs,
				rhs,
			} if total.is_none() => {
				for src in [lhs, rhs] {
					if floats & 1u64.checked_shl(src)? == 0
						&& *r.entry.get(src as usize)? != EntryClass::Guard(Scalar::F64)
					{
						return None;
					}
				}
				out
			}
			NodeOp::Copy {
				out,
				src,
				ty: Scalar::F64,
			} if total.is_none()
				&& (floats & 1u64.checked_shl(src)? != 0
					|| *r.entry.get(src as usize)? == EntryClass::Guard(Scalar::F64)) =>
			{
				out
			}
			_ => return None,
		};
		require_temp(r, out, slots, scratch)?;
		if literal_one == Some(out) {
			literal_one = None
		}
		if matches!(
			node.op,
			NodeOp::Literal {
				ty: Scalar::Unit,
				..
			}
		) {
			floats &= !(1 << out)
		} else {
			floats |= 1 << out
		}
	}
	let total = total?;
	if floats & (1 << scratch) != 0
		|| lanes != 6
		|| body.iter().any(|n| match n.op {
			NodeOp::Float { out, lhs, rhs, .. } => out != total && (lhs == total || rhs == total),
			NodeOp::Copy { src, .. } => src == total,
			_ => false,
		}) {
		return None;
	}
	Some(Proof {
		limit,
		threshold,
		count: count?,
		total,
		index,
		flag,
		one,
		scratch,
		end,
	})
}

fn require_temp(r: &Region, out: u32, slots: u64, scratch: u32) -> Option<()> {
	(*r.entry.get(out as usize)? == EntryClass::Scalar
		&& (out == scratch || slots & (1 << out) == 0))
		.then_some(())
}

fn row(
	b: &mut FunctionBuilder<'_>,
	idx: Value,
	end: Value,
	inputs: [(Value, Value); 3],
	mem: MemFlagsData,
) -> [Value; 3] {
	let valid = b.ins().icmp(IntCC::UnsignedLessThan, idx, end);
	let zero = b.ins().iconst(types::I64, 0);
	let safe = b.ins().select_spectre_guard(valid, idx, zero);
	let offset = b.ins().ishl_imm_s(safe, 3);
	core::array::from_fn(|i| {
		let addr = b.ins().iadd(inputs[i].0, offset);
		b.ins()
			.load(if i == 0 { types::I64 } else { types::F64 }, mem, addr, 0)
	})
}

type Frame = [Option<(Value, Scalar)>; MAX_REGION_SLOTS];
fn tree(
	b: &mut FunctionBuilder<'_>,
	body: &[Node],
	lanes: [Value; 3],
	p: Proof,
	mut env: Frame,
) -> (Value, Frame) {
	let mut expr = None;
	for node in body {
		let (dest, v, ty) = match node.op {
			NodeOp::Get { out, operand, .. } => (out, lanes[operand as usize], Scalar::F64),
			NodeOp::Literal {
				out,
				ty: Scalar::F64,
				value,
			} => (
				out,
				b.ins()
					.f64const(ir::immediates::Ieee64::with_bits(value as u64)),
				Scalar::F64,
			),
			NodeOp::Literal { out, ty, value } => (out, b.ins().iconst(types::I64, value), ty),
			NodeOp::Copy { out, src, ty } => (out, env[src as usize].unwrap().0, ty),
			NodeOp::Float { out, lhs, rhs, op } => {
				let y = env[rhs as usize].unwrap().0;
				if out == p.total {
					expr = Some(y);
					continue;
				}
				let x = env[lhs as usize].unwrap().0;
				let v = match op {
					FloatOp::Add => b.ins().fadd(x, y),
					FloatOp::Sub => b.ins().fsub(x, y),
					FloatOp::Mul => b.ins().fmul(x, y),
					_ => unreachable!(),
				};
				(out, v, Scalar::F64)
			}
			NodeOp::Arith { .. } => continue,
			_ => unreachable!(),
		};
		env[dest as usize] = Some((v, ty));
	}
	(expr.unwrap(), env)
}

pub(super) struct State<'a> {
	pub vars: &'a [Variable],
	pub floats: &'a [Option<Variable>],
	pub masks: [Variable; 3],
	pub fuel: Variable,
}
pub(super) fn emit(
	b: &mut FunctionBuilder<'_>,
	r: &Region,
	p: Proof,
	inputs: [(Value, Value); 3],
	state: State<'_>,
	scalar: Block,
	mem: MemFlagsData,
) {
	let State {
		vars,
		floats,
		masks,
		fuel,
	} = state;
	let var = |s: u32| vars[s as usize];
	let fvar = |s: u32| floats[s as usize].unwrap();
	let zero = b.ins().iconst(types::I64, 0);
	let one = b.ins().iconst(types::I64, 1);
	let limit = b.use_var(var(p.limit));
	let threshold = b.use_var(var(p.threshold));
	let offered = b.use_var(fuel);
	let count = b.use_var(var(p.count));
	let total = b.use_var(fvar(p.total));
	let mut end = b.ins().umin(limit, offered);
	for (_, len) in inputs {
		end = b.ins().umin(end, len);
	}
	let positive = b.ins().icmp(IntCC::SignedGreaterThan, limit, zero);
	let nonempty = b.ins().icmp(IntCC::NotEqual, end, zero);
	let max = b.ins().iconst(types::I64, i64::MAX);
	let ceiling = b.ins().isub(max, end);
	let fits = b.ins().icmp(IntCC::SignedLessThanOrEqual, count, ceiling);
	let ok = b.ins().band(positive, nonempty);
	let ok = b.ins().band(ok, fits);
	let body = &r.nodes[10..p.end];
	let mut env = [None; MAX_REGION_SLOTS];
	for (i, e) in r.entry.iter().enumerate() {
		if *e == EntryClass::Guard(Scalar::F64) && i != p.total as usize {
			env[i] = Some((b.use_var(fvar(i as u32)), Scalar::F64));
		}
	}
	let hot = b.create_block();
	let after = b.create_block();
	for ty in [types::I64, types::F64, types::I64, types::I64] {
		b.append_block_param(hot, ty);
	}
	let none = b.ins().iconst(types::I64, -1);
	b.ins().brif(
		ok,
		hot,
		&[zero.into(), total.into(), zero.into(), none.into()],
		scalar,
		&[],
	);
	b.switch_to_block(hot);
	let [j, old, hits, last] = b.block_params(hot) else {
		unreachable!()
	};
	let (j, old, hits, last) = (*j, *old, *hits, *last);
	let lanes = row(b, j, end, inputs, mem);
	let keep = b.ins().icmp(IntCC::SignedLessThan, lanes[0], threshold);
	let k = b.ins().uextend(types::I64, keep);
	let mask = b.ins().ineg(k);
	let m = b.ins().bitcast(types::F64, MemFlagsData::new(), mask);
	let (expr, _) = tree(b, body, lanes, p, env);
	let cand = b.ins().fadd(old, expr);
	let yes = b.ins().band(cand, m);
	let no = b.ins().band_not(old, m);
	let total = b.ins().bor(yes, no);
	let delta = b.ins().iadd(hits, k);
	let last = b.ins().select(keep, j, last);
	let next = b.ins().iadd(j, one);
	let again = b.ins().icmp(IntCC::UnsignedLessThan, next, end);
	b.ins().brif(
		again,
		hot,
		&[next.into(), total.into(), delta.into(), last.into()],
		after,
		&[],
	);
	b.switch_to_block(after);
	let count = b.ins().iadd(count, delta);
	// Rebuild arm temporaries from the last selected row. With no
	// hit the sentinel is u64::MAX and the arm writes stay masked.
	let hit = b.ins().icmp(IntCC::UnsignedLessThan, last, end);
	let at_end = b.ins().iadd(last, one);
	let final_hit = b.ins().icmp(IntCC::Equal, at_end, end);
	let lanes = row(b, last, end, inputs, mem);
	let (_, mut values) = tree(b, body, lanes, p, env);
	for (i, v) in env.iter().enumerate() {
		if v.is_some() {
			values[i] = None
		}
	}
	values[p.total as usize] = Some((total, Scalar::F64));
	values[p.count as usize] = Some((count, Scalar::I64));
	let mut written = 0u64;
	let mut units = 0u64;
	for (i, item) in values.into_iter().enumerate() {
		let Some((v, ty)) = item else { continue };
		if i == p.scratch as usize {
			continue;
		}
		let dst = if ty == Scalar::F64 {
			fvar(i as u32)
		} else {
			vars[i]
		};
		let v = if i == p.total as usize || i == p.count as usize {
			v
		} else {
			let prior = b.use_var(dst);
			if ty == Scalar::F64 {
				let old = b.ins().bitcast(types::I64, MemFlagsData::new(), prior);
				let new = b.ins().bitcast(types::I64, MemFlagsData::new(), v);
				let bits = b.ins().select(hit, new, old);
				b.ins().bitcast(types::F64, MemFlagsData::new(), bits)
			} else {
				b.ins().select(hit, v, prior)
			}
		};
		b.def_var(dst, v);
		written |= 1 << i;
		if ty == Scalar::Unit {
			units |= 1 << i
		}
	}
	let (scratch, unit) = match values[p.scratch as usize] {
		Some((v, Scalar::I64)) => (
			b.ins().select(final_hit, v, zero),
			b.ins().icmp_imm_s(IntCC::Equal, final_hit, 0),
		),
		_ => (zero, b.ins().iconst(types::I8, 1)),
	};
	b.def_var(var(p.scratch), scratch);
	b.def_var(var(p.index), end);
	b.def_var(var(p.one), one);
	b.def_var(var(p.flag), one);
	let marked = (1u64 << p.scratch) | (1 << p.index) | (1 << p.one) | (1 << p.flag);
	let old = b.use_var(masks[0]);
	let w = b.ins().bor_imm_s(old, marked as i64);
	let with = b.ins().bor_imm_s(w, written as i64);
	let w = b.ins().select(hit, with, w);
	b.def_var(masks[0], w);
	for (dest, set, selected, is_unit) in [
		(masks[1], 1u64 << p.flag, 0, false),
		(masks[2], 0, units, true),
	] {
		let old = b.use_var(dest);
		let clear = b.ins().band_imm_s(old, !marked as i64);
		let base = b.ins().bor_imm_s(clear, (set & r.tracked) as i64);
		let clear = b.ins().band_imm_s(base, !written as i64);
		let updated = b.ins().bor_imm_s(clear, (selected & r.tracked) as i64);
		let mut value = b.ins().select(hit, updated, base);
		if is_unit && r.tracked & (1 << p.scratch) != 0 {
			let with = b.ins().bor_imm_s(value, 1i64 << p.scratch);
			value = b.ins().select(unit, with, value);
		}
		b.def_var(dest, value);
	}
	let left = b.ins().isub(offered, end);
	b.def_var(fuel, left);
}

// E-graph optimization rematerializes scalar literals. Place the invariant
// F64 constants before the pass, as for the pair writers.
pub(in crate::experimental_native) fn place(f: &mut ir::Function) -> Option<()> {
	let entry = f.layout.entry_block()?;
	let point = f.layout.last_inst(entry)?;
	let hot = f.layout.blocks().find(|&b| {
		f.layout
			.block_insts(b)
			.any(|i| f.dfg.insts[i].opcode() == ir::Opcode::Bnot)
	})?;
	let defs: Vec<_> = f
		.layout
		.block_insts(hot)
		.filter(|&i| f.dfg.insts[i].opcode() == ir::Opcode::F64const)
		.collect();
	for inst in defs {
		f.layout.remove_inst(inst);
		f.layout.insert_inst(inst, point);
	}
	let cfg = cranelift_codegen::flowgraph::ControlFlowGraph::with_function(f);
	let pre = cfg.pred_iter(hot).find(|p| p.block != hot)?.block;
	let entry_params = f.dfg.block_params(entry);
	let carry = [entry_params[2], entry_params[4], entry_params[6]];
	let insts: Vec<_> = f.layout.block_insts(hot).collect();
	for v in carry {
		let param = f.dfg.append_block_param(hot, types::I64);
		for &i in &insts {
			if f.dfg.insts[i].opcode() == ir::Opcode::Brif {
				continue;
			}
			for a in f.dfg.inst_args_mut(i) {
				if *a == v {
					*a = param
				}
			}
		}
		for (b, arg) in [(pre, v), (hot, param)] {
			let i = f.layout.last_inst(b)?;
			let dfg = &mut f.dfg;
			let ir::InstructionData::Brif { blocks, .. } = &mut dfg.insts[i] else {
				return None;
			};
			blocks[0].append_argument(arg, &mut dfg.value_lists);
		}
	}
	Some(())
}
