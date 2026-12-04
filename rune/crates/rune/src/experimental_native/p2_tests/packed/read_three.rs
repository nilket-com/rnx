use super::*;
use crate::experimental_core::region::{
	abi::ExitRecord, commit, pair::Operand, EntryClass, Region, Scalar,
};
use crate::experimental_native::{audit, boundary::NativeRegion, lower};
use crate::packed_array::{Kind, NumericSlice};

const BODY: &str = "if s[j] < 50 { let a=x[j]; let b=y[j]; total += a*b + 0.5*a - b; count += 1; }";
const BRANCHLESS_INPUTS: &str = "let a=x[j]; let b=y[j]; if s[j]<50 { total += a*b; count+=1; }";
const X_FIRST: &str = "let a=x[j]; if s[j]<50 { let b=y[j]; total += a*b; count+=1; }";

fn source(s: &str, x: &str, y: &str, body: &str) -> String {
	let y = if y == "alias" {
		String::from("x")
	} else {
		format!("std::num::Array::from_f64_vec({y})")
	};
	format!(
		"pub fn main(n) {{
		let s=std::num::Array::from_i64_vec({s});
		let x=std::num::Array::from_f64_vec({x});
		let y={y};
		let total=7.25; let count=1; let j=0;
		while j<n {{ {body} j+=1; }}
		(count,total)
	}}"
	)
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_three_read() {
	run_child("packed::read_three::child_packed_three_read");
}

#[test]
#[ignore = "mixed packed read native worker"]
fn child_packed_three_read() {
	require_child();
	for (s, x, y, body, kinds, n, fault) in [
		(
			"[1,99,2]",
			"[2.0,-4.0,5.0]",
			"[6.0,7.0,8.0]",
			BODY,
			0,
			3,
			false,
		),
		("[1,99]", "[2.0]", "[3.0,4.0,9.0]", BODY, 0, 2, false),
		("[1,2]", "[2.0]", "[3.0,4.0,9.0]", BODY, 0, 2, true),
		("[1,2]", "[2.0,9.0,7.0]", "[3.0]", BODY, 0, 2, true),
		("[1]", "[2.0,9.0,7.0]", "[3.0,4.0]", BODY, 0, 2, true),
		("[99,99]", "[2.0]", "[3.0]", BODY, 0, 2, false),
		("[1,2]", "[2.0,9.0]", "alias", BODY, 0, 2, false),
		("[1]", "[2.0]", "[3.0]", X_FIRST, 1, 1, false),
		("[1]", "[2.0]", "[3.0]", BRANCHLESS_INPUTS, 2, 1, false),
	] {
		let src = source(s, x, y, body);
		let p = program(&src);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let region = regions
			.iter()
			.find_map(|(_, r)| r.as_ref().ok().filter(|r| r.reads_three().is_some()))
			.unwrap_or_else(|| {
				std::panic!(
					"{src}: {:?}",
					regions
						.iter()
						.map(|(_, r)| r.as_ref().err())
						.collect::<Vec<_>>()
				)
			});
		let mut expected_kinds = [Scalar::F64; 3];
		expected_kinds[kinds] = Scalar::I64;
		assert_eq!(region.reads_three().unwrap().kinds, expected_kinds);
		assert_eq!(region.collection.unwrap().scratch_bytes, 0);
		let reads: Vec<_> = region
			.nodes
			.iter()
			.filter_map(|node| match node.op {
				NodeOp::Get { operand, ty, .. } => Some((operand, ty)),
				_ => None,
			})
			.collect();
		assert_eq!(
			reads.as_slice(),
			[
				(0, expected_kinds[0]),
				(1, expected_kinds[1]),
				(2, expected_kinds[2])
			]
		);
		fuel_sweep(&p.code, main, n, fault);
	}
	let p = program(&source("[1,2]", "[2.0,3.0]", "[3.0,4.0]", BODY));
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let region = regions
		.iter()
		.find_map(|(_, r)| r.as_ref().ok().filter(|r| r.reads_three().is_some()))
		.unwrap();
	audit_plants(region);
	refused_views(region);
	refused_shapes();
}

fn fuel_sweep(code: &Code, main: u32, n: i64, fault: bool) {
	execution();
	let args = [Arg::I(n)];
	let done = plain(code, main, &args, BIG_FUEL);
	let end = BIG_FUEL - done.fuel_left.unwrap();
	let loaded = hook::install_native(code, None);
	assert_eq!(loaded.loaded, 1, "{loaded:?}");
	let mut exits = [0; 3];
	for fuel in 0..=end + 1 {
		hook::set_mode(Mode::Off);
		let checked = invoke(code, main, &args, fuel);
		hook::set_mode(Mode::Simulate);
		assert_eq!(
			invoke(code, main, &args, fuel),
			checked,
			"simulator fuel {fuel}"
		);
		hook::set_mode(Mode::Native);
		assert_eq!(
			invoke(code, main, &args, fuel),
			checked,
			"native fuel {fuel}"
		);
		let stats = hook::take_stats().unwrap();
		exits[0] += stats.native_continue;
		exits[1] += stats.native_fuel;
		exits[2] += stats.native_retry;
	}
	hook::uninstall();
	assert!(exits[1] > 0);
	assert_eq!(exits[2] > 0, fault, "{exits:?}");
	assert_eq!(exits[0] > 0, !fault, "{exits:?}");
	assert_eq!(native(code, main, &args, BIG_FUEL), done);
	let rows = counters(code);
	assert!(
		rows.iter().any(|r| r.exits[if fault { 2 } else { 0 }] > 0),
		"{rows:?}"
	);
}

fn refused_shapes() {
	for src in [
		source(
			"[1,2]",
			"[2.0,3.0]",
			"[3.0,4.0]",
			"if s[j]<50 {total += x[j]*y[j]; let z=x; total+=z[j]; }",
		),
		source(
			"[1,2]",
			"[2.0,3.0]",
			"[3.0,4.0]",
			"if s[j]<50 {total += x[j]*y[j]; count += y.len() as i64; }",
		),
		source(
			"[1,2]",
			"[2.0,3.0]",
			"[3.0,4.0]",
			"if s[j]<50 {x[j]=x[j]+y[j]; total += x[j];}",
		),
		"pub fn main(n) { let a=std::num::Array::from_i64_vec([1,2]);
		let b=std::num::Array::from_i64_vec([3,4]); let c=std::num::Array::from_i64_vec([5,6]);
		let j=0; let total=1; while j<n {total+=a[j]+b[j]+c[j];j+=1;} total }".into(),
		"pub fn main(n) { let a=std::num::Array::from_i64_vec([1,2]); let b=std::num::Array::from_f64_vec([3.0,4.0]);
		let c=std::num::Array::from_f64_vec([5.0,6.0]); let d=std::num::Array::from_f64_vec([7.0,8.0]);
		let j=0; let total=1.0; while j<n {if a[j]<50 {total += b[j]+c[j]+d[j];} j+=1;} total }".into(),
	] {
		let p = program(&src);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		assert!(regions.iter().all(|(_, r)| !r.as_ref().is_ok_and(|r| r.reads_three().is_some())), "{src}");
		execution();
		let args = [Arg::I(2)];
		assert_eq!(native(&p.code, main, &args, BIG_FUEL), plain(&p.code, main, &args, BIG_FUEL), "{src}");
	}
}

fn refused_views(region: &Region) {
	let mut store = store();
	let [predicate, good, stale, empty] = [
		store.packed_array_for_test(Kind::I64, &[Value::I64(1)]),
		store.packed_array_for_test(Kind::F64, &[Value::F64(3.0)]),
		store.packed_array_for_test(Kind::F64, &[Value::F64(6.0)]),
		store.packed_array_for_test(Kind::F64, &[]),
	];
	store.root_release(store.export(stale)).unwrap();
	let c = region.collection.unwrap();
	let [s, x, y] = [c.slot, c.second.unwrap(), c.read_three().unwrap().slot].map(|s| s as usize);
	let mut window = vec![
		Value::Unit;
		1 + region
			.slots
			.iter()
			.copied()
			.max()
			.unwrap()
			.max(y as u32)
			.max(x as u32)
			.max(s as u32) as usize
	];
	for (&slot, entry) in region.slots.iter().zip(&region.entry) {
		window[slot as usize] = match entry {
			EntryClass::Guard(Scalar::I64) => Value::I64(1),
			EntryClass::Guard(Scalar::F64) => Value::F64(7.25),
			EntryClass::Guard(Scalar::Bool) => Value::Bool(false),
			_ => Value::Unit,
		};
	}
	window[s] = predicate;
	window[x] = good;
	for (value, cancelled, expected) in [
		(good, true, commit::Refused::Cancel),
		(Value::Unit, false, commit::Refused::Tag { slot: y as u32 }),
		(stale, false, commit::Refused::Tag { slot: y as u32 }),
		(empty, false, commit::Refused::Tag { slot: y as u32 }),
		(predicate, false, commit::Refused::Tag { slot: y as u32 }),
	] {
		window[y] = value;
		let before = window.clone();
		let result = commit::enter_three(
			region,
			&mut window,
			&mut store,
			cancelled,
			100,
			commit::ROOM_FOR_TEST,
			|_, _, _, _| std::panic!("a refused view reached native code"),
		)
		.unwrap();
		assert_eq!(result.err(), Some(expected));
		assert_eq!(window, before);
	}
}

fn audit_plants(region: &Region) {
	use cranelift_codegen::cursor::{Cursor, FuncCursor};
	use cranelift_codegen::ir::{
		condcodes::IntCC, types, InstBuilder, InstructionData, MemFlagsData,
	};
	let isa = lower::shared_isa().unwrap();
	let map = audit::AccessMap::of(region);
	let original = lower::build(region, &isa).unwrap();
	audit::ir(&original, &map).unwrap();
	let entry = original.layout.entry_block().unwrap();
	let [_, _, a, an, b, bn, c, cn] = original.dfg.block_params(entry) else {
		std::panic!("three-read signature");
	};
	let operands = [(*a, *an), (*b, *bn), (*c, *cn)];
	for (i, (base, len)) in operands.into_iter().enumerate() {
		let (load, index) = original
			.layout
			.blocks()
			.find_map(|block| {
				original.layout.block_insts(block).find_map(|inst| {
					let InstructionData::Load { arg, .. } = original.dfg.insts[inst] else {
						return None;
					};
					let add = original.dfg.value_def(arg).inst()?;
					let args = original.dfg.inst_args(add);
					let scaled = if args.first() == Some(&base) {
						*args.get(1)?
					} else {
						return None;
					};
					let shift = original.dfg.value_def(scaled).inst()?;
					let clamped = *original.dfg.inst_args(shift).first()?;
					let select = original.dfg.value_def(clamped).inst()?;
					Some((inst, *original.dfg.inst_args(select).get(1)?))
				})
			})
			.unwrap();
		for (j, (_, bound)) in operands.into_iter().enumerate() {
			if i == j {
				continue;
			}
			let mut f = original.clone();
			let mut cursor = FuncCursor::new(&mut f);
			cursor.goto_inst(load);
			let guard = cursor.ins().icmp(IntCC::UnsignedLessThan, index, bound);
			let zero = cursor.ins().iconst(types::I64, 0);
			let clamped = cursor.ins().select_spectre_guard(guard, index, zero);
			let shift = cursor.ins().ishl_imm_s(clamped, 3);
			let addr = cursor.ins().iadd(base, shift);
			let InstructionData::Load { arg, .. } = &mut f.dfg.insts[load] else {
				unreachable!()
			};
			*arg = addr;
			assert!(matches!(
				audit::ir(&f, &map),
				Err(audit::Finding::Memory(_))
			));
		}
		for plant in 0..3 {
			let mut f = original.clone();
			let InstructionData::Load {
				arg: original_addr, ..
			} = f.dfg.insts[load]
			else {
				unreachable!()
			};
			let mut cursor = FuncCursor::new(&mut f);
			cursor.goto_inst(load);
			match plant {
				0 => {
					let shift = cursor.ins().ishl_imm_s(index, 3);
					let unchecked = cursor.ins().iadd(base, shift);
					let InstructionData::Load { arg, .. } = &mut f.dfg.insts[load] else {
						unreachable!()
					};
					*arg = unchecked;
				}
				1 => {
					let InstructionData::Load { offset, .. } = &mut f.dfg.insts[load] else {
						unreachable!()
					};
					*offset = cranelift_codegen::ir::immediates::Offset32::new(8);
				}
				_ => {
					cursor
						.ins()
						.store(MemFlagsData::trusted(), len, original_addr, 0);
				}
			}
			assert!(matches!(
				audit::ir(&f, &map),
				Err(audit::Finding::Memory(_))
			));
		}
	}
	let mut arity = original.clone();
	arity.signature.params.pop();
	assert!(matches!(
		audit::ir(&arity, &map),
		Err(audit::Finding::Memory(_))
	));
	let compiled = lower::compile(region, 0).unwrap();
	let entry = NativeRegion::load(&compiled).unwrap();
	let mut slots = vec![0; compiled.cells()];
	let mut record = ExitRecord::new(10);
	let inputs = [Operand::Packed(NumericSlice::F64(&[1.0])); 2];
	assert!(entry.call_pair(&mut slots, &mut record, inputs).is_none());
	assert!(entry
		.call_write_pair(&mut slots, &mut record, &mut [2.0], &[3.0])
		.is_none());
	assert!(entry
		.call_collection(&mut slots, &mut record, &mut [0], 1)
		.is_none());
	assert_eq!(entry.call(&mut slots, &mut record), Some(0));
	for source in [
		concat!(
			"pub fn main(n) { let x = std::num::Array::from_f64_vec([2.0]); ",
			"let y = std::num::Array::from_f64_vec([3.0]); let j = 0; let total = 0.0; ",
			"while j < n { total += x[j] * y[j]; j += 1; } total }",
		),
		concat!(
			"pub fn main(n) { let x = std::num::Array::from_f64_vec([2.0]); ",
			"let y = std::num::Array::from_f64_vec([3.0]); let j = 0; ",
			"while j < n { y[j] = y[j] + 0.5 * x[j]; j += 1; } 0 }",
		),
	] {
		let p = program(source);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let rs = analyze(&p.code, main).unwrap();
		let pair = rs
			.iter()
			.find_map(|(_, r)| {
				r.as_ref()
					.ok()
					.filter(|r| r.collection.is_some_and(|c| c.second.is_some()))
			})
			.expect("existing packed mode");
		assert!(audit::ir(&original, &audit::AccessMap::of(pair)).is_err());
		assert!(audit::ir(&lower::build(pair, &isa).unwrap(), &map).is_err());
		let compiled = lower::compile(pair, 0).unwrap();
		let native = NativeRegion::load(&compiled).unwrap();
		let packed = [
			NumericSlice::I64(&[1]),
			NumericSlice::F64(&[2.0]),
			NumericSlice::F64(&[3.0]),
		];
		assert!(native
			.call_three(&mut vec![0; compiled.cells()], &mut record, packed)
			.is_none());
	}
}

/// Reports which native region completed the work in a frozen Crumble file.
#[test]
#[ignore = "external driver supplies an exact frozen Crumble source"]
fn child_three_read_crumble() {
	require_child();
	use crate::experimental_core::heap::{Limits, Store};
	use crate::experimental_core::region::Status;

	let source =
		std::fs::read_to_string(std::env::var_os("RNX_THREE_READ_SOURCE").unwrap()).unwrap();
	let p = program(&source);
	let f_index = p.function(Hash::type_hash(["main"])).unwrap();
	let f = p.code.function(f_index).unwrap();
	let count: usize = source
		.lines()
		.find_map(|line| {
			line.trim()
				.strip_prefix("while pass < ")?
				.strip_suffix(" {")?
				.parse()
				.ok()
		})
		.unwrap();
	let outer_line = source
		.lines()
		.position(|line| line.contains("while pass <"))
		.unwrap();
	let inner_line = source
		.lines()
		.position(|line| line.contains("while j < n"))
		.unwrap();
	let line_at = |pc: u32| {
		let start = f.locations[pc as usize].start as usize;
		source.as_bytes()[..start]
			.iter()
			.filter(|&&byte| byte == b'\n')
			.count()
	};
	let regions = analyze(&p.code, f_index).unwrap();
	execution();
	let mut store = Store::new(Limits {
		entries: 256,
		bytes: 4usize << 30,
	})
	.unwrap();
	let arg = store.root_i64(0);
	let mut executor = Executor::new().unwrap();
	executor.set_native_enabled(true);
	executor.test_output = Some(Vec::new());
	let result = executor
		.invoke_code(&p.code, &mut store, f_index, &[&arg], (1usize << 40) - 1)
		.unwrap();
	store.root_release(result).unwrap();
	assert!(executor.is_idle());
	let output = String::from_utf8(executor.test_output.take().unwrap()).unwrap();
	let rows = counters(&p.code);
	let mut completed_passes = 0;
	for row in rows
		.iter()
		.filter(|row| row.function == f_index && row.entries != 0)
	{
		let (start, passes, boundary_line) = match line_at(row.header) {
			line if line == inner_line => ("inner", 1, inner_line),
			line if line == outer_line => ("outer", count, outer_line),
			_ => continue,
		};
		let region = regions
			.iter()
			.find_map(|(header, r)| (*header == row.header).then(|| r.as_ref().ok()).flatten())
			.expect("the executed region has an analysis descriptor");
		assert!(
			region.reads_three().is_some(),
			"work entry must be the three-read entry"
		);
		assert!(region
			.nodes
			.iter()
			.any(|node| line_at(node.pc) == inner_line));
		assert!(region
			.exits
			.iter()
			.filter(|exit| exit.status == Status::Continue)
			.all(|exit| line_at(exit.pc) > boundary_line));
		assert_eq!(row.exits, [row.entries, 0, 0, 0]);
		assert!(row.refused_tag == 0 && row.refused_store == 0);
		completed_passes += passes as u64 * row.entries;
		std::println!(
			"CHUNK region={start} header={} entries={} exits={:?}",
			row.header,
			row.entries,
			row.exits
		);
	}
	let element = source.contains("if sel1(s[j], t)");
	if !element {
		assert_eq!(completed_passes, count as u64);
	}
	std::println!(
		"CRUMBLE passes={count} native_completed={completed_passes} output={}",
		output.trim()
	);
}
