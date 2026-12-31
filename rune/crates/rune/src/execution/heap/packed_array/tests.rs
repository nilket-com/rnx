use super::*;
use crate::execution::{
	execute::{Executor, SliceOutcome},
	frontend,
};
use crate::{Context, Diagnostics, Hash, Source, Sources};
use core::num::NonZeroUsize;

fn convert(store: &mut Store, id: u32, src: Value) -> Result<Value> {
	let dst = store.array_operation(id, &[src])?;
	let step = if id == UNPACK_ARRAY {
		UNPACK_CHUNK
	} else {
		PACK_CHUNK
	};
	loop {
		match store.array_operation(step, &[src, dst]) {
			Ok(Value::Bool(true)) => return Ok(dst),
			Ok(Value::Bool(false)) => {}
			Err(e) => {
				store.release(dst)?;
				return Err(e);
			}
			_ => unreachable!(),
		}
	}
}

fn same(a: Value, b: Value) {
	match (a, b) {
		(Value::F64(x), Value::F64(y)) => assert_eq!(x.to_bits(), y.to_bits()),
		_ => assert_eq!(a, b),
	}
}

#[test]
fn arrays_roundtrip_without_sharing_mutable_inputs_or_outputs() {
	for (id, values) in [
		(
			PACK_I64,
			std::vec![Value::I64(i64::MIN), Value::I64(i64::MAX)],
		),
		(
			PACK_F64,
			[
				0.0,
				-0.0,
				f64::INFINITY,
				f64::NEG_INFINITY,
				f64::from_bits(0x7ff8000000000042),
			]
			.map(Value::F64)
			.to_vec(),
		),
		(PACK_BOOL, (0..9).map(|i| Value::Bool(i % 2 == 0)).collect()),
	] {
		for n in 0..=values.len() {
			for reverse in [false, true] {
				let mut s = Store::new(Limits::default()).unwrap();
				let src = s.list(Type::Vec, &values[..n]).unwrap();
				let a = convert(&mut s, id, src).unwrap();
				let charged = s.payload_bytes();
				let alias = s.root_retain(&s.export(a)).unwrap();
				assert_eq!(charged, s.payload_bytes());
				assert_eq!(
					s.array_operation(ARRAY_LEN, &[a]).unwrap(),
					Value::U64(n as u64)
				);
				let copy = convert(&mut s, UNPACK_ARRAY, a).unwrap();
				for (i, &v) in values[..n].iter().enumerate() {
					same(s.get(copy, i).unwrap(), v);
					s.set(copy, i, Value::Unit).unwrap();
					s.set(src, i, Value::Unit).unwrap();
					same(
						s.array_operation(ARRAY_INDEX, &[a, Value::I64(i as i64)])
							.unwrap(),
						v,
					);
				}
				if reverse {
					s.root_release(alias).unwrap();
					s.release(a).unwrap();
				} else {
					s.release(a).unwrap();
					s.root_release(alias).unwrap();
				}
				s.release(copy).unwrap();
				s.release(src).unwrap();
				assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
			}
		}
	}
}

#[test]
fn filled_floats_keep_bits_and_charge_only_the_packed_owner() {
	let len = FILL_ELEMENTS + 1;
	let charge = len * 8 + host_value::HostValue::array_overhead();
	for bits in [(-0.0f64).to_bits(), 0x7ff8_0000_0000_0042] {
		let len_value = Value::U64(len as u64);
		let scalar = Value::F64(f64::from_bits(bits));
		let mut store = Store::new(Limits {
			entries: 4,
			bytes: charge - 1,
		})
		.unwrap();
		let refused = rune_alloc::limit::with(0, || {
			store
				.array_operation(FILLED_ARRAY, &[len_value, scalar])
				.unwrap_err()
		})
		.call();
		assert_eq!(refused.kind, ErrorKind::StoreCapacity);
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));

		let mut store = Store::new(Limits {
			entries: 4,
			bytes: charge,
		})
		.unwrap();
		let owner = store
			.array_operation(FILLED_ARRAY, &[len_value, scalar])
			.unwrap();
		assert_eq!(store.payload_bytes(), charge);
		assert_eq!(store.array_owner(owner).unwrap().len(), 0);
		let args = [len_value, scalar, owner];
		assert_eq!(
			store.array_operation(FILL_CHUNK, &args).unwrap(),
			Value::Bool(false)
		);
		assert_eq!(store.array_owner(owner).unwrap().len(), FILL_ELEMENTS);
		assert_eq!(
			store.array_operation(FILL_CHUNK, &args).unwrap(),
			Value::Bool(true)
		);
		assert_eq!(store.payload_bytes(), charge);
		store.release(owner).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));

		let mut store = Store::new(Limits::default()).unwrap();
		let owner = store
			.array_operation(FILLED_ARRAY, &[len_value, scalar])
			.unwrap();
		while store
			.array_operation(FILL_CHUNK, &[len_value, scalar, owner])
			.unwrap()
			== Value::Bool(false)
		{}
		let copy = convert(&mut store, UNPACK_ARRAY, owner).unwrap();
		for i in 0..len {
			same(
				store
					.array_operation(ARRAY_INDEX, &[owner, Value::U64(i as u64)])
					.unwrap(),
				scalar,
			);
			same(store.get(copy, i).unwrap(), scalar);
		}
		store.release(copy).unwrap();
		store.release(owner).unwrap();
		assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	}
}

#[test]
fn fuel_and_cancellation_release_an_incomplete_fill() {
	let len = FILL_ELEMENTS * 3 + 1;
	let p = program(&format!(
		"pub fn main() {{ let a = std::num::Array::filled({len}, true); a.len() }}"
	));
	let f = p.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let ambient = store.list(Type::Vec, &[Value::Bool(false)]).unwrap();
	let charge = store.payload_bytes();
	let mut executor = Executor::new().unwrap();
	let mut completed = None;
	for fuel in 0..128 {
		let (outcome, left) = {
			let mut run = executor
				.prepare(&p, &mut store, f, &[])
				.unwrap()
				.start_sliced(fuel)
				.unwrap();
			let outcome = loop {
				match run.resume(NonZeroUsize::MIN) {
					SliceOutcome::Limited => (),
					result => break result,
				}
			};
			(outcome, run.remaining_work())
		};
		assert!(executor.is_idle());
		assert_eq!((store.live_entries(), store.payload_bytes()), (1, charge));
		match outcome {
			SliceOutcome::Complete(root) => {
				assert_eq!(store.import(&root).unwrap(), Value::U64(len as u64));
				store.root_release(root).unwrap();
				completed = Some(fuel);
				break;
			}
			SliceOutcome::Failed(failure) => {
				assert_eq!(failure.error.kind, ErrorKind::FuelExhausted);
				assert_eq!(failure.remaining_work, Some(0));
				assert_eq!(left, 0);
				assert!(failure.cleanup_error.is_none());
			}
			_ => unreachable!(),
		}
	}
	let fuel = completed.expect("fill must finish in the fuel sweep");
	for cut in 1..=len.div_ceil(FILL_ELEMENTS) {
		let mut run = executor
			.prepare(&p, &mut store, f, &[])
			.unwrap()
			.start_sliced(fuel)
			.unwrap();
		let mut chunk_boundaries = 0;
		while chunk_boundaries < cut {
			assert!(matches!(
				run.resume(NonZeroUsize::MIN),
				SliceOutcome::Limited
			));
			chunk_boundaries += usize::from(run.before_call(FILL_CHUNK));
		}
		let left = run.remaining_work();
		let error = run.cancel();
		assert_eq!(error.error.kind, ErrorKind::Cancelled);
		assert_eq!(error.remaining_work, Some(left));
		assert!(error.cleanup_error.is_none());
		drop(run);
		assert_eq!((store.live_entries(), store.payload_bytes()), (1, charge));
		assert_eq!(store.get(ambient, 0).unwrap(), Value::Bool(false));
	}
	store.release(ambient).unwrap();
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
}

#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
#[test]
#[cfg_attr(miri, ignore = "Miri: compiles Rune source and runs Cranelift")]
fn filled_array_loops_preserve_existing_packed_admission() {
	use crate::execution::region::{cache, hook};

	let run = |text: &str, arg: Option<Value>, native: bool| {
		let p = program(text);
		let entry = p.function(Hash::type_hash(["main"])).unwrap();
		if native {
			cache::clear_for_test();
			cache::enable_for_test(true);
		} else {
			cache::enable_for_test(false);
			hook::install(&p.code);
		}
		let mut store = Store::new(Limits::default()).unwrap();
		let args = arg.map(|value| store.export(value));
		let args: std::vec::Vec<_> = args.iter().collect();
		let mut executor = Executor::new().unwrap();
		executor.set_native_enabled(true);
		let result = executor
			.prepare(&p, &mut store, entry, &args)
			.unwrap()
			.invoke(10000)
			.unwrap();
		let value = store.import(&result).unwrap();
		store.root_release(result).unwrap();
		let entries = if native {
			cache::regions_for_test(p.code.id())
				.unwrap_or_default()
				.iter()
				.map(|row| row.entries)
				.sum()
		} else {
			hook::uninstall().unwrap().entries as u64
		};
		(value, entries)
	};

	for (kind, init, work) in [
		("i64", "2", "let s=0; while i<n {s+=x[i]; i+=1;} s"),
		("i64", "2", "let s=0; while i<x.len() {s+=x[i]*y[i]; i+=1;} s"),
		(
			"bool",
			"true",
			"let s=0; while i<n {if x[i] {s+=1;} i+=1;} s",
		),
		("f64", "2.0", "let s=0.0; while i<n {s+=x[i]; i+=1;} s"),
		("f64", "2.0", "let s=0.0; while i<n {s+=x[i]*y[i]; i+=1;} s"),
		(
			"f64",
			"2.0",
			"let s=0.0; while i<n {let v=x[i]; if v>1.0 {s+=v;} i+=1;} s",
		),
		("f64", "2.0", "while i<n {y[i]=y[i]+0.5*x[i]; i+=1;} y[n-1]"),
		(
			"f64",
			"2.0",
			"let acc=0.0; while i<n {acc+=x[i]; y[i]=acc; i+=1;} y[n-1]",
		),
		(
			"f64",
			"2.0",
			"while i<n {z[i]=x[i]*y[i]+x[i]; i+=1;} z[n-1]",
		),
		(
			"f64",
			"2.0",
			"let s=0.0; while i<n {if mask[i]<50 {let a=x[i]; let b=y[i]; s+=a*b+0.5*a-b;} i+=1;} s",
		),
	] {
		let elements = [init; 64].join(",");
		let pack = format!("std::num::Array::from_{kind}_vec([{elements}])");
		let fill = format!("std::num::Array::filled(n, {init})");
		let (setup, body) = work.split_once("while").unwrap();
		let source = |construct: &str, mask: &str| {
			format!("pub fn main() {{let n=64; let x={construct}; let y={construct}; let z={construct}; let mask={mask}; {setup} let i=0; while{body}}}")
		};
		let packed_mask = format!("std::num::Array::from_i64_vec([{}])", ["2"; 64].join(","));
		let filled_mask = "std::num::Array::filled(n, 2)";
		for native in [false, true] {
			let (packed, packed_entries) = run(&source(&pack, &packed_mask), None, native);
			if native {
				assert!(packed_entries > 0, "packed {kind} {work}");
			}
			let (filled, filled_entries) = run(&source(&fill, filled_mask), None, native);
			same(filled, packed);
			assert_eq!(
				filled_entries, packed_entries,
				"filled {kind} {work}, native={native}"
			);
		}
	}

	let unknown = "pub fn main(value) { let n=64; let x=std::num::Array::filled(n,value); let i=0; let s=0.0; while i<n {s+=x[i]; i+=1;} s }";
	let writer = "pub fn main() {let n=64; let x=std::num::Array::filled(n,0.0); let i=0; while i<n {x[i]=((i*37%64) as f64)*0.25-8.0; i+=1;} x[n-1]}";
	for native in [false, true] {
		assert_eq!(
			run(unknown, Some(Value::F64(2.0)), native),
			(Value::F64(128.0), 0)
		);
		assert_eq!(run(writer, None, native), (Value::F64(-1.25), 1));
	}
}

#[test]
fn packed_storage_charges() {
	for (id, kind, elem) in [
		(PACK_I64, "i64", Value::I64(0)),
		(PACK_F64, "f64", Value::F64(1.0)),
		(PACK_BOOL, "bool", Value::Bool(true)),
	] {
		for n in [256, 4096, 65536] {
			let input = std::vec![elem;n];
			let mut s = Store::new(Limits::default()).unwrap();
			let src = s.list(Type::Vec, &input).unwrap();
			let source_bytes = s.payload_bytes();
			let a = convert(&mut s, id, src).unwrap();
			let payload = s.array_owner(a).unwrap().capacity_bytes();
			let owner_bytes = s.payload_bytes() - source_bytes;
			assert_eq!(
				owner_bytes,
				payload + host_value::HostValue::array_overhead()
			);
			println!("array_charge\t{kind}\t{n}\t{source_bytes}\t{payload}\t{owner_bytes}");
			s.release(src).unwrap();
			s.release(a).unwrap();
			assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
		}
	}
}

#[test]
fn conversions_enforce_peak_and_preserve_root_on_failure() {
	let input = std::vec![Value::I64(123);129];
	for unpack in [false, true] {
		for short in [false, true] {
			let mut s = Store::new(Limits::default()).unwrap();
			let src = s.list(Type::Vec, &input).unwrap();
			let vec_bytes = s.payload_bytes();
			let source = if unpack {
				let a = convert(&mut s, PACK_I64, src).unwrap();
				s.release(src).unwrap();
				a
			} else {
				src
			};
			let before = s.payload_bytes();
			let destination = if unpack {
				vec_bytes
			} else {
				host_value::HostValue::array_overhead() + 8 * input.len()
			};
			s.limits.bytes = before + destination - usize::from(short);
			let r = convert(&mut s, if unpack { UNPACK_ARRAY } else { PACK_I64 }, source);
			if short {
				assert_eq!(r.unwrap_err().kind, ErrorKind::StoreCapacity);
			} else {
				let out = r.unwrap();
				assert_eq!(s.payload_bytes(), before + destination);
				s.release(out).unwrap();
			}
			assert_eq!((s.live_entries(), s.payload_bytes()), (1, before));
			for i in 0..input.len() {
				let v = if unpack {
					s.array_operation(ARRAY_INDEX, &[source, Value::U64(i as u64)])
						.unwrap()
				} else {
					s.get(source, i).unwrap()
				};
				assert_eq!(v, Value::I64(123));
			}
			s.release(source).unwrap();
			assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
		}
	}
}

fn program(text: &str) -> frontend::Program {
	let mut sources = Sources::new();
	sources.insert(Source::memory(text).unwrap()).unwrap();
	frontend::compile_file(
		&mut sources,
		&Context::with_default_modules().unwrap(),
		&mut Diagnostics::new(),
		1,
	)
	.unwrap()
	.0
}

#[test]
fn wrong_element_unwinds_partial_destination() {
	let p = program("pub fn main(src){let a=std::num::Array::from_i64_vec(src);a.len()}");
	let f = p.function(Hash::type_hash(["main"])).unwrap();
	for bad in [0, 64, 128] {
		let mut vals = std::vec![Value::I64(7);129];
		vals[bad] = Value::Bool(false);
		let mut s = Store::new(Limits::default()).unwrap();
		let src = s.list(Type::Vec, &vals).unwrap();
		let before = s.payload_bytes();
		let mut executor = Executor::new().unwrap();
		let root = s.export(src);
		let error = executor
			.prepare(&p, &mut s, f, &[&root])
			.unwrap()
			.invoke(10000)
			.unwrap_err();
		assert_eq!(error.error.detail, Detail::ArrayElement { index: bad });
		assert_eq!((s.live_entries(), s.payload_bytes()), (1, before));
		for (i, v) in vals.into_iter().enumerate() {
			assert_eq!(s.get(src, i).unwrap(), v);
		}
		s.root_release(root).unwrap();
		assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
	}
}

#[test]
fn cancel_in_each_conversion_releases_partial_destination() {
	let p = program("pub fn main(src){let a=std::num::Array::from_i64_vec(src);a.to_vec().len()}");
	let f = p.function(Hash::type_hash(["main"])).unwrap();
	// The observer keeps a caller-owned reference to the exact conversion source.
	// There are four partial destinations before the last element.
	for skip in 0..4 {
		for step in [PACK_CHUNK, UNPACK_CHUNK] {
			let mut s = Store::new(Limits::default()).unwrap();
			let src = s.list(Type::Vec, &std::vec![Value::I64(1);257]).unwrap();
			let root = s.export(src);
			let mut executor = Executor::new().unwrap();
			let args = [&root];
			let mut run = executor
				.prepare(&p, &mut s, f, &args)
				.unwrap()
				.start_sliced(10000)
				.unwrap();
			OBSERVE.with_borrow_mut(|v| *v = Some((step, skip, None)));
			loop {
				assert!(matches!(
					run.resume(NonZeroUsize::MIN),
					SliceOutcome::Limited
				));
				if OBSERVE.with_borrow(|v| v.as_ref().unwrap().2.is_some()) {
					break;
				}
			}
			assert_eq!(run.cancel().error.kind, ErrorKind::Cancelled);
			drop(run);
			let (_, _, Some(held)) = OBSERVE.take().unwrap() else {
				unreachable!()
			};
			let value = s.import(&held).unwrap();
			if step == PACK_CHUNK {
				assert_eq!(s.live_entries(), 1);
				assert_eq!(s.payload_bytes(), 257 * size_of::<Value>());
				assert_eq!(s.get(value, 256).unwrap(), Value::I64(1));
			} else {
				assert_eq!(s.live_entries(), 2);
				assert_eq!(
					s.payload_bytes(),
					257 * (size_of::<Value>() + 8) + host_value::HostValue::array_overhead()
				);
				assert_eq!(
					s.array_operation(ARRAY_INDEX, &[value, Value::I64(256)])
						.unwrap(),
					Value::I64(1)
				);
			}
			s.root_release(held).unwrap();
			s.root_release(root).unwrap();
			assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
		}
	}
}

std::thread_local! {
	static OBSERVE: core::cell::RefCell<Option<(u32, usize, Option<crate::execution::value::Root>)>> = const { core::cell::RefCell::new(None) };
}
pub(super) fn observe(s: &mut Store, step: u32, source: Value) {
	OBSERVE.with_borrow_mut(|v| {
		if let Some((expected, skip, held)) = v {
			if *expected != step || held.is_some() {
				return;
			}
			if *skip > 0 {
				*skip -= 1;
				return;
			}
			*held = Some(s.root_retain(&s.export(source)).unwrap());
		}
	});
}

#[test]
fn compound_array_assignments_update_the_visible_owner() {
	let ctx = Context::with_default_modules().unwrap();
	for (operation, expected) in [("+=", 5), ("*=", 4)] {
		let source = format!("pub fn main(_){{let a=std::num::Array::from_i64_vec([1]);let alias=a;a[0]{operation}4;alias[0]}}");
		let mut sources = Sources::new();
		sources.insert(Source::memory(source).unwrap()).unwrap();
		let (p, _) =
			frontend::compile_file(&mut sources, &ctx, &mut Diagnostics::new(), 1).unwrap();
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		for native in [false, true] {
			let mut store = Store::new(Limits::default()).unwrap();
			let mut executor = Executor::new().unwrap();
			executor.set_native_enabled(native);
			let arg = store.root_unit();
			let result = executor
				.invoke(&p, &mut store, main, &[&arg], 10000)
				.unwrap();
			assert_eq!(
				store.root_scalar(&result).unwrap(),
				Some(crate::execution::value::Scalar::I64(expected))
			);
			store.root_release(result).unwrap();
			store.root_release(arg).unwrap();
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}

#[test]
fn checked_store_preserves_owner_shape_and_exact_scalar_values() {
	for (id, before, after) in [
		(PACK_I64, Value::I64(i64::MIN), Value::I64(i64::MAX)),
		(
			PACK_F64,
			Value::F64(-0.0),
			Value::F64(f64::from_bits(0x7ff8_0000_0000_0042)),
		),
		(PACK_BOOL, Value::Bool(true), Value::Bool(false)),
	] {
		for n in [7, 8, 9] {
			let mut store = Store::new(Limits::default()).unwrap();
			let source = store.list(Type::Vec, &std::vec![before; n]).unwrap();
			let owner = convert(&mut store, id, source).unwrap();
			let alias = store.root_retain(&store.export(owner)).unwrap();
			let value = store.import(&alias).unwrap();
			let before_bytes = store.payload_bytes();
			let capacity = store.array_owner(owner).unwrap().capacity_bytes();
			let index = Value::U64(n as u64 - 1);
			store.set_readers_for_test(owner, 1);
			assert_eq!(
				store.array_set(value, index, after).unwrap_err().kind,
				ErrorKind::AccessConflict
			);
			store.zero_readers_for_test(owner);
			same(
				store.array_operation(ARRAY_INDEX, &[owner, index]).unwrap(),
				before,
			);
			assert_eq!(
				store.array_set(value, index, Value::Unit).unwrap_err().kind,
				ErrorKind::Type
			);
			same(
				store.array_operation(ARRAY_INDEX, &[owner, index]).unwrap(),
				before,
			);
			store.array_set(value, index, after).unwrap();
			assert_eq!(store.payload_bytes(), before_bytes);
			assert_eq!(store.array_owner(owner).unwrap().capacity_bytes(), capacity);
			assert_eq!(store.array_owner(owner).unwrap().len(), n);
			for i in 0..n {
				let expected = if i == n - 1 { after } else { before };
				same(
					store
						.array_operation(ARRAY_INDEX, &[owner, Value::U64(i as u64)])
						.unwrap(),
					expected,
				);
				same(store.get(source, i).unwrap(), before);
			}
			store.release(owner).unwrap();
			assert_eq!(store.payload_bytes(), before_bytes);
			store.root_release(alias).unwrap();
			store.release(source).unwrap();
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}

use crate::execution::value::Root;
use core::cell::{Cell, RefCell};

std::thread_local! {
	static RETAIN_DESTINATION: Cell<bool> = const { Cell::new(false) };
	static DESTINATION: RefCell<Option<(Root, Root)>> = const { RefCell::new(None) };
}

pub(super) fn observe_completed_array(store: &mut Store, value: Value) {
	if RETAIN_DESTINATION.replace(false) {
		let destination = store.export(value);
		let owner = store.root_retain(&destination).unwrap();
		let alias = store.root_retain(&destination).unwrap();
		assert!(DESTINATION.replace(Some((owner, alias))).is_none());
	}
}

fn retained_elements(store: &mut Store) -> Option<[Value; 3]> {
	let values = DESTINATION.take().map(|(owner, alias)| {
		let owner_value = store.import(&owner).unwrap();
		let alias_value = store.import(&alias).unwrap();
		assert_eq!(owner_value, alias_value);
		assert_eq!(store.live_entries(), 1);
		let values = [0, 1, 2].map(|i| {
			store
				.array_operation(ARRAY_INDEX, &[alias_value, Value::I64(i)])
				.unwrap()
		});
		store.root_release(owner).unwrap();
		assert_eq!(store.live_entries(), 1);
		store.root_release(alias).unwrap();
		values
	});
	assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
	RETAIN_DESTINATION.set(false);
	values
}

#[derive(Debug, PartialEq, Eq)]
enum PackedRun {
	Checked(bool),
	Sliced,
	Cancel { after_store: bool },
}

#[derive(Debug, PartialEq)]
struct StoreOutcome {
	result: Result<()>,
	fuel: usize,
	elements: Option<[Value; 3]>,
}

fn store_run(p: &frontend::Program, mode: PackedRun, fuel: usize) -> StoreOutcome {
	let entry = p.function(Hash::type_hash(["main"])).unwrap();
	let mut store = Store::new(Limits::default()).unwrap();
	let mut executor = Executor::new().unwrap();
	let native = mode == PackedRun::Checked(true);
	executor.set_native_enabled(native);
	RETAIN_DESTINATION.set(true);
	let (result, left) = if matches!(mode, PackedRun::Checked(_)) {
		let result = executor.invoke(p, &mut store, entry, &[], fuel);
		let left = crate::execution::execute::take_remaining_work_for_test().unwrap();
		(result, left)
	} else {
		let mut run = executor
			.prepare(p, &mut store, entry, &[])
			.unwrap()
			.start_sliced(fuel)
			.unwrap();
		let result = loop {
			if let PackedRun::Cancel { after_store } = mode {
				if run.before_call(ARRAY_SET) {
					if after_store {
						assert!(matches!(
							run.resume(NonZeroUsize::MIN),
							SliceOutcome::Limited
						));
					}
					break Err(run.cancel());
				}
			}
			match run.resume(NonZeroUsize::MIN) {
				SliceOutcome::Limited => (),
				SliceOutcome::Complete(root) => break Ok(root),
				SliceOutcome::Failed(failure) => break Err(failure),
			}
		};
		(result, run.remaining_work())
	};
	assert!(executor.is_idle());
	let result = match result {
		Ok(root) => {
			assert_eq!(store.import(&root).unwrap(), Value::Unit);
			store.root_release(root).unwrap();
			Ok(())
		}
		Err(failure) => {
			assert_eq!(failure.remaining_work, Some(left));
			assert!(failure.cleanup_error.is_none());
			Err(failure.error)
		}
	};
	StoreOutcome {
		result,
		fuel: left,
		elements: retained_elements(&mut store),
	}
}

#[test]
fn store_commits_one_element_per_charged_instruction_on_every_exit() {
	let initial = [Value::I64(1), Value::I64(2), Value::I64(3)];
	for (index, rhs, limit, fault, changed) in [
		("j", "a[j] + 10", "3", None, 3),
		("j + 3", "10", "3", Some(ErrorKind::IndexOutOfBounds), 0),
		(
			"j + 1",
			"a[j] + 10",
			"3",
			Some(ErrorKind::IndexOutOfBounds),
			2,
		),
		(
			"j",
			"if j >= 0 { true } else { 10 }",
			"3",
			Some(ErrorKind::Type),
			0,
		),
		(
			"j",
			"if j == 2 { true } else { a[j] + 10 }",
			"3",
			Some(ErrorKind::Type),
			2,
		),
		("j", "10 / j", "3", Some(ErrorKind::DivisionByZero), 0),
		("j", "10 / (2 - j)", "3", Some(ErrorKind::DivisionByZero), 2),
		("j", "10 / j", "0", None, 0),
	] {
		let source = format!("pub fn main() {{let a=std::num::Array::from_i64_vec([1,2,3]); let alias=a; let j=0; while j < {limit} {{ alias[{index}] = {rhs}; j+=1; }} }}");
		let p = program(&source);
		let mut previous = initial;
		let mut completed = None;
		for fuel in 0..=256 {
			let reference = store_run(&p, PackedRun::Checked(false), fuel);
			assert_eq!(
				store_run(&p, PackedRun::Checked(true), fuel),
				reference,
				"{source}, fuel {fuel}"
			);
			assert_eq!(
				store_run(&p, PackedRun::Sliced, fuel),
				reference,
				"{source}, fuel {fuel}"
			);
			if let Some(current) = reference.elements {
				let differences = current
					.iter()
					.zip(previous)
					.filter(|(x, y)| **x != *y)
					.count();
				assert!(differences <= 1, "{source}, fuel {fuel}");
				if differences == 1 {
					assert_eq!(
						previous
							.iter()
							.zip(initial)
							.filter(|(x, y)| **x != *y)
							.count()
							+ 1,
						current
							.iter()
							.zip(initial)
							.filter(|(x, y)| **x != *y)
							.count()
					);
				}
				previous = current;
			}
			if !matches!(reference.result, Err(error) if error.kind == ErrorKind::FuelExhausted) {
				completed = Some(reference);
				break;
			}
		}
		let completed = completed.expect("fixture must terminate within the fuel sweep");
		assert_eq!(completed.result.err().map(|e| e.kind), fault, "{source}");
		assert_eq!(
			previous
				.iter()
				.zip(initial)
				.filter(|(x, y)| **x != *y)
				.count(),
			changed,
			"{source}"
		);
	}
}

#[test]
fn sliced_store_can_cancel_on_both_sides_of_commit() {
	let p = program("pub fn main() {let a=std::num::Array::from_i64_vec([1,2,3]); let b=a; let j=0; while j < 3 {b[j] = a[j] + 10; j+=1;} }");
	let before = store_run(&p, PackedRun::Cancel { after_store: false }, 256);
	let after = store_run(&p, PackedRun::Cancel { after_store: true }, 256);
	assert_eq!(before.result.unwrap_err().kind, ErrorKind::Cancelled);
	assert_eq!(after.result.unwrap_err().kind, ErrorKind::Cancelled);
	assert_eq!(before.fuel, after.fuel + 1);
	assert_eq!(
		before.elements,
		Some([Value::I64(1), Value::I64(2), Value::I64(3)])
	);
	assert_eq!(
		after.elements,
		Some([Value::I64(11), Value::I64(2), Value::I64(3)])
	);
}

#[cfg(feature = "native-code")]
#[test]
fn packed_in_place_views_have_disjoint_live_owners() {
	let mut store = Store::new(Limits::default()).unwrap();
	let left = store.packed_array_for_test(Kind::F64, &[Value::F64(-0.0), Value::F64(1.0)]);
	let right = store.packed_array_for_test(Kind::F64, &[Value::F64(2.0), Value::F64(3.0)]);
	let alias = store.root_retain(&store.export(left)).unwrap();

	assert!(store.in_place_packed_f64(left, [left], 1).is_none());
	assert!(store.in_place_packed_f64(left, [right], 3).is_none());
	store.set_readers_for_test(left, 1);
	assert!(store.in_place_packed_f64(left, [right], 1).is_none());
	store.set_readers_for_test(left, 0);

	let (dst, [src]) = store.in_place_packed_f64(left, [right], 1).unwrap();
	dst[0] = src[0];
	let (dst, [src]) = store.in_place_packed_f64(right, [left], 2).unwrap();
	dst[1] = src[1];

	// Borrow sources on opposite sides of the destination, then share one source.
	let third = store.packed_array_for_test(Kind::F64, &[Value::F64(7.0), Value::F64(8.0)]);
	let (dst, [a, b]) = store.in_place_packed_f64(right, [left, third], 2).unwrap();
	dst[0] = a[0] + b[0];
	assert_eq!(dst[0], 9.0);
	let (dst, [a, b]) = store.in_place_packed_f64(right, [left, left], 2).unwrap();
	dst[0] = a[1] + b[1];
	assert!(store
		.in_place_packed_f64(right, [right, third], 1)
		.is_none());
	assert!(store.in_place_packed_f64(right, [left, right], 1).is_none());
	store.release(third).unwrap();

	let left_alias = store.import(&alias).unwrap();
	for (owner, values) in [(left_alias, [2.0, 1.0]), (right, [2.0, 1.0])] {
		for (index, value) in values.into_iter().enumerate() {
			same(
				store
					.array_operation(ARRAY_INDEX, &[owner, Value::I64(index as i64)])
					.unwrap(),
				Value::F64(value),
			);
		}
	}
	store.root_release(alias).unwrap();
	store.release(left).unwrap();
	store.release(right).unwrap();
}

#[cfg(feature = "native-code")]
#[path = "reductions.rs"]
mod reductions;

#[test]
fn iterator_empty_collect_admission() {
	let p =
		program("pub fn main(_){let a=std::num::Array::filled(0,0.0);a.iter().collect().len()}");
	let f = p.function(Hash::type_hash(["main"])).unwrap();
	let bytes = host_value::HostValue::array_overhead();
	for native in [false, true] {
		for limits in [
			Limits {
				entries: 1,
				bytes: 2 * bytes,
			},
			Limits {
				entries: 2,
				bytes: 2 * bytes - 1,
			},
		] {
			let mut store = Store::new(limits).unwrap();
			let mut exec = Executor::new().unwrap();
			exec.set_native_enabled(native);
			let arg = store.root_unit();
			let e = exec.invoke(&p, &mut store, f, &[&arg], 1000).unwrap_err();
			assert_eq!(e.error.kind, ErrorKind::StoreCapacity);
			assert!(e.cleanup_error.is_none());
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
			store.limits = Limits {
				entries: 2,
				bytes: 2 * bytes,
			};
			let out = exec.invoke(&p, &mut store, f, &[&arg], 1000).unwrap();
			assert_eq!(
				store.root_scalar(&out).unwrap(),
				Some(crate::execution::value::Scalar::U64(0))
			);
			store.root_release(out).unwrap();
			assert_eq!((store.live_entries(), store.payload_bytes()), (0, 0));
		}
	}
}

#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
mod matrix;

/// The same routes that confine opaque host values now admit an array.
/// Runtime dispatch still decides which operations the value supports.
#[test]
#[cfg_attr(miri, ignore = "compiles many programs")]
fn packed_arrays_reach_unproven_receivers() {
	use crate::execution::domain::host_session_tests::{waits, WAYS};
	const MADE: &str = "std::num::Array::from_i64_vec([1])";
	let context = Context::with_default_modules().unwrap();
	let compiles = |way: &str, made: &str| {
		let source = std::format!(
			"struct S{{x}} impl S{{fn probe(self,x){{x.len()}}}} fn probe(x){{x.len()}} {}{}pub {}fn main(){{let h={made};let r=0;{}r}}",
			if way.contains("made") { std::format!("fn made(){{{made}}} ") } else { "".into() },
			if way.contains("given") { std::format!("fn given(){{let h={made};yield h;}} ") } else { "".into() },
			waits(way),
			way.replace("domain_host::make()", made).replace("domain_host::make", made.split('(').next().unwrap()),
		);
		let mut sources = Sources::new();
		sources.insert(Source::memory(source).unwrap()).unwrap();
		frontend::compile_file(&mut sources, &context, &mut Diagnostics::new(), 1)
			.map(|_| ())
			.map_err(|error| error.refusal)
	};
	compiles("r=probe([h.len()]);", MADE).unwrap();
	for way in WAYS {
		// The way itself is no obstacle: another value takes it.
		assert_eq!(compiles(way, "Vec::new()"), Ok(()), "{way}");
		assert_eq!(compiles(way, MADE), Ok(()), "{way}");
	}
}

#[cfg(feature = "native-code")]
#[test]
fn recycled_packed_owner_and_repeated_writer_are_rejected() {
	let mut s = Store::new(Limits::default()).unwrap();
	let make = |s: &mut Store| {
		let a = s.reserve_array(Kind::F64, 1, 8).unwrap();
		s.array_operation(FILL_CHUNK, &[Value::I64(1), Value::F64(7.0), a])
			.unwrap();
		a
	};
	let stale = make(&mut s);
	s.release(stale).unwrap();
	let live = make(&mut s);
	assert_eq!(handle(stale).unwrap().slot, handle(live).unwrap().slot);
	assert_ne!(
		handle(stale).unwrap().generation,
		handle(live).unwrap().generation
	);
	assert_eq!(
		s.array_set(stale, Value::I64(0), Value::F64(4.0))
			.unwrap_err()
			.kind,
		ErrorKind::InvalidHandle
	);
	assert!(s.fill_packed_f64([stale], 1).is_none());
	let other = make(&mut s);
	let alias = s.root_retain(&s.export(live)).unwrap();
	let again = s.import(&alias).unwrap();
	assert!(s.fill_packed_f64([live, other, again], 1).is_none());
	for a in [live, other] {
		same(
			s.array_operation(ARRAY_INDEX, &[a, Value::I64(0)]).unwrap(),
			Value::F64(7.0),
		);
	}
	let [a, b] = s.fill_packed_f64([live, other], 1).unwrap();
	a[0] = 2.0;
	b[0] = 3.0;
	same(
		s.array_operation(ARRAY_INDEX, &[again, Value::I64(0)])
			.unwrap(),
		Value::F64(2.0),
	);
	s.root_release(alias).unwrap();
	s.release(live).unwrap();
	s.release(other).unwrap();
	assert_eq!((s.live_entries(), s.payload_bytes()), (0, 0));
}
