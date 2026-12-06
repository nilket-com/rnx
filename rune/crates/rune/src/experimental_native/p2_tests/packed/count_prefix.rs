use super::*;
use crate::experimental_core::{
	region::{abi::ExitRecord, pair::Operand, simulate, Region, Status},
	value::Scalar as HostScalar,
};
use crate::experimental_native::{audit, boundary::NativeRegion, lower};
use crate::packed_array::{BitSlice, NumericSlice};

#[test]
#[cfg_attr(miri, ignore = "executes generated code in a child process")]
fn packed_boolean_count_prefix() {
	run_child("packed::count_prefix::child_count_prefix");
}

#[test]
#[ignore = "native Boolean count prefix worker"]
fn child_count_prefix() {
	require_child();
	// The high five bits in the second byte are padding and set in every raw view.
	for (bytes, bound, start, total, result) in [
		([0x00, 0xf8], 11, 0, 0, Ok(0)),
		([0xff, 0xff], 11, 0, 0, Ok(22)),
		([0xa5, 0xfd], 11, 0, 0, Ok(12)),
		([0xa5, 0xfd], 8, 0, 0, Ok(8)),
		([0xa5, 0xfd], 7, 0, 0, Ok(6)),
		([0xa5, 0xfd], 11, 1, 0, Ok(10)),
		([0xff, 0xff], 11, 0, i64::MAX - 8, Err(ErrorKind::Overflow)),
		([0xa5, 0xfd], 12, 0, 0, Err(ErrorKind::IndexOutOfBounds)),
	] {
		let booleans = (0..11)
			.map(|i| (bytes[i / 8] & (1 << (i % 8)) != 0).to_string())
			.collect::<Vec<_>>()
			.join(",");
		let source = format!(
			"pub fn main(_) {{
				let n={bound};
				let m=std::num::Array::from_bool_vec([{booleans}]);
				let total={total}; let pass=0;
				while pass<2 {{
					let j={start};
					while j<n {{ if m[j] {{ total+=1; }} j+=1; }}
					pass+=1;
				}}
				total
			}}"
		);
		let p = program(&source);
		let main = p.function(Hash::type_hash(["main"])).unwrap();
		let regions = analyze(&p.code, main).unwrap();
		let region = regions
			.iter()
			.filter_map(|(_, result)| result.as_ref().ok())
			.find(|region| region.collection.is_some())
			.expect("packed count region");
		assert_eq!(
			lower::count_prefix_bound(region).is_some(),
			start == 0,
			"{source}"
		);
		if bytes == [0xa5, 0xfd] && bound == 11 && start == 0 {
			audit::count_prefix_plants(region);
		}
		check_raw(region, &bytes, bound, total, result.is_err());
		check_observable(&p.code, main, region.header, result);
	}
}

fn check_raw(region: &Region, bytes: &[u8], bound: i64, total: i64, retry: bool) {
	let entry = NativeRegion::load(&lower::compile(region, 0).unwrap()).unwrap();
	let bits = Operand::Packed(NumericSlice::Bool(BitSlice::from_bytes_for_test(bytes, 11)));
	let mut saw_retry = false;
	// Sweep past the two inner passes, including the outer charge before
	// the first 7/8/9 fuel boundary and the final inner and outer headers.
	for fuel in 0..=32 {
		let mut frame = vec![0; region.cells()];
		frame[0] = bound;
		frame[1] = total;
		let mut record = ExitRecord::new(fuel);
		let mut simulated = frame.clone();
		let mut expected = record;
		let expected_status =
			simulate::simulate_pair(region, &mut simulated, &mut expected, [bits; 2]);
		let status = entry.call_pair(&mut frame, &mut record, [bits; 2]).unwrap();
		assert_eq!((status, record), (expected_status, expected), "fuel {fuel}");
		for (i, (actual, expected)) in frame.iter().zip(simulated).enumerate() {
			if record.written & (1 << i) != 0 {
				assert_eq!(*actual, expected, "fuel {fuel}, slot {i}");
			}
		}
		saw_retry |= status == Status::Retry as u32;
	}
	assert_eq!(saw_retry, retry);
}

fn check_observable(code: &Code, main: u32, header: u32, result: Result<i64, ErrorKind>) {
	execution();
	cache::prepare(code).unwrap();
	let args = [Arg::I(0)];
	let done = plain(code, main, &args, BIG_FUEL);
	match result {
		Ok(expected) => assert_eq!(
			done.outcome,
			Outcome::Value(Some(HostScalar::I64(expected)))
		),
		Err(kind) => assert!(
			matches!(done.outcome, Outcome::Failure { ref error, .. } if error.kind == kind),
			"{done:?}"
		),
	}
	for fuel in 0..=BIG_FUEL - done.fuel_left.unwrap() + 1 {
		let expected = plain(code, main, &args, fuel);
		hook::install(code);
		let simulated = invoke(code, main, &args, fuel);
		hook::uninstall();
		assert_eq!(simulated, expected, "simulated fuel {fuel}");
		assert_eq!(
			native(code, main, &args, fuel),
			expected,
			"native fuel {fuel}"
		);
	}
	assert!(counters(code)
		.iter()
		.any(|counter| counter.header == header && counter.entries > 0));
}
