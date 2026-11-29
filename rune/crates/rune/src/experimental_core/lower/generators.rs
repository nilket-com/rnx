//! A confined generator is an ordinary interpreted step function. Only its
//! driving loop can reach it. Slot zero carries a private tuple shared with
//! that loop: (next resume point, saved frame slots). No executor or store
//! borrows cross a yield, and ordinary frame unwinding owns all cleanup.
use super::*;

impl<'hir> Lower<'_, 'hir> {
	pub(super) fn generator_call(
		&self,
		mut id: hir::ExprId,
	) -> Option<(Hash, &'hir hir::ExprCall<'hir>)> {
		while let hir::ExprKind::Group(inner) = self.exprs.get(id).kind {
			id = inner;
		}
		let hir::ExprKind::Call(call) = self.exprs.get(id).kind else {
			return None;
		};
		let hir::Call::Meta { hash } = call.call else {
			return None;
		};
		self.constants
			.generators
			.contains_key(&hash)
			.then_some((hash, call))
	}

	fn tuple(&mut self, out: u32, values: &[u32], span: Span) -> Result<()> {
		let (args_start, args_len) = self.function.arguments(values)?;
		self.emit(
			Op::List {
				out,
				tag: Type::Tuple,
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(())
	}

	fn read_tuple_slot(&mut self, out: u32, tuple: u32, field: u32, span: Span) -> Result<()> {
		let mark = self.next;
		let index = self.literal(Value::I64(i64::from(field)), span)?;
		self.emit(
			Op::TupleField {
				out,
				value: tuple,
				index,
			},
			span,
		)?;
		self.pop_to(mark, span)
	}

	fn write_tuple_slot(&mut self, tuple: u32, field: u32, new: u32, span: Span) -> Result<()> {
		let mark = self.next;
		let index = self.literal(Value::I64(i64::from(field)), span)?;
		self.emit(
			Op::SetTupleField {
				value: tuple,
				index,
				new,
			},
			span,
		)?;
		self.pop_to(mark, span)
	}

	// The saved tuple is inaccessible to script. Drop its ownership before
	// returning to any user operation (including a second suspension).
	pub(super) fn restore_generator_slots(&mut self, end: u32, span: Span) -> Result<()> {
		let mark = self.next;
		let saved = self.slot()?;
		self.read_tuple_slot(saved, 0, 1, span)?;
		for slot in 1..end {
			self.read_tuple_slot(slot, saved, slot - 1, span)?;
		}
		let empty = self.literal(Value::Unit, span)?;
		self.write_tuple_slot(0, 1, empty, span)?;
		let completed = self.literal(Value::I64(-1), span)?;
		self.write_tuple_slot(0, 0, completed, span)?;
		self.pop_to(mark, span)
	}

	pub(super) fn generator_yield(
		&mut self,
		value: Option<hir::ExprId>,
		out: u32,
		span: Span,
	) -> Result<()> {
		let live = self.next;
		let item = match value {
			Some(id) => self.operand(id)?,
			None => self.literal(Value::Unit, span)?,
		};
		let saved = self.slot()?;
		let mut slots = Vec::try_with_capacity((live - 1) as usize)?;
		for slot in 1..live {
			slots.try_push(slot)?;
		}
		self.tuple(saved, &slots, span)?;
		self.write_tuple_slot(0, 1, saved, span)?;
		let point = self.literal(Value::I64(self.resume_points.len() as i64 + 1), span)?;
		self.write_tuple_slot(0, 0, point, span)?;
		self.emit(Op::Return { value: item }, span)?;
		self.forget_to(live);
		self.resume_points.try_push(self.pc())?;
		self.restore_generator_slots(live, span)?;
		self.unit_into(out, span)
	}

	pub(super) fn finish_generator(&mut self, span: Span) -> Result<()> {
		let dispatch = self.pc();
		self.function.patch(0, Op::Jump { target: dispatch })?;
		let state = self.slot()?;
		self.read_tuple_slot(state, 0, 0, span)?;
		let test = self.slot()?;
		let constant = self.slot()?;
		for (i, pc) in core::mem::take(&mut self.resume_points)
			.into_iter()
			.enumerate()
		{
			self.emit(
				Op::Literal {
					out: constant,
					value: Value::I64(i as i64 + 1),
				},
				span,
			)?;
			self.emit(
				Op::Binary {
					out: test,
					op: Binary::Eq,
					lhs: state,
					rhs: constant,
				},
				span,
			)?;
			self.emit(
				Op::Branch {
					condition: test,
					yes: pc,
					no: self.pc() + 1,
				},
				span,
			)?;
		}
		// A fresh packet is the only other possible entry.
		self.emit(Op::Jump { target: 1 }, span)?;
		Ok(())
	}

	pub(super) fn generator_for(
		&mut self,
		for_: &hir::ExprFor<'hir>,
		out: Option<u32>,
		hash: Hash,
		call: &hir::ExprCall<'hir>,
		span: Span,
	) -> Result<()> {
		if self.constants.generators.contains_key(&self.body_hash)
			|| self.constants.generators.get(&hash) != Some(&call.args.len())
		{
			return Err(self.refused(span, Refusal::Yield));
		}
		if let Some(out) = out {
			self.unit_into(out, span)?;
		}
		let at = self.location(self.exprs.get(for_.iter).span);
		let step = (self.resolve)(Resolve::GeneratorStep(hash), at)?;
		let mark = self.next;
		let vars = self.variables.len();
		let packet = self.slot()?;
		let temps = self.next;
		let args = self.operands(call.args)?;
		let saved = self.slot()?;
		self.tuple(saved, &args, span)?;
		let initial = self.literal(Value::I64(0), span)?;
		self.tuple(packet, &[initial, saved], span)?;
		self.pop_to(temps, span)?;

		let item = self.slot()?;
		let end_marker = self.literal(Value::I64(-1), span)?;
		let state = self.slot()?;
		let done = self.slot()?;
		let header = self.pc();
		let (args_start, _) = self.function.arguments(&[packet])?;
		let invoke = self.transaction.script_call(step, 1, at)?;
		self.emit(invoke.op(item, args_start), span)?;
		self.read_tuple_slot(state, packet, 0, span)?;
		self.emit(
			Op::Binary {
				out: done,
				op: Binary::Eq,
				lhs: state,
				rhs: end_marker,
			},
			span,
		)?;
		let branch = self.emit(
			Op::Branch {
				condition: done,
				yes: 0,
				no: self.pc() + 1,
			},
			span,
		)?;
		let locals = self.next;
		self.pattern_local(&for_.binding, item)?;
		self.loops.try_push(Loop {
			label: for_.label.map(String::try_from).transpose()?,
			start: Some(header),
			cleanup: locals,
			out,
			breaks: Vec::new(),
			valued: false,
		})?;
		self.block(&for_.body, Mode::Discard)?;
		self.pop_to(locals, span)?;
		self.emit(Op::Jump { target: header }, span)?;
		let end = self.pc();
		self.function.patch(
			branch,
			Op::Branch {
				condition: done,
				yes: end,
				no: branch + 1,
			},
		)?;
		for pc in self
			.loops
			.pop()
			.ok_or_else(|| self.refused(span, Refusal::LoopControl))?
			.breaks
		{
			self.function.patch(pc, Op::Jump { target: end })?;
		}
		self.transaction
			.generator_drive(self.body_hash, step, header, end, at)?;
		// A completed step can return a heap value even when a successful
		// destructuring path had already released a yielded item.
		self.raise(item);
		self.pop_to(mark, span)?;
		self.variables.truncate(vars);
		Ok(())
	}
}
