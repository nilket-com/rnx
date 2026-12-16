use super::*;
use crate::experimental_core::region::commit::writers;
use crate::packed_array::reduce::parallel::testing::{self, Settings};
use core::sync::atomic::{AtomicUsize, Ordering};
static FREE: AtomicUsize = AtomicUsize::new(7);
#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_multicore_writers() {
	for worker in ["parallel_writer_0445", "failures_0445", "poison_0445"] {
		run_child(&format!("packed::write_tiles::multicore::{worker}"));
	}
}

#[test]
#[ignore = "native writer comparison worker"]
fn parallel_writer_0445() {
	require_child();
	use std::hash::Hasher;
	for (name, body) in [
		("axpy", AXPY),
		("one", independent::ONE),
		("two", independent::TWO),
		("fused", FUSED),
		("invariant", "z[j] = z[j] + acc * x[j];"),
	] {
		let p = program(&source(body));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let fixture = (name == "invariant")
			.then(|| invariant_coefficient_fixture(p.code.function(main).unwrap()));
		let (code, main) = fixture.as_ref().map_or((&p.code, main), |code| (code, 0));
		let f = code.function(main).unwrap();
		let regions = analyze(code, main).unwrap();
		let r = writer(&regions);
		let loaded = NativeRegion::load(&lower::compile(r, 0).unwrap()).unwrap();
		assert!(loaded.live_destination());
		for w in [1024usize, 16384] {
			let mut sizes = vec![1, 2, 3, 65535, 65536, 65537, 999999, 1000000, 1000001];
			for edge in 1..=9 {
				sizes.extend([edge * w - 1, edge * w, edge * w + 1]);
			}
			sizes.sort_unstable();
			sizes.dedup();
			for n in sizes {
				let pattern = [
					0.,
					-0.,
					f64::from_bits(1),
					-f64::from_bits(1),
					f64::INFINITY,
					f64::NEG_INFINITY,
					f64::from_bits(0x7ff8000000000042),
					1.,
					-2.,
					0.125,
					3.25,
					-13.5,
					42.,
				];
				let arrays: [Vec<f64>; 3] = core::array::from_fn(|j| {
					(0..n + 3)
						.map(|i| pattern[(i + j * 3) % pattern.len()])
						.collect()
				});
				let mut fuels = vec![2 * n + 1];
				let independent = matches!(name, "one" | "two");
				let normal = independent && matches!(n, 65536 | 65537 | 999999 | 1000000 | 1000001);
				if independent && !normal {
					fuels.push(2 * n + 2);
				}
				if normal || n == 65537 || n == 1000001 {
					fuels.extend([
						0,
						1,
						2,
						2 * w - 1,
						2 * w,
						2 * w + 1,
						2 * n - 1,
						2 * n,
						2 * n + 2,
					]);
				}
				let store = Store::new(crate::experimental_core::heap::Limits {
					entries: 1024,
					bytes: 256 << 20,
				})
				.unwrap();
				let mut a =
					Fixture::with_arrays(store, f, r, n, arrays.each_ref().map(Vec::as_slice));
				let init = a.window.clone();
				for fuel in fuels {
					a.window.clone_from(&init);
					let (dst, _) = a
						.store
						.in_place_packed_f64(a.destination, [a.sources[0]], n + 3)
						.unwrap();
					dst.copy_from_slice(&arrays[0]);
					let mut masks = None;
					let mut calls = 0;
					commit::set_tile_width_for_test(Some(w));
					let exit = a
						.run(r, &loaded, fuel, false, |_, rec, _| {
							calls += 1;
							masks = Some(*rec);
						})
						.unwrap();
					commit::set_tile_width_for_test(None);
					let mask = masks.unwrap();
					let mut digest = std::collections::hash_map::DefaultHasher::new();
					let z = scalars(&a.store, a.destination);
					assert_eq!(z.len(), n + 3);
					for (i, v) in z.iter().enumerate() {
						digest.write_u64(v.to_bits());
						if i >= n.min(fuel / 2) {
							assert_eq!(v.to_bits(), arrays[0][i].to_bits());
						}
					}
					for j in 0..2 {
						assert!(scalars(&a.store, a.sources[j])
							.iter()
							.zip(&arrays[j + 1])
							.all(|(x, y)| x.to_bits() == y.to_bits()));
					}
					let expected: Vec<_> = z.iter().map(|v| v.to_bits()).collect();
					let expected_window = a.window.clone();
					let slots: Vec<_> = r
						.slots
						.iter()
						.map(|&s| match a.window[s as usize] {
							Value::F64(v) => format!("f{:016x}", v.to_bits()),
							v => format!("{v:?}"),
						})
						.collect();
					assert_eq!(exit.fuel, fuel.saturating_sub(2 * n + 1));
					assert_eq!(
						exit.status,
						if fuel > 2 * n {
							Status::Continue
						} else {
							Status::Fuel
						}
					);
					std::println!(
						"ROW\t{name}\t{w}\t{n}\t{fuel}\t{calls}\t{:016x}\t{exit:?}\t{mask:?}\t{}",
						digest.finish(),
						slots.join(",")
					);
					for threads in 1..=8 {
						a.window.clone_from(&init);
						let (dst, _) = a
							.store
							.in_place_packed_f64(a.destination, [a.sources[0]], n + 3)
							.unwrap();
						dst.copy_from_slice(&arrays[0]);
						Store::cap_snapshot_room_for_test(Some(w * 8));
						writers::LOWER.set(!normal && n < 999999);
						let controlled = if normal { n >= 1000000 } else { n != 999999 };
						let active = if fuel > 2 * n && controlled {
							threads.min(n.div_ceil(w))
						} else {
							1
						};
						let result = testing::using(
							Settings {
								width: Some(threads),
								free: Some(&FREE),
								..Settings::default()
							},
							|| {
								writers::attempt(
									r,
									&loaded,
									&mut a.window,
									&mut a.store,
									false,
									fuel,
									ROOM_FOR_TEST,
								)
							},
						);
						writers::LOWER.set(false);
						Store::cap_snapshot_room_for_test(None);
						assert_eq!(
							testing::active(),
							active,
							"{name} {threads} {n} {fuel} {result:?}"
						);
						assert_eq!(FREE.load(Ordering::Relaxed), 7);
						if active == 1 {
							assert!(result.is_none());
							continue;
						}
						assert_eq!(result.unwrap().unwrap(), exit);
						assert_eq!(writers::LAST.take(), Some(mask));
						for &slot in &r.slots {
							match (a.window[slot as usize], expected_window[slot as usize]) {
								(Value::F64(x), Value::F64(y)) => {
									assert_eq!(x.to_bits(), y.to_bits())
								}
								(x, y) => assert_eq!(x, y),
							}
						}
						assert!(scalars(&a.store, a.destination)
							.iter()
							.map(|v| v.to_bits())
							.eq(expected.iter().copied()));
						for j in 0..2 {
							assert!(scalars(&a.store, a.sources[j])
								.iter()
								.map(|v| v.to_bits())
								.eq(arrays[j + 1].iter().map(|v| v.to_bits())));
						}
					}
				}
			}
		}
	}
}

#[test]
#[ignore = "0445 native failure controls"]
fn failures_0445() {
	require_child();
	use crate::packed_array::reduce::parallel::with_array_parallelism;
	use core::num::NonZeroUsize;
	static SLOTS: AtomicUsize = AtomicUsize::new(7);
	const NEG: &str = "acc += x[j]; z[j] = acc + -0.0;";
	const SUB: &str = "z[j] = (x[j] - y[j]) * acc;";
	for body in [
		independent::ONE,
		independent::TWO,
		NEG,
		AXPY,
		FUSED,
		CARRIED,
		SUB,
		"z[j] = z[j] + 0.0 * x[j];",
	] {
		let p = program(&source(body));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let f = p.code.function(main).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let r = writer(&regions);
		let loaded = NativeRegion::load(&lower::compile(r, 0).unwrap()).unwrap();
		for w in [1024usize, 16384] {
			let n = 10 * w + 3;
			let fuel = 2 * n + 2;
			let arrays = [vec![41.; n], vec![2.; n], vec![4.; n]];
			let mut a = Fixture::with_arrays(
				Store::new(crate::experimental_core::heap::Limits {
					entries: 1024,
					bytes: 64 << 20,
				})
				.unwrap(),
				f,
				r,
				n,
				arrays.each_ref().map(Vec::as_slice),
			);
			if let Some(slot) = a.third_slot {
				a.window[slot as usize] = a.sources[0];
			}
			Store::cap_snapshot_room_for_test(Some(w * 8));
			writers::LOWER.set(true);
			let init = a.window.clone();
			let mut attempt = |fault, failures, cancel| {
				a.window.clone_from(&init);
				let (dst, _) = a
					.store
					.in_place_packed_f64(a.destination, [a.sources[0]], n)
					.unwrap();
				dst.fill(41.);
				writers::FAULT.set(fault);
				let outcome = testing::using(
					Settings {
						width: Some(8),
						failures,
						free: Some(&SLOTS),
						..Settings::default()
					},
					|| {
						writers::attempt(
							r,
							&loaded,
							&mut a.window,
							&mut a.store,
							cancel,
							fuel,
							ROOM_FOR_TEST,
						)
					},
				);
				writers::FAULT.set((usize::MAX, usize::MAX, 0));
				assert_eq!(SLOTS.load(Ordering::Relaxed), 7);
				if let Some(Ok(exit)) = &outcome {
					assert_eq!(exit.fuel, 1);
					let want: f64 = if body == independent::ONE {
						-1.875
					} else if body == independent::TWO {
						3.
					} else if body == SUB {
						0.
					} else if body == AXPY {
						42.
					} else if body == FUSED {
						6.
					} else {
						41.
					};
					assert!(scalars(&a.store, a.destination)
						.iter()
						.all(|&v| v.to_bits() == want.to_bits()));
				}
				outcome
			};
			let none = usize::MAX;
			let good = (none, none, 0);
			if body == CARRIED || body == NEG {
				assert!(attempt(good, 0, false).is_none());
				assert_eq!(testing::checks(), 0);
				assert_eq!(loaded.live_destination(), body == CARRIED);
				continue;
			}
			assert!(attempt(good, 0, true).is_none());
			assert_eq!(testing::checks(), 0);
			commit::set_tile_width_for_test(Some(3));
			assert!(attempt(good, 0, false).is_none());
			assert_eq!(testing::checks(), 0);
			commit::set_tile_width_for_test(None);
			with_array_parallelism(NonZeroUsize::MIN, || {
				assert!(attempt(good, 0, false).is_none());
				assert_eq!(testing::checks(), 0);
			});
			for failures in [0, 2, 16, 128, 254] {
				attempt(good, failures, false).unwrap().unwrap();
				assert_eq!(testing::active(), 8 - failures.count_ones() as usize);
			}
			let mut cases = vec![
				(0, none, 0, 0),
				(5, none, 0, 5),
				(10, none, 0, 10),
				(8, 2, 0, 2),
				(none, none, 12, 10),
				(none, none, 13, 10),
			];
			for mode in 2..=11 {
				cases.push((1, none, mode, 1));
			}
			for mode in 15..=17 {
				cases.push((none, none, mode, none));
			}
			#[cfg(panic = "unwind")]
			cases.extend([
				(5, 3, 1, 3),
				(2, 7, 1, 2),
				(0, none, 1, 0),
				(1, none, 1, 1),
				(none, 3, 14, none),
			]);
			for (i, j, mode, expected) in cases {
				let err = attempt((i, j, mode), 0, false).unwrap().unwrap_err();
				let Detail::NativePackedWriteExit {
					slot,
					lo,
					hi,
					checkpoint_fuel,
				} = err.detail
				else {
					std::panic!("{err:?}")
				};
				let range = if expected == none {
					(0, n)
				} else {
					(expected * w, n.min((expected + 1) * w))
				};
				assert_eq!(
					(slot, lo, hi, checkpoint_fuel),
					(r.collection.unwrap().slot, range.0, range.1, fuel),
					"{mode}"
				);
			}
		}
	}
	writers::LOWER.set(false);
	Store::cap_snapshot_room_for_test(None);
}
#[test]
#[ignore = "isolated cache poison"]
fn poison_0445() {
	require_child();
	for body in [AXPY, FUSED, independent::ONE, independent::TWO] {
		let p = program(&format!(
			r#"pub fn main(n) {{
	let z=std::num::Array::filled(n,41.0);
	let x=std::num::Array::filled(n,2.0);
	let y=std::num::Array::filled(n,4.0);
	let acc=1.0; let j=0;
	while j<n {{ {body} j+=1; }}
	z[0]
	}}"#
		));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let r = writer(&regions);
		for w in [1024usize, 16384] {
			let n = 10 * w + 3;
			for tile in [0, 5, 10] {
				execution();
				let mut store = Store::new(crate::experimental_core::heap::Limits {
					entries: 1024,
					bytes: 64 << 20,
				})
				.unwrap();
				let limit = store.root_i64(n as i64);
				let mut executor = Executor::new().unwrap();
				let invalid = cache::invalid_exits();
				writers::LOWER.set(true);
				Store::cap_snapshot_room_for_test(Some(w * 8));
				writers::FAULT.set((tile, usize::MAX, 0));
				let failure = testing::using(
					Settings {
						width: Some(8),
						free: Some(&FREE),
						..Settings::default()
					},
					|| {
						executor
							.invoke_code(&p.code, &mut store, main, &[&limit], 100_000_000)
							.expect_err("no replay")
					},
				);
				writers::FAULT.set((usize::MAX, usize::MAX, 0));
				writers::LOWER.set(false);
				Store::cap_snapshot_room_for_test(None);
				assert_eq!(failure.error.kind, ErrorKind::InvalidCode);
				assert_eq!(
					failure.error.detail,
					Detail::NativePackedWriteExit {
						slot: r.collection.unwrap().slot,
						lo: tile * w,
						hi: n.min((tile + 1) * w),
						checkpoint_fuel: failure.remaining_work.unwrap()
					}
				);
				assert!(executor.is_idle() && failure.cleanup_error.is_none());
				assert_eq!(cache::invalid_exits(), invalid + 1);
				let ready = counters(&p.code)
					.into_iter()
					.find(|row| row.header == r.header)
					.unwrap();
				assert_eq!(ready.state, State::Poisoned);
				assert_eq!(ready.entries, 0);
				assert_eq!(FREE.load(Ordering::Relaxed), 7);
			}
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_admission_0450() {
	run_child("packed::write_tiles::multicore::admission_0450");
}

#[test]
#[ignore = "isolated parallel admission controls"]
fn admission_0450() {
	require_child();
	static EMPTY: AtomicUsize = AtomicUsize::new(0);
	for body in [independent::ONE, independent::TWO] {
		let p = program(&source(body));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let f = p.code.function(main).unwrap();
		let mut r = analyze(&p.code, main)
			.unwrap()
			.into_iter()
			.filter_map(|(_, r)| r.ok())
			.find(|r| r.writes_pair() || r.writes_three())
			.unwrap();
		let loaded = NativeRegion::load(&lower::compile(&r, 0).unwrap()).unwrap();
		let n = 65537;
		let arrays = [vec![41.; n], vec![2.; n], vec![4.; n]];
		writers::LOWER.set(true);
		for plant in [
			"tracked",
			"dynamic",
			"busy",
			"one-cpu",
			"discovery",
			"injection",
			"hook",
			"short",
			"cancel",
		] {
			let mut t = Fixture::with_arrays(
				Store::new(crate::experimental_core::heap::Limits {
					entries: 1024,
					bytes: 64 << 20,
				})
				.unwrap(),
				f,
				&r,
				n,
				arrays.each_ref().map(Vec::as_slice),
			);
			let before = t.window.clone();
			let exit = r
				.exits
				.iter_mut()
				.find(|e| e.status == Status::Continue)
				.unwrap();
			let mut s = Settings {
				width: Some(8),
				free: Some(&FREE),
				..Settings::default()
			};
			match plant {
				"tracked" => r.tracked = 1,
				"dynamic" => exit.dynamic = 1,
				"busy" => s.free = Some(&EMPTY),
				"one-cpu" => s.width = Some(1),
				"discovery" => s.width = Some(0),
				"injection" => cache::inject_write_exit_at_call_for_test(2),
				"hook" => cancel_at_charge_for_test(Some(2)),
				"short" => {
					t.window[t.source_slot as usize] =
						t.store.packed_array_for_test(Kind::F64, &[Value::F64(1.)])
				}
				"cancel" => commit::cancel_at_seam_for_test(Some(1)),
				_ => unreachable!(),
			}
			let initial = t.window.clone();
			let result = testing::using(s, || {
				writers::attempt(
					&r,
					&loaded,
					&mut t.window,
					&mut t.store,
					false,
					2 * n + 2,
					ROOM_FOR_TEST,
				)
			});
			assert!(result.is_none(), "{plant}");
			assert_eq!(testing::active(), 1);
			assert_eq!(t.window, initial);
			assert!(scalars(&t.store, t.destination).iter().all(|&x| x == 41.));
			assert_eq!(FREE.load(Ordering::Relaxed), 7);
			assert_eq!(EMPTY.load(Ordering::Relaxed), 0);
			cache::inject_write_exit_at_call_for_test(0);
			cancel_at_charge_for_test(None);
			commit::cancel_at_seam_for_test(None);
			r.tracked = 0;
			r.exits
				.iter_mut()
				.find(|e| e.status == Status::Continue)
				.unwrap()
				.dynamic = 0;
			t.window = before;
			let e = t.run(&r, &loaded, 2 * n + 2, false, |_, _, _| {}).unwrap();
			assert_eq!((e.status, e.fuel), (Status::Continue, 1));
			let want = if body == independent::ONE { -1.875 } else { 5. };
			assert!(scalars(&t.store, t.destination).iter().all(|&x| x == want));
		}
		writers::LOWER.set(false);
	}
}
