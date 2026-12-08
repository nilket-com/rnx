//! Proof of the ordered one-source filtered reduction on the outer-to-inner edge.
use super::dot_prefix::{comparison, increments, literal, Reduction, ReductionPrefix};
use super::*;
use crate::experimental_core::region::{pair::Storage, CollectionAccess};

#[cold]
#[inline(never)]
pub(super) fn analyze(region: &Region) -> Option<ReductionPrefix> {
	let c = region.collection?;
	if c.access != CollectionAccess::ReadOnly
		|| c.second != Some(c.slot)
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
	let [outer, pass_test, pass_branch, seed, start, header, branch, get, threshold, keep, select, add, join, one, step, clear, back, finish, pass_one, pass_step, clear_index, clear_sum, repeat] =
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
		|| !matches!(branch.op, NodeOp::Branch { condition, yes: Target::Node(7), no: Target::Node(17) } if condition == flag)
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
			2 | 6 | 10 | 12 | 16 | 22 => None,
			_ => Some(Target::Node(i as u32 + 1)),
		};
		if node.next != next || node.charged.is_some() != matches!(i, 0 | 5) {
			return None;
		}
	}

	let sum = literal(seed, Scalar::F64, 0)?;
	let NodeOp::Get {
		operand: 0,
		out: lane,
		index: at,
		ty: Scalar::F64,
		..
	} = get.op
	else {
		return None;
	};
	let one = literal(one, Scalar::I64, 1)?;
	let threshold = literal(threshold, Scalar::F64, 0)?;
	if at != index
		|| keep.op
			!= (NodeOp::Compare {
				float: true,
				out: one,
				op: Binary::Gt,
				lhs: lane,
				rhs: threshold,
			})
		|| select.op
			!= (NodeOp::Branch {
				condition: one,
				yes: Target::Node(11),
				no: Target::Node(13),
			})
		|| join.op
			!= (NodeOp::Jump {
				target: Target::Node(13),
			})
		|| add.op
			!= (NodeOp::Float {
				out: sum,
				op: FloatOp::Add,
				lhs: sum,
				rhs: lane,
			})
		|| literal(clear, Scalar::Unit, 0)? != lane
		|| !increments(step, index, one)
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
	for slot in [limit, index, sum, flag, one, lane, threshold, pass, total] {
		if slot as usize >= region.cells() || occupied & (1 << slot) != 0 {
			return None;
		}
		occupied |= 1 << slot;
	}
	if [pass_bound, pass_flag, pass_one]
		.iter()
		.any(|slot| (*slot as usize) >= region.cells() || [limit, pass, total].contains(slot))
	{
		return None;
	}

	Some(ReductionPrefix {
		reduction: Reduction::Filtered { threshold },
		preheader: 4,
		limit,
		index,
		sum,
		flag,
		one,
		cleared: [Some(lane), None],
	})
}

/// The proved +0.0 seed and ordered positive lanes keep the sum
/// nonnegative and non-NaN, making an add of +0.0 exact on skipped rows.
pub(super) fn add_masked(
	b: &mut FunctionBuilder<'_>,
	sum: ir::Value,
	lane: ir::Value,
) -> ir::Value {
	let zero = b.ins().f64const(0.0);
	let keep = b.ins().fcmp(FloatCC::GreaterThan, lane, zero);
	let plain = MemFlagsData::new();
	let bits = b.ins().bitcast(types::I64, plain, lane);
	let zero = b.ins().iconst(types::I64, 0);
	let selected = b.ins().select(keep, bits, zero);
	let selected = b.ins().bitcast(types::F64, plain, selected);
	b.ins().fadd(sum, selected)
}
