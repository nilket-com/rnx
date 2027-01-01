//! File-only host registrations and the one-program checked main entry.
use super::*;
use crate::compile::{ContextError, SourceLoader};
use crate::execution::{
	frontend::{FileEntry, SourceRecord},
	heap::{FormatLimits, RootView, ViewLimits},
	value::Type,
};
use crate::function::host::HostOutputKind;
use crate::runtime::FunctionHandler;
use crate::{Hash, Module};

#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
#[doc(hidden)]
pub use crate::execution::region::cache::initialize_image_thread;

pub(crate) struct Reader {
	pub(crate) hash: Hash,
	pub(crate) original: FunctionHandler,
	pub(crate) session: FunctionHandler,
	pub(crate) file: FunctionHandler,
}

/// Install modules once while holding the exclusive file context. The ordinary
/// Context itself always retains its original and session-safe registrations.
pub struct Installer<'a> {
	context: &'a mut Context,
	readers: Vec<Reader>,
}
impl<'a> Installer<'a> {
	/// Begin after installing the file's standard modules and argv environment.
	pub fn new(context: &'a mut Context) -> Self {
		Self {
			context,
			readers: Vec::new(),
		}
	}
	/// A failed installation cannot contribute a file reader.
	pub fn install(&mut self, mut module: Module) -> core::result::Result<(), ContextError> {
		self.readers.try_reserve(module.file_readers.len())?;
		let readers = core::mem::take(&mut module.file_readers);
		self.context.install(module)?;
		for reader in readers {
			self.readers.try_push(reader)?;
		}
		Ok(())
	}
	/// Seal the exact final context revision after all builders ran.
	pub fn finish(self) -> Result<FileModules> {
		Ok(FileModules {
			epoch: self.context.execution_epoch.snapshot()?,
			readers: self.readers,
		})
	}
}

/// Does not expose file-specific handlers or an unrestricted runtime snapshot.
pub struct FileModules {
	epoch: Epoch,
	readers: Vec<Reader>,
}
/// A compiled ordinary entry or a sealed entry with no transferable program.
pub enum FileProgram {
	/// Ordinary sync or async file entry.
	Ordinary(Program, FileEntry),
	/// Checked sync or async main with sealed invocation authority.
	Checked(CheckedMain),
}
impl FileModules {
	/// Inspect the effective host bindings of the sealed file context, including resolvable names without a file handler.
	#[cfg(feature = "file-provider-metadata")]
	#[doc(hidden)]
	pub fn inventory(&self, context: &Context) -> Result<std::vec::Vec<std::string::String>> {
		use crate::compile::meta::Kind;
		if context.execution_epoch.snapshot()? != self.epoch {
			return Err(invalid());
		}
		let mut rows = std::vec::Vec::new();
		for meta in context.file_inventory_metas() {
			let Some(item) = &meta.item else { continue };
			let path = std::format!("{item}");
			if !["::polars::", "::candle::", "::interchange::"]
				.iter()
				.any(|p| path.starts_with(p))
			{
				continue;
			}
			let key = meta.hash;
			let Kind::Function { .. } = &meta.kind else {
				continue;
			};
			let host = context.host(key);
			// The installed ABI still has no general direct-call operation.
			if host.is_some_and(|h| h.signature.output == HostOutputKind::Direct) {
				rows.push(std::format!("{path}\tresolution\t\t\t\t"));
				continue;
			}
			let reader = self.readers.iter().any(|r| r.hash == key);
			let native = |t: Option<&crate::function::host::opaque::NativeType>| {
				t.map(|v| std::format!("{}", v.info)).unwrap_or_default()
			};
			let owner = native(context.opaque.methods.get(&key));
			let input = native(context.opaque.producer_inputs.get(&key));
			let output = native(
				context
					.opaque
					.producer_outputs
					.get(&key)
					.or_else(|| context.opaque.factories.get(&key)),
			);
			let error = native(context.opaque.method_errors.get(&key));
			let output = if host.is_some_and(|h| {
				h.signature.file_method_argument() == Some(crate::host::HostType::Bool)
			}) {
				owner.clone()
			} else {
				output
			};
			let shape = match host {
				None => "resolution",
				Some(h) => {
					use crate::function::host::{
						HostOutputKind as Out, HostType::*, OutputCertificate as Cert,
					};
					match (
						&h.signature.arguments[..usize::from(h.signature.arity)],
						h.signature.output,
						h.certificate,
					) {
						([], Out::OpaqueOwned, None) if reader => "file-factory",
						([OpaqueShared, Bool], Out::OpaqueOwned, None)
							if reader && !owner.is_empty() =>
						{
							"bool-builder"
						}
						([], Out::OpaqueOwned, None) => "session-factory",
						([OpaqueShared], Out::ScalarResultNative(I64), None) => "session-result",
						([OwnedTreeInput, String], Out::OpaqueResultString, None) if reader => {
							"direct-shape"
						}
						([String, OwnedTreeInput], Out::OpaqueResultString, None) if reader => {
							"csv"
						}
						([String, OwnedTreeInput], Out::OpaqueResultString, None) => "panic-csv",
						([String], Out::OpaqueResultString, None) if reader => "load",
						([OpaqueShared, OwnedTreeInput, String], Out::OpaqueResultString, None) => {
							"columns"
						}
						([OpaqueShared, OwnedTreeInput], Out::OpaqueResultString, None)
							if reader =>
						{
							"named-producer"
						}
						([OpaqueShared, OpaqueShared], Out::OpaqueResultString, None) if reader => {
							if input == output {
								"forward"
							} else {
								"native-pair"
							}
						}
						([OpaqueShared], Out::OpaqueResultString, None) if reader => "unary",
						([OpaqueShared], Out::OpaqueResultString, None) if !input.is_empty() => {
							"convert"
						}
						([OpaqueShared], Out::Scalar(I64), None) => "integer",
						([OpaqueShared], Out::Scalar(String), None)
							if owner == "::polars::Error" =>
						{
							"session-error-text"
						}
						([OpaqueShared], Out::Scalar(String), None)
							if path.ends_with("::__opaque_display") =>
						{
							"display"
						}
						([OpaqueShared], Out::Scalar(String), None) => "text",
						([OpaqueShared], Out::Dynamic, Some(c)) if c == Cert::I64_PAIR => "pair",
						([OpaqueShared], Out::Dynamic, Some(c)) if c == Cert::I64_TRIPLE => {
							"triple"
						}
						([OpaqueShared], Out::Dynamic, Some(c)) if c == Cert::STRING_LIST => {
							"names"
						}
						_ => return Err(invalid()),
					}
				}
			};
			rows.push(std::format!(
				"{path}\t{shape}\t{owner}\t{input}\t{output}\t{error}"
			));
		}
		rows.sort();
		Ok(rows)
	}

	/// Compile a single execution attempt with the actual file loader.
	pub fn compile(
		&self,
		sources: &mut Sources,
		context: &Context,
		diagnostics: &mut Diagnostics,
		revision: u64,
		loader: &mut dyn SourceLoader,
	) -> Result<FileProgram> {
		if context.execution_epoch.snapshot()? != self.epoch {
			return Err(invalid());
		}
		let (mut program, entry, checked) = frontend::compile_with_entry(
			sources,
			context,
			diagnostics,
			revision,
			None,
			Some(FileEntry::Sync),
			!self.readers.is_empty(),
			Some(loader),
		)?;
		let entry = entry.unwrap_or(FileEntry::Sync);
		if !checked {
			return Ok(FileProgram::Ordinary(program, entry));
		}
		let refuse = || Error::refused(super::super::error::Refusal::OpaqueEntry);
		if (entry.is_async() && !context.opaque.file_dispatch) || program.epoch != Some(self.epoch)
		{
			return Err(refuse());
		}
		let mut runtime = context.execution_runtime()?;
		let rt = Arc::get_mut(&mut runtime.inner).ok_or_else(invalid)?;
		let mut selected = false;
		let (bindings, mut methods) = program.code.file_host_bindings_mut();
		for binding in bindings.iter_mut() {
			let unary = context.opaque.file_unary.get(&binding.hash);
			if (context.opaque.producer_inputs.contains_key(&binding.hash)
				&& binding.signature.arity == 1)
				|| (context.opaque.producer_outputs.contains_key(&binding.hash)
					&& unary.is_none()
					&& binding.signature.file_method_argument().is_none())
			{
				// The shared producer already has its checked handler in the
				// execution runtime. Dynamic lookup still pins the original
				// registration until we certify that same replacement here.
				if !context.host(binding.hash).is_some_and(|b| binding.same(b))
					|| !rt
						.function(&binding.hash)
						.is_some_and(|f| binding.handler.same_allocation(f))
				{
					return Err(refuse());
				}
				let original = context.lookup_function(binding.hash).ok_or_else(refuse)?;
				methods.replace(binding.hash, original, &binding.handler)?;
				continue;
			}
			// A session-safe zero-argument factory has no alternate FILE
			// reader. Require its original allocation, so an inert or missing
			// reader can never pass through this case.
			if context.opaque.file_dispatch
				&& binding.signature.output == HostOutputKind::OpaqueOwned
				&& binding.signature.arity == 0
				&& context
					.lookup_function(binding.hash)
					.is_some_and(|original| original.same_allocation(&binding.handler))
			{
				let owner = context
					.opaque
					.factories
					.get(&binding.hash)
					.ok_or_else(refuse)?;
				let registration = context.opaque.types.get(&owner.hash).ok_or_else(refuse)?;
				if !context.host(binding.hash).is_some_and(|b| binding.same(b))
					|| registration.descriptor.type_id != owner.id
					|| !context
						.lookup_function(registration.witness_key)
						.is_some_and(|h| h.same_allocation(&registration.witness))
				{
					return Err(refuse());
				}
				selected = true;
				continue;
			}
			match binding.signature.output {
				HostOutputKind::OpaqueResultString
				| HostOutputKind::OpaqueOwned
				| HostOutputKind::Direct => {
					let reader = self
						.readers
						.iter()
						.find(|r| {
							r.hash == binding.hash
								&& binding.handler.same_allocation(&r.session)
								&& context
									.lookup_function(r.hash)
									.is_some_and(|h| h.same_allocation(&r.original))
								&& context.host(r.hash).is_some_and(|b| binding.same(b))
						})
						.ok_or_else(refuse)?;
					if binding.policy == crate::host::InputPolicy::TypedFile {
						use crate::runtime::conversion::{Conversion as C, Parameter as P};
						// The reader authenticates the function even when it has no
						// receiver or native result. Pin each native argument and
						// result witness before substituting any runtime handlers.
						let plan = context
							.opaque
							.typed_call(&reader.original)
							.ok_or_else(refuse)?;
						let output = plan.output.success().ok_or_else(refuse)?;
						let check = |c: C| match c {
							c if c.is_bytes() => true,
							C::Any(hash, id) => context.opaque.types.get(&hash).is_some_and(|r| {
								r.descriptor.type_id == id
									&& context
										.lookup_function(r.witness_key)
										.is_some_and(|f| f.same_allocation(&r.witness))
							}),
							_ => true,
						};
						let owner = context
							.opaque
							.factories
							.get(&reader.hash)
							.or_else(|| context.opaque.methods.get(&reader.hash));
						if binding.signature.output != HostOutputKind::Direct
							|| !reader.original.same_allocation(&reader.file)
							|| plan.arguments.len() != usize::from(binding.signature.arity)
							|| !plan.arguments.iter().all(|p| match p {
								P::FromValue(c) | P::Shared(c) | P::Exclusive(c) => {
									c.leaves(&check)
								}
							})
							|| !output.leaves(&check)
							|| owner.is_some_and(|t| !check(C::Any(t.hash, t.id)))
						{
							return Err(refuse());
						}
					} else if binding.signature.output == HostOutputKind::Direct
						&& binding.signature.arity == 0
						&& !context.opaque.factories.contains_key(&reader.hash)
					{
						if context.opaque.methods.contains_key(&reader.hash)
							|| !reader.original.same_allocation(&reader.file)
							|| !reader.original.static_predicate()
						{
							return Err(refuse());
						}
					} else if binding.signature.output == HostOutputKind::Direct {
						let native = context
							.opaque
							.factories
							.get(&reader.hash)
							.or_else(|| context.opaque.methods.get(&reader.hash))
							.ok_or_else(refuse)?;
						let registration =
							context.opaque.types.get(&native.hash).ok_or_else(refuse)?;
						// A read of a variable-size owner cannot produce another
						// native value, acquire an exclusive borrow or take arguments.
						let scalar_read = binding.signature.arity == 1
							&& context.opaque.methods.contains_key(&reader.hash)
							&& native.scalar_read(&reader.original);
						if !reader.original.same_allocation(&reader.file)
							|| (registration.descriptor.inline.is_none() && !scalar_read)
							|| registration.descriptor.type_id != native.id
							|| !context
								.lookup_function(registration.witness_key)
								.is_some_and(|f| f.same_allocation(&registration.witness))
						{
							return Err(refuse());
						}
					} else if binding.signature.output == HostOutputKind::OpaqueOwned {
						let factory = binding.signature.arity == 0;
						let ty = if factory {
							context.opaque.factories.get(&reader.hash)
						} else {
							context.opaque.methods.get(&reader.hash)
						};
						let valid = ty
							.and_then(|t| context.opaque.types.get(&t.hash))
							.is_some_and(|r| {
								r.descriptor.display.is_none()
									&& context
										.lookup_function(r.witness_key)
										.is_some_and(|h| h.same_allocation(&r.witness))
									&& reader.original.same_allocation(&reader.file)
									&& (factory
										|| binding.signature.file_method_argument()
											== Some(crate::host::HostType::Bool))
							});
						if !valid {
							return Err(refuse());
						}
					} else if let Some(handler) = unary {
						if !handler.same_allocation(&reader.file)
							|| binding.signature.arity != 1
							|| !binding.signature.shared_producer()
						{
							return Err(refuse());
						}
					} else if binding.signature.arity == 1 {
						let valid = context
							.opaque
							.factories
							.get(&reader.hash)
							.and_then(|ty| context.opaque.types.get(&ty.hash))
							.is_some_and(|r| {
								r.descriptor.display.is_none()
									&& r.witness_key == reader.hash
									&& r.witness.same_allocation(&reader.file)
							});
						if !valid {
							return Err(refuse());
						}
					}
					methods.replace(reader.hash, &reader.original, &reader.file)?;
					rt.replace_execution_handler(reader.hash, reader.file.clone())?;
					binding.handler = reader.file.clone();
					selected = true;
				}
				HostOutputKind::ScalarResultNative(_) if context.opaque.file_dispatch => {
					let owner = context
						.opaque
						.methods
						.get(&binding.hash)
						.ok_or_else(refuse)?;
					let error = context
						.opaque
						.method_errors
						.get(&binding.hash)
						.ok_or_else(refuse)?;
					if !context
						.lookup_function(binding.hash)
						.is_some_and(|h| h.same_allocation(&binding.handler))
						|| ![owner, error].iter().all(|ty| {
							context
								.opaque
								.types
								.get(&ty.hash)
								.is_some_and(|r| r.descriptor.type_id == ty.id)
						}) {
						return Err(refuse());
					}
					selected = true;
				}
				HostOutputKind::ScalarResultNative(_) => return Err(refuse()),
				_ => {}
			}
		}
		// A typed factory can produce the receiver without ever calling
		// its original file factory. After all substitutions, pin the exact
		// inactive alternate for that factory in this private runtime. The
		// registration above already checked the original in Context. Never
		// activate an unselected constructor to import a builder's result.
		for binding in bindings {
			if binding.signature.file_method_argument() != Some(crate::host::HostType::Bool) {
				continue;
			}
			let owner = context
				.opaque
				.methods
				.get(&binding.hash)
				.ok_or_else(refuse)?;
			let reg = context.opaque.types.get(&owner.hash).ok_or_else(refuse)?;
			let effective = rt.function(&reg.witness_key).ok_or_else(refuse)?;
			if effective.same_allocation(&reg.witness) {
				continue;
			}
			let witness = self
				.readers
				.iter()
				.find(|r| {
					r.hash == reg.witness_key
						&& r.original.same_allocation(&reg.witness)
						&& r.session.same_allocation(effective)
				})
				.ok_or_else(refuse)?
				.session
				.clone();
			rt.opaque
				.types
				.get_mut(&owner.hash)
				.ok_or_else(refuse)?
				.witness = witness;
		}
		if !selected {
			return Err(refuse());
		}
		let function = entry.function(&program).ok_or_else(refuse)?;
		Ok(FileProgram::Checked(CheckedMain {
			asynchronous: entry.is_async(),
			program,
			runtime,
			function,
		}))
	}
}
/// This entry can only start public main with a vector built from plain text.
pub struct CheckedMain {
	asynchronous: bool,
	program: Program,
	runtime: ExecutionRuntime,
	function: u32,
}
/// A terminal outcome reported through the ordinary file renderer.
pub enum FileOutcome {
	/// The file returned a plain result.
	Complete,
	/// The invocation failed after preparation.
	Failed {
		/// Located engine error.
		error: super::super::error::Error,
		/// Primary diagnostic materialized against the owning member.
		message: String,
		/// Remaining hard fuel.
		remaining: Option<usize>,
	},
	/// The caller canceled at a slice boundary.
	Interrupted,
}
/// One context-bound invocation, with all roots kept private.
pub struct FileRun {
	domain: ProgramDomain,
	key: Option<ProgramKey>,
	function: u32,
	argv: DomainRoot,
	result: Option<DomainRoot>,
}
impl CheckedMain {
	/// An async file needs a loan of the file driver's wait runtime.
	pub fn is_async(&self) -> bool {
		self.asynchronous
	}

	/// Construct the private Store and argument ownership before effects.
	pub fn prepare(
		self,
		argv: &[std::string::String],
		limits: Limits,
		native: bool,
	) -> Result<FileRun> {
		let protocols = self
			.runtime
			.inner
			.opaque
			.file_dispatch
			.then(|| self.runtime.inner.clone());
		let mut domain = ProgramDomain::new(limits, ExecutorLimits::default(), self.runtime)?;
		domain.store.file_protocols = protocols;
		domain.executor.set_native_enabled(native);
		domain
			.executor
			.set_format_limits(FormatLimits::permissive());
		let key = ProgramKey {
			domain: domain.id,
			code: self.program.code.id(),
		};
		domain.executor.validate_member_bytes(&self.program.code)?;
		domain.programs.try_push(Member {
			program: self.program,
			leased: true,
			session: None,
			may_escape: false,
		})?;
		let mut children = Vec::try_with_capacity(argv.len())?;
		for text in argv {
			let slot = domain.reserve_root()?;
			let root = domain.store.root_string(text)?;
			children.try_push(domain.publish(slot, root))?;
		}
		let slot = domain.reserve_root()?;
		let vector = {
			let reg = domain.registry.borrow();
			let mut values = Vec::try_with_capacity(children.len())?;
			for child in &children {
				values.try_push(domain.check(&reg, child)?)?
			}
			domain.store.root_list(Type::Vec, &values)?
		};
		let argv = domain.publish(slot, vector);
		drop(children);
		domain.drain()?;
		Ok(FileRun {
			domain,
			key: Some(key),
			function: self.function,
			argv,
			result: None,
		})
	}
}
impl FileRun {
	/// File and span data without exposing the underlying program.
	pub fn sources(&self) -> &[SourceRecord] {
		self.domain.programs[0].program.sources()
	}
	/// Start once with the caller's full fuel. The ready hook runs only after
	/// preparation, before the first instruction. A false return cancels.
	#[allow(clippy::result_large_err)] // Preserve the typed pre-effect admission failure.
	pub fn drive(
		&mut self,
		fuel: usize,
		ready: impl FnOnce(&[SourceRecord]) -> bool,
		mut interrupted: impl FnMut() -> bool,
	) -> core::result::Result<FileOutcome, StartError> {
		let key = self.key.take().ok_or_else(invalid)?;
		let mut invocation = self
			.domain
			.start(&key, self.function, &[&self.argv], fuel)?;
		if !ready(invocation.programs[0].program.sources()) {
			invocation.cancel();
			return Ok(FileOutcome::Interrupted);
		}
		loop {
			if interrupted() {
				invocation.cancel();
				return Ok(FileOutcome::Interrupted);
			}
			match invocation.resume(core::num::NonZeroUsize::new(1024).unwrap()) {
				CrossOutcome::Limited => {}
				CrossOutcome::Complete(root) => {
					self.result = Some(root);
					return Ok(FileOutcome::Complete);
				}
				CrossOutcome::Failed(f) => {
					let message =
						crate::alloc::fmt::try_format(format_args!("{}", f.primary_message()))
							.map_err(Error::from)?;
					return Ok(FileOutcome::Failed {
						error: f.failure.error,
						message,
						remaining: f.failure.remaining_work,
					});
				}
			}
		}
	}
	/// A read-only result view tied to this invocation.
	pub fn result(&self, limits: ViewLimits) -> Result<RootView<'_>> {
		self.domain
			.view(self.result.as_ref().ok_or_else(invalid)?, limits)
	}
	/// Release every root and the single program, including after failure.
	pub fn close(mut self) -> Result<()> {
		self.domain.close()
	}
}

#[cfg(test)]
mod binding_tests;

#[cfg(test)]
mod tests {
	use super::*;
	use crate as rune;
	use crate::execution::error::Refusal;

	#[derive(crate::Any)]
	#[rune(item = ::fixture)]
	struct Item;

	#[test]
	fn file_static_predicate_has_no_owner_or_session_authority() {
		use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};
		static CALLS: AtomicUsize = AtomicUsize::new(0);
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_crate("fixture").unwrap();
		module.ty::<Item>().unwrap();
		module
			.function("wrong", || 1i64)
			.build_associated::<Item>()
			.unwrap();
		assert!(module.file_static_predicate::<Item>("wrong").is_err());
		module
			.function("arg", |a: bool| a)
			.build_associated::<Item>()
			.unwrap();
		assert!(module.file_static_predicate::<Item>("arg").is_err());
		module
			.function("check", || {
				CALLS.fetch_add(1, SeqCst);
				true
			})
			.build_associated::<Item>()
			.unwrap();
		assert!(module.file_static_predicate::<Item>("other").is_err());
		module.file_static_predicate::<Item>("check").unwrap();
		assert!(module.file_static_predicate::<Item>("check").is_err());
		let mut installer = Installer::new(&mut context);
		installer.install(module).unwrap();
		let mut files = installer.finish().unwrap();
		assert!(!context
			.opaque
			.types
			.contains_key(&<Item as crate::TypeHash>::HASH));
		let compile = |files: &FileModules, src: &str| {
			let mut sources = Sources::new();
			sources.insert(crate::Source::memory(src).unwrap()).unwrap();
			files.compile(
				&mut sources,
				&context,
				&mut Diagnostics::new(),
				1,
				&mut crate::compile::NoopSourceLoader::default(),
			)
		};
		let src = r#"pub fn main(args) { if !fixture::Item::check() { panic!("false"); } }"#;
		let FileProgram::Checked(main) = compile(&files, src).unwrap() else {
			panic!("static call needs the sealed handler")
		};
		assert_eq!(CALLS.load(SeqCst), 0);
		let mut vm = main.prepare(&[], Limits::default(), false).unwrap();
		assert!(matches!(
			vm.drive(10000, |_| true, || false).unwrap(),
			FileOutcome::Complete
		));
		vm.close().unwrap();
		assert_eq!(CALLS.load(SeqCst), 1);
		for bad in [
			"pub fn main(args){ let f = fixture::Item::check; f() }",
			"pub async fn main(args){ fixture::Item::check() }",
			"pub fn main(args){ fixture::Item::check(true) }",
		] {
			assert!(compile(&files, bad).is_err(), "{bad}");
		}
		files.readers[0].file = files.readers[0].session.clone();
		assert_eq!(
			compile(&files, src).err().unwrap().refusal,
			Some(Refusal::OpaqueEntry)
		);
		assert_eq!(CALLS.load(SeqCst), 1);
	}

	#[test]
	fn direct_frames_use_the_enrolled_width_and_owner() {
		use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};
		static CALLED: AtomicUsize = AtomicUsize::new(0);
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_crate("fixture").unwrap();
		module.ty::<Item>().unwrap();
		let mut source = std::string::String::from("pub fn main(args){");
		macro_rules! register {
			($name:literal, $($arg:ident),*) => {{
				let width: &[&str] = &[$(stringify!($arg)),*];
				module.function($name, |$($arg:i64),*| {
					let values:&[i64]=&[$($arg),*];
					for (i,&value) in values.iter().enumerate() {
						assert_eq!(i as i64 + 1,value);
					}
					CALLED.fetch_or(1 << values.len(), SeqCst);
					Item
				}).build_associated::<Item>().unwrap();
				module.file_inline_call::<Item>($name,width.len() as u8).unwrap();
				let args=(1..=width.len()).map(|i| std::format!("{i}")).collect::<std::vec::Vec<_>>().join(",");
				source.push_str(&std::format!("let h=fixture::Item::{}({args});drop(h);",$name));
			}};
		}
		register!("make0",);
		register!("make1", a);
		register!("make2", a, b);
		register!("make3", a, b, c);
		register!("make4", a, b, c, d);
		register!("make5", a, b, c, d, e);
		register!("make6", a, b, c, d, e, f);
		register!("make7", a, b, c, d, e, f, g);
		source.push_str("42}");
		let mut installer = Installer::new(&mut context);
		installer.install(module).unwrap();
		let files = installer.finish().unwrap();
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(&source).unwrap())
			.unwrap();
		let FileProgram::Checked(main) = files
			.compile(
				&mut sources,
				&context,
				&mut Diagnostics::new(),
				1,
				&mut crate::compile::NoopSourceLoader::default(),
			)
			.unwrap()
		else {
			panic!("ordinary")
		};
		assert_eq!(CALLED.load(SeqCst), 0);
		let mut vm = main.prepare(&[], Limits::default(), false).unwrap();
		assert!(matches!(
			vm.drive(10000, |_| true, || false).unwrap(),
			FileOutcome::Complete
		));
		vm.close().unwrap();
		assert_eq!(CALLED.load(SeqCst), 255);
	}

	#[test]
	fn typed_group_selects_receivers_and_both_registered_result_arms() {
		#[derive(crate::Any)]
		#[rune(item=::fixture)]
		struct Buffer(i64);
		#[derive(crate::Any)]
		#[rune(item=::fixture)]
		struct Problem(i64);
		let mut context = Context::with_default_modules().unwrap();
		let mut m = Module::with_crate("fixture").unwrap();
		m.ty::<Buffer>().unwrap();
		m.opaque_type::<Problem>(|_| 128, |_, _| Ok(())).unwrap();
		m.function("ready", || true)
			.build_associated::<Buffer>()
			.unwrap();
		m.file_static_predicate::<Buffer>("ready").unwrap();
		m.function("unused", || Buffer(0))
			.build_associated::<Buffer>()
			.unwrap();
		m.file_fixed_family::<Buffer>(&["unused"], &[]).unwrap();
		m.function("make", Buffer)
			.build_associated::<Buffer>()
			.unwrap();
		m.associated_function("value", |a: &Buffer| a.0).unwrap();
		m.associated_function("value", |a: &Problem| a.0 + 1)
			.unwrap();
		m.associated_function("set", |a: &mut Buffer, n: i64| a.0 = n)
			.unwrap();
		m.associated_function("sum", |a: &Buffer, b: &Buffer| a.0 + b.0)
			.unwrap();
		m.associated_function("choose", |a: &Buffer, yes: bool| {
			if yes {
				Ok(Buffer(a.0))
			} else {
				Err(Problem(a.0))
			}
		})
		.unwrap();
		m.associated_function("number", |a: &Buffer, v: crate::runtime::Value| {
			a.0 + v.as_integer::<i64>().unwrap()
		})
		.unwrap();
		m.associated_function("take", |a: Buffer| a.0).unwrap();
		m.associated_function(
			&crate::runtime::Protocol::INDEX_GET,
			|a: &Buffer, k: crate::runtime::Value| -> core::result::Result<Buffer, Problem> {
				Ok(Buffer(a.0 + k.as_integer::<i64>().unwrap()))
			},
		)
		.unwrap();
		m.associated_function(&crate::runtime::Protocol::ADD, |a: &Buffer, b: &Buffer| {
			Buffer(a.0 + b.0)
		})
		.unwrap();
		// A dynamic operand must still point at the original native
		// allocation. The wrapper has no access to an enclosing VM.
		fn check_isolation(value: crate::runtime::Value) {
			let Err(error) = value.into_iter() else {
				panic!("unexpected legacy iterator");
			};
			assert!(matches!(
				error.error().kind(),
				crate::runtime::VmErrorKind::MissingInterfaceEnvironment
			));
		}
		m.associated_function("bump", |a: &Buffer, v: crate::runtime::Value| {
			check_isolation(v.clone());
			v.borrow_mut::<Buffer>().unwrap().0 += a.0;
		})
		.unwrap();
		m.associated_function("inner", |a: &Buffer, v: crate::runtime::Value| {
			a.0 + v.downcast::<Buffer>().unwrap().0
		})
		.unwrap();
		fn raised(
			n: i64,
		) -> core::result::Result<core::result::Result<Buffer, Problem>, crate::runtime::VmError>
		{
			match n {
				0 => Err(crate::runtime::VmError::panic("outer failure")),
				1 => Ok(Err(Problem(n))),
				_ => Ok(Ok(Buffer(n))),
			}
		}
		m.function("raised", raised).build().unwrap();
		m.function(
			"untyped",
			|| -> core::result::Result<crate::runtime::Value, crate::runtime::VmError> {
				panic!("unknown output must be refused before entry")
			},
		)
		.build()
		.unwrap();
		m.function("bundle", |v: i64| Some((v, std::vec![Buffer(v)])))
			.build()
			.unwrap();
		m.function(
			"checked",
			|v: i64| if v >= 0 { Ok(v) } else { Err(Problem(v)) },
		)
		.build()
		.unwrap();
		m.associated_function("tree", |a: &Buffer| -> core::result::Result<_, Problem> {
			Ok(Some((a.0, std::vec![Buffer(a.0 + 1)])))
		})
		.unwrap();
		m.associated_function(&crate::runtime::Protocol::CMP, |a: &Buffer, b: &Buffer| {
			a.0.cmp(&b.0)
		})
		.unwrap();
		m.associated_function(
			&crate::runtime::Protocol::PARTIAL_CMP,
			|a: &Buffer, b: &Buffer| (a.0 != 0).then(|| a.0.cmp(&b.0)),
		)
		.unwrap();
		m.associated_function(&crate::runtime::Protocol::EQ, |a: &Buffer, b: &Buffer| {
			a.0 == b.0
		})
		.unwrap();
		m.associated_function(
			&crate::runtime::Protocol::SUB_ASSIGN,
			|a: &mut Buffer, b: &Buffer| a.0 -= b.0,
		)
		.unwrap();
		m.associated_function(
			&crate::runtime::Protocol::MUL,
			|a: &Buffer, b: crate::runtime::Value| -> core::result::Result<_, Problem> {
				check_isolation(b.clone());
				Ok(Buffer(a.0 * b.as_integer::<i64>().unwrap()))
			},
		)
		.unwrap();
		m.associated_function("map", |_: &Buffer, _: crate::runtime::Function| -> i64 {
			panic!("callback provider must be refused before entry")
		})
		.unwrap();
		m.associated_function("unbound", |_: &Buffer| crate::runtime::Value::from(1i64))
			.unwrap();
		m.associated_function(
			&crate::runtime::Protocol::HASH,
			|_: &Buffer, _: &mut crate::runtime::Hasher| (),
		)
		.unwrap();
		m.file_group_type::<Buffer>().unwrap();
		m.file_group_type::<Problem>().unwrap();
		m.file_typed_calls().unwrap();
		let mut installer = Installer::new(&mut context);
		installer.install(m).unwrap();
		let mut files = installer.finish().unwrap();
		let compile = |files: &FileModules, src: &str| {
			let mut sources = Sources::new();
			sources.insert(crate::Source::memory(src).unwrap()).unwrap();
			files.compile(
				&mut sources,
				&context,
				&mut Diagnostics::new(),
				1,
				&mut crate::compile::NoopSourceLoader::default(),
			)
		};
		assert_eq!(
			compile(&files, "pub fn main(a){fixture::untyped()}")
				.err()
				.unwrap()
				.refusal,
			Some(Refusal::Native)
		);
		let held = "fn f(){let p=fixture::Buffer::ready; p()} pub fn main(a){f()}";
		assert_eq!(
			compile(&files, held).err().unwrap().refusal,
			Some(Refusal::OpaqueEntry)
		);
		let helper = r#"fn f(){fixture::Buffer::ready()} pub fn main(a){
			let g=||fixture::Buffer::ready();
			if !f() || !g() {panic!("predicate");}
		}"#;
		for native in [false, true] {
			let FileProgram::Checked(main) = compile(&files, helper).unwrap() else {
				panic!("static helper needs the sealed handler")
			};
			let mut vm = main.prepare(&[], Limits::default(), native).unwrap();
			assert!(matches!(
				vm.drive(10000, |_| true, || false).unwrap(),
				FileOutcome::Complete
			));
			vm.close().unwrap();
		}
		let blocked = "fn f(x){x.unbound()} pub fn main(a){f(fixture::Buffer::make(7))}";
		assert_eq!(
			compile(&files, blocked).err().unwrap().refusal,
			Some(Refusal::Native)
		);
		// A hidden output leaf still selects its provider. The very same
		// method spelling on an iterator stays ordinary without that leaf.
		let callback = r#"
			fn apply(x) { x.map(|n| n) }
			pub fn main(a) {
				let b = fixture::bundle(7).unwrap();
				apply(b.1[0])
			}"#;
		assert_eq!(
			compile(&files, callback).err().unwrap().refusal,
			Some(Refusal::Native)
		);
		let unrelated = r#"
			pub fn main(a) {
				let result = fixture::checked(-1);
				let v = [1, 2].iter().map(|n| n + 1).collect::<Vec>();
				v[1]
			}"#;
		assert!(matches!(
			compile(&files, unrelated),
			Ok(FileProgram::Checked(_))
		));
		let key = r#"
			fn f(m,k) { m.insert(k,1) }
			pub fn main(a) { f(std::collections::HashMap::new(), fixture::Buffer::make(1)) }
		"#;
		assert!(matches!(compile(&files, key), Ok(FileProgram::Checked(_))));
		for call in ["std::ops::hash(x)", "{ let h = std::ops::hash; h(x) }"] {
			let source =
				std::format!("pub fn main(a) {{ let x=fixture::Buffer::make(7); {call} }}");
			assert!(matches!(
				compile(&files, &source),
				Ok(FileProgram::Checked(_))
			));
		}
		let plain = r#"
			pub fn main(a) {
				let m = std::collections::HashMap::new();
				m.insert(("x",1), fixture::Buffer::make(7));
				42
			}"#;
		assert!(matches!(
			compile(&files, plain),
			Ok(FileProgram::Checked(_))
		));
		for native in [false, true] {
			let mut sources = Sources::new();
			sources
				.insert(
					crate::Source::memory(
						r#"struct Script { n }
			impl Script { fn value(self){self.n} }
			fn read(x){x.value()}
			fn add(a,b){a+b}
			fn index(a,b){a[b]}
			fn write(pair){let (x,n)=pair; x.set(n);}
			fn subtract(a,b){a-=b;}
			pub fn main(args) {
				let a=fixture::Buffer::make(4);
				let b=a;
				write((b,21));
				let err=match b.choose(false){Err(e)=>e,Ok(x)=>x};
				if read(a)!=21 || read(Script{n:7})!=7 || read(err)!=22 || read(a)!=21 {panic!("mixed site");}
				if index(a,1)?.value()!=22 || index([42],0)!=42 {panic!("index");}
				let c=||read(a);
				if c()!=21 || read([a][0])!=21 || add(2,3)!=5 {panic!("capture");}
				let other=fixture::Buffer::make(1);
				if !(other<a) || a<=other || !([other]<[a]) {panic!("partial ordering");}
				if std::ops::partial_cmp(fixture::Buffer::make(0),a).is_some() {panic!("unordered");}
				if std::ops::cmp(a,other)!=std::cmp::Ordering::Greater {panic!("ordering");}
				let sorted=[a,other];
				sorted.sort();
				if sorted[0].value()!=1 {panic!("sort");}
				let original=other;
				a.bump(other);
				if original.value()!=22 {panic!("copied dynamic input");}
				if a.sum(b)!=42 { panic!("alias"); }
				let good=match a.choose(true){Ok(x)=>x.value(),Err(e)=>e.value()};
				let bad=match b.choose(false){Ok(x)=>x.value(),Err(e)=>e.value()};
				if good!=21 || bad!=22 {panic!("projection");}
				let again=b.choose(true)?;
				let together=add(again,b);
				if together.value()!=42 || a.inner(together)!=63 {panic!("binary");}
				let bundle=fixture::bundle(22).unwrap();
				if bundle.1[0].value()!=22 {panic!("bundle");}
				if fixture::raised(7)?.value()!=7 {panic!("raised success");}
				let handled=match fixture::raised(1){Ok(x)=>0, Err(e)=>e.value()};
				if handled!=2 {panic!("inner error");}
				let rejected=match fixture::checked(-1){ Ok(n)=>n, Err(e)=>e.value() };
				if rejected!=0 {panic!("error witness");}
				let tree=a.tree()?;
				let pair=tree.unwrap();
				if pair.0!=21 || pair.1[0].value()!=22 {panic!("nested");}
				let product=(a*2)?;
				let alias=product;
				subtract(product,again);
				if !std::ops::eq(alias,again) {panic!("protocol");}
				if b.number(1)!=22 || b.take()!=21 {panic!("conversion");}
				42
			}"#,
					)
					.unwrap(),
				)
				.unwrap();
			let FileProgram::Checked(main) = files
				.compile(
					&mut sources,
					&context,
					&mut Diagnostics::new(),
					1,
					&mut crate::compile::NoopSourceLoader::default(),
				)
				.unwrap()
			else {
				panic!("ordinary")
			};
			let mut vm = main.prepare(&[], Limits::default(), native).unwrap();
			let ambient = crate::Vm::without_runtime(
				crate::sync::Arc::try_new(crate::Unit::default()).unwrap(),
			)
			.unwrap();
			ambient.with(|| {
				assert!(crate::runtime::Value::from(()).into_type_name().is_ok());
				assert!(matches!(
					vm.drive(10000, |_| true, || false).unwrap(),
					FileOutcome::Complete
				));
				assert!(crate::runtime::Value::from(()).into_type_name().is_ok());
			});
			vm.close().unwrap();
		}
		for native in [false, true] {
			let FileProgram::Checked(main) = compile(
				&files,
				"pub fn main(a){match fixture::raised(0){Ok(_)=>1, Err(_)=>2}}",
			)
			.unwrap() else {
				panic!("raised call did not select execution")
			};
			let mut vm = main.prepare(&[], Limits::default(), native).unwrap();
			let FileOutcome::Failed { message, .. } = vm.drive(10000, |_| true, || false).unwrap()
			else {
				panic!("outer failure became a script result")
			};
			assert!(message.contains("outer failure"), "{message}");
			vm.close().unwrap();
		}
		// This method is reached only through a helper and a list. Removing
		// its reader must fail admission while the factory remains intact.
		let method = crate::Hash::associated_function(
			<Buffer as crate::TypeHash>::HASH,
			crate::Hash::ident("sum"),
		);
		let through_list = "fn f(x){x.sum(x)} pub fn main(a){f([fixture::Buffer::make(3)][0])}";
		assert!(matches!(
			compile(&files, through_list),
			Ok(FileProgram::Checked(_))
		));
		let index = files.readers.iter().position(|r| r.hash == method).unwrap();
		files.readers.remove(index);
		assert_eq!(
			compile(&files, through_list).err().unwrap().refusal,
			Some(Refusal::OpaqueEntry)
		);
	}

	#[test]
	fn unbound_comparison_refuses_a_reachable_owner_before_entry() {
		#[derive(crate::Any)]
		#[rune(item = ::fixture)]
		struct Unknown;
		let mut context = Context::with_default_modules().unwrap();
		let mut m = Module::with_crate("fixture").unwrap();
		m.ty::<Unknown>().unwrap();
		m.function("make", || Unknown)
			.build_associated::<Unknown>()
			.unwrap();
		// A handler with an incompatible return conversion cannot be
		// treated as a missing PARTIAL_CMP or selected after an effect.
		m.associated_function(
			&crate::runtime::Protocol::PARTIAL_CMP,
			|_: &Unknown, _: &Unknown| -> i64 { panic!("unchecked protocol") },
		)
		.unwrap();
		m.file_group_type::<Unknown>().unwrap();
		m.file_typed_calls().unwrap();
		let mut installer = Installer::new(&mut context);
		installer.install(m).unwrap();
		let files = installer.finish().unwrap();
		let mut sources = Sources::new();
		sources.insert(crate::Source::memory(
			"fn before(a,b){[a]<[b]} pub fn main(args){let x=fixture::Unknown::make();before(x,x)}"
		).unwrap()).unwrap();
		let result = files.compile(
			&mut sources,
			&context,
			&mut Diagnostics::new(),
			1,
			&mut crate::compile::NoopSourceLoader::default(),
		);
		assert_eq!(result.err().unwrap().refusal, Some(Refusal::Native));
	}

	#[test]
	fn fixed_family_preserves_receiver_and_checks_named_conversions() {
		#[derive(crate::Any)]
		#[rune(item = ::fixture)]
		struct Flags(bool);
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_crate("fixture").unwrap();
		module.ty::<Flags>().unwrap();
		module
			.function("empty", || Flags(false))
			.build_associated::<Flags>()
			.unwrap();
		module
			.associated_function("set", |v: &mut Flags, b: bool| v.0 = b)
			.unwrap();
		module.associated_function("read", |v: &Flags| v.0).unwrap();
		module
			.associated_function("with", |_: &Flags, b: bool| Flags(b))
			.unwrap();
		module
			.associated_function("wrong", |_: &Flags| 42i64)
			.unwrap();
		module
			.file_fixed_family::<Flags>(&["empty"], &["read", "with"])
			.unwrap();
		assert!(module.file_fixed_family::<Flags>(&[], &["set"]).is_err());
		assert!(module.file_fixed_writes::<Flags>(&["wrong"]).is_err());
		module.file_fixed_writes::<Flags>(&["set"]).unwrap();
		for name in ["absent", "read", "wrong"] {
			assert!(module.file_fixed_family::<Flags>(&[], &[name]).is_err());
		}
		let mut installer = Installer::new(&mut context);
		installer.install(module).unwrap();
		let files = installer.finish().unwrap();
		let mut sources = Sources::new();
		sources
			.insert(
				crate::Source::memory(
					r#"pub fn main(args) {
			let a = fixture::Flags::empty();
			let b = a.with(true);
			let c = if b.read() { b } else { a };
			if a.read() || !c.read() || c.with(false).read() { panic!("bad flags"); }
			c.set(false);
			if b.read() { panic!("write lost"); }
			b.set(true);
			if !c.read() || a.read() { panic!("alias lost"); }
			let v = [a, pass(b)];
			let copy = pass(v);
			let pair = (copy[1], copy[0]);
			let record = #{ left: pair.0, right: pair.1 };
			record.left.set(false);
			if b.read() || record.right.read() { panic!("container identity lost"); }
			v[0].set(true);
			let read = || a.read();
			let left = || v[0].read();
			if !read() || !left() { panic!("capture lost"); }
			a.set(false);
			if read() || left() { panic!("alias not shared"); }
			a.set(true);
			if !a.read() || !pair.1.read() { panic!("projection lost"); }
			42
		}
		fn pass(x) { x }"#,
				)
				.unwrap(),
			)
			.unwrap();
		let FileProgram::Checked(main) = files
			.compile(
				&mut sources,
				&context,
				&mut Diagnostics::new(),
				1,
				&mut crate::compile::NoopSourceLoader::default(),
			)
			.unwrap()
		else {
			panic!("ordinary")
		};
		let mut vm = main.prepare(&[], Limits::default(), false).unwrap();
		assert!(matches!(
			vm.drive(10000, |_| true, || false).unwrap(),
			FileOutcome::Complete
		));
		vm.close().unwrap();
	}

	#[test]
	fn file_container_grants_do_not_authorize_mutation_or_escape() {
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_crate("fixture").unwrap();
		module.ty::<Item>().unwrap();
		module
			.function("make", || Item)
			.build_associated::<Item>()
			.unwrap();
		module.file_fixed_family::<Item>(&["make"], &[]).unwrap();
		let mut installer = Installer::new(&mut context);
		installer.install(module).unwrap();
		let files = installer.finish().unwrap();
		for body in [
			"[a, 42];42",
			"v[0] = 4;42",
			"v.push(a);42",
			"v",
			"v[0]",
			"drop(v[0..1]);42",
			"let f=||a;f();42",
			"let f=||v;f();42",
			"let f=||{drop(a);42};f",
			"let f=move ||{drop(a);42};f()",
			"let alias = v; alias[0] = 42;42",
		] {
			let mut sources = Sources::new();
			let source = std::format!(
				"pub fn main(args) {{ let a=fixture::Item::make();let v=[a];{body} }}"
			);
			sources
				.insert(crate::Source::memory(&source).unwrap())
				.unwrap();
			let err = files
				.compile(
					&mut sources,
					&context,
					&mut Diagnostics::new(),
					1,
					&mut crate::compile::NoopSourceLoader::default(),
				)
				.err()
				.expect(body);
			assert!(
				matches!(
					err.refusal,
					Some(
						Refusal::OpaqueContainer
							| Refusal::OpaqueCapture
							| Refusal::OpaqueReturn
							| Refusal::OpaqueOperation
							| Refusal::OpaqueReceiver
					)
				),
				"{body}: {err:?}"
			);
		}
	}

	#[test]
	fn file_forwarding_is_verified_before_entry() {
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_crate("fixture").unwrap();
		module.ty::<Item>().unwrap();
		module
			.function("make", || Item)
			.build_associated::<Item>()
			.unwrap();
		module.file_fixed_family::<Item>(&["make"], &[]).unwrap();
		let mut installer = Installer::new(&mut context);
		installer.install(module).unwrap();
		let files = installer.finish().unwrap();
		for helper in [
			"fn pass(x){42}",
			"fn pass(x){drop(x);x}",
			"fn pass(x){pass(x)}",
		] {
			let source = std::format!(
				"pub fn main(args){{let a=fixture::Item::make();let b=pass(a);drop(b);42}}{helper}"
			);
			let mut sources = Sources::new();
			sources
				.insert(crate::Source::memory(&source).unwrap())
				.unwrap();
			let mut diagnostics = Diagnostics::new();
			let err = files
				.compile(
					&mut sources,
					&context,
					&mut diagnostics,
					1,
					&mut crate::compile::NoopSourceLoader::default(),
				)
				.err()
				.expect(helper);
			assert!(diagnostics.has_error());
			assert_eq!(
				err.refusal,
				Some(Refusal::OpaqueArgument),
				"{helper}: {err:?}"
			);
			let at = err.location.unwrap();
			assert_eq!(&source[at.start as usize..at.end as usize], "pass(a)");
		}
	}

	#[test]
	fn missing_file_method_names_the_registered_handler_at_the_call() {
		use crate::ast::Spanned;
		use std::string::ToString;
		for dispatch in [false, true] {
			let mut context = Context::with_default_modules().unwrap();
			let mut module = Module::with_crate("fixture").unwrap();
			module.ty::<Item>().unwrap();
			module
				.function("make", || Item)
				.build_associated::<Item>()
				.unwrap();
			if dispatch {
				module
					.associated_function("unplanned", |_: &Item| -> crate::runtime::Value {
						panic!("open output reached")
					})
					.unwrap();
			} else {
				module
					.associated_function("unplanned", |_: &Item| -> bool {
						panic!("unplanned handler called")
					})
					.unwrap();
			}
			module.file_fixed_family::<Item>(&["make"], &[]).unwrap();
			if dispatch {
				module.file_group_type::<Item>().unwrap();
				module.file_typed_calls().unwrap();
			}
			let mut installer = Installer::new(&mut context);
			installer.install(module).unwrap();
			let files = installer.finish().unwrap();
			let source = if dispatch {
				"fn call(a){a.unplanned()} pub fn main(args){call([fixture::Item::make()][0])}"
			} else {
				"pub fn main(args) { let a=fixture::Item::make(); a.unplanned() }"
			};
			let mut sources = Sources::new();
			sources
				.insert(crate::Source::memory(source).unwrap())
				.unwrap();
			let mut diagnostics = Diagnostics::new();
			let error = files
				.compile(
					&mut sources,
					&context,
					&mut diagnostics,
					17,
					&mut crate::compile::NoopSourceLoader::default(),
				)
				.err()
				.unwrap();
			assert_eq!(error.refusal, Some(Refusal::Native));
			let at = error.location.unwrap();
			assert_eq!(at.revision, 17);
			assert_eq!(&source[at.start as usize..at.end as usize], "a.unplanned()");
			assert!(
				diagnostics.diagnostics().iter().any(|d| {
					let crate::diagnostics::Diagnostic::Fatal(fatal) = d else {
						return false;
					};
					fatal.as_compile_error().is_some_and(|e| {
						e.span() == crate::ast::Span::new(at.start, at.end)
							&& e.to_string().contains("fixture::Item::unplanned")
					})
				}),
				"{:?}",
				diagnostics.diagnostics()
			);
		}
	}

	#[test]
	fn shared_producers_pin_checked_handlers_across_modules() {
		use crate::runtime::Value;
		use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};
		use std::string::String;

		#[derive(crate::Any)]
		#[rune(item = ::external)]
		struct Block;
		static PROJECT: AtomicUsize = AtomicUsize::new(0);
		static RESTORE: AtomicUsize = AtomicUsize::new(0);

		// The output has a display witness but no typed file group.
		let mut external = Module::with_crate("external").unwrap();
		external
			.opaque_type::<Block>(|_| 64, |_, _| Ok(()))
			.unwrap();
		let mut m = Module::with_crate("fixture").unwrap();
		m.opaque_type::<Item>(|_| 32, |_, _| Ok(())).unwrap();
		m.function("make", || Item)
			.build_associated::<Item>()
			.unwrap();
		m.opaque_columns_producer(
			"project",
			|_: &Item, _: Value, _: &str| -> core::result::Result<Block, String> {
				panic!("original method")
			},
			|_: &Item, selection, credit| {
				assert!(selection.0.is_ok() && credit >= 64);
				PROJECT.fetch_add(1, SeqCst);
				Ok(Ok(Block))
			},
		)
		.unwrap();
		m.opaque_shared_constructor(
			"restore",
			|_: &Block| -> core::result::Result<Item, String> { panic!("original constructor") },
			|_: &Block, credit| {
				assert!(credit >= 32);
				RESTORE.fetch_add(1, SeqCst);
				Ok(Ok(Item))
			},
		)
		.unwrap();
		m.file_typed_calls().unwrap();
		let mut context = Context::with_default_modules().unwrap();
		let mut installer = Installer::new(&mut context);
		installer.install(external).unwrap();
		installer.install(m).unwrap();
		let files = installer.finish().unwrap();
		let source = r#"
			fn convert(x) { x.project(["a"], "f32") }
			pub fn main(args) {
				let block = convert(fixture::Item::make())?;
				let next = fixture::Item::restore(block)?;
				drop(next);
				Ok(())
			}"#;
		let mut sources = Sources::new();
		sources
			.insert(crate::Source::memory(source).unwrap())
			.unwrap();
		let FileProgram::Checked(main) = files
			.compile(
				&mut sources,
				&context,
				&mut Diagnostics::new(),
				1,
				&mut crate::compile::NoopSourceLoader::default(),
			)
			.unwrap()
		else {
			panic!("ordinary file")
		};
		let mut run = main.prepare(&[], Limits::default(), false).unwrap();
		assert!(matches!(
			run.drive(10000, |_| true, || false).unwrap(),
			FileOutcome::Complete
		));
		run.close().unwrap();
		assert_eq!((PROJECT.load(SeqCst), RESTORE.load(SeqCst)), (1, 1));
	}

	#[test]
	fn checked_shapes_select_only_the_direct_producer() {
		use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};
		static STARTS: AtomicUsize = AtomicUsize::new(0);
		use crate::runtime::Value;
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_crate("fixture").unwrap();
		module.opaque_type::<Item>(|_| 32, |_, _| Ok(())).unwrap();
		module
			.file_shape_constructor(
				"zeros",
				|_: Value, _: &str| -> core::result::Result<Item, std::string::String> {
					panic!("ordinary handler")
				},
				|shape, dtype, rank, credit| {
					STARTS.fetch_add(1, SeqCst);
					if dtype == "limit" {
						return Err(crate::host::OpaqueProducerLimit);
					}
					assert!(credit > 0);
					if dtype == "invalid" {
						assert!(crate::from_value::<()>(shape).is_ok());
						assert_eq!(rank, 7);
						return Ok(Err("rank".into()));
					}
					assert_eq!(dtype, "f32");
					assert_eq!(rank, 2);
					assert_eq!(
						crate::from_value::<std::vec::Vec<i64>>(shape).unwrap(),
						[1, 2]
					);
					Ok(Ok(Item))
				},
			)
			.unwrap();
		let mut installer = Installer::new(&mut context);
		installer.install(module).unwrap();
		let mut files = installer.finish().unwrap();
		let compile = |files: &FileModules, body: &str| {
			let mut src = Sources::new();
			let source = std::format!("pub fn main(args){{{body}}}");
			src.insert(crate::Source::memory(&source).unwrap()).unwrap();
			files.compile(
				&mut src,
				&context,
				&mut Diagnostics::new(),
				1,
				&mut crate::compile::NoopSourceLoader::default(),
			)
		};
		let run = |body| {
			let FileProgram::Checked(main) = compile(&files, body).unwrap() else {
				panic!("ordinary file")
			};
			let mut vm = main.prepare(&[], Limits::default(), false).unwrap();
			let result = vm.drive(10000, |_| true, || false).unwrap();
			vm.domain.close().unwrap();
			assert_eq!(
				(
					vm.domain.store.live_entries(),
					vm.domain.store.payload_bytes()
				),
				(0, 0)
			);
			result
		};
		let body = r#"let v=[1,2];let h=fixture::Item::zeros(v,"f32")?;drop(h);if v[0]!=1 {panic!("moved");} Ok(())"#;
		assert!(matches!(run(body), FileOutcome::Complete));
		assert!(matches!(
			run(r#"let h=fixture::Item::zeros([[],2,3,4,5,6,7],"invalid")?;panic!("success");"#),
			FileOutcome::Complete
		));
		assert!(
			matches!(run(r#"let h=fixture::Item::zeros([],"limit")?;drop(h);Ok(())"#),FileOutcome::Failed {error,..} if error.kind==ErrorKind::StoreCapacity)
		);
		assert!(matches!(
			run("let h=fixture::Item::zeros([],42)?;drop(h);Ok(())"),
			FileOutcome::Failed { .. }
		));
		let FileOutcome::Failed { message, .. } =
			run("let h=fixture::Item::zeros([],i64)?;drop(h);Ok(())")
		else {
			panic!("non-text dtype")
		};
		assert!(
			message.contains("std::string::String") && message.contains("std::any::Type"),
			"{message}"
		);
		let matched =
			r#"match fixture::Item::zeros([1,2],"f32") { Ok(v)=>drop(v),Err(e)=>panic!("{}",e) }"#;
		assert!(matches!(run(matched), FileOutcome::Complete));
		assert!(matches!(
			run(
				r#"match fixture::Item::zeros([[],2,3,4,5,6,7],"invalid"){Err(e)=>if e!="rank"{panic!("wrong");},Ok(_)=>panic!("success")}"#
			),
			FileOutcome::Complete
		));
		for rejected in [
			r#"match fixture::Item::zeros([1,2],"f32"){Ok(v)=>[v],Err(_)=>[]}"#,
			r#"match fixture::Item::zeros([1,2],"f32"){Ok(v) if true=>drop(v),Err(_)=>()}"#,
			r#"match fixture::Item::zeros([1,2],"f32"){Ok(v)=>drop(v),_=>()}"#,
		] {
			assert!(compile(&files, rejected).is_err(), "{rejected}");
		}
		assert_eq!(STARTS.load(SeqCst), 5);
		for source in [
			r#"let f=fixture::Item::zeros;let h=f([1,2],"f32")?;drop(h);Ok(())"#,
			r#"let h=fixture::Item::zeros([1,2],"f32").unwrap();drop(h);Ok(())"#,
			r#"let f=||{let h=fixture::Item::zeros([1,2],"f32")?;drop(h);Ok(())};f()"#,
		] {
			assert!(matches!(run(source), FileOutcome::Complete), "{source}");
		}
		assert_eq!(STARTS.load(SeqCst), 8);
		assert!(compile(&files, r#"let f=fixture::Item::zeros;[f]"#).is_err());
		assert!(compile(&files, "let f=fixture::Item::zeros;f([],42)").is_err());
		files.readers.clear();
		assert_eq!(
			compile(&files, body).err().unwrap().refusal,
			Some(Refusal::OpaqueEntry)
		);
	}

	#[test]
	fn path_constructor_admits_only_its_sealed_file_handler() {
		use crate::host::OutputCertificate;
		use core::sync::atomic::{AtomicUsize, Ordering};
		static STARTS: AtomicUsize = AtomicUsize::new(0);
		fn load(path: &str) -> core::result::Result<Item, std::string::String> {
			STARTS.fetch_add(1, Ordering::SeqCst);
			assert_eq!(path, "weights");
			Ok(Item)
		}

		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_crate("fixture").unwrap();
		module
			.file_path_constructor("load", load, |_: &Item| 32)
			.unwrap();
		module
			.opaque_method::<Item, _, _>(
				"dims",
				|_: &Item| (3i64, 8i64, 1i64),
				Some(OutputCertificate::I64_TRIPLE),
			)
			.unwrap();
		let mut installer = Installer::new(&mut context);
		installer.install(module).unwrap();
		let mut files = installer.finish().unwrap();
		let compile = |files: &FileModules, source: &str| {
			let mut src = Sources::new();
			src.insert(crate::Source::memory(source).unwrap()).unwrap();
			files.compile(
				&mut src,
				&context,
				&mut Diagnostics::new(),
				1,
				&mut crate::compile::NoopSourceLoader::default(),
			)
		};
		const MAIN: &str = "pub fn main(args){let m=fixture::Item::load(args[0])?; let (i,h,o)=m.dims(); if i != 3 || h != 8 || o != 1 {panic!(\"bad dims\");} 42}";
		let FileProgram::Checked(main) = compile(&files, MAIN).unwrap() else {
			panic!("ordinary file");
		};
		let mut run = main
			.prepare(&["weights".into()], Limits::default(), false)
			.unwrap();
		assert!(matches!(
			run.drive(10000, |_| true, || false).unwrap(),
			FileOutcome::Complete
		));
		run.close().unwrap();
		assert_eq!(STARTS.load(Ordering::SeqCst), 1);
		assert_eq!(
			compile(
				&files,
				"pub fn main(args){let m=fixture::Item::load(args[0])?; let s=`model ${m}`; 42}"
			)
			.err()
			.unwrap()
			.refusal,
			Some(Refusal::OpaqueOperation)
		);
		assert!(compile(&files, "pub fn main(args){fixture::Item::load(args[0])?}").is_err());
		assert!(compile(
			&files,
			"pub fn main(args){let f=fixture::Item::load; f(args[0])}"
		)
		.is_err());
		for source in [
			"pub async fn main(args){let m=fixture::Item::load(args[0])?; m.dims()}",
			"fn main(args){let m=fixture::Item::load(args[0])?; m.dims()}",
			"pub fn main(args){let m=fixture::Item::load(args[0])?; m.load(args[0])}",
		] {
			assert!(compile(&files, source).is_err(), "{source}");
		}
		let mut ordinary = Sources::new();
		ordinary
			.insert(crate::Source::memory(MAIN).unwrap())
			.unwrap();
		assert!(frontend::compile(&mut ordinary, &context, &mut Diagnostics::new(), 1).is_err());
		let mut unsealed = Sources::new();
		unsealed
			.insert(crate::Source::memory(MAIN).unwrap())
			.unwrap();
		assert!(
			frontend::compile_file(&mut unsealed, &context, &mut Diagnostics::new(), 1).is_err()
		);
		let original = files.readers[0].file.clone();
		files.readers[0].file = files.readers[0].session.clone();
		assert_eq!(
			compile(&files, MAIN).err().unwrap().refusal,
			Some(Refusal::OpaqueEntry)
		);
		files.readers[0].file = original;
		files.readers.clear();
		assert!(compile(&files, MAIN).is_err());
		assert_eq!(STARTS.load(Ordering::SeqCst), 1);
	}

	#[test]
	fn file_native_lifetime_across_suspension_and_exit() {
		use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};
		static MADE: AtomicUsize = AtomicUsize::new(0);
		static DROPPED: AtomicUsize = AtomicUsize::new(0);
		#[derive(crate::Any)]
		#[rune(item=::fixture)]
		struct Tracked;
		impl Drop for Tracked {
			fn drop(&mut self) {
				DROPPED.fetch_add(1, SeqCst);
			}
		}
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_crate("fixture").unwrap();
		module.ty::<Tracked>().unwrap();
		module
			.function("tracked", || {
				MADE.fetch_add(1, SeqCst);
				Tracked
			})
			.build()
			.unwrap();
		module
			.associated_function("read", |_: &Tracked| 42i64)
			.unwrap();
		module.file_group_type::<Tracked>().unwrap();
		module.file_typed_calls().unwrap();
		let mut installer = Installer::new(&mut context);
		installer.install(module).unwrap();
		let files = installer.finish().unwrap();
		#[derive(Clone, Copy)]
		enum Exit {
			Return,
			Fail,
			Cancel,
		}
		let cases = [
			(
				"suspended generator",
				r#"
				fn hold(x) { yield 1; yield x; }
				pub fn main(a) { let g = hold(fixture::tracked()); g.next(); g }
			"#,
				Exit::Return,
			),
			(
				"await",
				r#"
				async fn read(x) { let q = async {1}; let n = q.await; x.read() }
				pub async fn main(a) { read(fixture::tracked()).await }
			"#,
				Exit::Return,
			),
			(
				"snapshots",
				r#"
				pub fn main(a) {
					let x = fixture::tracked();
					let v = [x,x];
					(std::mem::snapshot(x), std::mem::snapshot(v))
				}
			"#,
				Exit::Return,
			),
			(
				"error",
				r#"
				pub fn main(a) {
					let x = fixture::tracked();
					let f = || x.read();
					f();
					panic!("stop")
				}
			"#,
				Exit::Fail,
			),
			(
				"cancel",
				r#"
				pub fn main(a) { let x = fixture::tracked(); loop { x.read(); } }
			"#,
				Exit::Cancel,
			),
		];
		for (case, source, exit) in cases {
			for native in [false, true] {
				let before = MADE.load(SeqCst);
				let mut sources = Sources::new();
				sources
					.insert(crate::Source::memory(source).unwrap())
					.unwrap();
				let FileProgram::Checked(main) = files
					.compile(
						&mut sources,
						&context,
						&mut Diagnostics::new(),
						1,
						&mut crate::compile::NoopSourceLoader::default(),
					)
					.unwrap()
				else {
					panic!("{case} was not sealed")
				};
				assert_eq!(MADE.load(SeqCst), before);
				let mut run = main.prepare(&[], Limits::default(), native).unwrap();
				let result = run
					.drive(
						100_000,
						|_| true,
						|| matches!(exit, Exit::Cancel) && MADE.load(SeqCst) > before,
					)
					.unwrap();
				assert!(
					matches!(
						(exit, result),
						(Exit::Return, FileOutcome::Complete)
							| (Exit::Fail, FileOutcome::Failed { .. })
							| (Exit::Cancel, FileOutcome::Interrupted)
					),
					"{case} native={native}"
				);
				run.close().unwrap();
				assert_eq!(MADE.load(SeqCst), before + 1, "{case}");
				assert_eq!(DROPPED.load(SeqCst), before + 1, "{case}");
			}
		}
	}

	#[test]
	fn file_native_retention_is_charged_once_per_model() {
		use crate::execution::heap::Store;
		use crate::function::host::opaque::Descriptor;
		use crate::runtime::Value;
		use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};
		static DROPS: AtomicUsize = AtomicUsize::new(0);
		#[derive(crate::Any)]
		struct Model;
		impl Drop for Model {
			fn drop(&mut self) {
				DROPS.fetch_add(1, SeqCst);
			}
		}
		let desc = Descriptor::new::<Model>(|_| 256, None).unwrap();
		let import =
			|store: &mut Store| store.host_value(&Value::new(Model).unwrap(), desc.clone());
		let mut measure = Store::new(Limits::default()).unwrap();
		let a = import(&mut measure).unwrap();
		let bytes = measure.payload_bytes();
		assert!(bytes >= 256);
		measure.release(a).unwrap();
		let mut short = Store::new(Limits {
			bytes: bytes - 1,
			..Limits::default()
		})
		.unwrap();
		assert_eq!(
			import(&mut short).unwrap_err().kind,
			super::super::super::error::ErrorKind::StoreCapacity
		);
		assert_eq!((short.live_entries(), short.payload_bytes()), (0, 0));
		let mut store = Store::new(Limits {
			bytes: 2 * bytes,
			..Limits::default()
		})
		.unwrap();
		let a = import(&mut store).unwrap();
		store.retain(a).unwrap();
		let b = import(&mut store).unwrap();
		assert_eq!(store.payload_bytes(), 2 * bytes);
		store.release(a).unwrap();
		assert_eq!(store.payload_bytes(), 2 * bytes);
		store.release(a).unwrap();
		assert_eq!(store.payload_bytes(), bytes);
		let _c = import(&mut store).unwrap();
		store.release(b).unwrap();
		store.close().unwrap();
		assert_eq!(DROPS.load(SeqCst), 5);
	}

	#[test]
	fn file_registration_requires_both_matching_handler_allocations() {
		let mut context = Context::with_default_modules().unwrap();
		let mut module = Module::with_crate("fixture").unwrap();
		module.opaque_type::<Item>(|_| 8, |_, _| Ok(())).unwrap();
		module
			.file_opaque_result_function(
				"read",
				|_, _, _, _| Ok(()),
				|_, _| Ok(Ok(Item)),
				|_, _| Ok(Ok(Item)),
			)
			.unwrap();
		let mut installer = Installer::new(&mut context);
		installer.install(module).unwrap();
		let mut files = installer.finish().unwrap();
		let compile = |files: &FileModules| {
			let mut src = Sources::new();
			src.insert(
				crate::Source::memory("pub fn main(args){let local=fixture::read(args[0],[])?;42}")
					.unwrap(),
			)
			.unwrap();
			files.compile(
				&mut src,
				&context,
				&mut Diagnostics::new(),
				1,
				&mut crate::compile::NoopSourceLoader::default(),
			)
		};
		assert!(matches!(compile(&files), Ok(FileProgram::Checked(_))));
		let reader = &mut files.readers[0];
		let original = reader.original.clone();
		reader.original = reader.file.clone();
		assert_eq!(
			compile(&files).err().unwrap().refusal,
			Some(Refusal::OpaqueEntry)
		);
		let reader = &mut files.readers[0];
		reader.original = original;
		reader.session = reader.file.clone();
		assert_eq!(
			compile(&files).err().unwrap().refusal,
			Some(Refusal::OpaqueEntry)
		);
		files.readers.clear();
		assert_eq!(
			compile(&files).err().unwrap().refusal,
			Some(Refusal::OpaqueEntry)
		);
	}
}

#[cfg(test)]
mod pair_tests;

#[cfg(test)]
mod value_tests;
