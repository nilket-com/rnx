use super::*;
use crate::{Context, Diagnostics, Hash, Source, Sources};
use core::num::NonZeroUsize;
use std::string::ToString;

fn compile(source: &str) -> Result<Program> {
	let mut sources = Sources::new();
	sources.insert(Source::memory(source).unwrap()).unwrap();
	super::super::frontend::compile(
		&mut sources,
		&Context::with_default_modules().unwrap(),
		&mut Diagnostics::new(),
		1,
	)
}

#[test]
fn numeric_parse_preserves_results_and_drains_on_every_exit() {
	for body in [
		r#"let a = "+12".parse::<i64>().unwrap(); let b = "-2.5".parse::<f64>().unwrap(); (a,b)"#,
		r#"let a = " 1 ".parse::<i64>(); let b = "x".parse::<f64>(); (a,b)"#,
		r#"let a = "x".parse::<i64>(); let b = "x".parse::<f64>(); return (a,b);"#,
		r#"let a = "x".parse::<i64>()?; Ok(a)"#,
		r#"let b = "x".parse::<f64>()?; Ok(b)"#,
		r#""x".parse::<i64>().unwrap()"#,
		r#""x".parse::<f64>().unwrap()"#,
	] {
		let program = compile(&format!("pub fn main() {{ {body} }}")).unwrap();
		let entry = program.function(Hash::type_hash(["main"])).unwrap();
		let mut full = None;
		for native in [false, true] {
			for sliced in [false, true] {
				let mut store = Store::new(Default::default()).unwrap();
				let mut executor = Executor::new().unwrap();
				executor.set_native_enabled(native);
				let result = if sliced {
					let mut call = executor
						.prepare(&program, &mut store, entry, &[])
						.unwrap()
						.start_sliced(500)
						.unwrap();
					loop {
						match call.resume(NonZeroUsize::MIN) {
							SliceOutcome::Limited => (),
							SliceOutcome::Complete(root) => break Ok(root),
							SliceOutcome::Failed(failure) => break Err(failure),
						}
					}
				} else {
					executor.invoke(&program, &mut store, entry, &[], 500)
				};
				let observed = match result {
					Ok(root) => {
						let text = store.root_format(&root, true).unwrap().to_string();
						store.root_release(root).unwrap();
						Ok(text)
					}
					Err(failure) => {
						assert_eq!(failure.error.kind, ErrorKind::Panic);
						assert!(failure.cleanup_error.is_none());
						Err(failure.panic_message.unwrap().to_string())
					}
				};
				if let Some(expected) = &full {
					assert_eq!(&observed, expected, "{body}");
				} else {
					full = Some(observed);
				}
				assert!(executor.is_idle());
				assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			}
		}
	}
}

#[test]
fn numeric_parse_drains_live_error_at_fuel_cut_and_cancel() {
	let program =
		compile(r#"pub fn main() { let result = "x".parse::<i64>(); loop { result.is_err(); } }"#)
			.unwrap();
	let entry = program.function(Hash::type_hash(["main"])).unwrap();
	for native in [false, true] {
		let mut executor = Executor::new().unwrap();
		executor.set_native_enabled(native);
		let mut store = Store::new(Default::default()).unwrap();
		let error = executor
			.invoke(&program, &mut store, entry, &[], 500)
			.unwrap_err();
		assert_eq!(error.error.kind, ErrorKind::FuelExhausted);
		assert!(error.cleanup_error.is_none());
		for cancel in [false, true] {
			let mut call = executor
				.prepare(&program, &mut store, entry, &[])
				.unwrap()
				.start_sliced(500)
				.unwrap();
			assert!(matches!(
				call.resume(NonZeroUsize::new(100).unwrap()),
				SliceOutcome::Limited
			));
			let error = if cancel {
				call.cancel()
			} else {
				let SliceOutcome::Failed(error) = call.resume(NonZeroUsize::new(501).unwrap())
				else {
					panic!("expected fuel exhaustion");
				};
				error
			};
			assert_eq!(
				error.error.kind,
				if cancel {
					ErrorKind::Cancelled
				} else {
					ErrorKind::FuelExhausted
				}
			);
			assert!(error.cleanup_error.is_none());
		}
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[test]
fn numeric_parse_requires_known_string_and_stock_target() {
	for source in [
		r#"pub fn main(x) { x.parse::<i64>() }"#,
		r#"pub fn main() { "a".parse::<char>() }"#,
		r#"pub fn main() { "1".parse::<u64>() }"#,
		r#"pub fn main() { "1".parse() }"#,
		r#"pub fn main() { "1".parse::<i64>(1) }"#,
		r#"pub fn main() { let f = "1".split("\t").collect::<Vec>(); f[0] = 1; f[0].parse::<i64>() }"#,
		r#"pub fn main() { let f = "1".split("\t").collect::<Vec>(); let g = f; g[0] = 1; f[0].parse::<i64>() }"#,
	] {
		let Err(error) = compile(source) else {
			panic!("admitted {source}");
		};
		assert_eq!(
			error.refusal,
			Some(super::super::error::Refusal::Method),
			"{source}"
		);
		let at = error.location.unwrap();
		assert!(
			source[at.start as usize..at.end as usize].contains(".parse"),
			"{source}"
		);
	}
	let program = compile(
		r#"pub fn main() { let f = "12\t-2.5".split("\t").collect::<Vec>(); (f[0].parse::<i64>()?, f[1].parse::<f64>()?) }"#,
	).unwrap();
	let mut executor = Executor::new().unwrap();
	let mut store = Store::new(Default::default()).unwrap();
	let root = executor
		.invoke(
			&program,
			&mut store,
			program.function(Hash::type_hash(["main"])).unwrap(),
			&[],
			500,
		)
		.unwrap();
	assert_eq!(
		store.root_format(&root, true).unwrap().as_str(),
		"(12, -2.5)"
	);
	store.root_release(root).unwrap();
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}
