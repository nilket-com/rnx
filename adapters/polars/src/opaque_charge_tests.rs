#[path = "../../../tests/harness/owned_scratch.rs"]
mod owned_scratch;
use super::*;
use owned_scratch::Scratch;
use rune::execution::{
	domain::{CrossOutcome, DomainRoot, ProgramDomain},
	error::ErrorKind,
	heap::Limits,
};
use std::{num::NonZeroUsize, sync::Arc};

#[rune::function(free, path = DataFrame::empty, opaque_factory)]
fn zero_charge_factory() -> DataFrame {
	DataFrame(p::DataFrame::empty())
}

fn context(zero_charge: bool) -> rune::Context {
	let mut context = rune::Context::with_default_modules().unwrap();
	let mut module = rune::Module::with_crate("polars").unwrap();
	if zero_charge {
		module.opaque_type::<DataFrame>(|_| 0, display_fmt).unwrap();
		module.function_meta(zero_charge_factory).unwrap();
		module
			.opaque_result_function("read_csv", read_csv_either, read_csv_checked)
			.unwrap();
	} else {
		build(&mut module).unwrap();
	}
	module
		.host_function_tree_input(
			"remaining",
			|_: rune::Value| -1i64,
			|input: rune::host::OwnedTreeInput| {
				input
					.remaining_bytes()
					.and_then(|bytes| i64::try_from(bytes).ok())
					.unwrap_or(-1)
			},
		)
		.unwrap();
	context.install(module).unwrap();
	context
}

fn domain(context: &rune::Context, bytes: usize) -> ProgramDomain {
	ProgramDomain::new(
		Limits {
			bytes,
			..Limits::default()
		},
		Default::default(),
		context.execution_runtime().unwrap(),
	)
	.unwrap()
}

fn frame(domain: &mut ProgramDomain, context: &rune::Context) -> Result<DomainRoot, ErrorKind> {
	frame_from_program(
		domain,
		context,
		"pub fn main(s) { let frame = polars::DataFrame::empty(); (#{}, frame) }",
	)
}

fn frame_from_program(
	domain: &mut ProgramDomain,
	context: &rune::Context,
	program: &str,
) -> Result<DomainRoot, ErrorKind> {
	let mut sources = rune::Sources::new();
	sources
		.insert(rune::Source::memory(program).unwrap())
		.unwrap();
	let key = domain
		.compile_session(
			context,
			&mut sources,
			&mut rune::Diagnostics::new(),
			1,
			&[],
			&[],
		)
		.unwrap();
	let main = domain.entry(&key, rune::Hash::type_hash(["main"])).unwrap();
	let state = domain.record().unwrap();
	let outcome = {
		let mut invocation = domain.start(&key, main, &[&state], 10_000).unwrap();
		match invocation.resume(NonZeroUsize::new(10_000).unwrap()) {
			CrossOutcome::Complete(root) => Ok(root),
			CrossOutcome::Failed(failure) => Err(failure.failure.error.kind),
			CrossOutcome::Limited => panic!("empty frame creation exhausted the slice"),
		}
	};
	domain.release(state).unwrap();
	outcome
}

#[test]
fn loaded_frame_charges_the_data_and_releases_the_allowance() {
	let path = Scratch::temp_file("rnx-csv-charge", "input.csv");
	const ROWS: usize = 1_800;
	let data = format!("a\n{}", "42\n".repeat(ROWS));
	std::fs::write(&path, data).unwrap();
	let quoted = serde_json::to_string(path.to_str().unwrap()).unwrap();
	let program = format!(
		"pub fn main(s) {{ let frame = polars::read_csv({quoted}, [(\"a\", \"i64\")])?; (#{{}}, frame) }}"
	);
	let measured = |zero_charge| {
		let context = context(zero_charge);
		let mut domain = domain(&context, 16 * 1024 * 1024);
		let remaining = |domain: &mut ProgramDomain| {
			let envelope = frame_from_program(
				domain,
				&context,
				"pub fn main(s) { let bytes = polars::remaining([]); (#{}, bytes) }",
			)
			.unwrap();
			let answer = domain.get(&envelope, 1).unwrap();
			let Some(rune::execution::value::Scalar::I64(bytes)) = domain.scalar(&answer).unwrap()
			else {
				panic!("unexpected allowance probe value");
			};
			domain.release(answer).unwrap();
			domain.release(envelope).unwrap();
			bytes
		};
		let before = remaining(&mut domain);
		assert!(before > 0);
		let root = frame_from_program(&mut domain, &context, &program).unwrap();
		let during = remaining(&mut domain);
		domain.release(root).unwrap();
		domain.collect_programs().unwrap();
		assert_eq!(domain.live_counts(), (0, 0, 0));
		assert_eq!(remaining(&mut domain), before);
		domain.close().unwrap();
		before - during
	};
	let charge = std::mem::size_of::<DataFrame>() + ROWS * std::mem::size_of::<i64>();
	assert_eq!(
		measured(false) - measured(true),
		i64::try_from(charge).unwrap()
	);
}

// Track the real column allocation without keeping the frame alive. The
// observer is a checked read. Every write still uses the generated wrapper.
#[test]
fn checked_frame_releases_the_column_on_every_exit() {
	use rune::execution::domain::file::{FileOutcome, FileProgram, Installer};
	use std::sync::Mutex;

	let path = Scratch::temp_file("rnx-frame-release", "values.csv");
	std::fs::write(&path, format!("x\n{}", "1\n2\n".repeat(24_576))).unwrap();
	let path = serde_json::to_string(path.to_str().unwrap()).unwrap();
	let seen = Arc::new(Mutex::new(Vec::new()));
	let observer = seen.clone();
	let mut context = rune::Context::with_default_modules().unwrap();
	let mut module = rune::Module::with_crate("polars").unwrap();
	build(&mut module).unwrap();
	module
		.opaque_method::<DataFrame, _, _>(
			"observe_backing",
			move |frame: &DataFrame| {
				let column = frame.0.columns()[0].as_materialized_series();
				observer.lock().unwrap().push(Arc::downgrade(&column.0));
			},
			None,
		)
		.unwrap();
	let mut installer = Installer::new(&mut context);
	installer
		.install(rnx::interchange::module().unwrap())
		.unwrap();
	installer.install(module).unwrap();
	let files = installer.finish().unwrap();

	// Two 49,152-row i64 frames fit in 1 MiB. After the append the
	// receiver alone has 98,304 rows and the second frame is still live.
	const SMALL: usize = 1 << 20;
	const LARGE: usize = 128 << 20;
	const APPEND: &str = r#"
		a.vstack_mut(b)?;
		alias.observe_backing();
		if alias.shape()?.0 != 98304 || b.shape()?.0 != 49152 { panic!("growth"); }
	"#;
	for (label, body, bytes, expected) in [
		(
			"baseline",
			r#"if alias.shape()?.0 != 49152 {panic!("baseline");}"#,
			SMALL,
			None,
		),
		("append", APPEND, LARGE, None),
		("limit", APPEND, SMALL, Some(ErrorKind::StoreCapacity)),
		(
			"conflict",
			"a.vstack_mut(alias)?;",
			LARGE,
			Some(ErrorKind::Host),
		),
		(
			"panic",
			r#"panic!("after observation");"#,
			LARGE,
			Some(ErrorKind::Panic),
		),
		("cancel", "loop { b.width(); }", LARGE, None),
	] {
		let script = format!(
			r#"pub fn main(args) {{
			let a=polars::read_csv({path},[("x","i64")])?;
			let b=a.clone();
			let alias=a;
			b.observe_backing();
			{body}
			Ok(())
		}}"#
		);
		for native in [false, true] {
			let mut sources = rune::Sources::new();
			sources
				.insert(rune::Source::memory(&script).unwrap())
				.unwrap();
			let FileProgram::Checked(main) = files
				.compile(
					&mut sources,
					&context,
					&mut rune::Diagnostics::new(),
					1,
					&mut rune::compile::NoopSourceLoader::default(),
				)
				.unwrap()
			else {
				panic!("ordinary program for {label}");
			};
			let mut run = main
				.prepare(
					&[],
					Limits {
						bytes,
						..Default::default()
					},
					native,
				)
				.unwrap();
			let outcome = run.drive(
				1_000_000,
				|_| true,
				|| label == "cancel" && !seen.lock().unwrap().is_empty(),
			);
			run.close().unwrap();
			let mut witnesses = seen.lock().unwrap();
			// No instruction after a rejected append may run. On success
			// both the original and the grown column must have gone away.
			let observations = if label == "append" { 2 } else { 1 };
			assert_eq!(witnesses.len(), observations, "{label} native={native}");
			for witness in witnesses.drain(..) {
				assert!(witness.upgrade().is_none(), "{label} native={native}");
			}
			match outcome.unwrap() {
				FileOutcome::Complete => {
					assert!(label != "cancel" && expected.is_none(), "{label}")
				}
				FileOutcome::Interrupted => assert_eq!(label, "cancel"),
				FileOutcome::Failed { error, .. } => {
					assert_eq!(Some(error.kind), expected, "{label}")
				}
			}
		}
	}
}

#[test]
fn checked_csv_parser_bounded_input_edges() {
	let path = Scratch::temp_file("rnx-csv-edges", "input.csv");
	let path_str = path.to_str().unwrap();
	let int = p::DataType::Int64;
	let string = p::DataType::String;
	let numeric = Arc::new(p::Schema::from_iter([(
		p::PlSmallStr::from_str("n"),
		int.clone(),
	)]));
	let mixed = Arc::new(p::Schema::from_iter([
		(p::PlSmallStr::from_str("s"), string),
		(p::PlSmallStr::from_str("n"), int.clone()),
	]));
	let columns: Vec<_> = (0..16).map(|i| format!("c{i}")).collect();
	let wide = Arc::new(p::Schema::from_iter(
		columns
			.iter()
			.map(|name| (p::PlSmallStr::from_str(name), int.clone())),
	));

	// Warm the shared parser pool before the focused allocation observation.
	std::fs::write(&path, "n\n42\n").unwrap();
	assert_eq!(
		files::csv_session(path_str, numeric.clone(), 64 * 1024 * 1024)
			.unwrap()
			.unwrap()
			.height(),
		1
	);
	let wide_csv = format!(
		"{}\n{}",
		columns.join(","),
		"1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1\n".repeat(2_000)
	);
	let cases = [
		("wide", wide, wide_csv, Some(2_000)),
		(
			"quoted",
			mixed.clone(),
			format!("s,n\n\"{}\nend\",1\n", "x".repeat(60_000)),
			Some(1),
		),
		("ragged", mixed, "s,n\na,1,extra\n".into(), None),
		(
			"late-error",
			numeric,
			format!("n\n{}bad\n", "42\n".repeat(2_046)),
			None,
		),
	];
	for (label, schema, csv, height) in cases {
		std::fs::write(&path, csv).unwrap();
		let live = rnx::allocation::live().unwrap();
		rnx::allocation::reset_peak();
		let parsed = files::csv_session(path_str, schema, 64 * 1024 * 1024).unwrap();
		let extra = rnx::allocation::peak().saturating_sub(live);
		eprintln!("checked CSV {label}: peak tracked allocation above baseline {extra} bytes");
		match height {
			Some(height) => assert_eq!(parsed.unwrap().height(), height),
			None => assert!(parsed.is_err(), "{label} parsed successfully"),
		}
	}
}

#[test]
fn real_factory_charges_its_wrapper_and_reuses_the_allowance_after_release() {
	let reference = context(true);
	// The reference uses the same wrapper, call and envelope, with only the
	// descriptor's logical charge zeroed. The minimum includes Store overhead.
	let (mut lower, mut upper) = (1, 4096);
	while lower < upper {
		let mid = lower + (upper - lower) / 2;
		let mut domain = domain(&reference, mid);
		match frame(&mut domain, &reference) {
			Ok(root) => {
				domain.release(root).unwrap();
				upper = mid;
			}
			Err(ErrorKind::StoreCapacity) => lower = mid + 1,
			Err(error) => panic!("zero-charge control failed: {error:?}"),
		}
		domain.close().unwrap();
	}
	assert!(lower < 4096);
	let empty = DataFrame(p::DataFrame::empty());
	assert_eq!(empty.0.estimated_size(), 0);
	let bytes = lower + std::mem::size_of::<DataFrame>();

	let actual = context(false);
	let mut too_small = domain(&actual, bytes - 1);
	assert!(matches!(
		frame(&mut too_small, &actual),
		Err(ErrorKind::StoreCapacity)
	));
	too_small.collect_programs().unwrap();
	assert_eq!(too_small.live_counts(), (0, 0, 0));
	too_small.close().unwrap();

	let mut exact = domain(&actual, bytes);
	for _ in 0..2 {
		let root = frame(&mut exact, &actual).unwrap();
		assert_eq!(exact.live_counts().1, 1);
		exact.release(root).unwrap();
		exact.collect_programs().unwrap();
		assert_eq!(exact.live_counts(), (0, 0, 0));
	}
	exact.close().unwrap();
}
