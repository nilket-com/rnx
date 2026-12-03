//! Compare the same lowered loop on three execution paths, including exit state.
use super::*;
use crate::experimental_core::region::{analyze, commit, EntryClass, FloatOp, NodeOp, Scalar};
use crate::experimental_core::value::Scalar as HostScalar;

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn native_float_regions() {
	run_child("float::child_float_regions");
}

const PILOT: &str = include_str!("../../../../../../probes/0385/scalar.rn");

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn native_float_vector_regions() {
	run_child("float::child_float_vector_regions");
}

#[test]
#[ignore = "native float vector worker; run through native_float_vector_regions"]
fn child_float_vector_regions() {
	require_child();
	let template = include_str!("../../../../../../probes/packed-array/vector.rn.in");
	let indexed = template
		.replace("LENGTH", "256")
		.replace("PASSES", "32768")
		.replace("ELEMENT", "((i % 31) as f64) * 0.1 + 0.125")
		.replace("ZERO", "0.0")
		.replace("ACCUMULATE", "total += values[j];");
	for (source, nested) in [
		(indexed.as_str(), true),
		(
			"pub fn main(args) { let v=[1.0,2.0,3.0]; let t=0.0; let j=0;
			while j<3 { t+=v[j]; j+=1; } t }",
			false,
		),
	] {
		let program = compile_source(source);
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		let code = &program.code;
		let regions = analyze(code, main).unwrap();
		let headers: Vec<_> = regions
			.iter()
			.map(|(h, r)| (*h, r.as_ref().err()))
			.collect();
		assert_eq!(regions.len(), if nested { 3 } else { 1 }, "{headers:?}");
		let (header, found) = &regions[usize::from(nested)];
		let r = found
			.as_ref()
			.unwrap_or_else(|_| std::panic!("float scan: {headers:?}"));
		assert!(r.nodes.iter().any(|n| matches!(
			n.op,
			NodeOp::Get {
				ty: Scalar::F64,
				..
			}
		)));
		assert!(r.nodes.iter().any(|n| matches!(
			n.op,
			NodeOp::Float {
				op: FloatOp::Add,
				..
			}
		)));
		super::super::lower::compile(r, 0).unwrap();
		execution();
		cache::prepare(code).unwrap();
		let got = native(code, main, &[Arg::I(0)], 100_000_000);
		assert!(matches!(got.outcome, Outcome::Value(_)), "{got:?}");
		let stats = counters(code);
		assert!(
			stats.iter().any(|s| s.function == main
				&& s.header == *header
				&& s.entries == 1
				&& s.exits == [1, 0, 0, 0]),
			"{stats:?}"
		);
	}
	negated_scans();
	vector_differential();
	vector_guards();
}

fn negated_scans() {
	use cranelift_codegen::ir::Opcode;
	let template = include_str!("../../../../../../probes/packed-array/negated-sum.rn.in")
		.replace("LENGTH", "9")
		.replace("ELEMENT", "((i % 31) as f64) * 0.1 + 0.125")
		.replace("ZERO", "0.0")
		.replace("OWNER", "values")
		.replace("PASSES", "3");
	for body in ["total += -a[j];", "if -a[j] < 0.0 { total += 1.0; }"] {
		let p = super::packed::program(&template.replace("total += -a[j];", body));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let r = regions
			.iter()
			.filter_map(|(_, r)| r.as_ref().ok())
			.find(|r| {
				r.collection
					.is_some_and(|c| c.ty == Scalar::F64 && c.second.is_none())
			})
			.expect("float vector scan");
		let ir = super::super::lower::build(r, &super::super::lower::isa().unwrap()).unwrap();
		assert_eq!(super::super::audit::element_load_counts(&ir), [1, 0]);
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
		let want = plain(&p.code, main, &args, BIG_FUEL);
		compare(native(&p.code, main, &args, BIG_FUEL), &want, true);
		assert!(counters(&p.code).iter().any(|s| s.function == main
			&& s.header == r.header
			&& s.entries == 1
			&& s.exits == [1, 0, 0, 0]));
	}
	for (items, setup, body) in [
		("[1]", "", "t+=-a[j];"),
		("[true]", "", "t+=-a[j];"),
		("[1.0, true]", "", "t+=-a[j];"),
		("[1.0,2.0]", "let alias=a; alias[1]=true;", "t+=-a[j];"),
		("[1.0,2.0]", "", "t+=-a[j]; a[1]=true;"),
		("[1.0]", "", "-a[j];"),
		("[1.0]", "", "t=-a[j]*x;"),
		("[1.0, true]", "let m=if x==0 {2.5} else {x};", "t=-a[j]*m;"),
	] {
		let src = format!(
			"pub fn main(x) {{let a={items};{setup}let j=0;let t=0.0;while j<1 {{{body}j+=1;}} t}}"
		);
		let p = compile_source(&src);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::I(0)];
		let want = plain(&p.code, main, &args, BIG_FUEL);
		compare(native(&p.code, main, &args, BIG_FUEL), &want, true);
		let stats = counters(&p.code);
		assert!(stats.iter().all(|s| s.entries == 0), "{src} {stats:?}");
		if body == "-a[j];" || body == "t=-a[j]*x;" {
			// With no evidence of a float peer, only the guarded integer
			// specialization is built. Its guard rejects this float vector.
			let regions = analyze(&p.code, main).unwrap();
			assert!(regions
				.iter()
				.filter_map(|(_, r)| r.as_ref().ok())
				.any(|r| r.collection.is_some_and(|c| c.ty == Scalar::I64)
					&& stats
						.iter()
						.any(|s| s.header == r.header && s.refused_tag > 0)));
			assert!(regions
				.iter()
				.filter_map(|(_, r)| r.as_ref().ok())
				.all(|r| r.collection.is_none_or(|c| c.ty != Scalar::F64)));
		}
		if items == "[1.0, true]" || !setup.is_empty() {
			assert!(stats.iter().any(|s| s.refused_tag > 0), "{src} {stats:?}");
		}
	}
}

fn vector_guards() {
	// Untyped stores retain the indexed route's single specialization.
	let p = compile_source(
		"fn fill(v,x) { let i=0; while i<2 { v[i]=x; i+=1; } }
		pub fn main(x) { let v=[0.0,0.0]; fill(v,x); v[1] }",
	);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let args = [Arg::F(-0.0)];
	execution();
	cache::prepare(&p.code).unwrap();
	let want = plain(&p.code, main, &args, BIG_FUEL);
	compare(native(&p.code, main, &args, BIG_FUEL), &want, false);
	assert!(counters(&p.code).iter().all(|c| c.entries == 0));
	for (items, count, op, must_refuse) in [
		("[true,2.0,3.0]", 3, "+=", true),
		("[1.0,true,3.0]", 3, "+=", true),
		("[1.0,2.0,true]", 3, "+=", true),
		("[]", 0, "+=", false),
		("[1.0,2.0]", 2, "%=", true),
	] {
		let source=format!("pub fn main(x) {{ let v={items}; let t=0.0; let j=0; while j<{count} {{ t{op}v[j]; j+=1; }} t }}");
		let p = compile_source(&source);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let args = [Arg::I(0)];
		execution();
		cache::prepare(&p.code).unwrap();
		let want = plain(&p.code, main, &args, BIG_FUEL);
		compare(native(&p.code, main, &args, BIG_FUEL), &want, true);
		if must_refuse {
			assert!(counters(&p.code).iter().all(|r| r.entries == 0), "{source}");
		}
	}
}

fn vector_differential() {
	let nan = f64::from_bits(0xfff8_0000_0000_0042);
	let values = [
		-0.0,
		0.0,
		f64::from_bits(1),
		f64::INFINITY,
		f64::NEG_INFINITY,
		nan,
		-nan,
		0.25,
	];
	for (source, arithmetic) in [
		(
			"pub fn main(x) { let v=[0.0,x]; let t=0.0; let j=0;
			while j<2 { t=v[j]; t*1.0; v[j]=t; j+=1; } t }",
			false,
		),
		(
			"pub fn main(x) { let v=[x,2.0]; let t=0.0; let j=0;
			while j<2 { t+=v[j]*2.0; j+=1; } t }",
			true,
		),
		(
			"pub fn main(x) { let v=[x,2.0]; let t=0.0;
			for z in v { t+=z; } t }",
			true,
		),
		(
			"pub fn main(x) { let v=[0.0,2.0]; let alias=v; let z=x as f64;
			let j=0; while j<2 { v[j]=z; j+=1; } alias[1] }",
			false,
		),
		(
			"pub fn main(x) { let v=[0.0]; let z=x as f64; let j=0;
			while j<2 { v.push(z); j+=1; } v[2] }",
			false,
		),
		(
			"pub fn main(x) { let v=[x]; let j=0; let t=0.0;
			while j<2 { t+=v[j]; j+=1; } t }",
			true,
		),
		(
			"pub fn main(x) {let a=[x];let j=0;let t=0.0;while j<1 {t+=-a[j]*2.5;j+=1;} t}",
			true,
		),
		(
			"pub fn main(x) {let a=[x];let j=0;let t=0.0;while j<2 {t+=-a[j];j+=1;} t}",
			true,
		),
		(
			"pub fn main(x) {let a=[x];let j=-1;let t=0.0;while j<1 {t+=-a[j];j+=1;} t}",
			true,
		),
	] {
		let program = compile_source(source);
		let code = &program.code;
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		for &x in &values {
			let args = [Arg::F(x)];
			execution();
			cache::prepare(code).unwrap();
			let done = plain(code, main, &args, BIG_FUEL);
			let cost = BIG_FUEL - done.fuel_left.unwrap();
			for fuel in 0..=cost + 1 {
				let want = plain(code, main, &args, fuel);
				hook::install(code);
				let sim = invoke(code, main, &args, fuel);
				hook::uninstall();
				compare(sim, &want, arithmetic);
				compare(native(code, main, &args, fuel), &want, arithmetic);
			}
			assert!(counters(code).iter().any(|s| s.entries > 0), "{source}");
		}
	}
}

fn pilot() {
	let program = compile_source(PILOT);
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let code = &program.code;
	let regions = analyze(code, main).unwrap();
	let [(header, Ok(region))] = regions.as_slice() else {
		std::panic!(
			"the recurrence must have exactly one eligible header: {:?}",
			regions
				.iter()
				.map(|(h, r)| (*h, r.as_ref().err()))
				.collect::<Vec<_>>()
		);
	};
	for op in [FloatOp::Add, FloatOp::Mul] {
		assert!(region
			.nodes
			.iter()
			.any(|n| matches!(n.op, NodeOp::Float { op: actual, .. } if actual == op)));
	}
	let compiled = super::super::lower::compile(region, 0).unwrap();
	super::super::tests::dump("pilot-f64", &compiled);
	let listing = compiled.listing();
	for clif in [&listing.clif, &listing.optimized] {
		assert!(clif.contains("fadd") && clif.contains("fmul"), "{clif}");
		assert!(!clif.contains("fma"), "{clif}");
	}
	execution();
	assert_eq!(cache::prepare(code).unwrap().loaded, 1);
	let result = native(code, main, &[Arg::I(0)], 100_000_000_000);
	assert!(
		matches!(result.outcome, Outcome::Value(Some(HostScalar::Unit))),
		"{result:?}"
	);
	let stats = counters(code);
	assert_eq!(stats.len(), 1);
	assert_eq!(
		(
			stats[0].function,
			stats[0].header,
			stats[0].entries,
			stats[0].exits
		),
		(main, *header, 1, [1, 0, 0, 0])
	);
	println!("FLOAT-PILOT function={main} header={header} entries=1 continue=1");
}

// Observe the result by bits even for signed zero. Only arithmetic NaNs may
// differ in payload. Failures use the same full comparison as the integer suite.
pub(super) fn compare(got: Observed, want: &Observed, arithmetic: bool) {
	if let (Outcome::Value(Some(HostScalar::F64(a))), Outcome::Value(Some(HostScalar::F64(b)))) =
		(&got.outcome, &want.outcome)
	{
		if arithmetic && b.is_nan() {
			assert!(a.is_nan(), "{a:?}");
		} else {
			assert_eq!(a.to_bits(), b.to_bits());
		}
		assert_eq!(got.live_entries, want.live_entries);
		assert_eq!(got.store_state, want.store_state);
		assert_eq!(got.fuel_left, want.fuel_left);
		assert_eq!(got.idle, want.idle);
	} else {
		assert_eq!(&got, want);
	}
}

fn compare_frame(got: &[Value], want: &[Value]) {
	assert_eq!(got.len(), want.len());
	for (actual, expected) in got.iter().zip(want) {
		match (actual, expected) {
			(Value::F64(a), Value::F64(b)) => assert_eq!(a.to_bits(), b.to_bits()),
			_ => assert_eq!(actual, expected),
		}
	}
}

fn differential(text: &str, rows: &[(f64, f64, f64)], arithmetic: bool) {
	let program = compile_source(text);
	let main = program.function(Hash::type_hash(["main"])).unwrap();
	let code = &program.code;
	let admitted = analyze(code, main).unwrap();
	let [(header, Ok(r))] = admitted.as_slice() else {
		std::panic!("expected one admitted loop");
	};
	execution();
	assert_eq!(cache::prepare(code).unwrap().loaded, 1);
	for &(a, b, c) in rows {
		for (start, end, step) in [(0, 0, 1), (0, 3, 1), (i64::MAX - 1, i64::MAX, 2)] {
			let args = [
				Arg::F(a),
				Arg::F(b),
				Arg::F(c),
				Arg::I(start),
				Arg::I(end),
				Arg::I(step),
			];
			let done = plain(code, main, &args, BIG_FUEL);
			let charges = BIG_FUEL - done.fuel_left.unwrap();
			for fuel in 0..=charges + 1 {
				let want = plain(code, main, &args, fuel);
				hook::install(code);
				let sim = invoke(code, main, &args, fuel);
				hook::uninstall();
				compare(sim, &want, arithmetic);
				compare(native(code, main, &args, fuel), &want, arithmetic);
			}
		}
	}
	let c = counters(code)[0];
	assert_eq!(c.header, *header);
	assert!(c.exits[..3].iter().all(|n| *n > 0), "{c:?}");
	// Inject a wrong tag at each float entry independently. The native closure
	// cannot run and even an earlier correctly unboxed slot remains untouched.
	let f = code.function(main).unwrap();
	let mut window = vec![Value::Unit; f.slots as usize];
	let mut floats = Vec::new();
	for (&slot, entry) in r.slots.iter().zip(&r.entry) {
		window[slot as usize] = match entry {
			EntryClass::Guard(Scalar::F64) => {
				floats.push(slot);
				Value::F64(-0.0)
			}
			EntryClass::Guard(Scalar::I64) => Value::I64(0),
			EntryClass::Guard(Scalar::Bool) => Value::Bool(false),
			_ => Value::Unit,
		};
	}
	assert!(!floats.is_empty());
	for slot in floats {
		let mut w = window.clone();
		w[slot as usize] = Value::I64(0);
		let old = w.clone();
		let result = commit::enter(
			r,
			&mut w,
			&mut store(),
			false,
			8,
			commit::ROOM_FOR_TEST,
			|_, _, _| unreachable!(),
		)
		.unwrap();
		assert_eq!(result.unwrap_err(), commit::Refused::Tag { slot });
		compare_frame(&w, &old);
	}
	let old = window.clone();
	assert_eq!(
		commit::enter(
			r,
			&mut window,
			&mut store(),
			true,
			8,
			commit::ROOM_FOR_TEST,
			|_, _, _| unreachable!()
		)
		.unwrap()
		.unwrap_err(),
		commit::Refused::Cancel
	);
	compare_frame(&window, &old);
	let args = [
		Arg::F(1.0),
		Arg::F(2.0),
		Arg::F(3.0),
		Arg::I(0),
		Arg::I(2),
		Arg::I(1),
	];
	cancel_at_charge_for_test(Some(1));
	let want = plain(code, main, &args, 8);
	cancel_at_charge_for_test(Some(1));
	let got = native(code, main, &args, 8);
	cancel_at_charge_for_test(None);
	assert!(
		matches!(&want.outcome, Outcome::Failure { error, .. } if error.kind == ErrorKind::Cancelled)
	);
	compare(got, &want, arithmetic);
}

// Use the same sealed instructions and scalar arithmetic as the interpreter to
// capture the frame before return, retry or a failed charge destroys it.
fn exit_frames() {
	use crate::experimental_core::arithmetic::binary;
	use crate::experimental_core::region::{simulate::simulate, Status};
	use crate::experimental_native::boundary::NativeRegion;

	let mut f = Function::new(8, 4).unwrap();
	lit(&mut f, 4, Value::F64(0.75), 0);
	bin(&mut f, 5, Binary::Lt, 0, 1, 1);
	branch(&mut f, 5, 3, 8, 2);
	bin(&mut f, 4, Binary::Add, 4, 4, 3);
	f.push(Op::Copy { out: 7, value: 4 }, loc(4)).unwrap();
	// A second charged pc inside the outer loop, after both float writes.
	branch(&mut f, 3, 5, 6, 5);
	bin(&mut f, 0, Binary::Add, 0, 2, 6);
	jump(&mut f, 1, 7);
	f.push(Op::Return { value: 4 }, loc(8)).unwrap();
	let code = build(vec![f]);
	let f = code.function(0).unwrap();
	let regions = analyze(&code, 0).unwrap();
	let r = regions
		.iter()
		.find(|(pc, _)| *pc == 1)
		.unwrap()
		.1
		.as_ref()
		.unwrap();
	let compiled = super::super::lower::compile(r, 0).unwrap();
	let image = NativeRegion::load(&compiled).unwrap();

	for (start, limit, step, fuel, expected_exit) in [
		(0, 0, 1, 5, (Status::Continue, 8)),
		(0, 2, 1, 0, (Status::Fuel, 1)),
		(0, 2, 1, 1, (Status::Fuel, 5)),
		(0, 2, 1, 3, (Status::Fuel, 5)),
		(0, 2, 1, 6, (Status::Continue, 8)),
		(i64::MAX - 1, i64::MAX, 2, 5, (Status::Retry, 6)),
	] {
		let entry = [
			Value::I64(start),
			Value::I64(limit),
			Value::I64(step),
			Value::Bool(false),
			Value::F64(0.75),
			Value::Unit,
			Value::F64(-0.0),
			Value::Unit,
		];
		let mut want = entry;
		let mut left = fuel;
		let mut pc = 1;
		let status = loop {
			let before = left;
			if f.instructions()[pc].is_charged() {
				if left == 0 {
					break Status::Fuel;
				}
				left -= 1;
			}
			match f.operation(pc).unwrap() {
				Op::Binary { out, op, lhs, rhs } => {
					match binary(op, want[lhs as usize], want[rhs as usize]) {
						Ok(value) => want[out as usize] = value,
						Err(_) => {
							left = before;
							break Status::Retry;
						}
					}
				}
				Op::Copy { out, value } => want[out as usize] = want[value as usize],
				Op::Branch { condition, yes, no } => {
					let Value::Bool(b) = want[condition as usize] else {
						unreachable!()
					};
					pc = (if b { yes } else { no }) as usize;
					continue;
				}
				Op::Jump { target } => {
					pc = target as usize;
					continue;
				}
				Op::Return { .. } => break Status::Continue,
				_ => unreachable!(),
			}
			pc += 1;
		};
		assert_eq!((status, pc), expected_exit);
		for machine in [false, true] {
			let mut got = entry;
			let exit = commit::enter(
				r,
				&mut got,
				&mut store(),
				false,
				fuel,
				commit::ROOM_FOR_TEST,
				|region, buf, record| {
					if machine {
						image.call(buf, record).unwrap()
					} else {
						simulate(region, buf, record)
					}
				},
			)
			.unwrap()
			.unwrap();
			assert_eq!((exit.status, exit.pc, exit.fuel), (status, pc, left));
			compare_frame(&got, &want);
		}
	}
}

#[test]
#[ignore = "native float worker; run through native_float_regions"]
fn child_float_regions() {
	require_child();
	pilot();
	exit_frames();
	let eps = 2.0f64.powi(-27);
	assert_ne!(
		((1.0 + eps) * (1.0 - eps) - 1.0).to_bits(),
		(1.0 + eps).mul_add(1.0 - eps, -1.0).to_bits()
	);
	let nan = f64::from_bits(0xfff8_0000_0000_0042);
	let rows = [
		(1.0 + eps, 1.0 - eps, -1.0),
		(-0.0, 1.0, -0.0),
		(f64::from_bits(1), 1.0, 0.0),
		(f64::INFINITY, 1.0, 3.0),
		(0.0, f64::INFINITY, 1.0),
		(nan, 1.0, 2.0),
	];
	const PRODUCT: &str = "pub fn main(a,b,c,i,end,step) {
		let x=a as f64; let y=b as f64; let z=c as f64; let v=z;
		while i < end { v=x*y+z; i+=step; } v }";
	const COPY: &str = "pub fn main(a,b,c,i,end,step) {
		let x=a as f64; let v=c as f64; while i < end { v=x; i+=step; } v }";
	differential(PRODUCT, &rows, true);
	differential(COPY, &rows, false);

	// A carried NaN produced by bytecode Literal (the parameter above uses a Cast).
	let code = build(vec![
		crate::experimental_core::region::p2b_tests::copy_loop(Value::F64(nan)),
	]);
	let args = [Arg::I(2)];
	execution();
	assert_eq!(cache::prepare(&code).unwrap().loaded, 1);
	let want = plain(&code, 0, &args, 10);
	assert!(
		matches!(want.outcome, Outcome::Value(Some(HostScalar::F64(v))) if v.to_bits() == nan.to_bits())
	);
	compare(native(&code, 0, &args, 10), &want, false);
	hook::install(&code);
	compare(invoke(&code, 0, &args, 10), &want, false);
	hook::uninstall();

	const REM: &str = "pub fn main(flag) { let x=3.0; let n=0; while n<3 { x%=1.0; n+=1; } x }";
	const MIXED: &str =
		"pub fn main(flag) { let x=if flag {1.0} else {1}; let n=0; while n<3 { x+=x; n+=1; } x }";
	const CMP: &str = "pub fn main(flag) { let x=1.0; let i=0; while i<2 { x.cmp(2.0); i+=1; } x }";
	for (source, flag) in [(REM, false), (MIXED, true), (MIXED, false), (CMP, false)] {
		let program = compile_source(source);
		let code = &program.code;
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		assert_eq!(cache::prepare(code).unwrap().loaded, 0, "{source}");
		let args = [Arg::B(flag)];
		let want = plain(code, main, &args, BIG_FUEL);
		assert!(matches!(want.outcome, Outcome::Value(_)));
		compare(native(code, main, &args, BIG_FUEL), &want, true);
	}
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn native_float_operators() {
	run_child("float::child_float_operators");
}

#[test]
#[ignore = "native float operator worker"]
fn child_float_operators() {
	require_child();
	let nan = f64::from_bits(0xfff8_0000_0000_0042);
	let rows = [
		(2.0, 0.0),
		(2.0, -0.0),
		(0.0, 0.0),
		(-0.0, 0.0),
		(f64::INFINITY, f64::INFINITY),
		(f64::NEG_INFINITY, 1.0),
		(f64::from_bits(1), -1.0),
		(nan, 2.0),
		(2.0, nan),
		(4.0, 2.0),
	];
	for (op, initial) in [
		("-", "0.0"),
		("/", "0.0"),
		("neg", "0.0"),
		("==", "false"),
		("!=", "false"),
		("<", "false"),
		("<=", "false"),
		(">", "false"),
		(">=", "false"),
	] {
		for vector in [false, true] {
			// The store of a proven f64 supplies positive element evidence, including
			// for a unary operation whose only operand is an indexed read.
			let load = if vector {
				"v[0]=x; let a=v[0];"
			} else {
				"let a=x;"
			};
			let expression = if op == "neg" {
				"-a".to_string()
			} else {
				format!("a {op} y")
			};
			let source = format!(
				"pub fn main(x,y) {{ let x=x as f64; let y=y as f64;
                let v=[0.0]; let answer={initial}; let i=0;
                while i<2 {{ {load} answer={expression}; i+=1; }} answer }}"
			);
			let p = compile_source(&source);
			let main = p.function(Hash::type_hash(["main"])).unwrap();
			let regions = analyze(&p.code, main).unwrap();
			let [(_, Ok(r))] = regions.as_slice() else {
				std::panic!(
					"operator region refused: {source} {:?}",
					regions
						.iter()
						.map(|(_, r)| r.as_ref().err())
						.collect::<Vec<_>>()
				);
			};
			super::super::lower::compile(r, 0).unwrap();
			execution();
			cache::prepare(&p.code).unwrap();
			for &(x, y) in &rows {
				let args = [Arg::F(x), Arg::F(y)];
				let end = plain(&p.code, main, &args, BIG_FUEL);
				let cost = BIG_FUEL - end.fuel_left.unwrap();
				for fuel in 0..=cost + 1 {
					let want = plain(&p.code, main, &args, fuel);
					hook::install(&p.code);
					let got = invoke(&p.code, main, &args, fuel);
					hook::uninstall();
					compare(got, &want, matches!(op, "-" | "/"));
					compare(
						native(&p.code, main, &args, fuel),
						&want,
						matches!(op, "-" | "/"),
					);
				}
			}
			assert!(
				counters(&p.code)
					.iter()
					.any(|s| s.entries > 0 && s.exits[0] > 0),
				"{source}"
			);
		}
	}
	comparison_exit_frames();
	operator_pilots();
}

fn operator_pilots() {
	let scalar = include_str!("../../../../../../probes/float-operators/decay.rn.in")
		.replace("THRESHOLD", "0.5");
	let vector = include_str!("../../../../../../probes/float-operators/deviation.rn.in")
		.replace("LENGTH", "256")
		.replace("PASSES", "4");
	for (source, vector) in [(scalar, false), (vector, true)] {
		let p = compile_source(&format!("{source}\npub fn entry() {{main([1])}}"));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let entry = p.function(Hash::type_hash(["entry"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let op = if vector { FloatOp::Sub } else { FloatOp::Div };
		let (header, _) = regions
			.iter()
			.find(|(_, r)| {
				r.as_ref().is_ok_and(|r| {
					r.nodes
						.iter()
						.any(|n| matches!(n.op,NodeOp::Float {op:actual,..} if actual==op))
				})
			})
			.unwrap_or_else(|| {
				std::panic!(
					"missing pilot: {op:?} {:?}",
					regions
						.iter()
						.map(|(pc, r)| (*pc, r.as_ref().err()))
						.collect::<Vec<_>>()
				)
			});
		execution();
		cache::prepare(&p.code).unwrap();
		let got = native(&p.code, entry, &[], 100_000_000);
		assert!(matches!(got.outcome, Outcome::Value(_)), "{got:?}");
		let stats = counters(&p.code);
		assert!(
			stats.iter().any(|s| s.function == main
				&& s.header == *header
				&& s.entries > 0
				&& s.exits == [s.entries, 0, 0, 0]),
			"{stats:?}"
		);
	}
}

// Write the predicate over its float lhs. The second charge exposes the
// boolean, the next header exposes the restored float, and a normal exit
// exposes the comparison's false result.
fn comparison_exit_frames() {
	use crate::experimental_core::region::{simulate::simulate, Status};
	use crate::experimental_native::boundary::NativeRegion;
	let mut f = Function::new(4, 1).unwrap();
	lit(&mut f, 1, Value::F64(0.0), 0);
	lit(&mut f, 2, Value::F64(1.0), 1);
	bin(&mut f, 2, Binary::Gt, 2, 1, 2);
	branch(&mut f, 2, 4, 7, 3);
	branch(&mut f, 0, 4, 5, 4);
	lit(&mut f, 2, Value::F64(-1.0), 5);
	jump(&mut f, 2, 6);
	f.push(Op::Return { value: 2 }, loc(7)).unwrap();
	let code = build(vec![f]);
	let regions = analyze(&code, 0).unwrap();
	let r = regions
		.iter()
		.find(|(pc, _)| *pc == 2)
		.unwrap()
		.1
		.as_ref()
		.unwrap();
	let compiled = super::super::lower::compile(r, 0).unwrap();
	let image = NativeRegion::load(&compiled).unwrap();
	for initial in [-0.0, 1.0] {
		for fuel in 0..=4 {
			let entry = [
				Value::Bool(false),
				Value::F64(0.0),
				Value::F64(initial),
				Value::Unit,
			];
			let (status, pc, left, want) = if fuel == 0 {
				(Status::Fuel, 2, 0, entry[2])
			} else if initial <= 0.0 {
				(Status::Continue, 7, fuel - 1, Value::Bool(false))
			} else if fuel == 1 {
				(Status::Fuel, 4, 0, Value::Bool(true))
			} else if fuel == 2 {
				(Status::Fuel, 2, 0, Value::F64(-1.0))
			} else {
				(Status::Continue, 7, fuel - 3, Value::Bool(false))
			};
			for machine in [false, true] {
				let mut frame = entry;
				let got = commit::enter(
					r,
					&mut frame,
					&mut store(),
					false,
					fuel,
					commit::ROOM_FOR_TEST,
					|region, buf, record| {
						if machine {
							image.call(buf, record).unwrap()
						} else {
							simulate(region, buf, record)
						}
					},
				)
				.unwrap()
				.unwrap();
				assert_eq!((got.status, got.pc, got.fuel), (status, pc, left));
				let mut expected = entry;
				expected[2] = want;
				compare_frame(&frame, &expected);
			}
		}
	}
}
