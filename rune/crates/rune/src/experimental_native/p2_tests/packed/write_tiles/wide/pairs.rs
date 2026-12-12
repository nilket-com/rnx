//! Differential controls for the two-charge writer pair and scalar tail.
use super::*;

const ROWS: usize = 81_921;

pub(super) fn matrix(
	name: &str,
	p: &frontend::Program,
	f: &Function,
	r: &Region,
	loaded: &NativeRegion,
) {
	let mut empty = Fixture::with_arrays(storage(), f, r, 0, [&[41.0], &[2.0], &[4.0]]);
	assert_eq!(
		empty.run(r, loaded, BIG_FUEL, false, |_, _, _| unreachable!()),
		Err(Refused::Store)
	);
	println!("PAIR {name} empty Store");
	for rows in (1..=9).chain([N - 1, N, N + 1, ROWS]) {
		compare(name, p, rows, None, rows <= 9);
	}
	for width in [SMALL, WIDE] {
		for seam in [width, ROWS / width / 2 * width, ROWS / width * width] {
			for rows in seam - 5..=seam + 5 {
				compare(name, p, rows, Some(width), false);
			}
		}
		// The 81,921-row interval ends in a singleton. Exercise an odd
		// last tile with full pairs and a scalar row as well.
		compare(name, p, ROWS - 2, Some(width), true);
	}
}

fn compare(name: &str, p: &frontend::Program, rows: usize, forced: Option<usize>, sweep: bool) {
	let mode = forced.map_or(Selection::Unforced, Selection::Forced);
	let run =
		|native: bool, fuel| invoke_rows(p, native.then_some(mode), fuel, Event::Normal, rows);
	commit::take_write_pair_bytes();
	let full = run(true, BIG_FUEL);
	let whole = commit::take_write_pair_bytes();
	let reference = run(false, BIG_FUEL);
	assert!(full.stop.is_none() && reference.stop.is_none());
	assert_eq!(full.values.len(), rows);
	assert_bits(&full.values, &reference.values);
	let width = forced.unwrap_or(WIDE);
	let tiled = rows >= N || forced.is_some_and(|w| rows > w);
	let calls = if tiled { rows.div_ceil(width) } else { 0 };
	assert_eq!(full.stats.calls, calls);
	let bytes = if tiled { 0 } else { rows * 8 };
	assert_eq!(whole, (bytes, bytes));
	println!(
		"PAIR {name} full {rows} {forced:?} {calls} {:x}",
		full.values[0].to_bits()
	);
	if !sweep {
		return;
	}
	let mut fuels = Vec::new();
	if rows <= 9 {
		fuels.extend(0..=2 * rows + 2);
	} else {
		for tile in [0, calls / 2, calls - 1] {
			let lo = tile * width;
			let hi = (lo + width).min(rows);
			let pairs = (hi - lo) / 2;
			for pair in [0, pairs / 2, pairs - 1] {
				let start = 2 * lo + 4 * pair;
				fuels.extend(start.saturating_sub(2)..=start + 6);
			}
			let tail = 2 * lo + 4 * pairs;
			fuels.extend(tail - 2..=2 * hi + 2);
		}
	}
	fuels.sort_unstable();
	fuels.dedup();
	for paid in fuels {
		let budget = BIG_FUEL - full.entry + paid;
		let actual = run(true, budget);
		let expected = run(false, budget);
		assert_eq!(actual.entry, paid);
		assert_eq!(actual.stop, expected.stop);
		let written = (paid / 2).min(rows);
		assert_eq!(actual.values.len(), rows);
		assert_bits(&actual.values[..written], &reference.values[..written]);
		assert!(actual.values[written..]
			.iter()
			.all(|v| v.to_bits() == 41.0_f64.to_bits()));
		if actual.stop.is_none() {
			assert_bits(&actual.values, &expected.values);
		}
		println!(
			"PAIR {name} stop {rows} {forced:?} {paid} {written} {:?}",
			actual.stop
		);
	}
}
