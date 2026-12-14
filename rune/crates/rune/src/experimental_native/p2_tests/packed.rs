//! Exercise the private file lowering and the production two-borrow entry.
mod condition_length;
mod counts;
mod index_fill;
mod integer_negation;
mod negation;

mod read_three;
mod selection;
use super::*;
use crate::experimental_core::region::{analyze, NodeOp};
use crate::{Context, Diagnostics, Source, Sources};

pub(super) fn program(body: &str) -> frontend::Program {
	let mut sources = Sources::new();
	sources.insert(Source::memory(body).unwrap()).unwrap();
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
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn two_packed_operands() {
	run_child("packed::child_packed_reads");
}

#[test]
#[ignore = "native packed operand worker"]
fn child_packed_reads() {
	require_child();
	timed_shape(None);
	guards();
	float_edges();
	for (kind, left, right, start, limit, expr, expect_retry) in [
		("i64", "[1,2,3]", "[3,4,5]", "0", "n", "a[j]*b[j]", false),
		("f64", "[1.0,-0.0,x]", "alias", "0", "n", "a[j]-b[j]", false),
		("i64", "[1,2,3]", "[2,3]", "0", "n", "a[j]*b[j]", true),
		("i64", "[1,2]", "[2,3,4]", "0", "n", "a[j]*b[j]", false),
		("i64", "[1,2]", "[2,3,4]", "0", "n+1", "a[j]*b[j]", true),
		("i64", "[1,2]", "[2,3]", "-1", "n", "a[j]*b[j]", true),
		(
			"i64",
			"[1,9223372036854775807]",
			"[1,2]",
			"0",
			"n",
			"a[j]*b[j]",
			true,
		),
		(
			"i64",
			"[1,9223372036854775807]",
			"[1,1]",
			"0",
			"n",
			"a[j]*b[j]",
			true,
		),
	] {
		let b = if right == "alias" {
			String::from("a")
		} else {
			format!("std::num::Array::from_{kind}_vec({right})")
		};
		let zero = if kind == "f64" { "0.0" } else { "0" };
		let src = format!("pub fn main(x) {{ let a=std::num::Array::from_{kind}_vec({left});let b={b};let n=a.len() as i64;let bound={limit};let j={start};let total={zero};while j<bound {{total+={expr}; j+=1;}} total }}");
		check_fuel(&src, 2, expect_retry);
	}
}

fn check_fuel(src: &str, reads: usize, expect_retry: bool) {
	let p = program(src);
	let code = &p.code;
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let rs = analyze(code, main).unwrap();
	let headers: Vec<_> = rs.iter().map(|(h, r)| (*h, r.as_ref().err())).collect();
	let (header, r) = rs
		.iter()
		.find_map(|(h, r)| {
			r.as_ref()
				.ok()
				.filter(|r| r.collection.is_some_and(|c| c.second.is_some()))
				.map(|r| (*h, r))
		})
		.unwrap_or_else(|| std::panic!("packed loop {src}: {headers:?}"));
	assert_eq!(
		r.nodes
			.iter()
			.filter(|n| matches!(n.op, NodeOp::Get { .. }))
			.count(),
		reads
	);
	super::super::lower::compile(r, 0).unwrap();
	execution();
	cache::prepare(code).unwrap();
	let args = [Arg::F(2.5)];
	let done = plain(code, main, &args, BIG_FUEL);
	let consumed = BIG_FUEL - done.fuel_left.unwrap();
	for fuel in 0..=consumed + 1 {
		let want = plain(code, main, &args, fuel);
		hook::install(code);
		let sim = invoke(code, main, &args, fuel);
		hook::uninstall();
		assert_eq!(sim, want, "{src} fuel {fuel}");
		assert_eq!(native(code, main, &args, fuel), want, "{src} fuel {fuel}");
	}
	assert!(
		counters(code).iter().any(|s| s.header == header
			&& s.entries > 0
			&& s.exits[if expect_retry { 2 } else { 0 }] > 0),
		"{src}: {:?}",
		counters(code)
	);
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn one_packed_operand() {
	run_child("packed::child_single_read");
}

#[test]
#[ignore = "native packed operand worker"]
fn child_single_read() {
	require_child();
	for (kind, element, zero) in [
		("i64", "i % 31 - 12", "0"),
		("f64", "((i % 31) as f64) * 0.1 + 0.125", "0.0"),
	] {
		let src = include_str!("../../../../../../probes/packed-array/sum.rn.in")
			.replace("LENGTH", "9")
			.replace("PASSES", "3")
			.replace("ELEMENT", element)
			.replace(
				"OWNER",
				&format!("std::num::Array::from_{kind}_vec(values)"),
			)
			.replace("ZERO", zero);
		let p = program(&src);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let region = regions
			.iter()
			.filter_map(|(_, r)| r.as_ref().ok())
			.find(|r| r.collection.is_some_and(|c| c.second == Some(c.slot)))
			.expect("single-owner packed scan");
		let ir = super::super::lower::build(region, &super::super::lower::isa().unwrap()).unwrap();
		assert_eq!(super::super::audit::element_load_counts(&ir), [1, 0]);
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::I(0)];
		let expected = plain(&p.code, main, &args, BIG_FUEL);
		assert!(matches!(expected.outcome, Outcome::Value(_)));
		assert_eq!(native(&p.code, main, &args, BIG_FUEL), expected);
		assert!(counters(&p.code)
			.iter()
			.any(|c| c.header == region.header && c.exits[0] > 0));
	}
	for (values, start, bound, expression, retry) in [
		("[1,2,3]", "0", "n", "a[j]", false),
		("[1,2,3]", "0", "n", "a[j]*3", false),
		("[1,2,3]", "-1", "n", "a[j]", true),
		("[1,2,3]", "0", "n+1", "a[j]", true),
		("[1,9223372036854775807]", "0", "n", "a[j]", true),
	] {
		let src = format!("pub fn main(x) {{let a=std::num::Array::from_i64_vec({values});let n=a.len() as i64;let end={bound};let j={start};let total=0;while j<end {{total+={expression};j+=1;}} total}}");
		check_fuel(&src, 1, retry);
	}
}

fn timed_shape(bound: Option<&str>) {
	let template = include_str!("../../../../../../probes/packed-array/dot.rn.in");
	for (kind, left, right, zero) in [
		("i64", "i % 31 - 12", "i % 17 - 4", "0"),
		(
			"f64",
			"((i % 31) as f64) * 0.1 + 0.125",
			"((i % 17) as f64) * 0.125 - 0.5",
			"0.0",
		),
	] {
		let src = template
			.replace("LENGTH", "9")
			.replace("PASSES", "3")
			.replace("LEFT_ELEMENT", left)
			.replace("RIGHT_ELEMENT", right)
			.replace(
				"LEFT_OWNER",
				&format!("std::num::Array::from_{kind}_vec(left)"),
			)
			.replace(
				"RIGHT_OWNER",
				&format!("std::num::Array::from_{kind}_vec(right)"),
			)
			.replace("ZERO", zero);
		let src = if let Some(bound) = bound {
			src.replace("\tlet n = a.len() as i64;\n", "")
				.replace("while j < n {", &format!("while j < {bound} {{"))
		} else {
			src
		};
		let p = program(&src);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let (header, r) = regions
			.iter()
			.find_map(|(h, r)| {
				r.as_ref()
					.ok()
					.filter(|r| r.collection.is_some_and(|c| c.second.is_some()))
					.map(|r| (*h, r))
			})
			.expect("packed scan");
		for second in [false, true] {
			assert!(r
				.nodes
				.iter()
				.any(|n| matches!(n.op, NodeOp::Get{operand,..} if operand==u8::from(second))));
		}
		if bound.is_some() {
			assert_eq!(r.collection.unwrap().scratch_bytes, 0);
			let ir = super::super::lower::build(r, &super::super::lower::isa().unwrap()).unwrap();
			assert_eq!(super::super::audit::element_load_counts(&ir), [1, 1]);
		}
		execution();
		cache::prepare(&p.code).unwrap();
		let got = native(&p.code, main, &[Arg::I(0)], BIG_FUEL);
		assert!(matches!(got.outcome, Outcome::Value(_)), "{got:?}");
		let stats = counters(&p.code);
		assert!(
			stats
				.iter()
				.any(|c| c.header == header && c.entries == 1 && c.exits == [1, 0, 0, 0]),
			"{stats:?}"
		);
		if kind == "i64" && bound.is_none() {
			check_borrows(r, p.code.function(main).unwrap().slots as usize);
		}
	}
}

fn check_borrows(r: &crate::experimental_core::region::Region, slots: usize) {
	use crate::experimental_core::region::{commit, EntryClass, Scalar};
	use crate::packed_array::NumericSlice;
	let mut store = store();
	let (a, a_ptr) = store.i64_array_for_test(11);
	let (b, b_ptr) = store.i64_array_for_test(22);
	let loaded =
		super::super::boundary::NativeRegion::load(&super::super::lower::compile(r, 0).unwrap())
			.unwrap();
	let c = r.collection.unwrap();
	for (right, ptr) in [(a, a_ptr), (b, b_ptr)] {
		let address = |view: crate::experimental_core::region::pair::Operand<'_>| match view {
			crate::experimental_core::region::pair::Operand::Packed(NumericSlice::I64(s)) => {
				s.as_ptr()
			}
			_ => unreachable!(),
		};
		let expected = [a_ptr, ptr];
		let mut w = vec![Value::Unit; slots];
		for (&slot, entry) in r.slots.iter().zip(&r.entry) {
			w[slot as usize] = match entry {
				EntryClass::Guard(Scalar::I64) => Value::I64(0),
				EntryClass::Guard(Scalar::Bool) => Value::Bool(false),
				_ => Value::Unit,
			};
		}
		w[c.slot as usize] = a;
		w[c.second.unwrap() as usize] = right;
		commit::enter_pair(
			r,
			&mut w,
			&mut store,
			false,
			32,
			commit::ROOM_FOR_TEST,
			|_, buf, record, views| {
				assert_eq!(views.map(address), expected);
				loaded.call_pair(buf, record, views).unwrap()
			},
		)
		.unwrap()
		.unwrap();
	}
}

fn guards() {
	for (left, right, body) in [
		("i64_vec([])", "i64_vec([1])", "total+=a[j]*b[j]"),
		("i64_vec([])", "i64_vec([1])", "total+=a[j]"),
		("i64_vec([1])", "i64_vec([])", "total+=a[j]*b[j]"),
		("i64_vec([1])", "f64_vec([1.0])", "total+=a[j]*b[j]"),
		(
			"bool_vec([true])",
			"bool_vec([true])",
			"if a[j] && b[j] {total+=1;}",
		),
		("i64_vec([1])", "i64_vec([2])", "total+=a[j]*b[j]+c[j]"),
		(
			"i64_vec([1])",
			"i64_vec([2])",
			"total+=a[j]*b[j]; a.to_vec()",
		),
		(
			"i64_vec([1])",
			"i64_vec([2])",
			"total+=a[j]*b[j]; println!(\"{}\",total)",
		),
	] {
		let src=format!("pub fn main(x) {{ let a=std::num::Array::from_{left}; let b=std::num::Array::from_{right}; let c=std::num::Array::from_i64_vec([3]); let n=a.len() as i64; let j=0;let total=0;while j<n {{{body};j+=1;}} total }}");
		let p = program(&src);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::I(0)];
		let want = plain(&p.code, main, &args, BIG_FUEL);
		assert_eq!(native(&p.code, main, &args, BIG_FUEL), want);
		assert!(counters(&p.code).iter().all(|c| c.entries == 0), "{src}");
	}
}

fn float_edges() {
	let p=program("pub fn main(x) {let a=std::num::Array::from_f64_vec([-1.0,x]);let b=std::num::Array::from_f64_vec([1.0,0.9999999999999998]);let n=a.len() as i64;let j=0;let total=0.0;while j<n {total+=a[j]*b[j];j+=1;} total}");
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	for x in [
		-0.0,
		0.0,
		f64::INFINITY,
		f64::NEG_INFINITY,
		f64::NAN,
		1.0000000000000002,
	] {
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::F(x)];
		let want = plain(&p.code, main, &args, BIG_FUEL);
		let Outcome::Value(Some(crate::experimental_core::value::Scalar::F64(result))) =
			want.outcome
		else {
			std::panic!("{want:?}")
		};
		let separate = -1.0 + x * 0.9999999999999998;
		assert!(result.to_bits() == separate.to_bits() || (result.is_nan() && separate.is_nan()));
		super::float::compare(native(&p.code, main, &args, BIG_FUEL), &want, true);
		assert!(counters(&p.code).iter().any(|c| c.exits[0] == 1));
	}
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn owner_overwrite_and_release() {
	run_child("packed::child_owner_overwrite_and_release");
}

#[test]
#[ignore = "native packed operand worker"]
fn child_owner_overwrite_and_release() {
	require_child();
	check_owner_overwrite_and_release("2");
}

fn check_owner_overwrite_and_release(bound: &str) {
	use crate::experimental_core::code::Builder;

	let p = program(&format!(
		"pub fn main(x) {{
		let a=std::num::Array::from_i64_vec([1,2]);
		let b=std::num::Array::from_i64_vec([3,4]);
		let j=0; let total=0;
		while j<{bound} {{total+=a[j]*b[j]; j+=1;}} total
		}}",
	));
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let src = p.code.function(main).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let region = regions
		.iter()
		.filter_map(|(_, result)| result.as_ref().ok())
		.find(|r| r.collection.is_some_and(|c| c.second.is_some()))
		.expect("packed dot-product region");
	let collection = region.collection.unwrap();
	let a = collection.slot;
	let b = collection.second.unwrap();
	assert_ne!(a, b);
	// Keep both element reads, then replace the next instruction in the loop.
	let pc = region
		.nodes
		.iter()
		.rfind(|n| matches!(n.op, NodeOp::Get { .. }))
		.unwrap()
		.pc
		+ 1;
	let Op::Call { out: element, .. } = src.operation(pc as usize - 1).unwrap() else {
		unreachable!("indexed read")
	};
	for replacement in [
		None,
		Some(Op::Unary {
			out: a,
			value: element,
			op: crate::experimental_core::arithmetic::Unary::Neg,
		}),
		Some(Op::Unary {
			out: element,
			value: a,
			op: crate::experimental_core::arithmetic::Unary::Neg,
		}),
		Some(Op::Release { value: a }),
		Some(Op::Release { value: b }),
		Some(Op::Literal {
			out: a,
			value: Value::Unit,
		}),
		Some(Op::Literal {
			out: b,
			value: Value::Unit,
		}),
	] {
		let mut function = Function::new(src.slots, src.parameters).unwrap();
		function.arguments(&src.args).unwrap();
		for i in 0..src.len() {
			function
				.push(src.operation(i).unwrap(), src.locations[i])
				.unwrap();
		}
		if let Some(op) = replacement {
			function.patch(pc, op).unwrap();
		}
		let mut builder = Builder::default();
		builder.push(function).unwrap();
		let code = builder.finish_packed_control().unwrap();
		let analyzed = analyze(&code, 0).unwrap();
		let (_, decision) = analyzed.iter().find(|(h, _)| *h == region.header).unwrap();
		if replacement.is_none() {
			assert_eq!(decision.as_ref().unwrap().collection, Some(collection));
		} else {
			assert!(
				matches!(decision, Err(crate::experimental_core::region::RegionRefusal::CollectionSlot { pc: at }) if *at == pc),
				"{replacement:?}: {:?}",
				decision.as_ref().err()
			);
		}
		execution();
		cache::prepare(&code).unwrap();
		let args = [Arg::I(0)];
		let want = plain(&code, 0, &args, BIG_FUEL);
		assert_eq!(native(&code, 0, &args, BIG_FUEL), want, "{replacement:?}");
	}
}

mod bitmap;
mod bool_length;
mod condition_pair;
mod two_vectors;

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_assignment_is_interpreted() {
	run_child("packed::child_packed_assignment");
}

#[test]
#[ignore = "native packed assignment worker"]
fn child_packed_assignment() {
	require_child();
	for (body, ret, expect_entries) in [
		("y[j]=y[j]+0.5*x[j];", "y[0]+y[1]+y[2]", false),
		("total+=y[j]*x[j];", "total", true),
	] {
		let source = format!("pub fn main(_) {{let x=std::num::Array::from_f64_vec([1.0,2.0,3.0]);let y=std::num::Array::from_f64_vec([10.0,20.0,30.0]);let j=0;let total=0.0;while j<3 {{{body} j+=1;}} {ret}}}");
		let p = program(&source);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		execution();
		cache::prepare(&p.code).unwrap();
		let args = [Arg::I(0)];
		let observed = native(&p.code, main, &args, BIG_FUEL);
		assert!(
			matches!(observed.outcome, Outcome::Value(_)),
			"{observed:?}"
		);
		assert_eq!(observed, plain(&p.code, main, &args, BIG_FUEL));
		let entries = counters(&p.code);
		assert_eq!(
			entries.iter().any(|c| c.entries > 0),
			expect_entries,
			"{entries:?}"
		);
	}
}

mod write_pair;

mod write_three;

mod write_tiles;

mod count_prefix;
mod dot_prefix;
mod filtered_prefix;

mod sum_prefix;
