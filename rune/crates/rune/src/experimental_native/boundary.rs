//! THE UNSAFE BOUNDARY of the native tier. Since P2a the production region cache
//! (`experimental_core::region::cache`, feature `native-code`) loads and calls it;
//! before that only tests did.
//!
//! Ownership and lifetime:
//!
//! - A [`NativeRegion`] owns its `JITModule` (and with it the executable memory) for its
//!   whole life. Only a lifetime-bound writer or count capability can share its audited code.
//! - The only way to obtain one is [`NativeRegion::load`] from a
//!   [`Compiled`](super::lower::Compiled), a sealed capability that only `lower::compile`
//!   constructs, after every gate passed: its fields are private, so safe code elsewhere in
//!   the crate cannot forge or alter one. The audited bytes are exactly the bytes copied
//!   into executable memory (`define_function_bytes`), with no relocations. The test-only
//!   machine-gate diagnostic returns a `Listing`, which cannot be loaded.
//! - `Drop` frees the module's memory with `JITModule::free_memory`. `call` borrows `&self`
//!   and cannot outlive the region, so no call can run after (or during) the free.
//! - The raw entry pointer makes the type `!Send` and `!Sync`: a region is used only on the
//!   thread that loaded it. Cranelift's `JITModule` is itself `!Sync` (it holds a
//!   `RefCell`). The capability borrows the owner and never dereferences its module.
//!
//! Safety argument of the call (all must hold; each is established by safe code):
//!
//! 1. The code was produced by `lower::compile` for this region's cell count with the
//!    shared ISA flags, passed the IR and machine audits (no trap site, no call, no
//!    relocation, no divide instruction; B1: every IR-level load/store is one whole,
//!    aligned 8-byte cell of `buf[0..cells]` permitted by the region's per-cell map, or one
//!    whole record field permitted by the per-field table, at a constant offset; N2
//!    additionally admits snapshot + 8 * select_spectre_guard(index < len, index, 0),
//!    proved by the narrow dataflow audit before AND after optimization), and was
//!    finalized read+execute by
//!    `JITModule::finalize_definitions`. The machine code also touches memory the IR does
//!    not name: backend stack spills in its own frame and read-only constant pools in the
//!    same code allocation.
//!
//! Cranelift is a TRUSTED code generator here. The textual VCode checks and the external
//! fixture disassembly corroborate the contract; they are not a general proof that the
//! machine code is safe.
//! 2. The signature is `extern "C" fn(*mut i64, *mut ExitRecord) -> u32` under System V,
//!    which is the signature `lower::signature` declares to Cranelift. N2's separate
//!    collection entry appends `(*mut i64, u64)` for the private snapshot and length.
//!    The read-only pair entry appends two read-only base/length pairs. Both shared slices
//!    remain borrowed until return. The audit checks each load against its own
//!    nonempty slice and rejects writes to either slice, even when they alias.
//!    Loading seals the signature choice. A collection's scalar entry is a rejecting
//!    static stub, so calling either API cannot invoke code with the wrong signature.
//! 3. `buf` is a live, exclusive, initialized `&mut [i64]` of exactly `cells` elements (B1:
//!    the region's slots, plus `next` and `end` with an iterator), and `record` a live,
//!    exclusive, initialized `&mut ExitRecord` (`#[repr(C)]`, 48 bytes since P2b, align 8):
//!    checked by `call` before the call. The IR audit admits only whole aligned 8-byte cell
//!    accesses within `buf[0..cells]` under the per-cell permission map (`end` load-only),
//!    and whole record fields under the per-field permission table (never `reserved`).
//!    N2's snapshot is a separate exclusive initialized i64 slice of max(1,len) cells,
//!    whose byte size fits isize. The boundary checks these lengths. The audit clamps
//!    every index to index < len ? index : 0 before shifting or forming an address.
//!    Nonempty lengths fit the allocation; empty lengths have a live zero sentinel.
//!    The checked length bounds the shift/add, including negative I64 indices treated
//!    as unsigned. The lowering also exits to Retry before a failing logical access.
//!    Tagged pairs receive pointers derived from the two shared slices at their checked
//!    numeric-field offsets. Both IR audits require that storage kind’s stride.
//!    Snapshot writes remain speculative until safe Rust validates commit.
//! 4. The function only loops while fuel lasts (every iteration passes the charged header,
//!    which exits at fuel 0) and never unwinds: there is no call, so no panic can cross it.
#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]
// Some items are used by tests only.
#![allow(dead_code)]
use std::prelude::rust_2021::*;

use super::lower::{self, Compiled};
use super::NativeRefusal;
use crate::experimental_core::region::abi::ExitRecord;
use crate::experimental_core::region::MAX_FILL_DESTINATIONS;
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{default_libcall_names, Linkage, Module};

type PairEntry =
	unsafe extern "C" fn(*mut i64, *mut ExitRecord, *const u8, u64, *const u8, u64) -> u32;
type CollectionEntry = unsafe extern "C" fn(*mut i64, *mut ExitRecord, *mut i64, u64) -> u32;

type Entry = unsafe extern "C" fn(*mut i64, *mut ExitRecord) -> u32;

// A collection region cannot accidentally be called with the scalar ABI. The
// scalar call stays unchanged: its safe rejection entry returns an invalid status
// without touching either pointer. Real collection code has a separate typed entry.
extern "C" fn refuse_collection_as_scalar(_: *mut i64, _: *mut ExitRecord) -> u32 {
	0
}

enum Special {
	None,
	Count(lower::counts::Proof),
	Fill(fill_kernel::Proof),
}
const _: () = assert!(
	core::mem::size_of::<Special>() <= core::mem::size_of::<Option<lower::counts::Proof>>()
);

/// One loaded region: owned executable memory plus its private entry point.
pub(crate) struct NativeRegion {
	write_three: bool,
	live_destination: bool,
	independent: bool,
	special: Special,
	fill_count: usize,
	read_three: Option<[crate::experimental_core::region::Scalar; 3]>,
	collection_entry: *const u8,
	pair: Option<(
		crate::experimental_core::region::pair::Storage,
		crate::experimental_core::region::Scalar,
	)>,
	/// `Some` until `Drop` frees it.
	module: Option<JITModule>,
	entry: *const u8,
	/// The `buf` length the code was compiled for (B1: cells, not slots).
	cells: usize,
}

impl NativeRegion {
	/// Copies audited bytes into new executable memory. Any error (allocation, `mmap` or
	/// `mprotect` failure) is an interpreter fallback; memory allocated before the failure
	/// is freed here, since nothing from it was finalized or called.
	pub(crate) fn load(compiled: &Compiled) -> Result<Self, NativeRefusal> {
		// The thread's shared ISA (an `Arc` clone): the same flags `lower::compile` used.
		let isa = lower::shared_isa()?;
		let mut module = JITModule::new(JITBuilder::with_isa(isa, default_libcall_names()));
		let result = (|| {
			let signature = if compiled.fill_count != 0 {
				lower::fill_signature()
			} else if compiled.read_three.is_some() || compiled.write_three {
				lower::three_signature()
			} else if compiled.pair.is_some() {
				lower::packed_signature()
			} else if compiled.collection() {
				lower::collection_signature()
			} else {
				lower::signature()
			};
			let id = module
				.declare_function("region", Linkage::Local, &signature)
				.map_err(|e| NativeRefusal::Codegen(e.to_string()))?;
			module
				.define_function_bytes(id, compiled.alignment(), compiled.bytes(), &[])
				.map_err(|e| NativeRefusal::Codegen(e.to_string()))?;

			// P1 tests only: an injected error after the code memory was allocated.
			#[cfg(test)]
			injected(InjectLoadError::AfterDefine)?;

			// P3a tests only: an injected panic after the code memory was allocated (the
			// module is then dropped by unwinding, which leaks its mapping).
			#[cfg(test)]
			injected(InjectLoadError::PanicAfterDefine)?;

			module
				.finalize_definitions()
				.map_err(|e| NativeRefusal::Codegen(e.to_string()))?;

			// P1 tests only: an injected error after the memory was made executable.
			#[cfg(test)]
			injected(InjectLoadError::AfterFinalize)?;

			Ok(module.get_finalized_function(id))
		})();
		match result {
			Ok(entry) => Ok(Self {
				read_three: compiled.read_three,
				write_three: compiled.write_three,
				live_destination: compiled.live_destination,
				independent: compiled.independent,
				special: compiled.count.map_or(Special::None, Special::Count),
				fill_count: compiled.fill_count,
				pair: compiled.pair,
				collection_entry: if compiled.collection() {
					entry
				} else {
					core::ptr::null()
				},
				module: Some(module),
				entry: if compiled.collection() {
					refuse_collection_as_scalar as *const u8
				} else {
					entry
				},
				cells: compiled.cells(),
			}),
			Err(refusal) => {
				#[cfg(test)]
				LOAD_ERROR_FREES.with(|c| c.set(c.get() + 1));

				// SAFETY: no pointer into this module's memory was handed out or called.
				unsafe { module.free_memory() };
				Err(refusal)
			}
		}
	}

	/// One live-destination certificate, write-only carried or AXPY row, held before and after optimization.
	pub(crate) fn live_destination(&self) -> bool {
		self.live_destination
	}

	/// The one call site. Returns `None` (no call made) if the buffer or record does not
	/// satisfy the contract; the caller then falls back to the interpreter.
	pub(crate) fn call(&self, buf: &mut [i64], record: &mut ExitRecord) -> Option<u32> {
		if buf.len() != self.cells || self.module.is_none() || record.reserved != 0 {
			return None;
		}
		// SAFETY: see the module documentation, items 1 to 4. `entry` came from
		// `get_finalized_function` of the module `self` still owns, or is the static
		// rejecting scalar stub of a collection region. The module is freed only in
		// `Drop`, which cannot run while `&self` is borrowed; `Entry` is the signature the
		// code was compiled for; both pointers come from live exclusive borrows checked
		// above, and the code touches only `buf[0..cells]` and the 48-byte record.
		let status = unsafe {
			let entry = core::mem::transmute::<*const u8, Entry>(self.entry);
			entry(buf.as_mut_ptr(), record as *mut ExitRecord)
		};
		Some(status)
	}
	/// N2's separate ABI. Scratch is exclusive, initialized, includes an empty-array
	/// sentinel, and has a byte length representable by isize. The sealed compiler
	/// audits every dynamic access as snapshot + 8 * clamped(index < len, index, 0).
	/// No pointer to the Store or to a Value enters native code.
	pub(crate) fn call_collection(
		&self,
		buf: &mut [i64],
		record: &mut ExitRecord,
		snapshot: &mut [i64],
		len: usize,
	) -> Option<u32> {
		if self.read_three.is_some()
			|| self.write_three
			|| self.fill_count != 0
			|| self.pair.is_some()
			|| self.collection_entry.is_null()
			|| buf.len() != self.cells
			|| self.module.is_none()
			|| record.reserved != 0
			|| snapshot.len() != len.max(1)
			|| snapshot.len() > isize::MAX as usize / core::mem::size_of::<i64>()
		{
			return None;
		}
		// SAFETY: the sealed code has the collection signature and passed both IR
		// audits and the machine gate. Each supplied pointer is exclusive and live for
		// this call; length and sentinel checks establish the dynamic array contract.
		// Audited code cannot touch a Store, call, trap, unwind or outlive these borrows.
		let status = unsafe {
			let entry = core::mem::transmute::<*const u8, CollectionEntry>(self.collection_entry);
			entry(
				buf.as_mut_ptr(),
				record as *mut ExitRecord,
				snapshot.as_mut_ptr(),
				len as u64,
			)
		};
		Some(status)
	}
	pub(crate) fn call_pair(
		&self,
		buf: &mut [i64],
		record: &mut ExitRecord,
		inputs: [crate::experimental_core::region::pair::Operand<'_>; 2],
	) -> Option<u32> {
		let (storage, kind) = self.pair?;
		if self.collection_entry.is_null()
			|| self.module.is_none()
			|| buf.len() != self.cells
			|| record.reserved != 0
		{
			return None;
		}
		let [left, right] = inputs;
		let a = left.address(storage, kind)?;
		let b = right.address(storage, kind)?;
		let (n, m) = (left.len() as u64, right.len() as u64);
		// SAFETY: load sealed this exact signature and both IR audits constrain
		// read-only accesses to a clamped cell in their own nonempty slice.
		// Both shared borrows are live for the synchronous call; they can alias.
		Some(unsafe {
			let entry = core::mem::transmute::<*const u8, PairEntry>(self.collection_entry);
			entry(buf.as_mut_ptr(), record, a, n, b, m)
		})
	}
	pub(crate) fn call_three(
		&self,
		buf: &mut [i64],
		record: &mut ExitRecord,
		inputs: [crate::packed_array::NumericSlice<'_>; 3],
	) -> Option<u32> {
		use crate::experimental_core::region::pair::{Operand, Storage};
		let [a_kind, b_kind, c_kind] = self.read_three?;
		if self.pair.is_some()
			|| self.collection_entry.is_null()
			|| self.module.is_none()
			|| buf.len() != self.cells
			|| record.reserved != 0
		{
			return None;
		}
		let [a, b, c] = inputs.map(Operand::Packed);
		let a_base = a.address(Storage::Packed, a_kind)?;
		let b_base = b.address(Storage::Packed, b_kind)?;
		let c_base = c.address(Storage::Packed, c_kind)?;
		type Triple = unsafe extern "C" fn(
			*mut i64,
			*mut ExitRecord,
			*const u8,
			u64,
			*const u8,
			u64,
			*const u8,
			u64,
		) -> u32;
		// SAFETY: the compiled capability seals the audited System V signature and kinds.
		// All three checked, nonempty shared views outlive this synchronous call.
		Some(unsafe {
			let entry = core::mem::transmute::<*const u8, Triple>(self.collection_entry);
			entry(
				buf.as_mut_ptr(),
				record,
				a_base,
				a.len() as u64,
				b_base,
				b.len() as u64,
				c_base,
				c.len() as u64,
			)
		})
	}
	pub(crate) fn call_write_three(
		&self,
		buf: &mut [i64],
		record: &mut ExitRecord,
		destination: &mut [f64],
		x: &[f64],
		y: &[f64],
	) -> Option<u32> {
		type WriteThree = unsafe extern "C" fn(
			*mut i64,
			*mut ExitRecord,
			*mut f64,
			u64,
			*const f64,
			u64,
			*const f64,
			u64,
		) -> u32;
		if !self.write_three
			|| self.collection_entry.is_null()
			|| self.module.is_none()
			|| buf.len() != self.cells
			|| record.reserved != 0
			|| destination.is_empty()
			|| x.len() < destination.len()
			|| y.len() < destination.len()
		{
			return None;
		}
		// SAFETY: the private mode preserves the exact audited signature, destination
		// write-only permission and two read-only operands through loading.
		Some(unsafe {
			let entry = core::mem::transmute::<*const u8, WriteThree>(self.collection_entry);
			entry(
				buf.as_mut_ptr(),
				record,
				destination.as_mut_ptr(),
				destination.len() as u64,
				x.as_ptr(),
				x.len() as u64,
				y.as_ptr(),
				y.len() as u64,
			)
		})
	}

	/// Exclusive destination and shared packed source. The sealed mode
	/// distinguishes this entry from the six-argument read pair.
	pub(crate) fn call_write_pair(
		&self,
		buf: &mut [i64],
		record: &mut ExitRecord,
		destination: &mut [f64],
		source: &[f64],
	) -> Option<u32> {
		use crate::experimental_core::region::{pair::Storage, Scalar};
		type WritePair =
			unsafe extern "C" fn(*mut i64, *mut ExitRecord, *mut f64, u64, *const f64, u64) -> u32;
		if self.pair != Some((Storage::StagedF64, Scalar::F64))
			|| self.collection_entry.is_null()
			|| self.module.is_none()
			|| buf.len() != self.cells
			|| record.reserved != 0
			|| destination.is_empty()
			|| source.len() < destination.len()
		{
			return None;
		}
		// SAFETY: load sealed the write capability. Both IR audits restrict the
		// array accesses to checked, clamped eight-byte cells. The live route
		// additionally requires the sealed row proof before use. Typed disjoint borrows cover the
		// complete synchronous call. No owner or Store pointer is passed.
		Some(unsafe {
			let entry = core::mem::transmute::<*const u8, WritePair>(self.collection_entry);
			entry(
				buf.as_mut_ptr(),
				record,
				destination.as_mut_ptr(),
				destination.len() as u64,
				source.as_ptr(),
				source.len() as u64,
			)
		})
	}

	pub(crate) fn call_fill(
		&self,
		buf: &mut [i64],
		record: &mut ExitRecord,
		destinations: &mut [&mut [f64]],
	) -> Option<u32> {
		type FillEntry = unsafe extern "C" fn(
			*mut i64,
			*mut ExitRecord,
			*mut f64,
			u64,
			*mut f64,
			u64,
			*mut f64,
			u64,
			*mut f64,
			u64,
		) -> u32;
		if self.fill_count == 0
			|| self.fill_count != destinations.len()
			|| self.collection_entry.is_null()
			|| self.module.is_none()
			|| buf.len() != self.cells
			|| record.reserved != 0
		{
			return None;
		}
		let rows = destinations.first()?.len();
		if rows == 0 || destinations.iter().any(|slice| slice.len() != rows) {
			return None;
		}
		let mut bases = [core::ptr::null_mut(); MAX_FILL_DESTINATIONS];
		for (base, slice) in bases.iter_mut().zip(destinations) {
			*base = slice.as_mut_ptr();
		}
		let [a, b, c, d] = bases;
		let extent = |base: *mut f64| if base.is_null() { 0 } else { rows as u64 };
		// SAFETY: the sealed fill signature is the same for each destination
		// count. Both audits admit only bounded writes through the used pairs.
		// The input slices are nonempty, initialized, and exclusively borrowed
		// for the whole synchronous call. The unused parameters are inaccessible.
		Some(unsafe {
			let entry = core::mem::transmute::<*const u8, FillEntry>(self.collection_entry);
			entry(
				buf.as_mut_ptr(),
				record,
				a,
				extent(a),
				b,
				extent(b),
				c,
				extent(c),
				d,
				extent(d),
			)
		})
	}
}

impl Drop for NativeRegion {
	fn drop(&mut self) {
		if let Some(module) = self.module.take() {
			// SAFETY: `&mut self` proves no `call` is running or can start, and all borrowed
			// writer capabilities have expired before this exclusive drop.
			unsafe { module.free_memory() };
		}
	}
}

/// P1 tests only: where `NativeRegion::load` returns an injected error. Only an `Err` can be
/// injected; the bytes loaded are always the audited `Compiled` bytes.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InjectLoadError {
	/// After `define_function_bytes` allocated and filled the code memory.
	AfterDefine,
	/// After `finalize_definitions` made it read+execute.
	AfterFinalize,
	/// P3a: a panic (not an error) after `define_function_bytes`.
	PanicAfterDefine,
}

#[cfg(test)]
std::thread_local! {
	static INJECT_LOAD_ERROR: core::cell::Cell<Option<InjectLoadError>> =
		const { core::cell::Cell::new(None) };

	/// How many times this thread's `load` took its error cleanup path.
	static LOAD_ERROR_FREES: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// Arms (or with `None` disarms) the injected load error for this thread.
#[cfg(test)]
pub(crate) fn inject_load_error_for_test(stage: Option<InjectLoadError>) {
	INJECT_LOAD_ERROR.with(|c| c.set(stage));
}

/// The number of error-path frees `load` performed on this thread.
#[cfg(test)]
pub(crate) fn load_error_frees_for_test() -> usize {
	LOAD_ERROR_FREES.with(|c| c.get())
}

#[cfg(test)]
fn injected(stage: InjectLoadError) -> Result<(), NativeRefusal> {
	if INJECT_LOAD_ERROR.with(|c| c.get()) == Some(stage) {
		if stage == InjectLoadError::PanicAfterDefine {
			INJECT_LOAD_ERROR.with(|c| c.set(None));
			std::panic!("injected load panic (test)");
		}
		return Err(NativeRefusal::Codegen("injected load error (test)".into()));
	}
	Ok(())
}

/// P1c tests only: one parsed line of `/proc/<pid>/maps`, kept verbatim in `line`.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MapInfo {
	pub(crate) start: u64,
	pub(crate) end: u64,
	pub(crate) perms: String,
	pub(crate) offset: u64,
	/// `None` for an anonymous mapping; otherwise everything after the inode field, which
	/// may contain spaces.
	pub(crate) path: Option<String>,
	pub(crate) line: String,
}

#[cfg(test)]
impl MapInfo {
	pub(crate) fn writable(&self) -> bool {
		self.perms.as_bytes().get(1) == Some(&b'w')
	}

	pub(crate) fn executable(&self) -> bool {
		self.perms.as_bytes().get(2) == Some(&b'x')
	}

	/// Whether this mapping shares at least one byte with `[start, end)`.
	pub(crate) fn overlaps(&self, start: u64, end: u64) -> bool {
		self.start < end && start < self.end
	}
}

/// P1c tests only: parses one maps line (`start-end perms offset dev inode [path]`).
/// Returns `None` for a malformed line. Touches no file system.
#[cfg(test)]
pub(crate) fn parse_maps_line(line: &str) -> Option<MapInfo> {
	fn field<'a>(rest: &mut &'a str) -> Option<&'a str> {
		let text = rest.trim_start_matches(' ');
		let end = text.find(' ').unwrap_or(text.len());
		let (field, tail) = text.split_at(end);
		*rest = tail;
		(!field.is_empty()).then_some(field)
	}

	let mut rest = line;
	let range = field(&mut rest)?;
	let perms = field(&mut rest)?;
	let offset = field(&mut rest)?;
	let dev = field(&mut rest)?;
	let inode = field(&mut rest)?;

	let (start, end) = range.split_once('-')?;
	let start = u64::from_str_radix(start, 16).ok()?;
	let end = u64::from_str_radix(end, 16).ok()?;
	let offset = u64::from_str_radix(offset, 16).ok()?;

	if start >= end || perms.len() != 4 || !dev.contains(':') {
		return None;
	}

	inode.parse::<u64>().ok()?;
	let path = rest.trim_start_matches(' ');

	Some(MapInfo {
		start,
		end,
		perms: perms.into(),
		offset,
		path: (!path.is_empty()).then(|| path.into()),
		line: line.into(),
	})
}

/// P1c tests only: every mapping of a maps text that overlaps `[start, end)`. A line that
/// does not parse is a test failure, never skipped.
#[cfg(test)]
pub(crate) fn maps_overlapping(maps: &str, start: u64, end: u64) -> Vec<MapInfo> {
	maps.lines()
		.map(|line| parse_maps_line(line).unwrap_or_else(|| core::panic!("maps line: {line:?}")))
		.filter(|m| m.overlaps(start, end))
		.collect()
}

#[cfg(test)]
impl NativeRegion {
	/// P1c tests only: the mapping of `maps` (a `/proc/self/maps` snapshot taken by the
	/// caller) that contains this region's private entry address. Only the parsed mapping
	/// leaves this type; the pointer itself does not.
	pub(crate) fn entry_mapping(&self, maps: &str) -> Option<MapInfo> {
		self.module.as_ref()?;
		let address = self.entry as usize as u64;
		maps_overlapping(maps, address, address + 1)
			.into_iter()
			.next()
	}
}

/// N5 has a distinct loadable capability and a distinct record/entry type. Reuses
/// the mapping owner, not the scalar or collection safe call APIs.
pub(crate) struct NativeRecursion(NativeRegion);
impl NativeRecursion {
	pub(crate) fn load(
		compiled: &super::lower::recursion::CompiledRecursion,
	) -> Result<Self, NativeRefusal> {
		NativeRegion::load(compiled.artifact()).map(Self)
	}
	pub(crate) fn call(
		&self,
		control: &mut [i64],
		record: &mut crate::experimental_core::region::recursion::Record,
		scratch: &mut [i64],
	) -> Option<u32> {
		if control.len() != 1
			|| self.0.module.is_none()
			|| self.0.pair.is_some()
			|| self.0.collection_entry.is_null()
			|| record.reserved != 0
			|| record.unused != 0
			|| scratch.is_empty()
			|| scratch.len() > isize::MAX as usize / 8
		{
			return None;
		}
		type RecursiveEntry = unsafe extern "C" fn(
			*mut i64,
			*mut crate::experimental_core::region::recursion::Record,
			*mut i64,
			u64,
		) -> u32;
		// SAFETY: only the sealed recursive compiler constructs this capability.
		// The owned RX mapping outlives this call; all pointers address exclusive,
		// initialized private buffers, length fits isize, every FULL dynamic index
		// is checked and Spectre-clamped under both IR audits. No engine pointers,
		// callbacks, native calls, relocations, traps, or machine recursion occur.
		let status = unsafe {
			let entry = core::mem::transmute::<*const u8, RecursiveEntry>(self.0.collection_entry);
			entry(
				control.as_mut_ptr(),
				record,
				scratch.as_mut_ptr(),
				scratch.len() as u64,
			)
		};
		Some(status)
	}
}

type AxpyFn =
	unsafe extern "C" fn(*mut i64, *mut ExitRecord, *mut f64, u64, *const f64, u64) -> u32;
type FusedFn = unsafe extern "C" fn(
	*mut i64,
	*mut ExitRecord,
	*mut f64,
	u64,
	*const f64,
	u64,
	*const f64,
	u64,
) -> u32;
enum WriterFn {
	Axpy(AxpyFn),
	Fused(FusedFn),
}

/// The owner cannot release executable memory until all scoped users return.
pub(crate) struct WriterCode<'a> {
	entry: WriterFn,
	cells: usize,
	owner: core::marker::PhantomData<&'a ()>,
}
impl NativeRegion {
	pub(crate) fn writer_code(&self, three: bool, cells: usize) -> Option<WriterCode<'_>> {
		use crate::experimental_core::region::{pair::Storage, Scalar};
		if !self.independent
			|| !self.live_destination
			|| self.module.is_none()
			|| self.collection_entry.is_null()
			|| cells != self.cells
			|| three != self.write_three
		{
			return None;
		}
		// SAFETY: Both IR stages certified either the existing vector prefix
		// and tail or the entire independent scalar loop. The latter never
		// reads the destination, uses only the current row of each shared
		// input and writes once to the corresponding exclusive row. Each
		// scoped call has a disjoint tile, frame and record. Shared sources
		// may coincide. The owner keeps the mapping until join. The sealed
		// operand kind selects the same ABI as the serial writer boundary.
		let entry = unsafe {
			if three {
				WriterFn::Fused(core::mem::transmute::<*const u8, FusedFn>(
					self.collection_entry,
				))
			} else if self.pair == Some((Storage::StagedF64, Scalar::F64)) {
				WriterFn::Axpy(core::mem::transmute::<*const u8, AxpyFn>(
					self.collection_entry,
				))
			} else {
				return None;
			}
		};
		Some(WriterCode {
			entry,
			cells,
			owner: core::marker::PhantomData,
		})
	}
}
impl WriterCode<'_> {
	pub(crate) fn call(
		&self,
		frame: &mut [i64],
		record: &mut ExitRecord,
		dst: &mut [f64],
		x: &[f64],
		y: Option<&[f64]>,
	) -> Option<u32> {
		let n = dst.len();
		if frame.len() != self.cells || record.reserved != 0 || n == 0 || x.len() != n {
			return None;
		}
		let len = n as u64;
		// SAFETY: The typed entry borrows the immutable RX allocation. Both IR
		// audits restrict writes to this private frame, record and exclusive
		// tile, reads to those and shared sources. No module access, external
		// calls or pointer escapes. Stack spills are local, constants immutable.
		// Linux pthread_create(3) inherits the creator's FP environment including
		// MXCSR. Workers use the same baseline ISA and leave FP controls alone.
		unsafe {
			match (&self.entry, y) {
				(WriterFn::Axpy(f), None) => Some(f(
					frame.as_mut_ptr(),
					record,
					dst.as_mut_ptr(),
					len,
					x.as_ptr(),
					len,
				)),
				(WriterFn::Fused(f), Some(y)) if y.len() == n => Some(f(
					frame.as_mut_ptr(),
					record,
					dst.as_mut_ptr(),
					len,
					x.as_ptr(),
					len,
					y.as_ptr(),
					len,
				)),
				_ => None,
			}
		}
	}
}

pub(crate) struct CountCode<'a> {
	entry: PairEntry,
	cells: usize,
	kind: crate::experimental_core::region::Scalar,
	owner: core::marker::PhantomData<&'a ()>,
}
impl NativeRegion {
	pub(crate) fn install_fill(&mut self, proof: Option<fill_kernel::Proof>) {
		if let Some(p) = proof {
			if self.fill_count != 0 && matches!(self.special, Special::None) {
				self.special = Special::Fill(p);
			}
		}
	}
	pub(crate) fn modular(&self) -> Option<fill_kernel::Proof> {
		if let Special::Fill(p) = self.special {
			Some(p)
		} else {
			None
		}
	}
	pub(crate) fn count_code(&self, cells: usize) -> Option<(lower::counts::Proof, CountCode<'_>)> {
		use crate::experimental_core::region::{pair::Storage, Scalar};
		let Special::Count(proof) = self.special else {
			return None;
		};
		let (Storage::Packed, kind @ (Scalar::I64 | Scalar::F64)) = self.pair? else {
			return None;
		};
		if self.module.is_none() || self.collection_entry.is_null() || self.cells != cells {
			return None;
		}
		// SAFETY: the loaded owner selected the audited pair signature.
		let entry = unsafe { core::mem::transmute::<*const u8, PairEntry>(self.collection_entry) };
		Some((
			proof,
			CountCode {
				entry,
				cells,
				kind,
				owner: core::marker::PhantomData,
			},
		))
	}
}
impl CountCode<'_> {
	pub(crate) fn call(
		&self,
		frame: &mut [i64],
		record: &mut ExitRecord,
		inputs: [crate::packed_array::NumericSlice<'_>; 2],
	) -> Option<u32> {
		use crate::experimental_core::region::pair::{Operand, Storage};
		let [a, b] = inputs.map(Operand::Packed);
		let n = a.len() as u64;
		if n == 0
			|| b.len() != a.len()
			|| frame.len() != self.cells
			|| *record != ExitRecord::new(record.fuel)
		{
			return None;
		}
		let x = a.address(Storage::Packed, self.kind)?;
		let y = b.address(Storage::Packed, self.kind)?;
		// SAFETY: the owner's borrow spans every call. Both IR audits limit
		// reads to the checked shared slices. Frame and record are private.
		Some(unsafe { (self.entry)(frame.as_mut_ptr(), record, x, n, y, n) })
	}
}

pub(crate) mod count_kernel;
pub(crate) mod fill_kernel;
pub(crate) mod sum_if;

type IterEntry = unsafe extern "C" fn(*const f64, *const f64, u64, *const f64, *mut f64) -> u64;
pub(crate) struct NativeIter {
	module: Option<JITModule>,
	entry: IterEntry,
	collect: bool,
}
#[derive(Clone, Copy)]
pub(crate) struct IterCode<'a> {
	entry: IterEntry,
	collect: bool,
	owner: core::marker::PhantomData<&'a ()>,
}
impl NativeIter {
	pub(crate) fn load(kernel: &super::iterator::Kernel) -> Result<Self, NativeRefusal> {
		let mut module = JITModule::new(JITBuilder::with_isa(
			lower::shared_isa()?,
			default_libcall_names(),
		));
		let codegen = |e: cranelift_module::ModuleError| NativeRefusal::Codegen(e.to_string());
		let result = (|| {
			let id = module
				.declare_function("iterator", Linkage::Local, &super::iterator::signature())
				.map_err(codegen)?;
			module
				.define_function_bytes(id, kernel.alignment(), kernel.bytes(), &[])
				.map_err(codegen)?;
			module.finalize_definitions().map_err(codegen)?;
			Ok::<_, NativeRefusal>(module.get_finalized_function(id))
		})();
		match result {
			Ok(ptr) => {
				// SAFETY: Kernel is sealed by iterator::compile after both SSA audits
				// and backend validation. The signature is System V with five i64 words.
				let entry = unsafe { core::mem::transmute::<*const u8, IterEntry>(ptr) };
				Ok(Self {
					entry,
					collect: kernel.collect(),
					module: Some(module),
				})
			}
			Err(e) => {
				// SAFETY: no entry was handed out.
				unsafe { module.free_memory() };
				Err(e)
			}
		}
	}
	pub(crate) fn code(&self) -> IterCode<'_> {
		IterCode {
			entry: self.entry,
			collect: self.collect,
			owner: core::marker::PhantomData,
		}
	}
}
impl Drop for NativeIter {
	fn drop(&mut self) {
		if let Some(module) = self.module.take() {
			// SAFETY: all scoped joins borrowing the entry have ended.
			unsafe { module.free_memory() }
		}
	}
}
impl IterCode<'_> {
	fn enter(
		self,
		x: &[f64],
		y: &[f64],
		c: &[f64; 8],
		dst: &mut [core::mem::MaybeUninit<f64>],
	) -> Result<(), ()> {
		if x.is_empty() || x.len() != y.len() || dst.len() != if self.collect { x.len() } else { 8 }
		{
			return Err(());
		}
		// A mispredicted entry to the wide sum loop may read 32 rows
		// from its fallback base. Always supply the full extent for sums.
		let mut padded;
		let captures = if !self.collect {
			padded = [0.0; 32];
			padded[..8].copy_from_slice(c);
			padded.as_ptr()
		} else {
			c.as_ptr()
		};
		// SAFETY: proof::check verifies the induction, every address and the
		// stores for this terminal. Inputs may alias. Output is exclusive.
		let done = unsafe {
			(self.entry)(
				x.as_ptr(),
				y.as_ptr(),
				x.len() as u64,
				captures,
				dst.as_mut_ptr().cast(),
			)
		};
		#[cfg(test)]
		let done = if SHORT_ITER.replace(false) {
			done.saturating_sub(1)
		} else {
			done
		};
		(done == x.len() as u64).then_some(()).ok_or(())
	}
	pub(crate) fn sum(self, x: &[f64], y: &[f64], c: &[f64; 8]) -> Result<f64, ()> {
		if self.collect || x.len() > 4096 {
			return Err(());
		}
		let mut lanes = [core::mem::MaybeUninit::uninit(); 8];
		self.enter(x, y, c, &mut lanes)?;
		// SAFETY: all eight lanes are stored on every sum exit, even on a short chunk.
		Ok(crate::packed_array::reduce::finish(
			lanes.map(|v| unsafe { v.assume_init() }),
		))
	}
	pub(crate) fn collect(
		self,
		x: &[f64],
		y: &[f64],
		c: &[f64; 8],
		dst: &mut Vec<f64>,
		width: usize,
		lease: Option<&mut crate::packed_array::reduce::parallel::Lease<'_>>,
	) -> Result<(), ()> {
		if !self.collect || x.len() != y.len() || x.is_empty() || width == 0 {
			return Err(());
		}
		let old = dst.len();
		let out = dst.spare_capacity_mut().get_mut(..x.len()).ok_or(())?;
		if let Some(lease) = lease {
			use crate::experimental_core::region::commit::writers::schedule::schedule;
			schedule(out, width, lease, |lo, tile| {
				let end = lo + tile.len();
				self.enter(&x[lo..end], &y[lo..end], c, tile)?;
				Ok((end == x.len()).then_some(()))
			})
			.map_err(|_| ())?;
		} else {
			self.enter(x, y, c, out)?
		}
		// SAFETY: the only writer is the sealed entry. A successful schedule
		// covers all disjoint chunks once and has joined every helper.
		unsafe { dst.set_len(old + x.len()) };
		Ok(())
	}
}

#[cfg(test)]
#[test]
#[cfg(not(miri))]
fn iterator_alignment() {
	use crate::experimental_core::{
		arithmetic::Binary,
		array_iter::{Node, Site},
		error::Location,
	};
	let at = Location {
		source: 0,
		revision: 1,
		start: 0,
		end: 1,
	};
	for collect in [false, true] {
		let mut site = Site {
			start: 0,
			pc: 0,
			collect,
			zip: true,
			captures: 0,
			ops: 1,
			nodes: crate::alloc::Vec::new(),
		};
		for node in [
			Node::X,
			Node::Y,
			Node::Binary(Binary::Mul, 0, 1),
			Node::Stage(2),
		] {
			site.nodes.try_push((node, at)).unwrap();
		}
		let native = NativeIter::load(&super::iterator::compile(&site).unwrap()).unwrap();
		let k = native.code();
		for n in [
			1usize, 2, 7, 8, 9, 15, 16, 17, 23, 24, 25, 31, 32, 33, 39, 40, 41, 63, 64, 65, 4095,
			4096, 4097,
		] {
			for pattern in [0, 1, 2] {
				let data = (0..n + 6)
					.map(|i| match pattern {
						0 => i as f64 * 0.25 - 7.0,
						1 => [f64::INFINITY, f64::NAN, f64::from_bits(1), -0., 1.][i % 5],
						_ => -0.,
					})
					.collect::<Vec<_>>();
				for dx in 1..=4 {
					for dy in 1..=4 {
						let x = &data[dx..dx + n];
						let y = &data[dy..dy + n];
						for d in 1..=4 {
							for (a, b) in x.chunks(4096).zip(y.chunks(4096)) {
								let len = if collect { a.len() } else { 8 };
								let mut dst = std::vec![42.0f64;len+6];
								let buf = &mut dst[d..d + len];
								// SAFETY: the allocation starts fully initialized, and the only
								// writes below replace elements with initialized binary64 values.
								let raw = unsafe {
									core::slice::from_raw_parts_mut(buf.as_mut_ptr().cast(), len)
								};
								k.enter(a, b, &[0.; 8], raw).unwrap();
								let mut expected = std::vec![-0.0f64;len];
								for (i, (&u, &v)) in a.iter().zip(b).enumerate() {
									if collect {
										expected[i] = u * v
									} else {
										expected[i % 8] += u * v
									}
								}
								for (&v, &e) in buf.iter().zip(&expected) {
									assert!(v.to_bits() == e.to_bits() || v.is_nan() && e.is_nan())
								}
								assert!(dst[..d].iter().chain(&dst[d + len..]).all(|&a| a == 42.));
							}
						}
					}
				}
			}
		}
	}
}
#[cfg(test)]
std::thread_local! {pub(crate) static SHORT_ITER:core::cell::Cell<bool>=const{core::cell::Cell::new(false)};}
