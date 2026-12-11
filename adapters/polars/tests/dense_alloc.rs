//! Record 0129: `to_dense` refuses a bad column list or a non-numeric column
//! before the row-major buffer exists, observed through the allocator's
//! peak. One test, so no parallel test moves the peak.
use crate::owned_scratch;
use owned_scratch::Scratch;
use rnx::allocation::{peak, reset_peak};
use rnx::rune::sync::Arc as RuneArc;
use rnx::rune::{self, Context, Module, Source, Sources, Value, Vm};

const ROWS: usize = 1 << 18;
/// A refusal's whole footprint stays far under one f64 column (2 MiB).
const SMALL: usize = 256 << 10;

fn vm() -> Vm {
	let mut polars = Module::with_crate("polars").unwrap();
	rnx_polars::build(&mut polars).unwrap();
	let mut context = Context::with_default_modules().unwrap();
	context
		.install(rnx::interchange::module().unwrap())
		.unwrap();
	context.install(polars).unwrap();
	let runtime = RuneArc::try_new(context.runtime().unwrap()).unwrap();
	let mut sources = Sources::new();
	let script = r#"
		pub fn load(path) { polars::read_csv(path, [("a", "i64"), ("s", "string")]) }
		pub fn to_dense(df, cols, dtype) { df.to_dense(cols, dtype) }
	"#;
	sources.insert(Source::memory(script).unwrap()).unwrap();
	let unit = rune::prepare(&mut sources)
		.with_context(&context)
		.build()
		.unwrap();
	Vm::new(runtime, RuneArc::try_new(unit).unwrap())
}

fn result(v: Value) -> Result<Value, String> {
	rune::from_value::<Result<Value, Value>>(v)
		.unwrap()
		.map_err(|e| rune::from_value::<String>(e).unwrap())
}

/// Measure the call while its borrowed input stays alive. Input destruction is
/// a separate diagnostic: Rune may grow a worklist to dismantle a wide list.
fn observe(vm: &mut Vm, df: &Value, cols: Value, dtype: &str) -> (usize, Result<Value, String>) {
	reset_peak();
	let base = peak();
	let out = result(
		vm.call(["to_dense"], (df.clone(), cols.clone(), dtype))
			.unwrap(),
	);
	let call_peak = peak() - base;
	// Keep last-owner teardown outside the refusal/export measurement. Report
	// it separately without requiring teardown to retain its current cost.
	reset_peak();
	let teardown_base = peak();
	drop(cols);
	let teardown_peak = peak() - teardown_base;
	eprintln!("allocation phases: call={call_peak}, input_teardown={teardown_peak}");
	(call_peak, out)
}

#[test]
fn refusals_come_before_the_buffer() {
	if crate::isolated::delegated(module_path!(), "refusals_come_before_the_buffer") {
		return;
	}
	let dir = Scratch::temp("rnx-0129-alloc");
	let path = dir.join("f.csv");
	let mut csv = String::from("a,s\n");
	for i in 0..ROWS {
		csv.push_str(&format!("{i},x\n"));
	}
	std::fs::write(&path, csv).unwrap();
	let mut vm = vm();
	let df = result(vm.call(["load"], (path.to_str().unwrap(),)).unwrap()).unwrap();
	let list = |v: Vec<String>| rune::to_value(v).unwrap();

	// the control: an accepted export is visible (one f64 column, 2 MiB)
	let (grew, out) = observe(&mut vm, &df, list(vec!["a".into()]), "f64");
	assert!(out.is_ok());
	assert!(grew >= ROWS * 8, "the observation sees the buffer: {grew}");

	// a string column is refused before the 4 MiB buffer for two columns
	let (grew, out) = observe(&mut vm, &df, list(vec!["a".into(), "s".into()]), "f64");
	assert!(out.unwrap_err().contains("\"s\" is str, not numeric"));
	assert!(grew < SMALL, "dtype refusal allocated {grew}");

	// an 8 MiB name is refused before it is copied
	let (grew, out) = observe(
		&mut vm,
		&df,
		list(vec!["a".into(), "n".repeat(8 << 20)]),
		"f64",
	);
	assert!(out.unwrap_err().contains("1 to 256 bytes"));
	assert!(grew < SMALL, "long-name refusal allocated {grew}");

	// a 100,000-entry list is refused from its length, before any entry
	let (grew, out) = observe(&mut vm, &df, list(vec!["a".into(); 100_000]), "f64");
	assert!(out.unwrap_err().contains("100000 columns, at most 4096"));
	assert!(grew < SMALL, "long-list refusal allocated {grew}");
}

#[cfg(all(feature = "generated", feature = "test-support"))]
fn dense_peak_child(extra: &[&str]) -> Result<(), String> {
	let output = std::process::Command::new(env!("CARGO_BIN_EXE_rnx-polars-fixture"))
		.arg("--dense-peak")
		.args(extra)
		.output()
		.map_err(|error| format!("could not run dense peak child: {error}"))?;
	let stdout = String::from_utf8_lossy(&output.stdout);
	let stderr = String::from_utf8_lossy(&output.stderr);
	if !output.status.success()
		|| !stdout
			.lines()
			.any(|line| line == "dense peak checks passed")
	{
		return Err(format!(
			"dense peak child {}\nstdout:\n{stdout}\nstderr:\n{stderr}",
			output.status
		));
	}
	eprint!("{stderr}");
	Ok(())
}

#[cfg(all(feature = "generated", feature = "test-support"))]
#[test]
fn isolated_conversion_peak_and_refusal() {
	dense_peak_child(&[]).unwrap();
	let error = dense_peak_child(&["invalid"]).unwrap_err();
	assert!(
		error.contains("dense peak child exit status:")
			&& error.contains("unexpected argument to --dense-peak"),
		"{error}"
	);
}
