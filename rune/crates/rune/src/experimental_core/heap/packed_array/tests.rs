use super::*;
use crate::experimental_core::{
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
		OBSERVE.with_borrow_mut(|v| *v = Some((step, None)));
		loop {
			assert!(matches!(
				run.resume(NonZeroUsize::MIN),
				SliceOutcome::Limited
			));
			if OBSERVE.with_borrow(|v| v.as_ref().unwrap().1.is_some()) {
				break;
			}
		}
		assert_eq!(run.cancel().error.kind, ErrorKind::Cancelled);
		drop(run);
		let (_, Some(held)) = OBSERVE.take().unwrap() else {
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

std::thread_local! {
	static OBSERVE: core::cell::RefCell<Option<(u32, Option<crate::experimental_core::value::Root>)>> = const { core::cell::RefCell::new(None) };
}
pub(super) fn observe(s: &mut Store, step: u32, source: Value) {
	OBSERVE.with_borrow_mut(|v| {
		if let Some((expected, held)) = v {
			if *expected != step || held.is_some() {
				return;
			}
			*held = Some(s.root_retain(&s.export(source)).unwrap());
		}
	});
}

#[test]
fn file_compiler_refuses_unproved_array_uses_before_execution() {
	for body in [
		"a[0]=4;",
		"for v in a { v; }",
		"a.unknown()",
		"[a]",
		"a",
		"let _ = \"x\".parse::<u64>();",
	] {
		let text = format!("pub fn main(_){{println!(\"entered\");let a=std::num::Array::from_i64_vec([1]);{body}}}");
		let mut sources = Sources::new();
		sources.insert(Source::memory(text).unwrap()).unwrap();
		let context = Context::with_default_modules().unwrap();
		let result = frontend::compile_file(&mut sources, &context, &mut Diagnostics::new(), 1);
		let Err(error) = result else {
			::core::panic!("admitted {body}");
		};
		assert!(error.refusal.is_some(), "{body}: {error:?}");
		assert!(
			error.location.unwrap().start >= 63,
			"refused ahead of the array use: {body}: {error:?}"
		);
	}
}
