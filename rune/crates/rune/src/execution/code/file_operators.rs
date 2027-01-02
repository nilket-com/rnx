//! A checked file can mix native and builtin operands at one site. Keep
//! ordinary instructions intact unless a certified output supplies the
//! protocol. A transparent function tests the saved left operand and
//! reuses the normal host call, including its leases and result checks.
use super::*;
use crate::{runtime::Protocol, Context, Hash};

type Entry = (Hash, Option<Function>, Option<Location>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
	Binary(Binary),
	Assign(Binary),
	Index,
}

struct Site {
	operation: Operation,
	protocol: &'static Protocol,
	at: Location,
	cases: Vec<(Type, u32)>,
	body: Option<u32>,
}

fn operands(op: Op) -> Option<(Operation, u32, u32, u32)> {
	match op {
		Op::Binary { out, op, lhs, rhs } => Some((Operation::Binary(op), out, lhs, rhs)),
		Op::AssignBinary { out, op, lhs, rhs } => Some((Operation::Assign(op), out, lhs, rhs)),
		Op::Get { out, value, index } => Some((Operation::Index, out, value, index)),
		_ => None,
	}
}

// Keep module enrollment and instruction selection on the same list.
// Comparisons have a separate path, including inside containers.
pub(crate) const BINARY_PROTOCOLS: &[(Binary, &Protocol, &Protocol)] = &[
	(Binary::Add, &Protocol::ADD, &Protocol::ADD_ASSIGN),
	(Binary::Sub, &Protocol::SUB, &Protocol::SUB_ASSIGN),
	(Binary::Mul, &Protocol::MUL, &Protocol::MUL_ASSIGN),
	(Binary::Div, &Protocol::DIV, &Protocol::DIV_ASSIGN),
	(Binary::Rem, &Protocol::REM, &Protocol::REM_ASSIGN),
	(
		Binary::BitAnd,
		&Protocol::BIT_AND,
		&Protocol::BIT_AND_ASSIGN,
	),
	(Binary::BitOr, &Protocol::BIT_OR, &Protocol::BIT_OR_ASSIGN),
	(
		Binary::BitXor,
		&Protocol::BIT_XOR,
		&Protocol::BIT_XOR_ASSIGN,
	),
	(Binary::Shl, &Protocol::SHL, &Protocol::SHL_ASSIGN),
	(Binary::Shr, &Protocol::SHR, &Protocol::SHR_ASSIGN),
];

fn protocol(operation: Operation) -> Option<&'static Protocol> {
	let op = match operation {
		Operation::Binary(op) | Operation::Assign(op) => op,
		Operation::Index => return Some(&Protocol::INDEX_GET),
	};
	let &(_, binary, assign) = BINARY_PROTOCOLS.iter().find(|(kind, ..)| *kind == op)?;
	Some(if matches!(operation, Operation::Assign(_)) {
		assign
	} else {
		binary
	})
}

impl Site {
	fn function(&self) -> Result<Function> {
		let mut f = Function::new(3, 2)?;
		let (args_start, args_len) = f.arguments(&[0, 1])?;
		let at = TRANSPARENT_SORT_LOCATION;
		for &(tag, function) in &self.cases {
			let pc = f.push(
				Op::Is {
					out: 2,
					value: 0,
					tag,
					negate: false,
				},
				at,
			)?;
			f.push(
				Op::Branch {
					condition: 2,
					yes: pc + 2,
					no: pc + 4,
				},
				at,
			)?;
			f.push(
				Op::Call {
					out: 2,
					function,
					args_start,
					args_len,
				},
				at,
			)?;
			// A native assignment mutates the receiver and returns unit.
			// Preserve the receiver in the assignment's destination.
			f.push(
				Op::Return {
					value: if matches!(self.operation, Operation::Assign(_)) {
						0
					} else {
						2
					},
				},
				at,
			)?;
		}
		let fallback = match self.operation {
			Operation::Binary(op) => Op::Binary {
				op,
				out: 2,
				lhs: 0,
				rhs: 1,
			},
			Operation::Assign(op) => Op::AssignBinary {
				op,
				out: 2,
				lhs: 0,
				rhs: 1,
			},
			Operation::Index => Op::Get {
				out: 2,
				value: 0,
				index: 1,
			},
		};
		f.push(fallback, at)?;
		f.push(Op::Return { value: 2 }, at)?;
		Ok(f)
	}
}

#[derive(Default)]
pub(in crate::execution) struct Operators {
	sites: Vec<Site>,
	unsupported: Vec<(&'static Protocol, Location)>,
}
impl Operators {
	pub(in crate::execution) fn scan(entries: &[Entry]) -> Result<Self> {
		let mut operators = Self::default();
		for (_, function, _) in entries {
			let Some(f) = function else { continue };
			if f.is_transparent_sort() {
				continue;
			}
			for (pc, &instruction) in f.code.iter().enumerate() {
				let op = f.decode(instruction)?;
				// These need a different arity or destination. Refuse only
				// when a possible receiver actually provides the protocol.
				let unsupported = match op {
					Op::Unary { op: Unary::Neg, .. } => Some(&Protocol::NEG),
					Op::Unary { op: Unary::Not, .. } => Some(&Protocol::NOT),
					Op::Set { .. } => Some(&Protocol::INDEX_SET),
					_ => None,
				};
				if let Some(p) = unsupported {
					if !operators
						.unsupported
						.iter()
						.any(|(known, _)| known.hash == p.hash)
					{
						operators
							.unsupported
							.try_push((p, *f.locations.get(pc).ok_or_else(invalid)?))?;
					}
					continue;
				}
				let Some((operation, ..)) = operands(op) else {
					continue;
				};
				let Some(protocol) = protocol(operation) else {
					continue;
				};
				if !operators
					.sites
					.iter()
					.any(|s| s.protocol.hash == protocol.hash)
				{
					operators.sites.try_push(Site {
						operation,
						protocol,
						at: *f.locations.get(pc).ok_or_else(invalid)?,
						cases: Vec::new(),
						body: None,
					})?;
				}
			}
		}
		Ok(operators)
	}

	pub(super) fn admit(
		&mut self,
		tx: &mut CompileTransaction,
		context: &Context,
		receiver: Hash,
	) -> Result<()> {
		for &(protocol, at) in &self.unsupported {
			let key = Hash::associated_function(receiver, protocol);
			if context.lookup_function(key).is_some() {
				return Err(Error::refused(Refusal::Native).at(at));
			}
		}
		let state = &context.opaque;
		for site in &mut self.sites {
			let hash = Hash::associated_function(receiver, site.protocol);
			if context.lookup_function(hash).is_none() {
				continue;
			}
			let refuse = || Error::refused(Refusal::Native).at(site.at);
			let ty = state.types.get(&receiver).ok_or_else(refuse)?;
			let target = context.host(hash).ok_or_else(refuse)?;
			if target.signature.arity != 2
				|| !state
					.methods
					.get(&hash)
					.is_some_and(|o| o.hash == receiver && o.id == ty.descriptor.type_id)
			{
				return Err(refuse());
			}
			let nominal = tx.stage(
				receiver.into_inner(),
				format_args!("{}", ty.descriptor.info),
			)?;
			site.cases
				.try_push((Type::Host(nominal), tx.host(target)?))?;
		}
		Ok(())
	}

	pub(in crate::execution) fn install(
		mut self,
		tx: &mut CompileTransaction,
		entries: &mut Vec<Entry>,
		private: &mut Vec<u32>,
	) -> Result<()> {
		let original = entries.len();
		for site in &mut self.sites {
			if site.cases.is_empty() {
				continue;
			}
			let id = ordinary_function_id(entries.len())?;
			entries.try_push((Hash::EMPTY, Some(site.function()?), None))?;
			private.try_push(id)?;
			if matches!(site.operation, Operation::Assign(_)) {
				tx.builder.file_assignments.try_push(id)?;
			}
			site.body = Some(id);
		}
		if original == entries.len() {
			return Ok(());
		}
		for (_, function, _) in &mut entries[..original] {
			let Some(f) = function else { continue };
			if f.is_transparent_sort() {
				continue;
			}
			let mut records = None;
			for pc in 0..f.len() {
				let Some((operation, out, lhs, rhs)) = operands(f.decode(f.code[pc])?) else {
					continue;
				};
				let Some(function) = self
					.sites
					.iter()
					.find(|s| s.operation == operation)
					.and_then(|s| s.body)
				else {
					continue;
				};
				if records.is_none() {
					records = Some(f.take_format_records()?);
				}
				let (args_start, args_len) = f.arguments(&[lhs, rhs])?;
				f.patch(
					pc as u32,
					Op::Call {
						out,
						function,
						args_start,
						args_len,
					},
				)?;
			}
			if let Some(r) = records {
				f.put_format_records(r)?;
			}
		}
		Ok(())
	}
}
