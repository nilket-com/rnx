//! A constructor that consumes an iterator is an ordinary function. Its draws
//! pass through the same step expansion and fuel checks as a script loop.
use super::*;
use crate::function::collections::Body;
use crate::function::iter_terminal::Intrinsic;
pub(in crate::execution) fn function(body: Body) -> Result<Function> {
	let op = match body {
		Body::Call(op) => return native_method_function(op.id(), op.arity()),
		Body::Clone => return super::library_function(crate::function::library::Body::Clone),
		Body::Extend => return sorting::extend_function(),
		Body::Build(op) => op,
	};
	const ITER: u32 = 1;
	const OUT: u32 = 2;
	const HOLD: u32 = 3;
	const UNIT: u32 = 4;
	const ITEM: u32 = 5;
	let mut a = sorting::Assembler::new(6, 1, 0)?;
	a.call(ITER, Intrinsic::IntoIter.id(), &[0])?;
	a.call(OUT, op.id(), if op.arity() == 0 { &[] } else { &[ITER] })?;
	a.emit(Op::Literal {
		out: UNIT,
		value: Value::Unit,
	})?;
	a.call(HOLD, super::super::code::HOLD_VECTOR, &[OUT, UNIT])?;
	let draw = |none| Op::IterNext {
		out: ITEM,
		iterator: ITER,
		none,
	};
	let start = a.f.len() as u32;
	a.emit(draw(0))?;
	a.emit(Op::Push {
		value: HOLD,
		new: ITEM,
	})?;
	a.emit(Op::Release { value: ITEM })?;
	a.emit(Op::Jump { target: start })?;
	a.f.patch(start, draw(a.f.len() as u32))?;
	a.emit(Op::Release { value: HOLD })?;
	a.emit(Op::Return { value: OUT })?;
	a.finish()
}
