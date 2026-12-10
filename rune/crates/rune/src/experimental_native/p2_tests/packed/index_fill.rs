use super::*;
use crate::experimental_native::{audit, boundary::NativeRegion, lower};
use cranelift_codegen::{
	cursor::{Cursor, FuncCursor},
	ir::{types, InstBuilder, InstructionData, MemFlagsData, Opcode},
	Context as CodegenContext,
};

const TIMED: &str = r#"pub fn main(args) {
	let n = 100_000_000;
	let x = std::num::Array::filled(n, 0.0);
	let i = 0;
	while i < n {
		x[i] = ((i * 37 % 64) as f64) * 0.25 - 8.0;
		i += 1;
	}
	println!("{}", x[n - 1]);
}"#;

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_index_fill_empty_source_and_audit() {
	run_child("packed::index_fill::child_empty_source_and_audit");
}

#[test]
#[ignore = "native index fill worker"]
fn child_empty_source_and_audit() {
	require_child();
	let source = std::env::var_os("RNX_INDEX_FILL_SOURCE").map_or_else(
		|| TIMED.to_owned(),
		|path| std::fs::read_to_string(path).unwrap(),
	);
	let p = program(&source);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let function = p.code.function(main).unwrap();
	let analyzed = analyze(&p.code, main).unwrap();
	let region = analyzed
		.iter()
		.filter_map(|(_, result)| result.as_ref().ok())
		.find(|r| r.fills().is_some())
		.unwrap_or_else(|| {
			let summary: Vec<_> = analyzed
				.iter()
				.map(|(h, r)| (h, r.as_ref().err()))
				.collect();
			let code: Vec<_> = (0..function.len())
				.map(|pc| (pc, function.operation(pc).unwrap()))
				.collect();
			std::panic!("expected a fill region: {summary:?}\n{code:#?}")
		});
	let isa = lower::shared_isa().unwrap();
	let ir = lower::build(region, &isa).unwrap();
	let map = audit::AccessMap::of(region);
	let mut ctx = CodegenContext::for_function(ir);
	for optimized in [false, true] {
		if optimized {
			ctx.optimize(
				&*isa,
				&mut cranelift_codegen::control::ControlPlane::default(),
			)
			.unwrap();
		}
		audit::ir(&ctx.func, &map).unwrap_or_else(|found| {
			std::panic!(
				"fill audit refused optimized={optimized}: {found:?}\n{}",
				ctx.func.display()
			)
		});
		let ir = &ctx.func;
		let entry = ir.layout.entry_block().unwrap();
		let &[frame, record, dst, _, source, _] = ir.dfg.block_params(entry) else {
			unreachable!();
		};
		let store = ir
			.layout
			.blocks()
			.flat_map(|block| ir.layout.block_insts(block))
			.find(|&inst| {
				matches!(ir.dfg.insts[inst], InstructionData::Store {args, ..}
				if ![frame, record].contains(&ir.dfg.resolve_aliases(args[1])))
			})
			.unwrap();
		let exit = ir
			.layout
			.blocks()
			.filter_map(|block| ir.layout.last_inst(block))
			.find(|&inst| ir.dfg.insts[inst].opcode() == Opcode::Return)
			.unwrap();
		let first = ir.layout.first_inst(entry).unwrap();
		for at in [first, store, exit] {
			for packed in [dst, source] {
				let mut plant = ir.clone();
				FuncCursor::new(&mut plant).at_inst(at).ins().load(
					types::I64,
					MemFlagsData::trusted(),
					packed,
					0,
				);
				assert!(matches!(
					audit::ir(&plant, &map),
					Err(audit::Finding::Memory(_))
				));
			}
		}
		let InstructionData::Store { args, .. } = ir.dfg.insts[store] else {
			unreachable!()
		};
		let mut duplicate = ir.clone();
		FuncCursor::new(&mut duplicate).at_inst(store).ins().store(
			MemFlagsData::trusted(),
			args[0],
			args[1],
			0,
		);
		assert!(matches!(
			audit::ir(&duplicate, &map),
			Err(audit::Finding::Memory(_))
		));
		let mut wrong_row = ir.clone();
		// Displace the store by one cell while leaving the audited row guard unchanged.
		let alias = wrong_row.dfg.resolve_aliases(args[1]);
		let address = wrong_row.dfg.value_def(alias).inst().unwrap();
		let operand = if wrong_row
			.dfg
			.resolve_aliases(wrong_row.dfg.inst_args(address)[0])
			== dst
		{
			1
		} else {
			0
		};
		let offset = wrong_row.dfg.inst_args(address)[operand];
		let next = FuncCursor::new(&mut wrong_row)
			.at_inst(address)
			.ins()
			.iadd_imm_s(offset, 8);
		wrong_row.dfg.inst_args_mut(address)[operand] = next;
		assert!(matches!(
			audit::ir(&wrong_row, &map),
			Err(audit::Finding::Memory(_))
		));
	}
	let loaded = NativeRegion::load(&lower::compile(region, 0).unwrap()).unwrap();
	assert!(loaded.live_destination());
	let proof = region.fills().unwrap();
	let index = region.slots.binary_search(&proof.index).unwrap();
	let limit = region.slots.binary_search(&proof.limit).unwrap();
	let mut frame = vec![0; region.native_cells()];
	frame[index] = 1_024;
	frame[limit] = 1_026;
	let mut destination = [99.0; 2];
	let mut record = crate::experimental_core::region::abi::ExitRecord::new(16);
	assert!(loaded
		.call_write_pair(&mut frame, &mut record, &mut destination, &[1.0, 2.0])
		.is_none());
	assert_eq!(destination, [99.0; 2]);
	assert!(loaded
		.call_write_pair(&mut frame, &mut record, &mut destination, &[])
		.is_some());
	assert_eq!(destination, [-8.0, 1.25]);
	assert_eq!(frame[index], 1_026);
	assert_eq!(frame[region.cells()], 2);
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_index_fill_preserves_sourceful_boundary() {
	run_child("packed::index_fill::child_preserves_sourceful_boundary");
}

#[test]
#[ignore = "native index fill worker"]
fn child_preserves_sourceful_boundary() {
	require_child();
	let p = program(
		r#"pub fn main(args) {
		let n = 4;
		let x = std::num::Array::filled(n, 0.0);
		let y = std::num::Array::filled(n, 1.0);
		let i = 0;
		while i < n {
			x[i] = x[i] + 0.25 * y[i];
			i += 1;
		}
		x[0]
	}"#,
	);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let analyzed = analyze(&p.code, main).unwrap();
	let region = analyzed
		.iter()
		.filter_map(|(_, r)| r.as_ref().ok())
		.find(|r| r.writes_pair())
		.unwrap();
	assert!(region.fills().is_none());
	let loaded = NativeRegion::load(&lower::compile(region, 0).unwrap()).unwrap();
	let mut frame = vec![0; region.native_cells()];
	let mut destination = [5.0; 2];
	let mut record = crate::experimental_core::region::abi::ExitRecord::new(16);
	assert!(loaded
		.call_write_pair(&mut frame, &mut record, &mut destination, &[])
		.is_none());
	assert!(loaded
		.call_write_pair(&mut frame, &mut record, &mut destination, &[1.0])
		.is_none());
	assert_eq!(destination, [5.0; 2]);
}

use crate::experimental_core::{
	error::{Detail, Error},
	heap::{Limits, Store},
	region::commit::{self, TileStats},
};

const OLD: f64 = -0.0;
const LIVE_WIDTH: usize = 1024;

fn fill_source(len: usize, limit: usize, expression: &str, before: &str) -> String {
	format!(
		r#"pub fn main(arg) {{
		let size = {len};
		let n = {limit};
		let x = std::num::Array::filled(size, -0.0);
		{before}
		let i = 0;
		while i < n {{
			x[i] = {expression};
			i += 1;
		}}
		x.to_vec()
	}}"#,
	)
}

fn fill_header(p: &frontend::Program) -> Option<u32> {
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	analyze(&p.code, main)
		.unwrap()
		.into_iter()
		.find_map(|(pc, r)| r.ok()?.fills().map(|_| pc))
}

#[derive(Debug, PartialEq)]
struct StopAt {
	error: Error,
	remaining: Option<usize>,
}

struct FillRun {
	outcome: Result<Vec<u64>, StopAt>,
	tiles: TileStats,
	capture: Option<(Vec<u64>, usize)>,
}

fn array_bits(s: &Store, root: &Root) -> Vec<u64> {
	super::write_pair::scalars(s, s.import(root).unwrap())
		.iter()
		.map(|v| v.to_bits())
		.collect()
}

fn fill_run(
	p: &frontend::Program,
	fuel: usize,
	with_native: bool,
	capture: bool,
	inject: impl FnOnce(),
) -> FillRun {
	execution();
	commit::take_tile_stats();
	cache::enable_for_test(with_native);
	if capture {
		cache::capture_live_write_destination_for_test();
	}
	inject();
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let mut s = Store::new(Limits {
		entries: 256,
		bytes: 8 << 20,
	})
	.unwrap();
	let mut executor = Executor::new().unwrap();
	let arg = s.root_i64(5);
	let outcome = match executor.invoke_code(&p.code, &mut s, main, &[&arg], fuel) {
		Ok(root) => {
			let bits = (0..s.root_len(&root).unwrap())
				.map(|i| {
					let element = s.root_get(&root, i).unwrap();
					let Value::F64(value) = s.import(&element).unwrap() else {
						unreachable!()
					};
					s.root_release(element).unwrap();
					value.to_bits()
				})
				.collect();
			s.root_release(root).unwrap();
			Ok(bits)
		}
		Err(failure) => {
			assert!(failure.cleanup_error.is_none());
			Err(StopAt {
				error: failure.error,
				remaining: failure.remaining_work,
			})
		}
	};
	assert!(executor.is_idle());
	let capture = capture.then(|| {
		let (root, entry_fuel) = cache::take_live_write_destination_for_test();
		let bits = array_bits(&s, &root);
		s.root_release(root).unwrap();
		(bits, entry_fuel)
	});
	s.root_release(arg).unwrap();
	FillRun {
		outcome,
		tiles: commit::take_tile_stats(),
		capture,
	}
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_index_fill_controls() {
	run_child("packed::index_fill::child_index_fill_controls");
}

#[test]
#[ignore = "native index fill worker"]
fn child_index_fill_controls() {
	require_child();
	let controls: [(&str, fn()); 5] = [
		("whole output and seams", whole_output),
		("fuel edges", fuel_edges),
		("overflow retries", overflow_retries),
		("malformed and refused calls", malformed_live_calls),
		("shape refusals", refusals),
	];
	let failures: Vec<_> = controls
		.into_iter()
		.filter_map(|(name, control)| std::thread::spawn(control).join().err().map(|_| name))
		.collect();
	assert!(failures.is_empty(), "failed controls: {failures:?}");
}

fn whole_output() {
	let expressions = [
		"((i * 37 % 64) as f64) * 0.25 - 8.0",
		"i as f64",
		"(i % 1000) as f64",
		"(i + 9_007_199_254_740_992) as f64",
		"(-((i - 3) / 7)) as f64",
		"-((i as f64 + coefficient) / 2.0)",
		"-(i as f64 * 0.0)",
		"1.0 / -(i as f64 * 0.0)",
	];
	for len in [0, 1, 1023, 1024, 1025, 65_535, 65_536, 65_537] {
		for expression in expressions {
			let p = program(&fill_source(
				len,
				len,
				expression,
				"let coefficient = 0.25;",
			));
			assert!(fill_header(&p).is_some(), "{len} {expression}");
			let checked = fill_run(&p, BIG_FUEL, false, false, || {});
			let native = fill_run(&p, BIG_FUEL, true, false, || {});
			assert!(checked.outcome.is_ok(), "{len} {expression}");
			assert_eq!(native.outcome, checked.outcome, "{len} {expression}");
			if len == 0 {
				assert_eq!(native.tiles.calls, 0);
			} else if len < 65_536 {
				assert_eq!(native.tiles.calls, 1, "{len} {expression}: staged fill");
				assert_eq!(native.tiles.committed_bytes, len * 8);
			} else {
				assert_eq!(
					native.tiles.calls,
					len.div_ceil(LIVE_WIDTH),
					"{len} {expression}: live fill"
				);
				assert_eq!(native.tiles.staged_bytes, 0);
			}
		}
	}

	// The native calls on each side of the seam must publish the same global
	// row values as checked execution, including the untouched partial tail.
	for (len, limit, forced) in [(1025, 1024, Some(127)), (65_537, 65_536, None)] {
		let width = forced.unwrap_or(LIVE_WIDTH);
		commit::set_tile_width_for_test(forced);
		let p = program(&fill_source(len, limit, "i as f64", ""));
		let expected = fill_run(&p, BIG_FUEL, false, false, || {}).outcome.unwrap();
		let native = fill_run(&p, BIG_FUEL, true, false, || {});
		let values = native.outcome.unwrap();
		assert_eq!(values, expected);
		assert_eq!(values[width - 1], ((width - 1) as f64).to_bits());
		assert_eq!(values[width], (width as f64).to_bits());
		assert_eq!(values[limit], OLD.to_bits());
		assert_eq!(native.tiles.calls, limit.div_ceil(width));
		assert_eq!(native.tiles.boundaries, native.tiles.calls - 1);
		assert_eq!(native.tiles.committed_bytes, 8 * limit);
		assert_eq!(
			native.tiles.staged_bytes,
			if forced.is_some() { 8 * limit } else { 0 }
		);
	}
	commit::set_tile_width_for_test(None);
}

fn fuel_edges() {
	for (len, forced) in [(12, Some(4)), (65_537, None)] {
		let width = forced.unwrap_or(LIVE_WIDTH);
		commit::set_tile_width_for_test(forced);
		let setup = format!(
			"x[0] = -1.0; x[{}] = -2.0; x[{width}] = -3.0; x[{}] = -4.0;",
			width - 1,
			width + 1
		);
		let p = program(&fill_source(len, len, "i as f64", &setup));
		let native = fill_run(&p, BIG_FUEL, true, true, || {});
		let setup_cost = BIG_FUEL - native.capture.unwrap().1;
		for offered in [
			1,
			2,
			3,
			4,
			2 * width - 2,
			2 * width - 1,
			2 * width,
			2 * width + 1,
			2 * width + 2,
			2 * width + 3,
			2 * width + 4,
		] {
			let fuel = setup_cost + offered;
			let checked = fill_run(&p, fuel, false, false, || {});
			let native = fill_run(&p, fuel, true, true, || {});
			assert!(checked.outcome.is_err());
			assert_eq!(
				native.outcome, checked.outcome,
				"tile width {width}, fuel {offered}"
			);
			let (actual, entry) = native.capture.unwrap();
			assert_eq!(entry, offered);
			let paid = offered / 2;
			let mut expected = vec![OLD.to_bits(); len];
			for (i, value) in [
				(0, -1.0_f64),
				(width - 1, -2.0),
				(width, -3.0),
				(width + 1, -4.0),
			] {
				expected[i] = value.to_bits();
			}
			for (i, value) in expected[..paid].iter_mut().enumerate() {
				*value = (i as f64).to_bits();
			}
			assert_eq!(actual, expected, "tile width {width}, fuel {offered}");
		}
	}
	commit::set_tile_width_for_test(None);
}

fn overflow_retries() {
	for (len, forced, faults) in [(12, Some(4), [0, 5, 10]), (65_537, None, [0, 1025, 65_536])] {
		let width = forced.unwrap_or(LIVE_WIDTH);
		commit::set_tile_width_for_test(forced);
		for fault in faults {
			let bias = i64::MAX - fault as i64;
			let p = program(&fill_source(
				len,
				len,
				"((i + 1) + bias) as f64",
				&format!("let bias = {bias};"),
			));
			let header = fill_header(&p).unwrap();
			let checked = fill_run(&p, BIG_FUEL, false, false, || {});
			let native = fill_run(&p, BIG_FUEL, true, true, || {});
			assert!(checked.outcome.is_err());
			assert_eq!(
				native.outcome, checked.outcome,
				"tile width {width}, fault {fault}"
			);
			assert_eq!(native.tiles.calls, fault / width + 1);
			let (actual, outer) = native.capture.unwrap();
			let tile_start = fault / width * width;
			if faults[1] == fault {
				assert!(tile_start > 0 && tile_start + width < len);
				assert!(outer - 2 * tile_start > 2 * width);
			}
			let ready = counters(&p.code)
				.into_iter()
				.find(|r| r.header == header)
				.unwrap();
			assert_eq!(ready.exits, [0, 0, 1, 0]);
			let expected: Vec<_> = (0..len)
				.map(|i| {
					if i < fault {
						((i as i64 + 1 + bias) as f64).to_bits()
					} else {
						OLD.to_bits()
					}
				})
				.collect();
			assert_eq!(actual, expected, "tile width {width}, fault {fault}");
		}
	}
	commit::set_tile_width_for_test(None);
}

fn malformed_live_calls() {
	let len = 65_536;
	let p = program(&fill_source(len, len, "i as f64", ""));
	let checked = fill_run(&p, BIG_FUEL, false, false, || {}).outcome;
	for call in [1, 2] {
		for bad_count in [false, true] {
			let run = fill_run(&p, BIG_FUEL, true, true, || {
				if bad_count {
					cache::inject_live_bad_count_for_test(call);
				} else {
					cache::inject_write_exit_at_call_for_test(call);
				}
			});
			let (actual, fuel) = run.capture.unwrap();
			let lo = (call - 1) * LIVE_WIDTH;
			let hi = call * LIVE_WIDTH;
			let stop = run.outcome.unwrap_err();
			assert_eq!(stop.error.kind, ErrorKind::InvalidCode);
			assert_eq!(stop.remaining, Some(fuel - 2 * lo));
			assert!(
				matches!(stop.error.detail, Detail::NativePackedWriteExit { lo: a, hi: b, .. }
			if a == lo && b == hi)
			);
			assert_eq!(run.tiles.calls, call);
			let expected: Vec<_> = (0..len)
				.map(|i| {
					if i < hi {
						(i as f64).to_bits()
					} else {
						OLD.to_bits()
					}
				})
				.collect();
			assert_eq!(actual, expected);
		}

		let refused = fill_run(&p, BIG_FUEL, true, false, || {
			cache::inject_live_boundary_refusal_for_test(call)
		});
		assert_eq!(refused.outcome, checked);
		assert_eq!(refused.tiles.calls, call - 1);
	}
}

fn refusals() {
	for (expression, before) in [
		("x[i] + 1.0", ""),
		("y[i]", "let y = std::num::Array::filled(size, 1.0);"),
		("arg", ""),
		("((i as f64) as i64) as f64", ""),
		("(i / -1) as f64", ""),
		("(i % -1) as f64", ""),
	] {
		let p = program(&fill_source(7, 7, expression, before));
		assert!(fill_header(&p).is_none(), "{expression}");
	}
	for source in [
		fill_source(7, 7, "i as f64", "").replace("i += 1;", "x[i] = 2.0; i += 1;"),
		fill_source(
			7,
			7,
			"i as f64",
			"let y = std::num::Array::filled(size, 1.0);",
		)
		.replace("i += 1;", "y[i] = 2.0; i += 1;"),
		fill_source(7, 7, "i", "").replace("filled(size, -0.0)", "filled(size, 0)"),
		fill_source(7, 7, "true", "").replace("filled(size, -0.0)", "filled(size, false)"),
		fill_source(7, 7, "acc", "let acc = 0.0;").replace("i += 1;", "acc += 1.0; i += 1;"),
		format!(
			"fn val(i) {{ i as f64 }} {}",
			fill_source(7, 7, "val(i)", "")
		),
	] {
		assert!(fill_header(&program(&source)).is_none(), "{source}");
	}

	for op in ["/", "%"] {
		for (rhs, before, fault) in [("zero", "let zero = 0;", true), ("arg", "", false)] {
			let p = program(&fill_source(
				7,
				7,
				&format!("(i {op} {rhs}) as f64"),
				before,
			));
			let checked = fill_run(&p, BIG_FUEL, false, false, || {});
			let native = fill_run(&p, BIG_FUEL, true, false, || {});
			assert_eq!(checked.outcome.is_err(), fault);
			assert_eq!(native.outcome, checked.outcome);
			assert_eq!(native.tiles.calls, 0);
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_index_fill_benchmark_routes() {
	run_child("packed::index_fill::child_benchmark_routes");
}

#[test]
#[ignore = "native index fill worker"]
fn child_benchmark_routes() {
	require_child();
	for size in [1_000_000, 100_000_000] {
		execution();
		commit::take_tile_stats();
		let source = TIMED
			.replace("100_000_000", &size.to_string())
			.replace(r#"println!("{}", x[n - 1]);"#, "x[n - 1]");
		let p = program(&source);
		let header = fill_header(&p).unwrap();
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let mut s = Store::new(Limits {
			entries: 256,
			bytes: 1 << 30,
		})
		.unwrap();
		let arg = s.root_i64(0);
		let result = Executor::new()
			.unwrap()
			.invoke_code(&p.code, &mut s, main, &[&arg], 4 * size + 1_000_000)
			.unwrap();
		assert_eq!(s.import(&result).unwrap(), Value::F64(-1.25));
		let tiles = commit::take_tile_stats();
		assert_eq!(tiles.calls, size.div_ceil(LIVE_WIDTH));
		assert_eq!(tiles.staged_bytes, 0);
		let ready = counters(&p.code)
			.into_iter()
			.find(|r| r.header == header)
			.unwrap();
		assert_eq!(ready.exits, [1, 0, 0, 0]);
		s.root_release(result).unwrap();
		s.root_release(arg).unwrap();
	}
}

#[test]
fn packed_index_fill_simulator() {
	use crate::experimental_core::region::{simulate, EntryClass, Scalar, Status};

	let p = program(&fill_source(
		8,
		7,
		"((i + 1) + bias) as f64",
		"let bias = 9223372036854775802;",
	));
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let analyzed = analyze(&p.code, main).unwrap();
	let region = analyzed
		.iter()
		.filter_map(|(_, result)| result.as_ref().ok())
		.find(|r| r.fills().is_some())
		.unwrap();
	let function = p.code.function(main).unwrap();
	let collection = region.collection.unwrap();
	let proof = region.fills().unwrap();
	let mut store = store();
	let original: Vec<_> = (1..=8).map(|i| Value::F64(-f64::from(i))).collect();
	let destination = store.packed_array_for_test(crate::packed_array::Kind::F64, &original);
	let retained = store.root_retain(&store.export(destination)).unwrap();
	let mut window = vec![Value::Unit; function.slots as usize];
	for (&slot, entry) in region.slots.iter().zip(&region.entry) {
		if matches!(entry, EntryClass::Guard(Scalar::I64)) {
			window[slot as usize] = Value::I64(i64::MAX - 5);
		}
	}
	window[collection.slot as usize] = destination;
	window[proof.index as usize] = Value::I64(0);
	window[proof.limit as usize] = Value::I64(7);

	commit::set_tile_width_for_test(Some(3));
	let mut calls = Vec::new();
	let exit = commit::enter_write_pair(
		region,
		&mut window,
		&mut store,
		false,
		100,
		commit::ROOM_FOR_TEST,
		|r, frame, record, staged, source| {
			assert!(source.is_empty());
			calls.push((staged.len(), record.fuel));
			simulate::simulate_write_pair(r, frame, record, staged, source)
		},
	)
	.unwrap()
	.unwrap();
	commit::set_tile_width_for_test(None);
	assert_eq!(calls, [(3, 6), (3, 6)]);
	assert_eq!(exit.status, Status::Retry);
	assert_eq!(exit.fuel, 89);
	assert_eq!(window[proof.index as usize], Value::I64(5));
	let expected: Vec<_> = (0..8)
		.map(|row| {
			if row < 5 {
				((i64::MAX - 4 + row) as f64).to_bits()
			} else {
				(-(row as f64 + 1.0)).to_bits()
			}
		})
		.collect();
	assert_eq!(array_bits(&store, &retained), expected);
	store.root_release(retained).unwrap();
}
