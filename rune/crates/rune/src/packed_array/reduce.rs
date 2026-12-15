//! Eight independent binary64 chains. The compiler may pack adjacent lanes,
//! but no addition or multiplication can be reassociated or contracted.
use super::{Array, ColumnValues};

pub(crate) const CHUNK: usize = 4096;
pub(crate) const DOT_ARGUMENT: &str = "Array.dot requires an Array argument";

impl Array {
	pub(crate) fn reduction_input(&self, dot: bool) -> Result<&[f64], &'static str> {
		match &self.values {
			ColumnValues::F64(x) => Ok(x),
			_ if dot => Err("Array.dot requires an f64 receiver"),
			_ => Err("Array.sum requires an f64 receiver"),
		}
	}

	pub(crate) fn dot_input(&self, len: usize) -> Result<&[f64], &'static str> {
		match &self.values {
			ColumnValues::F64(y) if y.len() == len => Ok(y),
			ColumnValues::F64(_) => Err("Array.dot requires equal lengths"),
			_ => Err("Array.dot requires an f64 argument"),
		}
	}
}

#[inline(never)]
fn sum_chunk(x: &[f64]) -> f64 {
	let mut lanes = [-0.0; 8];
	let (blocks, tail) = x.as_chunks::<8>();
	for block in blocks {
		for i in 0..8 {
			lanes[i] += block[i];
		}
	}
	for (lane, v) in lanes.iter_mut().zip(tail) {
		*lane += v;
	}
	finish(lanes)
}

#[inline(never)]
fn dot_chunk(x: &[f64], y: &[f64]) -> f64 {
	let mut lanes = [-0.0; 8];
	let (left, xt) = x.as_chunks::<8>();
	let (right, yt) = y.as_chunks::<8>();
	for (a, b) in left.iter().zip(right) {
		for i in 0..8 {
			lanes[i] += a[i] * b[i];
		}
	}
	for (lane, (a, b)) in lanes.iter_mut().zip(xt.iter().zip(yt)) {
		*lane += a * b;
	}
	finish(lanes)
}

pub(crate) fn finish([a, b, c, d, e, f, g, h]: [f64; 8]) -> f64 {
	((a + b) + (c + d)) + ((e + f) + (g + h))
}

/// Merge successive chunk results without storing the stream.
pub(crate) struct Tree {
	tree: [f64; usize::BITS as usize],
	count: usize,
}

impl Tree {
	pub(crate) fn new() -> Self {
		Self {
			tree: [0.0; usize::BITS as usize],
			count: 0,
		}
	}

	pub(crate) fn push(&mut self, result: f64) {
		let index = self.count;
		self.count += 1;
		let tree = &mut self.tree;
		let level = index.trailing_ones() as usize;
		tree[level] = tree[..level]
			.iter()
			.fold(result, |right, left| left + right);
	}

	pub(crate) fn result(self) -> f64 {
		let Self { tree, mut count } = self;
		// Fold the right fringe from smallest to largest, without a zero seed.
		let mut right = None;
		while count != 0 {
			let left = tree[count.trailing_zeros() as usize];
			right = Some(match right {
				None => left,
				Some(r) => left + r,
			});
			count &= count - 1;
		}
		right.unwrap_or(0.0)
	}
}

pub(crate) fn reduce(x: &[f64], y: Option<&[f64]>, fuel: &mut usize) -> Option<f64> {
	// Each occupied level holds one complete subtree of 2^level chunks.
	// The low set bits of the preceding chunk count identify left siblings.
	let mut tree = Tree::new();
	for (index, block) in x.chunks(CHUNK).enumerate() {
		*fuel = fuel.checked_sub(block.len())?;
		let result = match y {
			Some(y) => dot_chunk(block, &y[index * CHUNK..][..block.len()]),
			None => sum_chunk(block),
		};
		tree.push(result);
	}
	Some(tree.result())
}

#[cfg(feature = "std")]
pub(crate) mod parallel;

pub(crate) fn dispatch(
	x: &[f64],
	y: Option<&[f64]>,
	fuel: &mut usize,
	eligible: bool,
) -> Result<Option<f64>, &'static str> {
	#[cfg(feature = "std")]
	if eligible && *fuel >= x.len() && parallel::large(x.len()) {
		if let Some(value) = parallel::attempt(x, y)? {
			*fuel -= x.len();
			return Ok(Some(value));
		}
	}
	#[cfg(not(feature = "std"))]
	let _ = eligible;
	Ok(reduce(x, y, fuel))
}
