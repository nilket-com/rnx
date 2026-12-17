use super::*;
use crate::execution::execute::take_remaining_work_for_test;
use commit::fill::modular::{LAST, PORTABLE};

const FUEL: usize = 20_000_000;
const FIRST: &str = "d0[i] = ((i * 37 % 64) as f64) * 0.25 - 8.0;";
const SETUP: &str = "let s = 0.1; let b = -2.25;";
const SHARED: &str =
	"d0[i] = ((i * 1000003 % 2147483648) as f64) * s - b; d1[i] = s * ((11 * i % 8) as f64) + b;";

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn run_modular_fill_oracle() {
	run_child("packed::index_fill::multi_fill::modular::modular_fill_oracle");
}

#[test]
#[ignore = "native modular fill worker"]
fn modular_fill_oracle() {
	require_child();
	PORTABLE.set(std::env::var_os("FILL_0449_PORTABLE").is_some());
	shapes();
	direct();
	charges();
	seams();
}

fn digest(bits: impl IntoIterator<Item = u64>) -> u64 {
	bits.into_iter().fold(0xcbf29ce484222325, |a, b| {
		(a ^ b).wrapping_mul(0x100000001b3)
	})
}

fn listing(name: &str, p: &frontend::Program) {
	let Some(path) = std::env::var_os("FILL_0449_OUT") else {
		return;
	};
	let path = std::path::PathBuf::from(path);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let f = p.code.function(main).unwrap();
	let mut text = String::new();
	for pc in 0..f.len() {
		let l = f.locations[pc];
		text.push_str(&format!(
			"{pc} {}..{} {:?}\n",
			l.start,
			l.end,
			f.operation(pc).unwrap()
		));
	}
	for (pc, r) in analyze(&p.code, main).unwrap() {
		let r = match r {
			Ok(r) => r,
			Err(e) => {
				text.push_str(&format!("refusal {pc}: {e:?}\n"));
				continue;
			}
		};
		text.push_str(&format!(
			"entry {:?} {:?} {:?}\n",
			r.fills(),
			r.slots,
			r.entry
		));
		for node in &r.nodes {
			let l = f.locations[node.pc as usize];
			text.push_str(&format!(
				"{} {}..{} {:?}\n",
				node.pc, l.start, l.end, node.op
			));
		}
		match lower::compile(&r, 0) {
			Ok(code) => {
				let l = code.listing();
				text.push_str(&format!(
					"{}\n{}\n{}\n{:x?}\n",
					l.clif,
					l.optimized,
					l.vcode,
					code.bytes()
				));
			}
			Err(e) => text.push_str(&format!("compile {e:?}\n")),
		}
	}
	std::fs::write(path.join(format!("{name}.txt")), text).unwrap();
}

fn compare(name: &str, src: &str, eligible: bool) {
	println!("CASE {name}");
	let p = program(src);
	listing(name, &p);
	let base = run(&p, FUEL, false, false);
	let fuel = take_remaining_work_for_test();
	LAST.set(None);
	let native = run(&p, FUEL, true, false);
	assert_eq!(LAST.take().is_some(), eligible, "{name}");
	assert_eq!(base.outcome, native.outcome, "{name}");
	assert_eq!(fuel, take_remaining_work_for_test(), "{name}");
	if eligible {
		assert!(base.outcome.is_ok() && fill_header(&p).is_some(), "{name}");
	}
	println!(
		"ORACLE {name} {eligible} {:?} {:?} {:?}",
		fill_header(&p),
		fuel,
		base.outcome
	);
}

fn shapes() {
	for (name, body) in [
		("bare", "d0[i] = (i % 1) as f64;"),
		("one", "d0[i] = (1 * i % 2) as f64;"),
		("zeros", "d0[i] = -0.0 * ((i % 8) as f64);"),
		("plus", "d0[i] = ((i % 64) as f64) + -0.0;"),
		("neg", "d0[i] = ((i % 8) as f64) * -0.1 - -2.0;"),
		("first", FIRST),
		("shared", SHARED),
		("scale", "d0[i] = s * ((i % 8) as f64);"),
		("bias", "d0[i] = ((i % 8) as f64) - b;"),
		("equal", "d0[i] = (i % 2) as f64; d1[i] = (i % 2) as f64;"),
	] {
		compare(
			name,
			&source(
				&[12; 2][..if body.contains("d1") { 2 } else { 1 }],
				9,
				SETUP,
				body,
			),
			true,
		);
	}
	for (name, expr) in [
		("m0", "i % 0"),
		("mn", "i % -1"),
		("m3", "i % 3"),
		("m97", "i % 97"),
		("m32", "i % 4294967296"),
		("mv", "i % m"),
		("a0", "i * 0 % 8"),
		("an", "i * -3 % 8"),
		("av", "i * a % 8"),
		("sub", "(i - 3) % 8"),
		("affine", "(i * 3 + 1) % 8"),
		("shift", "(i << 1) % 8"),
		("div", "(i / 2) % 8"),
		("cast", "i"),
	] {
		compare(
			name,
			&source(
				&[9],
				9,
				"let m = 8; let a = 37;",
				&format!("d0[i] = ({expr}) as f64;"),
			),
			false,
		);
	}
	for (name, body) in [
		("local_a", "let a = 37; d0[i] = (i * a % 8) as f64;"),
		("local_m", "let m = 8; d0[i] = (i % m) as f64;"),
		("local_p", "let t = i * 37; d0[i] = (t % 8) as f64;"),
		("local_v", "let t = (i * 37 % 8) as f64; d0[i] = t;"),
		(
			"block",
			"d0[i] = { let t = i * 37; ((t % 8) as f64) * 0.5 - 2.0 };",
		),
		("reuse", "let t = (i % 8) as f64; d0[i] = t; d1[i] = t;"),
		("read", "d0[i] = d1[i] + ((i % 8) as f64);"),
		("carried", "s += 1.0; d0[i] = ((i % 8) as f64) * s;"),
		("call", "d0[i] = identity((i % 8) as f64);"),
	] {
		let mut src = source(&[9; 2], 9, SETUP, body);
		if name == "call" {
			src.push_str("\nfn identity(x) { x }");
		}
		compare(name, &src, false);
	}
	for d in 1..=4 {
		let stores = |bad| {
			(0..d)
				.map(|j| {
					format!(
						"d{j}[i] = (i * {} % 8) as f64;\n",
						if j == bad {
							i64::MAX / 3 + 1
						} else {
							i64::MAX / 3
						}
					)
				})
				.collect::<String>()
		};
		compare(
			&format!("max{d}"),
			&source(&[4; 4][..d], 4, "", &stores(d)),
			d <= 2,
		);
		for bad in 0..d {
			let name = format!("overflow{d}_{bad}");
			let src = source(&[4; 4][..d], 4, "", &stores(bad));
			compare(&name, &src, false);
			let p = program(&src);
			let fault = run(&p, FUEL, true, true);
			assert!(fault.outcome.is_err());
			for (j, bits) in fault.capture.unwrap().0.iter().enumerate() {
				assert_eq!(bits[3] == (-(j as f64 + 1.25)).to_bits(), j >= bad);
			}
		}
	}
	for (name, setup) in [
		("tag_s", "let s = true; let b = 1.0;"),
		("tag_b", "let s = 1.0; let b = true;"),
	] {
		compare(name, &source(&[4; 2], 4, setup, SHARED), false);
	}
	compare("short", &source(&[9, 8], 9, SETUP, SHARED), false);
	compare(
		"alias",
		&source(&[9; 2], 9, SETUP, SHARED).replace("std::num::Array::filled(9, -2.25)", "d0"),
		false,
	);
	compare(
		"negative",
		&source(&[9], 9, "", FIRST).replace("let n = 9", "let n = -1"),
		false,
	);
}

fn seams() {
	for n in [
		0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 15, 16, 17, 2149, 16383, 16384, 16385, 32767, 32768, 32769,
		65535, 65536, 65537, 999999, 1000000, 1000001,
	] {
		for d in 1..=2 {
			let src = source(
				&[n + 2; 2][..d],
				n,
				SETUP,
				if d == 1 { FIRST } else { SHARED },
			);
			let p = program(&src);
			let invoke = |native| {
				execution();
				cache::enable_for_test(native);
				let mut store = Store::new(Limits {
					entries: 1024,
					bytes: 128 << 20,
				})
				.unwrap();
				let arg = store.root_i64(0);
				let mut executor = Executor::new().unwrap();
				let main = p.function(Hash::type_hash(["main"])).unwrap();
				let root = executor
					.invoke_code(&p.code, &mut store, main, &[&arg], FUEL)
					.unwrap();
				let mut arrays = Vec::new();
				for j in 0..d {
					let a = store.root_get(&root, j).unwrap();
					let v = store.import(&a).unwrap();
					arrays.push(
						(0..n + 2)
							.map(|k| {
								let Value::F64(f) = store.get(v, k).unwrap() else {
									unreachable!()
								};
								f.to_bits()
							})
							.collect::<Vec<_>>(),
					);
					store.root_release(a).unwrap();
				}
				store.root_release(root).unwrap();
				store.root_release(arg).unwrap();
				assert!(executor.is_idle());
				(arrays, take_remaining_work_for_test())
			};
			let (bits, left) = invoke(false);
			LAST.set(None);
			let (other, rest) = invoke(true);
			assert_eq!(LAST.take().map(|v| (v.0, v.1)), (n > 0).then_some((n, d)));
			assert_eq!(left, rest);
			assert!(other == bits, "{d} {n}");
			println!(
				"ORACLE seam {d} {n} {left:?} {:016x}",
				digest(bits.into_iter().flatten())
			);
		}
	}
}

fn direct() {
	for d in 1..=2 {
		let body = if d == 2 {
			SHARED
		} else {
			"d0[i] = ((i * 1000003 % 2147483648) as f64) * s - b;"
		};
		let p = program(&source(&[9; 2][..d], 9, SETUP, body));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let f = p.code.function(main).unwrap();
		let r = analyzed_fill(&p);
		let fill = r.fills().unwrap();
		let mut native = NativeRegion::load(&lower::compile(&r, 0).unwrap()).unwrap();
		native.install_fill(crate::native_backend::boundary::fill_kernel::prove(&r, f));
		let check = |n: usize, fuel: usize, guard: &str, s: f64, b: f64| {
			let invoke = |jit| {
				let mut store = Store::new(Limits {
					entries: 1024,
					bytes: 256 << 20,
				})
				.unwrap();
				let mut window = vec![Value::Unit; f.slots as usize];
				window[fill.index as usize] = Value::I64(0);
				window[fill.limit as usize] = Value::I64(n as i64);
				window[1 + d] = Value::F64(s);
				window[2 + d] = Value::F64(b);
				let mut owners = Vec::new();
				for (j, &slot) in fill.destinations[..d].iter().enumerate() {
					let len = if guard == "short" && j + 1 == d {
						n - 1
					} else {
						n + 2
					};
					let owner = store.packed_array_for_test(
						crate::packed_array::Kind::F64,
						&vec![Value::F64(f64::from_bits(0x7ff8000000003400 + j as u64)); len],
					);
					owners.push(owner);
					window[slot as usize] = owner;
				}
				let slot = fill.destinations[d - 1] as usize;
				match guard {
					"reader" => store.set_readers_for_test(owners[d - 1], 1),
					"room" => store
						.limit_native_room_for_test(d * 8 * if n < 65536 { n } else { 1024 } - 1),
					"alias" => window[slot] = owners[0],
					"stale" => {
						let Value::Heap(ref mut h) = window[slot] else {
							unreachable!()
						};
						h.generation += 1;
					}
					"scale" => window[1 + d] = Value::Bool(true),
					"bias" => window[2 + d] = Value::I64(0),
					_ => {}
				}
				let mut masks = None;
				LAST.set(None);
				let result = commit::fill::enter_with(
					&r,
					&mut window,
					&mut store,
					guard == "cancel",
					fuel,
					commit::ROOM_FOR_TEST,
					if jit { Some(&native) } else { None },
					|region, frame, record, dst| {
						let status = if jit {
							native.call_fill(frame, record, dst)
						} else {
							Some(simulate::simulate_fill(region, frame, record, dst))
						};
						masks = Some(*record);
						status
					},
				)
				.unwrap();
				let last = LAST.take();
				assert_eq!(
					last.is_some(),
					jit && guard.is_empty() && fuel > (d + 1) * n
				);
				if let Some((rows, count, avx, record)) = last {
					assert_eq!((rows, count), (n, d));
					assert_eq!(
						avx,
						!PORTABLE.get() && std::is_x86_feature_detected!("avx2")
					);
					assert!(masks.is_none());
					masks = Some(record);
				}
				if !guard.is_empty() {
					assert!(result.is_err(), "{guard} {result:?}");
				}
				if guard.is_empty() && fuel > (d + 1) * n {
					let exit = result.unwrap();
					assert_eq!(exit.status, Status::Continue);
					assert_eq!(exit.fuel, fuel - ((d + 1) * n + 1));
					assert_eq!(window[fill.index as usize], Value::I64(n as i64));
					assert_eq!(masks.unwrap().fuel, exit.fuel as u64);
				}
				let cells: Vec<_> = window
					.iter()
					.enumerate()
					.map(|(i, v)| match v {
						Value::F64(v) => format!(
							"F{:016x}",
							if i > 2 + d && v.is_nan() {
								f64::NAN.to_bits()
							} else {
								v.to_bits()
							}
						),
						_ => format!("{v:?}"),
					})
					.collect();
				let bits: Vec<_> = owners
					.into_iter()
					.flat_map(|owner| {
						let Some(crate::packed_array::NumericSlice::F64(xs)) =
							store.numeric_array(owner)
						else {
							unreachable!()
						};
						xs.iter()
							.enumerate()
							.map(|(j, x)| {
								if j < n && guard.is_empty() && fuel > (d + 1) * j + d && x.is_nan()
								{
									f64::NAN.to_bits()
								} else {
									x.to_bits()
								}
							})
							.collect::<Vec<_>>()
					})
					.collect();
				(result, masks, cells, bits)
			};
			let (result, masks, cells, bits) = invoke(false);
			let (actual, record, frame, values) = invoke(true);
			assert_eq!((actual, record), (result, masks));
			assert_eq!(frame, cells);
			assert!(bits == values, "{d} {n} {guard} {fuel}");
			println!("ORACLE direct {d} {n} {fuel} {guard:?} {:x} {:x} {result:?} {masks:?} {cells:?} {:016x}",s.to_bits(),b.to_bits(),digest(bits));
		};
		for n in [9, 65535, 65536, 1000000] {
			let cost = (d + 1) * n + 1;
			if n == 1000000 {
				check(n, cost, "", 0.1, -0.25);
				check(n, cost - 1, "", 0.1, -0.25);
				continue;
			}
			for fuel in (0..2 * (d + 1)).chain(cost - d - 2..=cost) {
				check(n, fuel, "", 0.1, -0.25);
			}
			for guard in [
				"reader", "room", "short", "stale", "cancel", "scale", "bias", "alias",
			] {
				if n <= 65536 && (d == 2 || guard != "alias") {
					check(n, cost, guard, 0.1, -0.25);
				}
			}
		}
		let fp = [
			0.0,
			-0.0,
			0.1,
			-0.3,
			f64::from_bits(1),
			-f64::from_bits(1),
			f64::INFINITY,
			f64::NEG_INFINITY,
			f64::from_bits(0x7ff8000000000abc),
			f64::from_bits(0xfff0000000000123),
		];
		for s in fp {
			for b in fp {
				check(37, FUEL, "", s, b);
			}
		}
	}
}

fn charges() {
	for n in [9, 65536, 1000000] {
		for d in 1..=2 {
			let src = source(&[n; 2][..d], n, SETUP, if d == 1 { FIRST } else { SHARED });
			let p = program(&format!("{}0\n}}", src.rsplit_once('[').unwrap().0));
			let trial = |native, fuel, hook, capture| {
				execution();
				cache::enable_for_test(native);
				let mut store = Store::new(Limits {
					entries: 1024,
					bytes: 128 << 20,
				})
				.unwrap();
				let arg = store.root_i64(0);
				let mut executor = Executor::new().unwrap();
				let main = p.function(Hash::type_hash(["main"])).unwrap();
				if capture {
					cache::capture_fill_for_test();
				}
				cancel_at_charge_for_test(hook);
				let res = executor.invoke_code(&p.code, &mut store, main, &[&arg], fuel);
				cancel_at_charge_for_test(None);
				let observation = match res {
					Ok(root) => {
						store.root_release(root).unwrap();
						Ok(take_remaining_work_for_test().unwrap())
					}
					Err(err) => {
						assert!(err.cleanup_error.is_none());
						Err(StopAt {
							error: err.error,
							remaining: err.remaining_work,
						})
					}
				};
				let setup = if capture {
					let (roots, entry) = cache::take_fill_for_test();
					for root in roots {
						store.root_release(root).unwrap();
					}
					fuel - entry
				} else {
					0
				};
				store.root_release(arg).unwrap();
				assert!(executor.is_idle());
				(observation, setup)
			};
			let setup = trial(true, FUEL, None, true).1;
			let cost = n * (d + 1) + 1;
			for k in (0..2 * (d + 1)).chain(cost - d - 2..=cost) {
				if n > 65536 && k > 0 && k < cost - 1 {
					continue;
				}
				for armed in [false, true] {
					let hook = armed.then_some(setup + k);
					let fuel = if armed { FUEL } else { setup + k };
					let expected = trial(false, fuel, hook, false);
					LAST.set(None);
					assert_eq!(trial(true, fuel, hook, false), expected, "{n} {k} {d}");
					assert_eq!(LAST.take().is_some(), !armed && k == cost);
					println!("ORACLE charge {d} {n} {setup} {k} {armed} {expected:?}");
				}
			}
		}
	}
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn run_modular_fill_failures() {
	run_child("packed::index_fill::multi_fill::modular::modular_fill_failures");
}

#[test]
#[ignore = "isolated failure controls"]
fn modular_fill_failures() {
	require_child();
	use crate::packed_array::reduce::parallel::testing::{self, Settings};
	use commit::fill::modular::{FAULT, LOWER, WIDTH};
	use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
	static FREE: AtomicUsize = AtomicUsize::new(7);
	let s = Settings {
		width: Some(4),
		free: Some(&FREE),
		..Settings::default()
	};
	for (n, w) in [(65, 7), (65537, 16384)] {
		let p = program(&source(&[n; 2], n, SETUP, SHARED));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let r = analyzed_fill(&p);
		let fill = r.fills().unwrap();
		let (expected, checkpoint) = {
			let base = run(&p, FUEL, true, true);
			(base.outcome.unwrap(), base.capture.unwrap().1)
		};
		WIDTH.set(w);
		LOWER.set(true);
		for failures in [0, 2, 14] {
			let result = testing::using(Settings { failures, ..s }, || run(&p, FUEL, true, false));
			assert_eq!(result.outcome.unwrap(), expected);
			assert_eq!(testing::active(), 4 - failures.count_ones() as usize);
			assert_eq!(FREE.load(Relaxed), 7);
		}
		let between = if std::is_x86_feature_detected!("avx2") {
			24
		} else {
			22
		};
		for fault in (1..=8).chain(10..=between) {
			execution();
			let mut store = test_store();
			let arg = store.root_i64(0);
			let mut executor = Executor::new().unwrap();
			let invalid = cache::invalid_exits();
			let outside = matches!(fault, 21 | 22);
			FAULT.set(fault);
			LAST.set(None);
			if outside {
				commit::writers::FAULT.set((
					usize::MAX,
					usize::MAX,
					if fault == 21 { 14 } else { 15 },
				));
			}
			let failure = testing::using(s, || {
				executor
					.invoke_code(&p.code, &mut store, main, &[&arg], FUEL)
					.expect_err("no replay")
			});
			commit::writers::FAULT.set((usize::MAX, usize::MAX, 0));
			FAULT.set(0);
			let private = (10..=20).contains(&fault);
			assert_eq!(LAST.take().is_none(), private);
			assert_eq!(testing::checks(), usize::from(!private));
			let lo = match fault {
				1 | 4 | 21 | 22 | 23 => 0,
				2 | 3 | 5 | 6 | 7 | 24 => w,
				_ => (n - 1) / w * w,
			};
			assert_eq!(failure.error.kind, ErrorKind::InvalidCode);
			assert_eq!(
				failure.error.detail,
				Detail::NativePackedWriteExit {
					slot: fill.destinations[0],
					lo,
					hi: if outside { n } else { n.min(lo + w) },
					checkpoint_fuel: checkpoint
				},
				"fault {fault}"
			);
			assert_eq!(failure.remaining_work, Some(checkpoint));
			assert!(executor.is_idle() && failure.cleanup_error.is_none());
			assert_eq!(cache::invalid_exits(), invalid + 1);
			let ready = counters(&p.code)
				.into_iter()
				.find(|row| row.header == r.header)
				.unwrap();
			assert_eq!(ready.state, State::Poisoned);
			assert_eq!(ready.entries, 0);
			assert_eq!(FREE.load(Relaxed), 7);
			store.root_release(arg).unwrap();
		}
		WIDTH.set(0);
		LOWER.set(false);
	}
}
