//! A closed grammar for slicing a read-only comparison count.
use super::*;
use crate::experimental_core::region::{pair::Storage, CollectionAccess};
use NodeOp::*;
use Scalar::{Unit, I64};

#[derive(Clone, Copy)]
pub(crate) struct Proof {
	pub predicate: Predicate,
	pub one: usize,
	pub limit: usize,
	pub index: usize,
	pub count: usize,
	pub outer: Option<(usize, Bound)>,
	pub exit: u32,
	/// Every nonempty scan writes these slots, even if the last row misses.
	pub always: u64,
	/// Slots written only on a hit, excluding slots reused on every row.
	pub conditional: u64,
	/// The outer header can reuse the index cell after the inner scan.
	pub final_index: Option<i64>,
}
#[derive(Clone, Copy)]
pub(crate) enum Bound {
	Literal(i64),
	Slot(usize),
}

#[derive(Clone, Copy)]
pub(crate) enum Other {
	Array(u8),
	Literal(i64),
	Slot(usize),
}

#[derive(Clone, Copy)]
pub(crate) struct Predicate {
	pub float: bool,
	pub op: Binary,
	pub reversed: bool,
	pub other: Other,
}

struct Cursor<'a> {
	r: &'a Region,
	one: Option<usize>,
	i: usize,
	always: u64,
	conditional: u64,
}
impl Cursor<'_> {
	fn peek(&self) -> Option<NodeOp> {
		Some(self.r.nodes.get(self.i)?.op)
	}
	fn next(&mut self, charge: bool) -> Option<NodeOp> {
		let node = self.r.nodes.get(self.i)?;
		self.i += 1;
		let control = matches!(node.op, Branch { .. } | Jump { .. });
		if node.next != (!control).then_some(Target::Node(self.i as u32))
			|| node.charged.is_some() != charge
		{
			return None;
		}
		if let Some(id) = node.charged {
			self.check(id, Status::Fuel)?;
		}
		Some(node.op)
	}
	fn check(&self, id: u32, status: Status) -> Option<()> {
		(self.r.exits.get(id as usize)?.status == status).then_some(())
	}
	fn temp(&mut self, s: u32) -> Option<()> {
		if self.r.entry.get(s as usize) != Some(&EntryClass::Scalar) {
			return None;
		}
		self.always |= 1 << s;
		Some(())
	}
	fn guard(&self, s: u32, ty: Scalar) -> Option<()> {
		(self.r.entry.get(s as usize) == Some(&EntryClass::Guard(ty))).then_some(())
	}
	fn branch(&mut self, cond: u32) -> Option<Target> {
		let Branch { condition, yes, no } = self.next(false)? else {
			return None;
		};
		(condition == cond && yes == Target::Node(self.i as u32)).then_some(no)
	}
	fn jump(&mut self, to: usize) -> Option<()> {
		(self.next(false)?
			== Jump {
				target: Target::Node(to as u32),
			})
		.then_some(())
	}
	fn step(&mut self, hit: bool) -> Option<u32> {
		let Literal {
			out: one,
			ty: I64,
			value: 1,
		} = self.next(false)?
		else {
			return None;
		};
		let Arith {
			out,
			op: Binary::Add,
			lhs,
			rhs,
			retry: Some(id),
			divisor: None,
		} = self.next(false)?
		else {
			return None;
		};
		self.check(id, Status::Retry)?;
		if out != lhs || one != rhs || one == out {
			return None;
		}
		if hit {
			self.guard(out, I64)?;
			if self.r.entry.get(one as usize) != Some(&EntryClass::Scalar) {
				return None;
			}
			self.one = Some(one as usize);
			self.conditional |= 1 << one | 1 << out;
		} else {
			self.temp(one)?;
			self.always |= 1 << out;
		}
		Some(out)
	}
}
#[cold]
pub(super) fn prove(r: &Region) -> Option<Proof> {
	let c = r.collection?;
	if c.storage != Storage::Packed
		|| c.access != CollectionAccess::ReadOnly
		|| c.writes
		|| c.iteration
		|| c.second.is_none()
		|| !matches!(c.ty, I64 | Scalar::F64)
		|| r.iter.is_some()
		|| !r.sites.is_empty()
		|| r.header_node != 0
		|| r.cells() > 64
		|| r.cells() != r.entry.len()
	{
		return None;
	}
	let mut p = Cursor {
		r,
		one: None,
		i: 0,
		always: 0,
		conditional: 0,
	};
	let nested = r.nodes.iter().filter(|n| n.charged.is_some()).count() == 2;
	let mut seeded = None;
	let mut clears_index = false;
	let mut final_index = None;
	let mut exit = None;
	let outer = if nested {
		let lit = if let Literal {
			out,
			value,
			ty: I64,
		} = p.peek()?
		{
			p.next(true)?;
			p.temp(out)?;
			Some((out, value))
		} else {
			None
		};
		let Compare {
			float: false,
			op: Binary::Lt,
			out,
			lhs,
			rhs,
		} = p.next(lit.is_none())?
		else {
			return None;
		};
		p.guard(lhs, I64)?;
		p.temp(out)?;
		let bound = if let Some((s, v)) = lit {
			if rhs != s || out == s {
				return None;
			}
			Bound::Literal(v)
		} else {
			p.guard(rhs, I64)?;
			Bound::Slot(rhs as usize)
		};
		let Target::Exit(id) = p.branch(out)? else {
			return None;
		};
		exit = Some(id);
		let Literal {
			out: j,
			value: 0,
			ty: I64,
		} = p.next(false)?
		else {
			return None;
		};
		// A final false outer test must not overwrite a surviving index.
		if out == j {
			return None;
		}
		p.temp(j)?;
		seeded = Some(j);
		if let Some((s, v)) = lit {
			if s != j {
				return None;
			}
			final_index = Some(v);
		}
		Some((lhs as usize, bound))
	} else {
		None
	};
	let header = p.i;
	let Compare {
		float: false,
		op: Binary::Lt,
		out,
		lhs: j,
		rhs: n,
	} = p.next(true)?
	else {
		return None;
	};
	if let Some(s) = seeded {
		if s != j {
			return None;
		}
	} else {
		p.guard(j, I64)?
	}
	p.guard(n, I64)?;
	p.temp(out)?;
	let done = p.branch(out)?;
	let mut loaded = [None; 2];
	let mut seen = 0;
	while let Get {
		operand,
		out,
		index,
		ty,
		retry,
	} = p.peek()?
	{
		if index != j || ty != c.ty || seen >= 2 || operand > 1 {
			return None;
		}
		p.next(false)?;
		p.check(retry, Status::Retry)?;
		p.temp(out)?;
		loaded[seen] = Some((out, operand));
		seen += 1;
	}
	let literal = if let Literal { out, ty, value } = p.peek()? {
		if ty != c.ty {
			return None;
		}
		p.next(false)?;
		p.temp(out)?;
		Some((out, value))
	} else {
		None
	};
	let Compare {
		float,
		out,
		lhs,
		rhs,
		op: op @ (Binary::Eq | Binary::Ne | Binary::Lt | Binary::Le | Binary::Gt | Binary::Ge),
	} = p.next(false)?
	else {
		return None;
	};
	if float != (c.ty == Scalar::F64) || lhs == rhs {
		return None;
	}
	p.temp(out)?;
	let (a, 0) = loaded[0]? else { return None };
	let other = if lhs == a {
		rhs
	} else if rhs == a {
		lhs
	} else {
		return None;
	};
	let mut invariant = None;
	let source = match (loaded[1], literal) {
		(Some((b, operand)), None) if b == other => Other::Array(operand),
		(None, Some((b, bits))) if b == other => Other::Literal(bits),
		(None, None) => {
			p.guard(other, c.ty)?;
			invariant = Some(other);
			Other::Slot(other as usize)
		}
		_ => return None,
	};
	while let Literal {
		out: s,
		value: 0,
		ty: Unit,
	} = p.peek()?
	{
		if s == out {
			return None;
		}
		p.temp(s)?;
		p.next(false)?;
	}
	let skip = p.branch(out)?;
	let count = p.step(true)?;
	p.jump(p.i + 1)?;
	if skip != Target::Node(p.i as u32) || p.step(false)? != j {
		return None;
	}
	p.jump(header)?;
	if let Some((pass, end)) = outer {
		if done != Target::Node(p.i as u32) || p.step(false)? as usize != pass {
			return None;
		}
		if let Literal {
			out,
			value: 0,
			ty: Unit,
		} = p.peek()?
		{
			if out != j {
				return None;
			}
			p.next(false)?;
			clears_index = true;
			final_index.get_or_insert(0);
		}
		p.jump(0)?;
		if [n, count, j].contains(&(pass as u32)) || invariant == Some(pass as u32) {
			return None;
		}
		if let Bound::Slot(s) = end {
			if [n, count, j, pass as u32].contains(&(s as u32)) {
				return None;
			}
		}
	} else {
		let Target::Exit(id) = done else { return None };
		exit = Some(id);
	}
	if p.i != r.nodes.len()
		|| j == n
		|| count == n
		|| j == count
		|| invariant.is_some_and(|s| [n, j, count].contains(&s))
	{
		return None;
	}
	// In a nest the index is a temporary. Only seed, step and outer glue may write it.
	if nested
		&& r.nodes[header..]
			.iter()
			.filter(|node| match node.op {
				Compare { out, .. } | Get { out, .. } | Literal { out, .. } | Arith { out, .. } => {
					out == j
				}
				_ => false,
			})
			.count()
			!= 1 + usize::from(clears_index)
	{
		return None;
	}
	let exit = exit?;
	p.check(exit, Status::Continue)?;
	let e = r.exits.get(exit as usize)?;
	let written = p.always | p.conditional;
	if written & !(e.definite | e.maybe) != 0
		|| e.definite & !p.always != 0
		|| e.restore
		|| e.length.is_some()
		|| e.replay.is_some()
		|| e.iter_done
	{
		return None;
	}
	// Only the increment and its literal can survive solely from a hit.
	let one = p.one?;
	let conditional = p.conditional & !p.always;
	if conditional != (1u64 << count) | ((1u64 << one) & !p.always) {
		return None;
	}
	Some(Proof {
		predicate: Predicate {
			float,
			op,
			reversed: rhs == a,
			other: source,
		},
		one,
		limit: n as usize,
		index: j as usize,
		count: count as usize,
		outer,
		exit,
		always: p.always,
		conditional,
		final_index,
	})
}
