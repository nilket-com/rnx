use super::*;
use crate::packed_array::reduce::parallel::testing::{self, using, Settings};
use crate::runtime::with_array_parallelism;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

fn setup() -> (Vm, Executor, Store) {
	(
		stock("pub fn sum(x){x.sum()} pub fn dot(x,y){x.dot(y)} pub fn square(x){x.dot(x)}"),
		Executor::new().unwrap(),
		Store::new(Limits {
			bytes: 1 << 30,
			..Limits::default()
		})
		.unwrap(),
	)
}

#[test]
#[cfg(not(miri))]
fn parallel_reductions_match_across_engines_and_fuel_limits() {
	static AVAILABLE: AtomicUsize = AtomicUsize::new(7);
	let n = 8 * 32768 + 1;
	let (mut vm, mut e, mut s) = setup();
	let code = fixture(ARRAY_SUM);
	let root = owner(&mut s, n, Element::F64(1.0));
	let a = stock_array(&vec![1.; n]);
	let opts = Settings {
		force: true,
		width: Some(8),
		free: Some(&AVAILABLE),
		..Settings::default()
	};
	let mut check = |expected| {
		testing::reset();
		let r = vm.call(["sum"], (a.clone(),)).unwrap();
		assert!(matches!(r.as_inline(),Some(Inline::Float(v)) if *v==n as f64));
		assert_eq!(testing::active(), expected);
		for native in [false, true] {
			testing::reset();
			e.set_native_enabled(native);
			let result = e.invoke_code(&code, &mut s, 0, &[&root], n + 1).unwrap();
			same(s.import(&result).unwrap(), Value::F64(n as f64));
			s.root_release(result).unwrap();
			assert_eq!(testing::active(), expected);
			assert_eq!(execute::take_remaining_work_for_test(), Some(0));
		}
	};
	using(opts, || {
		check(8);
		with_array_parallelism(NonZeroUsize::new(3).unwrap(), || {
			check(3);
			with_array_parallelism(NonZeroUsize::new(6).unwrap(), || check(3));
			let r: core::result::Result<(), ()> = with_array_parallelism(NonZeroUsize::MIN, || {
				check(1);
				Err(())
			});
			assert!(r.is_err());
			check(3);
		});
		check(8);
	});
	#[cfg(panic = "unwind")]
	for panic in [1, 2, 3] {
		using(Settings { panic, ..opts }, || {
			assert!(vm.call(["sum"], (a.clone(),)).is_err());
			for native in [false, true] {
				e.set_native_enabled(native);
				let err = e
					.invoke_code(&code, &mut s, 0, &[&root], n + 1)
					.err()
					.unwrap();
				assert_eq!(err.error.kind, ErrorKind::Panic);
				assert_eq!(
					err.error.detail,
					Detail::Reduction("Array reduction participant panicked")
				);
				assert_eq!(err.remaining_work, Some(n));
				assert!(err.cleanup_error.is_none() && e.is_idle());
			}
		});
		assert_eq!(AVAILABLE.load(Relaxed), 7);
		using(opts, || {
			let r = e.invoke_code(&code, &mut s, 0, &[&root], n + 1).unwrap();
			s.root_release(r).unwrap();
		});
	}
	using(opts, || {
		for native in [false, true] {
			e.set_native_enabled(native);
			e.request_cancel();
			let err = e
				.invoke_code(&code, &mut s, 0, &[&root], n + 1)
				.err()
				.unwrap();
			assert_eq!(err.error.kind, ErrorKind::Cancelled);
			assert_eq!(err.remaining_work, Some(n + 1));
			execute::cancel_at_charge_for_test(Some(0));
			let err = e
				.invoke_code(&code, &mut s, 0, &[&root], n + 1)
				.err()
				.unwrap();
			assert_eq!(err.error.kind, ErrorKind::Cancelled);
			execute::cancel_at_charge_for_test(Some(1));
			let result = e.invoke_code(&code, &mut s, 0, &[&root], n + 1).unwrap();
			s.root_release(result).unwrap();
			#[cfg(feature = "native-code")]
			assert!(execute::cancel_hook_armed_for_test());
			execute::cancel_at_charge_for_test(None);
			assert_eq!(testing::checks(), 0);
		}
	});
	s.root_release(root).unwrap();
	assert_eq!(s.live_entries(), 0);
}

#[test]
#[ignore = "full parallel reduction matrix"]
fn parallel_sum_and_dot_match_across_widths_and_aliases() {
	static AVAILABLE: AtomicUsize = AtomicUsize::new(7);
	let (mut vm, mut e, mut s) = setup();
	let sum = fixture(ARRAY_SUM);
	let dot = fixture(ARRAY_DOT);
	let mut lens = BTreeSet::from([0usize, 1, 7, 8, 9, 65536, 1_000_000, 10_000_000]);
	for edge in (1..=17)
		.map(|n| n * 4096)
		.chain([3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33].map(|n| n * 32768))
	{
		lens.extend([edge - 1, edge, edge + 1]);
	}
	for n in lens {
		let mut seed = 0x439123456789abcdu64 ^ n as u64;
		let mut next = || {
			seed ^= seed << 13;
			seed ^= seed >> 7;
			seed ^= seed << 17;
			f64::from_bits((seed & 0x800fffffffffffff) | ((980 + seed % 88) << 52))
		};
		let mut x: Vec<_> = (0..n).map(|_| next()).collect();
		let mut y: Vec<_> = (0..n).map(|_| next()).collect();
		for kind in [
			"finite",
			"cancel",
			"negative_zero",
			"subnormal",
			"inf",
			"negative_inf",
			"nan",
		] {
			match kind {
				"finite" => (),
				"cancel" => {
					for (i, v) in x.iter_mut().enumerate() {
						*v = [1e16, 1., -1e16, 1.][(i / 4096) % 4];
					}
					y.fill(1.)
				}
				"negative_zero" => x.fill(-0.),
				"subnormal" => x.fill(f64::from_bits(1)),
				_ => {
					x.fill(1.);
					if n > 0 {
						x[n - 1] = match kind {
							"inf" => f64::INFINITY,
							"negative_inf" => f64::NEG_INFINITY,
							_ => f64::NAN,
						};
					}
				}
			}
			let a = stock_array(&x);
			let b = stock_array(&y);
			let left = floats(&mut s, &x);
			let right = floats(&mut s, &y);
			for (method, rhs) in [
				("sum", None),
				("dot", Some(y.as_slice())),
				("alias", Some(x.as_slice())),
			] {
				let args: &[&Root] = match method {
					"sum" => &[&left],
					"dot" => &[&left, &right],
					_ => &[&left, &left],
				};
				let code = if method == "sum" { &sum } else { &dot };
				let expected = bits(reference(&x, rhs));
				std::println!("A\t{n}\t{kind}\t{method}\t{expected}");
				for width in 1..=8 {
					let opts = Settings {
						force: true,
						width: Some(width),
						free: Some(&AVAILABLE),
						..Settings::default()
					};
					using(opts, || {
						let count = width.min(n.div_ceil(32768)).max(1);
						let result = match method {
							"sum" => vm.call(["sum"], (a.clone(),)),
							"dot" => vm.call(["dot"], (a.clone(), b.clone())),
							_ => vm.call(["square"], (a.clone(),)),
						}
						.unwrap();
						let Some(Inline::Float(z)) = result.as_inline() else {
							unreachable!()
						};
						assert_eq!(bits(*z), expected);
						assert_eq!(testing::active(), count);
						for native in [false, true] {
							testing::reset();
							e.set_native_enabled(native);
							let r = e.invoke_code(code, &mut s, 0, args, n + 1).unwrap();
							let Value::F64(z) = s.import(&r).unwrap() else {
								unreachable!()
							};
							assert_eq!(bits(z), expected);
							assert_eq!(testing::active(), count);
							assert_eq!(execute::take_remaining_work_for_test(), Some(0));
							s.root_release(r).unwrap();
						}
					});
				}
				if kind == "finite"
					&& [4097, 32769, 1048575, 1048576, 1048577, 1081345].contains(&n)
				{
					let mut budgets = BTreeSet::from([0, n - 1, n, n + 1, n + 2]);
					for j in (4096..n).step_by(4096) {
						budgets.extend([j - 1, j, j + 1]);
					}
					for f in budgets {
						let rem = if f >= n { f - n } else { f % 4096 };
						let outcome = if f < n { "FuelExhausted" } else { &expected };
						for native in [false, true] {
							e.set_native_enabled(native);
							using(
								Settings {
									force: true,
									width: Some(8),
									free: Some(&AVAILABLE),
									..Settings::default()
								},
								|| {
									let result = e.invoke_code(code, &mut s, 0, args, f + 1);
									assert_eq!(execute::take_remaining_work_for_test(), Some(rem));
									if f < n {
										let err = result.err().unwrap();
										assert_eq!(err.error.kind, ErrorKind::FuelExhausted);
										assert!(err.cleanup_error.is_none());
										assert_eq!(testing::checks(), 0);
									} else {
										let r = result.unwrap();
										let Value::F64(z) = s.import(&r).unwrap() else {
											unreachable!()
										};
										assert_eq!(bits(z), expected);
										s.root_release(r).unwrap();
									}
									assert!(e.is_idle());
								},
							);
						}
						std::println!("F\t{n}\t{method}\t{f}\t{rem}\t{outcome}");
					}
				}
			}
			for (root, input) in [(left, &x), (right, &y)] {
				let v = s.import(&root).unwrap();
				let data = s.array_owner(v).unwrap().reduction_input(false).unwrap();
				assert!(data
					.iter()
					.zip(input)
					.all(|(a, b)| a.to_bits() == b.to_bits()));
				s.root_release(root).unwrap();
			}
			assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
		}
	}
}
