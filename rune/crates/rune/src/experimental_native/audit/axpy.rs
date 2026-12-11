//! Additional proof required to pass a live destination to the AXPY or fused writer entry.
use super::writer_prefix::{def, field, integer, minimum};
use super::*;
use cranelift_codegen::{
	flowgraph::ControlFlowGraph,
	ir::{condcodes::IntCC, Block, Inst, Value, ValueDef},
};

struct Access {
	block: Block,
	inst: Inst,
	clamp: IndexedClamp,
}

#[derive(Default)]
struct Row {
	old: Option<Access>,
	source: Option<Access>,
	store: Option<Access>,
}

pub(in crate::experimental_native) fn live(func: &ir::Function, map: &AccessMap) -> bool {
	prove(func, map).is_some()
}

fn prove(f: &ir::Function, map: &AccessMap) -> Option<()> {
	let (index_offset, limit_offset) = map.writer_prefix_slots.or(map.fused_prefix_slots)?;
	let fused = map.fused_prefix_slots.is_some();
	let entry = f.layout.entry_block()?;
	let params = f.dfg.block_params(entry);
	let &[frame, record, dest, dest_len, first_src, first_len, ref third @ ..] = params else {
		return None;
	};
	let (first, second, leaves) = match third {
		[] if !fused => ((dest, dest_len), (first_src, first_len), 15),
		&[y, y_len] if fused => ((first_src, first_len), (y, y_len), 31),
		_ => return None,
	};
	let wide = super::vector_writer::prove(f, map)?;
	let mut prefix = Row::default();
	let mut scalar = Row::default();
	let mut repeat = None;
	for block in f.layout.blocks() {
		for inst in f.layout.block_insts(block) {
			if wide.allowed.contains(&inst) {
				continue;
			}
			if f.dfg
				.inst_args(inst)
				.iter()
				.chain(f.dfg.inst_results(inst))
				.any(|&v| f.dfg.value_type(v).is_vector())
			{
				return None;
			}
			let (address, offset, store, ty) = match f.dfg.insts[inst] {
				InstructionData::Load { arg, offset, .. } => (
					arg,
					offset,
					false,
					f.dfg.value_type(f.dfg.first_result(inst)),
				),
				InstructionData::Store { args, offset, .. } => {
					(args[1], offset, true, f.dfg.value_type(args[0]))
				}
				_ => continue,
			};
			let address = f.dfg.resolve_aliases(address);
			if [frame, record].contains(&address) {
				continue;
			}
			if i32::from(offset) != 0 || ty != types::I64 {
				return None;
			}
			let (clamp, length, is_first) = if store {
				(
					indexed_clamp(f, address, dest, Opcode::Ishl, 3)?,
					dest_len,
					false,
				)
			} else if let Some(c) = indexed_clamp(f, address, first.0, Opcode::Ishl, 3) {
				(c, first.1, true)
			} else {
				(
					indexed_clamp(f, address, second.0, Opcode::Ishl, 3)?,
					second.1,
					false,
				)
			};
			let scalar_row = clamp.length == length;
			let row = if scalar_row {
				&mut scalar
			} else if minimum(f, clamp.length, params, 3, limit_offset) == Some(leaves) {
				&mut prefix
			} else {
				return None;
			};
			let access = if store {
				&mut row.store
			} else if fused && scalar_row && is_first && row.old.is_some() {
				&mut repeat
			} else if is_first {
				&mut row.old
			} else {
				&mut row.source
			};
			if access.replace(Access { block, inst, clamp }).is_some() {
				return None;
			}
		}
	}
	let Row {
		old: Some(old),
		source: Some(x),
		store: Some(store),
	} = prefix
	else {
		return None;
	};
	let fast = old.block;
	let clamp = old.clamp;
	let ValueDef::Param(head, 0) = f.dfg.value_def(clamp.index) else {
		return None;
	};
	let cfg = ControlFlowGraph::with_function(f);
	if [x.block, store.block] != [fast; 2]
		|| [x.clamp, store.clamp] != [clamp; 2]
		|| !f
			.layout
			.block_insts(fast)
			.skip_while(|&i| i != old.inst)
			.any(|i| i == store.inst)
		|| !taken_bound(f, &cfg, fast, clamp.condition)
		|| wide.index != clamp.index
		|| wide.end != clamp.length
		|| wide.tail_body != fast
	{
		return None;
	}
	let fast_test = f.layout.last_inst(head)?;
	let InstructionData::Brif {
		blocks: [body, finish],
		..
	} = f.dfg.insts[fast_test]
	else {
		return None;
	};
	let finish = finish.block(&f.dfg.value_lists);
	let finish_jump = f.layout.last_inst(finish)?;
	let InstructionData::Jump {
		destination: handoff,
		..
	} = f.dfg.insts[finish_jump]
	else {
		return None;
	};
	let start_branch = f.layout.last_inst(entry)?;
	let InstructionData::Brif { blocks, .. } = f.dfg.insts[start_branch] else {
		return None;
	};
	let pool = &f.dfg.value_lists;
	let header = handoff.block(pool);
	if body.block(pool) != fast
		|| blocks[0].block(pool) != wide.pair_head
		|| wide.tail_head != head
		|| finish != wide.finish
		|| blocks[1].block(pool) != header
		|| !single_pred(&cfg, finish, fast_test)
	{
		return None;
	}
	let Row {
		old: Some(old),
		source: Some(x),
		store: Some(store),
	} = scalar
	else {
		return None;
	};
	let &[fuel, index, ..] = f.dfg.block_params(header) else {
		return None;
	};
	if !valid_handoff(
		f,
		blocks[1],
		handoff,
		clamp.index,
		frame,
		record,
		index_offset,
	) || [old.clamp.index, x.clamp.index, store.clamp.index] != [index; 3]
	{
		return None;
	}
	let back = cfg
		.pred_iter(header)
		.find(|pred| pred.inst != start_branch && pred.inst != finish_jump)?;
	let InstructionData::Jump {
		destination: completed,
		..
	} = f.dfg.insts[back.inst]
	else {
		return None;
	};
	if cfg.pred_iter(header).count() != 3 {
		return None;
	}
	let limit = RowLimit {
		location: (frame, limit_offset),
		header,
		initial: blocks[1],
		handoff,
		back: completed,
	};
	// Every untaken edge along the row terminates without another row access.
	// At odd fuel the scalar store-charge edge exits after the old-value load.
	let lower = f.layout.blocks().count();
	let mut trace = Trace {
		f,
		cfg: &cfg,
		budget: lower,
	};
	trace.to(
		header,
		old.block,
		&[
			(Guard::Equal(fuel, 0), false),
			(Guard::Below(index, limit), true),
			(Guard::Value(old.clamp.condition), true),
		],
	)?;
	trace.to(
		old.block,
		x.block,
		&[(Guard::Value(x.clamp.condition), true)],
	)?;
	let before_charge = if fused {
		let repeated = repeat?;
		if repeated.clamp.index != index {
			return None;
		}
		trace.to(
			x.block,
			repeated.block,
			&[(Guard::Value(repeated.clamp.condition), true)],
		)?;
		repeated.block
	} else {
		x.block
	};
	trace.to(
		before_charge,
		store.block,
		&[
			(Guard::OneChargeLeft(fuel), false),
			(Guard::Value(store.clamp.condition), true),
		],
	)?;
	let [rest, next] = arguments(f, completed)?;
	let add = def(f, next)?;
	let [_, overflow] = f.dfg.inst_results(add) else {
		return None;
	};
	if f.dfg.insts[add].opcode() != Opcode::SaddOverflow
		|| !constant_add(f, add, index, 1)
		|| !(delta(f, rest, fuel, -2)
			|| def(f, rest).is_some_and(|i| {
				let args = f.dfg.inst_args(i);
				args.iter()
					.copied()
					.any(|once| delta(f, once, fuel, -1) && delta(f, rest, once, -1))
			})) {
		return None;
	}
	trace.to(store.block, back.block, &[(Guard::Value(*overflow), false)])?;
	Some(())
}

// The pair/tail count is the scalar header's induction and its two-charge debit.
pub(super) fn valid_handoff(
	f: &ir::Function,
	initial: ir::BlockCall,
	handoff: ir::BlockCall,
	count: Value,
	frame: Value,
	record: Value,
	index_offset: i32,
) -> bool {
	let Some([initial_fuel, initial_index]) = arguments(f, initial) else {
		return false;
	};
	let Some([left, next_row]) = arguments(f, handoff) else {
		return false;
	};
	field(f, initial_fuel, record, ExitRecord::FUEL)
		&& field(f, initial_index, frame, index_offset)
		&& next_row == count
		&& spent_prefix(f, left, initial_fuel, count)
}

fn arguments(f: &ir::Function, call: ir::BlockCall) -> Option<[Value; 2]> {
	let mut args = call.args(&f.dfg.value_lists);
	Some([
		f.dfg.resolve_aliases(args.next()?.as_value()?),
		f.dfg.resolve_aliases(args.next()?.as_value()?),
	])
}

fn spent_prefix(f: &ir::Function, value: Value, fuel: Value, rows: Value) -> bool {
	let Some(sub) = def(f, value) else {
		return false;
	};
	let [a, b] = f.dfg.inst_args(sub) else {
		return false;
	};
	f.dfg.insts[sub].opcode() == Opcode::Isub
		&& f.dfg.resolve_aliases(*a) == fuel
		&& def(f, *b).is_some_and(|shift| {
			f.dfg.insts[shift].opcode() == Opcode::Ishl
				&& matches!(f.dfg.inst_args(shift), [index, bits]
					if f.dfg.resolve_aliases(*index) == rows && integer(f, *bits) == Some(1))
		})
}

fn constant_add(f: &ir::Function, add: Inst, value: Value, amount: i64) -> bool {
	matches!(f.dfg.inst_args(add), [a, b] if
		(f.dfg.resolve_aliases(*a) == value && integer(f, *b) == Some(amount))
		|| (f.dfg.resolve_aliases(*b) == value && integer(f, *a) == Some(amount)))
}

fn delta(f: &ir::Function, result: Value, value: Value, amount: i64) -> bool {
	def(f, result).is_some_and(|i| {
		f.dfg.insts[i].opcode() == Opcode::Iadd
			&& constant_add(f, i, f.dfg.resolve_aliases(value), amount)
	})
}

struct RowLimit {
	location: (Value, i32),
	header: Block,
	initial: ir::BlockCall,
	handoff: ir::BlockCall,
	back: ir::BlockCall,
}

impl RowLimit {
	fn matches(&self, f: &ir::Function, value: Value) -> bool {
		let (frame, offset) = self.location;
		if field(f, value, frame, offset) {
			return true;
		}
		let ValueDef::Param(header, index) = f.dfg.value_def(value) else {
			return false;
		};
		let arg = |call: ir::BlockCall| {
			call.args(&f.dfg.value_lists)
				.nth(index)
				.and_then(|arg| arg.as_value())
				.map(|v| f.dfg.resolve_aliases(v))
		};
		header == self.header
			&& arg(self.back) == Some(value)
			&& arg(self.initial).is_some_and(|initial| {
				field(f, initial, frame, offset)
					&& def(f, initial).and_then(|load| f.layout.inst_block(load))
						== f.layout.entry_block()
					&& arg(self.handoff) == Some(initial)
			})
	}
}

enum Guard {
	Equal(Value, i64),
	OneChargeLeft(Value),
	Below(Value, RowLimit),
	Value(Value),
}

impl Guard {
	fn matches(&self, f: &ir::Function, condition: Value) -> bool {
		let condition = f.dfg.resolve_aliases(condition);
		if let Self::Value(value) = *self {
			return condition == value;
		}
		let Some(mut compare) = def(f, condition) else {
			return false;
		};
		if f.dfg.insts[compare].opcode() == Opcode::Uextend {
			let Some(inner) = def(f, f.dfg.inst_args(compare)[0]) else {
				return false;
			};
			compare = inner;
		}
		let InstructionData::IntCompare {
			cond, args: [a, b], ..
		} = f.dfg.insts[compare]
		else {
			return false;
		};
		let (a, b) = (f.dfg.resolve_aliases(a), f.dfg.resolve_aliases(b));
		match self {
			Self::Equal(value, expected) => {
				cond == IntCC::Equal && a == *value && integer(f, b) == Some(*expected)
			}
			Self::OneChargeLeft(fuel) => {
				cond == IntCC::Equal
					&& ((a == *fuel && integer(f, b) == Some(1))
						|| (delta(f, a, *fuel, -1) && integer(f, b) == Some(0)))
			}
			Self::Below(index, limit) => {
				cond == IntCC::SignedLessThan && a == *index && limit.matches(f, b)
			}
			Self::Value(_) => unreachable!(),
		}
	}
}

fn single_pred(cfg: &ControlFlowGraph, block: Block, edge: Inst) -> bool {
	let mut preds = cfg.pred_iter(block);
	preds.next().is_some_and(|pred| pred.inst == edge) && preds.next().is_none()
}

struct Trace<'a> {
	f: &'a ir::Function,
	cfg: &'a ControlFlowGraph,
	budget: usize,
}

impl Trace<'_> {
	fn to(&mut self, mut from: Block, to: Block, mut guards: &[(Guard, bool)]) -> Option<()> {
		let f = self.f;
		let pool = &f.dfg.value_lists;
		while from != to {
			self.budget = self.budget.checked_sub(1)?;
			let edge = f.layout.last_inst(from)?;
			let next = match f.dfg.insts[edge] {
				InstructionData::Jump { destination, .. } => destination.block(pool),
				InstructionData::Brif { arg, blocks, .. } => {
					let ((guard, take), rest) = guards.split_first()?;
					guards = rest;
					if !guard.matches(f, arg) {
						return None;
					}
					let arm = usize::from(!take);
					let exit = blocks[1 - arm].block(pool);
					if !self.exit(exit) {
						return None;
					}
					blocks[arm].block(pool)
				}
				_ => return None,
			};
			if !single_pred(self.cfg, next, edge) {
				return None;
			}
			from = next;
		}
		guards.is_empty().then_some(())
	}

	fn exit(&self, mut block: Block) -> bool {
		let f = self.f;
		for _ in 0..self.budget {
			// Exits cannot get to any block with an element access, even one of
			// the access instructions already counted in the two row bodies.
			if f.layout
				.block_insts(block)
				.any(|inst| match f.dfg.insts[inst] {
					InstructionData::Load { arg, .. } => !self.frame_or_record(arg),
					InstructionData::Store { args, .. } => !self.frame_or_record(args[1]),
					_ => false,
				}) {
				return false;
			}
			let Some(end) = f.layout.last_inst(block) else {
				return false;
			};
			match f.dfg.insts[end] {
				InstructionData::MultiAry {
					opcode: Opcode::Return,
					..
				} => return true,
				InstructionData::Jump { destination, .. } => {
					block = destination.block(&f.dfg.value_lists);
				}
				_ => return false,
			}
		}
		false
	}

	fn frame_or_record(&self, address: Value) -> bool {
		let params = self
			.f
			.dfg
			.block_params(self.f.layout.entry_block().unwrap());
		params[..2].contains(&self.f.dfg.resolve_aliases(address))
	}
}

#[cfg(test)]
pub(in crate::experimental_native) fn plants(f: &ir::Function, map: &AccessMap) {
	use cranelift_codegen::{
		cursor::{Cursor, FuncCursor},
		ir::{InstBuilder, MemFlagsData},
	};

	assert!(live(f, map));
	let entry = f.layout.entry_block().unwrap();
	let &[_, _, destination, length, _, _] = f.dfg.block_params(entry) else {
		unreachable!();
	};
	let mut stores = Vec::new();
	let mut loads = Vec::new();
	let mut exit = None;
	for block in f.layout.blocks() {
		for inst in f.layout.block_insts(block) {
			match f.dfg.insts[inst] {
				InstructionData::Store { args, .. } => {
					if let Some(clamp) = indexed_clamp(f, args[1], destination, Opcode::Ishl, 3) {
						stores.push((block, inst, args, clamp));
					}
				}
				InstructionData::Load { arg, .. } => {
					if let Some(clamp) = indexed_clamp(f, arg, destination, Opcode::Ishl, 3) {
						loads.push((inst, arg, clamp));
					}
				}
				InstructionData::MultiAry {
					opcode: Opcode::Return,
					..
				} => {
					exit.get_or_insert(inst);
				}
				_ => {}
			}
		}
	}
	assert_eq!(stores.len(), 2);
	assert_eq!(loads.len(), 2);
	let mem = MemFlagsData::trusted();

	for (block, store, [new, address], proof) in stores {
		let &(old, old_address, _) = loads
			.iter()
			.find(|(_, _, p)| p.index == proof.index)
			.unwrap();
		let route = if proof.length == length {
			limit_plants(f, map, proof.index);
			"scalar"
		} else {
			"prefix"
		};
		let reject = |plant: ir::Function, label| {
			assert!(!live(&plant, map), "{route} {label}");
			std::println!("PLANT {route} {label} rejected");
		};

		for (spot, label) in [
			(old, "extra load"),
			(f.layout.next_inst(store).unwrap(), "post-store load"),
		] {
			let mut plant = f.clone();
			FuncCursor::new(&mut plant)
				.at_inst(spot)
				.ins()
				.load(types::I64, mem, old_address, 0);
			reject(plant, label);
		}
		for (change, label) in [(-1, "previous row"), (1, "next row")] {
			let mut plant = f.clone();
			let mut builder = FuncCursor::new(&mut plant).at_inst(old);
			let row = builder.ins().iadd_imm_s(proof.index, change);
			let within = builder
				.ins()
				.icmp(IntCC::UnsignedLessThan, row, proof.length);
			let zero = builder.ins().iconst(types::I64, 0);
			let clamped = builder.ins().select_spectre_guard(within, row, zero);
			let bytes = builder.ins().ishl_imm_s(clamped, 3);
			let shifted = builder.ins().iadd(destination, bytes);
			plant.dfg.inst_args_mut(old)[0] = shifted;
			reject(plant, label);
		}
		let mut repeated = f.clone();
		FuncCursor::new(&mut repeated)
			.at_inst(store)
			.ins()
			.store(mem, new, address, 0);
		reject(repeated, "repeated store");

		let mut early = f.clone();
		if proof.length == length {
			// Move the sole store immediately after the old-value load, before
			// the scalar store charge. The old bits are available at that point.
			let old_value = f.dfg.first_result(old);
			let after_load = f.layout.next_inst(old).unwrap();
			FuncCursor::new(&mut early).at_inst(after_load).ins().store(
				mem,
				old_value,
				old_address,
				0,
			);
			early.layout.remove_inst(store);
		} else {
			// The fast-loop bound admits only fully paid rows. Remove its fuel
			// leaf but leave the address clamp and the other bound leaves intact.
			let end = def(f, proof.length).unwrap();
			let request = def(f, f.dfg.inst_args(end)[1]).unwrap();
			let limit = f.dfg.inst_args(request)[0];
			let [_, affordable] = early.dfg.inst_args_mut(request) else {
				unreachable!();
			};
			*affordable = limit;
			assert_eq!(f.layout.inst_block(store), Some(block));
		}
		reject(early, "store before charge");

		let mut at_exit = f.clone();
		FuncCursor::new(&mut at_exit)
			.at_inst(exit.unwrap())
			.ins()
			.load(types::I64, mem, destination, 0);
		reject(at_exit, "exit access");
	}
}

#[cfg(test)]
fn limit_plants(f: &ir::Function, map: &AccessMap, index: Value) {
	let ValueDef::Param(header, _) = f.dfg.value_def(index) else {
		unreachable!();
	};
	let (compare, limit) = f
		.layout
		.blocks()
		.find_map(|block| {
			f.layout
				.block_insts(block)
				.find_map(|inst| match f.dfg.insts[inst] {
					InstructionData::IntCompare {
						cond: IntCC::SignedLessThan,
						args: [j, limit],
						..
					} if f.dfg.resolve_aliases(j) == index => Some((inst, f.dfg.resolve_aliases(limit))),
					_ => None,
				})
		})
		.unwrap();
	let start = f.layout.last_inst(f.layout.entry_block().unwrap()).unwrap();
	let cfg = ControlFlowGraph::with_function(f);

	let back = cfg
		.pred_iter(header)
		.find(|pred| match f.dfg.insts[pred.inst] {
			InstructionData::Jump { destination, .. } => {
				arguments(f, destination).is_some_and(|[_, next]| {
					def(f, next).is_some_and(|i| f.dfg.insts[i].opcode() == Opcode::SaddOverflow)
				})
			}
			_ => false,
		})
		.unwrap()
		.inst;
	let mut param_form = f.clone();
	let (param, position) = if let ValueDef::Param(block, position) = f.dfg.value_def(limit) {
		assert_eq!(block, header);
		(limit, position)
	} else {
		// The optimizer removed this invariant argument. Restore the equivalent
		// header parameter to test both false-argument cases on optimized IR too.
		// A reread in the scalar block cannot be an incoming argument.
		// Use the original frame load, which dominates the entry and handoff.
		let entry = f.layout.entry_block().unwrap();
		let frame = f.dfg.block_params(entry)[0];
		let offset = map.pair_writer_limit().unwrap();
		let limit = f
			.layout
			.block_insts(entry)
			.flat_map(|inst| f.dfg.inst_results(inst))
			.copied()
			.find(|&value| field(f, value, frame, offset))
			.unwrap();
		let position = f.dfg.block_params(header).len();
		let param = param_form.dfg.append_block_param(header, types::I64);
		for pred in cfg.pred_iter(header) {
			let arg = if pred.inst == back { param } else { limit };
			let dfg = &mut param_form.dfg;
			let call = match &mut dfg.insts[pred.inst] {
				InstructionData::Brif { blocks, .. } => &mut blocks[1],
				InstructionData::Jump { destination, .. } => destination,
				_ => unreachable!(),
			};
			call.append_argument(arg, &mut dfg.value_lists);
		}
		param_form.dfg.inst_args_mut(compare)[1] = param;
		(param, position)
	};
	assert!(live(&param_form, map));
	assert_ne!(param, index);
	let different = f.dfg.block_params(f.layout.entry_block().unwrap())[3];
	for (edge, label) in [
		(back, "changed limit on backedge"),
		(start, "wrong outside limit"),
	] {
		let mut plant = param_form.clone();
		let dfg = &mut plant.dfg;
		let call = match &mut dfg.insts[edge] {
			InstructionData::Brif { blocks, .. } => &mut blocks[1],
			InstructionData::Jump { destination, .. } => destination,
			_ => unreachable!(),
		};
		let mut cursor = 0;
		call.update_args(&mut dfg.value_lists, |arg| {
			let change = cursor == position;
			cursor += 1;
			if change {
				different.into()
			} else {
				arg
			}
		});
		assert!(!live(&plant, map), "{label}");
		std::println!("PLANT {label} rejected");
	}
}
