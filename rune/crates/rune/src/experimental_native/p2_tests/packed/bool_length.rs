use super::*;
use crate::experimental_core::region::{commit, simulate, EntryClass, Region, Scalar, Status};
use crate::experimental_core::value::Type;
use crate::experimental_native::{boundary::NativeRegion, lower};

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn boolean_vector_condition_length() {
	run_child("packed::bool_length::child_bool_length");
}

#[test]
#[ignore = "native Boolean condition-length worker"]
fn child_bool_length() {
	require_child();
	let src = "pub fn main(_) {
		let a=[true,false,true]; let t=0; let j=0;
		while j<a.len() {if a[j] {t+=1;} j+=1;} t
	}";
	let p = program(src);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let mut regions = analyze(&p.code, main).unwrap();
	let region = regions
		.iter_mut()
		.filter_map(|(_, r)| r.as_mut().ok())
		.find(|r| {
			r.nodes
				.iter()
				.any(|n| matches!(n.op, NodeOp::Length { .. }))
		})
		.unwrap_or_else(|| {
			std::panic!("missing Boolean length region");
		});
	check_mixed_exit(region, p.code.function(main).unwrap().slots as usize);
	check_snapshot_budget(region, p.code.function(main).unwrap().slots as usize);
	check_fuel(src, false);
	check_fuel(
		"pub fn main(_) { let a=[true,false,true]; let t=0; let pass=0;
		while pass<3 {let j=0; while j<a.len() {if a[j] {t+=1;} j+=1;} pass+=1;} t }",
		false,
	);
	for (start, total, body, fault) in [
		("0", "0", "if a[j] { t+=2; } else { t+=1; } j+=1;", false),
		("0", "0", "if a[j+1] {t+=1;} j+=1;", true),
		("-1", "0", "if a[j] {t+=1;} j+=1;", true),
		("0", "9223372036854775806", "if a[j] {t+=1;} j+=1;", true),
		("1", "0", "if a[j] {t+=1;} j+=9223372036854775807;", true),
		("2", "0", "if a[j] {t+=1;} j+=9223372036854775807;", true),
	] {
		let src = format!(
			"pub fn main(_) {{let a=[true,true,false]; let t={total}; let j={start};
			while j<a.len() {{ {body} }} t }}"
		);
		check_fuel(&src, fault);
	}
	check_guards();
}

fn check_mixed_exit(region: &Region, slots: usize) {
	let (local, copy_pc) = region
		.nodes
		.iter()
		.find_map(|node| match node.op {
			NodeOp::Length { out } => Some((out as usize, node.pc - 1)),
			_ => None,
		})
		.unwrap();
	let slot = region.slots[local] as usize;
	let owner = region.collection.unwrap().slot as usize;
	let pair = region
		.exits
		.iter()
		.enumerate()
		.find_map(|(i, scalar)| {
			let raw = region.exits.get(i + 1)?;
			(scalar.status == Status::Fuel
				&& scalar.pc == copy_pc
				&& scalar.length.is_none()
				&& raw.status == scalar.status
				&& raw.pc == scalar.pc
				&& raw.length == Some(local as u8))
			.then_some((i as u32, i as u32 + 1, scalar.pc))
		})
		.expect("two Fuel exits with the same pc");
	let loaded = NativeRegion::load(&lower::compile(region, 0).unwrap()).unwrap();
	let mut store = store();
	for (bit, expected, exit) in [
		(true, Value::I64(1), pair.0),
		(false, Value::U64(1), pair.1),
	] {
		let array = store.list(Type::Vec, &[Value::Bool(bit)]).unwrap();
		let mut initial = vec![Value::Unit; slots];
		for (&slot, entry) in region.slots.iter().zip(&region.entry) {
			initial[slot as usize] = match entry {
				EntryClass::Guard(Scalar::I64) => Value::I64(0),
				EntryClass::Guard(Scalar::Bool) => Value::Bool(false),
				_ => Value::Unit,
			};
		}
		initial[owner] = array;
		initial[slot] = Value::U64(73);
		let mut saw = false;
		for fuel in 0..32 {
			let mut window = initial.clone();
			let mut exit_id = None;
			let outcome = commit::enter_collection(
				region,
				&mut window,
				&mut store,
				false,
				fuel,
				commit::ROOM_FOR_TEST,
				|r, buf, record, snapshot, len| {
					let mut sim_buf = buf.to_vec();
					let mut sim_record = *record;
					let mut sim_snapshot = snapshot.to_vec();
					let sim = simulate::simulate_collection(
						r,
						&mut sim_buf,
						&mut sim_record,
						&mut sim_snapshot,
						len,
					);
					let status = loaded.call_collection(buf, record, snapshot, len).unwrap();
					assert_eq!(
						(status, *record, buf, snapshot),
						(sim, sim_record, &mut sim_buf[..], &mut sim_snapshot[..])
					);
					exit_id = Some(record.exit);
					status
				},
			)
			.unwrap()
			.unwrap();
			if fuel == 0 {
				assert_eq!(outcome.status, Status::Fuel);
				assert_eq!(window, initial);
			}
			if matches!(exit_id, Some(id) if id == pair.0 || id == pair.1)
				&& window[slot] != initial[slot]
			{
				assert_eq!(
					(outcome.status, outcome.pc),
					(Status::Fuel, pair.2 as usize)
				);
				assert_eq!(exit_id, Some(exit));
				assert_eq!(window[slot], expected);
				saw = true;
			}
		}
		assert!(saw, "did not reach the mixed join after {bit}");
		store.release(array).unwrap();
	}
}

fn check_fuel(src: &str, fault: bool) {
	let p = program(src);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	execution();
	cache::prepare(&p.code).unwrap();
	let args = [Arg::I(0)];
	let done = plain(&p.code, main, &args, BIG_FUEL);
	assert_eq!(
		matches!(done.outcome, Outcome::Failure { .. }),
		fault,
		"{src}"
	);
	for fuel in 0..=BIG_FUEL - done.fuel_left.unwrap() + 1 {
		let want = plain(&p.code, main, &args, fuel);
		hook::install(&p.code);
		let sim = invoke(&p.code, main, &args, fuel);
		hook::uninstall();
		assert_eq!(sim, want, "sim {src} {fuel}");
		assert_eq!(
			native(&p.code, main, &args, fuel),
			want,
			"native {src} {fuel}"
		);
	}
	assert!(counters(&p.code)
		.iter()
		.any(|c| c.exits[if fault { 2 } else { 0 }] > 0));
}

fn check_guards() {
	let read = "if a[j] { t+=1; }";
	for (setup, body, built, entered) in [
		("let a=[];", read, true, true),
		("let a=[true,1];", read, true, false),
		("let a=[1,2];", read, true, false),
		("let a=[true,false]; let alias=a;", read, true, true),
		(
			"let a=[true]; let b=[false];",
			"if a[j] {t+=1;} a=b;",
			false,
			false,
		),
		(
			"let a=[true]; let v=[0];",
			"if a[j] {t+=1;} v[0]=j;",
			false,
			false,
		),
		(
			"let a=[true]; let v=[];",
			"if a[j] {t+=1;} v.push(j);",
			false,
			false,
		),
		("let a=[true];", "if a[j] {t+=1;} sink(j);", false, false),
		(
			"let a=[true]; let b=[false];",
			"if a[j] {t+=1;} if b[j] {t+=1;}",
			false,
			false,
		),
	] {
		let src = format!(
			"fn sink(x) {{x+1}} pub fn main(_) {{
			{setup} let t=0; let j=0; while j<a.len() {{ {body} j+=1; }} t }}"
		);
		let p = program(&src);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		assert_eq!(
			regions.iter().any(|(_, answer)| answer.is_ok()),
			built,
			"{src}"
		);
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::I(0)];
		let want = plain(&p.code, main, &args, BIG_FUEL);
		assert_eq!(native(&p.code, main, &args, BIG_FUEL), want, "{src}");
		assert_eq!(
			counters(&p.code).iter().any(|c| c.entries > 0),
			entered,
			"{src}"
		);
	}
}

fn check_snapshot_budget(region: &mut Region, slots: usize) {
	// Limit this region to one scratch cell while supplying four elements.
	let mut store = store();
	let mut initial = vec![Value::Unit; slots];
	for (&slot, entry) in region.slots.iter().zip(&region.entry) {
		initial[slot as usize] = match entry {
			EntryClass::Guard(Scalar::I64) => Value::I64(0),
			EntryClass::Guard(Scalar::Bool) => Value::Bool(false),
			_ => Value::Unit,
		};
	}
	let owner = region.collection.unwrap().slot;
	let array = store.list(Type::Vec, &[Value::Bool(true); 4]).unwrap();
	initial[owner as usize] = array;
	region.collection.as_mut().unwrap().scratch_bytes = core::mem::size_of::<i64>();
	let mut window = initial.clone();
	let result = commit::enter_collection(
		region,
		&mut window,
		&mut store,
		false,
		32,
		commit::ROOM_FOR_TEST,
		|_, _, _, _, _| unreachable!("over-budget snapshot must refuse before entry"),
	)
	.unwrap();
	assert!(matches!(result, Err(commit::Refused::Tag { slot }) if slot == owner));
	assert_eq!(window, initial);
}
