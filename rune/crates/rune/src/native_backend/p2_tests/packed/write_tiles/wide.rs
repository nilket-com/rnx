//! Compare both forced live widths before and after changing the default.
mod pairs;
use super::*;
const N: usize = 65_536;
const WIDE: usize = 16_384;
const SMALL: usize = 1_024;

fn storage() -> Store {
	Store::new(crate::execution::heap::Limits {
		entries: 1024,
		bytes: 32 << 20,
	})
	.unwrap()
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_wide_controls() {
	run_child("packed::write_tiles::wide::child_wide_controls");
}

#[test]
#[ignore = "native live tile worker"]
fn child_wide_controls() {
	require_child();
	for (name, body) in [
		("one", independent::ONE),
		("two", independent::TWO),
		("axpy", AXPY),
		("cumsum", CARRIED),
		("fused", FUSED),
	] {
		let p = program(&format!(
			r#"pub fn main(n) {{
			let z = std::num::Array::filled(n, 41.0);
			let x = std::num::Array::filled(n, 2.0);
			let y = std::num::Array::filled(n, 4.0);
			let acc = 1.0;
			let j = 0;
			while j < n {{ {body} j += 1; }}
			z.to_vec()
		}}"#
		));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let r = writer(&regions);
		let loaded = NativeRegion::load(&lower::compile(r, 0).unwrap()).unwrap();
		assert!(loaded.live_destination());
		let function = p.code.function(main).unwrap();
		if body == FUSED || body == AXPY {
			pairs::matrix(name, &p, function, r, &loaded);
		}
		let checked = invoke_writer(&p, None, BIG_FUEL, Event::Normal);
		routes(name, function, r, &loaded, None);
		for width in [SMALL, WIDE] {
			routes(name, function, r, &loaded, Some(width));
			stops(name, &p, Selection::Forced(width), &checked);
			let mode = Selection::Automatic(width);
			offers(name, r, &loaded, mode, || {
				let arrays = [vec![41.0; N], vec![2.0; N], vec![4.0; N]];
				Fixture::with_arrays(
					storage(),
					function,
					r,
					N,
					arrays.each_ref().map(Vec::as_slice),
				)
			});
			stops(name, &p, mode, &checked);
			if matches!(name, "one" | "two") {
				ragged(&p, mode);
			}
		}
	}
}

#[derive(Clone, Copy)]
enum Selection {
	Unforced,
	Forced(usize),
	Automatic(usize),
}

impl Selection {
	fn expected(self) -> usize {
		match self {
			Self::Unforced => WIDE,
			Self::Forced(w) | Self::Automatic(w) => w,
		}
	}

	fn label(self) -> &'static str {
		match self {
			Self::Forced(_) => "FREEZE",
			Self::Automatic(_) | Self::Unforced => "DEFAULT",
		}
	}

	fn configure(self) {
		let (forced, cap) = match self {
			Self::Unforced => (None, None),
			Self::Forced(w) => (Some(w), None),
			Self::Automatic(w) => (None, Some(if w == SMALL { 65_536 } else { 131_072 })),
		};
		commit::set_tile_width_for_test(forced);
		Store::cap_snapshot_room_for_test(cap);
	}
}

#[derive(Clone, Copy)]
enum Event {
	Normal,
	Cancel(usize),
	Malformed(usize),
}

struct Seen {
	stop: Option<(crate::execution::error::Error, Option<usize>)>,
	values: Vec<f64>,
	entry: usize,
	stats: TileStats,
}

fn invoke_writer(
	p: &frontend::Program,
	mode: Option<Selection>,
	fuel: usize,
	event: Event,
) -> Seen {
	invoke_rows(p, mode, fuel, event, N)
}

fn invoke_rows(
	p: &frontend::Program,
	mode: Option<Selection>,
	fuel: usize,
	event: Event,
	rows: usize,
) -> Seen {
	execution();
	cache::enable_for_test(mode.is_some());
	if let Some(mode) = mode {
		mode.configure();
	}
	commit::take_tile_stats();
	if mode.is_some() {
		cache::capture_live_write_destination_for_test();
		match event {
			Event::Cancel(seam) => commit::cancel_at_seam_for_test(Some(seam)),
			Event::Malformed(call) => cache::inject_write_exit_at_call_for_test(call),
			Event::Normal => {}
		}
	} else if let Event::Cancel(charge) = event {
		cancel_at_charge_for_test(Some(charge));
	}
	let mut s = storage();
	let n = s.root_i64(rows as i64);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let mut executor = Executor::new().unwrap();
	let result = executor.invoke_code(&p.code, &mut s, main, &[&n], fuel);
	assert!(executor.is_idle());
	cancel_at_charge_for_test(None);
	commit::cancel_at_seam_for_test(None);
	Store::cap_snapshot_room_for_test(None);
	commit::set_tile_width_for_test(None);
	let stats = commit::take_tile_stats();
	let (values, entry) = if mode.is_some() {
		let (alias, entry) = cache::take_live_write_destination_for_test();
		let values = scalars(&s, s.import(&alias).unwrap()).to_vec();
		s.root_release(alias).unwrap();
		(values, entry)
	} else {
		(Vec::new(), 0)
	};
	let (stop, values) = match result {
		Ok(root) => {
			let returned: Vec<_> = (0..s.root_len(&root).unwrap())
				.map(|i| {
					let item = s.root_get(&root, i).unwrap();
					let Value::F64(value) = s.import(&item).unwrap() else {
						unreachable!()
					};
					s.root_release(item).unwrap();
					value
				})
				.collect();
			if mode.is_some() {
				assert_bits(&values, &returned);
			}
			s.root_release(root).unwrap();
			(None, returned)
		}
		Err(failure) => {
			assert!(failure.cleanup_error.is_none());
			(Some((failure.error, failure.remaining_work)), values)
		}
	};
	s.root_release(n).unwrap();
	if matches!(event, Event::Malformed(_)) {
		let row = counters(&p.code).into_iter().next().unwrap();
		assert_eq!(row.state, State::Poisoned);
		assert_eq!(row.entries, 0);
	}
	Seen {
		stop,
		values,
		entry,
		stats,
	}
}

fn prefix(actual: &Seen, checked: &Seen, written: usize) {
	assert_eq!(actual.values.len(), N);
	assert_bits(&actual.values[..written], &checked.values[..written]);
	assert!(actual.values[written..]
		.iter()
		.all(|v| v.to_bits() == 41.0_f64.to_bits()));
}
fn stops(name: &str, p: &frontend::Program, mode: Selection, checked: &Seen) {
	let width = mode.expected();
	let label = mode.label();
	let full = invoke_writer(p, Some(mode), BIG_FUEL, Event::Normal);
	assert!(full.stop.is_none() && checked.stop.is_none());
	prefix(&full, checked, N);
	let setup = BIG_FUEL - full.entry;
	let tiles = N / width;
	assert_eq!(
		(full.stats.calls, full.stats.boundaries),
		(tiles, tiles - 1)
	);
	let mut fuels = vec![0, 1, 2, 2 * N - 1, 2 * N];
	for row in [0, tiles / 2, tiles - 1].map(|t| t * width) {
		for i in [row, row + width / 2, row + width - 1] {
			fuels.extend([2 * i, 2 * i + 1, 2 * i + 2]);
		}
	}
	for seam in [1, tiles / 2, tiles - 1] {
		let cost = 2 * width * seam;
		fuels.extend(cost - 2..=cost + 2);
		let actual = invoke_writer(p, Some(mode), BIG_FUEL, Event::Cancel(seam));
		let expected = invoke_writer(p, None, BIG_FUEL, Event::Cancel(setup + cost));
		assert_eq!(actual.stop, expected.stop);
		assert_eq!(actual.stop.as_ref().unwrap().0.kind, ErrorKind::Cancelled);
		assert_eq!(actual.stats.calls, seam);
		prefix(&actual, checked, cost / 2);
		println!("{label} {name} {width} cancel {seam} {:?}", actual.stop);
	}
	fuels.sort_unstable();
	fuels.dedup();
	for paid in fuels {
		let actual = invoke_writer(p, Some(mode), setup + paid, Event::Normal);
		let expected = invoke_writer(p, None, setup + paid, Event::Normal);
		assert_eq!(actual.entry, paid);
		assert_eq!(actual.stop, expected.stop);
		assert_eq!(
			actual.stop.as_ref().unwrap().0.kind,
			ErrorKind::FuelExhausted
		);
		assert_eq!(actual.stats.committed_bytes, 8 * (paid / 2));
		prefix(&actual, checked, paid / 2);
		println!("{label} {name} {width} fuel {paid} {:?}", actual.stop);
	}
	let bad = invoke_writer(p, Some(mode), BIG_FUEL, Event::Malformed(2));
	let (err, left) = bad.stop.as_ref().unwrap();
	assert_eq!(err.kind, ErrorKind::InvalidCode);
	assert_eq!(*left, Some(bad.entry - 2 * width));
	assert!(
		matches!(err.detail, Detail::NativePackedWriteExit { lo, hi, checkpoint_fuel, .. }
			if lo == width && hi == 2 * width && checkpoint_fuel == bad.entry - 2 * width)
	);
	assert_eq!((bad.stats.calls, bad.stats.committed_bytes), (2, width * 8));
	prefix(&bad, checked, 2 * width);
	println!(
		"{label} {name} {width} malformed visible={} {:?}",
		2 * width,
		bad.stop
	);
}

fn routes(name: &str, f: &Function, r: &Region, loaded: &NativeRegion, requested: Option<usize>) {
	let max = 5 * WIDE + 1;
	let initial_values = vec![41.0; max];
	let x = vec![2.0; max];
	let y = vec![4.0; max];
	let fixture = |rows| Fixture::with_arrays(storage(), f, r, rows, [&initial_values, &x, &y]);
	for rows in [N - 1, N, N + 1, 5 * WIDE - 1, 5 * WIDE, 5 * WIDE + 1] {
		let rooms: &[usize] = match rows {
			65535 => &[524279, 524280],
			N => &[8191, 8192, 8193, 131071, 131072, 131073],
			_ => &[131072],
		};
		for &room in rooms {
			let forced = requested.filter(|_| rows >= N);
			let width = requested.unwrap_or(if room >= 131_072 { WIDE } else { SMALL });
			commit::set_tile_width_for_test(forced);
			let mut case = fixture(rows);
			case.store.limit_native_room_for_test(room);
			commit::take_tile_stats();
			let result = case.run(r, loaded, BIG_FUEL, false, |_, _, _| {});
			let stats = commit::take_tile_stats();
			if room < 8 * (if rows < N { rows } else { width }) {
				assert_eq!(result, Err(Refused::Store));
				assert_eq!(stats, TileStats::default());
				assert_bits(scalars(&case.store, case.destination), &initial_values);
			} else {
				let exit = result.unwrap();
				assert_eq!(
					(exit.status, exit.fuel),
					(Status::Continue, BIG_FUEL - 2 * rows - 1)
				);
				if rows < N {
					assert_eq!(stats, TileStats::default());
				} else {
					let calls = rows.div_ceil(width);
					assert_eq!(
						stats,
						TileStats {
							calls,
							boundaries: calls - 1,
							last_rows: (rows - 1) % width + 1,
							committed_bytes: 8 * rows,
							..TileStats::default()
						}
					);
				}
				for (i, v) in scalars(&case.store, case.destination).iter().enumerate() {
					let expected = if i >= rows {
						41.0
					} else {
						match name {
							"cumsum" => 3.0 + 2.0 * i as f64,
							"axpy" => 42.0,
							"one" => -1.875,
							"two" => 5.0,
							_ => 10.0,
						}
					};
					assert_eq!(v.to_bits(), expected.to_bits());
				}
			}
			let label = if requested.is_none() {
				"DEFAULT"
			} else {
				"FREEZE"
			};
			println!("{label} {name} {width} rows {rows} room {room} {result:?} {stats:?}");
		}
	}
	let Some(width) = requested else {
		return;
	};
	offers(name, r, loaded, Selection::Forced(width), || fixture(N));
}

fn offers(
	name: &str,
	r: &Region,
	loaded: &NativeRegion,
	mode: Selection,
	fixture: impl Fn() -> Fixture,
) {
	let width = mode.expected();
	let label = mode.label();
	mode.configure();
	for plant in 0..4 {
		let mut case = fixture();
		match plant {
			0 => case.store.limit_native_room_for_test(8191),
			1 => case.store.close().unwrap(),
			2 => case.window[0] = Value::I64(-1),
			_ => case.window[case.index as usize] = Value::I64(1),
		}
		let before = case.window.clone();
		assert!(case
			.run(r, loaded, BIG_FUEL, false, |_, _, _| unreachable!())
			.is_err());
		assert_eq!(case.window, before);
	}
	let mut reader = fixture();
	reader.store.set_readers_for_test(reader.destination, 1);
	assert_eq!(
		reader.run(r, loaded, BIG_FUEL, false, |_, _, _| unreachable!()),
		Err(Refused::Store)
	);
	for slot in [Some(reader.source_slot), reader.third_slot]
		.into_iter()
		.flatten()
	{
		let mut case = fixture();
		case.window[slot as usize] = case.destination;
		assert_eq!(
			case.run(r, loaded, BIG_FUEL, false, |_, _, _| unreachable!()),
			Err(Refused::Store)
		);
	}
	for fuel in [2 * width - 1, 2 * width, 2 * width + 1] {
		let mut case = fixture();
		let mut offers = Vec::new();
		let mut call = |frame: &mut [i64],
		                rec: &mut crate::execution::region::abi::ExitRecord,
		                dst: &mut [f64],
		                a: &[f64],
		                b: Option<&[f64]>| {
			offers.push(rec.fuel);
			if let Some(b) = b {
				loaded.call_write_three(frame, rec, dst, a, b)
			} else {
				loaded.call_write_pair(frame, rec, dst, a)
			}
		};
		let mut enter = |cancel| {
			if r.writes_three() {
				commit::enter_live_write_three(
					r,
					&mut case.window,
					&mut case.store,
					cancel,
					fuel,
					ROOM_FOR_TEST,
					|_, frame, rec, dst, [a, b]| call(frame, rec, dst, a, Some(b)),
				)
			} else {
				commit::enter_live_write_pair(
					r,
					&mut case.window,
					&mut case.store,
					cancel,
					fuel,
					ROOM_FOR_TEST,
					|_, frame, rec, dst, a| call(frame, rec, dst, a, None),
				)
			}
		};
		assert_eq!(enter(true).unwrap(), Err(Refused::Cancel));
		let exit = enter(false).unwrap().unwrap();
		assert_eq!((exit.status, exit.fuel), (Status::Fuel, 0));
		let mut expected = vec![fuel.min(2 * width) as u64];
		if fuel > 2 * width {
			expected.push(1);
		}
		assert_eq!(offers, expected);
		println!("{label} {name} {width} fuel-input {fuel} offers {offers:?}");
	}
	commit::set_tile_width_for_test(None);
	Store::cap_snapshot_room_for_test(None);
}

fn ragged(p: &frontend::Program, mode: Selection) {
	let w = mode.expected();
	let n = N + 1;
	let b = 2 * n + 2;
	let full = invoke_rows(p, Some(mode), BIG_FUEL, Event::Normal, n);
	let setup = BIG_FUEL - full.entry;
	let checked = invoke_rows(p, None, BIG_FUEL, Event::Normal, n);
	assert!(checked.stop.is_none());
	assert_bits(&full.values, &checked.values);
	for seam in [1, N / 2 / w, N / w] {
		let canceled = invoke_rows(p, Some(mode), setup + b, Event::Cancel(seam), n);
		let reference = invoke_rows(p, None, setup + b, Event::Cancel(setup + 2 * seam * w), n);
		assert_eq!(canceled.stop, reference.stop);
		let (err, left) = canceled.stop.unwrap();
		assert_eq!(err.kind, ErrorKind::Cancelled);
		assert_eq!(left, Some(b - 2 * seam * w));
		assert_bits(&canceled.values[..seam * w], &checked.values[..seam * w]);
		assert!(canceled.values[seam * w..].iter().all(|&v| v == 41.));
	}
	for i in [0, N / 2 / w, N / w] {
		let bad = invoke_rows(p, Some(mode), setup + b, Event::Malformed(i + 1), n);
		let (err, left) = bad.stop.unwrap();
		let lo = i * w;
		let hi = n.min(lo + w);
		assert_eq!(left, Some(b - 2 * lo));
		assert_eq!(
			err.detail,
			Detail::NativePackedWriteExit {
				slot: 1,
				lo,
				hi,
				checkpoint_fuel: b - 2 * lo
			}
		);
		assert_bits(&bad.values[..hi], &checked.values[..hi]);
		assert!(bad.values[hi..].iter().all(|&v| v == 41.));
	}
}
