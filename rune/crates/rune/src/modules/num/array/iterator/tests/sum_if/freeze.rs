//! Budgets are measured at the charged terminal instruction.
use std::{collections::BTreeSet, fmt::Write, string::String};

pub(crate) const ROUTES: &str = include_str!("routes.tsv");
pub(crate) const FAULTS: &str = include_str!("faults.tsv");

fn outcome(n: usize, work: usize, mode: &str) -> (&'static str, usize, usize) {
	if mode == "pending" {
		return ("Cancelled", work, 0);
	}
	let Some(mut left) = work.checked_sub(1) else {
		return ("FuelExhausted", 0, 0);
	};
	let mut debit = 0;
	for i in (0..n).step_by(4096) {
		let count = (n - i).min(4096);
		if left < count {
			return ("FuelExhausted", left, debit);
		}
		left -= count;
		debit += count;
		if mode == "bad_capture" {
			return ("Comparison", left, debit);
		}
	}
	("return", left, debit)
}

pub(crate) fn fuel() -> String {
	let mut rows = String::from("length\tmode\tincoming\tstatus\tremaining\trows_debited\n");
	for n in [
		0usize, 1, 7, 8, 9, 31, 32, 33, 4095, 4096, 4097, 8193, 32767, 32768, 32769, 1048575,
		1048576, 1048577, 1052675,
	] {
		let mut cuts = BTreeSet::from([0, 1, 2, n, n + 1, n + 2]);
		for seam in (4096..=n).step_by(4096) {
			cuts.extend(seam..=seam + 2);
		}
		for mode in ["all", "none", "armed", "pending", "bad_capture"] {
			for &incoming in &cuts {
				let (status, left, rows_debited) = outcome(n, incoming, mode);
				writeln!(
					rows,
					"{n}\t{mode}\t{incoming}\t{status}\t{left}\t{rows_debited}"
				)
				.unwrap();
			}
		}
	}
	rows
}

pub(crate) const EVIDENCE: &str = include_str!("evidence.tsv");
