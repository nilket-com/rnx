//! Decision 6 expectations. Keep these constants independent of the scheduler.
use std::{collections::BTreeSet, fmt::Write, string::String};

const CHUNK: usize = 4096;

fn outcome(kind: &str, n: usize, fault: &str, work: usize) -> (&'static str, usize, usize, usize) {
	if fault == "pending" {
		return ("Cancelled", work, 0, 0);
	}
	let Some(left) = work.checked_sub(1) else {
		return ("FuelExhausted", 0, 0, 0);
	};
	match fault {
		"bytes" | "entries" => return ("StoreCapacity", left, 0, 0),
		"overflow" => return ("CapacityOverflow", left, 0, 0),
		_ => {}
	}
	if left < n.min(CHUNK) {
		return ("FuelExhausted", left, 0, 0);
	}
	if fault == "alloc" {
		return ("Allocation", left, 1, 0);
	}
	let alloc = usize::from(kind == "collect");
	if fault.starts_with("panic") {
		return ("Panic", left, alloc, 0);
	}
	if left < n {
		return ("FuelExhausted", left % CHUNK, alloc, 0);
	}
	("return", left - n, alloc, alloc)
}

pub(super) fn table() -> String {
	let mut data = String::from("kind\tn\tfault\tincoming\toutcome\tremaining\toutput_alloc_attempts\toutput_publications\n");
	let mut row = |kind: &str, n, fault: &str, work| {
		let (result, left, attempts, published) = outcome(kind, n, fault, work);
		writeln!(
			data,
			"{kind}\t{n}\t{fault}\t{work}\t{result}\t{left}\t{attempts}\t{published}"
		)
		.unwrap();
	};
	let mut lengths = BTreeSet::from_iter(0..10);
	for k in [1, 2, 3, 8, 9, 64, 244, 256] {
		lengths.extend(k * CHUNK - 1..=k * CHUNK + 1);
	}
	lengths.extend(999_999..=1_000_001);
	for kind in ["sum", "collect"] {
		for &n in &lengths {
			let mut cuts = BTreeSet::from([0, 1, 2, n, n + 1, n + 2]);
			for k in (CHUNK..=n).step_by(CHUNK) {
				cuts.extend(k..=k + 2);
			}
			if n <= 9 {
				cuts.extend(0..=n + 1);
			}
			for fault in ["none", "armed"] {
				for &work in &cuts {
					row(kind, n, fault, work);
				}
			}
			let first = n.min(CHUNK);
			let edges = BTreeSet::from([0, 1, first, first + 1, n + 1, n + 2]);
			for &work in &edges {
				row(kind, n, "pending", work);
			}
			let threshold = if kind == "collect" {
				1_000_000
			} else {
				1_048_576
			};
			if n >= threshold {
				for fault in [
					"spawn_one",
					"spawn_all",
					"panic_caller",
					"panic_helper",
					"panic_both",
				] {
					for work in [n + 1, n + 2] {
						row(kind, n, fault, work);
					}
				}
			}
			if kind == "collect" && n > 0 {
				for fault in ["entries", "bytes", "alloc"] {
					for &work in &edges {
						row(kind, n, fault, work);
					}
				}
			}
		}
	}
	for n in [1 << 60, 1 << 61] {
		row("collect", n, "overflow", 1);
	}
	data
}
