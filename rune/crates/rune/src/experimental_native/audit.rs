//! The no-trap / no-call / bounded-memory audit, on the IR (before and after the mid-end)
//! and on the lowered machine code (Cranelift's own trap, relocation and call-site tables,
//! plus the lowered VCode listing). Safe Rust only.
//!
//! The machine-code side is what catches backend-inserted instructions: a CLIF `sdiv` with
//! explicit zero and `MIN / -1` branches in front of it still lowers to an x86 `idiv`
//! (which raises #DE on those inputs) and to Cranelift trap sites, so a region with a
//! runtime divisor is refused even though its branches make those paths unreachable.
mod count_prefix;
pub(super) mod independent;
mod listing;

#[cfg(test)]
pub(in crate::experimental_native) use count_prefix::plants as count_prefix_plants;
mod axpy;
#[cfg(test)]
pub(in crate::experimental_native) use axpy::plants as axpy_live_plants;
mod dot_prefix;
mod fill;
mod filtered_prefix;
pub(super) mod selection;
mod sum_prefix;
mod vector_writer;
#[cfg(test)]
pub(in crate::experimental_native) use vector_writer::{listing_fixture, listing_plants};
mod writer_prefix;

pub(in crate::experimental_native) use axpy::live as live_writer;

#[cfg(test)]
pub(in crate::experimental_native) use writer_prefix::{carried_plants, fused_plants};

#[cfg(test)]
pub(in crate::experimental_native) use dot_prefix::plants as dot_plants;
#[cfg(test)]
pub(in crate::experimental_native) use filtered_prefix::plants as filtered_plants;
#[cfg(test)]
pub(in crate::experimental_native) use sum_prefix::plants as sum_plants;

#[cfg(test)]
pub(in crate::experimental_native) use writer_prefix::prefix_plants;

use crate::experimental_core::region::abi::ExitRecord;
use crate::experimental_core::region::{EntryClass, Fill, Region, MAX_REGION_CELLS};
use cranelift_codegen::ir::condcodes::FloatCC;
use cranelift_codegen::ir::{self, types, InstructionData, Opcode};
use cranelift_codegen::CompiledCode;
use std::format;
use std::prelude::rust_2021::*;

/// What the audit found that the P0 contract forbids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Finding {
	/// An IR opcode outside the P0 allowlist (calls, traps, global values, atomics, ...).
	Opcode(String),
	/// A load or store whose address is not a function parameter plus a constant offset
	/// naming exactly one permitted `buf` cell or record field (B1: per-cell and per-field
	/// permissions).
	Memory(String),
	/// An integer division or remainder survived to the IR given to the backend with a
	/// divisor that is not a constant outside {0, -1}.
	Division(String),
	/// The backend recorded trap sites (for example on `idiv`, or explicit `ud2`s).
	Traps(Vec<String>),
	/// The backend recorded relocations.
	Relocations(usize),
	/// The backend recorded call sites.
	Calls(usize),
	/// The lowered listing contains a forbidden mnemonic.
	Mnemonic(String),
}

/// What a passing audit saw (reported in diagnostics). Backend-inserted memory operands are
/// counted, not hidden: `rip_relative` are reads of the function's own read-only constant
/// pool (for example the magic multiplier of a division by a constant), `stack` are the
/// callee-saved register spills and reloads of the function's own frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
	pub(crate) code_bytes: usize,
	pub(crate) vcode_lines: usize,
	pub(crate) rip_relative: usize,
	pub(crate) stack: usize,
}

/// A load and a store permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Perm {
	pub(crate) load: bool,
	pub(crate) store: bool,
}

const NONE: Perm = Perm {
	load: false,
	store: false,
};

/// B1: the per-cell permissions of `buf` (cell `i` is bytes `[8i, 8i + 8)`), derived from
/// the region alone, the same region `lower::build` lowers. A slot cell is loadable iff it
/// is a guarded live-in (the entry block loads only those), storable iff some exit may
/// have written it (the exit blocks store only those); a guarded live-in that is also
/// written has both (the union). `next` is load and store; `end` is load only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AccessMap<'a> {
	selection: Option<(
		super::lower::selection::Proof,
		&'a [crate::experimental_core::region::Node],
	)>,
	pub(super) vector_coefficient: Option<super::lower::VectorCoefficient>,
	writer_prefix_slots: Option<(i32, i32)>,
	fill: Option<Fill>,
	fused_prefix_slots: Option<(i32, i32)>,
	optimized: bool,
	carried_prefix_limit: Option<i32>,
	dot_prefix_limit: Option<i32>,
	sum_prefix_limit: Option<i32>,
	filtered_prefix_limit: Option<i32>,
	count_prefix_bound: Option<i32>,
	read_three: bool,
	write_three: bool,
	bitmap: bool,
	collection: Option<Perm>,
	pair: Option<crate::experimental_core::region::pair::Storage>,
	buf: [Perm; MAX_REGION_CELLS],
	cells: usize,
}

impl<'a> AccessMap<'a> {
	pub(super) fn has_selection(&self) -> bool {
		self.selection.is_some()
	}

	pub(super) fn pair_writer_limit(&self) -> Option<i32> {
		self.writer_prefix_slots
			.or(self.fused_prefix_slots)
			.map(|(_, limit)| limit)
	}

	pub(super) fn optimized(self) -> Self {
		Self {
			optimized: true,
			..self
		}
	}

	/// N5 uses one read-only control cell and the same narrowly audited, physically
	/// clamped private-cell accesses. No engine memory is reachable.
	pub(crate) fn recursion() -> Self {
		let mut buf = [NONE; MAX_REGION_CELLS];
		buf[0] = Perm {
			load: true,
			store: false,
		};
		Self {
			writer_prefix_slots: None,
			vector_coefficient: None,
			fill: None,
			fused_prefix_slots: None,
			optimized: false,
			carried_prefix_limit: None,
			dot_prefix_limit: None,
			sum_prefix_limit: None,
			filtered_prefix_limit: None,
			count_prefix_bound: None,
			selection: None,
			read_three: false,
			write_three: false,
			bitmap: false,
			pair: None,
			collection: Some(Perm {
				load: true,
				store: true,
			}),
			buf,
			cells: 1,
		}
	}

	pub(crate) fn of(region: &'a Region) -> Self {
		let n = region.slots.len().min(MAX_REGION_CELLS);
		let stored = region
			.exits
			.iter()
			.fold(0u64, |m, e| m | e.definite | e.maybe);
		let mut buf = [NONE; MAX_REGION_CELLS];
		for (l, cell) in buf.iter_mut().enumerate().take(n) {
			*cell = Perm {
				load: matches!(region.entry.get(l), Some(EntryClass::Guard(_))),
				store: l < 64 && stored & (1u64 << l) != 0,
			};
		}
		let mut cells = n;
		if region.iter.is_some() && n + 2 <= MAX_REGION_CELLS {
			buf[n] = Perm {
				load: true,
				store: true,
			};
			buf[n + 1] = Perm {
				load: true,
				store: false,
			};
			cells = n + 2;
		}
		while region.native_cells() > cells && cells < MAX_REGION_CELLS {
			buf[cells] = Perm {
				load: !region.writes_pair() && !region.writes_three() && region.fills().is_none(),
				store: true,
			};
			cells += 1;
		}
		let writer_prefix_slots = super::lower::writer_prefix_slots(region);
		Self {
			writer_prefix_slots,
			vector_coefficient: writer_prefix_slots
				.and_then(|_| super::lower::vector_coefficient(region)),
			fill: region.fills(),
			fused_prefix_slots: super::lower::fused_prefix_slots(region),
			optimized: false,
			carried_prefix_limit: super::lower::carried_prefix_limit(region),
			dot_prefix_limit: super::lower::dot_prefix_limit(region),
			sum_prefix_limit: super::lower::sum_prefix_limit(region),
			filtered_prefix_limit: super::lower::filtered_prefix_limit(region),
			count_prefix_bound: super::lower::count_prefix_bound(region),
			buf,
			cells,
			selection: super::lower::selection::analyze(region)
				.map(|p| (p, &region.nodes[10..p.end])),
			read_three: region.reads_three().is_some(),
			write_three: region.writes_three(),
			bitmap: region.collection.is_some_and(|c| {
				c.storage == crate::experimental_core::region::pair::Storage::Packed
					&& c.ty == crate::experimental_core::region::Scalar::Bool
			}),
			pair: region
				.collection
				.filter(|c| c.second.is_some() && c.third().is_none())
				.map(|c| {
					use crate::experimental_core::region::pair::Storage;
					if region.writes_pair() {
						Storage::StagedF64
					} else {
						c.storage
					}
				}),
			collection: region.collection.map(|c| Perm {
				load: true,
				store: c.writes,
			}),
		}
	}

	/// The permission of cell `i` (none past the cells).
	pub(crate) fn cell(&self, i: usize) -> Perm {
		if i < self.cells {
			self.buf[i]
		} else {
			NONE
		}
	}

	/// Tests: `cells` cells with load and store each.
	#[cfg(test)]
	pub(crate) fn uniform_for_test(cells: usize) -> Self {
		let mut buf = [NONE; MAX_REGION_CELLS];
		for cell in buf.iter_mut().take(cells) {
			*cell = Perm {
				load: true,
				store: true,
			};
		}
		Self {
			writer_prefix_slots: None,
			vector_coefficient: None,
			fill: None,
			fused_prefix_slots: None,
			optimized: false,
			carried_prefix_limit: None,
			dot_prefix_limit: None,
			sum_prefix_limit: None,
			filtered_prefix_limit: None,
			count_prefix_bound: None,
			selection: None,
			read_three: false,
			write_three: false,
			buf,
			cells,
			bitmap: false,
			pair: None,
			collection: None,
		}
	}
}

/// The record fields: (offset, bytes, load, store). Native code loads only `fuel` and
/// stores every out field; `reserved` (36..40) is neither, and nothing else exists.
const RECORD: [(i64, i64, bool, bool); 7] = [
	(ExitRecord::FUEL as i64, 8, true, true),
	(ExitRecord::WRITTEN as i64, 8, false, true),
	(ExitRecord::BOOLS as i64, 8, false, true),
	(ExitRecord::STATUS as i64, 4, false, true),
	(ExitRecord::EXIT as i64, 4, false, true),
	(ExitRecord::PC as i64, 4, false, true),
	(ExitRecord::UNITS as i64, 8, false, true),
];

/// IR audit: opcodes from a fixed allowlist; every load/store addresses parameter 0
/// (`buf`) or parameter 1 (the record, [`ExitRecord::SIZE`] = 48 bytes since P2b) at a
/// constant offset. B1: a `buf` access is exactly one whole, aligned, 8-byte `I64` cell
/// with the opcode's permission in `map`; a record access is exactly one whole field (its
/// own width: 8 bytes for fuel and the masks, 4 for status, exit and pc) with the opcode's
/// permission; anything else (partial, unaligned, cross-cell, reserved or padding bytes,
/// past the end) is refused. Any `sdiv`/`srem`/`udiv`/`urem` must have a constant divisor
/// outside {0, -1}.
pub(crate) fn ir(func: &ir::Function, map: &AccessMap) -> Result<(), Finding> {
	let entry = func
		.layout
		.entry_block()
		.ok_or_else(|| Finding::Opcode("no entry block".into()))?;
	let params = func.dfg.block_params(entry);
	let triple = map.read_three || map.write_three;
	let mut fill = if let Some(proof) = map.fill {
		if func.signature != super::lower::fill_signature() {
			return Err(Finding::Memory("fill signature".into()));
		}
		Some(fill::Audit::new(proof))
	} else {
		None
	};
	if triple && func.signature != super::lower::three_signature() {
		return Err(Finding::Memory("three-operand signature".into()));
	}
	if params.len()
		!= if fill.is_some() {
			2 + 2 * crate::experimental_core::region::MAX_FILL_DESTINATIONS
		} else if triple {
			8
		} else if map.pair.is_some() {
			6
		} else if map.collection.is_some() {
			4
		} else {
			2
		} {
		return Err(Finding::Memory("signature".into()));
	}
	let (buf, rec) = (params[0], params[1]);
	let selection = if let Some((proof, body)) = &map.selection {
		Some(
			selection::prove(func, params, *proof, body)
				.ok_or_else(|| Finding::Memory("selected row proof".into()))?,
		)
	} else {
		None
	};
	let pair = if map.writer_prefix_slots.or(map.fused_prefix_slots).is_some() {
		Some(
			vector_writer::prove(func, map)
				.ok_or_else(|| Finding::Memory("writer pair proof".into()))?,
		)
	} else {
		None
	};
	let mut prefix = writer_prefix::Prefix::default();
	let mut shared = writer_prefix::SharedOffset::default();
	let mut dot = dot_prefix::Reads::default();
	// Each vector proof certifies the complete role-ordered pair. This
	// scalar part separately certifies the one-row tail (or carried prefix).
	let shared_limit = map
		.fused_prefix_slots
		.map(|(_, limit)| limit)
		.or(map.carried_prefix_limit);
	let mut counted_byte = false;
	let mut counted_sum = false;
	let mut counted_filtered = false;
	let constant = |v: ir::Value| -> Option<i64> {
		let v = func.dfg.resolve_aliases(v);
		let inst = func.dfg.value_def(v).inst()?;
		match func.dfg.insts[inst] {
			InstructionData::UnaryImm {
				opcode: Opcode::Iconst,
				imm,
			} => Some(imm.bits()),
			_ => None,
		}
	};
	for block in func.layout.blocks() {
		for inst in func.layout.block_insts(block) {
			if pair.as_ref().is_some_and(|p| p.allowed.contains(&inst)) {
				continue;
			}
			if func
				.dfg
				.inst_args(inst)
				.iter()
				.chain(func.dfg.inst_results(inst))
				.any(|&v| func.dfg.value_type(v).is_vector())
			{
				return Err(Finding::Opcode(func.dfg.display_inst(inst).to_string()));
			}
			let data = &func.dfg.insts[inst];
			let opcode = data.opcode();
			match opcode {
				Opcode::Iconst
				| Opcode::Jump
				| Opcode::Brif
				| Opcode::Return
				| Opcode::Nop
				| Opcode::Icmp
				| Opcode::Iadd
				| Opcode::Isub
				| Opcode::Imul
				| Opcode::Ineg
				| Opcode::Iabs
				| Opcode::Smulhi
				| Opcode::Umulhi
				| Opcode::SaddOverflow
				| Opcode::SsubOverflow
				| Opcode::SmulOverflow
				| Opcode::Band
				| Opcode::Bor
				| Opcode::Bxor
				| Opcode::Bnot
				| Opcode::Ishl
				| Opcode::Ushr
				| Opcode::Sshr
				| Opcode::Uextend
				| Opcode::Sextend
				| Opcode::Ireduce
				| Opcode::Select
				| Opcode::SelectSpectreGuard
				| Opcode::Smin
				| Opcode::Smax
				| Opcode::Umin
				| Opcode::Umax => {}
				Opcode::Fcmp if matches!(data, InstructionData::FloatCompare { cond, args, .. } if func.dfg.value_type(args[0]) == types::F64 && func.dfg.value_type(args[1]) == types::F64 && matches!(cond, FloatCC::Equal | FloatCC::NotEqual | FloatCC::LessThan | FloatCC::LessThanOrEqual | FloatCC::GreaterThan | FloatCC::GreaterThanOrEqual)) =>
					{}
				Opcode::Fadd
				| Opcode::Fmul
				| Opcode::Fsub
				| Opcode::Fdiv
				| Opcode::Fneg
				| Opcode::F64const
					if func.dfg.value_type(func.dfg.first_result(inst)) == types::F64 => {}
				Opcode::FcvtFromSint
					if fill.is_some()
						&& func.dfg.value_type(func.dfg.inst_args(inst)[0]) == types::I64
						&& func.dfg.value_type(func.dfg.first_result(inst)) == types::F64 => {}
				Opcode::Bitcast => {
					let src = func.dfg.value_type(func.dfg.inst_args(inst)[0]);
					let dst = func.dfg.value_type(func.dfg.first_result(inst));
					if !matches!(
						(src, dst),
						(types::F64, types::I64) | (types::I64, types::F64)
					) {
						return Err(Finding::Opcode(format!("{}", func.dfg.display_inst(inst))));
					}
				}
				Opcode::Sdiv | Opcode::Srem | Opcode::Udiv | Opcode::Urem => {
					let args = func.dfg.inst_args(inst);
					let divisor = args.get(1).copied().and_then(constant);
					if !matches!(divisor, Some(c) if c != 0 && c != -1) {
						return Err(Finding::Division(format!(
							"{}",
							func.dfg.display_inst(inst)
						)));
					}
				}
				Opcode::Load | Opcode::Store | Opcode::Uload8 => {
					let (base, offset, ty, flags) = match *data {
						InstructionData::Load {
							arg, offset, flags, ..
						} => {
							// Permissions refer to the memory width, before extension.
							let ty = if opcode == Opcode::Uload8 {
								types::I8
							} else {
								func.dfg.value_type(func.dfg.first_result(inst))
							};
							(arg, i64::from(offset), ty, flags)
						}
						InstructionData::Store {
							args,
							offset,
							flags,
							..
						} => (
							args[1],
							i64::from(offset),
							func.dfg.value_type(args[0]),
							flags,
						),
						_ => {
							return Err(Finding::Memory(format!(
								"{}",
								func.dfg.display_inst(inst)
							)));
						}
					};
					// A trapping access would carry trap metadata into the machine code.
					if func.dfg.mem_flags[flags].trap_code().is_some() {
						return Err(Finding::Memory(format!("{}", func.dfg.display_inst(inst))));
					}
					let base = func.dfg.resolve_aliases(base);
					let size = i64::from(ty.bytes());
					let is_store = opcode == Opcode::Store;
					let allowed = if base == buf {
						// Exactly one whole, aligned 8-byte cell, with the opcode's permission.
						offset >= 0
							&& offset % 8 == 0
							&& size == 8
							&& ty == types::I64
							&& usize::try_from(offset / 8).is_ok_and(|i| {
								let p = map.cell(i);
								if is_store {
									p.store
								} else {
									p.load
								}
							})
					} else if base == rec {
						// Exactly one whole field, with the opcode's permission.
						RECORD.iter().any(|&(o, bytes, load, store)| {
							offset == o && size == bytes && if is_store { store } else { load }
						})
					} else if let Some(fill) = fill.as_mut() {
						is_store
							&& offset == 0
							&& ty == types::I64
							&& fill.store(func, params, block, inst, base)
					} else if selection.as_ref().is_some_and(|s| s.contains(&inst)) {
						!is_store && offset == 0 && size == 8
					} else if triple {
						!is_store
							&& offset == 0
							&& ty == types::I64
							&& [(2, 3), (4, 5), (6, 7)]
								.into_iter()
								.skip(usize::from(map.write_three))
								.any(|(b, l)| snapshot_address(func, base, params[b], params[l], 3))
					} else if map.bitmap {
						!is_store
							&& offset == 0
							&& ty == types::I8
							&& bitmap_address(func, block, base, params[2], params[3])
					} else if let Some(permission) = map.collection {
						offset == 0
							&& size == 8
							&& ty == types::I64
							&& (if is_store {
								permission.store
							} else {
								permission.load
							})
							&& (!map.pair.is_some() || !is_store)
							&& (snapshot_address(
								func,
								base,
								params[2],
								params[3],
								map.pair.map_or(3, |s| s.shift()),
							) || (map.pair.is_some()
								&& snapshot_address(
									func,
									base,
									params[4],
									params[5],
									map.pair.map_or(3, |s| s.shift()),
								)))
					} else {
						false
					};
					if fill.is_some() {
						if !allowed {
							return Err(Finding::Memory(format!(
								"{}",
								func.dfg.display_inst(inst)
							)));
						}
						continue;
					}
					let allowed = allowed
						|| ((map.write_three
							|| map.pair
								== Some(
									crate::experimental_core::region::pair::Storage::StagedF64,
								))
							&& is_store
							&& offset == 0
							&& ty == types::I64
							&& scaled_index_guard(
								func,
								base,
								params[2],
								params[3],
								Opcode::Ishl,
								3,
							)
							.is_some_and(|guard| dominated_bound(func, block, guard)));
					let allowed = allowed
						|| (offset == 0
							&& ty == types::I64
							&& map.writer_prefix_slots.is_some_and(|(_, limit)| {
								prefix.access(
									func,
									params,
									block,
									base,
									is_store,
									limit,
									pair.as_ref(),
								)
							}));
					let allowed = allowed
						|| (offset == 0
							&& ty == types::I64
							&& shared_limit.is_some_and(|limit| {
								shared.access(
									func,
									params,
									block,
									base,
									is_store,
									(limit, pair.as_ref()),
								)
							}));
					let allowed = allowed
						|| (!is_store
							&& offset == 0
							&& ty == types::I64
							&& map
								.dot_prefix_limit
								.is_some_and(|limit| dot.access(func, params, block, base, limit)));
					let allowed = allowed
						|| (!counted_sum
							&& !is_store
							&& offset == 0
							&& ty == types::I64
							&& map.sum_prefix_limit.is_some_and(|limit| {
								counted_sum = sum_prefix::access(func, params, block, base, limit);
								counted_sum
							}));
					let allowed = allowed
						|| (!counted_filtered
							&& !is_store
							&& offset == 0
							&& ty == types::I64
							&& map.filtered_prefix_limit.is_some_and(|limit| {
								counted_filtered =
									filtered_prefix::access(func, params, block, inst, base, limit);
								counted_filtered
							}));
					let allowed = allowed
						|| (!counted_byte
							&& offset == 0
							&& opcode == Opcode::Uload8
							&& map.count_prefix_bound.is_some_and(|offset| {
								counted_byte =
									count_prefix::access(func, block, inst, params, offset);
								counted_byte
							}));
					if !allowed {
						return Err(Finding::Memory(format!("{}", func.dfg.display_inst(inst))));
					}
				}
				other => return Err(Finding::Opcode(format!("{other}"))),
			}
		}
	}
	if let Some(fill) = fill {
		fill.verify(func, entry, rec)?;
	}
	if map.fused_prefix_slots.is_some() && !shared.complete(true) {
		return Err(Finding::Memory("incomplete shared fused prefix".into()));
	}
	if map.carried_prefix_limit.is_some() && !shared.complete(false) {
		return Err(Finding::Memory("incomplete shared carried prefix".into()));
	}
	if map.dot_prefix_limit.is_some() && !dot.complete() {
		return Err(Finding::Memory("incomplete shared dot prefix".into()));
	}
	if map.sum_prefix_limit.is_some() && !counted_sum {
		return Err(Finding::Memory("missing audited sum prefix load".into()));
	}
	if map.filtered_prefix_limit.is_some() && !counted_filtered {
		return Err(Finding::Memory(
			"missing audited filtered prefix load".into(),
		));
	}
	if map.count_prefix_bound.is_some() && !counted_byte {
		return Err(Finding::Memory("missing audited count prefix byte".into()));
	}
	if map.writer_prefix_slots.is_some() && !prefix.complete() {
		return Err(Finding::Memory("incomplete shared writer prefix".into()));
	}
	Ok(())
}

/// Equality of the checked and clamped index. The optimizer can duplicate a
/// pure I64 addition across a block boundary. Identical SSA/constant operands
/// imply identical wrapped sums for every bit pattern. This is ONE expression
/// level only: never equate loads, different bases/offsets, multiplication or
/// recursively normalized expressions. No bounds/permissions are inferred here.
fn same_checked_index(f: &ir::Function, a: ir::Value, b: ir::Value) -> bool {
	let resolve = |v| f.dfg.resolve_aliases(v);
	let constant = |v| {
		let inst = f.dfg.value_def(resolve(v)).inst()?;
		match f.dfg.insts[inst] {
			InstructionData::UnaryImm {
				opcode: Opcode::Iconst,
				imm,
				..
			} if f.dfg.value_type(resolve(v)) == types::I64 => Some(imm.bits()),
			_ => None,
		}
	};
	let same =
		|a, b| resolve(a) == resolve(b) || constant(a).is_some_and(|n| constant(b) == Some(n));
	if same(a, b) {
		return true;
	}
	let add = |v| {
		let v = resolve(v);
		if f.dfg.value_type(v) != types::I64 {
			return None;
		}
		let inst = f.dfg.value_def(v).inst()?;
		if f.dfg.insts[inst].opcode() != Opcode::Iadd {
			return None;
		}
		let args = f.dfg.inst_args(inst);
		Some((args[0], args[1]))
	};
	match (add(a), add(b)) {
		(Some((a, b)), Some((c, d))) => (same(a, c) && same(b, d)) || (same(a, d) && same(b, c)),
		_ => false,
	}
}

/// Count only collection element loads in lowered test fixtures. Reads of the
/// scalar frame and exit record use their own ABI pointers.
#[cfg(test)]
pub(super) fn element_load_counts(func: &ir::Function) -> [usize; 2] {
	element_load_counts_at(func, 3)
}
#[cfg(test)]
pub(super) fn element_load_counts_at(func: &ir::Function, shift: u32) -> [usize; 2] {
	let params = func.dfg.block_params(func.layout.entry_block().unwrap());
	assert!(matches!(params.len(), 4 | 6));
	let mut counts = [0; 2];
	for block in func.layout.blocks() {
		for inst in func.layout.block_insts(block) {
			if let InstructionData::Load { arg, .. } = func.dfg.insts[inst] {
				let addr = func.dfg.resolve_aliases(arg);
				if addr == params[0] || addr == params[1] {
					continue;
				}
				let operand = (0..(params.len() - 2) / 2)
					.find(|&i| {
						let base = params[2 + 2 * i];
						// The timed scan uses a dynamic index.
						addr != base && snapshot_address(func, addr, base, params[3 + 2 * i], shift)
					})
					.expect("element address guarded by its operand length");
				counts[operand] += 1;
			}
		}
	}
	counts
}

/// After the memory audit, certify that the exact carried writer never
/// reads the tile. Inspect every block, including fallback and exit blocks.
pub(super) fn write_only_carried(func: &ir::Function, map: &AccessMap) -> bool {
	if map.carried_prefix_limit.is_none() {
		return false;
	}
	let Some(entry) = func.layout.entry_block() else {
		return false;
	};
	let &[frame, record, _, _, source, _] = func.dfg.block_params(entry) else {
		return false;
	};
	func.layout
		.blocks()
		.flat_map(|block| func.layout.block_insts(block))
		.all(|inst| match func.dfg.insts[inst] {
			InstructionData::Load { arg, .. } => {
				let base = func.dfg.resolve_aliases(arg);
				[frame, record, source].contains(&base)
					|| indexed_clamp(func, base, source, Opcode::Ishl, 3).is_some()
			}
			_ => true,
		})
}

/// Match only base + (select_spectre_guard(index < len, index, 0) << shift_bits).
/// The boundary supplies max(1,len) cells, so even the false arm's zero names a
/// live sentinel. This proof is independent of CFG dominance and remains safe
/// under speculative execution. An unrecognized optimized shape refuses codegen.
fn snapshot_address(
	f: &ir::Function,
	address: ir::Value,
	base: ir::Value,
	len: ir::Value,
	shift_bits: u32,
) -> bool {
	// Optimization folds constant-zero addressing to the base. Cell zero is always
	// allocated, including the sentinel for len == 0. This is an ADDRESS permission;
	// the lowering must still take Retry when the logical bounds check fails.
	if f.dfg.resolve_aliases(address) == base {
		return true;
	}
	scaled_index_guard(f, address, base, len, Opcode::Ishl, shift_bits).is_some()
}

/// A bitmap read must be reached on the success edge of the same bit-index
/// check that clamps its address. Only the first operand may be read.
fn bitmap_address(
	f: &ir::Function,
	block: ir::Block,
	address: ir::Value,
	base: ir::Value,
	len: ir::Value,
) -> bool {
	let Some(guard) = scaled_index_guard(f, address, base, len, Opcode::Ushr, 3) else {
		return false;
	};
	let cfg = cranelift_codegen::flowgraph::ControlFlowGraph::with_function(f);
	taken_bound(f, &cfg, block, guard)
}

fn taken_bound(
	f: &ir::Function,
	cfg: &cranelift_codegen::flowgraph::ControlFlowGraph,
	block: ir::Block,
	guard: ir::Value,
) -> bool {
	let mut preds = cfg.pred_iter(block);
	let Some(pred) = preds.next() else {
		return false;
	};
	if preds.next().is_some() {
		return false;
	}
	matches!(f.dfg.insts[pred.inst], InstructionData::Brif {arg, blocks, ..}
		if f.dfg.resolve_aliases(arg) == guard && blocks[0].block(&f.dfg.value_lists) == block && blocks[1].block(&f.dfg.value_lists) != block)
}

/// The successful edge must dominate the store, in addition to the address clamp.
#[cold]
fn dominated_bound(f: &ir::Function, block: ir::Block, guard: ir::Value) -> bool {
	let cfg = cranelift_codegen::flowgraph::ControlFlowGraph::with_function(f);
	let dom = cranelift_codegen::dominator_tree::DominatorTree::with_function(f, &cfg);
	let mut candidate = Some(block);
	while let Some(at) = candidate {
		if taken_bound(f, &cfg, at, guard) {
			return true;
		}
		candidate = dom.idom(at);
	}
	false
}

fn scaled_index_guard(
	f: &ir::Function,
	address: ir::Value,
	base: ir::Value,
	len: ir::Value,
	opcode: Opcode,
	shift_bits: u32,
) -> Option<ir::Value> {
	let proof = indexed_clamp(f, address, base, opcode, shift_bits)?;
	(proof.length == len).then_some(proof.condition)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IndexedClamp {
	condition: ir::Value,
	index: ir::Value,
	length: ir::Value,
}

fn indexed_clamp(
	f: &ir::Function,
	address: ir::Value,
	base: ir::Value,
	opcode: Opcode,
	shift_bits: u32,
) -> Option<IndexedClamp> {
	let resolve = |v| f.dfg.resolve_aliases(v);
	let inst = |v| f.dfg.value_def(resolve(v)).inst();
	let constant = |v| {
		inst(v).and_then(|i| match f.dfg.insts[i] {
			InstructionData::UnaryImm {
				opcode: Opcode::Iconst,
				imm,
				..
			} => Some(imm.bits()),
			_ => None,
		})
	};
	let add = inst(address)?;
	if f.dfg.insts[add].opcode() != Opcode::Iadd {
		return None;
	}
	let args = f.dfg.inst_args(add);
	let scaled = if resolve(args[0]) == base {
		args[1]
	} else if resolve(args[1]) == base {
		args[0]
	} else {
		return None;
	};
	let shift = inst(scaled)?;
	if f.dfg.insts[shift].opcode() != opcode {
		return None;
	}
	let shift_args = f.dfg.inst_args(shift);
	if constant(shift_args[1]) != Some(i64::from(shift_bits)) {
		return None;
	}
	let safe = shift_args[0];
	let select = inst(safe)?;
	if f.dfg.insts[select].opcode() != Opcode::SelectSpectreGuard {
		return None;
	}
	let args = f.dfg.inst_args(select);
	if constant(args[2]) != Some(0) {
		return None;
	}
	let check = inst(args[0])?;
	// The optimizer swaps constant comparisons (1 < len becomes len > 1),
	// and may materialize separate definitions of the same constant at the select.
	let same = |a, b| same_checked_index(f, a, b);
	let (index, length) = match f.dfg.insts[check] {
		InstructionData::IntCompare {
			cond: ir::condcodes::IntCC::UnsignedLessThan,
			args,
			..
		} => (args[0], args[1]),
		InstructionData::IntCompare {
			cond: ir::condcodes::IntCC::UnsignedGreaterThan,
			args,
			..
		} => (args[1], args[0]),
		_ => return None,
	};
	same(index, args[1]).then(|| IndexedClamp {
		condition: resolve(args[0]),
		index: resolve(index),
		length: resolve(length),
	})
}

/// Machine audit from the backend's own tables plus the lowered listing.
pub(crate) fn machine(code: &CompiledCode, vcode: &str) -> Result<Report, Finding> {
	iterator_machine(code, vcode, false)
}
pub(super) fn iterator_machine(
	code: &CompiledCode,
	vcode: &str,
	division: bool,
) -> Result<Report, Finding> {
	let traps = code.buffer.traps();
	if !traps.is_empty() {
		return Err(Finding::Traps(
			traps
				.iter()
				.map(|t| format!("{:#x} {}", t.offset, t.code))
				.collect(),
		));
	}
	if !code.buffer.relocs().is_empty() {
		return Err(Finding::Relocations(code.buffer.relocs().len()));
	}
	let calls = code.buffer.call_sites().count();
	if calls != 0 {
		return Err(Finding::Calls(calls));
	}
	let counts = if division {
		listing::vector_division(vcode)
	} else {
		listing::check(vcode)
	}
	.map_err(|line| Finding::Mnemonic(line.into()))?;
	Ok(Report {
		code_bytes: code.code_buffer().len(),
		vcode_lines: counts.lines,
		rip_relative: counts.rip,
		stack: counts.stack,
	})
}

#[cfg(test)]
pub(in crate::experimental_native) use vector_writer::plants as vector_writer_plants;

pub(super) use vector_writer::machine as vector_writer_machine;
