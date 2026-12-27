//! A confined generator is an ordinary interpreted step function. Only its
//! driving loop or proven local can reach it. Slot zero carries a private tuple shared with
//! its driver: (next resume point, saved frame slots, feedback). No executor or store
//! borrows cross a yield, and ordinary frame unwinding owns all cleanup.
use super::*;
use crate::alloc::HashSet;
use crate::TypeHash;

#[derive(Default)]
pub(super) struct Locals {
	bindings: Vec<(hir::Variable, Cursor)>,
	closure_calls: Vec<(hir::Variable, u32)>,
}

#[derive(Clone, Copy)]
pub(super) struct Cursor {
	packet: u32,
	step: u32,
	stream: bool,
}

fn call_at<'hir>(
	exprs: &hir::Exprs<'hir>,
	mut id: hir::ExprId,
) -> Option<&'hir hir::ExprCall<'hir>> {
	loop {
		match exprs.get(id).kind {
			hir::ExprKind::Group(inner) => id = inner,
			hir::ExprKind::Call(call) => return Some(call),
			_ => return None,
		}
	}
}

fn receiver(exprs: &hir::Exprs<'_>, mut target: hir::ExprId) -> Option<hir::Variable> {
	loop {
		match exprs.get(target).kind {
			hir::ExprKind::Variable(v) => return Some(v),
			hir::ExprKind::Group(inner) => target = inner,
			_ => return None,
		}
	}
}

fn next_receiver(exprs: &hir::Exprs<'_>, call: &hir::ExprCall<'_>) -> Option<hir::Variable> {
	let hir::Call::Associated {
		target,
		hash,
		name_hash,
	} = call.call
	else {
		return None;
	};
	if hash != Hash::ident("next") || name_hash != hash || !call.args.is_empty() {
		return None;
	}
	receiver(exprs, target)
}

fn resume_receiver(
	exprs: &hir::Exprs<'_>,
	call: &hir::ExprCall<'_>,
) -> Option<(hir::Variable, hir::ExprId)> {
	let hir::Call::Associated {
		target,
		hash,
		name_hash,
	} = call.call
	else {
		return None;
	};
	let &[input] = call.args else { return None };
	if hash != Hash::ident("resume") || name_hash != hash {
		return None;
	}
	Some((receiver(exprs, target)?, input))
}

fn iter_source(exprs: &hir::Exprs<'_>, call: &hir::ExprCall<'_>) -> Option<hir::ExprId> {
	let hir::Call::Associated {
		target,
		hash,
		name_hash,
	} = call.call
	else {
		return None;
	};
	if !call.args.is_empty()
		|| name_hash != Hash::ident("collect")
		|| hash != name_hash.with_function_parameters(Hash::parameters([crate::runtime::Vec::HASH]))
	{
		return None;
	}
	let hir::ExprKind::Call(iter) = exprs.get(target).kind else {
		return None;
	};
	let hir::Call::Associated {
		target,
		hash,
		name_hash,
	} = iter.call
	else {
		return None;
	};
	(iter.args.is_empty() && hash == Hash::ident("iter") && hash == name_hash).then_some(target)
}

// A handle can be discarded unused. It is private to the recognized advancement
// and collection edges; even a dead branch or capture counts.
fn forbidden_uses(
	exprs: &hir::Exprs<'_>,
	block: &hir::Block<'_>,
	stream: bool,
) -> Result<HashSet<hir::Variable>> {
	use hir::ExprKind as E;
	let mut pending = Vec::new();
	let mut forbidden = HashSet::new();
	super::super::hir_walk::block(block, &mut pending)?;
	while let Some(id) = pending.pop() {
		match exprs.get(id).kind {
			E::Variable(v) => {
				forbidden.try_insert(v)?;
			}
			E::Await(id) if stream => {
				if let Some(call) = call_at(exprs, id) {
					if next_receiver(exprs, call).is_some() {
						continue;
					}
					if let Some((_, input)) = resume_receiver(exprs, call) {
						pending.try_push(input)?;
						continue;
					}
				}
				pending.try_push(id)?;
			}
			E::Select(select) if stream => {
				for &id in select.exprs {
					if call_at(exprs, id)
						.and_then(|c| next_receiver(exprs, c))
						.is_none()
					{
						pending.try_push(id)?;
					}
				}
				for arm in select.branches {
					pending.try_push(arm.body)?;
				}
				if let Some(default) = select.default {
					pending.try_push(default)?;
				}
			}
			E::Call(c) if !stream && next_receiver(exprs, c).is_some() => {}
			E::Call(c) => {
				if let Some((_, input)) = resume_receiver(exprs, c).filter(|_| !stream) {
					pending.try_push(input)?;
					continue;
				}
				if !stream
					&& iter_source(exprs, c).is_some_and(|src| receiver(exprs, src).is_some())
				{
					continue;
				}
				if let hir::Call::Var { name } = c.call {
					forbidden.try_insert(name)?;
				}
				super::super::hir_walk::children(E::Call(c), &mut pending)?;
			}
			E::CallClosure(c) => {
				for &v in c.captures {
					forbidden.try_insert(v)?;
				}
			}
			E::AsyncBlock(c) => {
				for &v in c.captures {
					forbidden.try_insert(v)?;
				}
			}
			kind => super::super::hir_walk::children(kind, &mut pending)?,
		}
	}
	Ok(forbidden)
}

impl<'hir> Lower<'_, 'hir> {
	fn generator_local_state(&mut self) -> Result<&mut Locals> {
		Ok(match &mut self.generator_locals {
			Some(locals) => locals,
			slot @ None => slot.insert(
				crate::alloc::Box::try_new(Locals::default()).map_err(crate::alloc::Error::from)?,
			),
		})
	}

	pub(super) fn record_step_call(&mut self, name: hir::Variable, pc: u32) -> Result<()> {
		if self.constants.generators.contains_key(&self.body_hash) {
			self.generator_local_state()?
				.closure_calls
				.try_push((name, pc))?;
		}
		Ok(())
	}

	// A closure binding may appear only as a plain callee. Assignment, return,
	// capture, or any other read (even on a dead branch) invalidates all its calls.
	pub(super) fn seal_local_closures(&mut self, block: &hir::Block<'_>) -> Result<()> {
		use hir::ExprKind as E;
		let Some(locals) = &self.generator_locals else {
			return Ok(());
		};
		if locals.closure_calls.is_empty() {
			return Ok(());
		}
		let mut forbidden = HashSet::new();
		let mut pending = Vec::new();
		super::super::hir_walk::block(block, &mut pending)?;
		while let Some(id) = pending.pop() {
			match self.exprs.get(id).kind {
				E::Variable(v) => {
					forbidden.try_insert(v)?;
				}
				E::CallClosure(c) => {
					for v in c.captures {
						forbidden.try_insert(*v)?;
					}
				}
				E::AsyncBlock(c) => {
					for v in c.captures {
						forbidden.try_insert(*v)?;
					}
				}
				E::Call(c) if matches!(c.call, hir::Call::Expr { expr } if receiver(self.exprs, expr).is_some()) =>
				{
					pending.try_extend_from_slice(c.args)?;
				}
				kind => super::super::hir_walk::children(kind, &mut pending)?,
			}
		}
		for &(v, pc) in &locals.closure_calls {
			if forbidden.contains(&v) {
				continue;
			}
			let Some(&(_, mut init)) = self.text_bindings.iter().find(|(var, _)| *var == v) else {
				continue;
			};
			while let E::Group(inner) = self.exprs.get(init).kind {
				init = inner;
			}
			let target = match self.exprs.get(init).kind {
				E::CallClosure(c) => c.hash,
				E::Fn(hash) => hash,
				_ => continue,
			};
			if self.constants.is_sync_closure(target) {
				self.transaction
					.generator_closure_call(self.body_hash, pc, target)?;
			}
		}
		Ok(())
	}

	pub(super) fn generator_call(
		&self,
		id: hir::ExprId,
	) -> Option<(Hash, &'hir hir::ExprCall<'hir>)> {
		let (hash, call, stream) = self.step_constructor(id)?;
		(!stream).then_some((hash, call))
	}

	/// Whether a generator can stop in `body`. A copy of it that is made then
	/// shares the iterator of the loop, so the loop needs a value for it.
	pub(super) fn stops_in(&self, body: &hir::Block<'_>) -> Result<bool> {
		if !self.constants.generators.contains_key(&self.body_hash) {
			return Ok(false);
		}
		let mut pending = Vec::new();
		super::super::hir_walk::block(body, &mut pending)?;
		while let Some(id) = pending.pop() {
			let kind = self.exprs.get(id).kind;
			if matches!(kind, hir::ExprKind::Yield(_)) {
				return Ok(true);
			}
			super::super::hir_walk::children(kind, &mut pending)?;
		}
		Ok(false)
	}

	/// A call that makes a generator which nothing but its loop can reach. In
	/// the body of another one a copy of that one could reach it as well.
	pub(super) fn proven_generator(
		&self,
		id: hir::ExprId,
	) -> Option<(Hash, &'hir hir::ExprCall<'hir>)> {
		let (hash, call) = self.generator_call(id)?;
		(self.context.has_default_modules()
			&& !self.constants.generators.contains_key(&self.body_hash)
			&& self.constants.generators.get(&hash).map(|entry| entry.0) == Some(call.args.len()))
		.then_some((hash, call))
	}

	fn step_constructor(&self, id: hir::ExprId) -> Option<(Hash, &'hir hir::ExprCall<'hir>, bool)> {
		let call = call_at(self.exprs, id)?;
		let hir::Call::Meta { hash } = call.call else {
			return None;
		};
		let (_, convention) = self.constants.generators.get(&hash)?;
		Some((
			hash,
			call,
			matches!(convention, crate::runtime::Call::Stream),
		))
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

	/// Moves the locals below `end` between the frame and the packet.
	fn move_locals(
		&mut self,
		operation: crate::function::held::Operation,
		end: u32,
		out: u32,
		point: u32,
		span: Span,
	) -> Result<()> {
		let mut slots = Vec::try_with_capacity(end as usize + 1)?;
		slots.try_extend_from_slice(&[0, point])?;
		for slot in 1..end {
			slots.try_push(slot)?;
		}
		let (args_start, args_len) = self.function.arguments(&slots)?;
		self.emit(
			Op::Call {
				out,
				function: operation.id(),
				args_start,
				args_len,
			},
			span,
		)?;
		Ok(())
	}

	/// The packet is inaccessible to script. It gives up the locals before any
	/// user operation runs, also before a second suspension.
	pub(super) fn restore_generator_slots(
		&mut self,
		end: u32,
		feedback: Option<u32>,
		span: Span,
	) -> Result<()> {
		let mark = self.next;
		let out = match feedback {
			Some(out) => out,
			None => self.slot()?,
		};
		self.move_locals(crate::function::held::Operation::Restore, end, out, 0, span)?;
		for slot in 1..end {
			self.raise(slot);
		}
		self.pop_to(mark, span)
	}

	pub(super) fn generator_yield(
		&mut self,
		value: Option<hir::ExprId>,
		feedback: Option<u32>,
		span: Span,
	) -> Result<()> {
		let live = self.next;
		let mut item = match value {
			Some(id) => self.operand(id)?,
			None => self.literal(Value::Unit, span)?,
		};
		if item < live {
			let out = self.slot()?;
			self.emit(Op::Copy { out, value: item }, span)?;
			item = out;
		}
		let point = self.literal(Value::I64(self.resume_points.len() as i64 + 1), span)?;
		let out = self.slot()?;
		self.move_locals(
			crate::function::held::Operation::Suspend,
			live,
			out,
			point,
			span,
		)?;
		self.emit(Op::Return { value: item }, span)?;
		self.forget_to(live);
		self.resume_points.try_push(self.pc())?;
		self.restore_generator_slots(live, feedback, span)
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

	fn generator_packet(
		&mut self,
		hash: Hash,
		call: &hir::ExprCall<'hir>,
		packet: u32,
		span: Span,
	) -> Result<u32> {
		if self.constants.generators.contains_key(&self.body_hash)
			|| self.constants.generators.get(&hash).map(|entry| entry.0) != Some(call.args.len())
		{
			return Err(self.refused(span, Refusal::Yield));
		}
		let at = self.location(span);
		let step = (self.resolve)(Resolve::GeneratorStep(hash), at)?;
		let temps = self.next;
		let args = self.operands(call.args)?;
		let initial = self.literal(Value::I64(0), span)?;
		let unit = self.literal(Value::Unit, span)?;
		// The parts of a generator that is a value, whose functions this one does
		// not need: see `heap::held`.
		let mut parts = Vec::try_with_capacity(args.len() + 5)?;
		parts.try_extend_from_slice(&[initial, unit, unit, unit, unit])?;
		parts.try_extend_from_slice(&args)?;
		self.tuple(packet, &parts, span)?;
		self.pop_to(temps, span)?;
		Ok(step)
	}

	pub(super) fn bind_generator(
		&mut self,
		block: &hir::Block<'_>,
		forbidden: &mut Option<(bool, HashSet<hir::Variable>)>,
		id: hir::ExprId,
		var: hir::Variable,
		slot: u32,
	) -> Result<bool> {
		let Some((hash, call, stream)) = self.step_constructor(id) else {
			return Ok(false);
		};
		if !stream && self.proven_generator(id).is_none() {
			return Ok(false);
		}
		let span = self.exprs.get(id).span;
		if stream && !matches!(self.await_policy, AwaitPolicy::File) {
			return Err(self.refused(span, Refusal::Yield));
		}
		if forbidden.as_ref().is_none_or(|(kind, _)| *kind != stream) {
			*forbidden = Some((stream, forbidden_uses(self.exprs, block, stream)?));
		}
		if forbidden
			.as_ref()
			.is_some_and(|(_, set)| set.contains(&var))
			|| !self.context.has_default_modules()
		{
			if !stream {
				return Ok(false);
			}
			return Err(self.refused(span, Refusal::Yield));
		}
		let step = self.generator_packet(hash, call, slot, span)?;
		self.generator_local_state()?.bindings.try_push((
			var,
			Cursor {
				packet: slot,
				step,
				stream,
			},
		))?;
		Ok(true)
	}

	fn completed(
		&mut self,
		done: u32,
		state: u32,
		packet: u32,
		end_marker: u32,
		span: Span,
	) -> Result<()> {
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
		Ok(())
	}

	fn step_generator(&mut self, item: u32, packet: u32, step: u32, span: Span) -> Result<()> {
		let (start, _) = self.function.arguments(&[packet])?;
		let invoke = self.transaction.script_call(step, 1, self.location(span))?;
		self.emit(invoke.op(item, start), span)?;
		Ok(())
	}

	pub(super) fn local_generator_next(
		&mut self,
		call: &hir::ExprCall<'_>,
		out: u32,
		span: Span,
	) -> Result<bool> {
		let Some(var) = next_receiver(self.exprs, call) else {
			let Some((var, input)) = resume_receiver(self.exprs, call) else {
				return Ok(false);
			};
			let Some(cursor) = self.local_cursor(var) else {
				return Ok(false);
			};
			if cursor.stream {
				return Err(self.refused(span, Refusal::Yield));
			}
			let mark = self.next;
			let (item, done) = self.resume_cursor(cursor, input, span)?;
			self.state_value(item, done, out, span)?;
			self.pop_to(mark, span)?;
			return Ok(true);
		};
		let Some(cursor) = self.local_cursor(var) else {
			return Ok(false);
		};
		if cursor.stream {
			return Err(self.refused(span, Refusal::Yield));
		}
		self.advance_next(cursor, out, span)?;
		Ok(true)
	}

	pub(super) fn stream_next(&self, call: &hir::ExprCall<'_>) -> Option<(hir::Variable, Cursor)> {
		let var = next_receiver(self.exprs, call)?;
		let cursor = self.local_cursor(var)?;
		cursor.stream.then_some((var, cursor))
	}

	pub(super) fn advance_next(&mut self, cursor: Cursor, out: u32, span: Span) -> Result<()> {
		let Cursor { packet, step, .. } = cursor;
		let mark = self.next;
		let item = self.slot()?;
		let state = self.slot()?;
		let done = self.slot()?;
		let end_marker = self.literal(Value::I64(-1), span)?;
		let empty = self.literal(Value::Unit, span)?;
		self.write_tuple_slot(packet, 2, empty, span)?;
		self.completed(done, state, packet, end_marker, span)?;
		let was_spent = self.emit(Op::Jump { target: 0 }, span)?;
		self.step_generator(item, packet, step, span)?;
		self.completed(done, state, packet, end_marker, span)?;
		let just_spent = self.emit(Op::Jump { target: 0 }, span)?;
		self.emit(
			Op::Variant {
				out,
				tag: Type::Option,
				success: true,
				payload: Some(item),
			},
			span,
		)?;
		let skip = self.emit(Op::Jump { target: 0 }, span)?;
		let none = self.pc();
		for pc in [was_spent, just_spent] {
			self.function.patch(
				pc,
				Op::Branch {
					condition: done,
					yes: none,
					no: pc + 1,
				},
			)?;
		}
		self.emit(
			Op::Variant {
				out,
				tag: Type::Option,
				success: false,
				payload: None,
			},
			span,
		)?;
		self.function.patch(skip, Op::Jump { target: self.pc() })?;
		self.pop_to(mark, span)
	}

	fn local_cursor(&self, var: hir::Variable) -> Option<Cursor> {
		self.generator_locals
			.as_ref()?
			.bindings
			.iter()
			.find_map(|&(v, cursor)| (v == var).then_some(cursor))
	}

	/// The element and whether the generator has ended, for patterns that need no
	/// more than that (`states`). Any other pattern takes the state as a value.
	pub(super) fn resume_pattern_root(
		&mut self,
		id: hir::ExprId,
		states: bool,
	) -> Result<Option<(u32, u32)>> {
		if self.generator_locals.is_none() {
			return Ok(None);
		}
		let expr = self.exprs.get(id);
		let (site, awaited) = match expr.kind {
			hir::ExprKind::Await(inner) if matches!(self.await_policy, AwaitPolicy::File) => {
				(inner, true)
			}
			_ => (id, false),
		};
		let Some(call) = call_at(self.exprs, site) else {
			return Ok(None);
		};
		let Some((var, input)) = resume_receiver(self.exprs, call) else {
			return Ok(None);
		};
		let Some(cursor) = self.local_cursor(var) else {
			return Ok(None);
		};
		if cursor.stream != awaited {
			return Err(self.refused(expr.span, Refusal::Yield));
		}
		if !states && !cursor.stream {
			return Ok(None);
		}
		self.resume_cursor(cursor, input, expr.span).map(Some)
	}

	/// The state of a generator, of its element and whether it has ended.
	fn state_value(&mut self, item: u32, done: u32, out: u32, span: Span) -> Result<()> {
		use crate::function::held::Operation;
		let branch = self.emit(Op::Jump { target: 0 }, span)?;
		let mut ends = [0; 2];
		let mut starts = [0; 2];
		for (n, state) in [Operation::Complete, Operation::Yielded]
			.into_iter()
			.enumerate()
		{
			starts[n] = self.pc();
			let (args_start, args_len) = self.function.arguments(&[item])?;
			self.emit(
				Op::Call {
					out,
					function: state.id(),
					args_start,
					args_len,
				},
				span,
			)?;
			ends[n] = self.emit(Op::Jump { target: 0 }, span)?;
		}
		let end = self.pc();
		for pc in ends {
			self.function.patch(pc, Op::Jump { target: end })?;
		}
		self.function.patch(
			branch,
			Op::Branch {
				condition: done,
				yes: starts[0],
				no: starts[1],
			},
		)
	}

	fn resume_cursor(
		&mut self,
		cursor: Cursor,
		input: hir::ExprId,
		span: Span,
	) -> Result<(u32, u32)> {
		let Cursor { packet, step, .. } = cursor;
		let item = self.slot()?;
		let done = self.slot()?;
		let mark = self.next;
		// Evaluate the argument even on first entry, on moved access and on exhaustion.
		let input = self.operand(input)?;
		self.write_tuple_slot(packet, 2, input, span)?;
		let state = self.slot()?;
		let end = self.literal(Value::I64(-1), span)?;
		self.completed(done, state, packet, end, span)?;
		let check = self.emit(Op::Jump { target: 0 }, span)?;
		self.emit(
			Op::Call {
				out: item,
				function: super::super::code::GENERATOR_COMPLETE,
				args_start: 0,
				args_len: 0,
			},
			span,
		)?;
		self.function.patch(
			check,
			Op::Branch {
				condition: done,
				yes: check + 1,
				no: self.pc(),
			},
		)?;
		self.step_generator(item, packet, step, span)?;
		self.completed(done, state, packet, end, span)?;
		self.pop_to(mark, span)?;
		Ok((item, done))
	}

	pub(super) fn collect_site(&self, call: &hir::ExprCall<'_>) -> Option<(hir::ExprId, Span)> {
		let src = iter_source(self.exprs, call)?;
		let hir::Call::Associated { target, .. } = call.call else {
			return None;
		};
		if !self.context.has_default_modules()
			|| (self.proven_generator(src).is_none()
				&& receiver(self.exprs, src)
					.and_then(|v| self.local_cursor(v))
					.filter(|c| !c.stream)
					.is_none())
		{
			return None;
		}
		Some((src, self.exprs.get(target).span))
	}

	pub(super) fn generator_collect(
		&mut self,
		src: hir::ExprId,
		iter_span: Span,
		out: u32,
		span: Span,
	) -> Result<()> {
		let mark = self.next;
		let (packet, step) = if let Some(Cursor {
			packet,
			step,
			stream: false,
		}) = receiver(self.exprs, src).and_then(|v| self.local_cursor(v))
		{
			let taken = self.slot()?;
			let (args_start, args_len) = self.function.arguments(&[packet])?;
			self.emit(
				Op::Call {
					out: taken,
					function: super::super::code::CAPTURE_TAKE,
					args_start,
					args_len,
				},
				iter_span,
			)?;
			(taken, step)
		} else if let Some((hash, init)) = self.proven_generator(src) {
			let packet = self.slot()?;
			let step = self.generator_packet(hash, init, packet, self.exprs.get(src).span)?;
			(packet, step)
		} else {
			return Err(self.refused(iter_span, Refusal::Yield));
		};
		self.emit(
			Op::List {
				out,
				tag: Type::Vec,
				args_start: 0,
				args_len: 0,
			},
			span,
		)?;
		let item = self.slot()?;
		let state = self.slot()?;
		let done = self.slot()?;
		let end = self.literal(Value::I64(-1), span)?;
		self.completed(done, state, packet, end, span)?;
		let already_done = self.emit(Op::Jump { target: 0 }, span)?;
		let start = self.pc();
		self.step_generator(item, packet, step, span)?;
		self.completed(done, state, packet, end, span)?;
		let just_done = self.emit(Op::Jump { target: 0 }, span)?;
		self.emit(
			Op::Push {
				value: out,
				new: item,
			},
			span,
		)?;
		self.emit(Op::Jump { target: start }, span)?;
		for pc in [already_done, just_done] {
			self.function.patch(
				pc,
				Op::Branch {
					condition: done,
					yes: self.pc(),
					no: pc + 1,
				},
			)?;
		}
		self.pop_to(mark, span)?;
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
		if let Some(out) = out {
			self.unit_into(out, span)?;
		}
		let mark = self.next;
		let vars = self.variables.len();
		let packet = self.slot()?;
		let step = self.generator_packet(hash, call, packet, self.exprs.get(for_.iter).span)?;

		let item = self.slot()?;
		let end_marker = self.literal(Value::I64(-1), span)?;
		let state = self.slot()?;
		let done = self.slot()?;
		let header = self.pc();
		self.step_generator(item, packet, step, span)?;
		self.completed(done, state, packet, end_marker, span)?;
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
		// A completed step can return a heap value even when a successful
		// destructuring path had already released a yielded item.
		self.raise(item);
		self.pop_to(mark, span)?;
		self.variables.truncate(vars);
		Ok(())
	}
}
