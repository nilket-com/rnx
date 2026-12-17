//! Compare actual native calls and their tile checkpoints with scalar execution.
use super::*;
use crate::execution::{heap::Store, value::Type};

pub(super) fn check(function: &Function, region: &Region) {
	let compiled = lower::compile(region, 0).unwrap();
	assert!(compiled.listing().vcode.contains("mulpd "));
	let native = NativeRegion::load(&compiled).unwrap();
	assert!(native.live_destination());
	let checked = program(
		"pub fn main(first, second, n) {
		let x = std::num::Array::from_f64_vec(first);
		let y = std::num::Array::from_f64_vec(second);
		let z = std::num::Array::filled(n + 1, 42.0);
		let result = z;
		let j = 0;
		while j < n { z[j] = x[j]*y[j]+x[j]; j+=1; }
		result.to_vec()
	}",
	);
	let main = checked.function(Hash::type_hash(["main"])).unwrap();
	let first = [
		1.0000000000000002,
		-0.0,
		0.0,
		f64::INFINITY,
		f64::from_bits(1),
		f64::from_bits(0x7ff8_0000_0000_0042),
		3.0,
	];
	let second = [
		-0.9999999999999998,
		2.0,
		-1.0,
		0.0,
		-0.5,
		1.0,
		f64::from_bits(0xfff8_0000_0000_0017),
	];
	let (index, limit) = lower::fused_prefix_slots(region).unwrap();
	for rows in (1..=9).chain([1023, 1024, 1025, 65535, 65536, 65537]) {
		let initial_values = vec![42.0; rows + 1];
		let x: Vec<_> = first.iter().copied().cycle().take(rows + 1).collect();
		let y: Vec<_> = second.iter().copied().cycle().take(rows + 1).collect();
		let inputs = [&initial_values[..], &x[..], &y[..]];
		let mut store = Store::new(Default::default()).unwrap();
		let [a, b] = [&x, &y].map(|values| {
			let list = store
				.list(
					Type::Vec,
					&values.iter().copied().map(Value::F64).collect::<Vec<_>>(),
				)
				.unwrap();
			store.export(list)
		});
		let n = store.root_i64(rows as i64);

		let mut executor = Executor::new().unwrap();
		executor.set_native_enabled(false);
		let output = executor
			.invoke(&checked, &mut store, main, &[&a, &b, &n], usize::MAX / 2)
			.unwrap();
		let output = store.import(&output).unwrap();
		let checked_values: Vec<_> = (0..=rows)
			.map(|i| match store.get(output, i).unwrap() {
				Value::F64(value) => value,
				other => std::panic!("unexpected checked output {other:?}"),
			})
			.collect();
		let fuels: Vec<_> = if rows <= 9 {
			(0..=2 * rows + 2).collect()
		} else {
			let mut stops = vec![
				0,
				1,
				2,
				3,
				4,
				5,
				6,
				7,
				2047,
				2048,
				2049,
				2050,
				131071,
				131072,
				131073,
				2 * rows - 1,
				2 * rows,
				2 * rows + 1,
				2 * rows + 2,
			];
			stops.retain(|&v| v <= 2 * rows + 2);
			stops.sort_unstable();
			stops.dedup();
			stops
		};
		for fuel in fuels {
			let written = rows.min(fuel / 2);
			for width in [None, Some(if rows <= 9 { 3 } else { 1024 })] {
				commit::set_tile_width_for_test(width);
				for live in [false, true] {
					let mut store = Store::new(Default::default()).unwrap();
					let owners = arrays(&mut store, inputs);
					let mut window = window_for(function, region, owners, rows as i64);
					let mut pair_count = 0;
					let mut tail_count = 0;
					let mut calls = 0;
					let mut call = |r: &Region,
					                frame: &mut [i64],
					                rec: &mut ExitRecord,
					                dst: &mut [f64],
					                src: [&[f64]; 2]| {
						let [a, b] = src;
						assert_eq!(frame[index as usize / 8], 0);
						let end = (frame[limit as usize / 8] as usize)
							.min(dst.len())
							.min(a.len())
							.min(b.len())
							.min(rec.fuel as usize / 2);
						let mut scalar = dst.to_vec();
						let mut scalar_frame = frame.to_vec();
						let mut scalar_record = *rec;
						let expected = simulate::simulate_write_three(
							r,
							&mut scalar_frame,
							&mut scalar_record,
							&mut scalar,
							src,
						);
						let status = native.call_write_three(frame, rec, dst, a, b).unwrap();
						assert_eq!(status, expected);
						assert_raw(r, (frame, *rec), (&scalar_frame, scalar_record));
						assert_bits(dst, &scalar);
						assert_eq!(frame[index as usize / 8], end as i64);
						pair_count += end / 2;
						tail_count += end % 2;
						calls += 1;
						status
					};
					commit::take_tile_stats();
					let exit = if live {
						commit::enter_live_write_three(
							region,
							&mut window,
							&mut store,
							false,
							fuel,
							ROOM_FOR_TEST,
							|r, f, rec, dst, src| Some(call(r, f, rec, dst, src)),
						)
					} else {
						commit::enter_write_three(
							region,
							&mut window,
							&mut store,
							false,
							fuel,
							ROOM_FOR_TEST,
							&mut call,
						)
					}
					.unwrap()
					.unwrap();
					assert!(calls > 0);
					assert_eq!(2 * pair_count + tail_count, written);
					let stats = commit::take_tile_stats();
					if stats.calls > 0 {
						assert_eq!(stats.calls, calls);
						assert_eq!(stats.committed_bytes, written * 8);
						assert_eq!(stats.copied_out_bytes, if live { 0 } else { written * 8 });
						if live {
							assert_eq!(stats.staged_bytes, 0);
						}
					}
					if rows == 65537 && live && fuel == 2 * rows + 1 {
						assert_eq!(
							(calls, pair_count, tail_count, stats.last_rows),
							(if width.is_some() { 65 } else { 5 }, 32768, 1, 1)
						);
					}
					let (status, pc, remaining) = if fuel > 2 * rows {
						let Op::Branch { no, .. } =
							function.operation(region.header as usize + 1).unwrap()
						else {
							unreachable!()
						};
						(Status::Continue, no, fuel - 2 * rows - 1)
					} else {
						(
							Status::Fuel,
							if fuel % 2 == 0 {
								region.header
							} else {
								store_pc(region)
							},
							0,
						)
					};
					assert_eq!(
						(exit.status, exit.pc, exit.fuel),
						(status, pc as usize, remaining)
					);
					let actual = scalars(&store, owners[0]);
					assert_bits(&actual[..written], &checked_values[..written]);
					assert_bits(&actual[written..], &initial_values[written..]);
					assert_bits(scalars(&store, owners[1]), &x);
					assert_bits(scalars(&store, owners[2]), &y);
				}
			}
		}
	}
	commit::set_tile_width_for_test(None);
}
