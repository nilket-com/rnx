//! Scalar prefix for a straight-line, two-charge packed writer.
use super::*;
use crate::experimental_core::region::CollectionAccess;
use cranelift_codegen::ir::Value;

#[derive(Clone, Copy)]
pub(super) enum Coefficient {
	Literal { slot: u32, bits: i64 },
	Entry(u32),
}

pub(super) struct WriterPrefix {
	pub(super) index: u32,
	pub(super) limit: u32,
	pub(super) coefficient: Coefficient,
	pub(super) product: Option<u32>,
	pub(super) written: u64,
	pub(super) ones: u64,
	pub(super) units: u64,
}

// The existing WritePair proof establishes the scalar operations and unit
// stride. Replay their last slot writes to prove the prefix handoff.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Last {
	Entry,
	Index,
	One,
	Unit,
	Coefficient(i64),
	Product,
	Transient,
}

#[cold]
#[inline(never)]
pub(super) fn analyze(region: &Region) -> Option<WriterPrefix> {
	let CollectionAccess::WritePair(proof) = region.collection?.access else {
		return None;
	};
	if !region.writes_pair()
		|| region.tracked != 0
		|| region.header_node != 0
		|| region.cells() > MAX_REGION_SLOTS
	{
		return None;
	}

	let index = region.slots.binary_search(&proof.index).ok()? as u32;
	let limit = region.slots.binary_search(&proof.limit).ok()? as u32;
	let [header, branch, body @ .., back] = region.nodes.as_slice() else {
		return None;
	};
	let NodeOp::Compare {
		float: false,
		out: flag,
		op: Binary::Lt,
		lhs,
		rhs,
	} = header.op
	else {
		return None;
	};
	if (lhs, rhs) != (index, limit)
		|| header.charged.is_none()
		|| header.next != Some(Target::Node(1))
		|| branch.charged.is_some()
		|| branch.next.is_some()
		|| !matches!(branch.op, NodeOp::Branch { condition, yes: Target::Node(2), no: Target::Exit(_) } if condition == flag)
		|| back.charged.is_some()
		|| back.next.is_some()
		|| back.op
			!= (NodeOp::Jump {
				target: Target::Node(0),
			}) {
		return None;
	}

	let mut last = [Last::Entry; MAX_REGION_SLOTS];
	*last.get_mut(flag as usize)? = Last::One;
	let mut reads = [false; 2];
	let mut coefficient = None;
	let mut product = None;
	let mut sum = None;
	let mut stored = false;
	let mut advanced = false;
	for (i, node) in body.iter().enumerate() {
		if node.next != Some(Target::Node(i as u32 + 3))
			|| node.charged.is_some() != matches!(node.op, NodeOp::Set { .. })
		{
			return None;
		}
		let (out, value) = match node.op {
			NodeOp::Get {
				operand,
				out,
				index: at,
				ty: Scalar::F64,
				..
			} if at == index && !stored => {
				let seen = reads.get_mut(operand as usize)?;
				if *seen {
					return None;
				}
				*seen = true;
				(out, Last::Transient)
			}
			NodeOp::Literal {
				out,
				value: bits,
				ty: Scalar::F64,
			} if !stored => (out, Last::Coefficient(bits)),
			NodeOp::Literal {
				out,
				value: 0,
				ty: Scalar::Unit,
			} => (out, Last::Unit),
			NodeOp::Literal {
				out,
				value: 1,
				ty: Scalar::I64,
			} => (out, Last::One),
			NodeOp::Float {
				out,
				op: FloatOp::Mul,
				lhs,
				..
			} if !stored && product.is_none() => {
				coefficient = Some(match *last.get(lhs as usize)? {
					Last::Coefficient(bits) => Coefficient::Literal { slot: lhs, bits },
					Last::Entry
						if region.entry.get(lhs as usize)
							== Some(&EntryClass::Guard(Scalar::F64)) =>
					{
						Coefficient::Entry(lhs)
					}
					_ => return None,
				});
				product = Some(out);
				(out, Last::Product)
			}
			NodeOp::Float {
				out,
				op: FloatOp::Add,
				..
			} if !stored && sum.is_none() => {
				sum = Some(out);
				(out, Last::Transient)
			}
			NodeOp::Set { index: at, new, .. } if !stored && at == index && sum == Some(new) => {
				stored = true;
				continue;
			}
			NodeOp::Arith {
				out,
				op: Binary::Add,
				lhs,
				rhs,
				..
			} if stored
				&& !advanced
				&& out == index
				&& lhs == index
				&& *last.get(rhs as usize)? == Last::One =>
			{
				advanced = true;
				(out, Last::Index)
			}
			_ => return None,
		};
		*last.get_mut(out as usize)? = value;
	}
	if !advanced || !stored || reads != [true; 2] || last.contains(&Last::Transient) {
		return None;
	}

	let coefficient = coefficient?;
	let product = product.filter(|&slot| last[slot as usize] == Last::Product);
	let mut written = 0;
	let mut ones = 0;
	let mut units = 0;
	for (slot, value) in last[..region.cells()].iter().enumerate() {
		let bit = 1_u64 << slot;
		if *value != Last::Entry {
			written |= bit;
		}
		match *value {
			Last::One => ones |= bit,
			Last::Unit => units |= bit,
			Last::Coefficient(bits)
				if !matches!(coefficient,
				Coefficient::Literal { slot: id, bits: value } if id as usize == slot && value == bits) =>
			{
				return None
			}
			_ => {}
		}
	}
	match coefficient {
		Coefficient::Literal { slot, bits } if last[slot as usize] != Last::Coefficient(bits) => {
			return None
		}
		Coefficient::Entry(slot) if last[slot as usize] != Last::Entry => return None,
		_ => {}
	}
	Some(WriterPrefix {
		index,
		limit,
		coefficient,
		product,
		written,
		ones,
		units,
	})
}

pub(super) struct PrefixState {
	pub(super) count: Value,
	pub(super) product: Value,
	pub(super) coefficient: Value,
}

impl WriterPrefix {
	#[allow(clippy::too_many_arguments)]
	pub(super) fn prefix(
		&self,
		b: &mut FunctionBuilder<'_>,
		j: Value,
		limit: Value,
		fuel: Value,
		coefficient: Value,
		(dst, dlen): (Value, Value),
		(src, slen): (Value, Value),
		scalar: Block,
		mem: MemFlagsData,
	) -> PrefixState {
		let zero = b.ins().iconst(types::I64, 0);
		let zero_float = b.ins().f64const(0.0);
		let affordable = b.ins().ushr_imm_s(fuel, 1);
		let available = b.ins().umin(dlen, slen);
		let requested = b.ins().umin(limit, affordable);
		let end = b.ins().umin(available, requested);
		let start = b.ins().icmp_imm_s(IntCC::Equal, j, 0);
		let positive = b.ins().icmp_imm_s(IntCC::SignedGreaterThan, limit, 0);
		let room = b.ins().icmp_imm_s(IntCC::NotEqual, end, 0);
		let eligible = b.ins().band(start, positive);
		let eligible = b.ins().band(eligible, room);
		let head = b.create_block();
		let body = b.create_block();
		let finish = b.create_block();
		let index = b.append_block_param(head, types::I64);
		let previous = b.append_block_param(head, types::F64);
		b.ins().brif(
			eligible,
			head,
			&[zero.into(), zero_float.into()],
			scalar,
			&[],
		);
		b.switch_to_block(head);
		let within = b.ins().icmp(IntCC::UnsignedLessThan, index, end);
		let safe = b.ins().select_spectre_guard(within, index, zero);
		b.ins().brif(within, body, &[], finish, &[]);
		b.switch_to_block(body);
		let bytes = b.ins().ishl_imm_s(safe, 3);
		let daddr = b.ins().iadd(dst, bytes);
		let saddr = b.ins().iadd(src, bytes);
		let y = b.ins().load(types::I64, mem, daddr, 0);
		let x = b.ins().load(types::I64, mem, saddr, 0);
		let plain = MemFlagsData::new();
		let y = b.ins().bitcast(types::F64, plain, y);
		let x = b.ins().bitcast(types::F64, plain, x);
		let product = b.ins().fmul(coefficient, x);
		let sum = b.ins().fadd(y, product);
		let bits = b.ins().bitcast(types::I64, plain, sum);
		b.ins().store(mem, bits, daddr, 0);
		let next = b.ins().iadd_imm_s(index, 1);
		b.ins().jump(head, &[next.into(), product.into()]);
		b.switch_to_block(finish);
		PrefixState {
			count: index,
			product: previous,
			coefficient,
		}
	}
}
