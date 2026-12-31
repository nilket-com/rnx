//! Ordinary functions for values outside the proven packed expression.
use super::super::code;
use super::*;
use crate::function::packed::{Body, Operation};

pub(super) fn function(body: Body) -> Result<Function> {
	use Body::*;
	let (first, chunk, arity) = match body {
		Call(op) => return native_method_function(op.id(), op.arity()),
		Visit(op) => return visit(op),
		I64 => (code::PACK_I64, code::PACK_CHUNK, 1),
		F64 => (code::PACK_F64, code::PACK_CHUNK, 1),
		Bool => (code::PACK_BOOL, code::PACK_CHUNK, 1),
		Filled => (code::FILLED_ARRAY, code::FILL_CHUNK, 2),
		ToVec => (code::UNPACK_ARRAY, code::UNPACK_CHUNK, 1),
		Len => return native_method_function(code::ARRAY_LEN, 1),
		Sum => (code::ARRAY_SUM, 0, 1),
		Dot => (code::ARRAY_DOT, 0, 2),
	};
	// A partial conversion never leaves this frame.
	let mut a = sorting::Assembler::new(4, arity, 2)?;
	a.call(2, first, if arity == 1 { &[0] } else { &[0, 1] })?;
	if chunk == 0 {
		a.f.charge_instruction(0)?;
	} else {
		a.label(0);
		a.call(3, chunk, if arity == 1 { &[0, 2] } else { &[0, 1, 2] })?;
		a.branch(3, 1)?;
		a.jump(0)?;
		a.label(1);
	}
	a.emit(Op::Return { value: 2 })?;
	a.finish()
}

fn invoke(a: &mut sorting::Assembler, out: u32, value: u32, arg: u32) -> Result<()> {
	let (args_start, args_len) = a.f.arguments(&[arg])?;
	a.emit(Op::CallValue {
		out,
		value,
		args_start,
		args_len,
	})
}

/// Slots 9 and 10 hold the input leases across calls and suspension.
/// Only values cross a callback. No slice of packed storage survives it.
fn visit(start: Operation) -> Result<Function> {
	use Operation::*;
	const LOOP: usize = 0;
	const ROW: usize = 1;
	const MAP: usize = 2;
	const PUSH: usize = 3;
	let mut a = sorting::Assembler::new(12, start.arity(), 4)?;
	a.call(
		2,
		start.id(),
		if start == StartFilter { &[0, 1] } else { &[0] },
	)?;
	a.call(9, Left.id(), &[2])?;
	a.call(10, Right.id(), &[2])?;
	if start == StartCollect {
		a.call(11, Output.id(), &[2])?;
	}
	a.label(LOOP);
	a.call(3, More.id(), &[2])?;
	a.branch(3, ROW)?;
	if start == StartCollect {
		a.emit(Op::Return { value: 11 })?;
	} else {
		a.call(4, Finish.id(), &[2])?;
		a.emit(Op::Return { value: 4 })?;
	}
	a.label(ROW);
	a.call(4, Row.id(), &[2])?;
	a.label(MAP);
	a.call(5, Stage.id(), &[2])?;
	a.emit(Op::Is {
		out: 3,
		value: 5,
		tag: Type::Unit,
		negate: false,
	})?;
	a.branch(3, PUSH)?;
	invoke(&mut a, 6, 5, 4)?;
	a.call(4, Checked.id(), &[6])?;
	a.jump(MAP)?;
	a.label(PUSH);
	if start == StartFilter {
		invoke(&mut a, 7, 1, 4)?;
	} else {
		a.emit(Op::Literal {
			out: 7,
			value: Value::Bool(true),
		})?;
	}
	if start == StartCollect {
		a.call(8, Append.id(), &[11, 4])?;
	}
	a.call(8, Accept.id(), &[2, 4, 7])?;
	a.jump(LOOP)?;
	a.finish()
}
