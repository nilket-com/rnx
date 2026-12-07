use super::dot_prefix::checked_sweep;
use super::write_three::assert_raw;
use super::*;
use crate::experimental_core::region::{
	abi::ExitRecord, pair::Operand, simulate, CollectionAccess, Region, Status,
};
use crate::experimental_native::{audit, boundary::NativeRegion, lower};
use crate::packed_array::NumericSlice;

const SUM: &str = "s += x[j];";

fn source(values: &str, body: &str) -> String {
	format!(
		r#"pub fn main(n, v) {{
	let x = std::num::Array::from_f64_vec({values});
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
fn packed_sum_prefix() {
	run_child("packed::sum_prefix::child_packed_sum_prefix");
}

#[test]
#[ignore = "native packed sum worker"]
fn child_packed_sum_prefix() {
	require_child();
	let canonical = source("[9007199254740992.0, v, -9007199254740992.0, -0.0]", SUM);
	let p = program(&canonical);
	let main = p.function(Hash::type_hash(["main"])).unwrap();
	let regions = analyze(&p.code, main).unwrap();
	let r = regions
		.iter()
		.filter_map(|(_, region)| region.as_ref().ok())
		.find(|r| lower::sum_prefix_limit(r).is_some())
		.unwrap();
	assert!(lower::dot_prefix_limit(r).is_none());
	audit::sum_plants(r);
	let image = lower::compile(r, 0).unwrap();
	let loaded = NativeRegion::load(&image).unwrap();
	raw_sweep(r, &loaded);

	let inner = regions
		.iter()
		.filter_map(|(_, region)| region.as_ref().ok())
		.find(|inner| {
			inner.header != r.header
				&& inner.collection.is_some_and(|c| {
					c.access == CollectionAccess::ReadOnly && c.second == Some(c.slot)
				})
		})
		.unwrap();
	assert!(lower::sum_prefix_limit(inner).is_none());
	lower::compile(inner, 0).unwrap();

	execution();
	for v in [-0.0, 0.0, 1.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
		for n in [-1, 0, 1, 4, 5] {
			checked_sweep(&p.code, main, [Arg::I(n), Arg::F(v)]);
		}
	}
	let args = [Arg::I(4), Arg::F(1.0)];
	let expected = plain(&p.code, main, &args, BIG_FUEL);
	assert_eq!(native(&p.code, main, &args, BIG_FUEL), expected);
	assert!(counters(&p.code)
		.iter()
		.any(|row| row.header == r.header && row.entries > 0 && row.exits[0] > 0));

	let empty = program(&source("[]", SUM));
	let main = empty.function(Hash::type_hash(["main"])).unwrap();
	checked_sweep(&empty.code, main, [Arg::I(1), Arg::F(0.0)]);
	assert!(counters(&empty.code).iter().all(|row| row.entries == 0));

	let filtered = program(&source(
		"[v, -2.0, 3.0]",
		"let value = x[j]; if value > 0.0 { s += value; }",
	));
	let main = filtered.function(Hash::type_hash(["main"])).unwrap();
	assert!(analyze(&filtered.code, main)
		.unwrap()
		.iter()
		.filter_map(|(_, r)| r.as_ref().ok())
		.all(|r| lower::sum_prefix_limit(r).is_none()));
	let args = [Arg::I(3), Arg::F(1.25)];
	let expected = plain(&filtered.code, main, &args, BIG_FUEL);
	assert_eq!(native(&filtered.code, main, &args, BIG_FUEL), expected);
	assert!(counters(&filtered.code).iter().any(|row| row.entries > 0));
}

fn raw_sweep(r: &Region, loaded: &NativeRegion) {
	let NodeOp::Compare { rhs: limit, .. } = r.nodes[5].op else {
		unreachable!()
	};
	let NodeOp::Compare { lhs: pass, .. } = r.nodes[1].op else {
		unreachable!()
	};
	let NodeOp::Float { out: total, .. } = r.nodes[13].op else {
		unreachable!()
	};
	let ordered = [9_007_199_254_740_992.0, 1.0, -9_007_199_254_740_992.0, -0.0];
	let special = [-0.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN];
	for (n, input) in [
		(-1, &ordered[..]),
		(0, &ordered[..]),
		(1, &ordered[..]),
		(4, &ordered[..]),
		(4, &special[..]),
		(4, &ordered[..2]),
	] {
		let inputs = [Operand::Packed(NumericSlice::F64(input)); 2];
		let rows = n.max(0) as usize;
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
			if input.len() < rows && fuel >= input.len() + 2 {
				assert_eq!(actual.status, Status::Retry as u32);
				assert_eq!(actual.pc, r.nodes[7].pc);
				assert_eq!(actual.fuel, (fuel - input.len() - 2) as u64);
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
