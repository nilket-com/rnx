//! A refinement of the existing Fill certificate while typed nodes still exist.
use super::Params;
use crate::experimental_core::{
	arithmetic::Binary,
	code::Function,
	error::Location,
	region::{EntryClass, FloatOp, NodeOp, Region, Scalar, Status, Target},
};

#[derive(Clone, Copy)]
enum Coefficient {
	Bits(u64),
	Slot(u8),
}
#[derive(Clone, Copy)]
enum Final {
	Add,
	Sub,
}
#[derive(Clone, Copy)]
struct Formula {
	a: i64,
	mask: u32,
	constant_first: bool,
	scale: Option<Coefficient>,
	left: bool,
	bias: Option<(Final, Coefficient)>,
}
// Keep the two payloads and their tags separate in the cached proof.
#[derive(Clone, Copy)]
enum Source {
	Literal,
	Slot,
	Absent,
}
impl Source {
	fn pack(c: Option<Coefficient>) -> (Self, u64) {
		match c {
			Some(Coefficient::Bits(bits)) => (Self::Literal, bits),
			Some(Coefficient::Slot(i)) => (Self::Slot, i.into()),
			None => (Self::Absent, 0),
		}
	}
	fn number(self, bits: u64, frame: &[i64], default: f64) -> Option<f64> {
		Some(match self {
			Self::Literal => f64::from_bits(bits),
			Self::Slot => f64::from_bits(*frame.get(bits as usize)? as u64),
			Self::Absent => default,
		})
	}
}
#[derive(Clone, Copy)]
struct Sealed {
	a: i64,
	mask: u32,
	scale: u64,
	bias: u64,
	s: Source,
	b: Source,
	op: Option<Final>,
	// Source operand order is preserved even when the kernel can use either.
	_constant_first: bool,
	_scale_first: bool,
}
impl Sealed {
	fn new(f: Formula) -> Self {
		let (s, scale) = Source::pack(f.scale);
		let (b, bias) = Source::pack(f.bias.map(|(_, v)| v));
		Self {
			a: f.a,
			mask: f.mask,
			s,
			scale,
			b,
			bias,
			op: f.bias.map(|(op, _)| op),
			_constant_first: f.constant_first,
			_scale_first: f.left,
		}
	}
	fn resolve(self, frame: &[i64], last: i64) -> Option<Params> {
		self.a.checked_mul(last)?;
		// Multiplication by 1 is exact. Subtracting +0 preserves negative zero.
		let scale = self.s.number(self.scale, frame, 1.)?;
		let b = self.b.number(self.bias, frame, 0.)?;
		let bias = if matches!(self.op, Some(Final::Add)) {
			-b
		} else {
			b
		};
		Some(Params {
			step: self.a as u32,
			mask: self.mask,
			scale,
			bias,
		})
	}
}

#[derive(Clone, Copy)]
pub(crate) struct Proof {
	pub(crate) condition: usize,
	pub(crate) exit: u32,
	first: Sealed,
	second: Option<Sealed>,
}
impl Proof {
	pub(crate) fn resolve(self, frame: &[i64], last: i64) -> Option<[Params; 2]> {
		let x = self.first.resolve(frame, last)?;
		Some([
			x,
			match self.second {
				Some(y) => y.resolve(frame, last)?,
				None => x,
			},
		])
	}
}

// An arithmetic definition can be consumed only once. Entry slots alone
// are reusable. A Set must consume the last fact in its expression.
#[derive(Clone, Copy)]
enum Fact {
	Index,
	Integer(i64),
	Coeff(Coefficient),
	Product(i64, bool),
	Residue(i64, bool, u32),
	Converted(Formula),
}
struct Tree {
	facts: [Option<(Fact, Location)>; 64],
	index: u32,
	entry: u64,
}
impl Tree {
	fn take(&mut self, id: u32, parent: Location) -> Option<Fact> {
		if id == self.index {
			return Some(Fact::Index);
		}
		if self.entry.checked_shr(id)? & 1 != 0 {
			return Some(Fact::Coeff(Coefficient::Slot(id as u8)));
		}
		let (value, loc) = self.facts.get_mut(id as usize)?.take()?;
		(parent.source == loc.source
			&& parent.revision == loc.revision
			&& parent.start <= loc.start
			&& loc.end <= parent.end)
			.then_some(value)
	}
	fn put(&mut self, id: u32, value: Option<(Fact, Location)>) -> Option<()> {
		if id == self.index || self.entry.checked_shr(id)? & 1 != 0 {
			return None;
		}
		let slot = self.facts.get_mut(id as usize)?;
		if slot.is_some() {
			return None;
		}
		*slot = value;
		Some(())
	}
	fn expression(&mut self, op: NodeOp, loc: Location) -> Option<()> {
		use Fact::*;
		use NodeOp::*;
		let (out, v) = match op {
			Literal {
				out,
				value,
				ty: Scalar::I64,
			} => (out, Integer(value)),
			Literal {
				out,
				value,
				ty: Scalar::F64,
			} => (out, Coeff(Coefficient::Bits(value as u64))),
			Copy {
				out,
				src,
				ty: Scalar::F64,
			} => {
				let f @ Coeff(Coefficient::Slot(_)) = self.take(src, loc)? else {
					return None;
				};
				(out, f)
			}
			Neg {
				out,
				src,
				retry: None,
			} => {
				let Coeff(Coefficient::Bits(b)) = self.take(src, loc)? else {
					return None;
				};
				(out, Coeff(Coefficient::Bits(b ^ (1 << 63))))
			}
			Arith {
				out,
				lhs,
				rhs,
				op: Binary::Mul,
				retry: Some(_),
				divisor: None,
			} => {
				let (a, left) = match (self.take(lhs, loc)?, self.take(rhs, loc)?) {
					(Index, Integer(a)) => (a, false),
					(Integer(a), Index) => (a, true),
					_ => return None,
				};
				if a <= 0 {
					return None;
				}
				(out, Product(a, left))
			}
			Arith {
				out,
				lhs,
				rhs,
				op: Binary::Rem,
				retry: None,
				divisor: Some(m),
			} => {
				let Integer(literal) = self.take(rhs, loc)? else {
					return None;
				};
				if m != literal || !(1..=1 << 31).contains(&m) || !(m as u64).is_power_of_two() {
					return None;
				}
				let (a, left) = match self.take(lhs, loc)? {
					Index => (1, false),
					Product(a, left) => (a, left),
					_ => return None,
				};
				(out, Residue(a, left, (m - 1) as u32))
			}
			CastI64ToF64 { out, src } => {
				let Residue(a, constant_first, mask) = self.take(src, loc)? else {
					return None;
				};
				(
					out,
					Converted(Formula {
						a,
						mask,
						constant_first,
						scale: None,
						left: false,
						bias: None,
					}),
				)
			}
			Float { out, lhs, rhs, op } => {
				let f = match (op, self.take(lhs, loc)?, self.take(rhs, loc)?) {
					(FloatOp::Mul, Converted(f), Coeff(s))
						if f.scale.is_none() && f.bias.is_none() =>
					{
						Formula {
							scale: Some(s),
							..f
						}
					}
					(FloatOp::Mul, Coeff(s), Converted(f))
						if f.scale.is_none() && f.bias.is_none() =>
					{
						Formula {
							scale: Some(s),
							left: true,
							..f
						}
					}
					(FloatOp::Add | FloatOp::Sub, Converted(f), Coeff(b)) if f.bias.is_none() => {
						Formula {
							bias: Some((
								if op == FloatOp::Add {
									Final::Add
								} else {
									Final::Sub
								},
								b,
							)),
							..f
						}
					}
					_ => return None,
				};
				(out, Converted(f))
			}
			_ => return None,
		};
		self.put(out, Some((v, loc)))
	}
}

#[cold]
pub(crate) fn prove(r: &Region, f: &Function) -> Option<Proof> {
	let fill = r.fills()?;
	if !(1..=2).contains(&fill.count)
		|| r.iter.is_some()
		|| r.header_node != 0
		|| r.slots.len() > 64
	{
		return None;
	}
	let index = r.slots.binary_search(&fill.index).ok()? as u32;
	let limit = r.slots.binary_search(&fill.limit).ok()? as u32;
	let mut t = Tree {
		facts: [None; 64],
		index,
		entry: 0,
	};
	for (i, kind) in r.entry.iter().enumerate() {
		if *kind == EntryClass::Guard(Scalar::F64) {
			t.entry |= 1 << i;
		}
	}
	let [cmp, branch, body @ .., one, add, jump] = r.nodes.as_slice() else {
		return None;
	};
	use NodeOp::*;
	let Compare {
		float: false,
		out,
		op: Binary::Lt,
		lhs,
		rhs,
	} = cmp.op
	else {
		return None;
	};
	let Branch {
		condition,
		yes: Target::Node(2),
		no: Target::Exit(exit),
	} = branch.op
	else {
		return None;
	};
	let Literal {
		out: unit,
		value: 1,
		ty: Scalar::I64,
	} = one.op
	else {
		return None;
	};
	if (lhs, rhs, out) != (index, limit, condition)
		|| cmp.pc != r.header
		|| cmp.charged.is_none()
		|| r.exits.get(exit as usize)?.status != Status::Continue
		|| !matches!(
			add.op,
			Arith { out, op: Binary::Add, lhs, rhs, retry: Some(_), .. }
				if out == index && lhs == index && rhs == unit
		)
		|| jump.op
			!= (Jump {
				target: Target::Node(0),
			}) {
		return None;
	}
	for (i, node) in r.nodes.iter().enumerate() {
		if !matches!(node.op, Branch { .. } | Jump { .. })
			&& node.next != Some(Target::Node(i as u32 + 1))
		{
			return None;
		}
	}
	let mut formulas = [None; 2];
	let mut j = 0;
	for node in body {
		let loc = *f.locations.get(node.pc as usize)?;
		match node.op {
			Set { index: at, new, .. }
				if at == index && fill.ordinal(node.pc) == Some(j) && node.charged.is_some() =>
			{
				let Fact::Converted(v) = t.take(new, loc)? else {
					return None;
				};
				if t.facts.iter().any(Option::is_some) {
					return None;
				}
				*formulas.get_mut(j)? = Some(Sealed::new(v));
				j += 1;
			}
			Literal {
				ty: Scalar::Unit,
				out,
				..
			} => t.put(out, None)?,
			op if node.charged.is_none() && j < fill.count => t.expression(op, loc)?,
			_ => return None,
		}
	}
	if j != fill.count {
		return None;
	}
	Some(Proof {
		condition: condition as usize,
		exit,
		first: formulas[0]?,
		second: formulas[1],
	})
}
