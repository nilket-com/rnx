//! Independent observations of Arrow owner spans and the consuming driver.
use crate::{morsels::*, rune::execution::column::*};
use std::{cell::RefCell, path::Path as FsPath};

pub type Event = (&'static str, usize, usize, usize, usize, usize);
thread_local! {static EVENTS:RefCell<Vec<Event>>=const{RefCell::new(Vec::new())};}
pub fn receive(event: Event) {
	EVENTS.with_borrow_mut(|events| {
		assert!(events.len() < events.capacity(), "observer overflow");
		events.push(event)
	});
}
pub fn reset(cap: usize) {
	EVENTS.with_borrow_mut(|events| {
		events.clear();
		events.reserve(cap);
	});
}

#[derive(Clone, Copy, Debug)]
struct Span {
	input: usize,
	start: usize,
	n: usize,
	stride: usize,
	address: (usize, usize),
	mask: Option<(usize, usize)>,
}
fn advance((p, b): (usize, usize), i: usize, stride: usize) -> (usize, usize) {
	if stride == 0 {
		let k = b.checked_add(i).unwrap();
		(p.checked_add(k / 8).unwrap(), k % 8)
	} else {
		(p.checked_add(i.checked_mul(stride).unwrap()).unwrap(), 0)
	}
}

pub fn stride(ty: ColumnType) -> usize {
	use ColumnType::*;
	match ty {
		Bool => 0,
		I8 | U8 => 1,
		I16 | U16 => 2,
		I32 | U32 => 4,
		I64 | F64 => 8,
	}
}
pub struct Expected {
	spans: Vec<Span>,
	shape: usize,
	n: usize,
}
impl Expected {
	pub fn capture(input: &Inputs, start: usize, n: usize) -> Self {
		let mut spans = Vec::new();
		for (i, col) in input.data.iter().enumerate() {
			let mut origin = 0;
			for a in col {
				let end = origin + a.rows();
				let lo = start.max(origin);
				let hi = end.min(start + n);
				if lo < hi {
					let stride = self::stride(a.kind());
					spans.push(Span {
						input: i,
						start: lo - start,
						n: hi - lo,
						stride,
						address: advance(a.address(), lo - origin, stride),
						mask: a.mask().map(|m| advance(bitmap_address(m), lo - origin, 0)),
					});
				}
				origin = end;
			}
		}
		Self {
			spans,
			shape: input.layout.shape,
			n,
		}
	}
	pub fn descriptors(&self) -> usize {
		self.spans.len() * size_of::<ColumnChunk>()
	}
	pub fn driver(&self) -> &'static str {
		let masked = self.spans.iter().any(|s| s.mask.is_some());
		match self.shape {
			6 if masked => "run_masked/generic",
			6 => "zipper/generic",
			0 => "f64_plan",
			2 => "predicate",
			5 if masked => "run_masked/BoolNot",
			5 if self.spans.iter().all(|s| {
				s.address.1 == 0 && (s.n.is_multiple_of(8) || s.start + s.n == self.n)
			}) =>
			{
				"packed_not"
			}
			5 => "zipper/BoolNot",
			3 if masked => "run_masked/Fused",
			_ if masked => "masked_float",
			_ if self.spans.len() == SHAPES[self.shape].3 && self.n != 0 => "run_flat",
			_ => "zipper/fast",
		}
	}
	pub fn begin(&self) {
		reset(
			if self.shape == 6 { 4 * self.n } else { 0 }
				+ 32
				+ 12 * self.spans.len()
				+ 8 * self.n.div_ceil(64)
				+ self.n.min(1024) * 3,
		);
	}
	pub fn check_rechecks(&self, rows: &[usize]) {
		let mut required = Vec::new();
		for &j in rows {
			for span in &self.spans {
				let (p, b) = advance(span.address, j, span.stride);
				required.push(("recheck", span.input, j, p, b, 1));
			}
			let s = self.spans[0];
			let (p, b) = advance(s.address, j, s.stride);
			required.push(("load", 0, j, p, b, 1));
		}
		EVENTS.with_borrow(|events| {
			let first = events.iter().position(|e| e.0 == "recheck").unwrap();
			let valid = |observed: &[Event]| {
				observed
					.iter()
					.filter(|e| matches!(e.0, "load" | "recheck"))
					.eq(&required)
			};
			let witnessed = &events[first..];
			assert!(valid(witnessed), "{witnessed:?}");
			for tag in ["recheck", "load"] {
				let mut missing = witnessed.to_vec();
				missing.remove(missing.iter().position(|e| e.0 == tag).unwrap());
				assert!(!valid(&missing));
			}
		});
	}
	pub fn verify(&self, out: &Output) -> Result<(usize, usize), &'static str> {
		EVENTS.with_borrow(|events| self.check(out, events))
	}
	fn check(&self, out: &Output, events: &[Event]) -> Result<(usize, usize), &'static str> {
		let driver = self.driver();
		let mut desc = vec![(false, false); self.spans.len()];
		// Each source block must feed its own fixed slot before any driver
		// consumes it. Track logical rows independently of the reused address.
		let mut slots = [None::<(usize, usize, usize)>; 3];
		let mut loads = vec![0usize; self.spans.len()];
		let mut coverage = vec![(0, 0); self.spans.len()];
		let (mut entry, mut hits, mut bytes, mut generic) = (0, 0, 0, 0);
		for &(tag, input, row, addr, bit, n) in events {
			match tag {
				"load" => {
					let idx = self
						.spans
						.iter()
						.position(|s| {
							s.stride > 0
								&& s.stride < 8
								&& addr >= s.address.0
								&& addr < s.address.0 + s.n * s.stride
						})
						.ok_or("foreign load")?;
					let s = self.spans[idx];
					if n != 1
						|| bit != 0
						|| addr != s.address.0 + row * s.stride
						|| row < loads[idx]
						|| (loads[idx]..row).any(|j| out.array.row(s.start + j).0)
					{
						return Err("load offset");
					}
					loads[idx] = row + 1;
					continue;
				}
				"entry" => {
					entry += 1;
					continue;
				}
				"intersect" => continue,
				d if d == driver => {
					hits += 1;
					continue;
				}
				"widen" | "descriptor" | "validity" | "mask" | "read" | "byte" | "generic"
				| "tail" => {}
				_ => return Err("driver"),
			}
			let idx = self
				.spans
				.partition_point(|s| (s.input, s.start + s.n) <= (input, row));
			let s = self.spans.get(idx).ok_or("missing span")?;
			if n == 0 || input != s.input || row < s.start || row + n > s.start + s.n {
				return Err("extent");
			}
			let mask = matches!(tag, "mask" | "validity");
			let base = if mask {
				s.mask.ok_or("unexpected mask")?
			} else {
				s.address
			};
			if tag == "widen" {
				// bit carries the destination address for this event only.
				let local = row - s.start;
				if !matches!(s.stride, 1 | 2 | 4)
					|| !desc[idx].0
					|| local != loads[idx]
					|| n > 1024
					|| addr != s.address.0 + local * s.stride
					|| bit == 0
					|| !bit.is_multiple_of(8)
					|| bit.checked_add(8192).is_none()
					|| slots.iter().enumerate().any(|(k, slot)| {
						slot.is_some_and(|(p, _, _)| {
							if k == input {
								p != bit
							} else {
								p.abs_diff(bit) < 8192
							}
						})
					}) {
					return Err("widening load");
				}
				slots[input] = Some((bit, row, n));
				loads[idx] += n;
				continue;
			}
			let expected = if matches!(tag, "read" | "generic") && matches!(s.stride, 1 | 2 | 4) {
				let (ptr, first, len) = slots[input].ok_or("missing conversion")?;
				if row < first || row + n > first + len {
					return Err("stale slot");
				}
				advance((ptr, 0), row - first, 8)
			} else {
				advance(base, row - s.start, if mask { 0 } else { s.stride })
			};
			if (addr, bit) != expected {
				return Err("address");
			}
			let (value_seen, mask_seen) = &mut desc[idx];
			if tag == "descriptor" || tag == "validity" {
				let flag = if mask { mask_seen } else { value_seen };
				if *flag || n != s.n {
					return Err("descriptor");
				}
				*flag = true;
				continue;
			}
			if !*value_seen || mask && !*mask_seen {
				return Err("entry order");
			}
			bytes += usize::from(tag == "byte");
			generic += usize::from(tag == "generic");
			let cursor = if mask {
				&mut coverage[idx].1
			} else {
				&mut coverage[idx].0
			};
			let local = row - s.start;
			if local > *cursor && (mask || (s.start + *cursor..row).any(|i| out.array.row(i).0)) {
				return Err("read gap");
			}
			*cursor = (*cursor).max(local + n);
		}
		if entry != 1 || hits != 1 {
			return Err("dispatch");
		}
		for (i, s) in self.spans.iter().enumerate() {
			if desc[i] != (true, s.mask.is_some())
				|| coverage[i].1 != if s.mask.is_some() { s.n } else { 0 }
			{
				return Err("descriptor coverage");
			}
			if (s.start + coverage[i].0..s.start + s.n).any(|r| out.array.row(r).0) {
				return Err("value coverage");
			}
			if s.stride > 0 && s.stride < 8 && (loads[i]..s.n).any(|j| out.array.row(s.start + j).0)
			{
				return Err("missing typed read");
			}
			let extent = |p: (usize, usize), bits: usize, len: usize| {
				if bits == 0 {
					(p.1 + len).div_ceil(8)
				} else {
					bits * len
				}
			};
			for (p, bits) in [(Some(s.address), s.stride), (s.mask, 0)] {
				if let Some(p) = p {
					for (q, qbits) in [
						(Some(out.array.address()), stride(out.array.kind())),
						(out.array.mask().map(bitmap_address), 0),
					] {
						if let Some(q) = q
							&& p.0 < q.0 + extent(q, qbits, self.n)
							&& q.0 < p.0 + extent(p, bits, s.n)
						{
							return Err("alias");
						}
					}
				}
			}
		}
		Ok((bytes, generic))
	}
}

pub fn observe_layouts() {
	let plans = std::array::from_fn::<_, 6, _>(prepared);
	layouts(|layout, w| {
		let inputs = Inputs::new(layout, false, &[]);
		let p = &plans[layout.shape];
		let mut scan = Scan::default();
		let mut work = layout.n + 17;
		for a in (0..layout.n.max(1)).step_by(w) {
			let n = w.min(layout.n - a);
			let expected = Expected::capture(&inputs, a, n);
			expected.begin();
			let result = scan.call::<true>(&inputs, p, a, n, work, || false).unwrap();
			expected
				.verify(&result)
				.unwrap_or_else(|e| panic!("{layout:?} at {a} {e}"));
			work = result.left;
		}
	});
}

pub fn observe_failures() {
	reset(200000);
	check_failures(|stop| {
		EVENTS.with_borrow(|events| {
			let last = events.iter().rposition(|e| e.0 == "entry").unwrap();
			let tags = &events[last..];
			assert!(tags.iter().any(|e| e.0 == "intersect"));
			assert!(tags.iter().any(|e| e.0 == "mask"));
			assert_eq!(tags.iter().any(|e| e.0 == "run_masked/Fused"), stop == 6);
			assert_eq!(tags.iter().any(|e| e.0 == "read"), stop == 6);
		})
	});
	EVENTS.with_borrow(|events| assert!(events.iter().any(|e| e.0 == "recheck")));
}

pub fn plants() {
	use polars_arrow::{
		array::{BooleanArray, PrimitiveArray},
		bitmap::Bitmap,
		datatypes::ArrowDataType,
	};
	for (s, mask) in [(4, false), (5, false), (5, true)] {
		let mut input = Inputs::new(
			Layout {
				shape: s,
				n: 65536,
				fragmented: false,
				mode: 3,
				values: 3,
				validity: 5,
			},
			false,
			&[],
		);
		let expected = Expected::capture(&input, 0, 65536);
		let a = &input.data[0][0];
		let repack = |m: &Bitmap| m.iter().collect::<Bitmap>();
		let clone = match a {
			Owner::F(v) => Owner::F(
				PrimitiveArray::try_new(
					ArrowDataType::Float64,
					v.values().as_slice().to_vec().into(),
					v.validity().cloned(),
				)
				.unwrap(),
			),
			Owner::B(v) => Owner::B(
				BooleanArray::try_new(
					ArrowDataType::Boolean,
					if mask {
						v.values().clone()
					} else {
						repack(v.values())
					},
					if mask {
						v.validity().map(repack)
					} else {
						v.validity().cloned()
					},
				)
				.unwrap(),
			),
			_ => unreachable!(),
		};
		let resident = std::mem::replace(&mut input.data[0][0], clone);
		expected.begin();
		let out = Scan::default()
			.call::<true>(&input, &prepared(s), 0, 65536, 65536, || false)
			.unwrap();
		assert_eq!(expected.verify(&out), Err("address"));
		drop(resident);
	}
	let input = Inputs::new(
		Layout {
			shape: 4,
			n: 128,
			fragmented: false,
			mode: 0,
			values: 0,
			validity: 0,
		},
		false,
		&[],
	);
	let plan = prepared(4);
	let mut scan = Scan::default();
	reset(200);
	let parts = [0, 64].map(|a| {
		scan.call::<true>(&input, &plan, a, 64, 64, || false)
			.unwrap()
	});
	let mut joined = Vec::new();
	for p in &parts {
		let Owner::F(v) = &p.array else {
			unreachable!()
		};
		joined.extend_from_slice(v.values().as_slice());
	}
	let combined = Owner::F(PrimitiveArray::from_vec(joined));
	assert_eq!(combined.rows(), 128);
	for p in &parts {
		assert_ne!(buffers(&combined), buffers(&p.array));
	}
}

pub fn offline(root: &FsPath) {
	crate::observe_morsels::controls(root);
	crate::morsel_probe::controls();
	assert_eq!(crate::measurement::median(vec![3., 1., 2., 4.]), 2.5);
	let mut sample = [(100, 100); 12];
	sample[7] = (200, 100);
	assert_eq!(crate::measurement::radii(&sample), 2.0_f64.ln());
}

pub fn address_controls(input: &Inputs, out: &Output) {
	let e = Expected::capture(input, 0, input.layout.n);
	let mut events = vec![("entry", 0, 0, 0, 0, 0), (e.driver(), 0, 0, 0, 0, 0)];
	for s in &e.spans {
		let (p, b) = s.address;
		events.push(("descriptor", s.input, s.start, p, b, s.n));
		let (q, r) = s.mask.unwrap();
		for t in ["validity", "mask"] {
			events.push((t, s.input, s.start, q, r, s.n));
		}
		let slot = 8192 * (s.input + 1);
		events.push(("widen", s.input, s.start, p, slot, s.n));
		for j in 0..s.n {
			events.push(("generic", s.input, s.start + j, slot + 8 * j, 0, 1));
		}
	}
	e.check(out, &events).unwrap();
	for tag in ["widen", "generic"] {
		let mut bad = events.clone();
		bad.retain(|e| e.0 != tag);
		assert!(e.check(out, &bad).is_err());
	}
	let mut overlap = events.clone();
	overlap.iter_mut().rev().find(|e| e.0 == "widen").unwrap().4 = 8192;
	assert_eq!(e.check(out, &overlap), Err("widening load"));
	let mut stale = events.clone();
	stale.iter_mut().find(|e| e.0 == "widen").unwrap().5 -= 1;
	assert!(e.check(out, &stale).is_err());
	let mut wrong = events.clone();
	wrong[1].0 = "unexpected";
	assert_eq!(e.check(out, &wrong), Err("driver"));
	for index in [2, 3, 4, 6, 7] {
		let mut bad = events.clone();
		bad[index].3 += 1;
		assert_eq!(e.check(out, &bad), Err("address"));
	}
	let event = events.iter_mut().find(|e| e.0 == "widen").unwrap();
	event.3 += 1;
	assert_eq!(e.check(out, &events), Err("widening load"));
}
