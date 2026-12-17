use super::*;
use crate::execution::region::{simulate, Region, Status};

fn source(lengths: &[usize], limit: usize, setup: &str, body: &str) -> String {
	let mut code = String::from("pub fn main(arg) {\n");
	for (index, len) in lengths.iter().enumerate() {
		code.push_str(&format!(
			"let d{index} = std::num::Array::filled({len}, -{}.25);\n",
			index + 1,
		));
	}
	let result = (0..lengths.len())
		.map(|i| format!("d{i}.to_vec()"))
		.collect::<Vec<_>>()
		.join(", ");
	code.push_str(&format!(
		"{setup}\nlet n = {limit};\nlet i = 0;\nwhile i < n {{\n{body}\ni += 1;\n}}\n[{result}]\n}}",
	));
	code
}

fn ordered_stores(count: usize) -> String {
	let mut body = String::new();
	for ordinal in 0..count {
		body.push_str(&format!("d{ordinal}[i] = i as f64 + {ordinal}.0;\n"));
	}
	body
}

fn analyzed_fill(p: &frontend::Program) -> Region {
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let first = regions
		.first()
		.and_then(|(_, result)| result.as_ref().err());
	assert!(
		regions
			.iter()
			.any(|(_, result)| result.as_ref().is_ok_and(|r| r.fills().is_some())),
		"expected fill region, got {first:?}",
	);
	regions
		.into_iter()
		.find_map(|(_, region)| region.ok().filter(|r| r.fills().is_some()))
		.unwrap()
}

fn test_store() -> Store {
	Store::new(Limits {
		entries: 1024,
		bytes: 32 << 20,
	})
	.unwrap()
}

struct Run {
	outcome: Result<Vec<Vec<Number>>, StopAt>,
	capture: Option<(Vec<Vec<u64>>, usize)>,
	tiles: TileStats,
	exits: Option<[u64; 4]>,
}

#[derive(Debug, PartialEq)]
enum Number {
	Float(u64),
	Integer(i64),
}

fn run(p: &frontend::Program, fuel: usize, native: bool, capture: bool) -> Run {
	execution();
	commit::take_tile_stats();
	cache::enable_for_test(native);
	if capture {
		cache::capture_fill_for_test();
	}
	let mut store = test_store();
	let arg = store.root_i64(0);
	let mut executor = Executor::new().unwrap();
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let outcome = match executor.invoke_code(&p.code, &mut store, main, &[&arg], fuel) {
		Ok(root) => {
			let arrays = (0..store.root_len(&root).unwrap())
				.map(|i| {
					let array = store.root_get(&root, i).unwrap();
					let bits = (0..store.root_len(&array).unwrap())
						.map(|row| {
							let element = store.root_get(&array, row).unwrap();
							let bits = match store.import(&element).unwrap() {
								Value::F64(value) => Number::Float(value.to_bits()),
								Value::I64(value) => Number::Integer(value),
								value => std::panic!("unexpected array element {value:?}"),
							};
							store.root_release(element).unwrap();
							bits
						})
						.collect();
					store.root_release(array).unwrap();
					bits
				})
				.collect();
			store.root_release(root).unwrap();
			Ok(arrays)
		}
		Err(failure) => {
			assert!(failure.cleanup_error.is_none());
			Err(StopAt {
				error: failure.error,
				remaining: failure.remaining_work,
			})
		}
	};
	let captured = capture.then(|| {
		let (roots, entry) = cache::take_fill_for_test();
		let bits = roots
			.into_iter()
			.map(|root| {
				let bits = array_bits(&store, &root);
				store.root_release(root).unwrap();
				bits
			})
			.collect();
		(bits, entry)
	});
	let exits = if capture {
		let header = fill_header(p).unwrap();
		counters(&p.code)
			.into_iter()
			.find(|c| c.header == header)
			.map(|c| c.exits)
	} else {
		None
	};
	store.root_release(arg).unwrap();
	assert!(executor.is_idle());
	Run {
		outcome,
		capture: captured,
		tiles: commit::take_tile_stats(),
		exits,
	}
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_multi_fill_controls() {
	run_child("packed::index_fill::multi_fill::child_multi_fill_controls");
}

#[test]
#[ignore = "native packed fill worker"]
fn child_multi_fill_controls() {
	require_child();
	full_output();
	fuel_and_faults();
	refusals();
	native_exit_controls();
	staged_publication(|region, frame, record, destinations| {
		let loaded = NativeRegion::load(&lower::compile(region, 0).unwrap()).unwrap();
		loaded.call_fill(frame, record, destinations).unwrap()
	});
}

fn full_output() {
	// Both formulas of Problem 2, plus reversed stores that share a value and
	// combine different integer periods across store sites.
	let dot = "d0[i] = ((i * 37 % 64) as f64) * 0.25 - 8.0;\n\
		d1[i] = ((i * 11 % 32) as f64) * 0.5 - 8.0;";
	for len in [0, 1, 1023, 1024, 1025, 65_535, 65_536, 65_537] {
		for count in 1..=4 {
			let mut body = String::from("let shared = (i % 97) as f64;\n");
			for ordinal in (0..count).rev() {
				let period = [61, 79, 101, 103][ordinal];
				body.push_str(&format!(
					"let value{ordinal} = shared - (i % {period}) as f64;\nd{ordinal}[i] = value{ordinal};\n"
				));
			}
			assert_output(&[len; 4][..count], len, &body, None);
		}
		assert_output(&[len; 2], len, dot, None);
	}
	assert_output(&[65_539, 65_537], 65_536, dot, None);
	assert_output(&[65_537, 66_000], 65_535, dot, Some(127));
	assert_output(&[1025, 1024, 1026], 1024, &ordered_stores(3), Some(127));
	for (lengths, limit) in [([1025, 1024], 1025), ([65_537, 65_536], 65_537)] {
		let p = program(&source(&lengths, limit, "", dot));
		assert_eq!(analyzed_fill(&p).fills().unwrap().count, 2);
		let checked = run(&p, BIG_FUEL, false, false);
		let native = run(&p, BIG_FUEL, true, true);
		assert!(checked.outcome.is_err());
		assert_eq!(native.outcome, checked.outcome);
		assert_eq!(native.tiles.calls, 0);
		assert_eq!(
			native.capture.unwrap().0[0][limit - 1],
			(((limit - 1) * 37 % 64) as f64 * 0.25 - 8.0).to_bits()
		);
	}
}

fn assert_output(lengths: &[usize], limit: usize, body: &str, forced: Option<usize>) {
	commit::set_tile_width_for_test(forced);
	let p = program(&source(lengths, limit, "", body));
	let fill = analyzed_fill(&p).fills().unwrap();
	assert_eq!(fill.count, lengths.len());
	let checked = run(&p, BIG_FUEL, false, false).outcome.unwrap();
	let native = legacy_fill(|| run(&p, BIG_FUEL, true, false));
	assert_eq!(native.outcome.unwrap(), checked);
	let live = limit >= 65_536;
	let width = forced.unwrap_or(if live { LIVE_WIDTH } else { limit.max(1) });
	let calls = limit.div_ceil(width);
	assert_eq!(native.tiles.calls, calls, "{lengths:?} {limit} {body}");
	assert_eq!(native.tiles.boundaries, calls.saturating_sub(1));
	assert_eq!(
		native.tiles.committed_bytes,
		limit * lengths.len() * size_of::<f64>()
	);
	assert_eq!(
		native.tiles.staged_bytes,
		if live {
			0
		} else {
			native.tiles.committed_bytes
		}
	);
	assert_eq!(native.tiles.bytes_after_release, 0);
	commit::set_tile_width_for_test(None);
	commit::fill::modular::LAST.set(None);
	let result = run(&p, BIG_FUEL, true, false);
	assert_eq!(result.outcome.unwrap(), checked);
	assert_eq!(
		commit::fill::modular::LAST.take().map(|v| (v.0, v.1)),
		(body.starts_with("d0[i] = ((i * 37") && limit != 0).then_some((limit, lengths.len()))
	);
}

fn initial_bits(ordinal: usize) -> u64 {
	(-((ordinal + 1) as f64 + 0.25)).to_bits()
}

fn expected_prefix(len: usize, ordinal: usize, rows: usize) -> Vec<u64> {
	(0..len)
		.map(|row| {
			if row < rows {
				(row as f64 + ordinal as f64).to_bits()
			} else {
				initial_bits(ordinal)
			}
		})
		.collect()
}

fn fuel_and_faults() {
	for (len, forced) in [(12, Some(4)), (65_537, None)] {
		let width = forced.unwrap_or(LIVE_WIDTH);
		commit::set_tile_width_for_test(forced);
		for count in [2, 4] {
			let mut setup_source = String::new();
			let sentinel = |ordinal: usize, row: usize| -((100 + ordinal * 10 + row) as f64);
			let sentinel_rows = [0, width - 1, width, width + 1];
			for ordinal in 0..count {
				for row in sentinel_rows {
					setup_source.push_str(&format!(
						"d{ordinal}[{row}] = {:.1};\n",
						sentinel(ordinal, row),
					));
				}
			}
			let p = program(&source(
				&[len; 4][..count],
				len,
				&setup_source,
				&ordered_stores(count),
			));
			let entry = run(&p, BIG_FUEL, true, true).capture.unwrap().1;
			let setup = BIG_FUEL - entry;
			let charges = count + 1;
			for row in [0, 1, width - 1, width, width + 1] {
				for m in 0..charges {
					let offered = row * charges + m;
					let checked = run(&p, setup + offered, false, false);
					let native = run(&p, setup + offered, true, true);
					assert!(checked.outcome.is_err());
					assert_eq!(
						native.outcome, checked.outcome,
						"fuel {offered}, width {width}"
					);
					let (arrays, fuel) = native.capture.unwrap();
					assert_eq!(fuel, offered);
					for (ordinal, array) in arrays.into_iter().enumerate() {
						let written = row + usize::from(m > ordinal + 1);
						let mut expected = expected_prefix(len, ordinal, written);
						for row in sentinel_rows.into_iter().filter(|&row| row >= written) {
							expected[row] = sentinel(ordinal, row).to_bits();
						}
						assert_eq!(array, expected);
					}
					assert_eq!(native.exits.unwrap(), [0, 1, 0, 0]);
					assert_eq!(
						native.tiles.calls,
						offered.saturating_sub(1) / (width * charges) + 1
					);
				}
			}
		}

		for fault in [0, width + 1, len - 1] {
			for preceding in 0..=1 {
				let bias = i64::MAX - fault as i64;
				let overflow =
					format!("let fault = ((i + 1) + bias) as f64;\nd{preceding}[i] = fault;");
				let body = if preceding == 0 {
					format!("{overflow}\nd1[i] = i as f64 + 1.0;")
				} else {
					format!("d0[i] = i as f64;\n{overflow}")
				};
				let p = program(&source(
					&[len; 2],
					len,
					&format!("let bias = {bias};"),
					&body,
				));
				let checked = run(&p, BIG_FUEL, false, false);
				let native = run(&p, BIG_FUEL, true, true);
				assert!(checked.outcome.is_err());
				assert_eq!(
					native.outcome, checked.outcome,
					"fault row {fault}, stores {preceding}"
				);
				assert_eq!(native.exits.unwrap(), [0, 0, 1, 0]);
				assert_eq!(native.tiles.calls, fault / width + 1);
				let (arrays, outer) = native.capture.unwrap();
				let tile_start = fault / width * width;
				if fault == width + 1 {
					assert!(tile_start + width < len && outer - 3 * tile_start > 3 * width);
				}
				for (ordinal, array) in arrays.into_iter().enumerate() {
					let written = fault + usize::from(ordinal < preceding);
					let mut expected = expected_prefix(len, ordinal, written);
					if ordinal == preceding {
						for (row, value) in expected[..written].iter_mut().enumerate() {
							*value = ((row as i64 + 1 + bias) as f64).to_bits();
						}
					}
					assert_eq!(array, expected);
				}
			}
		}
		commit::set_tile_width_for_test(None);
	}
}

fn refusals() {
	let body = ordered_stores(2);
	let independent = program(&source(&[8; 2], 8, "", &body));
	let distinct = run(&independent, BIG_FUEL, true, true);
	assert_eq!(distinct.exits.unwrap(), [1, 0, 0, 0]);
	let alias = source(&[8; 2], 8, "", &body).replace(
		"let d1 = std::num::Array::filled(8, -2.25);",
		"let d1 = d0;",
	);
	let p = program(&alias);
	let proof = analyzed_fill(&p).fills().unwrap();
	assert_ne!(proof.destinations[0], proof.destinations[1]);
	let native = run(&p, BIG_FUEL, true, true);
	assert_eq!(native.exits.unwrap(), [0; 4]);
	assert_eq!(native.tiles.calls, 0);
	assert_eq!(native.outcome, run(&p, BIG_FUEL, false, false).outcome);

	for (text, label) in [
		(source(&[8; 5], 8, "", &ordered_stores(5)), "five stores"),
		(
			source(&[8; 2], 8, "", &format!("{body} d0[i] = 8.0;")),
			"repeated destination",
		),
		(
			source(&[8; 2], 8, "", "d0[i] = d1[i]; d1[i] = i as f64;"),
			"destination read",
		),
		(
			source(&[8; 3], 8, "", "d0[i] = d2[i]; d1[i] = i as f64;"),
			"packed read",
		),
		(
			source(&[8; 2], 8, "", "d0[i] = i as f64; d1[i] = i;")
				.replace("filled(8, -2.25)", "filled(8, 0)"),
			"integer destination",
		),
		(
			source(
				&[8; 2],
				8,
				"let acc = 0.0;",
				"acc += 1.0; d0[i] = acc; d1[i] = i as f64;",
			),
			"loop-carried value",
		),
	] {
		let p = program(&text);
		assert_eq!(fill_header(&p), None, "{label}");
		let checked = run(&p, BIG_FUEL, false, false).outcome;
		let native = run(&p, BIG_FUEL, true, false);
		assert_eq!(native.outcome, checked, "{label}");
		assert_eq!(native.tiles.calls, 0, "{label}");
	}
}

fn fixture(count: usize, len: usize) -> (Region, Store, Vec<Value>, Vec<Root>) {
	let p = program(&source(&[len; 4][..count], len, "", &ordered_stores(count)));
	let region = analyzed_fill(&p);
	let proof = region.fills().unwrap();
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let mut store = test_store();
	let mut window = vec![Value::Unit; p.code.function(main).unwrap().slots as usize];
	window[proof.index as usize] = Value::I64(0);
	window[proof.limit as usize] = Value::I64(len as i64);
	let roots = proof.destinations[..count]
		.iter()
		.enumerate()
		.map(|(ordinal, &slot)| {
			let data = vec![Value::F64(f64::from_bits(initial_bits(ordinal))); len];
			let owner = store.packed_array_for_test(crate::packed_array::Kind::F64, &data);
			window[slot as usize] = owner;
			store.root_retain(&store.export(owner)).unwrap()
		})
		.collect();
	(region, store, window, roots)
}

fn native_exit_controls() {
	for count in [1, 2] {
		for call in [1, 2] {
			for corruption in ["none", "pc", "prefix", "fuel"] {
				let len = 65_536;
				let (region, mut store, mut window, roots) = fixture(count, len);
				let loaded = NativeRegion::load(&lower::compile(&region, 0).unwrap()).unwrap();
				let mut seen = 0;
				let original = BIG_FUEL;
				let outcome = commit::enter_fill(
					&region,
					&mut window,
					&mut store,
					false,
					original,
					commit::ROOM_FOR_TEST,
					|region, frame, record, destinations| {
						seen += 1;
						if seen == call && corruption == "none" {
							record.reserved = 1;
							return loaded.call_fill(frame, record, destinations);
						}
						let status = loaded.call_fill(frame, record, destinations);
						if seen == call {
							match corruption {
								"pc" => record.pc = u32::MAX,
								"prefix" => frame[region.cells() + count - 1] -= 1,
								"fuel" => record.fuel = 1,
								_ => unreachable!(),
							}
						}
						status
					},
				);
				assert_eq!(seen, call);
				let lo = (call - 1) * LIVE_WIDTH;
				let hi = call * LIVE_WIDTH;
				let expected_rows = if corruption == "none" {
					if call == 1 {
						assert_eq!(outcome.unwrap(), Err(commit::Refused::Store));
					} else {
						let exited = outcome.unwrap().unwrap();
						assert_eq!(exited.status, Status::Replay);
						assert_eq!(exited.pc, region.header as usize);
						assert_eq!(exited.fuel, original - (count + 1) * lo);
					}
					lo
				} else {
					let error = outcome.unwrap_err();
					assert_eq!(error.kind, ErrorKind::InvalidCode);
					assert!(matches!(error.detail, Detail::NativePackedWriteExit {
						lo: a, hi: b, checkpoint_fuel, ..
					} if a == lo && b == hi && checkpoint_fuel == original - (count + 1) * lo));
					hi
				};
				for (ordinal, root) in roots.into_iter().enumerate() {
					assert_eq!(
						array_bits(&store, &root),
						expected_prefix(len, ordinal, expected_rows)
					);
					store.root_release(root).unwrap();
				}
			}
		}
	}
}

#[test]
fn packed_multi_fill_staged_publication_simulator() {
	staged_publication(simulate::simulate_fill);
}

fn staged_publication(
	run: impl Fn(
		&Region,
		&mut [i64],
		&mut crate::execution::region::abi::ExitRecord,
		&mut [&mut [f64]],
	) -> u32,
) {
	let len = 8;
	for phase in ["prefix", "last borrow"] {
		let (region, mut store, mut window, roots) = fixture(2, len);
		let initial = window.clone();
		let wrong_kind =
			store.packed_array_for_test(crate::packed_array::Kind::I64, &[Value::I64(0); 8]);
		let mut called = false;
		let outcome = commit::enter_fill(
			&region,
			&mut window,
			&mut store,
			false,
			100,
			commit::ROOM_FOR_TEST,
			|region, frame, record, destinations| {
				called = true;
				let returned = run(region, frame, record, destinations);
				assert_eq!(returned, Status::Continue as u32);
				if phase == "prefix" {
					frame[region.cells() + 1] -= 1;
				} else {
					commit::refuse_fill_publication_for_test(wrong_kind);
				}
				Some(returned)
			},
		)
		.unwrap();
		assert!(called);
		assert_eq!(outcome, Err(commit::Refused::InvalidExit));
		assert_eq!(window, initial);
		for (ordinal, root) in roots.into_iter().enumerate() {
			assert_eq!(array_bits(&store, &root), vec![initial_bits(ordinal); len]);
			store.root_release(root).unwrap();
		}
	}
}
mod modular;
