//! Byte prefix of the two-header packed Boolean conditional count.
use super::*;
use crate::experimental_core::region::{pair::Storage, CollectionAccess};

pub(super) const HEADER: usize = 4;
pub(super) const BOUND: u32 = 0;
pub(super) const TOTAL: u32 = 1;
pub(super) const INDEX: u32 = 4;
pub(super) const CONDITION: u32 = 5;
pub(super) const TEMP: u32 = 6;
pub(super) const TRUE_ONE: u32 = 7;

#[cold]
#[inline(never)]
pub(super) fn admits(region: &Region) -> bool {
	let Some(c) = region.collection else {
		return false;
	};
	if c.ty != Scalar::Bool
		|| c.storage != Storage::Packed
		|| c.second != Some(c.slot)
		|| c.access != CollectionAccess::ReadOnly
		|| c.iteration
		|| c.writes
		|| region.iter.is_some()
		|| region.header_node != 0
		|| region.entry.as_slice()
			!= [
				EntryClass::Guard(Scalar::I64),
				EntryClass::Guard(Scalar::I64),
				EntryClass::Guard(Scalar::I64),
				EntryClass::Scalar,
				EntryClass::Scalar,
				EntryClass::Scalar,
				EntryClass::Scalar,
				EntryClass::Scalar,
			] {
		return false;
	}

	// In this graph the scalar bound is invariant, and the only two
	// charged nodes are the outer and inner headers. The true branch's
	// count and literal slot are the only conditional writes.
	use NodeOp::*;
	use Target::{Exit, Node};
	let Some(first) = region.nodes.first() else {
		return false;
	};
	let Literal {
		out: INDEX,
		value: passes,
		ty: Scalar::I64,
	} = first.op
	else {
		return false;
	};
	let expected = [
		(
			Literal {
				out: INDEX,
				value: passes,
				ty: Scalar::I64,
			},
			Some(0),
			Some(Node(1)),
		),
		(
			Compare {
				float: false,
				out: 3,
				op: Binary::Lt,
				lhs: 2,
				rhs: INDEX,
			},
			None,
			Some(Node(2)),
		),
		(
			Branch {
				condition: 3,
				yes: Node(3),
				no: Exit(1),
			},
			None,
			None,
		),
		(
			Literal {
				out: INDEX,
				value: 0,
				ty: Scalar::I64,
			},
			None,
			Some(Node(4)),
		),
		(
			Compare {
				float: false,
				out: CONDITION,
				op: Binary::Lt,
				lhs: INDEX,
				rhs: BOUND,
			},
			Some(2),
			Some(Node(5)),
		),
		(
			Branch {
				condition: CONDITION,
				yes: Node(6),
				no: Node(15),
			},
			None,
			None,
		),
		(
			Get {
				operand: 0,
				out: TEMP,
				index: INDEX,
				ty: Scalar::Bool,
				retry: 3,
			},
			None,
			Some(Node(7)),
		),
		(
			Branch {
				condition: TEMP,
				yes: Node(8),
				no: Node(11),
			},
			None,
			None,
		),
		(
			Literal {
				out: TRUE_ONE,
				value: 1,
				ty: Scalar::I64,
			},
			None,
			Some(Node(9)),
		),
		(
			Arith {
				out: TOTAL,
				op: Binary::Add,
				lhs: TOTAL,
				rhs: TRUE_ONE,
				retry: Some(4),
				divisor: None,
			},
			None,
			Some(Node(10)),
		),
		(Jump { target: Node(11) }, None, None),
		(
			Literal {
				out: TEMP,
				value: 0,
				ty: Scalar::Unit,
			},
			None,
			Some(Node(12)),
		),
		(
			Literal {
				out: TEMP,
				value: 1,
				ty: Scalar::I64,
			},
			None,
			Some(Node(13)),
		),
		(
			Arith {
				out: INDEX,
				op: Binary::Add,
				lhs: INDEX,
				rhs: TEMP,
				retry: Some(5),
				divisor: None,
			},
			None,
			Some(Node(14)),
		),
		(Jump { target: Node(4) }, None, None),
		(
			Literal {
				out: CONDITION,
				value: 1,
				ty: Scalar::I64,
			},
			None,
			Some(Node(16)),
		),
		(
			Arith {
				out: 2,
				op: Binary::Add,
				lhs: 2,
				rhs: CONDITION,
				retry: Some(6),
				divisor: None,
			},
			None,
			Some(Node(17)),
		),
		(
			Literal {
				out: INDEX,
				value: 0,
				ty: Scalar::Unit,
			},
			None,
			Some(Node(18)),
		),
		(Jump { target: Node(0) }, None, None),
	];
	passes > 0
		&& region.nodes.len() == expected.len()
		&& region
			.nodes
			.iter()
			.zip(expected)
			.all(|(node, template)| (node.op, node.charged, node.next) == template)
}

pub(super) struct Scan {
	pub(super) rows: ir::Value,
	pub(super) ones: ir::Value,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn scan(
	b: &mut FunctionBuilder<'_>,
	(index, bound, total, fuel): (ir::Value, ir::Value, ir::Value, ir::Value),
	(base, bit_len): (ir::Value, ir::Value),
	scalar: Block,
	mem: MemFlagsData,
) -> Scan {
	let setup = b.create_block();
	let head = b.create_block();
	let body = b.create_block();
	let done = b.create_block();
	let byte = b.append_block_param(head, types::I64);
	let ones = b.append_block_param(head, types::I64);

	let at_zero = b.ins().icmp_imm_s(IntCC::Equal, index, 0);
	let positive = b.ins().icmp_imm_s(IntCC::SignedGreaterThan, bound, 0);
	let eligible = b.ins().band(at_zero, positive);
	b.ins().brif(eligible, setup, &[], scalar, &[]);
	b.switch_to_block(setup);
	let limit = b.ins().umin(bound, bit_len);
	let limit = b.ins().umin(limit, fuel);
	let bytes = b.ins().ushr_imm_s(limit, 3);
	let rows = b.ins().ishl_imm_s(bytes, 3);
	let max = b.ins().iconst(types::I64, i64::MAX);
	let ceiling = b.ins().isub(max, rows);
	let fits = b.ins().icmp(IntCC::SignedLessThanOrEqual, total, ceiling);
	let nonempty = b.ins().icmp_imm_s(IntCC::NotEqual, bytes, 0);
	let enabled = b.ins().band(fits, nonempty);
	let zero = b.ins().iconst(types::I64, 0);
	b.ins()
		.brif(enabled, head, &[zero.into(), zero.into()], scalar, &[]);

	b.switch_to_block(head);
	let within = b.ins().icmp(IntCC::UnsignedLessThan, byte, bytes);
	let clamped = b.ins().select_spectre_guard(within, byte, zero);
	b.ins().brif(within, body, &[], done, &[]);

	b.switch_to_block(body);
	let address = b.ins().iadd(base, clamped);
	let v = b.ins().uload8(types::I64, mem, address, 0);
	let low = b.ins().ushr_imm_s(v, 1);
	let low = b.ins().band_imm_s(low, 0x55);
	let pair = b.ins().isub(v, low);
	let low_pairs = b.ins().band_imm_s(pair, 0x33);
	let high_pairs = b.ins().ushr_imm_s(pair, 2);
	let high_pairs = b.ins().band_imm_s(high_pairs, 0x33);
	let nibble = b.ins().iadd(low_pairs, high_pairs);
	let high = b.ins().ushr_imm_s(nibble, 4);
	let both = b.ins().iadd(nibble, high);
	let count = b.ins().band_imm_s(both, 0x0f);
	let next = b.ins().iadd_imm_s(byte, 1);
	let total_ones = b.ins().iadd(ones, count);
	b.ins().jump(head, &[next.into(), total_ones.into()]);
	b.switch_to_block(done);
	Scan { rows, ones }
}
