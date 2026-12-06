use super::write_pair::{
	add_test_charge, assert_bits, invariant_coefficient_fixture, scalars, store_pc,
};
use super::write_three::assert_raw;
use super::*;
use crate::experimental_core::{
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
		"z[j] = z[j] + 0.5 * x[j];",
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
		torn_tiles(code.function(main).unwrap(), r, &loaded);
		guards(code.function(main).unwrap(), r, &loaded);
		checkpoint_resume(code, main, r.header);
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
		let run = if region.writes_three() {
			commit::enter_write_three(
				region,
				&mut self.window,
				&mut self.store,
				false,
				fuel,
				ROOM_FOR_TEST,
				|r, frame, record, dest, [x, y]| call(r, frame, record, dest, x, Some(y)),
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

fn assert_released(stats: TileStats) {
	assert_eq!(stats.peak_bytes, TILE * size_of::<f64>());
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
	let compare_raw =
		lower::fused_prefix_limit(r).is_some() || lower::carried_prefix_limit(r).is_some();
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
			assert_released(stats);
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
			assert_released(stats);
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
			assert_released(stats);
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

fn checkpoint_resume(code: &Code, main: u32, header: u32) {
	execution();
	let args = [Arg::I(ROWS as i64)];
	let checked = plain(code, main, &args, BIG_FUEL);
	commit::set_tile_width_for_test(Some(TILE));
	cache::inject_write_exit_at_call_for_test(2);
	commit::take_tile_stats();
	assert_eq!(native(code, main, &args, BIG_FUEL), checked);
	let stats = commit::take_tile_stats();
	assert_released(stats);
	assert_eq!((stats.calls, stats.committed_bytes), (2, TILE * 8));
	let row = counters(code)
		.into_iter()
		.find(|row| row.header == header)
		.unwrap();
	assert_eq!(row.state, State::Poisoned);
	assert_eq!(row.exits, [0, 0, 0, 1]);

	execution();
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
	const WIDTH: usize = 1_024;
	let old = vec![41.0; THRESHOLD + 2];
	let x = vec![2.0; old.len()];
	let y = vec![4.0; old.len()];
	for (name, body) in [
		("axpy", "z[j] = z[j] + 0.5 * x[j];"),
		("cumsum", "acc += x[j]; z[j] = acc + -0.0;"),
		("fused", "z[j] = x[j] * y[j] + x[j];"),
	] {
		let p = program(&source(body));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let r = writer(&regions);
		assert_eq!(lower::writer_prefix_limit(r).is_some(), name == "axpy");
		let loaded = NativeRegion::load(&lower::compile(r, 0).unwrap()).unwrap();
		let function = p.code.function(main).unwrap();
		let fixture = |rows| {
			let store = Store::new(crate::experimental_core::heap::Limits {
				entries: 256,
				bytes: 8 << 20,
			})
			.unwrap();
			Fixture::with_arrays(store, function, r, rows, [&old, &x, &y])
		};
		let check_output = |values: &[f64], count| {
			for (index, &value) in values.iter().enumerate() {
				let expected = if index >= count {
					41.0
				} else {
					match name {
						"axpy" => 42.0,
						"cumsum" => 1.0 + 2.0 * (index + 1) as f64,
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
						calls: rows.div_ceil(WIDTH),
						boundaries: rows.div_ceil(WIDTH) - 1,
						staged_bytes: rows * 8,
						committed_bytes: rows * 8,
						peak_bytes: WIDTH * 8,
						last_rows: (rows - 1) % WIDTH + 1,
						bytes_after_release: 0,
					}
				);
			}
			std::println!("TILE-THRESHOLD {name} {rows} whole={whole:?} {stats:?}");
		}

		// The first seam and the single-element tail both preserve the charged prefix.
		for fuel in [
			2 * WIDTH - 1,
			2 * WIDTH,
			2 * WIDTH + 1,
			2 * THRESHOLD - 1,
			2 * THRESHOLD,
			2 * THRESHOLD + 1,
			2 * THRESHOLD + 2,
		] {
			let mut f = fixture(THRESHOLD + 1);
			let exit = f.run(r, &loaded, fuel, false, |_, _, _| {}).unwrap();
			assert_eq!((exit.status, exit.fuel), (Status::Fuel, 0));
			check_output(scalars(&f.store, f.destination), fuel / 2);
			assert_eq!(commit::take_tile_stats().committed_bytes, (fuel / 2) * 8);
		}
		let mut f = fixture(THRESHOLD);
		commit::cancel_after_tile_for_test();
		let exit = f.run(r, &loaded, BIG_FUEL, false, |_, _, _| {}).unwrap();
		cancel_at_charge_for_test(None);
		assert_eq!(
			(exit.status, exit.fuel),
			(Status::Replay, BIG_FUEL - 2 * WIDTH)
		);
		check_output(scalars(&f.store, f.destination), WIDTH);

		let mut reader = fixture(THRESHOLD);
		reader.store.set_readers_for_test(reader.destination, 1);
		assert_eq!(
			reader.run(r, &loaded, BIG_FUEL, false, |_, _, _| unreachable!()),
			Err(Refused::Store)
		);

		for (rows, room, permits) in [
			(THRESHOLD - 1, WIDTH * 8, false),
			(THRESHOLD, WIDTH * 8 - 1, false),
			(THRESHOLD, WIDTH * 8, true),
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
