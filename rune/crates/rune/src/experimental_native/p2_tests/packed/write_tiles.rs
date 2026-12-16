mod independent;
mod multicore;
mod wide;
use super::write_pair::{
	add_test_charge, assert_bits, invariant_coefficient_fixture, scalars, store_pc,
};
use super::write_three::assert_raw;
use super::*;
use crate::experimental_core::{
	error::Detail,
	heap::Store,
	region::{
		commit::{self, Exited, Refused, TileStats, ROOM_FOR_TEST},
		simulate, CollectionAccess, EntryClass, Region, Scalar, Status,
	},
};
use crate::experimental_native::{boundary::NativeRegion, lower};
use crate::packed_array::Kind;

const TILE: usize = 2;
const ROWS: usize = 5;
const DESTINATION: [f64; 6] = [41.0, -0.0, 43.0, 44.0, 45.0, 99.0];
const FIRST: [f64; 6] = [2.0, -0.0, f64::NAN, f64::INFINITY, 1.0, 97.0];
const AXPY: &str = "z[j] = z[j] + 0.5 * x[j];";
const FUSED: &str = "z[j] = x[j] * y[j] + x[j];";
const CARRIED: &str = "acc += x[j]; z[j] = acc;";
const ORDERED: [f64; 6] = [
	9_007_199_254_740_992.0,
	1.0,
	-9_007_199_254_740_992.0,
	1.0,
	1.0,
	97.0,
];
const SECOND: [f64; 6] = [4.0, -0.0, 7.0, -1.0, -0.0, 98.0];

fn source(body: &str) -> String {
	format!(
		r#"pub fn main(n) {{
	let z = std::num::Array::from_f64_vec([41.0, -0.0, 43.0, 44.0, 45.0, 99.0]);
	let x = std::num::Array::from_f64_vec([2.0, -0.0, 5.0, 8.0, 1.0, 97.0]);
	let y = std::num::Array::from_f64_vec([4.0, -0.0, 7.0, -1.0, -0.0, 98.0]);
	let acc = 1.0;
	let j = 0;
	while j < n {{
		{body}
		j += 1;
	}}
	(z[0], z[2], z[4], acc)
}}"#
	)
}

fn writer(
	regions: &[(
		u32,
		core::result::Result<Region, crate::experimental_core::region::RegionRefusal>,
	)],
) -> &Region {
	regions
		.iter()
		.find_map(|(_, result)| {
			result
				.as_ref()
				.ok()
				.filter(|r| r.writes_pair() || r.writes_three())
		})
		.unwrap()
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_write_tiles() {
	run_child("packed::write_tiles::child_packed_write_tiles");
}

#[test]
#[ignore = "native tiled writer worker"]
fn child_packed_write_tiles() {
	require_child();
	let bodies = [
		AXPY,
		"z[j] = z[j] + acc * x[j];",
		CARRIED,
		"acc += x[j]; z[j] = acc + -0.0;",
		"z[j] = x[j] * y[j] + x[j];",
	];
	for body in bodies {
		let p = program(&source(body));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let fixture = (body == "z[j] = z[j] + acc * x[j];")
			.then(|| invariant_coefficient_fixture(p.code.function(main).unwrap()));
		let (code, main) = fixture.as_ref().map_or((&p.code, main), |code| (code, 0));
		let regions = analyze(code, main).unwrap();
		let r = writer(&regions);
		let extra = add_test_charge(code.function(main).unwrap(), store_pc(r));
		for (code, function, stride) in [(code, main, 2), (&extra, 0, 3)] {
			let regions = analyze(code, function).unwrap();
			let region = writer(&regions);
			assert_eq!(
				lower::writer_prefix_limit(region).is_some(),
				stride == 2 && body.starts_with("z[j] = z[j]")
			);
			assert_eq!(
				lower::fused_prefix_limit(region).is_some(),
				stride == 2 && body == "z[j] = x[j] * y[j] + x[j];"
			);
			assert_eq!(
				lower::carried_prefix_limit(region).is_some(),
				stride == 2 && body == CARRIED
			);
			let compiled = lower::compile(region, 0).unwrap();
			let loaded = NativeRegion::load(&compiled).unwrap();
			assert_eq!(
				loaded.live_destination(),
				stride == 2
					&& (body == CARRIED || body == FUSED || body.starts_with("z[j] = z[j]"))
			);
			let f = code.function(function).unwrap();
			fuel_sweep(f, region, &loaded, stride, ROWS, &FIRST);
			if lower::carried_prefix_limit(region).is_some() {
				fuel_sweep(f, region, &loaded, stride, 4, &ORDERED);
			}

			execution();
			commit::set_tile_width_for_test(Some(TILE));
			let args = [Arg::I(ROWS as i64)];
			let complete = plain(code, function, &args, BIG_FUEL);
			let spent = BIG_FUEL - complete.fuel_left.unwrap();
			for fuel in 0..=spent + 1 {
				let checked = plain(code, function, &args, fuel);
				hook::install(code);
				let sim = invoke(code, function, &args, fuel);
				hook::uninstall();
				assert_eq!(sim, checked, "{body} simulator fuel {fuel}");
				assert_eq!(
					native(code, function, &args, fuel),
					checked,
					"{body} native fuel {fuel}"
				);
			}
			commit::set_tile_width_for_test(None);
		}
		let loaded = NativeRegion::load(&lower::compile(r, 0).unwrap()).unwrap();
		if !loaded.live_destination() {
			torn_tiles(code.function(main).unwrap(), r, &loaded);
		}
		guards(code.function(main).unwrap(), r, &loaded);
		checkpoint_resume(code, main, r.header, loaded.live_destination());
		if body == FUSED {
			fused_canceled_destination(code, main, r);
		}
		short_source(body);
	}
}

struct Fixture {
	store: Store,
	window: Vec<Value>,
	destination: Value,
	sources: [Value; 2],
	index: u32,
	source_slot: u32,
	third_slot: Option<u32>,
}

impl Fixture {
	fn new(f: &Function, r: &Region) -> Self {
		Self::with_arrays(store(), f, r, ROWS, [&DESTINATION, &FIRST, &SECOND])
	}

	fn with_arrays(
		mut store: Store,
		f: &Function,
		r: &Region,
		rows: usize,
		arrays: [&[f64]; 3],
	) -> Self {
		let [destination, first, second] = arrays.map(|array| {
			let values: Vec<_> = array.iter().copied().map(Value::F64).collect();
			store.packed_array_for_test(Kind::F64, &values)
		});
		let c = r.collection.unwrap();
		let (proof, third_slot) = match c.access {
			CollectionAccess::WritePair(proof) => (proof, None),
			CollectionAccess::WriteThree { source, proof } => (proof, Some(source)),
			_ => unreachable!(),
		};
		let source_slot = c.second.unwrap();
		let mut window = vec![Value::Unit; f.slots as usize];
		for (&slot, entry) in r.slots.iter().zip(&r.entry) {
			if matches!(entry, EntryClass::Guard(Scalar::F64)) {
				window[slot as usize] = Value::F64(1.0);
			}
		}
		window[c.slot as usize] = destination;
		window[source_slot as usize] = first;
		if let Some(slot) = third_slot {
			window[slot as usize] = second;
		}
		window[proof.index as usize] = Value::I64(0);
		window[proof.limit as usize] = Value::I64(rows as i64);
		Self {
			store,
			window,
			destination,
			sources: [first, second],
			index: proof.index,
			source_slot,
			third_slot,
		}
	}

	fn run(
		&mut self,
		region: &Region,
		loaded: &NativeRegion,
		fuel: usize,
		sim: bool,
		mut alter: impl FnMut(
			&mut [i64],
			&mut crate::experimental_core::region::abi::ExitRecord,
			&[f64],
		),
	) -> core::result::Result<Exited, Refused> {
		let mut call = |r: &Region,
		                frame: &mut [i64],
		                record: &mut _,
		                dest: &mut [f64],
		                x: &[f64],
		                y: Option<&[f64]>| {
			let status = match (sim, y) {
				(true, None) => simulate::simulate_write_pair(r, frame, record, dest, x),
				(true, Some(y)) => simulate::simulate_write_three(r, frame, record, dest, [x, y]),
				(false, None) => loaded.call_write_pair(frame, record, dest, x).unwrap(),
				(false, Some(y)) => loaded.call_write_three(frame, record, dest, x, y).unwrap(),
			};
			alter(frame, record, dest);
			status
		};
		let run = if region.writes_three() && !sim && loaded.live_destination() {
			commit::enter_live_write_three(
				region,
				&mut self.window,
				&mut self.store,
				false,
				fuel,
				ROOM_FOR_TEST,
				|r, frame, record, dest, [x, y]| Some(call(r, frame, record, dest, x, Some(y))),
			)
		} else if region.writes_three() {
			commit::enter_write_three(
				region,
				&mut self.window,
				&mut self.store,
				false,
				fuel,
				ROOM_FOR_TEST,
				|r, frame, record, dest, [x, y]| call(r, frame, record, dest, x, Some(y)),
			)
		} else if !sim && loaded.live_destination() {
			commit::enter_live_write_pair(
				region,
				&mut self.window,
				&mut self.store,
				false,
				fuel,
				ROOM_FOR_TEST,
				|r, frame, record, dest, x| Some(call(r, frame, record, dest, x, None)),
			)
		} else {
			commit::enter_write_pair(
				region,
				&mut self.window,
				&mut self.store,
				false,
				fuel,
				ROOM_FOR_TEST,
				|r, frame, record, dest, x| call(r, frame, record, dest, x, None),
			)
		};
		run.unwrap()
	}

	fn assert_same(&self, expected: &Self, region: &Region) {
		for &slot in &region.slots {
			match (self.window[slot as usize], expected.window[slot as usize]) {
				(Value::F64(a), Value::F64(b)) => assert_bits(&[a], &[b]),
				(a, b) => assert_eq!(a, b),
			}
		}
		assert_bits(
			scalars(&self.store, self.destination),
			scalars(&expected.store, expected.destination),
		);
		assert_bits(
			scalars(&self.store, self.sources[0]),
			scalars(&expected.store, expected.sources[0]),
		);
		assert_bits(scalars(&self.store, self.sources[1]), &SECOND);
	}
}

fn assert_released(stats: TileStats, live: bool) {
	assert_eq!(
		stats.peak_bytes,
		if live { 0 } else { TILE * size_of::<f64>() }
	);
	assert_eq!(stats.bytes_after_release, 0);
}

fn fuel_sweep(
	f: &Function,
	r: &Region,
	loaded: &NativeRegion,
	stride: usize,
	rows: usize,
	first: &[f64],
) {
	let compare_raw = loaded.live_destination() || lower::fused_prefix_limit(r).is_some();
	let fixture = || Fixture::with_arrays(store(), f, r, rows, [&DESTINATION, first, &SECOND]);
	for fuel in 0..=stride * rows + 2 {
		let mut whole = fixture();
		let expected = whole.run(r, loaded, fuel, false, |_, _, _| {}).unwrap();
		let mut native: Vec<(Vec<i64>, crate::experimental_core::region::abi::ExitRecord)> =
			Vec::new();
		for sim in [false, true] {
			let mut calls_seen = 0;
			let mut tiled = fixture();
			let alias = tiled
				.store
				.root_retain(&tiled.store.export(tiled.destination))
				.unwrap();
			let room = tiled.store.native_snapshot_room();
			commit::take_tile_stats();
			commit::set_tile_width_for_test(Some(TILE));
			let actual = tiled
				.run(r, loaded, fuel, sim, |frame, record, _| {
					if !compare_raw {
						return;
					}
					if sim {
						let (expected_frame, expected_record) = &native[calls_seen];
						assert_raw(r, (frame, *record), (expected_frame, *expected_record));
					} else {
						native.push((frame.to_vec(), *record));
					}
					calls_seen += 1;
				})
				.unwrap();
			assert_eq!(native.len(), calls_seen);
			commit::set_tile_width_for_test(None);
			assert_eq!(actual, expected, "fuel {fuel} simulator {sim}");
			tiled.assert_same(&whole, r);
			assert_bits(scalars(&tiled.store, tiled.sources[0]), first);
			assert_bits(
				scalars(&tiled.store, tiled.store.import(&alias).unwrap()),
				scalars(&whole.store, whole.destination),
			);
			assert_eq!(tiled.store.native_snapshot_room(), room);
			let stats = commit::take_tile_stats();
			assert_released(stats, !sim && loaded.live_destination());
			let index = (fuel / stride).min(rows);
			let written = index + usize::from(index < rows && fuel % stride == 2);
			assert_eq!(stats.committed_bytes, written * size_of::<f64>());
			let calls = if fuel == 0 {
				1
			} else {
				fuel.div_ceil(stride * TILE).min(rows.div_ceil(TILE))
			};
			assert_eq!(stats.calls, calls, "{fuel} stride {stride}");
			assert_eq!(stats.boundaries, calls - 1);
		}
	}
}

fn torn_tiles(f: &Function, r: &Region, loaded: &NativeRegion) {
	let mut prefix = Fixture::new(f, r);
	let prefix_exit = prefix
		.run(r, loaded, 2 * TILE, false, |_, _, _| {})
		.unwrap();
	assert_eq!(prefix_exit.status, Status::Fuel);
	for torn in [1, 2] {
		for plant in 0..6 {
			let mut tiled = Fixture::new(f, r);
			let room = tiled.store.native_snapshot_room();
			let local = r.slots.binary_search(&tiled.index).unwrap();
			let mut calls = 0;
			commit::take_tile_stats();
			commit::set_tile_width_for_test(Some(TILE));
			let result = tiled.run(r, loaded, 100, false, |frame, record, staged| {
				calls += 1;
				if calls != torn {
					return;
				}
				assert_ne!(
					staged[0].to_bits(),
					DESTINATION[(torn - 1) * TILE].to_bits()
				);
				match plant {
					0 => frame[r.cells()] -= 1,
					1 => {
						frame[r.cells()] -= 1;
						frame[local] -= 1;
					}
					2 => record.fuel = 1,
					3 => record.pc = u32::MAX,
					4 => record.written ^= 1 << local,
					5 => record.reserved = 1,
					_ => unreachable!(),
				}
			});
			commit::set_tile_width_for_test(None);
			assert_eq!(calls, torn);
			assert_eq!(tiled.store.native_snapshot_room(), room);
			let stats = commit::take_tile_stats();
			assert_released(stats, false);
			assert_eq!(stats.staged_bytes, torn * TILE * 8);
			assert_eq!(stats.committed_bytes, (torn - 1) * TILE * 8);
			if torn == 1 {
				assert_eq!(result, Err(Refused::InvalidExit));
				tiled.assert_same(&Fixture::new(f, r), r);
			} else {
				let checkpoint = result.unwrap();
				assert_eq!(checkpoint.status, Status::Replay);
				assert!(checkpoint.rejected_tile);
				assert_eq!(
					(checkpoint.pc, checkpoint.fuel),
					(r.header as usize, 100 - 2 * TILE)
				);
				tiled.assert_same(&prefix, r);
			}
		}
	}
}

fn guards(f: &Function, r: &Region, loaded: &NativeRegion) {
	commit::set_tile_width_for_test(Some(TILE));
	for room in [TILE * 8, TILE * 8 - 1] {
		let mut tiled = Fixture::new(f, r);
		tiled.store.limit_native_room_for_test(room);
		commit::take_tile_stats();
		let result = tiled.run(r, loaded, 100, false, |_, _, _| {});
		let stats = commit::take_tile_stats();
		if room == TILE * 8 {
			assert_eq!(result.unwrap().status, Status::Continue);
			assert_released(stats, loaded.live_destination());
		} else {
			assert_eq!(result, Err(Refused::Store));
			assert_eq!(stats, TileStats::default());
		}
		assert_eq!(tiled.store.native_snapshot_room(), room);
	}
	let mut reader = Fixture::new(f, r);
	reader.store.set_readers_for_test(reader.destination, 1);
	assert_eq!(
		reader.run(r, loaded, 100, false, |_, _, _| unreachable!()),
		Err(Refused::Store)
	);
	for candidate in [Some(reader.source_slot), reader.third_slot]
		.into_iter()
		.flatten()
	{
		let mut alias = Fixture::new(f, r);
		alias.window[candidate as usize] = alias.destination;
		assert_eq!(
			alias.run(r, loaded, 100, false, |_, _, _| unreachable!()),
			Err(Refused::Store)
		);
	}
	if r.writes_three() {
		let mut same_source = Fixture::new(f, r);
		same_source.window[same_source.third_slot.unwrap() as usize] = same_source.sources[0];
		assert_eq!(
			same_source
				.run(r, loaded, 100, false, |_, _, _| {})
				.unwrap()
				.status,
			Status::Continue
		);
	}
	commit::set_tile_width_for_test(None);
}

fn checkpoint_resume(code: &Code, main: u32, header: u32, live: bool) {
	execution();
	let args = [Arg::I(ROWS as i64)];
	let checked = plain(code, main, &args, BIG_FUEL);
	commit::set_tile_width_for_test(Some(TILE));
	if !live {
		cache::inject_write_exit_at_call_for_test(2);
		commit::take_tile_stats();
		assert_eq!(native(code, main, &args, BIG_FUEL), checked);
		let stats = commit::take_tile_stats();
		assert_released(stats, false);
		assert_eq!((stats.calls, stats.committed_bytes), (2, TILE * 8));
		let row = counters(code)
			.into_iter()
			.find(|row| row.header == header)
			.unwrap();
		assert_eq!(row.state, State::Poisoned);
		assert_eq!(row.exits, [0, 0, 0, 1]);
	}

	execution();
	commit::take_tile_stats();
	commit::cancel_after_tile_for_test();
	let canceled = native(code, main, &args, BIG_FUEL);
	let spent = BIG_FUEL - canceled.fuel_left.unwrap();
	cancel_at_charge_for_test(Some(spent));
	assert_eq!(canceled, plain(code, main, &args, BIG_FUEL));
	assert!(
		matches!(canceled.outcome, Outcome::Failure { ref error, .. } if error.kind == ErrorKind::Cancelled)
	);
	assert_eq!(commit::take_tile_stats().committed_bytes, TILE * 8);
	commit::set_tile_width_for_test(None);
}

/// Compare the retained destination at the first cancellation checkpoint.
fn fused_canceled_destination(code: &Code, main: u32, region: &Region) {
	execution();
	commit::set_tile_width_for_test(Some(TILE));
	let mut storage = store();
	let mut executor = Executor::new().unwrap();
	let limit = storage.root_i64(ROWS as i64);
	cache::capture_live_write_destination_for_test();
	commit::take_tile_stats();
	commit::cancel_after_tile_for_test();
	let canceled = executor
		.invoke_code(code, &mut storage, main, &[&limit], BIG_FUEL)
		.unwrap_err();
	let stats = commit::take_tile_stats();
	commit::set_tile_width_for_test(None);
	assert_eq!(canceled.error.kind, ErrorKind::Cancelled);
	assert!(executor.is_idle() && canceled.cleanup_error.is_none());
	assert_eq!(
		(stats.calls, stats.committed_bytes),
		(1, TILE * size_of::<f64>())
	);
	let (alias, _) = cache::take_live_write_destination_for_test();
	let actual = scalars(&storage, storage.import(&alias).unwrap());

	// The checked fixture preserves the lowered loop and its source locations,
	// and takes its arrays from the harness so they survive frame cleanup.
	let checked = super::write_three::checked_body(code.function(main).unwrap(), region);
	let prologue_charges = checked.function(0).unwrap().instructions()[..region.header as usize]
		.iter()
		.filter(|inst| inst.is_charged())
		.count();
	let mut oracle = store();
	let first = [2.0, -0.0, 5.0, 8.0, 1.0, 97.0];
	let [z, x, y] = super::write_three::arrays(&mut oracle, [&DESTINATION, &first, &SECOND])
		.map(|value| oracle.export(value));
	let retained = oracle.root_retain(&z).unwrap();
	let n = oracle.root_i64(ROWS as i64);
	let mut interpreter = Executor::new().unwrap();
	interpreter.set_native_enabled(false);
	cancel_at_charge_for_test(Some(prologue_charges + 2 * TILE));
	let expected = interpreter
		.invoke_code(&checked, &mut oracle, 0, &[&z, &x, &y, &n], BIG_FUEL)
		.unwrap_err();
	assert_eq!(expected.error, canceled.error);
	assert!(interpreter.is_idle() && expected.cleanup_error.is_none());
	let values = scalars(&oracle, oracle.import(&retained).unwrap());
	let mut after_first_tile = DESTINATION;
	after_first_tile[..TILE].copy_from_slice(&[10.0, 0.0]);
	assert_bits(values, &after_first_tile);
	assert_bits(actual, values);
	oracle.root_release(retained).unwrap();
	storage.root_release(alias).unwrap();
}

fn short_source(body: &str) {
	let p = program(&source(body).replace("[2.0, -0.0, 5.0, 8.0, 1.0, 97.0]", "[2.0, -0.0, 5.0]"));
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let fixture = (body == "z[j] = z[j] + acc * x[j];")
		.then(|| invariant_coefficient_fixture(p.code.function(main).unwrap()));
	let (code, main) = fixture.as_ref().map_or((&p.code, main), |code| (code, 0));
	let regions = analyze(code, main).unwrap();
	let header = writer(&regions).header;
	execution();
	let args = [Arg::I(ROWS as i64)];
	let expected = plain(code, main, &args, BIG_FUEL);
	assert!(
		matches!(expected.outcome, Outcome::Failure { ref error, .. }
		if error.kind == ErrorKind::IndexOutOfBounds)
	);
	commit::take_tile_stats();
	commit::set_tile_width_for_test(Some(TILE));
	assert_eq!(native(code, main, &args, BIG_FUEL), expected);
	assert_eq!(commit::take_tile_stats(), TileStats::default());
	let row = counters(code)
		.into_iter()
		.find(|row| row.header == header)
		.unwrap();
	assert_eq!(row.entries, 0);
	commit::set_tile_width_for_test(None);
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_write_tile_threshold() {
	run_child("packed::write_tiles::child_packed_write_tile_threshold");
}

#[test]
#[ignore = "native tiled writer threshold worker"]
fn child_packed_write_tile_threshold() {
	require_child();
	const THRESHOLD: usize = 65_536;
	const SMALL: usize = 1_024;
	let x = vec![2.0; THRESHOLD + 2];
	let y = vec![4.0; x.len()];
	for (name, body) in [
		("axpy", AXPY),
		("cumsum", CARRIED),
		("cumsum-nonprefix", "acc += x[j]; z[j] = acc + -0.0;"),
		("fused", "z[j] = x[j] * y[j] + x[j];"),
	] {
		let p = program(&source(body));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let r = writer(&regions);
		assert_eq!(lower::writer_prefix_limit(r).is_some(), name == "axpy");
		let loaded = NativeRegion::load(&lower::compile(r, 0).unwrap()).unwrap();
		let live = matches!(name, "axpy" | "cumsum" | "fused");
		assert_eq!(loaded.live_destination(), live);
		let width = if live { 16_384 } else { SMALL };
		let old: Vec<_> = (0..x.len())
			.map(|i| {
				if name == "axpy" {
					41.0 + 4.0 * i as f64
				} else {
					41.0
				}
			})
			.collect();
		let function = p.code.function(main).unwrap();
		let new_store = || {
			Store::new(crate::experimental_core::heap::Limits {
				entries: 256,
				bytes: 8 << 20,
			})
			.unwrap()
		};
		let fixture = |rows| Fixture::with_arrays(new_store(), function, r, rows, [&old, &x, &y]);
		let check_output = |values: &[f64], count| {
			for (index, &value) in values.iter().enumerate() {
				let expected = if index >= count {
					old[index]
				} else {
					match name {
						"axpy" => old[index] + 1.0,
						"cumsum" | "cumsum-nonprefix" => 1.0 + 2.0 * (index + 1) as f64,
						_ => 10.0,
					}
				};
				assert_eq!(value.to_bits(), expected.to_bits(), "{name} at {index}");
			}
		};

		for rows in [THRESHOLD - 1, THRESHOLD, THRESHOLD + 1] {
			let mut f = fixture(rows);
			let alias = f.store.root_retain(&f.store.export(f.destination)).unwrap();
			let room = f.store.native_snapshot_room();
			commit::take_tile_stats();
			commit::take_write_pair_bytes();
			let exit = f.run(r, &loaded, BIG_FUEL, false, |_, _, _| {}).unwrap();
			assert_eq!(
				(exit.status, exit.fuel),
				(Status::Continue, BIG_FUEL - 2 * rows - 1)
			);
			check_output(scalars(&f.store, f.store.import(&alias).unwrap()), rows);
			assert_eq!(f.store.native_snapshot_room(), room);
			let stats = commit::take_tile_stats();
			let whole = commit::take_write_pair_bytes();
			if rows < THRESHOLD {
				assert_eq!(stats, TileStats::default());
				assert_eq!(whole, (rows * 8, rows * 8));
			} else {
				assert_eq!(whole, (0, 0));
				assert_eq!(
					stats,
					TileStats {
						calls: rows.div_ceil(width),
						boundaries: rows.div_ceil(width) - 1,
						staged_bytes: if live { 0 } else { rows * 8 },
						copied_out_bytes: if live { 0 } else { rows * 8 },
						committed_bytes: rows * 8,
						peak_bytes: if live { 0 } else { SMALL * 8 },
						last_rows: (rows - 1) % width + 1,
						bytes_after_release: 0,
					}
				);
			}
			std::println!("TILE-THRESHOLD {name} {rows} whole={whole:?} {stats:?}");
		}

		if matches!(name, "axpy" | "fused") {
			let code = add_test_charge(function, store_pc(r));
			let regions = analyze(&code, 0).unwrap();
			let uncertified = writer(&regions);
			let staged = NativeRegion::load(&lower::compile(uncertified, 0).unwrap()).unwrap();
			assert!(!staged.live_destination());
			let mut f = Fixture::with_arrays(
				new_store(),
				code.function(0).unwrap(),
				uncertified,
				THRESHOLD,
				[&old, &x, &y],
			);
			commit::take_tile_stats();
			let exit = f
				.run(uncertified, &staged, BIG_FUEL, false, |_, _, _| {})
				.unwrap();
			assert_eq!(
				(exit.status, exit.fuel),
				(Status::Continue, BIG_FUEL - 3 * THRESHOLD - 1)
			);
			check_output(scalars(&f.store, f.destination), THRESHOLD);
			let stats = commit::take_tile_stats();
			assert_eq!((stats.calls, stats.boundaries), (64, 63));
			assert_eq!(
				(stats.peak_bytes, stats.staged_bytes, stats.copied_out_bytes),
				(SMALL * 8, THRESHOLD * 8, THRESHOLD * 8)
			);
			std::println!("TILE-THRESHOLD {name}-uncertified {THRESHOLD} {stats:?}");
		}

		// The first seam and the single-element tail both preserve the charged prefix.
		for fuel in [
			2 * SMALL - 1,
			2 * SMALL,
			2 * SMALL + 1,
			2 * width - 1,
			2 * width,
			2 * width + 1,
			2 * THRESHOLD - 1,
			2 * THRESHOLD,
			2 * THRESHOLD + 1,
			2 * THRESHOLD + 2,
		] {
			let mut f = fixture(THRESHOLD + 1);
			let alias = f.store.root_retain(&f.store.export(f.destination)).unwrap();
			commit::take_tile_stats();
			let exit = f.run(r, &loaded, fuel, false, |_, _, _| {}).unwrap();
			assert_eq!((exit.status, exit.fuel), (Status::Fuel, 0));
			check_output(scalars(&f.store, f.store.import(&alias).unwrap()), fuel / 2);
			f.store.root_release(alias).unwrap();
			assert_eq!(commit::take_tile_stats().committed_bytes, (fuel / 2) * 8);
		}
		let mut f = fixture(THRESHOLD);
		commit::cancel_after_tile_for_test();
		let exit = f.run(r, &loaded, BIG_FUEL, false, |_, _, _| {}).unwrap();
		cancel_at_charge_for_test(None);
		assert_eq!(
			(exit.status, exit.fuel),
			(Status::Replay, BIG_FUEL - 2 * width)
		);
		check_output(scalars(&f.store, f.destination), width);

		let mut reader = fixture(THRESHOLD);
		reader.store.set_readers_for_test(reader.destination, 1);
		assert_eq!(
			reader.run(r, &loaded, BIG_FUEL, false, |_, _, _| unreachable!()),
			Err(Refused::Store)
		);

		for (rows, room, permits) in [
			(THRESHOLD - 1, SMALL * 8, false),
			(THRESHOLD, SMALL * 8 - 1, false),
			(THRESHOLD, SMALL * 8, true),
		] {
			let mut f = fixture(rows);
			f.store.limit_native_room_for_test(room);
			let exit = f.run(r, &loaded, BIG_FUEL, false, |_, _, _| {});
			if permits {
				assert_eq!(exit.unwrap().status, Status::Continue);
				check_output(scalars(&f.store, f.destination), rows);
			} else {
				assert_eq!(exit, Err(Refused::Store));
				check_output(scalars(&f.store, f.destination), 0);
			}
			assert_eq!(f.store.native_snapshot_room(), room);
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_carried_write_only_proof() {
	run_child("packed::write_tiles::child_carried_write_only_proof");
}

#[test]
#[ignore = "native carried write-only proof worker"]
fn child_carried_write_only_proof() {
	use crate::experimental_native::audit;
	use cranelift_codegen::{
		cursor::{Cursor, FuncCursor},
		ir::{types, InstBuilder, InstructionData, MemFlagsData, Opcode},
	};

	require_child();
	let text = std::env::var_os("RNX_CARRIED_SOURCE").map_or_else(
		|| source(CARRIED),
		|path| std::fs::read_to_string(path).unwrap(),
	);
	let p = program(&text);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let region = regions
		.iter()
		.filter_map(|(_, r)| r.as_ref().ok())
		.find(|r| lower::carried_prefix_limit(r).is_some())
		.unwrap();
	let isa = lower::shared_isa().unwrap();
	let ir = lower::build(region, &isa).unwrap();
	let map = audit::AccessMap::of(region);
	assert!(audit::ir(&ir, &map).is_ok());
	assert!(audit::write_only_carried(&ir, &map));

	let params = ir.dfg.block_params(ir.layout.entry_block().unwrap());
	let [frame, record, destination, _, _, _] = *params else {
		unreachable!()
	};
	let stores: Vec<_> = ir
		.layout
		.blocks()
		.flat_map(|block| ir.layout.block_insts(block))
		.filter(|&inst| {
			let InstructionData::Store { args, .. } = ir.dfg.insts[inst] else {
				return false;
			};
			![frame, record].contains(&ir.dfg.resolve_aliases(args[1]))
		})
		.collect();
	let &[prefix, fallback] = stores.as_slice() else {
		unreachable!()
	};
	let exit = ir
		.layout
		.blocks()
		.filter_map(|block| ir.layout.last_inst(block))
		.find(|&inst| ir.dfg.insts[inst].opcode() == Opcode::Return)
		.unwrap();
	for (location, at) in [("prefix", prefix), ("fallback", fallback), ("exit", exit)] {
		let mut plant = ir.clone();
		FuncCursor::new(&mut plant).at_inst(at).ins().load(
			types::I64,
			MemFlagsData::trusted(),
			destination,
			0,
		);
		assert!(audit::ir(&plant, &map).is_ok(), "{location}");
		assert!(!audit::write_only_carried(&plant, &map), "{location}");
		std::println!("PLANT destination read in {location} rejected");
	}

	let loaded = NativeRegion::load(&lower::compile(region, 0).unwrap()).unwrap();
	assert!(loaded.live_destination());
	let mut alias = Fixture::new(p.code.function(main).unwrap(), region);
	assert_ne!(region.collection.unwrap().slot, alias.source_slot);
	alias.window[alias.source_slot as usize] = alias.destination;
	commit::set_tile_width_for_test(Some(TILE));
	commit::take_tile_stats();
	assert_eq!(
		alias.run(region, &loaded, BIG_FUEL, false, |_, _, _| unreachable!()),
		Err(Refused::Store)
	);
	assert_eq!(commit::take_tile_stats(), TileStats::default());
	assert_bits(scalars(&alias.store, alias.destination), &DESTINATION);
	commit::set_tile_width_for_test(None);
	std::println!("PLANT runtime shared destination/source owner rejected");
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_live_write_failure() {
	run_child("packed::write_tiles::child_packed_live_write_failure");
}

#[test]
#[ignore = "native in-place writer failure worker"]
fn child_packed_live_write_failure() {
	require_child();
	for body in [CARRIED, AXPY, FUSED] {
		live_write_failure(body);
	}
}

fn live_write_failure(body: &str) {
	let text = source(body).replace("2.0, -0.0, 5.0, 8.0", "2.0, 3.0, 5.0, 8.0");
	let p = program(&text);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let region = writer(&regions);
	let slot = region.collection.unwrap().slot;
	let n = ROWS as i64;

	for call in [1, 2] {
		for corruption in 0..if body == FUSED { 3 } else { 2 } {
			execution();
			let mut store = store();
			let mut executor = Executor::new().unwrap();
			let limit = store.root_i64(n);
			let invalid = cache::invalid_exits();
			commit::set_tile_width_for_test(Some(TILE));
			commit::take_tile_stats();
			cache::capture_live_write_destination_for_test();
			match corruption {
				0 => cache::inject_write_exit_at_call_for_test(call),
				1 => cache::inject_live_bad_count_for_test(call),
				_ => cache::inject_fused_bad_status_for_test(call),
			}
			let failure = executor
				.invoke_code(&p.code, &mut store, main, &[&limit], BIG_FUEL)
				.expect_err("native writes must not replay on a malformed exit");
			assert!(executor.is_idle());
			assert!(failure.cleanup_error.is_none());
			assert_eq!(failure.error.kind, ErrorKind::InvalidCode);
			let (alias, entry_fuel) = cache::take_live_write_destination_for_test();
			let lo = (call - 1) * TILE;
			let hi = call * TILE;
			let checkpoint_fuel = entry_fuel - 2 * lo;
			assert_eq!(failure.remaining_work, Some(checkpoint_fuel));
			assert_eq!(
				failure.error.detail,
				Detail::NativePackedWriteExit {
					slot,
					lo,
					hi,
					checkpoint_fuel,
				}
			);
			assert_eq!(
				failure.error.message(&p).to_string(),
				format!(
				"native packed write contract violation at destination slot {slot}, tile [{lo}, {hi})"
			)
			);
			let actual = scalars(&store, store.import(&alias).unwrap());
			let mut expected = DESTINATION;
			let mut acc = 1.0;
			for (row, (value, input)) in expected[..hi]
				.iter_mut()
				.zip([2.0, 3.0, 5.0, 8.0])
				.enumerate()
			{
				if body == AXPY {
					*value += 0.5 * input;
				} else if body == FUSED {
					*value = input * SECOND[row] + input;
				} else {
					acc += input;
					*value = acc;
				}
			}
			assert_bits(actual, &expected);
			store.root_release(alias).unwrap();
			assert_eq!(cache::invalid_exits(), invalid + 1);
			let ready = counters(&p.code)
				.into_iter()
				.find(|row| row.header == region.header)
				.unwrap();
			assert_eq!(ready.state, State::Poisoned);
			assert_eq!(ready.entries, 0);
			let stats = commit::take_tile_stats();
			assert_eq!(stats.calls, call);
			assert_eq!(stats.committed_bytes, lo * size_of::<f64>());
		}
	}

	let checked = plain(&p.code, main, &[Arg::I(n)], BIG_FUEL);
	for call in [1, 2] {
		execution();
		commit::take_tile_stats();
		let invalid = cache::invalid_exits();
		cache::inject_live_boundary_refusal_for_test(call);
		assert_eq!(native(&p.code, main, &[Arg::I(n)], BIG_FUEL), checked);
		let stats = commit::take_tile_stats();
		assert_eq!(
			(stats.calls, stats.committed_bytes),
			(call - 1, (call - 1) * TILE * 8)
		);
		assert_eq!(stats.staged_bytes, 0);
		assert_eq!(cache::invalid_exits(), invalid);
		let ready = counters(&p.code)
			.into_iter()
			.find(|row| row.header == region.header)
			.unwrap();
		assert_eq!(ready.state, State::Live);
		assert_eq!(ready.entries, (call - 1) as u64);
		// The checked continuation revisits the header with a nonzero index,
		// and any later native offers refuse without running a tile.
		assert_ne!(ready.refused_store, 0);
	}
	std::println!("LIVE-WRITE-FAILURE {body} passed");
	commit::set_tile_width_for_test(None);
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_live_axpy_proof() {
	run_child("packed::write_tiles::child_packed_live_axpy_proof");
}

#[test]
#[ignore = "native live AXPY proof worker"]
fn child_packed_live_axpy_proof() {
	use crate::experimental_native::audit;
	use cranelift_codegen::{control::ControlPlane, Context};

	require_child();
	let text = std::env::var_os("RNX_AXPY_SOURCE").map_or_else(
		|| source(AXPY),
		|path| std::fs::read_to_string(path).unwrap(),
	);
	let p = program(&text);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let region = regions
		.iter()
		.filter_map(|(_, r)| r.as_ref().ok())
		.find(|r| lower::writer_prefix_limit(r).is_some())
		.unwrap();
	let isa = lower::shared_isa().unwrap();
	let mut ctx = Context::for_function(lower::build(region, &isa).unwrap());
	let map = audit::AccessMap::of(region);
	assert!(audit::ir(&ctx.func, &map).is_ok());
	audit::axpy_live_plants(&ctx.func, &map);
	ctx.optimize(&*isa, &mut ControlPlane::default()).unwrap();
	lower::pair_hoist::apply(&mut ctx.func, lower::writer_prefix_limit(region).unwrap()).unwrap();
	let map = map.optimized();
	assert!(audit::ir(&ctx.func, &map).is_ok());
	audit::axpy_live_plants(&ctx.func, &map);
	assert!(NativeRegion::load(&lower::compile(region, 0).unwrap())
		.unwrap()
		.live_destination());
}
