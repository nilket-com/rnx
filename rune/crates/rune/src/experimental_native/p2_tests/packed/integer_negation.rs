use super::*;
use crate::experimental_core::arithmetic::Unary;
use crate::experimental_native::{audit, lower};
use cranelift_codegen::ir::Opcode;

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn checked_integer_negation() {
	run_child("packed::integer_negation::child_checked_integer_negation");
}

#[test]
#[ignore = "native integer negation worker"]
fn child_checked_integer_negation() {
	require_child();
	let template = include_str!("../../../../../../../probes/packed-array/negated-sum.rn.in");
	let timed = template
		.replace("LENGTH", "9")
		.replace("PASSES", "3")
		.replace("ELEMENT", "i % 31 - 12")
		.replace("ZERO", "0")
		.replace("OWNER", "values");
	let p = program(&timed);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let rs = analyze(&p.code, main).unwrap();
	let region = rs
		.iter()
		.filter_map(|(_, r)| r.as_ref().ok())
		.find(|r| {
			r.nodes
				.iter()
				.any(|n| matches!(n.op, NodeOp::Neg { retry: Some(_), .. }))
		})
		.unwrap();
	let ir = lower::build(region, &lower::isa().unwrap()).unwrap();
	assert_eq!(audit::element_load_counts(&ir), [1, 0]);
	assert_eq!(
		ir.layout
			.blocks()
			.flat_map(|b| ir.layout.block_insts(b))
			.filter(|&i| ir.dfg.insts[i].opcode() == Opcode::SsubOverflow)
			.count(),
		1
	);
	execution();
	cache::prepare(&p.code).unwrap();
	assert_eq!(
		native(&p.code, main, &[Arg::I(0)], BIG_FUEL),
		plain(&p.code, main, &[Arg::I(0)], BIG_FUEL)
	);
	assert!(counters(&p.code)
		.iter()
		.any(|s| s.header == region.header && s.exits[0] > 0));

	let min = "(-9223372036854775807 - 1)";
	for (first, last, initial, fault) in [
		("0", "0", "0", None),
		("9223372036854775807", "-9223372036854775807", "0", None),
		(min, "1", "0", Some("neg")),
		("2", min, "0", Some("neg")),
		(min, "1", "-1", Some("neg")),
		("-1", "0", "9223372036854775807", Some("add")),
	] {
		let scalar = format!(
			"pub fn main(_) {{let j=0; let t={initial}; while j<2 {{
			let x=if j==0 {{{first}}} else {{{last}}}; t+=-x; j+=1; }} t }}"
		);
		check(&scalar, fault);
		for packed in [false, true] {
			let values = format!("[{first},{last}]");
			check(&indexed(&values, packed, "0", "2", initial), fault);
		}
	}
	for packed in [false, true] {
		for (start, end) in [("-1", "1"), ("0", "3")] {
			check(&indexed("[2,3]", packed, start, end, "0"), Some("read"));
		}
	}
	check("pub fn main(_) { let a=std::num::Array::from_i64_vec([1]); let j=0; let t=0.0; while j<1 { t=-a[j]; j+=1; } t }", None);
	// The same ambiguous headers that reject a float vector at entry (0394)
	// must enter for an integer vector, even when the result is discarded.
	for (value, body, fault) in [
		("2", "-a[j];", None),
		(min, "-a[j];", Some("neg")),
		("2", "t=-a[j]*x;", None),
	] {
		check(&format!("pub fn main(x) {{let a=[{value}]; let j=0; let t=0.0; while j<1 {{{body} j+=1;}} t}}"), fault);
	}
	guards();
}

fn indexed(values: &str, packed: bool, start: &str, end: &str, initial: &str) -> String {
	let owner = if packed {
		format!("std::num::Array::from_i64_vec({values})")
	} else {
		values.to_owned()
	};
	format!(
		"pub fn main(_) {{let a={owner}; let j={start}; let t={initial};
		while j<{end} {{ t+=-a[j]; j+=1; }} t }}"
	)
}

fn check(src: &str, fault: Option<&str>) {
	let p = program(src);
	let m = p.function(Hash::type_hash(["main"])).unwrap();
	let f = p.code.function(m).unwrap();
	let rs = analyze(&p.code, m).unwrap();
	let region = rs
		.iter()
		.filter_map(|(_, r)| r.as_ref().ok())
		.find(|r| {
			r.nodes
				.iter()
				.any(|n| matches!(n.op, NodeOp::Neg { retry: Some(_), .. }))
		})
		.unwrap_or_else(|| std::panic!("no integer negation: {src}"));
	execution();
	cache::prepare(&p.code).unwrap();
	let args = [Arg::I(0)];
	let done = plain(&p.code, m, &args, BIG_FUEL);
	match (&done.outcome, fault) {
		(Outcome::Value(_), None) => (),
		(Outcome::Failure { error, .. }, Some(which)) => {
			let pc = region
				.nodes
				.iter()
				.find(|n| match which {
					"neg" => matches!(
						f.operation(n.pc as usize),
						Ok(Op::Unary { op: Unary::Neg, .. })
					),
					"add" => matches!(
						f.operation(n.pc as usize),
						Ok(Op::AssignBinary {
							op: Binary::Add,
							..
						})
					),
					"read" => matches!(n.op, NodeOp::Get { .. }),
					_ => false,
				})
				.unwrap()
				.pc;
			assert_eq!(error.location, Some(f.locations[pc as usize]), "{src}");
			if which != "read" {
				assert_eq!(error.kind, ErrorKind::Overflow);
			}
		}
		_ => std::panic!("unexpected result {src}: {done:?}"),
	}
	for fuel in 0..=BIG_FUEL - done.fuel_left.unwrap() + 1 {
		let want = plain(&p.code, m, &args, fuel);
		hook::install(&p.code);
		let sim = invoke(&p.code, m, &args, fuel);
		hook::uninstall();
		assert_eq!(sim, want, "sim {src} fuel {fuel}");
		assert_eq!(
			native(&p.code, m, &args, fuel),
			want,
			"native {src} fuel {fuel}"
		);
	}
	let exit = if fault.is_some() { 2 } else { 0 };
	assert!(
		counters(&p.code)
			.iter()
			.any(|s| s.header == region.header && s.exits[exit] > 0),
		"{src}"
	);
}

fn guards() {
	for (items, setup, end, body) in [
		("[]", "", "0", "t+=-a[j];"),
		("[1,2.0]", "", "1", "t+=-a[j];"),
		("[true]", "", "1", "t+=-a[j];"),
		("[1,2]", "let alias=a; alias[1]=true;", "1", "t+=-a[j];"),
		("[1,2]", "", "1", "t+=-a[j]; a[1]=true;"),
	] {
		let p = program(&format!(
			"pub fn main(_) {{let a={items}; {setup} let t=0; let j=0;
			while j<{end} {{ {body} j+=1; }} t }}"
		));
		let m = p.function(Hash::type_hash(["main"])).unwrap();
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::I(0)];
		assert_eq!(
			native(&p.code, m, &args, BIG_FUEL),
			plain(&p.code, m, &args, BIG_FUEL)
		);
		// Inputs are vector literals: this function has just the scan header.
		let stats = counters(&p.code);
		if body.contains("a[1]=") {
			assert!(stats.is_empty());
		} else if end != "0" {
			assert!(
				stats.iter().any(|s| s.entries == 0 && s.refused_tag > 0),
				"{items} {stats:?}"
			);
		}
	}
}
