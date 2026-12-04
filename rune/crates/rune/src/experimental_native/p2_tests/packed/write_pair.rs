use super::*;

const SOURCE: &str = r#"
pub fn main(n) {
	let y = std::num::Array::from_f64_vec([11.0, -0.0, 9.0, 99.0]);
	let x = std::num::Array::from_f64_vec([2.0, -0.0, -4.0, 3.0, 4.0]);
	let pass = 0;
	while pass < 2 {
		let j = 0;
		while j < n {
			y[j] = y[j] + 0.5 * x[j];
			j += 1;
		}
		pass += 1;
	}
	let i = 0;
	let total = 0.0;
	while i < n {
		total += y[i];
		i += 1;
	}
	total
}
"#;

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_write_pair() {
	run_child("packed::write_pair::child_packed_write_pair");
}

#[test]
#[ignore = "native packed write-pair worker"]
fn child_packed_write_pair() {
	require_child();
	let p = program(SOURCE);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let write = regions
		.iter()
		.find_map(|(_, result)| result.as_ref().ok().filter(|region| region.writes_pair()))
		.unwrap_or_else(|| {
			std::panic!(
				"write analysis: {:?}",
				regions
					.iter()
					.map(|(pc, r)| (pc, r.as_ref().err()))
					.collect::<std::vec::Vec<_>>()
			)
		});
	let compiled = crate::experimental_native::lower::compile(write, 0).unwrap();
	assert!(compiled.listing().optimized.contains("fmul"));
	assert!(compiled.listing().optimized.contains("fadd"));
	execution();
	let args = [Arg::I(3)];
	let expect = plain(&p.code, main, &args, BIG_FUEL);
	let observed = native(&p.code, main, &args, BIG_FUEL);
	assert_eq!(observed, expect);
	let counters = counters(&p.code);
	assert_eq!(
		counters
			.iter()
			.find(|row| row.header == write.header)
			.unwrap()
			.entries,
		2,
		"{counters:?}"
	);
	assert!(
		counters
			.iter()
			.any(|row| row.header != write.header && row.entries == 1),
		"{counters:?}"
	);
	audit_controls(write);
	refusal_sources();
	guard_controls(p.code.function(main).unwrap(), write);
	fuel_and_exit_controls();
}

use crate::experimental_core::{
	code::{axpy_fixture_code, Builder, Code},
	execute::Executor,
	heap::Store,
	region::{
		abi::ExitRecord,
		commit::{self, Refused, ROOM_FOR_TEST},
		simulate, Region,
	},
	value::Value,
};
use crate::experimental_native::{audit, boundary::NativeRegion, lower};
use crate::packed_array::{Kind, NumericSlice};

fn arrays(store: &mut Store, y0: &[f64], x0: &[f64]) -> [Value; 2] {
	let values = |data: &[f64]| data.iter().copied().map(Value::F64).collect::<Vec<_>>();
	[y0, x0].map(|data| store.packed_array_for_test(Kind::F64, &values(data)))
}

fn scalars(store: &Store, value: Value) -> &[f64] {
	let Some(NumericSlice::F64(values)) = store.numeric_array(value) else {
		std::panic!("expected packed F64");
	};
	values
}

fn add_test_charge(f: &Function, store_pc: u32) -> Code {
	let mut fixture = Function::new(f.slots, f.parameters).unwrap();
	fixture.arguments(&f.args).unwrap();
	for pc in 0..f.len() {
		fixture
			.push(f.operation(pc).unwrap(), f.locations[pc])
			.unwrap();
		if matches!(pc as u32, p if p == store_pc || p == store_pc + 1) {
			fixture.charge_for_axpy_test(pc as u32).unwrap();
		}
	}
	let mut builder = Builder::default();
	builder.push(fixture).unwrap();
	builder.finish_packed_control().unwrap()
}

fn store_pc(region: &Region) -> u32 {
	region
		.nodes
		.iter()
		.find(|n| matches!(n.op, NodeOp::Set { .. }))
		.unwrap()
		.pc
}

fn window_for(f: &Function, region: &Region, y: Value, x: Value, n: i64) -> Vec<Value> {
	use crate::experimental_core::region::CollectionAccess;
	let c = region.collection.unwrap();
	let CollectionAccess::WritePair(proof) = c.access else {
		std::panic!("expected write-pair admission");
	};
	let mut window = vec![Value::Unit; f.slots as usize];
	window[c.slot as usize] = y;
	window[c.second.unwrap() as usize] = x;
	window[proof.index as usize] = Value::I64(0);
	window[proof.limit as usize] = Value::I64(n);
	window
}

fn observed_checked(
	code: &Code,
	fuel: usize,
	destination: &[f64],
	source: &[f64],
	limit: i64,
) -> (Vec<f64>, Option<u32>, usize) {
	let mut store = super::super::store();
	let [y, x] = arrays(&mut store, destination, source);
	let (y, x) = (store.export(y), store.export(x));
	let alias = store.root_retain(&y).unwrap();
	let n = store.root_i64(limit);
	let mut executor = Executor::new().unwrap();
	executor.set_native_enabled(false);
	hook::take_final_fuel();
	// The first setup bytecode precedes the region and costs one.
	let run = executor.invoke_code(code, &mut store, 0, &[&y, &x, &n], fuel + 1);
	let (stop, remaining) = match run {
		Ok(returned) => {
			store.root_release(returned).unwrap();
			(None, hook::take_final_fuel().unwrap())
		}
		Err(failure) => {
			assert_eq!(failure.error.kind, ErrorKind::FuelExhausted);
			assert!(failure.cleanup_error.is_none());
			(
				Some(failure.error.location.unwrap().start),
				failure.remaining_work.unwrap(),
			)
		}
	};
	assert!(executor.is_idle());
	let result = scalars(&store, store.import(&alias).unwrap()).to_vec();
	assert_bits(scalars(&store, store.import(&x).unwrap()), source);
	(result, stop, remaining)
}

fn assert_bits(actual: &[f64], expected: &[f64]) {
	assert_eq!(actual.len(), expected.len());
	for (&a, &b) in actual.iter().zip(expected) {
		if b.is_nan() {
			assert!(a.is_nan());
		} else {
			assert_eq!(a.to_bits(), b.to_bits());
		}
	}
}

fn fuel_and_exit_controls() {
	const COEFFICIENT: f64 = 1.0000000000000002;
	let program_source = SOURCE.replace("0.5 *", "1.0000000000000002 *");
	let p = program(&program_source);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let f = p.code.function(main).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let write = regions
		.iter()
		.find_map(|(_, result)| result.as_ref().ok().filter(|r| r.writes_pair()))
		.unwrap();
	let extra = add_test_charge(f, store_pc(write));
	let y0 = [-1.0, -0.0, 0.0, f64::INFINITY, 801.0];
	let x0 = [
		0.9999999999999998,
		-0.0,
		f64::NAN,
		f64::NEG_INFINITY,
		6.0,
		8.0,
	];
	assert_ne!(
		COEFFICIENT.mul_add(x0[0], y0[0]).to_bits(),
		0.0f64.to_bits()
	);

	for (has_extra, code, main) in [(false, &p.code, main), (true, &extra, 0)] {
		let (checked_code, checked_pcs) = axpy_fixture_code(has_extra, COEFFICIENT);
		let f = code.function(main).unwrap();
		let rs = analyze(code, main).unwrap();
		let r = rs
			.iter()
			.find_map(|(_, result)| result.as_ref().ok().filter(|r| r.writes_pair()))
			.unwrap();
		let code = lower::compile(r, 0).unwrap();
		let native = NativeRegion::load(&code).unwrap();
		let put = store_pc(r);
		let len = 4usize;
		let iteration = 2 + usize::from(has_extra);
		for fuel in 0..=iteration * len + 2 {
			let (expected, pc, remaining) =
				observed_checked(&checked_code, fuel, &y0, &x0, len as i64);
			let mut observed = None;
			for simulation in [false, true] {
				let mut store = super::super::store();
				let [y, x] = arrays(&mut store, &y0, &x0);
				let alias = store.root_retain(&store.export(y)).unwrap();
				let used = store.native_snapshot_room();
				let mut window = window_for(f, r, y, x, len as i64);
				let mut raw_record = None;
				let result = commit::enter_write_pair(
					r,
					&mut window,
					&mut store,
					false,
					fuel,
					ROOM_FOR_TEST,
					|region, frame, record, staged, src| {
						let status = if simulation {
							simulate::simulate_write_pair(region, frame, record, staged, src)
						} else {
							native.call_write_pair(frame, record, staged, src).unwrap()
						};
						raw_record = Some((*record, frame.to_vec(), status));
						status
					},
				)
				.unwrap()
				.unwrap();
				assert_eq!(result.fuel, remaining);
				assert_eq!(
					result.status == crate::experimental_core::region::Status::Fuel,
					pc.is_some()
				);
				if let Some(original_pc) = pc {
					let translated = match original_pc {
						pc if pc == checked_pcs[0] => r.header,
						pc if pc == checked_pcs[1] => put,
						pc if pc == checked_pcs[2] => put + 1,
						_ => std::panic!("unexpected checked region stop {original_pc}"),
					};
					assert_eq!(result.pc as u32, translated);
				}
				assert_bits(scalars(&store, store.import(&alias).unwrap()), &expected);
				assert_bits(scalars(&store, x), &x0);
				assert_eq!(store.native_snapshot_room(), used);
				if !simulation {
					observed = Some((result, window, raw_record));
				} else {
					let (native_exit, native_window, native_raw) = observed.take().unwrap();
					assert_eq!(result, native_exit);
					// The NaN class is the floating-point contract, including scratch cells.
					let (native_record, nv, native_status) = native_raw.unwrap();
					let (record, sv, status) = raw_record.unwrap();
					assert_eq!((record, status), (native_record, native_status));
					for (i, (a, b)) in nv.into_iter().zip(sv).enumerate() {
						if r.exits[record.exit as usize].floats & (1 << i) != 0 {
							assert_bits(&[f64::from_bits(a as u64)], &[f64::from_bits(b as u64)]);
						} else {
							assert_eq!(a, b);
						}
					}
					for (a, b) in window.into_iter().zip(native_window) {
						match (a, b) {
							(Value::F64(a), Value::F64(b)) => assert_bits(&[a], &[b]),
							(a, b) => assert_eq!(a, b),
						}
					}
				}
			}
		}
		malformed_exit_controls(f, r, &native, iteration);
	}
}

fn malformed_exit_controls(f: &Function, r: &Region, native: &NativeRegion, fuel: usize) {
	use crate::experimental_core::region::CollectionAccess;
	let CollectionAccess::WritePair(proof) = r.collection.unwrap().access else {
		unreachable!()
	};
	let index = r.slots.binary_search(&proof.index).unwrap();
	let y0 = [4.0, 5.0, 6.0];
	let x0 = [2.0, 4.0, 8.0];
	for plant in 0..8 {
		let mut store = super::super::store();
		let [y, x] = arrays(&mut store, &y0, &x0);
		let mut window = window_for(f, r, y, x, 3);
		let before = window.clone();
		let room = store.native_snapshot_room();
		commit::take_write_pair_bytes();
		let outcome = commit::enter_write_pair(
			r,
			&mut window,
			&mut store,
			false,
			fuel,
			ROOM_FOR_TEST,
			|region, frame, record, scratch, src| {
				let status = native.call_write_pair(frame, record, scratch, src).unwrap();
				assert_ne!(scratch[0].to_bits(), y0[0].to_bits());
				assert_eq!(frame[region.cells()], 1);
				match plant {
					0 => record.status = 0,
					1 => record.pc = u32::MAX,
					2 => record.fuel = 1,
					3 => record.written = 0,
					4 => frame[region.cells()] = 2,
					5 => {
						frame[index] = 2;
						frame[region.cells()] = 2;
					}
					6 => record.exit = u32::MAX,
					7 => record.bools = u64::MAX,
					_ => unreachable!(),
				}
				status
			},
		)
		.unwrap();
		assert_eq!(outcome, Err(Refused::InvalidExit), "plant {plant}");
		assert_eq!(window, before);
		assert_bits(scalars(&store, y), &y0);
		assert_bits(scalars(&store, x), &x0);
		assert_eq!(store.native_snapshot_room(), room);
		assert_eq!(commit::take_write_pair_bytes(), (0, 0));
	}
}

fn guard_controls(f: &Function, region: &Region) {
	let y0 = [9.0, 8.0, 7.0];
	let x0 = [1.0, 2.0, 3.0];
	let cases = [
		(3, false),
		(0, false),
		(-1, false),
		(4, false),
		(1_048_577, false),
		(3, true),
	];
	for (limit, cancel) in cases {
		let mut store = super::super::store();
		let [y, x] = arrays(&mut store, &y0, &x0);
		// The ordinary three-element case here names the same owner twice.
		let src = if limit == 3 && !cancel { y } else { x };
		let mut window = window_for(f, region, y, src, limit);
		let before = window.clone();
		let room = store.native_snapshot_room();
		let result = commit::enter_write_pair(
			region,
			&mut window,
			&mut store,
			cancel,
			10,
			ROOM_FOR_TEST,
			|_, _, _, _, _| std::panic!("guard entered native"),
		)
		.unwrap();
		assert_eq!(
			result,
			Err(if cancel {
				Refused::Cancel
			} else {
				Refused::Store
			})
		);
		assert_eq!(window, before);
		assert_eq!(store.native_snapshot_room(), room);
		assert_bits(scalars(&store, y), &y0);
	}
	let mut store = super::super::store();
	let [y, x] = arrays(&mut store, &y0, &x0);
	let mut window = window_for(f, region, y, x, 3);
	store.set_readers_for_test(y, 1);
	let result = commit::enter_write_pair(
		region,
		&mut window,
		&mut store,
		false,
		10,
		ROOM_FOR_TEST,
		|_, _, _, _, _| std::panic!("borrow guard entered native"),
	)
	.unwrap();
	assert_eq!(result, Err(Refused::Store));
	assert_eq!(
		store
			.array_set(y, Value::I64(0), Value::F64(1.0))
			.unwrap_err()
			.kind,
		ErrorKind::AccessConflict
	);
	store.zero_readers_for_test(y);
	store.release(y).unwrap();
	let result = commit::enter_write_pair(
		region,
		&mut window,
		&mut store,
		false,
		10,
		ROOM_FOR_TEST,
		|_, _, _, _, _| std::panic!("generation guard entered native"),
	)
	.unwrap();
	assert_eq!(result, Err(Refused::Store));
	assert_eq!(
		store
			.array_set(y, Value::I64(0), Value::F64(1.0))
			.unwrap_err()
			.kind,
		ErrorKind::InvalidHandle
	);
	// The owners already exist. Leave one byte less than the staging allocation.
	let mut bounded = super::super::store();
	let [y, x] = arrays(&mut bounded, &y0, &x0);
	bounded.limit_native_room_for_test(23);
	assert_eq!(bounded.native_snapshot_room(), 23);
	let mut window = window_for(f, region, y, x, 3);
	let before = window.clone();
	let result = commit::enter_write_pair(
		region,
		&mut window,
		&mut bounded,
		false,
		10,
		ROOM_FOR_TEST,
		|_, _, _, _, _| std::panic!("scratch guard entered native"),
	)
	.unwrap();
	assert_eq!(result, Err(Refused::Store));
	assert_eq!(window, before);
	assert_bits(scalars(&bounded, y), &y0);
}

fn refusal_sources() {
	let original = "y[j] = y[j] + 0.5 * x[j]";
	for (source, n, admitted) in [
		(
			SOURCE.replace(original, "y[j] = y[j] + 0.5 * y[j]"),
			3,
			false,
		),
		(
			SOURCE.replace(original, "y[j] = y[j] + 0.5 * y[j+1]"),
			3,
			false,
		),
		(SOURCE.replace("let j = 0", "let j = -1"), 3, false),
		(
			SOURCE.replace("[2.0, -0.0, -4.0, 3.0, 4.0]", "[2.0]"),
			3,
			true,
		),
		(SOURCE.replace("[11.0, -0.0, 9.0, 99.0]", "[11.0]"), 3, true),
		(
			SOURCE.replace(
				"from_f64_vec([2.0, -0.0, -4.0, 3.0, 4.0])",
				"from_i64_vec([2, 0, -4, 3, 4])",
			),
			3,
			false,
		),
		(SOURCE.to_owned(), 0, true),
		(SOURCE.to_owned(), -1, true),
	] {
		let p = program(&source);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let rs = analyze(&p.code, main).unwrap();
		let update = rs
			.iter()
			.find_map(|(header, r)| r.as_ref().ok().filter(|r| r.writes_pair()).map(|_| *header));
		assert_eq!(update.is_some(), admitted, "{source}");
		execution();
		let args = [Arg::I(n)];
		assert_eq!(
			native(&p.code, main, &args, BIG_FUEL),
			plain(&p.code, main, &args, BIG_FUEL),
			"{source}"
		);
		if let Some(header) = update {
			assert!(
				counters(&p.code)
					.iter()
					.filter(|r| r.header == header)
					.all(|r| r.entries == 0),
				"{source}"
			);
		}
	}
}

fn audit_controls(region: &Region) {
	use cranelift_codegen::{
		cursor::{Cursor, FuncCursor},
		ir::{self, condcodes::IntCC, types, InstBuilder, InstructionData, Opcode},
	};
	let isa = lower::shared_isa().unwrap();
	let ir = lower::build(region, &isa).unwrap();
	let map = audit::AccessMap::of(region);
	audit::ir(&ir, &map).unwrap();
	let entry = ir.layout.entry_block().unwrap();
	let params = ir.dfg.block_params(entry);
	let (frame, record, primary, primary_len, secondary, secondary_len) = (
		params[0], params[1], params[2], params[3], params[4], params[5],
	);
	let (store, value, address) = ir
		.layout
		.blocks()
		.find_map(|block| {
			ir.layout.block_insts(block).find_map(|inst| {
				let InstructionData::Store { args, .. } = ir.dfg.insts[inst] else {
					return None;
				};
				(![frame, record].contains(&args[1])).then_some((inst, args[0], args[1]))
			})
		})
		.unwrap();
	let map_addr_guard = |f: &ir::Function, address| {
		let add = f.dfg.value_def(address).inst().unwrap();
		let args = f.dfg.inst_args(add);
		let scaled = if args[0] == primary { args[1] } else { args[0] };
		let shift = f.dfg.value_def(scaled).inst().unwrap();
		let clamped = f.dfg.inst_args(shift)[0];
		let select = f.dfg.value_def(clamped).inst().unwrap();
		f.dfg.inst_args(select)[1]
	};
	let index = map_addr_guard(&ir, address);
	for plant in 0..7 {
		let mut f = ir.clone();
		let mut cursor = FuncCursor::new(&mut f);
		cursor.goto_inst(store);
		let mut dest = address;
		let mut val = value;
		let mut offset = 0;
		match plant {
			0..=2 => {
				let (base, len) = match plant {
					0 => (secondary, secondary_len),
					1 => (primary, secondary_len),
					_ => (primary, primary_len),
				};
				let zero = cursor.ins().iconst(types::I64, 0);
				let check = cursor.ins().icmp(IntCC::UnsignedLessThan, index, len);
				// For plant 2 the new check clamps the address but is not the
				// guard on any dominating edge.
				let clamped = cursor.ins().select_spectre_guard(check, index, zero);
				let scaled = cursor.ins().ishl_imm_u(clamped, 3);
				dest = cursor.ins().iadd(base, scaled);
			}
			3 => {
				let scaled = cursor.ins().ishl_imm_u(index, 3);
				dest = cursor.ins().iadd(primary, scaled);
			}
			4 => val = cursor.ins().ireduce(types::I32, value),
			5 => val = cursor.ins().uextend(types::I128, value),
			6 => offset = 8,
			_ => unreachable!(),
		};
		if let InstructionData::Store {
			args, offset: old, ..
		} = &mut cursor.func.dfg.insts[store]
		{
			*args = [val, dest];
			*old = ir::immediates::Offset32::new(offset);
		}
		assert_eq!(f.dfg.insts[store].opcode(), Opcode::Store);
		assert!(
			matches!(audit::ir(&f, &map), Err(audit::Finding::Memory(_))),
			"plant {plant}"
		);
	}

	let readonly = program(
		"pub fn main(n) {let a=std::num::Array::from_f64_vec([1.0]);let b=std::num::Array::from_f64_vec([2.0]);let s=0.0;let j=0;while j<n {s+=a[j]*b[j];j+=1;} s}"
	);
	let main = readonly.function(Hash::type_hash(["main"])).unwrap();
	let rs = analyze(&readonly.code, main).unwrap();
	let read = rs
		.iter()
		.find_map(|(_, r)| r.as_ref().ok().filter(|r| r.collection.is_some()))
		.unwrap();
	let compiled = lower::compile(read, 0).unwrap();
	let native = NativeRegion::load(&compiled).unwrap();
	let mut buf = vec![0; compiled.cells()];
	let mut rec = ExitRecord::new(4);
	assert!(native
		.call_write_pair(&mut buf, &mut rec, &mut [0.0], &[1.0])
		.is_none());
	let compiled = lower::compile(region, 0).unwrap();
	let native = NativeRegion::load(&compiled).unwrap();
	let mut buf = vec![0; compiled.cells()];
	let mut rec = ExitRecord::new(4);
	use crate::experimental_core::region::pair::Operand;
	assert!(native
		.call_pair(
			&mut buf,
			&mut rec,
			[Operand::Packed(NumericSlice::F64(&[1.0])); 2]
		)
		.is_none());
	assert!(native
		.call_collection(&mut buf, &mut rec, &mut [0], 1)
		.is_none());
	assert_eq!(native.call(&mut buf, &mut rec), Some(0));
}
