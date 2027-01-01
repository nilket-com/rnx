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

fn protocol(operation: Operation) -> Option<&'static Protocol> {
	use Binary::*;
	Some(match operation {
		Operation::Binary(Add) => &Protocol::ADD,
		Operation::Binary(Sub) => &Protocol::SUB,
		Operation::Binary(Mul) => &Protocol::MUL,
		Operation::Binary(Div) => &Protocol::DIV,
		Operation::Binary(Rem) => &Protocol::REM,
		Operation::Binary(BitAnd) => &Protocol::BIT_AND,
		Operation::Binary(BitOr) => &Protocol::BIT_OR,
		Operation::Binary(BitXor) => &Protocol::BIT_XOR,
		Operation::Assign(BitAnd) => &Protocol::BIT_AND_ASSIGN,
		Operation::Assign(BitOr) => &Protocol::BIT_OR_ASSIGN,
		Operation::Assign(BitXor) => &Protocol::BIT_XOR_ASSIGN,
		Operation::Assign(Sub) => &Protocol::SUB_ASSIGN,
		Operation::Index => &Protocol::INDEX_GET,
		_ => return None,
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

pub(in crate::execution) struct Operators(Vec<Site>);
impl Operators {
	pub(in crate::execution) fn scan(entries: &[Entry]) -> Result<Self> {
		let mut sites = Vec::<Site>::new();
		for (_, function, _) in entries {
			let Some(f) = function else { continue };
			if f.is_transparent_sort() {
				continue;
			}
			for &instruction in &f.code {
				let Some((operation, ..)) = operands(f.decode(instruction)?) else {
					continue;
				};
				let Some(protocol) = protocol(operation) else {
					continue;
				};
				if !sites.iter().any(|s| s.protocol.hash == protocol.hash) {
					sites.try_push(Site {
						operation,
						protocol,
						cases: Vec::new(),
						body: None,
					})?;
				}
			}
		}
		Ok(Self(sites))
	}

	pub(super) fn admit(
		&mut self,
		tx: &mut CompileTransaction,
		context: &Context,
		receiver: Hash,
	) -> Result<()> {
		let state = &context.opaque;
		for site in &mut self.0 {
			let hash = Hash::associated_function(receiver, site.protocol);
			if context.lookup_function(hash).is_none() {
				continue;
			}
			let refuse = || Error::refused(Refusal::Native);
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
		entries: &mut Vec<Entry>,
		private: &mut Vec<u32>,
	) -> Result<()> {
		let original = entries.len();
		for site in &mut self.0 {
			if site.cases.is_empty() {
				continue;
			}
			let id = ordinary_function_id(entries.len())?;
			entries.try_push((Hash::EMPTY, Some(site.function()?), None))?;
			private.try_push(id)?;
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
					.0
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
