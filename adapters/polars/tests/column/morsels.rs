//! Borrowed Arrow range caller shared by the adapter controls and measurement builds.
use crate::rune;
use ColumnType::{Bool, F64, I64};
use polars_arrow::{
	array::{BooleanArray, PrimitiveArray},
	bitmap::Bitmap,
	datatypes::ArrowDataType,
};
use rune::execution::{
	column::*,
	execute::ExecutorLimits,
	frontend::{self, Program},
	heap::Limits,
};
use rune::{Context, Diagnostics, Hash, Source, Sources};
pub const SHAPES: [(&str, &str, ColumnType, usize, ColumnType); 6] = [
	(
		"pricing",
		"pub fn map(p,d,t) { p * (1.0 - d) * (1.0 + t) }",
		F64,
		3,
		F64,
	),
	("product", "pub fn map(p,d) { p * d }", F64, 2, F64),
	(
		"predicate",
		"pub fn map(d,q) { (d >= 0.05) & (d <= 0.07) & (q < 24.0) }",
		F64,
		2,
		Bool,
	),
	("checked", "pub fn map(x,y) { x * 2 + y }", I64, 2, I64),
	("add", "pub fn map(x,y) { x + y }", F64, 2, F64),
	("invert", "pub fn map(x) { !x }", Bool, 1, Bool),
];
pub fn compile(source: &str) -> Program {
	let mut ss = Sources::new();
	ss.insert(Source::memory(source).unwrap()).unwrap();
	frontend::compile(
		&mut ss,
		&Context::with_default_modules().unwrap(),
		&mut Diagnostics::new(),
		1,
	)
	.unwrap()
}
pub fn make(p: &Program, s: usize, bytes: usize) -> Result<PreparedColumn, ColumnRefusal> {
	let (_, _, ty, n, out) = SHAPES[s];
	PreparedColumn::prepare(
		p,
		p.function(Hash::type_hash(["map"])).unwrap(),
		&[ty; 3][..n],
		out,
		Limits {
			bytes,
			..Limits::default()
		},
	)
}
pub fn opt(work: usize) -> ColumnOptions {
	ColumnOptions {
		work,
		executor_limits: ExecutorLimits::default(),
		force_scalar: false,
	}
}

pub enum Owner {
	I8(PrimitiveArray<i8>),
	I16(PrimitiveArray<i16>),
	I32(PrimitiveArray<i32>),
	U8(PrimitiveArray<u8>),
	U16(PrimitiveArray<u16>),
	U32(PrimitiveArray<u32>),
	I(PrimitiveArray<i64>),
	F(PrimitiveArray<f64>),
	B(BooleanArray),
}

fn mask_ok(m: usize, k: usize, i: usize) -> bool {
	match m {
		0 | 1 => true,
		2 => false,
		3 => !(i + 3 * k).is_multiple_of(11) && (i + 5 * k) % 17 != 2,
		_ => unreachable!(),
	}
}
fn float(s: usize, k: usize, i: usize) -> f64 {
	let j = i % 31;
	if j == 29 {
		return f64::from_bits(0x7ff8_0000_0000_4321);
	}
	if j == 30 {
		return if k == 0 {
			f64::INFINITY
		} else {
			f64::NEG_INFINITY
		};
	}
	if j == 0 {
		return -0.0;
	}
	if s == 2 && k == 0 || s <= 1 && k == 1 {
		return [0.049, 0.05, 0.06, 0.07, 0.071][i % 5];
	}
	if s == 2 {
		return [23.0, 24.0, 25.0][i % 3];
	}
	if s == 0 && k == 2 {
		return (i % 8) as f64 / 128.0;
	}
	((i * 37 + k * 11) % 1021) as f64 / 8.0 - 64.0
}
#[allow(clippy::too_many_arguments)]
fn owner(
	s: usize,
	k: usize,
	start: usize,
	n: usize,
	v: usize,
	b: usize,
	m: usize,
	faults: &[(usize, usize)],
) -> Owner {
	let validity = (m != 0).then(|| {
		(0..b + n + 3)
			.map(|j| j < b || mask_ok(m, k, start + j - b))
			.collect::<Bitmap>()
			.sliced(b, n)
	});
	let data = |j: usize| start + j.saturating_sub(v);
	match SHAPES[s].2 {
		Bool => Owner::B(
			BooleanArray::try_new(
				ArrowDataType::Boolean,
				(0..v + n + 3)
					.map(|j| data(j) % 7 < 3)
					.collect::<Bitmap>()
					.sliced(v, n),
				validity,
			)
			.unwrap(),
		),
		I64 => {
			let x: Vec<_> = (0..v + n + 3)
				.map(|j| {
					let i = data(j);
					if !mask_ok(m, k, i) {
						return i64::MAX;
					}
					if let Some((_, pc)) = faults.iter().find(|(r, _)| *r == i) {
						return if *pc == 1 || k == 1 { i64::MAX } else { 1 };
					}
					((i * 13 + k * 17) % 257) as i64 - 128
				})
				.collect();
			let buffer = PrimitiveArray::from_vec(x)
				.values()
				.clone()
				.sliced(v..v + n);
			Owner::I(PrimitiveArray::try_new(ArrowDataType::Int64, buffer, validity).unwrap())
		}
		F64 => {
			let x: Vec<_> = (0..v + n + 3)
				.map(|j| {
					let i = data(j);
					if mask_ok(m, k, i) {
						float(s, k, i)
					} else {
						f64::from_bits(0x7ff8_0000_0000_dead)
					}
				})
				.collect();
			let buffer = PrimitiveArray::from_vec(x)
				.values()
				.clone()
				.sliced(v..v + n);
			Owner::F(PrimitiveArray::try_new(ArrowDataType::Float64, buffer, validity).unwrap())
		}
		_ => unreachable!("wide fixture"),
	}
}
fn cuts(n: usize, k: usize, fragment: bool) -> Vec<usize> {
	if !fragment {
		return vec![0, n];
	}
	let mut c = vec![0, 0];
	for x in [1, 7, 63, 64, 1023, 1024, 16383, 65535] {
		c.push(n.min(x + k * 3));
	}
	c.extend([n / 2, n / 2, n, n]);
	c.sort_unstable();
	c
}

pub const WIDTHS: [usize; 3] = [1024, 16384, 65536];
pub const SCRATCH: [usize; 6] = [16384, 0, 24576, 8192, 0, 0];
pub const ROW_BYTES: [usize; 6] = [0, 24, 0, 40, 24, 16];

#[derive(Clone, Copy, Debug)]
pub struct Layout {
	pub shape: usize,
	pub n: usize,
	pub fragmented: bool,
	pub mode: usize,
	pub values: usize,
	pub validity: usize,
}

pub fn layouts(mut visit: impl FnMut(Layout, usize)) {
	for shape in 0..SHAPES.len() {
		for w in WIDTHS {
			let mut lengths = vec![w - 1, w, w + 1, 2 * w + 17];
			if w == 1024 {
				lengths.extend([0, 1, 7, 8, 63, 64, 65]);
			}
			for n in lengths {
				for fragmented in [false, true] {
					for mode in 0..=4 {
						visit(
							Layout {
								shape,
								n,
								fragmented,
								mode,
								values: if mode == 0 { 0 } else { 3 },
								validity: 6,
							},
							w,
						);
					}
				}
			}
		}
		for values in 0..8 {
			for validity in 0..8 {
				for fragmented in [false, true] {
					visit(
						Layout {
							shape,
							n: 2057,
							fragmented,
							mode: 3,
							values,
							validity,
						},
						1024,
					)
				}
			}
		}
	}
}

impl Owner {
	pub fn rows(&self) -> usize {
		match self {
			Self::I8(a) => a.len(),
			Self::I16(a) => a.len(),
			Self::I32(a) => a.len(),
			Self::U8(a) => a.len(),
			Self::U16(a) => a.len(),
			Self::U32(a) => a.len(),
			Self::I(a) => a.len(),
			Self::F(a) => a.len(),
			Self::B(a) => a.len(),
		}
	}
	pub fn mask(&self) -> Option<&Bitmap> {
		match self {
			Self::I8(a) => a.validity(),
			Self::I16(a) => a.validity(),
			Self::I32(a) => a.validity(),
			Self::U8(a) => a.validity(),
			Self::U16(a) => a.validity(),
			Self::U32(a) => a.validity(),
			Self::I(a) => a.validity(),
			Self::F(a) => a.validity(),
			Self::B(a) => a.validity(),
		}
	}
	pub fn address(&self) -> (usize, usize) {
		match self {
			Self::I8(a) => (a.values().as_slice().as_ptr() as usize, 0),
			Self::I16(a) => (a.values().as_slice().as_ptr() as usize, 0),
			Self::I32(a) => (a.values().as_slice().as_ptr() as usize, 0),
			Self::U8(a) => (a.values().as_slice().as_ptr() as usize, 0),
			Self::U16(a) => (a.values().as_slice().as_ptr() as usize, 0),
			Self::U32(a) => (a.values().as_slice().as_ptr() as usize, 0),
			Self::I(a) => (a.values().as_slice().as_ptr() as usize, 0),
			Self::F(a) => (a.values().as_slice().as_ptr() as usize, 0),
			Self::B(a) => bitmap_address(a.values()),
		}
	}
	pub fn kind(&self) -> ColumnType {
		match self {
			Self::I8(_) => ColumnType::I8,
			Self::I16(_) => ColumnType::I16,
			Self::I32(_) => ColumnType::I32,
			Self::U8(_) => ColumnType::U8,
			Self::U16(_) => ColumnType::U16,
			Self::U32(_) => ColumnType::U32,
			Self::I(_) => I64,
			Self::F(_) => F64,
			Self::B(_) => Bool,
		}
	}
	fn chunk(&self, start: usize, n: usize) -> Result<ColumnChunk<'_>, ColumnRefusal> {
		let (values, validity) = self.parts(start, n)?;
		ColumnChunk::new(values, validity)
	}
	pub fn parts(
		&self,
		start: usize,
		n: usize,
	) -> Result<(ColumnSlice<'_>, Option<BitSlice<'_>>), ColumnRefusal> {
		let end = start
			.checked_add(n)
			.filter(|&e| e <= self.rows())
			.ok_or(ColumnRefusal::Bounds)?;
		let values = match self {
			Self::I8(a) => ColumnSlice::I8(&a.values().as_slice()[start..end]),
			Self::I16(a) => ColumnSlice::I16(&a.values().as_slice()[start..end]),
			Self::I32(a) => ColumnSlice::I32(&a.values().as_slice()[start..end]),
			Self::U8(a) => ColumnSlice::U8(&a.values().as_slice()[start..end]),
			Self::U16(a) => ColumnSlice::U16(&a.values().as_slice()[start..end]),
			Self::U32(a) => ColumnSlice::U32(&a.values().as_slice()[start..end]),
			Self::I(a) => ColumnSlice::I64(&a.values().as_slice()[start..end]),
			Self::F(a) => ColumnSlice::F64(&a.values().as_slice()[start..end]),
			Self::B(a) => ColumnSlice::Bool(bitmap_range(a.values(), start, n)?),
		};
		Ok((
			values,
			self.mask().map(|b| bitmap_range(b, start, n)).transpose()?,
		))
	}
	pub fn row(&self, i: usize) -> (bool, u64) {
		let valid = self.mask().is_none_or(|m| m.get_bit(i));
		let word = match self {
			Self::I8(a) => a.value(i) as u64,
			Self::I16(a) => a.value(i) as u64,
			Self::I32(a) => a.value(i) as u64,
			Self::U8(a) => a.value(i) as u64,
			Self::U16(a) => a.value(i) as u64,
			Self::U32(a) => a.value(i) as u64,
			Self::I(a) => a.value(i) as u64,
			Self::F(a) => canonical(a.value(i)),
			Self::B(a) => u64::from(a.value(i)),
		};
		if !valid {
			assert_eq!(word, 0)
		}
		(valid, word)
	}
}

fn canonical(x: f64) -> u64 {
	if x.is_nan() {
		0x7ff8_0000_0000_0000
	} else {
		x.to_bits()
	}
}
pub fn bitmap_address(b: &Bitmap) -> (usize, usize) {
	let (bytes, bit, _) = b.as_slice();
	(bytes.as_ptr() as usize, bit)
}
fn bitmap_range(b: &Bitmap, start: usize, n: usize) -> Result<BitSlice<'_>, ColumnRefusal> {
	let (bytes, offset, len) = b.as_slice();
	if start > len || n > len - start {
		return Err(ColumnRefusal::Bounds);
	}
	BitSlice::new(
		bytes,
		offset.checked_add(start).ok_or(ColumnRefusal::Bounds)?,
		n,
	)
}

pub struct Inputs {
	pub layout: Layout,
	pub types: Vec<ColumnType>,
	pub data: Vec<Vec<Owner>>,
}

impl Inputs {
	pub fn new(l: Layout, timing: bool, faults: &[(usize, usize)]) -> Self {
		let Layout {
			shape: s,
			n,
			fragmented,
			mode,
			values,
			validity,
		} = l;
		let data = (0..SHAPES[s].3)
			.map(|k| {
				let boundaries = if timing && fragmented {
					(0..n).step_by(4093 + 37 * k).chain([n]).collect()
				} else {
					cuts(n, k, fragmented)
				};
				boundaries
					.windows(2)
					.enumerate()
					.map(|(h, r)| {
						let m = if mode == 4 {
							if (h + k).is_multiple_of(3) { 0 } else { 3 }
						} else {
							mode
						};
						let (v, b) = if timing {
							if mode == 0 { (0, 0) } else { (3 + k, 5 + k) }
						} else {
							((values + 3 * k + h) % 8, (validity + 5 * k + 3 * h) % 8)
						};
						owner(s, k, r[0], r[1] - r[0], v, b, m, faults)
					})
					.collect()
			})
			.collect();
		let inputs = Self {
			layout: l,
			types: vec![SHAPES[s].2; SHAPES[s].3],
			data,
		};
		inputs.validate().unwrap();
		inputs
	}
	pub fn validate(&self) -> Result<(), ColumnRefusal> {
		let arity = self.types.len();
		if !(1..=3).contains(&arity) || self.data.len() != arity {
			return Err(ColumnRefusal::Type);
		}
		for (col, &kind) in self.data.iter().zip(&self.types) {
			let mut n = 0usize;
			for a in col {
				if a.kind() != kind {
					return Err(ColumnRefusal::Type);
				}
				n = n.checked_add(a.rows()).ok_or(ColumnRefusal::Bounds)?;
			}
			if n != self.layout.n {
				return Err(ColumnRefusal::Bounds);
			}
		}
		Ok(())
	}

	// Keep the original chunk layout (including empties) for the reference.
	pub fn whole(&self, plan: &PreparedColumn, work: usize) -> ColumnOutcome {
		let lists: Vec<Vec<_>> = self
			.data
			.iter()
			.map(|col| col.iter().map(|a| a.chunk(0, a.rows()).unwrap()).collect())
			.collect();
		let cols: Vec<_> = lists
			.iter()
			.zip(&self.types)
			.map(|(chunks, &ty)| Column::new(ty, chunks).unwrap())
			.collect();
		plan.execute(&cols, opt(work), || false)
	}
}

#[derive(Default, Clone, Copy)]
struct Position {
	index: usize,
	origin: usize,
}

#[derive(Default)]
pub struct Scan {
	positions: [Position; 3],
}

pub struct Output {
	pub array: Owner,
	pub left: usize,
	pub valid: usize,
	pub path: Path,
}
pub type Failure = (ColumnRefusal, Option<Fault>);

impl Scan {
	// Monotone starts. A copied position is committed only on success.
	pub fn call<const CHECK: bool>(
		&mut self,
		inputs: &Inputs,
		plan: &PreparedColumn,
		start: usize,
		n: usize,
		work: usize,
		cancel: impl FnMut() -> bool,
	) -> Result<Output, Failure> {
		let bounds = (ColumnRefusal::Bounds, None);
		let end = start
			.checked_add(n)
			.filter(|&e| e <= inputs.layout.n)
			.ok_or(bounds)?;
		let mut next = self.positions;
		let mut lists: [Vec<ColumnChunk>; 3] = std::array::from_fn(|_| Vec::new());
		if inputs.data.len() != inputs.types.len() || inputs.types.len() > 3 {
			return Err(bounds);
		}
		for ((col, pos), list) in inputs.data.iter().zip(&mut next).zip(&mut lists) {
			if start < pos.origin {
				return Err(bounds);
			}
			while let Some(a) = col.get(pos.index) {
				if a.rows() > start - pos.origin {
					break;
				}
				pos.origin += a.rows();
				pos.index += 1;
			}
			let mut stop = pos.index;
			let mut origin = pos.origin;
			let mut count = 0;
			while origin < end && n != 0 {
				let a = col.get(stop).ok_or(bounds)?;
				count += usize::from(a.rows() != 0);
				origin = origin.checked_add(a.rows()).ok_or(bounds)?;
				stop += 1;
			}
			list.reserve_exact(count);
			origin = pos.origin;
			for a in &col[pos.index..stop] {
				let lo = start.saturating_sub(origin);
				let hi = a.rows().min(end - origin);
				if hi > lo {
					list.push(a.chunk(lo, hi - lo).map_err(|e| (e, None))?);
				}
				origin += a.rows();
			}
		}
		let mut columns = [Column::new(I64, &[]).unwrap(); 3];
		for ((slot, list), &ty) in columns.iter_mut().zip(&lists).zip(&inputs.types) {
			*slot = Column::new(ty, list).map_err(|e| (e, None))?;
		}
		match plan.execute(&columns[..inputs.data.len()], opt(work), cancel) {
			ColumnOutcome::Complete(result) => {
				let out = transfer::<CHECK>(result);
				self.positions = next;
				Ok(out)
			}
			ColumnOutcome::Replay { reason, fault } => {
				let absolute = match fault {
					Some(f) => {
						assert_eq!(reason, ColumnRefusal::Arithmetic);
						assert!(f.row < n);
						Some(Fault {
							row: start.checked_add(f.row).ok_or(bounds)?,
							pc: f.pc,
						})
					}
					None => None,
				};
				Err((reason, absolute))
			}
		}
	}
}

fn padding(b: &[u8], n: usize) {
	assert_eq!(b.len(), n.div_ceil(8));
	if !n.is_multiple_of(8) {
		assert_eq!(b[n / 8] >> (n % 8), 0);
	}
}
pub type Buffers = ((usize, usize), Option<(usize, usize)>);
pub fn buffers(a: &Owner) -> Buffers {
	(a.address(), a.mask().map(bitmap_address))
}
pub fn addresses(r: &ColumnResult) -> Buffers {
	let p = match &r.values {
		ColumnValues::I64(v) => v.as_ptr() as usize,
		ColumnValues::F64(v) => v.as_ptr() as usize,
		ColumnValues::Bool(v) => {
			padding(v, r.len);
			v.as_ptr() as usize
		}
	};
	(
		(p, 0),
		r.validity.as_ref().map(|v| {
			padding(v, r.len);
			(v.as_ptr() as usize, 0)
		}),
	)
}

pub fn transfer<const CHECK: bool>(r: ColumnResult) -> Output {
	let before = CHECK.then(|| addresses(&r));
	let mask = r.validity.map(|m| Bitmap::try_new(m, r.len).unwrap());
	let a = match r.values {
		ColumnValues::I64(v) => {
			Owner::I(PrimitiveArray::try_new(ArrowDataType::Int64, v.into(), mask).unwrap())
		}
		ColumnValues::F64(v) => {
			Owner::F(PrimitiveArray::try_new(ArrowDataType::Float64, v.into(), mask).unwrap())
		}
		ColumnValues::Bool(v) => Owner::B(
			BooleanArray::try_new(
				ArrowDataType::Boolean,
				Bitmap::try_new(v, r.len).unwrap(),
				mask,
			)
			.unwrap(),
		),
	};
	if let Some(source_buffers) = before {
		assert_eq!(a.rows(), r.len);
		if r.len != 0 {
			assert_eq!(source_buffers, buffers(&a));
		}
	}
	Output {
		array: a,
		left: r.remaining_work,
		valid: r.valid_rows,
		path: r.path,
	}
}

pub fn prepared(s: usize) -> PreparedColumn {
	let plan = make(&compile(SHAPES[s].1), s, usize::MAX).unwrap();
	assert_eq!(plan.row_charge(), 1);
	plan
}

pub fn reference(input: &Inputs, p: &PreparedColumn) -> Output {
	let ColumnOutcome::Complete(r) = input.whole(p, input.layout.n + 17) else {
		panic!("whole replay")
	};
	transfer::<true>(r)
}

pub fn compare(part: &Output, whole: &Output, origin: usize, n: usize, work: usize) {
	assert_eq!(part.array.rows(), n);
	let mut valid = 0;
	for i in 0..n {
		let row = part.array.row(i);
		assert_eq!(row, whole.array.row(origin + i));
		valid += usize::from(row.0);
	}
	assert_eq!((part.valid, part.left), (valid, work - valid));
}

pub fn expected(s: usize, i: usize, masked: bool) -> (bool, u64) {
	if masked && (0..SHAPES[s].3).any(|k| !mask_ok(3, k, i)) {
		return (false, 0);
	}
	let v = |k| float(s, k, i);
	let word = match s {
		0 => canonical(v(0) * (1. - v(1)) * (1. + v(2))),
		1 => canonical(v(0) * v(1)),
		2 => u64::from((0.05..=0.07).contains(&v(0)) && v(1) < 24.),
		3 => (2 * ((i * 13 % 257) as i64 - 128) + ((i * 13 + 17) % 257) as i64 - 128) as u64,
		4 => canonical(v(0) + v(1)),
		5 => u64::from(i % 7 >= 3),
		_ => unreachable!(),
	};
	(true, word)
}

pub fn check_answers(concurrent: bool, mut visit: impl FnMut(usize, usize, &Output)) {
	let plans = std::array::from_fn::<_, 6, _>(prepared);
	let mut index = 0;
	layouts(|l, width| {
		let input = Inputs::new(l, false, &[]);
		let plan = &plans[l.shape];
		let whole = reference(&input, plan);
		let n = l.n;
		let run = |lo: usize, hi: usize, extra: usize, step: usize| {
			let mut scan = Scan::default();
			let mut work = hi - lo + extra;
			for a in (lo..hi).step_by(step) {
				let size = (hi - a).min(step);
				let out = scan
					.call::<true>(&input, plan, a, size, work, || false)
					.unwrap();
				compare(&out, &whole, a, size, work);
				work = out.left;
			}
			hi - lo + extra - work
		};
		if concurrent {
			let boundary = if n > width {
				n.div_ceil(width).div_ceil(2) * width
			} else {
				n / 2
			};
			let barrier = std::sync::Barrier::new(2);
			let debit = std::thread::scope(|scope| {
				let peer = scope.spawn(|| {
					barrier.wait();
					run(boundary, n, 0, width)
				});
				barrier.wait();
				let first = run(0, boundary, 17, width);
				first + peer.join().unwrap()
			});
			assert_eq!(debit, whole.valid);
			if n < 2 {
				std::thread::scope(|scope| {
					let peer = scope.spawn(|| {
						barrier.wait();
						Scan::default()
							.call::<true>(&input, plan, 0, n, n, || false)
							.unwrap()
					});
					barrier.wait();
					let out = Scan::default()
						.call::<true>(&input, plan, 0, n, n + 17, || false)
						.unwrap();
					compare(&out, &whole, 0, n, n + 17);
					compare(&peer.join().unwrap(), &whole, 0, n, n);
				});
			}
		} else {
			let mut work = n + 17;
			let mut scan = Scan::default();
			for start in (0..n.max(1)).step_by(width) {
				let size = (n - start).min(width);
				let part = scan
					.call::<true>(&input, plan, start, size, work, || false)
					.unwrap();
				compare(&part, &whole, start, size, work);
				visit(index, start, &part);
				work = part.left;
			}
			assert_eq!(work, whole.left);
			let empty = scan
				.call::<true>(&input, plan, n, 0, work, || false)
				.unwrap();
			compare(&empty, &whole, n, 0, work);
			if n > 1 {
				let cut = 5.min(n - 1);
				assert_eq!(run(0, cut, 17, width) + run(cut, n, 0, width), whole.valid);
			}
		}
		index += 1;
	});
	assert_eq!(index, 1908);
}

#[test]
fn borrowed_ranges_match_whole() {
	let source = SHAPES[2].1.replace('&', "&&");
	assert_eq!(
		make(&compile(&source), 2, usize::MAX).unwrap_err(),
		ColumnRefusal::Unsupported
	);
	check_answers(false, |_, _, _| {});
}
#[test]
fn shared_plan_preserves_work() {
	fn shared<T: Send + Sync>() {}
	shared::<PreparedColumn>();
	check_answers(true, |_, _, _| {});
}

fn refusal(result: Result<Output, Failure>) -> Failure {
	match result {
		Err(e) => e,
		Ok(_) => panic!("unexpected publication"),
	}
}

pub fn check_failures(mut phase: impl FnMut(usize)) {
	use ColumnRefusal::*;
	let plan = prepared(3);
	let mut l = Layout {
		shape: 3,
		n: 0,
		fragmented: false,
		mode: 0,
		values: 3,
		validity: 4,
	};
	for w in WIDTHS {
		let n = 2 * w + 17;
		l.n = n;
		for f in [false, true] {
			l.fragmented = f;
			for (work, bad, faults) in [
				(n, 0, &[(w - 1, 2), (w, 1)][..]),
				(n, 1, &[(w + 1, 1), (2 * w, 2)]),
				(w, 0, &[(w - 1, 2), (w, 1)]),
				(w - 1, 0, &[]),
				(2 * w - 1, 1, &[]),
				(n - 1, 2, &[]),
			] {
				let input = Inputs::new(l, false, faults);
				let fault = faults.first().map(|&(row, pc)| Fault { row, pc });
				let ColumnOutcome::Replay {
					reason,
					fault: whole,
				} = input.whole(&plan, work)
				else {
					panic!("expected whole refusal")
				};
				assert_eq!(
					(reason, whole),
					if work < n {
						(Fuel, None)
					} else {
						(Arithmetic, fault)
					}
				);
				let mut scan = Scan::default();
				let mut left = work;
				let mut published = 0;
				for part in 0..=bad {
					let start = part * w;
					let len = w.min(n - start);
					let result = scan.call::<true>(&input, &plan, start, len, left, || false);
					if part == bad {
						assert_eq!(
							refusal(result),
							(if fault.is_some() { Arithmetic } else { Fuel }, fault)
						);
						break;
					}
					let out = result.unwrap();
					assert_eq!((out.valid, out.left), (len, left - len));
					for i in 0..len {
						assert_eq!(out.array.row(i), expected(3, start + i, false));
					}
					published += out.array.rows();
					left = out.left;
				}
				assert_eq!((published, left), (bad * w, work - bad * w));
			}
		}
	}
	l = Layout {
		n: 2049,
		fragmented: false,
		mode: 3,
		validity: 5,
		..l
	};
	let input = Inputs::new(l, false, &[]);
	for stop in [3, 6] {
		let mut calls = 0;
		let got = Scan::default().call::<true>(&input, &plan, 0, l.n, l.n, || {
			calls += 1;
			if calls == stop {
				phase(stop);
				true
			} else {
				false
			}
		});
		assert_eq!(refusal(got), (Canceled, None));
		assert_eq!(calls, stop);
	}
	let five = Inputs::new(
		Layout {
			shape: 5,
			n: 5,
			values: 0,
			validity: 0,
			mode: 0,
			..l
		},
		false,
		&[],
	);
	let invert = prepared(5);
	let mut scan = Scan::default();
	let previous = scan
		.call::<true>(&five, &invert, 0, 5, 9, || false)
		.unwrap();
	for (a, n) in [(4, 2), (6, 0), (usize::MAX, 1)] {
		assert_eq!(
			refusal(scan.call::<true>(&five, &invert, a, n, previous.left, || false)),
			(Bounds, None)
		);
	}
	assert_eq!(previous.left, 4);
	assert_eq!(
		scan.call::<true>(&five, &invert, 5, 0, 4, || false)
			.unwrap()
			.left,
		4
	);
	assert_eq!(BitSlice::new(&[0], usize::MAX, 2).unwrap_err(), Bounds);
	assert_eq!(
		ColumnChunk::new(
			ColumnSlice::I64(&[0; 5]),
			Some(BitSlice::new(&[0], 0, 4).unwrap())
		)
		.unwrap_err(),
		Bounds
	);
	let mut wrong = Inputs::new(Layout { n: 5, ..l }, false, &[]);
	wrong.data[1].push(Owner::I(PrimitiveArray::from_vec(vec![1])));
	assert_eq!(wrong.validate(), Err(Bounds));
	wrong.data[1].pop();
	wrong.data[1].push(Owner::F(PrimitiveArray::from_vec(vec![])));
	assert_eq!(wrong.validate(), Err(Type));
}

#[test]
fn rejected_ranges_keep_prior_commits() {
	check_failures(|_| {});
}

pub fn check_limits() {
	use ColumnRefusal::Memory;
	for (s, (_, source, _, _, output)) in SHAPES.iter().enumerate() {
		let program = compile(source);
		let prep = [1120, 440, 1008, 616, 440, 352][s];
		let retained = [848, 344, 736, 456, 344, 288][s];
		let prepare = |bytes| make(&program, s, bytes);
		assert_eq!(prepare(prep - 1).unwrap_err(), Memory);
		assert_eq!(prepare(prep).unwrap().retained_bytes(), retained);
		for n in [0usize, 1, 1025, 65536] {
			for fragmented in [false, true] {
				for mode in [0, 3] {
					let input = Inputs::new(
						Layout {
							shape: s,
							n,
							fragmented,
							mode,
							values: 0,
							validity: 3,
						},
						false,
						&[],
					);
					let bytes = retained + 200 + if mode == 0 { 0 } else { n.div_ceil(8) };
					let minimum = bytes
						+ SCRATCH[s]
						+ ROW_BYTES[s]
						+ if *output == Bool {
							n.div_ceil(8)
						} else {
							8 * n
						};
					for limit in [prep, minimum - 1] {
						assert!(matches!(
							input.whole(&prepare(limit).unwrap(), n),
							ColumnOutcome::Replay {
								reason: Memory,
								fault: None
							}
						));
					}
					let ColumnOutcome::Complete(result) =
						input.whole(&prepare(minimum).unwrap(), n)
					else {
						panic!("refused at {minimum}")
					};
					assert_eq!(result.len, n);
					assert_eq!(result.valid_rows + result.remaining_work, n);
				}
			}
		}
	}
}
#[test]
fn prepared_memory_boundaries() {
	check_limits();
	crate::morsel_checks::offline(
		std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../..")
			.as_path(),
	);
}
