//! Record 0148: `NliModel::score` refuses oversized, unequal, over-long
//! and over-total inputs before allocating anything proportional to them,
//! observed through the allocator's peak (the inputs exist first). One test,
//! so no parallel test moves the peak. Uses the unit tests' tiny fixture
//! (record 0146's controls, applied to the NLI model).
#![cfg(feature = "test-support")]
use rnx::allocation::{peak, reset_peak};
use rnx::rune::sync::Arc as RuneArc;
use rnx::rune::{self, Context, Module, Source, Sources, Value, Vm};

const SMALL: usize = 256 << 10;

fn vm() -> Vm {
	let mut candle = Module::with_crate("candle").unwrap();
	rnx_candle::build(&mut candle).unwrap();
	let mut context = Context::with_default_modules().unwrap();
	context
		.install(rnx::interchange::module().unwrap())
		.unwrap();
	context.install(candle).unwrap();
	let runtime = RuneArc::try_new(context.runtime().unwrap()).unwrap();
	let mut sources = Sources::new();
	let script = r#"
		pub fn load(d) { candle::NliModel::load(d) }
		pub fn score(ce, q, p) { ce.score(q, p) }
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

fn refused(vm: &mut Vm, ce: &Value, q: Value, p: Value, want: &str) {
	// Measure refusal, excluding destruction of the consumed arguments.
	let keep = (q.clone(), p.clone());
	reset_peak();
	let base = peak();
	let out = result(vm.call(["score"], (ce.clone(), q, p)).unwrap());
	let used = peak() - base;
	drop(keep);
	let e = out.unwrap_err();
	assert!(e.contains(want), "{e} (wanted {want})");
	assert!(used < SMALL, "the refusal ({want}) allocated {used} bytes");
}

fn strings(n: usize, s: &str) -> Value {
	rune::to_value(vec![s.to_string(); n]).unwrap()
}

#[test]
fn refusals_allocate_nothing_proportional() {
	if crate::isolated::delegated(module_path!(), "refusals_allocate_nothing_proportional") {
		return;
	}
	let fixture = rnx_candle::text::nli::fixture_dir();
	let mut vm = vm();
	let ce = result(
		vm.call(["load"], (fixture.as_ref().to_str().unwrap().to_owned(),))
			.unwrap(),
	)
	.unwrap();
	let max = rnx_candle::text::MAX_TEXTS;
	refused(
		&mut vm,
		&ce,
		strings(max + 1, "the"),
		strings(max + 1, "cat"),
		"32769 pairs, want 1 to 32768",
	);
	refused(
		&mut vm,
		&ce,
		strings(max, "the"),
		strings(max - 1, "cat"),
		"32768 premises and 32767 hypotheses",
	);
	let long = "a ".repeat(rnx_candle::text::MAX_TEXT / 2 + 1);
	refused(
		&mut vm,
		&ce,
		strings(3, "the"),
		strings(3, &long),
		"hypothesis 0 is",
	);
	// within every per-text bound, over the combined one
	let half = "a ".repeat(rnx_candle::text::MAX_TEXT / 2 - 1);
	let n = rnx_candle::text::MAX_TOTAL / (2 * half.len()) + 1;
	refused(
		&mut vm,
		&ce,
		strings(n, &half),
		strings(n, &half),
		"bytes of text in all",
	);
}
