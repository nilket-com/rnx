use super::write_three::assert_raw;
use super::*;
use crate::experimental_core::region::{
	abi::ExitRecord, pair::Operand, simulate, CollectionAccess, Region, Status,
};
use crate::experimental_native::{audit, boundary::NativeRegion, lower};
use crate::packed_array::NumericSlice;

const DOT: &str = "s += x[j] * y[j];";

fn source(left: &str, right: &str, body: &str) -> String {
	format!(
		r#"pub fn main(n, v) {{
	let x = std::num::Array::from_f64_vec({left});
	let y = std::num::Array::from_f64_vec({right});
	let total = 0.0;
	let pass = 0;
	while pass < 2 {{
		let s = 0.0;
		let j = 0;
		while j < n {{
			{body}
			j += 1;
		}}
		total += s;
		pass += 1;
	}}
	total
}}"#
	)
}

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_dot_prefix() {
	run_child("packed::dot_prefix::child_packed_dot_prefix");
}

#[test]
#[ignore = "native packed dot worker"]
fn child_packed_dot_prefix() {
	require_child();
	let canonical = source(
		"[-1.0, v, 9007199254740992.0, -9007199254740992.0]",
		"[1.0, 0.9999999999999998, 1.0, 1.0]",
		DOT,
	);
	let p = program(&canonical);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let r = regions
		.iter()
		.find_map(|(_, region)| {
			region
				.as_ref()
				.ok()
				.filter(|r| lower::dot_prefix_limit(r).is_some())
		})
		.unwrap();
	audit::dot_plants(r);
	let image = lower::compile(r, 0).unwrap();
	let loaded = NativeRegion::load(&image).unwrap();
	raw_sweep(r, &loaded);
	execution();
	cache::prepare(&p.code).unwrap();
	let args = [Arg::I(4), Arg::F(1.0000000000000002)];
	let want = plain(&p.code, main, &args, BIG_FUEL);
	super::super::float::compare(native(&p.code, main, &args, BIG_FUEL), &want, true);
	assert!(counters(&p.code)
		.iter()
		.any(|row| row.header == r.header && row.entries == 1 && row.exits == [1, 0, 0, 0]));

	let inner = regions
		.iter()
		.find_map(|(_, region)| {
			region.as_ref().ok().filter(|region| {
				region.header != r.header
					&& region.collection.is_some_and(|c| {
						c.access == CollectionAccess::ReadOnly && c.second.is_some()
					})
			})
		})
		.unwrap();
	assert!(lower::dot_prefix_limit(inner).is_none());
	lower::compile(inner, 0).unwrap();

	for value in [
		-0.0,
		0.0,
		1.0000000000000002,
		f64::INFINITY,
		f64::NEG_INFINITY,
		f64::NAN,
	] {
		for n in [-1, 0, 1, 4] {
			checked_sweep(&p.code, main, [Arg::I(n), Arg::F(value)]);
		}
	}
	for (left, right) in [
		("[v]", "[2.0, 3.0]"),
		("[v, 3.0]", "[2.0]"),
		("[v]", "[2.0]"),
		("[]", "[2.0]"),
		("[v]", "[]"),
	] {
		let text = source(left, right, DOT);
		let p = program(&text);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		execution();
		checked_sweep(&p.code, main, [Arg::I(3), Arg::F(1.25)]);
		if left == "[]" || right == "[]" {
			assert!(counters(&p.code).iter().all(|row| row.entries == 0));
		}
	}
	for body in [
		"s += x[j];",
		"let value = x[j]; if value > 0.0 { s += value; }",
	] {
		let text = source("[v, -2.0, 3.0]", "[1.0, 2.0, 3.0]", body);
		let p = program(&text);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		assert!(regions
			.iter()
			.filter_map(|(_, r)| r.as_ref().ok())
			.all(|r| lower::dot_prefix_limit(r).is_none()));
		execution();
		let args = [Arg::I(3), Arg::F(1.25)];
		let want = plain(&p.code, main, &args, BIG_FUEL);
		assert_eq!(native(&p.code, main, &args, BIG_FUEL), want);
		assert!(counters(&p.code).iter().any(|row| row.entries > 0));
	}
}

pub(super) fn checked_sweep(code: &Code, main: u32, args: [Arg; 2]) {
	let complete = plain(code, main, &args, BIG_FUEL);
	let spent = complete.fuel_left.map_or(128, |left| BIG_FUEL - left);
	for fuel in 0..=spent + 1 {
		let want = plain(code, main, &args, fuel);
		hook::install(code);
		let simulated = invoke(code, main, &args, fuel);
		hook::uninstall();
		super::super::float::compare(simulated, &want, true);
		super::super::float::compare(native(code, main, &args, fuel), &want, true);
	}
}

fn raw_sweep(r: &Region, loaded: &NativeRegion) {
	let NodeOp::Compare { rhs: limit, .. } = r.nodes[5].op else {
		unreachable!()
	};
	let NodeOp::Compare { lhs: pass, .. } = r.nodes[1].op else {
		unreachable!()
	};
	let NodeOp::Float { out: total, .. } = r.nodes[16].op else {
		unreachable!()
	};
	let NodeOp::Get { out: first, .. } = r.nodes[7].op else {
		unreachable!()
	};
	let x = [
		-1.0,
		1.0000000000000002,
		9_007_199_254_740_992.0,
		-9_007_199_254_740_992.0,
	];
	let y = [1.0, 0.9999999999999998, 1.0, 1.0];
	let special = [-0.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN];
	for (n, left, right) in [
		(-1, &x[..], &y[..]),
		(0, &x[..], &y[..]),
		(1, &x[..], &y[..]),
		(4, &x[..], &y[..]),
		(4, &special[..], &y[..]),
		(4, &x[..], &x[..]),
		(4, &x[..2], &y[..3]),
		(4, &x[..3], &y[..2]),
		(4, &x[..2], &y[..2]),
	] {
		let inputs = [left, right].map(|slice| Operand::Packed(NumericSlice::F64(slice)));
		let rows = n.max(0) as usize;
		let shortest = left.len().min(right.len());
		let stride = rows + 2;
		for fuel in 0..=2 * stride + 2 {
			let mut want = vec![0; r.cells()];
			want[limit as usize] = n;
			want[pass as usize] = 0;
			want[total as usize] = (-0.0f64).to_bits() as i64;
			let mut got = want.clone();
			let mut expected = ExitRecord::new(fuel as u64);
			let mut actual = expected;
			let simulated = simulate::simulate_pair(r, &mut want, &mut expected, inputs);
			let status = loaded.call_pair(&mut got, &mut actual, inputs).unwrap();
			assert_eq!(status, simulated, "rows {n}, fuel {fuel}");
			assert_raw(r, (&got, actual), (&want, expected));
			if shortest < rows && fuel >= shortest + 2 {
				assert_eq!(actual.status, Status::Retry as u32);
				assert_eq!(actual.fuel, (fuel - shortest - 2) as u64);
				let at = if left.len() <= right.len() { 7 } else { 8 };
				assert_eq!(actual.pc, r.nodes[at].pc);
				if at == 8 {
					assert_ne!(actual.written & (1 << first), 0);
					assert_eq!(got[first as usize], left[shortest].to_bits() as i64);
				}
			} else if fuel <= 2 * stride {
				assert_eq!(actual.status, Status::Fuel as u32);
				let pc = if fuel % stride == 0 {
					r.header
				} else {
					r.nodes[5].pc
				};
				assert_eq!(actual.pc, pc);
				assert_eq!(actual.fuel, 0);
			} else {
				assert_eq!(actual.status, Status::Continue as u32);
				assert_eq!(actual.fuel, (fuel - 2 * stride - 1) as u64);
			}
		}
	}
}
