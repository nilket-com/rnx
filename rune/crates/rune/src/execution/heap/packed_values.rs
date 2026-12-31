//! Array iterators expose a consuming pipeline. The first two parts are
//! inputs (Unit for a missing right input). The remainder are callables.
//! Only a private terminal frame holds a pipeline with a visit in progress.
use super::super::error::{Detail, HostCause, MovedAccess, TypeName};
use super::*;
use crate::function::number::Operand;
use crate::function::packed::Operation;
use crate::modules::num::array::iterator::{ARGUMENT, LENGTH, RECEIVER, RESULT};
use crate::packed_array::{reduce, Element, Kind};
use crate::TypeHash;

pub(super) struct Visit {
	row: usize,
	len: usize,
	stage: usize,
	tree: reduce::Tree,
	lanes: [f64; 8],
	any: bool,
	collect: bool,
}

impl core::fmt::Debug for Visit {
	fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
		f.debug_struct("Visit")
			.field("row", &self.row)
			.field("len", &self.len)
			.field("stage", &self.stage)
			.finish_non_exhaustive()
	}
}

#[cold]
#[inline(never)]
fn invalid() -> Error {
	err(ErrorKind::InvalidCode)
}
#[cold]
#[inline(never)]
fn failure(reason: &'static str) -> Error {
	err(ErrorKind::Panic).with_detail(Detail::Reduction(reason))
}
fn handle(value: Value) -> Result<Handle> {
	match value {
		Value::Heap(h) => Ok(h),
		_ => Err(invalid()),
	}
}

impl Store {
	fn snapshot_value(&mut self, value: Value) -> Result<Value> {
		let state = match value {
			Value::Heap(h) => {
				let entry = self.entry(h)?;
				let payload = entry.payload.as_ref().ok_or_else(invalid)?;
				let exclusive = entry.readers == sorting::EXCLUSIVE;
				// A sort parks the elements of the vector that it writes.
				let moved = !exclusive && matches!(payload, Payload::Moved(_))
					|| (payload.is_utf8_error() && self.utf8_error_taken(h)?);
				crate::runtime::Snapshot::from_engine(
					if exclusive { 0 } else { entry.readers },
					exclusive,
					moved,
				)
			}
			Value::Function { .. } => crate::runtime::Snapshot::from_engine(0, false, false),
			_ => return self.variant(Type::Option, false, None),
		};
		let item = self.admit(Payload::Snapshot(state))?;
		let result = self.variant(Type::Option, true, Some(item));
		self.release(item)?;
		result
	}

	fn packed_parts(&self, value: Value) -> Result<&[Value]> {
		match self.payload(handle(value)?)? {
			Payload::Packed { parts, .. } if parts.len() >= 2 => Ok(parts),
			_ => Err(invalid()),
		}
	}

	fn packed_stage(&mut self, f: Value) -> Result<()> {
		let found = self.diagnostic_type(f).ok_or_else(invalid)?;
		if found != TypeName::Function {
			return Err(
				err(ErrorKind::Type).with_detail(Detail::NumericArgumentType {
					cause: HostCause::ExpectedType,
					arg: 1,
					expected: TypeName::Function,
					found,
				}),
			);
		}
		self.argument(f, 1, MovedAccess::Take)
	}

	fn packed_input(&self, value: Value, reason: &'static str) -> Result<usize> {
		self.array_owner(value)?
			.reduction_input(false)
			.map(|x| x.len())
			.map_err(|_| failure(reason))
	}

	fn packed_visit(&mut self, value: Value) -> Result<&mut Visit> {
		let Payload::Packed {
			visit: Some(visit), ..
		} = self.mutable(handle(value)?)?
		else {
			return Err(invalid());
		};
		Ok(visit)
	}

	/// Retain all edges of the successor before retiring the previous
	/// iterator. The input arrays themselves are never copied or taken.
	fn packed_next(&mut self, op: Operation, a: Value, b: Value) -> Result<Value> {
		use crate::modules::num::array::iterator::{OTHER, PAIR, PLAIN};
		use Operation::*;
		self.argument(a, 0, MovedAccess::Take)?;
		let input = self.packed_parts(a)?;
		let mut parts = Vec::try_with_capacity(input.len() + usize::from(op == Map))?;
		for &edge in input {
			parts.try_push(edge)?;
		}
		let mut right = None;
		let mut visit = None;
		match op {
			Map => {
				self.packed_stage(b)?;
				parts.try_push(b)?;
			}
			Zip => {
				if parts.len() != 2 || parts[1] != Value::Unit {
					return Err(failure(PLAIN));
				}
				let source = match self.diagnostic_type(b) {
					Some(TypeName::Array) => b,
					Some(TypeName::ArrayIter) => {
						// The native wrapper consumes the receiver before zip
						// takes its right input. An alias is already moved.
						if a == b {
							self.invalidate(a)?;
						}
						self.argument(b, 1, MovedAccess::Take)?;
						let other = self.packed_parts(b)?;
						if other.len() != 2 || other[1] != Value::Unit {
							return Err(failure(OTHER));
						}
						right = Some(b);
						other[0]
					}
					_ => return Err(failure(OTHER)),
				};
				if self.packed_input(source, ARGUMENT)? != self.array_owner(parts[0])?.len() {
					return Err(failure(LENGTH));
				}
				parts[1] = source;
			}
			StartSum | StartFilter | StartCollect => {
				if op == StartFilter {
					self.packed_stage(b)?;
				}
				if parts.len() == 2 && parts[1] != Value::Unit {
					return Err(failure(PAIR));
				}
				let len = self.packed_input(parts[0], RECEIVER)?;
				if parts[1] != Value::Unit && self.packed_input(parts[1], ARGUMENT)? != len {
					return Err(failure(LENGTH));
				}
				visit = Some(
					Box::try_new(Visit {
						row: 0,
						len,
						stage: 2,
						tree: reduce::Tree::new(),
						lanes: [-0.0; 8],
						any: false,
						collect: op == StartCollect,
					})
					.map_err(crate::alloc::Error::from)?,
				);
			}
			_ => return Err(invalid()),
		}
		let out = self.admit(Payload::Packed { parts, visit })?;
		let retired = self.invalidate(a).and_then(|_| match right {
			Some(v) => self.invalidate(v),
			None => Ok(()),
		});
		if let Err(e) = retired {
			self.release(out)?;
			return Err(e);
		}
		Ok(out)
	}

	fn packed_row(&mut self, value: Value) -> Result<Value> {
		let row = self.packed_visit(value)?.row;
		let parts = self.packed_parts(value)?;
		let read = |v| match self.array_owner(v)?.element(row) {
			Some(Element::F64(n)) => Ok(Value::F64(n)),
			_ => Err(invalid()),
		};
		let x = read(parts[0])?;
		if parts[1] == Value::Unit {
			return Ok(x);
		}
		let y = read(parts[1])?;
		self.list(Type::Tuple, &[x, y])
	}

	#[cold]
	#[inline(never)]
	pub(crate) fn packed_call(&mut self, op: Operation, args: [Value; 3]) -> Result<Value> {
		use Operation::*;
		let [a, b, c] = args;
		match op {
			I64ToF64 => self.convert_number(a, Operand::I64),
			U64ToF64 => self.convert_number(a, Operand::U64),
			F64ToI64 => self.convert_number(a, Operand::F64),
			Inspect => self.snapshot_value(a),
			Shared | Exclusive | Readable | Writable => {
				self.argument(a, 0, MovedAccess::Read)?;
				let Payload::Snapshot(state) = self.payload(handle(a)?)? else {
					return Err(invalid());
				};
				Ok(match op {
					Shared => Value::U64(state.shared() as u64),
					Exclusive => Value::Bool(state.is_exclusive()),
					Readable => Value::Bool(state.is_readable()),
					Writable => Value::Bool(state.is_writable()),
					_ => return Err(invalid()),
				})
			}
			OfType => {
				let id = super::super::nominal::lookup(crate::runtime::Type::HASH.into_inner())
					.map_err(|_| invalid())?
					.ok_or_else(invalid)?;
				Ok(Value::Type(Type::Struct(id)))
			}
			Iter => {
				let found = self.diagnostic_type(a).ok_or_else(invalid)?;
				if found != TypeName::Array {
					// Shared<T> extracts an Any object before checking its
					// native type. Inline and script-defined values lack one.
					let any = match a {
						Value::Heap(_) => !matches!(self.tag(a)?, Type::Struct(_)),
						Value::Function { .. } => true,
						_ => false,
					};
					return Err(err(ErrorKind::Type).with_detail(if any {
						Detail::NumericArgumentType {
							cause: HostCause::ExpectedType,
							arg: 0,
							expected: TypeName::Array,
							found,
						}
					} else {
						Detail::ExpectedAny { found, arg: 0 }
					}));
				}
				self.packed_input(a, RECEIVER)?;
				let mut parts = Vec::try_with_capacity(2)?;
				parts.try_push(a)?;
				parts.try_push(Value::Unit)?;
				self.admit(Payload::Packed { parts, visit: None })
			}
			Map | Zip | StartSum | StartFilter | StartCollect => self.packed_next(op, a, b),
			Left | Right => {
				let source = self.packed_parts(a)?[usize::from(op == Right)];
				if source == Value::Unit {
					return Ok(Value::Unit);
				}
				self.pipeline_admit(source, boxed_iterator::Kind::Hold, 0, true)
			}
			Output => {
				let n = self.packed_visit(a)?.len;
				let bytes = Kind::F64.bytes(n).ok_or_else(|| err(ErrorKind::Overflow))?;
				self.reserve_array(Kind::F64, n, bytes)
			}
			Append => {
				let Value::F64(n) = b else {
					return Err(failure(RESULT));
				};
				let Payload::Host {
					tag: Type::Array,
					value,
				} = self.mutable(handle(a)?)?
				else {
					return Err(invalid());
				};
				value
					.array_mut()?
					.append(Some(Element::F64(n)))
					.map_err(|_| invalid())?;
				Ok(Value::Unit)
			}
			More => {
				let state = self.packed_visit(a)?;
				Ok(Value::Bool(state.row < state.len))
			}
			Row => self.packed_row(a),
			Stage => {
				let index = self.packed_visit(a)?.stage;
				let Some(&f) = self.packed_parts(a)?.get(index) else {
					return Ok(Value::Unit);
				};
				self.packed_visit(a)?.stage += 1;
				self.retain(f)?;
				Ok(f)
			}
			Checked => match a {
				Value::F64(_) => Ok(a),
				_ => Err(failure(RESULT)),
			},
			Accept => {
				let Value::F64(n) = b else {
					return Err(failure(RESULT));
				};
				let Value::Bool(keep) = c else {
					return Err(failure("ArrayIter.sum_if predicate must return a bool"));
				};
				let state = self.packed_visit(a)?;
				if !state.collect && keep {
					state.any = true;
					state.lanes[state.row % 8] += n;
				}
				state.row += 1;
				state.stage = 2;
				if !state.collect && state.row.is_multiple_of(reduce::CHUNK) {
					state.tree.push(reduce::finish(state.lanes));
					state.lanes = [-0.0; 8];
				}
				Ok(Value::Unit)
			}
			Finish => {
				let state = self.packed_visit(a)?;
				if !state.any {
					return Ok(Value::F64(0.0));
				}
				if !state.row.is_multiple_of(reduce::CHUNK) {
					state.tree.push(reduce::finish(state.lanes));
				}
				let tree = core::mem::replace(&mut state.tree, reduce::Tree::new());
				Ok(Value::F64(tree.result()))
			}
		}
	}
}
