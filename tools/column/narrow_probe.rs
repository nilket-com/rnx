//! Matched integer and mixed predicate scans over original Arrow allocations.
use crate::{
	morsel_checks::Expected,
	morsel_probe::{counted, drain, scan},
	morsels::*,
	rune::{
		Hash,
		execution::{column::*, heap::Limits},
	},
};
use ColumnType::*;
use polars_arrow::{array::PrimitiveArray, bitmap::Bitmap};
use serde_json::json;
use std::{hint::black_box, time::Instant};

pub const KINDS: [ColumnType; 6] = [I8, I16, I32, U8, U16, U32];
pub fn integers(ty: ColumnType, raw: impl Iterator<Item = i64>, mask: Option<Bitmap>) -> Owner {
	macro_rules! convert {
		($t:ty,$tag:ident) => {
			Owner::$tag(
				PrimitiveArray::from_vec(raw.map(|v| <$t>::try_from(v).unwrap()).collect())
					.with_validity(mask),
			)
		};
	}
	match ty {
		I8 => convert!(i8, I8),
		I16 => convert!(i16, I16),
		I32 => convert!(i32, I32),
		U8 => convert!(u8, U8),
		U16 => convert!(u16, U16),
		U32 => convert!(u32, U32),
		I64 => convert!(i64, I),
		_ => unreachable!(),
	}
}
pub fn range(ty: ColumnType) -> (i64, i64) {
	match ty {
		I8 => (-128, 127),
		I16 => (-32768, 32767),
		I32 => (i32::MIN.into(), i32::MAX.into()),
		U8 => (0, 255),
		U16 => (0, 65535),
		U32 => (0, u32::MAX.into()),
		_ => unreachable!(),
	}
}
fn number(ty: ColumnType, i: usize, k: usize) -> i64 {
	let (lo, hi) = range(ty);
	(i as i64 * [2654435761, 2246822519][k] + k as i64 * 7919).rem_euclid(hi - lo + 1) + lo
}
fn discount(i: usize) -> f64 {
	[0.049, 0.05, 0.06, 0.07, 0.071][i % 5]
}
fn quantity(ty: ColumnType, i: usize) -> i64 {
	[23, 24, 25, range(ty).0, range(ty).1, 0, 1][i % 7]
}

const N: usize = 1048593;
const TILES: [usize; 3] = [N, 16384, 65536];
const GROUPS: [(ColumnType, bool); 4] = [(I16, false), (I32, false), (I32, true), (U8, false)];
pub fn fixture(
	ty: ColumnType,
	predicate: bool,
	wide: bool,
	split: bool,
	mask: bool,
	n: usize,
) -> (Inputs, PreparedColumn) {
	let physical = if wide { I64 } else { ty };
	let types = vec![if predicate { F64 } else { physical }, physical];
	let layout = Layout {
		shape: if !wide {
			6
		} else if predicate {
			2
		} else {
			3
		},
		n,
		fragmented: split,
		mode: usize::from(mask) * 3,
		values: 0,
		validity: 0,
	};
	let data = types
		.iter()
		.enumerate()
		.map(|(k, &kind)| {
			let size = if split { 4093 + 37 * k } else { n.max(1) };
			(0..n.max(1))
				.step_by(size)
				.map(|a| {
					let rows = a..n.min(a + size);
					let validity = mask.then(|| {
						rows.clone()
							.map(|i| !(i + 3 * k).is_multiple_of(11))
							.collect::<Bitmap>()
					});
					if kind == F64 {
						Owner::F(
							PrimitiveArray::from_vec(rows.map(discount).collect())
								.with_validity(validity),
						)
					} else {
						integers(
							kind,
							rows.map(|i| {
								if predicate {
									quantity(ty, i)
								} else {
									number(ty, i, k)
								}
							}),
							validity,
						)
					}
				})
				.collect()
		})
		.collect();
	let inputs = Inputs {
		layout,
		types,
		data,
	};
	inputs.validate().unwrap();
	let program = compile(if predicate {
		"pub fn map(d,q) { (d >= 0.05) & (d <= 0.07) & (q < 24) }"
	} else {
		SHAPES[3].1
	});
	let plan = PreparedColumn::prepare(
		&program,
		program.function(Hash::type_hash(["map"])).unwrap(),
		&inputs.types,
		if predicate { Bool } else { I64 },
		Limits::default(),
	)
	.unwrap();
	assert_eq!(plan.row_charge(), 1);
	(inputs, plan)
}

pub fn offline() {
	use crate::morsel_checks::stride;
	for (ty, width) in KINDS.into_iter().zip([1, 2, 4, 1, 2, 4]) {
		assert_eq!(stride(ty), width);
		let (input, p) = fixture(ty, false, false, true, true, 129);
		let out = reference(&input, &p);
		for i in 0..129 {
			let live = i % 11 != 0 && (i + 3) % 11 != 0;
			assert_eq!(
				out.array.row(i),
				(
					live,
					if live {
						(2 * number(ty, i, 0) + number(ty, i, 1)) as u64
					} else {
						0
					}
				)
			)
		}
		crate::morsel_checks::address_controls(&input, &out);
	}
}

fn grid(mut run: impl FnMut(usize, usize, &Inputs, &PreparedColumn, &Inputs, &PreparedColumn)) {
	for (g, (ty, pred)) in GROUPS.into_iter().enumerate() {
		for split in [false, true] {
			let (a, pa) = fixture(ty, pred, true, split, false, N);
			let (b, pb) = fixture(ty, pred, false, split, false, N);
			for (j, w) in TILES.into_iter().enumerate() {
				run(6 * g + 3 * usize::from(split) + j, w, &a, &pa, &b, &pb)
			}
		}
	}
}
fn check_fault(ty: ColumnType) {
	let (mut x, _) = fixture(ty, false, false, false, true, 16);
	// Row 0 has a poison payload under null. Row 7 is the first live overflow.
	x.types[1] = I64;
	x.data[0][0] = integers(
		ty,
		(0..16).map(|_| 1),
		Some((0..16).map(|i| i != 0 && i != 3).collect()),
	);
	x.data[1][0] = integers(
		I64,
		(0..16).map(|i| if i == 0 || i == 7 { i64::MAX } else { 0 }),
		None,
	);
	let program = compile("pub fn map(x,y) { x + y }");
	let plan = PreparedColumn::prepare(
		&program,
		program.function(Hash::type_hash(["map"])).unwrap(),
		&x.types,
		I64,
		Limits::default(),
	)
	.unwrap();
	let expected = Expected::capture(&x, 0, 16);
	expected.begin();
	let Err((ColumnRefusal::Arithmetic, Some(f))) =
		Scan::default().call::<true>(&x, &plan, 0, 16, 33, || false)
	else {
		panic!("expected arithmetic refusal")
	};
	assert_eq!(f.row, 7);
	expected.check_rechecks(&[1, 2, 4, 5, 6, 7]);
}

pub fn observe() {
	use std::io::Write;
	for ty in KINDS {
		check_fault(ty);
	}
	let mut dump = std::env::args_os()
		.nth(2)
		.map(|path| std::io::BufWriter::new(std::fs::File::create_new(path).unwrap()));
	grid(|id, w, a, pa, b, pb| {
		let (ty, pred) = GROUPS[id / 6];
		for (role, x, p) in [("A", a, pa), ("B", b, pb)] {
			let mut scanner = Scan::default();
			let mut work = N + 17;
			for start in (0..N).step_by(w) {
				let n = w.min(N - start);
				let expected = Expected::capture(x, start, n);
				expected.begin();
				let out = scanner
					.call::<true>(x, p, start, n, work, || false)
					.unwrap();
				expected.verify(&out).unwrap();
				if w == N
					&& let Some(f) = dump.as_mut()
				{
					for col in &x.data {
						for owner in col {
							for i in 0..owner.rows() {
								f.write_all(&owner.row(i).1.to_le_bytes()).unwrap();
							}
						}
					}
					for j in 0..n {
						let word = out.array.row(j).1.to_le_bytes();
						f.write_all(&word[..if pred { 1 } else { 8 }]).unwrap();
					}
				}
				assert_eq!((out.left, out.valid), (work - n, n));
				work = out.left;
				for j in 0..n {
					let i = start + j;
					let v = if pred {
						u64::from((0.05..=0.07).contains(&discount(i)) && quantity(ty, i) < 24)
					} else {
						(number(ty, i, 0) * 2 + number(ty, i, 1)) as u64
					};
					assert_eq!(out.array.row(j), (true, v));
				}
				println!(
					"{}",
					json!({"id":id,"role":role,"driver":expected.driver(),"path":format!("{:?}",out.path),"start":start,"n":n,"left":work})
				);
			}
		}
	});
	if let Some(f) = dump.as_mut() {
		f.flush().unwrap();
	}
	for ty in KINDS {
		for mask in [false, true] {
			let (x, p) = fixture(ty, false, false, true, mask, 65536);
			let e = Expected::capture(&x, 0, 65536);
			e.begin();
			let o = Scan::default()
				.call::<true>(&x, &p, 0, 65536, 65553, || false)
				.unwrap();
			e.verify(&o).unwrap();
		}
	}
}
pub fn count() {
	const BLOCK: usize = 65536;
	for ty in KINDS {
		for mask in [false, true] {
			for split in [false, true] {
				let mut baseline = None;
				for n in [BLOCK, 4 * BLOCK, 16 * BLOCK] {
					let (x, p) = fixture(ty, false, false, split, mask, n);
					let desc = Expected::capture(&x, 0, BLOCK).descriptors();
					let cap = desc + 8 * BLOCK + usize::from(mask) * BLOCK / 8 + 8192 + 40 + 1024;
					let one = || {
						black_box(drain(&mut Scan::default(), &x, &p, 0, BLOCK, BLOCK));
					};
					one();
					let u = counted(one);
					assert!(u.peak <= cap && u.peak >= desc + 8 * BLOCK);
					assert_eq!(*baseline.get_or_insert(u), u);
					let plant = counted(|| {
						let v = black_box(vec![0i64; BLOCK]);
						one();
						black_box(&v);
					});
					assert!(plant.peak > cap);
					println!(
						"{}",
						json!({"scale":format!("{ty:?}"),"mask":mask,"split":split,"total":n,"peak":u.peak,"cap":cap,"planted":plant.peak,"allocations":u.calls,"bytes":u.bytes})
					);
				}
			}
		}
	}
	grid(|id, w, a, pa, b, pb| {
		for (role, x, p) in [("A", a, pa), ("B", b, pb)] {
			let u = counted(|| assert_eq!(scan(x, p, w), 17));
			println!(
				"{}",
				json!({"id":id,"role":role,"peak":u.peak,"allocations":u.calls,"bytes":u.bytes})
			);
		}
	});
}
pub fn wall() {
	let mut bands = [0.0f64; 24];
	for calibration in [true, false] {
		grid(|id, w, a, pa, b, pb| {
			let arms = [(a, pa), (b, pb)];
			for (name, indices) in [("AA", [0, 0]), ("BB", [1, 1]), ("AB", [0, 1])] {
				if calibration == (name == "AB") {
					continue;
				}
				let run = |k: usize| {
					let (x, p) = arms[indices[k]];
					assert_eq!(scan(x, p, w), 17)
				};
				run(0);
				run(1);
				let mut pairs = Vec::new();
				for i in 0..12 {
					let mut t = [0; 2];
					for k in [i % 2, 1 - i % 2] {
						let start = Instant::now();
						for _ in 0..4 {
							run(k)
						}
						t[k] = u64::try_from(start.elapsed().as_nanos()).unwrap();
					}
					pairs.push((t[0], t[1]));
				}
				let r = crate::measurement::radii(&pairs);
				if calibration {
					bands[id] = bands[id].max(r)
				}
				println!(
					"{}",
					json!({"id":id,"block":name,"pairs":pairs,"radius":r,"band":bands[id]})
				);
			}
		});
	}
}
