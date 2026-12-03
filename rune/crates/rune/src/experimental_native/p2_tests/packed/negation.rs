use super::*;
use crate::experimental_core::region::commit;
use crate::experimental_native::{audit, lower};
use cranelift_codegen::ir::Opcode;

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_scalar_operations() {
	run_child("packed::negation::child_scalar_operations");
}

#[test]
#[ignore = "native packed operand worker"]
fn child_scalar_operations() {
	require_child();
	let template = include_str!("../../../../../../../probes/packed-array/negated-sum.rn.in");
	let src = template
		.replace("LENGTH", "9")
		.replace("ELEMENT", "((i % 31) as f64) * 0.1 + 0.125")
		.replace("OWNER", "std::num::Array::from_f64_vec(values)")
		.replace("ZERO", "0.0")
		.replace("PASSES", "3");
	let p = program(&src);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let scan = regions
		.iter()
		.filter_map(|(_, r)| r.as_ref().ok())
		.find(|r| {
			r.collection.is_some_and(|c| c.second == Some(c.slot))
				&& r.nodes
					.iter()
					.any(|n| matches!(n.op, NodeOp::FloatNeg { .. }))
		})
		.expect("packed negated scan");
	let ir = lower::build(scan, &lower::isa().unwrap()).unwrap();
	assert_eq!(audit::element_load_counts(&ir), [1, 0]);
	assert_eq!(
		ir.layout
			.blocks()
			.flat_map(|b| ir.layout.block_insts(b))
			.filter(|&i| ir.dfg.insts[i].opcode() == Opcode::Fneg)
			.count(),
		1
	);
	execution();
	cache::prepare(&p.code).unwrap();
	let args = [Arg::I(0)];
	let expected = plain(&p.code, main, &args, BIG_FUEL);
	assert!(matches!(expected.outcome, Outcome::Value(_)));
	assert_eq!(native(&p.code, main, &args, BIG_FUEL), expected);
	assert!(counters(&p.code)
		.iter()
		.any(|c| c.header == scan.header && c.exits[0] > 0));
	for (start, end, expr, retry) in [
		("0", "2", "-a[j]*x", false),
		("-1", "2", "-a[j]", true),
		("0", "3", "-a[j]", true),
	] {
		let src = format!(
			"pub fn main(x) {{
			let a = std::num::Array::from_f64_vec([2.0, x]);
			let j = {start}; let total = 0.0;
			while j < {end} {{ total += {expr}; j += 1; }}
			total
		}}"
		);
		check_fuel(&src, 1, retry);
	}
	element_bits();
	scalar_leaf(false);
	scalar_leaf(true);
	declines();
}

fn element_bits() {
	let input = "pub fn main(x) {
		let a = std::num::Array::from_f64_vec([x]);
		let j = 0; let last = 0.0;
		while j < 1 { last = -a[j]; j += 1; }
		last
	}";
	let p = program(input);
	let sum = program(&input.replace("last = -a[j]", "last += -a[j]"));
	let sum_main = sum.function(Hash::type_hash(["main"])).unwrap();
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	for bits in [
		0,
		1 << 63,
		f64::INFINITY.to_bits(),
		f64::NEG_INFINITY.to_bits(),
		0x7ff8_0000_0000_1234,
		0xfff8_0000_0000_5678,
	] {
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::F(f64::from_bits(bits))];
		for got in [
			plain(&p.code, main, &args, BIG_FUEL),
			native(&p.code, main, &args, BIG_FUEL),
		] {
			let Outcome::Value(Some(crate::experimental_core::value::Scalar::F64(value))) =
				got.outcome
			else {
				std::panic!("{got:?}")
			};
			assert_eq!(value.to_bits(), bits ^ (1 << 63));
		}
		assert!(counters(&p.code).iter().any(|c| c.exits[0] > 0));
		execution();
		cache::prepare(&sum.code).unwrap();
		let expected = 0.0 - f64::from_bits(bits);
		for got in [
			plain(&sum.code, sum_main, &args, BIG_FUEL),
			native(&sum.code, sum_main, &args, BIG_FUEL),
		] {
			let Outcome::Value(Some(crate::experimental_core::value::Scalar::F64(value))) =
				got.outcome
			else {
				std::panic!("{got:?}")
			};
			assert!(value.to_bits() == expected.to_bits() || (expected.is_nan() && value.is_nan()));
			println!("PACKED_NEGATED_SUM {bits:016x} {:016x}", value.to_bits());
		}
		assert!(counters(&sum.code).iter().any(|c| c.exits[0] > 0));
	}
}

fn scalar_leaf(fault: bool) {
	let last = if fault { "9223372036854775807" } else { "3" };
	let src = format!(
		"fn bump(x) {{ x + 1 }}
		pub fn main(_) {{
			let a = std::num::Array::from_i64_vec([2, {last}]);
			let j = 0; let s = 0;
			while j < 2 {{ s += bump(a[j]); j += 1; }}
			s
		}}"
	);
	let p = program(&src);
	let code = &p.code;
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(code, main).unwrap();
	let region = regions
		.iter()
		.filter_map(|(_, r)| r.as_ref().ok())
		.find(|r| r.collection.is_some_and(|c| c.second.is_some()) && r.sites.len() == 1)
		.expect("packed scalar leaf");
	assert!(region.callee_slots > 0);
	for room in [
		commit::Room {
			frames: 0,
			slots: usize::MAX,
		},
		commit::Room {
			frames: 1,
			slots: region.callee_slots as usize - 1,
		},
	] {
		assert_eq!(
			commit::enter_packed(
				region,
				&mut [],
				&mut store(),
				false,
				BIG_FUEL,
				room,
				|_, _, _, _| unreachable!()
			)
			.unwrap(),
			Err(commit::Refused::Room)
		);
	}
	execution();
	cache::prepare(code).unwrap();
	let args = [Arg::I(0)];
	let done = plain(code, main, &args, BIG_FUEL);
	assert_eq!(matches!(done.outcome, Outcome::Value(_)), !fault);
	assert_eq!(native(code, main, &args, BIG_FUEL), done);
	assert!(counters(code)
		.iter()
		.any(|c| c.header == region.header && c.exits[if fault { 3 } else { 0 }] > 0));
	let mut fuel_replays = 0;
	let mut fault_replays = 0;
	for fuel in 0..=BIG_FUEL - done.fuel_left.unwrap() + 1 {
		let want = plain(code, main, &args, fuel);
		hook::install(code);
		let sim = invoke(code, main, &args, fuel);
		let stats = hook::take_stats().unwrap();
		hook::uninstall();
		fuel_replays += stats.replay_fuel;
		fault_replays += stats.replay_fault;
		assert_eq!(sim, want, "sim at {fuel}");
		assert_eq!(native(code, main, &args, fuel), want, "native at {fuel}");
	}
	assert!(fuel_replays > 0);
	assert_eq!(fault_replays > 0, fault);
	assert!(counters(code)
		.iter()
		.any(|c| c.header == region.header && c.exits[3] > 0));
}

fn declines() {
	for (ctor, extra, scan) in [
		("i64_vec([1])", "", "while j<1 {t=-a[j];j+=1;}"),
		("f64_vec([1.0])", "", "while j<1 {t=a[j]+1;j+=1;}"),
		("f64_vec([])", "", "while j<1 {t=-a[j];j+=1;}"),
		("bool_vec([true])", "", "while j<1 {t=-a[j];j+=1;}"),
		(
			"f64_vec([1.0])",
			"",
			"while j<1 {t=-a[j]; println!(\"{}\",t);j+=1;}",
		),
		(
			"f64_vec([1.0])",
			"let v=[1.0];",
			"while j<1 {t=a[j]+v[j];j+=1;}",
		),
		(
			"f64_vec([1.0])",
			"let v=[1.0];",
			"while j<1 {v[j]=a[j];j+=1;}",
		),
		(
			"f64_vec([1.0])",
			"let v=[];",
			"while j<1 {v.push(a[j]);j+=1;}",
		),
		("f64_vec([1.0])", "", "for k in 0..1 {t=-a[k];}"),
	] {
		let src = format!(
			"pub fn main(_) {{
			let a = std::num::Array::from_{ctor};
			{extra} let j = 0; let t = 0.0;
			{scan}
			t
		}}"
		);
		let p = program(&src);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::I(0)];
		let want = plain(&p.code, main, &args, BIG_FUEL);
		assert_eq!(native(&p.code, main, &args, BIG_FUEL), want, "{src}");
		assert!(counters(&p.code).iter().all(|c| c.entries == 0), "{src}");
	}
}
