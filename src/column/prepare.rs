use super::*;
use rune::{Context, Diagnostics, Source, SourceId};

impl Kernel {
	/// Compile a named, synchronous function through Rune's ordinary frontend.
	/// Preparation executes no script instructions, even for refused graphs.
	#[allow(clippy::result_large_err)]
	pub fn prepare(
		source: &str,
		entry: &str,
		inputs: &[ColumnType],
		output: ColumnType,
		limits: Limits,
	) -> Result<Self, Error> {
		Self::prepare_with_policy(source, entry, inputs, output, limits, false)
	}

	/// Prepare a column kernel that runs exclusively on the execution core.
	///
	/// Entry validation is the same as in [Self::prepare]. If the execution
	/// frontend fails, the entry has no execution function, or the column
	/// graph is refused, return [Cause::Frontend], [Cause::MissingFunction]
	/// or [Cause::Refused] respectively. Scalar replay uses the core too.
	pub fn prepare_core(
		source: &str,
		entry: &str,
		inputs: &[ColumnType],
		output: ColumnType,
		limits: Limits,
	) -> Result<Self, Error> {
		Self::prepare_with_policy(source, entry, inputs, output, limits, true)
	}

	fn prepare_with_policy(
		source: &str,
		entry: &str,
		inputs: &[ColumnType],
		output: ColumnType,
		limits: Limits,
		core_only: bool,
	) -> Result<Self, Error> {
		let fail = |cause| Error {
			row: None,
			remaining_work: 0,
			cause,
		};
		if inputs.is_empty() || inputs.len() > 3 {
			return Err(fail(Cause::Invalid("one to three inputs required")));
		}
		// Parse the identifier with Rune's grammar. This validates the public
		// surface only; graph admission never recognizes source expressions.
		rune::parse::parse_all::<rune::ast::Ident>(entry, SourceId::EMPTY, false)
			.map_err(|_| fail(Cause::Invalid("entry must be a top-level function name")))?;
		let room = limits
			.bytes
			.checked_sub(size_of::<Self>())
			.ok_or_else(|| fail(Cause::Memory))?;
		let (scalar, prepared, refusal, owned) = rune::alloc::limit::with(room, || {
			let (scalar, prepared, refusal) =
				compile(source, entry, inputs, output, limits, core_only)?;
			// All temporary Context/compiler objects have dropped. This is the
			// capacity actually retained through Rune's allocation API, including
			// shared code/runtime/source owners, not a source-length estimate.
			let owned = room
				.checked_sub(rune::alloc::limit::get())
				.ok_or(Cause::Memory)?;
			Ok::<_, Cause>((scalar, prepared, refusal, owned))
		})
		.call()
		.map_err(fail)?;
		let retained_bytes = size_of::<Self>()
			.checked_add(owned)
			.and_then(|n| {
				n.checked_add(
					prepared
						.as_ref()
						.map_or(0, core::PreparedColumn::retained_bytes),
				)
			})
			.filter(|n| *n <= limits.bytes)
			.ok_or_else(|| fail(Cause::Memory))?;
		let mut types = [ColumnType::I64; 3];
		types[..inputs.len()].copy_from_slice(inputs);
		Ok(Self {
			inputs: types,
			arity: inputs.len(),
			output,
			scalar,
			prepared,
			refusal,
			limits,
			retained_bytes,
			last: Observation::default(),
		})
	}
}

fn compile(
	source: &str,
	entry: &str,
	inputs: &[ColumnType],
	output: ColumnType,
	limits: Limits,
	core_only: bool,
) -> Result<(Scalar, Option<core::PreparedColumn>, Option<ColumnRefusal>), Cause> {
	let context = Context::with_default_modules().map_err(diagnostic)?;
	let mut sources = Sources::new();
	sources
		.insert(Source::new("column.rn", source).map_err(diagnostic)?)
		.map_err(diagnostic)?;
	let mut diagnostics = Diagnostics::new();
	let unit = rune::prepare(&mut sources)
		.with_context(&context)
		.with_diagnostics(&mut diagnostics)
		.build()
		.map_err(|error| Cause::Compile(format!("{error}: {diagnostics:?}")))?;
	let unit = Arc::try_new(unit).map_err(diagnostic)?;
	let runtime = Arc::try_new(context.runtime().map_err(diagnostic)?).map_err(diagnostic)?;
	let hash = Hash::type_hash([entry]);
	unit.validate_entrypoint(hash, inputs.len())
		.map_err(Cause::Stock)?;
	let mut diagnostics = Diagnostics::new();
	let requires_core = core_only || output.is_narrow() || inputs.iter().any(|ty| ty.is_narrow());
	let (refusal, context) =
		match rune::execution::frontend::compile(&mut sources, &context, &mut diagnostics, 0) {
			Ok(program) => {
				if let Some(function) = program.function(hash) {
					let graph =
						core::PreparedColumn::prepare(&program, function, inputs, output, limits);
					match graph {
						Ok(prepared) => {
							let charge = prepared.row_charge();
							return Ok((
								Scalar::Core {
									program,
									function,
									charge,
								},
								Some(prepared),
								None,
							));
						}
						Err(reason) => (reason, Cause::Refused(reason)),
					}
				} else {
					(
						ColumnRefusal::Unsupported,
						Cause::MissingFunction(ColumnRefusal::Unsupported),
					)
				}
			}
			Err(error) if requires_core => {
				return Err(Cause::Frontend(
					ColumnRefusal::Unsupported,
					format!("{error:?}: {diagnostics:?}"),
				));
			}
			Err(_) => (
				ColumnRefusal::Unsupported,
				Cause::Refused(ColumnRefusal::Unsupported),
			),
		};
	if requires_core {
		return Err(context);
	}
	Ok((
		Scalar::Stock {
			runtime,
			unit,
			sources,
			hash,
		},
		None,
		Some(refusal),
	))
}

fn diagnostic(error: impl std::fmt::Display) -> Cause {
	Cause::Compile(error.to_string())
}
