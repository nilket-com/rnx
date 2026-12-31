use super::*;
use crate::execution::region::cache;
use std::{format, vec::Vec as Rows};

mod fuel;

fn frozen(bytes: &[u8], expected: &str) {
	use sha2::{Digest, Sha256};
	use std::{fmt::Write, string::String};
	let mut actual = String::with_capacity(64);
	for byte in Sha256::digest(bytes) {
		write!(actual, "{byte:02x}").unwrap();
	}
	assert_eq!(actual, expected);
}

fn bits(v: f64, raw: bool) -> u64 {
	if !raw && v.is_nan() {
		0x7ff8000000000000
	} else {
		v.to_bits()
	}
}
#[test]
fn iterator_matrix() {
	let (sources, index, outputs) = crate::modules::num::array::iterator::tests::oracle::generate();
	frozen(
		&outputs,
		"89ef1d490c799d5bb390682bacfd24af5226621074c1c61da2e7478fa4e8e9db",
	);
	frozen(
		index.as_bytes(),
		"619b083cf1406e2f8f7030508a2b491b29771fcd9b9f3fc2b72afd035e7feab1",
	);
	frozen(
		sources.as_bytes(),
		"99c531f6b71b8e8465322bbba8336213aad04ee37d62a19b6745896f65a0df04",
	);
	cache::enable_for_test(true);
	let mut count = 0;
	for source in sources.lines() {
		let (name, text) = source.split_once('\t').unwrap();
		let text=text.replace("main(x,y){","main(_){let x=std::num::Array::filled(1,0.0);let y=std::num::Array::filled(1,0.0);").replace(";(",";let s=").replace("sum(),","sum();let z=").replace("collect())}","collect();s+z[0]}");
		let p = program(&text);
		let id = p.function(Hash::type_hash(["main"])).unwrap();
		let sites = &p.code.function(id).unwrap().iter_sites;
		assert_eq!(sites.len(), 2, "{name}");
		if let Some(dir) = std::env::var_os("CAPTURE_448") {
			for site in sites {
				crate::native_backend::iterator::capture(
					site,
					&std::path::Path::new(&dir).join(format!(
						"{name}-{}",
						if site.collect { "collect" } else { "sum" }
					)),
				);
			}
		}
		for site in sites {
			crate::native_backend::iterator::compile(site)
				.unwrap_or_else(|e| panic!("{name} {} {e:?}", site.collect));
		}
		let guard = cache::checkout_for_test(&p.code).unwrap();
		let regions = guard.program().regions();
		for line in index
			.lines()
			.filter(|l| l.split_once('\t').unwrap().0 == name)
		{
			let mut cols = line.split('\t').skip(1);
			let n = cols.next().unwrap().parse::<usize>().unwrap();
			let pattern = cols.next().unwrap().parse::<usize>().unwrap();
			let sum = u64::from_str_radix(cols.next().unwrap(), 16).unwrap();
			let offset = cols.next().unwrap().parse::<usize>().unwrap();
			let expected = &outputs[offset..offset + n * 8];
			let xs = [
				1e16,
				1.,
				-1e16,
				1.,
				-0.,
				0.,
				f64::from_bits(1),
				-7.25,
				4.0,
				1.0000000000000002,
			];
			let ys = [
				-0.5,
				0.25,
				1.5,
				-1.,
				0.,
				-0.,
				3.,
				-2.5,
				7.,
				-1.0000000000000002,
			];
			let special = [
				-0.,
				0.,
				f64::NEG_INFINITY,
				f64::INFINITY,
				f64::from_bits(0x7ff8000000000042),
				f64::from_bits(0xfff0000000000013),
				f64::from_bits(1),
				-f64::from_bits(1),
				-1.,
				1.,
			];
			let x = (0..n)
				.map(|i| match pattern {
					0 => xs[i % 10],
					1 => special[i % 10],
					_ => -0.,
				})
				.collect::<Rows<_>>();
			let y = (0..n)
				.map(|i| {
					if pattern == 1 {
						special[(i + 3) % 10]
					} else {
						ys[i % 10]
					}
				})
				.collect::<Rows<_>>();
			let mut store = Store::new(Limits::default()).unwrap();
			let mut put = |input: &[f64]| {
				let mut a = Array::reserve(Kind::F64, n).unwrap();
				for &v in input {
					a.append(Some(Element::F64(v))).unwrap()
				}
				store.publish_array(a).unwrap()
			};
			let left = put(&x);
			let right = put(&y);
			for site in sites {
				let kernel = regions.iterator(id, site.pc).expect("kernel");
				let mut args = std::vec![left];
				if site.zip {
					args.push(if name == "self" { left } else { right });
				}
				args.extend(
					[0.75, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]
						.into_iter()
						.take(site.captures)
						.map(Value::F64),
				);
				static FREE: AtomicUsize = AtomicUsize::new(7);
				let forced = if (4095..=262145).contains(&n) { 8 } else { 0 };
				for width in -1i32..=forced {
					let native = width >= 0;
					let mut fuel = n + 2;
					let v = testing::using(
						Settings {
							force: width > 0,
							width: (width > 0).then_some(width as usize),
							free: Some(&FREE),
							..Settings::default()
						},
						|| {
							store
								.iter_run(site, &args, &mut fuel, true, native.then_some(kernel))
								.unwrap()
						},
					);
					assert_eq!(FREE.load(Relaxed), 7);
					if width > 0 {
						let jobs = if site.collect {
							n.div_ceil(
								crate::execution::region::commit::staged_tiles::writer_width::<true>(
									n,
									8 << 20,
								),
							)
						} else {
							n.div_ceil(32768)
						};
						assert_eq!(testing::active(), jobs.min(width as usize));
					}
					assert_eq!(fuel, 2);
					if site.collect {
						let vals = store
							.array_owner(v)
							.unwrap()
							.reduction_input(false)
							.unwrap();
						assert_eq!(vals.len(), n);
						for (i, (&a, b)) in vals.iter().zip(expected.as_chunks::<8>().0).enumerate()
						{
							assert_eq!(
								bits(a, name == "identity"),
								u64::from_le_bytes(*b),
								"{line} {i} {native}"
							);
						}
						if n > 0 {
							store.array_set(v, Value::I64(0), Value::F64(42.0)).unwrap();
						}
						store.release(v).unwrap();
					} else {
						let Value::F64(v) = v else { panic!() };
						assert_eq!(bits(v, false), sum, "{line} {native}");
					}
					assert_eq!(store.live_entries(), 2);
				}
			}
			for (v, data) in [(left, &x), (right, &y)] {
				assert!(store
					.array_owner(v)
					.unwrap()
					.reduction_input(false)
					.unwrap()
					.iter()
					.zip(data)
					.all(|(a, b)| a.to_bits() == b.to_bits()));
				store.release(v).unwrap();
			}
			assert_eq!(store.live_entries(), 0);
			count += 1;
		}
	}
	assert_eq!(count, 630);
	cache::enable_for_test(false);
}

use crate::execution::execute::{cancel_at_charge_for_test, take_remaining_work_for_test};
use crate::packed_array::reduce::parallel::{
	self,
	testing::{self, Settings},
};
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
#[test]
#[cfg(not(miri))]
fn iterator_work() {
	cache::enable_for_test(true);
	for n in [
		0usize, 1, 2, 7, 8, 9, 4095, 4096, 4097, 8193, 999999, 1000000, 1000001, 1048575, 1048576,
		1048577,
	] {
		for collect in [false, true] {
			let terminal = if collect {
				"collect().len() as f64"
			} else {
				"sum()"
			};
			let p=program(&format!("pub fn main(_){{let x=std::num::Array::filled({n},1.0);let a=x.iter().{terminal};let z=std::num::Array::filled(1,0.0);a+z[0]}}"));
			let id = p.function(Hash::type_hash(["main"])).unwrap();
			let f = p.code.function(id).unwrap();
			let site = &f.iter_sites[0];
			let mut s = Store::new(Limits::default()).unwrap();
			let mut e = Executor::new().unwrap();
			let arg = s.root_unit();
			let before = f.code[..site.pc as usize]
				.iter()
				.filter(|i| i.is_charged())
				.count()
				+ n.div_ceil(4096).saturating_sub(1);
			for native in [false, true] {
				e.set_native_enabled(native);
				let full = n + before + 100;
				let run = |s: &mut Store, e: &mut Executor| {
					let v = e.invoke(&p, s, id, &[&arg], full).unwrap();
					assert_eq!(
						s.root_scalar(&v).unwrap(),
						Some(crate::execution::value::Scalar::F64(n as f64))
					);
					s.root_release(v).unwrap();
					assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
					take_remaining_work_for_test().unwrap()
				};
				let rem = run(&mut s, &mut e);
				for cut in [0, 1, 4095, 4096, 4097, n.saturating_sub(1), n, n + 1] {
					if cut > n {
						continue;
					}
					let err = e.invoke(&p, &mut s, id, &[&arg], before + cut).unwrap_err();
					assert_eq!(err.error.kind, ErrorKind::FuelExhausted);
					assert_eq!(
						err.error.location,
						Some(f.locations[site.pc as usize]),
						"{n} {cut} {before}"
					);
					assert_eq!(err.remaining_work, Some(cut.saturating_sub(1) % 4096));
					assert!(err.cleanup_error.is_none() && e.is_idle());
					assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
				}
				for tick in [before, before + 1] {
					cancel_at_charge_for_test(Some(tick));
					let err = e.invoke(&p, &mut s, id, &[&arg], full).unwrap_err();
					cancel_at_charge_for_test(None);
					assert_eq!(err.error.kind, ErrorKind::Cancelled);
					assert_eq!(
						err.remaining_work,
						Some(full - before - if tick == before { 0 } else { n + 1 })
					);
					assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
				}
				if collect {
					FAIL_ITER_ALLOC.set(true);
					let err = e.invoke(&p, &mut s, id, &[&arg], full).unwrap_err();
					assert_eq!(err.error.kind, ErrorKind::Allocation);
					assert_eq!(err.remaining_work, Some(full - before - 1));
					assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
				}
				testing::reset();
				cancel_at_charge_for_test(Some(usize::MAX));
				assert_eq!(run(&mut s, &mut e), rem);
				cancel_at_charge_for_test(None);
				assert_eq!(testing::checks(), 0);
			}
		}
	}
	cache::enable_for_test(false)
}
#[test]
#[cfg(not(miri))]
fn iterator_workers() {
	static FREE: AtomicUsize = AtomicUsize::new(7);
	cache::enable_for_test(true);
	for collect in [false, true] {
		let n = 262145;
		let terminal = if collect { "collect()[0]" } else { "sum()" };
		let p=program(&format!("pub fn main(_){{let x=std::num::Array::filled({n},1.0);x.iter().map(|a|a*2.0).{terminal}}}"));
		let id = p.function(Hash::type_hash(["main"])).unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let arg = store.root_unit();
		let mut e = Executor::new().unwrap();
		let mut baseline = None;
		for width in 1..=8 {
			for (failures, panic) in [(0, 0), (2, 0), (254, 0), (0, 1), (0, 2), (0, 3)] {
				if width == 1 && panic != 0 {
					continue;
				}
				let settings = Settings {
					force: true,
					width: Some(width),
					failures,
					panic,
					free: Some(&FREE),
					..Settings::default()
				};
				testing::using(settings, || {
					let out = e.invoke(&p, &mut store, id, &[&arg], n * 3);
					if panic != 0 {
						let err = out.unwrap_err();
						assert_eq!(err.error.kind, ErrorKind::Panic);
						assert!(err.cleanup_error.is_none());
						assert!(format!("{}", err.message(&p)).contains(if collect {
							"Array collect participant panicked"
						} else {
							"Array reduction participant panicked"
						}));
					} else {
						let root = out.unwrap();
						assert_eq!(
							store.root_scalar(&root).unwrap(),
							Some(crate::execution::value::Scalar::F64(if collect {
								2.0
							} else {
								2.0 * n as f64
							}))
						);
						store.root_release(root).unwrap();
						let left = take_remaining_work_for_test().unwrap();
						assert_eq!(left, *baseline.get_or_insert(left));
						assert_eq!(
							testing::active(),
							match failures {
								0 => width,
								2 => width.saturating_sub(1).max(1),
								_ => 1,
							}
						);
					}
					assert!(e.is_idle());
					assert_eq!(FREE.load(Relaxed), 7);
					assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
				});
			}
		}
	}
	cache::enable_for_test(false)
}

#[test]
fn iterator_safe_scheduler() {
	static FREE: AtomicUsize = AtomicUsize::new(7);
	use crate::execution::region::commit::writers::schedule::schedule;
	for failures in [0, 2, 254] {
		for panic in [0, 1, 2, 3] {
			testing::using(
				Settings {
					width: Some(3),
					failures,
					panic,
					free: Some(&FREE),
					..Settings::default()
				},
				|| {
					let mut v = [core::mem::MaybeUninit::<f64>::uninit(); 17];
					let mut lease = parallel::acquire(5).unwrap();
					let r = schedule(&mut v, 4, &mut lease, |lo, part| {
						for (i, d) in part.iter_mut().enumerate() {
							d.write((lo + i) as f64);
						}
						Ok((lo + part.len() == 17).then_some(()))
					});
					assert_eq!(r.is_err(), panic & !failures != 0);
					drop(lease);
					assert_eq!(FREE.load(Relaxed), 7);
				},
			);
		}
	}
}

#[test]
#[cfg(not(miri))]
fn iterator_denials() {
	use core::num::NonZeroUsize;
	use std::{boxed::Box, sync::Barrier};
	let single = std::thread::available_parallelism().unwrap().get() == 1;
	cache::enable_for_test(true);
	for terminal in ["sum()", "collect()[0]"] {
		let p = program(&format!(
			"pub fn main(_){{let x=std::num::Array::filled(1048577,1.0);x.iter().{terminal}}}"
		));
		let id = p.function(Hash::type_hash(["main"])).unwrap();
		let mut e = Executor::new().unwrap();
		let mut store = Store::new(Limits::default()).unwrap();
		let arg = store.root_unit();
		let mut run = || {
			testing::reset();
			let v = e.invoke(&p, &mut store, id, &[&arg], 2000000).unwrap();
			assert_eq!(
				store.root_scalar(&v).unwrap(),
				Some(crate::execution::value::Scalar::F64(
					if terminal == "sum()" { 1048577. } else { 1. }
				))
			);
			assert_eq!(testing::active(), 1);
			store.root_release(v).unwrap();
		};
		if single {
			run();
		}
		parallel::with_array_parallelism(NonZeroUsize::new(1).unwrap(), || {
			parallel::with_array_parallelism(NonZeroUsize::new(8).unwrap(), &mut run)
		});
		static SLOTS: AtomicUsize = AtomicUsize::new(7);
		let barrier: &'static Barrier = Box::leak(Box::new(Barrier::new(2)));
		std::thread::scope(|s| {
			let h = s.spawn(move || {
				testing::using(
					Settings {
						free: Some(&SLOTS),
						width: Some(8),
						pause: Some(barrier),
						..Settings::default()
					},
					|| {
						let mut fuel = 1048577;
						reduce::dispatch(&std::vec![1.;fuel], None, &mut fuel, true)
							.unwrap()
							.unwrap()
					},
				)
			});
			barrier.wait();
			let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
				assert_eq!(SLOTS.load(Relaxed), 0);
				testing::using(
					Settings {
						free: Some(&SLOTS),
						..Settings::default()
					},
					run,
				)
			}));
			barrier.wait();
			assert_eq!(h.join().unwrap(), 1048577.);
			result.unwrap();
		});
		assert_eq!(SLOTS.load(Relaxed), 7);
	}
	cache::enable_for_test(false);
}
#[test]
#[cfg(not(miri))]
fn iterator_dynamic() {
	let source = "pub fn main(_){let a=std::num::Array::filled(2,1.0);let s=\"abc\";a.iter().map(|v|s+s).collect().len()}";
	let p = program(source);
	let id = p.function(Hash::type_hash(["main"])).unwrap();
	for enabled in [false, true] {
		let mut e = Executor::new().unwrap();
		e.set_native_enabled(enabled);
		let mut s = Store::new(Limits::default()).unwrap();
		let arg = s.root_unit();
		let err = e.invoke(&p, &mut s, id, &[&arg], 100).unwrap_err();
		assert_eq!(err.error.detail, Detail::Reduction(RESULT));
		assert_eq!(
			err.error.location.unwrap().start as usize,
			source.find("a.iter()").unwrap()
		);
		assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
	}
}

#[test]
#[cfg(not(miri))]
fn iterator_malformed() {
	use crate::execution::region::commit::writers::FAULT;
	static FREE: AtomicUsize = AtomicUsize::new(7);
	cache::enable_for_test(true);
	for terminal in ["sum()", "collect()[0]"] {
		let p = program(&format!(
			"pub fn main(_){{let x=std::num::Array::filled(262145,1.0);x.iter().{terminal}}}"
		));
		let id = p.function(Hash::type_hash(["main"])).unwrap();
		let mut e = Executor::new().unwrap();
		let mut s = Store::new(Limits::default()).unwrap();
		let arg = s.root_unit();
		testing::using(
			Settings {
				force: true,
				width: Some(3),
				free: Some(&FREE),
				..Settings::default()
			},
			|| {
				for mode in [0, 15, 16, 17] {
					if mode != 0 && terminal == "sum()" {
						continue;
					}
					crate::native_backend::boundary::SHORT_ITER.set(mode == 0);
					let prior_fault = FAULT.replace((usize::MAX, usize::MAX, mode));
					let err = e.invoke(&p, &mut s, id, &[&arg], 500000).unwrap_err();
					FAULT.set(prior_fault);
					assert_eq!(err.error.kind, ErrorKind::Panic);
					assert!(err.remaining_work.unwrap() > 490000);
					assert!(err.cleanup_error.is_none() && e.is_idle());
					assert_eq!(FREE.load(Relaxed), 7);
					assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
					let ok = e.invoke(&p, &mut s, id, &[&arg], 500000).unwrap();
					s.root_release(ok).unwrap();
				}
			},
		);
	}
	cache::enable_for_test(false);
}

#[test]
fn iterator_all_cuts() {
	let data = fuel::table();
	frozen(
		data.as_bytes(),
		"c84b8bf9b79eef0a78b674716b55f94a4e4e2da7cf1719e7a90d7c9c9667fc21",
	);
	for line in data.lines().skip(1) {
		let mut cols = line.split('\t');
		let collect = cols.next().unwrap() == "collect";
		let n = cols.next().unwrap().parse::<usize>().unwrap();
		let fault = cols.next().unwrap();
		let mut fuel = cols.next().unwrap().parse::<usize>().unwrap();
		let mut allocations = 0;
		let mut publications = 0;
		let result = (|| {
			if fault == "pending" {
				return "Cancelled";
			}
			let Some(left) = fuel.checked_sub(1) else {
				return "FuelExhausted";
			};
			fuel = left;
			if collect {
				if Kind::F64.fill_bytes(n).is_err() {
					return "CapacityOverflow";
				}
				if matches!(fault, "entries" | "bytes") {
					return "StoreCapacity";
				}
				if left < n.min(reduce::CHUNK) {
					return "FuelExhausted";
				}
				allocations += 1;
				if fault == "alloc" {
					return "Allocation";
				}
			}
			if fault.starts_with("panic") {
				return "Panic";
			}
			for start in (0..n).step_by(reduce::CHUNK) {
				if debit_chunk(&mut fuel, (n - start).min(reduce::CHUNK)).is_err() {
					return "FuelExhausted";
				}
			}
			publications = usize::from(collect);
			"return"
		})();
		assert_eq!(result, cols.next().unwrap(), "{line}");
		for value in [fuel, allocations, publications] {
			assert_eq!(
				value,
				cols.next().unwrap().parse::<usize>().unwrap(),
				"{line}"
			)
		}
	}
}

#[test]
#[cfg(not(miri))]
fn iterator_forced_refusal() {
	cache::enable_for_test(true);
	let mut limits = cache::limits();
	limits.program_code_bytes = 0;
	cache::set_limits_for_test(Some(limits));
	let p=program("pub fn main(_){let x=std::num::Array::filled(4097,1.0);x.iter().map(|a|a+2.0).collect().iter().sum()}");
	let id = p.function(Hash::type_hash(["main"])).unwrap();
	let mut s = Store::new(Limits::default()).unwrap();
	let mut e = Executor::new().unwrap();
	e.set_native_enabled(true);
	let arg = s.root_unit();
	let out = e.invoke(&p, &mut s, id, &[&arg], 10000).unwrap();
	assert_eq!(
		s.root_scalar(&out).unwrap(),
		Some(crate::execution::value::Scalar::F64(12291.))
	);
	assert_eq!(cache::summary(p.code.id()).unwrap().loaded, 0);
	cache::set_limits_for_test(None);
	cache::enable_for_test(false);
}

mod sum_if;
