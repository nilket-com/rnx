//! CK1 precompiled primitives: std/core only, independently compilable.
//! Safe wrappers prove equal lengths and exclusive output access. The only
//! target-feature entry is dominated by runtime detection (disabled in Miri).

use core::mem::MaybeUninit;

/// Best-effort advice for wholly owned pages, before output initialization.
/// Small metadata allocations fall below the threshold; inputs remain borrowed.
#[inline]
pub(crate) fn advise_huge_capacity<T>(values: &mut std::vec::Vec<T>) {
	#[cfg(all(
		target_os = "linux",
		not(miri),
		any(
			target_arch = "x86_64",
			target_arch = "aarch64",
			target_arch = "riscv64",
			target_arch = "x86",
			target_arch = "arm"
		)
	))]
	{
		let Some(bytes) = values.capacity().checked_mul(core::mem::size_of::<T>()) else {
			return;
		};
		if bytes >= 4 * 1024 * 1024 {
			advise_large_capacity(values.as_mut_ptr().cast(), bytes);
		}
	}
	#[cfg(not(all(
		target_os = "linux",
		not(miri),
		any(
			target_arch = "x86_64",
			target_arch = "aarch64",
			target_arch = "riscv64",
			target_arch = "x86",
			target_arch = "arm"
		)
	)))]
	let _ = values;
}

#[cfg(any(
	all(
		target_os = "linux",
		not(miri),
		any(
			target_arch = "x86_64",
			target_arch = "aarch64",
			target_arch = "riscv64",
			target_arch = "x86",
			target_arch = "arm"
		)
	),
	test
))]
fn owned_page_interior(address: usize, bytes: usize, page: usize) -> Option<(usize, usize)> {
	if !page.is_power_of_two() {
		return None;
	}
	let end = address.checked_add(bytes)? & !(page - 1);
	let start = address.checked_add(page - 1)? & !(page - 1);
	(end > start).then(|| (start - address, end - start))
}

#[cfg(all(
	target_os = "linux",
	not(miri),
	any(
		target_arch = "x86_64",
		target_arch = "aarch64",
		target_arch = "riscv64",
		target_arch = "x86",
		target_arch = "arm"
	)
))]
#[cold]
fn advise_large_capacity(pointer: *mut u8, bytes: usize) {
	#[cfg(all(
		target_env = "gnu",
		target_arch = "x86_64",
		target_pointer_width = "64"
	))]
	use core::ffi::c_long;
	use core::ffi::{c_int, c_void};

	unsafe extern "C" {
		#[cfg(all(
			target_env = "gnu",
			target_arch = "x86_64",
			target_pointer_width = "64"
		))]
		fn sysconf(name: c_int) -> c_long;
		#[cfg(all(
			target_env = "gnu",
			target_arch = "x86_64",
			target_pointer_width = "64"
		))]
		fn syscall(number: c_long, ...) -> c_long;
		#[cfg(not(all(
			target_env = "gnu",
			target_arch = "x86_64",
			target_pointer_width = "64"
		)))]
		fn getpagesize() -> c_int;
		#[cfg(not(all(
			target_env = "gnu",
			target_arch = "x86_64",
			target_pointer_width = "64"
		)))]
		fn madvise(address: *mut c_void, length: usize, advice: c_int) -> c_int;
	}
	// Linux asm-generic/mman-common.h; only verified architectures enter here.
	const MADV_HUGEPAGE: core::ffi::c_int = 14;
	static PAGE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
	let page = *PAGE.get_or_init(|| {
		// SAFETY: Neither page-size query touches caller memory.
		let n = unsafe {
			#[cfg(all(
				target_env = "gnu",
				target_arch = "x86_64",
				target_pointer_width = "64"
			))]
			{
				// glibc bits/confname.h on x86_64 LP64.
				const SC_PAGESIZE: c_int = 30;
				sysconf(SC_PAGESIZE)
			}
			#[cfg(not(all(
				target_env = "gnu",
				target_arch = "x86_64",
				target_pointer_width = "64"
			)))]
			{
				getpagesize()
			}
		};
		if n > 0 && (n as usize).is_power_of_two() {
			n as usize
		} else {
			0
		}
	});
	if let Some((offset, length)) = owned_page_interior(pointer.addr(), bytes, page) {
		// SAFETY: the only caller supplies an exclusively borrowed Vec allocation.
		// The checked interior is wholly inside its capacity and page aligned.
		// MADV_HUGEPAGE (Linux value 14) changes policy only: it does not read,
		// initialize, discard, or expose values. No pointer escapes the syscall.
		unsafe {
			let address = pointer.add(offset).cast::<c_void>();
			#[cfg(all(
				target_env = "gnu",
				target_arch = "x86_64",
				target_pointer_width = "64"
			))]
			{
				// Linux asm/unistd_64.h. On LP64 the variadic arguments occupy
				// one machine word each: address, byte length, and advice.
				const SYS_MADVISE: c_long = 28;
				let _ = syscall(SYS_MADVISE, address, length, c_long::from(MADV_HUGEPAGE));
			}
			#[cfg(not(all(
				target_env = "gnu",
				target_arch = "x86_64",
				target_pointer_width = "64"
			)))]
			let _ = madvise(address, length, MADV_HUGEPAGE);
		}
	}
}

#[cfg(test)]
mod huge_page_tests {
	use super::*;

	#[test]
	fn interior_excludes_partial_pages_and_overflow() {
		for page in [4096, 16384, 65536] {
			assert_eq!(owned_page_interior(page, page, page), Some((0, page)));
			assert_eq!(
				owned_page_interior(page + 1, 3 * page, page),
				Some((page - 1, 2 * page))
			);
			assert_eq!(owned_page_interior(page + 1, page, page), None);
			assert_eq!(owned_page_interior(page, 0, page), None);
			assert_eq!(owned_page_interior(usize::MAX - 1, page, page), None);
		}
		assert_eq!(owned_page_interior(0, 8192, 0), None);
		assert_eq!(owned_page_interior(0, 8192, 3), None);
	}

	#[test]
	fn advice_preserves_capacity_length_and_bits() {
		for len in [0, 1, 524287, 524288, 524289] {
			let mut values = std::vec![0x7ff8_1234_5678_9abcu64; len];
			if len > 1 {
				values[0] = (-0.0f64).to_bits();
				values[len - 1] = 0;
			}
			let ptr = values.as_ptr();
			let capacity = values.capacity();
			advise_huge_capacity(&mut values);
			assert_eq!(values.as_ptr(), ptr);
			assert_eq!(values.capacity(), capacity);
			assert_eq!(values.len(), len);
			if len > 1 {
				assert_eq!(values[0], (-0.0f64).to_bits());
				assert_eq!(values[len / 2], 0x7ff8_1234_5678_9abc);
				assert_eq!(values[len - 1], 0);
			}
		}
		let mut zst = std::vec![(); 3];
		advise_huge_capacity(&mut zst);
		assert_eq!(zst.len(), 3);
	}

	#[test]
	fn advice_accepts_uninitialized_capacity() {
		let mut values = std::vec::Vec::<u64>::with_capacity(524288);
		advise_huge_capacity(&mut values);
		assert!(values.is_empty());
		values.push(42);
		assert_eq!(values, [42]);
	}
}

/// Private allocation whose initialized prefix is advanced only by complete
/// primitive writers. No method exposes unwritten elements as initialized T.
#[derive(Debug)]
pub(crate) struct NumericOutput<T> {
	values: std::vec::Vec<T>,
	len: usize,
	written: usize,
}
impl<T> NumericOutput<T> {
	pub(crate) fn new(values: std::vec::Vec<T>, len: usize) -> Self {
		assert!(values.is_empty() && values.capacity() >= len);
		Self {
			values,
			len,
			written: 0,
		}
	}
	pub(crate) fn capacity(&self) -> usize {
		self.values.capacity()
	}
	fn destination(&mut self, count: usize) -> &mut [MaybeUninit<T>] {
		assert!(count <= self.len - self.written);
		&mut self.values.spare_capacity_mut()[self.written..self.written + count]
	}
	pub(crate) fn finish(mut self) -> std::vec::Vec<T> {
		assert_eq!(self.written, self.len);
		// SAFETY: only the typed writer methods advance written, after a
		// complete non-panicking primitive call. Each writes the next disjoint
		// range in bounds. No references escape those calls. The Vec remains
		// length zero on partial execution, panic, or caller cancellation.
		unsafe { self.values.set_len(self.len) };
		self.values
	}
}
impl NumericOutput<i64> {
	pub(crate) fn add(&mut self, engine: Engine, x: &[i64], c: i64) -> bool {
		let failed = engine.add_uninit(x, c, self.destination(x.len()));
		self.written += x.len();
		failed
	}
	pub(crate) fn fused(&mut self, engine: Engine, x: &[i64], y: &[i64]) -> bool {
		let failed = engine.fused_uninit(x, y, self.destination(x.len()));
		self.written += x.len();
		failed
	}
}
impl NumericOutput<f64> {
	pub(crate) fn copy_values_masked(&mut self, values: &[f64], mask: u64) {
		assert!(values.len() <= 64);
		for (i, (out, value)) in self
			.destination(values.len())
			.iter_mut()
			.zip(values)
			.enumerate()
		{
			out.write(if mask >> i & 1 != 0 { *value } else { 0.0 });
		}
		self.written += values.len();
	}

	pub(crate) fn copy_bits_masked(&mut self, values: &[u64], mask: u64) {
		assert!(values.len() <= 64);
		for (i, (out, value)) in self
			.destination(values.len())
			.iter_mut()
			.zip(values)
			.enumerate()
		{
			out.write(if mask >> i & 1 != 0 {
				f64::from_bits(*value)
			} else {
				0.0
			});
		}
		self.written += values.len();
	}

	pub(crate) fn fill_values_masked(&mut self, count: usize, value: f64, mask: u64) {
		assert!(count <= 64);
		for (i, out) in self.destination(count).iter_mut().enumerate() {
			out.write(if mask >> i & 1 != 0 { value } else { 0.0 });
		}
		self.written += count;
	}

	pub(crate) fn copy_values(&mut self, values: &[f64]) {
		for (out, value) in self.destination(values.len()).iter_mut().zip(values) {
			out.write(*value);
		}
		self.written += values.len();
	}
	pub(crate) fn copy_bits(&mut self, values: &[u64]) {
		for (out, value) in self.destination(values.len()).iter_mut().zip(values) {
			out.write(f64::from_bits(*value));
		}
		self.written += values.len();
	}
	pub(crate) fn fill_values(&mut self, count: usize, value: f64) {
		for out in self.destination(count) {
			out.write(value);
		}
		self.written += count;
	}

	/// Initialize an all-null block for the write-only masked F64 route.
	pub(crate) fn zero_masked_block(&mut self, count: usize) {
		let destination = self.destination(count);
		// SAFETY: destination is a checked, writable spare-capacity slice.
		// All-zero bytes initialize each f64 to positive zero; no old value
		// is read. Publish coverage only after the complete write.
		unsafe { destination.as_mut_ptr().write_bytes(0, count) };
		self.written += count;
	}

	/// Write a complete masked block without reading the destination.
	pub(crate) fn masked_block(
		&mut self,
		engine: Engine,
		x: &[f64],
		rhs: FloatRhs<'_>,
		masks: &[u64],
	) {
		assert_eq!(masks.len(), x.len().div_ceil(64));
		if let FloatRhs::Column(_, y) = rhs {
			assert_eq!(x.len(), y.len());
		}
		let count = x.len();
		let all = masks
			.iter()
			.enumerate()
			.all(|(i, &m)| m == u64::MAX >> (64 - (count - i * 64).min(64)));
		let out = self.destination(count);
		#[cfg(target_arch = "x86_64")]
		if engine.avx2 {
			// SAFETY: runtime AVX2, equal input/destination lengths and one mask per
			// 64 lanes. Separate write-only symbols never read destination storage.
			unsafe {
				if all {
					match rhs {
						FloatRhs::AddConstant(c) => simd::masked_all_constant_uninit(x, c, out),
						FloatRhs::Column(op, y) => simd::masked_all_pair_uninit(op, x, y, out),
					}
				} else {
					match rhs {
						FloatRhs::AddConstant(c) => simd::masked_constant_uninit(x, c, out, masks),
						FloatRhs::Column(FloatOp::Add, y) => {
							simd::masked_pair_uninit::<1>(x, y, out, masks)
						}
						FloatRhs::Column(FloatOp::Sub, y) => {
							simd::masked_pair_uninit::<2>(x, y, out, masks)
						}
						FloatRhs::Column(FloatOp::Mul, y) => {
							simd::masked_pair_uninit::<3>(x, y, out, masks)
						}
					}
				}
			}
			self.written += count;
			return;
		}
		let _ = (engine, all);
		for (i, (out, &a)) in out.iter_mut().zip(x).enumerate() {
			let value = match rhs {
				FloatRhs::AddConstant(c) => a + c,
				FloatRhs::Column(FloatOp::Add, y) => a + y[i],
				FloatRhs::Column(FloatOp::Sub, y) => a - y[i],
				FloatRhs::Column(FloatOp::Mul, y) => a * y[i],
			};
			out.write(f64::from_bits(
				value.to_bits() & 0u64.wrapping_sub((masks[i / 64] >> (i % 64)) & 1),
			));
		}
		self.written += count;
	}

	pub(crate) fn floats(&mut self, engine: Engine, x: &[f64], c: f64) {
		engine.floats_uninit(x, c, self.destination(x.len()));
		self.written += x.len();
	}
	pub(crate) fn pair(&mut self, engine: Engine, op: FloatOp, x: &[f64], y: &[f64]) {
		engine.float_pair_uninit(op, x, y, self.destination(x.len()));
		self.written += x.len();
	}
}

// Bit-preserving views used by the typed operand dispatcher. These are the
// only representation casts: all three scalar types have identical size and alignment,
// every bit pattern is valid, and returned borrows retain the input lifetime.
// Mutable views require an exclusive initialized slice; no length is changed.
const _: () = {
	assert!(core::mem::size_of::<i64>() == core::mem::size_of::<u64>());
	assert!(core::mem::align_of::<i64>() == core::mem::align_of::<u64>());
	assert!(core::mem::size_of::<f64>() == core::mem::size_of::<u64>());
	assert!(core::mem::align_of::<f64>() == core::mem::align_of::<u64>());
};
pub(crate) fn i64_words(values: &[i64]) -> &[u64] {
	// SAFETY: identical layout and validity, shared borrow with unchanged extent.
	unsafe { core::slice::from_raw_parts(values.as_ptr().cast(), values.len()) }
}
pub(crate) fn f64_words(values: &[f64]) -> &[u64] {
	// SAFETY: identical layout and validity, shared borrow with unchanged extent.
	unsafe { core::slice::from_raw_parts(values.as_ptr().cast(), values.len()) }
}
pub(crate) fn i64_words_mut(values: &mut [i64]) -> &mut [u64] {
	// SAFETY: identical layout/validity; exclusive borrow with unchanged extent.
	unsafe { core::slice::from_raw_parts_mut(values.as_mut_ptr().cast(), values.len()) }
}
pub(crate) fn f64_words_mut(values: &mut [f64]) -> &mut [u64] {
	// SAFETY: identical layout/validity; exclusive borrow with unchanged extent.
	unsafe { core::slice::from_raw_parts_mut(values.as_mut_ptr().cast(), values.len()) }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum FloatOp {
	Add,
	Sub,
	Mul,
}

/// Constant-add and column arithmetic have distinct shapes.
#[derive(Clone, Copy)]
pub(crate) enum FloatRhs<'a> {
	AddConstant(f64),
	Column(FloatOp, &'a [f64]),
}

// Typed general multiplication, also used by the verified scratch chain. The
// u64 storage carries i64 bits; conversion is numeric and needs no alias cast.
pub(crate) fn checked_mul(x: &[u64], y: &[u64], out: &mut [u64]) -> bool {
	assert_eq!(x.len(), y.len());
	assert_eq!(x.len(), out.len());
	let mut failed = false;
	for ((&x, &y), out) in x.iter().zip(y).zip(out) {
		let (v, f) = (x as i64).overflowing_mul(y as i64);
		*out = v as u64;
		failed |= f;
	}
	failed
}

#[inline(always)]
fn float_pair(op: FloatOp, x: &[f64], y: &[f64], out: &mut [f64]) {
	macro_rules! apply {
		($op:tt) => {
			for ((&x, &y), out) in x.iter().zip(y).zip(out) {
				*out = x $op y;
			}
		};
	}
	match op {
		FloatOp::Add => apply!(+),
		FloatOp::Sub => apply!(-),
		FloatOp::Mul => apply!(*),
	}
}

fn float_pair_uninit(op: FloatOp, x: &[f64], y: &[f64], out: &mut [MaybeUninit<f64>]) {
	macro_rules! apply {
		($op:tt) => {
			for ((&x, &y), out) in x.iter().zip(y).zip(out) {
				out.write(x $op y);
			}
		};
	}
	match op {
		FloatOp::Add => apply!(+),
		FloatOp::Sub => apply!(-),
		FloatOp::Mul => apply!(*),
	}
}

/// Signed predicate operations; kept separate from arithmetic primitives.
#[derive(Clone, Copy, Debug)]
pub(crate) enum I64Comparison {
	Eq,
	Ne,
	Lt,
	Le,
	Gt,
	Ge,
}
impl I64Comparison {
	fn reversed(self) -> Self {
		match self {
			Self::Eq => Self::Eq,
			Self::Ne => Self::Ne,
			Self::Lt => Self::Gt,
			Self::Le => Self::Ge,
			Self::Gt => Self::Lt,
			Self::Ge => Self::Le,
		}
	}
	fn scalar(self, x: i64, y: i64) -> bool {
		match self {
			Self::Eq => x == y,
			Self::Ne => x != y,
			Self::Lt => x < y,
			Self::Le => x <= y,
			Self::Gt => x > y,
			Self::Ge => x >= y,
		}
	}
}

#[derive(Clone, Copy)]
pub(crate) enum I64CompareInput<'a> {
	Column(&'a [i64]),
	Constant(i64),
}
impl I64CompareInput<'_> {
	fn check(self, len: usize) {
		if let Self::Column(v) = self {
			assert!(v.len() >= len);
		}
	}
}

impl Engine {
	/// Writes complete 64-bit words only. None leaves output untouched; the
	/// caller retains the existing scalar comparison for the remaining lanes.
	pub(crate) fn packed_i64_comparison(
		self,
		op: I64Comparison,
		x: I64CompareInput<'_>,
		y: I64CompareInput<'_>,
		out: &mut [u64],
		len: usize,
	) -> Option<usize> {
		x.check(len);
		y.check(len);
		assert!(out.len() >= len.div_ceil(64));
		if !self.avx2 {
			return None;
		}
		let words = len / 64;
		let out = &mut out[..words];
		#[cfg(target_arch = "x86_64")]
		{
			use I64CompareInput::{Column, Constant};
			macro_rules! dispatch {
				($op:expr, $x:expr, $y:expr, $eq:ident, $ne:ident, $lt:ident, $le:ident, $gt:ident, $ge:ident) => {
					// SAFETY: Engine runtime detection dominates every target-feature
					// call. Inputs contain len lanes; each output word consumes exactly
					// 64 of them. Slices guarantee output cannot alias either input.
					unsafe {
						match $op {
							I64Comparison::Eq => simd::$eq($x, $y, out),
							I64Comparison::Ne => simd::$ne($x, $y, out),
							I64Comparison::Lt => simd::$lt($x, $y, out),
							I64Comparison::Le => simd::$le($x, $y, out),
							I64Comparison::Gt => simd::$gt($x, $y, out),
							I64Comparison::Ge => simd::$ge($x, $y, out),
						}
					}
				};
			}
			match (x, y) {
				(Column(x), Column(y)) => dispatch!(
					op,
					x,
					y,
					compare_eq_pair,
					compare_ne_pair,
					compare_lt_pair,
					compare_le_pair,
					compare_gt_pair,
					compare_ge_pair
				),
				(Column(x), Constant(y)) => dispatch!(
					op,
					x,
					y,
					compare_eq_const,
					compare_ne_const,
					compare_lt_const,
					compare_le_const,
					compare_gt_const,
					compare_ge_const
				),
				(Constant(x), Column(y)) => dispatch!(
					op.reversed(),
					y,
					x,
					compare_eq_const,
					compare_ne_const,
					compare_lt_const,
					compare_le_const,
					compare_gt_const,
					compare_ge_const
				),
				(Constant(x), Constant(y)) => out.fill(if op.scalar(x, y) { u64::MAX } else { 0 }),
			}
		}
		#[cfg(not(target_arch = "x86_64"))]
		{
			let _ = (op, out);
			unreachable!("AVX2 engine unavailable on this architecture");
		}
		Some(words * 64)
	}
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Engine {
	avx2: bool,
}
impl Engine {
	pub(crate) fn new(force_scalar: bool) -> Self {
		#[cfg(all(target_arch = "x86_64", not(miri)))]
		let avx2 = !force_scalar && std::is_x86_feature_detected!("avx2");
		#[cfg(not(all(target_arch = "x86_64", not(miri))))]
		let avx2 = {
			let _ = force_scalar;
			false
		};
		Self { avx2 }
	}
	pub(crate) fn avx2(self) -> bool {
		self.avx2
	}
	pub(crate) fn add(self, x: &[i64], c: i64, out: &mut [i64]) -> bool {
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: detection, accessible equal-length slices, no output alias.
			return unsafe { simd::add_constant(x.as_ptr(), out.as_mut_ptr(), x.len(), c) };
		}
		let mut failed = false;
		for (&x, out) in x.iter().zip(out) {
			let (v, f) = x.overflowing_add(c);
			*out = v;
			failed |= f;
		}
		failed
	}
	/// Fully writes every destination element, including on arithmetic overflow.
	/// Length assertions occur before writing; no initialized output is borrowed.
	pub(crate) fn add_uninit(self, x: &[i64], c: i64, out: &mut [MaybeUninit<i64>]) -> bool {
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: detection, accessible equal-length slices, no output alias.
			return unsafe {
				simd::add_constant_uninit(x.as_ptr(), out.as_mut_ptr().cast(), x.len(), c)
			};
		}
		let mut failed = false;
		for (&x, out) in x.iter().zip(out) {
			let (v, f) = x.overflowing_add(c);
			out.write(v);
			failed |= f;
		}
		failed
	}
	pub(crate) fn add_pair(self, x: &[u64], y: &[u64], out: &mut [u64]) -> bool {
		assert_eq!(x.len(), y.len());
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: detected AVX2, equal accessible slices, exclusive output.
			return unsafe { simd::add_pair(x.as_ptr(), y.as_ptr(), out.as_mut_ptr(), x.len()) };
		}
		let mut failed = false;
		for ((&a, &b), out) in x.iter().zip(y).zip(out) {
			let (v, f) = (a as i64).overflowing_add(b as i64);
			*out = v as u64;
			failed |= f;
		}
		failed
	}

	#[inline]
	pub(crate) fn add_words_constant(
		self,
		x: &[u64],
		c: i64,
		out: &mut [u64],
		mask: Option<u64>,
	) -> bool {
		assert_eq!(x.len(), out.len());
		assert!(mask.is_none() || x.len() <= 64);
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: detected AVX2, equal accessible slices, exclusive output.
			// Keep generic callers separate from standalone addition codegen.
			return unsafe {
				simd::integer_constant::<false, false>(
					x.as_ptr(),
					out.as_mut_ptr(),
					x.len(),
					c,
					mask,
				)
			};
		}
		let mut failed = false;
		for (i, (&a, out)) in x.iter().zip(out).enumerate() {
			let a = if mask.is_none_or(|m| m >> i & 1 != 0) {
				a
			} else {
				0
			};
			let (v, f) = (a as i64).overflowing_add(c);
			*out = v as u64;
			failed |= f;
		}
		failed
	}

	#[inline]
	pub(crate) fn sub_constant<const REVERSED: bool>(
		self,
		x: &[u64],
		c: i64,
		out: &mut [u64],
		mask: Option<u64>,
	) -> bool {
		assert_eq!(x.len(), out.len());
		assert!(mask.is_none() || x.len() <= 64);
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: detected AVX2, equal accessible slices, exclusive output.
			return unsafe {
				simd::integer_constant::<true, REVERSED>(
					x.as_ptr(),
					out.as_mut_ptr(),
					x.len(),
					c,
					mask,
				)
			};
		}
		let mut failed = false;
		for (i, (&a, out)) in x.iter().zip(out).enumerate() {
			let a = if mask.is_none_or(|m| m >> i & 1 != 0) {
				a
			} else {
				c as u64
			};
			let (v, f) = if REVERSED {
				c.overflowing_sub(a as i64)
			} else {
				(a as i64).overflowing_sub(c)
			};
			*out = v as u64;
			failed |= f;
		}
		failed
	}

	pub(crate) fn sub_pair(self, x: &[u64], y: &[u64], out: &mut [u64]) -> bool {
		assert_eq!(x.len(), y.len());
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: detected AVX2, equal accessible slices, exclusive output.
			return unsafe { simd::sub_pair(x.as_ptr(), y.as_ptr(), out.as_mut_ptr(), x.len()) };
		}
		let mut failed = false;
		for ((&a, &b), out) in x.iter().zip(y).zip(out) {
			let (v, f) = (a as i64).overflowing_sub(b as i64);
			*out = v as u64;
			failed |= f;
		}
		failed
	}

	#[inline]
	pub(crate) fn mul_constant(self, x: &[u64], c: i64, out: &mut [u64]) -> bool {
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 && c != 0 && c.unsigned_abs() < (1u64 << 32) {
			let (lo, hi) = if c > 0 {
				(
					i128::from(i64::MIN) / i128::from(c),
					i128::from(i64::MAX) / i128::from(c),
				)
			} else {
				(
					i128::from(i64::MAX) / i128::from(c),
					i128::from(i64::MIN) / i128::from(c),
				)
			};
			let lo = lo.max(i128::from(i64::MIN)) as i64;
			let hi = hi.min(i128::from(i64::MAX)) as i64;
			// SAFETY: detected AVX2, equal accessible slices, exclusive output;
			// signed bounds computed without MIN/-1 overflow, magnitude <2^32.
			return unsafe { simd::mul_constant(x.as_ptr(), out.as_mut_ptr(), x.len(), c, lo, hi) };
		}
		let mut failed = false;
		for (&x, out) in x.iter().zip(out) {
			let (v, f) = (x as i64).overflowing_mul(c);
			*out = v as u64;
			failed |= f;
		}
		failed
	}

	pub(crate) fn fused(self, x: &[i64], y: &[i64], out: &mut [i64]) -> bool {
		assert_eq!(x.len(), y.len());
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: detection and immutable inputs disjoint from mutable output.
			return unsafe { simd::fused(x.as_ptr(), y.as_ptr(), out.as_mut_ptr(), x.len()) };
		}
		let mut failed = false;
		for ((&x, &y), out) in x.iter().zip(y).zip(out) {
			let (p, a) = x.overflowing_mul(2);
			let (v, b) = p.overflowing_add(y);
			*out = v;
			failed |= a | b;
		}
		failed
	}
	/// Fully writes every destination element, including on arithmetic overflow.
	/// Length assertions occur before writing; no initialized output is borrowed.
	pub(crate) fn fused_uninit(self, x: &[i64], y: &[i64], out: &mut [MaybeUninit<i64>]) -> bool {
		assert_eq!(x.len(), y.len());
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: detection and immutable inputs disjoint from mutable output.
			return unsafe {
				simd::fused_uninit(x.as_ptr(), y.as_ptr(), out.as_mut_ptr().cast(), x.len())
			};
		}
		let mut failed = false;
		for ((&x, &y), out) in x.iter().zip(y).zip(out) {
			let (p, a) = x.overflowing_mul(2);
			let (v, b) = p.overflowing_add(y);
			out.write(v);
			failed |= a | b;
		}
		failed
	}
	pub(crate) fn floats(self, x: &[f64], c: f64, out: &mut [f64]) {
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: runtime detection. Safe Rust body has no raw accesses.
			unsafe { simd::floats(x, c, out) };
			return;
		}
		for (&x, out) in x.iter().zip(out) {
			*out = x + c;
		}
	}
	/// Fully writes every destination element, including on arithmetic overflow.
	/// Length assertions occur before writing; no initialized output is borrowed.
	pub(crate) fn floats_uninit(self, x: &[f64], c: f64, out: &mut [MaybeUninit<f64>]) {
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: runtime detection. Safe Rust body has no raw accesses.
			unsafe { simd::floats_uninit(x, c, out) };
			return;
		}
		for (&x, out) in x.iter().zip(out) {
			out.write(x + c);
		}
	}
	pub(crate) fn float_pair(self, op: FloatOp, x: &[f64], y: &[f64], out: &mut [f64]) {
		assert_eq!(x.len(), y.len());
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: runtime detection; the body uses only safe slice loops.
			unsafe { simd::float_pair(op, x, y, out) };
			return;
		}
		float_pair(op, x, y, out);
	}
	/// Fully writes every destination element, including on arithmetic overflow.
	/// Length assertions occur before writing; no initialized output is borrowed.
	pub(crate) fn float_pair_uninit(
		self,
		op: FloatOp,
		x: &[f64],
		y: &[f64],
		out: &mut [MaybeUninit<f64>],
	) {
		assert_eq!(x.len(), y.len());
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: runtime detection; the body uses only safe slice loops.
			unsafe { simd::float_pair_uninit(op, x, y, out) };
			return;
		}
		float_pair_uninit(op, x, y, out);
	}
	/// Fused arithmetic and deterministic null zeroing for a physical block.
	pub(crate) fn masked_floats(
		self,
		x: &[f64],
		rhs: FloatRhs<'_>,
		out: &mut [f64],
		masks: &[u64],
	) {
		assert_eq!(x.len(), out.len());
		assert_eq!(masks.len(), x.len().div_ceil(64));
		if let FloatRhs::Column(_, y) = rhs {
			assert_eq!(x.len(), y.len());
		}
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: runtime AVX2 check; equal accessible slices (or a scalar
			// constant), exclusive output, and one mask per 64 initialized lanes.
			unsafe {
				match rhs {
					FloatRhs::AddConstant(c) => simd::masked_float_constant(x, c, out, masks),
					FloatRhs::Column(FloatOp::Add, y) => {
						simd::masked_float_pair::<1>(x, y, out, masks)
					}
					FloatRhs::Column(FloatOp::Sub, y) => {
						simd::masked_float_pair::<2>(x, y, out, masks)
					}
					FloatRhs::Column(FloatOp::Mul, y) => {
						simd::masked_float_pair::<3>(x, y, out, masks)
					}
				}
			}
			return;
		}
		for (i, (&a, value)) in x.iter().zip(out).enumerate() {
			let result = match rhs {
				FloatRhs::AddConstant(c) => a + c,
				FloatRhs::Column(FloatOp::Add, y) => a + y[i],
				FloatRhs::Column(FloatOp::Sub, y) => a - y[i],
				FloatRhs::Column(FloatOp::Mul, y) => a * y[i],
			};
			*value =
				f64::from_bits(result.to_bits() & 0u64.wrapping_sub(masks[i / 64] >> (i % 64) & 1));
		}
	}
	/// Clear null payloads after optimistic arithmetic, without changing valid bits.
	pub(crate) fn zero_i64(self, out: &mut [i64], mask: u64) {
		assert!(out.len() <= 64);
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: runtime detection, exclusive initialized 64-bit elements,
			// identical size/alignment and all i64 bit patterns are valid.
			unsafe { simd::zero_null(out.as_mut_ptr().cast(), out.len(), mask) };
			return;
		}
		for (i, value) in out.iter_mut().enumerate() {
			*value &= 0i64.wrapping_sub((mask >> i & 1) as i64);
		}
	}
	pub(crate) fn masked_add(self, x: &[i64], c: i64, out: &mut [i64], mask: u64) -> bool {
		assert_eq!(x.len(), out.len());
		assert!(x.len() <= 64);
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: detection, equal accessible slices, <=64 mask lanes, no alias.
			return unsafe {
				simd::masked::<false>(x.as_ptr(), x.as_ptr(), out.as_mut_ptr(), x.len(), c, mask)
			};
		}
		let mut failed = false;
		for (i, (&x, out)) in x.iter().zip(out).enumerate() {
			let valid = mask >> i & 1 != 0;
			let (v, f) = x.overflowing_add(c);
			*out = if valid { v } else { 0 };
			failed |= f && valid;
		}
		failed
	}
	pub(crate) fn masked_fused(self, x: &[i64], y: &[i64], out: &mut [i64], mask: u64) -> bool {
		assert_eq!(x.len(), y.len());
		assert_eq!(x.len(), out.len());
		assert!(x.len() <= 64);
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: detection, equal accessible slices, <=64 mask lanes, no alias.
			return unsafe {
				simd::masked::<true>(x.as_ptr(), y.as_ptr(), out.as_mut_ptr(), x.len(), 0, mask)
			};
		}
		let mut failed = false;
		for (i, ((&x, &y), out)) in x.iter().zip(y).zip(out).enumerate() {
			let valid = mask >> i & 1 != 0;
			let (p, m) = x.overflowing_mul(2);
			let (v, a) = p.overflowing_add(y);
			*out = if valid { v } else { 0 };
			failed |= (m | a) && valid;
		}
		failed
	}

	pub(crate) fn bits(self, x: &[u8], out: &mut [u8]) {
		assert_eq!(x.len(), out.len());
		#[cfg(target_arch = "x86_64")]
		if self.avx2 {
			// SAFETY: runtime detection. Safe Rust loop handles tails.
			unsafe { simd::bits(x, out) };
			return;
		}
		for (&x, out) in x.iter().zip(out) {
			*out = !x;
		}
	}
}

#[cfg(target_arch = "x86_64")]
mod simd {
	use core::arch::x86_64::*;
	// Distinct non-generic predicate symbols. Existing SIMD kernels gain no callers.
	macro_rules! packed_comparison {
		($pair:ident, $constant:ident, $x:ident, $y:ident, $compare:expr, $invert:expr) => {
			#[target_feature(enable = "avx2")]
			#[inline(never)]
			pub(super) fn $pair(a: &[i64], b: &[i64], out: &mut [u64]) {
				for (word, output) in out.iter_mut().enumerate() {
					let mut bits = 0u64;
					for lane in (0..64).step_by(4) {
						// SAFETY: safe wrapper proves 64 input lanes per output word;
						// unaligned loads support sliced Arrow inputs.
						let $x =
							unsafe { _mm256_loadu_si256(a.as_ptr().add(word * 64 + lane).cast()) };
						let $y =
							unsafe { _mm256_loadu_si256(b.as_ptr().add(word * 64 + lane).cast()) };
						let mask = _mm256_movemask_pd(_mm256_castsi256_pd($compare)) as u64;
						bits |= (mask ^ $invert) << lane;
					}
					*output = bits;
				}
			}
			#[target_feature(enable = "avx2")]
			#[inline(never)]
			pub(super) fn $constant(a: &[i64], b: i64, out: &mut [u64]) {
				let $y = _mm256_set1_epi64x(b);
				for (word, output) in out.iter_mut().enumerate() {
					let mut bits = 0u64;
					for lane in (0..64).step_by(4) {
						// SAFETY: safe wrapper proves 64 input lanes per output word.
						let $x =
							unsafe { _mm256_loadu_si256(a.as_ptr().add(word * 64 + lane).cast()) };
						let mask = _mm256_movemask_pd(_mm256_castsi256_pd($compare)) as u64;
						bits |= (mask ^ $invert) << lane;
					}
					*output = bits;
				}
			}
		};
	}
	packed_comparison!(
		compare_eq_pair,
		compare_eq_const,
		x,
		y,
		_mm256_cmpeq_epi64(x, y),
		0
	);
	packed_comparison!(
		compare_ne_pair,
		compare_ne_const,
		x,
		y,
		_mm256_cmpeq_epi64(x, y),
		15
	);
	packed_comparison!(
		compare_lt_pair,
		compare_lt_const,
		x,
		y,
		_mm256_cmpgt_epi64(y, x),
		0
	);
	packed_comparison!(
		compare_le_pair,
		compare_le_const,
		x,
		y,
		_mm256_cmpgt_epi64(x, y),
		15
	);
	packed_comparison!(
		compare_gt_pair,
		compare_gt_const,
		x,
		y,
		_mm256_cmpgt_epi64(x, y),
		0
	);
	packed_comparison!(
		compare_ge_pair,
		compare_ge_const,
		x,
		y,
		_mm256_cmpgt_epi64(y, x),
		15
	);

	// Raw-pointer helpers are private to the safe wrapper. Each full vector is
	// inside the provided range, accesses are unaligned, and tails are scalar.
	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) fn float_pair_uninit(
		op: super::FloatOp,
		x: &[f64],
		y: &[f64],
		out: &mut [core::mem::MaybeUninit<f64>],
	) {
		let n = x.len().min(y.len()).min(out.len());
		let vector_end = n & !15;
		macro_rules! apply {
			($vector:ident, $scalar:tt) => {{
				let mut i = 0;
				// SAFETY: each load/store covers four lanes within the minimum
				// input/output length. The exclusive destination is write-only.
				unsafe {
					macro_rules! vector {
						($index:expr) => {{
							let a = _mm256_loadu_pd(x.as_ptr().add($index));
							let b = _mm256_loadu_pd(y.as_ptr().add($index));
							_mm256_storeu_pd(out.as_mut_ptr().add($index).cast(), $vector(a, b));
						}};
					}
					while i < vector_end {
						vector!(i);
						vector!(i + 4);
						vector!(i + 8);
						vector!(i + 12);
						i += 16;
					}
					while i + 4 <= n {
						vector!(i);
						i += 4;
					}
				}
				while i < n {
					out[i].write(x[i] $scalar y[i]);
					i += 1;
				}
			}};
		}
		match op {
			super::FloatOp::Add => apply!(_mm256_add_pd, +),
			super::FloatOp::Sub => apply!(_mm256_sub_pd, -),
			super::FloatOp::Mul => apply!(_mm256_mul_pd, *),
		}
	}
	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) fn floats_uninit(x: &[f64], c: f64, out: &mut [core::mem::MaybeUninit<f64>]) {
		let n = x.len().min(out.len());
		let vector_end = n & !15;
		let constant = _mm256_set1_pd(c);
		let mut i = 0;
		// SAFETY: bounded four-lane accesses, unaligned loads/stores, and an
		// exclusive output slice; no uninitialized element is ever read.
		unsafe {
			macro_rules! vector {
				($index:expr) => {{
					let value = _mm256_loadu_pd(x.as_ptr().add($index));
					_mm256_storeu_pd(
						out.as_mut_ptr().add($index).cast(),
						_mm256_add_pd(value, constant),
					);
				}};
			}
			while i < vector_end {
				vector!(i);
				vector!(i + 4);
				vector!(i + 8);
				vector!(i + 12);
				i += 16;
			}
			while i + 4 <= n {
				vector!(i);
				i += 4;
			}
		}
		while i < n {
			out[i].write(x[i] + c);
			i += 1;
		}
	}

	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) unsafe fn mul_constant(
		x: *const u64,
		out: *mut u64,
		n: usize,
		c: i64,
		lo: i64,
		hi: i64,
	) -> bool {
		let cv = _mm256_set1_epi64x(c.unsigned_abs() as i64);
		let low = _mm256_set1_epi64x(lo);
		let high = _mm256_set1_epi64x(hi);
		let zero = _mm256_setzero_si256();
		let mut acc = zero;
		let mut i = 0;
		while i + 4 <= n {
			let a = _mm256_loadu_si256(x.add(i).cast());
			acc = _mm256_or_si256(
				acc,
				_mm256_or_si256(_mm256_cmpgt_epi64(low, a), _mm256_cmpgt_epi64(a, high)),
			);
			let bottom = _mm256_mul_epu32(a, cv);
			let top = _mm256_slli_epi64::<32>(_mm256_mul_epu32(_mm256_srli_epi64::<32>(a), cv));
			let product = _mm256_add_epi64(bottom, top);
			let product = if c < 0 {
				_mm256_sub_epi64(zero, product)
			} else {
				product
			};
			_mm256_storeu_si256(out.add(i).cast(), product);
			i += 4;
		}
		let mut failed = _mm256_movemask_pd(_mm256_castsi256_pd(acc)) != 0;
		while i < n {
			let (v, f) = (*x.add(i) as i64).overflowing_mul(c);
			*out.add(i) = v as u64;
			failed |= f;
			i += 1;
		}
		failed
	}

	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) unsafe fn add_pair(x: *const u64, y: *const u64, out: *mut u64, n: usize) -> bool {
		let mut acc = _mm256_setzero_si256();
		let mut i = 0;
		let vector_end = n & !7;
		macro_rules! vector {
			($index:expr) => {{
				let a = _mm256_loadu_si256(x.add($index).cast());
				let b = _mm256_loadu_si256(y.add($index).cast());
				let sum = _mm256_add_epi64(a, b);
				let overflow = _mm256_and_si256(_mm256_xor_si256(a, sum), _mm256_xor_si256(b, sum));
				acc = _mm256_or_si256(acc, overflow);
				_mm256_storeu_si256(out.add($index).cast(), sum);
			}};
		}
		while i < vector_end {
			vector!(i);
			vector!(i + 4);
			i += 8;
		}
		if i + 4 <= n {
			vector!(i);
			i += 4;
		}
		let mut failed = _mm256_movemask_pd(_mm256_castsi256_pd(acc)) != 0;
		while i < n {
			let (v, f) = (*x.add(i) as i64).overflowing_add(*y.add(i) as i64);
			*out.add(i) = v as u64;
			failed |= f;
			i += 1;
		}
		failed
	}

	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) unsafe fn sub_pair(x: *const u64, y: *const u64, out: *mut u64, n: usize) -> bool {
		let mut acc = _mm256_setzero_si256();
		let mut i = 0;
		while i + 4 <= n {
			let a = _mm256_loadu_si256(x.add(i).cast());
			let b = _mm256_loadu_si256(y.add(i).cast());
			let difference = _mm256_sub_epi64(a, b);
			let overflow =
				_mm256_and_si256(_mm256_xor_si256(a, difference), _mm256_xor_si256(a, b));
			acc = _mm256_or_si256(acc, overflow);
			_mm256_storeu_si256(out.add(i).cast(), difference);
			i += 4;
		}
		let mut failed = _mm256_movemask_pd(_mm256_castsi256_pd(acc)) != 0;
		while i < n {
			let (v, f) = (*x.add(i) as i64).overflowing_sub(*y.add(i) as i64);
			*out.add(i) = v as u64;
			failed |= f;
			i += 1;
		}
		failed
	}

	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) fn masked_all_pair_uninit(
		op: super::FloatOp,
		x: &[f64],
		y: &[f64],
		out: &mut [core::mem::MaybeUninit<f64>],
	) {
		let n = x.len().min(y.len()).min(out.len());
		let vector_end = n & !15;
		macro_rules! apply {
			($vector:ident, $scalar:tt) => {{
				let mut i = 0;
				// SAFETY: each load/store covers four lanes within the minimum
				// input/output length. The exclusive destination is write-only.
				unsafe {
					macro_rules! vector {
						($index:expr) => {{
							let a = _mm256_loadu_pd(x.as_ptr().add($index));
							let b = _mm256_loadu_pd(y.as_ptr().add($index));
							_mm256_storeu_pd(out.as_mut_ptr().add($index).cast(), $vector(a, b));
						}};
					}
					while i < vector_end {
						vector!(i);
						vector!(i + 4);
						vector!(i + 8);
						vector!(i + 12);
						i += 16;
					}
					while i + 4 <= n {
						vector!(i);
						i += 4;
					}
				}
				while i < n {
					out[i].write(x[i] $scalar y[i]);
					i += 1;
				}
			}};
		}
		match op {
			super::FloatOp::Add => apply!(_mm256_add_pd, +),
			super::FloatOp::Sub => apply!(_mm256_sub_pd, -),
			super::FloatOp::Mul => apply!(_mm256_mul_pd, *),
		}
	}
	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) fn masked_all_constant_uninit(
		x: &[f64],
		c: f64,
		out: &mut [core::mem::MaybeUninit<f64>],
	) {
		let n = x.len().min(out.len());
		let vector_end = n & !15;
		let constant = _mm256_set1_pd(c);
		let mut i = 0;
		// SAFETY: bounded four-lane accesses, unaligned loads/stores, and an
		// exclusive output slice; no uninitialized element is ever read.
		unsafe {
			macro_rules! vector {
				($index:expr) => {{
					let value = _mm256_loadu_pd(x.as_ptr().add($index));
					_mm256_storeu_pd(
						out.as_mut_ptr().add($index).cast(),
						_mm256_add_pd(value, constant),
					);
				}};
			}
			while i < vector_end {
				vector!(i);
				vector!(i + 4);
				vector!(i + 8);
				vector!(i + 12);
				i += 16;
			}
			while i + 4 <= n {
				vector!(i);
				i += 4;
			}
		}
		while i < n {
			out[i].write(x[i] + c);
			i += 1;
		}
	}
	macro_rules! masked_uninit_body {
		($x:ident, $y:expr, $c:expr, $out:ident, $masks:ident, $kind:expr) => {{
			let (x, y, c, out, masks): (_, &[f64], f64, _, _) = ($x, $y, $c, $out, $masks);
			let mut i = 0;
			let constant = _mm256_set1_pd(c);
			while i + 16 <= out.len() {
				let bits = _mm256_set1_epi64x((masks[i / 64] >> (i % 64)) as i64);
				macro_rules! vector {
					($offset:expr, $shift:expr) => {{
						let lanes =
							_mm256_set_epi64x(8 << $shift, 4 << $shift, 2 << $shift, 1 << $shift);
						let valid = _mm256_cmpeq_epi64(_mm256_and_si256(bits, lanes), lanes);
						let a = _mm256_loadu_pd(x.as_ptr().add(i + $offset));
						let b = if $kind == 0 {
							constant
						} else {
							_mm256_loadu_pd(y.as_ptr().add(i + $offset))
						};
						let value = match $kind {
							0 | 1 => _mm256_add_pd(a, b),
							2 => _mm256_sub_pd(a, b),
							_ => _mm256_mul_pd(a, b),
						};
						_mm256_storeu_pd(
							out.as_mut_ptr().add(i + $offset).cast(),
							_mm256_and_pd(value, _mm256_castsi256_pd(valid)),
						);
					}};
				}
				vector!(0, 0);
				vector!(4, 4);
				vector!(8, 8);
				vector!(12, 12);
				i += 16;
			}
			while i < out.len() {
				let a = x[i];
				let b = if $kind == 0 { c } else { y[i] };
				let value = match $kind {
					0 | 1 => a + b,
					2 => a - b,
					_ => a * b,
				};
				out[i].write(f64::from_bits(
					value.to_bits() & 0u64.wrapping_sub(masks[i / 64] >> (i % 64) & 1),
				));
				i += 1;
			}
		}};
	}

	#[target_feature(enable = "avx2")]
	pub(super) unsafe fn masked_constant_uninit(
		x: &[f64],
		c: f64,
		out: &mut [core::mem::MaybeUninit<f64>],
		masks: &[u64],
	) {
		masked_uninit_body!(x, &[], c, out, masks, 0);
	}
	#[target_feature(enable = "avx2")]
	pub(super) unsafe fn masked_pair_uninit<const KIND: u8>(
		x: &[f64],
		y: &[f64],
		out: &mut [core::mem::MaybeUninit<f64>],
		masks: &[u64],
	) {
		masked_uninit_body!(x, y, 0.0, out, masks, KIND);
	}

	macro_rules! masked_float_body {
		($x:ident, $y:expr, $c:expr, $out:ident, $masks:ident, $kind:expr) => {{
			let (x, y, c, out, masks): (_, &[f64], f64, _, _) = ($x, $y, $c, $out, $masks);
			let mut i = 0;
			let constant = _mm256_set1_pd(c);
			while i + 16 <= out.len() {
				let bits = _mm256_set1_epi64x((masks[i / 64] >> (i % 64)) as i64);
				macro_rules! vector {
					($offset:expr, $shift:expr) => {{
						let lanes =
							_mm256_set_epi64x(8 << $shift, 4 << $shift, 2 << $shift, 1 << $shift);
						let valid = _mm256_cmpeq_epi64(_mm256_and_si256(bits, lanes), lanes);
						let a = _mm256_loadu_pd(x.as_ptr().add(i + $offset));
						let b = if $kind == 0 {
							constant
						} else {
							_mm256_loadu_pd(y.as_ptr().add(i + $offset))
						};
						let value = match $kind {
							0 | 1 => _mm256_add_pd(a, b),
							2 => _mm256_sub_pd(a, b),
							_ => _mm256_mul_pd(a, b),
						};
						_mm256_storeu_pd(
							out.as_mut_ptr().add(i + $offset),
							_mm256_and_pd(value, _mm256_castsi256_pd(valid)),
						);
					}};
				}
				vector!(0, 0);
				vector!(4, 4);
				vector!(8, 8);
				vector!(12, 12);
				i += 16;
			}
			while i < out.len() {
				let a = x[i];
				let b = if $kind == 0 { c } else { y[i] };
				let value = match $kind {
					0 | 1 => a + b,
					2 => a - b,
					_ => a * b,
				};
				out[i] = f64::from_bits(
					value.to_bits() & 0u64.wrapping_sub(masks[i / 64] >> (i % 64) & 1),
				);
				i += 1;
			}
		}};
	}

	#[target_feature(enable = "avx2")]
	pub(super) unsafe fn masked_float_constant(x: &[f64], c: f64, out: &mut [f64], masks: &[u64]) {
		masked_float_body!(x, &[], c, out, masks, 0);
	}

	#[target_feature(enable = "avx2")]
	pub(super) unsafe fn masked_float_pair<const KIND: u8>(
		x: &[f64],
		y: &[f64],
		out: &mut [f64],
		masks: &[u64],
	) {
		masked_float_body!(x, y, 0.0, out, masks, KIND);
	}

	#[target_feature(enable = "avx2")]
	pub(super) unsafe fn zero_null(out: *mut u64, n: usize, mask: u64) {
		// The safe entry proves n <= 64. Spell out the bounded blocks so
		// their expansion does not depend on interprocedural range inference.
		let zero = _mm256_setzero_si256();
		let one = _mm256_set1_epi64x(1);
		let bits = _mm256_set1_epi64x(mask as i64);
		macro_rules! vector {
			($index:expr) => {{
				let shifts = _mm256_set_epi64x($index + 3, $index + 2, $index + 1, $index);
				let valid =
					_mm256_sub_epi64(zero, _mm256_and_si256(_mm256_srlv_epi64(bits, shifts), one));
				let value = _mm256_loadu_si256(out.add($index as usize).cast());
				_mm256_storeu_si256(
					out.add($index as usize).cast(),
					_mm256_and_si256(value, valid),
				);
			}};
		}
		macro_rules! block {
			($index:expr) => {{
				if n >= $index + 8 {
					vector!($index);
					vector!($index + 4);
				} else {
					let mut i = $index;
					if n >= $index + 4 {
						vector!($index);
						i += 4;
					}
					while i < n {
						*out.add(i) &= 0u64.wrapping_sub(mask >> i & 1);
						i += 1;
					}
					return;
				}
			}};
		}
		block!(0);
		block!(8);
		block!(16);
		block!(24);
		block!(32);
		block!(40);
		block!(48);
		block!(56);
	}

	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) unsafe fn masked<const FUSED: bool>(
		x: *const i64,
		y: *const i64,
		out: *mut i64,
		n: usize,
		c: i64,
		mask: u64,
	) -> bool {
		let zero = _mm256_setzero_si256();
		let one = _mm256_set1_epi64x(1);
		let bits = _mm256_set1_epi64x(mask as i64);
		let mut shifts = _mm256_set_epi64x(3, 2, 1, 0);
		let four = _mm256_set1_epi64x(4);
		let cv = _mm256_set1_epi64x(c);
		let mut acc = zero;
		let mut i = 0;
		while i + 4 <= n {
			// Expand four packed validity bits entirely in vector registers.
			let valid =
				_mm256_sub_epi64(zero, _mm256_and_si256(_mm256_srlv_epi64(bits, shifts), one));
			let a = _mm256_loadu_si256(x.add(i).cast());
			let (value, overflow) = if FUSED {
				let b = _mm256_loadu_si256(y.add(i).cast());
				let product = _mm256_add_epi64(a, a);
				let sum = _mm256_add_epi64(product, b);
				let mul = _mm256_xor_si256(a, product);
				let add =
					_mm256_and_si256(_mm256_xor_si256(product, sum), _mm256_xor_si256(b, sum));
				(sum, _mm256_or_si256(mul, add))
			} else {
				let sum = _mm256_add_epi64(a, cv);
				(
					sum,
					_mm256_and_si256(_mm256_xor_si256(a, sum), _mm256_xor_si256(cv, sum)),
				)
			};
			acc = _mm256_or_si256(acc, _mm256_and_si256(overflow, valid));
			_mm256_storeu_si256(out.add(i).cast(), _mm256_and_si256(value, valid));
			shifts = _mm256_add_epi64(shifts, four);
			i += 4;
		}
		let mut failed = _mm256_movemask_pd(_mm256_castsi256_pd(acc)) != 0;
		while i < n {
			let valid = mask >> i & 1 != 0;
			let (v, f) = if FUSED {
				let (p, m) = (*x.add(i)).overflowing_mul(2);
				let (v, a) = p.overflowing_add(*y.add(i));
				(v, m | a)
			} else {
				(*x.add(i)).overflowing_add(c)
			};
			*out.add(i) = if valid { v } else { 0 };
			failed |= f && valid;
			i += 1;
		}
		failed
	}

	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) fn float_pair(op: super::FloatOp, x: &[f64], y: &[f64], out: &mut [f64]) {
		// Inlining the safe operation-specific loop here permits AVX2 codegen.
		super::float_pair(op, x, y, out);
	}

	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) unsafe fn integer_constant<const SUBTRACT: bool, const REVERSED: bool>(
		x: *const u64,
		out: *mut u64,
		n: usize,
		c: i64,
		mask: Option<u64>,
	) -> bool {
		let cv = _mm256_set1_epi64x(c);
		let mut acc = _mm256_setzero_si256();
		let mut i = 0;
		while i + 4 <= n {
			let value = _mm256_loadu_si256(x.add(i).cast());
			let value = if let Some(mask) = mask {
				let bits = _mm256_set1_epi64x((mask >> i) as i64);
				let lanes = _mm256_set_epi64x(8, 4, 2, 1);
				let valid = _mm256_cmpeq_epi64(_mm256_and_si256(bits, lanes), lanes);
				let neutral = if SUBTRACT { cv } else { _mm256_setzero_si256() };
				_mm256_blendv_epi8(neutral, value, valid)
			} else {
				value
			};
			let (a, b) = if REVERSED { (cv, value) } else { (value, cv) };
			let value = if SUBTRACT {
				_mm256_sub_epi64(a, b)
			} else {
				_mm256_add_epi64(a, b)
			};
			let overflow = if SUBTRACT {
				_mm256_and_si256(_mm256_xor_si256(a, value), _mm256_xor_si256(a, b))
			} else {
				_mm256_and_si256(_mm256_xor_si256(a, value), _mm256_xor_si256(b, value))
			};
			acc = _mm256_or_si256(acc, overflow);
			_mm256_storeu_si256(out.add(i).cast(), value);
			i += 4;
		}
		let mut failed = _mm256_movemask_pd(_mm256_castsi256_pd(acc)) != 0;
		while i < n {
			let a = if mask.is_none_or(|m| m >> i & 1 != 0) {
				*x.add(i) as i64
			} else if SUBTRACT {
				c
			} else {
				0
			};
			let (v, f) = if !SUBTRACT {
				a.overflowing_add(c)
			} else if REVERSED {
				c.overflowing_sub(a)
			} else {
				a.overflowing_sub(c)
			};
			*out.add(i) = v as u64;
			failed |= f;
			i += 1;
		}
		failed
	}

	// Separate write-only entry: the published initialized body below stays
	// unchanged, with no new callers from the output owner.
	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) unsafe fn add_constant(x: *const i64, out: *mut i64, n: usize, c: i64) -> bool {
		let cv = _mm256_set1_epi64x(c);
		let mut acc = _mm256_setzero_si256();
		let mut i = 0;
		let vector_end = n & !7;
		if c >= 0 {
			let limit = _mm256_set1_epi64x(i64::MAX - c);
			macro_rules! vector {
				($index:expr) => {{
					let a = _mm256_loadu_si256(x.add($index).cast());
					acc = _mm256_or_si256(acc, _mm256_cmpgt_epi64(a, limit));
					_mm256_storeu_si256(out.add($index).cast(), _mm256_add_epi64(a, cv));
				}};
			}
			while i < vector_end {
				vector!(i);
				vector!(i + 4);
				i += 8;
			}
			if i + 4 <= n {
				vector!(i);
				i += 4;
			}
		} else {
			let limit = _mm256_set1_epi64x(i64::MIN - c);
			macro_rules! vector {
				($index:expr) => {{
					let a = _mm256_loadu_si256(x.add($index).cast());
					acc = _mm256_or_si256(acc, _mm256_cmpgt_epi64(limit, a));
					_mm256_storeu_si256(out.add($index).cast(), _mm256_add_epi64(a, cv));
				}};
			}
			while i < vector_end {
				vector!(i);
				vector!(i + 4);
				i += 8;
			}
			if i + 4 <= n {
				vector!(i);
				i += 4;
			}
		}
		let mut fail = _mm256_movemask_pd(_mm256_castsi256_pd(acc)) != 0;
		while i < n {
			let (v, f) = (*x.add(i)).overflowing_add(c);
			*out.add(i) = v;
			fail |= f;
			i += 1;
		}
		fail
	}
	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) unsafe fn add_constant_uninit(
		x: *const i64,
		out: *mut i64,
		n: usize,
		c: i64,
	) -> bool {
		let cv = _mm256_set1_epi64x(c);
		let mut acc = _mm256_setzero_si256();
		let mut i = 0;
		let vector_end = n & !7;
		if c >= 0 {
			let limit = _mm256_set1_epi64x(i64::MAX - c);
			macro_rules! vector {
				($index:expr) => {{
					let a = _mm256_loadu_si256(x.add($index).cast());
					acc = _mm256_or_si256(acc, _mm256_cmpgt_epi64(a, limit));
					_mm256_storeu_si256(out.add($index).cast(), _mm256_add_epi64(a, cv));
				}};
			}
			while i < vector_end {
				vector!(i);
				vector!(i + 4);
				i += 8;
			}
			if i + 4 <= n {
				vector!(i);
				i += 4;
			}
		} else {
			let limit = _mm256_set1_epi64x(i64::MIN - c);
			macro_rules! vector {
				($index:expr) => {{
					let a = _mm256_loadu_si256(x.add($index).cast());
					acc = _mm256_or_si256(acc, _mm256_cmpgt_epi64(limit, a));
					_mm256_storeu_si256(out.add($index).cast(), _mm256_add_epi64(a, cv));
				}};
			}
			while i < vector_end {
				vector!(i);
				vector!(i + 4);
				i += 8;
			}
			if i + 4 <= n {
				vector!(i);
				i += 4;
			}
		}
		let mut fail = _mm256_movemask_pd(_mm256_castsi256_pd(acc)) != 0;
		while i < n {
			let (v, f) = (*x.add(i)).overflowing_add(c);
			*out.add(i) = v;
			fail |= f;
			i += 1;
		}
		fail
	}
	// Separate write-only entry: the published initialized body below stays
	// unchanged, with no new callers from the output owner.
	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) unsafe fn fused(x: *const i64, y: *const i64, out: *mut i64, n: usize) -> bool {
		let mut acc = _mm256_setzero_si256();
		let mut i = 0;
		let vector_end = n & !7;
		macro_rules! vector {
			($index:expr) => {{
				let a = _mm256_loadu_si256(x.add($index).cast());
				let b = _mm256_loadu_si256(y.add($index).cast());
				let product = _mm256_add_epi64(a, a);
				let sum = _mm256_add_epi64(product, b);
				let mul = _mm256_xor_si256(a, product);
				let add =
					_mm256_and_si256(_mm256_xor_si256(product, sum), _mm256_xor_si256(b, sum));
				acc = _mm256_or_si256(acc, _mm256_or_si256(mul, add));
				_mm256_storeu_si256(out.add($index).cast(), sum);
			}};
		}
		while i < vector_end {
			vector!(i);
			vector!(i + 4);
			i += 8;
		}
		if i + 4 <= n {
			vector!(i);
			i += 4;
		}
		let mut fail = _mm256_movemask_pd(_mm256_castsi256_pd(acc)) != 0;
		while i < n {
			let (p, m) = (*x.add(i)).overflowing_mul(2);
			let (v, a) = p.overflowing_add(*y.add(i));
			*out.add(i) = v;
			fail |= m | a;
			i += 1;
		}
		fail
	}
	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) unsafe fn fused_uninit(
		x: *const i64,
		y: *const i64,
		out: *mut i64,
		n: usize,
	) -> bool {
		let mut acc = _mm256_setzero_si256();
		let mut i = 0;
		let vector_end = n & !7;
		macro_rules! vector {
			($index:expr) => {{
				let a = _mm256_loadu_si256(x.add($index).cast());
				let b = _mm256_loadu_si256(y.add($index).cast());
				let product = _mm256_add_epi64(a, a);
				let sum = _mm256_add_epi64(product, b);
				let mul = _mm256_xor_si256(a, product);
				let add =
					_mm256_and_si256(_mm256_xor_si256(product, sum), _mm256_xor_si256(b, sum));
				acc = _mm256_or_si256(acc, _mm256_or_si256(mul, add));
				_mm256_storeu_si256(out.add($index).cast(), sum);
			}};
		}
		while i < vector_end {
			vector!(i);
			vector!(i + 4);
			i += 8;
		}
		if i + 4 <= n {
			vector!(i);
			i += 4;
		}
		let mut fail = _mm256_movemask_pd(_mm256_castsi256_pd(acc)) != 0;
		while i < n {
			let (p, m) = (*x.add(i)).overflowing_mul(2);
			let (v, a) = p.overflowing_add(*y.add(i));
			*out.add(i) = v;
			fail |= m | a;
			i += 1;
		}
		fail
	}

	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) fn floats(x: &[f64], c: f64, out: &mut [f64]) {
		for (&x, out) in x.iter().zip(out) {
			*out = x + c;
		}
	}
	#[target_feature(enable = "avx2")]
	#[inline(never)]
	pub(super) fn bits(x: &[u8], out: &mut [u8]) {
		for (&x, out) in x.iter().zip(out) {
			*out = !x;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::Engine;
	use std::vec::Vec;
	#[test]
	fn extrema_fault_positions_and_output_canaries() {
		for force in [true, false] {
			let engine = Engine::new(force);
			if force {
				assert!(!engine.avx2());
			}
			for size in [0, 1, 3, 4, 7, 31, 32, 33, 1024, 1025] {
				for c in [i64::MIN, -37, -1, 0, 1, 37, i64::MAX] {
					let input: Vec<_> = (0..size)
						.map(|i| [i64::MIN, -1, 0, 1, i64::MAX][i % 5])
						.collect();
					let mut out = std::vec![719; size + 2];
					let failed = engine.add(&input, c, &mut out[1..size + 1]);
					assert_eq!(failed, input.iter().any(|x| x.checked_add(c).is_none()));
					for (x, actual) in input.iter().zip(&out[1..size + 1]) {
						assert_eq!(*actual, x.wrapping_add(c));
					}
					assert_eq!((out[0], out[size + 1]), (719, 719));
				}
			}
			for fault in 0..if cfg!(miri) { 9 } else { 1027 } {
				let mut x = std::vec![1; 1027];
				let y = std::vec![1; 1027];
				let mut out = std::vec![0; 1027];
				x[fault] = i64::MAX;
				assert!(engine.fused(&x, &y, &mut out));
			}
		}
	}
	#[test]
	fn safe_float_and_bit_loops_match_portable() {
		for force in [true, false] {
			let engine = Engine::new(force);
			let x = [
				0.0,
				-0.0,
				f64::INFINITY,
				f64::NEG_INFINITY,
				f64::NAN,
				3.5,
				-2.0,
			];
			let mut out = [0.0; 7];
			engine.floats(&x, 1.0, &mut out);
			for (x, out) in x.into_iter().zip(out) {
				if x.is_nan() {
					assert!(out.is_nan());
				} else {
					assert_eq!(out.to_bits(), (x + 1.0).to_bits());
				}
			}
			for len in 0..67 {
				let x = std::vec![0xa5; len];
				let mut out = std::vec![0; len];
				engine.bits(&x, &mut out);
				assert!(out.iter().all(|&x| x == 0x5a));
			}
		}
	}
}

#[cfg(test)]
mod masked_tests {
	use super::*;

	#[test]
	fn masked_extrema_every_lane_tail_and_canaries() {
		for force in [true, false] {
			let engine = Engine::new(force);
			let lengths: std::vec::Vec<usize> = if cfg!(miri) {
				std::vec![1, 3, 4, 7, 31, 32, 63, 64]
			} else {
				(1..=64).collect()
			};
			for n in lengths {
				for fault in 0..n {
					let mut x = std::vec![1; n];
					let y = std::vec![0; n];
					x[fault] = i64::MAX;
					for mask in [u64::MAX, !(1u64 << fault), 0, 0xaaaaaaaaaaaaaaaa] {
						let mut out = std::vec![719; n + 2];
						for fused in [false, true] {
							let failed = if fused {
								engine.masked_fused(&x, &y, &mut out[1..n + 1], mask)
							} else {
								engine.masked_add(&x, 1, &mut out[1..n + 1], mask)
							};
							assert_eq!(failed, mask >> fault & 1 != 0);
							for (i, &x) in x.iter().enumerate() {
								let expected = if mask >> i & 1 == 0 {
									0
								} else if fused {
									x.wrapping_mul(2)
								} else {
									x.wrapping_add(1)
								};
								assert_eq!(out[1 + i], expected);
							}
							assert_eq!((out[0], out[n + 1]), (719, 719));
						}
					}
				}
			}
			for c in [i64::MIN, -37, -1, 0, 1, 37, i64::MAX] {
				let x = [i64::MIN, i64::MAX, 0, -1, 1, 3, i64::MIN];
				for mask in [0, 0x55, 0xaa, u64::MAX] {
					let mut out = [0; 7];
					let failed = engine.masked_add(&x, c, &mut out, mask);
					assert_eq!(
						failed,
						x.iter()
							.enumerate()
							.any(|(i, x)| mask >> i & 1 != 0 && x.checked_add(c).is_none())
					);
				}
			}
		}
	}

	#[test]
	fn typed_general_multiply_and_float_pairs() {
		let x = [i64::MIN, i64::MAX, 0, -1, 1, 1 << 40, -(1 << 40)];
		let y = [-1, 3, 7, i64::MIN, i64::MAX, 3, 3];
		let a = x.map(|v| v as u64);
		let b = y.map(|v| v as u64);
		let mut output = [0; 7];
		assert!(checked_mul(&a, &b, &mut output));
		for i in 0..x.len() {
			assert_eq!(output[i] as i64, x[i].wrapping_mul(y[i]));
		}
		for force in [true, false] {
			let engine = Engine::new(force);
			let x = [
				0.0,
				-0.0,
				f64::INFINITY,
				f64::NEG_INFINITY,
				f64::NAN,
				3.5,
				-2.0,
			];
			let y = [-0.0, 0.0, f64::NEG_INFINITY, -1.0, 1.0, 1.25, -3.5];
			for op in [FloatOp::Add, FloatOp::Sub, FloatOp::Mul] {
				let mut out = [719.0; 9];
				engine.float_pair(op, &x, &y, &mut out[1..8]);
				for i in 0..7 {
					let expected = match op {
						FloatOp::Add => x[i] + y[i],
						FloatOp::Sub => x[i] - y[i],
						FloatOp::Mul => x[i] * y[i],
					};
					if expected.is_nan() {
						assert!(out[i + 1].is_nan());
					} else {
						assert_eq!(out[i + 1].to_bits(), expected.to_bits());
					}
				}
				assert_eq!((out[0], out[8]), (719.0, 719.0));
			}
		}
	}
}

#[cfg(test)]
mod pair_tests {
	use super::Engine;
	#[test]
	fn checked_add_pairs_extrema_fault_lanes_and_tails() {
		for force in [true, false] {
			let engine = Engine::new(force);
			for n in [0, 1, 3, 4, 5, 7, 63, 64, 65, 1024, 1025] {
				let extrema = [i64::MIN, -1, 0, 1, i64::MAX];
				for shift in 0..5 {
					let x: std::vec::Vec<_> = (0..n).map(|i| extrema[i % 5] as u64).collect();
					let y: std::vec::Vec<_> =
						(0..n).map(|i| extrema[(i + shift) % 5] as u64).collect();
					let mut out = std::vec![719; n + 2];
					let failed = engine.add_pair(&x, &y, &mut out[1..n + 1]);
					let mut direct = std::vec![719i64; n + 2];
					assert_eq!(
						engine.add_pair(&x, &y, super::i64_words_mut(&mut direct[1..n + 1])),
						failed
					);
					assert_eq!((direct[0], direct[n + 1]), (719, 719));
					for (a, b) in direct[1..n + 1].iter().zip(&out[1..n + 1]) {
						assert_eq!(*a as u64, *b);
					}
					assert_eq!(
						failed,
						x.iter()
							.zip(&y)
							.any(|(&a, &b)| (a as i64).checked_add(b as i64).is_none())
					);
					for (i, (&a, &b)) in x.iter().zip(&y).enumerate() {
						assert_eq!(out[i + 1], a.wrapping_add(b));
					}
					assert_eq!((out[0], out[n + 1]), (719, 719));
				}
			}
			for fault in 0..67 {
				for (a, b) in [(i64::MAX, 1), (i64::MIN, -1)] {
					let mut x = [0; 67];
					let mut y = [0; 67];
					x[fault] = a as u64;
					y[fault] = b as u64;
					assert!(engine.add_pair(&x, &y, &mut [0; 67]));
				}
			}
		}
	}
}

#[cfg(test)]
mod constant_tests {
	use super::Engine;
	#[test]
	fn literal_add_sub_masked_neutral_values() {
		for c in [i64::MIN, -1, 0, 1, i64::MAX] {
			for n in [0usize, 1, 4, 7, 63, 64] {
				let x: std::vec::Vec<_> = (0..n + 2)
					.map(|i| [i64::MIN, i64::MAX, 0, 1][i % 4] as u64)
					.collect();
				for mask in [0, u64::MAX, 0xaaaaaaaaaaaaaaaa, 0x831471bb02f356ad] {
					for force in [true, false] {
						let engine = Engine::new(force);
						for op in 0..3 {
							let mut out = std::vec![719; n+2];
							let failed = match op {
								0 => engine.add_words_constant(
									&x[1..n + 1],
									c,
									&mut out[1..n + 1],
									Some(mask),
								),
								1 => engine.sub_constant::<false>(
									&x[1..n + 1],
									c,
									&mut out[1..n + 1],
									Some(mask),
								),
								_ => engine.sub_constant::<true>(
									&x[1..n + 1],
									c,
									&mut out[1..n + 1],
									Some(mask),
								),
							};
							let mut expected_fault = false;
							for i in 0..n {
								let valid = mask >> i & 1 != 0;
								let a = if valid {
									x[i + 1] as i64
								} else if op == 0 {
									0
								} else {
									c
								};
								let (value, fault) = match op {
									0 => a.overflowing_add(c),
									1 => a.overflowing_sub(c),
									_ => c.overflowing_sub(a),
								};
								assert_eq!(out[i + 1], value as u64);
								assert!(valid || !fault);
								expected_fault |= fault;
							}
							assert_eq!(failed, expected_fault);
							assert_eq!((out[0], out[n + 1]), (719, 719));
						}
					}
				}
			}
		}
	}

	#[test]
	fn literal_add_sub_signed_boundaries_and_tails() {
		for c in [i64::MIN, i64::MIN + 1, -37, -1, 0, 1, 37, i64::MAX] {
			let mut samples = std::vec![i64::MIN, i64::MAX, -1, 0, 1];
			for bound in [
				i128::from(i64::MIN) - i128::from(c),
				i128::from(i64::MAX) - i128::from(c),
				i128::from(i64::MIN) + i128::from(c),
				i128::from(i64::MAX) + i128::from(c),
				i128::from(c) - i128::from(i64::MIN),
				i128::from(c) - i128::from(i64::MAX),
			] {
				for delta in -1..=1 {
					if let Ok(value) = i64::try_from(bound + delta) {
						samples.push(value);
					}
				}
			}
			for force in [true, false] {
				let engine = Engine::new(force);
				for n in [0, 1, 3, 4, 7, 31, 64, 67] {
					for &value in &samples {
						let x = std::vec![value as u64; n + 2];
						for op in 0..3 {
							let mut out = std::vec![719; n + 2];
							let dest = &mut out[1..n + 1];
							let (failed, (expected, overflow)) = match op {
								0 => (
									engine.add_words_constant(&x[1..n + 1], c, dest, None),
									value.overflowing_add(c),
								),
								1 => (
									engine.sub_constant::<false>(&x[1..n + 1], c, dest, None),
									value.overflowing_sub(c),
								),
								_ => (
									engine.sub_constant::<true>(&x[1..n + 1], c, dest, None),
									c.overflowing_sub(value),
								),
							};
							assert_eq!(failed, n != 0 && overflow);
							assert!(dest.iter().all(|&v| v == expected as u64));
							assert_eq!((out[0], out[n + 1]), (719, 719));
						}
					}
				}
			}
		}
	}

	#[test]
	fn literal_multiply_signed_boundaries_and_tails() {
		for c in [
			i64::MIN,
			-(1i64 << 32),
			-4294967295,
			-37,
			-3,
			-1,
			0,
			1,
			3,
			37,
			4294967295,
			1i64 << 32,
			i64::MAX,
		] {
			let mut samples = std::vec![i64::MIN, i64::MAX, -1, 0, 1];
			if c != 0 {
				for bound in [
					i128::from(i64::MIN) / i128::from(c),
					i128::from(i64::MAX) / i128::from(c),
				] {
					for delta in -1..=1 {
						if let Ok(value) = i64::try_from(bound + delta) {
							samples.push(value);
						}
					}
				}
			}
			for force in [true, false] {
				let engine = Engine::new(force);
				for n in [0, 1, 3, 4, 7, 31, 64, 67] {
					for &value in &samples {
						let x = std::vec![value as u64; n];
						let mut out = std::vec![719; n + 2];
						assert_eq!(
							engine.mul_constant(&x, c, &mut out[1..n + 1]),
							n != 0 && value.checked_mul(c).is_none()
						);
						assert!(out[1..n + 1]
							.iter()
							.all(|&v| v == value.wrapping_mul(c) as u64));
						assert_eq!((out[0], out[n + 1]), (719, 719));
					}
				}
			}
		}
	}
}

#[cfg(test)]
mod zero_null_tests {
	use super::Engine;

	#[test]
	fn preserves_all_valid_bits_and_clears_nulls_with_tails() {
		for force in [true, false] {
			let engine = Engine::new(force);
			for n in 0..=64 {
				for mask in [0, u64::MAX, 0xaaaaaaaaaaaaaaaa, 0x3141592653589793] {
					let mut integers = [i64::MIN + 1; 66];
					engine.zero_i64(&mut integers[1..n + 1], mask);
					for (i, &integer) in integers.iter().enumerate() {
						let keep = i == 0 || i > n || mask >> (i - 1) & 1 != 0;
						assert_eq!(integer, if keep { i64::MIN + 1 } else { 0 });
					}
				}
			}
		}
	}
}

#[cfg(test)]
mod masked_float_block_tests {
	use super::{Engine, FloatOp, FloatRhs};
	use std::vec::Vec;

	#[test]
	fn fused_masked_float_blocks_match_portable_bits_and_canaries() {
		for n in [0usize, 1, 3, 4, 15, 16, 17, 63, 64, 65, 1023, 1024] {
			let patterns = [0, u64::MAX, 0xaaaaaaaaaaaaaaaa, 0x3141592653589793];
			for pattern in patterns {
				let masks = std::vec![pattern; n.div_ceil(64)];
				let samples = [
					0.0,
					-0.0,
					1.25,
					-3.5,
					f64::INFINITY,
					f64::NEG_INFINITY,
					f64::from_bits(0xfff8000000000001),
				];
				let x: Vec<_> = (0..n).map(|i| samples[i % samples.len()]).collect();
				let y: Vec<_> = (0..n).map(|i| samples[(i + 2) % samples.len()]).collect();
				for op in [FloatOp::Add, FloatOp::Sub, FloatOp::Mul] {
					for rhs in [FloatRhs::Column(op, &y), FloatRhs::AddConstant(1.0)] {
						let mut portable = std::vec![719.0; n + 2];
						let mut auto = portable.clone();
						Engine::new(true).masked_floats(&x, rhs, &mut portable[1..n + 1], &masks);
						Engine::new(false).masked_floats(&x, rhs, &mut auto[1..n + 1], &masks);
						for i in 0..n + 2 {
							// Arithmetic NaN payload/sign bits are not deterministic in Rust.
							// Keep exact bits for finite values, infinities, signed zero,
							// null payloads and canaries.
							if portable[i].is_nan() {
								assert!(auto[i].is_nan(), "lane {i}, n {n}");
							} else {
								assert_eq!(
									auto[i].to_bits(),
									portable[i].to_bits(),
									"lane {i}, n {n}"
								);
							}
						}
						assert_eq!((auto[0], auto[n + 1]), (719.0, 719.0));
						for i in 0..n {
							if masks[i / 64] >> (i % 64) & 1 == 0 {
								assert_eq!(auto[i + 1].to_bits(), 0);
							}
						}
					}
				}
			}
		}
	}
}

#[cfg(test)]
mod borrowed_view_tests {
	use super::*;
	#[test]
	fn bit_views_preserve_storage_extents_and_all_patterns() {
		let mut ints = [719, i64::MIN, -1, 0, i64::MAX, 719];
		let source = &ints[1..5];
		assert_eq!(i64_words(source).as_ptr().cast::<i64>(), source.as_ptr());
		assert_eq!(i64_words(source), &[1 << 63, u64::MAX, 0, i64::MAX as u64]);
		i64_words_mut(&mut ints[1..5]).copy_from_slice(&[0, u64::MAX, 1 << 63, 1]);
		assert_eq!(ints, [719, 0, -1, i64::MIN, 1, 719]);
		let patterns = [0u64, 1 << 63, 0x7ff0000000000001, 0xffffffffffffffff];
		let mut floats = [719.0; 6];
		f64_words_mut(&mut floats[1..5]).copy_from_slice(&patterns);
		assert_eq!(f64_words(&floats[1..5]), patterns);
		assert_eq!(f64_words(&floats).as_ptr().cast::<f64>(), floats.as_ptr());
		assert_eq!((floats[0], floats[5]), (719.0, 719.0));
		assert!(i64_words(&[]).is_empty());
		assert!(f64_words_mut(&mut []).is_empty());
	}
}

#[cfg(test)]
mod write_only_tests {
	use super::*;
	use std::{vec, vec::Vec};

	#[test]
	fn f64_output_masked_writers_preserve_bits_and_tails() {
		for n in [0, 1, 7, 31, 63, 64] {
			for mask in [0, u64::MAX, 0x5555_5555_5555_5555, 0x8000_0000_0000_0001] {
				let bits = [0x7ff8_1234_5678_9abc, (-0.0f64).to_bits()];
				let words: Vec<_> = (0..n).map(|i| bits[i % 2]).collect();
				let floats: Vec<_> = words.iter().map(|v| f64::from_bits(*v)).collect();
				let mut owner = NumericOutput::<f64>::new(Vec::with_capacity(n * 3), n * 3);
				owner.copy_bits_masked(&words, mask);
				owner.copy_values_masked(&floats, mask);
				owner.fill_values_masked(n, f64::from_bits(bits[0]), mask);
				let output = owner.finish();
				for i in 0..n {
					let expected = if mask >> i & 1 != 0 { words[i] } else { 0 };
					assert_eq!(output[i].to_bits(), expected);
					assert_eq!(output[n + i].to_bits(), expected);
					assert_eq!(
						output[n * 2 + i].to_bits(),
						if mask >> i & 1 != 0 { bits[0] } else { 0 }
					);
				}
			}
		}
		let mut owner = NumericOutput::<f64>::new(Vec::with_capacity(65), 65);
		assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
			|| owner.fill_values_masked(65, 1.0, u64::MAX)
		))
		.is_err());
		assert_eq!(owner.written, 0);
	}

	#[test]
	fn f64_output_copy_fill_and_partial_drop() {
		for n in [0, 1, 63, 64, 65, 1025] {
			let bits = vec![0x7ff8_1234_5678_9abcu64; n];
			let mut owner = NumericOutput::<f64>::new(Vec::with_capacity(n * 3), n * 3);
			owner.copy_bits(&bits);
			owner.copy_values(&vec![-0.0; n]);
			owner.fill_values(n, 0.0);
			let values = owner.finish();
			assert!(values[..n].iter().all(|v| v.to_bits() == bits[0]));
			assert!(values[n..n * 2]
				.iter()
				.all(|v| v.to_bits() == (-0.0f64).to_bits()));
			assert!(values[n * 2..].iter().all(|v| v.to_bits() == 0));
		}
		let mut partial = NumericOutput::<f64>::new(Vec::with_capacity(3), 3);
		partial.copy_bits(&[1]);
		assert_eq!(partial.values.len(), 0);
		drop(partial);
		let mut partial = NumericOutput::<f64>::new(Vec::with_capacity(3), 3);
		partial.fill_values(1, 0.0);
		assert!(std::panic::catch_unwind(|| partial.finish()).is_err());
		let mut overrun = NumericOutput::<f64>::new(Vec::with_capacity(1), 1);
		assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
			|| overrun.copy_values(&[1.0, 2.0])
		))
		.is_err());
		assert_eq!(overrun.written, 0);
	}

	#[test]
	fn output_owner_rejects_incomplete_publication_and_keeps_allocation() {
		let owner = NumericOutput::<i64>::new(Vec::with_capacity(3), 3);
		assert!(std::panic::catch_unwind(|| owner.finish()).is_err());
		let values = Vec::<i64>::with_capacity(3);
		let pointer = values.as_ptr();
		let mut owner = NumericOutput::new(values, 3);
		assert!(!owner.add(Engine::new(true), &[1], 2));
		assert!(!owner.add(Engine::new(true), &[3, 4], 2));
		let values = owner.finish();
		assert_eq!(pointer, values.as_ptr());
		assert_eq!(values, [3, 5, 6]);
	}

	#[test]
	fn every_numeric_writer_initializes_tails_and_preserves_guards() {
		for force in [true, false] {
			let engine = Engine::new(force);
			for n in (0..=33).chain([63, 64, 65, 1023, 1024, 1025]) {
				let x: Vec<i64> = (0..n)
					.map(|i| if i == 0 { i64::MAX } else { i as i64 })
					.collect();
				let y = vec![1i64; n];
				let mut out = vec![MaybeUninit::new(-17); n + 2];
				let failed = engine.add_uninit(&x, 1, &mut out[1..n + 1]);
				assert_eq!(failed, n != 0);
				// SAFETY: guards started initialized; the writer fills its whole slice.
				let values: Vec<_> = out.iter().map(|v| unsafe { v.assume_init() }).collect();
				assert_eq!(values[0], -17);
				assert_eq!(values[n + 1], -17);
				assert_eq!(
					&values[1..n + 1],
					x.iter().map(|x| x.wrapping_add(1)).collect::<Vec<_>>()
				);
				let mut raw = vec![MaybeUninit::uninit(); n];
				engine.fused_uninit(&x, &y, &mut raw);
				for (i, v) in raw.iter().enumerate() {
					// SAFETY: successful return writes every lane, even on overflow.
					assert_eq!(
						unsafe { v.assume_init() },
						x[i].wrapping_mul(2).wrapping_add(1)
					);
				}
				let x: Vec<_> = (0..n)
					.map(|i| if i == 0 { -0.0 } else { i as f64 })
					.collect();
				let y = vec![2.0; n];
				let mut raw = vec![MaybeUninit::uninit(); n];
				engine.floats_uninit(&x, 1.0, &mut raw);
				for (x, v) in x.iter().zip(&raw) {
					// SAFETY: every lane was written by floats_uninit.
					assert_eq!(unsafe { v.assume_init() }.to_bits(), (x + 1.0).to_bits());
				}
				for op in [FloatOp::Add, FloatOp::Sub, FloatOp::Mul] {
					engine.float_pair_uninit(op, &x, &y, &mut raw);
					for (x, v) in x.iter().zip(&raw) {
						let expected = match op {
							FloatOp::Add => x + 2.0,
							FloatOp::Sub => x - 2.0,
							FloatOp::Mul => x * 2.0,
						};
						// SAFETY: every lane was written by float_pair_uninit.
						assert_eq!(unsafe { v.assume_init() }.to_bits(), expected.to_bits());
					}
				}
			}
		}
	}
}

#[cfg(test)]
mod explicit_block_tests {
	use super::*;
	use std::vec::Vec;

	#[test]
	fn block_remainders_extrema_offsets_and_guards() {
		let portable = Engine::new(true);
		let native = Engine::new(false);
		for n in (0..=17).chain([31, 32, 33, 63, 64, 65, 1023, 1024, 1025]) {
			for shift in 0..5 {
				let cases = [i64::MIN, i64::MAX, -1, 0, 1];
				let x: Vec<_> = (0..n + 3).map(|i| cases[(i + shift) % 5]).collect();
				let y: Vec<_> = (0..n + 5).map(|i| cases[(i + shift + 2) % 5]).collect();
				let (x, y) = (&x[1..n + 1], &y[3..n + 3]);
				for c in [i64::MIN, -1, 0, 1, i64::MAX] {
					let mut a = std::vec![713; n + 2];
					let mut b = a.clone();
					assert_eq!(
						portable.add(x, c, &mut a[1..n + 1]),
						native.add(x, c, &mut b[1..n + 1])
					);
					assert_eq!(a, b);
					assert_eq!((b[0], b[n + 1]), (713, 713));
				}
				let mut a = std::vec![713; n + 2];
				let mut b = a.clone();
				assert_eq!(
					portable.fused(x, y, &mut a[1..n + 1]),
					native.fused(x, y, &mut b[1..n + 1])
				);
				assert_eq!(a, b);
				assert_eq!((b[0], b[n + 1]), (713, 713));
				let mut a = std::vec![713u64; n + 2];
				let mut b = a.clone();
				assert_eq!(
					portable.add_pair(i64_words(x), i64_words(y), &mut a[1..n + 1]),
					native.add_pair(i64_words(x), i64_words(y), &mut b[1..n + 1])
				);
				assert_eq!(a, b);
				assert_eq!((b[0], b[n + 1]), (713, 713));
			}
		}
	}

	#[test]
	fn null_mask_blocks_remainders_and_guards() {
		for n in 0..=64 {
			for mask in [0, u64::MAX, 0xaaaa_aaaa_aaaa_aaaa, 0x1234_5678_9abc_def0] {
				let mut a: Vec<_> = (0..n + 2).map(|i| i as i64 + 1).collect();
				let mut b = a.clone();
				Engine::new(true).zero_i64(&mut a[1..n + 1], mask);
				Engine::new(false).zero_i64(&mut b[1..n + 1], mask);
				assert_eq!(a, b);
				assert_eq!((b[0], b[n + 1]), (1, n as i64 + 2));
			}
		}
	}
}

#[cfg(test)]
mod packed_i64_comparison_tests {
	use super::*;

	#[test]
	fn full_words_parity_and_untouched_tails() {
		if std::env::var_os("RNX_REQUIRE_AVX2").is_some() {
			assert!(
				Engine::new(false).avx2(),
				"required hardware path unavailable"
			);
		}
		let values = [i64::MIN, i64::MAX, -1, 0, 1, 2, -2, 7];
		for len in [0usize, 1, 3, 4, 5, 63, 64, 65, 1023, 1024, 1025] {
			let a: std::vec::Vec<_> = (0..len + 3).map(|i| values[i % 8]).collect();
			let b: std::vec::Vec<_> = (0..len + 5).map(|i| values[(i * 3 + 1) % 8]).collect();
			for op in [
				I64Comparison::Eq,
				I64Comparison::Ne,
				I64Comparison::Lt,
				I64Comparison::Le,
				I64Comparison::Gt,
				I64Comparison::Ge,
			] {
				for (x, y) in [
					(
						I64CompareInput::Column(&a[3..]),
						I64CompareInput::Column(&b[5..]),
					),
					(
						I64CompareInput::Column(&a[3..]),
						I64CompareInput::Constant(i64::MIN),
					),
					(
						I64CompareInput::Constant(i64::MAX),
						I64CompareInput::Column(&b[5..]),
					),
					(I64CompareInput::Constant(-1), I64CompareInput::Constant(0)),
				] {
					for force_scalar in [true, false] {
						let engine = Engine::new(force_scalar);
						let mut out = std::vec![0xdead_beef_dead_beef; len.div_ceil(64) + 1];
						let done = engine.packed_i64_comparison(op, x, y, &mut out, len);
						assert_eq!(done, engine.avx2().then_some(len / 64 * 64));
						let completed = done.unwrap_or(0);
						for (word, &actual) in out.iter().enumerate() {
							if word >= completed / 64 {
								assert_eq!(actual, 0xdead_beef_dead_beef);
								continue;
							}
							let lane = |v: I64CompareInput<'_>, i| match v {
								I64CompareInput::Column(v) => v[i],
								I64CompareInput::Constant(v) => v,
							};
							let expected = (0..64).fold(0, |bits, bit| {
								bits | (u64::from(
									op.scalar(lane(x, word * 64 + bit), lane(y, word * 64 + bit)),
								) << bit)
							});
							assert_eq!(actual, expected, "{op:?} len={len} word={word}");
						}
					}
				}
			}
		}
	}

	#[test]
	#[should_panic]
	fn refuses_short_input_before_dispatch() {
		Engine::new(true).packed_i64_comparison(
			I64Comparison::Eq,
			I64CompareInput::Column(&[1]),
			I64CompareInput::Constant(1),
			&mut [0],
			64,
		);
	}

	#[test]
	#[should_panic]
	fn refuses_short_output_before_dispatch() {
		Engine::new(true).packed_i64_comparison(
			I64Comparison::Eq,
			I64CompareInput::Constant(1),
			I64CompareInput::Constant(1),
			&mut [],
			1,
		);
	}
}
