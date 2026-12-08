//! Scalar prefix on the outer-to-inner edge of an ordered packed dot region.
use super::*;
use crate::experimental_core::region::{pair::Storage, CollectionAccess, Node};

#[derive(Clone, Copy)]
pub(super) enum Reduction {
	Dot,
	Sum,
	Filtered { threshold: u32 },
}

pub(super) struct ReductionPrefix {
	pub(super) reduction: Reduction,
	pub(super) preheader: usize,
	pub(super) limit: u32,
	pub(super) index: u32,
	pub(super) sum: u32,
	pub(super) flag: u32,
	pub(super) one: u32,
	pub(super) cleared: [Option<u32>; 2],
}

pub(super) fn literal(node: &Node, kind: Scalar, bits: i64) -> Option<u32> {
	match node.op {
		NodeOp::Literal { out, value, ty } if ty == kind && value == bits => Some(out),
		_ => None,
	}
}

pub(super) fn comparison(node: &Node) -> Option<(u32, u32, u32)> {
	match node.op {
		NodeOp::Compare {
			out,
			op: Binary::Lt,
			lhs,
			rhs,
			float: false,
		} => Some((out, lhs, rhs)),
		_ => None,
	}
}

pub(super) fn increments(node: &Node, index: u32, one: u32) -> bool {
	matches!(node.op, NodeOp::Arith { out, op: Binary::Add, lhs, rhs, retry: Some(_), divisor: None }
		if (out, lhs, rhs) == (index, index, one))
}

#[cold]
#[inline(never)]
pub(super) fn analyze(region: &Region) -> Option<ReductionPrefix> {
	let c = region.collection?;
	if c.access != CollectionAccess::ReadOnly
		|| c.second.is_none()
		|| c.storage != Storage::Packed
		|| c.ty != Scalar::F64
		|| c.writes
		|| c.iteration
		|| region.iter.is_some()
		|| region.header_node != 0
		|| !region.sites.is_empty()
		|| region.cells() > MAX_REGION_SLOTS
	{
		return None;
	}
	let [outer, pass_test, pass_branch, seed, start, header, branch, get_x, get_y, mul, clear_y, clear_x, add, one, step, back, finish, pass_one, pass_step, clear_index, clear_sum, repeat] =
		region.nodes.as_slice()
	else {
		return None;
	};

	let (pass_flag, pass, pass_bound) = comparison(pass_test)?;
	let (flag, index, limit) = comparison(header)?;
	let NodeOp::Literal {
		out,
		ty: Scalar::I64,
		..
	} = outer.op
	else {
		return None;
	};
	if out != pass_bound
		|| literal(start, Scalar::I64, 0)? != index
		|| !matches!(pass_branch.op, NodeOp::Branch { condition, yes: Target::Node(3), no: Target::Exit(_) } if condition == pass_flag)
		|| !matches!(branch.op, NodeOp::Branch { condition, yes: Target::Node(7), no: Target::Node(16) } if condition == flag)
		|| back.op
			!= (NodeOp::Jump {
				target: Target::Node(5),
			})
		|| repeat.op
			!= (NodeOp::Jump {
				target: Target::Node(0),
			}) {
		return None;
	}

	for (i, node) in region.nodes.iter().enumerate() {
		let next = match i {
			2 | 6 | 15 | 21 => None,
			_ => Some(Target::Node(i as u32 + 1)),
		};
		if node.next != next || node.charged.is_some() != matches!(i, 0 | 5) {
			return None;
		}
	}

	let sum = literal(seed, Scalar::F64, 0)?;
	let NodeOp::Get {
		operand: 0,
		out: x,
		index: at_x,
		ty: Scalar::F64,
		..
	} = get_x.op
	else {
		return None;
	};
	let NodeOp::Get {
		operand: 1,
		out: y,
		index: at_y,
		ty: Scalar::F64,
		..
	} = get_y.op
	else {
		return None;
	};
	let NodeOp::Float {
		out: product,
		op: FloatOp::Mul,
		lhs,
		rhs,
	} = mul.op
	else {
		return None;
	};
	let one = literal(one, Scalar::I64, 1)?;
	if (at_x, at_y) != (index, index)
		|| (lhs, rhs) != (x, y)
		|| add.op
			!= (NodeOp::Float {
				out: sum,
				op: FloatOp::Add,
				lhs: sum,
				rhs: product,
			})
		|| one != product
		|| !increments(step, index, one)
		|| literal(clear_x, Scalar::Unit, 0)? != x
		|| literal(clear_y, Scalar::Unit, 0)? != y
	{
		return None;
	}

	let NodeOp::Float {
		out: total,
		op: FloatOp::Add,
		lhs,
		rhs,
	} = finish.op
	else {
		return None;
	};
	let pass_one = literal(pass_one, Scalar::I64, 1)?;
	if (lhs, rhs) != (total, sum)
		|| !increments(pass_step, pass, pass_one)
		|| literal(clear_index, Scalar::Unit, 0)? != index
		|| literal(clear_sum, Scalar::Unit, 0)? != sum
		|| region.entry.get(limit as usize) != Some(&EntryClass::Guard(Scalar::I64))
		|| region.entry.get(pass as usize) != Some(&EntryClass::Guard(Scalar::I64))
		|| region.entry.get(total as usize) != Some(&EntryClass::Guard(Scalar::F64))
	{
		return None;
	}

	let mut occupied = 0u64;
	for slot in [limit, index, sum, flag, one, x, y, pass, total] {
		if slot as usize >= region.cells() || occupied & (1 << slot) != 0 {
			return None;
		}
		occupied |= 1 << slot;
	}
	// The outer loop may reuse a temporary before the next pass. None of
	// these definitions may overwrite the bound or either outer live value.
	if [pass_bound, pass_flag, pass_one]
		.iter()
		.any(|slot| (*slot as usize) >= region.cells() || [limit, pass, total].contains(slot))
	{
		return None;
	}

	Some(ReductionPrefix {
		reduction: Reduction::Dot,
		preheader: 4,
		limit,
		index,
		sum,
		flag,
		one,
		cleared: [Some(x), Some(y)],
	})
}

pub(super) fn emit(
	b: &mut FunctionBuilder<'_>,
	(limit, fuel, seed): (ir::Value, ir::Value, ir::Value),
	(x, xlen): (ir::Value, ir::Value),
	y: Option<(ir::Value, ir::Value)>,
	reduction: Reduction,
	scalar: Block,
	mem: MemFlagsData,
) -> (ir::Value, ir::Value) {
	let zero = b.ins().iconst(types::I64, 0);
	let physical = match y {
		Some((_, ylen)) => b.ins().umin(xlen, ylen),
		None => xlen,
	};
	let requested = b.ins().umin(limit, fuel);
	let end = b.ins().umin(physical, requested);
	let positive = b.ins().icmp_imm_s(IntCC::SignedGreaterThan, limit, 0);
	let nonempty = b.ins().icmp_imm_s(IntCC::NotEqual, end, 0);
	let eligible = b.ins().band(positive, nonempty);
	let head = b.create_block();
	let body = b.create_block();
	let finish = b.create_block();
	let index = b.append_block_param(head, types::I64);
	let sum = b.append_block_param(head, types::F64);
	b.ins()
		.brif(eligible, head, &[zero.into(), seed.into()], scalar, &[]);
	b.switch_to_block(head);
	let within = b.ins().icmp(IntCC::UnsignedLessThan, index, end);
	let safe = b.ins().select_spectre_guard(within, index, zero);
	b.ins().brif(within, body, &[], finish, &[]);
	b.switch_to_block(body);
	let offset = b.ins().ishl_imm_s(safe, 3);
	let x = b.ins().iadd(x, offset);
	let y = y.map(|(base, _)| b.ins().iadd(base, offset));
	let x = b.ins().load(types::I64, mem, x, 0);
	let y = y.map(|address| b.ins().load(types::I64, mem, address, 0));
	let plain = MemFlagsData::new();
	let x = b.ins().bitcast(types::F64, plain, x);
	let value = match y {
		Some(y) => {
			let y = b.ins().bitcast(types::F64, plain, y);
			b.ins().fmul(x, y)
		}
		None => x,
	};
	let total = match reduction {
		Reduction::Filtered { .. } => super::filtered_prefix::add_masked(b, sum, value),
		_ => b.ins().fadd(sum, value),
	};
	let next = b.ins().iadd_imm_s(index, 1);
	b.ins().jump(head, &[next.into(), total.into()]);
	b.switch_to_block(finish);
	(index, sum)
}
