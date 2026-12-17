//! Checked reference for write-only packed writers. Keep the checked loop
//! body, locations and SET charge, substituting borrowed test arrays at entry.
use super::*;
use crate::execution::code::Builder;
use crate::packed_array::reduce::parallel::with_array_parallelism;
use core::num::NonZeroUsize;

pub(super) const ONE: &str = "let a = x[j]; let b = a; z[j] = -(b * acc) + 0.25 / a;";
pub(super) const TWO: &str = "let a = x[j]; let b = y[j]; z[j] = a * b + 0.5 * a - b;";
const CASES: &[(&str, &str)] = &[
	("one", ONE),
	("two", TWO),
	("copy", "z[j] = x[j];"),
	("reverse", "z[j] = y[j] + 0.5 * x[j];"),
	("repeat", "z[j] = x[j] * x[j] - x[j];"),
	("repeat2", "z[j] = (x[j] - y[j]) / (y[j] + x[j]);"),
	("divide", "z[j] = x[j] / y[j];"),
	("reverse_divide", "z[j] = y[j] / x[j];"),
	("zero", "z[j] = x[j] / 0.0;"),
	("negative_zero", "z[j] = x[j] / -0.0;"),
	(
		"row",
		"let a = x[j]; a += 1.0; a -= acc; a *= 3.0; a /= -2.0; z[j] = a;",
	),
	("sub", "z[j] = (x[j] - y[j]) * acc;"),
	(
		"horner",
		"let a=x[j]; z[j]=((((((((1.0*a+2.0)*a+3.0)*a+4.0)*a+5.0)*a+6.0)*a+7.0)*a+8.0)*a+9.0);",
	),
	("in_place", AXPY),
	("fused", FUSED),
	("sum", CARRIED),
	("product", "acc *= x[j]; z[j] = acc;"),
	("nonprefix", "acc += x[j]; z[j] = acc + -0.0;"),
	("overwrite", "let a = acc; acc = 2.0; z[j] = a * x[j];"),
	("dead", "let a = acc + 1.0; acc = x[j]; z[j] = x[j];"),
	("old", "z[j] = x[j] - z[j];"),
	("third", "z[j] = (x[j] + y[j]) / t[j];"),
	("shift", "z[j] = x[j+1];"),
	("foreign", "z[j] = x[n];"),
	("twice", "z[j] = x[j]; z[j] = y[j];"),
	("branch", "if j < 2 { z[j] = x[j]; }"),
	("call", "z[j] = x[j] + (y.len() as f64);"),
];

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn run_independent_writer_oracle() {
	run_child("packed::write_tiles::independent::independent_writer_oracle");
}

#[test]
#[ignore = "checked and generated writer worker"]
fn independent_writer_oracle() {
	require_child();
	with_array_parallelism(NonZeroUsize::MIN, || {
		for &(name, body) in CASES {
			println!("CASE {name}");
			let mut src = source(body);
			if name == "third" {
				src = src.replace(
					"let acc",
					"let t = std::num::Array::from_f64_vec([1.0,2.0,3.0,4.0,5.0]); let acc",
				);
			}
			let p = program(&src);
			let main = p.function(Hash::type_hash(["main"])).unwrap();
			let f = p.code.function(main).unwrap();
			let mut listing = src;
			for pc in 0..f.len() {
				let l = f.locations[pc];
				listing.push_str(&format!(
					"\n{pc} {}..{} {} {:?}",
					l.start,
					l.end,
					f.instructions()[pc].is_charged(),
					f.operation(pc).unwrap()
				));
			}
			listing.push_str(&format!("\nargs {:?}\n", f.args));
			let regions = analyze(&p.code, main).unwrap();
			for (pc, item) in &regions {
				let r = match item {
					Err(e) => {
						listing.push_str(&format!("refusal {pc} {e:?}\n"));
						continue;
					}
					Ok(r) => r,
				};
				listing.push_str(&format!(
					"region {pc} {:?} {:?} {}\n",
					r.slots, r.entry, r.tracked
				));
				for node in &r.nodes {
					listing.push_str(&format!(
						"{} {:?} {:?} {:?}\n",
						node.pc, node.op, node.charged, node.next
					));
				}
				for e in &r.exits {
					listing.push_str(&format!("exit {e:?}\n"));
				}
				let c = lower::compile(r, 0).unwrap();
				if matches!(
					name,
					"one" | "two" | "repeat" | "repeat2" | "negative_zero" | "row"
				) {
					crate::native_backend::audit::independent::plants::exercise(name, r);
				}
				let v = c.listing();
				listing.push_str(&format!(
					"{}\n{}\n{}\n{:x?}\n",
					v.clif,
					v.optimized,
					v.vcode,
					c.bytes()
				));
				println!(
					"ROUTE {name} {pc} pair={} three={} live={} independent={} tracked={}",
					r.writes_pair(),
					r.writes_three(),
					c.live_destination,
					c.independent,
					r.tracked
				);
			}
			if let Some(path) = std::env::var_os("WRITER_0450_OUT") {
				std::fs::write(
					std::path::PathBuf::from(path).join(format!("{name}.txt")),
					listing,
				)
				.unwrap();
			}
			if !matches!(
				name,
				"dead" | "old" | "third" | "shift" | "foreign" | "twice" | "branch" | "call"
			) {
				let region = regions.iter().find_map(|(_, x)| {
					x.as_ref()
						.ok()
						.filter(|r| r.writes_pair() || r.writes_three())
				});
				sweep(name, f, region);
			}
			execution();
			let tuple = result_tuple(&p.code, main, false);
			assert_eq!(tuple, result_tuple(&p.code, main, true));
			println!("ORACLE tuple {name} {tuple}");
			let args = [Arg::I(4)];
			let full = plain(&p.code, main, &args, BIG_FUEL);
			assert!(matches!(full.outcome, Outcome::Value(_)), "{name} {full:?}");
			let cost = BIG_FUEL - full.fuel_left.unwrap();
			for fuel in 0..=cost + 1 {
				let expected = plain(&p.code, main, &args, fuel);
				assert_eq!(
					native(&p.code, main, &args, fuel),
					expected,
					"{name} {fuel}"
				);
				println!(
					"ORACLE shape {name} {fuel} {:?} {:?}",
					expected.fuel_left, expected.outcome
				);
			}
			println!("ROUTE {name} entries={}", totals(&p.code).entries);
		}
	});
}

const HEADER: usize = 44;

// Retain the original pc and location of every charge in the loop. The
// parameter setup costs a single extra charge at pc 0. No array handle is
// moved before the header, so the caller retains every partial destination.
fn checked_loop(f: &Function) -> (Code, usize, usize) {
	assert!(matches!(
		f.operation(HEADER).unwrap(),
		Op::Binary {
			out: 6,
			lhs: 5,
			rhs: 0,
			..
		}
	));
	let Op::Branch { no, .. } = f.operation(HEADER + 1).unwrap() else {
		std::panic!()
	};
	let end = no as usize;
	let mut g = Function::new(f.slots, 4).unwrap();
	g.arguments(&f.args).unwrap();
	let mut set = None;
	for pc in 0..end {
		let op = if pc < HEADER - 2 {
			Op::Literal {
				out: 4,
				value: Value::Unit,
			}
		} else {
			f.operation(pc).unwrap()
		};
		g.push(op, f.locations[pc]).unwrap();
		if pc > HEADER && f.instructions()[pc].is_charged() {
			assert!(set.replace(pc).is_none());
			g.charge_for_axpy_test(pc as u32).unwrap();
		}
	}
	g.push(Op::Return { value: 5 }, f.locations[end]).unwrap();
	let mut b = Builder::default();
	b.push(g).unwrap();
	(b.finish_packed_control().unwrap(), set.unwrap(), end)
}

fn inputs(n: usize) -> [Vec<f64>; 3] {
	let x = [
		0.,
		-0.,
		f64::INFINITY,
		f64::NEG_INFINITY,
		f64::from_bits(1),
		-f64::from_bits(1),
		f64::from_bits(0x7ff8_1234_4321_0000),
		f64::from_bits(0xfff8_0000_0000_0007),
		1.25,
		-2.5,
		f64::MAX,
		f64::MIN_POSITIVE,
		3.,
		-7.,
		1.,
		0.5,
		-0.75,
	];
	let len = n + 3;
	[
		(0..len)
			.map(|i| if i % 2 == 0 { -0. } else { 41. })
			.collect(),
		(0..len).map(|i| x[i % x.len()]).collect(),
		(0..len).map(|i| x[(i + 4) % x.len()]).collect(),
	]
}
fn test_store() -> Store {
	Store::new(crate::execution::heap::Limits {
		entries: 1024,
		bytes: 256 << 20,
	})
	.unwrap()
}

fn tags(values: &[Value]) -> String {
	values
		.iter()
		.map(|v| match v {
			Value::F64(x) if x.is_nan() => "nan".to_owned(),
			Value::F64(x) => format!("{:016x}", x.to_bits()),
			_ => format!("{v:?}"),
		})
		.collect::<Vec<_>>()
		.join(",")
}
fn digest(values: &[f64]) -> u64 {
	values.iter().fold(0xcbf29ce484222325, |h, x| {
		let bits = if x.is_nan() {
			f64::NAN.to_bits()
		} else {
			x.to_bits()
		};
		(h ^ bits).wrapping_mul(0x100000001b3)
	})
}

// This fixture has one straight-line row. Any completed row has written
// every body output. With no such row only the current prefix contributes.
// Number bits by VM slot, independently of the native exit descriptors.
fn masks(f: &Function, end: usize, pc: usize, rows: usize, window: &[Value]) -> [u64; 4] {
	let mut bits = [0u64; 4];
	let stop = if rows > 0 {
		end
	} else if pc == end {
		HEADER + 1
	} else {
		pc
	};
	for i in HEADER..stop {
		let out = match f.operation(i).unwrap() {
			Op::Release { value } => value,
			Op::Binary { out, .. }
			| Op::AssignBinary { out, .. }
			| Op::Unary { out, .. }
			| Op::Call { out, .. }
			| Op::Literal { out, .. }
			| Op::Copy { out, .. } => out,
			Op::Jump { .. } | Op::Branch { .. } => continue,
			op => std::panic!("{op:?}"),
		};
		bits[0] |= 1 << out;
		match window[out as usize] {
			Value::Bool(_) => bits[1] |= 1 << out,
			Value::Unit => bits[2] |= 1 << out,
			Value::F64(_) => bits[3] |= 1 << out,
			Value::I64(_) => {}
			_ => std::panic!(),
		}
	}
	bits
}

fn sweep(name: &str, f: &Function, r: Option<&Region>) {
	use crate::execution::region::recursion;
	let (code, set, end) = checked_loop(f);
	if matches!(name, "one" | "two") {
		cancellations(name, &code);
	}
	let compiled = r.map(|r| lower::compile(r, 0).unwrap());
	let native = compiled.as_ref().map(|c| NativeRegion::load(c).unwrap());
	if let (Some(r), Some(native)) = (r, &native) {
		if matches!(name, "one" | "two" | "sum" | "fused") {
			check_writer_guards(name, f, r, native);
			if matches!(name, "one" | "two") {
				guards(f, r, native);
				let mut t = Fixture::new(f, r);
				let before = t.window.clone();
				assert_eq!(
					t.run(r, native, 100, false, |_, rec, _| rec.reserved = 1),
					Err(Refused::InvalidExit)
				);
				assert_eq!(t.window, before);
				assert_raw_bits(scalars(&t.store, t.destination), &DESTINATION);
			}
		}
	}
	let mut cases: Vec<_> = (0..=36).map(|b| (17, b, false)).collect();
	if name == "two" {
		cases.extend((0..=36).map(|b| (17, b, true)));
	}
	if std::env::var_os("WRITER_0450_OUT").is_some() {
		if matches!(name, "one" | "two") {
			let mut sizes: Vec<usize> = (0..=9)
				.chain([65535, 65536, 65537, 999999, 1000000, 1000001])
				.collect();
			for w in [1024, 16384] {
				for k in 1..=9 {
					sizes.extend(k * w - 1..=k * w + 1);
				}
			}
			sizes.sort_unstable();
			sizes.dedup();
			for n in sizes {
				for b in (2 * n).saturating_sub(1)..=2 * n + 2 {
					cases.push((n, b, false));
				}
			}
			for b in [0, 1, 2047, 2048, 2049, 32767, 32768, 32769] {
				cases.push((65537, b, false));
			}
			if name == "two" {
				cases.push((1000001, 2000004, true));
			}
		}
		if matches!(name, "in_place" | "fused" | "sum") {
			cases.extend((131073..=131076).map(|b| (65537, b, false)));
		}
	}
	execution();
	cache::enable_for_test(false);
	for (n, b, alias) in cases {
		let arrays = inputs(n);
		let a = arrays.each_ref().map(Vec::as_slice);
		let mut s = test_store();
		let [z, x, y] = super::super::write_three::arrays(&mut s, a).map(|v| s.export(v));
		let limit = s.root_i64(n as i64);
		let mut executor = Executor::new().unwrap();
		executor.set_native_enabled(false);
		recursion::capture_return(0, 1);
		hook::EXHAUSTED_WINDOW.with(|v| *v.borrow_mut() = Some((usize::MAX, Vec::new())));
		let result = executor.invoke_code(
			&code,
			&mut s,
			0,
			&[&limit, &z, &x, if alias { &x } else { &y }],
			b + 1,
		);
		let left = hook::take_final_fuel().unwrap();
		let exhausted = hook::EXHAUSTED_WINDOW.with(|v| v.borrow_mut().take().unwrap());
		let returned = recursion::take_return();
		let rows = n.min(b / 2);
		let success = b > 2 * n;
		assert_eq!(
			result.is_ok(),
			success,
			"{name} {b} {:?}",
			result.as_ref().err()
		);
		assert!(executor.is_idle());
		let (pc, window) = if success {
			let (pc, remaining, window) = returned.unwrap();
			assert_eq!(remaining, left);
			s.root_release(result.unwrap()).unwrap();
			(pc, window)
		} else {
			assert!(returned.is_none());
			let fail = result.err().unwrap();
			assert_eq!(fail.error.kind, ErrorKind::FuelExhausted);
			assert!(fail.cleanup_error.is_none());
			exhausted
		};
		assert_eq!(
			pc,
			if success {
				end
			} else if b % 2 == 0 {
				HEADER
			} else {
				set
			}
		);
		assert_eq!(left, b.saturating_sub(2 * n + 1));
		assert_eq!(window[5], Value::I64(rows as i64));
		assert_eq!(
			window[6],
			if b == 0 {
				Value::Unit
			} else {
				Value::Bool(!success)
			}
		);
		for (v, orig) in [(&x, a[1]), (&y, a[2])] {
			assert_raw_bits(scalars(&s, s.import(v).unwrap()), orig);
		}
		let output = scalars(&s, s.import(&z).unwrap());
		assert_bits(&output[rows..], &a[0][rows..]);
		let mask = masks(f, end, pc, rows, &window);
		println!(
			"ORACLE state {name} n={n} B={b} alias={alias} pc={pc} left={left} rows={rows} \
			 dst={:016x} WBUF={mask:x?} slots4+={}",
			digest(output),
			tags(&window[4..])
		);
		if let (Some(r), Some(native)) = (r, &native) {
			if n > 0 {
				for &width in if n >= 65536 && native.live_destination() {
					&[1024, 16384][..]
				} else {
					&[1024][..]
				} {
					let mut t = Fixture::with_arrays(test_store(), f, r, n, a);
					t.window[2] = t.sources[0];
					t.window[3] = if alias { t.sources[0] } else { t.sources[1] };
					t.window[4] = Value::F64(1.);
					if n >= 65536 {
						t.store.limit_native_room_for_test(width * 8);
					}
					let mut last = None;
					let exit = t
						.run(r, native, b, false, |frame, record, _| {
							last = Some((frame[r.cells()], *record))
						})
						.unwrap();
					assert_eq!((exit.pc, exit.fuel), (pc, left));
					assert_eq!(
						exit.status,
						if success {
							Status::Continue
						} else {
							Status::Fuel
						}
					);
					assert_bits(scalars(&t.store, t.destination), output);
					for (&v, src) in t.sources.iter().zip(&a[1..]) {
						assert_raw_bits(scalars(&t.store, v), src);
					}
					assert_eq!(t.window[0], Value::I64(n as i64));
					assert_eq!(t.window[1], t.destination);
					assert_eq!(t.window[2], t.sources[0]);
					assert_eq!(t.window[3], t.sources[usize::from(!alias)]);
					assert_eq!(tags(&t.window[4..]), tags(&window[4..]), "{name} {b}");
					let (progress, rec) = last.unwrap();
					let desc = &r.exits[rec.exit as usize];
					let used_width = if n < 65536 { n } else { width };
					let local = if rows > 0 && (success || b % 2 == 0) {
						(rows - 1) % used_width + 1
					} else {
						rows % used_width
					};
					assert_eq!(progress as usize, local);
					assert_eq!(rec.pc as usize, pc);
					assert_eq!(rec.reserved, 0);
					assert_eq!(rec.bools | rec.units, 0);
					assert_eq!(rec.status, exit.status as u32);
					assert_eq!(rec.fuel as usize, left);
					assert_eq!(
						rec.written,
						desc.definite | if progress > 0 { desc.maybe } else { 0 }
					);
					let expected = masks(f, end, pc, progress as usize, &window).map(|mask| {
						r.slots
							.iter()
							.enumerate()
							.fold(0u64, |m, (i, &slot)| m | (((mask >> slot) & 1) << i))
					});
					assert_eq!(
						[
							rec.written,
							rec.written & (desc.bools | rec.bools),
							rec.written & (desc.units | rec.units),
							rec.written & desc.floats
						],
						expected
					);
					println!("DIRECT {name} n={n} B={b} alias={alias} width={width} progress={progress} {rec:?}");
				}
			}
		}
		for root in [limit, z, x, y] {
			s.root_release(root).unwrap();
		}
	}
}

fn assert_raw_bits(actual: &[f64], expected: &[f64]) {
	assert_eq!(actual.len(), expected.len());
	assert!(actual
		.iter()
		.zip(expected)
		.all(|(a, b)| a.to_bits() == b.to_bits()));
}

fn result_tuple(code: &Code, main: u32, on: bool) -> String {
	cache::enable_for_test(on);
	let mut s = test_store();
	let n = s.root_i64(4);
	let mut executor = Executor::new().unwrap();
	executor.set_native_enabled(on);
	let out = executor
		.invoke_code(code, &mut s, main, &[&n], BIG_FUEL)
		.unwrap();
	assert_eq!(s.root_len(&out).unwrap(), 4);
	let mut vals = Vec::new();
	for i in 0..4 {
		let item = s.root_get(&out, i).unwrap();
		vals.push(s.import(&item).unwrap());
		s.root_release(item).unwrap();
	}
	s.root_release(out).unwrap();
	s.root_release(n).unwrap();
	assert!(executor.is_idle());
	tags(&vals)
}

fn cancellations(name: &str, code: &Code) {
	let n = 65537;
	let data = inputs(n);
	let a = data.each_ref().map(Vec::as_slice);
	for rows in [
		None,
		Some(0),
		Some(1024),
		Some(16384),
		Some(32768),
		Some(65536),
	] {
		let mut reference: Option<(_, Vec<f64>)> = None;
		for on in [false, true] {
			execution();
			cache::enable_for_test(on);
			let mut s = test_store();
			let [z, x, y] = super::super::write_three::arrays(&mut s, a).map(|v| s.export(v));
			let limit = s.root_i64(n as i64);
			let mut e = Executor::new().unwrap();
			e.set_native_enabled(on);
			if let Some(k) = rows {
				cancel_at_charge_for_test(Some(1 + 2 * k));
			} else {
				e.request_cancel();
			}
			let stop = e
				.invoke_code(code, &mut s, 0, &[&limit, &z, &x, &y], 2 * n + 3)
				.err()
				.unwrap();
			cancel_at_charge_for_test(None);
			assert_eq!(stop.error.kind, ErrorKind::Cancelled);
			assert!(e.is_idle() && stop.cleanup_error.is_none());
			let out = scalars(&s, s.import(&z).unwrap());
			let k = rows.unwrap_or(0);
			assert_raw_bits(&out[k..], &a[0][k..]);
			let seen = (stop.error, stop.remaining_work, hook::take_final_fuel());
			if let Some((ref expected, ref values)) = reference {
				assert_eq!(&seen, expected);
				assert_bits(out, values);
			} else {
				println!(
					"ORACLE cancel {name} after={rows:?} {seen:?} dst={:016x}",
					digest(out)
				);
				reference = Some((seen, out.to_vec()));
			}
			for v in [z, x, y, limit] {
				s.root_release(v).unwrap();
			}
		}
	}
}

fn check_writer_guards(name: &str, f: &Function, r: &Region, native: &NativeRegion) {
	for idx in 1..=if r.writes_three() { 3 } else { 2 } {
		let t = Fixture::new(f, r);
		let owner = t.store.export(t.window[idx]);
		assert!(test_store().import(&owner).is_err());
		assert_eq!(t.store.import(&owner).unwrap(), t.window[idx]);
		for plant in ["short", "stale", "type", "alias", "reader", "swapped"] {
			if (plant == "alias" && idx == 1) || (plant == "reader" && idx != 1) {
				continue;
			}
			let mut t = Fixture::new(f, r);
			match plant {
				"short" | "swapped" => {
					t.window[idx] = t
						.store
						.packed_array_for_test(Kind::F64, &[Value::F64(1.); ROWS - 1]);
					if plant == "swapped" {
						t.window.swap(idx, if idx == 1 { 2 } else { 1 });
					}
				}
				"stale" => {
					t.store.release(t.window[idx]).unwrap();
				}
				"type" => {
					t.window[idx] = t
						.store
						.packed_array_for_test(Kind::I64, &[Value::I64(1); ROWS])
				}
				"alias" => t.window[idx] = t.destination,
				"reader" => t.store.set_readers_for_test(t.destination, 1),
				_ => unreachable!(),
			}
			let before = t.window.clone();
			let result = t.run(r, native, 100, false, |_, _, _| unreachable!());
			assert_eq!(result, Err(Refused::Store));
			assert_eq!(before, t.window);
			if plant != "stale" || idx != 1 {
				assert_raw_bits(scalars(&t.store, t.destination), &DESTINATION);
			}
			println!("DIRECT guard {name} slot={idx} {plant} {result:?}");
		}
	}
}
