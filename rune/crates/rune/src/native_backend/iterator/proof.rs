//! Compare the actual SSA graph to the terminal contract. Intern expressions
//! so repeated uses of one stage cannot expand the proof exponentially.
use super::*;
use ir::{InstructionData as D, Opcode as O};
use std::{collections::HashMap, vec};

#[derive(Debug, Hash, PartialEq, Eq)]
enum Term {
	Param(usize, usize),
	Int(i64),
	Float(u64, bool),
	Scratch,
	Cmp(IntCC, usize, usize),
	Op(O, Vec<usize>),
	Read(usize, i32, bool),
}
#[derive(Debug, PartialEq, Eq)]
enum Effect {
	Write(usize, i32, usize, bool),
	Jump(usize, Vec<usize>),
	Branch(usize, usize, usize),
	Loop(usize, Vec<usize>),
	Return(usize),
}
#[derive(Default)]
struct Graph {
	terms: HashMap<Term, usize>,
}
impl Graph {
	fn id(&mut self, t: Term) -> usize {
		let next = self.terms.len();
		*self.terms.entry(t).or_insert(next)
	}
	fn op(&mut self, op: O, args: &[usize]) -> usize {
		self.id(Term::Op(op, args.to_vec()))
	}
	fn add(&mut self, x: usize, y: usize) -> usize {
		if self.terms.get(&Term::Int(0)) == Some(&y) {
			x
		} else {
			self.op(O::Iadd, &[x, y])
		}
	}
	fn expected_row(
		&mut self,
		s: &Site,
		src: [usize; 2],
		cap: usize,
		offset: i32,
		wide: bool,
	) -> usize {
		let mut r = [0; 74];
		let mut v = 0;
		for (i, (node, _)) in s.nodes.iter().enumerate() {
			v = match *node {
				Node::X => self.id(Term::Read(src[0], offset, wide)),
				Node::Y => self.id(Term::Read(src[1], offset, wide)),
				Node::Constant(x) => self.id(Term::Float(x.to_bits(), wide)),
				Node::Capture(j) => {
					let a = self.id(Term::Read(cap, 8 * i32::from(j), false));
					if wide {
						self.op(O::Splat, &[a])
					} else {
						a
					}
				}
				Node::Neg(j) => self.op(O::Fneg, &[r[j as usize]]),
				Node::Stage(j) => r[j as usize],
				Node::Binary(op, a, b) => self.op(
					match op {
						Binary::Add => O::Fadd,
						Binary::Sub => O::Fsub,
						Binary::Mul => O::Fmul,
						Binary::Div => O::Fdiv,
						_ => unreachable!(),
					},
					&[r[a as usize], r[b as usize]],
				),
			};
			r[i] = v;
		}
		v
	}
	fn expected(&mut self, s: &Site) -> Vec<Vec<Effect>> {
		use Effect::*;
		use Term::*;
		let [x, y, n, c, out] = core::array::from_fn(|i| self.id(Param(0, i)));
		let [zero, two, three, pair_mask] = [0, 2, 3, -2].map(|v| self.id(Int(v)));
		let mut blocks = Vec::new();
		let mut tail = Vec::new();
		let mut stop = zero;
		let widths = if s.collect {
			[8, 2]
		} else if s.zip {
			[16, 8]
		} else {
			[32, 8]
		};
		for (pass, width) in widths.into_iter().enumerate() {
			let b = 2 * pass + 1;
			let start = stop;
			let mask = self.id(Int(-width));
			stop = self.op(O::Band, &[n, mask]);
			let step = self.id(Int(width));
			let room = self.id(Cmp(IntCC::UnsignedGreaterThanOrEqual, n, step));
			let run = if pass == 0 {
				room
			} else {
				self.id(Cmp(IntCC::UnsignedLessThan, start, stop))
			};
			let first = if pass == 0 {
				zero
			} else {
				self.op(O::SelectSpectreGuard, &[run, start, zero])
			};
			let mut init = vec![start, first];
			if !s.collect {
				for k in 0..4 {
					init.push(if pass == 0 {
						self.id(Float((-0.0f64).to_bits(), true))
					} else {
						self.id(Param(b - 1, k))
					});
				}
			}
			blocks.push(vec![Loop(run, init)]);
			let i = self.id(Param(b, 0));
			let safe = self.id(Param(b, 1));
			let next = self.add(i, step);
			let more = self.id(Cmp(IntCC::UnsignedLessThan, next, stop));
			let bounded = self.op(O::SelectSpectreGuard, &[more, next, zero]);
			let off = self.op(O::Ishl, &[safe, three]);
			let src = [x, y].map(|p| {
				let base = self.op(O::SelectSpectreGuard, &[room, p, c]);
				self.add(base, off)
			});
			let mut body = Vec::new();
			let mut back = vec![next, bounded];
			if s.collect {
				let scratch = self.id(Scratch);
				let base = self.op(O::SelectSpectreGuard, &[room, out, scratch]);
				let addr = self.add(base, off);
				for d in (0..width as i32 * 8).step_by(16) {
					body.push(Write(addr, d, self.expected_row(s, src, c, d, true), true));
				}
			} else {
				for k in 0..4 {
					let mut v = self.id(Param(b, k + 2));
					for d in (k as i32 * 16..width as i32 * 8).step_by(64) {
						let row = self.expected_row(s, src, c, d, true);
						v = self.op(O::Fadd, &[v, row]);
					}
					back.push(v);
					if pass == 1 {
						tail.push(Write(out, k as i32 * 16, self.id(Param(4, k)), true));
					}
				}
			}
			body.push(Loop(more, back));
			blocks.push(body);
		}
		let even = self.op(O::Band, &[n, pair_mask]);
		if !s.collect {
			for k in 0..3 {
				let skip = if k == 1 { two } else { self.id(Int(k * 2)) };
				let j = self.add(stop, skip);
				let test = self.id(Cmp(IntCC::UnsignedLessThan, j, even));
				let idx = blocks.len();
				tail.push(Branch(test, idx + 1, idx + 2));
				blocks.push(tail);
				tail = Vec::new();
				let off = self.op(O::Ishl, &[j, three]);
				let src = [x, y].map(|p| {
					let addr = self.add(p, off);
					self.op(O::SelectSpectreGuard, &[test, addr, c])
				});
				let row = self.expected_row(s, src, c, 0, true);
				let d = k as i32 * 16;
				let lane = self.id(Read(out, d, true));
				let v = self.op(O::Fadd, &[lane, row]);
				blocks.push(vec![Write(out, d, v, true), Jump(idx + 2, vec![])]);
			}
		}
		let test = self.id(Cmp(IntCC::UnsignedLessThan, even, n));
		let idx = blocks.len();
		tail.push(Branch(test, idx + 1, idx + 2));
		blocks.push(tail);
		let j = self.op(O::SelectSpectreGuard, &[test, even, zero]);
		let off = self.op(O::Ishl, &[j, three]);
		let src = [x, y].map(|p| self.add(p, off));
		let row = self.expected_row(s, src, c, 0, false);
		let d = if s.collect {
			off
		} else {
			let m = self.id(Int(56));
			self.op(O::Band, &[off, m])
		};
		let dst = self.add(out, d);
		let value = if s.collect {
			row
		} else {
			let lane = self.id(Read(dst, 0, false));
			self.op(O::Fadd, &[lane, row])
		};
		blocks.push(vec![Write(dst, 0, value, false), Jump(idx + 2, vec![])]);
		blocks.push(vec![Return(n)]);
		blocks
	}
}

pub(super) fn check(f: &ir::Function, s: &Site) -> Option<()> {
	use Effect::*;
	use Term::*;
	if f.signature != signature() {
		return None;
	}
	let mut g = Graph::default();
	let expected = g.expected(s);
	let blocks = f.layout.blocks().collect::<Vec<_>>();
	if blocks.len() != expected.len() {
		return None;
	}
	let mut values = HashMap::new();
	let mut written = Vec::new();
	for (bi, &block) in blocks.iter().enumerate() {
		let mut effects = Vec::new();
		for (k, &v) in f.dfg.block_params(block).iter().enumerate() {
			values.insert(v, g.id(Param(bi, k)));
		}
		for inst in f.layout.block_insts(block) {
			let data = &f.dfg.insts[inst];
			let op = data.opcode();
			let val = |v| values.get(&f.dfg.resolve_aliases(v)).copied();
			let dest = |c: ir::BlockCall| {
				blocks
					.iter()
					.position(|&b| b == c.block(&f.dfg.value_lists))
			};
			let width = |v| match f.dfg.value_type(v) {
				F64 => Some(false),
				F64X2 => Some(true),
				_ => None,
			};
			let args = f.dfg.inst_args(inst);
			let term = match *data {
				D::Jump { destination, .. } => {
					let vs = destination
						.args(&f.dfg.value_lists)
						.map(|a| val(a.as_value()?))
						.collect::<Option<Vec<_>>>()?;
					effects.push(Jump(dest(destination)?, vs));
					continue;
				}
				D::Brif {
					arg,
					blocks: [a, b],
					..
				} => {
					if bi <= 3 {
						let params = |c: ir::BlockCall| {
							c.args(&f.dfg.value_lists)
								.map(|v| val(v.as_value()?))
								.collect::<Option<Vec<_>>>()
						};
						let back = params(a)?;
						if dest(a)? != (bi | 1)
							|| dest(b)? != (bi | 1) + 1
							|| back.get(2..)? != params(b)?
						{
							return None;
						}
						effects.push(Loop(val(arg)?, back));
						continue;
					}
					if [a, b]
						.iter()
						.any(|c| c.args(&f.dfg.value_lists).next().is_some())
					{
						return None;
					}
					effects.push(Branch(val(arg)?, dest(a)?, dest(b)?));
					continue;
				}
				D::Store {
					args: [v, p],
					offset,
					..
				} => {
					let access = (val(p)?, i32::from(offset), width(v)?);
					written.push(access);
					effects.push(Write(access.0, access.1, val(v)?, access.2));
					continue;
				}
				D::Load { arg, offset, .. } => {
					let p = val(arg)?;
					let d = i32::from(offset);
					let w = width(f.dfg.first_result(inst))?;
					let t = Read(p, d, w);
					// Loads must be from an approved expression at its use block or an invariant capture.
					let cap = *g.terms.get(&Param(0, 3))?;
					if !g.terms.contains_key(&t)
						|| p != cap && !matches!(bi, 1 | 3 | 5 | 7 | 9 | 11)
					{
						return None;
					}
					if p != cap {
						let tid = g.terms[&t];
						if !expected[bi].iter().any(|e| match e {
							Write(_, _, v, _) => g.depends(*v, tid),
							Jump(_, vs) | Loop(_, vs) => vs.iter().any(|v| g.depends(*v, tid)),
							_ => false,
						}) {
							return None;
						}
					}
					t
				}
				D::StackAddr {
					stack_slot, offset, ..
				} if i32::from(offset) == 0 && f.sized_stack_slots[stack_slot].size == 64 => Scratch,
				D::UnaryImm { imm, .. } if op == O::Iconst => Int(imm.bits()),
				D::UnaryIeee64 { imm, .. } => Float(imm.bits(), false),
				D::UnaryConst {
					constant_handle, ..
				} if op == O::Vconst => {
					let data = f
						.dfg
						.constants
						.iter()
						.find(|(h, _)| **h == constant_handle)?
						.1
						.as_slice();
					if data.len() != 16 || data[..8] != data[8..] {
						return None;
					}
					Float(u64::from_le_bytes(data[..8].try_into().ok()?), true)
				}
				D::IntCompare {
					args: [a, b], cond, ..
				} => Cmp(cond, val(a)?, val(b)?),
				_ if op == O::Return => {
					effects.push(Return(val(*args.first()?)?));
					continue;
				}
				_ if op == O::Splat => {
					let v = val(args[0])?;
					if let Some(bits) = g.terms.iter().find_map(|(t, &i)| match t {
						Float(bits, false) if i == v => Some(*bits),
						_ => None,
					}) {
						Float(bits, true)
					} else {
						Op(op, vec![v])
					}
				}
				_ if matches!(
					op,
					O::Band
						| O::Iadd
						| O::Ishl
						| O::SelectSpectreGuard
						| O::Fmul
						| O::Fsub
						| O::Fadd
						| O::Fdiv
						| O::Fneg
				) =>
				{
					Op(
						op,
						args.iter().map(|v| val(*v)).collect::<Option<Vec<_>>>()?,
					)
				}
				_ => return None,
			};
			let id = match term {
				Op(O::Iadd, ref v) => g.add(v[0], v[1]),
				_ => g.id(term),
			};
			values.insert(f.dfg.first_result(inst), id);
		}
		if effects != expected[bi] {
			return None;
		}
	}
	Some(())
}
impl Graph {
	fn depends(&self, root: usize, child: usize) -> bool {
		let mut stack = vec![root];
		let mut seen = vec![false; self.terms.len()];
		while let Some(i) = stack.pop() {
			if i == child {
				return true;
			}
			if seen[i] {
				continue;
			}
			seen[i] = true;
			if let Some((Term::Op(_, args), _)) = self.terms.iter().find(|(_, v)| **v == i) {
				stack.extend_from_slice(args)
			}
		}
		false
	}
}
