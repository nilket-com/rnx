use super::*;
use crate::execution::{error::Location, execute, value::Root};
use crate::packed_array::reduction_reference::reference;
use crate::runtime::{Inline, Value as Stock, Vm};
use std::{collections::BTreeSet, format, string::String, vec, vec::Vec};

fn stock(text: &str) -> Vm {
	let context = Context::with_default_modules().unwrap();
	let mut src = Sources::new();
	src.insert(Source::memory(text).unwrap()).unwrap();
	crate::prepare(&mut src)
		.with_context(&context)
		.build_vm()
		.unwrap()
}

fn reduction_builder(id: u32) -> Builder {
	let args: &[u32] = if id == ARRAY_SUM { &[0] } else { &[0, 1] };
	let mut f = Function::new(3, args.len() as u32).unwrap();
	let (args_start, args_len) = f.arguments(args).unwrap();
	let at = Location {
		source: 0,
		revision: 0,
		start: 1,
		end: 2,
	};
	f.push(
		Op::Call {
			out: 2,
			function: id,
			args_start,
			args_len,
		},
		at,
	)
	.unwrap();
	f.push(Op::Return { value: 2 }, at).unwrap();
	let mut b = Builder::default();
	b.push(f).unwrap();
	b
}

fn fixture(id: u32) -> Code {
	reduction_builder(id).finish_packed_control().unwrap()
}

#[test]
fn ordinary_builder_cannot_seal_a_packed_call() {
	for id in [ARRAY_SUM, ARRAY_DOT, PACK_CHUNK, UNPACK_CHUNK] {
		assert!(
			matches!(reduction_builder(id).finish(), Err(e) if e.kind == ErrorKind::InvalidCode)
		);
	}
}

fn owner(store: &mut Store, n: usize, value: Element) -> Root {
	let v = store
		.reserve_array(value.kind(), n, value.kind().bytes(n).unwrap())
		.unwrap();
	let Payload::Host { value: host, .. } = store.mutable(handle(v).unwrap()).unwrap() else {
		unreachable!()
	};
	host.array_mut().unwrap().fill_to(n, value).unwrap();
	store.export(v)
}

fn floats(store: &mut Store, data: &[f64]) -> Root {
	let r = owner(store, data.len(), Element::F64(0.0));
	let v = store.import(&r).unwrap();
	let Payload::Host { value: host, .. } = store.mutable(handle(v).unwrap()).unwrap() else {
		unreachable!()
	};
	host.array_mut()
		.unwrap()
		.f64_slice_mut()
		.unwrap()
		.copy_from_slice(data);
	r
}

fn stock_array(data: &[f64]) -> Stock {
	let mut a = Array::reserve(Kind::F64, data.len()).unwrap();
	a.fill_to(data.len(), Element::F64(0.0)).unwrap();
	a.f64_slice_mut().unwrap().copy_from_slice(data);
	Stock::new(a).unwrap()
}

fn bits(x: f64) -> String {
	if x.is_nan() {
		String::from("NaN")
	} else {
		format!("{:016x}", x.to_bits())
	}
}

#[test]
#[ignore = "full sum and dot reference matrix"]
fn sum_and_dot_match_the_full_reference_matrix() {
	matrix(true)
}

#[test]
fn reduction_boundary_samples() {
	matrix(false)
}

fn matrix(full: bool) {
	let mut vm =
		stock("pub fn sum(x){x.sum()} pub fn dot(x,y){x.dot(y)} pub fn square(x){x.dot(x)}");
	let sum = fixture(ARRAY_SUM);
	let dot = fixture(ARRAY_DOT);
	let mut store = Store::new(Limits {
		bytes: 1 << 30,
		..Limits::default()
	})
	.unwrap();
	let mut exec = Executor::new().unwrap();
	let mut emit = |label: &str, x: &[f64], y: &[f64]| {
		let row = (label, x.len());
		let a = stock_array(x);
		let b = stock_array(y);
		let left = floats(&mut store, x);
		let right = floats(&mut store, y);
		for (k, rhs) in [None, Some(y), Some(x)].into_iter().enumerate() {
			if k != 1 && label.starts_with("y-") {
				continue;
			}
			let expected = bits(reference(x, rhs));
			let result = match k {
				0 => vm.call(["sum"], (a.clone(),)),
				1 => vm.call(["dot"], (a.clone(), b.clone())),
				_ => vm.call(["square"], (a.clone(),)),
			}
			.unwrap();
			let Some(Inline::Float(v)) = result.as_inline() else {
				unreachable!()
			};
			assert_eq!(bits(*v), expected, "stock {row:?}");
			let args: &[&Root] = match k {
				0 => &[&left],
				1 => &[&left, &right],
				_ => &[&left, &left],
			};
			for native in [false, true] {
				exec.set_native_enabled(native);
				assert_eq!(exec.native_enabled(), native);
				let r = exec
					.invoke_code(
						if k == 0 { &sum } else { &dot },
						&mut store,
						0,
						args,
						x.len() + 1,
					)
					.unwrap();
				let Value::F64(z) = store.import(&r).unwrap() else {
					unreachable!()
				};
				assert_eq!(bits(z), expected, "checked native={native} {row:?}");
				assert_eq!(execute::take_remaining_work_for_test(), Some(0));
				store.root_release(r).unwrap();
			}
		}
		store.root_release(left).unwrap();
		store.root_release(right).unwrap();
		assert_eq!(store.live_entries(), 0);
	};
	let mut lengths = BTreeSet::from_iter(0..=64);
	for m in 1..=7 {
		lengths.extend(m * C - W - 1..=m * C + W + 1);
	}
	lengths.extend([65539, 10_000_000]);
	if !full {
		lengths.retain(|&n| n <= 17 || n == C + 1);
	}
	for n in lengths {
		let mut seed = 0x4391_2345_6789_abcd ^ n as u64;
		let mut x: Vec<_> = (0..n).map(|_| sample(&mut seed)).collect();
		let mut y: Vec<_> = (0..n).map(|_| sample(&mut seed)).collect();
		emit("random", &x, &y);
		for (i, v) in x.iter_mut().enumerate() {
			*v = [1e16, 1.0, -1e16, 1.0][i % 4];
		}
		y.fill(1.0);
		emit("cancel", &x, &y);
		x.fill(-0.0);
		emit("negative-zero", &x, &y);
		x.fill(0.0);
		// Place values separately so NaN and infinity cannot mask finite checks.
		let mut positions = BTreeSet::from([0, n.saturating_sub(1), 7, 8, 9, C - 1, C, C + 1]);
		for edge in [n / W * W, n / C * C] {
			positions.extend([edge.saturating_sub(1), edge, edge + 1]);
		}
		for i in positions.into_iter().filter(|&i| i < n) {
			for (kind, v) in [
				("minus-zero", -0.0),
				("plus-zero", 0.0),
				("min", f64::from_bits(1)),
				("negative-min", -f64::from_bits(1)),
				("inf", f64::INFINITY),
				("negative-inf", f64::NEG_INFINITY),
				("nan", f64::from_bits(0x7ff8_0000_0000_0043)),
			] {
				x[i] = v;
				emit(&format!("x-{kind}-{i}"), &x, &y);
				x[i] = 1.0;
				y[i] = v;
				emit(&format!("y-{kind}-{i}"), &x, &y);
				x[i] = 0.0;
				y[i] = 1.0;
			}
		}
	}
	for m in [4, 5, 7] {
		let mut x = vec![0.0; C * m];
		for (chunk, v) in x.chunks_mut(C).zip([1e16, 1.0, -1e16, 1.0, 1.0, -1.0, 1.0]) {
			chunk[0] = v;
		}
		emit("chunk-cancel", &x, &vec![1.0; x.len()]);
	}
	let mut x = [0.0; 9];
	let mut y = [1.0; 9];
	x[0] = 1e16;
	x[7] = 1.0;
	x[8] = -1e16;
	assert_eq!(reference(&x, None), 1.0);
	emit("lane-wrap", &x, &y);
	x[0] = -1.0;
	x[7] = 0.0;
	let d = 1.0_f64 / 134217728.0;
	x[8] = 1.0 + d;
	y[8] = 1.0 - d;
	emit("separate-product", &x, &y);
}
const C: usize = 4096;
const W: usize = 8;
fn sample(seed: &mut u64) -> f64 {
	*seed ^= *seed << 13;
	*seed ^= *seed >> 7;
	*seed ^= *seed << 17;
	// Random signed significands and a range of exponents. Keep all products finite.
	let exponent = 900 + (*seed >> 52) % 247;
	f64::from_bits((*seed & 0x800f_ffff_ffff_ffff) | (exponent << 52))
}

fn reason(method: &str, kind: &str) -> &'static str {
	match (method, kind) {
		("sum", "receiver-kind") => "Array.sum requires an f64 receiver",
		("dot", "receiver-kind") => "Array.dot requires an f64 receiver",
		("dot", "argument-type") => "Array.dot requires an Array argument",
		("dot", "argument-kind") => "Array.dot requires an f64 argument",
		("dot", "length") => "Array.dot requires equal lengths",
		_ => unreachable!(),
	}
}

#[test]
fn reductions_charge_fuel_and_observe_cancellation() {
	let sum = fixture(ARRAY_SUM);
	let dot = fixture(ARRAY_DOT);
	let check = |method: &str,
	             n: usize,
	             case: &str,
	             fuel: usize,
	             outcome: &str,
	             left: usize,
	             rows: usize| {
		let row = format!("{method} {n} {case} {fuel}");
		for native in [false, true] {
			let mut s = Store::new(Limits::default()).unwrap();
			let mut e = Executor::new().unwrap();
			e.set_native_enabled(native);
			assert_eq!(e.native_enabled(), native);
			let a = match case {
				"i64" | "i64-scalar" => Element::I64(1),
				"bool" | "bool-short-i64" => Element::Bool(true),
				_ => Element::F64(1.0),
			};
			let b = match case {
				"short-bool" | "bool-argument" => Element::Bool(true),
				"i64-argument" | "bool-short-i64" => Element::I64(1),
				_ => Element::F64(1.0),
			};
			let m = match case {
				"short-bool" | "bool-short-i64" | "short-f64" => 3,
				"long-f64" => 5,
				_ => n,
			};
			let x = owner(&mut s, n, a);
			let y = if case.ends_with("scalar") {
				s.export(Value::I64(1))
			} else {
				owner(&mut s, m, b)
			};
			let args: &[&Root] = if method == "sum" { &[&x] } else { &[&x, &y] };
			if case == "cancelled" {
				execute::cancel_at_charge_for_test(Some(0));
			}
			let result = e.invoke_code(
				if method == "sum" { &sum } else { &dot },
				&mut s,
				0,
				args,
				fuel,
			);
			assert_eq!(execute::take_remaining_work_for_test(), Some(left), "{row}");
			assert_eq!(
				fuel - left,
				rows + usize::from(fuel > 0 && case != "cancelled")
			);
			match result {
				Ok(r) => {
					assert_eq!(outcome, "return", "{row}");
					same(s.import(&r).unwrap(), Value::F64(n as f64));
					s.root_release(r).unwrap();
				}
				Err(f) => {
					assert_eq!(f.remaining_work, Some(left));
					assert!(f.cleanup_error.is_none());
					match outcome {
						"FuelExhausted" => assert_eq!(f.error.kind, ErrorKind::FuelExhausted),
						"Cancelled" => assert_eq!(f.error.kind, ErrorKind::Cancelled),
						_ => {
							assert_eq!(f.error.kind, ErrorKind::Panic);
							assert_eq!(f.error.detail, Detail::Reduction(reason(method, outcome)));
						}
					}
				}
			}
			assert!(e.is_idle());
			for (r, count, expected) in [(x, n, a), (y, m, b)] {
				let v = s.import(&r).unwrap();
				if matches!(v, Value::Heap(_)) {
					let array = s.array_owner(v).unwrap();
					assert_eq!(array.len(), count);
					for i in 0..count {
						same(scalar(array.element(i).unwrap()), scalar(expected));
					}
				}
				s.root_release(r).unwrap();
			}
			assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
		}
	};
	for method in ["sum", "dot"] {
		for n in (0_usize..=9).chain([C - 1, C, C + 1]) {
			if cfg!(miri) && !matches!(n, 0 | 9) {
				continue;
			}
			let mut fuels = BTreeSet::from([0, 1, n, n + 1, n + 2]);
			if n <= 9 {
				fuels.extend(0..=n + 1);
			} else {
				fuels.extend(C - 1..=C + 2);
			}
			for fuel in fuels {
				let rows = if fuel > n {
					n
				} else {
					fuel.saturating_sub(1) / C * C
				};
				let outcome = if fuel > n { "return" } else { "FuelExhausted" };
				check(
					method,
					n,
					"valid",
					fuel,
					outcome,
					fuel.saturating_sub(1) - rows,
					rows,
				);
			}
		}
		for (case, reason) in [
			("i64", "receiver-kind"),
			("bool", "receiver-kind"),
			("cancelled", "Cancelled"),
			("i64-scalar", "receiver-kind"),
			("bool-short-i64", "receiver-kind"),
			("scalar", "argument-type"),
			("short-bool", "argument-kind"),
			("i64-argument", "argument-kind"),
			("bool-argument", "argument-kind"),
			("short-f64", "length"),
			("long-f64", "length"),
		] {
			if method == "sum" && !matches!(case, "i64" | "bool" | "cancelled") {
				continue;
			}
			for fuel in [0_usize, 1, 2, 5] {
				let (outcome, remaining) = if case == "cancelled" {
					(reason, fuel)
				} else if fuel == 0 {
					("FuelExhausted", 0)
				} else {
					(reason, fuel - 1)
				};
				check(method, 4, case, fuel, outcome, remaining, 0);
			}
		}
	}
}

#[test]
fn invalid_reductions_release_storage() {
	for (receiver, other, failure) in [
		("1", "", "receiver-kind"),
		("true", "", "receiver-kind"),
		("1", "4,1.0", "receiver-kind"),
		("true", "4,1.0", "receiver-kind"),
		("1", "scalar", "receiver-kind"),
		("true", "3,1", "receiver-kind"),
		("1.0", "scalar", "argument-type"),
		("1.0", "3,true", "argument-kind"),
		("1.0", "4,1", "argument-kind"),
		("1.0", "4,true", "argument-kind"),
		("1.0", "3,1.0", "length"),
		("1.0", "5,1.0", "length"),
	] {
		let method = if other.is_empty() { "sum" } else { "dot" };
		let why = reason(method, failure);
		let argument = match other {
			"" => String::new(),
			"scalar" => String::from("1"),
			_ => format!("std::num::Array::filled({other})"),
		};
		let text=format!("pub fn main(mark){{let x=std::num::Array::filled(4,{receiver});mark.push(1);let v=x.{method}({argument});mark.push(2);v}}");
		let mut vm = stock(&text);
		let mark = Stock::new(crate::runtime::Vec::new()).unwrap();
		let err = vm.call(["main"], (mark.clone(),)).unwrap_err();
		assert!(format!("{}", err.error().kind()).contains(why), "{err:?}");
		let markers = mark.borrow_ref::<crate::runtime::Vec>().unwrap();
		assert_eq!(markers.len(), 1);
		assert!(matches!(markers[0].as_inline(), Some(Inline::Signed(1))));
		// A scalar argument now reaches dot. The receiver kind is checked
		// first, and the preceding push must survive either runtime error.
		let p = program(&text);
		let f = p.function(Hash::type_hash(["main"])).unwrap();
		for native in [false, true] {
			let mut s = Store::new(Limits::default()).unwrap();
			let mut e = Executor::new().unwrap();
			e.set_native_enabled(native);
			let v = s.list(Type::Vec, &[]).unwrap();
			let r = s.export(v);
			let failed = e.invoke(&p, &mut s, f, &[&r], 100).unwrap_err();
			assert_eq!(failed.error.detail, Detail::Reduction(why));
			assert!(failed.cleanup_error.is_none());
			assert_eq!(s.len(v).unwrap(), 1);
			assert_eq!(s.get(v, 0).unwrap(), Value::I64(1));
			s.root_release(r).unwrap();
			assert_eq!(s.live_entries(), 0);
		}
	}
}

#[test]
fn sum_and_dot_from_source() {
	for (body, expected) in [
		("x.sum()", 0.0_f64),
		("x.dot(y)", 0.0),
		("x.dot(x)", 2e32),
		("let i=0;let s=0.0;while i<4{s+=x[i];i+=1;}s", 1.0),
		("let i=0;let s=0.0;while i<4{s+=x[i]*y[i];i+=1;}s", 1.0),
	] {
		let text=format!("pub fn main(){{let x=std::num::Array::from_f64_vec([10000000000000000.0,1.0,-10000000000000000.0,1.0]);let y=std::num::Array::filled(4,1.0);{body}}}");
		let result = stock(&text).call(["main"], ()).unwrap();
		assert!(
			matches!(result.as_inline(),Some(Inline::Float(v)) if v.to_bits()==expected.to_bits())
		);
		let p = program(&text);
		let f = p.function(Hash::type_hash(["main"])).unwrap();
		for native in [false, true] {
			let mut s = Store::new(Limits::default()).unwrap();
			let mut e = Executor::new().unwrap();
			e.set_native_enabled(native);
			let r = e.invoke(&p, &mut s, f, &[], 100).unwrap();
			same(s.import(&r).unwrap(), Value::F64(expected));
			s.root_release(r).unwrap();
			assert_eq!(s.live_entries(), 0);
			if body.starts_with("x.") {
				let mut run = e
					.prepare(&p, &mut s, f, &[])
					.unwrap()
					.start_sliced(100)
					.unwrap();
				let mut seen = false;
				let r = loop {
					match run.resume(NonZeroUsize::MIN) {
						SliceOutcome::Limited => {
							seen |= run.before_call(if body == "x.sum()" {
								ARRAY_SUM
							} else {
								ARRAY_DOT
							})
						}
						SliceOutcome::Complete(r) => break r,
						_ => unreachable!(),
					}
				};
				assert!(seen);
				drop(run);
				same(s.import(&r).unwrap(), Value::F64(expected));
				s.root_release(r).unwrap();
			}
		}
	}
}

#[path = "parallel.rs"]
mod parallel;

#[test]
fn direct_and_checked_reductions_use_the_same_tree() {
	// Construct the owner locally in both programs. Only the second
	// program sends it through an unproven parameter.
	for (direct, checked, square) in [
		("a.sum()", "x.sum()", false),
		("a.dot(a)", "x.dot(x)", true),
	] {
		for (helper, body, calls) in [
			(String::new(), direct, (0, 1)),
			(format!("fn apply(x){{{checked}}}"), "apply(a)", (1, 1)),
		] {
			let p = program(&format!(
				"{helper} pub fn main(v){{let a=std::num::Array::from_f64_vec(v); {body}}}"
			));
			let main = p.function(Hash::type_hash(["main"])).unwrap();
			let mut s = Store::new(Limits::default()).unwrap();
			let mut e = Executor::new().unwrap();
			for n in [
				0,
				1,
				W - 1,
				W,
				W + 1,
				C - 1,
				C,
				C + 1,
				2 * C - 1,
				2 * C,
				2 * C + 1,
			] {
				let mut x: Vec<_> = (0..n).map(|i| [1e16, 1.0, -1e16, 1.0][i % 4]).collect();
				for case in ["cancellation", "negative zero", "nan"] {
					match case {
						"negative zero" => x.fill(-0.0),
						"nan" if n != 0 => x[n - 1] = f64::NAN,
						_ => {}
					}
					let expected = bits(reference(&x, square.then_some(x.as_slice())));
					let values: Vec<_> = x.iter().copied().map(Value::F64).collect();
					let src = s.list(Type::Vec, &values).unwrap();
					let root = s.export(src);
					for native in [false, true] {
						e.set_native_enabled(native);
						probes::take();
						let result = e.invoke(&p, &mut s, main, &[&root], 100_000).unwrap();
						let Value::F64(v) = s.import(&result).unwrap() else {
							panic!()
						};
						assert_eq!(probes::take(), calls, "{direct} {body} n={n}");
						assert_eq!(bits(v), expected, "{body} {case} n={n} native={native}");
						s.root_release(result).unwrap();
					}
					s.root_release(root).unwrap();
					assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
				}
			}
		}
	}
}
