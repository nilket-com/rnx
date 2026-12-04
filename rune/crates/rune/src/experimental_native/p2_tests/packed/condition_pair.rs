use super::*;
use crate::experimental_core::region::{commit, pair::Storage, EntryClass, Region, Scalar};
use crate::packed_array::Kind;

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn two_packed_condition_length() {
	run_child("packed::condition_pair::child_condition_pair");
}

#[test]
#[ignore = "native packed condition-length worker"]
fn child_condition_pair() {
	require_child();
	for bound in ["a.len()", "(a.len() as i64)"] {
		timed_shape(Some(bound));
		for (left, right, start, total, expression, retry) in [
			("[1,2]", "[3,4,5]", "0", "0", "a[j]-b[j]", false),
			("[1,2]", "[3,4,5]", "0", "0", "a[j]+b[j]-a[j]", false),
			("[1,2,3]", "[3,4]", "0", "0", "b[j]*a[j]", true),
			("[1,2]", "[3,4]", "-1", "0", "a[j]*b[j]", true),
			(
				"[1,9223372036854775807]",
				"[1,2]",
				"0",
				"0",
				"a[j]*b[j]",
				true,
			),
			(
				"[1,2]",
				"[1,1]",
				"0",
				"9223372036854775806",
				"a[j]*b[j]",
				true,
			),
		] {
			let src = format!(
				"pub fn main(_) {{
				let a=std::num::Array::from_i64_vec({left});
				let b=std::num::Array::from_i64_vec({right});
				let j={start}; let t={total};
				while j<{bound} {{t+={expression}; j+=1;}} t }}"
			);
			check_fuel(
				&src,
				if expression == "a[j]+b[j]-a[j]" { 3 } else { 2 },
				retry,
			);
		}
	}
	check_bound_order();
	check_float_edges();
	check_guard_cases();
	check_owner_overwrite_and_release("a.len()");
}

fn numeric_pair(region: &Region) -> bool {
	region.collection.is_some_and(|c| {
		c.storage == Storage::Packed
			&& c.ty != Scalar::Bool
			&& c.second.is_some_and(|slot| slot != c.slot)
	})
}

fn check_bound_order() {
	for (bound, expr) in [("a", "b[j]*a[j]"), ("b", "a[j]*b[j]")] {
		let src = format!(
			"pub fn main(_) {{
			let a=std::num::Array::from_i64_vec([1,2]);
			let b=std::num::Array::from_i64_vec([3,4,5]);
			let j=0; let t=0;
			while j<{bound}.len() {{t+={expr}; j+=1;}} t }}"
		);
		check_fuel(&src, 2, bound == "b");
		let p = program(&src);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let f = p.code.function(main).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let region = regions
			.iter()
			.filter_map(|(_, r)| r.as_ref().ok())
			.find(|r| numeric_pair(r))
			.unwrap();
		let length = region
			.nodes
			.iter()
			.find(|n| matches!(n.op, NodeOp::Length { .. }))
			.unwrap();
		let Op::Call {
			args_start,
			args_len: 1,
			..
		} = f.operation(length.pc as usize).unwrap()
		else {
			unreachable!("projected Array.len");
		};
		let c = region.collection.unwrap();
		assert_eq!(c.slot, f.args[args_start as usize]);
		assert_eq!(c.scratch_bytes, 0);
		let gets: Vec<bool> = region
			.nodes
			.iter()
			.filter_map(|n| match n.op {
				NodeOp::Get { operand, .. } => Some(operand == 1),
				_ => None,
			})
			.collect();
		assert_eq!(gets, [true, false]);
	}
}

fn check_float_edges() {
	let p = program(
		"pub fn main(x) {
		let a=std::num::Array::from_f64_vec([-1.0,x]);
		let b=std::num::Array::from_f64_vec([1.0,0.9999999999999998]);
		let t=0.0; let pass=0;
		while pass<3 {let j=0; while j<(a.len() as i64) {t+=a[j]*b[j]; j+=1;} pass+=1;} t }",
	);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	execution();
	cache::prepare(&p.code).unwrap();
	for x in [
		-0.0,
		0.0,
		f64::INFINITY,
		f64::NEG_INFINITY,
		f64::NAN,
		1.0000000000000002,
	] {
		let args = [Arg::F(x)];
		let done = plain(&p.code, main, &args, BIG_FUEL);
		for fuel in 0..=BIG_FUEL - done.fuel_left.unwrap() + 1 {
			let want = plain(&p.code, main, &args, fuel);
			hook::install(&p.code);
			let sim = invoke(&p.code, main, &args, fuel);
			hook::uninstall();
			super::super::float::compare(sim, &want, true);
			super::super::float::compare(native(&p.code, main, &args, fuel), &want, true);
		}
	}
	assert!(counters(&p.code).iter().any(|c| c.exits[0] > 0));
}

fn check_guard_cases() {
	let a = "let a=std::num::Array::from_i64_vec([1]);";
	let b = "let b=std::num::Array::from_i64_vec([2,3]);";
	let dot = "t+=a[j]*b[j];";
	for (left, right, setup, bound, body, built, entered) in [
		(a, b, "", "a", dot, true, true),
		(a, "let b=a;", "", "a", dot, true, true),
		(
			"let a=std::num::Array::from_i64_vec([]);",
			b,
			"",
			"a",
			dot,
			true,
			false,
		),
		(
			a,
			"let b=std::num::Array::from_i64_vec([]);",
			"",
			"a",
			dot,
			true,
			false,
		),
		(
			a,
			"let b=std::num::Array::from_f64_vec([1.0]);",
			"",
			"a",
			dot,
			true,
			false,
		),
		(
			a,
			b,
			"let v=[0];",
			"a",
			"t+=a[j]*b[j]; v[0]=j;",
			false,
			false,
		),
		(
			a,
			b,
			"let v=[];",
			"a",
			"t+=a[j]*b[j]; v.push(j);",
			false,
			false,
		),
		(a, b, "", "a", "t+=a[j]*b[j]; sink(j);", false, false),
		(
			a,
			b,
			"let c=std::num::Array::from_i64_vec([3]);",
			"a",
			"t+=a[j]*b[j]+c[j];",
			false,
			false,
		),
		(
			a,
			b,
			"let c=std::num::Array::from_i64_vec([3]);",
			"c",
			dot,
			false,
			false,
		),
		(a, "let b=[2,3];", "", "a", dot, false, false),
		(
			"let a=std::num::Array::from_bool_vec([true]);",
			"let b=std::num::Array::from_bool_vec([false]);",
			"",
			"a",
			"if a[j] && b[j] {t+=1;}",
			false,
			false,
		),
	] {
		let src = format!(
			"fn sink(x) {{x+1}} pub fn main(_) {{
			{left} {right} {setup} let j=0; let t=0;
			while j<{bound}.len() {{ {body} j+=1; }} t }}"
		);
		let p = program(&src);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let pair = regions
			.iter()
			.filter_map(|(_, r)| r.as_ref().ok())
			.find(|r| numeric_pair(r));
		assert_eq!(pair.is_some(), built, "{src}");
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::I(0)];
		let want = plain(&p.code, main, &args, BIG_FUEL);
		assert_eq!(native(&p.code, main, &args, BIG_FUEL), want, "{src}");
		assert_eq!(
			counters(&p.code).iter().any(|s| s.entries > 0),
			entered,
			"{src}"
		);
		if entered {
			check_runtime_refusals(pair.unwrap(), p.code.function(main).unwrap().slots as usize);
		}
	}
}

fn check_runtime_refusals(region: &Region, slots: usize) {
	let c = region.collection.unwrap();
	let mut store = store();
	let (good, _) = store.i64_array_for_test(1);
	let wrong_kind = store.packed_array_for_test(Kind::F64, &[Value::F64(1.0)]);
	let empty = store.packed_array_for_test(Kind::I64, &[]);
	for slot in [c.slot, c.second.unwrap()] {
		for invalid in [wrong_kind, empty] {
			let mut window = vec![Value::Unit; slots];
			for (&index, entry) in region.slots.iter().zip(&region.entry) {
				window[index as usize] = match entry {
					EntryClass::Guard(Scalar::I64) => Value::I64(0),
					EntryClass::Guard(Scalar::Bool) => Value::Bool(false),
					_ => Value::Unit,
				};
			}
			window[c.slot as usize] = good;
			window[c.second.unwrap() as usize] = good;
			window[slot as usize] = invalid;
			let before = window.clone();
			let outcome = commit::enter_pair(
				region,
				&mut window,
				&mut store,
				false,
				32,
				commit::ROOM_FOR_TEST,
				|_, _, _, _| unreachable!("entry must refuse before spending native fuel"),
			)
			.unwrap();
			assert!(matches!(outcome, Err(commit::Refused::Tag { slot: bad }) if bad == slot));
			assert_eq!(window, before);
		}
	}
}
