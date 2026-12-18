//! Standalone Arrow measurement passes. Only the counting executable
//! registers Counter. No allocation or dispatch observer in wall samples.
use crate::{
	measurement::{median, radii},
	morsel_checks::{self, Expected},
	morsels::*,
	rune::execution::column::{ColumnType, PreparedColumn},
};
use serde_json::json;
use std::{
	alloc::{GlobalAlloc, Layout as Allocation, System},
	hint::black_box,
	sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
	time::Instant,
};

#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub struct Usage {
	pub calls: usize,
	pub bytes: usize,
	pub peak: usize,
}
pub struct Counter;
static ACTIVE: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
fn record(released: usize, requested: usize) {
	if ACTIVE.load(Relaxed) {
		LIVE.fetch_sub(released, Relaxed);
		if requested != 0 {
			CALLS.fetch_add(1, Relaxed);
			BYTES.fetch_add(requested, Relaxed);
			let current = LIVE.fetch_add(requested, Relaxed) + requested;
			PEAK.fetch_max(current, Relaxed);
		}
	}
}

// SAFETY: every method passes the original pointer and layout to System.
// Only successful requests update counters. Bookkeeping never allocates.
unsafe impl GlobalAlloc for Counter {
	unsafe fn alloc(&self, l: Allocation) -> *mut u8 {
		// SAFETY: caller provided the requested layout.
		let p = unsafe { System.alloc(l) };
		if !p.is_null() {
			record(0, l.size())
		}
		p
	}
	unsafe fn alloc_zeroed(&self, l: Allocation) -> *mut u8 {
		// SAFETY: caller provided the requested layout.
		let p = unsafe { System.alloc_zeroed(l) };
		if !p.is_null() {
			record(0, l.size())
		}
		p
	}
	unsafe fn dealloc(&self, p: *mut u8, l: Allocation) {
		// SAFETY: pointer was allocated via System with this layout.
		unsafe { System.dealloc(p, l) };
		record(l.size(), 0);
	}
	unsafe fn realloc(&self, p: *mut u8, l: Allocation, n: usize) -> *mut u8 {
		// SAFETY: retain the caller's pointer, original layout and new size.
		let q = unsafe { System.realloc(p, l, n) };
		if !q.is_null() {
			record(l.size(), n)
		}
		q
	}
}
pub fn counted(f: impl FnOnce()) -> Usage {
	assert!(!ACTIVE.load(Relaxed));
	for c in [&CALLS, &BYTES, &LIVE, &PEAK] {
		c.store(0, Relaxed);
	}
	ACTIVE.store(true, Relaxed);
	f();
	ACTIVE.store(false, Relaxed);
	assert_eq!(LIVE.load(Relaxed), 0);
	Usage {
		calls: CALLS.load(Relaxed),
		bytes: BYTES.load(Relaxed),
		peak: PEAK.load(Relaxed),
	}
}

const TOTAL: usize = 1_048_593;
const GRID: [usize; 4] = [TOTAL, 1024, 16384, 65536];
fn groups(visit: impl FnMut(usize, Layout)) {
	let mut group = 0;
	let mut visit = visit;
	for shape in 0..SHAPES.len() {
		for &mode in if shape == 4 { &[0, 3][..] } else { &[0][..] } {
			for fragmented in [false, true] {
				visit(
					group,
					Layout {
						shape,
						n: TOTAL,
						fragmented,
						mode,
						values: 0,
						validity: 0,
					},
				);
				group += 1;
			}
		}
	}
	assert_eq!(group, 14);
}
pub fn controls() {
	assert_eq!(
		counted(|| {
			record(0, 2);
			record(0, 8);
			record(8, 20);
			record(2, 0);
			record(20, 0);
		}),
		Usage {
			calls: 3,
			bytes: 30,
			peak: 22
		}
	);
	let mut ids = Vec::new();
	groups(|g, l| {
		assert_eq!(l.n, TOTAL);
		for (i, w) in GRID.into_iter().enumerate() {
			assert_eq!(l.n.div_ceil(w), [1, 1025, 65, 17][i]);
			if i != 0 {
				assert_eq!(l.n % w, 17)
			}
			ids.push(g * 4 + i);
		}
	});
	assert_eq!(ids, (0..56).collect::<Vec<_>>());
}

fn grid(observer: bool) {
	groups(|g, l| {
		let input = Inputs::new(l, true, &[]);
		let plan = prepared(l.shape);
		if observer {
			morsel_checks::reset(100000);
		}
		let whole = reference(&input, &plan);
		for i in 0..TOTAL {
			assert_eq!(whole.array.row(i), expected(l.shape, i, l.mode == 3));
		}
		for (i, w) in GRID.into_iter().enumerate() {
			let mut scan = Scan::default();
			let mut work = TOTAL + 17;
			let mut paths = std::collections::BTreeMap::new();
			let mut drivers = std::collections::BTreeMap::new();
			let mut blocks = [0, 0];
			for a in (0..TOTAL).step_by(w) {
				let n = w.min(TOTAL - a);
				let spans = Expected::capture(&input, a, n);
				if observer {
					spans.begin();
				}
				let output = scan
					.call::<true>(&input, &plan, a, n, work, || false)
					.unwrap();
				if observer {
					let (byte, generic) = spans
						.verify(&output)
						.unwrap_or_else(|e| panic!("{e} {g} {a} {w}"));
					blocks[0] += byte;
					blocks[1] += generic;
					*drivers.entry(spans.driver()).or_insert(0usize) += 1;
				}
				compare(&output, &whole, a, n, work);
				*paths.entry(format!("{:?}", output.path)).or_insert(0usize) += 1;
				work = output.left;
			}
			assert_eq!(work, whole.left);
			println!(
				"{}",
				json!({"id":4*g+i,"paths":paths,"drivers":drivers,"byte_generic":blocks,"left":work})
			);
		}
	});
}

pub fn validate() {
	use std::io::Write;
	check_limits();
	check_failures(|_| {});
	check_answers(true, |_, _, _| {});
	if let Some(path) = std::env::args().nth(2) {
		let mut file = std::io::BufWriter::new(std::fs::File::create_new(path).unwrap());
		check_answers(false, |_, _, out| {
			for i in 0..out.array.rows() {
				let (v, x) = out.array.row(i);
				file.write_all(&[u8::from(v)]).unwrap();
				file.write_all(&x.to_le_bytes()).unwrap();
			}
		});
		file.flush().unwrap();
	} else {
		check_answers(false, |_, _, _| {});
	}
	grid(false);
}

pub fn observe() {
	morsel_checks::observe_layouts();
	morsel_checks::observe_failures();
	morsel_checks::plants();
	morsel_checks::reset(50000);
	grid(true);
}

pub fn drain(
	scan: &mut Scan,
	input: &Inputs,
	p: &PreparedColumn,
	start: usize,
	n: usize,
	work: usize,
) -> usize {
	let out = scan
		.call::<false>(input, p, start, n, work, || false)
		.unwrap();
	black_box(&out.array);
	out.left
}

pub fn scan(input: &Inputs, p: &PreparedColumn, w: usize) -> usize {
	let mut scan = Scan::default();
	let mut work = input.layout.n + 17;
	for a in (0..input.layout.n).step_by(w) {
		work = drain(&mut scan, input, p, a, w.min(input.layout.n - a), work);
	}
	work
}

fn scaling() {
	const N: usize = 65536;
	for (s, shape) in SHAPES.iter().enumerate() {
		let plan = prepared(s);
		for mode in [0, 3] {
			for fragmented in [false, true] {
				let mut reference = None;
				for n in [N, 4 * N, 16 * N] {
					let input = Inputs::new(
						Layout {
							shape: s,
							n,
							fragmented,
							mode,
							values: 0,
							validity: 0,
						},
						true,
						&[],
					);
					let descriptors = Expected::capture(&input, 0, N).descriptors();
					let values = if shape.4 == ColumnType::Bool {
						N / 8
					} else {
						8 * N
					};
					let cap = descriptors
						+ values
						+ if mode == 0 { 0 } else { N / 8 }
						+ SCRATCH[s]
						+ ROW_BYTES[s]
						+ 1024;
					let one = || {
						black_box(drain(&mut Scan::default(), &input, &plan, 0, N, N));
					};
					one();
					let usage = counted(one);
					assert!(
						usage.peak <= cap
							&& usage.bytes <= cap
							&& usage.peak >= values + descriptors
					);
					assert_eq!(*reference.get_or_insert(usage), usage);
					let bitmap = (0..N)
						.map(|i| i % 7 != 0)
						.collect::<polars_arrow::bitmap::Bitmap>();
					let copy = counted(|| {
						let bytes = black_box(bitmap.as_slice().0).to_vec();
						one();
						black_box(&bytes);
					});
					assert!(copy.peak > cap && copy.bytes > cap);
					println!(
						"{}",
						json!({"scale":shape.0,"mask":mode,"fragmented":fragmented,"parent":n,"descriptors":descriptors,"ceiling":cap,"allocations":usage.calls,"bytes":usage.bytes,"peak":usage.peak,"planted_peak":copy.peak})
					);
				}
			}
		}
	}
}

pub fn count() {
	scaling();
	groups(|g, l| {
		let input = Inputs::new(l, true, &[]);
		let plan = prepared(l.shape);
		for (i, w) in GRID.into_iter().enumerate() {
			let expected = scan(&input, &plan, w);
			let total = counted(|| assert_eq!(scan(&input, &plan, w), expected));
			let mut scan = Scan::default();
			let mut work = TOTAL + 17;
			let mut sum = Usage::default();
			let mut records = Vec::new();
			for a in (0..TOTAL).step_by(w) {
				let n = w.min(TOTAL - a);
				let d = Expected::capture(&input, a, n).descriptors();
				let u = counted(|| work = drain(&mut scan, &input, &plan, a, n, work));
				sum.calls += u.calls;
				sum.bytes += u.bytes;
				sum.peak = sum.peak.max(u.peak);
				records.push([d, u.calls, u.bytes, u.peak]);
			}
			assert_eq!(work, expected);
			assert_eq!(sum, total);
			println!(
				"{}",
				json!({"id":4*g+i,"calls":records.len(),"allocations":total.calls,"bytes":total.bytes,"peak":total.peak,"descriptor_alloc_bytes_peak":records})
			);
		}
	});
}

fn pairs(input: &Inputs, plan: &PreparedColumn, a: usize, b: usize) -> Vec<(u64, u64)> {
	let left = scan(input, plan, a);
	assert_eq!(scan(input, plan, b), left);
	let arm = |w| {
		let start = Instant::now();
		let result: [usize; 4] = std::array::from_fn(|_| scan(input, plan, w));
		let ns = start.elapsed().as_nanos();
		assert_eq!(result, [left; 4]);
		u64::try_from(ns).unwrap()
	};
	(0..12)
		.map(|r| {
			if r % 2 == 0 {
				(arm(a), arm(b))
			} else {
				let y = arm(b);
				(arm(a), y)
			}
		})
		.collect()
}
pub fn wall() {
	use std::io::Write;
	let mut noise = [0.; 56];
	let mut sets = Vec::new();
	groups(|g, l| {
		let inputs = Inputs::new(l, true, &[]);
		let plan = prepared(l.shape);
		for (i, w) in GRID.into_iter().enumerate() {
			let id = g * 4 + i;
			let times = pairs(&inputs, &plan, w, w);
			noise[id] = radii(&times);
			println!("{}", json!({"aa":id,"radius":noise[id],"ns":times}));
		}
		sets.push((inputs, plan));
	});
	std::io::stdout().flush().unwrap();
	let ns_per_row = |x: u64| x as f64 / (4 * TOTAL) as f64;
	for (g, (input, plan)) in sets.iter().enumerate() {
		let mut baseline = Vec::new();
		for (i, w) in GRID.into_iter().enumerate().skip(1) {
			let id = 4 * g + i;
			let times = pairs(input, plan, TOTAL, w);
			baseline.extend(times.iter().map(|r| ns_per_row(r.0)));
			let bound = noise[4 * g].max(noise[id]).exp();
			let ratio = median(times.iter().map(|r| r.1 as f64 / r.0 as f64).collect());
			let point = median(times.iter().map(|r| ns_per_row(r.1)).collect());
			println!(
				"{}",
				json!({"id":id,"ns":times,"ns_row":point,"ratio":ratio,"band":[1./bound,bound]})
			);
		}
		println!("{}", json!({"id":4*g,"ns_row":median(baseline)}));
	}
}
