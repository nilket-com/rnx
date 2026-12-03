use super::*;
use crate::experimental_core::region::pair::Storage;
use crate::experimental_native::{audit, lower};

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn two_vectors_read_in_place() {
	run_child("packed::two_vectors::child_two_vectors");
}

#[test]
#[ignore = "native tagged-vector worker"]
fn child_two_vectors() {
	require_child();
	for (a, b, init) in [("[1,2]", "[3,4]", "0"), ("[1.0,-0.0]", "[3.0,4.0]", "0.0")] {
		for bound in ["n", "a.len()", "(a.len() as i64)"] {
			let src=format!("pub fn main(x) {{let a={a}; let b={b}; let n=a.len() as i64; let j=0; let total={init}; while j<{bound} {{total+=b[j]*a[j];j+=1;}} total}}");
			check_fuel(&src, 2, false);
		}
	}
	for (a, b, start, bound, retry) in [
		("[1,2]", "[3]", "0", "a", true),
		("[1]", "[2,3]", "0", "b", true),
		("[1,2]", "[3,4]", "-1", "a", true),
		("[1,9223372036854775807]", "[1,2]", "0", "a", true),
		("[1,9223372036854775807]", "[1,1]", "0", "a", true),
		("[1,2]", "a", "0", "a", false),
		("[1,2]", "[3,4,5]", "0", "a", false),
	] {
		let src=format!("pub fn main(x) {{let a={a};let b={b}; let j={start};let total=0;while j<{bound}.len() {{total+=a[j]*b[j];j+=1;}} total}}");
		check_fuel(&src, 2, retry);
	}
	for (setup, body, built, entered) in [
		(
			"let a=[1,2];let b=[3,4];let c=a;",
			"total+=a[j]*b[1-j];",
			true,
			true,
		),
		(
			"let a=[1];let b=[3,4];let c=a;c.push(2);",
			"total+=a[j]*b[j];",
			true,
			true,
		),
		(
			"let a=[1,2.0];let b=[3,4];",
			"total+=a[j]*b[j];",
			true,
			false,
		),
		(
			"let a=[1,2];let b=[3.0,4];",
			"total+=a[j]*b[j];",
			true,
			false,
		),
		("let a=[1];let b=[3,4.0];", "total+=a[j]*b[j];", true, false),
		(
			"let a=[1,2];let b=[3.0,4.0];",
			"total+=a[j]*b[j];",
			true,
			false,
		),
		("let a=[];let b=[];", "total+=a[j]*b[j];", true, false),
		("let a=[];let b=[1];", "total+=a[j]*b[j];", true, false),
		("let a=[1];let b=[];", "total+=a[j]*b[j];", true, false),
		(
			"let a=[1];let b=[2];let c=a;",
			"total+=a[j]*b[j]; c[0]=3;",
			false,
			false,
		),
		(
			"let a=[1];let b=[2];let c=b;",
			"total+=a[j]*b[j]; c.push(3);",
			false,
			false,
		),
		(
			"let a=[1];let b=[2];",
			"total+=a[j]*b[j]; sink(b);",
			false,
			false,
		),
		(
			"let a=[1];let b=[2];",
			"total+=a[j]*b[j]; a=b;",
			false,
			false,
		),
		(
			"let a=[1];let b=[2];",
			"total+=a[j]*b[j]; b=a;",
			false,
			false,
		),
		(
			"let a=[1];let b=[2];let c=[3];",
			"total+=a[j]*b[j]+c[j];",
			false,
			false,
		),
		("let a=[1];", "total+=a[j]*a[j];", false, false),
	] {
		let src=format!("fn sink(x) {{x.len()}} pub fn main(_) {{{setup} let j=0;let total=0;while j<a.len() {{{body} j+=1;}} total}}");
		let p = program(&src);
		let m = p.function(Hash::type_hash(["main"])).unwrap();
		let rs = analyze(&p.code, m).unwrap();
		let tagged = rs
			.iter()
			.filter_map(|(_, r)| r.as_ref().ok())
			.find(|r| r.collection.is_some_and(|c| c.storage == Storage::Tagged));
		assert_eq!(tagged.is_some(), built, "{src}");
		if let Some(r) = tagged {
			assert_eq!(r.collection.unwrap().scratch_bytes, 0);
			let ir = lower::build(r, &lower::isa().unwrap()).unwrap();
			assert_eq!(
				audit::element_load_counts_at(&ir, Storage::Tagged.shift()),
				[1, 1]
			);
		}
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::I(0)];
		let done = plain(&p.code, m, &args, BIG_FUEL);
		for fuel in 0..=BIG_FUEL - done.fuel_left.unwrap() + 1 {
			let want = plain(&p.code, m, &args, fuel);
			hook::install(&p.code);
			let sim = invoke(&p.code, m, &args, fuel);
			hook::uninstall();
			assert_eq!(sim, want, "{src} {fuel}");
			assert_eq!(native(&p.code, m, &args, fuel), want, "{src} {fuel}");
		}
		let stats = counters(&p.code);
		assert_eq!(
			tagged.is_some_and(|r| stats.iter().any(|s| s.header == r.header && s.entries > 0)),
			entered,
			"{src}"
		);
		if body.contains("a[j]*a[j]") {
			assert!(stats.iter().any(|s| s.entries > 0));
		}
	}
	// At the inner fuel exit an earlier pass may have left the length
	// temporary as U64, or the body may have overwritten and released it.
	for (a, b, zero) in [("[1,2]", "[3,4]", "0"), ("[1.0,2.0]", "[3.0,4.0]", "0.0")] {
		for bound in ["a.len()", "(a.len() as i64)"] {
			let src=format!("pub fn main(_) {{let a={a};let b={b};let t={zero};let pass=0;while pass<3 {{let j=0;while j<{bound} {{t+=a[j]*b[j];j+=1;}} pass+=1;}} t}}");
			check_fuel(&src, 2, false);
		}
	}
	float_edges();
}

fn float_edges() {
	let p=program("pub fn main(x) {let a=[-1.0,x];let b=[1.0,0.9999999999999998];let j=0;let t=0.0;while j<a.len() {t+=a[j]*b[j];j+=1;} t}");
	let m = p.function(Hash::type_hash(["main"])).unwrap();
	execution();
	cache::prepare(&p.code).unwrap();
	for x in [
		-0.0,
		0.0,
		f64::INFINITY,
		f64::NEG_INFINITY,
		f64::NAN,
		1.0000000000000002,
	] {
		let args = [Arg::F(x)];
		let done = plain(&p.code, m, &args, BIG_FUEL);
		for fuel in 0..=BIG_FUEL - done.fuel_left.unwrap() + 1 {
			let want = plain(&p.code, m, &args, fuel);
			hook::install(&p.code);
			let sim = invoke(&p.code, m, &args, fuel);
			hook::uninstall();
			super::super::float::compare(sim, &want, true);
			super::super::float::compare(native(&p.code, m, &args, fuel), &want, true);
		}
	}
	assert!(counters(&p.code).iter().any(|s| s.exits[0] > 0));
}

#[test]
fn tag_validation_requires_a_live_unleased_vector_of_the_requested_kind() {
	use crate::experimental_core::{
		region::{pair::Operand, Scalar},
		value::Type,
	};
	use crate::packed_array::NumericSlice;
	let mut store = store();
	let a = store
		.list(Type::Vec, &[Value::I64(3), Value::I64(-4)])
		.unwrap();
	let view = Operand::Tagged(store.tagged_view(a, Scalar::I64).unwrap());
	assert!(view.address(Storage::Tagged, Scalar::I64).is_some());
	assert!(view.address(Storage::Packed, Scalar::I64).is_none());
	assert!(view.address(Storage::Tagged, Scalar::F64).is_none());
	assert_eq!(view.bits(1), Some(-4));
	let packed = Operand::Packed(NumericSlice::I64(&[3, -4]));
	assert!(packed.address(Storage::Tagged, Scalar::I64).is_none());
	let lease = store.iterator(a).unwrap();
	assert!(store.tagged_view(a, Scalar::I64).is_none());
	store.release(lease).unwrap();
	assert!(store.tagged_view(a, Scalar::I64).is_some());
	store.release(a).unwrap();
	let b = store.list(Type::Vec, &[Value::I64(99)]).unwrap();
	assert!(store.tagged_view(a, Scalar::I64).is_none());
	assert!(store.tagged_view(b, Scalar::I64).is_some());
}
