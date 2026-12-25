use super::*;
use crate::native_backend::{audit, lower};

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn length_in_condition() {
	run_child("packed::condition_length::child_length_in_condition");
}

#[test]
#[ignore = "native condition length worker"]
fn child_length_in_condition() {
	require_child();
	for owner in ["[3,4,5]", "std::num::Array::from_i64_vec([3,4,5])"] {
		for bound in ["a.len()", "(a.len() as i64)"] {
			for (start, index, fault) in [("0", "j", false), ("0", "j+1", true), ("-1", "j", true)]
			{
				let src=format!("pub fn main(_) {{let a={owner};let total=0;let j={start};while j < {bound} {{total+=a[{index}];j+=1;}} total}}");
				let p = program(&src);
				let m = p.function(Hash::type_hash(["main"])).unwrap();
				let rs = analyze(&p.code, m).unwrap();
				let r = rs
					.iter()
					.filter_map(|(_, r)| r.as_ref().ok())
					.find(|r| {
						r.nodes
							.iter()
							.any(|n| matches!(n.op, NodeOp::Length { .. }))
					})
					.unwrap_or_else(|| {
						std::panic!(
							"no length region for {src}: {:?}",
							rs.iter()
								.map(|(h, r)| (h, r.as_ref().err()))
								.collect::<Vec<_>>()
						)
					});
				let ir = lower::build(r, &lower::isa().unwrap()).unwrap();
				assert_eq!(audit::element_load_counts(&ir), [1, 0]);
				execution();
				cache::prepare(&p.code).unwrap();
				let args = [Arg::I(0)];
				let done = plain(&p.code, m, &args, BIG_FUEL);
				assert_eq!(
					matches!(done.outcome, Outcome::Failure { .. }),
					fault,
					"{src}"
				);
				for fuel in 0..=BIG_FUEL - done.fuel_left.unwrap() + 1 {
					let want = plain(&p.code, m, &args, fuel);
					hook::install(&p.code);
					let sim = invoke(&p.code, m, &args, fuel);
					hook::uninstall();
					assert_eq!(sim, want, "sim {src} {fuel}");
					assert_eq!(native(&p.code, m, &args, fuel), want, "native {src} {fuel}");
				}
				assert!(
					counters(&p.code)
						.iter()
						.any(|c| c.header == r.header && c.exits[if fault { 2 } else { 0 }] > 0),
					"{src}"
				);
			}
		}
	}
	guards();
	observable_tag();
}

fn guards() {
	// A call that can shorten the vector, directly, through an alias or in a
	// function, leaves the loop without a region that reads the length once.
	let source = |body: &str| {
		format!("fn shorten(x) {{ x.pop() }} pub fn main(_) {{let a=[1,2,3];let alias=a;let j=0;let t=0;while j<a.len() {{{body} j+=1;}} t}}")
	};
	let regions = |src: &str| {
		let p = program(src);
		let m = p.function(Hash::type_hash(["main"])).unwrap();
		let built = analyze(&p.code, m).unwrap().iter().any(|(_, r)| r.is_ok());
		(p, m, built)
	};
	assert!(
		regions(&source("t+=a[j];")).2,
		"the loop itself has a region"
	);
	for receiver in ["a", "alias"] {
		for call in [
			format!("{receiver}.pop()"),
			format!("{receiver}.clear()"),
			format!("{receiver}.remove(0)"),
			format!("{receiver}.insert(0, {receiver}.remove(0))"),
			format!("Vec::pop({receiver})"),
			format!("shorten({receiver})"),
		] {
			for access in ["t+=a[j]; CALL;", "CALL; t+=a[j];"] {
				let body = access.replace("CALL", &call);
				let src = source(&body);
				let (p, m, built) = regions(&src);
				assert!(!built, "{src}");
				execution();
				cache::prepare(&p.code).unwrap();
				let args = [Arg::I(0)];
				let done = plain(&p.code, m, &args, BIG_FUEL);
				for fuel in 0..=BIG_FUEL - done.fuel_left.unwrap() + 1 {
					assert_eq!(
						native(&p.code, m, &args, fuel),
						plain(&p.code, m, &args, fuel),
						"{src} {fuel}"
					);
				}
			}
		}
	}

	for (owner, setup, body, bound, built, entered) in [
		("[1,2]", "let b=a; b.push(4);", "t+=a[j];", "a", true, true),
		(
			"[1,2]",
			"let b=a;",
			"t+=a[j]; if j==0 { b.push(1); }",
			"a",
			false,
			false,
		),
		(
			"[1,2]",
			"",
			"t+=a[j]; if j==0 {a.push(1);}",
			"a",
			false,
			false,
		),
		("[1,2]", "", "t+=a[j]; a[0]=3;", "a", false, false),
		("[1,2]", "let b=[4];", "t+=a[j]; a=b;", "a", false, false),
		("[1,2]", "", "t+=a[j]; sink(a);", "a", false, false),
		("[1,2]", "let b=[4];", "t+=a[j];", "b", false, false),
		("[]", "", "t+=a[j];", "a", true, true),
		("[1,2.0]", "", "t+=a[j];", "a", true, false),
		("true", "", "t+=a[j];", "a", true, false),
		(
			"std::num::Array::from_bool_vec([true])",
			"",
			"t+=a[j];",
			"a",
			false,
			false,
		),
	] {
		let src=format!("fn sink(x) {{ x.len() }} pub fn main(_) {{let a={owner};{setup} let j=0;let t=0;while j<{bound}.len() {{{body} j+=1;}} t}}");
		let p = program(&src);
		let m = p.function(Hash::type_hash(["main"])).unwrap();
		let rs = analyze(&p.code, m).unwrap();
		let region = rs.iter().filter_map(|(_, r)| r.as_ref().ok()).find(|r| {
			r.nodes
				.iter()
				.any(|n| matches!(n.op, NodeOp::Length { .. }))
		});
		assert_eq!(region.is_some(), built, "{src}");
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::I(0)];
		assert_eq!(
			native(&p.code, m, &args, BIG_FUEL),
			plain(&p.code, m, &args, BIG_FUEL),
			"{src}"
		);
		let stats = counters(&p.code);
		let actual =
			region.is_some_and(|r| stats.iter().any(|s| s.header == r.header && s.entries > 0));
		assert_eq!(actual, entered, "{src}: {stats:?}");
	}
}

fn observable_tag() {
	// Return the actual lowering temporary after an ordinary scan. This makes
	// the tag on a normal exit observable even though source usually drops it.
	let p =
		program("pub fn main(_) {let a=[1,2];let j=0;let t=0;while j<a.len() {t+=a[j];j+=1;} t}");
	let m = p.function(Hash::type_hash(["main"])).unwrap();
	let src = p.code.function(m).unwrap();
	let len_slot = (0..src.len())
		.find_map(|pc| match src.operation(pc).unwrap() {
			Op::Len { out, .. } => Some(out),
			_ => None,
		})
		.unwrap();
	let mut f = Function::new(src.slots, src.parameters).unwrap();
	f.arguments(&src.args).unwrap();
	for pc in 0..src.len() {
		let op = match src.operation(pc).unwrap() {
			Op::Return { .. } => Op::Return { value: len_slot },
			op => op,
		};
		f.push(op, src.locations[pc]).unwrap();
	}
	let code = build(vec![f]);
	execution();
	cache::prepare(&code).unwrap();
	let args = [Arg::I(0)];
	let want = plain(&code, 0, &args, BIG_FUEL);
	assert_eq!(
		want.outcome,
		Outcome::Value(Some(crate::execution::value::Scalar::U64(2)))
	);
	assert_eq!(native(&code, 0, &args, BIG_FUEL), want);
	assert!(counters(&code).iter().any(|r| r.exits[0] > 0));
}
