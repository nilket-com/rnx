//! Inductive check of a write-only scalar loop. Compare the typed trace to
//! both versions of CLIF in the same expression arena. No match is based on
//! instruction numbers, constant-pool addresses or the emitter's labels.
use super::*;
use crate::experimental_core::{
	arithmetic::Binary,
	region::{CollectionAccess, FloatOp, NodeOp, Scalar, Status, Target},
};
use ir::{condcodes::IntCC, Block, BlockCall, Function, Inst, Value};
use std::collections::{HashMap, HashSet};

type Id = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Term {
	Bits(i64),
	Input(usize),
	Previous(usize),
	Index,
	Fuel,
	Progress,
	Written,
	BoolMask,
	UnitMask,
	Element(u8),
	Neg(Id),
	Float(Opcode, Id, Id),
	Add(Id, i64),
	Mask(Id, u64, u64),
	Less,
	Bound(u8),
	Empty(i64),
	Overflow,
	Clamp(u8),
	Scaled(u8),
	Address(u8),
	Base(u8),
	Length(u8),
	Frame,
	Record,
}

#[derive(Default)]
struct Graph {
	nodes: Vec<Term>,
	ids: HashMap<Term, Id>,
}

impl Graph {
	fn id(&mut self, t: Term) -> Id {
		*self.ids.entry(t).or_insert_with(|| {
			self.nodes.push(t);
			self.nodes.len() - 1
		})
	}

	fn add(&mut self, x: Id, d: i64) -> Id {
		if let Term::Add(root, n) = self.nodes[x] {
			return self.add(root, n.wrapping_add(d));
		}
		if d == 0 {
			x
		} else {
			self.id(Term::Add(x, d))
		}
	}

	// Canonicalize just integer tag updates. Never reorder a float expression.
	fn mask(&mut self, x: Id, keep: u64, set: u64) -> Id {
		let (root, keep, set) = match self.nodes[x] {
			Term::Bits(b) => return self.id(Term::Bits(((b as u64 & keep) | set) as i64)),
			Term::Mask(root, a, b) => (root, a & keep, (b & keep) | set),
			_ => (x, keep, set),
		};
		self.id(Term::Mask(root, keep & !set, set))
	}
}

#[derive(Clone)]
struct State {
	slots: Vec<Id>,
	written: Id,
	bools: Id,
	units: Option<Id>,
	progress: Id,
	fuel: Id,
}

struct Guard {
	condition: Term,
	pass: bool,
	exit: u32,
	state: State,
}

pub(in crate::experimental_native) struct Proof {
	graph: Graph,
	arity: u8,
	guards: Vec<Guard>,
	last: State,
	index: usize,
	limit: usize,
	stored: Id,
}

pub(in crate::experimental_native) fn selected(r: &Region, map: &AccessMap) -> bool {
	if map.pair_writer_limit().is_some() || map.carried_prefix_limit.is_some() {
		return false;
	}
	matches!(
		r.collection.map(|c| c.access),
		Some(CollectionAccess::WritePair(p) | CollectionAccess::WriteThree { proof: p, .. })
			if p.independent_store().is_some()
	)
}

impl Proof {
	#[cold]
	#[inline(never)]
	pub(in crate::experimental_native) fn derive(r: &Region) -> Option<Self> {
		let c = r.collection?;
		let (p, arity) = match c.access {
			CollectionAccess::WritePair(p) => (p, 1u8),
			CollectionAccess::WriteThree { proof, .. } => (proof, 2),
			_ => return None,
		};
		let set = p.independent_store()?;
		let index = r.slots.binary_search(&p.index).ok()?;
		let limit = r.slots.binary_search(&p.limit).ok()?;
		let n = r.cells();
		if n > 64
			|| n != r.entry.len()
			|| n != r.slots.len()
			|| r.header_node != 0
			|| r.iter.is_some()
			|| !c.writes
			|| c.ty != Scalar::F64
			|| c.slot == c.second?
			|| c.third()
				.is_some_and(|s| s == c.slot || Some(s) == c.second)
			|| [index, limit]
				.iter()
				.any(|&i| r.entry[i] != EntryClass::Guard(Scalar::I64))
		{
			return None;
		}
		let [head, branch, body @ .., back] = r.nodes.as_slice() else {
			return None;
		};
		let NodeOp::Compare {
			float: false,
			out: flag,
			op: Binary::Lt,
			lhs,
			rhs,
		} = head.op
		else {
			return None;
		};
		let NodeOp::Branch {
			condition,
			yes: Target::Node(2),
			no: Target::Exit(done),
		} = branch.op
		else {
			return None;
		};
		if flag as usize >= n
			|| branch.pc != head.pc + 1
			|| back.pc != head.pc + r.nodes.len() as u32 - 1
			|| (lhs as usize, rhs as usize) != (index, limit)
			|| head.pc != r.header
			|| head.next != Some(Target::Node(1))
			|| condition != flag
			|| branch.charged.is_some()
			|| branch.next.is_some()
			|| back.next.is_some()
			|| back.charged.is_some()
			|| back.op
				!= (NodeOp::Jump {
					target: Target::Node(0),
				}) {
			return None;
		}
		let exit = |id: u32, status, pc, restore| {
			let e = r.exits.get(id as usize)?;
			check(
				e.status == status
					&& e.pc == pc
					&& e.restore == restore
					&& e.replay.is_none()
					&& !e.iter_done
					&& e.length.is_none(),
			)
		};
		exit(head.charged?, Status::Fuel, head.pc, false)?;
		exit(done, Status::Continue, back.pc + 1, false)?;
		let mut graph = Graph::default();
		let zero = graph.id(Term::Bits(0));
		let one = graph.id(Term::Bits(1));
		let fuel = graph.id(Term::Fuel);
		let mut inputs = 0u64;
		let mut slots = Vec::new();
		for (i, &e) in r.entry.iter().enumerate() {
			let t = match e {
				EntryClass::Guard(Scalar::F64) => {
					inputs |= 1 << i;
					Term::Input(i)
				}
				EntryClass::Guard(Scalar::I64) if i == limit => Term::Input(i),
				EntryClass::Guard(Scalar::I64) if i == index => Term::Index,
				EntryClass::Scalar => Term::Previous(i),
				_ => return None,
			};
			slots.push(graph.id(t));
		}
		let has_units = body.iter().any(|node| {
			matches!(node.op, NodeOp::Literal { out, ty: Scalar::Unit, .. }
				if out < 64 && r.tracked & (1 << out) != 0)
		});
		let mut s = State {
			slots,
			written: graph.id(Term::Written),
			bools: if r.tracked & (1 << flag) != 0 {
				graph.id(Term::BoolMask)
			} else {
				zero
			},
			units: has_units.then(|| graph.id(Term::UnitMask)),
			progress: graph.id(Term::Progress),
			fuel: zero,
		};
		let mut guards = vec![Guard {
			condition: Term::Empty(0),
			pass: false,
			exit: head.charged?,
			state: s.clone(),
		}];
		let mut writes = 0u64;
		let mut define =
			|g: &mut Graph, s: &mut State, out: u32, v: Id, ty: Scalar| -> Option<()> {
				let bit = 1u64.checked_shl(out)?;
				if inputs & bit != 0
					|| out == rhs
					|| (out == flag && ty != Scalar::Bool)
					|| (out == lhs && ty != Scalar::I64)
				{
					return None;
				}
				*s.slots.get_mut(out as usize)? = v;
				writes |= bit;
				s.written = g.mask(s.written, u64::MAX, bit);
				if r.tracked & bit != 0 {
					s.bools = g.mask(s.bools, !bit, if ty == Scalar::Bool { bit } else { 0 });
					if let Some(u) = s.units {
						s.units = Some(g.mask(u, !bit, if ty == Scalar::Unit { bit } else { 0 }));
					}
				}
				Some(())
			};
		define(&mut graph, &mut s, flag, zero, Scalar::Bool)?;
		s.fuel = graph.add(fuel, -1);
		guards.push(Guard {
			condition: Term::Less,
			pass: true,
			exit: done,
			state: s.clone(),
		});
		s.slots[flag as usize] = one;
		let mut stored = None;
		let mut advanced = false;
		let mut seen = 0u8;
		let mut read_inputs = 0u64;
		let mut floats = inputs;
		for (i, node) in body.iter().enumerate() {
			if node.pc != head.pc + i as u32 + 2
				|| node.next != Some(Target::Node(i as u32 + 3))
				|| node.charged.is_some() != (node.pc == set)
			{
				return None;
			}
			let mut read = |slot: u32| -> Option<Id> {
				let bit = 1u64.checked_shl(slot)?;
				if floats & bit == 0 {
					return None;
				}
				read_inputs |= inputs & bit;
				s.slots.get(slot as usize).copied()
			};
			let (out, v, ty) = match node.op {
				NodeOp::Get {
					index: at,
					operand,
					out,
					ty: Scalar::F64,
					retry,
				} if at == lhs && operand > 0 && operand <= arity && node.pc < set => {
					exit(retry, Status::Retry, node.pc, false)?;
					if operand == 2 && seen == 0 {
						return None;
					}
					seen |= 1 << (operand - 1);
					guards.push(Guard {
						condition: Term::Bound(operand),
						pass: true,
						exit: retry,
						state: s.clone(),
					});
					(out, graph.id(Term::Element(operand)), Scalar::F64)
				}
				NodeOp::Literal {
					out,
					value,
					ty: Scalar::F64,
				} if node.pc < set => (out, graph.id(Term::Bits(value)), Scalar::F64),
				NodeOp::Literal {
					out,
					value: 0,
					ty: Scalar::Unit,
				} => (out, zero, Scalar::Unit),
				NodeOp::Literal {
					out,
					value: 1,
					ty: Scalar::I64,
				} if node.pc > set && out != lhs => (out, one, Scalar::I64),
				NodeOp::Copy {
					out,
					src,
					ty: Scalar::F64,
				} if node.pc < set => (out, read(src)?, Scalar::F64),
				NodeOp::Neg {
					out,
					src,
					retry: None,
				} if node.pc < set => (out, graph.id(Term::Neg(read(src)?)), Scalar::F64),
				NodeOp::Float {
					out,
					op,
					lhs: a,
					rhs: b,
				} if node.pc < set => {
					let op = match op {
						FloatOp::Add => Opcode::Fadd,
						FloatOp::Sub => Opcode::Fsub,
						FloatOp::Mul => Opcode::Fmul,
						FloatOp::Div => Opcode::Fdiv,
					};
					(
						out,
						graph.id(Term::Float(op, read(a)?, read(b)?)),
						Scalar::F64,
					)
				}
				NodeOp::Set {
					index: at,
					new,
					retry,
				} if at == lhs && node.pc == set && stored.is_none() => {
					exit(node.charged?, Status::Fuel, node.pc, false)?;
					exit(retry, Status::Retry, node.pc, true)?;
					let v = read(new)?;
					if inputs & (1 << new) != 0 {
						return None;
					}
					stored = Some(v);
					let mut exhausted = s.clone();
					exhausted.fuel = zero;
					guards.push(Guard {
						condition: Term::Empty(1),
						pass: false,
						exit: node.charged?,
						state: exhausted,
					});
					guards.push(Guard {
						condition: Term::Bound(0),
						pass: true,
						exit: retry,
						state: s.clone(),
					});
					s.fuel = graph.add(fuel, -2);
					s.progress = graph.add(s.progress, 1);
					continue;
				}
				NodeOp::Arith {
					out,
					op: Binary::Add,
					lhs: a,
					rhs: b,
					retry: Some(e),
					..
				} if node.pc > set
					&& out == lhs
					&& a == lhs
					&& b != flag
					&& !advanced
					&& s.slots.get(b as usize) == Some(&one)
					&& floats & (1 << b) == 0 =>
				{
					exit(e, Status::Retry, node.pc, false)?;
					guards.push(Guard {
						condition: Term::Overflow,
						pass: false,
						exit: e,
						state: s.clone(),
					});
					advanced = true;
					(out, graph.add(s.slots[index], 1), Scalar::I64)
				}
				_ => return None,
			};
			define(&mut graph, &mut s, out, v, ty)?;
			floats &= !(1 << out);
			if ty == Scalar::F64 {
				floats |= 1 << out;
			}
		}
		if !advanced
			|| seen != (1 << arity) - 1
			|| read_inputs != inputs
			|| guards.len() != r.exits.len()
			|| guards.iter().enumerate().any(|(i, g)| g.exit as usize != i)
			|| r.exits.first()?.maybe != writes
		{
			return None;
		}
		Some(Self {
			graph,
			arity,
			guards,
			last: s,
			index,
			limit,
			stored: stored?,
		})
	}
}

// Walk one complete iteration and every side exit. Only the header can
// have two predecessors. Thus each accepted guard dominates all later
// accesses on the row path, even across empty edge blocks.
struct Walk<'a> {
	f: &'a Function,
	r: &'a Region,
	p: &'a mut Proof,
	values: HashMap<Value, Id>,
	visited: HashSet<Block>,
	header: Block,
	back: Vec<Id>,
	bounds: u8,
	store: bool,
}

fn check(ok: bool) -> Option<()> {
	ok.then_some(())
}

impl Proof {
	#[cold]
	#[inline(never)]
	pub(in crate::experimental_native) fn accepts(&mut self, f: &Function, r: &Region) -> bool {
		#[cfg(test)]
		if plants::withhold() {
			return false;
		}
		let Some(entry) = f.layout.entry_block() else {
			return false;
		};
		let mut w = Walk {
			f,
			r,
			p: self,
			values: HashMap::new(),
			visited: HashSet::new(),
			header: entry,
			back: Vec::new(),
			bounds: 0,
			store: false,
		};
		w.run(entry).is_some()
	}
}

impl Walk<'_> {
	fn get(&self, v: Value) -> Option<Id> {
		self.values.get(&self.f.dfg.resolve_aliases(v)).copied()
	}
	fn put(&mut self, v: Value, id: Id) -> Option<()> {
		check(self.values.insert(v, id).is_none())
	}
	fn args(&self, call: BlockCall) -> Option<Vec<Id>> {
		call.args(&self.f.dfg.value_lists)
			.map(|v| self.get(v.as_value()?))
			.collect()
	}
	fn target(&self, call: BlockCall) -> Block {
		call.block(&self.f.dfg.value_lists)
	}
	fn enter(&mut self, call: BlockCall) -> Option<Block> {
		let block = self.target(call);
		let args = self.args(call)?;
		let params = self.f.dfg.block_params(block);
		check(params.len() == args.len())?;
		for (&v, id) in params.iter().zip(args) {
			self.put(v, id)?;
		}
		Some(block)
	}

	fn run(&mut self, entry: Block) -> Option<()> {
		let sig = if self.p.arity == 1 {
			super::super::lower::packed_signature()
		} else {
			super::super::lower::three_signature()
		};
		check(self.f.signature == sig)?;
		let params = self.f.dfg.block_params(entry);
		check(params.len() == 4 + 2 * self.p.arity as usize)?;
		for (i, &v) in params.iter().enumerate() {
			let t = match i {
				0 => Term::Frame,
				1 => Term::Record,
				_ if i % 2 == 0 => Term::Base((i / 2 - 1) as u8),
				_ => Term::Length((i / 2 - 1) as u8),
			};
			let id = self.p.graph.id(t);
			self.put(v, id)?;
		}
		let mut edge = self.preheader(entry)?;
		self.header = self.target(edge);
		self.bind(edge)?;
		let mut b = self.header;
		let mut k = 0;
		loop {
			let term = self.block(b, None)?;
			match self.f.dfg.insts[term] {
				InstructionData::Jump { destination, .. } => {
					edge = destination;
					if self.target(edge) == self.header {
						check(
							k == self.p.guards.len() && self.store && self.args(edge)? == self.back,
						)?;
						break;
					}
					b = self.enter(edge)?;
				}
				InstructionData::Brif { arg, blocks, .. } => {
					let actual = self.p.graph.nodes[self.get(arg)?];
					let guard = self.p.guards.get(k)?;
					let (expected, pass) = (guard.condition, guard.pass);
					check(actual == expected)?;
					if expected == Term::Overflow {
						check(self.store)?;
					}
					// Brif orders its successors as [true, false]. When true
					// continues the row, the false successor is the exit.
					self.exit(blocks[usize::from(pass)], k)?;
					if let Term::Bound(i) = expected {
						self.bounds |= 1 << i;
					}
					b = self.enter(blocks[usize::from(!pass)])?;
					k += 1;
				}
				_ => return None,
			}
		}
		check(self.visited.len() == self.f.layout.blocks().count())
	}
	fn preheader(&mut self, b: Block) -> Option<BlockCall> {
		let term = self.block(b, None)?;
		let InstructionData::Jump { destination, .. } = self.f.dfg.insts[term] else {
			return None;
		};
		Some(destination)
	}

	// Header Fuel exposes every potentially written slot in sorted slot
	// order. Prove both incoming edges. A forwarded invariant must enter
	// from the right initial field and be unchanged on every iteration.
	fn bind(&mut self, edge: BlockCall) -> Option<()> {
		let args = self.args(edge)?;
		let params = self.f.dfg.block_params(self.header);
		check(args.len() == params.len())?;
		let g = &mut self.p.graph;
		let zero = g.id(Term::Bits(0));
		let mut bindings = vec![(g.id(Term::Fuel), g.id(Term::Fuel), self.p.last.fuel)];
		for (i, &last) in self.p.last.slots.iter().enumerate() {
			if self.r.exits[0].maybe & (1 << i) == 0 {
				continue;
			}
			let (initial, current) = if i == self.p.index {
				(g.id(Term::Input(i)), g.id(Term::Index))
			} else {
				(zero, g.id(Term::Previous(i)))
			};
			bindings.push((initial, current, last));
		}
		bindings.push((zero, g.id(Term::Progress), self.p.last.progress));
		bindings.push((zero, g.id(Term::Written), self.p.last.written));
		if self.p.last.bools != zero {
			bindings.push((zero, g.id(Term::BoolMask), self.p.last.bools));
		}
		if let Some(u) = self.p.last.units {
			bindings.push((zero, g.id(Term::UnitMask), u));
		}
		check(args.len() >= bindings.len())?;
		for (i, (&v, id)) in params.iter().zip(args).enumerate() {
			let (initial, current, last) = bindings.get(i).copied().unwrap_or((id, id, id));
			check(id == initial && matches!(self.f.dfg.value_type(v), types::F64 | types::I64))?;
			self.put(v, current)?;
			self.back.push(last);
		}
		Some(())
	}

	fn exit(&mut self, edge: BlockCall, k: usize) -> Option<()> {
		let guard = &self.p.guards[k];
		let e = self.r.exits.get(guard.exit as usize)?;
		let state = &guard.state;
		let status = e.status as i64;
		let mut outputs = HashMap::new();
		let g = &mut self.p.graph;
		let ret = g.id(Term::Bits(status));
		for (i, &slot) in state.slots.iter().enumerate() {
			if (e.definite | e.maybe) & (1 << i) != 0 {
				outputs.insert((false, 8 * i as i32), slot);
			}
		}
		outputs.insert((false, 8 * self.r.cells() as i32), state.progress);
		for (at, v) in [
			(ExitRecord::FUEL, state.fuel),
			(ExitRecord::WRITTEN, state.written),
			(ExitRecord::BOOLS, state.bools),
			(ExitRecord::STATUS, ret),
			(ExitRecord::EXIT, g.id(Term::Bits(i64::from(guard.exit)))),
			(ExitRecord::PC, g.id(Term::Bits(i64::from(e.pc)))),
		] {
			outputs.insert((true, at), v);
		}
		if let Some(u) = state.units {
			outputs.insert((true, ExitRecord::UNITS), u);
		}
		let mut b = self.enter(edge)?;
		loop {
			let term = self.block(b, Some(&mut outputs))?;
			match self.f.dfg.insts[term] {
				InstructionData::Jump { destination, .. } => b = self.enter(destination)?,
				InstructionData::MultiAry {
					opcode: Opcode::Return,
					..
				} => {
					let &[v] = self.f.dfg.inst_args(term) else {
						return None;
					};
					return check(outputs.is_empty() && self.get(v)? == ret);
				}
				_ => return None,
			}
		}
	}

	fn block(
		&mut self,
		b: Block,
		mut outputs: Option<&mut HashMap<(bool, i32), Id>>,
	) -> Option<Inst> {
		check(self.visited.insert(b))?;
		let term = self.f.layout.last_inst(b)?;
		for inst in self.f.layout.block_insts(b) {
			if inst == term {
				return Some(term);
			}
			let data = &self.f.dfg.insts[inst];
			let results = self.f.dfg.inst_results(inst);
			match *data {
				InstructionData::Store {
					opcode: Opcode::Store,
					args: [value, address],
					offset,
					flags,
				} => {
					check(self.f.dfg.mem_flags[flags] == ir::MemFlagsData::trusted())?;
					let v = self.get(value)?;
					let addr = self.p.graph.nodes[self.get(address)?];
					let at = i32::from(offset);
					let ty = self.f.dfg.value_type(value);
					if let Some(fields) = outputs.as_deref_mut() {
						check(matches!(addr, Term::Frame | Term::Record))?;
						let rec = addr == Term::Record;
						let want = if rec
							&& matches!(at, ExitRecord::STATUS | ExitRecord::EXIT | ExitRecord::PC)
						{
							types::I32
						} else {
							types::I64
						};
						check(ty == want && fields.remove(&(rec, at)) == Some(v))?;
					} else {
						check(
							addr == Term::Address(0)
								&& self.bounds & 1 != 0
								&& !self.store
								&& at == 0
								&& ty == types::I64
								&& v == self.p.stored,
						)?;
						self.store = true;
					}
				}
				InstructionData::Load {
					opcode: Opcode::Load,
					arg,
					offset,
					flags,
				} => {
					let &[result] = results else { return None };
					check(
						self.f.dfg.mem_flags[flags] == ir::MemFlagsData::trusted()
							&& self.f.dfg.value_type(result) == types::I64,
					)?;
					let at = i32::from(offset);
					let t = match self.p.graph.nodes[self.get(arg)?] {
						Term::Frame
							if b == self.f.layout.entry_block()?
								&& at >= 0
								&& at % 8 == 0
								&& matches!(
									self.r.entry.get(at as usize / 8),
									Some(EntryClass::Guard(_))
								) =>
						{
							Term::Input(at as usize / 8)
						}
						Term::Record
							if b == self.f.layout.entry_block()? && at == ExitRecord::FUEL =>
						{
							Term::Fuel
						}
						Term::Address(i)
							if i != 0
								&& self.bounds & (1 << i) != 0
								&& at == 0
								&& outputs.is_none()
								&& !self.store =>
						{
							Term::Element(i)
						}
						_ => return None,
					};
					let id = self.p.graph.id(t);
					self.put(result, id)?;
				}
				_ => self.pure(inst)?,
			}
		}
		None
	}

	fn pure(&mut self, inst: Inst) -> Option<()> {
		let data = &self.f.dfg.insts[inst];
		let op = data.opcode();
		let args = self.f.dfg.inst_args(inst);
		let results = self.f.dfg.inst_results(inst);
		let &v = results.first()?;
		let ty = self.f.dfg.value_type(v);
		let x = |i: usize| self.get(*args.get(i)?);
		let a = x(0);
		let b = x(1);
		let c = x(2);
		let g = &mut self.p.graph;
		let t = match *data {
			InstructionData::UnaryImm {
				opcode: Opcode::Iconst,
				imm,
			} if ty == types::I64 || ty == types::I32 => Term::Bits(imm.bits()),
			InstructionData::UnaryIeee64 {
				opcode: Opcode::F64const,
				imm,
			} => Term::Bits(imm.bits() as i64),
			InstructionData::IntCompare { cond, .. } => {
				let (x, y) = (g.nodes[a?], g.nodes[b?]);
				match (cond, x, y) {
					(IntCC::SignedLessThan, Term::Index, Term::Input(i)) if i == self.p.limit => {
						Term::Less
					}
					(IntCC::UnsignedLessThan, Term::Index, Term::Length(i)) => Term::Bound(i),
					(IntCC::Equal, Term::Fuel, Term::Bits(0)) => Term::Empty(0),
					(IntCC::Equal, Term::Add(root, -1), Term::Bits(0))
						if g.nodes[root] == Term::Fuel =>
					{
						Term::Empty(1)
					}
					(IntCC::Equal, Term::Fuel, Term::Bits(1)) => Term::Empty(1),
					_ => return None,
				}
			}
			_ => match op {
				Opcode::Bitcast
					if matches!(ty, types::F64 | types::I64)
						&& matches!(
							g.nodes[a?],
							Term::Bits(_)
								| Term::Input(_)
								| Term::Previous(_)
								| Term::Element(_)
								| Term::Neg(_)
								| Term::Float(..)
						) =>
				{
					g.nodes[a?]
				}
				Opcode::Uextend if ty == types::I64 && g.nodes[a?] == Term::Less => Term::Less,
				Opcode::Fneg => Term::Neg(a?),
				Opcode::Fadd | Opcode::Fsub | Opcode::Fmul | Opcode::Fdiv => {
					Term::Float(op, a?, b?)
				}
				Opcode::SelectSpectreGuard
					if g.nodes[b?] == Term::Index && g.nodes[c?] == Term::Bits(0) =>
				{
					let Term::Bound(i) = g.nodes[a?] else {
						return None;
					};
					Term::Clamp(i)
				}
				Opcode::Ishl if g.nodes[b?] == Term::Bits(3) => {
					let Term::Clamp(i) = g.nodes[a?] else {
						return None;
					};
					Term::Scaled(i)
				}
				Opcode::Iadd if ty == types::I64 => {
					let (x, y) = (a?, b?);
					match (g.nodes[x], g.nodes[y]) {
						(Term::Scaled(i), Term::Base(j)) | (Term::Base(j), Term::Scaled(i))
							if i == j =>
						{
							Term::Address(i)
						}
						(Term::Bits(d), Term::Fuel | Term::Progress | Term::Add(..)) => {
							let id = g.add(y, d);
							return self.put(v, id);
						}
						(Term::Fuel | Term::Progress | Term::Add(..), Term::Bits(d)) => {
							let id = g.add(x, d);
							return self.put(v, id);
						}
						_ => return None,
					}
				}
				Opcode::Bor | Opcode::Band if ty == types::I64 => {
					let (x, y) = (a?, b?);
					let (root, d) = match (g.nodes[x], g.nodes[y]) {
						(Term::Bits(d), _) => (y, d as u64),
						(_, Term::Bits(d)) => (x, d as u64),
						_ => return None,
					};
					check(matches!(
						g.nodes[root],
						Term::Written
							| Term::BoolMask
							| Term::UnitMask
							| Term::Mask(..)
							| Term::Bits(_)
					))?;
					let id = if op == Opcode::Bor {
						g.mask(root, u64::MAX, d)
					} else {
						g.mask(root, d, 0)
					};
					return self.put(v, id);
				}
				Opcode::SaddOverflow
					if ty == types::I64
						&& g.nodes[a?] == Term::Index
						&& g.nodes[b?] == Term::Bits(1) =>
				{
					let add = g.add(a?, 1);
					let flag = g.id(Term::Overflow);
					self.put(*results.get(1)?, flag)?;
					return self.put(v, add);
				}
				_ => return None,
			},
		};
		let id = g.id(t);
		self.put(v, id)
	}
}

#[cfg(test)]
pub(in crate::experimental_native) mod plants;
