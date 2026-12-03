use super::*;
use crate::experimental_core::region::{commit, EntryClass, Scalar};

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_boolean_reads_in_place() {
	run_child("packed::bitmap::child_packed_boolean");
}

#[test]
#[ignore = "native packed Boolean worker"]
fn child_packed_boolean() {
	require_child();
	for (start, bound, total, retry) in [
		("0", "n", "0", false),
		("0", "n+1", "0", true),
		("-1", "n", "0", true),
		("0", "n", "9223372036854775806", true),
	] {
		let src = format!("pub fn main(_) {{let a=std::num::Array::from_bool_vec([true,false,true]);let n=a.len() as i64;let j={start};let t={total};while j<{bound} {{if a[j] {{t+=1;}} j+=1;}} t}}");
		check_fuel(&src, 1, retry);
	}
	for (index, retry) in [("j", false), ("j+1", true)] {
		let src=format!("pub fn main(_) {{ let a=std::num::Array::from_bool_vec([true,false,true]);let j=0;let t=0;while j<a.len() {{if a[{index}] {{t+=1;}} j+=1;}} t}}");
		check_fuel(&src, 1, retry);
	}
	let one = "let a=std::num::Array::from_bool_vec([true]);";
	let empty = "let a=std::num::Array::from_bool_vec([]);";
	for (owner, setup, action, built, entered) in [
		(empty, "", "", true, false),
		(one, "let alias=a;", "", true, true),
		(one, "let v=[0];", "v[0]=j;", false, false),
		(one, "let v=[];", "v.push(j);", false, false),
		(one, "", "sink(j);", false, false),
		(one, "let b=a;", "if b[j] {t+=1;}", false, false),
		(
			one,
			"let b=std::num::Array::from_bool_vec([false]);",
			"if b[j] {t+=1;}",
			false,
			false,
		),
	] {
		let src = format!(
			"fn sink(x) {{x+1}} pub fn main(_) {{{owner}{setup}
            let n=a.len() as i64;let j=0;let t=0;
            while j<n {{if a[j] {{t+=1;}}{action} j+=1;}} t}}"
		);
		let p = program(&src);
		let m = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, m).unwrap();
		let region = regions
			.iter()
			.filter_map(|(_, r)| r.as_ref().ok())
			.find(|r| {
				r.collection
					.is_some_and(|c| c.ty == Scalar::Bool && c.second.is_some())
			});
		assert_eq!(region.is_some(), built, "{src}");
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::I(0)];
		let expected = plain(&p.code, m, &args, BIG_FUEL);
		assert_eq!(native(&p.code, m, &args, BIG_FUEL), expected, "{src}");
		assert_eq!(
			region.is_some_and(|r| counters(&p.code)
				.iter()
				.any(|s| s.header == r.header && s.entries > 0)),
			entered
		);
		if entered {
			let r = region.unwrap();
			wrong_owner(r, p.code.function(m).unwrap().slots as usize);
			owner_reassigned(&p.code, m, r);
			let compiled = super::super::super::lower::compile(r, 0).unwrap();
			let clif = &compiled.listing().clif;
			assert_eq!(clif.matches("uload8.i32 ").count(), 1, "{clif}");
			assert!(
				clif.contains("select_spectre_guard")
					&& clif.contains("ushr")
					&& clif.contains("band")
			);
		}
	}
}

fn wrong_owner(region: &crate::experimental_core::region::Region, slots: usize) {
	let c = region.collection.unwrap();
	assert_eq!(c.scratch_bytes, 0);
	let mut store = store();
	let (numeric, _) = store.i64_array_for_test(1);
	let mut window = vec![Value::Unit; slots];
	for (&slot, entry) in region.slots.iter().zip(&region.entry) {
		window[slot as usize] = match entry {
			EntryClass::Guard(Scalar::I64) => Value::I64(0),
			EntryClass::Guard(Scalar::Bool) => Value::Bool(false),
			_ => Value::Unit,
		};
	}
	window[c.slot as usize] = numeric;
	let before = window.clone();
	let result = commit::enter_pair(
		region,
		&mut window,
		&mut store,
		false,
		32,
		commit::ROOM_FOR_TEST,
		|_, _, _, _| unreachable!("refused before calling native code"),
	)
	.unwrap();
	assert!(matches!(result,Err(commit::Refused::Tag{slot}) if slot==c.slot));
	assert_eq!(before, window);
}

fn owner_reassigned(
	code: &crate::experimental_core::code::Code,
	main: u32,
	region: &crate::experimental_core::region::Region,
) {
	use crate::experimental_core::code::Builder;
	let src = code.function(main).unwrap();
	let owner = region.collection.unwrap().slot;
	let read = region
		.nodes
		.iter()
		.find(|node| matches!(node.op, NodeOp::Get { .. }))
		.unwrap()
		.pc;
	// Put the write in the loop before the indexed read. An arbitrary owner
	// assignment is already refused by source lowering.
	let mut function = Function::new(src.slots, src.parameters).unwrap();
	function.arguments(&src.args).unwrap();
	for i in 0..src.len() {
		function
			.push(src.operation(i).unwrap(), src.locations[i])
			.unwrap();
	}
	function
		.patch(
			read - 1,
			Op::Literal {
				out: owner,
				value: Value::Unit,
			},
		)
		.unwrap();
	let mut builder = Builder::default();
	builder.push(function).unwrap();
	let code = builder.finish_packed_control().unwrap();
	let decisions = analyze(&code, 0).unwrap();
	assert!(decisions
		.iter()
		.any(|(h, r)| *h == region.header && r.is_err()));
	execution();
	cache::prepare(&code).unwrap();
	let args = [Arg::I(0)];
	assert_eq!(
		native(&code, 0, &args, BIG_FUEL),
		plain(&code, 0, &args, BIG_FUEL)
	);
	assert!(!counters(&code)
		.iter()
		.any(|s| s.header == region.header && s.entries > 0));
}
