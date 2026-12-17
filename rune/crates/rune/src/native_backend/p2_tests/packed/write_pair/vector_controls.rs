//! Compare the audited pair loop, its odd tail and each tile checkpoint
//! against both the scalar region simulator and checked bytecode.
use super::*;
use crate::execution::region::{EntryClass, Scalar, Status};

const COEFFICIENT: f64 = 1.0000000000000002;

struct Case<'a> {
	function: &'a Function,
	region: &'a Region,
	native: NativeRegion,
	index: usize,
	limit: usize,
}

impl Case<'_> {
	fn run(
		&self,
		rows: usize,
		fuel: usize,
		live: bool,
		seam: Option<usize>,
		initial: [&[f64]; 2],
		expected: &[f64],
	) -> commit::Exited {
		let [initial_values, input] = initial;
		let mut store = Store::new(Default::default()).unwrap();
		let [y, x] = arrays(&mut store, initial_values, input);
		let r = self.region;
		let mut window = window_for(self.function, r, y, x, rows as i64);
		for (&slot, class) in r.slots.iter().zip(&r.entry) {
			if matches!(class, EntryClass::Guard(Scalar::F64)) {
				window[slot as usize] = Value::F64(COEFFICIENT);
			}
		}
		let mut calls = 0;
		let mut completed = 0;
		let mut run = |region: &Region,
		               frame: &mut [i64],
		               rec: &mut ExitRecord,
		               dest: &mut [f64],
		               src: &[f64]| {
			calls += 1;
			assert_eq!(frame[self.index], 0);
			// The audited pair branch is j < (end & -2) and advances by two.
			// Bind its actual entry operands on every call to the loaded code.
			let end = (frame[self.limit] as usize)
				.min(dest.len())
				.min(src.len())
				.min(rec.fuel as usize / 2);
			let mut scalar = dest.to_vec();
			let mut scalar_frame = frame.to_vec();
			let mut scalar_record = *rec;
			let scalar_status = simulate::simulate_write_pair(
				region,
				&mut scalar_frame,
				&mut scalar_record,
				&mut scalar,
				src,
			);
			let status = self.native.call_write_pair(frame, rec, dest, src).unwrap();
			assert_eq!(status, scalar_status);
			super::super::write_three::assert_raw(
				region,
				(frame, *rec),
				(&scalar_frame, scalar_record),
			);
			assert_eq!(frame[self.index], end as i64);
			assert_bits(dest, &scalar);
			completed += end;
			status
		};
		commit::take_tile_stats();
		let exit = if live {
			commit::enter_live_write_pair(
				r,
				&mut window,
				&mut store,
				false,
				fuel,
				ROOM_FOR_TEST,
				|r, f, rec, dst, src| Some(run(r, f, rec, dst, src)),
			)
		} else {
			commit::enter_write_pair(
				r,
				&mut window,
				&mut store,
				false,
				fuel,
				ROOM_FOR_TEST,
				&mut run,
			)
		}
		.unwrap()
		.unwrap();
		assert!(calls > 0);
		assert_eq!(completed, rows.min(fuel / 2));
		let stats = commit::take_tile_stats();
		if stats.calls > 0 {
			assert_eq!(stats.calls, calls);
			assert_eq!(stats.staged_bytes == 0, live);
			if live && rows == 65_536 && fuel == 2 * rows + 1 {
				let expected = if seam.is_some() {
					(64, 63, 1024)
				} else {
					(4, 3, 16384)
				};
				assert_eq!((calls, stats.boundaries, stats.last_rows), expected);
				std::println!("AXPY-ROUTE {:?}: {calls} live tiles, {completed} rows, {} staged and {} copied bytes",
					lower::vector_coefficient(r).unwrap(), stats.staged_bytes, stats.copied_out_bytes);
			}
			assert_eq!(stats.committed_bytes, completed * 8);
			assert_eq!(stats.copied_out_bytes, if live { 0 } else { completed * 8 });
		}
		assert_bits(scalars(&store, y), expected);
		assert_bits(scalars(&store, x), input);
		exit
	}
}

pub(super) fn check() {
	let text = SOURCE.replace("0.5 *", "1.0000000000000002 *");
	let literal = program(&text);
	let main = literal.function(Hash::type_hash(["main"])).unwrap();
	let named = program(
		&SOURCE
			.replace("let pass = 0;", "let a = 1.0000000000000002; let pass = 0;")
			.replace("0.5 *", "a *"),
	);
	let named_main = named.function(Hash::type_hash(["main"])).unwrap();
	let entry = invariant_coefficient_fixture(named.code.function(named_main).unwrap());
	let zero = program(&SOURCE.replace("0.5 *", "0.0 *"));
	let half = program(SOURCE);
	let half_main = half.function(Hash::type_hash(["main"])).unwrap();
	let negative_zero = program(&SOURCE.replace("0.5 *", "(-0.0) *"));
	let negative_main = negative_zero.function(Hash::type_hash(["main"])).unwrap();
	let zero_main = zero.function(Hash::type_hash(["main"])).unwrap();
	let initial_values = [
		-1.0,
		-0.0,
		0.0,
		f64::INFINITY,
		f64::from_bits(1),
		f64::from_bits(0x7ff8_0000_0000_0042),
		3.0,
	];
	let x = [
		0.9999999999999998,
		-0.0,
		f64::from_bits(1),
		f64::NEG_INFINITY,
		f64::from_bits(2),
		1.0,
		f64::from_bits(0xfff8_0000_0000_0017),
	];
	for (code, main, coefficient) in [
		(&literal.code, main, COEFFICIENT),
		(&entry, 0, COEFFICIENT),
		(&zero.code, zero_main, 0.0),
		(&negative_zero.code, negative_main, -0.0),
		(&half.code, half_main, 0.5),
	] {
		let (checked, pcs) = axpy_fixture_code(false, coefficient);
		let regions = analyze(code, main).unwrap();
		let r = regions
			.iter()
			.find_map(|(_, v)| v.as_ref().ok().filter(|r| r.writes_pair()))
			.unwrap();
		let (index, limit) = lower::writer_prefix_slots(r).unwrap();
		let literal_bits = lower::vector_coefficient(r).unwrap().literal;
		assert_eq!(
			literal_bits,
			if core::ptr::eq(code, &entry) {
				None
			} else {
				Some(coefficient.to_bits())
			}
		);
		let compiled = lower::compile(r, 0).unwrap();
		assert!(compiled.listing().vcode.contains("mulpd "));
		let native = NativeRegion::load(&compiled).unwrap();
		assert!(native.live_destination());
		let case = Case {
			function: code.function(main).unwrap(),
			region: r,
			native,
			index: index as usize / 8,
			limit: limit as usize / 8,
		};
		for rows in (1..=9).chain([1023, 1024, 1025, 65535, 65536, 65537]) {
			let initial: Vec<_> = initial_values.into_iter().cycle().take(rows + 1).collect();
			let inputs: Vec<_> = x.into_iter().cycle().take(rows + 1).collect();
			let fuels: Vec<_> = if rows <= 9 {
				(0..=2 * rows + 2).collect()
			} else {
				let mut stops = vec![
					0,
					1,
					2,
					3,
					4,
					5,
					6,
					7,
					2047,
					2048,
					2049,
					131071,
					131072,
					131073,
					2 * rows - 1,
					2 * rows,
					2 * rows + 1,
					2 * rows + 2,
				];
				stops.retain(|&f| f <= 2 * rows + 2);
				stops.sort_unstable();
				stops.dedup();
				stops
			};
			for fuel in fuels {
				let (dest, pc, remaining) =
					observed_checked(&checked, fuel, &initial, &inputs, rows as i64);
				let width = if rows <= 9 { 3 } else { 1024.min(rows - 1) };
				for seam in [None, Some(width)] {
					commit::set_tile_width_for_test(seam);
					for live in [false, true] {
						let exit = case.run(rows, fuel, live, seam, [&initial, &inputs], &dest);
						assert_eq!(exit.fuel, remaining);
						assert_eq!(exit.status == Status::Fuel, pc.is_some());
						if let Some(pc) = pc {
							let stops = [r.header, store_pc(r), store_pc(r) + 1];
							assert_eq!(
								exit.pc as u32,
								stops[pcs.iter().position(|&p| p == pc).unwrap()]
							);
						}
					}
				}
			}
		}
	}
	commit::set_tile_width_for_test(None);
}
