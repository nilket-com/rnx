//! Iterators that are values. An adapter that a program keeps is a cell whose
//! elements are made by a step function that is written here. No draw knows
//! about it while a body is lowered: [`answer_steps`] completes every draw of a
//! program that can hold such a cell, once all its functions are written.
use super::super::code::NativeBody;
use super::sorting::Assembler;
use super::*;
use crate::function::held::{provided, Method, Operation};
use crate::function::iter_terminal::{Closure, Intrinsic, Terminal};

/// Separates the hashes of written iterator functions from those of items.
const WRITTEN: u64 = 0x6865_6c64_5f73_7465;

/// The number of a generator among the kinds of `heap::boxed_iterator`.
const GENERATOR: u64 = 10;
/// The number of a future among them.
const FUTURE: u64 = 11;

/// The number of a stream among them.
const STREAM: u64 = 12;
/// The number of a split by a function among them.
const SPLIT: u64 = 13;

/// The sides of `Store::step_side`.
const SOURCE: u64 = 0;
const NEAR: u64 = 1;
const FAR: u64 = 2;

/// A written function with draws from iterators.
struct Written {
	a: Assembler,
	draws: Vec<(u32, u32, u32, usize)>,
}

impl Written {
	fn new(slots: u32, parameters: u32, labels: usize) -> Result<Self> {
		Ok(Self {
			a: Assembler::new(slots, parameters, labels)?,
			draws: Vec::new(),
		})
	}

	fn draw(&mut self, out: u32, iterator: u32, none: usize) -> Result<()> {
		let pc = self.a.f.len() as u32;
		self.a.emit(Op::IterNext {
			out,
			iterator,
			none: pc,
		})?;
		self.draws.try_push((pc, out, iterator, none))?;
		Ok(())
	}

	fn held(&mut self, out: u32, operation: Operation, args: &[u32]) -> Result<()> {
		self.a.call(out, operation.id(), args)
	}

	fn number(&mut self, out: u32, n: u64) -> Result<()> {
		self.a.emit(Op::Literal {
			out,
			value: Value::U64(n),
		})
	}

	fn invoke(&mut self, out: u32, function: u32, argument: u32) -> Result<()> {
		let (args_start, args_len) = self.a.f.arguments(&[argument])?;
		self.a.emit(Op::CallValue {
			out,
			value: function,
			args_start,
			args_len,
		})
	}

	fn is_unit(&mut self, out: u32, value: u32) -> Result<()> {
		self.a.emit(Op::Is {
			out,
			value,
			tag: Type::Unit,
			negate: false,
		})
	}

	fn option(&mut self, out: u32, payload: Option<u32>) -> Result<()> {
		self.a.emit(Op::Variant {
			out,
			tag: Type::Option,
			success: payload.is_some(),
			payload,
		})
	}

	fn finish(self) -> Result<Function> {
		let mut places = Vec::new();
		for &(pc, out, iterator, none) in &self.draws {
			let none = self.a.place(none)?;
			places.try_push((
				pc,
				Op::IterNext {
					out,
					iterator,
					none,
				},
			))?;
		}
		let mut f = self.a.finish()?;
		for (pc, op) in places {
			f.patch(pc, op)?;
		}
		Ok(f)
	}
}

/// The step function of an adapter: one element in the direction of the draw,
/// by the rules of the adapter. Slot 0 is the drawn iterator.
fn step(method: Method) -> Result<Function> {
	const CELL: u32 = 0;
	const GUARD: u32 = 1;
	const DONE: u32 = 2;
	const SIDE: u32 = 3;
	const PART: u32 = 4;
	const X: u32 = 5;
	const Y: u32 = 6;
	const T: u32 = 7;
	const END: usize = 0;
	const AGAIN: usize = 1;
	const OVER: usize = 2;
	const FOUND: usize = 3;
	const NEXT: usize = 4;
	const LAST: usize = 5;
	const SPENT: usize = 6;
	let mut w = Written::new(8, 1, 7)?;
	w.held(GUARD, Operation::Begin, &[CELL])?;
	let side = |w: &mut Written, side: u64| {
		w.number(SIDE, side)?;
		w.held(PART, Operation::Side, &[GUARD, SIDE])
	};
	// The guard ends before the caller draws again.
	let ready = |w: &mut Written, element: u32| {
		w.held(DONE, Operation::Ready, &[GUARD, element])?;
		w.a.emit(Op::Return { value: DONE })
	};
	// An iterator that ended is released, and what it borrows with it.
	let fuse = |w: &mut Written| {
		w.a.emit(Op::Release { value: PART })?;
		w.held(DONE, Operation::Put, &[GUARD, SIDE, DONE])
	};
	let unit = |w: &mut Written| {
		w.a.emit(Op::Literal {
			out: DONE,
			value: Value::Unit,
		})
	};
	match method {
		Method::Map => {
			side(&mut w, SOURCE)?;
			w.draw(X, PART, OVER)?;
			w.held(Y, Operation::Function, &[GUARD])?;
			w.invoke(T, Y, X)?;
			ready(&mut w, T)?;
			w.a.label(OVER);
			unit(&mut w)?;
			fuse(&mut w)?;
		}
		Method::Filter => {
			side(&mut w, SOURCE)?;
			w.held(Y, Operation::Function, &[GUARD])?;
			w.a.label(AGAIN);
			w.draw(X, PART, END)?;
			w.invoke(T, Y, X)?;
			w.a.branch(T, FOUND)?;
			w.a.emit(Op::Release { value: X })?;
			w.a.jump(AGAIN)?;
			w.a.label(FOUND);
			ready(&mut w, X)?;
		}
		Method::FilterMap => {
			side(&mut w, SOURCE)?;
			w.held(Y, Operation::Function, &[GUARD])?;
			w.a.label(AGAIN);
			w.draw(X, PART, OVER)?;
			w.invoke(T, Y, X)?;
			w.a.emit(Op::Release { value: X })?;
			w.a.call(DONE, Intrinsic::OptionSome.id(), &[T])?;
			w.a.branch(DONE, FOUND)?;
			w.a.emit(Op::Release { value: T })?;
			w.a.jump(AGAIN)?;
			w.a.label(FOUND);
			w.held(DONE, Operation::Give, &[GUARD, T])?;
			w.a.emit(Op::Return { value: DONE })?;
			w.a.label(OVER);
			unit(&mut w)?;
			fuse(&mut w)?;
		}
		Method::FlatMap => {
			w.a.label(AGAIN);
			side(&mut w, NEAR)?;
			w.is_unit(T, PART)?;
			w.a.branch(T, NEXT)?;
			w.draw(X, PART, SPENT)?;
			ready(&mut w, X)?;
			w.a.label(SPENT);
			unit(&mut w)?;
			fuse(&mut w)?;
			w.a.label(NEXT);
			side(&mut w, SOURCE)?;
			w.is_unit(T, PART)?;
			w.a.branch(T, LAST)?;
			w.draw(X, PART, OVER)?;
			w.held(Y, Operation::Function, &[GUARD])?;
			w.invoke(T, Y, X)?;
			w.a.emit(Op::Release { value: X })?;
			w.a.call(X, Intrinsic::IntoIter.id(), &[T])?;
			w.a.emit(Op::Release { value: T })?;
			w.number(SIDE, NEAR)?;
			w.held(DONE, Operation::Put, &[GUARD, SIDE, X])?;
			w.a.emit(Op::Release { value: X })?;
			w.a.jump(AGAIN)?;
			w.a.label(OVER);
			unit(&mut w)?;
			fuse(&mut w)?;
			w.a.label(LAST);
			side(&mut w, FAR)?;
			w.is_unit(T, PART)?;
			w.a.branch(T, END)?;
			w.draw(X, PART, END)?;
			ready(&mut w, X)?;
		}
		Method::Chain => {
			side(&mut w, NEAR)?;
			w.is_unit(T, PART)?;
			w.a.branch(T, NEXT)?;
			w.draw(X, PART, SPENT)?;
			ready(&mut w, X)?;
			w.a.label(SPENT);
			unit(&mut w)?;
			fuse(&mut w)?;
			w.a.label(NEXT);
			side(&mut w, FAR)?;
			w.is_unit(T, PART)?;
			w.a.branch(T, END)?;
			w.draw(X, PART, END)?;
			ready(&mut w, X)?;
		}
		Method::Enumerate => {
			side(&mut w, SOURCE)?;
			w.draw(X, PART, END)?;
			w.held(Y, Operation::Index, &[GUARD])?;
			let (args_start, args_len) = w.a.f.arguments(&[Y, X])?;
			w.a.emit(Op::List {
				out: T,
				tag: Type::Tuple,
				args_start,
				args_len,
			})?;
			ready(&mut w, T)?;
		}
		Method::Skip | Method::Take => {
			w.held(Y, Operation::Drops, &[GUARD])?;
			w.is_unit(T, Y)?;
			w.a.branch(T, END)?;
			side(&mut w, SOURCE)?;
			w.number(DONE, 0)?;
			w.number(SIDE, 1)?;
			w.a.label(AGAIN);
			w.a.bin(T, Binary::Eq, Y, DONE)?;
			w.a.branch(T, NEXT)?;
			w.draw(X, PART, END)?;
			w.a.emit(Op::Release { value: X })?;
			w.a.bin(Y, Binary::Sub, Y, SIDE)?;
			w.a.jump(AGAIN)?;
			w.a.label(NEXT);
			w.draw(X, PART, END)?;
			ready(&mut w, X)?;
		}
		Method::Peekable => {
			w.held(Y, Operation::Peeked, &[GUARD])?;
			w.is_unit(T, Y)?;
			w.a.branch(T, NEXT)?;
			w.a.label(FOUND);
			w.held(DONE, Operation::Give, &[GUARD, Y])?;
			w.a.emit(Op::Return { value: DONE })?;
			w.a.label(NEXT);
			side(&mut w, SOURCE)?;
			w.draw(X, PART, OVER)?;
			ready(&mut w, X)?;
			w.a.label(OVER);
			w.held(Y, Operation::Last, &[GUARD])?;
			w.a.jump(FOUND)?;
		}
		_ => return Err(Error::new(ErrorKind::InvalidCode, "adapter step")),
	}
	w.a.label(END);
	w.held(DONE, Operation::End, &[GUARD])?;
	w.a.emit(Op::Return { value: DONE })?;
	w.finish()
}

/// The step function of a split by a function: the next piece.
fn split_step() -> Result<Function> {
	const GUARD: u32 = 1;
	const SIDE: u32 = 2;
	const CURSOR: u32 = 3;
	const FUNCTION: u32 = 4;
	const X: u32 = 5;
	const T: u32 = 6;
	const AGAIN: usize = 0;
	const PIECE: usize = 1;
	const END: usize = 2;
	let mut w = Written::new(7, 1, 3)?;
	w.held(GUARD, Operation::Begin, &[0])?;
	w.number(SIDE, SOURCE)?;
	w.held(CURSOR, Operation::Side, &[GUARD, SIDE])?;
	w.held(FUNCTION, Operation::Function, &[GUARD])?;
	w.a.label(AGAIN);
	w.held(X, Operation::SplitChar, &[CURSOR])?;
	w.is_unit(T, X)?;
	w.a.branch(T, PIECE)?;
	w.invoke(T, FUNCTION, X)?;
	w.a.branch(T, PIECE)?;
	w.held(T, Operation::SplitPass, &[CURSOR])?;
	w.a.jump(AGAIN)?;
	w.a.label(PIECE);
	w.held(X, Operation::SplitPiece, &[CURSOR])?;
	w.is_unit(T, X)?;
	w.a.branch(T, END)?;
	w.held(X, Operation::Ready, &[GUARD, X])?;
	w.a.emit(Op::Return { value: X })?;
	w.a.label(END);
	w.held(X, Operation::End, &[GUARD])?;
	w.a.emit(Op::Return { value: X })?;
	w.finish()
}

/// `split` of the string in slot 0 by the string, the character or the function
/// in slot 1.
fn split(method: crate::function::text::Method, step: u32, finish: u32) -> Result<Function> {
	const DELIMITER: u32 = 1;
	const CURSOR: u32 = 2;
	const STEP: u32 = 3;
	const UNIT: u32 = 4;
	const FUNCTION: u32 = 5;
	const FINISH: u32 = 6;
	const OUT: u32 = 7;
	const CALLS: usize = 0;
	let mut w = Written::new(8, 2, 1)?;
	w.a.call(
		OUT,
		crate::function::text::SPLITS_BY_FUNCTION,
		&[0, DELIMITER],
	)?;
	w.a.branch(OUT, CALLS)?;
	w.a.call(OUT, method.id(), &[0, DELIMITER])?;
	w.a.emit(Op::Return { value: OUT })?;
	w.a.label(CALLS);
	w.held(FUNCTION, Operation::Splits, &[DELIMITER])?;
	w.held(CURSOR, Operation::Splitter, &[0])?;
	w.a.emit(Op::Literal {
		out: UNIT,
		value: Value::Unit,
	})?;
	for (out, id) in [(STEP, step), (FINISH, finish)] {
		w.a.emit(Op::Literal {
			out,
			value: Value::Function { code: 0, id },
		})?;
	}
	let (args_start, args_len) = w.a.f.arguments(&[CURSOR, STEP, UNIT, FUNCTION, FINISH])?;
	w.a.emit(Op::List {
		out: OUT,
		tag: Type::Tuple,
		args_start,
		args_len,
	})?;
	w.number(STEP, SPLIT)?;
	w.held(OUT, Operation::Adapter, &[OUT, STEP])?;
	w.a.emit(Op::Return { value: OUT })?;
	w.finish()
}

/// The step function of a generator: the element that its body yields next.
fn generator_step() -> Result<Function> {
	const GUARD: u32 = 1;
	const OUT: u32 = 2;
	const PACKET: u32 = 3;
	const X: u32 = 4;
	const T: u32 = 5;
	const UNIT: u32 = 6;
	const END: usize = 0;
	let mut w = Written::new(7, 1, 1)?;
	w.held(GUARD, Operation::Begin, &[0])?;
	// A slot starts as Unit, which is what a body reads after `next`.
	w.held(PACKET, Operation::Packet, &[GUARD, UNIT])?;
	w.is_unit(T, PACKET)?;
	w.a.branch(T, END)?;
	w.held(T, Operation::Function, &[GUARD])?;
	w.invoke(X, T, PACKET)?;
	w.held(OUT, Operation::Stepped, &[GUARD, X])?;
	w.a.emit(Op::Return { value: OUT })?;
	w.a.label(END);
	w.held(OUT, Operation::End, &[GUARD])?;
	w.a.emit(Op::Return { value: OUT })?;
	w.finish()
}

/// `resume` of a generator in slot 0, with the value in slot 1.
fn resume() -> Result<Function> {
	const GUARD: u32 = 2;
	const PACKET: u32 = 3;
	const X: u32 = 4;
	const T: u32 = 5;
	const ENDED: usize = 0;
	let mut w = Written::new(6, 2, 1)?;
	w.held(GUARD, Operation::Begin, &[0])?;
	w.held(PACKET, Operation::Packet, &[GUARD, 1])?;
	w.is_unit(T, PACKET)?;
	w.a.branch(T, ENDED)?;
	w.held(T, Operation::Function, &[GUARD])?;
	w.invoke(X, T, PACKET)?;
	w.held(T, Operation::State, &[GUARD, X])?;
	w.a.emit(Op::Return { value: T })?;
	w.a.label(ENDED);
	w.a.call(T, super::super::code::GENERATOR_COMPLETE, &[])?;
	w.a.emit(Op::Return { value: T })?;
	w.finish()
}

/// The function that a call of a generator function runs: a generator of its
/// arguments, whose body `body` has not started.
fn generator(arguments: u32, body: u32, step: u32, finish: u32, kind: u64) -> Result<Function> {
	let slot = |n: u32| arguments + n;
	let (unit, point, parts, out) = (slot(0), slot(1), slot(2), slot(3));
	let functions = [slot(4), slot(5), slot(6)];
	let mut w = Written::new(arguments + 7, arguments, 0)?;
	w.a.emit(Op::Literal {
		out: unit,
		value: Value::Unit,
	})?;
	w.a.lit(point, 0)?;
	for (slot, id) in functions.into_iter().zip([step, body, finish]) {
		w.a.emit(Op::Literal {
			out: slot,
			value: Value::Function { code: 0, id },
		})?;
	}
	let [step, body, finish] = functions;
	let mut values = Vec::try_with_capacity(arguments as usize + 5)?;
	values.try_extend_from_slice(&[point, step, unit, body, finish])?;
	for n in 0..arguments {
		values.try_push(n)?;
	}
	let (args_start, args_len) = w.a.f.arguments(&values)?;
	w.a.emit(Op::List {
		out: parts,
		tag: Type::Tuple,
		args_start,
		args_len,
	})?;
	w.number(point, kind)?;
	if kind == STREAM {
		let (args_start, args_len) = w.a.f.arguments(&[parts, step, unit])?;
		w.a.emit(Op::List {
			out: body,
			tag: Type::Tuple,
			args_start,
			args_len,
		})?;
		w.held(out, Operation::Adapter, &[body, point])?;
	} else {
		w.held(out, Operation::Adapter, &[parts, point])?;
	}
	w.a.emit(Op::Return { value: out })?;
	w.finish()
}

/// The function that a call of an async function runs: a future of its
/// arguments, whose body `body` has not started.
fn future(arguments: u32, body: u32) -> Result<Function> {
	let slot = |n: u32| arguments + n;
	let (call, captures, parts, kind) = (slot(0), slot(1), slot(2), slot(3));
	let mut w = Written::new(arguments + 4, arguments, 0)?;
	if arguments == 0 {
		w.a.emit(Op::Literal {
			out: call,
			value: Value::Function { code: 0, id: body },
		})?;
	} else {
		let mut values = Vec::try_with_capacity(arguments as usize)?;
		for n in 0..arguments {
			values.try_push(n)?;
		}
		let (args_start, args_len) = w.a.f.arguments(&values)?;
		w.a.emit(Op::List {
			out: captures,
			tag: Type::Tuple,
			args_start,
			args_len,
		})?;
		w.number(kind, u64::from(body))?;
		w.a.call(call, super::super::code::CLOSURE_CREATE, &[kind, captures])?;
		w.a.emit(Op::Release { value: captures })?;
	}
	let (args_start, args_len) = w.a.f.arguments(&[call])?;
	w.a.emit(Op::List {
		out: parts,
		tag: Type::Tuple,
		args_start,
		args_len,
	})?;
	w.number(kind, FUTURE)?;
	w.held(captures, Operation::Adapter, &[parts, kind])?;
	w.a.emit(Op::Return { value: captures })?;
	w.finish()
}

/// `peek`, which keeps the element that it draws. Each call gives an option of
/// its own, so a script can empty one without taking the element.
fn peek() -> Result<Function> {
	const GUARD: u32 = 1;
	const KEPT: u32 = 2;
	const SIDE: u32 = 3;
	const PART: u32 = 4;
	const X: u32 = 5;
	const T: u32 = 6;
	const GIVEN: u32 = 7;
	const DRAW: usize = 0;
	const NONE: usize = 1;
	const KEEP: usize = 2;
	let mut w = Written::new(8, 1, 3)?;
	w.held(GUARD, Operation::Begin, &[0])?;
	w.held(GIVEN, Operation::Peek, &[GUARD])?;
	w.is_unit(T, GIVEN)?;
	w.a.branch(T, DRAW)?;
	w.a.emit(Op::Return { value: GIVEN })?;
	w.a.label(DRAW);
	w.number(SIDE, SOURCE)?;
	w.held(PART, Operation::Side, &[GUARD, SIDE])?;
	w.draw(X, PART, NONE)?;
	w.option(KEPT, Some(X))?;
	w.a.jump(KEEP)?;
	w.a.label(NONE);
	w.option(KEPT, None)?;
	w.a.label(KEEP);
	w.held(T, Operation::Keep, &[GUARD, KEPT])?;
	w.held(GIVEN, Operation::Peek, &[GUARD])?;
	w.a.emit(Op::Return { value: GIVEN })?;
	w.finish()
}

/// `next_back`, `nth` and `nth_back`: the draw after `n` dropped ones.
fn nth(counted: bool, back: bool) -> Result<Function> {
	const N: u32 = 1;
	const ITERATOR: u32 = 2;
	const X: u32 = 3;
	const T: u32 = 4;
	const ZERO: u32 = 5;
	const ONE: u32 = 6;
	const AGAIN: usize = 0;
	const FOUND: usize = 1;
	const NONE: usize = 2;
	let mut w = Written::new(7, 1 + u32::from(counted), 3)?;
	if counted {
		w.a.call(T, Intrinsic::AdapterCount.id(), &[N])?;
		w.a.emit(Op::Copy { out: N, value: T })?;
		if !back {
			w.held(T, Operation::Stays, &[0, N])?;
			w.a.branch(T, NONE)?;
		}
		w.number(ZERO, 0)?;
		w.number(ONE, 1)?;
	}
	if back {
		w.held(ITERATOR, Operation::Rev, &[0])?;
	} else {
		w.a.emit(Op::Copy {
			out: ITERATOR,
			value: 0,
		})?;
	}
	w.a.label(AGAIN);
	w.draw(X, ITERATOR, NONE)?;
	if counted {
		w.a.bin(T, Binary::Eq, N, ZERO)?;
		w.a.branch(T, FOUND)?;
		w.a.emit(Op::Release { value: X })?;
		w.a.bin(N, Binary::Sub, N, ONE)?;
		w.a.jump(AGAIN)?;
	}
	w.a.label(FOUND);
	w.option(T, Some(X))?;
	w.a.emit(Op::Return { value: T })?;
	w.a.label(NONE);
	w.option(T, None)?;
	w.a.emit(Op::Return { value: T })?;
	w.finish()
}

/// `Option.map` with its receiver in slot 0 and the function in slot 1.
fn option_map() -> Result<Function> {
	const SOME: usize = 0;
	let mut w = Written::new(7, 2, 1)?;
	w.a.call(2, Intrinsic::OptionSome.id(), &[0])?;
	w.a.lit(3, 1)?;
	w.a.call(4, super::super::code::OWN_CALLBACK, &[1, 3])?;
	w.a.branch(2, SOME)?;
	w.option(5, None)?;
	w.a.emit(Op::Return { value: 5 })?;
	w.a.label(SOME);
	w.number(3, 0)?;
	w.a.emit(Op::TupleField {
		out: 5,
		value: 0,
		index: 3,
	})?;
	w.invoke(6, 4, 5)?;
	w.option(5, Some(6))?;
	w.a.emit(Op::Return { value: 5 })?;
	w.finish()
}

/// The function that runs `body` for a call through a value.
#[cold]
pub(crate) fn library_function(body: crate::function::library::Body) -> Result<Function> {
	use super::super::code;
	use crate::function::{library::Body as B, numeric, pipeline};
	let operation = |op, arity| {
		let mut w = Written::new(arity + 1, arity, 0)?;
		w.a.emit(op)?;
		w.a.emit(Op::Return { value: arity })?;
		w.finish()
	};
	match body {
		B::Packed(body) => super::packed_values::function(body),
		B::Collection(body) => super::collections::function(body),
		B::Operation(operation) => native_method_function(operation.id(), operation.arity()),
		B::Cmp => native_method_function(code::METHOD_CMP, 2),
		B::Len => operation(Op::Len { out: 1, value: 0 }, 1),
		B::Push => operation(Op::Push { value: 0, new: 1 }, 2),
		// The count of arguments is never right, and never a number.
		B::EmptyVector => {
			let mut w = Written::new(1, 0, 0)?;
			w.a.emit(Op::Return { value: 0 })?;
			w.finish()
		}
		B::WithCapacity => native_method_function(code::VEC_WITH_CAPACITY, 1),
		B::Clone | B::From => operation(
			Op::Clone {
				out: 1,
				value: 0,
				mode: CloneMode::Associated,
			},
			1,
		),
		B::Iter => native_method_function(code::ITER_METHOD, 1),
		B::Next => native_method_function(code::NEXT_METHOD, 1),
		B::Chars => native_method_function(pipeline::Method::Chars.id(), 1),
		B::UnwrapOr => native_method_function(pipeline::Method::Unwrap.id(), 2),
		B::SortBy => super::sorting::merge_function(None),
		B::Number(pair) => {
			native_method_function(numeric::Call::direct(pair).id(), pair.method().arity())
		}
		B::AndThen | B::OkOrElse | B::UnwrapOrElse => variant_callback(body),
	}
}

/// An operation on two values whose first one is converted by `conversion`.
pub(super) fn converted(
	conversion: u32,
	operation: crate::function::library::Operation,
) -> Result<Function> {
	let mut w = Written::new(4, 2, 0)?;
	w.a.call(2, conversion, &[0])?;
	w.a.call(3, operation.id(), &[2, 1])?;
	w.a.emit(Op::Return { value: 3 })?;
	w.finish()
}

/// A method of `Option` or `Result` that calls the function in slot 1.
fn variant_callback(body: crate::function::library::Body) -> Result<Function> {
	use crate::function::{library::Body as B, library::Operation as Library, variant};
	const FUNCTION: u32 = 1;
	const SUCCESS: u32 = 2;
	const T: u32 = 3;
	const OWNED: u32 = 4;
	const PAYLOAD: u32 = 5;
	const RESULT: u32 = 6;
	const YES: usize = 0;
	const BARE: usize = 1;
	let mut w = Written::new(7, 2, 2)?;
	w.a.call(
		SUCCESS,
		variant::Operation::CheckCallback.id(),
		&[0, FUNCTION],
	)?;
	w.a.lit(T, 1)?;
	w.a.call(OWNED, super::super::code::OWN_CALLBACK, &[FUNCTION, T])?;
	w.a.branch(SUCCESS, YES)?;
	let payload = |w: &mut Written| {
		w.number(T, 0)?;
		w.a.emit(Op::TupleField {
			out: PAYLOAD,
			value: 0,
			index: T,
		})
	};
	let success = |w: &mut Written, success, payload| {
		w.a.emit(Op::Variant {
			out: RESULT,
			tag: Type::Result,
			success,
			payload: Some(payload),
		})
	};
	let bare = |w: &mut Written| {
		let (args_start, args_len) = w.a.f.arguments(&[])?;
		w.a.emit(Op::CallValue {
			out: PAYLOAD,
			value: OWNED,
			args_start,
			args_len,
		})
	};
	match body {
		B::AndThen => {
			w.option(RESULT, None)?;
			w.a.emit(Op::Return { value: RESULT })?;
			w.a.label(YES);
			payload(&mut w)?;
			w.invoke(T, OWNED, PAYLOAD)?;
			w.a.call(RESULT, Library::CheckOption.id(), &[T])?;
		}
		B::OkOrElse => {
			bare(&mut w)?;
			success(&mut w, false, PAYLOAD)?;
			w.a.emit(Op::Return { value: RESULT })?;
			w.a.label(YES);
			payload(&mut w)?;
			success(&mut w, true, PAYLOAD)?;
		}
		_ => {
			// `None` has no payload for the function; an error is one.
			w.a.emit(Op::Is {
				out: T,
				value: 0,
				tag: Type::Option,
				negate: false,
			})?;
			w.a.branch(T, BARE)?;
			payload(&mut w)?;
			w.invoke(RESULT, OWNED, PAYLOAD)?;
			w.a.emit(Op::Return { value: RESULT })?;
			w.a.label(BARE);
			bare(&mut w)?;
			w.a.emit(Op::Return { value: PAYLOAD })?;
			w.a.label(YES);
			payload(&mut w)?;
			w.a.emit(Op::Return { value: PAYLOAD })?;
			return w.finish();
		}
	}
	w.a.emit(Op::Return { value: RESULT })?;
	w.finish()
}

/// The rest of a comparison that waits for an adapter.
fn finish_comparison() -> Result<Function> {
	const ITERATOR: u32 = 1;
	const STEP: u32 = 2;
	const RESULT: u32 = 3;
	const DONE: u32 = 4;
	const AGAIN: usize = 0;
	const END: usize = 1;
	let mut w = Written::new(5, 1, 2)?;
	w.a.label(AGAIN);
	w.held(ITERATOR, Operation::Compared, &[0])?;
	w.held(STEP, Operation::Enter, &[ITERATOR])?;
	w.invoke(RESULT, STEP, ITERATOR)?;
	w.a.emit(Op::Release { value: ITERATOR })?;
	w.held(RESULT, Operation::Compare, &[0])?;
	w.a.emit(Op::Is {
		out: DONE,
		value: RESULT,
		tag: Type::Bool,
		negate: false,
	})?;
	w.a.branch(DONE, END)?;
	w.a.emit(Op::Copy {
		out: 0,
		value: RESULT,
	})?;
	w.a.emit(Op::Release { value: RESULT })?;
	w.a.jump(AGAIN)?;
	w.a.label(END);
	w.a.emit(Op::Return { value: RESULT })?;
	w.finish()
}

/// A function that makes an adapter of the iterator in slot 0.
fn adapter(method: Method, step: u32, finish: u32) -> Result<Function> {
	const ARGUMENT: u32 = 1;
	const STATE: u32 = 2;
	const STEP: u32 = 3;
	const UNIT: u32 = 4;
	const LIST: u32 = 5;
	const KIND: u32 = 6;
	const OUT: u32 = 7;
	const FINISH: u32 = 8;
	let kind = method
		.kind()
		.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "adapter kind"))?;
	let parameters = match method {
		Method::Enumerate | Method::Peekable => 1,
		_ => 2,
	};
	let mut w = Written::new(9, parameters, 0)?;
	w.a.emit(Op::Literal {
		out: UNIT,
		value: Value::Unit,
	})?;
	match method {
		Method::Map | Method::Filter | Method::FilterMap | Method::FlatMap => {
			w.a.lit(KIND, 1)?;
			w.a.call(STATE, super::super::code::OWN_CALLBACK, &[ARGUMENT, KIND])?;
		}
		Method::Skip | Method::Take => {
			w.a.call(STATE, Intrinsic::AdapterCount.id(), &[ARGUMENT])?
		}
		Method::Chain => w.a.call(STATE, Intrinsic::IntoIter.id(), &[ARGUMENT])?,
		Method::Enumerate => w.number(STATE, 0)?,
		_ => w.a.emit(Op::Copy {
			out: STATE,
			value: UNIT,
		})?,
	}
	w.a.emit(Op::Literal {
		out: STEP,
		value: Value::Function { code: 0, id: step },
	})?;
	w.a.emit(Op::Literal {
		out: FINISH,
		value: Value::Function {
			code: 0,
			id: finish,
		},
	})?;
	let parts = [0, STEP, UNIT, STATE, FINISH, UNIT, UNIT];
	let parts = if method == Method::FlatMap {
		&parts[..]
	} else {
		&parts[..5]
	};
	let (args_start, args_len) = w.a.f.arguments(parts)?;
	w.a.emit(Op::List {
		out: LIST,
		tag: Type::Tuple,
		args_start,
		args_len,
	})?;
	w.number(KIND, kind)?;
	w.held(OUT, Operation::Adapter, &[LIST, KIND])?;
	w.a.emit(Op::Return { value: OUT })?;
	w.finish()
}

/// Completes every draw of `functions`, if one of them makes a held adapter or
/// `always` says that one can come from elsewhere. A draw that gives nothing
/// then asks whether its iterator waits for a step, runs it and draws again.
/// The code of any other program stays as it was lowered.
pub(in crate::execution) fn answer_steps(
	functions: &mut [&mut Function],
	always: bool,
) -> Result<()> {
	let mut held = always;
	for f in functions.iter() {
		if held {
			break;
		}
		for pc in 0..f.len() {
			if let Op::Call { function, .. } = f.operation(pc)? {
				if Operation::from_id(function).is_some() {
					held = true;
					break;
				}
			}
		}
	}
	if !held {
		return Ok(());
	}
	for f in functions.iter_mut() {
		answer(f)?;
	}
	Ok(())
}

fn answer(f: &mut Function) -> Result<()> {
	let (test, given) = (f.slots, f.slots + 1);
	let mut records = None;
	for pc in 0..f.len() {
		let at = f.locations[pc];
		let pc = pc as u32;
		let wait = |f: &mut Function, iterator: u32, again: u32| {
			let call = |f: &mut Function, function: Operation| {
				let (args_start, args_len) = f.arguments(&[iterator])?;
				f.push(
					Op::Call {
						out: test,
						function: function.id(),
						args_start,
						args_len,
					},
					at,
				)
			};
			call(f, Operation::Wanted)?;
			let branch = f.push(
				Op::Branch {
					condition: test,
					yes: 0,
					no: 0,
				},
				at,
			)?;
			call(f, Operation::Enter)?;
			let (args_start, args_len) = f.arguments(&[iterator])?;
			f.push(
				Op::CallValue {
					out: test,
					value: test,
					args_start,
					args_len,
				},
				at,
			)?;
			let jump = f.push(Op::Jump { target: again }, at)?;
			f.patch(
				branch,
				Op::Branch {
					condition: test,
					yes: branch + 1,
					no: jump + 1,
				},
			)
		};
		match f.operation(pc as usize)? {
			Op::IterNext {
				out,
				iterator,
				none,
			} => {
				if records.is_none() {
					records = Some(f.take_format_records()?);
				}
				let start = f.len() as u32;
				wait(f, iterator, pc)?;
				f.push(Op::Jump { target: none }, at)?;
				f.patch(
					pc,
					Op::IterNext {
						out,
						iterator,
						none: start,
					},
				)?;
			}
			Op::Call {
				out,
				function: super::super::code::NEXT_METHOD,
				args_start,
				args_len,
			} => {
				if records.is_none() {
					records = Some(f.take_format_records()?);
				}
				let iterator = *f
					.args
					.get(args_start as usize)
					.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "next operand"))?;
				let start = f.push(
					Op::Call {
						out: given,
						function: super::super::code::NEXT_METHOD,
						args_start,
						args_len,
					},
					at,
				)?;
				wait(f, iterator, start)?;
				f.push(Op::Copy { out, value: given }, at)?;
				f.push(Op::Release { value: given }, at)?;
				f.push(Op::Jump { target: pc + 1 }, at)?;
				f.patch(pc, Op::Jump { target: start })?;
			}
			_ => (),
		}
	}
	if let Some(records) = records {
		f.put_format_records(records)?;
		f.slots += 2;
	}
	Ok(())
}

/// The functions beside the body of a generator that is a value: its step, and
/// the end of a comparison that waits for it.
pub(in crate::execution) enum Beside {
	Step,
	Finish,
}

impl Beside {
	pub(in crate::execution) fn key(&self) -> Hash {
		match self {
			Self::Step => Own::GeneratorStep,
			Self::Finish => Own::Finish,
		}
		.hash()
	}

	pub(in crate::execution) fn function(&self) -> Result<Function> {
		match self {
			Self::Step => generator_step(),
			Self::Finish => finish_comparison(),
		}
	}
}

pub(in crate::execution) fn generator_function(
	arguments: u32,
	body: u32,
	step: u32,
	finish: u32,
) -> Result<Function> {
	generator(arguments, body, step, finish, GENERATOR)
}

pub(in crate::execution) fn stream_function(
	arguments: u32,
	body: u32,
	waits: u32,
) -> Result<Function> {
	generator(arguments, body, waits, waits, STREAM)
}

/// The body of the futures of `next` and `resume`: waits for the step of the
/// stream below the guard in slot 0. Slot 1 is the value that `resume` passes,
/// and slot 2 tells whether it does.
pub(in crate::execution) fn stream_waits(task: u32, one: u32) -> Result<Function> {
	const RESUMES: u32 = 2;
	const FUNCTIONS: [u32; 2] = [3, 4];
	const STEP: u32 = 5;
	const T: u32 = 6;
	const ENDED: usize = 0;
	const FAILS: usize = 1;
	let mut w = Written::new(7, 3, 2)?;
	w.held(STEP, Operation::StreamStep, &[0, 1])?;
	w.is_unit(T, STEP)?;
	w.a.branch(T, ENDED)?;
	for (out, id) in FUNCTIONS.into_iter().zip([task, one]) {
		w.a.emit(Op::Literal {
			out,
			value: Value::Function { code: 0, id },
		})?;
	}
	let [task, one] = FUNCTIONS;
	w.held(T, Operation::Select, &[task, one, STEP])?;
	w.held(STEP, Operation::StreamDone, &[0, T, RESUMES])?;
	w.a.emit(Op::Return { value: STEP })?;
	w.a.label(ENDED);
	w.a.branch(RESUMES, FAILS)?;
	w.option(T, None)?;
	w.a.emit(Op::Return { value: T })?;
	w.a.label(FAILS);
	w.a.call(T, super::super::code::GENERATOR_COMPLETE, &[])?;
	w.a.emit(Op::Return { value: T })?;
	w.finish()
}

pub(in crate::execution) fn future_function(arguments: u32, body: u32) -> Result<Function> {
	future(arguments, body)
}

/// What an await of the future of a host function calls.
pub(in crate::execution) fn host_wait(host: u32) -> Result<Function> {
	let mut w = Written::new(3, 1, 0)?;
	w.number(1, u64::from(host))?;
	w.held(2, Operation::Waited, &[0, 1])?;
	w.a.emit(Op::Return { value: 2 })?;
	w.finish()
}

/// The body of the futures that `join` makes.
pub(in crate::execution) fn join_body(task: u32) -> Result<Function> {
	let mut w = Written::new(3, 1, 0)?;
	w.a.emit(Op::Literal {
		out: 1,
		value: Value::Function { code: 0, id: task },
	})?;
	w.held(2, Operation::Join, &[0, 1])?;
	w.a.emit(Op::Return { value: 2 })?;
	w.finish()
}

/// Runs a future of a list, from its call.
pub(in crate::execution) fn wait_task() -> Result<Function> {
	let mut w = Written::new(3, 1, 0)?;
	let (args_start, args_len) = w.a.f.arguments(&[])?;
	w.a.emit(Op::CallValue {
		out: 1,
		value: 0,
		args_start,
		args_len,
	})?;
	w.held(2, Operation::Ended, &[1])?;
	w.a.emit(Op::Return { value: 2 })?;
	w.finish()
}

/// Waits for a future that has already started, of its stack.
pub(in crate::execution) fn wait_one(task: u32) -> Result<Function> {
	let mut w = Written::new(3, 1, 0)?;
	w.a.emit(Op::Literal {
		out: 1,
		value: Value::Function { code: 0, id: task },
	})?;
	w.held(2, Operation::Only, &[0, 1])?;
	w.a.emit(Op::Return { value: 2 })?;
	w.finish()
}

/// The functions that a program has at most once, whatever its methods.
#[derive(Clone, Copy)]
pub(in crate::execution) enum Own {
	Finish,
	OptionMap,
	OptionTake,
	GeneratorStep,
	Join,
	WaitTask,
	WaitOne,
	StreamWaits,
	ResultMap,
	ResultAndThen,
}

impl Own {
	pub(in crate::execution) const fn hash(self) -> Hash {
		Hash::new(WRITTEN ^ self as u64)
	}
}

/// The keys of the functions that `join` and `select` need.
pub(in crate::execution) const JOIN: Hash = Own::Join.hash();
pub(in crate::execution) const WAIT_TASK: Hash = Own::WaitTask.hash();
pub(in crate::execution) const WAIT_ONE: Hash = Own::WaitOne.hash();
pub(in crate::execution) const STREAM_WAITS: Hash = Own::StreamWaits.hash();

/// A host function that waits, as a value.
pub(super) fn host_starter(arguments: u32, host: u32, maker: u32) -> Result<Function> {
	let (started, future) = (arguments, arguments + 1);
	let mut w = Written::new(arguments + 2, arguments, 0)?;
	let mut values = Vec::try_with_capacity(arguments as usize)?;
	for n in 0..arguments {
		values.try_push(n)?;
	}
	w.a.call(started, host, &values)?;
	w.a.call(future, maker, &[started])?;
	w.a.emit(Op::Return { value: future })?;
	w.finish()
}

/// A path to an adapter takes an arbitrary value. Test its protocols
/// when the adapter needs them, even when the value is a scalar.
pub(super) fn wrap(arity: u32, target: u32) -> Result<Function> {
	if !matches!(arity, 1 | 2) {
		return Err(Error::new(ErrorKind::InvalidCode, "iterator adapter arity"));
	}
	let mut a = Assembler::new(arity + 2, arity, 0)?;
	let source = Operation::AdapterSource;
	a.call(arity, source.id(), &[0])?;
	let args = [arity, 1];
	a.call(arity + 1, target, &args[..arity as usize])?;
	a.emit(Op::Return { value: arity + 1 })?;
	a.finish()
}

/// Calls a function of the program with the same arguments.
pub(super) fn call_through(arguments: u32, function: u32) -> Result<Function> {
	let mut w = Written::new(arguments + 1, arguments, 0)?;
	let mut values = Vec::try_with_capacity(arguments as usize)?;
	for n in 0..arguments {
		values.try_push(n)?;
	}
	w.a.call(arguments, function, &values)?;
	w.a.emit(Op::Return { value: arguments })?;
	w.finish()
}

/// The key of the function that makes the futures of a host function.
pub(in crate::execution) fn host_future_key(host: u32) -> Hash {
	Hash::new(!WRITTEN ^ u64::from(host))
}

/// The key of the function that makes the generators or futures of `body`.
pub(in crate::execution) fn generator_key(body: Hash) -> Hash {
	Hash::new(!WRITTEN ^ body.into_inner())
}

/// The functions that a site by run-time dispatch needs before its lookup.
#[derive(Clone, Copy, Default)]
pub(super) struct Prepared {
	pub(super) iterator: Option<u32>,
	pub(super) option: Option<u32>,
	pub(super) result: Option<u32>,
}

/// The operation that makes the state of a generator or the control flow which
/// `hash` names.
#[cold]
pub(super) fn generator_state(hash: Hash) -> Option<Operation> {
	use crate::hash_in;
	[
		(
			hash_in!(crate, ::std::ops::generator::GeneratorState::Yielded),
			Operation::Yielded,
		),
		(
			hash_in!(crate, ::std::ops::generator::GeneratorState::Complete),
			Operation::Complete,
		),
		(
			hash_in!(crate, ::std::ops::ControlFlow::Continue),
			Operation::Continue,
		),
		(
			hash_in!(crate, ::std::ops::ControlFlow::Break),
			Operation::Break,
		),
	]
	.into_iter()
	.find_map(|(name, operation)| (name == hash).then_some(operation))
}

impl Lower<'_, '_> {
	#[cold]
	#[inline(never)]
	pub(super) fn call_generator_state(
		&mut self,
		hash: Hash,
		call: &hir::ExprCall<'_>,
		out: u32,
		span: Span,
	) -> Result<()> {
		let state = generator_state(hash)
			.filter(|_| self.context.has_default_modules())
			.ok_or_else(|| self.refused(span, Refusal::Yield))?;
		if call.args.len() != 1 {
			return Err(self.refused(span, Refusal::Arity));
		}
		let args = self.operands(call.args)?;
		let (args_start, args_len) = self.function.arguments(&args)?;
		self.emit(
			Op::Call {
				out,
				function: state.id(),
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(())
	}

	fn own(&mut self, own: Own, f: Function, span: Span) -> Result<u32> {
		self.generated(own.hash(), f, span)
	}

	fn written(&mut self, key: u64, f: Function, span: Span) -> Result<u32> {
		self.generated(Hash::new(WRITTEN ^ key), f, span)
	}

	fn generated(&mut self, hash: Hash, f: Function, span: Span) -> Result<u32> {
		let at = self.location(span);
		let body = crate::alloc::Box::try_new(f).map_err(crate::alloc::Error::from)?;
		(self.resolve)(
			Resolve::NativeMethod {
				hash,
				body: NativeBody::Generated(body),
			},
			at,
		)
	}

	/// The function that is `split` of a string by anything.
	#[cold]
	#[inline(never)]
	pub(super) fn split_function(
		&mut self,
		method: crate::function::text::Method,
		span: Span,
	) -> Result<u32> {
		let key = method.hash().into_inner();
		let step = self.written(!key, split_step()?, span)?;
		let finish = self.own(Own::Finish, finish_comparison()?, span)?;
		self.written(key, split(method, step, finish)?, span)
	}

	/// The function that is `method` of any iterator.
	#[cold]
	#[inline(never)]
	fn iterator_function(&mut self, method: Method, hash: Hash, span: Span) -> Result<u32> {
		let key = hash.into_inner();
		let body = match method {
			Method::Rev => native_method_function(Operation::Rev.id(), 1)?,
			Method::SizeHint => native_method_function(Operation::SizeHint.id(), 1)?,
			Method::IntoIter => native_method_function(Intrinsic::IntoIter.id(), 1)?,
			Method::Peek => peek()?,
			Method::Resume => resume()?,
			Method::Nth => nth(true, false)?,
			Method::NthBack => nth(true, true)?,
			Method::NextBack => nth(false, true)?,
			Method::Consumer(hash) => {
				let end = iter_terminals::End::from_hash(hash)
					.ok_or_else(|| self.refused(span, Refusal::Method))?;
				let next = matches!(
					end,
					iter_terminals::End::Terminal(Terminal::Sum(_) | Terminal::Product(_))
				);
				self.make_terminal_body(end, next, span)?
			}
			_ => {
				let step = self.written(!key, step(method)?, span)?;
				let finish = self.own(Own::Finish, finish_comparison()?, span)?;
				adapter(method, step, finish)?
			}
		};
		self.written(key, body, span)
	}

	/// The functions for the receivers that have `name`, each once.
	pub(super) fn prepare(&mut self, name: Hash, span: Span) -> Result<Prepared> {
		use crate::function::variant::Callback;
		let mut prepared = Prepared::default();
		if let Some(method) = Method::from_hash(name) {
			prepared.iterator = Some(self.iterator_function(method, name, span)?);
		}
		if name == Terminal::Take.hash() {
			let take = native_method_function(Operation::OptionTake.id(), 1)?;
			prepared.option = Some(self.own(Own::OptionTake, take, span)?);
		}
		if name == Closure::Map.hash() {
			prepared.option = Some(self.own(Own::OptionMap, option_map()?, span)?);
		}
		if let Some(callback) = Callback::from_name(name) {
			if self.context.result_callback(callback) {
				let mut cx = self.callable_frame(2)?;
				let out = cx.slot()?;
				cx.result_callback(&[0, 1], callback, out, span)?;
				cx.emit(Op::Return { value: out }, span)?;
				cx.function.slots = cx.high;
				cx.function
					.locations
					.fill(super::super::code::TRANSPARENT_SORT_LOCATION);
				let body = cx.function;
				let own = match callback {
					Callback::Map => Own::ResultMap,
					Callback::AndThen => Own::ResultAndThen,
				};
				prepared.result = Some(self.own(own, body, span)?);
			}
		}
		Ok(prepared)
	}

	/// Whether the value is an iterator by the calls that make it.
	fn iterates(&self, id: hir::ExprId, fuel: &mut usize) -> bool {
		use hir::ExprKind as E;
		let Some(next) = fuel.checked_sub(1) else {
			return false;
		};
		*fuel = next;
		let Some(expr) = self.exprs.get_checked(id) else {
			return false;
		};
		match expr.kind {
			E::Group(inner) => self.iterates(inner, fuel),
			E::Variable(v) => {
				let left = core::cell::Cell::new(*fuel);
				let proven = |id| {
					let mut fuel = left.get();
					let proven = self.iterates(id, &mut fuel);
					left.set(fuel);
					proven
				};
				let all = self.text_init(v).is_some_and(proven) && self.text_writes(v, proven);
				*fuel = left.get();
				all
			}
			E::Call(call) => {
				if self.definite_iterator_chain(id) {
					return true;
				}
				let hir::Call::Associated {
					target,
					hash,
					name_hash,
				} = call.call
				else {
					return false;
				};
				self.static_method(target, hash, name_hash).is_none()
					&& Method::from_hash(hash)
						.is_some_and(|m| m == Method::Rev || m.kind().is_some())
					&& self.iterates(target, fuel)
			}
			_ => false,
		}
	}

	/// Another way for a call that was refused. True when the call is lowered,
	/// false when `error` is final, none when a proof of its receiver may still
	/// help. Out of line: the caller stays on the stack while operands lower.
	#[cold]
	#[inline(never)]
	pub(super) fn retry_method(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		(hash, name_hash): (Hash, Hash),
		out: u32,
		span: Span,
		before: &(usize, usize, u32, usize),
		error: &mut Error,
	) -> Option<bool> {
		// Only the original site's own Method refusal may be tried again. An
		// operand's error, an admitted native path, and generic calls stay intact.
		if !matches!(error.refusal, Some(Refusal::Method | Refusal::Arity))
			|| error.location != Some(self.location(span))
			|| *before
				!= (
					self.function.code.len(),
					self.function.args.len(),
					self.next,
					self.dirty.len(),
				) {
			return Some(false);
		}
		match self.call_held_method(call, target, hash, out, span) {
			Ok(true) => Some(true),
			// No type may have the method with these type arguments.
			Ok(false)
				if hash != name_hash
					&& self
						.call_missing_method(call, target, name_hash, hash, out, span)
						.is_ok() =>
			{
				Some(true)
			}
			Ok(false)
				if self.transaction.supports_dynamic_method(
					self.context,
					self.constants,
					self.pool,
					hash,
				) =>
			{
				if let Err(failure) = self.call_dynamic_method(call, target, hash, out, span) {
					*error = failure;
					return Some(false);
				}
				Some(true)
			}
			Ok(false) => None,
			Err(failure) => {
				*error = failure;
				Some(false)
			}
		}
	}

	/// A method of an iterator where no direct chain and no method of another
	/// type takes the call. False leaves the call as it was, refused.
	fn call_held_method(
		&mut self,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		hash: Hash,
		out: u32,
		span: Span,
	) -> Result<bool> {
		let Some(method) = Method::from_hash(hash) else {
			return Ok(false);
		};
		// A wrong count is an error of the run, which the lookup reports.
		let known = method.everywhere()
			&& call.args.len() + 1 == Self::held_arity(method)
			&& self.iterates(target, &mut 64);
		if known
			&& crate::function::held::ITERATORS
				.into_iter()
				.all(|receiver| provided(self.context, receiver, hash))
		{
			let function = self.iterator_function(method, hash, span)?;
			let mut ids = Vec::try_with_capacity(call.args.len() + 1)?;
			ids.try_push(target)?;
			ids.try_extend_from_slice(call.args)?;
			let args = self.operands(&ids)?;
			let (args_start, args_len) = self.function.arguments(&args)?;
			self.emit(
				Op::Call {
					out,
					function,
					args_start,
					args_len,
				},
				span,
			)?;
			return Ok(true);
		}
		if !self
			.transaction
			.supports_dynamic_method(self.context, self.constants, self.pool, hash)
		{
			return Ok(false);
		}
		self.call_dynamic_method(call, target, hash, out, span)?;
		Ok(true)
	}

	fn held_arity(method: Method) -> usize {
		match method {
			Method::Consumer(hash) => {
				iter_terminals::End::from_hash(hash).map_or(1, Self::terminal_arity)
			}
			Method::Enumerate
			| Method::Peekable
			| Method::Rev
			| Method::Peek
			| Method::NextBack
			| Method::SizeHint
			| Method::IntoIter => 1,
			_ => 2,
		}
	}
}
