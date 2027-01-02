//! Owned experimental instructions. Validated code has no old Unit/Value/VM dependency.

use super::arithmetic::{Binary, Unary};
use super::error::{Error, ErrorKind, Location, Refusal, Result};
use super::nominal;
use super::value::{Type, Value};
use crate::alloc::{String, Vec};
use core::sync::atomic::{AtomicU32, Ordering};

pub(super) mod async_callbacks;
mod call_arity;
mod escape;
pub(crate) mod file_operators;
mod generators;
mod literal_bytes;
pub(super) use literal_bytes::{byte_pattern_descriptor, literal_bytes_descriptor};
mod missing_methods;
use missing_methods::MethodEntry;
pub(crate) use missing_methods::{native_method, NativeBody, VEC_SORT};

const MAX_CODE_BYTES: usize = 16 << 20;
pub const MAX_GAP: usize = 256;

/// Selects builtin clone_with semantics or associated-method dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CloneMode {
	Associated = 0,
	Global = 1,
}

#[derive(Clone, Copy, Debug)]
pub enum Op {
	Template {
		out: u32,
		args_start: u32,
		args_len: u32,
	},
	Print {
		value: u32,
	},
	TupleFieldGetMut {
		out: u32,
		value: u32,
		index: u32,
	},
	TupleFieldSetMut {
		value: u32,
		index: u32,
		new: u32,
	},
	TupleField {
		out: u32,
		value: u32,
		index: u32,
	},
	SetTupleField {
		value: u32,
		index: u32,
		new: u32,
	},
	Record {
		out: u32,
		tag: Type,
		args_start: u32,
		args_len: u32,
	},
	FieldGetMut {
		out: u32,
		value: u32,
		key: u32,
	},
	FieldSetMut {
		value: u32,
		key: u32,
		new: u32,
	},
	Field {
		out: u32,
		value: u32,
		key: u32,
	},
	SetField {
		value: u32,
		key: u32,
		new: u32,
	},
	Variant {
		out: u32,
		tag: Type,
		success: bool,
		payload: Option<u32>,
	},
	Try {
		out: u32,
		value: u32,
	},
	CallValue {
		out: u32,
		value: u32,
		args_start: u32,
		args_len: u32,
	},
	Range {
		out: u32,
		start: u32,
		end: u32,
	},
	IterStart {
		out: u32,
		value: u32,
	},
	IterNext {
		out: u32,
		iterator: u32,
		none: u32,
	},
	String {
		out: u32,
		text: u32,
	},
	StringFrom {
		out: u32,
		value: u32,
	},
	Panic {
		value: u32,
	},
	Clone {
		out: u32,
		value: u32,
		mode: CloneMode,
	},
	AssignBinary {
		out: u32,
		op: Binary,
		lhs: u32,
		rhs: u32,
	},

	Literal {
		out: u32,
		value: Value,
	},
	Copy {
		out: u32,
		value: u32,
	},
	Release {
		value: u32,
	},
	Unary {
		out: u32,
		op: Unary,
		value: u32,
	},
	Binary {
		out: u32,
		op: Binary,
		lhs: u32,
		rhs: u32,
	},
	Cast {
		out: u32,
		value: u32,
		tag: Type,
	},
	Is {
		out: u32,
		value: u32,
		tag: Type,
		negate: bool,
	},
	Jump {
		target: u32,
	},
	Branch {
		condition: u32,
		yes: u32,
		no: u32,
	},
	Call {
		out: u32,
		function: u32,
		args_start: u32,
		args_len: u32,
	},
	Return {
		value: u32,
	},
	List {
		out: u32,
		tag: Type,
		args_start: u32,
		args_len: u32,
	},
	Get {
		out: u32,
		value: u32,
		index: u32,
	},
	Set {
		value: u32,
		index: u32,
		new: u32,
	},
	Len {
		out: u32,
		value: u32,
	},
	Push {
		value: u32,
		new: u32,
	},
	Drop {
		value: u32,
	},
}

const CHARGED: u32 = 1 << 31;
const FILE_MAIN: u32 = 1 << 30;
const INSTRUCTION_FLAGS: u32 = CHARGED | FILE_MAIN;
const PANIC: u32 = 41;

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Instruction {
	opcode: u32,
	a: u32,
	b: u32,
	c: u32,
}

impl Instruction {
	pub fn is_charged(self) -> bool {
		self.opcode & CHARGED != 0
	}

	fn charge(&mut self) {
		self.opcode |= CHARGED;
	}
}

#[derive(Clone, Copy)]
pub(crate) struct CachedInstruction {
	pub(crate) op: Op,
	pub(crate) charged: bool,
}

// Internal debug-metadata tag shared by sort and Any synthetic helpers.
// An inverted range cannot be a source expression. The historical SORT name
// is retained; helper identity is determined separately by lower::Resolve.
// Stored in existing locations; no Function, Code, Op or Frame layout changes.
pub(crate) const TRANSPARENT_SORT_LOCATION: Location = Location {
	source: u32::MAX,
	revision: u64::MAX,
	start: u32::MAX,
	end: 0,
};

/// Where a constant would print or call the host, see [`Code::stop_at_effects`].
/// As above, no source expression has this range.
pub(super) const EFFECT_LOCATION: Location = Location {
	source: u32::MAX,
	revision: u64::MAX,
	start: u32::MAX,
	end: 1,
};

/// Metadata for a callable host path. Its thunk is private to the compiled program.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HostCallable {
	pub(crate) identity: usize,
	pub(crate) variadic_debug: bool,
	pub(crate) receiver: Option<super::detail::TypeName>,
}

pub struct Function {
	pub(crate) iter_sites: Vec<super::array_iter::Site>,
	cached: Vec<CachedInstruction>,
	pub(crate) locations: Vec<Location>,
	constants: Vec<Value>,
	types: Vec<Type>,
	ranges: Vec<(u32, u32)>,
	pub(crate) strings: Vec<String>,
	pub(crate) code: Vec<Instruction>,
	pub(crate) args: Vec<u32>,
	pub(crate) slots: u32,
	pub(crate) parameters: u32,
}

/// The format records of a function, which stay behind its argument lists.
pub(super) struct FormatRecords {
	start: usize,
	words: Vec<u32>,
}

impl Function {
	/// Takes the format records off, so that argument lists can be added.
	pub(super) fn take_format_records(&mut self) -> Result<FormatRecords> {
		let start = template_args_prefix(self)?;
		let tail = &self.args[start..];
		let mut words = Vec::try_with_capacity(tail.len())?;
		words.try_extend_from_slice(tail)?;
		self.args.truncate(start);
		Ok(FormatRecords { start, words })
	}

	/// Puts them back behind the lists added since. Each template has a list
	/// of its own, so each reference moves once.
	pub(super) fn put_format_records(&mut self, records: FormatRecords) -> Result<()> {
		if records.words.is_empty() {
			return Ok(());
		}
		let moved = self.args.len() - records.start;
		let moved = u32::try_from(moved).map_err(|_| invalid())?;
		self.arguments(&records.words)?;
		for pc in 0..self.code.len() {
			let Op::Template {
				args_start,
				args_len,
				..
			} = self.operation(pc)?
			else {
				continue;
			};
			let end = args_start.checked_add(args_len).ok_or_else(invalid)?;
			let parts = self.args.get_mut(args_start as usize..end as usize);
			for pair in parts.ok_or_else(invalid)?.as_chunks_mut::<2>().0 {
				if pair[1] >= 2 {
					pair[1] = pair[1].checked_add(moved).ok_or_else(invalid)?;
				}
			}
		}
		Ok(())
	}

	#[cold]
	#[inline(never)]
	pub(crate) fn is_transparent_sort(&self) -> bool {
		self.locations.first() == Some(&TRANSPARENT_SORT_LOCATION)
	}
	/// Only the synchronous file entry receives this marker.
	pub(super) fn mark_file_main(&mut self) -> Result<()> {
		self.code.first_mut().ok_or_else(invalid)?.opcode |= FILE_MAIN;
		Ok(())
	}

	#[cfg(feature = "native-code")]
	pub(super) fn is_file_main(&self) -> bool {
		self.code.first().is_some_and(|i| i.opcode & FILE_MAIN != 0)
	}

	pub fn new(slots: u32, parameters: u32) -> Result<Self> {
		if slots == 0 || slots > 65_536 || parameters > slots {
			return Err(invalid());
		}

		Ok(Self {
			cached: Vec::new(),
			iter_sites: Vec::new(),
			locations: Vec::new(),
			constants: Vec::new(),
			types: Vec::new(),
			ranges: Vec::new(),
			strings: Vec::new(),
			code: Vec::new(),
			args: Vec::new(),
			slots,
			parameters,
		})
	}

	pub fn string(&mut self, text: &str) -> Result<u32> {
		if text.len() > MAX_CODE_BYTES {
			return Err(invalid());
		}

		let id = u32::try_from(self.strings.len()).map_err(|_| invalid())?;
		self.strings.try_push(String::try_from(text)?)?;
		Ok(id)
	}

	pub fn push(&mut self, op: Op, location: Location) -> Result<u32> {
		if self.code.len() >= MAX_CODE_BYTES / core::mem::size_of::<Instruction>() {
			return Err(invalid());
		}

		let pc = u32::try_from(self.code.len()).map_err(|_| invalid())?;
		self.code.try_reserve(1)?;
		self.locations.try_reserve(1)?;
		let instruction = self.encode(op)?;
		self.code.try_push(instruction)?;
		self.locations.try_push(location)?;
		Ok(pc)
	}

	// A certified store is a suspension boundary even on a short straight-line path.
	pub(super) fn charge_instruction(&mut self, pc: u32) -> Result<()> {
		self.code.get_mut(pc as usize).ok_or_else(invalid)?.charge();
		Ok(())
	}

	/// Bind a private variant predicate to this function's type pool.
	pub(super) fn variant_test(&mut self, tag: Type) -> Result<u32> {
		if !matches!(tag, Type::Struct(_)) {
			return Err(invalid());
		}
		let index = Self::pool(&mut self.types, tag)?;
		if index > VARIANT_TEST_INDEX_MASK {
			return Err(invalid());
		}
		Ok(STAGED_VARIANT_TEST_BASE | index)
	}

	pub(super) fn variant_test_tag(&self, index: u32) -> Option<super::value::Nominal> {
		match self.types.get(index as usize)? {
			Type::Struct(nominal) => Some(*nominal),
			_ => None,
		}
	}

	pub fn arguments(&mut self, args: &[u32]) -> Result<(u32, u32)> {
		let start = u32::try_from(self.args.len()).map_err(|_| invalid())?;
		let len = u32::try_from(args.len()).map_err(|_| invalid())?;

		if self
			.args
			.len()
			.checked_add(args.len())
			.filter(|n| *n <= MAX_CODE_BYTES / 4)
			.is_none()
		{
			return Err(invalid());
		}

		self.args.try_extend_from_slice(args)?;
		Ok((start, len))
	}

	pub fn patch(&mut self, pc: u32, op: Op) -> Result<()> {
		let old = *self.code.get(pc as usize).ok_or_else(invalid)?;
		let mut instruction = self.encode(op)?;
		instruction.opcode |= old.opcode & INSTRUCTION_FLAGS;
		self.code[pc as usize] = instruction;
		Ok(())
	}

	pub fn len(&self) -> usize {
		self.code.len()
	}

	fn pool<T>(pool: &mut Vec<T>, value: T) -> Result<u32> {
		if pool.len() >= MAX_CODE_BYTES / core::mem::size_of::<T>().max(1) {
			return Err(invalid());
		}

		let index = u32::try_from(pool.len()).map_err(|_| invalid())?;
		pool.try_push(value)?;
		Ok(index)
	}

	fn encode(&mut self, op: Op) -> Result<Instruction> {
		use Op::*;
		let (opcode, a, b, c) = match op {
			Template {
				out,
				args_start,
				args_len,
			} => (
				34,
				out,
				Self::pool(&mut self.ranges, (args_start, args_len))?,
				0,
			),
			Print { value } => (35, value, 0, 0),
			StringFrom { out, value } => (40, out, value, 0),
			Panic { value } => (PANIC, value, 0, 0),
			TupleFieldGetMut { out, value, index } => (36, out, value, index),
			TupleFieldSetMut { value, index, new } => (37, value, index, new),
			TupleField { out, value, index } => (32, out, value, index),
			SetTupleField { value, index, new } => (33, value, index, new),
			Record {
				out,
				tag,
				args_start,
				args_len,
			} => (
				29,
				out,
				Self::pool(&mut self.types, tag)?,
				Self::pool(&mut self.ranges, (args_start, args_len))?,
			),
			FieldGetMut { out, value, key } => (38, out, value, key),
			FieldSetMut { value, key, new } => (39, value, key, new),
			Field { out, value, key } => (30, out, value, key),
			SetField { value, key, new } => (31, value, key, new),
			Variant {
				out,
				tag,
				success,
				payload,
			} => {
				let opcode = match (tag, success, payload.is_some()) {
					(Type::Option, true, true) => 24,
					(Type::Option, false, false) => 25,
					(Type::Result, true, true) => 26,
					(Type::Result, false, true) => 27,
					_ => return Err(invalid()),
				};

				(opcode, out, payload.unwrap_or(0), 0)
			}

			Try { out, value } => (28, out, value, 0),
			CallValue {
				out,
				value,
				args_start,
				args_len,
			} => (
				23,
				out,
				value,
				Self::pool(&mut self.ranges, (args_start, args_len))?,
			),
			Range { out, start, end } => (20, out, start, end),
			IterStart { out, value } => (21, out, value, 0),
			IterNext {
				out,
				iterator,
				none,
			} => (22, out, iterator, none),
			Literal { out, value } => (0, out, Self::pool(&mut self.constants, value)?, 0),
			String { out, text } => (1, out, text, 0),
			Copy { out, value } => (2, out, value, 0),
			Clone { out, value, mode } => (3, out, value, mode as u32),
			Release { value } => (4, value, 0, 0),
			Unary { out, op, value } => (5 + op as u32, out, value, 0),
			Binary { out, op, lhs, rhs } => (100 + op as u32, out, lhs, rhs),
			AssignBinary { out, op, lhs, rhs } => (200 + op as u32, out, lhs, rhs),
			Cast { out, value, tag } => (7, out, value, Self::pool(&mut self.types, tag)?),
			Is {
				out,
				value,
				tag,
				negate,
			} => (
				8 + u32::from(negate),
				out,
				value,
				Self::pool(&mut self.types, tag)?,
			),
			Jump { target } => (10, target, 0, 0),
			Branch { condition, yes, no } => (11, condition, yes, no),
			Call {
				out,
				function,
				args_start,
				args_len,
			} => (
				12,
				out,
				function,
				Self::pool(&mut self.ranges, (args_start, args_len))?,
			),
			Return { value } => (13, value, 0, 0),
			List {
				out,
				tag,
				args_start,
				args_len,
			} => (
				14,
				out,
				Self::pool(&mut self.types, tag)?,
				Self::pool(&mut self.ranges, (args_start, args_len))?,
			),
			Get { out, value, index } => (15, out, value, index),
			Set { value, index, new } => (16, value, index, new),
			Len { out, value } => (17, out, value, 0),
			Push { value, new } => (18, value, new, 0),
			Drop { value } => (19, value, 0, 0),
		};

		Ok(Instruction { opcode, a, b, c })
	}

	/// Cache length, allocation capacity and requested bytes, for resource inspection.
	#[cfg_attr(not(test), allow(dead_code))]
	pub fn cache_layout(&self) -> Result<(usize, usize, usize)> {
		Ok((
			self.cached.len(),
			self.cached.capacity(),
			self.cached
				.capacity()
				.checked_mul(core::mem::size_of::<CachedInstruction>())
				.ok_or_else(invalid)?,
		))
	}

	#[cfg_attr(not(test), allow(dead_code))]
	fn original_buffer_bytes(&self) -> Result<usize> {
		let buffers = [
			(
				self.iter_sites.capacity(),
				core::mem::size_of::<super::array_iter::Site>(),
			),
			(self.code.capacity(), core::mem::size_of::<Instruction>()),
			(self.locations.capacity(), core::mem::size_of::<Location>()),
			(self.constants.capacity(), core::mem::size_of::<Value>()),
			(self.types.capacity(), core::mem::size_of::<Type>()),
			(self.ranges.capacity(), core::mem::size_of::<(u32, u32)>()),
			(self.args.capacity(), core::mem::size_of::<u32>()),
			(self.strings.capacity(), core::mem::size_of::<String>()),
		];
		let n = buffers
			.into_iter()
			.try_fold(0usize, |n, (count, size)| {
				n.checked_add(count.checked_mul(size)?)
			})
			.ok_or_else(invalid)?;
		let n = self
			.iter_sites
			.iter()
			.try_fold(n, |n, s| {
				n.checked_add(
					s.nodes
						.capacity()
						.checked_mul(core::mem::size_of::<(super::array_iter::Node, Location)>())?,
				)
			})
			.ok_or_else(invalid)?;
		self.strings
			.iter()
			.try_fold(n, |n, s| n.checked_add(s.capacity()))
			.ok_or_else(invalid)
	}

	#[cfg(test)]
	pub(crate) fn cached(&self, pc: usize) -> Option<CachedInstruction> {
		self.cached.get(pc).copied()
	}

	/// D19: the executor's fetch borrows the cached instruction, so no by-value
	/// Option is constructed at the source level; the checked `get` decides
	/// presence. Whether the machine code drops the niche re-test is observed
	/// at the build, not guaranteed here.
	pub(crate) fn cached_ref(&self, pc: usize) -> Option<&CachedInstruction> {
		self.cached.get(pc)
	}

	pub(crate) fn audit_cached(&self, pc: usize, cached: CachedInstruction) -> Result<()> {
		let encoded = *self.code.get(pc).ok_or_else(invalid)?;
		if encoded.is_charged() != cached.charged || !same_op(self.decode(encoded)?, cached.op) {
			return Err(invalid());
		}

		Ok(())
	}

	fn prepare_cache(&mut self) -> Result<()> {
		let mut cached = Vec::try_with_capacity(self.code.len())?;
		for instruction in &self.code {
			cached.try_push(CachedInstruction {
				op: self.decode(*instruction)?,
				charged: instruction.is_charged(),
			})?;
		}

		debug_assert_eq!(cached.len(), cached.capacity());
		self.cached = cached;
		Ok(())
	}

	pub fn operation(&self, pc: usize) -> Result<Op> {
		self.decode(*self.code.get(pc).ok_or_else(invalid)?)
	}

	pub(crate) fn decode(&self, i: Instruction) -> Result<Op> {
		use Op::*;
		let tag = |n: u32| self.types.get(n as usize).copied().ok_or_else(invalid);
		let range = |n: u32| self.ranges.get(n as usize).copied().ok_or_else(invalid);
		let (a, b, c) = (i.a, i.b, i.c);
		Ok(match i.opcode & !INSTRUCTION_FLAGS {
			34 => {
				let (args_start, args_len) = range(b)?;
				Template {
					out: a,
					args_start,
					args_len,
				}
			}

			35 => Print { value: a },
			36 => TupleFieldGetMut {
				out: a,
				value: b,
				index: c,
			},
			37 => TupleFieldSetMut {
				value: a,
				index: b,
				new: c,
			},
			32 => TupleField {
				out: a,
				value: b,
				index: c,
			},

			33 => SetTupleField {
				value: a,
				index: b,
				new: c,
			},

			29 => {
				let (args_start, args_len) = range(c)?;
				Record {
					out: a,
					tag: tag(b)?,
					args_start,
					args_len,
				}
			}

			38 => FieldGetMut {
				out: a,
				value: b,
				key: c,
			},
			40 => StringFrom { out: a, value: b },
			PANIC => Panic { value: a },
			39 => FieldSetMut {
				value: a,
				key: b,
				new: c,
			},
			30 => Field {
				out: a,
				value: b,
				key: c,
			},

			31 => SetField {
				value: a,
				key: b,
				new: c,
			},

			0 => Literal {
				out: a,
				value: *self.constants.get(b as usize).ok_or_else(invalid)?,
			},
			1 => String { out: a, text: b },
			2 => Copy { out: a, value: b },
			3 => Clone {
				out: a,
				value: b,
				mode: match c {
					0 => CloneMode::Associated,
					1 => CloneMode::Global,
					_ => return Err(invalid()),
				},
			},
			4 => Release { value: a },
			5 => Unary {
				out: a,
				op: super::arithmetic::Unary::Neg,
				value: b,
			},

			6 => Unary {
				out: a,
				op: super::arithmetic::Unary::Not,
				value: b,
			},

			7 => Cast {
				out: a,
				value: b,
				tag: tag(c)?,
			},

			code @ (8 | 9) => Is {
				out: a,
				value: b,
				tag: tag(c)?,
				negate: code == 9,
			},

			10 => Jump { target: a },
			11 => Branch {
				condition: a,
				yes: b,
				no: c,
			},

			12 => {
				let (args_start, args_len) = range(c)?;
				Call {
					out: a,
					function: b,
					args_start,
					args_len,
				}
			}

			13 => Return { value: a },
			14 => {
				let (args_start, args_len) = range(c)?;
				List {
					out: a,
					tag: tag(b)?,
					args_start,
					args_len,
				}
			}

			15 => Get {
				out: a,
				value: b,
				index: c,
			},

			16 => Set {
				value: a,
				index: b,
				new: c,
			},
			17 => Len { out: a, value: b },
			18 => Push { value: a, new: b },
			19 => Drop { value: a },
			20 => Range {
				out: a,
				start: b,
				end: c,
			},
			21 => IterStart { out: a, value: b },
			22 => IterNext {
				out: a,
				iterator: b,
				none: c,
			},

			23 => {
				let (args_start, args_len) = range(c)?;
				CallValue {
					out: a,
					value: b,
					args_start,
					args_len,
				}
			}

			code @ 24..=27 => Variant {
				out: a,
				tag: if code < 26 {
					Type::Option
				} else {
					Type::Result
				},
				success: code == 24 || code == 26,
				payload: if code == 25 { None } else { Some(b) },
			},

			28 => Try { out: a, value: b },
			code @ 100..=115 => Binary {
				out: a,
				op: binary_code(code - 100)?,
				lhs: b,
				rhs: c,
			},

			code @ 200..=215 => AssignBinary {
				out: a,
				op: binary_code(code - 200)?,
				lhs: b,
				rhs: c,
			},

			_ => return Err(invalid()),
		})
	}

	#[cfg_attr(not(test), allow(dead_code))]
	pub fn instructions(&self) -> &[Instruction] {
		&self.code
	}

	/// The bytes this function counts toward the program's code budget.
	fn bytes(&self) -> Option<usize> {
		let strings = self
			.strings
			.iter()
			.try_fold(0usize, |n, s| n.checked_add(s.capacity()))?;
		self.code
			.len()
			.checked_mul(core::mem::size_of::<Instruction>())?
			.checked_add(self.args.len().checked_mul(4)?)?
			.checked_add(strings)?
			.checked_add(
				self.locations
					.len()
					.checked_mul(core::mem::size_of::<Location>())?,
			)?
			.checked_add(
				self.constants
					.len()
					.checked_mul(core::mem::size_of::<Value>())?,
			)?
			.checked_add(self.types.len().checked_mul(core::mem::size_of::<Type>())?)?
			.checked_add(self.ranges.len().checked_mul(8)?)
	}
}

// D1c: ids in the upper half are never ordinary function indices.
pub(crate) const FIRST_INTRINSIC_ID: u32 = 0x8000_0000;
pub(crate) fn reserved_intrinsic_id(id: u32) -> bool {
	id >= FIRST_INTRINSIC_ID
}
fn ordinary_function_id(index: usize) -> Result<u32> {
	if index >= FIRST_INTRINSIC_ID as usize {
		return Err(invalid());
	}
	u32::try_from(index).map_err(|_| invalid())
}
#[derive(Clone, Copy)]
pub(crate) struct CertifiedIntrinsic {
	id: u32,
	pub(super) arity: u32,
}
// Immutable policy, consulted by seal and execution. Numeric
// membership in the partition does not certify an id. The parameterized
// variant family also requires a bound Struct descriptor at seal time.
// No installer API exists.
pub(crate) const PRINT_RAW: u32 = FIRST_INTRINSIC_ID + 1;
pub(crate) const VARIANT_SUCCESS: u32 = FIRST_INTRINSIC_ID + 2;
pub(crate) const SORT_BEGIN: u32 = FIRST_INTRINSIC_ID + 0x40;
pub(crate) const SORT_LEN: u32 = FIRST_INTRINSIC_ID + 0x41;
pub(crate) const SORT_LOAD: u32 = FIRST_INTRINSIC_ID + 0x42;
pub(crate) const SORT_VALUE: u32 = FIRST_INTRINSIC_ID + 0x43;
pub(crate) const SORT_STORE: u32 = FIRST_INTRINSIC_ID + 0x44;
pub(crate) const SORT_COMMIT: u32 = FIRST_INTRINSIC_ID + 0x45;
pub(crate) const SORT_ORDERING: u32 = FIRST_INTRINSIC_ID + 0x46;
/// Holds a vector for writing until the result is released. `Op::Push` on the
/// result appends to the vector. The second operand
/// is the number of the adapter type that a byte string finds in its place.
pub(crate) const HOLD_VECTOR: u32 = FIRST_INTRINSIC_ID + 0x9e;
/// The number of elements that a vector has room for.
pub(crate) const VEC_CAPACITY: u32 = FIRST_INTRINSIC_ID + 0x9f;
pub(crate) const METHOD_CMP: u32 = crate::function::numeric::Call::MethodCmp.id();
pub(crate) const RANGE_FROM: u32 = FIRST_INTRINSIC_ID + 0x50;
pub(crate) const RANGE_FULL: u32 = FIRST_INTRINSIC_ID + 0x51;
pub(crate) const RANGE_INCLUSIVE: u32 = FIRST_INTRINSIC_ID + 0x52;
pub(crate) const RANGE_TO_INCLUSIVE: u32 = FIRST_INTRINSIC_ID + 0x53;
pub(crate) const RANGE_TO: u32 = FIRST_INTRINSIC_ID + 0x54;
pub(crate) const OBJECT_HAS_FIELD: u32 = FIRST_INTRINSIC_ID + 0x55;
pub(crate) const ITER_METHOD: u32 = FIRST_INTRINSIC_ID + 0x56;
pub(crate) const NEXT_METHOD: u32 = FIRST_INTRINSIC_ID + 0x57;
pub(crate) const ANY_READY: u32 = FIRST_INTRINSIC_ID + 0x58;
pub(super) const GENERATOR_COMPLETE: u32 = FIRST_INTRINSIC_ID + 0xf4;
pub(crate) const STRING_INTO_LOCAL_BYTES: u32 = FIRST_INTRINSIC_ID + 0xf6;
pub(super) const MATCH_LITERAL_BYTES: u32 = FIRST_INTRINSIC_ID + 0xf9;
pub(super) const BIND_LITERAL_BYTES: u32 = FIRST_INTRINSIC_ID + 0xfb;
pub(crate) const OWN_CALLBACK: u32 = FIRST_INTRINSIC_ID + 0xfd;
pub(crate) const QUALIFIED_CMP: u32 = FIRST_INTRINSIC_ID + 0xfe;
pub(crate) const HOST_FUNCTION_CREATE: u32 = FIRST_INTRINSIC_ID + 0xff;
pub(crate) const CLOSURE_CREATE: u32 = FIRST_INTRINSIC_ID + 0x59;
pub(crate) const VEC_NEW: u32 = FIRST_INTRINSIC_ID + 0x5d;
pub(crate) const VEC_WITH_CAPACITY: u32 = FIRST_INTRINSIC_ID + 0x5e;
pub(crate) const VEC_RESIZE: u32 = FIRST_INTRINSIC_ID + 0x5f;
pub(crate) const CAPTURE_TAKE: u32 = FIRST_INTRINSIC_ID + 0x5c;
/// The instance function at `Hash::associated_function(receiver type, method)`:
/// the script function value from the program's method table, or stock's
/// `MissingInstanceFunction` when no function is there.
pub(crate) const INSTANCE_METHOD: u32 = FIRST_INTRINSIC_ID + 0x5a;
pub(crate) const MATCH_VARIANT: u32 = FIRST_INTRINSIC_ID + 0x5b;
// Staged predicates bind a Struct descriptor in the caller's checked type pool.
// Sealing replaces that index with the immutable canonical variant identity;
// the final identity remains bound to a descriptor in the caller's type pool.
const VARIANT_TEST_BASE: u32 = 0x9000_0000;
const STAGED_VARIANT_TEST_BASE: u32 = 0xa000_0000;
const VARIANT_TEST_INDEX_MASK: u32 = 0x0fff_ffff;
pub(super) fn variant_test_type(id: u32) -> Option<u32> {
	(id & !VARIANT_TEST_INDEX_MASK == STAGED_VARIANT_TEST_BASE)
		.then_some(id & VARIANT_TEST_INDEX_MASK)
}

pub(super) fn variant_test_id(id: u32) -> Option<u32> {
	(id & !VARIANT_TEST_INDEX_MASK == VARIANT_TEST_BASE).then_some(id & VARIANT_TEST_INDEX_MASK)
}

pub(crate) const FIRST_HOST: u32 = FIRST_INTRINSIC_ID + 0x100;
pub(crate) const MAX_HOST_DESCRIPTORS: usize = 4096;
fn host_id(index: usize) -> Result<u32> {
	if index >= MAX_HOST_DESCRIPTORS {
		return Err(Error::refused(Refusal::CodeLimit));
	}
	FIRST_HOST
		.checked_add(u32::try_from(index).map_err(|_| invalid())?)
		.ok_or_else(invalid)
}
fn host_binding(
	hosts: &[crate::function::host::HostBinding],
	id: u32,
) -> Option<&crate::function::host::HostBinding> {
	hosts.get(id.checked_sub(FIRST_HOST)? as usize)
}
// Named text IDs shared by registration and the cold escape census.
const TEXT_SPLIT: u32 = crate::function::text::Method::Split.id();
const TEXT_REPLACE: u32 = crate::function::text::Method::Replace.id();
const TEXT_STARTS_WITH: u32 = crate::function::text::Method::StartsWith.id();
const TEXT_ENDS_WITH: u32 = crate::function::text::Method::EndsWith.id();
const TEXT_CONTAINS: u32 = crate::function::text::Method::Contains.id();
pub(crate) const DEBUG_LINES: u32 = FIRST_INTRINSIC_ID + 0x66;
const TEXT_TRIM: u32 = crate::function::text::Method::Trim.id();
const PIPELINE_CHARS: u32 = crate::function::pipeline::Method::Chars.id();
const PIPELINE_UNWRAP: u32 = crate::function::pipeline::Method::Unwrap.id();
const PIPELINE_SKIP: u32 = crate::function::pipeline::Method::Skip.id();
const PIPELINE_TAKE: u32 = crate::function::pipeline::Method::Take.id();
const PIPELINE_COUNT: u32 = crate::function::pipeline::Method::Count.id();
const PIPELINE_NEXT: u32 = crate::function::pipeline::Method::Next.id();
const PIPELINE_COLLECT_VEC: u32 = crate::function::pipeline::Method::CollectVec.id();
const PIPELINE_COLLECT_STRING: u32 = crate::function::pipeline::Method::CollectString.id();
const PIPELINE_CHILD: u32 = FIRST_INTRINSIC_ID + 0x78;
const PIPELINE_SKIP_REMAINING: u32 = FIRST_INTRINSIC_ID + 0x79;
const PIPELINE_TAKE_NEXT: u32 = FIRST_INTRINSIC_ID + 0x7a;
const PIPELINE_APPEND: u32 = FIRST_INTRINSIC_ID + 0x7b;
use crate::function::variant::Operation as VariantOp;
// Separate from the full dynamic host descriptor range.
pub(super) const PACK_I64: u32 = FIRST_INTRINSIC_ID + 0x2000;
const _: () = assert!(FIRST_HOST + MAX_HOST_DESCRIPTORS as u32 <= PACK_I64);
pub(super) const PACK_F64: u32 = PACK_I64 + 1;
pub(super) const PACK_BOOL: u32 = PACK_I64 + 2;
pub(super) const UNPACK_ARRAY: u32 = PACK_I64 + 3;
pub(super) const ARRAY_LEN: u32 = PACK_I64 + 4;
pub(super) const ARRAY_INDEX: u32 = PACK_I64 + 5;
pub(super) const PACK_CHUNK: u32 = PACK_I64 + 6;
// The packed call dispatcher covers PACK_I64 through UNPACK_CHUNK.
pub(super) const FILLED_ARRAY: u32 = PACK_I64 + 7;
pub(super) const FILL_CHUNK: u32 = PACK_I64 + 8;
pub(super) const UNPACK_CHUNK: u32 = PACK_I64 + 9;
pub(super) const ARRAY_SET: u32 = PACK_I64 + 10;
pub(super) const ARRAY_SUM: u32 = PACK_I64 + 11;
pub(super) const ARRAY_DOT: u32 = PACK_I64 + 12;
pub(super) const ITER_KIND: u32 = ARRAY_DOT + 1;
pub(super) const ITER_ZIP: u32 = ITER_KIND + 1;
pub(super) const ITER_FIRST: u32 = ITER_ZIP + 1;
pub(super) const ITER_LAST: u32 = ITER_FIRST + 9;

const CERTIFIED_INTRINSICS: &[CertifiedIntrinsic] = &[
	CertifiedIntrinsic {
		id: OWN_CALLBACK,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: QUALIFIED_CMP,
		arity: 3,
	},
	CertifiedIntrinsic {
		id: HOST_FUNCTION_CREATE,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: VariantOp::Readable.id(),
		arity: 1,
	},
	CertifiedIntrinsic {
		id: VariantOp::CheckCallback.id(),
		arity: 2,
	},
	CertifiedIntrinsic {
		id: VariantOp::CheckReturn.id(),
		arity: 1,
	},
	CertifiedIntrinsic {
		id: PRINT_RAW,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: VARIANT_SUCCESS,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: MATCH_VARIANT,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: crate::function::numeric::Call::MethodAbs.id(),
		arity: 1,
	},
	CertifiedIntrinsic {
		id: crate::function::numeric::Call::MethodRound.id(),
		arity: 1,
	},
	CertifiedIntrinsic {
		id: crate::function::numeric::Call::MethodPowf.id(),
		arity: 2,
	},
	CertifiedIntrinsic {
		id: crate::function::numeric::Call::F64Abs.id(),
		arity: 1,
	},
	CertifiedIntrinsic {
		id: crate::function::numeric::Call::F64Round.id(),
		arity: 1,
	},
	CertifiedIntrinsic {
		id: crate::function::numeric::Call::F64Powf.id(),
		arity: 2,
	},
	CertifiedIntrinsic {
		id: crate::function::numeric::Call::I64Abs.id(),
		arity: 1,
	},
	CertifiedIntrinsic {
		id: crate::function::numeric::Call::ProtocolCmp.id(),
		arity: 2,
	},
	CertifiedIntrinsic {
		id: METHOD_CMP,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: SORT_BEGIN,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: SORT_LEN,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: SORT_LOAD,
		arity: 3,
	},
	CertifiedIntrinsic {
		id: SORT_VALUE,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: SORT_STORE,
		arity: 4,
	},
	CertifiedIntrinsic {
		id: SORT_COMMIT,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: SORT_ORDERING,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: ANY_READY,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: CLOSURE_CREATE,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: CAPTURE_TAKE,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: RANGE_FROM,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: RANGE_FULL,
		arity: 0,
	},
	CertifiedIntrinsic {
		id: RANGE_INCLUSIVE,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: RANGE_TO_INCLUSIVE,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: RANGE_TO,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: OBJECT_HAS_FIELD,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: ITER_METHOD,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: NEXT_METHOD,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: INSTANCE_METHOD,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: TEXT_SPLIT,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: TEXT_REPLACE,
		arity: 3,
	},
	CertifiedIntrinsic {
		id: TEXT_STARTS_WITH,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: TEXT_ENDS_WITH,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: TEXT_CONTAINS,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: TEXT_TRIM,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: PIPELINE_CHARS,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: PIPELINE_UNWRAP,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: PIPELINE_SKIP,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: PIPELINE_TAKE,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: PIPELINE_COUNT,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: PIPELINE_NEXT,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: PIPELINE_COLLECT_VEC,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: PIPELINE_COLLECT_STRING,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: PIPELINE_CHILD,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: PIPELINE_SKIP_REMAINING,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: PIPELINE_TAKE_NEXT,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: PIPELINE_APPEND,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: ANY_TYPE_OF,
		arity: 2,
	},
	CertifiedIntrinsic {
		id: ANY_TYPE_NAME,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: crate::function::variant::Method::Unwrap.id(),
		arity: crate::function::variant::Method::Unwrap.arity(),
	},
	CertifiedIntrinsic {
		id: crate::function::variant::Method::Expect.id(),
		arity: crate::function::variant::Method::Expect.arity(),
	},
	CertifiedIntrinsic {
		id: crate::function::variant::Method::IsSome.id(),
		arity: crate::function::variant::Method::IsSome.arity(),
	},
	CertifiedIntrinsic {
		id: crate::function::variant::Method::IsNone.id(),
		arity: crate::function::variant::Method::IsNone.arity(),
	},
	CertifiedIntrinsic {
		id: crate::function::variant::Method::IsOk.id(),
		arity: crate::function::variant::Method::IsOk.arity(),
	},
	CertifiedIntrinsic {
		id: crate::function::variant::Method::IsErr.id(),
		arity: crate::function::variant::Method::IsErr.arity(),
	},
	CertifiedIntrinsic {
		id: crate::function::object::Method::Get.id(),
		arity: crate::function::object::Method::Get.arity(),
	},
	CertifiedIntrinsic {
		id: crate::function::object::Method::ContainsKey.id(),
		arity: crate::function::object::Method::ContainsKey.arity(),
	},
	CertifiedIntrinsic {
		id: crate::function::object::Method::Insert.id(),
		arity: crate::function::object::Method::Insert.arity(),
	},
	CertifiedIntrinsic {
		id: crate::function::object::Method::Remove.id(),
		arity: crate::function::object::Method::Remove.arity(),
	},
	CertifiedIntrinsic {
		id: crate::function::object::Method::IsEmpty.id(),
		arity: crate::function::object::Method::IsEmpty.arity(),
	},
	CertifiedIntrinsic {
		id: crate::function::object::Method::VecGet.id(),
		arity: 2,
	},
	CertifiedIntrinsic {
		id: crate::function::object::Method::TupleGet.id(),
		arity: 2,
	},
	CertifiedIntrinsic {
		id: crate::function::object::Method::StringGet.id(),
		arity: 2,
	},
	CertifiedIntrinsic {
		id: VEC_RESIZE,
		arity: 3,
	},
	CertifiedIntrinsic {
		id: VEC_NEW,
		arity: 0,
	},
	CertifiedIntrinsic {
		id: VEC_WITH_CAPACITY,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: GENERATOR_COMPLETE,
		arity: 0,
	},
	CertifiedIntrinsic {
		id: STRING_INTO_LOCAL_BYTES,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: MATCH_LITERAL_BYTES,
		arity: 1,
	},
	CertifiedIntrinsic {
		id: BIND_LITERAL_BYTES,
		arity: 0,
	},
];
pub(crate) const ANY_TYPE_OF: u32 = 0x8000_007c;
pub(crate) const ANY_TYPE_NAME: u32 = 0x8000_007d;

// Fixed calls, including the shared collection adapters, need their
// certificate on every invocation. Index the same definitions once at
// compile time. A hole still goes through the other provider families.
const FIXED_COUNT: usize = (FIRST_HOST - FIRST_INTRINSIC_ID) as usize;
static FIXED_ARITIES: [Option<u32>; FIXED_COUNT] = {
	let mut arities = [None; FIXED_COUNT];
	let mut i = 0;
	while i < CERTIFIED_INTRINSICS.len() {
		let entry = CERTIFIED_INTRINSICS[i];
		let index = (entry.id - FIRST_INTRINSIC_ID) as usize;
		assert!(arities[index].is_none());
		arities[index] = Some(entry.arity);
		i += 1;
	}
	arities
};

/// The debug handler consumes the complete, bounds-checked argument slice.
fn call_certificate(id: u32) -> Option<CertifiedIntrinsic> {
	if id == DEBUG_LINES {
		return Some(CertifiedIntrinsic {
			id,
			arity: u32::MAX,
		});
	}
	if let Some(&Some(arity)) = FIXED_ARITIES.get(id.wrapping_sub(FIRST_INTRINSIC_ID) as usize) {
		return Some(CertifiedIntrinsic { id, arity });
	}
	certified_intrinsic(&[], id)
}

impl CertifiedIntrinsic {
	fn accepts(self, len: u32) -> bool {
		self.arity == u32::MAX || self.arity == len
	}
}

fn certified_intrinsic(table: &[CertifiedIntrinsic], id: u32) -> Option<CertifiedIntrinsic> {
	if !reserved_intrinsic_id(id) {
		return None;
	}
	table
		.iter()
		.find(|entry| entry.id == id)
		.copied()
		.or_else(|| {
			crate::function::string_builder::Operation::from_id(id).map(|op| CertifiedIntrinsic {
				id,
				arity: op.arity(),
			})
		})
		.or_else(|| number_intrinsic(id))
		.or_else(|| {
			crate::function::text::parse::Target::from_id(id)
				.map(|_| CertifiedIntrinsic { id, arity: 1 })
		})
		.or_else(|| terminal_intrinsic(id))
		.or(match id {
			ITER_FIRST..=ITER_LAST => Some(CertifiedIntrinsic {
				id,
				arity: id - ITER_FIRST + 1,
			}),
			PACK_I64..=ARRAY_LEN | ARRAY_SUM | ITER_KIND => {
				Some(CertifiedIntrinsic { id, arity: 1 })
			}
			ARRAY_INDEX | PACK_CHUNK | UNPACK_CHUNK | FILLED_ARRAY | ARRAY_DOT | ITER_ZIP => {
				Some(CertifiedIntrinsic { id, arity: 2 })
			}
			ARRAY_SET | FILL_CHUNK => Some(CertifiedIntrinsic { id, arity: 3 }),
			_ => None,
		})
}

/// The C17d iterator terminal intrinsics.
#[cold]
fn terminal_intrinsic(id: u32) -> Option<CertifiedIntrinsic> {
	let intrinsic = crate::function::iter_terminal::Intrinsic::from_id(id)?;
	Some(CertifiedIntrinsic {
		id,
		arity: intrinsic.arity(),
	})
}

/// The arity of a text function with an ID outside the first range.
pub(crate) fn later_text_intrinsic(id: u32) -> Option<u32> {
	use crate::function::text::{
		parse::Target, Method, HOLD_FUNCTION, SPLITS_BY_FUNCTION, SPLIT_AT_CHAR, SPLIT_OPERAND,
	};
	if id <= ITER_LAST {
		return None;
	}
	match id {
		SPLITS_BY_FUNCTION => Some(2),
		HOLD_FUNCTION | SPLIT_AT_CHAR | SPLIT_OPERAND => Some(1),
		_ => Method::from_id(id)
			.map(Method::arity)
			.or_else(|| Target::from_id(id).map(|_| 1)),
	}
}

/// The arity of an operation of a held adapter.
pub(super) fn held_intrinsic(id: u32) -> Option<u32> {
	crate::function::held::Operation::from_id(id).map(|o| o.arity())
}

/// Certify numeric calls first. Only a numeric miss can reach the
/// collection mutations, keeping the shared certificate table unchanged.
#[cold]
#[inline(never)]
fn number_intrinsic(id: u32) -> Option<CertifiedIntrinsic> {
	use crate::function::number::{Method, Pair};
	let arity = match Pair::from_id(id) {
		Some(pair) => pair.method().arity(),
		None => match Method::from_dynamic_id(id) {
			Some(method) => method.arity(),
			None => match id {
				crate::function::methods::ByteFunction::FROM_UTF8_ID
				| crate::function::methods::ByteFunction::AS_BYTES_ID => 1,
				HOLD_VECTOR => 2,
				VEC_CAPACITY => 1,
				id if crate::function::packed::Operation::from_id(id).is_some() => {
					crate::function::packed::Operation::from_id(id)?.arity()
				}
				id if crate::function::collections::Operation::from_id(id).is_some() => {
					crate::function::collections::Operation::from_id(id)?.arity()
				}
				id if crate::function::library::Operation::from_id(id).is_some() => {
					crate::function::library::Operation::from_id(id)?.arity()
				}
				_ => match crate::function::object::Mutation::from_id(id) {
					Some(method) => method.arity(),
					None => match crate::function::methods::ByteMethod::from_id(id) {
						Some(method) => method.arity(),
						None => later_text_intrinsic(id).or_else(|| held_intrinsic(id))?,
					},
				},
			},
		},
	};
	Some(CertifiedIntrinsic { id, arity })
}

/// Sealed host descriptors and absence proofs are immutable in length.
pub struct Code {
	pub(super) byte_evidence: Option<crate::sync::Arc<crate::function::methods::ByteEvidence>>,
	produces_bytes: bool,
	callables: crate::alloc::Box<[(u32, HostCallable)]>,
	/// Process-unique, never 0 (the lowerer's "unstamped" marker), never
	/// reused: a function token names the program it indexes by this.
	id: u32,
	functions: Vec<Function>,
	hosts: crate::alloc::Box<[crate::function::host::HostBinding]>,
	/// Associated hashes proven to have no native function, sorted.
	absent: crate::alloc::Box<[crate::Hash]>,
	/// Script instance functions by associated hash, sorted by hash.
	methods: Vec<MethodEntry>,
}

/// Program identities. Exhaustion refuses `finish`; the counter never wraps.
static NEXT_CODE: AtomicU32 = AtomicU32::new(1);

pub(crate) fn allocate_code_id(counter: &AtomicU32) -> Result<u32> {
	counter
		.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
		.map_err(|_| invalid())
}

pub struct Builder {
	// Only file_operators::install records these private assignment helpers.
	// Their ids are needed until validation, never by the published Code.
	file_assignments: Vec<u32>,
	callables: Vec<(u32, HostCallable)>,
	functions: Vec<Function>,
	hosts: Vec<crate::function::host::HostBinding>,
	absent: Vec<crate::Hash>,
	/// The hashes in `absent`, so a repeated proof adds nothing.
	absent_seen: crate::hash::Map<()>,
	methods: Vec<MethodEntry>,
	/// The function id of each hash in `methods`.
	methods_seen: crate::hash::Map<u32>,
}

fn invalid() -> Error {
	Error::new(ErrorKind::InvalidCode, "validate code")
}

impl Default for Builder {
	fn default() -> Self {
		Self {
			file_assignments: Vec::new(),
			callables: Vec::new(),
			functions: Vec::new(),
			hosts: Vec::new(),
			absent: Vec::new(),
			absent_seen: crate::hash::Map::default(),
			methods: Vec::new(),
			methods_seen: crate::hash::Map::default(),
		}
	}
}

impl Builder {
	pub(crate) fn host(&mut self, binding: &crate::function::host::HostBinding) -> Result<u32> {
		if !binding.signature.valid() {
			return Err(invalid());
		}
		if let Some(index) = self.hosts.iter().position(|old| old.same(binding)) {
			return host_id(index);
		}
		let id = host_id(self.hosts.len())?;
		self.hosts.try_push(binding.clone())?;
		Ok(id)
	}
	pub fn push(&mut self, function: Function) -> Result<u32> {
		let id = ordinary_function_id(self.functions.len())?;
		self.functions.try_push(function)?;
		Ok(id)
	}

	#[cfg_attr(not(test), allow(dead_code))]
	pub fn finish(self) -> Result<Code> {
		// Byte producers need context evidence. Only the
		// lowering loop may publish a completely filled Array destination.
		for function in &self.functions {
			for pc in 0..function.len() {
				if matches!(
					function.operation(pc)?,
					Op::Call {
						function: PACK_I64
							..=ITER_LAST
								| BIND_LITERAL_BYTES
								| STRING_INTO_LOCAL_BYTES
								| MATCH_LITERAL_BYTES
								| crate::function::methods::ByteFunction::FROM_UTF8_ID
								| crate::function::methods::ByteFunction::AS_BYTES_ID,
						..
					}
				) {
					return Err(invalid());
				}
			}
		}
		let mut code = self.finish_validated(&nominal_valid)?;
		code.for_each_type_mut(&mut |_| {});
		Ok(code)
	}

	fn finish_validated(mut self, valid: &dyn Fn(Type) -> bool) -> Result<Code> {
		if self.functions.len() > FIRST_INTRINSIC_ID as usize {
			return Err(invalid());
		}
		self.seal_method_tables()?;
		let host_bytes = self
			.hosts
			.capacity()
			.checked_mul(core::mem::size_of::<crate::function::host::HostBinding>())
			.and_then(|n| {
				n.checked_add(
					self.callables
						.capacity()
						.checked_mul(core::mem::size_of::<(u32, HostCallable)>())?,
				)
			})
			.ok_or_else(invalid)?;
		let shared = host_bytes
			.checked_add(
				self.absent
					.capacity()
					.checked_mul(core::mem::size_of::<crate::Hash>())
					.ok_or_else(invalid)?,
			)
			.and_then(|n| {
				n.checked_add(
					self.methods
						.capacity()
						.checked_mul(core::mem::size_of::<MethodEntry>())?,
				)
			})
			.ok_or_else(invalid)?;
		if self.hosts.len() > MAX_HOST_DESCRIPTORS
			|| !self.hosts.iter().all(|host| host.signature.valid())
		{
			return Err(invalid());
		}
		// The program-wide tables count first, then each function in order, so the
		// refusal names the function whose code crosses the budget.
		let mut total = shared;
		for f in &self.functions {
			total = total
				.checked_add(f.bytes().ok_or_else(invalid)?)
				.ok_or_else(invalid)?;
			if total > MAX_CODE_BYTES {
				let mut error = Error::refused(Refusal::CodeLimit);
				error.location = f.locations.first().copied();
				return Err(error);
			}
		}

		// Stamp only unstamped (code 0) function literals; a literal that already
		// names a program is foreign and is rejected, never relabeled as local.
		let id = allocate_code_id(&NEXT_CODE)?;
		for f in &mut self.functions {
			for constant in &mut f.constants {
				if let Value::Function { code, .. } = constant {
					if *code != 0 {
						return Err(invalid());
					}
					*code = id;
				}
			}
		}

		for i in 0..self.functions.len() {
			validate_tuple_updates(&self.functions[i], &self)?;
			validate_operands(&self.functions[i], &self.functions, &self.hosts, id, valid)?;
			let f = &mut self.functions[i];
			f.code.first_mut().ok_or_else(invalid)?.charge();

			for pc in 0..f.code.len() {
				let mut targets = [None, None];
				successors(f, pc, &mut targets)?;

				for target in targets.into_iter().flatten() {
					if target <= pc {
						f.code[target].charge();
					}
				}
			}

			// Once every backward target is charged, uncharged paths only move
			// forward. A single DAG pass inserts a charge at a path's 257th op.
			let mut gap = Vec::try_with_capacity(f.code.len())?;
			gap.try_resize(f.code.len(), 0usize)?;

			for pc in 0..f.code.len() {
				let mut next = if f.code[pc].is_charged() {
					0
				} else {
					gap[pc].checked_add(1).ok_or_else(invalid)?
				};

				if next > MAX_GAP {
					f.code[pc].charge();
					next = 0;
				}

				let mut targets = [None, None];
				successors(f, pc, &mut targets)?;

				for target in targets.into_iter().flatten() {
					if target > pc && !f.code[target].is_charged() {
						gap[target] = gap[target].max(next);
					} else if target <= pc && !f.code[target].is_charged() {
						return Err(invalid());
					}
				}
			}
		}

		// Existing charge scratch has dropped before any decoded allocation.
		let entries = self
			.functions
			.iter()
			.try_fold(0usize, |n, f| n.checked_add(f.code.len()))
			.ok_or_else(invalid)?;
		let requested = entries
			.checked_mul(core::mem::size_of::<CachedInstruction>())
			.ok_or_else(invalid)?;
		let bound = (MAX_CODE_BYTES / core::mem::size_of::<Instruction>())
			.checked_mul(core::mem::size_of::<CachedInstruction>())
			.ok_or_else(invalid)?;
		// Unreachable after the unchanged encoded admission; retain a checked bound.
		if requested > bound {
			return Err(invalid());
		}

		for function in &mut self.functions {
			function.prepare_cache()?;
		}

		Ok(Code {
			byte_evidence: None,
			produces_bytes: false,
			callables: self.callables.try_into_boxed_slice()?,
			id,
			functions: self.functions,
			hosts: self.hosts.try_into_boxed_slice()?,
			absent: self.absent.try_into_boxed_slice()?,
			methods: self.methods,
		})
	}
}

/// A compile owns both its builder and provisional identities from first lowering
/// through publication. Neither field escapes, and no API pairs a Builder with a
/// separately supplied Staging. The public Builder seal remains strict.
#[derive(Default)]
pub(crate) struct CompileTransaction {
	/// Files may build byte strings. A session has no place for one.
	pub(super) files: bool,
	/// The arguments of a constant that is being evaluated, by their numbers.
	pub(super) constant: Option<Vec<crate::runtime::ConstValueBuf>>,
	/// Each `const fn` that ordinary code calls while it runs.
	pub(super) constant_functions: Vec<crate::Hash>,
	produces_bytes: bool,
	generators: Vec<generators::Step>,
	pub(super) callable_ids: crate::hash::Map<u32>,
	builder: Builder,
	staging: nominal::Staging,
	checked_absent: Vec<crate::Hash>,
	/// The dot names also cover optimized builtins that require absence
	/// evidence when the actual receiver turns out to be a native object.
	pub(super) file_names: crate::hash::Map<(bool, Location)>,
	/// Method names whose dispatch proof is recorded.
	checked_dynamic: Vec<crate::Hash>,
	checked_text: u16,
	checked_pipeline: u8,
	checked_variant: u8,
	checked_object: u8,
	checked_number: u128,
	checked_terminal: u16,
	checked_closure: u16,
	/// C17d terminals certified on the C17e iterators; bit 15 is `next`.
	checked_extended: u16,
	/// Calls that name a function, by callee id: the parameter count it must
	/// have and where it is called. Checked once every function is lowered.
	arities: Vec<(u32, u32, Location)>,
}

impl CompileTransaction {
	pub(super) fn register_callable(
		&mut self,
		hash: crate::Hash,
		id: u32,
		descriptor: HostCallable,
	) -> Result<()> {
		self.builder.callables.try_push((id, descriptor))?;
		self.callable_ids.try_insert(hash, id)?;
		Ok(())
	}
	pub(crate) fn host(&mut self, binding: &crate::function::host::HostBinding) -> Result<u32> {
		self.builder.host(binding)
	}
	#[cfg_attr(not(test), allow(dead_code))]
	pub(crate) fn stage(
		&mut self,
		hash: u64,
		name: core::fmt::Arguments<'_>,
	) -> Result<super::value::Nominal> {
		self.staging.stage(hash, name)
	}
	pub(super) fn stage_shape(
		&mut self,
		hash: u64,
		name: core::fmt::Arguments<'_>,
		shape: nominal::Shape,
	) -> Result<super::value::Nominal> {
		self.staging.stage_shape(hash, name, shape)
	}
	pub(super) fn stage_variant(
		&mut self,
		hash: u64,
		name: core::fmt::Arguments<'_>,
		shape: nominal::Shape,
		enum_hash: u64,
		ordinal: u32,
		fields: &[&str],
	) -> Result<super::value::Nominal> {
		self.staging
			.stage_variant_order(hash, name, shape, enum_hash, ordinal, fields)
	}

	pub(crate) fn push(&mut self, function: Function) -> Result<u32> {
		self.builder.push(function)
	}

	pub(crate) fn finish(self) -> Result<Code> {
		let mut code = self
			.builder
			.finish_validated(&|tag| tag.nominal().is_none_or(|n| self.staging.valid(n)))?;
		code.produces_bytes = self.produces_bytes;
		// All validation, decoded allocation, audit and remap allocation precede
		// global publication. No Result-returning operation follows publication.
		for f in &code.functions {
			for (pc, &cached) in f.cached.iter().enumerate() {
				f.audit_cached(pc, cached)?;
			}
		}
		let mut remap = self.staging.prepare_remap()?;
		self.staging.commit(&mut remap)?;
		code.for_each_type_mut(&mut |tag| {
			if let Type::Struct(n) | Type::Host(n) = tag {
				if n.0 & nominal::PROVISIONAL != 0 {
					*n = remap[(n.0 & !nominal::PROVISIONAL) as usize];
				}
			}
		});
		#[cfg(debug_assertions)]
		{
			code.for_each_type_mut(&mut |tag| {
				debug_assert!(tag
					.nominal()
					.is_none_or(|n| n.0 & nominal::PROVISIONAL == 0));
			});
			for f in &code.functions {
				for (pc, &cached) in f.cached.iter().enumerate() {
					debug_assert!(f.audit_cached(pc, cached).is_ok());
				}
			}
		}
		Ok(code)
	}
}

impl Code {
	pub(super) fn host_callable(&self, id: u32) -> Option<HostCallable> {
		let i = self
			.callables
			.binary_search_by_key(&id, |&(function, _)| function)
			.ok()?;
		Some(self.callables[i].1)
	}
	/// Encoded instructions reference these pools. Only the eager decoded cache
	/// duplicates tags; native region caches are built later, during invocation.
	/// After remapping type pools, finish descriptor-bound variant call selectors.
	fn for_each_type_mut(&mut self, f: &mut dyn FnMut(&mut Type)) {
		for function in &mut self.functions {
			for tag in &mut function.types {
				f(tag);
			}
			for value in &mut function.constants {
				if let Value::Type(tag) = value {
					f(tag);
				}
			}
			for (pc, cached) in function.cached.iter_mut().enumerate() {
				match &mut cached.op {
					Op::Record { tag, .. }
					| Op::List { tag, .. }
					| Op::Variant { tag, .. }
					| Op::Cast { tag, .. }
					| Op::Is { tag, .. } => f(tag),

					Op::Call {
						function: callee, ..
					} => {
						if let Some(index) = variant_test_type(*callee) {
							let Type::Struct(n) = function.types[index as usize] else {
								unreachable!("validated variant descriptor")
							};
							*callee = VARIANT_TEST_BASE | nominal::variant_id(n);
							function.code[pc].b = *callee;
						}
					}
					Op::Literal {
						value: Value::Type(tag),
						..
					} => f(tag),
					_ => (),
				}
			}
		}
	}
}

fn successors(f: &Function, pc: usize, out: &mut [Option<usize>; 2]) -> Result<()> {
	*out = successor_targets(&f.operation(pc)?, pc, f.len())?;
	Ok(())
}

impl Function {
	#[cfg(any(feature = "native-code", test))]
	pub(crate) fn cached_successors(&self, pc: usize) -> Result<[Option<usize>; 2]> {
		let instruction = self.cached_ref(pc).ok_or_else(invalid)?;
		successor_targets(&instruction.op, pc, self.len())
	}
}

fn successor_targets(op: &Op, pc: usize, len: usize) -> Result<[Option<usize>; 2]> {
	let targets = match *op {
		Op::Return { .. } | Op::Panic { .. } => [None, None],
		Op::IterNext { none, .. } => [
			Some(pc.checked_add(1).ok_or_else(invalid)?),
			Some(none as usize),
		],
		Op::Jump { target } => [Some(target as usize), None],
		Op::Branch { yes, no, .. } => [Some(yes as usize), Some(no as usize)],
		_ => [Some(pc.checked_add(1).ok_or_else(invalid)?), None],
	};

	if targets.iter().flatten().any(|n| *n >= len) {
		return Err(invalid());
	}

	Ok(targets)
}

// A compound tuple update is one uninterrupted lowering group. The literal
// between arithmetic and writeback preserves the pre-existing sparse fuel layout.
fn validate_tuple_updates(f: &Function, builder: &Builder) -> Result<()> {
	use Op::*;
	let op = |pc| f.operation(pc);
	// A checked file may dispatch the arithmetic through a generated
	// assignment helper. Other transparent functions (including binary
	// operators and index reads) cannot stand in for this instruction.
	let assignment = |pc| match op(pc)? {
		AssignBinary { out, lhs, rhs, .. } => Ok((out, lhs, rhs)),
		Call {
			out,
			function,
			args_start,
			args_len: 2,
		} if builder.file_assignments.contains(&function)
			&& builder
				.functions
				.get(function as usize)
				.is_some_and(Function::is_transparent_sort) =>
		{
			let Some(&[lhs, rhs, ..]) = f.args.get(args_start as usize..) else {
				return Err(invalid());
			};
			Ok((out, lhs, rhs))
		}
		_ => Err(invalid()),
	};
	let interior = |target: usize| -> Result<bool> {
		Ok(match op(target)? {
			TupleFieldGetMut { .. } | TupleFieldSetMut { .. } | FieldSetMut { .. } => true,
			AssignBinary { .. } | Call { .. } if target >= 1 => {
				matches!(
					op(target - 1)?,
					TupleFieldGetMut { .. } | FieldGetMut { .. }
				)
			}
			Literal { .. } if target >= 2 => matches!(op(target - 2)?, TupleFieldGetMut { .. }),
			_ => false,
		})
	};
	for pc in 0..f.code.len() {
		match op(pc)? {
			FieldGetMut { out, value, key } => {
				let (result, lhs, rhs) = assignment(pc + 1)?;
				let FieldSetMut {
					value: target,
					key: write_key,
					new,
				} = op(pc + 2)?
				else {
					return Err(invalid());
				};
				// In p.n -= p the receiver is also the RHS. Only the
				// field temporary is overwritten before writeback.
				if out == value
					|| out == rhs
					|| result != out
					|| lhs != out
					|| target != value
					|| f.strings.get(write_key as usize) != f.strings.get(key as usize)
					|| new != out
				{
					return Err(invalid());
				}
			}
			FieldSetMut { .. } => {
				if pc < 2 || !matches!(op(pc - 2)?, FieldGetMut { .. }) {
					return Err(invalid());
				}
			}
			TupleFieldGetMut { out, value, index } => {
				if pc == 0 || out == value || out == index {
					return Err(invalid());
				}
				let Literal {
					out: read_index,
					value: read_literal,
				} = op(pc - 1)?
				else {
					return Err(invalid());
				};
				let (result, lhs, rhs) = assignment(pc + 1)?;
				let Literal {
					out: write_index,
					value: write_literal,
				} = op(pc + 2)?
				else {
					return Err(invalid());
				};
				let TupleFieldSetMut {
					value: target,
					index: write_slot,
					new,
				} = op(pc + 3)?
				else {
					return Err(invalid());
				};
				if index != read_index
					|| read_literal != write_literal
					|| !matches!(read_literal, Value::I64(n) if n>=0)
					|| result != out
					|| lhs != out
					|| rhs == out
					|| target != value
					|| new != out
					|| write_slot != write_index
					|| write_index == value
					|| write_index == out
					|| write_index == rhs
				{
					return Err(invalid());
				}
			}
			TupleFieldSetMut { .. } => {
				if pc < 3 || !matches!(op(pc - 3)?, TupleFieldGetMut { .. }) {
					return Err(invalid());
				}
			}
			Jump { target } => {
				if interior(target as usize)? {
					return Err(invalid());
				}
			}
			Branch { yes, no, .. } => {
				if interior(yes as usize)? || interior(no as usize)? {
					return Err(invalid());
				}
			}
			IterNext { none, .. } if interior(none as usize)? => {
				return Err(invalid());
			}
			_ => (),
		}
	}
	Ok(())
}

// Locate and validate a suffix, then exclude it from every executable argument range.
fn template_args_prefix(f: &Function) -> Result<usize> {
	use super::format_spec::{Spec, WORDS};
	let mut prefix = f.args.len();
	for instruction in &f.code {
		if let Op::Template {
			args_start,
			args_len,
			..
		} = f.decode(*instruction)?
		{
			if args_len % 2 != 0 || args_len > 8192 {
				return Err(invalid());
			}
			let end = args_start.checked_add(args_len).ok_or_else(invalid)?;
			let parts = f
				.args
				.get(args_start as usize..end as usize)
				.ok_or_else(invalid)?;
			for pair in parts.as_chunks::<2>().0 {
				if pair[1] >= 2 {
					prefix = prefix.min(pair[1].checked_sub(2).ok_or_else(invalid)? as usize);
				}
			}
		}
	}
	if prefix > f.args.len() || !(f.args.len() - prefix).is_multiple_of(WORDS) {
		return Err(invalid());
	}
	for record in f.args[prefix..].as_chunks::<WORDS>().0 {
		Spec::from_words(record)?;
	}
	for instruction in &f.code {
		if let Op::Template {
			args_start,
			args_len,
			..
		} = f.decode(*instruction)?
		{
			let end = args_start.checked_add(args_len).ok_or_else(invalid)? as usize;
			if end > prefix {
				return Err(invalid());
			}
			for pair in f.args[args_start as usize..end].as_chunks::<2>().0 {
				if pair[1] >= 2 {
					let offset = (pair[1] - 2) as usize;
					if offset < prefix
						|| !(offset - prefix).is_multiple_of(WORDS)
						|| offset
							.checked_add(WORDS)
							.is_none_or(|end| end > f.args.len())
					{
						return Err(invalid());
					}
				}
			}
		}
	}
	Ok(prefix)
}

// D21-derived validation logic preserved during extraction: argument tables hold fixed pairs.
#[allow(clippy::chunks_exact_to_as_chunks)]
fn validate_operands(
	f: &Function,
	functions: &[Function],
	hosts: &[crate::function::host::HostBinding],
	code_id: u32,
	valid: &dyn Fn(Type) -> bool,
) -> Result<()> {
	let mut sites = f.iter_sites.iter();
	let mut next_args = 0;
	for (pc, instruction) in f.code.iter().enumerate() {
		if let Op::Call {
			function,
			args_start,
			args_len,
			..
		} = f.decode(*instruction)?
		{
			if (ITER_FIRST..=ITER_LAST).contains(&function) {
				let site = sites.next().ok_or_else(invalid)?;
				if site.pc as usize != pc
					|| site.start != args_start
					|| args_start < next_args
					|| !instruction.is_charged()
					|| !site.valid(*f.locations.get(pc).ok_or_else(invalid)?, args_len)
				{
					return Err(invalid());
				}
				next_args = args_start.checked_add(args_len).ok_or_else(invalid)?;
			} else if matches!(function, ITER_KIND | ITER_ZIP) && instruction.is_charged() {
				return Err(invalid());
			}
		}
	}
	if sites.next().is_some() {
		return Err(invalid());
	}
	let args_prefix = template_args_prefix(f)?;
	// Every tag operand (Is, Cast, Record, List, Variant) is drawn from this
	// pool, so one pass checks every Struct nominal the function names.
	if !f
		.types
		.iter()
		.all(|&tag| tag.iterator_name().is_none() && valid(tag))
	{
		return Err(invalid());
	}

	for instruction in &f.code {
		let slot = |n: u32| if n < f.slots { Ok(()) } else { Err(invalid()) };
		let args = |start: u32, len: u32| -> Result<&[u32]> {
			let end = (start as usize)
				.checked_add(len as usize)
				.ok_or_else(invalid)?;
			if end > args_prefix {
				return Err(invalid());
			}
			let values = f.args.get(start as usize..end).ok_or_else(invalid)?;

			for &v in values {
				slot(v)?;
			}

			Ok(values)
		};

		match f.decode(*instruction)? {
			Op::Template {
				out,
				args_start,
				args_len,
			} => {
				slot(out)?;
				if args_len % 2 != 0 || args_len > 8192 {
					return Err(invalid());
				}

				let end = args_start.checked_add(args_len).ok_or_else(invalid)?;
				if end as usize > args_prefix {
					return Err(invalid());
				}
				let parts = f
					.args
					.get(args_start as usize..end as usize)
					.ok_or_else(invalid)?;
				for pair in parts.chunks_exact(2) {
					slot(pair[0])?;
					super::format_spec::load(&f.args, pair[1])?;
				}
			}

			Op::Print { value } => slot(value)?,
			Op::String { out, text } => {
				slot(out)?;
				if text as usize >= f.strings.len() {
					return Err(invalid());
				}
			}

			Op::Literal { out, value } => {
				slot(out)?;
				match value {
					Value::Heap(_) => return Err(invalid()),
					Value::Function { code, id }
						if code != code_id || id as usize >= functions.len() =>
					{
						return Err(invalid());
					}
					Value::Type(Type::Iterator) => return Err(invalid()),
					Value::Type(tag) if tag.iterator_name().is_some() => (),
					Value::Type(tag) if !valid(tag) => return Err(invalid()),
					_ => (),
				}
			}

			Op::Variant { out, payload, .. } => {
				slot(out)?;
				if let Some(value) = payload {
					slot(value)?;
				}
			}

			Op::Try { out, value } => {
				slot(out)?;
				slot(value)?;
			}

			Op::IterStart { out, value }
			| Op::Clone { out, value, .. }
			| Op::StringFrom { out, value }
			| Op::Copy { out, value }
			| Op::Unary { out, value, .. }
			| Op::Cast { out, value, .. }
			| Op::Is { out, value, .. }
			| Op::Len { out, value } => {
				slot(out)?;
				slot(value)?;
			}

			Op::Release { value }
			| Op::Return { value }
			| Op::Drop { value }
			| Op::Panic { value } => {
				slot(value)?;
			}

			Op::Range { out, start, end } => {
				slot(out)?;
				slot(start)?;
				slot(end)?;
			}

			Op::IterNext { out, iterator, .. } => {
				slot(out)?;
				slot(iterator)?;
			}

			Op::AssignBinary { out, lhs, rhs, .. } | Op::Binary { out, lhs, rhs, .. } => {
				slot(out)?;
				slot(lhs)?;
				slot(rhs)?;
			}

			Op::Record {
				out,
				tag,
				args_start,
				args_len,
			} => {
				slot(out)?;
				if !matches!(tag, Type::Object | Type::Struct(_)) || args_len % 2 != 0 {
					return Err(invalid());
				}

				let end = args_start.checked_add(args_len).ok_or_else(invalid)?;
				if end as usize > args_prefix {
					return Err(invalid());
				}
				let entries = f
					.args
					.get(args_start as usize..end as usize)
					.ok_or_else(invalid)?;
				for (i, pair) in entries.chunks_exact(2).enumerate() {
					let key = f.strings.get(pair[0] as usize).ok_or_else(invalid)?;
					slot(pair[1])?;

					if entries[..i * 2]
						.chunks_exact(2)
						.any(|prior| f.strings[prior[0] as usize] == *key)
					{
						return Err(invalid());
					}
				}
			}

			Op::Field { out, value, key } | Op::FieldGetMut { out, value, key } => {
				slot(out)?;
				slot(value)?;
				f.strings.get(key as usize).ok_or_else(invalid)?;
			}

			Op::SetField { value, key, new } | Op::FieldSetMut { value, key, new } => {
				slot(value)?;
				slot(new)?;
				f.strings.get(key as usize).ok_or_else(invalid)?;
			}

			Op::Get { out, value, index }
			| Op::TupleField { out, value, index }
			| Op::TupleFieldGetMut { out, value, index } => {
				slot(out)?;
				slot(value)?;
				slot(index)?;
			}

			Op::Set { value, index, new }
			| Op::SetTupleField { value, index, new }
			| Op::TupleFieldSetMut { value, index, new } => {
				slot(value)?;
				slot(index)?;
				slot(new)?;
			}

			Op::Push { value, new } => {
				slot(value)?;
				slot(new)?;
			}
			Op::Branch { condition, .. } => slot(condition)?,
			Op::Jump { .. } => (),
			Op::CallValue {
				out,
				value,
				args_start,
				args_len,
			} => {
				slot(out)?;
				slot(value)?;
				args(args_start, args_len)?;
			}

			Op::Call {
				out,
				function,
				args_start,
				args_len,
			} => {
				slot(out)?;
				if let Some(index) = variant_test_type(function) {
					if args_len != 1 || f.variant_test_tag(index).is_none() {
						return Err(invalid());
					}
				} else if let Some(identity) = variant_test_id(function) {
					if args_len != 1 || !f.types.iter().any(|tag| matches!(tag, Type::Struct(n) if n.0 & nominal::PROVISIONAL == 0 && nominal::variant_id(*n) == identity)) {
						return Err(invalid());
					}
				} else if let Some(callee) = functions.get(function as usize) {
					if args_len != callee.parameters {
						return Err(invalid());
					}
				} else {
					let valid = if let Some(host) = host_binding(hosts, function) {
						host.signature.valid() && args_len == u32::from(host.signature.arity)
					} else {
						if function == BIND_LITERAL_BYTES {
							literal_bytes_descriptor(&f.args[..args_prefix], args_start, args_len)?;
						} else if function == MATCH_LITERAL_BYTES {
							byte_pattern_descriptor(&f.args[..args_prefix], args_start, args_len)?;
						}
						call_certificate(function).is_some_and(|cert| cert.accepts(args_len))
					};
					if !valid {
						return Err(invalid());
					}
				}

				args(args_start, args_len)?;
			}

			Op::List {
				out,
				tag,
				args_start,
				args_len,
			} => {
				slot(out)?;
				if !matches!(tag, Type::Vec | Type::Tuple | Type::Struct(_)) {
					return Err(invalid());
				}

				args(args_start, args_len)?;
			}
		}
	}

	for pc in 0..f.code.len() {
		successors(f, pc, &mut [None, None])?;
	}

	Ok(())
}

/// A `Struct` tag must name an interned nominal; other tags carry no index.
#[cfg_attr(not(test), allow(dead_code))]
fn nominal_valid(tag: Type) -> bool {
	tag.nominal().is_none_or(nominal::contains)
}

impl Code {
	/// The program identity every function literal of this code carries.
	pub fn id(&self) -> u32 {
		self.id
	}

	/// Number of functions, for construction inspection listings.
	#[cfg_attr(not(test), allow(dead_code))]
	pub fn functions(&self) -> usize {
		self.functions.len()
	}

	pub fn function(&self, id: u32) -> Option<&Function> {
		self.functions.get(id as usize)
	}

	pub(crate) fn intrinsic(&self, id: u32) -> Option<CertifiedIntrinsic> {
		if let Some(host) = self.host(id) {
			return Some(CertifiedIntrinsic {
				id,
				arity: u32::from(host.signature.arity),
			});
		}
		call_certificate(id)
	}
	pub(crate) fn host(&self, id: u32) -> Option<&crate::function::host::HostBinding> {
		host_binding(&self.hosts, id)
	}

	/// Immutable inputs for the cold entry boundary's equivalent host validation.
	pub(crate) fn host_validation_parts(&self) -> (&[crate::function::host::HostBinding], bool) {
		(&self.hosts, !self.absent.is_empty())
	}
	/// Lets each call of the host and each print fail at [`EFFECT_LOCATION`]
	/// instead. The code then needs no host.
	pub(super) fn stop_at_effects(&mut self) -> Result<()> {
		for (id, function) in self.functions.iter_mut().enumerate() {
			// Dispatch prints for `dbg` as a value, its body does not.
			let debug = self
				.callables
				.iter()
				.any(|(callable, host)| *callable as usize == id && host.variadic_debug);
			for (pc, cached) in function.cached.iter_mut().enumerate() {
				let value = match cached.op {
					Op::Print { value } => value,
					Op::Call { out, function, .. }
						if matches!(function, PRINT_RAW | DEBUG_LINES)
							|| host_binding(&self.hosts, function).is_some() =>
					{
						out
					}
					Op::Return { value } if debug => value,
					_ => continue,
				};
				cached.op = Op::Panic { value };
				let instruction = function.code.get_mut(pc).ok_or_else(invalid)?;
				*instruction = Instruction {
					opcode: PANIC | instruction.opcode & INSTRUCTION_FLAGS,
					a: value,
					b: 0,
					c: 0,
				};
				*function.locations.get_mut(pc).ok_or_else(invalid)? = EFFECT_LOCATION;
			}
		}
		self.hosts = crate::alloc::Box::default();
		Ok(())
	}

	// Preparation shares these checks with the compatibility entry. Keep that
	// sharing from adding a call boundary to the ordinary invocation path.
	#[inline(always)]
	pub(crate) fn validate_hosts(
		&self,
		runtime: Option<&crate::runtime::RuntimeContext>,
	) -> Result<()> {
		for binding in self.hosts.iter() {
			let actual = runtime
				.and_then(|runtime| runtime.function(&binding.hash))
				.ok_or_else(invalid)?;
			if !binding.signature.valid() || !binding.handler.same_allocation(actual) {
				return Err(invalid());
			}
		}
		if !self.absent.is_empty() {
			self.validate_absence(runtime)?;
		}
		Ok(())
	}
}

fn binary_code(code: u32) -> Result<Binary> {
	use Binary::*;
	Ok(match code {
		0 => Add,
		1 => Sub,
		2 => Mul,
		3 => Div,
		4 => Rem,
		5 => Eq,
		6 => Ne,
		7 => Lt,
		8 => Le,
		9 => Gt,
		10 => Ge,
		11 => BitAnd,
		12 => BitOr,
		13 => BitXor,
		14 => Shl,
		15 => Shr,
		_ => return Err(invalid()),
	})
}

fn same_tag(a: Type, b: Type) -> bool {
	match (a, b) {
		(Type::Struct(a), Type::Struct(b)) | (Type::Host(a), Type::Host(b)) => a.0 == b.0,
		_ => a == b,
	}
}

fn same_op(a: Op, b: Op) -> bool {
	match a {
		Op::Template {
			out: a_out,
			args_start: a_args_start,
			args_len: a_args_len,
		} => match b {
			Op::Template {
				out: b_out,
				args_start: b_args_start,
				args_len: b_args_len,
			} => a_out == b_out && a_args_start == b_args_start && a_args_len == b_args_len,
			_ => false,
		},

		Op::Print { value: a_value } => match b {
			Op::Print { value: b_value } => a_value == b_value,
			_ => false,
		},
		Op::TupleFieldGetMut { out, value, index } => {
			matches!(b, Op::TupleFieldGetMut { out: bo, value: bv, index: bi } if out==bo && value==bv && index==bi)
		}
		Op::TupleFieldSetMut { value, index, new } => {
			matches!(b, Op::TupleFieldSetMut { value: bv, index: bi, new: bn } if value==bv && index==bi && new==bn)
		}

		Op::TupleField {
			out: a_out,
			value: a_value,
			index: a_index,
		} => match b {
			Op::TupleField {
				out: b_out,
				value: b_value,
				index: b_index,
			} => a_out == b_out && a_value == b_value && a_index == b_index,
			_ => false,
		},
		Op::SetTupleField {
			value: a_value,
			index: a_index,
			new: a_new,
		} => match b {
			Op::SetTupleField {
				value: b_value,
				index: b_index,
				new: b_new,
			} => a_value == b_value && a_index == b_index && a_new == b_new,
			_ => false,
		},
		Op::Record {
			out: a_out,
			tag: a_tag,
			args_start: a_args_start,
			args_len: a_args_len,
		} => match b {
			Op::Record {
				out: b_out,
				tag: b_tag,
				args_start: b_args_start,
				args_len: b_args_len,
			} => {
				a_out == b_out
					&& same_tag(a_tag, b_tag)
					&& a_args_start == b_args_start
					&& a_args_len == b_args_len
			}

			_ => false,
		},
		Op::FieldGetMut { out, value, key } => {
			matches!(b, Op::FieldGetMut { out: bo, value: bv, key: bk } if out == bo && value == bv && key == bk)
		}
		Op::FieldSetMut { value, key, new } => {
			matches!(b, Op::FieldSetMut { value: bv, key: bk, new: bn } if value == bv && key == bk && new == bn)
		}
		Op::Field {
			out: a_out,
			value: a_value,
			key: a_key,
		} => match b {
			Op::Field {
				out: b_out,
				value: b_value,
				key: b_key,
			} => a_out == b_out && a_value == b_value && a_key == b_key,
			_ => false,
		},
		Op::SetField {
			value: a_value,
			key: a_key,
			new: a_new,
		} => match b {
			Op::SetField {
				value: b_value,
				key: b_key,
				new: b_new,
			} => a_value == b_value && a_key == b_key && a_new == b_new,
			_ => false,
		},
		Op::Variant {
			out: a_out,
			tag: a_tag,
			success: a_success,
			payload: a_payload,
		} => match b {
			Op::Variant {
				out: b_out,
				tag: b_tag,
				success: b_success,
				payload: b_payload,
			} => {
				a_out == b_out
					&& same_tag(a_tag, b_tag)
					&& a_success == b_success
					&& a_payload == b_payload
			}

			_ => false,
		},
		Op::Try {
			out: a_out,
			value: a_value,
		} => match b {
			Op::Try {
				out: b_out,
				value: b_value,
			} => a_out == b_out && a_value == b_value,
			_ => false,
		},
		Op::CallValue {
			out: a_out,
			value: a_value,
			args_start: a_args_start,
			args_len: a_args_len,
		} => match b {
			Op::CallValue {
				out: b_out,
				value: b_value,
				args_start: b_args_start,
				args_len: b_args_len,
			} => {
				a_out == b_out
					&& a_value == b_value
					&& a_args_start == b_args_start
					&& a_args_len == b_args_len
			}

			_ => false,
		},
		Op::Range {
			out: a_out,
			start: a_start,
			end: a_end,
		} => match b {
			Op::Range {
				out: b_out,
				start: b_start,
				end: b_end,
			} => a_out == b_out && a_start == b_start && a_end == b_end,
			_ => false,
		},
		Op::IterStart {
			out: a_out,
			value: a_value,
		} => match b {
			Op::IterStart {
				out: b_out,
				value: b_value,
			} => a_out == b_out && a_value == b_value,
			_ => false,
		},
		Op::IterNext {
			out: a_out,
			iterator: a_iterator,
			none: a_none,
		} => match b {
			Op::IterNext {
				out: b_out,
				iterator: b_iterator,
				none: b_none,
			} => a_out == b_out && a_iterator == b_iterator && a_none == b_none,
			_ => false,
		},
		Op::String {
			out: a_out,
			text: a_text,
		} => match b {
			Op::String {
				out: b_out,
				text: b_text,
			} => a_out == b_out && a_text == b_text,
			_ => false,
		},
		Op::Clone {
			out: a_out,
			value: a_value,
			mode: a_mode,
		} => match b {
			Op::Clone {
				out: b_out,
				value: b_value,
				mode: b_mode,
			} => a_out == b_out && a_value == b_value && a_mode == b_mode,
			_ => false,
		},
		Op::AssignBinary {
			out: a_out,
			op: a_op,
			lhs: a_lhs,
			rhs: a_rhs,
		} => match b {
			Op::AssignBinary {
				out: b_out,
				op: b_op,
				lhs: b_lhs,
				rhs: b_rhs,
			} => a_out == b_out && a_op == b_op && a_lhs == b_lhs && a_rhs == b_rhs,
			_ => false,
		},
		Op::Literal {
			out: a_out,
			value: a_value,
		} => match b {
			Op::Literal {
				out: b_out,
				value: b_value,
			} => a_out == b_out && same_literal(a_value, b_value),
			_ => false,
		},
		Op::Copy {
			out: a_out,
			value: a_value,
		} => match b {
			Op::Copy {
				out: b_out,
				value: b_value,
			} => a_out == b_out && a_value == b_value,
			_ => false,
		},

		Op::Release { value: a_value } => match b {
			Op::Release { value: b_value } => a_value == b_value,
			_ => false,
		},
		Op::Unary {
			out: a_out,
			op: a_op,
			value: a_value,
		} => match b {
			Op::Unary {
				out: b_out,
				op: b_op,
				value: b_value,
			} => a_out == b_out && a_op == b_op && a_value == b_value,
			_ => false,
		},
		Op::Binary {
			out: a_out,
			op: a_op,
			lhs: a_lhs,
			rhs: a_rhs,
		} => match b {
			Op::Binary {
				out: b_out,
				op: b_op,
				lhs: b_lhs,
				rhs: b_rhs,
			} => a_out == b_out && a_op == b_op && a_lhs == b_lhs && a_rhs == b_rhs,
			_ => false,
		},
		Op::Cast {
			out: a_out,
			value: a_value,
			tag: a_tag,
		} => match b {
			Op::Cast {
				out: b_out,
				value: b_value,
				tag: b_tag,
			} => a_out == b_out && a_value == b_value && same_tag(a_tag, b_tag),
			_ => false,
		},
		Op::Is {
			out: a_out,
			value: a_value,
			tag: a_tag,
			negate: a_negate,
		} => match b {
			Op::Is {
				out: b_out,
				value: b_value,
				tag: b_tag,
				negate: b_negate,
			} => {
				a_out == b_out
					&& a_value == b_value
					&& same_tag(a_tag, b_tag)
					&& a_negate == b_negate
			}
			_ => false,
		},

		Op::Jump { target: a_target } => match b {
			Op::Jump { target: b_target } => a_target == b_target,
			_ => false,
		},
		Op::Branch {
			condition: a_condition,
			yes: a_yes,
			no: a_no,
		} => match b {
			Op::Branch {
				condition: b_condition,
				yes: b_yes,
				no: b_no,
			} => a_condition == b_condition && a_yes == b_yes && a_no == b_no,
			_ => false,
		},
		Op::Call {
			out: a_out,
			function: a_function,
			args_start: a_args_start,
			args_len: a_args_len,
		} => match b {
			Op::Call {
				out: b_out,
				function: b_function,
				args_start: b_args_start,
				args_len: b_args_len,
			} => {
				a_out == b_out
					&& a_function == b_function
					&& a_args_start == b_args_start
					&& a_args_len == b_args_len
			}

			_ => false,
		},

		Op::Return { value: a_value } => match b {
			Op::Return { value: b_value } => a_value == b_value,
			_ => false,
		},
		Op::List {
			out: a_out,
			tag: a_tag,
			args_start: a_args_start,
			args_len: a_args_len,
		} => match b {
			Op::List {
				out: b_out,
				tag: b_tag,
				args_start: b_args_start,
				args_len: b_args_len,
			} => {
				a_out == b_out
					&& same_tag(a_tag, b_tag)
					&& a_args_start == b_args_start
					&& a_args_len == b_args_len
			}

			_ => false,
		},
		Op::Get {
			out: a_out,
			value: a_value,
			index: a_index,
		} => match b {
			Op::Get {
				out: b_out,
				value: b_value,
				index: b_index,
			} => a_out == b_out && a_value == b_value && a_index == b_index,
			_ => false,
		},
		Op::Set {
			value: a_value,
			index: a_index,
			new: a_new,
		} => match b {
			Op::Set {
				value: b_value,
				index: b_index,
				new: b_new,
			} => a_value == b_value && a_index == b_index && a_new == b_new,
			_ => false,
		},
		Op::Len {
			out: a_out,
			value: a_value,
		} => match b {
			Op::Len {
				out: b_out,
				value: b_value,
			} => a_out == b_out && a_value == b_value,
			_ => false,
		},
		Op::Push {
			value: a_value,
			new: a_new,
		} => match b {
			Op::Push {
				value: b_value,
				new: b_new,
			} => a_value == b_value && a_new == b_new,
			_ => false,
		},

		Op::Panic { value } => matches!(b, Op::Panic { value: bv } if value == bv),
		Op::StringFrom { out, value } => {
			matches!(b, Op::StringFrom { out: bo, value: bv } if out == bo && value == bv)
		}
		Op::Drop { value: a_value } => match b {
			Op::Drop { value: b_value } => a_value == b_value,
			_ => false,
		},
	}
}

fn same_literal(a: Value, b: Value) -> bool {
	match (a, b) {
		(Value::F64(a), Value::F64(b)) => a.to_bits() == b.to_bits(),
		(Value::Type(a), Value::Type(b)) => same_tag(a, b),
		(a, b) => a == b,
	}
}

/// Requested live allocation footprint; excludes allocator metadata, RSS and caller inputs.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct CodeFootprint {
	pub original_buffers: usize,
	pub function_records: usize,
	pub cache_payload: usize,
	// Read only through `Debug` by the footprint inspection tests.
	#[allow(dead_code)]
	pub charge_scratch: usize,
	pub resident: usize,
	pub finish_peak: usize,
}

#[cfg_attr(not(test), allow(dead_code))]
fn footprint(functions: &Vec<Function>) -> Result<CodeFootprint> {
	let function_records = functions
		.capacity()
		.checked_mul(core::mem::size_of::<Function>())
		.ok_or_else(invalid)?;
	let mut original_buffers = 0usize;
	let mut cache_payload = 0usize;
	let mut charge_scratch = 0usize;

	for function in functions {
		original_buffers = original_buffers
			.checked_add(function.original_buffer_bytes()?)
			.ok_or_else(invalid)?;
		cache_payload = cache_payload
			.checked_add(function.cache_layout()?.2)
			.ok_or_else(invalid)?;
		charge_scratch = charge_scratch.max(
			function
				.code
				.len()
				.checked_mul(core::mem::size_of::<usize>())
				.ok_or_else(invalid)?,
		);
	}

	let original = original_buffers
		.checked_add(function_records)
		.ok_or_else(invalid)?;
	Ok(CodeFootprint {
		original_buffers,
		function_records,
		cache_payload,
		charge_scratch,
		resident: original.checked_add(cache_payload).ok_or_else(invalid)?,
		finish_peak: original
			.checked_add(cache_payload.max(charge_scratch))
			.ok_or_else(invalid)?,
	})
}

impl Code {
	#[cfg_attr(not(test), allow(dead_code))]
	pub fn footprint(&self) -> Result<CodeFootprint> {
		let mut footprint = footprint(&self.functions)?;
		let hosts = self
			.hosts
			.len()
			.checked_mul(core::mem::size_of::<crate::function::host::HostBinding>())
			.and_then(|n| {
				n.checked_add(
					self.callables
						.len()
						.checked_mul(core::mem::size_of::<(u32, HostCallable)>())?,
				)
			})
			.ok_or_else(invalid)?;
		let hosts = hosts
			.checked_add(
				self.absent
					.len()
					.checked_mul(core::mem::size_of::<crate::Hash>())
					.ok_or_else(invalid)?,
			)
			.and_then(|n| {
				n.checked_add(
					self.methods
						.capacity()
						.checked_mul(core::mem::size_of::<MethodEntry>())?,
				)
			})
			.ok_or_else(invalid)?;
		footprint.original_buffers = footprint
			.original_buffers
			.checked_add(hosts)
			.ok_or_else(invalid)?;
		footprint.resident = footprint.resident.checked_add(hosts).ok_or_else(invalid)?;
		footprint.finish_peak = footprint
			.finish_peak
			.checked_add(hosts)
			.ok_or_else(invalid)?;
		Ok(footprint)
	}

	/// Current layout sizes, for the prospective cache contract inspection.
	#[cfg_attr(not(test), allow(dead_code))]
	pub fn cache_type_layout() -> (usize, usize, usize) {
		(
			core::mem::size_of::<CachedInstruction>(),
			core::mem::align_of::<CachedInstruction>(),
			core::mem::size_of::<Function>(),
		)
	}
}

#[cfg(test)]
mod predecode_tests {
	use super::*;

	fn location() -> Location {
		Location {
			source: 1,
			revision: 1,
			start: 0,
			end: 1,
		}
	}

	fn builder() -> Builder {
		let mut builder = Builder::default();
		for _ in 0..2 {
			let mut f = Function::new(1, 0).unwrap();
			for _ in 0..127 {
				f.push(Op::Copy { out: 0, value: 0 }, location()).unwrap();
			}

			f.push(Op::Return { value: 0 }, location()).unwrap();
			builder.push(f).unwrap();
		}

		builder
	}

	#[test]
	fn cache_failure_at_first_and_second_buffer_cleans_up() {
		let one = 128 * core::mem::size_of::<CachedInstruction>();
		assert!(one > 128 * core::mem::size_of::<usize>());

		for budget in [one - 1, 2 * one - 1] {
			let builder = builder();
			let preexisting = footprint(&builder.functions).unwrap().resident;
			rune_alloc::limit::with(budget, || {
				assert_eq!(builder.finish().err().unwrap().kind, ErrorKind::Allocation);

				// The builder predates this limit. Its buffers are released here,
				// as is any cache allocated inside it; account both explicitly.
				assert_eq!(rune_alloc::limit::get(), budget + preexisting);
			})
			.call();
		}

		let code = builder().finish().unwrap();
		let accounting = code.footprint().unwrap();
		assert_eq!(accounting.cache_payload, 2 * one);
		assert_eq!(
			accounting.resident,
			accounting.original_buffers + accounting.function_records + 2 * one
		);
		assert_eq!(accounting.finish_peak, accounting.resident);

		for function in &code.functions {
			assert_eq!(function.cache_layout().unwrap(), (128, 128, one));
		}
	}

	#[test]
	fn cached_tokens_float_bits_and_charge_flags_match_and_mismatch_is_detected() {
		// `Iterator` stands for any iterator, and no value has it as its type.
		for (tag, named) in [(Type::Iterator, false), (Type::VecIter, true)] {
			let mut f = Function::new(1, 0).unwrap();
			f.push(
				Op::Literal {
					out: 0,
					value: Value::Type(tag),
				},
				location(),
			)
			.unwrap();
			f.push(Op::Return { value: 0 }, location()).unwrap();
			let mut builder = Builder::default();
			builder.push(f).unwrap();
			assert_eq!(builder.finish().is_ok(), named);
		}
		let mut f = Function::new(1, 0).unwrap();
		for value in [
			Value::Function { code: 0, id: 0 },
			Value::F64(f64::from_bits(0x7ff8000000000042)),
			Value::F64(-0.0),
		] {
			f.push(Op::Literal { out: 0, value }, location()).unwrap();
		}

		f.push(Op::Return { value: 0 }, location()).unwrap();
		let mut b = Builder::default();
		b.push(f).unwrap();
		let code = b.finish().unwrap();
		let f = code.function(0).unwrap();

		for pc in 0..f.len() {
			f.audit_cached(pc, f.cached(pc).unwrap()).unwrap();
		}

		assert!(
			matches!(f.cached(0).unwrap().op,Op::Literal {value:Value::Function {code:id,id:0},..} if id==code.id())
		);
		let mut bad = f.cached(0).unwrap();
		bad.charged = !bad.charged;
		assert_eq!(
			f.audit_cached(0, bad).unwrap_err().kind,
			ErrorKind::InvalidCode
		);
		let mut bad = f.cached(2).unwrap();
		bad.op = Op::Literal {
			out: 0,
			value: Value::F64(0.0),
		};

		assert_eq!(
			f.audit_cached(2, bad).unwrap_err().kind,
			ErrorKind::InvalidCode
		);
	}
}

#[cfg(test)]
pub(super) mod transaction_tests {
	use super::super::value::Nominal;
	use super::*;

	fn location() -> Location {
		Location {
			source: 0,
			revision: 0,
			start: 0,
			end: 1,
		}
	}

	fn function(tag: Type) -> Function {
		let mut f = Function::new(2, 0).unwrap();
		f.push(
			Op::Literal {
				out: 0,
				value: Value::Type(tag),
			},
			location(),
		)
		.unwrap();
		f.push(
			Op::Is {
				out: 1,
				value: 0,
				tag,
				negate: false,
			},
			location(),
		)
		.unwrap();
		f.push(Op::Return { value: 1 }, location()).unwrap();
		f
	}

	fn variant_fixture() -> Code {
		let mut tx = CompileTransaction::default();
		let a = tx
			.stage_variant(
				0xc15b5201,
				format_args!("C15bBound::A"),
				nominal::Shape::Empty,
				0xc15b5200,
				0,
				&[],
			)
			.unwrap();
		let b = tx
			.stage_variant(
				0xc15b5202,
				format_args!("C15bBound::B"),
				nominal::Shape::Empty,
				0xc15b5200,
				1,
				&[],
			)
			.unwrap();
		let twin = tx
			.stage_variant(
				0xc15b5201,
				format_args!("C15bBound::A"),
				nominal::Shape::Tuple(1),
				0xc15b5200,
				0,
				&[],
			)
			.unwrap();
		let mut f = Function::new(2, 1).unwrap();
		let callee = f.variant_test(Type::Struct(a)).unwrap();
		f.variant_test(Type::Struct(b)).unwrap();
		f.variant_test(Type::Struct(twin)).unwrap();
		let (args_start, args_len) = f.arguments(&[0]).unwrap();
		f.push(
			Op::Call {
				out: 1,
				function: callee,
				args_start,
				args_len,
			},
			location(),
		)
		.unwrap();
		f.push(Op::Return { value: 1 }, location()).unwrap();
		tx.push(f).unwrap();
		tx.finish().unwrap()
	}

	#[test]
	fn variant_call_binding_is_published_and_runs_without_a_script_frame() {
		use crate::execution::{
			execute::Executor,
			heap::{Limits, Store},
			value::Scalar,
		};
		let code = variant_fixture();
		let f = code.function(0).unwrap();
		let Op::Call {
			function: callee, ..
		} = f.cached[0].op
		else {
			panic!("call predicate")
		};
		let identity = variant_test_id(callee).unwrap();
		assert!(identity != 0 && variant_test_type(callee).is_none());
		assert_eq!(f.code[0].b, callee);
		assert!(
			code.intrinsic(callee).is_none(),
			"caller binding never widens the fixed global policy"
		);
		f.audit_cached(0, f.cached[0]).unwrap();
		assert_eq!(
			f.types[0], f.types[1],
			"both variants retain their parent enum type identity"
		);
		let mut store = Store::new(Limits::default()).unwrap();
		let a_value = store.list(f.types[0], &[]).unwrap();
		let a = store.export(a_value);
		let b_value = store.list(f.types[1], &[]).unwrap();
		let b = store.export(b_value);
		let one = store.root_i64(1);
		let twin_value = store.list(f.types[2], &[one.value]).unwrap();
		let twin = store.export(twin_value);
		let mut executor = Executor::with_limits(crate::execution::execute::ExecutorLimits {
			frames: 1,
			slots: 32,
		})
		.unwrap();
		for (root, expected) in [(&a, true), (&b, false), (&twin, true)] {
			let result = executor
				.invoke_code(&code, &mut store, 0, &[root], 1000)
				.unwrap();
			assert_eq!(
				store.root_scalar(&result).unwrap(),
				Some(Scalar::Bool(expected))
			);
			store.root_release(result).unwrap();
			assert!(executor.is_idle());
		}
		// The public builder resolves already-global descriptor operands too.
		let mut g = Function::new(2, 1).unwrap();
		let target = g.variant_test(f.types[0]).unwrap();
		let (args_start, args_len) = g.arguments(&[0]).unwrap();
		g.push(
			Op::Call {
				out: 1,
				function: target,
				args_start,
				args_len,
			},
			location(),
		)
		.unwrap();
		g.push(Op::Return { value: 1 }, location()).unwrap();
		let mut builder = Builder::default();
		builder.push(g).unwrap();
		let public = builder.finish().unwrap();
		assert!(
			matches!(public.function(0).unwrap().cached[0].op, Op::Call { function, .. } if function == callee)
		);
		let result = executor
			.invoke_code(&public, &mut store, 0, &[&a], 1000)
			.unwrap();
		assert_eq!(
			store.root_scalar(&result).unwrap(),
			Some(Scalar::Bool(true))
		);
		store.root_release(result).unwrap();
		for root in [a, b, twin, one] {
			store.root_release(root).unwrap();
		}
		assert_eq!(store.live_entries(), 0);
		store.close().unwrap();
	}

	#[test]
	fn variant_call_ids_require_caller_descriptors_and_slot_arguments() {
		let prepared = variant_fixture();
		let tag = prepared.function(0).unwrap().types[0];
		let Type::Struct(n) = tag else { unreachable!() };
		let identity = nominal::variant_id(n);
		for (callee, descriptors, values) in [
			(STAGED_VARIANT_TEST_BASE, &[][..], &[0][..]),
			(STAGED_VARIANT_TEST_BASE, &[Type::Vec][..], &[0][..]),
			(STAGED_VARIANT_TEST_BASE | 1, &[tag][..], &[0][..]),
			(VARIANT_TEST_BASE | identity, &[][..], &[0][..]),
			(VARIANT_TEST_BASE | identity, &[tag][..], &[][..]),
			(VARIANT_TEST_BASE | identity, &[tag][..], &[2][..]),
			(VARIANT_TEST_BASE | identity, &[tag][..], &[0, 0][..]),
		] {
			let mut f = Function::new(2, 1).unwrap();
			for &tag in descriptors {
				f.types.try_push(tag).unwrap();
			}
			let (args_start, args_len) = f.arguments(values).unwrap();
			f.push(
				Op::Call {
					out: 1,
					function: callee,
					args_start,
					args_len,
				},
				location(),
			)
			.unwrap();
			f.push(Op::Return { value: 1 }, location()).unwrap();
			let mut builder = Builder::default();
			builder.push(f).unwrap();
			assert_eq!(builder.finish().err().unwrap().kind, ErrorKind::InvalidCode);
		}
	}

	#[test]
	fn strict_seal_and_staged_range_checks() {
		let tag = Type::Struct(Nominal(nominal::PROVISIONAL));
		let mut public = Builder::default();
		public.push(function(tag)).unwrap();
		assert_eq!(public.finish().err().unwrap().kind, ErrorKind::InvalidCode);
		let mut tx = CompileTransaction::default();
		tx.stage(0xc001, format_args!("Local")).unwrap();
		tx.push(function(Type::Struct(Nominal(nominal::PROVISIONAL | 1))))
			.unwrap();
		assert_eq!(tx.finish().err().unwrap().kind, ErrorKind::InvalidCode);
	}

	#[test]
	fn remap_covers_pool_constants_and_eager_cache() {
		let mut tx = CompileTransaction::default();
		let n = tx.stage(0xc002, format_args!("Remapped")).unwrap();
		tx.push(function(Type::Struct(n))).unwrap();
		let mut code = tx.finish().unwrap();
		let mut visited = 0;
		code.for_each_type_mut(&mut |tag| {
			if let Some(n) = tag.nominal() {
				assert!(nominal::contains(n));
				visited += 1;
			}
		});
		assert_eq!(visited, 4, "pool, constant, cached literal, cached Is");
		for f in &code.functions {
			for (pc, &cached) in f.cached.iter().enumerate() {
				f.audit_cached(pc, cached).unwrap();
			}
		}
	}

	pub(crate) fn allocation_refusals_publish_nothing() {
		let mut tx = CompileTransaction::default();
		let tag = Type::Struct(tx.stage(0xc003, format_args!("FinishFailure")).unwrap());
		tx.push(function(tag)).unwrap();
		rune_alloc::limit::with(0, || {
			assert_eq!(tx.finish().err().unwrap().kind, ErrorKind::Allocation);
		})
		.call();
		assert_eq!(nominal::lookup(0xc003).unwrap(), None);
		// Empty code needs no cache allocation: the first allocation is remap.
		let mut tx = CompileTransaction::default();
		tx.stage(0xc004, format_args!("RemapFailure")).unwrap();
		rune_alloc::limit::with(0, || {
			assert_eq!(tx.finish().err().unwrap().kind, ErrorKind::Allocation);
		})
		.call();
		assert_eq!(nominal::lookup(0xc004).unwrap(), None);
	}
}

#[cfg(test)]
mod tuple_update_tests {
	use super::*;
	use crate::execution::{
		execute::Executor,
		heap::{Limits, Store},
	};
	fn location() -> Location {
		Location {
			source: 1,
			revision: 1,
			start: 0,
			end: 1,
		}
	}
	fn function(mutable: bool, filler: usize) -> Function {
		let mut f = Function::new(6, 1).unwrap();
		f.push(
			Op::Literal {
				out: 1,
				value: Value::I64(1),
			},
			location(),
		)
		.unwrap();
		for _ in 0..filler {
			f.push(Op::Copy { out: 5, value: 1 }, location()).unwrap();
		}
		f.push(
			Op::Literal {
				out: 2,
				value: Value::I64(0),
			},
			location(),
		)
		.unwrap();
		f.push(
			if mutable {
				Op::TupleFieldGetMut {
					out: 3,
					value: 0,
					index: 2,
				}
			} else {
				Op::TupleField {
					out: 3,
					value: 0,
					index: 2,
				}
			},
			location(),
		)
		.unwrap();
		f.push(
			Op::AssignBinary {
				out: 3,
				op: Binary::Add,
				lhs: 3,
				rhs: 1,
			},
			location(),
		)
		.unwrap();
		f.push(
			Op::Literal {
				out: 4,
				value: Value::I64(0),
			},
			location(),
		)
		.unwrap();
		f.push(
			if mutable {
				Op::TupleFieldSetMut {
					value: 0,
					index: 4,
					new: 3,
				}
			} else {
				Op::SetTupleField {
					value: 0,
					index: 4,
					new: 3,
				}
			},
			location(),
		)
		.unwrap();
		f.push(Op::Return { value: 0 }, location()).unwrap();
		f
	}
	fn code(f: Function) -> Result<Code> {
		let mut b = Builder::default();
		b.push(f)?;
		b.finish()
	}
	fn run(code: &Code, fuel: usize) -> (Option<Error>, Option<super::super::value::Scalar>) {
		let mut store = Store::new(Limits::default()).unwrap();
		let one = store.root_i64(1);
		let tuple = store.root_list(Type::Tuple, &[&one]).unwrap();
		let result = Executor::new()
			.unwrap()
			.invoke_code(code, &mut store, 0, &[&tuple], fuel);
		let error = match result {
			Ok(value) => {
				store.root_release(value).unwrap();
				None
			}
			Err(f) => Some(f.error),
		};
		let child = store.root_get(&tuple, 0).unwrap();
		let scalar = store.root_scalar(&child).unwrap();
		store.root_release(child).unwrap();
		store.root_release(tuple).unwrap();
		store.root_release(one).unwrap();
		assert_eq!(store.live_entries(), 0);
		(error, scalar)
	}
	#[test]
	fn tuple_update_layout_charge_flags_and_each_fuel_cut_match_the_old_lowering() {
		for filler in 250..261 {
			let old = code(function(false, filler)).unwrap();
			let new = code(function(true, filler)).unwrap();
			let a = old.function(0).unwrap();
			let b = new.function(0).unwrap();
			assert_eq!(a.code.len(), b.code.len());
			for (pc, (left, right)) in a.code.iter().zip(&b.code).enumerate() {
				assert_eq!(
					(left.a, left.b, left.c, left.is_charged()),
					(right.a, right.b, right.c, right.is_charged())
				);
				let op = match b.operation(pc).unwrap() {
					Op::TupleFieldGetMut { out, value, index } => {
						Op::TupleField { out, value, index }
					}
					Op::TupleFieldSetMut { value, index, new } => {
						Op::SetTupleField { value, index, new }
					}
					op => op,
				};
				assert!(same_op(a.operation(pc).unwrap(), op));
			}
			for fuel in 0..5 {
				assert_eq!(
					run(&old, fuel),
					run(&new, fuel),
					"filler {filler} fuel {fuel}"
				);
			}
		}
	}
	#[test]
	fn field_update_calls_require_assignment_identity_and_original_slots() {
		for named in [false, true] {
			let mut builder = Builder::default();
			let mut helper = Function::new(2, 2).unwrap();
			helper
				.push(Op::Return { value: 0 }, TRANSPARENT_SORT_LOCATION)
				.unwrap();
			let id = builder.push(helper).unwrap();
			let check = |b: &Builder, out, args: &[u32], transfer: Option<Op>| {
				let mut f = function(true, 0);
				if named {
					// Both groups have their arithmetic at pc 3. Named fields
					// have no index literal between arithmetic and writeback.
					let key = f.string("n").unwrap();
					f.patch(
						2,
						Op::FieldGetMut {
							out: 3,
							value: 0,
							key,
						},
					)
					.unwrap();
					f.patch(
						4,
						Op::FieldSetMut {
							value: 0,
							key,
							new: 3,
						},
					)
					.unwrap();
					f.patch(5, Op::Copy { out: 5, value: 1 }).unwrap();
				}
				let (args_start, args_len) = f.arguments(args).unwrap();
				f.patch(
					3,
					Op::Call {
						out,
						function: id,
						args_start,
						args_len,
					},
				)
				.unwrap();
				if let Some(op) = transfer {
					f.patch(0, op).unwrap();
				}
				validate_tuple_updates(&f, b)
			};

			// Binary and index helpers are also transparent two-argument calls.
			assert_eq!(check(&builder, 3, &[3, 1], None), Err(invalid()));
			builder.file_assignments.try_push(id).unwrap();
			check(&builder, 3, &[3, 1], None).unwrap();
			check(&builder, 3, &[3, 0], None).unwrap();
			let enter = Op::Branch {
				condition: 0,
				yes: if named { 2 } else { 1 },
				no: 6,
			};
			check(&builder, 3, &[3, 1], Some(enter)).unwrap();
			for transfer in [
				Op::Jump { target: 3 },
				Op::Branch {
					condition: 0,
					yes: 3,
					no: 1,
				},
				Op::Branch {
					condition: 0,
					yes: 1,
					no: 3,
				},
				Op::IterNext {
					out: 1,
					iterator: 0,
					none: 3,
				},
			] {
				assert_eq!(check(&builder, 3, &[3, 1], Some(transfer)), Err(invalid()));
			}
			assert_eq!(check(&builder, 2, &[3, 1], None), Err(invalid()));
			assert_eq!(check(&builder, 3, &[2, 1], None), Err(invalid()));
			assert_eq!(check(&builder, 3, &[3, 3], None), Err(invalid()));
			assert_eq!(check(&builder, 3, &[3], None), Err(invalid()));
			builder.functions[id as usize].locations[0] = location();
			assert_eq!(check(&builder, 3, &[3, 1], None), Err(invalid()));
		}
	}

	#[test]
	fn tuple_update_validation_refuses_jumps_into_the_group_or_unpaired_writeback() {
		for offset in 1..=4 {
			let mut f = function(true, 0);
			f.patch(0, Op::Jump { target: offset + 1 }).unwrap();
			assert_eq!(code(f).err().unwrap().kind, ErrorKind::InvalidCode);
		}
		let mut f = function(true, 0);
		f.patch(2, Op::Copy { out: 3, value: 0 }).unwrap();
		assert_eq!(code(f).err().unwrap().kind, ErrorKind::InvalidCode);
	}
}

#[cfg(test)]
mod successor_tests {
	use super::*;

	#[test]
	fn encoded_and_cached_successors_agree() {
		let mut f = Function::new(2, 1).unwrap();
		let ops = [
			Op::Copy { out: 1, value: 0 },
			Op::Branch {
				condition: 0,
				yes: 2,
				no: 4,
			},
			Op::IterNext {
				out: 1,
				iterator: 0,
				none: 5,
			},
			Op::Jump { target: 0 },
			Op::Panic { value: 1 },
			Op::Return { value: 1 },
			Op::Jump { target: 7 },
		];
		for op in ops {
			f.push(op, Location::default()).unwrap();
		}
		f.prepare_cache().unwrap();
		let expected = [
			Ok([Some(1), None]),
			Ok([Some(2), Some(4)]),
			Ok([Some(3), Some(5)]),
			Ok([Some(0), None]),
			Ok([None, None]),
			Ok([None, None]),
			Err(invalid()),
			Err(invalid()), // missing instruction
		];
		for (pc, expected) in expected.into_iter().enumerate() {
			let mut out = [None, None];
			assert_eq!(successors(&f, pc, &mut out).map(|()| out), expected);
			assert_eq!(f.cached_successors(pc), expected);
		}
		for op in [ops[0], ops[2]] {
			assert_eq!(
				successor_targets(&op, usize::MAX, usize::MAX),
				Err(invalid())
			);
		}
	}
}

#[cfg(test)]
mod named_update_validation_tests {
	use super::*;
	#[test]
	fn branches_cannot_enter_named_update_interior_or_skip_writeback() {
		let loc = Location {
			source: 0,
			revision: 0,
			start: 0,
			end: 1,
		};
		for target in [2, 3] {
			let mut f = Function::new(4, 1).unwrap();
			let key = f.string("x").unwrap();
			f.push(Op::Jump { target }, loc).unwrap();
			f.push(
				Op::FieldGetMut {
					out: 2,
					value: 0,
					key,
				},
				loc,
			)
			.unwrap();
			f.push(
				Op::AssignBinary {
					out: 2,
					lhs: 2,
					rhs: 1,
					op: Binary::Add,
				},
				loc,
			)
			.unwrap();
			f.push(
				Op::FieldSetMut {
					value: 0,
					key,
					new: 2,
				},
				loc,
			)
			.unwrap();
			f.push(Op::Return { value: 2 }, loc).unwrap();
			let mut b = Builder::default();
			b.push(f).unwrap();
			assert_eq!(b.finish().err().unwrap().kind, ErrorKind::InvalidCode);
		}
		for malformed in 0..4 {
			let mut f = Function::new(4, 1).unwrap();
			let key = f.string("x").unwrap();
			let other = f.string("y").unwrap();
			f.push(
				Op::FieldGetMut {
					out: 2,
					value: 0,
					key,
				},
				loc,
			)
			.unwrap();
			f.push(
				if malformed == 0 {
					Op::Copy { out: 2, value: 1 }
				} else {
					Op::AssignBinary {
						out: 2,
						lhs: 2,
						rhs: 1,
						op: Binary::Add,
					}
				},
				loc,
			)
			.unwrap();
			f.push(
				Op::FieldSetMut {
					value: if malformed == 1 { 3 } else { 0 },
					key: if malformed == 2 { other } else { key },
					new: if malformed == 3 { 1 } else { 2 },
				},
				loc,
			)
			.unwrap();
			f.push(Op::Return { value: 2 }, loc).unwrap();
			let mut b = Builder::default();
			b.push(f).unwrap();
			assert_eq!(b.finish().err().unwrap().kind, ErrorKind::InvalidCode);
		}
	}
}

#[cfg(test)]
mod clone_mode_tests {
	use super::*;
	#[test]
	fn invalid_encoded_clone_modes_are_rejected() {
		for mode in [2, 3, u32::MAX] {
			let mut f = Function::new(2, 1).unwrap();
			let loc = Location {
				source: 1,
				revision: 1,
				start: 0,
				end: 1,
			};
			f.push(
				Op::Clone {
					out: 1,
					value: 0,
					mode: CloneMode::Global,
				},
				loc,
			)
			.unwrap();
			f.push(Op::Return { value: 1 }, loc).unwrap();
			f.code[0].c = mode;
			assert_eq!(f.operation(0).err().unwrap().kind, ErrorKind::InvalidCode);
			let mut b = Builder::default();
			b.push(f).unwrap();
			assert_eq!(b.finish().err().unwrap().kind, ErrorKind::InvalidCode);
		}
	}
}

#[cfg(all(test, feature = "std", not(miri)))]
impl Function {
	pub(crate) fn emission_snapshot(&self) -> std::string::String {
		use std::fmt::Write;
		let mut text = std::format!(
			"slots={} parameters={}\nconstants={:?}\ntypes={:?}\nranges={:?}\nstrings={:?}\nargs={:?}\nlocations={:?}\n",
			self.slots,
			self.parameters,
			self.constants,
			self.types,
			self.ranges,
			self.strings,
			self.args,
			self.locations
		);
		for pc in 0..self.len() {
			writeln!(
				text,
				"{pc}: charged={} {:?}",
				self.code[pc].is_charged(),
				self.operation(pc).unwrap()
			)
			.unwrap();
		}
		text
	}
}

#[cfg(test)]
mod intrinsic_partition_tests {
	use super::*;
	#[test]
	fn collection_certificate_index_preserves_slots_and_holes() {
		for id in FIRST_INTRINSIC_ID..FIRST_HOST {
			let expected = if id == DEBUG_LINES {
				Some(u32::MAX)
			} else {
				certified_intrinsic(CERTIFIED_INTRINSICS, id).map(|entry| entry.arity)
			};
			assert_eq!(
				call_certificate(id).map(|entry| (entry.id, entry.arity)),
				expected.map(|arity| (id, arity))
			);
		}
	}

	#[test]
	fn iterator_steps_share_no_id_with_other_intrinsics() {
		use crate::function::{iter_terminal, number, numeric, object, string_builder, variant};
		for step in iter_terminal::Intrinsic::ALL {
			let id = step.id();
			assert!(id < FIRST_HOST);
			assert!(number_intrinsic(id).is_none());
			assert!(crate::function::text::parse::Target::from_id(id).is_none());
			assert_eq!(iter_terminal::Intrinsic::from_id(id), Some(step));
			assert_eq!(call_certificate(id).unwrap().arity, step.arity());
			assert!(!CERTIFIED_INTRINSICS.iter().any(|entry| entry.id == id));
			assert!(number::Pair::from_id(id).is_none());
			assert!(number::Method::from_dynamic_id(id).is_none());
			assert!(numeric::Call::from_id(id).is_none());
			assert!(object::Method::from_id(id).is_none());
			assert!(object::Mutation::from_id(id).is_none());
			assert!(string_builder::Operation::from_id(id).is_none());
			assert!(variant::Method::from_id(id).is_none());
			assert!(id < GENERATOR_COMPLETE);
		}
	}
	#[test]
	fn ordinary_id_partition_is_exact_without_large_allocation() {
		assert_eq!(
			ordinary_function_id(FIRST_INTRINSIC_ID as usize - 1).unwrap(),
			FIRST_INTRINSIC_ID - 1
		);
		assert_eq!(
			ordinary_function_id(FIRST_INTRINSIC_ID as usize)
				.unwrap_err()
				.kind,
			ErrorKind::InvalidCode
		);
		assert_eq!(
			ordinary_function_id(usize::MAX).unwrap_err().kind,
			ErrorKind::InvalidCode
		);
		assert!(!reserved_intrinsic_id(FIRST_INTRINSIC_ID - 1));
		assert!(reserved_intrinsic_id(FIRST_INTRINSIC_ID));
		// C11c adds the certified cold capture-take intrinsic to the prior 49; C17a
		// adds the six Option and Result methods and C17b the five Object methods.
		// C18b3c adds two Vec constructors and C17f adds resize.
		// C17c numeric intrinsics live outside this table.
		// 0337 adds Readable, CheckCallback and CheckReturn.
		// Five proof-only byte operations have no remaining certificate.
		assert_eq!(CERTIFIED_INTRINSICS.len(), 78);
		for offset in [0xf5, 0xf7, 0xf8, 0xfa, 0xfc] {
			assert!(call_certificate(FIRST_INTRINSIC_ID + offset).is_none());
		}
		assert!(certified_intrinsic(CERTIFIED_INTRINSICS, DEBUG_LINES).is_none());
		let debug = call_certificate(DEBUG_LINES).unwrap();
		for arity in [0, 1, 2, u32::MAX] {
			assert!(debug.accepts(arity));
		}
		for (offset, method) in crate::function::object::Mutation::ALL.iter().enumerate() {
			let (id, arity) = (method.id(), method.arity());
			assert_eq!(id, FIRST_INTRINSIC_ID + 0x99 + offset as u32);
			assert!(!CERTIFIED_INTRINSICS.iter().any(|entry| entry.id == id));
			assert_eq!(call_certificate(id).unwrap().arity, arity);
			assert_eq!(certified_intrinsic(&[], id).unwrap().arity, arity);
			assert!(crate::function::number::Pair::from_id(id).is_none());
			assert!(crate::function::number::Method::from_dynamic_id(id).is_none());
			assert!(crate::function::numeric::Call::from_id(id).is_none());
			assert!(crate::function::variant::Method::from_id(id).is_none());
			assert!(crate::function::object::Method::from_id(id).is_none());
			assert!(crate::function::string_builder::Operation::from_id(id).is_none());
			assert!(crate::function::iter_terminal::Intrinsic::from_id(id).is_none());
			assert!(crate::function::text::parse::Target::ALL
				.into_iter()
				.all(|target| target.id() != id));
		}
		assert_eq!(HOLD_VECTOR, FIRST_INTRINSIC_ID + 0x9e);
		assert!(!CERTIFIED_INTRINSICS.iter().any(|e| e.id == HOLD_VECTOR));
		assert_eq!(call_certificate(HOLD_VECTOR).unwrap().arity, 2);
		assert!(crate::function::object::Mutation::from_id(HOLD_VECTOR).is_none());
		assert!(crate::function::number::Method::from_dynamic_id(HOLD_VECTOR).is_none());
		assert_eq!(VEC_CAPACITY, FIRST_INTRINSIC_ID + 0x9f);
		assert!(!CERTIFIED_INTRINSICS.iter().any(|e| e.id == VEC_CAPACITY));
		assert_eq!(call_certificate(VEC_CAPACITY).unwrap().arity, 1);
		assert!(crate::function::object::Method::from_id(VEC_CAPACITY).is_none());
		assert_eq!(
			certified_intrinsic(CERTIFIED_INTRINSICS, VEC_RESIZE)
				.unwrap()
				.arity,
			3
		);
		assert_eq!(
			certified_intrinsic(CERTIFIED_INTRINSICS, VEC_NEW)
				.unwrap()
				.arity,
			0
		);
		assert_eq!(
			certified_intrinsic(CERTIFIED_INTRINSICS, VEC_WITH_CAPACITY)
				.unwrap()
				.arity,
			1
		);
		assert_eq!(
			certified_intrinsic(CERTIFIED_INTRINSICS, CAPTURE_TAKE)
				.unwrap()
				.arity,
			1
		);
		assert_eq!(
			certified_intrinsic(CERTIFIED_INTRINSICS, INSTANCE_METHOD)
				.unwrap()
				.arity,
			2
		);
		assert_eq!(
			certified_intrinsic(CERTIFIED_INTRINSICS, METHOD_CMP)
				.unwrap()
				.arity,
			2
		);
		for (id, arity) in [
			(MATCH_LITERAL_BYTES, 1),
			(BIND_LITERAL_BYTES, 0),
			(GENERATOR_COMPLETE, 0),
			(STRING_INTO_LOCAL_BYTES, 1),
			(PRINT_RAW, 1),
			(VARIANT_SUCCESS, 1),
			(VariantOp::Readable.id(), 1),
			(VariantOp::CheckCallback.id(), 2),
			(VariantOp::CheckReturn.id(), 1),
		] {
			let entry = certified_intrinsic(CERTIFIED_INTRINSICS, id).unwrap();
			assert_eq!((entry.id, entry.arity), (id, arity));
		}
		assert_ne!(PRINT_RAW, VARIANT_SUCCESS);
		for id in [0, FIRST_INTRINSIC_ID, VARIANT_SUCCESS + 1, u32::MAX] {
			assert!(certified_intrinsic(CERTIFIED_INTRINSICS, id).is_none());
		}
		// Lookup returns the first entry, so a reused id would shadow a certificate.
		for (i, entry) in CERTIFIED_INTRINSICS.iter().enumerate() {
			assert!(entry.id < FIRST_HOST);
			assert!(CERTIFIED_INTRINSICS[i + 1..]
				.iter()
				.all(|other| other.id != entry.id));
		}
	}

	#[test]
	fn number_intrinsics_are_disjoint_from_every_other_family() {
		use crate::function::number::{Method, Pair, PAIRS};
		let ids = PAIRS
			.iter()
			.map(|p| (p.id(), p.method().arity()))
			.chain(
				Method::ALL
					.iter()
					.filter_map(|m| Some((m.dynamic_id()?, m.arity()))),
			)
			.collect::<std::vec::Vec<_>>();
		assert_eq!(ids.len(), 91 + 61);
		for (i, &(id, arity)) in ids.iter().enumerate() {
			assert!(ids[i + 1..].iter().all(|(other, _)| *other != id));
			assert!(reserved_intrinsic_id(id) && !(FIRST_HOST..=ITER_LAST).contains(&id));
			assert!(CERTIFIED_INTRINSICS.iter().all(|entry| entry.id != id));
			assert_eq!(
				certified_intrinsic(CERTIFIED_INTRINSICS, id).unwrap().arity,
				arity
			);
			// The executor tries these families first.
			assert!(crate::function::variant::Method::from_id(id).is_none());
			assert!(crate::function::object::Method::from_id(id).is_none());
			assert!(crate::function::numeric::Call::from_id(id).is_none());
			for range in [
				SORT_BEGIN..=SORT_ORDERING,
				RANGE_FROM..=ANY_READY,
				0x8000_0060..=0x8000_007f,
			] {
				assert!(!range.contains(&id));
			}
			for fixed in [
				PRINT_RAW,
				VARIANT_SUCCESS,
				MATCH_VARIANT,
				CLOSURE_CREATE,
				CAPTURE_TAKE,
				INSTANCE_METHOD,
			] {
				assert_ne!(id, fixed);
			}
			assert_eq!(
				Pair::from_id(id).is_some(),
				Method::from_dynamic_id(id).is_none()
			);
		}
		assert!(certified_intrinsic(CERTIFIED_INTRINSICS, VARIANT_SUCCESS + 1).is_none());
		assert!(certified_intrinsic(CERTIFIED_INTRINSICS, PAIRS[90].id() + 1).is_none());
	}
}

#[cfg(test)]
mod template_metadata_tests {
	use super::*;

	fn location() -> Location {
		Location {
			source: 0,
			revision: 0,
			start: 0,
			end: 1,
		}
	}

	fn function() -> Function {
		let mut f = Function::new(128, 1).unwrap();
		f.string("key").unwrap();
		// Slot + descriptor pair precedes the six-word metadata suffix.
		f.arguments(&[0, 4, 0, ' ' as u32, 0, 12, 0, 0]).unwrap();
		f.push(
			Op::Template {
				out: 1,
				args_start: 0,
				args_len: 2,
			},
			location(),
		)
		.unwrap();
		f.push(Op::Return { value: 1 }, location()).unwrap();
		f
	}

	fn rejected(f: Function) {
		let mut b = Builder::default();
		b.push(f).unwrap();
		assert_eq!(b.finish().err().unwrap().kind, ErrorKind::InvalidCode);
	}

	#[test]
	fn complete_record_is_admitted_but_overlapping_executable_ranges_are_not() {
		let mut b = Builder::default();
		b.push(function()).unwrap();
		assert!(b.finish().is_ok());
		for op in [
			Op::Call {
				out: 1,
				function: 0,
				args_start: 2,
				args_len: 1,
			},
			Op::CallValue {
				out: 1,
				value: 0,
				args_start: 2,
				args_len: 1,
			},
			Op::List {
				out: 1,
				tag: Type::Vec,
				args_start: 2,
				args_len: 1,
			},
			Op::Record {
				out: 1,
				tag: Type::Object,
				args_start: 2,
				args_len: 2,
			},
			Op::Template {
				out: 1,
				args_start: 2,
				args_len: 2,
			},
		] {
			let mut f = function();
			f.patch(1, op).unwrap();
			f.push(Op::Return { value: 1 }, location()).unwrap();
			rejected(f);
		}
	}

	#[test]
	fn rejects_truncated_misaligned_and_out_of_range_metadata() {
		let mut f = function();
		f.args.pop();
		rejected(f);
		for descriptor in [5, 100, u32::MAX] {
			let mut f = function();
			f.args[1] = descriptor;
			rejected(f);
		}
		for (index, value) in [(2, 16), (3, 0xd800), (4, 3), (5, 65536), (6, 65537), (7, 6)] {
			let mut f = function();
			f.args[index] = value;
			rejected(f);
		}
	}

	#[test]
	fn function_local_suffix_offsets_survive_builder_composition() {
		let mut first = function();
		let mut second = Function::new(128, 1).unwrap();
		second
			.arguments(&[0, 0, 0, 6, 0, ' ' as u32, 0, 12, 0, 0])
			.unwrap();
		second
			.push(
				Op::Template {
					out: 1,
					args_start: 2,
					args_len: 2,
				},
				location(),
			)
			.unwrap();
		second.push(Op::Return { value: 1 }, location()).unwrap();
		assert_eq!(template_args_prefix(&first).unwrap(), 2);
		assert_eq!(template_args_prefix(&second).unwrap(), 4);
		first.args[1] = 0;
		first.args.truncate(2);
		assert_eq!(template_args_prefix(&first).unwrap(), 2);
		let mut b = Builder::default();
		b.push(first).unwrap();
		b.push(second).unwrap();
		assert!(b.finish().is_ok());
	}
}

#[cfg(test)]
mod template_lowering_tests {
	use super::*;
	use crate::{Context, Diagnostics, Source, Sources};

	fn compile(text: &str) -> super::super::frontend::Program {
		let context = Context::with_default_modules().unwrap();
		let mut sources = Sources::new();
		sources.insert(Source::memory(text).unwrap()).unwrap();
		super::super::frontend::compile(&mut sources, &context, &mut Diagnostics::new(), 7).unwrap()
	}

	#[test]
	#[cfg_attr(
		miri,
		ignore = "source compilation is covered by native tests; bounded Miri covers metadata and formatting helpers"
	)]
	fn lowering_appends_specs_after_later_call_list_and_record_args() {
		let program = compile(
			"fn id(x) { x } pub fn main() { let s=format!(\"{:>7}\", 1); let c=id(3); let v=[c]; let r=#{a:c}; s.len()+v[0]+r.a }",
		);
		let mut witnessed = false;
		for id in 0..program.code.functions() {
			let f = program.code.function(id as u32).unwrap();
			let prefix = template_args_prefix(f).unwrap();
			if prefix == f.args.len() {
				continue;
			}
			witnessed = true;
			assert_eq!(f.args.len() - prefix, 6);
			let mut kinds = [false; 3];
			for instruction in &f.code {
				match f.decode(*instruction).unwrap() {
					Op::Call {
						args_start,
						args_len,
						..
					} => {
						assert!((args_start + args_len) as usize <= prefix);
						kinds[0] = true;
					}
					Op::List {
						args_start,
						args_len,
						..
					} => {
						assert!((args_start + args_len) as usize <= prefix);
						kinds[1] = true;
					}
					Op::Record {
						args_start,
						args_len,
						..
					} => {
						assert!((args_start + args_len) as usize <= prefix);
						kinds[2] = true;
					}
					Op::Template {
						args_start,
						args_len,
						..
					} => {
						for pair in f.args[args_start as usize..(args_start + args_len) as usize]
							.as_chunks::<2>()
							.0
						{
							if pair[1] >= 2 {
								assert_eq!((pair[1] - 2) as usize, prefix);
							}
						}
					}
					_ => (),
				}
			}
			assert_eq!(kinds, [true; 3]);
		}
		assert!(witnessed);
	}

	#[test]
	#[cfg_attr(miri, ignore = "source compilation is covered by native tests")]
	fn nested_function_has_its_own_spec_fixups() {
		let program =
			compile("pub fn main() { fn nested() { format!(\"{:>7}\", 1).len() } nested() }");
		assert!((0..program.code.functions()).any(|id| {
			let f = program.code.function(id as u32).unwrap();
			template_args_prefix(f).unwrap() < f.args.len()
		}));
		for kind in ["x", "X", "b", "p"] {
			let program = compile(&std::format!(
				"pub fn main() {{ format!(\"{{:{kind}}}\", 1) }}"
			));
			let f = program.code.function(0).unwrap();
			assert!(template_args_prefix(f).unwrap() < f.args.len(), "{kind}");
		}
	}
}

#[cfg(all(test, target_pointer_width = "64"))]
mod template_layout_tests {
	use super::*;
	#[test]
	fn metadata_preserves_runtime_layouts() {
		let sizes = [
			core::mem::size_of::<Function>(),
			core::mem::size_of::<Code>(),
			core::mem::size_of::<Op>(),
			core::mem::size_of::<Instruction>(),
			core::mem::size_of::<CachedInstruction>(),
		];
		std::println!("C5 layouts Function/Code/Op/Instruction/CachedInstruction: {sizes:?}");
		// C13 adds one 24-byte absence-proof Vec to Code only; C18b1 adds the
		// 24-byte script method table.
		// ADR 0448 adds the private iterator descriptor vector.
		assert_eq!(sizes, [224, 112, 24, 16, 32]);
	}
}

#[cfg(test)]
pub(crate) fn sort_callback_depth_metadata(
	program: &super::frontend::Program,
) -> serde_json::Value {
	use serde_json::json;
	let main = program.function(crate::Hash::type_hash(["main"])).unwrap();
	let compare = program
		.function(crate::Hash::type_hash(["compare"]))
		.unwrap();
	let helper = program.function(crate::Hash::EMPTY).unwrap();
	let location = |id: u32| {
		let f = program.code.function(id).unwrap();
		let mut found = None;
		for pc in 0..f.instructions().len() {
			let op = f.operation(pc).unwrap();
			if matches!(op,Op::Call{function,..} if function==helper) {
				assert!(found.is_none());
				let at = f.locations[pc];
				found = Some(json!({"source":at.source,"start":at.start,"end":at.end}));
			}
		}
		found.unwrap()
	};
	json!({"main_id":main,"compare_id":compare,"helper_id":helper,"main_sort_site":location(main),"compare_sort_site":location(compare),"helper_transparent":program.code.function(helper).unwrap().is_transparent_sort(),"functions":(0..program.code.functions()).map(|id|{let f=program.code.function(id as u32).unwrap();json!({"id":id,"slots":f.slots,"parameters":f.parameters})}).collect::<std::vec::Vec<_>>()})
}

#[cfg(test)]
impl Code {
	/// Corrupt a sealed fixture only, to compare both entry validators' defenses.
	pub(crate) fn invalidate_host_signature_for_test(&mut self) {
		self.hosts
			.first_mut()
			.expect("fixture host binding")
			.signature
			.arity = 5;
	}
}

#[cfg(all(test, feature = "native-code"))]
impl Builder {
	/// Seal an otherwise validated fixture that already contains lowered Array calls.
	pub(crate) fn finish_packed_control(self) -> Result<Code> {
		self.finish_validated(&nominal_valid)
	}
}

#[cfg(all(test, feature = "native-code"))]
impl Function {
	pub(crate) fn charge_for_axpy_test(&mut self, pc: u32) -> Result<()> {
		self.charge_instruction(pc)
	}
}

#[cfg(all(test, feature = "native-code"))]
pub(crate) fn axpy_fixture_code(extra_charge: bool, coefficient: f64) -> (Code, [u32; 4]) {
	use super::arithmetic::Binary;
	use super::value::Value;
	let mut f = Function::new(11, 3).unwrap();
	let at = |pc| Location {
		source: 0,
		revision: 0,
		start: pc,
		end: pc + 1,
	};
	let emit = |f: &mut Function, op| {
		let at = at(f.len() as u32);
		f.push(op, at).unwrap()
	};
	let y = 0;
	let x = 1;
	let n = 2;
	let j = 3;
	let one = 4;
	let half = 5;
	let cond = 6;
	let lhs = 7;
	let rhs = 8;
	let updated = 9;
	let out = 10;
	for (out, value) in [
		(j, Value::I64(0)),
		(one, Value::I64(1)),
		(half, Value::F64(coefficient)),
		(out, Value::Unit),
	] {
		emit(&mut f, Op::Literal { out, value });
	}
	let header = emit(
		&mut f,
		Op::Binary {
			out: cond,
			op: Binary::Lt,
			lhs: j,
			rhs: n,
		},
	);
	let branch = emit(
		&mut f,
		Op::Branch {
			condition: cond,
			yes: header + 2,
			no: header + 2,
		},
	);
	for (out, owner) in [(lhs, y), (rhs, x)] {
		let (args_start, args_len) = f.arguments(&[owner, j]).unwrap();
		emit(
			&mut f,
			Op::Call {
				function: ARRAY_INDEX,
				args_start,
				args_len,
				out,
			},
		);
	}
	emit(
		&mut f,
		Op::Binary {
			out: updated,
			op: Binary::Mul,
			lhs: half,
			rhs,
		},
	);
	emit(
		&mut f,
		Op::Binary {
			out: updated,
			op: Binary::Add,
			lhs,
			rhs: updated,
		},
	);
	let (args_start, args_len) = f.arguments(&[y, j, updated]).unwrap();
	let store = emit(
		&mut f,
		Op::Call {
			function: ARRAY_SET,
			args_start,
			args_len,
			out,
		},
	);
	f.charge_instruction(store).unwrap();
	let after = emit(
		&mut f,
		Op::Binary {
			out: j,
			op: Binary::Add,
			lhs: j,
			rhs: one,
		},
	);
	if extra_charge {
		f.charge_instruction(after).unwrap();
	}
	emit(&mut f, Op::Jump { target: header });
	let done = emit(&mut f, Op::Return { value: j });
	f.patch(
		branch,
		Op::Branch {
			condition: cond,
			yes: header + 2,
			no: done,
		},
	)
	.unwrap();
	let mut b = Builder::default();
	b.push(f).unwrap();
	let code = b.finish_packed_control().unwrap();
	(code, [header, store, after, done])
}

#[cfg(test)]
#[test]
fn byte_adapter_ids_arity_and_code_budget() {
	use super::lower::native_method_function;
	use crate::function::methods::ByteMethod;
	for (index, arity) in [1, 1, 1, 1, 1, 2, 2, 2, 1].into_iter().enumerate() {
		let id = 0x8000_3000 + index as u32;
		assert_eq!(ByteMethod::from_id(id).unwrap().adapter(), Some(id));
		assert_eq!(
			certified_intrinsic(CERTIFIED_INTRINSICS, id).unwrap().arity,
			arity
		);
		assert!(CERTIFIED_INTRINSICS.iter().all(|entry| entry.id != id));
		assert!(crate::function::object::Method::from_id(id).is_none());
		assert!(crate::function::variant::Method::from_id(id).is_none());
		assert!(crate::function::numeric::Call::from_id(id).is_none());
		assert!(crate::function::number::Pair::from_id(id).is_none());
		assert!(terminal_intrinsic(id).is_none());
		let mut bad = Builder::default();
		bad.push(native_method_function(id, 3 - arity).unwrap())
			.unwrap();
		assert_eq!(bad.finish().err().unwrap().kind, ErrorKind::InvalidCode);
	}
	for id in [0x8000_2fff, 0x8000_3009] {
		assert!(certified_intrinsic(CERTIFIED_INTRINSICS, id).is_none());
	}
	for extra in [0, 1] {
		let mut builder = Builder::default();
		let mut function = native_method_function(0x8000_3000, 1).unwrap();
		let bytes = function.bytes().unwrap();
		assert_eq!(bytes, 92);
		function
			.string(&"a".repeat(MAX_CODE_BYTES - bytes + extra))
			.unwrap();
		assert_eq!(function.bytes(), Some(MAX_CODE_BYTES + extra));
		builder.push(function).unwrap();
		if extra == 0 {
			assert!(builder.finish().is_ok());
		} else {
			assert_eq!(
				builder.finish().err().unwrap().refusal,
				Some(Refusal::CodeLimit)
			);
		}
	}
}
