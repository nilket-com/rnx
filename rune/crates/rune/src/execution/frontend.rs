//! The execution frontend: compiles Rune sources into a [`Program`].
//!
//! The ordinary Rune compiler front end resolves and checks the sources; each admitted
//! function is then lowered to execution code. The legacy `UnitBuilder` is metadata
//! scratch only: no function is assembled into a legacy unit.

use super::code::{Code, CompileTransaction, Function};
use super::error::{Error, ErrorKind, Location, Refusal, Result};
use crate::alloc::{String, Vec};
use crate::ast::{Span, Spanned};
use crate::compile::{
	self, NoopCompileVisitor, NoopSourceLoader, Options, Pool, Prelude, SourceLoader, UnitBuilder,
};
use crate::runtime::unit::DefaultStorage;
use crate::{Context, Diagnostics, Hash, Item, Source, SourceId, Sources, Statics};

/// A copy of one compiled source, kept so a host can render error locations after
/// the [`Sources`] are gone.
pub struct SourceRecord {
	/// The source id ([`Location::source`]).
	pub id: u32,
	/// The revision passed to [`compile()`] ([`Location::revision`]).
	pub revision: u64,
	/// The source name.
	pub name: String,
	/// The source text.
	pub text: String,
}

/// Immutable compile authority and entry policy with their tag computed once at preparation.
/// The tag and certificate cannot be changed independently after construction.
pub(crate) struct FormatAuthority {
	certificate: Option<crate::sync::Arc<crate::function::formatting::Certificate>>,
	guard: u8,
}

impl FormatAuthority {
	pub(super) fn new(
		certificate: Option<crate::sync::Arc<crate::function::formatting::Certificate>>,
		has_entry_policy: bool,
	) -> Self {
		Self {
			guard: u8::from(certificate.is_some() | has_entry_policy),
			certificate,
		}
	}

	pub(super) fn guard(&self) -> u8 {
		self.guard
	}

	pub(crate) fn as_ref(
		&self,
	) -> Option<&crate::sync::Arc<crate::function::formatting::Certificate>> {
		self.certificate.as_ref()
	}
}

/// A compiled program, run by an
/// [`Executor`](crate::execution::execute::Executor).
///
/// Function values made by one program are foreign to every other program.
pub struct Program {
	pub(crate) epoch: Option<super::provenance::Epoch>,
	pub(crate) formatting: FormatAuthority,
	pub(crate) code: Code,
	functions: Vec<Hash>,
	entry_ineligible: Vec<u32>,
	pub(crate) sources: Vec<SourceRecord>,
}

impl Program {
	/// Lets whatever can be seen from outside fail.
	pub(super) fn stop_at_effects(&mut self) -> Result<()> {
		self.code.stop_at_effects()
	}

	#[cfg(test)]
	pub(crate) fn for_diagnostics_test(code: Code) -> Self {
		Self {
			epoch: None,
			code,
			formatting: FormatAuthority::new(None, false),
			functions: Vec::new(),
			entry_ineligible: Vec::new(),
			sources: Vec::new(),
		}
	}

	#[cfg(test)]
	fn refresh_entry_guard_for_test(&mut self) {
		self.formatting.guard =
			u8::from(self.formatting.as_ref().is_some() | !self.entry_ineligible.is_empty());
	}

	#[cfg(test)]
	pub(super) fn assert_entry_guard_for_test(&self) {
		assert_eq!(
			self.formatting.guard(),
			u8::from(self.formatting.as_ref().is_some() | !self.entry_ineligible.is_empty()),
			"stale fixture entry guard; refresh after changing entry policy"
		);
	}

	/// Source records for rendering error locations after frontend teardown.
	pub fn sources(&self) -> &[SourceRecord] {
		&self.sources
	}

	/// Whether a function id may be invoked directly by a host.
	///
	/// Functions whose exact script receiver proof assumes nominal parameters or
	/// captures are internal entries, as are adapters for a call-site fill proof.
	/// On an Entry refusal, an adapter can run stock from the untouched input;
	/// never retry after charged execution. Scalar parameters that do not feed
	/// a receiver proof keep their existing entry policy. An exact capture proof
	/// also makes its closure body id an internal entry.
	pub fn entry_eligible(&self, id: u32) -> bool {
		self.code.function(id).is_some() && !self.entry_refused(id)
	}

	#[inline]
	pub(crate) fn entry_refused(&self, id: u32) -> bool {
		// Invocation validates the ID once, after this pre-execution policy check.
		!self.entry_ineligible.is_empty() && self.entry_ineligible.contains(&id)
	}

	/// The id of the function whose item hash is `hash`, for
	/// [`Executor::invoke`](crate::execution::execute::Executor::invoke).
	///
	/// Lookup does not imply host entry eligibility; see [`Self::entry_eligible`].
	/// Non-default formatter authority can also refuse an invocation before
	/// execution based on its runtime certificate or reachable argument graph.
	///
	/// For a top-level `pub fn main`, `hash` is `Hash::type_hash(["main"])`.
	pub fn function(&self, hash: Hash) -> Option<u32> {
		self.functions
			.iter()
			.position(|h| *h == hash)
			.map(|n| n as u32)
	}
}

pub(crate) mod opaque;
pub(crate) mod receiver_proofs;

/// Body identity and await capability are independent of its diagnostic owner.
#[derive(Clone, Copy)]
pub(crate) enum BodyKind {
	Function,
	PublicFileMain,
	FileAsync { root_main: bool },
	Closure { owner: Hash },
	AsyncBlock { owner: Hash },
}
impl BodyKind {
	fn owner(self, hash: Hash) -> Hash {
		match self {
			Self::Function | Self::PublicFileMain | Self::FileAsync { .. } => hash,
			Self::Closure { owner } | Self::AsyncBlock { owner } => owner,
		}
	}
}

/// Entry policy for secondary bodies that cannot be called as ordinary script values.
#[derive(Clone, Copy)]
pub(crate) enum SecondaryPolicy {
	Refused(Refusal),
	HeldAsyncClosure { arity: usize },
}

impl SecondaryPolicy {
	fn refusal(self) -> Refusal {
		match self {
			Self::Refused(reason) => reason,
			Self::HeldAsyncClosure { .. } => Refusal::CallClosure,
		}
	}
}

pub(crate) struct Collector {
	checked_files: bool,
	file_proofs: opaque::FileProofs,
	checked_main: bool,
	opaque_session: Option<opaque::Envelope>,
	file_entry: Option<FileEntry>,
	file_reexport: Option<Hash>,
	revision: u64,
	entries: Entries,
	transaction: CompileTransaction,
	sort_helper: Option<u32>,
	any_helper: Option<u32>,
	native_helpers: crate::hash::Map<u32>,
	/// The functions that make generators, written once their bodies are known.
	makers: Vec<Maker>,
	/// The parameters of each body that yields, its captures included.
	yields: Vec<(u32, u32)>,
	pub(crate) failure: Option<Error>,
	variable_moved: Option<(Span, Span)>,
	invalid_break: Option<Location>,
	unenrolled_host: Option<(Location, crate::ItemBuf)>,
	async_host: Option<(Location, crate::ItemBuf, Refusal)>,
	script_await: Option<(Location, crate::ItemBuf, crate::ItemBuf, Refusal)>,
	async_block_value: Option<(Location, bool)>,
	retained_async_move: Option<(Location, crate::alloc::String)>,
	async_block_control: Option<(Location, crate::compile::ErrorKind)>,
	source_uses: Vec<Hash>,
	self_proofs: Vec<(u32, Hash, Hash, Location)>,
	proofs: receiver_proofs::Proofs,
	proof_entries: Vec<u32>,
}

// An item and its secondary bodies share one expression arena. Scan it once
// after HIR lowering, before handing the same fact to each body.
pub(crate) fn has_byte_source(exprs: &crate::hir::Exprs<'_>) -> bool {
	use crate::hir::{Call, ExprKind, Lit};

	use crate::function::methods::ByteFunction;
	let names = [Hash::ident("into_bytes"), Hash::ident("as_bytes")];
	exprs.expressions().any(|expr| match expr.kind {
		ExprKind::Lit(Lit::ByteStr(_)) => true,
		ExprKind::Call(call) => match call.call {
			Call::Associated { hash, .. } => names.contains(&hash),
			Call::Meta { hash } => ByteFunction::named(hash).is_some(),
			_ => false,
		},
		_ => false,
	})
}

impl Collector {
	fn new(
		revision: u64,
		transaction: CompileTransaction,
		proofs: receiver_proofs::Proofs,
	) -> Self {
		Self {
			checked_files: false,
			file_proofs: opaque::FileProofs::default(),
			checked_main: false,
			opaque_session: None,
			file_entry: None,
			file_reexport: None,
			revision,
			entries: Entries::default(),
			transaction,
			sort_helper: None,
			any_helper: None,
			native_helpers: crate::hash::Map::default(),
			makers: Vec::new(),
			yields: Vec::new(),
			failure: None,
			variable_moved: None,
			invalid_break: None,
			unenrolled_host: None,
			async_host: None,
			script_await: None,
			async_block_value: None,
			retained_async_move: None,
			async_block_control: None,
			source_uses: Vec::new(),
			self_proofs: Vec::new(),
			proofs,
			proof_entries: Vec::new(),
		}
	}

	/// For a program that evaluates one constant.
	pub(super) fn for_constant(arguments: Vec<crate::runtime::ConstValueBuf>) -> Self {
		let mut transaction = CompileTransaction::default();
		transaction.files = true;
		transaction.constant = Some(arguments);
		Self::new(0, transaction, receiver_proofs::Proofs::default())
	}

	/// Lowers every `const fn` that ordinary code calls while it runs.
	pub(crate) fn constant_functions(
		&mut self,
		query: &crate::query::QueryInner<'_>,
		pool: &Pool,
		context: &Context,
	) -> core::result::Result<(), (crate::SourceId, crate::compile::Error)> {
		while let Some(hash) = self.transaction.constant_functions.pop() {
			let written = |(entry, function, _): &(Hash, Option<Function>, _)| {
				*entry == hash && function.is_some()
			};
			if self.entries.iter().any(written) {
				continue;
			}
			let Some(function) = query.constant_function_named(pool, hash) else {
				continue;
			};
			let source = function.item_meta.location.source_id;
			self.lower_constant_function(hash, source, function.parts(), query, pool, context)
				.map_err(|error| {
					let at = error.location.map(|at| Span::new(at.start, at.end));
					(
						source,
						self.compile_error(error, at.unwrap_or(function.hir.span)),
					)
				})?;
		}
		Ok(())
	}

	/// Lowers a `const fn`, or a constant as a function without parameters.
	pub(super) fn lower_constant_function(
		&mut self,
		hash: Hash,
		source: crate::SourceId,
		(exprs, item): (&crate::hir::Exprs<'_>, &crate::hir::ItemFn<'_>),
		query: &crate::query::QueryInner<'_>,
		pool: &Pool,
		context: &Context,
	) -> Result<()> {
		self.observe(
			hash,
			hash,
			None,
			true,
			exprs,
			item,
			&[],
			query,
			pool,
			context,
		)?;
		self.lower(
			hash,
			BodyKind::Function,
			None,
			source.into_index() as u32,
			exprs,
			has_byte_source(exprs),
			item,
			&[],
			query,
			pool,
			context,
			&[],
			&[],
		)
	}

	/// A function that was called and has no body yet.
	pub(super) fn unwritten(&self) -> Option<Hash> {
		let entry = |(hash, function, _): &(Hash, Option<Function>, _)| {
			(function.is_none() && *hash != Hash::EMPTY).then_some(*hash)
		};
		self.entries.iter().find_map(entry)
	}

	pub(crate) fn allows_async_functions(&self) -> bool {
		self.opaque_session.is_some()
	}

	pub(crate) fn allows_checked_file_main(&self) -> bool {
		self.checked_files
	}

	pub(crate) fn allows_async_blocks(&self) -> bool {
		self.allows_async_functions() || self.allows_file_async_functions()
	}

	pub(crate) fn allows_file_async_functions(&self) -> bool {
		self.file_entry.is_some()
	}

	pub(crate) fn is_file_main(&self, hash: Hash) -> bool {
		hash == self.file_main_hash()
	}

	pub(crate) fn is_file_reexport(&self, hash: Hash) -> bool {
		self.file_reexport == Some(hash)
	}

	pub(crate) fn set_file_reexport(&mut self, hash: Hash) {
		self.file_reexport = Some(hash);
	}

	fn file_main_hash(&self) -> Hash {
		self.file_reexport
			.unwrap_or_else(|| Hash::type_hash(["main"]))
	}

	pub(crate) fn allows_held_closure(&self, closure: &crate::query::Closure<'_>) -> bool {
		self.allows_file_async_functions() && matches!(closure.call, crate::runtime::Call::Async)
	}

	/// Whether the body of an async block can be lowered.
	pub(crate) fn allows_async_block(&self, call: crate::runtime::Call) -> bool {
		match call {
			crate::runtime::Call::Async => self.allows_async_blocks(),
			crate::runtime::Call::Stream => self.allows_file_async_functions(),
			_ => false,
		}
	}

	/// Whether the body of a closure can be lowered.
	pub(crate) fn allows_closure(&self, closure: &crate::query::Closure<'_>) -> bool {
		match closure.call {
			crate::runtime::Call::Immediate | crate::runtime::Call::Generator => true,
			crate::runtime::Call::Async | crate::runtime::Call::Stream => {
				self.allows_file_async_functions()
			}
		}
	}

	pub(crate) fn record_failure(&mut self, error: Error) {
		if self.failure.is_none() {
			self.proofs.failure_after = Some(self.proofs.sites.len());
			self.failure = Some(error);
		}
	}

	pub(crate) fn observe(
		&mut self,
		arena: Hash,
		hash: Hash,
		receiver: Option<Hash>,
		immediate: bool,
		exprs: &crate::hir::Exprs<'_>,
		item: &crate::hir::ItemFn<'_>,
		captures: &[crate::hir::Variable],
		query: &crate::query::QueryInner<'_>,
		pool: &Pool,
		context: &Context,
	) -> Result<()> {
		// A FILE call may precede the definition. Keep just the exact
		// script identities observed in this compilation, never a host alias.
		if self.checked_files
			&& arena == hash
			&& immediate
			&& receiver.is_none()
			&& captures.is_empty()
			&& opaque::identity(item, exprs)
			&& context.lookup_function(hash).is_none()
		{
			self.file_proofs.identities.try_insert(hash, ())?;
		}
		if self.proofs.disabled {
			return Ok(());
		}
		// The source index is complete before the HIR handoff. With no script
		// instance target or Result callback site, no deferred receiver needs a proof.
		if !query.instances.has_functions() && !query.instances.result_callback_site {
			self.proofs.disabled = true;
			return Ok(());
		}

		let restored = match &self.opaque_session {
			Some(session) if hash == Hash::type_hash(["main"]) => &session.bindings[..],
			_ => &[],
		};
		match self.proofs.observe(
			arena, hash, receiver, immediate, exprs, item, captures, restored, query, pool, context,
		) {
			Err(error) if error.refusal == Some(Refusal::CodeLimit) => {
				self.proofs.disabled = true;
				Ok(())
			}
			result => result,
		}
	}

	#[inline(never)]
	pub(crate) fn observe_async_block(
		&mut self,
		owner: Hash,
		hash: Hash,
		exprs: &crate::hir::Exprs<'_>,
		block: &crate::hir::AsyncBlock<'_>,
		query: &crate::query::QueryInner<'_>,
		pool: &Pool,
		context: &Context,
	) -> Result<()> {
		let item = crate::hir::ItemFn {
			span: block.block.span,
			args: &[],
			body: *block.block,
		};
		self.observe(
			owner,
			hash,
			None,
			false,
			exprs,
			&item,
			block.captures,
			query,
			pool,
			context,
		)
	}
	#[inline(never)]
	pub(crate) fn lower_async_block(
		&mut self,
		owner: Hash,
		hash: Hash,
		source: u32,
		exprs: &crate::hir::Exprs<'_>,
		has_byte_source: bool,
		block: &crate::hir::AsyncBlock<'_>,
		query: &crate::query::QueryInner<'_>,
		pool: &Pool,
		context: &Context,
		secondary: &[(Hash, SecondaryPolicy)],
	) -> Result<()> {
		let item = crate::hir::ItemFn {
			span: block.block.span,
			args: &[],
			body: *block.block,
		};
		let result = self.lower(
			hash,
			BodyKind::AsyncBlock { owner },
			None,
			source,
			exprs,
			has_byte_source,
			&item,
			block.captures,
			query,
			pool,
			context,
			secondary,
			&[],
		);
		let Err(error) = result else { return result };
		if error.refusal != Some(Refusal::LoopControl) {
			return Err(error);
		}
		let Some(at) = error.location else {
			return Err(error);
		};
		let Some(expr) = exprs
			.expressions()
			.find(|e| e.span.start.0 == at.start && e.span.end.0 == at.end)
		else {
			return Err(error);
		};
		// A fresh block frame cannot target an enclosing body's loop. Preserve
		// the ordinary assembler's source diagnostic at this new boundary only.
		let (label, kind) = match expr.kind {
			crate::hir::ExprKind::Break(b) => {
				(b.label, crate::compile::ErrorKind::BreakUnsupported)
			}
			crate::hir::ExprKind::Continue(c) => {
				(c.label, crate::compile::ErrorKind::ContinueUnsupported)
			}
			_ => return Err(error),
		};
		let kind = if let Some(label) = label {
			crate::compile::ErrorKind::MissingLabel {
				label: label.try_into()?,
			}
		} else {
			kind
		};
		self.async_block_control = Some((at, kind));
		let error = Error::refused(Refusal::FrontendDiagnostic).at(at);
		self.failure = Some(error);
		Err(error)
	}

	pub(crate) fn checkpoint_diagnostics(
		&mut self,
		diagnostics: &Diagnostics,
		owner: Hash,
		span: Option<Span>,
	) {
		self.proofs.diagnostic_checkpoint = diagnostics.diagnostics().len();
		self.proofs.diagnostic_owner = owner;
		self.proofs.diagnostic_span = span;
	}

	fn resolve_with_diagnostics(
		&mut self,
		context: &Context,
		diagnostics: &mut Diagnostics,
	) -> Result<()> {
		let result = self.resolve_proofs(context);
		// Independent bodies are all checked by the ordinary compiler. Keep its
		// diagnostic stream even when an earlier body determines the returned refusal.
		let failures = core::mem::take(&mut self.proofs.failures);
		for (offset, failure) in failures.into_iter().enumerate() {
			let at = failure.error.location.expect("deferred failure location");
			let compile = self.compile_error(failure.error, failure.span);
			diagnostics.error_at(
				failure.checkpoint + offset,
				crate::SourceId::new(at.source),
				compile,
			)?;
		}
		result
	}

	fn resolve_proofs(&mut self, context: &Context) -> Result<()> {
		self.proofs.resolve(
			&mut self.entries,
			&mut self.transaction,
			context,
			&mut self.proof_entries,
		)
	}

	pub(crate) fn compile_error(&mut self, error: Error, fallback: Span) -> crate::compile::Error {
		if self.async_block_control.as_ref().is_some_and(|(at, _)| {
			error.refusal == Some(Refusal::FrontendDiagnostic) && error.location == Some(*at)
		}) {
			if let Some((at, kind)) = self.async_block_control.take() {
				return crate::compile::Error::new(Span::new(at.start, at.end), kind);
			}
		}

		if let Some(at) = self.invalid_break.filter(|at| {
			error.refusal == Some(Refusal::FrontendDiagnostic) && error.location == Some(*at)
		}) {
			self.invalid_break = None;
			return crate::compile::Error::new(
				Span::new(at.start, at.end),
				crate::compile::ErrorKind::BreakUnsupportedValue,
			);
		}
		if let Some((at, do_move)) = self.async_block_value.take() {
			if error.refusal == Some(Refusal::AsyncBlock) && error.location == Some(at) {
				return crate::compile::Error::new(
					Span::new(at.start, at.end),
					crate::compile::ErrorKind::AsyncBlockValue { do_move },
				);
			}
		}
		if let Some((at, binding)) = self.retained_async_move.take() {
			if error.refusal == Some(Refusal::AsyncBlock) && error.location == Some(at) {
				return crate::compile::Error::new(
					Span::new(at.start, at.end),
					crate::compile::ErrorKind::RetainedAsyncMove { binding },
				);
			}
		}

		if let Some((at, item, caller, refusal)) = self.script_await.take() {
			if error.refusal == Some(refusal) && error.location == Some(at) {
				return crate::compile::Error::new(
					Span::new(at.start, at.end),
					crate::compile::ErrorKind::ScriptAwaitRefusal {
						item,
						caller,
						as_value: refusal == Refusal::FutureValue,
						remove_await: refusal == Refusal::Await,
					},
				);
			}
		}
		if let Some((at, item, refusal)) = self.async_host.take() {
			if error.refusal == Some(refusal) && error.location == Some(at) {
				return crate::compile::Error::new(
					Span::new(at.start, at.end),
					crate::compile::ErrorKind::AsyncHostRefusal {
						item,
						as_value: refusal == Refusal::FutureValue,
					},
				);
			}
		}
		if let Some((at, item)) = self.unenrolled_host.take() {
			if error.refusal == Some(Refusal::Native) && error.location == Some(at) {
				return crate::compile::Error::new(
					fallback,
					crate::compile::ErrorKind::HostNotEnrolled { item },
				);
			}
		}
		if let Some((at, moved_at)) = self.variable_moved.take() {
			#[cfg(not(feature = "emit"))]
			let _ = moved_at;
			return crate::compile::Error::new(
				at,
				crate::compile::ErrorKind::VariableMoved {
					#[cfg(feature = "emit")]
					moved_at,
				},
			);
		}
		crate::compile::Error::msg(fallback, error.operation)
	}

	pub(crate) fn revision(&self) -> u64 {
		self.revision
	}

	pub(crate) fn reserve(&mut self, hash: Hash) -> Result<u32> {
		reserve(&mut self.entries, hash)
	}

	pub(crate) fn lower(
		&mut self,
		hash: Hash,
		body_kind: BodyKind,
		receiver: Option<Hash>,
		source: u32,
		exprs: &crate::hir::Exprs<'_>,
		has_byte_source: bool,
		item: &crate::hir::ItemFn<'_>,
		captures: &[crate::hir::Variable],
		constants: &crate::query::QueryInner<'_>,
		pool: &Pool,
		context: &Context,
		secondary: &[(Hash, SecondaryPolicy)],
		closures: &[(Hash, crate::hir::ExprClosure<'_>)],
	) -> Result<()> {
		let dispatch = self.checked_files && context.opaque.file_dispatch;
		let file_main = self.checked_files
			&& matches!(body_kind, BodyKind::PublicFileMain)
			&& item.args.len() == 1;
		let incoming = if self.file_proofs.captures.is_empty() {
			None
		} else {
			self.file_proofs.captures.remove(&hash)
		};
		if let Some(capture) = &incoming {
			if !matches!(body_kind, BodyKind::Closure { owner } if owner == capture.owner)
				|| !capture.values.iter().map(|(v, _)| v).eq(captures)
			{
				return Err(Error::refused(Refusal::OpaqueCapture));
			}
		}
		let mut uses_checked = incoming.is_some();
		let mut body = opaque::Body::default();
		for (index, expr) in exprs.expressions().enumerate() {
			if self.opaque_session.is_none()
				&& matches!(expr.kind, crate::hir::ExprKind::Type(ty) if context.opaque.types.contains_key(&ty.into_hash()))
				&& body.contains(exprs, item, index)?
			{
				let error = Error::refused(Refusal::OpaqueEntry).at(Location {
					source,
					revision: self.revision,
					start: expr.span.start.0,
					end: expr.span.end.0,
				});
				self.record_failure(error);
				return Err(error);
			}
			let used = match expr.kind {
				crate::hir::ExprKind::Fn(hash) => Some(hash),
				crate::hir::ExprKind::Call(call) => match call.call {
					// Collect names before lowering. Even a fused iterator
					// operation must not hide a possible callback provider.
					crate::hir::Call::Associated { hash, .. } if dispatch => {
						if !self.transaction.file_names.contains_key(&hash) {
							let provided = context.opaque.types.keys().any(|owner| {
								context
									.lookup_function(Hash::associated_function(*owner, hash))
									.is_some()
							});
							let at = Location {
								source,
								revision: self.revision,
								start: expr.span.start.0,
								end: expr.span.end.0,
							};
							self.transaction
								.file_names
								.try_insert(hash, (provided, at))?;
						}
						None
					}
					crate::hir::Call::Meta { hash } => Some(hash),
					_ => None,
				},
				_ => None,
			};
			if let Some(hash) = used {
				// Dependency checks cover the entire item, including other bodies.
				self.source_uses.try_push(hash)?;
				// Plain functions and static predicates have no native owner.
				// Require a direct call in a checked file, including its helpers.
				#[cfg(any(test, feature = "direct-host"))]
				if context.host(hash).is_some_and(|b| {
					b.signature.output == crate::host::HostOutputKind::Direct
						&& (b.signature.arity == 0
							|| b.policy == crate::host::InputPolicy::TypedFile)
						&& !context.opaque.factories.contains_key(&hash)
						&& !context.opaque.methods.contains_key(&hash)
				}) && body.contains(exprs, item, index)?
				{
					let local = dispatch
						&& matches!(body_kind, BodyKind::Function | BodyKind::Closure { .. });
					if !(file_main || local) || !matches!(expr.kind, crate::hir::ExprKind::Call(_))
					{
						let error = Error::refused(Refusal::OpaqueEntry).at(Location {
							source,
							revision: self.revision,
							start: expr.span.start.0,
							end: expr.span.end.0,
						});
						self.record_failure(error);
						return Err(error);
					}
					uses_checked = true;
				}
				// A session may reuse the very Context used to seal a file. Its
				// checked main is the only entry with authority to open this path.
				if self.opaque_session.is_some()
					&& context
						.opaque
						.factories
						.get(&hash)
						.and_then(|ty| context.opaque.types.get(&ty.hash))
						.is_some_and(|r| r.witness_key == hash && r.descriptor.display.is_none())
					&& body.contains(exprs, item, index)?
				{
					let at = Location {
						source,
						revision: self.revision,
						start: expr.span.start.0,
						end: expr.span.end.0,
					};
					if let Some(item) = context
						.lookup_meta_by_hash(hash)
						.find_map(|m| m.item.as_ref())
					{
						use crate::alloc::clone::TryClone;
						self.unenrolled_host = Some((at, item.try_clone()?));
					}
					let failure = Error::refused(Refusal::Native).at(at);
					self.record_failure(failure);
					return Err(failure);
				}
				if self.opaque_session.is_none()
					&& (context.opaque.factories.contains_key(&hash)
						|| context.opaque.methods.contains_key(&hash)
						|| context.opaque.types.contains_key(&hash))
					&& body.contains(exprs, item, index)?
				{
					// Direct, synchronous producers without file-reader effects can
					// also be used locally in independently proved helpers. The
					// program still requires a sealed file entry.
					let local_producer = self.checked_files
						&& matches!(body_kind, BodyKind::Function | BodyKind::Closure { .. })
						&& context.host(hash).is_some_and(|b| {
							b.policy == crate::host::InputPolicy::FileShape
								|| b.signature.output == crate::host::HostOutputKind::Direct
						});
					if file_main || local_producer || dispatch {
						uses_checked = true;
					} else {
						let error = Error::refused(Refusal::OpaqueEntry).at(Location {
							source,
							revision: self.revision,
							start: expr.span.start.0,
							end: expr.span.end.0,
						});
						self.record_failure(error);
						return Err(error);
					}
				}
			}
		}
		let method = receiver.and_then(|receiver| {
			constants
				.self_method(hash, receiver)
				.map(|associated| (receiver, associated))
		});

		let function_at = Location {
			source,
			revision: self.revision,
			start: item.span.start.0,
			end: item.span.end.0,
		};
		let id = match self.reserve(hash) {
			Ok(id) => id,
			Err(error) => {
				let error = error.at(function_at);
				self.record_failure(error);
				return Err(error);
			}
		};
		if self.entries[id as usize].1.is_some() {
			return Err(Error::new(ErrorKind::InvalidCode, "duplicate function"));
		}

		self.checked_main |= uses_checked;
		if incoming.is_some() {
			self.proof_entries.try_push(id)?;
		}
		let mut analysis = opaque::Analysis {
			owner: hash,
			closures,
			files: &mut self.file_proofs,
			function_at,
			incoming,
			missing: None,
		};
		let proof = if dispatch {
			// Only the checked FILE has a closed set of native outputs.
			// The session envelope still needs its entry and escape proof.
			Ok(None)
		} else if uses_checked {
			opaque::analyze(body, exprs, item, context, None, captures, &mut analysis).map(Some)
		} else {
			self.opaque_session
				.as_ref()
				.map(|contract| {
					opaque::analyze(
						body,
						exprs,
						item,
						context,
						Some((contract, hash == Hash::type_hash(["main"]))),
						captures,
						&mut analysis,
					)
				})
				.transpose()
		};
		let opaque = match proof {
			Ok(proof) => proof,
			Err(mut error) => {
				let at = error.location.get_or_insert(function_at);
				at.source = source;
				at.revision = self.revision;
				if let Some(item) = analysis.missing.and_then(|key| {
					context
						.lookup_meta_by_hash(key)
						.find_map(|m| m.item.as_ref())
				}) {
					use crate::alloc::clone::TryClone;
					self.unenrolled_host = Some((*at, item.try_clone()?));
				}
				self.record_failure(error);
				return Err(error);
			}
		};
		let revision = self.revision;
		let entries = &mut self.entries;
		let sort_helper = &mut self.sort_helper;
		let any_helper = &mut self.any_helper;
		let native_helpers = &mut self.native_helpers;
		let makers = &mut self.makers;
		let unenrolled_host = &mut self.unenrolled_host;
		let async_host = &mut self.async_host;
		let script_await = &mut self.script_await;
		let async_block_value = &mut self.async_block_value;
		let retained_async_move = &mut self.retained_async_move;
		let moved_error = core::cell::Cell::new(None);
		let invalid_break = core::cell::Cell::new(None);
		let self_proof = core::cell::Cell::new(None);
		// The host cannot invoke an anonymous async body directly by function id.
		if matches!(body_kind, BodyKind::Closure { .. })
			&& secondary
				.iter()
				.any(|(h, p)| *h == hash && matches!(p, SecondaryPolicy::HeldAsyncClosure { .. }))
		{
			self.proof_entries.try_push(id)?;
		}
		let result = super::lower::function(
			exprs,
			item,
			captures,
			source,
			revision,
			&mut |request, at| {
				let held_closure = matches!(request, super::lower::Resolve::HeldClosure(_));
				let hash = match request {
					super::lower::Resolve::Script(hash) => match constants.generators.get(&hash) {
						None => hash,
						Some((_, crate::runtime::Call::Generator)) => {
							return generator(entries, native_helpers, makers, hash)
								.map_err(|e| e.at(at));
						}
						Some(_) => {
							return stream(entries, native_helpers, makers, hash)
								.map_err(|e| e.at(at));
						}
					},
					super::lower::Resolve::GeneratorStep(hash)
					| super::lower::Resolve::HeldClosure(hash) => hash,
					super::lower::Resolve::ScriptAwait {
						hash: target,
						refusal,
					} => {
						use crate::alloc::borrow::TryToOwned;
						let target = pool.item_for_hash(target).ok_or_else(|| {
							Error::new(ErrorKind::InvalidCode, "await target identity")
						})?;
						let caller =
							pool.item_for_hash(body_kind.owner(hash)).ok_or_else(|| {
								Error::new(ErrorKind::InvalidCode, "await caller identity")
							})?;
						*script_await =
							Some((at, target.try_to_owned()?, caller.try_to_owned()?, refusal));
						return Err(Error::refused(refusal).at(at));
					}

					super::lower::Resolve::AsyncBlockValue { do_move } => {
						*async_block_value = Some((at, do_move));
						return Err(Error::refused(Refusal::AsyncBlock).at(at));
					}
					super::lower::Resolve::RetainedAsyncMove { variable } => {
						use crate::alloc::borrow::TryToOwned;
						let binding = opaque
							.as_ref()
							.and_then(|p| p.returned_binding(exprs, variable))
							.ok_or_else(|| {
								Error::new(ErrorKind::InvalidCode, "retained async move identity")
							})?;
						*retained_async_move = Some((at, binding.try_to_owned()?));
						return Err(Error::refused(Refusal::AsyncBlock).at(at));
					}
					super::lower::Resolve::AsyncHost { hash, refusal } => {
						if let Some(item) = context
							.lookup_meta_by_hash(hash)
							.find_map(|m| m.item.as_ref())
						{
							use crate::alloc::clone::TryClone;
							*async_host = Some((at, item.try_clone()?, refusal));
						}
						return Err(Error::refused(refusal).at(at));
					}
					super::lower::Resolve::Future(hash)
						if constants.generators.contains_key(&hash) =>
					{
						return stream(entries, native_helpers, makers, hash).map_err(|e| e.at(at));
					}
					super::lower::Resolve::Future(hash) => {
						return future(entries, native_helpers, makers, hash).map_err(|e| e.at(at));
					}
					super::lower::Resolve::HostFuture(host) => {
						return host_future(entries, native_helpers, host).map_err(|e| e.at(at));
					}
					super::lower::Resolve::Join => {
						return join(entries, native_helpers).map_err(|e| e.at(at));
					}
					super::lower::Resolve::WaitTask => {
						return wait_task(entries, native_helpers).map_err(|e| e.at(at));
					}
					super::lower::Resolve::WaitOne => {
						return wait_one(entries, native_helpers).map_err(|e| e.at(at));
					}
					super::lower::Resolve::HostCallable(body) => {
						if entries.len() >= 65_536 {
							return Err(Error::refused(Refusal::CodeLimit).at(at));
						}
						let function = body.function()?;
						let id = entries.len() as u32;
						entries.try_push((Hash::EMPTY, Some(function), None))?;
						return Ok(id);
					}
					super::lower::Resolve::NativeMethod { hash, body } => {
						if let Some(&id) = native_helpers.get(&hash) {
							return Ok(id);
						}
						if entries.len() >= 65_536 {
							return Err(Error::refused(Refusal::CodeLimit).at(at));
						}
						let function = match body {
							super::code::NativeBody::Intrinsic(intrinsic, arity) => {
								super::lower::native_method_function(intrinsic, arity)?
							}
							super::code::NativeBody::Extend => {
								super::lower::sorting::extend_function()?
							}
							super::code::NativeBody::Generated(function) => {
								crate::alloc::Box::into_inner(function)
							}
							super::code::NativeBody::Library(body) => {
								super::lower::library_function(body)?
							}
							super::code::NativeBody::Iterator
							| super::code::NativeBody::OptionMethod
							| super::code::NativeBody::ResultMap => {
								return Err(Error::new(
									ErrorKind::InvalidCode,
									"unprepared method",
								));
							}
							super::code::NativeBody::SplitOnce => {
								super::lower::sorting::split_once_function()?
							}
							super::code::NativeBody::Sort => {
								if entries.len() >= 65_535 {
									return Err(Error::refused(Refusal::CodeLimit).at(at));
								}
								let cmp = entries.len() as u32;
								let comparator = super::lower::native_method_function(
									crate::function::numeric::Call::ProtocolCmp.id(),
									2,
								)?;
								entries.try_push((Hash::EMPTY, Some(comparator), None))?;
								super::lower::sorting::merge_function(Some(cmp))?
							}
						};
						let id = entries.len() as u32;
						// Synthetic adapters are not script entry points. Real script
						// methods remain addressable by their original item hashes.
						entries.try_push((Hash::EMPTY, Some(function), None))?;
						native_helpers.try_insert(hash, id)?;
						return Ok(id);
					}
					super::lower::Resolve::Constructor { hash, tag, arity } => {
						let id = reserve(entries, hash).map_err(|e| e.at(at))?;
						if entries[id as usize].1.is_none() {
							entries[id as usize].1 =
								Some(super::lower::constructor_function(tag, arity)?);
						}
						return Ok(id);
					}
					kind => {
						let cache = match kind {
							super::lower::Resolve::Sort => &mut *sort_helper,
							super::lower::Resolve::Any => &mut *any_helper,
							super::lower::Resolve::Script(_)
							| super::lower::Resolve::HeldClosure(_)
							| super::lower::Resolve::GeneratorStep(_)
							| super::lower::Resolve::AsyncHost { .. }
							| super::lower::Resolve::ScriptAwait { .. }
							| super::lower::Resolve::AsyncBlockValue { .. }
							| super::lower::Resolve::RetainedAsyncMove { .. }
							| super::lower::Resolve::NativeMethod { .. }
							| super::lower::Resolve::HostCallable { .. }
							| super::lower::Resolve::Future(_)
							| super::lower::Resolve::HostFuture(_)
							| super::lower::Resolve::Join
							| super::lower::Resolve::WaitTask
							| super::lower::Resolve::WaitOne
							| super::lower::Resolve::Constructor { .. } => unreachable!(),
						};
						if let Some(id) = *cache {
							return Ok(id);
						}
						let id = u32::try_from(entries.len())
							.map_err(|_| Error::new(ErrorKind::InvalidCode, "synthetic helper"))?;
						let function = match kind {
							super::lower::Resolve::Sort => super::lower::sorting::function(at)?,
							super::lower::Resolve::Any => {
								super::lower::small_forms::any_function()?
							}
							super::lower::Resolve::Script(_)
							| super::lower::Resolve::HeldClosure(_)
							| super::lower::Resolve::GeneratorStep(_)
							| super::lower::Resolve::AsyncHost { .. }
							| super::lower::Resolve::ScriptAwait { .. }
							| super::lower::Resolve::AsyncBlockValue { .. }
							| super::lower::Resolve::RetainedAsyncMove { .. }
							| super::lower::Resolve::NativeMethod { .. }
							| super::lower::Resolve::HostCallable { .. }
							| super::lower::Resolve::Future(_)
							| super::lower::Resolve::HostFuture(_)
							| super::lower::Resolve::Join
							| super::lower::Resolve::WaitTask
							| super::lower::Resolve::WaitOne
							| super::lower::Resolve::Constructor { .. } => unreachable!(),
						};
						entries.try_push((Hash::EMPTY, Some(function), None))?;
						*cache = Some(id);
						return Ok(id);
					}
				};
				if let Some((_, policy)) = secondary.iter().find(|(h, _)| *h == hash) {
					if !(held_closure && matches!(policy, SecondaryPolicy::HeldAsyncClosure { .. }))
					{
						return Err(Error::refused(policy.refusal()).at(at));
					}
				} else if held_closure {
					return Err(Error::refused(Refusal::CallClosure).at(at));
				}

				if context.lookup_function(hash).is_some() {
					if let Some(item) = context
						.lookup_meta_by_hash(hash)
						.find_map(|m| m.item.as_ref())
					{
						use crate::alloc::clone::TryClone;
						*unenrolled_host = Some((at, item.try_clone()?));
					}
					return Err(Error::refused(Refusal::Native).at(at));
				}

				let id = reserve(entries, hash).map_err(|e| e.at(at))?;
				entries[id as usize].2.get_or_insert(at);
				Ok(id)
			},
			constants,
			secondary,
			closures,
			pool,
			context,
			&mut self.transaction,
			&moved_error,
			&invalid_break,
			method.map(|(receiver, _)| receiver),
			&self_proof,
			&mut self.proofs,
			hash,
			opaque.as_ref(),
			self.checked_files,
			self.opaque_session.is_none(),
			has_byte_source,
			if matches!(body_kind, BodyKind::FileAsync { .. })
				|| self.file_entry.is_some()
					&& (matches!(body_kind, BodyKind::AsyncBlock { .. })
						|| matches!(
							constants.generators.get(&hash),
							Some((_, crate::runtime::Call::Stream))
						)
						|| secondary.iter().any(|(h, p)| {
							*h == hash && matches!(p, SecondaryPolicy::HeldAsyncClosure { .. })
						})) {
				super::lower::AwaitPolicy::File
			} else if self.opaque_session.is_some()
				&& (matches!(body_kind, BodyKind::AsyncBlock { .. })
					|| hash == Hash::type_hash(["main"])
					|| constants.async_functions.contains(&hash))
			{
				super::lower::AwaitPolicy::Session
			} else if self.file_entry.is_some() {
				super::lower::AwaitPolicy::FileSync
			} else {
				super::lower::AwaitPolicy::Refuse
			},
		);
		let mut function = match result {
			Ok(function) => function,
			Err(mut error) => {
				// A frame that outgrows its slots is refused at its function.
				if error.refusal == Some(Refusal::CodeLimit) && error.location.is_none() {
					error.location = Some(function_at);
				}
				self.variable_moved = moved_error.get();
				self.invalid_break = invalid_break.get();
				self.record_failure(error);
				return Err(error);
			}
		};

		if let Some(at) = self_proof.get() {
			let (_, associated) =
				method.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "self proof"))?;
			self.self_proofs.try_push((id, hash, associated, at))?;
		}

		if constants.generators.contains_key(&hash) {
			let parameters = u32::try_from(captures.len() + item.args.len())
				.map_err(|_| Error::refused(Refusal::Arity).at(function_at))?;
			self.yields.try_push((id, parameters))?;
			self.transaction.generator_step(id, hash, function_at)?;
		}
		if matches!(self.file_entry, Some(FileEntry::Sync))
			&& matches!(body_kind, BodyKind::Function | BodyKind::PublicFileMain)
			&& hash == Hash::type_hash(["main"])
		{
			function.mark_file_main()?;
		}
		self.entries[id as usize].1 = Some(function);
		if matches!(body_kind, BodyKind::FileAsync { root_main: true }) {
			self.file_entry = Some(FileEntry::Async);
		}
		Ok(())
	}

	pub(super) fn finish(
		mut self,
		context: &Context,
		diagnostics: &mut Diagnostics,
	) -> Result<Program> {
		self.resolve_with_diagnostics(context, diagnostics)?;
		if let Some(error) = self.failure {
			return Err(error);
		}
		debug_assert!(
			self.proofs.ready_to_seal(),
			"unresolved receiver site at sealing"
		);
		for &(key, at) in &self.file_proofs.forwards {
			if !self.file_proofs.identities.contains_key(&key) {
				let error = Error::refused(Refusal::OpaqueArgument).at(at);
				let diagnostic = self.compile_error(error, Span::new(at.start, at.end));
				diagnostics.error(SourceId::new(at.source), diagnostic)?;
				return Err(error);
			}
		}
		if !self.file_proofs.captures.is_empty() {
			return Err(Error::refused(Refusal::OpaqueCapture));
		}
		if self.checked_main && context.opaque.file_dispatch {
			let mut operators = super::code::file_operators::Operators::scan(&self.entries)?;
			let mut missing = None;
			let sealed = self.transaction.seal_file_methods(
				context,
				&mut missing,
				&mut operators,
				&mut |function| {
					let id = u32::try_from(self.entries.len())
						.map_err(|_| Error::refused(Refusal::CodeLimit))?;
					self.entries.try_push((Hash::EMPTY, Some(function), None))?;
					self.proof_entries.try_push(id)?;
					Ok(id)
				},
			);
			if let Err(error) = sealed {
				if let (Some(key), Some(at)) = (missing, error.location) {
					if let Some(item) = context
						.lookup_meta_by_hash(key)
						.find_map(|m| m.item.as_ref())
					{
						use crate::alloc::clone::TryClone;
						self.unenrolled_host = Some((at, item.try_clone()?));
						let diagnostic = self.compile_error(error, Span::new(at.start, at.end));
						diagnostics.error(SourceId::new(at.source), diagnostic)?;
					}
				}
				return Err(error);
			}
			operators.install(
				&mut self.transaction,
				&mut self.entries,
				&mut self.proof_entries,
			)?;
		}
		let mut entry_ineligible = core::mem::take(&mut self.proof_entries);
		self.transaction.seal_generators(&mut entry_ineligible)?;
		for &id in self.transaction.callable_ids.values() {
			entry_ineligible.try_push(id)?;
		}
		// A guessed adapter ID cannot bypass its call site's fill proof.
		if let Some(&id) = self.native_helpers.get(&crate::function::clone::RESIZE) {
			entry_ineligible.try_push(id)?;
		}

		for &(id, item, associated, at) in &self.self_proofs {
			// A later body can expose an ingress into an earlier provisional proof.
			if self.source_uses.contains(&item) || self.source_uses.contains(&associated) {
				return Err(Error::refused(Refusal::Method).at(at));
			}
			entry_ineligible.try_push(id)?;
		}
		for maker in &self.makers {
			let unresolved = || Error::refused(Refusal::UnresolvedFunction);
			let function = if let Makes::Future = maker.kind {
				let body = self.entries[maker.body as usize].1.as_ref();
				let parameters = body.ok_or_else(unresolved)?.parameters;
				super::lower::held::future_function(parameters, maker.body)?
			} else {
				let (_, parameters) = self
					.yields
					.iter()
					.find(|(body, _)| *body == maker.body)
					.ok_or_else(unresolved)?;
				match maker.kind {
					Makes::Generator([step, finish]) => super::lower::held::generator_function(
						*parameters,
						maker.body,
						step,
						finish,
					)?,
					Makes::Stream(waits) => {
						super::lower::held::stream_function(*parameters, maker.body, waits)?
					}
					Makes::Future => return Err(unresolved()),
				}
			};
			self.entries[maker.id as usize].1 = Some(function);
		}
		// A function value a C17e chain calls with the wrong argument count
		// refuses the program, so stock raises its error only if it is called.
		let entries = &self.entries;
		if let Some(at) = self.transaction.wrong_parameters(|id| {
			entries
				.get(id as usize)
				.and_then(|(_, f, _)| f.as_ref())
				.map(|f| f.parameters)
		}) {
			return Err(Error::refused(Refusal::Arity).at(at));
		}
		let mut functions = Vec::new();
		let mut written = Vec::try_with_capacity(self.entries.len())?;
		for (_, function, _) in &mut self.entries.list {
			if let Some(function) = function {
				written.try_push(function)?;
			}
		}
		// A cell of a session can get an iterator that an earlier one made.
		super::lower::held::answer_steps(&mut written, self.opaque_session.is_some())?;
		drop(written);

		for (hash, function, location) in self.entries.list {
			let function = function.ok_or_else(|| {
				let mut error = Error::refused(Refusal::UnresolvedFunction);
				error.location = location;
				error
			})?;
			functions.try_push(hash)?;
			self.transaction.push(function)?;
		}

		let formatting =
			FormatAuthority::new(context.format_snapshot(), !entry_ineligible.is_empty());
		let epoch = Some(context.execution_epoch.snapshot()?);
		let evidence = context.byte_providers.evidence(context)?;
		let mut code = self.transaction.finish()?;
		code.byte_evidence = Some(evidence);
		Ok(Program {
			epoch,
			formatting,
			code,
			functions,
			entry_ineligible,
			sources: Vec::new(),
		})
	}
}

/// The functions of a program, in the order of their numbers.
#[derive(Default)]
struct Entries {
	list: Vec<(Hash, Option<Function>, Option<Location>)>,
	/// The number of each function that has a name.
	ids: crate::hash::Map<u32>,
}

impl core::ops::Deref for Entries {
	type Target = Vec<(Hash, Option<Function>, Option<Location>)>;

	fn deref(&self) -> &Self::Target {
		&self.list
	}
}

impl core::ops::DerefMut for Entries {
	fn deref_mut(&mut self) -> &mut Self::Target {
		&mut self.list
	}
}

fn reserve(entries: &mut Entries, hash: Hash) -> Result<u32> {
	if let Some(&id) = entries.ids.get(&hash) {
		return Ok(id);
	}

	if entries.len() >= 65_536 {
		return Err(Error::refused(Refusal::CodeLimit));
	}

	let id = entries.len() as u32;
	entries.try_push((hash, None, None))?;
	entries.ids.try_insert(hash, id)?;
	Ok(id)
}

/// A function that makes generators or futures, whose body is not lowered yet.
struct Maker {
	id: u32,
	body: u32,
	kind: Makes,
}

enum Makes {
	/// With its step, and the end of a comparison.
	Generator([u32; 2]),
	/// With the function that waits for a step.
	Stream(u32),
	Future,
}

/// Adds a function that no source names, or room for one.
fn add(
	entries: &mut Entries,
	helpers: &mut crate::hash::Map<u32>,
	key: Hash,
	function: Option<Function>,
) -> Result<u32> {
	if entries.len() >= 65_536 {
		return Err(Error::refused(Refusal::CodeLimit));
	}
	let id = entries.len() as u32;
	entries.try_push((Hash::EMPTY, function, None))?;
	helpers.try_insert(key, id)?;
	Ok(id)
}

/// The function that makes the generators of the body `hash`.
#[cold]
#[inline(never)]
fn generator(
	entries: &mut Entries,
	helpers: &mut crate::hash::Map<u32>,
	makers: &mut Vec<Maker>,
	hash: Hash,
) -> Result<u32> {
	use super::lower::held::{generator_key, Beside};
	let key = generator_key(hash);
	if let Some(&id) = helpers.get(&key) {
		return Ok(id);
	}
	let mut ids = [0; 2];
	for (id, beside) in ids.iter_mut().zip([Beside::Step, Beside::Finish]) {
		*id = match helpers.get(&beside.key()) {
			Some(&id) => id,
			None => add(entries, helpers, beside.key(), Some(beside.function()?))?,
		};
	}
	let id = add(entries, helpers, key, None)?;
	let body = reserve(entries, hash)?;
	makers.try_push(Maker {
		id,
		body,
		kind: Makes::Generator(ids),
	})?;
	Ok(id)
}

/// The function that makes the streams of the body `hash`.
#[cold]
#[inline(never)]
fn stream(
	entries: &mut Entries,
	helpers: &mut crate::hash::Map<u32>,
	makers: &mut Vec<Maker>,
	hash: Hash,
) -> Result<u32> {
	use super::lower::held::{generator_key, stream_waits, STREAM_WAITS};
	let key = generator_key(hash);
	if let Some(&id) = helpers.get(&key) {
		return Ok(id);
	}
	let waits = match helpers.get(&STREAM_WAITS) {
		Some(&id) => id,
		None => {
			let task = wait_task(entries, helpers)?;
			let one = wait_one(entries, helpers)?;
			add(
				entries,
				helpers,
				STREAM_WAITS,
				Some(stream_waits(task, one)?),
			)?
		}
	};
	let id = add(entries, helpers, key, None)?;
	let body = reserve(entries, hash)?;
	makers.try_push(Maker {
		id,
		body,
		kind: Makes::Stream(waits),
	})?;
	Ok(id)
}

/// The function that makes the futures of the body `hash`.
#[cold]
#[inline(never)]
fn future(
	entries: &mut Entries,
	helpers: &mut crate::hash::Map<u32>,
	makers: &mut Vec<Maker>,
	hash: Hash,
) -> Result<u32> {
	let key = super::lower::held::generator_key(hash);
	if let Some(&id) = helpers.get(&key) {
		return Ok(id);
	}
	let id = add(entries, helpers, key, None)?;
	let body = reserve(entries, hash)?;
	makers.try_push(Maker {
		id,
		body,
		kind: Makes::Future,
	})?;
	Ok(id)
}

/// The function that makes the futures of a host function.
fn host_future(
	entries: &mut Entries,
	helpers: &mut crate::hash::Map<u32>,
	host: u32,
) -> Result<u32> {
	let key = super::lower::held::host_future_key(host);
	if let Some(&id) = helpers.get(&key) {
		return Ok(id);
	}
	let body = entries.len() as u32;
	let wait = super::lower::held::host_wait(host)?;
	entries.try_push((Hash::EMPTY, Some(wait), None))?;
	let function = super::lower::held::future_function(1, body)?;
	add(entries, helpers, key, Some(function))
}

fn wait_task(entries: &mut Entries, helpers: &mut crate::hash::Map<u32>) -> Result<u32> {
	use super::lower::held::{wait_task, WAIT_TASK};
	match helpers.get(&WAIT_TASK) {
		Some(&id) => Ok(id),
		None => add(entries, helpers, WAIT_TASK, Some(wait_task()?)),
	}
}

fn wait_one(entries: &mut Entries, helpers: &mut crate::hash::Map<u32>) -> Result<u32> {
	use super::lower::held::{wait_one, WAIT_ONE};
	if let Some(&id) = helpers.get(&WAIT_ONE) {
		return Ok(id);
	}
	let task = wait_task(entries, helpers)?;
	add(entries, helpers, WAIT_ONE, Some(wait_one(task)?))
}

/// The function that makes the futures of `join`.
fn join(entries: &mut Entries, helpers: &mut crate::hash::Map<u32>) -> Result<u32> {
	use super::lower::held::{join_body, JOIN};
	if let Some(&id) = helpers.get(&JOIN) {
		return Ok(id);
	}
	let task = wait_task(entries, helpers)?;
	let body = entries.len() as u32;
	entries.try_push((Hash::EMPTY, Some(join_body(task)?), None))?;
	let function = super::lower::held::future_function(1, body)?;
	add(entries, helpers, JOIN, Some(function))
}

/// Compiles `sources` against `context` for the execution core.
///
/// Anything outside the admitted subset is a compile-time refusal: an [`Error`] with
/// kind [`ErrorKind::Unsupported`] and a [`Refusal`] category. Compiler errors are
/// reported to `diagnostics` and returned as [`Refusal::FrontendDiagnostic`]. Nothing
/// falls back to the legacy VM; that choice is the caller's.
///
/// `println!` is admitted only when the context's `::std::io::println` is the std
/// stdio builtin (as installed by [`Context::with_default_modules`]). A capture, disable
/// or custom printer is refused with [`Refusal::Native`]. When no `::std::io::println`
/// function is installed at all, the Rune front end rejects the unresolved call first, and
/// the refusal is [`Refusal::FrontendDiagnostic`].
///
/// Each struct type a program declares takes an identity in a process-wide table: see
/// [`Nominal`](crate::execution::value::Nominal) for its limits.
///
/// `revision` is recorded in every [`Location`] of the program.
pub fn compile(
	sources: &mut Sources,
	context: &Context,
	diagnostics: &mut Diagnostics,
	revision: u64,
) -> Result<Program> {
	compile_inner(sources, context, diagnostics, revision, None)
}

/// Calling convention of the resolved file entry.
#[derive(Clone, Copy)]
pub enum FileEntry {
	/// Use the ordinary complete invocation.
	Sync,
	/// Drive the declared async `main` in slices with a waiting host runtime.
	Async,
	/// A public re-export of a compiled script function.
	ReExport {
		/// The original function ID.
		function: u32,
		/// Drive the target with the file async driver.
		asynchronous: bool,
	},
	/// A public export with a constructor entry, which cannot run as a file.
	Constructor,
}

impl FileEntry {
	/// Find the script function selected by the compiled entry.
	pub fn function(self, program: &Program) -> Option<u32> {
		match self {
			Self::Sync | Self::Async => program.function(Hash::type_hash(["main"])),
			Self::ReExport { function, .. } => Some(function),
			Self::Constructor => None,
		}
	}

	/// Whether the selected entry uses the file async driver.
	pub fn is_async(self) -> bool {
		matches!(
			self,
			Self::Async
				| Self::ReExport {
					asynchronous: true,
					..
				}
		)
	}
}

/// Compile for the file runner. Named async functions may directly await one
/// another and enrolled host calls. A public async root `main` selects the
/// waiting driver.
pub fn compile_file(
	sources: &mut Sources,
	context: &Context,
	diagnostics: &mut Diagnostics,
	revision: u64,
) -> Result<(Program, FileEntry)> {
	file_program(sources, context, diagnostics, revision, None)
}

/// Compile a file entry using an explicit loader for its external modules.
pub fn compile_file_with_loader(
	sources: &mut Sources,
	context: &Context,
	diagnostics: &mut Diagnostics,
	revision: u64,
	loader: &mut dyn SourceLoader,
) -> Result<(Program, FileEntry)> {
	file_program(sources, context, diagnostics, revision, Some(loader))
}

fn file_program(
	sources: &mut Sources,
	context: &Context,
	diagnostics: &mut Diagnostics,
	revision: u64,
	loader: Option<&mut dyn SourceLoader>,
) -> Result<(Program, FileEntry)> {
	let (program, entry, _) = compile_with_entry(
		sources,
		context,
		diagnostics,
		revision,
		None,
		Some(FileEntry::Sync),
		false,
		loader,
	)?;
	Ok((program, entry.unwrap_or(FileEntry::Sync)))
}

// The session entry will be exposed only through a checked ProgramDomain envelope.
pub(crate) fn compile_inner(
	sources: &mut Sources,
	context: &Context,
	diagnostics: &mut Diagnostics,
	revision: u64,
	opaque_session: Option<opaque::Envelope>,
) -> Result<Program> {
	let (program, _, _) = compile_with_entry(
		sources,
		context,
		diagnostics,
		revision,
		opaque_session,
		None,
		false,
		None,
	)?;
	Ok(program)
}

#[derive(Clone, Copy, Default)]
struct SourceBounds {
	count: u32,
	bytes: usize,
}

impl SourceBounds {
	fn include(&mut self, source: &Source) -> Result<()> {
		let bytes = self
			.bytes
			.checked_add(source.as_str().len())
			.and_then(|n| n.checked_add(source.name().len()))
			.ok_or_else(|| Error::refused(Refusal::SourceLimit))?;
		if self.count == 256 || bytes > 16 << 20 || source.name().len() > 255 {
			return Err(Error::refused(Refusal::SourceLimit));
		}
		self.bytes = bytes;
		self.count += 1;
		Ok(())
	}

	fn admit_inserted(&mut self, sources: &Sources) -> Result<()> {
		while let Some(source) = sources.get(SourceId::new(self.count)) {
			self.include(source)?;
		}
		Ok(())
	}
}

struct BoundedLoader<'a> {
	loader: &'a mut dyn SourceLoader,
	bounds: SourceBounds,
	over_limit: bool,
}

impl SourceLoader for BoundedLoader<'_> {
	fn load(
		&mut self,
		sources: &Sources,
		id: SourceId,
		item: &Item,
		span: &dyn Spanned,
	) -> compile::Result<Source> {
		let refuse = || compile::Error::msg(span, "execution source limit exceeded");
		if self.over_limit || self.bounds.admit_inserted(sources).is_err() {
			self.over_limit = true;
			return Err(refuse());
		}
		let source = self.loader.load(sources, id, item, span)?;
		// The indexer owns insertion. Check a prospective source without
		// assigning an ID or charging it as an admitted source here.
		if self.bounds.include_prospective(&source).is_err() {
			self.over_limit = true;
			return Err(refuse());
		}
		Ok(source)
	}
}

impl SourceBounds {
	fn include_prospective(self, source: &Source) -> Result<()> {
		let mut prospective = self;
		prospective.include(source)
	}
}

fn retain_sources(
	sources: &Sources,
	revision: u64,
	bounds: SourceBounds,
) -> Result<Vec<SourceRecord>> {
	let mut retained = Vec::try_with_capacity(bounds.count as usize)?;
	for id in sources.source_ids() {
		let source = sources
			.get(id)
			.ok_or_else(|| Error::new(ErrorKind::InvalidCode, "source identity"))?;
		retained.try_push(SourceRecord {
			id: id.into_index() as u32,
			revision,
			name: String::try_from(source.name())?,
			text: String::try_from(source.as_str())?,
		})?;
	}
	Ok(retained)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn compile_with_entry(
	sources: &mut Sources,
	context: &Context,
	diagnostics: &mut Diagnostics,
	revision: u64,
	opaque_session: Option<opaque::Envelope>,
	file_entry: Option<FileEntry>,
	checked_files: bool,
	loader: Option<&mut dyn SourceLoader>,
) -> Result<(Program, Option<FileEntry>, bool)> {
	let mut bounds = SourceBounds::default();
	bounds.admit_inserted(sources)?;
	let retained = loader
		.is_none()
		.then(|| retain_sources(sources, revision, bounds))
		.transpose()?;
	let mut transaction = CompileTransaction::default();
	transaction.files = opaque_session.is_none();
	let mut proofs = receiver_proofs::Proofs::default();
	if opaque_session.is_some() {
		proofs.in_session();
	}
	let mut collector = Collector {
		checked_files,
		opaque_session,
		file_entry,
		..Collector::new(revision, transaction, proofs)
	};

	let mut unit = UnitBuilder::default();
	let prelude = if context.has_default_modules() {
		Prelude::with_default_prelude()?
	} else {
		Prelude::default()
	};

	let mut pool = Pool::new()?;
	let mut visitor = NoopCompileVisitor::new();
	let mut noop = NoopSourceLoader::default();
	let mut bounded = loader.map(|loader| BoundedLoader {
		loader,
		bounds,
		over_limit: false,
	});
	let loader: &mut dyn SourceLoader = match &mut bounded {
		Some(loader) => loader,
		None => &mut noop,
	};
	let options = Options::default();
	let statics = Statics::new();
	let mut storage = DefaultStorage::default();
	let compiled = compile::compile(
		&mut unit,
		&prelude,
		sources,
		&mut pool,
		context,
		&mut visitor,
		diagnostics,
		loader,
		&options,
		&[],
		&statics,
		&mut storage,
		Some(&mut collector),
	);
	if bounded.is_some_and(|loader| loader.over_limit) {
		return Err(Error::refused(Refusal::SourceLimit));
	}
	compiled?;

	collector.resolve_with_diagnostics(context, diagnostics)?;

	if let Some(error) = collector.failure {
		return Err(error);
	}

	let mut file_entry = collector.file_entry;
	if let Some(target) = collector.file_reexport.filter(|_| !diagnostics.has_error()) {
		if let Some(function) = collector
			.entries
			.iter()
			.position(|(hash, body, _)| *hash == target && body.is_some())
		{
			file_entry = Some(FileEntry::ReExport {
				function: function as u32,
				asynchronous: matches!(file_entry, Some(FileEntry::Async)),
			});
		} else {
			match unit.reexport_is_constructor(target) {
				Some(true) => file_entry = Some(FileEntry::Constructor),
				Some(false) => {}
				None => diagnostics.error(
					SourceId::empty(),
					compile::Error::new(
						Span::empty(),
						compile::ErrorKind::MissingFunctionHash { hash: target },
					),
				)?,
			}
		}
	}

	if diagnostics.has_error() {
		let mut error = Error::refused(Refusal::FrontendDiagnostic);
		for diagnostic in diagnostics.diagnostics() {
			if let crate::diagnostics::Diagnostic::Fatal(fatal) = diagnostic {
				if let Some(compile) = fatal.as_compile_error() {
					let span = compile.span();
					if fatal.source_id() != SourceId::empty() {
						error.location = Some(Location {
							source: fatal.source_id().into_index() as u32,
							revision,
							start: span.start.0,
							end: span.end.0,
						});
					}
					break;
				}
			}
		}

		return Err(error);
	}

	let checked_main = collector.checked_main;
	let mut program = collector.finish(context, diagnostics)?;
	program.sources = match retained {
		Some(retained) if sources.scripts().is_empty() => retained,
		_ => {
			bounds.admit_inserted(sources)?;
			retain_sources(sources, revision, bounds)?
		}
	};
	Ok((program, file_entry, checked_main))
}

#[cfg(test)]
mod numeric_script_tests;

#[cfg(test)]
mod missing_method_tests;
#[cfg(test)]
mod shared_method_tests;

#[cfg(test)]
mod number_method_tests;

#[cfg(test)]
mod iter_terminal_tests;

#[cfg(test)]
mod iter_adapter_tests;

#[cfg(test)]
mod call_arity_tests;

#[cfg(test)]
mod native_dispatch_tests;

#[cfg(test)]
mod receiver_domain_tests;

#[cfg(test)]
mod vec_constructor_tests;

#[cfg(test)]
mod self_receiver_tests;

#[cfg(test)]
mod store_budget_tests;
#[cfg(test)]
mod vec_resize_tests;

#[cfg(test)]
mod capacity_tests;
#[cfg(test)]
mod collection_tests;
#[cfg(test)]
mod held_iterator_tests;
#[cfg(test)]
mod packed_value_tests;
#[cfg(test)]
mod text_function_tests;

#[cfg(test)]
mod proven_receiver_tests;

#[cfg(test)]
mod store_budget_string_tests;

#[cfg(test)]
mod frame_budget_tests;

#[cfg(test)]
mod collection_get_tests;

#[cfg(test)]
mod string_builder_tests;

#[cfg(test)]
mod vector_sort_and_held;

#[cfg(test)]
mod host_callable_tests;

#[cfg(test)]
#[test]
fn a_held_async_closure_body_is_private_to_its_await() {
	let context = Context::with_default_modules().unwrap();
	let mut sources = Sources::new();
	sources
		.insert(
			crate::Source::memory("pub async fn main(){let f=(async || 11)(); f.await}").unwrap(),
		)
		.unwrap();
	let (program, _) = compile_file(&mut sources, &context, &mut Diagnostics::new(), 1).unwrap();
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	assert_eq!(program.functions.len(), 2);
	for id in 0..2 {
		assert!(program.code.function(id).is_some());
		assert_eq!(program.entry_eligible(id), id == main);
	}
}
