//! A file may observe a byte literal, local, clone, clone length or match. Keep the proof
//! on resolved script identities until all bodies and source uses are known.
use super::super::code::{Op, LOCAL_BYTES_LEN};
use super::*;
use crate::alloc::Box;
use crate::hir::{self, ExprKind as E};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Producer {
	Clone,
	Match,
	Direct,
	Literal,
}

#[derive(Default)]
pub(super) struct Returns {
	forward: crate::hash::Map<(Hash, bool)>,
	length: Option<Box<LengthSite>>,
	pub(super) producers: Vec<(Hash, Error, Producer)>,
}

/// Only the resolved main can consume the last return. HIR identifiers
/// are local to that body. Keep no borrowed expression after lowering.
pub(in crate::execution) struct LengthSite {
	owner: Hash,
	callee: Hash,
	expression: hir::ExprId,
	target: hir::ExprId,
	emitted: Option<(u32, u32, u32)>,
	duplicate: bool,
	prefix: usize,
	descriptors: Vec<u32>,
}

#[cfg(test)]
std::thread_local! {
	pub(in crate::execution) static INVALIDATE_DIRECT: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
	pub(in crate::execution) static INVALIDATE_LITERAL: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
	pub(in crate::execution) static INVALIDATE_SITE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

impl LengthSite {
	pub(in crate::execution) fn record(
		&mut self,
		exprs: &hir::Exprs<'_>,
		call: &hir::ExprCall<'_>,
		target: hir::ExprId,
		pc: u32,
		out: u32,
		value: u32,
	) {
		if self.target != target
			|| !matches!(exprs.get(self.expression).kind, E::Call(site) if core::ptr::eq(site, call))
		{
			return;
		}
		#[cfg(test)]
		let pc = if INVALIDATE_SITE.replace(false) {
			u32::MAX
		} else {
			pc
		};
		if self.emitted.replace((pc, out, value)).is_some() {
			self.duplicate = true;
		}
	}

	pub(in crate::execution) fn record_formats(
		&mut self,
		prefix: usize,
		specs: &[(u32, [u32; 6])],
	) -> Result<()> {
		self.prefix = prefix;
		for &(index, _) in specs {
			self.descriptors.try_push(index)?;
		}
		Ok(())
	}

	/// A generic length costs no argument word. Add the certified call's
	/// operand only once the entire file proves that this value is Bytes.
	fn patch(&self, function: &mut Function, refusal: Error) -> Result<()> {
		let (pc, out, value) = self.emitted.ok_or(refusal)?;
		let Ok(Op::Len {
			out: dest,
			value: src,
		}) = function.operation(pc as usize)
		else {
			return Err(refusal);
		};
		if self.duplicate || (dest, src) != (out, value) {
			return Err(refusal);
		}

		// Template spec records must remain a suffix. Every recorded fixup
		// points into the prefix and encodes the record's offset plus two.
		let mut offset = self.prefix;
		let mut previous = None;
		for &index in &self.descriptors {
			let index = index as usize;
			if index >= self.prefix
				|| previous.is_some_and(|p| p >= index)
				|| function.args.get(index).map(|&v| v as usize) != offset.checked_add(2)
			{
				return Err(refusal);
			}
			offset = offset.checked_add(6).ok_or(refusal)?;
			previous = Some(index);
		}
		if offset != function.args.len() {
			return Err(refusal);
		}
		let preserve = |error: Error| {
			if error.kind == ErrorKind::Allocation {
				error
			} else {
				refusal
			}
		};
		let args_start = u32::try_from(self.prefix).map_err(|_| refusal)?;
		function.arguments(&[value]).map_err(preserve)?;
		function.args[self.prefix..].rotate_right(1);
		for &index in &self.descriptors {
			let spec = &mut function.args[index as usize];
			*spec = spec.checked_add(1).ok_or(refusal)?;
		}
		function
			.patch(
				pc,
				Op::Call {
					out,
					function: LOCAL_BYTES_LEN,
					args_start,
					args_len: 1,
				},
			)
			.map_err(preserve)
	}
}

impl Returns {
	pub(super) fn length_for(&mut self, owner: Hash) -> Option<&mut LengthSite> {
		self.length
			.as_deref_mut()
			.filter(|site| site.owner == owner)
	}

	/// Only a single unconditional tail can carry the result in this cut.
	pub(super) fn tail(
		&mut self,
		owner: Hash,
		is_main: bool,
		exprs: &hir::Exprs<'_>,
		item: &hir::ItemFn<'_>,
	) -> Result<Option<hir::ExprId>> {
		let body = &item.body;
		let id = match (body.value, body.statements.last()) {
			(Some(id), _) => id,
			(None, Some(hir::Stmt::Expr(_, id)))
				if matches!(exprs.get(*id).kind, E::Return(Some(_))) =>
			{
				*id
			}
			_ => return Ok(None),
		};
		let mut value = id;
		if let E::Return(Some(inner)) = exprs.get(value).kind {
			value = inner;
		}
		while let E::Group(inner) = exprs.get(value).kind {
			value = inner;
		}
		if !matches!(
			exprs.get(value).kind,
			E::Call(_) | E::Match(_) | E::Variable(_) | E::Lit(hir::Lit::ByteStr(_))
		) {
			return Ok(None);
		};
		if body.label.is_some()
			|| exprs.expressions().any(|expr| match expr.kind {
				E::Return(_) => !core::ptr::eq(expr, exprs.get(id)),
				E::Try(_) | E::Yield(_) => true,
				_ => false,
			}) {
			return Ok(None);
		}
		// Older clone and length certificates allow labels in earlier
		// statements. Keep that distinction on each forwarding edge.
		let labeled = exprs.expressions().any(|expr| match expr.kind {
			E::Block(b) => b.label.is_some(),
			E::Loop(l) => l.label.is_some(),
			E::For(f) => f.label.is_some(),
			_ => false,
		});
		let E::Call(call) = exprs.get(value).kind else {
			return Ok((!labeled).then_some(value));
		};
		match call.call {
			hir::Call::Meta { hash } => {
				self.forward.try_insert(owner, (hash, labeled))?;
			}
			hir::Call::Associated {
				hash, name_hash, ..
			} if hash == name_hash && hash == Hash::ident("clone") && call.args.is_empty() => {
				return Ok(Some(value))
			}
			hir::Call::Associated {
				hash,
				name_hash,
				target,
			} if is_main
				&& hash == name_hash
				&& hash == Hash::ident("len")
				&& call.args.is_empty() =>
			{
				let mut receiver = target;
				while let E::Group(inner) = exprs.get(receiver).kind {
					receiver = inner;
				}
				let E::Call(receiver) = exprs.get(receiver).kind else {
					return Ok(None);
				};
				let hir::Call::Meta { hash: callee } = receiver.call else {
					return Ok(None);
				};
				self.length = Some(
					Box::try_new(LengthSite {
						owner,
						callee,
						expression: value,
						target,
						emitted: None,
						duplicate: false,
						prefix: 0,
						descriptors: Vec::new(),
					})
					.map_err(crate::alloc::Error::from)?,
				);
			}
			_ => (),
		}
		Ok(None)
	}

	pub(super) fn seal(
		&self,
		sync_file: bool,
		main: Hash,
		uses: &[Hash],
		entries: &mut [(Hash, Option<Function>, Option<Location>)],
		transaction: &CompileTransaction,
		internal: &mut Vec<u32>,
	) -> Result<Option<u32>> {
		// A return literal used to refuse during lowering, before any deferred
		// producer. Preserve lowering order within each kind.
		let first = |kind| self.producers.iter().find(|p| p.2 == kind);
		let Some(&(producer, baseline_refusal, kind)) = first(Producer::Literal)
			.or_else(|| first(Producer::Direct))
			.or_else(|| first(Producer::Match))
			.or_else(|| self.producers.first())
		else {
			return Ok(None);
		};
		let strict = kind != Producer::Clone;
		let refusal = || baseline_refusal;
		if !sync_file || self.producers.len() != 1 {
			return Err(refusal());
		}
		// Preserve the refusal that preceded the final arity check.
		if (strict || self.length.is_some())
			&& transaction
				.wrong_parameters(|id| entries.get(id as usize)?.1.as_ref().map(|f| f.parameters))
				.is_some()
		{
			return Err(refusal());
		}
		let mut current = main;
		let mut chain = crate::alloc::HashSet::new();
		if let Some(site) = &self.length {
			if strict || site.owner != main {
				return Err(refusal());
			}
			chain.try_insert(main)?;
			current = site.callee;
		}
		loop {
			if !chain.try_insert(current)? {
				return Err(refusal());
			}
			if current == producer {
				break;
			}
			let &(next, labeled) = self.forward.get(&current).ok_or_else(refusal)?;
			if strict && labeled {
				return Err(refusal());
			}
			current = next;
		}

		// Each helper has exactly one incoming source use, its predecessor's
		// resolved tail call. A second use (including a function value) cannot
		// enter this chain. Even main itself must have no script callers.
		let mut incoming = crate::alloc::HashSet::new();
		for &hash in uses {
			if chain.contains(&hash) && (hash == main || !incoming.try_insert(hash)?) {
				return Err(refusal());
			}
		}
		if incoming.len() + 1 != chain.len() {
			return Err(refusal());
		}
		let mut main_id = None;
		let mut found = 0;
		for (index, (hash, function, _)) in entries.iter().enumerate() {
			if chain.contains(hash) {
				let id = index as u32;
				if internal.contains(&id) || function.is_none() {
					return Err(refusal());
				}
				found += 1;
				if *hash == main {
					main_id = Some(id);
					if self.length.is_some() {
						continue;
					}
				}
				// A slice append avoids another try_push instantiation in this unit.
				internal.try_extend_from_slice(&[id])?;
			}
		}
		let id = main_id.ok_or_else(refusal)?;
		if found != chain.len() {
			return Err(refusal());
		}
		if let Some(site) = &self.length {
			site.patch(
				entries[id as usize].1.as_mut().ok_or_else(refusal)?,
				baseline_refusal,
			)?;
			return Ok(None);
		}
		Ok(Some(id))
	}
}
