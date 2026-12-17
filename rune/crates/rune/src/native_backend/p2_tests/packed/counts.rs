use super::*;
use crate::execution::{
	error::Detail,
	heap::{Limits, Store},
	region::{
		abi::ExitRecord,
		commit::{self, counts, ROOM_FOR_TEST},
		pair::Operand,
	},
};
use crate::native_backend::{boundary::NativeRegion, lower};
use crate::packed_array::{
	reduce::parallel::testing::{self, Settings},
	Kind, NumericSlice,
};
use core::sync::atomic::{AtomicUsize, Ordering};
static FREE: AtomicUsize = AtomicUsize::new(7);
fn settings() -> Settings {
	Settings {
		width: Some(8),
		free: Some(&FREE),
		..Settings::default()
	}
}
#[test]
#[cfg_attr(miri, ignore = "executes generated code")]
fn run_packed_count_controls() {
	for worker in [
		"count_matrix",
		"count_cache_poison",
		"count_executor",
		"portable_counts",
		"serial_count_budget",
	] {
		run_child(&format!("packed::counts::{worker}"));
	}
}
#[test]
#[ignore = "native comparison count worker"]
fn count_matrix() {
	require_child();
	for float in [false, true] {
		for shape in 0..4 {
			for rev in [false, true] {
				let pair = shape == 1;
				for op in ["<", "<=", ">", ">=", "==", "!="] {
					let zero = if float { "0.0" } else { "0" };
					let rhs = if pair {
						"y[j]"
					} else if shape == 2 {
						"t"
					} else if shape == 3 {
						"x[j]"
					} else {
						zero
					};
					let p = program(&format!("pub fn main(_) {{let n=13;let x=std::num::Array::filled(n,{zero});let y=std::num::Array::filled(n,{zero});let t={zero};let total=0;let pass=0;while pass<3 {{let j=0;while j<n {{if x[j]{op}{rhs} {{total+=1;}} j+=1;}}pass+=1;}} total }}"));
					let main = p.function(Hash::type_hash(["main"])).unwrap();
					let mut rs = analyze(&p.code, main).unwrap();
					let regions: Vec<_> = rs
						.iter_mut()
						.filter_map(|(_, r)| r.as_mut().ok())
						.filter(|r| r.collection.is_some())
						.collect();
					assert_eq!(regions.len(), 2, "{float} {pair} {op}");
					for (idx, r) in regions.into_iter().enumerate() {
						if rev {
							let mut seen = false;
							for node in &mut r.nodes {
								match &mut node.op {
									NodeOp::Get { .. } => seen = true,
									NodeOp::Compare { lhs, rhs, .. } if seen => {
										core::mem::swap(lhs, rhs);
										break;
									}
									_ => {}
								}
							}
						}
						let loaded = NativeRegion::load(&lower::compile(r, 0).unwrap()).unwrap();
						let (proof, _) = loaded.count_code(r.cells()).expect("count proof");
						let accelerated =
							!counts::PORTABLE.get() && std::is_x86_feature_detected!("avx2");
						assert_eq!(proof.predicate.reversed, rev);
						let mut sizes =
							vec![1, 2, 3, 13, 65535, 65536, 65537, 999999, 1000000, 1000001];
						for edge in 1..=9 {
							for w in [4, 32768] {
								sizes.extend([edge * w - 1, edge * w, edge * w + 1]);
							}
						}
						sizes.sort_unstable();
						sizes.dedup();
						for n in sizes {
							if n > 37
								&& (rev
									|| shape > 1
									|| std::env::var_os("FULL_COUNT_MATRIX").is_none())
							{
								continue;
							}
							let cost = if idx == 0 { 3 * (n + 2) + 1 } else { n + 1 };
							let rows = if idx == 0 { 3 * n } else { n };
							for pattern in 0..5 {
								let hit = match op {
									"<" => -1,
									">" | "!=" => 1,
									_ => 0,
								};
								let miss = match op {
									"<=" | "==" => 1,
									">=" => -1,
									_ => 0,
								};
								let x: Vec<i64> = (0..n)
									.map(|i| {
										if pattern == 4 {
											[i64::MIN, i64::MAX, 0, -1, 1][i % 5]
										} else if pattern == 1
											|| pattern == 2 && i == 0
											|| pattern == 3 && i == n - 1
										{
											hit
										} else {
											miss
										}
									})
									.collect();
								let xf: Vec<_> = x
									.iter()
									.enumerate()
									.map(|(i, &v)| {
										if pattern == 4 {
											[
												f64::NEG_INFINITY,
												f64::INFINITY,
												-0.,
												0.,
												f64::NAN,
												1.,
												-1.,
											][i % 7]
										} else {
											v as f64
										}
									})
									.collect();
								let y = vec![0i64; n];
								let yf = vec![0.; n];
								let mut cases = vec![(0, cost, 0, n)];
								if n == 13 {
									for seed in [
										i64::MIN,
										i64::MAX,
										i64::MAX - rows as i64,
										i64::MAX - rows as i64 + 1,
									] {
										cases.push((seed, cost, 0, n));
									}
									for f in 0..=cost + 2 {
										cases.push((-1, f, 0, n));
									}
									cases.extend([
										(0, cost, 1, n),
										(0, cost, 3, n),
										(0, cost, 0, n - 1),
									]);
								}
								let mut store = Store::new(Limits {
									entries: 1024,
									bytes: 256 << 20,
								})
								.unwrap();
								let kind = if float { Kind::F64 } else { Kind::I64 };
								let left = store.packed_array_for_test(
									kind,
									&if float {
										xf.iter().copied().map(Value::F64).collect::<Vec<_>>()
									} else {
										x.iter().copied().map(Value::I64).collect::<Vec<_>>()
									},
								);
								let right = store.packed_array_for_test(
									kind,
									&vec![if float { Value::F64(0.) } else { Value::I64(0) }; n],
								);
								for (seed, fuel, start, m) in cases {
									let a = if float {
										NumericSlice::F64(&xf)
									} else {
										NumericSlice::I64(&x)
									};
									let b = if !pair {
										a
									} else if float {
										NumericSlice::F64(&yf[..m])
									} else {
										NumericSlice::I64(&y[..m])
									};
									let mut frame = vec![0; r.cells()];
									let induction = proof.outer.map_or(proof.index, |x| x.0);
									frame[proof.limit] = n as i64;
									frame[proof.count] = seed;
									frame[induction] = start;
									let mut rec = ExitRecord::new(fuel as u64);
									let status = loaded
										.call_pair(
											&mut frame,
											&mut rec,
											[a, b].map(Operand::Packed),
										)
										.unwrap();
									if std::env::var_os("FULL_COUNT_MATRIX").is_some() {
										std::println!("ROW\t{float} {shape} {rev} {op} {idx} {n} {pattern} {seed} {fuel} {start} {m} {status} {rec:?} {frame:?}");
									}
									let c = r.collection.unwrap();
									let mut init = vec![
										Value::Unit;
										p.code.function(main).unwrap().slots
											as usize
									];
									init[c.slot as usize] = left;
									if pair {
										init[c.second.unwrap() as usize] = if m == n {
											right
										} else {
											store.packed_array_for_test(
												kind,
												&vec![
													if float {
														Value::F64(0.)
													} else {
														Value::I64(0)
													};
													m
												],
											)
										};
									}
									for (i, v) in [
										(proof.limit, n as i64),
										(proof.count, seed),
										(induction, start),
									] {
										init[r.slots[i] as usize] = Value::I64(v);
									}
									if let lower::counts::Other::Slot(i) = proof.predicate.other {
										init[r.slots[i] as usize] =
											if float { Value::F64(0.) } else { Value::I64(0) };
									}
									let width = if n < 100 { 4 } else { 32768 };
									let limits: &[usize] = if n == 33
										|| n == 13
											&& fuel == cost
											&& seed == 0
											&& start == 0
											&& m == n
									{
										&[1, 2, 3, 4, 5, 6, 7, 8, 12]
									} else {
										&[8]
									};
									for &cap in limits {
										let mut window = init.clone();
										if n == 13
											&& start == 0
											&& seed == 0
											&& fuel == cost
											&& m == n
											&& pattern == 0
										{
											counts::WIDTH.set(4);
											testing::reset();
											assert!(counts::attempt(
												r,
												&loaded,
												&mut window,
												&mut store,
												true,
												fuel,
												ROOM_FOR_TEST
											)
											.is_none());
											commit::set_tile_width_for_test(Some(4));
											assert!(counts::attempt(
												r,
												&loaded,
												&mut window,
												&mut store,
												false,
												fuel,
												ROOM_FOR_TEST
											)
											.is_none());
											commit::set_tile_width_for_test(None);
											assert_eq!(testing::checks(), 0);
										}
										counts::WIDTH.set(if n >= 999999 { 0 } else { width });
										counts::LAST.set(None);
										let passes = if idx == 0 { 3 - start } else { 1 };
										let admit = (n != 999999)
											&& ((n > width && cap > 1) || accelerated)
											&& passes > 0
											&& (idx == 0 || start == 0)
											&& (!pair || m >= n)
											&& seed <= i64::MAX - passes * n as i64
											&& fuel
												>= if idx == 0 {
													passes as usize * (n + 2) + 1
												} else {
													n + 1
												};
										testing::using(
											Settings {
												width: Some(cap),
												..settings()
											},
											|| {
												let got = commit::counts::attempt(
													r,
													&loaded,
													&mut window,
													&mut store,
													false,
													fuel,
													ROOM_FOR_TEST,
												);
												assert_eq!(got.is_some(),admit,"{float} {pair} {op} {idx} {n} {pattern} {seed} {fuel} {start} {m}");
												if let Some(got) = got {
													let exit = got.unwrap();
													assert_eq!(counts::USED.get(), accelerated);
													assert_eq!(
														testing::active(),
														cap.min(8).min(n.div_ceil(width))
													);
													assert_eq!(counts::LAST.get(), Some(rec));
													assert_eq!(exit.fuel, rec.fuel as usize);
													for (i, &slot) in r.slots.iter().enumerate() {
														let v = window[slot as usize];
														if rec.written & (1 << i) == 0 {
															assert_eq!(v, init[slot as usize]);
															continue;
														}
														let bits = match v {
															Value::Unit => 0,
															Value::Bool(b) => i64::from(b),
															Value::I64(x) => x,
															Value::F64(x) => x.to_bits() as i64,
															_ => unreachable!(),
														};
														assert_eq!(bits, frame[i]);
													}
												} else {
													assert_eq!(window, init);
												}
											},
										);
										counts::WIDTH.set(0);
									}
								}
							}
						}
					}
				}
			}
		}
	}
}
#[test]
#[ignore = "generated count controls in a child"]
fn portable_counts() {
	require_child();
	counts::PORTABLE.set(true);
	count_matrix();
	count_cache_poison();
	count_executor();
}
#[test]
#[ignore = "count budget controls in a child"]
fn serial_count_budget() {
	require_child();
	use crate::packed_array::reduce::{dispatch, parallel::with_array_parallelism};
	use core::num::NonZeroUsize;
	use std::{boxed::Box, sync::Barrier};
	let p=program("pub fn main(n){let x=std::num::Array::filled(n,1);let c=0;let j=0;while j<n{if x[j]<2{c+=1;}j+=1;}c}");
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let check = |settings: Settings, n: i64| {
		for portable in [true, false] {
			counts::PORTABLE.set(portable);
			counts::USED.set(false);
			counts::LAST.set(None);
			execution();
			testing::using(settings, || {
				let mut store = Store::new(Limits {
					entries: 1024,
					bytes: 64 << 20,
				})
				.unwrap();
				let limit = store.root_i64(n);
				let root = Executor::new()
					.unwrap()
					.invoke_code(&p.code, &mut store, main, &[&limit], 100_000_000)
					.unwrap();
				assert_eq!(
					store.root_scalar(&root).unwrap(),
					Some(crate::execution::value::Scalar::I64(n))
				);
				let expected = n >= 1000000 && !portable && std::is_x86_feature_detected!("avx2");
				assert_eq!(counts::LAST.get().is_some(), expected);
				assert_eq!(counts::USED.get(), expected);
				assert_eq!(testing::active(), 1);
			});
		}
	};
	for n in [999999, 1000000, 1000001] {
		with_array_parallelism(NonZeroUsize::MIN, || check(settings(), n));
	}
	if std::thread::available_parallelism().unwrap().get() == 1 {
		check(Settings::default(), 1000000);
	}
	let pause: &'static Barrier = Box::leak(Box::new(Barrier::new(2)));
	let worker = std::thread::spawn(move || {
		testing::using(
			Settings {
				pause: Some(pause),
				..settings()
			},
			|| {
				let x = vec![1.; 1 << 20];
				dispatch(&x, None, &mut x.len(), true).unwrap()
			},
		)
	});
	pause.wait();
	let held = FREE.load(Ordering::Relaxed);
	let result =
		std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(settings(), 1000000)));
	pause.wait();
	worker.join().unwrap();
	assert_eq!(held, 0);
	result.unwrap();
	assert_eq!(FREE.load(Ordering::Relaxed), 7);
}
#[test]
#[ignore = "native comparison count failure worker"]
fn count_cache_poison() {
	require_child();
	let p = program("pub fn main(n){let x=std::num::Array::filled(n,1);let c=0;let j=0;while j<n{if x[j]<2{c+=1;}j+=1;}c}");
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let rs = analyze(&p.code, main).unwrap();
	let r = rs
		.iter()
		.find_map(|(_, r)| r.as_ref().ok().filter(|r| r.collection.is_some()))
		.unwrap();
	let code = NativeRegion::load(&lower::compile(r, 0).unwrap()).unwrap();
	let (proof, _) = code.count_code(r.cells()).unwrap();
	let slot = r.slots[proof.count];
	const NEVER: usize = usize::MAX;
	counts::WIDTH.set(4);
	for (a, b, mode, lo, hi) in [
		(0, NEVER, 0, 0, 4),
		(4, NEVER, 0, 16, 20),
		(8, NEVER, 0, 32, 33),
		(8, 4, 0, 16, 20),
		(NEVER, NEVER, 2, 0, 33),
		(NEVER, NEVER, 3, 0, 33),
	]
	.into_iter()
	.chain(
		if cfg!(panic = "unwind") {
			&[
				(0, NEVER, 1, 0, 4),
				(1, NEVER, 1, 4, 8),
				(1, 4, 1, 4, 8),
				(1, 4, 4, 0, 33),
			][..]
		} else {
			&[]
		}
		.iter()
		.copied(),
	) {
		execution();
		let mut store = Store::new(Limits {
			entries: 1024,
			bytes: 64 << 20,
		})
		.unwrap();
		let limit = store.root_i64(33);
		let mut executor = Executor::new().unwrap();
		let invalid = cache::invalid_exits();
		counts::BAD.set((a, b, mode));
		let failure = testing::using(settings(), || {
			executor
				.invoke_code(&p.code, &mut store, main, &[&limit], 100_000_000)
				.expect_err("no replay")
		});
		counts::BAD.set((NEVER, NEVER, 0));
		assert_eq!(failure.error.kind, ErrorKind::InvalidCode);
		assert_eq!(
			failure.error.detail,
			Detail::NativeCountExit { slot, lo, hi }
		);
		assert_eq!(failure.remaining_work, Some(counts::OFFER.get()));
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
	for (failures, active) in [(2, 7), (16, 7), (128, 7), (254, 1)] {
		execution();
		testing::using(
			Settings {
				failures,
				..settings()
			},
			|| {
				let obs = native(&p.code, main, &[Arg::I(33)], BIG_FUEL);
				assert_eq!(
					obs.outcome,
					Outcome::Value(Some(crate::execution::value::Scalar::I64(33)))
				);
				assert_eq!(testing::active(), active);
			},
		);
	}
}
#[test]
#[ignore = "native comparison count executor worker"]
fn count_executor() {
	require_child();
	counts::WIDTH.set(4);
	for body in [
		"if x[j]<t{c+=1;}",
		"if t<x[j]{c+=1;}",
		"if x[j]<t && j<7{c+=1;}",
		"c+=1;",
		"c+=x[j];",
		"if x[j]<n{c+=1;}",
		"if x[j]<c{c+=1;}",
		"if x[j]<t{c+=2;}",
	] {
		let p = program(&format!("pub fn main(n){{let x=std::num::Array::filled(n,1);let t=2;let c=0;let pass=0;while pass<3{{let j=0;while j<n{{{body} j+=1;}}pass+=1;}}c}}"));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		execution();
		let args = [Arg::I(33)];
		let expected = plain(&p.code, main, &args, BIG_FUEL);
		testing::using(settings(), || {
			assert_eq!(native(&p.code, main, &args, BIG_FUEL), expected);
			assert_eq!(testing::active() > 1, body == "if x[j]<t{c+=1;}", "{body}");
			if body != "if x[j]<t{c+=1;}" {
				assert_eq!(testing::checks(), 0);
			}
		});
	}
	for (seed, fill, index, len) in [
		(i64::MAX, 3, 0, 33),
		(i64::MAX, 3, 32, 33),
		(i64::MAX, 3, 33, 33),
		(i64::MAX - 99, 1, 33, 33),
		(i64::MAX - 98, 1, 33, 33),
		(i64::MAX - 98, 3, 32, 33),
		(0, 1, 33, 32),
	] {
		let set = if index < 33 {
			format!("x[{index}]=1;")
		} else {
			String::new()
		};
		let p = program(&format!("pub fn main(n){{let x=std::num::Array::filled(n,{fill});let y=std::num::Array::filled({len},2);{set} let c={seed};let pass=0;while pass<3{{let j=0;while j<n{{if x[j]<y[j]{{c+=1;}}j+=1;}}pass+=1;}} c}}"));
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		execution();
		let args = [Arg::I(33)];
		let expected = plain(&p.code, main, &args, BIG_FUEL);
		testing::using(settings(), || {
			assert_eq!(native(&p.code, main, &args, BIG_FUEL), expected);
			let cost = BIG_FUEL - expected.fuel_left.unwrap();
			for fuel in [0, 1, cost - 1, cost, cost + 1] {
				let reference = plain(&p.code, main, &args, fuel);
				assert_eq!(native(&p.code, main, &args, fuel), reference);
			}
		});
	}
	for text in ["pub fn main(n){let x=std::num::Array::filled(n,true);let c=0;let j=0;while j<n{if x[j]{c+=1;}j+=1;}c}",
"pub fn main(n){let x=std::num::Array::filled(n,1);let c=0;let j=0;while j<n{if x[j]<2{c+=1;}j+=2;}c}"]{
let p = program(text);let main=p.function(Hash::type_hash(["main"])).unwrap();
execution();
testing::using(settings(),||{
let args=[Arg::I(33)];
assert_eq!(native(&p.code,main,&args,BIG_FUEL),plain(&p.code,main,&args,BIG_FUEL));assert_eq!(testing::checks(),0);
});
}
	counts::WIDTH.set(0);
	let p = program("pub fn main(n){let x=std::num::Array::filled(n,1);let c=0;let pass=0;while pass<16{let j=0;while j<n{if x[j]<2{c+=1;}j+=1;}pass+=1;}c}");
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	execution();
	testing::using(settings(), || {
		let mut store = Store::new(Limits {
			entries: 1024,
			bytes: 64 << 20,
		})
		.unwrap();
		let limit = store.root_i64(65536);
		let root = Executor::new()
			.unwrap()
			.invoke_code(&p.code, &mut store, main, &[&limit], 100_000_000)
			.unwrap();
		assert_eq!(
			store.root_scalar(&root).unwrap(),
			Some(crate::execution::value::Scalar::I64(1048576))
		);
		assert_eq!(testing::checks(), 0);
	});
}
