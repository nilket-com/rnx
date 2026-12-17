use super::write_pair::{add_test_charge, assert_bits, scalars, store_pc};
use super::*;
use crate::execution::region::commit::{Refused, ROOM_FOR_TEST};
use crate::execution::region::{
	abi::ExitRecord, commit, simulate, CollectionAccess, Region, RegionRefusal, Status,
};
use crate::native_backend::{audit, boundary::NativeRegion, lower};
use crate::packed_array::{Kind, NumericSlice};
use cranelift_codegen::{
	cursor::{Cursor, FuncCursor},
	ir::{self, condcodes::IntCC, types, InstBuilder, InstructionData, MemFlagsData, Opcode},
};

mod vector_controls;

const FUSED: &str = r#"
pub fn main(n) {
	let z = std::num::Array::from_f64_vec([9.0, 8.0, 7.0, 6.0, 5.0, 4.0]);
	let x = std::num::Array::from_f64_vec([1.25, 2.0, 3.0, 4.0, 5.0]);
	let y = std::num::Array::from_f64_vec([2.0, 3.0, 4.0, 5.0]);
	let factor = 2.25;
	let result = z;
	let j = 0;
	while j < n {
		z[j] = x[j] * y[j] + x[j];
		j += 1;
	}
	(result[0], result[1])
}
"#;

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_write_three() {
	run_child("packed::write_three::child_packed_write_three");
}

#[test]
#[ignore = "native two-source write worker"]
fn child_packed_write_three() {
	require_child();
	execution();
	for (source, expect_native) in [
		(FUSED.to_owned(), true),
		(
			FUSED.replace("x[j] * y[j] + x[j]", "(x[j] - y[j]) * factor"),
			true,
		),
		(
			FUSED.replace(
				"let y = std::num::Array::from_f64_vec([2.0, 3.0, 4.0, 5.0])",
				"let y = x",
			),
			true,
		),
		(
			FUSED.replace(
				"let y = std::num::Array::from_f64_vec([2.0, 3.0, 4.0, 5.0])",
				"let y = z",
			),
			false,
		),
		(
			FUSED.replace(
				"let x = std::num::Array::from_f64_vec([1.25, 2.0, 3.0, 4.0, 5.0])",
				"let x = z",
			),
			false,
		),
	] {
		let program = program(&source);
		let main = program.function(Hash::type_hash(["main"])).unwrap();
		let code = &program.code;
		let regions = analyze(code, main).unwrap();
		let (header, _) = regions
			.iter()
			.find(|(_, region)| region.as_ref().is_ok_and(Region::writes_three))
			.unwrap_or_else(|| {
				std::panic!(
					"no writer: {source}: {:?}",
					regions
						.iter()
						.map(|(h, r)| (h, r.as_ref().err()))
						.collect::<Vec<_>>()
				)
			});
		cache::prepare(code).unwrap();
		for limit in [1, 3, 4] {
			let args = [Arg::I(limit)];
			let done = plain(code, main, &args, BIG_FUEL);
			let consumed = BIG_FUEL - done.fuel_left.unwrap();
			for fuel in 0..=consumed + 1 {
				let expected = plain(code, main, &args, fuel);
				hook::install(code);
				let simulated = invoke(code, main, &args, fuel);
				hook::uninstall();
				assert_eq!(simulated, expected, "{source} fuel {fuel}");
				assert_eq!(
					native(code, main, &args, fuel),
					expected,
					"{source} fuel {fuel}"
				);
			}
		}
		let seen = counters(code);
		let row = seen.iter().find(|row| row.header == *header).unwrap();
		if expect_native {
			assert!(row.exits[0] > 0 && row.exits[1] > 0, "{row:?}");
		} else {
			assert_eq!(row.entries, 0, "{row:?}");
		}
	}
	let p = program(FUSED);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let f = p.code.function(main).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let region = find_writer(&regions);
	assert!(lower::fused_prefix_limit(region).is_some());
	audit::fused_plants(region);
	scalar_siblings(f, region);
	let code = lower::compile(region, 0).unwrap();
	assert!(code.listing().optimized.contains("fmul"));
	assert!(code.listing().optimized.contains("fadd"));
	audit_controls(f, region);
	vector_controls::check(f, region);
	direct_exits(f, region);
	short_operands();
	for refused in [
		FUSED.replace("x[j] * y[j] + x[j]", "x[j] * y[j] + z[j]"),
		FUSED
			.replace("let j = 0;", "let j = 0; let prior = 0.0;")
			.replace(
				"z[j] = x[j] * y[j] + x[j];",
				"prior += x[j] * y[j]; z[j] = prior;",
			),
		FUSED.replace(
			"z[j] = x[j] * y[j] + x[j];",
			"if j < 2 { z[j] = x[j] * y[j] + x[j]; }",
		),
		FUSED
			.replace(
				"let j = 0;",
				"let j = 0; let t = std::num::Array::from_f64_vec([1.0, 2.0]);",
			)
			.replace("x[j] * y[j] + x[j]", "x[j] * y[j] + t[j]"),
	] {
		let p = program(&refused);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		assert!(
			!regions
				.iter()
				.any(|(_, r)| r.as_ref().is_ok_and(Region::writes_three)),
			"{refused}"
		);
		let args = [Arg::I(2)];
		assert_eq!(
			native(&p.code, main, &args, BIG_FUEL),
			plain(&p.code, main, &args, BIG_FUEL)
		);
	}
}

fn scalar_siblings(f: &Function, region: &Region) {
	let sibling = program(&FUSED.replace("x[j] * y[j] + x[j]", "(x[j] - y[j]) * factor"));
	let main = sibling.function(Hash::type_hash(["main"])).unwrap();
	check_scalar_writer(&sibling.code, main);
	check_scalar_writer(&add_test_charge(f, store_pc(region)), 0);

	let (live, slot) = leave_sum_live(f, region);
	let regions = analyze(&live, 0).unwrap();
	let live_region = find_writer(&regions);
	let local = live_region.slots.binary_search(&slot).unwrap();
	assert!(
		live_region
			.exits
			.iter()
			.any(|exit| { exit.status == Status::Continue && exit.floats & (1 << local) != 0 }),
		"sum slot {local} must be live at the normal exit: {:?}",
		live_region.exits,
	);
	check_scalar_writer(&live, 0);
}

fn leave_sum_live(f: &Function, region: &Region) -> (Code, u32) {
	use crate::execution::code::Builder;
	let sum = region
		.nodes
		.iter()
		.find_map(|node| match node.op {
			NodeOp::Set {
				new: value_slot, ..
			} => Some(region.slots[value_slot as usize]),
			_ => None,
		})
		.unwrap();
	// Keep the original store and data flow, but leave its result live
	// across the back edge and return that local when the loop exits.
	let cleanups: Vec<_> = region
		.nodes
		.iter()
		.filter_map(|node| match node.op {
			NodeOp::Literal {
				out,
				ty: crate::execution::region::Scalar::Unit,
				..
			} if node.pc > store_pc(region) && region.slots[out as usize] == sum => Some(node.pc),
			_ => None,
		})
		.collect();
	assert!(!cleanups.is_empty());
	let Op::Branch { no: exit, .. } = f.operation(region.header as usize + 1).unwrap() else {
		unreachable!()
	};
	let discard = f.slots;
	let mut fixture = Function::new(f.slots + 1, f.parameters).unwrap();
	fixture.arguments(&f.args).unwrap();
	for pc in 0..=exit as usize {
		let op = if pc as u32 == exit {
			Op::Return { value: sum }
		} else if cleanups.contains(&(pc as u32)) {
			Op::Literal {
				out: discard,
				value: Value::Unit,
			}
		} else {
			let original = f.operation(pc).unwrap();
			if pc as u32 <= store_pc(region) {
				original
			} else {
				// The source lowering reuses the sum slot for the unit-stride
				// literal. Use the spare slot for the increment as well.
				match original {
					Op::Literal {
						out,
						value: Value::I64(1),
					} if out == sum => Op::Literal {
						out: discard,
						value: Value::I64(1),
					},
					Op::Binary { out, op, lhs, rhs } if rhs == sum => Op::Binary {
						out,
						op,
						lhs,
						rhs: discard,
					},
					Op::AssignBinary { out, op, lhs, rhs } if rhs == sum => Op::AssignBinary {
						out,
						op,
						lhs,
						rhs: discard,
					},
					_ => original,
				}
			}
		};
		fixture.push(op, f.locations[pc]).unwrap();
		if f.instructions()[pc].is_charged() {
			fixture.charge_for_axpy_test(pc as u32).unwrap();
		}
	}
	let mut builder = Builder::default();
	builder.push(fixture).unwrap();
	(builder.finish_packed_control().unwrap(), sum)
}

fn check_scalar_writer(code: &Code, main: u32) {
	let regions = analyze(code, main).unwrap();
	let region = find_writer(&regions);
	assert!(lower::fused_prefix_limit(region).is_none());
	let compiled = lower::compile(region, 0).unwrap();
	assert!(!compiled.listing().clif.contains("umin"));
	execution();
	cache::prepare(code).unwrap();
	let args = [Arg::I(2)];
	let done = plain(code, main, &args, BIG_FUEL);
	for fuel in 0..=BIG_FUEL - done.fuel_left.unwrap() + 1 {
		assert_eq!(
			native(code, main, &args, fuel),
			plain(code, main, &args, fuel),
			"scalar writer fuel {fuel}",
		);
	}
	assert!(counters(code)
		.iter()
		.any(|row| row.header == region.header && row.entries > 0));
}

fn find_writer(regions: &[(u32, Result<Region, RegionRefusal>)]) -> &Region {
	regions
		.iter()
		.find_map(|(_, r)| r.as_ref().ok().filter(|r| r.writes_three()))
		.unwrap()
}

fn refuses(plant: &str, f: &ir::Function, map: &audit::AccessMap) {
	let result = audit::ir(f, map);
	assert!(
		matches!(result, Err(audit::Finding::Memory(_))),
		"{plant} returned {result:?}\n{}",
		f.display()
	);
}

// Preserve the original plants on the scalar load and store sites.
fn address_index(
	f: &ir::Function,
	address: ir::Value,
	base: ir::Value,
	length: ir::Value,
) -> Option<ir::Value> {
	let resolve = |v| f.dfg.resolve_aliases(v);
	let inst = |v| f.dfg.value_def(resolve(v)).inst();
	let add = inst(address)?;
	if f.dfg.insts[add].opcode() != Opcode::Iadd {
		return None;
	}
	let args = f.dfg.inst_args(add);
	let scaled = if resolve(args[0]) == base {
		args[1]
	} else if resolve(args[1]) == base {
		args[0]
	} else {
		return None;
	};
	let shift = inst(scaled)?;
	let select = inst(f.dfg.inst_args(shift)[0])?;
	assert_eq!(f.dfg.insts[select].opcode(), Opcode::SelectSpectreGuard);
	let [condition, index, _] = f.dfg.inst_args(select).try_into().ok()?;
	let InstructionData::IntCompare {
		cond: IntCC::UnsignedLessThan,
		args,
		..
	} = f.dfg.insts[inst(condition)?]
	else {
		return None;
	};
	(resolve(args[1]) == length).then_some(index)
}

fn clamped_address(
	c: &mut FuncCursor<'_>,
	base: ir::Value,
	len: ir::Value,
	index: ir::Value,
) -> ir::Value {
	let guard = c.ins().icmp(IntCC::UnsignedLessThan, index, len);
	let zero = c.ins().iconst(types::I64, 0);
	let safe = c.ins().select_spectre_guard(guard, index, zero);
	let shift = c.ins().ishl_imm_s(safe, 3);
	c.ins().iadd(base, shift)
}

fn plants(f: &ir::Function, map: &audit::AccessMap) {
	let params = f.dfg.block_params(f.layout.entry_block().unwrap());
	let operands = [
		(params[2], params[3]),
		(params[4], params[5]),
		(params[6], params[7]),
	];
	let mut counts = [0; 3];
	let mut refused = 0;
	for block in f.layout.blocks() {
		for inst in f.layout.block_insts(block) {
			match f.dfg.insts[inst] {
				InstructionData::Load { arg, .. } => {
					for (i, (base, len)) in operands.into_iter().enumerate().skip(1) {
						let Some(index) = address_index(f, arg, base, len) else {
							continue;
						};
						counts[i] += 1;
						for (j, (_, other_len)) in operands.into_iter().enumerate() {
							if i == j {
								continue;
							}
							let mut mutant = f.clone();
							let mut cursor = FuncCursor::new(&mut mutant);
							cursor.goto_inst(inst);
							let addr = clamped_address(&mut cursor, base, other_len, index);
							cursor.func.dfg.inst_args_mut(inst)[0] = addr;
							refuses("crossed load length", &mutant, map);
							refused += 1;
						}
						for plant in 0..3 {
							let mut mutant = f.clone();
							let mut cursor = FuncCursor::new(&mut mutant);
							cursor.goto_inst(inst);
							match plant {
								0 => {
									let shift = cursor.ins().ishl_imm_s(index, 3);
									let addr = cursor.ins().iadd(base, shift);
									cursor.func.dfg.inst_args_mut(inst)[0] = addr;
								}
								1 => {
									let InstructionData::Load { offset, .. } =
										&mut cursor.func.dfg.insts[inst]
									else {
										unreachable!()
									};
									*offset = ir::immediates::Offset32::new(8);
								}
								_ => {
									cursor.ins().store(MemFlagsData::trusted(), len, arg, 0);
								}
							}
							refuses(
								[
									"unclamped scalar load",
									"offset scalar load",
									"source write",
								][plant],
								&mutant,
								map,
							);
							refused += 1;
						}
					}
				}
				InstructionData::Store { args, .. } => {
					let (base, len) = operands[0];
					let Some(index) = address_index(f, args[1], base, len) else {
						continue;
					};
					counts[0] += 1;
					for (_, bound) in operands {
						// With the right length the new clamp has no dominating taken edge.
						let mut mutant = f.clone();
						let mut cursor = FuncCursor::new(&mut mutant);
						cursor.goto_inst(inst);
						let addr = clamped_address(&mut cursor, base, bound, index);
						cursor.func.dfg.inst_args_mut(inst)[1] = addr;
						refuses("replacement store clamp", &mutant, map);
						refused += 1;
					}
					let mut mutant = f.clone();
					let mut cursor = FuncCursor::new(&mut mutant);
					cursor.goto_inst(inst);
					cursor
						.ins()
						.load(types::I64, MemFlagsData::trusted(), args[1], 0);
					refuses("destination read", &mutant, map);
					refused += 1;
				}
				_ => {}
			}
		}
	}
	let mut arity = f.clone();
	arity.signature.params.pop();
	refuses("short signature", &arity, map);
	assert!(counts[0] == 1 && counts[1] > 0 && counts[2] > 0);
	assert_eq!(refused, 4 + 5 * (counts[1] + counts[2]));
}

fn audit_controls(function: &Function, region: &Region) {
	let isa = lower::shared_isa().unwrap();
	let map = audit::AccessMap::of(region);
	let wr = lower::build(region, &isa).unwrap();
	let pair_program = program(&FUSED.replace("x[j] * y[j] + x[j]", "z[j] + 0.5*x[j]"));
	let read_program = program(
		r#"
pub fn main(n) {
	let s = std::num::Array::from_i64_vec([1,2]);
	let x = std::num::Array::from_f64_vec([2.0,3.0]);
	let y = std::num::Array::from_f64_vec([3.0,4.0]);
	let total = 7.25; let count = 1; let j = 0;
	while j < n {
		if s[j] < 50 { let a=x[j]; let b=y[j]; total += a*b + 0.5*a - b; count += 1; }
		j += 1;
	}
	(count,total)
}
"#,
	);
	let code = lower::compile(region, 0).unwrap();
	let native = NativeRegion::load(&code).unwrap();
	let mut buf = vec![0; code.cells()];
	let mut rec = ExitRecord::new(5);
	let before = rec;
	let mut dest = [7.0];
	let x = [2.0];
	let y = [3.0];
	assert_eq!(native.call(&mut buf, &mut rec), Some(0));
	assert!(native
		.call_collection(&mut buf, &mut rec, &mut [0], 1)
		.is_none());
	assert!(native
		.call_write_pair(&mut buf, &mut rec, &mut dest, &x)
		.is_none());
	assert!(native
		.call_three(
			&mut buf,
			&mut rec,
			[
				NumericSlice::I64(&[1]),
				NumericSlice::F64(&x),
				NumericSlice::F64(&y)
			]
		)
		.is_none());
	assert_eq!(rec, before);
	assert_eq!(dest, [7.0]);
	for (fixture, matches_prior_shape) in [
		(&pair_program, Region::writes_pair as fn(&Region) -> bool),
		(&read_program, |r: &Region| r.reads_three().is_some()),
	] {
		let main = fixture.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&fixture.code, main).unwrap();
		let prior_region = regions
			.iter()
			.find_map(|(_, r)| r.as_ref().ok().filter(|r| matches_prior_shape(r)))
			.unwrap();
		let prior_map = audit::AccessMap::of(prior_region);
		if prior_region.reads_three().is_some() {
			// Both entries take eight arguments. The read-only map rejects the
			// private short-view scratch address before reaching a wide access.
			let result = audit::ir(&wr, &prior_map);
			assert!(
				matches!(&result, Err(audit::Finding::Opcode(op)) if op == "stack_addr"),
				"fused IR with three-reader map returned {result:?}\n{}",
				wr.display()
			);
			// A writer with an additional charge retains the scalar fallback
			// and has no short-view scratch. Exercise the memory rule directly.
			let scalar = add_test_charge(function, store_pc(region));
			let regions = analyze(&scalar, 0).unwrap();
			let writer = find_writer(&regions);
			assert!(lower::fused_prefix_limit(writer).is_none());
			let scalar_ir = lower::build(writer, &isa).unwrap();
			assert!(audit::ir(&scalar_ir, &audit::AccessMap::of(writer)).is_ok());
			refuses(
				"scalar writer with three-reader map",
				&scalar_ir,
				&prior_map,
			);
		} else {
			refuses("fused IR with pair-writer map", &wr, &prior_map);
		}
		refuses(
			"foreign IR with fused access map",
			&lower::build(prior_region, &isa).unwrap(),
			&map,
		);
		let prior_region = lower::compile(prior_region, 0).unwrap();
		let load = NativeRegion::load(&prior_region).unwrap();
		assert!(load
			.call_write_three(
				&mut vec![0; prior_region.cells()],
				&mut rec,
				&mut dest,
				&x,
				&y
			)
			.is_none());
		assert_eq!(rec, before);
		assert_eq!(dest, [7.0]);
	}
	plants(&wr, &map);
	let mut ctx = cranelift_codegen::Context::for_function(wr);
	ctx.optimize(
		&*isa,
		&mut cranelift_codegen::control::ControlPlane::default(),
	)
	.unwrap();
	lower::pair_hoist::apply(&mut ctx.func, lower::fused_prefix_limit(region).unwrap()).unwrap();
	assert_eq!(ctx.func.display().to_string(), code.listing().optimized);
	plants(&ctx.func, &map);
}

pub(super) fn arrays(store: &mut crate::execution::heap::Store, inputs: [&[f64]; 3]) -> [Value; 3] {
	inputs.map(|row| {
		store.packed_array_for_test(
			Kind::F64,
			&row.iter().copied().map(Value::F64).collect::<Vec<_>>(),
		)
	})
}

fn window_for(f: &Function, r: &Region, [z, x, y]: [Value; 3], n: i64) -> Vec<Value> {
	let c = r.collection.unwrap();
	let CollectionAccess::WriteThree { source, proof } = c.access else {
		unreachable!()
	};
	let mut window = vec![Value::Unit; f.slots as usize];
	window[c.slot as usize] = z;
	window[c.second.unwrap() as usize] = x;
	window[source as usize] = y;
	window[proof.index as usize] = Value::I64(0);
	window[proof.limit as usize] = Value::I64(n);
	window
}

pub(super) fn assert_raw(r: &Region, actual: (&[i64], ExitRecord), expected: (&[i64], ExitRecord)) {
	let (frame, record) = actual;
	let (expected_frame, expected_record) = expected;
	assert_eq!(record, expected_record);
	assert_eq!(frame.len(), expected_frame.len());
	let floats = r.exits[record.exit as usize].floats;
	for (i, (&a, &b)) in frame.iter().zip(expected_frame).enumerate() {
		if floats & (1 << i) == 0 {
			assert_eq!(a, b, "slot {i}");
		} else {
			assert_bits(&[f64::from_bits(a as u64)], &[f64::from_bits(b as u64)]);
		}
	}
}

fn direct_exits(f: &Function, r: &Region) {
	let fma_x: f64 = 1.0000000000000002;
	let fma_y = -0.9999999999999998;
	assert_ne!(
		(fma_x * fma_y + fma_x).to_bits(),
		fma_x.mul_add(fma_y, fma_x).to_bits()
	);
	let z0 = [9.0, 8.0, 7.0, 6.0, 5.0];
	let x0 = [fma_x, -0.0, f64::NAN, f64::INFINITY, 3.0, 4.0];
	let y0 = [fma_y, 2.0, 1.0, 0.0];
	let after_store = add_test_charge(f, store_pc(r));
	let extra_f = after_store.function(0).unwrap();
	let extra = analyze(&after_store, 0).unwrap();
	let extra_r = find_writer(&extra);
	for (f, r, step) in [(f, r, 2), (extra_f, extra_r, 3)] {
		let code = lower::compile(r, 0).unwrap();
		let loaded = NativeRegion::load(&code).unwrap();
		let put = store_pc(r);
		for n in [1, 3, y0.len()] {
			for fuel in 0..=step * n + 2 {
				let i = n.min(fuel / step);
				let phase = fuel - i * step;
				let prefix = i + usize::from(i < n && phase == 2);
				let mut expected = z0;
				for j in 0..prefix {
					expected[j] = x0[j] * y0[j] + x0[j];
				}
				let mut native_state: Option<(Vec<i64>, ExitRecord, u32)> = None;
				for sim in [false, true] {
					let mut store = store();
					let [z, x, y] = arrays(&mut store, [&z0, &x0, &y0]);
					let alias = store.root_retain(&store.export(z)).unwrap();
					let mut window = window_for(f, r, [z, x, y], n as i64);
					let room = store.native_snapshot_room();
					let mut raw = None;
					let exit = commit::enter_write_three(
						r,
						&mut window,
						&mut store,
						false,
						fuel,
						ROOM_FOR_TEST,
						|r, frame, rec, dst, [x, y]| {
							let status = if sim {
								simulate::simulate_write_three(r, frame, rec, dst, [x, y])
							} else {
								loaded.call_write_three(frame, rec, dst, x, y).unwrap()
							};
							raw = Some((frame.to_vec(), *rec, status));
							status
						},
					)
					.unwrap()
					.unwrap();
					let (status, pc, remaining) = if i == n && phase > 0 {
						let Op::Branch { no, .. } = f.operation(r.header as usize + 1).unwrap()
						else {
							unreachable!()
						};
						(Status::Continue, no, phase - 1)
					} else {
						(Status::Fuel, [r.header, put, put + 1][phase], 0)
					};
					assert_eq!(
						(exit.status, exit.pc, exit.fuel),
						(status, pc as usize, remaining)
					);
					assert_eq!(store.native_snapshot_room(), room);
					assert_bits(scalars(&store, store.import(&alias).unwrap()), &expected);
					assert_bits(scalars(&store, x), &x0);
					assert_bits(scalars(&store, y), &y0);
					if let Some((native_frame, native_record, native_status)) = native_state.take()
					{
						let (frame, record, status) = raw.unwrap();
						assert_eq!(status, native_status);
						assert_raw(r, (&frame, record), (&native_frame, native_record));
					} else {
						native_state = raw;
					}
				}
			}
		}
	}
	malformed(f, r);
	guard_controls(f, r, false);
}

fn malformed(f: &Function, region: &Region) {
	let code = lower::compile(region, 0).unwrap();
	let native = NativeRegion::load(&code).unwrap();
	let CollectionAccess::WriteThree { proof, .. } = region.collection.unwrap().access else {
		unreachable!()
	};
	let index = region.slots.binary_search(&proof.index).unwrap();
	let store_pc = store_pc(region);
	let rhs = region
		.nodes
		.iter()
		.find_map(|node| match node.op {
			NodeOp::Set {
				new: value_slot, ..
			} => Some(value_slot),
			_ => None,
		})
		.unwrap();
	let destination = [41.0, 42.0];
	let first = [1.0, 2.0];
	let second = [3.0, 4.0];
	for (fuel, plant) in [
		(1, 0),
		(3, 0),
		(1, 1),
		(3, 2),
		(3, 3),
		(3, 4),
		(3, 5),
		(3, 6),
		(3, 7),
		(3, 8),
	] {
		let mut store = store();
		let [z, x, y] = arrays(&mut store, [&destination, &first, &second]);
		let alias = store.root_retain(&store.export(z)).unwrap();
		let mut window = window_for(f, region, [z, x, y], 2);
		let before = window.clone();
		let room = store.native_snapshot_room();
		commit::take_write_pair_bytes();
		let result = commit::enter_write_three(
			region,
			&mut window,
			&mut store,
			false,
			fuel,
			ROOM_FOR_TEST,
			|_, frame, rec, dst, [x, y]| {
				let status = native.call_write_three(frame, rec, dst, x, y).unwrap();
				assert_eq!(rec.pc, store_pc);
				assert_eq!(dst[0].to_bits() != destination[0].to_bits(), fuel == 3);
				match plant {
					0 => {
						assert_ne!(rec.written & (1 << rhs), 0);
						rec.written &= !(1 << rhs);
					}
					1 => {
						assert_eq!(rec.written & (1 << index), 0);
						rec.written |= 1 << index;
					}
					2 => frame[region.cells()] = 2,
					3 => {
						frame[index] = 2;
						frame[region.cells()] = 2;
					}
					4 => rec.status = 0,
					5 => rec.pc = u32::MAX,
					6 => rec.fuel = 1,
					7 => rec.exit = u32::MAX,
					8 => rec.bools = u64::MAX,
					_ => unreachable!(),
				}
				status
			},
		)
		.unwrap();
		assert_eq!(
			result,
			Err(Refused::InvalidExit),
			"fuel {fuel}, plant {plant}"
		);
		assert_eq!(window, before);
		assert_bits(scalars(&store, store.import(&alias).unwrap()), &destination);
		assert_bits(scalars(&store, x), &first);
		assert_bits(scalars(&store, y), &second);
		assert_eq!(store.native_snapshot_room(), room);
		assert_eq!(commit::take_write_pair_bytes(), (0, 0));
	}
}

#[test]
fn fused_live_store_guards() {
	let p = program(FUSED);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let region = find_writer(&regions);
	#[cfg(not(miri))]
	assert!(lower::compile(region, 0).unwrap().live_destination);
	let function = p.code.function(main).unwrap();
	commit::set_tile_width_for_test(Some(1));
	guard_controls(function, region, true);

	let mut storage = store();
	let [z, x, _] = arrays(&mut storage, [&[41.0, 42.0, -0.0], &[2.0, 3.0], &[]]);
	let alias = storage.root_retain(&storage.export(z)).unwrap();
	let mut window = window_for(function, region, [z, x, x], 2);
	let exit = commit::enter_live_write_three(
		region,
		&mut window,
		&mut storage,
		false,
		20,
		ROOM_FOR_TEST,
		|r, frame, record, dst, sources| {
			Some(simulate::simulate_write_three(
				r, frame, record, dst, sources,
			))
		},
	)
	.unwrap()
	.unwrap();
	assert_eq!((exit.status, exit.fuel), (Status::Continue, 15));
	assert_bits(
		scalars(&storage, storage.import(&alias).unwrap()),
		&[6.0, 12.0, -0.0],
	);
	assert_bits(scalars(&storage, x), &[2.0, 3.0]);
	storage.root_release(alias).unwrap();
	commit::set_tile_width_for_test(None);
}

fn guard_controls(f: &Function, region: &Region, live: bool) {
	let data = [1.0, 2.0, 3.0];
	for which in 0..16 {
		let mut store = store();
		let [z, x, y] = arrays(&mut store, [&data, &data, &data]);
		let mut operands = [z, x, y];
		let (limit, cancel) = match which {
			0 => (0, false),
			1 => (1_048_577, false),
			2 => (2, true),
			3..=5 => {
				operands[which - 3] = arrays(&mut store, [&data[..1]; 3])[0];
				(2, false)
			}
			6..=8 => {
				operands[which - 6] =
					store.packed_array_for_test(Kind::I64, &[Value::I64(1), Value::I64(2)]);
				(2, false)
			}
			9 => {
				store.set_readers_for_test(z, 1);
				(2, false)
			}
			10 => {
				operands[1] = z;
				(2, false)
			}
			11 => {
				operands[2] = z;
				(2, false)
			}
			12..=14 => {
				store.release(operands[which - 12]).unwrap();
				(2, false)
			}
			15 => {
				let room = if live { 7 } else { 15 };
				store.limit_native_room_for_test(room);
				assert_eq!(store.native_snapshot_room(), room);
				(2, false)
			}
			_ => unreachable!(),
		};
		let mut window = window_for(f, region, operands, limit);
		let before = window.clone();
		let result = if live {
			commit::enter_live_write_three(
				region,
				&mut window,
				&mut store,
				cancel,
				20,
				ROOM_FOR_TEST,
				|_, _, _, _, _| std::panic!("guard {which} invoked native code"),
			)
		} else {
			commit::enter_write_three(
				region,
				&mut window,
				&mut store,
				cancel,
				20,
				ROOM_FOR_TEST,
				|_, _, _, _, _| std::panic!("guard {which} invoked native code"),
			)
		}
		.unwrap();
		assert_eq!(
			result,
			Err(if cancel {
				Refused::Cancel
			} else {
				Refused::Store
			}),
			"guard {which}"
		);
		assert_eq!(window, before);
		if which != 12 {
			assert_bits(scalars(&store, z), &data);
		}
	}
}

/// Execute the checked body with externally held owners to observe the
/// committed prefix after failure. Use its actual intrinsic PCs and spans.
pub(super) fn checked_body(f: &Function, region: &Region) -> Code {
	use crate::execution::code::Builder;
	let collection = region.collection.unwrap();
	let CollectionAccess::WriteThree { source, proof } = collection.access else {
		unreachable!()
	};
	let mut checked = Function::new(f.slots + 4, 4).unwrap();
	checked.arguments(&f.args).unwrap();
	let loc = f.locations[(region.header - 1) as usize];
	for i in 0..4 {
		checked
			.push(
				Op::Copy {
					out: f.slots + i,
					value: i,
				},
				loc,
			)
			.unwrap();
	}
	for (i, out) in [
		collection.slot,
		collection.second.unwrap(),
		source,
		proof.limit,
	]
	.into_iter()
	.enumerate()
	{
		checked
			.push(
				Op::Copy {
					out,
					value: f.slots + i as u32,
				},
				loc,
			)
			.unwrap();
	}
	while checked.len() + 1 < region.header as usize {
		checked
			.push(
				Op::Literal {
					out: f.slots,
					value: Value::Unit,
				},
				loc,
			)
			.unwrap();
	}
	assert_eq!(checked.len() + 1, region.header as usize);
	let Op::Branch { no, .. } = f.operation(region.header as usize + 1).unwrap() else {
		unreachable!()
	};
	for pc in region.header - 1..no {
		checked
			.push(f.operation(pc as usize).unwrap(), f.locations[pc as usize])
			.unwrap();
		if pc == store_pc(region) {
			checked.charge_for_axpy_test(pc).unwrap();
		}
	}
	checked
		.push(Op::Return { value: proof.index }, f.locations[no as usize])
		.unwrap();
	let mut builder = Builder::default();
	builder.push(checked).unwrap();
	builder.finish_packed_control().unwrap()
}

fn short_operands() {
	use super::super::Outcome;
	let destination = [9.0, 8.0, 7.0, 6.0, 5.0, 4.0];
	let first = [1.25, 2.0, 3.0, 4.0, 5.0];
	let second = [2.0, 3.0, 4.0, 5.0];
	for (short, (literal, one)) in [
		("[9.0, 8.0, 7.0, 6.0, 5.0, 4.0]", "[9.0]"),
		("[1.25, 2.0, 3.0, 4.0, 5.0]", "[1.25]"),
		("[2.0, 3.0, 4.0, 5.0]", "[2.0]"),
	]
	.into_iter()
	.enumerate()
	{
		let p = program(&FUSED.replace(literal, one));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let f = p.code.function(main).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let region = find_writer(&regions);
		let args = [Arg::I(2)];
		let stock = plain(&p.code, main, &args, BIG_FUEL);
		let actual = native(&p.code, main, &args, BIG_FUEL);
		assert_eq!(actual, stock);
		assert!(counters(&p.code)
			.iter()
			.any(|row| row.header == region.header && row.entries == 0));
		let Outcome::Failure { error, .. } = stock.outcome else {
			std::panic!("missing short operand diagnostic");
		};
		assert_eq!(error.kind, ErrorKind::IndexOutOfBounds);
		let code = checked_body(f, region);
		let mut storage = store();
		let mut slices = [&destination[..], &first[..], &second[..]];
		slices[short] = &slices[short][..1];
		let [z, x, y] = arrays(&mut storage, slices);
		let alias = storage.root_retain(&storage.export(z)).unwrap();
		let (z, x, y, n) = (
			storage.export(z),
			storage.export(x),
			storage.export(y),
			storage.root_i64(2),
		);
		let mut exec = Executor::new().unwrap();
		exec.set_native_enabled(false);
		let checked = exec
			.invoke_code(&code, &mut storage, 0, &[&z, &x, &y, &n], BIG_FUEL)
			.unwrap_err();
		assert_eq!(checked.error, error);
		let mut desired = destination;
		desired[0] = first[0] * second[0] + first[0];
		let retained = storage.import(&alias).unwrap();
		assert_bits(scalars(&storage, retained), &desired[..slices[0].len()]);
		assert_bits(scalars(&storage, storage.import(&x).unwrap()), slices[1]);
		assert_bits(scalars(&storage, storage.import(&y).unwrap()), slices[2]);
	}
}

#[test]
fn fused_live_write_proof() {
	use cranelift_codegen::{control::ControlPlane, Context};
	let source = std::env::var_os("RNX_FUSED_SOURCE").map_or_else(
		|| FUSED.to_owned(),
		|path| std::fs::read_to_string(path).unwrap(),
	);
	let p = program(&source);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let region = find_writer(&regions);
	let map = audit::AccessMap::of(region);
	let (bytes, _, listing) = lower::diagnose_isa(region, false).unwrap();
	if let Some(out) = std::env::var_os("RNX_0436_LISTINGS") {
		let out = std::path::PathBuf::from(out);
		for (file, contents) in [
			("fused.clif", &listing.clif),
			("fused.opt.clif", &listing.optimized),
			("fused.vcode", &listing.vcode),
		] {
			std::fs::write(out.join(file), contents).unwrap();
		}
	}
	audit::listing_plants(&listing.vcode, None);
	audit::listing_fixture(&listing.vcode, 20);
	assert!(audit::vector_writer_machine(&bytes, &listing.vcode, None));
	assert!(!audit::vector_writer_machine(
		&bytes,
		&format!("{}\nmovupd (%rip), %xmm1", listing.vcode),
		None,
	));
	std::println!("PASS fused RIP-relative load rejected at the machine listing");
	audit::vector_writer_plants(region, "fused");
	let isa = lower::shared_isa().unwrap();
	let mut ctx = Context::for_function(lower::build(region, &isa).unwrap());
	for form in ["original", "optimized"] {
		if form == "optimized" {
			ctx.optimize(&*isa, &mut ControlPlane::default()).unwrap();
			lower::pair_hoist::apply(&mut ctx.func, lower::fused_prefix_limit(region).unwrap())
				.unwrap();
		}
		let map = if form == "optimized" {
			map.optimized()
		} else {
			map
		};
		let f = &ctx.func;
		assert!(audit::ir(f, &map).is_ok());
		assert!(audit::live_writer(f, &map), "{form} fused writer");
		let params = f.dfg.block_params(f.layout.entry_block().unwrap());
		let dst = params[2];
		let dst_len = params[3];
		let mut pair = None;
		let mut tail = None;
		let mut fallback = None;
		for inst in f
			.layout
			.blocks()
			.flat_map(|block| f.layout.block_insts(block))
		{
			let InstructionData::Store {
				args: [value, addr],
				..
			} = f.dfg.insts[inst]
			else {
				continue;
			};
			if f.dfg.value_type(value).is_vector() {
				assert!(pair.replace(inst).is_none());
			} else if address_index(f, addr, dst, dst_len).is_some() {
				assert!(fallback.replace((inst, addr)).is_none());
			} else if f
				.dfg
				.value_def(f.dfg.resolve_aliases(addr))
				.inst()
				.is_some_and(|i| {
					f.dfg.insts[i].opcode() == Opcode::Iadd && f.dfg.inst_args(i).contains(&dst)
				}) {
				assert!(tail.replace(inst).is_none());
			}
		}
		let prefix = pair.unwrap();
		let tail = tail.unwrap();
		let (scalar, address) = fallback.unwrap();
		let mut wide = f.clone();
		let prefix_address = f.dfg.inst_args(prefix)[1];
		FuncCursor::new(&mut wide).at_inst(prefix).ins().load(
			types::F64X2,
			MemFlagsData::new().with_notrap(),
			prefix_address,
			0,
		);
		assert!(audit::ir(&wide, &map).is_err(), "{form} fused wide load");
		assert!(
			!audit::live_writer(&wide, &map),
			"{form} live fused wide load"
		);
		std::println!("PASS {form} fused wide load rejected by both audits");
		let exit = f
			.layout
			.blocks()
			.filter_map(|b| f.layout.last_inst(b))
			.find(|&i| f.dfg.insts[i].opcode() == Opcode::Return)
			.unwrap();
		let reject = |plant: ir::Function, label| {
			assert!(!audit::live_writer(&plant, &map), "{form} accepted {label}");
			std::println!("PASS {form} rejects {label}");
		};
		for (site, label) in [
			(prefix, "pair destination load"),
			(tail, "tail destination load"),
			(scalar, "scalar destination load"),
			(exit, "exit destination load"),
		] {
			let mut plant = f.clone();
			FuncCursor::new(&mut plant).at_inst(site).ins().load(
				types::I64,
				MemFlagsData::trusted(),
				dst,
				0,
			);
			reject(plant, label);
		}
		let mut off = f.clone();
		let next = FuncCursor::new(&mut off)
			.at_inst(scalar)
			.ins()
			.iadd_imm_s(address, 8);
		off.dfg.inst_args_mut(scalar)[1] = next;
		reject(off, "off-induction store");
		let mut early = f.clone();
		let mut cursor = FuncCursor::new(&mut early).at_inst(prefix);
		let zero = cursor.ins().iconst(types::I64, 0);
		cursor.ins().store(MemFlagsData::trusted(), zero, dst, 0);
		early.layout.remove_inst(scalar);
		reject(early, "fallback store moved into prefix");
	}
	let native = NativeRegion::load(&lower::compile(region, 0).unwrap()).unwrap();
	assert!(native.live_destination());
}
