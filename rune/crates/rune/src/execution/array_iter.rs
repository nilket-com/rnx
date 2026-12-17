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

/// Only comparison nodes can enter a filtered terminal.
#[derive(Clone, Copy)]
pub(crate) enum Comparison {
	Lt,
	Le,
	Gt,
	Ge,
	Eq,
	Ne,
}

impl Comparison {
	pub(crate) fn binary(self) -> Binary {
		match self {
			Self::Lt => Binary::Lt,
			Self::Le => Binary::Le,
			Self::Gt => Binary::Gt,
			Self::Ge => Binary::Ge,
			Self::Eq => Binary::Eq,
			Self::Ne => Binary::Ne,
		}
	}
}

impl Site {
	pub(crate) fn predicate(&self) -> Option<(Comparison, bool, Node, Location)> {
		let [(Node::X, _), (threshold, _), (Node::Binary(op, a, b), at)] = self.nodes.as_slice()
		else {
			return None;
		};
		let reverse = match (a, b) {
			(0, 1) => false,
			(1, 0) => true,
			_ => return None,
		};
		let captures = match threshold {
			Node::Constant(_) => 0,
			Node::Capture(0) => 1,
			_ => return None,
		};
		if self.collect || self.zip || self.captures != captures || self.ops != 1 {
			return None;
		}
		let comparison = match op {
			Binary::Lt => Comparison::Lt,
			Binary::Le => Comparison::Le,
			Binary::Gt => Comparison::Gt,
			Binary::Ge => Comparison::Ge,
			Binary::Eq => Comparison::Eq,
			Binary::Ne => Comparison::Ne,
			_ => return None,
		};
		Some((comparison, reverse, *threshold, *at))
	}

	pub(super) fn valid(&self, where_: Location, arity: u32) -> bool {
		if self.captures > 8
			|| self.nodes.len() > 74
			|| arity as usize != 1 + usize::from(self.zip) + self.captures
		{
			return false;
		}
		if self.predicate().is_some() {
			return self.nodes.iter().all(|(_, at)| {
				at.source == where_.source && at.revision == where_.revision && at.start <= at.end
			});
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

#[cfg(all(test, feature = "native-code"))]
pub(crate) fn sum_if_fixture(plant: &str) -> super::error::Result<super::code::Code> {
	use super::code::{Builder, Function, Op, ITER_FIRST};
	let at = Location {
		source: 0,
		revision: 0,
		start: 1,
		end: 9,
	};
	let mut f = Function::new(3, 2)?;
	let (args_start, args_len) = f.arguments(&[0, 1])?;
	let pc = f.push(
		Op::Call {
			function: ITER_FIRST + 1,
			args_start,
			args_len,
			out: 2,
		},
		at,
	)?;
	if plant != "charge" {
		f.charge_instruction(pc)?;
	}
	let mut nodes = Vec::new();
	for node in [Node::X, Node::Capture(0), Node::Binary(Binary::Gt, 0, 1)] {
		nodes.try_push((node, at))?;
	}
	let mut site = Site {
		start: args_start,
		pc,
		collect: false,
		zip: false,
		captures: 1,
		ops: 1,
		nodes,
	};
	match plant {
		"argument" => site.start += 1,
		"arithmetic" => site.nodes[2].0 = Node::Binary(Binary::Add, 0, 1),
		"operand" => site.nodes[2].0 = Node::Binary(Binary::Le, 0, 0),
		"bad_source" => site.nodes[2].1.source += 1,
		"bad_span" => site.nodes[1].1.start = 10,
		"bad_capture" => site.nodes[1].0 = Node::Capture(1),
		"arity" => site.captures = 0,
		"zip" => site.zip = true,
		"pc" => site.pc += 1,
		"collect" => site.collect = true,
		"ops" => site.ops = 0,
		"stage" => site.nodes.try_push((Node::Stage(2), at))?,
		"" | "charge" => {}
		_ => panic!(),
	}
	f.iter_sites.try_push(site)?;
	f.push(Op::Return { value: 2 }, at)?;
	let mut b = Builder::default();
	b.push(f)?;
	b.finish_packed_control()
}

#[cfg(all(test, feature = "native-code"))]
#[test]
fn sum_if_rejects_inconsistent_metadata() {
	sum_if_fixture("").unwrap();
	for plant in [
		"argument",
		"arithmetic",
		"operand",
		"bad_source",
		"bad_span",
		"charge",
		"bad_capture",
		"arity",
		"zip",
		"pc",
		"collect",
		"ops",
		"stage",
	] {
		assert!(sum_if_fixture(plant).is_err(), "{plant}");
	}
}
