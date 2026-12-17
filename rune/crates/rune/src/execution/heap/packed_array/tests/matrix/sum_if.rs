use super::*;
use crate::execution::{array_iter::Comparison, heap::packed_array::sum_if::fast};
use crate::modules::num::array::iterator::tests::sum_if as oracle;

#[test]
fn worker_slots_return_after_spawn_failure() {
	static FREE: AtomicUsize = AtomicUsize::new(7);
	let mut x = std::vec![-1.;65537];
	x[32768] = -0.;
	for failures in [0, 2] {
		let calls = AtomicUsize::new(0);
		let result = testing::using(
			Settings {
				width: Some(3),
				failures,
				free: Some(&FREE),
				..Settings::default()
			},
			|| {
				fast::mapped(&x, &|slice| {
					calls.fetch_add(1, Relaxed);
					(-0., slice[0] == 0.)
				})
				.unwrap()
				.unwrap()
			},
		);
		assert_eq!((result.0.to_bits(), result.1), ((-0f64).to_bits(), true));
		assert_eq!(calls.load(Relaxed), 17);
		assert_eq!(testing::active(), if failures == 0 { 3 } else { 2 });
		assert_eq!(FREE.load(Relaxed), 7);
	}
}

#[test]
#[cfg(not(miri))]
fn values() {
	static FREE: AtomicUsize = AtomicUsize::new(7);
	cache::enable_for_test(true);
	let mut programs = std::collections::BTreeMap::new();
	oracle::cases(|name, x, op, rev, t| {
		let key = (std::string::String::from(op), rev);
		let p = programs.entry(key).or_insert_with(|| {
			let pred = oracle::predicate(op, rev, "t");
			let setup = "let x=std::num::Array::filled(1,0.0);";
			program(&format!(
				"pub fn main(t){{{setup}x.iter().sum_if(|a|{pred})}}"
			))
		});
		let id = p.function(Hash::type_hash(["main"])).unwrap();
		let site = &p.code.function(id).unwrap().iter_sites[0];
		let guard = cache::checkout_for_test(&p.code).unwrap();
		let route = guard.program().regions().iterator(id, site.pc);
		assert!(matches!(route, Some(cache::IterRoute::Filtered)));
		assert!(crate::native_backend::iterator::compile(site).is_err());
		let n = x.len();
		let mut s = Store::new(Limits::default()).unwrap();
		let mut a = Array::reserve(Kind::F64, n).unwrap();
		for &v in x {
			a.append(Some(Element::F64(v))).unwrap();
		}
		let left = s.publish_array(a).unwrap();
		let want = oracle::bits(oracle::reference(x, op, rev, t).0);
		for (native, portable, width) in [
			(false, false, 8),
			(true, true, 1),
			(true, true, 8),
			(true, false, 1),
			(true, false, 8),
		] {
			let mut fuel = n + 7;
			fast::FORCE.set(portable);
			let out = testing::using(
				Settings {
					width: Some(width),
					free: Some(&FREE),
					..Settings::default()
				},
				|| {
					s.iter_run(
						site,
						&[left, Value::F64(t)],
						&mut fuel,
						true,
						if native { route } else { None },
					)
				},
			)
			.unwrap();
			fast::FORCE.set(false);
			let Value::F64(v) = out else { panic!() };
			assert_eq!(
				oracle::bits(v),
				want,
				"{name} {n} {op} {rev} {t} {native} {portable} {width}"
			);
			assert_eq!(fuel, 7);
			assert_eq!(FREE.load(Relaxed), 7);
			assert_eq!(
				testing::active(),
				if native && n >= 1048576 { width } else { 1 }
			);
		}
		s.release(left).unwrap();
		assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
	});
	cache::enable_for_test(false);
}

#[test]
#[cfg(not(miri))]
fn faults() {
	static FREE: AtomicUsize = AtomicUsize::new(7);
	let n = 1048577usize;
	for line in oracle::freeze::FAULTS.lines() {
		let mut cols = line.split('\t');
		let name = cols.next().unwrap();
		let slot = cols.next().unwrap().parse::<usize>().ok();
		let coverage = cols.next().unwrap();
		let mut x = std::vec![-1.;n];
		if let Some(i) = slot {
			x[i * 32768] = -0.;
		}
		let free = if name == "lease_denied" { 0 } else { 7 };
		FREE.store(free, Relaxed);
		let settings = Settings {
			width: Some(8),
			free: Some(&FREE),
			failures: match name {
				"spawn_1" => 2,
				"spawn_4" => 16,
				"spawn_7" => 128,
				"spawn_1_4_7" => 146,
				_ => 0,
			},
			panic: match name {
				"panic_0" => 1,
				"panic_4" => 16,
				_ => 0,
			},
			refuse: name == "output_reserve_denied",
			..Settings::default()
		};
		fast::DENY.set(name == "flag_reserve_denied");
		let visits = (0..n.div_ceil(4096))
			.map(|_| AtomicUsize::new(0))
			.collect::<Rows<_>>();
		let result = testing::using(settings, || {
			fast::mapped(&x, &|block| {
				let i = (block.as_ptr() as usize - x.as_ptr() as usize) / 8 / 4096;
				visits[i].fetch_add(1, Relaxed);
				(-0., block[0] == 0.)
			})
		});
		assert_eq!(FREE.load(Relaxed), free);
		match coverage {
			"once" => {
				let (v, any) = result.unwrap().unwrap();
				assert_eq!((v.to_bits(), any), ((-0f64).to_bits(), true));
				assert!(visits.iter().all(|n| n.load(Relaxed) == 1));
			}
			"serial" => {
				assert!(result.unwrap().is_none());
				assert!(visits.iter().all(|n| n.load(Relaxed) == 0));
			}
			"discard" => {
				assert!(result.is_err());
				assert!(visits.iter().all(|n| n.load(Relaxed) <= 1));
			}
			_ => panic!(),
		}
		let mut fuel = n + 1;
		let out = testing::using(settings, || {
			fast::native(&x, Comparison::Ge, false, 0., true, &mut fuel)
		});
		fast::DENY.set(false);
		if coverage == "discard" {
			let err = out.unwrap_err();
			assert_eq!(err.kind, ErrorKind::Panic);
			assert!(matches!(
				err.detail,
				Detail::Reduction("Array reduction participant panicked")
			));
			assert_eq!(fuel, n + 1);
		} else {
			assert_eq!(out.unwrap().to_bits(), (-0f64).to_bits());
			assert_eq!(fuel, 1);
		}
		assert_eq!(FREE.load(Relaxed), free);
	}
}

#[cfg(not(miri))]
fn budgets(exhaustive: bool) {
	use crate::execution::{array_iter::filtered_fixture_0451, value::Scalar};
	static FREE: AtomicUsize = AtomicUsize::new(7);
	cache::enable_for_test(true);
	let table = oracle::freeze::fuel();
	for (native, portable, deny) in [
		(false, false, false),
		(true, false, false),
		(true, true, false),
		(true, false, true),
	] {
		let mut limits = cache::limits();
		limits.program_regions = 0;
		cache::set_limits_for_test(deny.then_some(limits));
		let code = filtered_fixture_0451("").unwrap();
		let mut e = Executor::new().unwrap();
		e.set_native_enabled(native);
		let mut s = Store::new(Limits::default()).unwrap();
		let mut owner = None;
		let mut prev = None;
		fast::FORCE.set(portable);
		for line in table.lines().skip(1) {
			let mut col = line.split('\t');
			let n = col.next().unwrap().parse::<usize>().unwrap();
			let mode = col.next().unwrap();
			let work = col.next().unwrap().parse::<usize>().unwrap();
			let status = col.next().unwrap();
			let left = col.next().unwrap().parse::<usize>().unwrap();
			let debit = col.next().unwrap().parse::<usize>().unwrap();
			if !exhaustive && work > 4098 && work < n.saturating_sub(1) {
				continue;
			}
			if prev != Some(n) {
				if let Some(v) = owner.take() {
					s.root_release(v).unwrap();
				}
				let mut array = Array::reserve(Kind::F64, n).unwrap();
				array.fill_to(n, Element::F64(1.)).unwrap();
				let v = s.publish_array(array).unwrap();
				owner = Some(s.export(v));
				prev = Some(n);
			}
			let t = match mode {
				"bad_capture" => s.root_bool(true),
				"none" => s.root_f64(2.),
				_ => s.root_f64(0.),
			};
			let before = s.payload_bytes();
			cancel_at_charge_for_test(match mode {
				"armed" => Some(usize::MAX),
				"pending" => Some(0),
				_ => None,
			});
			let out = testing::using(
				Settings {
					width: Some(8),
					free: Some(&FREE),
					..Settings::default()
				},
				|| {
					e.invoke_code(&code, &mut s, 0, &[owner.as_ref().unwrap(), &t], work)
						.map_err(std::boxed::Box::new)
				},
			);
			cancel_at_charge_for_test(None);
			if mode == "armed" || status != "return" || !native || deny {
				assert_eq!(testing::checks(), 0, "{line}");
			}
			if status == "return" {
				let v = out.unwrap_or_else(|e| panic!("{line} {e:?}"));
				assert_eq!(
					s.root_scalar(&v).unwrap(),
					Some(Scalar::F64(if mode == "none" { 0. } else { n as f64 }))
				);
				s.root_release(v).unwrap();
				assert_eq!(take_remaining_work_for_test(), Some(left), "{line}");
			} else {
				let err = out.unwrap_err();
				assert_eq!(
					err.error.kind,
					match status {
						"Cancelled" => ErrorKind::Cancelled,
						"FuelExhausted" => ErrorKind::FuelExhausted,
						"Comparison" => ErrorKind::Type,
						_ => panic!(),
					},
					"{line} {err:?}"
				);
				assert_eq!(
					err.error.location,
					Some(code.function(0).unwrap().locations[0]),
					"{line}"
				);
				assert_eq!(err.remaining_work, Some(left), "{line}");
				assert!(err.cleanup_error.is_none());
			}
			assert_eq!(
				work - left,
				debit + usize::from(work != 0 && mode != "pending")
			);
			assert!(e.is_idle());
			assert_eq!(FREE.load(Relaxed), 7);
			assert_eq!((s.live_entries(), s.payload_bytes()), (1, before));
		}
		if deny {
			assert_eq!(cache::summary(code.id()).unwrap().loaded, 0);
		}
		s.root_release(owner.unwrap()).unwrap();
		cache::set_limits_for_test(None);
		fast::FORCE.set(false);
	}
	cache::enable_for_test(false);
}

#[test]
#[cfg(not(miri))]
fn fuel_edges() {
	budgets(false)
}

#[test]
#[cfg(not(miri))]
#[ignore = "Full frozen sum_if budget matrix including every interior chunk boundary"]
fn fuel_at_every_chunk_boundary() {
	budgets(true)
}

#[test]
#[cfg(not(miri))]
fn after_call() {
	use parallel::with_array_parallelism;
	static FREE: AtomicUsize = AtomicUsize::new(7);
	cache::enable_for_test(true);
	let p=program("pub fn main(_){let x=std::num::Array::filled(1048577,1.0);let a=x.iter().sum_if(|v|v>0.0);let b=std::num::Array::filled(1,0.0);a+b[0]}");
	let id = p.function(Hash::type_hash(["main"])).unwrap();
	let mut s = Store::new(Limits::default()).unwrap();
	let arg = s.root_unit();
	let mut e = Executor::new().unwrap();
	let f = p.code.function(id).unwrap();
	let before = f.code[..f.iter_sites[0].pc as usize]
		.iter()
		.filter(|i| i.is_charged())
		.count()
		+ 256;
	for native in [false, true] {
		e.set_native_enabled(native);
		let settings = Settings {
			width: Some(8),
			free: Some(&FREE),
			..Settings::default()
		};
		let mut run = || {
			testing::using(settings, || {
				e.invoke(&p, &mut s, id, &[&arg], before + 1048578 + 100)
					.map_err(std::boxed::Box::new)
			})
		};
		cancel_at_charge_for_test(Some(before + 1));
		let err = with_array_parallelism(NonZeroUsize::MIN, || {
			with_array_parallelism(NonZeroUsize::new(8).unwrap(), &mut run)
		})
		.unwrap_err();
		cancel_at_charge_for_test(None);
		assert_eq!(err.error.kind, ErrorKind::Cancelled);
		assert_eq!(err.remaining_work, Some(100));
		assert_eq!(testing::checks(), 0);
		let v = with_array_parallelism(NonZeroUsize::MIN, || {
			with_array_parallelism(NonZeroUsize::new(8).unwrap(), &mut run)
		})
		.unwrap();
		assert_eq!(testing::checks(), 0);
		#[cfg(panic = "unwind")]
		assert!(
			std::panic::catch_unwind(|| with_array_parallelism(NonZeroUsize::MIN, || panic!(
				"test restore"
			)))
			.is_err()
		);
		let w = run().unwrap();
		assert_eq!(testing::active(), if native { 8 } else { 1 });
		s.root_release(v).unwrap();
		s.root_release(w).unwrap();
		assert_eq!(FREE.load(Relaxed), 7);
		assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
	}
	cache::enable_for_test(false);
}
