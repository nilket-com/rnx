use super::arithmetic::Binary;
use super::error::Location;
use crate::alloc::Vec;

#[derive(Clone, Copy)]
pub(crate) enum Node {
	X,
	Y,
	Constant(f64),
	Capture(u8),
	Neg(u8),
	Binary(Binary, u8, u8),
	Stage(u8),
}
pub(crate) struct Site {
	pub(crate) start: u32,
	pub(crate) pc: u32,
	pub(crate) collect: bool,
	pub(crate) zip: bool,
	pub(crate) captures: usize,
	pub(crate) ops: usize,
	pub(crate) nodes: Vec<(Node, Location)>,
}

impl Site {
	pub(super) fn valid(&self, where_: Location, arity: u32) -> bool {
		if self.captures > 8
			|| self.nodes.len() > 74
			|| arity as usize != 1 + usize::from(self.zip) + self.captures
		{
			return false;
		}
		let mut ops = 0;
		let mut stages = 0;
		for (i, &(node, at)) in self.nodes.iter().enumerate() {
			if at.source != where_.source || at.revision != where_.revision || at.start > at.end {
				return false;
			}
			let prior = |j: u8| usize::from(j) < i;
			let valid = match node {
				Node::X => i == 0,
				Node::Y => self.zip && i == 1,
				Node::Constant(_) => true,
				Node::Capture(j) => usize::from(j) < self.captures,
				Node::Neg(a) => {
					ops += 1;
					prior(a)
				}
				Node::Binary(op, a, b) => {
					ops += 1;
					matches!(op, Binary::Add | Binary::Sub | Binary::Mul | Binary::Div)
						&& prior(a)
						&& prior(b)
				}
				Node::Stage(j) => {
					stages += 1;
					prior(j)
				}
			};
			if !valid {
				return false;
			}
		}
		matches!(self.nodes.first(), Some((Node::X, _)))
			&& (!self.zip || matches!(self.nodes.get(1), Some((Node::Y, _))))
			&& ops == self.ops
			&& ops <= 32
			&& stages <= 4
			&& (matches!(self.nodes.last(), Some((Node::Stage(_), _)))
				|| (!self.zip && self.nodes.len() == 1))
	}
}
