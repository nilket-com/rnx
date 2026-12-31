//! Persistent execution session. No legacy values cross this boundary.
use super::*;
use rune::execution::{
	domain::{CrossOutcome, DomainRoot, ProgramDomain},
	heap::{Limits, ViewKind, ViewLimits},
	value::Scalar,
};

#[cfg(test)]
mod admission_costs;
#[cfg(test)]
mod async_blocks;
#[cfg(test)]
mod async_functions;
#[cfg(test)]
mod collection_costs;
#[cfg(test)]
mod collection_tests;
#[cfg(test)]
mod snapshot_hosts;

pub(crate) struct DomainSession {
	context: Context,
	domain: ProgramDomain,
	store_limits: Limits,
	state: BTreeMap<String, DomainRoot>,
	declarations: BTreeMap<String, Declaration>,
	/// The types of inputs that ran and failed, as in `Session`.
	strays: modules::Types,
	/// The modules in Rune, brought by an extension, that an input has used.
	scripts: Vec<rune::ItemBuf>,
	names: BTreeSet<String>,
	inputs: Vec<Input>,
	/// Where module files are found: empty, for the current directory.
	directory: std::path::PathBuf,
	numberings: Vec<usize>,
	maps: BTreeMap<u64, SourceMap>,
	last_generated: String,
	ceiling: usize,
	over_ceiling: bool,
	budget: usize,
	http: crate::http::State,
	lifecycle: crate::lifecycle::Lifecycle,
	runtime: crate::execute::Runtime,
	// Typed native presenters stay with the installed context across reset.
	presenters: crate::present::Presenters,
	cleanup_notes: Vec<String>,
	frontend: remedy::FrontEnd,
	#[cfg(test)]
	collect_fail_after: Option<usize>,
	#[cfg(test)]
	last_compile_times: Vec<std::time::Duration>,
}
fn fault(e: impl std::fmt::Display) -> Failure {
	Failure::Runtime {
		message: e.to_string(),
		origin: None,
	}
}
impl DomainSession {
	pub(crate) fn new(context: Context, ceiling: usize) -> Result<Self> {
		Self::for_frontend(context, ceiling, remedy::FrontEnd::default())
	}
	pub(crate) fn for_frontend(
		context: Context,
		ceiling: usize,
		frontend: remedy::FrontEnd,
	) -> Result<Self> {
		Self::with_store_limits(context, ceiling, frontend, super::execution_store_limits())
	}
	pub(crate) fn with_store_limits(
		context: Context,
		ceiling: usize,
		frontend: remedy::FrontEnd,
		store_limits: Limits,
	) -> Result<Self> {
		let runtime = context.execution_runtime()?;
		let domain = ProgramDomain::new(store_limits, Default::default(), runtime)
			.map_err(|e| format!("{e:?}"))?;
		Ok(Self {
			context,
			domain,
			store_limits,
			state: BTreeMap::new(),
			declarations: BTreeMap::new(),
			strays: modules::Types::new(),
			scripts: Vec::new(),
			names: BTreeSet::new(),
			inputs: Vec::new(),
			directory: Default::default(),
			numberings: Vec::new(),
			maps: BTreeMap::new(),
			last_generated: String::new(),
			ceiling,
			over_ceiling: false,
			budget: BUDGET,
			http: Default::default(),
			lifecycle: Default::default(),
			runtime: crate::execute::Runtime::new()?,
			presenters: Default::default(),
			cleanup_notes: Vec::new(),
			frontend,
			#[cfg(test)]
			collect_fail_after: None,
			#[cfg(test)]
			last_compile_times: Vec::new(),
		})
	}
	/// Read module files from here and not from the process's directory.
	#[cfg(test)]
	pub(crate) fn in_directory(mut self, directory: &std::path::Path) -> Self {
		self.directory = directory.to_owned();
		self
	}
	pub(crate) fn with_presenters(mut self, presenters: crate::present::Presenters) -> Self {
		self.presenters = presenters;
		self
	}

	pub(crate) fn with_http(mut self, http: crate::http::State) -> Self {
		self.http = http;
		self
	}
	pub(crate) fn with_lifecycle(mut self, lifecycle: crate::lifecycle::Lifecycle) -> Self {
		self.lifecycle = lifecycle;
		self
	}
	pub(crate) fn lifecycle_failed(&self) -> bool {
		self.lifecycle.failed()
	}
	pub(crate) fn close(&mut self) -> std::result::Result<(), String> {
		let cleanup = self.lifecycle.close();
		self.http.cancel();
		self.state.clear();
		let domain = self.domain.close().map_err(|e| format!("{e:?}"));
		let drained = self.runtime.drain_shutdown();
		cleanup.and(domain).and(drained)
	}
	pub(crate) fn reset(&mut self) {
		if let Err(error) = self.reset_fallible() {
			eprintln!("{error}");
		}
	}
	pub(crate) fn reset_fallible(&mut self) -> std::result::Result<(), String> {
		// Allocate the replacement before retiring the old epoch. Refusal keeps it usable.
		let runtime = self
			.context
			.execution_runtime()
			.map_err(|e| e.to_string())?;
		let replacement = ProgramDomain::new(self.store_limits, Default::default(), runtime)
			.map_err(|e| format!("{e:?}"))?;
		let cleanup = self.lifecycle.clear();
		self.http.cancel();
		self.state.clear();
		let closed = self.domain.close().map_err(|e| format!("{e:?}"));
		self.domain = replacement;
		self.declarations.clear();
		self.strays.clear();
		self.scripts.clear();
		self.names.clear();
		self.inputs.clear();
		self.numberings.clear();
		self.maps.clear();
		self.last_generated.clear();
		self.over_ceiling = false;
		cleanup.and(closed)
	}

	pub(crate) fn next_number(&self) -> usize {
		self.inputs.len() - self.numberings.last().copied().unwrap_or(0) + 1
	}
	pub(crate) fn renumber(&mut self) {
		self.numberings.push(self.inputs.len());
	}
	pub(crate) fn last_generated(&self) -> &str {
		&self.last_generated
	}
	pub(crate) fn ceiling(&self) -> usize {
		self.ceiling
	}
	pub(crate) fn over_ceiling(&self) -> bool {
		self.over_ceiling
	}
	pub(crate) fn sample(&mut self) -> Option<usize> {
		let live = crate::memory::live()?;
		if live >= self.ceiling {
			self.over_ceiling = true;
		}
		Some(live)
	}
	pub(crate) fn retained_bytes(&self) -> usize {
		self.inputs.iter().map(Input::bytes).sum::<usize>()
			+ self
				.declarations
				.values()
				.map(Declaration::bytes)
				.sum::<usize>()
			+ modules::bytes(&self.strays)
			+ self.maps.values().map(SourceMap::bytes).sum::<usize>()
	}
	pub(crate) fn retained_units(&self) -> usize {
		self.domain.live_counts().0
	}
	pub(crate) fn binding_names(&self) -> Vec<String> {
		self.names.iter().cloned().collect()
	}
	pub(crate) fn declaration_names(&self) -> Vec<String> {
		self.declarations.keys().cloned().collect()
	}
	pub(crate) fn declaration(&self, name: &str) -> Option<(&'static str, &str)> {
		self.declarations
			.get(name)
			.map(|d| (d.kind, d.source.as_str()))
	}
	pub(crate) fn fields(&self) -> crate::declared::Fields {
		let mut fields = crate::declared::Fields::default();
		for d in self.declarations.values().filter(|d| !d.types.is_empty()) {
			crate::declared::into_fields(&d.source, &mut fields);
		}
		fields
	}
	pub(crate) fn binding_count(&self) -> usize {
		self.names.len()
	}
	pub(crate) fn visit_bindings(&self, mut visit: impl FnMut(&str, &DomainRoot) -> bool) -> usize {
		let mut n = 0;
		for (name, root) in &self.state {
			n += 1;
			if !visit(name, root) {
				break;
			}
		}
		n
	}
	pub(crate) fn binding(&self, name: &str) -> Option<&DomainRoot> {
		self.state.get(name)
	}
	pub(crate) fn type_of(&self, root: &DomainRoot) -> std::result::Result<String, String> {
		let view = self
			.domain
			.view(root, ViewLimits { nodes: 1, depth: 1 })
			.map_err(|e| format!("{e:?}"))?;
		Ok(crate::format::type_name(
			view.root()
				.and_then(|v| v.type_name())
				.map_err(|e| format!("{e:?}"))?
				.to_string(),
		))
	}
	pub(crate) fn document(
		&self,
		root: &DomainRoot,
		limits: &crate::format::Limits,
	) -> std::result::Result<(String, Vec<crate::presentation::Span>), String> {
		let view = self
			.domain
			.view(
				root,
				ViewLimits {
					nodes: usize::MAX,
					depth: usize::MAX,
				},
			)
			.map_err(|e| format!("{e:?}"))?;
		crate::format::execution::document(
			view.root().map_err(|e| format!("{e:?}"))?,
			Some(&self.fields()),
			limits,
			crate::presentation::stdout(),
		)
	}
	pub(crate) fn eval_rendered(
		&mut self,
		input: &str,
		limits: &crate::format::Limits,
	) -> std::result::Result<Option<String>, Failure> {
		let root = self.eval(input)?;
		self.render_root(root, limits, None)
	}
	pub(crate) fn eval_rendered_with_armed(
		&mut self,
		input: &str,
		limits: &crate::format::Limits,
		image: Option<&mut Option<String>>,
		armed: &mut dyn FnMut(usize) -> std::io::Result<()>,
	) -> std::io::Result<std::result::Result<Option<String>, Failure>> {
		let result = self.eval_interruptible_armed(input, crate::host::interrupted, armed)?;
		Ok(result.and_then(|root| self.render_root(root, limits, image)))
	}
	fn render_root(
		&mut self,
		root: DomainRoot,
		limits: &crate::format::Limits,
		image: Option<&mut Option<String>>,
	) -> std::result::Result<Option<String>, Failure> {
		let rendered = (|| {
			let view = self
				.domain
				.view(
					&root,
					ViewLimits {
						nodes: usize::MAX,
						depth: usize::MAX,
					},
				)
				.map_err(|e| fault(format!("{e:?}")))?;
			let value = view.root().map_err(|e| fault(format!("{e:?}")))?;
			if matches!(
				value.kind().map_err(|e| fault(format!("{e:?}")))?,
				ViewKind::Scalar(Scalar::Unit)
			) {
				return Ok(None);
			}
			if let Some(image) = image {
				*image = self.presenters.present_execution_image(&value);
			}
			if let Some(outcome) = self
				.presenters
				.present_execution(&value, limits.total_bytes)
			{
				let label = format!(
					"<{}>",
					value
						.host_type_name()
						.map_err(|e| fault(format!("{e:?}")))?
				);
				return Ok(Some(crate::present::finish(
					outcome,
					&label,
					limits.total_bytes,
				)));
			}
			if matches!(
				value.kind().map_err(|e| fault(format!("{e:?}")))?,
				ViewKind::Opaque(rune::execution::value::Type::Host(_))
			) {
				return crate::format::execution::checked_host_display(&value, limits.total_bytes)
					.map(Some)
					.map_err(fault);
			}
			crate::format::execution::render(
				value,
				Some(&self.fields()),
				limits,
				crate::presentation::stdout(),
			)
			.map(Some)
			.map_err(fault)
		})();
		drop(root);
		let collected = self.collect();
		self.after_cleanup(rendered, collected)
	}

	// Preserve the primary failure category and origin; the REPL prints these
	// secondary notes only after reporting that failure.
	fn after_cleanup<T>(
		&mut self,
		result: std::result::Result<T, Failure>,
		cleanup: std::result::Result<(), Failure>,
	) -> std::result::Result<T, Failure> {
		match (result, cleanup) {
			(Err(primary), Err(secondary)) => {
				self.cleanup_notes.push(secondary.to_string());
				Err(primary)
			}
			(Ok(_), Err(secondary)) => Err(secondary),
			(result, Ok(())) => result,
		}
	}
	pub(crate) fn take_cleanup_notes(&mut self) -> Vec<String> {
		std::mem::take(&mut self.cleanup_notes)
	}
	pub(crate) fn report_cleanup(&mut self) {
		for note in self.take_cleanup_notes() {
			eprintln!("cleanup error: {}", crate::format::terminal_safe(&note));
		}
	}

	fn collect(&mut self) -> std::result::Result<(), Failure> {
		#[cfg(test)]
		if let Some(remaining) = self.collect_fail_after.as_mut() {
			if *remaining == 0 {
				self.collect_fail_after = None;
				return Err(fault("injected program collection failure"));
			}
			*remaining -= 1;
		}
		self.domain
			.collect_programs()
			.map_err(|e| fault(format!("program collection: {e:?}")))?;
		let retained = self
			.domain
			.retained_revisions()
			.map_err(|e| fault(format!("program collection: {e:?}")))?;
		self.maps.retain(|revision, _| retained.contains(revision));
		Ok(())
	}
	pub(crate) fn eval(&mut self, input: &str) -> std::result::Result<DomainRoot, Failure> {
		self.eval_interruptible(input, crate::host::interrupted)
	}
	fn eval_interruptible(
		&mut self,
		input: &str,
		interrupted: impl FnMut() -> bool,
	) -> std::result::Result<DomainRoot, Failure> {
		self.eval_interruptible_armed(input, interrupted, &mut |_| Ok(()))
			.expect("infallible arming")
	}
	fn eval_interruptible_armed(
		&mut self,
		input: &str,
		mut interrupted: impl FnMut() -> bool,
		armed: &mut dyn FnMut(usize) -> std::io::Result<()>,
	) -> std::io::Result<std::result::Result<DomainRoot, Failure>> {
		let admission = (|| {
			self.collect()?;
			if self.over_ceiling {
				return Err(Failure::OverCeiling {
					live: super::super::memory::live().unwrap_or(0),
					ceiling: self.ceiling,
				});
			}
			if input.len() > INPUT_CAP {
				return Err(Failure::Refused(format!("input exceeds {INPUT_CAP} bytes")));
			}
			Ok(())
		})();
		if let Err(error) = admission {
			return Ok(Err(error));
		}
		super::super::host::clear_interrupt();
		self.inputs.push(input.into());
		let number = self.inputs.len();
		// Same boundary as legacy: a numbered input is armed before compilation.
		// Transport failure has no compiled entry, lifecycle begin or script effect.
		armed(number)?;
		let result = self.eval_inner(input, number, &mut interrupted);
		let finished = self.lifecycle.finish(result.is_err()).map_err(fault);
		if finished.is_err() {
			self.http.cancel();
		}
		let result = self.after_cleanup(result, finished);
		let collected = self.collect();
		Ok(self.after_cleanup(result, collected))
	}

	#[cfg(test)]
	pub(crate) fn scripts(&self) -> &[rune::ItemBuf] {
		&self.scripts
	}

	fn sources(&self) -> std::result::Result<Sources, Failure> {
		Sources::new().with_scripts(&self.scripts).map_err(fault)
	}

	fn eval_inner(
		&mut self,
		input: &str,
		number: usize,
		interrupted: &mut impl FnMut() -> bool,
	) -> std::result::Result<DomainRoot, Failure> {
		let (files, modules) = modules::read(input, number, &self.directory);
		self.inputs[number - 1].files = files;
		let modules = modules.map_err(|fault| {
			if fault.refused {
				self.refused_at(&fault.message, number, fault.at)
			} else {
				Failure::Compile {
					message: fault.message,
					origin: self.origin(number, fault.at),
				}
			}
		})?;
		let p = prepare_input(
			input,
			number,
			&Held {
				declarations: &self.declarations,
				strays: &self.strays,
				names: &self.names,
			},
			modules,
			|message, at| Failure::Compile {
				message,
				origin: at.and_then(|(i, o)| self.origin(i, o.into())),
			},
			|message, i, o| self.refused_at(message, i, o),
		)?;
		let mut generated = p.generate(false);
		self.last_generated = generated.text.clone();
		if crate::engine::requires_loader(&generated.text) {
			return Err(Failure::Refused(
				"execution session does not support source loading".into(),
			));
		}
		let mut sources = self.sources()?;
		sources
			.insert(Source::memory(&generated.text).map_err(|e| fault(e.to_string()))?)
			.map_err(|e| fault(e.to_string()))?;
		let mut diagnostics = rune::Diagnostics::new();
		let referenced: Vec<_> = p
			.referenced
			.iter()
			.filter_map(|n| self.state.get(n).map(|v| (n.as_str(), v)))
			.collect();
		let delta_names: Vec<_> = p.delta_names.iter().map(String::as_str).collect();
		#[cfg(test)]
		{
			self.last_compile_times.clear();
		}
		#[cfg(test)]
		let first_started = std::time::Instant::now();
		let mut compiled = self.domain.compile_session(
			&self.context,
			&mut sources,
			&mut diagnostics,
			number as u64,
			&referenced,
			&delta_names,
		);
		#[cfg(test)]
		self.last_compile_times.push(first_started.elapsed());
		let awaits = compiled.is_err()
			&& diagnostics.diagnostics().iter().any(|d| match d {
				rune::diagnostics::Diagnostic::Fatal(f) => f
					.as_compile_error()
					.is_some_and(|e| e.requires_async_context()),
				_ => false,
			});
		if awaits {
			generated = p.generate(true);
			self.last_generated = generated.text.clone();
			sources = self.sources()?;
			sources
				.insert(Source::memory(&generated.text).map_err(|e| fault(e.to_string()))?)
				.map_err(|e| fault(e.to_string()))?;
			diagnostics = rune::Diagnostics::new();
			#[cfg(test)]
			let second_started = std::time::Instant::now();
			compiled = self.domain.compile_session(
				&self.context,
				&mut sources,
				&mut diagnostics,
				number as u64,
				&referenced,
				&delta_names,
			);
			#[cfg(test)]
			self.last_compile_times.push(second_started.elapsed());
		}
		let key = match compiled {
			Ok(k) => k,
			Err(e) => {
				use rune::execution::error::Refusal;
				// An offset in a module of an extension is none in the input.
				let place = |f: &rune::diagnostics::FatalDiagnostic| {
					let own = f.source_id() == SourceId::new(0);
					let error = f.as_compile_error().filter(|_| own)?;
					generated.map.locate(error.span().range().start)
				};
				let first = diagnostics.diagnostics().iter().find_map(|d| match d {
					rune::diagnostics::Diagnostic::Fatal(f) => {
						f.as_compile_error().map(|e| (e.to_string(), place(f)))
					}
					_ => None,
				});
				let at = match &first {
					Some((_, at)) => *at,
					None => e
						.location
						.filter(|l| l.source == 0)
						.and_then(|l| generated.map.locate(l.start as usize)),
				};
				let at = at.unwrap_or((number, 0.into()));

				if let Some((origin, reason)) = diagnostics.diagnostics().iter().find_map(|d| {
					let rune::diagnostics::Diagnostic::Fatal(f) = d else {
						return None;
					};
					let error = f.as_compile_error()?;
					let reason = if let Some(do_move) = error.async_block_value_refusal() {
						remedy::async_block_value(do_move)
					} else {
						let binding = error.retained_async_move_refusal()?;
						remedy::retained_async_move(binding)
					};
					Some((place(f), reason))
				}) {
					let origin = origin.unwrap_or(at);
					return Err(self.refused_at(&reason, origin.0, origin.1));
				}
				if let Some((origin, function, caller, as_value, remove_await)) =
					diagnostics.diagnostics().iter().find_map(|d| match d {
						rune::diagnostics::Diagnostic::Fatal(f) => {
							let error = f.as_compile_error()?;
							let (function, caller, as_value, remove_await) =
								error.script_await_refusal()?;
							Some((place(f), function, caller, as_value, remove_await))
						}
						_ => None,
					}) {
					let function = function.to_string();
					let function = function.trim_start_matches("::");
					let caller = caller.to_string();
					let caller = caller.trim_start_matches("::");
					let mut origin = origin.unwrap_or(at);
					// Every retained body is compiled before any effect. A changed
					// declaration that invalidates an earlier caller is rejected here;
					// its proposed declaration set never replaces the live one.
					if let Some(name) = function.split("::").next()
						&& let (Some(old), Some(new)) =
							(self.declarations.get(name), p.declarations.get(name))
						&& new.input == number
						&& old.source != new.source
						&& origin.0 != number
					{
						origin = (number, new.offset.into());
					}
					return Err(self.refused_at(
						&remedy::script_await(caller, function, as_value, remove_await),
						origin.0,
						origin.1,
					));
				}
				if let Some((host, as_value)) =
					diagnostics.diagnostics().iter().find_map(|d| match d {
						rune::diagnostics::Diagnostic::Fatal(f) => {
							f.as_compile_error().and_then(|e| e.async_host_refusal())
						}
						_ => None,
					}) {
					let host = host.to_string();
					let host = host.trim_start_matches("::");
					return Err(self.refused_at(&remedy::await_call(host, as_value), at.0, at.1));
				}
				if let Some(construct) = diagnostics.diagnostics().iter().find_map(|d| match d {
					rune::diagnostics::Diagnostic::Fatal(f) => {
						f.as_compile_error().and_then(|e| e.execution_refusal())
					}
					_ => None,
				}) {
					return Err(self.refused_at(
						&self
							.frontend
							.fallback(&format!("execution session does not support {construct}")),
						at.0,
						at.1,
					));
				}
				if let Some(refusal) = e.refusal
					&& refusal != Refusal::FrontendDiagnostic
				{
					if refusal == Refusal::Native {
						let host = diagnostics.diagnostics().iter().find_map(|d| match d {
							rune::diagnostics::Diagnostic::Fatal(f) => f
								.as_compile_error()
								.filter(|c| {
									e.location
										.is_some_and(|l| c.span().range().start == l.start as usize)
								})
								.and_then(|c| c.unenrolled_host()),
							_ => None,
						});
						if let Some(host) = host {
							let name = host.to_string();
							let name = name.trim_start_matches("::");
							return Err(self.refused_at(
								&self.frontend.fallback(&format!(
									"{name} needs {}, not yet available in an execution session",
									host_wait_reason(name)
								)),
								at.0,
								at.1,
							));
						}
					}
					return Err(self.unsupported(refused_construct(refusal), at));
				}

				let origin = first
					.as_ref()
					.and_then(|(_, at)| *at)
					.and_then(|(i, o)| self.origin(i, o));
				return Err(Failure::Compile {
					message: first
						.map(|(m, _)| m)
						.unwrap_or_else(|| format!("{}: {:?}", e.operation, e.kind)),
					origin,
				});
			}
		};
		self.maps.insert(number as u64, generated.map);
		let scripts = sources.scripts().iter().map(|item| item.try_clone());
		self.scripts = scripts
			.collect::<std::result::Result<_, _>>()
			.map_err(fault)?;
		hold_types(&mut self.strays, &self.declarations, &p.declarations);
		let result = (|| {
			let fields: Vec<_> = p
				.referenced
				.iter()
				.filter_map(|n| self.state.get(n).map(|v| (n.as_str(), v)))
				.collect();
			let restored = self
				.domain
				.record_from_fields(&fields)
				.map_err(|e| fault(format!("{e:?}")))?;
			let entry = self
				.domain
				.entry(&key, rune::Hash::type_hash(["main"]))
				.map_err(|e| fault(format!("{e:?}")))?;
			self.lifecycle.begin().map_err(fault)?;
			let mut run = || {
				awaiting::run(
					&mut self.domain,
					&key,
					entry,
					&restored,
					self.budget,
					interrupted,
					awaiting::Locations {
						maps: &self.maps,
						inputs: &self.inputs,
						numberings: &self.numberings,
						awaits,
					},
				)
			};
			let output = if awaits {
				self.runtime.with_host_wait(run).map_err(fault)??
			} else {
				run()?
			};
			{
				let view_fault = |e: rune::execution::error::Error| fault(format!("{e:?}"));
				let view = self
					.domain
					.view(
						&output,
						ViewLimits {
							nodes: usize::MAX,
							depth: usize::MAX,
						},
					)
					.map_err(view_fault)?;
				let root = view.root().map_err(view_fault)?;
				if let Some(payload) =
					crate::format::execution::entry_error(&root).map_err(view_fault)?
				{
					let message =
						crate::format::execution::entry_error_text(payload, &self.fields())
							.map_err(fault)?;
					return Err(Failure::Returned(message));
				}
			}
			let delta = self
				.domain
				.get(&output, 0)
				.map_err(|e| fault(format!("{e:?}")))?;
			let value = self
				.domain
				.get(&output, 1)
				.map_err(|e| fault(format!("{e:?}")))?;
			let mut staged = Vec::new();
			for name in &p.delta_names {
				staged.push((
					name.clone(),
					self.domain
						.field(&delta, name)
						.map_err(|e| fault(format!("{e:?}")))?,
				));
			}
			for (name, value) in staged {
				self.state.insert(name, value);
			}
			release_types(&mut self.strays, &p.declarations);
			self.declarations = p.declarations;
			self.names = p.names;
			Ok(value)
		})();
		let release = self
			.domain
			.release_program(key)
			.map_err(|e| fault(format!("entry release: {e:?}")));
		self.after_cleanup(result, release)
	}
	fn unsupported(&self, construct: &str, at: (usize, At)) -> Failure {
		self.refused_at(
			&self.frontend.fallback(&format!(
				"{construct} is not available in an execution session"
			)),
			at.0,
			at.1,
		)
	}

	fn origin(&self, input: usize, at: At) -> Option<Origin> {
		origin_in(&self.inputs, &self.numberings, input, at)
	}
	fn refused_at(&self, message: &str, input: usize, at: impl Into<At>) -> Failure {
		match self.origin(input, at.into()) {
			Some(o) => Failure::Refused(format!("{message} ({})", o.place())),
			None => Failure::Refused(message.to_owned()),
		}
	}
}
/// The name of a refused form, for a session and for a settings file.
pub(crate) fn refused_construct(refusal: rune::execution::error::Refusal) -> &'static str {
	use rune::execution::error::Refusal::*;
	match refusal {
		OpaqueEntry => "host values outside a checked session entry",
		OpaqueDebug => "debug formatting of a host value",
		OpaqueProofLimit => "host-value admission exceeding the proof work limit",
		OpaqueEnvelope => "an invalid host-value session envelope",
		OpaqueIngress => "a host-value factory or method taken as a function value",
		OpaqueReceiver => "an unproven or unsupported host-value receiver",
		OpaquePattern => "a pattern on a host value",
		OpaqueArgument => "a host value passed to a script or unsupported host function",
		OpaqueOperation => "this operation on a host value",
		OpaqueCapture => "a closure capturing a host value",
		OpaqueContainer => "a host value in a user container",
		OpaqueReturn => "a host value returned from a script function",
		AsyncBlock => "an async block",
		AsyncFunction => "an async function",
		Await => "awaiting a future value or non-async host call",
		AwaitRequired => {
			"an asynchronous host call without .await; await its call as f(args).await"
		}
		FutureValue => "a future as a value",
		Select => "select",
		Arity => "this call",
		CallClosure => "this use of a closure",
		Assignment => "this assignment target",
		ByteStr => "byte-string literals",
		Call => "this indirect function call",
		CodeLimit => "a program exceeding the execution capacity",
		Condition => "this condition form",
		ConstCall | ConstCollection | ConstCycle | ConstFn | UnresolvedConstant => {
			"this constant expression"
		}
		DepthLimit => "expressions exceeding the nesting limit",
		Field | FieldIndex => "this field access",
		Format | FormatParts | FormatSpec => "this formatting expression",
		FrontendDiagnostic => "this source form",
		GeneratorFunction | Yield => "async streams and a top-level yield",
		Impl => "impl declarations",
		Import => "imports",
		LabelledBlock | LoopControl => "this loop-control form",
		Macro => "this macro",
		Match => "this match expression",
		Method => "this method call",
		Module => "module declarations",
		Native => "this function or value",
		ObjectConstructor => "this object constructor",
		Operator => "this operator",
		Pattern => "this pattern",
		Range => "this range",
		SourceLimit => "sources exceeding the size limit",
		Static => "static declarations",
		TypeExpr => "this type expression",
		TypeTable => "types exceeding the identity-table capacity",
		UnresolvedFunction => "this unresolved function",
		Variable => "this unresolved variable",
		Entry => "this host entry requiring a receiver proof",
	}
}

fn origin_in(inputs: &[Input], numberings: &[usize], input: usize, at: At) -> Option<Origin> {
	let (text, file) = inputs.get(input.checked_sub(1)?)?.source(at)?;
	let (line, column, text) = position(text, at.offset);
	let epoch = numberings.partition_point(|&boundary| boundary < input);
	let base = epoch.checked_sub(1).map_or(0, |i| numberings[i]);
	Some(Origin {
		input,
		number: InputNumber {
			position: input - base,
			older_numbering: (epoch != numberings.len()).then_some(epoch + 1),
		},
		line,
		column,
		text,
		file: file.map(str::to_owned),
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn every_refusal_has_truthful_async_classification() {
		use rune::execution::error::Refusal::*;
		for refusal in [
			Arity,
			Assignment,
			AsyncBlock,
			AsyncFunction,
			Await,
			ByteStr,
			Call,
			CallClosure,
			CodeLimit,
			Condition,
			ConstCall,
			ConstCollection,
			ConstCycle,
			ConstFn,
			DepthLimit,
			Field,
			FieldIndex,
			Format,
			FormatParts,
			FormatSpec,
			FrontendDiagnostic,
			GeneratorFunction,
			Impl,
			Import,
			LabelledBlock,
			LoopControl,
			Macro,
			Match,
			Method,
			Module,
			Native,
			ObjectConstructor,
			Operator,
			Pattern,
			Range,
			Select,
			SourceLimit,
			Static,
			TypeExpr,
			TypeTable,
			UnresolvedConstant,
			UnresolvedFunction,
			Variable,
			Yield,
			Entry,
		] {
			assert_eq!(
				matches!(
					refused_construct(refusal),
					"an async block"
						| "an async function"
						| "awaiting a future value or non-async host call"
						| "select"
				),
				matches!(refusal, AsyncBlock | AsyncFunction | Await | Select),
				"{refusal:?}"
			);
		}
	}

	#[test]
	fn constant_data_is_fresh_recursively() {
		for (source, expected) in [
			("const A=[];A", "[]"),
			("const A=[1,\"x\",true];A", "[1, \"x\", true]"),
			("const A=(1,\"x\");A", "(1, \"x\")"),
			(
				"const A=[1,2];let x=A;x.push(3);(x,A)",
				"([1, 2, 3], [1, 2])",
			),
			(
				"const A=[[1]];let x=A;let y=x[0];y.push(2);(x,A)",
				"([[1, 2]], [[1]])",
			),
			(
				"const A=#{a:[1]};let x=A;x.a.push(2);(x,A)",
				"({\"a\": [1, 2]}, {\"a\": [1]})",
			),
			(
				"const A=[1];const B=[A,A];let x=B;x[0].push(2);(x,B)",
				"([[1, 2], [1]], [[1], [1]])",
			),
			("const A=\"x\";let x=A;x.push('y');(x,A)", "(\"xy\", \"x\")"),
			("const A=2;const B=A*3+1;B", "7"),
			("const A=[1,2];const B=A[0];B", "1"),
			("const A={let x=2;x+1};A", "3"),
			("const A=if true {1}else{2};A", "1"),
		] {
			let mut s = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
			assert_eq!(
				s.eval_rendered(source, &crate::format::Limits::default())
					.unwrap(),
				Some(expected.into()),
				"{source}"
			);
		}
	}

	#[test]
	fn constant_deferred_forms_are_not_async() {
		for (source, construct) in [
			("const fn f(x){x+1} let n=2; f(n)", "constant expression"),
			("const A=b\"ab\";A", "byte-string constants"),
		] {
			let mut s = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
			let Err(Failure::Refused(message)) = s.eval(source) else {
				panic!("expected refusal for {source}");
			};
			assert!(message.contains(construct), "{source}: {message}");
			assert!(!message.contains("async"), "{source}: {message}");
		}
	}

	#[test]
	fn constant_functions_values_and_independent_materialization() {
		for (source, expected) in [
			("const fn f(x){x+1} f(2)", "3"),
			(
				"const fn list(){[2]} fn fresh(){list()} let a=fresh();a.push(3);(a,fresh())",
				"([2, 3], [2])",
			),
			(
				"const fn f(){Some([1])} const A=f();let x=A;let y=x.0;y.push(2);(x,A)",
				"(Some([1, 2]), Some([1]))",
			),
			(
				"const fn f(){[#{x:[1]}]} const A=f();let x=A;x[0].x.push(2);(x,A)",
				"([{\"x\": [1, 2]}], [{\"x\": [1]}])",
			),
			(
				"const fn f(n){if n==0{0}else{1+f(n-1)}} const A=f(8);A",
				"8",
			),
			(
				"const fn g(x){x} const fn f(){g(return 7)} const A=f();A",
				"7",
			),
		] {
			let mut old = Session::new(context()).unwrap();
			let mut fresh = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
			let (legacy, domain) = super::transcripts::parity_observe(&mut old, &mut fresh, source);
			assert_eq!(legacy, domain, "{source}");
			assert_eq!(domain["value"], expected);
			old.close().unwrap();
			fresh.close().unwrap();
		}
	}
	#[test]
	fn constant_function_failures_preserve_session() {
		for source in [
			"const fn f(x){x} const A=f();A",
			"const fn f(x,y){x} const A=f(1/0,Some(1)+1);A",
			"const fn f(){loop{}} const A=f();A",
			"const fn f(){let x=[0];x[0]=1;x} const A=f();A",
			"const fn f(){f()} const A=f();A",
			"const fn f(n){if n==0{1}else{f(n-1)+f(n-1)}} const A=[f(14),f(14),f(14),f(14),f(14)];A",
			"const fn f(){A} const A=f();A",
			"const fn f(){B} const fn g(){A} const A=f();const B=g();A",
		] {
			let mut session = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
			let limits = crate::format::Limits::default();
			session
				.eval_rendered("let keep=[7];const OLD=9;0", &limits)
				.unwrap();
			assert!(session.eval(source).is_err(), "{source}");
			assert_eq!(
				session.eval_rendered("(keep,OLD)", &limits).unwrap(),
				Some("([7], 9)".into())
			);
			session.close().unwrap();
		}
	}

	#[test]
	fn constant_function_cross_input_refusals() {
		for (definition, call, construct) in [
			(
				"const fn f(n){if n==0{1}else{f(n-1)+f(n-1)}}",
				"const A=f(17);A",
				"work",
			),
			("const fn f(){loop{}}", "const A=f();A", "work"),
			("const fn f(){f()}", "const A=f();A", "live-call"),
		] {
			let mut session = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
			let limits = crate::format::Limits::default();
			session
				.eval_rendered("let keep=[7];const OLD=9;0", &limits)
				.unwrap();
			session.eval(definition).unwrap();
			let Err(Failure::Refused(message)) = session.eval(call) else {
				panic!("expected cross-input refusal: {construct}");
			};
			assert!(message.contains(construct), "{message}");
			assert!(
				message.contains("use the legacy session engine"),
				"{message}"
			);
			let mut single = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
			let Err(Failure::Refused(same)) = single.eval(&format!("{definition} {call}")) else {
				panic!("expected single-input refusal");
			};
			let detail = |s: &str| s.split(" (input ").next().unwrap().to_owned();
			assert_eq!(detail(&message), detail(&same));
			assert_eq!(
				session.eval_rendered("(keep,OLD)", &limits).unwrap(),
				Some("([7], 9)".into())
			);
			single.close().unwrap();
			session.close().unwrap();
		}
	}

	#[test]
	fn constant_type_diagnostic_preserves_old_bindings() {
		let mut s = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
		let limits = crate::format::Limits::default();
		s.eval_rendered("const A=1;const C=A+1;C", &limits).unwrap();
		let Err(Failure::Compile { message, origin }) = s.eval("const A=\"x\";A") else {
			panic!("expected type error");
		};
		assert_eq!(
			message,
			"Expected type `std::string::String` but found `std::i64`"
		);
		assert_eq!(origin.unwrap().input, 1);
		assert_eq!(
			s.eval_rendered("(A,C)", &limits).unwrap(),
			Some("(1, 2)".into())
		);
	}

	#[test]
	fn constant_diagnostic_async_categories_are_truthful() {
		for source in ["async {1}", "async move {1}"] {
			let mut s = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
			let Err(Failure::Refused(message)) = s.eval(source) else {
				panic!("expected async refusal: {source}");
			};
			assert!(
				message.contains("block futures as values"),
				"{source}: {message}"
			);
		}
		let mut s = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
		assert_eq!(
			s.eval_rendered(
				"async fn f(){1} f().await",
				&crate::format::Limits::default()
			)
			.unwrap(),
			Some("1".into())
		);
		assert_eq!(
			s.eval_rendered(
				"const A=\"async await select\";/* async */ A",
				&crate::format::Limits::default()
			)
			.unwrap(),
			Some("\"async await select\"".into())
		);
	}

	#[test]
	fn constant_expansion_bound_is_named_and_transactional() {
		let mut s = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
		let mut source = String::from("const A0=[1];");
		for n in 1..5 {
			let children = vec![format!("A{}", n - 1); 16].join(",");
			source.push_str(&format!("const A{n}=[{children}];"));
		}
		source.push_str("A4");
		let message = match s.eval(&source) {
			Err(Failure::Refused(message)) => message,
			Err(e) => panic!("unexpected failure: {e:?}"),
			Ok(_) => panic!("expected expansion bound"),
		};
		assert!(message.contains("65536"), "{message}");
		assert_eq!(
			s.eval_rendered("7", &crate::format::Limits::default())
				.unwrap(),
			Some("7".into())
		);
	}

	fn context() -> Context {
		let mut c = Context::with_default_modules().unwrap();
		crate::install_core(&mut c).unwrap();
		c
	}
	#[test]
	fn armed_transport_failure_and_prearmed_interrupt_preserve_state() {
		// This ownership/arming test does not need host signal registration.
		let mut s =
			DomainSession::new(Context::with_default_modules().unwrap(), DEFAULT_CEILING).unwrap();
		let limits = crate::format::Limits::default();
		s.eval_rendered("let a=[1];let alias=a;0", &limits).unwrap();
		let before = s.next_number();
		let generated = s.last_generated().to_owned();
		let error = s
			.eval_rendered_with_armed("alias.push(2);9", &limits, None, &mut |number| {
				assert_eq!(number, before);
				Err(std::io::Error::other("lost armed transport"))
			})
			.unwrap_err();
		assert_eq!(error.to_string(), "lost armed transport");
		assert_eq!(s.last_generated(), generated);
		assert_eq!(
			s.eval_rendered("a.len()", &limits).unwrap(),
			Some("1".into())
		);
		let interrupted = std::cell::Cell::new(false);
		let result = s
			.eval_interruptible_armed("alias.push(2);9", || interrupted.get(), &mut |_| {
				interrupted.set(true);
				Ok(())
			})
			.unwrap();
		assert!(matches!(result, Err(Failure::Interrupted)));
		assert_eq!(
			s.eval_rendered("a.len()", &limits).unwrap(),
			Some("1".into())
		);
		let mut armed = 0;
		let result = s
			.eval_rendered_with_armed(
				"a.push(2);let future=async {1};0",
				&limits,
				None,
				&mut |_| {
					armed += 1;
					Ok(())
				},
			)
			.unwrap();
		assert_eq!(armed, 1);
		assert!(matches!(result, Err(Failure::Refused(_))));
		assert_eq!(
			s.eval_rendered("a.len()", &limits).unwrap(),
			Some("1".into())
		);
	}
	#[test]
	fn refusal_policy_and_budget_preserve_state() {
		let mut s = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
		s.eval_rendered(
			"let a=[1];let f=|n|n+1;0",
			&crate::format::Limits::default(),
		)
		.unwrap();
		for text in [
			"a.push(2); let future=async {1};0",
			"a.push(2); async {1}",
			"use std::fmt;",
		] {
			let failure = s.eval(text).expect_err(text);
			assert!(matches!(failure, Failure::Refused(_)), "{text}: {failure}");
			assert_eq!(
				s.eval_rendered("a.len()", &crate::format::Limits::default())
					.unwrap(),
				Some("1".into())
			);
		}
		s.budget = 1024;
		assert!(matches!(s.eval("loop {}"), Err(Failure::Budget(1024))));
		s.budget = BUDGET;
		assert_eq!(
			s.eval_rendered("a.len()", &crate::format::Limits::default())
				.unwrap(),
			Some("1".into())
		);
		let limits = crate::format::Limits::default();
		assert_eq!(
			s.eval_rendered("a.push(2); [1].iter().map(f).collect::<Vec>()", &limits)
				.unwrap(),
			Some("[2]".into())
		);
		assert_eq!(
			s.eval_rendered("a.len()", &limits).unwrap(),
			Some("2".into())
		);
	}
	#[test]
	fn cleanup_failure_preserves_primary_error() {
		let mut s = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
		let expected = s.eval("1/0").expect_err("division");
		s.reset();
		s.collect_fail_after = Some(1);
		let actual = s.eval("1/0").expect_err("division with cleanup failure");
		assert_eq!(actual.to_string(), expected.to_string());
		assert!(matches!(
			actual,
			Failure::Runtime {
				origin: Some(_),
				..
			}
		));
		assert_eq!(s.cleanup_notes.len(), 1);
		assert!(s.cleanup_notes[0].contains("injected program collection failure"));
		s.cleanup_notes.clear();
		s.collect_fail_after = Some(1);
		assert!(
			s.eval("7")
				.expect_err("cleanup failure on success")
				.to_string()
				.contains("injected program collection failure")
		);
		assert!(s.cleanup_notes.is_empty());
	}
	#[test]
	fn pure_loop_interrupt_is_checked_at_next_slice_and_collects() {
		let mut s = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
		let initial = s.domain.live_counts();
		for _ in 0..4 {
			let mut checks = 0;
			let outcome = s.eval_interruptible("loop {}", || {
				checks += 1;
				checks == 2
			});
			assert!(matches!(outcome, Err(Failure::Interrupted)));
			assert_eq!(checks, 2);
			assert_eq!(s.domain.live_counts(), initial);
		}
		assert_eq!(
			s.eval_rendered("7", &crate::format::Limits::default())
				.unwrap(),
			Some("7".into())
		);
	}
	#[test]
	fn collection_plateaus_and_reset_releases_closure_programs() {
		let mut s = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
		let empty = s.domain.live_counts();
		let limits = crate::format::Limits::default();
		s.eval_rendered("let f=||7;let alias=f;0", &limits).unwrap();
		let retained = s.domain.live_counts();
		assert!(retained.0 > 0);
		s.eval_rendered("[1,2,3]", &limits).unwrap();
		let capacity = s.domain.capacity_counts().unwrap();
		for _ in 0..8 {
			s.eval_rendered("[1,2,3]", &limits).unwrap();
			assert_eq!(s.domain.live_counts(), retained);
			assert_eq!(s.domain.capacity_counts().unwrap(), capacity);
			assert!(s.eval("async {1}").is_err());
			assert_eq!(s.domain.live_counts(), retained);
		}
		s.eval_rendered("f=0;0", &limits).unwrap();
		assert_eq!(s.domain.live_counts().0, retained.0);
		s.eval_rendered("alias=0;0", &limits).unwrap();
		assert_eq!(s.domain.live_counts().0, 0);
		s.reset();
		assert_eq!(s.domain.live_counts(), empty);
		assert_eq!(s.next_number(), 1);
		assert!(s.maps.is_empty());
		assert_eq!(s.eval_rendered("9", &limits).unwrap(), Some("9".into()));
	}
	#[test]
	fn inspection_is_read_only_bounded_and_works_at_latched_ceiling() {
		let mut old = Session::new(context()).unwrap();
		let mut s = DomainSession::new(context(), DEFAULT_CEILING).unwrap();
		let text = "struct P{x} let v=P{x:[1,2]};let n=7;0";
		drop(old.eval(text).unwrap());
		s.eval_rendered(text, &crate::format::Limits::default())
			.unwrap();
		let limits = crate::inspect::InspectLimits::default();
		let before = s.domain.live_counts();
		s.over_ceiling = true;
		assert_eq!(
			crate::inspect::vars(&old, &limits),
			crate::inspect::domain_vars(&s, &limits).0
		);
		for name in [None, Some("v"), Some("P"), Some("missing")] {
			assert_eq!(
				crate::inspect::help(&old, &[], &[], name, &limits),
				crate::inspect::domain_help(&s, &[], &[], name, &limits).0
			);
		}
		assert_eq!(s.domain.live_counts(), before);
		assert!(matches!(s.eval("7"), Err(Failure::OverCeiling { .. })));
		s.reset();
		assert!(!s.over_ceiling());
		assert!(s.eval("7").is_ok());
	}
	#[test]
	fn native_presenter_input_refuses_before_host_effects() {
		#[derive(rune::Any)]
		struct Native;
		let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
		let observed = calls.clone();
		let mut c = context();
		let mut m = rune::Module::new();
		m.ty::<Native>().unwrap();
		m.function("native", move || {
			observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
			Native
		})
		.build()
		.unwrap();
		c.install(m).unwrap();
		let mut presenters = crate::present::Presenters::default();
		presenters
			.register::<Native>(|_, _| panic!("presenter must never run"))
			.unwrap();
		let mut s = DomainSession::new(c, DEFAULT_CEILING)
			.unwrap()
			.with_presenters(presenters);
		let mut armed = 0;
		let refused = s
			.eval_rendered_with_armed(
				"native()",
				&crate::format::Limits::default(),
				None,
				&mut |_| {
					armed += 1;
					Ok(())
				},
			)
			.unwrap();
		assert_eq!(armed, 1);
		assert!(matches!(refused, Err(Failure::Refused(_))));
		assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
		assert_eq!(
			s.eval_rendered("7", &crate::format::Limits::default())
				.unwrap(),
			Some("7".into())
		);
		s.reset();
		assert!(matches!(s.eval("native()"), Err(Failure::Refused(_))));
		assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
	}
}

#[cfg(test)]
pub(super) mod transcripts;

mod awaiting;
mod frames;

/// Small admission-work grouping shared by the pinned inventory.
pub(crate) fn host_wait_reason(name: &str) -> &'static str {
	match name {
		"http::get_bytes" | "http::request_bytes" => "bytes",
		"fs::read_bytes" => "bytes",
		"process::run_bytes" => "argument-vector/options input and bytes output",
		_ => "host enrollment",
	}
}

#[cfg(test)]
mod opaque_tests {
	use super::*;
	fn context() -> Context {
		let mut context = Context::with_default_modules().unwrap();
		crate::install_core(&mut context).unwrap();
		crate::interchange::install_test_factory(&mut context).unwrap();
		context
	}
	fn session() -> DomainSession {
		DomainSession::new(context(), DEFAULT_CEILING).unwrap()
	}
	fn shown(session: &mut DomainSession, input: &str) -> String {
		session
			.eval_rendered(input, &crate::format::Limits::default())
			.unwrap()
			.unwrap_or_default()
	}
	#[derive(rune::Any)]
	#[rune(item=::other_host)]
	struct Other {
		made: std::sync::Arc<std::sync::atomic::AtomicUsize>,
		drops: std::sync::Arc<std::sync::atomic::AtomicUsize>,
		displays: std::sync::Arc<std::sync::atomic::AtomicUsize>,
	}
	impl Drop for Other {
		fn drop(&mut self) {
			self.drops.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
		}
	}
	fn other_context() -> (
		Context,
		std::sync::Arc<std::sync::atomic::AtomicUsize>,
		std::sync::Arc<std::sync::atomic::AtomicUsize>,
		std::sync::Arc<std::sync::atomic::AtomicUsize>,
	) {
		let mut c = context();
		let made = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
		let drops = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
		let displays = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
		let mut m = rune::Module::with_crate("other_host").unwrap();
		m.opaque_type::<Other>(
			|_| 1,
			|v, f| {
				use rune::alloc::fmt::TryWrite;
				v.displays.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
				f.try_write_str("other")?;
				Ok(())
			},
		)
		.unwrap();
		m.opaque_method::<Other, _, _>(
			"shape",
			|v: &Other| v.made.load(std::sync::atomic::Ordering::SeqCst) as i64,
			None,
		)
		.unwrap();
		c.install(m).unwrap();
		let mut m = rune::Module::with_crate("rnx_test").unwrap();
		let (a, b, d) = (made.clone(), drops.clone(), displays.clone());
		m.opaque_factory::<Other, _, _>("other", move || {
			a.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
			Other {
				made: a.clone(),
				drops: b.clone(),
				displays: d.clone(),
			}
		})
		.unwrap();
		c.install(m).unwrap();
		(c, made, drops, displays)
	}
	#[test]
	fn file_pair_refuses_before_effects_with_independent_session_inputs() {
		use std::sync::{
			Arc,
			atomic::{AtomicUsize, Ordering::SeqCst},
		};
		#[derive(rune::Any)]
		#[rune(item = ::pair_fixture)]
		struct Model;
		#[derive(rune::Any)]
		#[rune(item = ::pair_fixture)]
		struct Input;
		let mut module = rune::Module::with_crate("pair_fixture").unwrap();
		module.opaque_type::<Model>(|_| 1, |_, _| Ok(())).unwrap();
		module.opaque_type::<Input>(|_| 1, |_, _| Ok(())).unwrap();
		let calls = Arc::new(AtomicUsize::new(0));
		let count = calls.clone();
		module
			.opaque_factory("model", move || {
				count.fetch_add(1, SeqCst);
				Model
			})
			.unwrap();
		module.opaque_factory("input", || Input).unwrap();
		module
			.opaque_method::<Input, _, _>("read", |_: &Input| 42i64, None)
			.unwrap();
		module
			.file_pair_producer(
				"apply",
				|_: &Model, _: &Input| Ok(Input),
				|_, _, _| panic!("file handler ran"),
			)
			.unwrap();
		module
			.file_unary_producer("unary", |_: &Input| -> std::result::Result<Input, String> {
				panic!("file unary ran in session")
			})
			.unwrap();
		module
			.file_names_producer(
				"export",
				|_: &Model, _: rune::Value| Ok(Input),
				|_, _, _| panic!("file export ran in a session"),
			)
			.unwrap();
		let mut ctx = context();
		ctx.install(module).unwrap();
		let mut session = DomainSession::new(ctx, DEFAULT_CEILING).unwrap();
		shown(
			&mut session,
			"let m=pair_fixture::model(); let x=pair_fixture::input();",
		);
		let outcome = session.eval("let side=pair_fixture::model();let y=m.apply(x)?;y.read()");
		assert!(matches!(outcome, Err(Failure::Refused(_))), "{outcome:?}");
		let outcome = session.eval("let side=pair_fixture::model();let y=x.unary()?;y.read()");
		assert!(matches!(outcome, Err(Failure::Refused(_))), "{outcome:?}");
		let outcome =
			session.eval(r#"let side=pair_fixture::model(); let y=m.export(["v"])?; y.read()"#);
		assert!(matches!(outcome, Err(Failure::Refused(_))), "{outcome:?}");
		assert_eq!(calls.load(SeqCst), 1);
		assert_eq!(shown(&mut session, "x.read()"), "42");
	}
	#[test]
	fn shared_constructor_uses_qualified_call_and_typed_argument() {
		use std::sync::{
			Arc,
			atomic::{AtomicUsize, Ordering::SeqCst},
		};
		#[derive(rune::Any)]
		#[rune(item = ::constructor_input)]
		struct Input(i64);
		#[derive(rune::Any)]
		#[rune(item = ::constructor_output)]
		struct Output(i64);
		let calls = Arc::new(AtomicUsize::new(0));
		let invoked = calls.clone();
		let mut inputs = rune::Module::with_crate("constructor_input").unwrap();
		inputs.opaque_type::<Input>(|_| 8, |_, _| Ok(())).unwrap();
		inputs.opaque_factory("input", || Input(3)).unwrap();
		inputs.opaque_factory("bad", || Input(0)).unwrap();
		let mut outputs = rune::Module::with_crate("constructor_output").unwrap();
		outputs.opaque_type::<Output>(|_| 8, |_, _| Ok(())).unwrap();
		outputs
			.opaque_method::<Output, _, _>("read", |o: &Output| o.0, None)
			.unwrap();
		outputs
			.opaque_shared_constructor(
				"make",
				|_: &Input| -> std::result::Result<Output, String> {
					panic!("stock constructor entered")
				},
				move |v: &Input, credit| {
					assert!(credit >= 8);
					invoked.fetch_add(1, SeqCst);
					if v.0 == 0 {
						return Ok(Err("conversion refused".to_owned()));
					}
					Ok(Ok(Output(v.0)))
				},
			)
			.unwrap();
		let mut ctx = context();
		ctx.install(outputs).unwrap();
		let mut session = DomainSession::new(ctx, DEFAULT_CEILING).unwrap();
		assert!(matches!(
			session.eval("constructor_output::Output::make(3)?"),
			Err(Failure::Refused(_))
		));
		let mut ctx = session.context;
		ctx.install(inputs).unwrap();
		let mut sources = rune::Sources::new();
		sources
			.insert(
				rune::Source::memory("pub fn main(d){constructor_output::Output::make(d)?}")
					.unwrap(),
			)
			.unwrap();
		assert!(
			rune::execution::frontend::compile(
				&mut sources,
				&ctx,
				&mut rune::Diagnostics::new(),
				1
			)
			.is_err()
		);
		let mut session = DomainSession::new(ctx, DEFAULT_CEILING).unwrap();
		shown(&mut session, "let d=constructor_input::input();");
		shown(&mut session, "let t=constructor_output::Output::make(d)?;");
		assert_eq!(shown(&mut session, "t.read()"), "3");
		for src in [
			"constructor_output::Output::make(3)?",
			"constructor_output::Output::make(d,d)?",
			"constructor_output::Output::make(d)",
			"constructor_output::Output::make",
			"let f=constructor_output::Output::make; f(d)?",
			"t.make(d)?",
			"d.make()?",
		] {
			assert!(
				matches!(session.eval(src), Err(Failure::Refused(_))),
				"{src}"
			);
		}
		shown(&mut session, "drop(d);0");
		let moved = session.eval("constructor_output::Output::make(d)?");
		assert!(
			matches!(&moved,Err(Failure::Runtime{message,..}) if message.contains("moved")),
			"{moved:?}"
		);
		assert_eq!(calls.load(SeqCst), 1);
		let failed = session.eval("constructor_output::Output::make(constructor_input::bad())?");
		assert!(
			matches!(&failed,Err(Failure::Returned(text)) if text.contains("conversion refused")),
			"{failed:?}"
		);
		assert_eq!(calls.load(SeqCst), 2);
	}

	#[test]
	fn shared_producer_receives_selected_names_and_call_credit() {
		use std::result::Result;
		use std::sync::{
			Arc,
			atomic::{AtomicUsize, Ordering::SeqCst},
		};
		#[derive(rune::Any)]
		#[rune(item = ::producer_test)]
		struct Source(i64);
		#[derive(rune::Any)]
		#[rune(item = ::product_test)]
		struct Product(i64, Arc<AtomicUsize>);
		impl Drop for Product {
			fn drop(&mut self) {
				self.1.fetch_add(1, SeqCst);
			}
		}
		let calls = Arc::new(AtomicUsize::new(0));
		let drops = Arc::new(AtomicUsize::new(0));
		let invoked = calls.clone();
		let destroyed = drops.clone();
		let mut context = context();
		let mut outputs = rune::Module::with_crate("product_test").unwrap();
		outputs
			.opaque_type::<Product>(|_| 8, |_, _| Ok(()))
			.unwrap();
		outputs
			.opaque_method::<Product, _, _>("read", |p: &Product| p.0, None)
			.unwrap();
		let mut inputs = rune::Module::with_crate("producer_test").unwrap();
		inputs.opaque_type::<Source>(|_| 8, |_, _| Ok(())).unwrap();
		inputs.opaque_factory("source", || Source(5)).unwrap();
		inputs
			.opaque_columns_producer(
				"matrix",
				|_: &Source, _: rune::Value, _: &str| -> Result<Product, String> {
					panic!("legacy handler entered")
				},
				move |source: &Source, selection, credit| {
					invoked.fetch_add(1, SeqCst);
					assert!(rune::runtime::budget::remaining().is_some());
					rune::runtime::budget::consume(1).unwrap();
					assert!(credit > 0 && credit < 512 * 1024 * 1024);
					let (names, dtype) = match selection.0 {
						Ok(s) => s,
						Err(reason) => return Ok(Err(format!("{reason:?}"))),
					};
					if names == ["panic"] {
						panic!("producer witness");
					}
					if names == ["limit"] {
						return Err(rune::host::OpaqueProducerLimit);
					}
					assert_eq!(names, ["y", "x"]);
					assert_eq!(dtype, rune::host::FloatDtype::F64);
					Ok(Ok(Product(
						source.0 + names.len() as i64,
						destroyed.clone(),
					)))
				},
			)
			.unwrap();
		context.install(inputs).unwrap();
		let mut pending = DomainSession::new(context, DEFAULT_CEILING).unwrap();
		shown(&mut pending, "let source=producer_test::source();");
		assert!(matches!(
			pending.eval(r#"source.matrix(["y","x"],"f64")?"#),
			Err(Failure::Refused(_))
		));
		assert_eq!(calls.load(SeqCst), 0);
		let mut context = pending.context;
		context.install(outputs).unwrap();
		let mut sources = rune::Sources::new();
		sources
			.insert(
				rune::Source::memory(
					r#"pub fn main(){producer_test::source().matrix(["y","x"],"f64")?}"#,
				)
				.unwrap(),
			)
			.unwrap();
		assert!(
			rune::execution::frontend::compile(
				&mut sources,
				&context,
				&mut rune::Diagnostics::new(),
				1
			)
			.is_err()
		);
		let mut session = DomainSession::new(context, DEFAULT_CEILING).unwrap();
		shown(&mut session, "let a=producer_test::source();");
		shown(&mut session, r#"let m=a.matrix(["y","x"],"f64")?;"#);
		assert!(session.binding("m").is_some());
		assert_eq!(shown(&mut session, "m.read()"), "7");
		assert_eq!(calls.load(SeqCst), 1);
		shown(
			&mut session,
			r#"let n=["y","x"]; let ordered=a.matrix(n,{n=["wrong"]; "f64"})?;"#,
		);
		assert_eq!(shown(&mut session, "ordered.read()"), "7");
		assert_eq!(shown(&mut session, "n"), r#"["wrong"]"#);
		for input in [
			r#"a.matrix(["x"],"f64")"#,
			r#"let wrap=a.matrix(["x"],"f64");"#,
		] {
			assert!(
				matches!(session.eval(input), Err(Failure::Refused(_))),
				"{input}"
			);
		}
		assert!(matches!(
			session.eval_interruptible(r#"a.matrix(["y","x"],"f64")?"#, || true),
			Err(Failure::Interrupted)
		));
		assert_eq!(calls.load(SeqCst), 2);
		for (input, reason) in [
			(r#"a.matrix(["x","x",3],"bad")?"#, "NotNames"),
			(r#"a.matrix(["x","x"],"bad")?"#, "Duplicate"),
			(r#"a.matrix(["x"],"bad")?"#, "Dtype"),
		] {
			assert!(
				matches!(session.eval(input),Err(Failure::Returned(ref m)) if m.contains(reason)),
				"{input}"
			);
		}
		let before = calls.load(SeqCst);
		assert!(matches!(
			session.eval(r#"a.matrix(["x","x"],4)?"#),
			Err(Failure::Runtime { .. })
		));
		assert!(matches!(
			session.eval(r#"{let ns=["x"];std::mem::drop(ns);a.matrix(ns,"f64")?}"#),
			Err(Failure::Runtime { .. })
		));
		assert_eq!(calls.load(SeqCst), before);
		assert!(
			matches!(session.eval(r#"a.matrix(["panic"],"f64")?"#),Err(Failure::Runtime{message,..}) if message.contains("producer witness"))
		);
		assert!(matches!(
			session.eval(r#"a.matrix(["limit"],"f64")?"#),
			Err(Failure::Runtime { .. })
		));
		assert_eq!(shown(&mut session, "m.read()"), "7");
		assert_eq!(drops.load(SeqCst), 0);
		session.reset_fallible().unwrap();
		assert_eq!(drops.load(SeqCst), 2);
	}

	#[test]
	fn propagated_native_error_uses_bounded_checked_display() {
		use rune::alloc::fmt::TryWrite;
		use std::result::Result;

		#[derive(rune::Any)]
		#[rune(item = ::error_test)]
		struct ReportError(bool);

		#[rune::function(instance, path = fail, opaque_result_method)]
		fn report_failure(value: &ReportError) -> Result<i64, ReportError> {
			Err(ReportError(value.0))
		}

		let mut module = rune::Module::with_crate("error_test").unwrap();
		module
			.opaque_type::<ReportError>(
				|_| 1,
				|v, f| {
					if v.0 {
						return Err(rune::runtime::VmError::panic("display failed"));
					}
					f.try_write_str(
						&"\x1b".repeat(crate::format::Limits::preview().total_bytes / 2),
					)?;
					Ok(())
				},
			)
			.unwrap();
		module.function_meta(report_failure).unwrap();
		module
			.opaque_factory("long", || ReportError(false))
			.unwrap();
		module
			.opaque_factory("broken", || ReportError(true))
			.unwrap();
		let mut context = context();
		context.install(module).unwrap();
		let mut session = DomainSession::new(context, DEFAULT_CEILING).unwrap();
		for (input, prefix) in [
			("error_test::long().fail()?", "\\u{1b}"),
			(
				"error_test::broken().fail()?",
				"<::error_test::ReportError> (preview unavailable:",
			),
		] {
			let Err(Failure::Returned(text)) = session.eval(input) else {
				panic!("{input}")
			};
			assert!(text.starts_with(prefix), "{text}");
			assert!(text.len() <= crate::format::Limits::preview().total_bytes);
			assert!(!text.contains('\x1b'));
			if input.contains("long") {
				assert!(text.contains("[presentation byte limit; remainder omitted]"));
			}
		}
		assert_eq!(shown(&mut session, "Err(\"inner\")"), "Err(\"inner\")");
		let err = session.eval("return Err(\"explicit\");").unwrap_err();
		assert_eq!(err.to_string(), "error: explicit");
		session.close().unwrap();
	}

	#[test]
	fn host_refusals_precede_factory_effects() {
		use std::sync::atomic::Ordering::SeqCst;
		let (c, made, drops, _) = other_context();
		let mut s = DomainSession::new(c, DEFAULT_CEILING).unwrap();
		for input in [
			"let x=rnx_test::other();[x]",
			"let x=rnx_test::other();||x",
			"fn f(x){7}f(rnx_test::other())",
			"fn f(callback){callback()}f(rnx_test::other)",
			"let x={if true{rnx_test::other()}else{7}};x.shape()",
			"let x=0;loop{x=rnx_test::other();break;}x.shape()",
			"let x='label:{if true{break 'label 7;}rnx_test::other()};x.shape()",
			"format!(\"{:?}\",rnx_test::other())",
			"const X=rnx_test::other();X",
			"const fn f(){rnx_test::other()}const X=f();X",
		] {
			let result = s.eval(input);
			assert!(
				matches!(
					result,
					Err(Failure::Refused(_)) | Err(Failure::Compile { .. })
				),
				"{input}: {result:?}"
			);
			assert_eq!(made.load(SeqCst), 0, "{input}");
		}
		assert_eq!(made.load(SeqCst), 0);
		assert_eq!(drops.load(SeqCst), 0);
		s.close().unwrap();
	}
	#[test]
	fn host_proof_scales_to_twenty_thousand_chained_locals() {
		for initial in ["7", "rnx_test::other()"] {
			let (context, made, drops, _) = other_context();
			let mut session = DomainSession::new(context, DEFAULT_CEILING).unwrap();
			let mut source = format!("{{let a0={initial};");
			for n in 1..20_000 {
				source.push_str(&format!("let a{n}=a{};", n - 1));
			}
			source.push_str(if initial == "7" {
				"a19999}"
			} else {
				"a19999.shape()}"
			});
			let source = format!("pub fn main(s){{let r={source};(#{{}},r)}}");
			let mut sources = Sources::new();
			sources.insert(Source::memory(&source).unwrap()).unwrap();
			let start = std::time::Instant::now();
			let key = session
				.domain
				.compile_session(
					&session.context,
					&mut sources,
					&mut rune::Diagnostics::new(),
					1,
					&[],
					&[],
				)
				.unwrap();
			eprintln!(
				"chained-locals initial={initial} elapsed_ns={}",
				start.elapsed().as_nanos()
			);
			session.domain.release_program(key).unwrap();
			session.close().unwrap();
			use std::sync::atomic::Ordering::SeqCst;
			assert_eq!(made.load(SeqCst), drops.load(SeqCst));
		}
	}
	#[test]
	fn assigning_a_host_to_a_capture_does_not_escape_or_persist_between_calls() {
		use std::sync::atomic::Ordering::SeqCst;
		let (context, made, drops, _) = other_context();
		let mut session = DomainSession::new(context, DEFAULT_CEILING).unwrap();
		assert_eq!(
			shown(
				&mut session,
				"let x=0;let f=||{x=rnx_test::other();0};f();f();x"
			),
			"0"
		);
		assert_eq!(made.load(SeqCst), 2);
		assert_eq!(drops.load(SeqCst), 2);
		assert_eq!(shown(&mut session, "f();x"), "0");
		assert_eq!(made.load(SeqCst), 3);
		assert_eq!(drops.load(SeqCst), 3);
		session.close().unwrap();
	}
	#[test]
	fn host_display_once_second_type_and_presenter_failure_policy() {
		use std::sync::atomic::Ordering::SeqCst;
		let (c, made, drops, displays) = other_context();
		let mut s = DomainSession::new(c, DEFAULT_CEILING).unwrap();
		assert_eq!(
			shown(&mut s, "let other=rnx_test::other();other.shape()"),
			"1"
		);
		assert_eq!(shown(&mut s, "format!(\"{}\",other)"), "\"other\"");
		assert_eq!(displays.load(SeqCst), 1);
		assert_eq!(shown(&mut s, "other"), "other");
		assert_eq!(displays.load(SeqCst), 2);
		// Shared plain closures continue to work beside a live host binding.
		assert_eq!(shown(&mut s, "let n=7;let f=||n;f()+other.shape()"), "8");
		let mut presenters = crate::present::Presenters::default();
		presenters
			.register::<Other>(|_, _| Err("no\u{1b}preview".into()))
			.unwrap();
		s = s.with_presenters(presenters);
		let text = shown(&mut s, "other");
		assert!(
			text.contains("preview unavailable") && !text.contains('\u{1b}'),
			"{text}"
		);
		assert_eq!(displays.load(SeqCst), 2);
		assert_eq!(made.load(SeqCst), 1);
		s.reset_fallible().unwrap();
		assert_eq!(drops.load(SeqCst), 1);
		s.close().unwrap();
	}
	#[test]
	fn readability_of_an_adapter_value_keeps_the_opaque_argument_refusal() {
		let input = "{let v=rnx_test::dense();let a=v;let b=is_readable(v);let c=is_readable(a);drop(v);(b,c,is_readable(v),is_readable(a),is_readable(a))}";
		let mut execution = session();
		let result = execution.eval(input);
		assert!(
			matches!(&result, Err(Failure::Refused(message))
				if message.contains("a host value passed to a script or unsupported host function")
					&& message.contains("input 1, line 1, column 40")),
			"{result:?}"
		);
		execution.close().unwrap();
	}

	#[test]
	fn legacy_host_debug_is_an_address_label_and_execution_refuses_by_name() {
		let mut old = Session::new(context()).unwrap();
		let result = old.eval("format!(\"{:?}\",rnx_test::dense())").unwrap();
		let text = result.borrow_string_ref().unwrap();
		assert!(
			text.starts_with("<::interchange::Dense object at 0x") && text.ends_with('>'),
			"{}",
			&*text
		);
		let mut s = session();
		let result = s.eval("format!(\"{:?}\",rnx_test::dense())");
		assert!(
			matches!(result,Err(Failure::Refused(message)) if message.contains("debug formatting"))
		);
		s.close().unwrap();
		old.close().unwrap();
	}
	#[test]
	fn host_failed_input_and_moved_reads_release_once() {
		use std::sync::atomic::Ordering::SeqCst;
		let (c, made, drops, _) = other_context();
		let mut s = DomainSession::new(c, DEFAULT_CEILING).unwrap();
		let result = s.eval("let x=rnx_test::other();1/0");
		assert!(matches!(result, Err(Failure::Runtime { .. })), "{result:?}");
		assert_eq!((made.load(SeqCst), drops.load(SeqCst)), (1, 1));
		assert_eq!(shown(&mut s, "let x=rnx_test::other();0"), "0");
		assert_eq!(shown(&mut s, "drop(x);0"), "0");
		let result = s.eval("x.shape()");
		assert!(
			matches!(&result,Err(Failure::Runtime{message,..}) if message.contains("moved")),
			"{result:?}"
		);
		assert_eq!((made.load(SeqCst), drops.load(SeqCst)), (2, 2));
		s.close().unwrap();
		assert_eq!(drops.load(SeqCst), 2);
	}
	#[test]
	fn host_wrong_native_presenter_never_runs_the_callback() {
		#[derive(rune::Any)]
		#[rune(item=::other_host,name=Other)]
		struct Wrong;
		let (c, _, _, _) = other_context();
		let mut presenters = crate::present::Presenters::default();
		presenters
			.register::<Wrong>(|_, _| panic!("wrong native presenter called"))
			.unwrap();
		let mut s = DomainSession::new(c, DEFAULT_CEILING)
			.unwrap()
			.with_presenters(presenters);
		let shown = shown(&mut s, "rnx_test::other()");
		assert!(shown.contains("preview unavailable"), "{shown}");
		s.close().unwrap();
	}

	#[test]
	fn host_presenter_failure_uses_the_same_label_and_bound_as_legacy() {
		let limits = crate::format::Limits::default();
		let mut old = Session::new(context()).unwrap();
		let native = old.eval("rnx_test::dense()").unwrap();
		let mut presenters = crate::present::Presenters::default();
		let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
		let observed = calls.clone();
		presenters
			.register::<crate::interchange::Dense>(move |_, _| {
				observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
				Err("no preview".into())
			})
			.unwrap();
		let label = crate::format::render(&native, None, &limits);
		let expected = crate::present::finish(
			presenters.present(&native, limits.total_bytes).unwrap(),
			&label,
			limits.total_bytes,
		);
		let mut fresh = session().with_presenters(presenters);
		assert_eq!(shown(&mut fresh, "rnx_test::dense()"), expected);
		assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
		fresh.close().unwrap();
		old.close().unwrap();
	}

	#[test]
	fn shipped_context_cannot_resolve_test_factories() {
		let mut c = Context::with_default_modules().unwrap();
		crate::install_core(&mut c).unwrap();
		for name in ["dense", "other"] {
			let mut sources = Sources::new();
			sources
				.insert(Source::memory(format!("pub fn main(){{rnx_test::{name}()}}")).unwrap())
				.unwrap();
			assert!(
				rune::prepare(&mut sources)
					.with_context(&c)
					.build()
					.is_err()
			);
		}
	}

	#[test]
	fn fallible_native_producer_admits_only_the_unwrapped_value() {
		use std::sync::{
			Arc,
			atomic::{AtomicUsize, Ordering::SeqCst},
		};
		let made = Arc::new(AtomicUsize::new(0));
		let drops = Arc::new(AtomicUsize::new(0));
		let displays = Arc::new(AtomicUsize::new(0));
		let mut context = context();
		let mut module = rune::Module::with_crate("other_host").unwrap();
		module.opaque_type::<Other>(|_| 1, |_, _| Ok(())).unwrap();
		module
			.opaque_method::<Other, _, _>("read", |_: &Other| 7i64, None)
			.unwrap();
		let (calls, dropped) = (made.clone(), drops.clone());
		module
			.opaque_result_function(
				"load",
				|_, _, _, _| unreachable!(),
				move |path, _| {
					calls.fetch_add(1, SeqCst);
					if path == "bad" {
						return Ok(Err("script error".into()));
					}
					Ok(Ok(Other {
						made: calls.clone(),
						drops: dropped.clone(),
						displays: displays.clone(),
					}))
				},
			)
			.unwrap();
		context.install(module).unwrap();
		let mut session = DomainSession::new(context, DEFAULT_CEILING).unwrap();
		for input in [
			"let wrapped=other_host::load(\"ok\", []);",
			"[other_host::load(\"ok\", [])]",
			"other_host::load(\"ok\")?",
			"let read=other_host::load;",
		] {
			assert!(
				matches!(session.eval(input), Err(Failure::Refused(_))),
				"{input}"
			);
		}
		assert_eq!(made.load(SeqCst), 0);
		assert_eq!(
			shown(&mut session, "let loaded=other_host::load(\"ok\", [])?;0"),
			"0"
		);
		assert_eq!(shown(&mut session, "loaded.read()"), "7");
		assert_eq!(
			shown(
				&mut session,
				"fn bad(){let _=other_host::load(\"bad\", [])?;Ok(())} bad()"
			),
			"Err(\"script error\")"
		);
		assert_eq!(made.load(SeqCst), 2);
		assert_eq!(drops.load(SeqCst), 0);
		session.reset_fallible().unwrap();
		assert_eq!(drops.load(SeqCst), 1);
		assert!(session.binding_names().is_empty());
	}
	#[test]
	fn opaque_binding_methods_aliases_and_cross_input_reassignment() {
		let mut session = session();
		assert_eq!(shown(&mut session, "let a=rnx_test::dense();0"), "0");
		assert_eq!(shown(&mut session, "a.shape()"), "(2, 2)");
		assert_eq!(shown(&mut session, "a.names()"), "[\"x\", \"y\"]");
		assert_eq!(shown(&mut session, "a.dtype()"), "\"f64\"");
		assert_eq!(shown(&mut session, "let b=a;0"), "0");
		assert_eq!(shown(&mut session, "a=7;a"), "7");
		assert_eq!(shown(&mut session, "b.shape()"), "(2, 2)");
		assert_eq!(shown(&mut session, "a=rnx_test::dense();0"), "0");
		assert_eq!(shown(&mut session, "a.shape()"), "(2, 2)");
		session.close().unwrap();
	}
	#[test]
	fn host_shadowing_changes_the_verified_native_identity_between_inputs() {
		use std::sync::atomic::Ordering::SeqCst;
		let (context, made, drops, _) = other_context();
		let mut session = DomainSession::new(context, DEFAULT_CEILING).unwrap();
		assert_eq!(shown(&mut session, "let a=rnx_test::dense();0"), "0");
		assert_eq!(shown(&mut session, "a.shape()"), "(2, 2)");
		assert_eq!(shown(&mut session, "let a=7;a"), "7");
		assert_eq!(shown(&mut session, "let a=rnx_test::other();0"), "0");
		assert_eq!(shown(&mut session, "a.shape()"), "1");
		assert_eq!(made.load(SeqCst), 1);
		assert_eq!(shown(&mut session, "let a=8;a"), "8");
		assert_eq!(drops.load(SeqCst), 1);
		session.close().unwrap();
		assert_eq!(drops.load(SeqCst), 1);
	}
	#[test]
	fn opaque_prompt_presenter_and_explicit_display() {
		let mut legacy = Session::new(context()).unwrap();
		let mut fresh = session();
		let limits = crate::format::Limits::default();
		// The prompt descriptor and legacy formatter use the same callback.
		let expected = crate::interchange::summary(
			&crate::interchange::Dense::new(
				crate::interchange::Data::F64(std::sync::Arc::new(vec![1.0, 2.0, 3.0, 4.0])),
				2,
				2,
				vec!["x".into(), "y".into()],
			)
			.unwrap(),
		);
		assert_eq!(shown(&mut fresh, "rnx_test::dense()"), expected);
		let a = legacy.eval("format!(\"{}\",rnx_test::dense())").unwrap();
		assert_eq!(
			crate::format::render(&a, None, &limits),
			shown(&mut fresh, "format!(\"{}\",rnx_test::dense())")
		);
		let mut presenters = crate::present::Presenters::default();
		crate::interchange::present(&mut presenters).unwrap();
		let legacy_value = legacy.eval("rnx_test::dense()").unwrap();
		let legacy_presented = presenters
			.present(&legacy_value, limits.total_bytes)
			.unwrap()
			.unwrap();
		assert_eq!(legacy_presented, expected);
		fresh = fresh.with_presenters(presenters);
		assert_eq!(shown(&mut fresh, "rnx_test::dense()"), expected);
		fresh.close().unwrap();
		legacy.close().unwrap();
	}
	#[test]
	fn opaque_forbidden_consumers_are_admission_refusals() {
		for input in [
			"let x=rnx_test::dense();clone(x)",
			"let x=rnx_test::dense();x.clone()",
			"let x=rnx_test::dense();x==x",
			"let x=rnx_test::dense();[x]",
			"let x=rnx_test::dense();(x,)",
			"let x=rnx_test::dense();#{x:x}",
			"let x=rnx_test::dense();||x",
			"fn f(){rnx_test::dense()}f()",
			"fn f(x){0}f(rnx_test::dense())",
			"let f=rnx_test::dense;f()",
			"[rnx_test::dense][0]()",
			"#{f:rnx_test::dense}.f()",
			"let x=if true{rnx_test::dense()}else{7};x.shape()",
			"let x=match true{true=>rnx_test::dense(),_=>7};[x]",
			"let x=0;while false{x=rnx_test::dense();}[x]",
			"let x=rnx_test::dense();x?",
			"let x=rnx_test::dense();x..10",
		] {
			let mut s = session();
			let result = s.eval(input);
			assert!(
				matches!(result, Err(Failure::Refused(_))),
				"{input}: {result:?}"
			);
			assert_eq!(shown(&mut s, "7"), "7");
			s.close().unwrap();
		}
	}
}

#[cfg(test)]
mod host_value_cost_tests {
	use super::*;

	#[test]
	#[ignore = "explicit 0267 allocation cost with an adapter value bound"]
	fn host_bound_allocation_costs() {
		let loops = "{let n=0;for i in 0..30000{let a=[i,i+1];let b=[a,[i]];let text=format!(\"item {}\",i);n+=b[0][0]+text.len() as i64;}n}".to_owned();
		let literal = format!(
			"{{let n=0;for i in 0..100{{let v=[{}];n+=v.len() as i64;}}n}}",
			std::iter::repeat_n("0", 14_000)
				.collect::<Vec<_>>()
				.join(",")
		);
		assert!(literal.len() <= INPUT_CAP);
		let mut rows = Vec::new();
		let mut sources = BTreeMap::new();
		let mut observations = BTreeMap::new();
		for (round, host_bound) in [false, true, true, false].into_iter().enumerate() {
			let mut context = Context::with_default_modules().unwrap();
			crate::install_core(&mut context).unwrap();
			crate::interchange::install_test_factory(&mut context).unwrap();
			let mut session = DomainSession::new(context, usize::MAX).unwrap();
			drop(
				session
					.eval(if host_bound {
						"let held=rnx_test::dense();0"
					} else {
						"0"
					})
					.unwrap(),
			);
			for (name, input) in [
				("small-vectors-strings", &loops),
				("large-vector-literal", &literal),
			] {
				let start = std::time::Instant::now();
				let output = session.eval(input).unwrap();
				let elapsed_ns = start.elapsed().as_nanos();
				let Some(Scalar::I64(value)) = session.domain.scalar(&output).unwrap() else {
					panic!("integer result expected");
				};
				if let Some(prior) = observations.insert(name, value) {
					assert_eq!(prior, value);
				}
				if let Some(prior) = sources.insert(name, session.last_generated.clone()) {
					assert_eq!(prior, session.last_generated);
				}
				drop(output);
				rows.push(serde_json::json!({"round":round,"host_bound":host_bound,"case":name,"elapsed_ns":elapsed_ns,"result":value,"input_bytes":input.len()}));
			}
			session.close().unwrap();
		}
		eprintln!(
			"ALLOCATION-COSTS-JSON {}",
			serde_json::json!({"order":[false,true,true,false],"same_generated_source":true,"rows":rows})
		);
	}

	// This explicit measurement is too large for the ordinary native suite.
	// The baseline harness changes only compile_session to compile_insert:
	// that revision predates the checked wrapper API. Source text is identical.
	#[test]
	#[ignore = "explicit 0267 baseline/candidate cost measurement"]
	fn plain_compile_and_large_binding_costs() {
		let mut context = Context::with_default_modules().unwrap();
		crate::install_core(&mut context).unwrap();
		let mut session = DomainSession::new(context, usize::MAX).unwrap();
		let mut source = String::from("pub fn main(s){let r={let a0=7;");
		for n in 1..20_000 {
			source.push_str(&format!("let a{n}=a{};", n - 1));
		}
		source.push_str("a19999};(#{},r)}");
		let mut compile_ns = Vec::new();
		for revision in 1..=3 {
			let mut sources = Sources::new();
			sources.insert(Source::memory(&source).unwrap()).unwrap();
			let start = std::time::Instant::now();
			// BASELINE-ADAPTER-BEGIN
			let key = session
				.domain
				.compile_session(
					&session.context,
					&mut sources,
					&mut rune::Diagnostics::new(),
					revision,
					&[],
					&[],
				)
				.unwrap();
			// BASELINE-ADAPTER-END
			compile_ns.push(start.elapsed().as_nanos());
			session.domain.release_program(key).unwrap();
			session.domain.collect_programs().unwrap();
		}
		session.close().unwrap();
		let mut input_costs = Vec::new();
		for elements in [0, 5_000_000] {
			let mut context = Context::with_default_modules().unwrap();
			crate::install_core(&mut context).unwrap();
			let mut session = DomainSession::new(context, usize::MAX).unwrap();
			let setup = format!(
				"let v=Vec::with_capacity({elements});for i in 0..{elements}{{v.push(i);}}0"
			);
			let setup_start = std::time::Instant::now();
			drop(session.eval(&setup).unwrap());
			let setup_ns = setup_start.elapsed().as_nanos();
			let mut elapsed = Vec::new();
			for _ in 0..100 {
				let start = std::time::Instant::now();
				let value = session.eval("v.len()").unwrap();
				assert_eq!(
					session.domain.scalar(&value).unwrap(),
					Some(Scalar::U64(elements as u64))
				);
				drop(value);
				elapsed.push(start.elapsed().as_nanos());
			}
			input_costs.push(
				serde_json::json!({"elements":elements,"setup_ns":setup_ns,"input_ns":elapsed}),
			);
			session.close().unwrap();
		}
		eprintln!(
			"COSTS-JSON {}",
			serde_json::json!({"compile_20000_ns":compile_ns,"further_inputs":input_costs})
		);
	}
}
