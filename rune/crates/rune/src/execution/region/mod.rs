//! P0 native loop regions (feature `native-code`): eligibility, type inference, the
//! exit contract and a safe simulator of the native semantics. Everything here is safe
//! Rust under the execution core's `forbid(unsafe_code)`; the Cranelift backend and the one
//! unsafe boundary live outside this module (`crate::native_backend`).
//!
//! # Contract (summary; the full text is the P0 contract document)
//!
//! - **Region.** A natural loop whose header is a charged back-edge target, with no side
//!   entry, whose reached instructions are all `Literal` (`I64`/`Bool`/`Unit`/`F64`), `Binary` or
//!   `AssignBinary` with an op in {Add, Sub, Mul, Div, Rem, Eq, Ne, Lt, Le, Gt, Ge} on
//!   proven `I64` operands or non-remainder arithmetic/comparisons and negation on proven `F64` operands, `Branch` on a proven
//!   `Bool`, `Jump`, `Release` (writes `Unit`), or `Copy` from a definitely written scalar
//!   or a guarded numeric entry whose joined type matches the guard in the final
//!   fixpoint (otherwise `CopySource`). Anything else
//!   refuses the region; the interpreter runs it unchanged.
//! - **Entry** happens at the header, *before* the interpreter's own cancel/fuel step for
//!   that instruction, and only when no cancel is pending, the store is open with no queued
//!   work, every guarded live-in slot holds its inferred tag, and every other touched slot
//!   holds a value whose release is a no-op (`Store::is_slot_scalar`). Otherwise the
//!   interpreter executes the header normally: no state is changed by a refused entry.
//! - **Fuel.** The region charges exactly the interpreter's charged pcs, the header
//!   included, each once per arrival. At a charged pc with fuel 0 it exits `Fuel` with the
//!   pc *before* charging and fuel 0. A `Retry` exit restores the fuel the instruction had
//!   *before* its own charge, so the interpreter, which re-executes that instruction,
//!   charges it exactly once. The interpreter never consults the region at the pc it
//!   resumes at, so a header is never charged twice and a `Fuel` exit at the header cannot
//!   loop.
//! - **State commit.** Every exit describes the state *before* the exiting instruction
//!   (`Fuel`, `Retry`) or after the last executed one (`Continue`). Only slots whose
//!   written bit is set are written back, with their statically known tag or, for a slot
//!   whose written type differs by path, the tag of the dynamic bool and unit masks; every
//!   other slot keeps its original value. The written bit is exact per path (a dynamic mask).
//! - **Ownership (P2b).** Every value a region writes is `I64`, `F64`, `Bool` or `Unit`, and every
//!   old value it replaces is a scalar checked at entry (or written by the region), in an
//!   open store with no queued work. So every `retain` and `release_slot` the interpreter
//!   would run inside the region is `Ok(())` with no store access; the region performs none,
//!   and the commit runs one `release_slot` per written slot, the interpreter's last `put`.
//! - **Errors** are never synthesized: a faulting op exits `Retry` and the interpreter
//!   re-executes it, producing the identical error, location, call chain and cleanup.
// Wired into execution (P2a) through `cache` on x86-64 Linux only; the simulator and the
// listing helpers are used by tests only.
#![cfg_attr(not(test), allow(dead_code))]
use super::arithmetic::{Binary, Unary};
use super::code::{self, Code, Function, Op};
use super::error::{Error, ErrorKind};
use super::value::Value;
use crate::alloc::Vec;
use budget::{AnalysisPod, BVec, Budget, Grow};

pub(crate) mod abi;
pub(crate) mod budget;
pub(crate) mod commit;
pub(crate) mod recursion;
pub(crate) mod simulate;

#[cfg(all(feature = "native-code", target_arch = "x86_64", target_os = "linux"))]
pub(crate) mod cache;

#[cfg(test)]
pub(crate) mod range_loop_tests;

#[cfg(test)]
pub(crate) mod hook;

mod length;
#[cfg(test)]
pub(crate) mod numeric_live_in_tests;
#[cfg(test)]
pub(crate) mod snapshot_transaction_tests;

pub(crate) mod pair;
mod read_three;
mod write_pair;

#[cfg(test)]
pub(crate) mod vector_iteration_tests;

#[cfg(test)]
pub(crate) mod copy_release_tests;
#[cfg(test)]
mod tests;

/// Fallible-clone impls for the `Copy` lattice types (rune_alloc's resize needs them).
macro_rules! try_copy {
	($($t:ty),*) => {$(
		impl crate::alloc::clone::TryClone for $t {
			fn try_clone(&self) -> Result<Self, crate::alloc::Error> {
				Ok(*self)
			}
		}
	)*};
}

try_copy!(SlotState, Scalar, Ty);

/// The analysis element types a budgeted vector may hold (all `Copy`, no owned heap).
macro_rules! analysis_pod {
	($($t:ty),*) => {$(
		impl AnalysisPod for $t {}
	)*};
}

analysis_pod!(
	SlotState,
	Option<Scalar>,
	Ty,
	Op,
	Exit,
	Node,
	EntryClass,
	Site,
	SiteAnalysis
);

/// Most instructions in one region (the natural loop's body).
pub(crate) const MAX_REGION_INSTRUCTIONS: usize = 1024;
/// Most distinct frame slots one region may touch: the written mask is one `u64`.
pub(crate) const MAX_REGION_SLOTS: usize = 64;
/// Most exits of one region (bounded by 4 per instruction: fuel, retry, two edges).
pub(crate) const MAX_REGION_EXITS: usize = 4 * MAX_REGION_INSTRUCTIONS;
/// Most regions analyzed in one function; later headers are not analyzed.
pub(crate) const MAX_REGIONS_PER_FUNCTION: usize = 64;
/// Function-level inference runs only when `instructions * slots` stays below this.
pub(crate) const MAX_FUNCTION_INFERENCE_CELLS: usize = 1 << 22;
/// B1: most `i64` cells of one entry buffer: the touched slots plus the iterator's `next`
/// and `end` (`buf[n]`, `buf[n + 1]`). Checked on its own, before any buffer is filled or
/// any code is lowered: the 64-slot limit does not by itself leave room for two more.
pub(crate) const MAX_REGION_CELLS: usize = MAX_REGION_SLOTS + 2;
/// B1: most nodes of one region (the body plus every inlined expansion).
pub(crate) const MAX_REGION_NODES: usize = 2048;
/// B1: most instructions of an inlined callee.
pub(crate) const MAX_INLINE_INSTRUCTIONS: usize = 16;
/// B1: most frame slots of an inlined callee (its virtual locals).
pub(crate) const MAX_INLINE_SLOTS: usize = 16;
/// B1: most inlined call sites per region.
pub(crate) const MAX_INLINE_SITES: usize = 16;
/// B1: the first virtual local. A node operand `l >= VIRTUAL_BASE` names the inlined
/// callee's slot `l - VIRTUAL_BASE`: it lives in the runner only (never in `buf`, never in a
/// mask, never written back). Caller locals are `0..n`, `n <= 64`.
pub(crate) const VIRTUAL_BASE: u32 = MAX_REGION_SLOTS as u32;

/// A scalar the native region holds unboxed in an `i64`: `I64` as itself, `Bool` as
/// exactly 0 or 1, `Unit` as 0, and `F64` as its unchanged IEEE bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scalar {
	I64,
	Bool,
	Unit,
	F64,
}

/// Facts used by both type analyses. A join must distinguish a proven float
/// from a merge of float and non-float paths. Only the latter is ineligible
/// for both float specialization and the dynamic integer/bool/unit exit ABI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ty(u8);

impl Ty {
	// A set of possible value classes, joined by union. Distinct non-float
	// classes lose their exact tag at a merge; the dynamic masks retain it.
	// Encoding the three atoms with pairs of bits makes every such union
	// NON_FLOAT_TOP. The high bit records positive evidence of a float.
	const BOTTOM: Self = Self(0);
	const I64: Self = Self(0b0_1011);
	const BOOL: Self = Self(0b0_1101);
	const UNIT: Self = Self(0b0_1110);
	const NON_FLOAT_TOP: Self = Self(0b0_1111);
	const F64: Self = Self(0b1_0111);
	const MIXED_FLOAT: Self = Self(0b1_1111);

	fn join(self, other: Self) -> Self {
		Self(self.0 | other.0)
	}

	fn of(s: Scalar) -> Self {
		match s {
			Scalar::I64 => Self::I64,
			Scalar::Bool => Self::BOOL,
			Scalar::Unit => Self::UNIT,
			Scalar::F64 => Self::F64,
		}
	}
}

/// Written-state lattice: has the region written this slot since entry?
/// `No` and `Yes` join to `Maybe` (path-dependent; tracked by the dynamic written mask).
/// Unreached program points carry no state at all (the implicit bottom).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Written {
	No,
	Yes,
	Maybe,
}

impl Written {
	pub(crate) fn join(self, other: Self) -> Self {
		if self == other {
			self
		} else {
			Self::Maybe
		}
	}
}

/// Constant lattice for values written *inside* the region: `Bottom < Const(c) < Top`.
/// Entry values are never constants, whatever the function-level inference says, so a
/// runtime-dependent argument is never folded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Konst {
	Bottom,
	Const(i64),
	Top,
}

impl Konst {
	pub(crate) fn join(self, other: Self) -> Self {
		match (self, other) {
			(Self::Bottom, x) | (x, Self::Bottom) => x,
			(a, b) if a == b => a,
			_ => Self::Top,
		}
	}
}

/// The abstract state of one touched slot at one program point. `ty` and `konst` describe
/// the value the region wrote on the paths where it wrote one (`Bottom` if none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SlotState {
	pub(crate) written: Written,
	pub(crate) ty: Ty,
	pub(crate) konst: Konst,
}

impl SlotState {
	const ENTRY: Self = Self {
		written: Written::No,
		ty: Ty::BOTTOM,
		konst: Konst::Bottom,
	};
	pub(crate) fn join(self, other: Self) -> Self {
		Self {
			written: self.written.join(other.written),
			ty: self.ty.join(other.ty),
			konst: self.konst.join(other.konst),
		}
	}
}

/// Exit status discriminants, shared with the native ABI ([`abi::ExitRecord::status`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum Status {
	/// Control left the region along an edge; resume at the edge's target, not yet
	/// executed or charged.
	Continue = 1,
	/// A charged pc found fuel 0; resume at that pc, before its charge, with fuel 0.
	Fuel = 2,
	/// An op would fault; resume at that pc with the fuel it had before its own charge.
	Retry = 3,
	/// B1: the single charge or an op of an inlined callee would stop. Resume AT the Call pc
	/// (not yet executed; never charged, by the ChargedCall rule) with the caller state and
	/// fuel the interpreter had immediately before the Call: every callee effect and its one
	/// charge are undone; every effect of earlier nodes of this entry, including IterNext's
	/// increment, is kept. The interpreter then executes the Call itself.
	Replay = 4,
}

impl Status {
	pub(crate) fn from_u32(n: u32) -> Option<Self> {
		match n {
			1 => Some(Self::Continue),
			2 => Some(Self::Fuel),
			3 => Some(Self::Retry),
			4 => Some(Self::Replay),
			_ => None,
		}
	}
}

/// B1: why a Replay exit is taken. No variant is test-specific: production validation is
/// the same in every build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReplayReason {
	/// The callee's single charge (at its pc 0, run once per call) found fuel 0: the
	/// checkpoint fuel is 0.
	CalleeFuel,
	/// A callee op would fault, after the single charge succeeded: checkpoint fuel >= 1.
	CalleeFault,
}

/// One statically known exit site and its write-back map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Exit {
	pub(crate) status: Status,
	/// The interpreter pc to resume at.
	pub(crate) pc: u32,
	/// Stores already executed in the stopped row of a packed fill.
	pub(crate) fill_prefix: u8,
	/// Local slots written on every path to this exit.
	pub(crate) definite: u64,
	/// Local slots written on some but not all paths (the dynamic mask decides).
	pub(crate) maybe: u64,
	/// Among `definite | maybe`, the slots whose written value is statically a `Bool`.
	pub(crate) bools: u64,
	/// Among `definite | maybe`, the slots written with different types (I64, Bool, Unit)
	/// on different paths (temporaries reused across types): their tag comes from the
	/// dynamic bool and unit masks ([`abi::ExitRecord::bools`], [`abi::ExitRecord::units`]),
	/// exact per path like the written mask.
	pub(crate) dynamic: u64,
	/// A `Retry` at a charged pc: native code must report the pre-charge fuel.
	pub(crate) restore: bool,
	/// P2b: among `definite | maybe`, the slots whose written value is statically `Unit`.
	/// The unit, bool, float and dynamic masks are pairwise disjoint.
	pub(crate) units: u64,
	/// Statically typed float writes. Float tags never enter the dynamic masks.
	pub(crate) floats: u64,
	/// B1: `Some` iff `status == Replay`.
	pub(crate) replay: Option<ReplayReason>,
	/// B1: the IterNext none-edge exit (`next` is then exhausted).
	pub(crate) iter_done: bool,
	/// Local containing the condition length as U64, if written on this path.
	pub(crate) length: Option<u8>,
}

/// How a touched slot is checked at entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntryClass {
	/// A live-in: its tag must equal this scalar, and its payload is unboxed.
	Guard(Scalar),
	/// Written before any read on every path: its current value must be one whose release
	/// is a no-op (`Store::is_slot_scalar`); it is not read by the region.
	Scalar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
	Node(u32),
	Exit(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FloatOp {
	Add,
	Mul,
	Sub,
	Div,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeOp {
	Push {
		new: u32,
		alias: Option<u32>,
		retry: u32,
	},
	Get {
		operand: u8,
		out: u32,
		index: u32,
		ty: Scalar,
		retry: u32,
	},
	Set {
		index: u32,
		new: u32,
		retry: u32,
	},
	/// N3: read a scalar item from the private snapshot, then advance the cursor.
	VectorNext {
		out: u32,
		none: Target,
		retry: u32,
		ty: Scalar,
	},
	/// B1, the header only: `next >= end` goes to `none` (nothing written); otherwise `out`
	/// := `next` (I64), `next += 1` (cannot overflow: `next < end`), then `next` (the node's
	/// fall-through). `next` and `end` are the runner's `buf[n]` and `buf[n + 1]`.
	IterNext {
		out: u32,
		none: Target,
	},
	/// B1, at the Call pc (uncharged): checkpoint := fuel; the site's virtual locals
	/// `VIRTUAL_BASE..VIRTUAL_BASE + slots` := 0 (the callee frame's `Unit` slots).
	Enter {
		site: u32,
		slots: u32,
	},
	/// B1: virtual local `VIRTUAL_BASE + param` := caller local `src`.
	Arg {
		param: u32,
		src: u32,
	},
	/// B1, one per reachable callee Return: caller local `out` := virtual local `src`,
	/// tagged `ty` (the only caller write of an expansion); `next` is the caller's
	/// fall-through after the Call.
	Ret {
		out: u32,
		src: u32,
		ty: Scalar,
	},
	/// B1 TEST PROTOCOL ONLY (absent in non-test builds; inserted after `Enter` by the
	/// hook's test transform): `checkpoint == 0` goes to `zero` (the site's real CalleeFuel
	/// exit), otherwise to `positive` (the site's real CalleeFault exit when it has one).
	#[cfg(test)]
	ForceReplay {
		zero: Target,
		positive: Target,
	},
	/// `ty` may be `Unit` (value 0): `Literal Unit` and `Release` both lower to this.
	Literal {
		out: u32,
		value: i64,
		ty: Scalar,
	},
	/// P2b: `out = src`, with the source's static type (the CopySource rule guarantees one).
	Copy {
		out: u32,
		src: u32,
		ty: Scalar,
	},
	CastI64ToF64 {
		out: u32,
		src: u32,
	},
	/// Add, Sub, Mul, Div, Rem on I64. `retry` is the exit taken when the op would fault;
	/// `None` only for Div/Rem by an in-region constant outside {0, -1}, kept in `divisor`.
	Arith {
		out: u32,
		op: Binary,
		lhs: u32,
		rhs: u32,
		retry: Option<u32>,
		divisor: Option<i64>,
	},
	Neg {
		out: u32,
		src: u32,
		/// Integer overflow retries at this instruction. Float negation never faults.
		retry: Option<u32>,
	},
	/// Strict IEEE scalar arithmetic, with no exceptional exit.
	Float {
		out: u32,
		op: FloatOp,
		lhs: u32,
		rhs: u32,
	},
	/// A numeric comparison producing a Bool (0 or 1).
	Compare {
		float: bool,
		out: u32,
		op: Binary,
		lhs: u32,
		rhs: u32,
	},
	Branch {
		condition: u32,
		yes: Target,
		no: Target,
	},
	Jump {
		target: Target,
	},
	/// Logical length of the checked, read-only collection at entry.
	Length {
		out: u32,
	},
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Node {
	pub(crate) pc: u32,
	/// The `Fuel` exit of a charged pc.
	pub(crate) charged: Option<u32>,
	pub(crate) op: NodeOp,
	/// Fall-through successor of a non-control op.
	pub(crate) next: Option<Target>,
}

/// One fixed collection root and its inferred homogeneous element tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Append {
	pub(crate) pushes: usize,
	pub(crate) aliases: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CollectionAccess {
	ReadOnly,
	ReadThree(read_three::ReadThree),
	Append(Append),
	WritePair(write_pair::WritePair),
	Fill,
	WriteThree {
		source: u32,
		proof: write_pair::WritePair,
	},
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Collection {
	pub(crate) storage: pair::Storage,
	/// Second rooted operand for a multi-input entry (possibly the same owner for a pair).
	pub(crate) second: Option<u32>,
	pub(crate) access: CollectionAccess,
	/// N3: slot names a VectorIterator rather than a directly indexed Vec.
	pub(crate) iteration: bool,
	pub(crate) slot: u32,
	pub(crate) ty: Scalar,
	pub(crate) writes: bool,
	pub(crate) scratch_bytes: usize,
}

impl Collection {
	pub(crate) fn read_three(self) -> Option<read_three::ReadThree> {
		match self.access {
			CollectionAccess::ReadThree(read) => Some(read),
			_ => None,
		}
	}

	pub(crate) fn third(self) -> Option<u32> {
		match self.access {
			CollectionAccess::ReadThree(read) => Some(read.slot),
			CollectionAccess::WriteThree { source, .. } => Some(source),
			_ => None,
		}
	}

	fn has_float(self) -> bool {
		self.ty == Scalar::F64 || self.read_three().is_some()
	}

	fn owns(self, slot: u32) -> bool {
		self.slot == slot || self.second == Some(slot) || self.third() == Some(slot)
	}

	fn read_operand(self, slot: u32) -> u8 {
		if self.third() == Some(slot) {
			2
		} else {
			u8::from(self.second.is_some() && self.slot != slot)
		}
	}

	fn read_kind(self, slot: u32) -> Scalar {
		match self.read_three() {
			Some(read) => read.kinds[usize::from(self.read_operand(slot))],
			None => self.ty,
		}
	}
}

/// An admitted region. Local slot `i` is frame slot `slots[i]`.
pub(crate) struct Region {
	/// N2: one stable rooted handle, excluded from the scalar slot buffer.
	pub(crate) collection: Option<Collection>,
	/// The packed fill's ordered destinations and stores. Keep the proof
	/// outside the collection descriptor shared by the other loop shapes.
	fill: Option<Fill>,
	/// Slots whose dynamic bool bit the region maintains (the union of exits' `dynamic`).
	pub(crate) tracked: u64,
	pub(crate) function: u32,
	pub(crate) header: u32,
	pub(crate) header_node: u32,
	pub(crate) slots: Vec<u32>,
	pub(crate) entry: Vec<EntryClass>,
	/// Guards the function-level inference also proves (reported; still checked).
	pub(crate) proven: u64,
	pub(crate) nodes: Vec<Node>,
	pub(crate) exits: Vec<Exit>,
	/// B1: the header's iterator, when the header is an `IterNext` over a range (its slot
	/// is not a region slot; its `next` and `end` are `buf[n]`, `buf[n + 1]`).
	pub(crate) iter: Option<IterSpec>,
	/// B1: the most frame slots any inlined callee reserves (0 without a call): the slot
	/// room entry requires.
	pub(crate) callee_slots: u32,
	/// B1: the inlined call sites, in pc order (analysis data: dropped with the nodes after
	/// compile).
	pub(crate) sites: Vec<Site>,
}

impl Region {
	pub(crate) fn native_cells(&self) -> usize {
		if let Some(fill) = self.fills() {
			return self.cells() + fill.count;
		}
		self.cells()
			+ usize::from(self.collection.is_some_and(|c| {
				matches!(
					c.access,
					CollectionAccess::Append(_)
						| CollectionAccess::WritePair(_)
						| CollectionAccess::WriteThree { .. }
				)
			}))
	}

	pub(crate) fn reads_three(&self) -> Option<read_three::ReadThree> {
		self.collection.and_then(Collection::read_three)
	}

	pub(crate) fn writes_pair(&self) -> bool {
		self.collection
			.is_some_and(|c| matches!(c.access, CollectionAccess::WritePair(_)))
	}

	pub(crate) fn fills(&self) -> Option<Fill> {
		self.fill
	}

	pub(crate) fn writes_three(&self) -> bool {
		self.collection
			.is_some_and(|c| matches!(c.access, CollectionAccess::WriteThree { .. }))
	}

	/// The entry buffer's cells: one per touched slot, plus `next` and `end`.
	pub(crate) fn cells(&self) -> usize {
		self.slots.len() + if self.iter.is_some() { 2 } else { 0 }
	}
}

pub(crate) use write_pair::{Fill, MAX_FILL_DESTINATIONS};

/// B1: the header IterNext's iterator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IterSpec {
	/// Frame slot that holds the iterator handle at the header.
	pub(crate) slot: u32,
}

/// B1: one inlined call site of a region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Site {
	/// The caller pc of the Call.
	pub(crate) pc: u32,
	pub(crate) callee: u32,
	/// The site's `Enter` node.
	pub(crate) enter: u32,
	/// The expansion's nodes: `first..end` (Args, then one node per reachable callee pc).
	pub(crate) first: u32,
	pub(crate) end: u32,
	/// The site's Replay exits.
	pub(crate) fuel_exit: u32,
	pub(crate) fault_exit: Option<u32>,
	pub(crate) slots: u32,
	pub(crate) parameters: u32,
	pub(crate) ret: Scalar,
}

/// B1: why an `IterNext` refused its region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IterReason {
	/// Not the header.
	NotHeader,
	/// A second IterNext after the header's.
	Second,
}

/// B1: why a Call was not inlined (its region is refused).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InlineReason {
	/// The Call itself is charged (its cached or encoded flag).
	ChargedCall,
	/// More than [`MAX_INLINE_SITES`] sites.
	Sites,
	/// Reserved calls are interpreter-only, never ordinary callee indices.
	IntrinsicCall,
	/// More than [`MAX_INLINE_INSTRUCTIONS`] callee instructions.
	Size,
	/// More than [`MAX_INLINE_SLOTS`] callee slots.
	Slots,
	/// The callee calls (it is not a leaf).
	NotLeaf,
	/// A callee op outside the inlinable set (every heap op, so no store access).
	Op { callee_pc: u32 },
	/// A callee charge other than exactly one at pc 0 (cached or encoded flag).
	Charged { callee_pc: u32 },
	/// A callee edge back to pc 0 (its one charge would run more than once per call).
	Pc0Reentry { callee_pc: u32 },
	/// A callee edge that is not forward.
	Loop,
	/// One parameter demanded with two types.
	ParamConflict,
	/// A callee operand not proven to be the demanded type.
	Type { callee_pc: u32 },
	/// A callee Copy whose source is not written on every path with one scalar type.
	CopySource { callee_pc: u32 },
	/// A callee Return whose value is not written on every path with one scalar type.
	ReturnSource { callee_pc: u32 },
	/// Reachable Returns of different types.
	ReturnType,
	/// No reachable Return.
	NoReturn,
}

/// What one admitted callee contributes to its caller's analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InlineSummary {
	pub(crate) callee: u32,
	pub(crate) slots: u32,
	pub(crate) parameters: u32,
	/// Per parameter; `None` = never typed-read (the argument is still touched).
	pub(crate) demands: [Option<Scalar>; MAX_INLINE_SLOTS],
	pub(crate) ret: Scalar,
	/// Some reachable callee Arith keeps a fault exit.
	pub(crate) faults: bool,
	/// The expansion's node count: one Arg per parameter plus one node per reachable pc.
	pub(crate) nodes: u32,
}

/// A site during analysis (budgeted).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SiteAnalysis {
	pub(crate) pc: u32,
	pub(crate) summary: InlineSummary,
}

/// Why a candidate header did not produce a region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RegionRefusal {
	/// An independently entered nested snapshot would copy once per outer iteration.
	CollectionInner,
	/// A second collection or an in-region use that could replace/release its root.
	CollectionSlot { pc: u32 },
	/// The header is not a charged instruction (unreachable for validated code).
	NotCharged,
	/// The loop body exceeds [`MAX_REGION_INSTRUCTIONS`].
	Size,
	/// A body instruction other than the header has a predecessor outside the body
	/// (irreducible or multi-entry loop), or is the function entry.
	SideEntry { pc: u32 },
	/// A body instruction outside the admitted set.
	Op { pc: u32 },
	/// More than [`MAX_REGION_SLOTS`] slots touched.
	Slots,
	/// One live-in slot read with two different demanded types.
	LiveIn { pc: u32, slot: u32 },
	/// An operand whose type is not proven to be the one the op demands.
	Type { pc: u32 },
	/// More than [`MAX_REGION_EXITS`] exits.
	Exits,
	/// The analysis transient-bytes budget refused one of this header's allocations.
	Transient,
	/// The region fixpoint reached the [`TRANSFER_FACTOR`] cutoff.
	Steps,
	/// A `Copy` without a definitely written concrete scalar source or an I64-guarded
	/// entry source whose joined current type is I64 in the final fixpoint.
	CopySource { pc: u32 },
	/// B1: an `IterNext` other than the header's.
	Iter { pc: u32, reason: IterReason },
	/// B1: a node other than the header IterNext names the iterator's frame slot (read,
	/// write, Copy, Release, Branch, any Call argument or out), or `out == iterator`.
	IterSlot { pc: u32 },
	/// B1: a Call that cannot be inlined.
	Inline { pc: u32, reason: InlineReason },
}

fn alloc_err() -> Error {
	Error::new(ErrorKind::Allocation, "native region analysis")
}

fn invalid() -> Error {
	Error::new(ErrorKind::InvalidCode, "native region analysis")
}

const ARITH: [Binary; 5] = [
	Binary::Add,
	Binary::Sub,
	Binary::Mul,
	Binary::Div,
	Binary::Rem,
];
const COMPARE: [Binary; 6] = [
	Binary::Eq,
	Binary::Ne,
	Binary::Lt,
	Binary::Le,
	Binary::Gt,
	Binary::Ge,
];

fn float_binary(op: Binary) -> bool {
	matches!(
		op,
		Binary::Add
			| Binary::Sub
			| Binary::Mul
			| Binary::Div
			| Binary::Eq
			| Binary::Ne
			| Binary::Lt
			| Binary::Le
			| Binary::Gt
			| Binary::Ge
	)
}

/// Slot reads of an admitted op, with the type each read demands.
fn reads(op: Op, numeric: Scalar) -> [Option<(u32, Scalar)>; 2] {
	match op {
		Op::Binary { lhs, rhs, .. } | Op::AssignBinary { lhs, rhs, .. } => {
			[Some((lhs, numeric)), Some((rhs, numeric))]
		}
		Op::Unary {
			op: Unary::Neg,
			value,
			..
		} => [Some((value, numeric)), None],
		Op::Cast { value, .. } => [Some((value, Scalar::I64)), None],
		Op::Branch { condition, .. } => [Some((condition, Scalar::Bool)), None],
		Op::Get { index, .. } | Op::Set { index, .. } => [Some((index, Scalar::I64)), None],
		_ => [None, None],
	}
}

/// The slot an admitted op writes.
fn write(op: Op) -> Option<u32> {
	match op {
		Op::Literal { out, .. }
		| Op::Binary { out, .. }
		| Op::AssignBinary { out, .. }
		| Op::Unary {
			op: Unary::Neg,
			out,
			..
		}
		| Op::Copy { out, .. }
		| Op::Cast { out, .. } => Some(out),
		Op::Release { value } => Some(value),
		_ => None,
	}
}

/// The source slot of a Copy: not a typed demand (it never fixes a live-in guard), but it
/// must be written in the region on every path with a concrete scalar type (P2b rule).
fn copy_source(op: Op) -> Option<u32> {
	match op {
		Op::Copy { value, .. } => Some(value),
		_ => None,
	}
}

fn admitted(op: Op) -> bool {
	match op {
		Op::Literal { value, .. } => {
			matches!(
				value,
				Value::I64(_) | Value::Bool(_) | Value::Unit | Value::F64(_)
			)
		}
		Op::Copy { .. } | Op::Release { .. } => true,
		Op::Binary { op, .. } | Op::AssignBinary { op, .. } => {
			ARITH.contains(&op) || COMPARE.contains(&op)
		}
		Op::Branch { .. } | Op::Jump { .. } => true,
		_ => false,
	}
}

fn binary_parts(op: Op) -> Option<(u32, Binary, u32, u32)> {
	match op {
		Op::Binary { out, op, lhs, rhs } | Op::AssignBinary { out, op, lhs, rhs } => {
			Some((out, op, lhs, rhs))
		}
		_ => None,
	}
}

/// Operations the bounded provenance search can cross without losing its value.
fn independent_scalar_op(op: Op, slot: u32) -> bool {
	match op {
		Op::Literal { out, .. } | Op::Release { value: out } => out != slot,
		Op::Copy { out, value } | Op::Unary { out, value, .. } => out != slot && value != slot,
		Op::Binary { out, lhs, rhs, .. } | Op::AssignBinary { out, lhs, rhs, .. } => {
			out != slot && lhs != slot && rhs != slot
		}
		_ => false,
	}
}

fn successors(f: &Function, pc: usize) -> Result<[Option<usize>; 2], Error> {
	f.cached_successors(pc)
}

/// Why an analysis step stopped early: an error of the analysis itself (allocation or
/// invalid code), or the transient-bytes [`Budget`].
#[derive(Debug)]
pub(crate) enum Stop {
	Error(Error),
	Budget,
}

impl From<Error> for Stop {
	fn from(error: Error) -> Self {
		Self::Error(error)
	}
}

impl From<Grow> for Stop {
	fn from(grow: Grow) -> Self {
		match grow {
			Grow::Alloc => Self::Error(alloc_err()),
			Grow::Budget => Self::Budget,
			// Counted by `Budget::violations`; an analysis error like an allocation failure.
			Grow::Invariant => Self::Error(alloc_err()),
		}
	}
}

/// The fixpoint transfer cutoff factor: both region passes together may run at most
/// `TRANSFER_FACTOR * body * max(slots, 1)` transfers, and the function-level inference at
/// most `TRANSFER_FACTOR * instructions * max(slots, 1)`. This is an OPERATIONAL cutoff, not
/// a proof of the fixpoints' complexity. The guarded pass does not reset the allowance.
/// Hitting the cutoff refuses the
/// region (`RegionRefusal::Steps`) or abandons the function-level inference (as past
/// [`MAX_FUNCTION_INFERENCE_CELLS`]); both fall back to the interpreter normally.
pub(crate) const TRANSFER_FACTOR: usize = 8;

fn stop_error(stop: Stop) -> Error {
	match stop {
		Stop::Error(error) => error,
		Stop::Budget => alloc_err(),
	}
}

/// `factor * a * max(b, 1)`, or no cutoff when that overflows.
pub(crate) fn cutoff(factor: usize, a: usize, b: usize) -> usize {
	factor
		.checked_mul(a)
		.and_then(|x| x.checked_mul(b.max(1)))
		.unwrap_or(usize::MAX)
}

/// Every back-edge target of `f`, in pc order: the candidate headers. One linear pass with
/// a bitmap; both buffers are charged to `budget` before they are allocated.
pub(crate) fn scan_headers<'b>(f: &Function, budget: &'b Budget) -> Result<BVec<'b, u32>, Stop> {
	let len = f.len();
	let mut seen: BVec<'b, bool> = BVec::new(budget);
	seen.resize(len, false)?;
	let mut count = 0usize;
	for pc in 0..len {
		for target in successors(f, pc)?.into_iter().flatten() {
			if target <= pc && !seen[target] && !returns_from_step(f, pc as u32) {
				seen[target] = true;
				count += 1;
			}
		}
	}

	let mut headers: BVec<'b, u32> = BVec::with_capacity(budget, count)?;
	for (pc, &is_header) in seen.iter().enumerate() {
		if is_header {
			headers.push(u32::try_from(pc).map_err(|_| invalid())?)?;
		}
	}
	Ok(headers)
}

/// Analyzes every candidate header of function `function` of `code` (at most
/// [`MAX_REGIONS_PER_FUNCTION`]) without a byte limit. `Err` is an allocation or
/// invalid-code failure of the analysis itself, which the caller treats as "no regions"
/// (interpreter fallback). Tests and the P1 hook use it; the production cache streams the
/// same steps ([`scan_headers`], [`FunctionContext::new`], [`FunctionContext::analyze_candidate`])
/// under its budget instead. B1: `code` is the immutable code the executor runs, so an
/// inlined callee is the executed callee.
pub(crate) fn analyze(
	code: &Code,
	function: u32,
) -> Result<Vec<(u32, Result<Region, RegionRefusal>)>, Error> {
	let budget = Budget::unlimited();
	let f = code.function(function).ok_or_else(invalid)?;
	let headers = scan_headers(f, &budget).map_err(stop_error)?;
	let context =
		FunctionContext::new(code, function, &budget, TRANSFER_FACTOR).map_err(stop_error)?;
	let mut out = Vec::new();
	for &header in headers.iter().take(MAX_REGIONS_PER_FUNCTION) {
		let region = match context.analyze_candidate(header) {
			Ok(found) => found.map(|(region, _)| region),
			Err(Stop::Budget) => Err(RegionRefusal::Transient),
			Err(Stop::Error(error)) => return Err(error),
		};
		out.try_push((header, region)).map_err(|_| alloc_err())?;
	}
	Ok(out)
}

const STEP_ENTER: u32 = crate::function::held::Operation::Enter.id();

/// Whether the instruction is the jump back to a draw after the step of a held
/// adapter. It makes no loop: the draw that it repeats already did. Out of line,
/// since the scans that ask are part of the start of every native program.
#[cold]
#[inline(never)]
fn returns_from_step(f: &Function, pc: u32) -> bool {
	let before = |n: usize| {
		(pc as usize)
			.checked_sub(n)
			.and_then(|pc| f.operation(pc).ok())
	};
	matches!(before(0), Some(Op::Jump { .. }))
		&& matches!(before(1), Some(Op::CallValue { .. }))
		&& matches!(
			before(2),
			Some(Op::Call {
				function: STEP_ENTER,
				..
			})
		)
}

fn index_of(body: &[u32], pc: usize) -> Option<usize> {
	let pc = u32::try_from(pc).ok()?;
	body.binary_search(&pc).ok()
}

/// The function-level state every header of one function shares, built once per function:
/// the sorted predecessor arcs and the function-level type inference. Both are charged to
/// the budget for as long as the context lives.
pub(crate) struct FunctionContext<'f, 'b> {
	/// B1: the whole code, for the callees of inlined calls.
	code: &'f Code,
	f: &'f Function,
	function: u32,
	budget: &'b Budget,
	/// `(target, source)` of every successor arc, sorted by target.
	edges: BVec<'b, (u32, u32)>,
	reachable: BVec<'b, bool>,
	/// The function-level inference, `instructions * slots` cells, if it ran.
	types: Option<BVec<'b, Ty>>,
	factor: usize,
	/// The most fixpoint transfers one header used (tests and diagnostics).
	max_transfers: core::cell::Cell<usize>,
}

impl<'f, 'b> FunctionContext<'f, 'b> {
	/// Builds the predecessor arcs (exact capacity, counted first) and runs the
	/// function-level inference of function `function` of `code`, every buffer charged
	/// before it is allocated. `factor` is the transfer cutoff factor ([`TRANSFER_FACTOR`]
	/// in production).
	pub(crate) fn new(
		code: &'f Code,
		function: u32,
		budget: &'b Budget,
		factor: usize,
	) -> Result<Self, Stop> {
		let f = code.function(function).ok_or_else(invalid)?;
		let len = f.len();
		let mut count = 0usize;
		for pc in 0..len {
			count += successors(f, pc)?.into_iter().flatten().count();
		}

		let mut edges: BVec<'b, (u32, u32)> = BVec::with_capacity(budget, count)?;
		for pc in 0..len {
			for t in successors(f, pc)?.into_iter().flatten() {
				edges.push((t as u32, pc as u32))?;
			}
		}
		edges.sort_unstable();

		let mut reachable = BVec::new(budget);
		reachable.resize(len, false)?;
		let mut pending = BVec::with_capacity(budget, len)?;
		if len != 0 {
			reachable[0] = true;
			pending.push(0usize)?;
		}
		while let Some(pc) = pending.pop() {
			for target in successors(f, pc)?.into_iter().flatten() {
				if !reachable[target] {
					reachable[target] = true;
					pending.push(target)?;
				}
			}
		}
		drop(pending);
		let types = function_types_in(f, budget, factor)?;

		Ok(Self {
			code,
			f,
			function,
			budget,
			edges,
			reachable,
			types,
			factor,
			max_transfers: core::cell::Cell::new(0),
		})
	}

	fn preds(&self, pc: u32) -> &[(u32, u32)] {
		let start = self.edges.partition_point(|e| e.0 < pc);
		let end = self.edges.partition_point(|e| e.0 <= pc);
		&self.edges[start..end]
	}

	/// The function-level type state at `header`, if that inference ran.
	fn static_at(&self, header: u32) -> Option<&[Ty]> {
		let n = self.f.slots as usize;
		self.types.as_ref().map(|t| &t[header as usize * n..][..n])
	}

	/// The most fixpoint transfers any header of this context used so far.
	pub(crate) fn max_transfers(&self) -> usize {
		self.max_transfers.get()
	}

	/// The bytes this context itself holds charged (arcs and inference; tests).
	#[cfg(test)]
	pub(crate) fn charged_for_test(&self) -> usize {
		self.edges.charged()
			+ self.reachable.charged()
			+ self.types.as_ref().map_or(0, |t| t.charged())
	}

	/// One candidate header. On success, the region and the bytes of its five vectors
	/// (slots, entry, nodes, exits, sites; by capacity), which stay charged to the budget:
	/// the caller adopts them (`budget::Held::adopt`). `Err(Stop::Budget)`: the
	/// transient-bytes budget refused an allocation (nothing of this header stays charged).
	pub(crate) fn analyze_candidate(
		&self,
		header: u32,
	) -> Result<Result<(Region, usize), RegionRefusal>, Stop> {
		let attempts = length::Attempts::default();
		let mut result = self.analyze_header::<false>(header, None, &attempts, None)?;
		if let Some(bound) = attempts
			.length
			.get()
			.filter(|b| b.storage == pair::Storage::Packed)
		{
			if let Some(ty) = packed_kind_hint(self, bound.pc, bound.owner)? {
				return self.analyze_header::<true>(header, Some(ty), &attempts, None);
			}
			return Ok(result);
		}
		if let Err(RegionRefusal::Inline { pc, .. }) = result {
			if let Some(Op::Get { value, .. }) =
				packed_read(self.f, self.f.operation(pc as usize)?)?
			{
				// Select a specialization from the constructor feeding this local.
				// The two actual owner kinds are independently checked at entry.
				if let Some(ty) = packed_kind_hint(self, pc, value)? {
					return self.analyze_header::<true>(header, Some(ty), &attempts, None);
				}
			}
		}

		if let Err(RegionRefusal::Op { pc } | RegionRefusal::Inline { pc, .. }) = result {
			let op = self.f.operation(pc as usize)?;
			if self.f.is_file_main()
				&& (matches!(
					op,
					Op::Cast {
						tag: super::value::Type::F64,
						..
					}
				) || write_pair::packed_store(self.f, op)?.is_some())
			{
				attempts.transfers.set(0);
				return self.analyze_header::<true>(header, Some(Scalar::F64), &attempts, None);
			}
		}

		let collection = match result {
			Err(RegionRefusal::Op { pc }) => match self.f.operation(pc as usize)? {
				Op::Get { value, .. } | Op::Set { value, .. } | Op::Push { value, .. } => {
					Some(value)
				}
				Op::Len { .. } => attempts.length.get().map(|b| b.owner),
				_ => None,
			},
			_ => None,
		};
		if let Some(receiver) = collection {
			result = self.analyze_header::<false>(header, Some(Scalar::I64), &attempts, None)?;
			if matches!(
				result,
				Err(RegionRefusal::Type { .. }
					| RegionRefusal::CopySource { .. }
					| RegionRefusal::LiveIn { .. })
			) {
				let integer_type_pc = match result {
					Err(RegionRefusal::Type { pc }) => Some(pc),
					_ => None,
				};
				result =
					self.analyze_header::<false>(header, Some(Scalar::Bool), &attempts, None)?;
				let refusal = result.as_ref().err();
				if self.float_element_refusal(refusal)?
					|| matches!(refusal, Some(&RegionRefusal::Type {pc}) if integer_type_pc == Some(pc) && self.negated_element_hint(header, pc, receiver)?)
				{
					result =
						self.analyze_header::<false>(header, Some(Scalar::F64), &attempts, None)?;
				}
			}
		}
		if result.is_err() && matches!(self.f.operation(header as usize)?, Op::IterNext { .. }) {
			for ty in [Scalar::I64, Scalar::Bool] {
				let vector = self.analyze_header::<false>(header, None, &attempts, Some(ty))?;
				if vector.is_ok() {
					return Ok(vector);
				}
				if ty == Scalar::Bool && self.float_element_refusal(vector.as_ref().err())? {
					let float =
						self.analyze_header::<false>(header, None, &attempts, Some(Scalar::F64))?;
					if float.is_ok() {
						return Ok(float);
					}
				}
			}
		}
		Ok(result)
	}

	/// Only retry a refused collection on positive float evidence at the failing
	/// instruction. The guarded region still proves the element and its uses.
	fn float_element_refusal(&self, refusal: Option<&RegionRefusal>) -> Result<bool, Error> {
		let Some(&RegionRefusal::Type { pc }) = refusal else {
			return Ok(false);
		};
		let Some(types) = self.static_at(pc) else {
			return Ok(false);
		};
		let op = self.f.operation(pc as usize)?;
		Ok(match op {
			Op::Push { new, .. } | Op::Set { new, .. } => types.get(new as usize) == Some(&Ty::F64),
			Op::Unary {
				op: Unary::Neg,
				value,
				..
			} => matches!(types.get(value as usize), Some(&Ty::F64 | &Ty::MIXED_FLOAT)),
			_ => binary_parts(op).is_some_and(|(_, op, lhs, rhs)| {
				float_binary(op)
					&& [lhs, rhs].iter().any(|&slot| {
						matches!(types.get(slot as usize), Some(&Ty::F64 | &Ty::MIXED_FLOAT))
					})
			}),
		})
	}

	/// Look only along the local def-use chain. The F64 analysis still has to
	/// accept the whole region, and its entry guard checks every vector element.
	fn negated_element_hint(&self, header: u32, pc: u32, receiver: u32) -> Result<bool, Error> {
		const WINDOW: u32 = 8;
		let Op::Unary {
			op: Unary::Neg,
			mut value,
			mut out,
		} = self.f.operation(pc as usize)?
		else {
			return Ok(false);
		};
		let straight = |from: u32, to: u32| -> Result<bool, Error> {
			Ok(self.preds(to) == [(to, from)]
				&& successors(self.f, from as usize)? == [Some(to as usize), None])
		};
		let mut read = pc;
		loop {
			if read <= header || pc - read == WINDOW || !straight(read - 1, read)? {
				return Ok(false);
			}
			read -= 1;
			match self.f.operation(read as usize)? {
				Op::Get {
					out, value: owner, ..
				} if out == value => {
					if owner != receiver {
						return Ok(false);
					}
					break;
				}
				Op::Copy { out, value: source } if out == value => value = source,
				op if independent_scalar_op(op, value) => (),
				_ => return Ok(false),
			}
		}
		for at in pc + 1..=pc.saturating_add(WINDOW) {
			if at as usize >= self.f.len() || !straight(at - 1, at)? {
				break;
			}
			let op = self.f.operation(at as usize)?;
			if let Some((_, binary, lhs, rhs)) = binary_parts(op) {
				if lhs == out || rhs == out {
					let peer = if lhs == out { rhs } else { lhs };
					return Ok(peer != out
						&& float_binary(binary)
						&& matches!(
							self.static_at(at).and_then(|s| s.get(peer as usize)),
							Some(&Ty::F64 | &Ty::MIXED_FLOAT)
						));
				}
			}
			match op {
				Op::Copy { value, out: dest } if value == out => out = dest,
				op if independent_scalar_op(op, out) => (),
				_ => break,
			}
		}
		Ok(false)
	}

	/// A separate guarded variant; only used after Range refusal for ambiguous headers.
	pub(crate) fn analyze_vector(
		&self,
		header: u32,
		ty: Scalar,
	) -> Result<Result<(Region, usize), RegionRefusal>, Stop> {
		self.analyze_header::<false>(header, None, &length::Attempts::default(), Some(ty))
	}

	/// Canonical Range -> IterStart provenance, with a single live incoming edge.
	/// Unknown provenance remains eligible for a cold vector alternative.
	pub(crate) fn proven_range(&self, region: &Region) -> bool {
		let Some(iter) = region.iter else {
			return false;
		};
		let caller_end = region
			.sites
			.first()
			.map_or(region.nodes.len(), |s| s.first as usize);
		let mut incoming = self.preds(region.header).iter().filter(|&&(_, source)| {
			self.reachable[source as usize]
				&& !region.nodes[..caller_end].iter().any(|n| n.pc == source)
		});
		let Some(&(_, start)) = incoming.next() else {
			return false;
		};
		if incoming.next().is_some() {
			return false;
		}
		let previous = |pc| {
			let mut preds = self
				.preds(pc)
				.iter()
				.filter(|&&(_, source)| self.reachable[source as usize]);
			let &(_, source) = preds.next()?;
			(preds.next().is_none() && source < pc).then_some(source)
		};
		let mut pc = start;
		let mut slot = iter.slot;
		let mut range = false;
		// A strictly decreasing, single-predecessor chain. Only known slot-preserving
		// operations are crossed; copies rename the sought definition.
		loop {
			match self.f.operation(pc as usize) {
				Ok(Op::IterStart { out, value }) if !range && out == slot => {
					slot = value;
					range = true;
				}
				Ok(Op::Range { out, .. }) if range && out == slot => return true,
				Ok(Op::Copy { out, value }) => {
					if out == slot {
						slot = value;
					}
				}
				Ok(Op::Literal { out, .. } | Op::List { out, .. }) if out != slot => {}
				Ok(Op::Release { value }) if value != slot => {}
				Ok(Op::Jump { .. }) => {}
				_ => return false,
			}
			let Some(prev) = previous(pc) else {
				return false;
			};
			pc = prev;
		}
	}

	/// Select candidate float operations for the guarded vector only. This tracks
	/// possible origins. The ordinary reaching-write proof still checks both inputs
	/// on every incoming path and guards any live-in before generated code runs.
	#[allow(clippy::too_many_arguments)]
	fn float_element_ops(
		&self,
		body: &[u32],
		ops: &[Op],
		slots: &[u32],
		vector: Option<Scalar>,
		collection: Collection,
		header: usize,
		transfers: &core::cell::Cell<usize>,
		float_ops: &mut [u64],
	) -> Result<Result<(), RegionRefusal>, Stop> {
		let bit = |slot: u32| {
			slots
				.binary_search(&slot)
				.map(|i| 1u64 << i)
				.map_err(|_| invalid())
		};
		let mut incoming = BVec::new(self.budget);
		incoming.resize(body.len(), None)?;
		let mut initial = 0u64;
		if let Some(at) = self.static_at(body[header]) {
			for (i, &slot) in slots.iter().enumerate() {
				if at.get(slot as usize) == Some(&Ty::F64) {
					initial |= 1 << i;
				}
			}
		}
		incoming[header] = Some(initial);
		// Repeat in program order until no edge contributes a new origin.
		let limit = cutoff(self.factor, body.len(), slots.len());
		loop {
			let mut changed = false;
			for (i, &op) in ops.iter().enumerate() {
				let Some(before) = incoming[i] else { continue };
				if transfers.get() >= limit {
					return Ok(Err(RegionRefusal::Steps));
				}
				transfers.set(transfers.get() + 1);
				let mut after = before;
				let assignment = match op {
					Op::Get { out, value, .. } => {
						Some((out, collection.read_kind(value) == Scalar::F64))
					}
					Op::IterNext { out, .. } => Some((out, vector == Some(Scalar::F64))),
					Op::Copy { out, value } => Some((out, before & bit(value)? != 0)),
					Op::Literal { out, value } => Some((out, matches!(value, Value::F64(_)))),
					Op::Cast { out, tag, .. } => Some((out, tag == super::value::Type::F64)),
					Op::Unary {
						out,
						op: Unary::Neg,
						value,
					} => {
						let float = before & bit(value)? != 0;
						if float {
							float_ops[i / 64] |= 1 << (i % 64);
						}
						Some((out, float))
					}
					Op::Call { out, .. } | Op::Len { out, .. } => Some((out, false)),
					_ => {
						if let Some((out, binary, lhs, rhs)) = binary_parts(op) {
							let marked = float_ops[i / 64] & (1 << (i % 64)) != 0;
							let float = marked
								|| (float_binary(binary) && before & (bit(lhs)? | bit(rhs)?) != 0);
							if float {
								float_ops[i / 64] |= 1 << (i % 64);
							}
							Some((out, float && !COMPARE.contains(&binary)))
						} else {
							write(op).map(|out| (out, false))
						}
					}
				};
				if let Some((out, float)) = assignment {
					let dest = bit(out)?;
					after = if float { after | dest } else { after & !dest };
				}
				for (edge, pc) in successors(self.f, body[i] as usize)?
					.into_iter()
					.enumerate()
				{
					let Some(next) = pc.and_then(|pc| index_of(body, pc)) else {
						continue;
					};
					let state = if edge == 1 && matches!(op, Op::IterNext { .. }) {
						before
					} else {
						after
					};
					let joined = incoming[next].unwrap_or(0) | state;
					if incoming[next] != Some(joined) {
						incoming[next] = Some(joined);
						changed = true;
					}
				}
			}
			if !changed {
				return Ok(Ok(()));
			}
		}
	}

	fn analyze_header<const PACKED: bool>(
		&self,
		header: u32,
		element: Option<Scalar>,
		attempts: &length::Attempts,
		vector: Option<Scalar>,
	) -> Result<Result<(Region, usize), RegionRefusal>, Stop> {
		let f = self.f;
		let budget = self.budget;
		let function = self.function;
		let transfers_used = &attempts.transfers;
		let bound = attempts
			.length
			.get()
			.filter(|b| element.is_some() && (b.storage == pair::Storage::Packed) == PACKED);
		let len = f.len();
		let h = header as usize;
		if h >= len {
			return Err(invalid().into());
		}
		if !f.instructions()[h].is_charged() {
			return Ok(Err(RegionRefusal::NotCharged));
		}

		// Forward reachability from the header, so the backward walk stays inside the part
		// of the function the header can reach (a side entry is then seen at the entered
		// node).
		let mut forward: BVec<'b, bool> = BVec::new(budget);
		forward.resize(len, false)?;
		let mut stack: BVec<'b, u32> = BVec::new(budget);
		forward[h] = true;
		stack.push(header)?;
		while let Some(pc) = stack.pop() {
			for q in successors(f, pc as usize)?.into_iter().flatten() {
				if !forward[q] {
					forward[q] = true;
					stack.push(q as u32)?;
				}
			}
		}

		// Natural loop: the header plus every header-reachable instruction that reaches a
		// back-edge source without passing through the header.
		let mut in_body: BVec<'b, bool> = BVec::new(budget);
		in_body.resize(len, false)?;
		in_body[h] = true;
		let mut size = 1usize;
		for &(_, source) in self.preds(header) {
			// The step of a held adapter runs after the region has left at the
			// none edge, and enters the loop from outside.
			if source >= header && forward[source as usize] && !returns_from_step(f, source) {
				stack.push(source)?;
			}
		}
		while let Some(pc) = stack.pop() {
			if in_body[pc as usize] {
				continue;
			}
			in_body[pc as usize] = true;
			size += 1;
			if size > MAX_REGION_INSTRUCTIONS {
				return Ok(Err(RegionRefusal::Size));
			}
			for &(_, source) in self.preds(pc) {
				if !in_body[source as usize] && forward[source as usize] {
					stack.push(source)?;
				}
			}
		}
		drop(stack);
		if !PACKED
			&& element.is_some()
			&& (0..h).any(|q| {
				forward[q]
					&& f.instructions()[q].is_charged()
					&& self
						.preds(q as u32)
						.iter()
						.any(|&(_, source)| source >= header)
			}) {
			return Ok(Err(RegionRefusal::CollectionInner));
		}
		drop(forward);

		let mut body: BVec<'b, u32> = BVec::with_capacity(budget, size)?;
		for pc in 0..len {
			if in_body[pc] {
				body.push(pc as u32)?;
			}
		}

		// Side entries: every non-header body instruction is entered only from the body (so
		// the header dominates it), and the function entry (pc 0) is an entry of its own.
		for &pc in body.iter() {
			if pc == header {
				continue;
			}
			if pc == 0
				|| self
					.preds(pc)
					.iter()
					.any(|&(_, s)| self.reachable[s as usize] && !in_body[s as usize])
			{
				return Ok(Err(RegionRefusal::SideEntry { pc }));
			}
		}
		drop(in_body);

		// Admission and touched slots (the interpreter footprint; the header IterNext's iterator
		// operand is not a slot). B1: the header IterNext over a range, and inlined calls,
		// whose summaries (and their typing buffers, freed per site) are built here.
		let mut collection: Option<Collection> = if let Some(ty) = vector {
			let Op::IterNext { iterator, .. } = f.operation(h)? else {
				return Ok(Err(RegionRefusal::Op { pc: header }));
			};
			Some(Collection {
				storage: pair::Storage::Snapshot,
				second: None,
				access: CollectionAccess::ReadOnly,
				iteration: true,
				slot: iterator,
				ty,
				writes: false,
				scratch_bytes: cache::MAX_TRANSIENT_ANALYSIS_BYTES,
			})
		} else {
			None
		};
		let mut store_pc = None;
		let mut fill = None;
		if PACKED {
			'packed: {
				let mut roots = [None; 2];
				for &pc in body.iter() {
					let op = f.operation(pc as usize)?;
					if let Some(Op::Get { value, .. }) = packed_read(f, op)? {
						if !roots.contains(&Some(value)) {
							if roots[0].is_some() && element == Some(Scalar::Bool) {
								return Ok(Err(RegionRefusal::CollectionSlot { pc }));
							}
							let Some(root) = roots.iter_mut().find(|root| root.is_none()) else {
								let [Some(first), Some(second)] = roots else {
									return Err(invalid().into());
								};
								if store_pc.is_some() || bound.is_some() {
									return Ok(Err(RegionRefusal::CollectionSlot { pc }));
								}
								match read_three::prove(
									self,
									&body,
									header,
									[first, second, value],
									pc,
								)? {
									Ok(read) => collection = Some(read),
									Err(refusal) => return Ok(Err(refusal)),
								}
								break 'packed;
							};
							*root = Some(value);
						}
					} else if element == Some(Scalar::F64)
						&& matches!(
							op,
							Op::Call {
								function: code::ARRAY_SET,
								..
							}
						) {
						if let Some(first) = store_pc.replace(pc) {
							if roots == [None, None] && bound.is_none() && f.is_file_main() {
								let Some((Op::Set { value, .. }, _)) =
									write_pair::packed_store(f, f.operation(first as usize)?)?
								else {
									return Err(invalid().into());
								};
								if let Some(proof) = self.prove_fill(&body, header, first, value)? {
									collection = Some(proof.collection());
									fill = Some(proof);
									break 'packed;
								}
							}
							return Ok(Err(RegionRefusal::CollectionSlot { pc }));
						}
					} else if matches!(
						op,
						Op::Get { .. } | Op::Set { .. } | Op::Push { .. } | Op::IterNext { .. }
					) {
						// Only a projected ARRAY_INDEX reads a packed owner. Scalar
						// computation and script calls use the shared admission below.
						return Ok(Err(RegionRefusal::Op { pc }));
					}
				}
				// Length reads the primary operand's length even when its indexed read
				// appears second in the loop.
				if bound.is_some_and(|b| roots[1] == Some(b.owner)) {
					roots.swap(0, 1);
				}
				let access = if let Some(pc) = store_pc {
					let Some((Op::Set { value, .. }, _)) =
						write_pair::packed_store(f, f.operation(pc as usize)?)?
					else {
						return Err(invalid().into());
					};

					if roots == [None, None] && bound.is_none() && self.f.is_file_main() {
						let Some(proof) = self.prove_fill(&body, header, pc, value)? else {
							return Ok(Err(RegionRefusal::CollectionSlot { pc }));
						};
						collection = Some(proof.collection());
						fill = Some(proof);
						break 'packed;
					}
					if let [Some(a), Some(b)] = roots {
						if a != value && b != value && bound.is_none() {
							let Some(writer) =
								self.prove_write_three(&body, header, pc, value, [a, b])?
							else {
								return Ok(Err(RegionRefusal::CollectionSlot { pc }));
							};
							collection = Some(writer);
							break 'packed;
						}
					}
					if roots[1] == Some(value) {
						roots.swap(0, 1);
					}
					let (source, reads_destination) = match roots {
						[Some(destination), Some(source)] if destination == value => (source, true),
						[Some(source), None] if source != value => (source, false),
						_ => return Ok(Err(RegionRefusal::CollectionSlot { pc })),
					};
					if bound.is_some() {
						return Ok(Err(RegionRefusal::CollectionSlot { pc }));
					}
					let Some(proof) =
						self.prove_write_pair(&body, header, pc, value, source, reads_destination)?
					else {
						return Ok(Err(RegionRefusal::CollectionSlot { pc }));
					};
					roots = [Some(value), Some(source)];
					CollectionAccess::WritePair(proof)
				} else {
					CollectionAccess::ReadOnly
				};
				let Some(slot) = roots[0] else {
					return Ok(Err(RegionRefusal::Op { pc: header }));
				};
				let second = roots[1].unwrap_or(slot);
				// Owners may only be the receiver argument of the recognized read.
				for &pc in body.iter() {
					let op = f.operation(pc as usize)?;
					let touches = if store_pc == Some(pc) || bound.is_some_and(|b| pc == b.pc) {
						false
					} else if let Some(Op::Get { out, index, .. }) = packed_read(f, op)? {
						[out, index].iter().any(|s| *s == slot || *s == second)
					} else {
						if element == Some(Scalar::Bool) && matches!(op, Op::Call { .. }) {
							return Ok(Err(RegionRefusal::Op { pc }));
						}
						let (args, fixed) = footprint(f, op)?;
						args.iter()
							.copied()
							.chain(fixed.into_iter().flatten())
							.any(|s| s == slot || s == second)
					};
					if touches {
						return Ok(Err(RegionRefusal::CollectionSlot { pc }));
					}
				}
				collection = Some(Collection {
					slot,
					storage: pair::Storage::Packed,
					second: Some(second),
					ty: element.ok_or_else(invalid)?,
					writes: store_pc.is_some(),
					iteration: false,
					access,
					scratch_bytes: if store_pc.is_some() {
						cache::MAX_TRANSIENT_ANALYSIS_BYTES
					} else {
						0
					},
				});
			}
		}

		let mut append = None;
		let mut append_root = None;
		let mut append_pushes = 0;
		if !PACKED && element.is_some() {
			for &pc in body.iter() {
				if let Op::Push { value, .. } = f.operation(pc as usize)? {
					append_pushes += 1;
					let mut root = value;
					for &q in body.iter() {
						if let Op::Copy { out, value: src } = f.operation(q as usize)? {
							if out == value {
								if root != value && root != src {
									return Ok(Err(RegionRefusal::CollectionSlot { pc }));
								}
								root = src;
							}
						}
					}
					if append_root.is_some_and(|r| r != root) {
						return Ok(Err(RegionRefusal::CollectionSlot { pc }));
					}
					append_root = Some(root);
				}
			}
			if let Some(root) = append_root {
				let mut aliases = 0u64;
				for &pc in body.iter() {
					if let Op::Copy { out, value } = f.operation(pc as usize)? {
						if value == root && out != root && out < 64 {
							aliases |= 1u64 << out;
						}
					}
				}
				append = Some(Append {
					aliases,
					pushes: append_pushes,
				});
			}
		}
		let alias =
			|slot: u32| append.is_some_and(|a| slot < 64 && a.aliases & (1u64 << slot) != 0);
		let normalized = |pc: u32| -> Result<Op, Error> {
			let op = f.operation(pc as usize)?;
			if let Some(b) = bound {
				if let Some(projected) = b.project(pc, op) {
					return Ok(projected);
				}
			}
			if PACKED {
				if store_pc == Some(pc) || fill.is_some_and(|f| f.ordinal(pc).is_some()) {
					return write_pair::packed_store(f, op)?
						.map(|(op, _)| op)
						.ok_or_else(invalid);
				}
				return Ok(packed_read(f, op)?.unwrap_or(op));
			}
			Ok(match op {
				Op::Copy { out, value } if alias(out) && Some(value) == append_root => {
					Op::Literal {
						out,
						value: Value::I64(1),
					}
				}
				_ => op,
			})
		};
		if let Some(ty) = element.filter(|_| !PACKED) {
			for &pc in body.iter() {
				if let Op::Set { new, .. } | Op::Push { new, .. } = f.operation(pc as usize)? {
					if ty != Scalar::F64
						&& self.static_at(pc).and_then(|s| s.get(new as usize)) == Some(&Ty::F64)
					{
						return Ok(Err(RegionRefusal::Type { pc }));
					}
				}
				if let Op::Get { value, .. } | Op::Set { value, .. } | Op::Push { value, .. } =
					f.operation(pc as usize)?
				{
					let value = if alias(value) {
						append_root.ok_or_else(invalid)?
					} else {
						value
					};
					if let Some(mut c) = collection.filter(|c| c.slot != value) {
						if c.writes || !matches!(f.operation(pc as usize)?, Op::Get { .. }) {
							return Ok(Err(RegionRefusal::CollectionSlot { pc }));
						}
						let mut owners = [c.slot, value];
						if let Some(bad) = pair::invalid_use(f, &body, owners, bound)? {
							return Ok(Err(RegionRefusal::CollectionSlot { pc: bad }));
						}
						if bound.is_some_and(|b| b.owner == value) {
							owners.swap(0, 1);
						}
						c.slot = owners[0];
						c.second = Some(owners[1]);
						c.storage = pair::Storage::Tagged;
						c.scratch_bytes = 0;
						collection = Some(c);
						break;
					}
					let writes = collection.is_some_and(|c| c.writes)
						|| matches!(f.operation(pc as usize)?, Op::Set { .. } | Op::Push { .. });
					collection = Some(Collection {
						storage: pair::Storage::Snapshot,
						second: None,
						access: append.map_or(CollectionAccess::ReadOnly, CollectionAccess::Append),
						iteration: false,
						slot: value,
						ty,
						writes,
						scratch_bytes: cache::MAX_TRANSIENT_ANALYSIS_BYTES,
					});
				}
			}
			let Some(c) = collection else {
				return Ok(Err(RegionRefusal::Op { pc: header }));
			};
			for &pc in body.iter() {
				let op = f.operation(pc as usize)?;
				let (args, fixed) = footprint(f, op)?;
				let alias_allowed = match op {
					Op::Copy { out, value } if alias(out) || alias(value) => {
						alias(out) && value == c.slot
					}
					Op::Release { value } if alias(value) => true,
					Op::Push { value, new } => !alias(new) && (value == c.slot || alias(value)),
					_ => !fixed.into_iter().flatten().any(alias),
				};
				let allowed = match op {
					Op::Len { .. } if bound.is_some_and(|b| pc == b.pc) => true,
					Op::Get { out, index, .. } => out != c.slot && index != c.slot,
					Op::Set { index, new, .. } => index != c.slot && new != c.slot,
					Op::Push { new, .. } => new != c.slot,
					Op::Copy { out, value } if alias(out) && value == c.slot => true,
					_ => !args
						.iter()
						.copied()
						.chain(fixed.into_iter().flatten())
						.any(|slot| slot == c.slot),
				};
				if !allowed || !alias_allowed || matches!(op, Op::Call { .. }) {
					return Ok(Err(RegionRefusal::CollectionSlot { pc }));
				}
			}
		}
		// Mark the instructions that use F64. Every other arithmetic node keeps
		// the existing checked integer contract. The natural loop size is bounded.
		let mut float_ops = [0u64; MAX_REGION_INSTRUCTIONS.div_ceil(64)];
		let mut ops: BVec<'b, Op> = BVec::with_capacity(budget, body.len())?;
		let mut slots: BVec<'b, u32> = BVec::new(budget);
		let mut iter: Option<IterSpec> = None;
		let mut sites: BVec<'b, SiteAnalysis> = BVec::new(budget);
		for &pc in body.iter() {
			let op = normalized(pc)?;
			if let Some((_, binary, lhs, rhs)) = binary_parts(op) {
				if let Some(at) = self.static_at(pc) {
					let a = at.get(lhs as usize).copied().ok_or_else(invalid)?;
					let b = at.get(rhs as usize).copied().ok_or_else(invalid)?;
					if a == Ty::F64 && b == Ty::F64 && float_binary(binary) {
						float_ops[ops.len() / 64] |= 1 << (ops.len() % 64);
					} else if (matches!(a, Ty::F64 | Ty::MIXED_FLOAT)
						|| matches!(b, Ty::F64 | Ty::MIXED_FLOAT))
						&& !collection.is_some_and(Collection::has_float)
					{
						return Ok(Err(RegionRefusal::Type { pc }));
					}
				}
			}
			let mut header_iterator = None;
			match op {
				Op::Unary {
					op: Unary::Neg,
					value,
					..
				} => {
					let ty = self.static_at(pc).and_then(|at| at.get(value as usize));
					if ty == Some(&Ty::F64) {
						float_ops[ops.len() / 64] |= 1 << (ops.len() % 64);
					} else if let Some(c) = collection {
						// Keep the first refusal at Neg when the existing bounded proof
						// identifies a float use; the ordinary Vec can install only one type.
						if (c.ty == Scalar::Bool && ty != Some(&Ty::I64))
							|| (!PACKED
								&& !c.iteration
								&& c.ty == Scalar::I64
								&& (ty == Some(&Ty::MIXED_FLOAT)
									|| self.negated_element_hint(header, pc, c.slot)?))
						{
							return Ok(Err(RegionRefusal::Type { pc }));
						}
					}
				}
				Op::Cast {
					tag: super::value::Type::F64,
					..
				} if PACKED && fill.is_some() => {}
				Op::Len { .. } if bound.is_some_and(|b| pc == b.pc) => {}
				Op::Get { .. } | Op::Set { .. } | Op::Push { .. }
					if collection.is_some_and(|c| !c.iteration) => {}
				Op::IterNext { iterator, .. } => {
					if pc == header && iter.is_none() {
						iter = Some(IterSpec { slot: iterator });
						header_iterator = Some(iterator);
					} else if iter.is_some() {
						return Ok(Err(RegionRefusal::Iter {
							pc,
							reason: IterReason::Second,
						}));
					} else {
						return Ok(Err(RegionRefusal::Iter {
							pc,
							reason: IterReason::NotHeader,
						}));
					}
				}
				Op::Call { .. } => {
					if sites.charged() == 0 {
						sites = BVec::with_capacity(budget, MAX_INLINE_SITES)?;
					}
					match inline_summary(self.code, f, pc, op, sites.len(), budget)? {
						Ok(typing) => {
							note_inline_charged(sites.charged() + typing.charged());
							sites.push(SiteAnalysis {
								pc,
								summary: typing.summary,
							})?;
						}
						Err(reason) => {
							if element.is_none() && vector.is_none() {
								if let Op::Call {
									out,
									function: code::ARRAY_LEN,
									args_start,
									args_len: 1,
								} = op
								{
									let owner = call_args(f, args_start, 1)?[0];
									attempts.length.set(
										self.condition_length(&body, header, pc, out, owner, true)?,
									);
								}
							}
							return Ok(Err(RegionRefusal::Inline { pc, reason }));
						}
					}
				}
				_ => {
					if !admitted(op) {
						if element.is_none() && vector.is_none() {
							if let Op::Len { out, value } = op {
								attempts.length.set(
									self.condition_length(&body, header, pc, out, value, false)?,
								);
							}
						}
						return Ok(Err(RegionRefusal::Op { pc }));
					}
				}
			}
			let (args, fixed) = footprint(f, op)?;
			let mut skip = header_iterator;
			for slot in args.iter().copied().chain(fixed.into_iter().flatten()) {
				// Exactly the header's iterator OPERAND is skipped (once); an `out` naming
				// the same slot stays touched and is refused below.
				if collection.is_some_and(|c| c.owns(slot))
					|| (PACKED && fill.is_some_and(|f| f.destinations[..f.count].contains(&slot)))
				{
					continue;
				}
				if skip == Some(slot) {
					skip = None;
					continue;
				}
				if !slots.contains(&slot) {
					if slots.len() >= MAX_REGION_SLOTS {
						return Ok(Err(RegionRefusal::Slots));
					}
					slots.push(slot)?;
				}
			}
			ops.push(op)?;
		}
		// B1: slot aliases of the iterator are refused statically: any footprint, other than
		// the header IterNext's iterator operand, that names its slot.
		if let Some(spec) = iter {
			for (i, &pc) in body.iter().enumerate() {
				let (args, fixed) = footprint(f, ops[i])?;
				let named = args
					.iter()
					.copied()
					.chain(fixed.into_iter().flatten())
					.filter(|&s| s == spec.slot)
					.count();
				let allowed = usize::from(pc == header);
				if named > allowed {
					return Ok(Err(RegionRefusal::IterSlot { pc }));
				}
			}
			if slots.contains(&spec.slot) {
				return Err(invalid().into());
			}
		}
		slots.sort_unstable();
		let n = slots.len();
		if (append.is_some() && n + usize::from(iter.is_some()) * 2 + 1 > MAX_REGION_CELLS)
			|| (PACKED && fill.is_some_and(|f| n + f.count > MAX_REGION_CELLS))
		{
			return Ok(Err(RegionRefusal::Slots));
		}
		let local = |slot: u32| slots.binary_search(&slot).map_err(|_| invalid());
		let header_index = index_of(&body, h).ok_or_else(invalid)?;
		if let Some(collection) = collection.filter(|c| c.has_float()) {
			if let Err(reason) = self.float_element_ops(
				&body,
				&ops,
				&slots,
				vector,
				collection,
				header_index,
				transfers_used,
				&mut float_ops,
			)? {
				return Ok(Err(reason));
			}
		}
		let site_of = |pc: u32| -> Result<usize, Stop> {
			sites
				.binary_search_by_key(&pc, |s| s.pc)
				.map_err(|_| invalid().into())
		};
		let is_float = |i: usize| float_ops[i / 64] & (1 << (i % 64)) != 0;
		let ret_of = |i: usize| -> Result<Option<Scalar>, Stop> {
			Ok(match ops[i] {
				Op::Call { .. } => Some(sites[site_of(body[i])?].summary.ret),
				Op::Unary { op: Unary::Neg, .. } => Some(if is_float(i) {
					Scalar::F64
				} else {
					Scalar::I64
				}),
				Op::Binary { op, .. } | Op::AssignBinary { op, .. }
					if is_float(i) && !COMPARE.contains(&op) =>
				{
					Some(Scalar::F64)
				}
				Op::Get { value, .. } => collection.map(|c| c.read_kind(value)),
				Op::IterNext { .. } => vector,
				_ => None,
			})
		};

		// Test seam: an analysis error mid-header, with the body, ops and slots buffers
		// charged and alive (and, in B1, the site summaries). It can only produce an `Err`.
		#[cfg(test)]
		if take_injected_analysis_error() {
			return Err(invalid().into());
		}

		// Every typed read of body index `i`: the op's own, plus a Call's arguments whose
		// parameter the callee demands (an unread parameter's argument is touched only).
		let typed_reads =
			|i: usize,
			 each: &mut dyn FnMut(u32, Scalar) -> Result<Option<RegionRefusal>, Stop>|
			 -> Result<Option<RegionRefusal>, Stop> {
				let numeric = if is_float(i) {
					Scalar::F64
				} else {
					Scalar::I64
				};
				for (slot, want) in reads(ops[i], numeric).into_iter().flatten() {
					if let Some(refusal) = each(slot, want)? {
						return Ok(Some(refusal));
					}
				}
				if let Op::Push { value, .. } = ops[i] {
					if alias(value) {
						if let Some(r) = each(value, Scalar::I64)? {
							return Ok(Some(r));
						}
					}
				}
				if let Op::Set { new, .. } | Op::Push { new, .. } = ops[i] {
					if let Some(refusal) = each(new, collection.ok_or_else(invalid)?.ty)? {
						return Ok(Some(refusal));
					}
				}
				if let Op::Call {
					args_start,
					args_len,
					..
				} = ops[i]
				{
					let summary = sites[site_of(body[i])?].summary;
					for (p, &slot) in call_args(f, args_start, args_len)?.iter().enumerate() {
						if let Some(want) = summary.demands.get(p).copied().flatten() {
							if let Some(refusal) = each(slot, want)? {
								return Ok(Some(refusal));
							}
						}
					}
				}
				Ok(None)
			};

		// Forward fixpoint over (written, written type, written constant) per slot. The
		// work list holds each body index at most once (the `in_work` bitmap), so its
		// capacity is the body length. B1: IterNext's write is on its some edge only (the
		// none edge carries the state before it).
		let cells = body.len().checked_mul(n).ok_or(Stop::Budget)?;
		let mut states: BVec<'b, SlotState> = BVec::new(budget);
		states.resize(cells, SlotState::ENTRY)?;
		let mut reached: BVec<'b, bool> = BVec::new(budget);
		reached.resize(body.len(), false)?;
		reached[header_index] = true;
		let mut work: BVec<'b, usize> = BVec::with_capacity(budget, body.len())?;
		let mut in_work: BVec<'b, bool> = BVec::new(budget);
		in_work.resize(body.len(), false)?;
		work.push(header_index)?;
		in_work[header_index] = true;
		let mut scratch: BVec<'b, SlotState> = BVec::new(budget);
		scratch.resize(n, SlotState::ENTRY)?;
		let mut pre: BVec<'b, SlotState> = BVec::new(budget);
		if iter.is_some() {
			pre.resize(n, SlotState::ENTRY)?;
		}
		let mut demand: BVec<'b, Option<Scalar>> = BVec::new(budget);
		demand.resize(n, None)?;
		let limit = cutoff(self.factor, body.len(), n);
		let mut transfers = transfers_used.get();
		// N1: the unguarded written-state pass and guarded typing pass share this cutoff.
		for pass in 0..2 {
			if pass != 0 {
				states.fill(SlotState::ENTRY);
				reached.fill(false);
				reached[header_index] = true;
				in_work[header_index] = true;
				work.push(header_index)?;
			}
			while let Some(i) = work.pop() {
				in_work[i] = false;
				if transfers == limit {
					self.max_transfers
						.set(self.max_transfers.get().max(transfers));
					return Ok(Err(RegionRefusal::Steps));
				}
				transfers += 1;
				let is_iter = matches!(ops[i], Op::IterNext { .. });
				if is_iter {
					pre.copy_from_slice(&states[i * n..(i + 1) * n]);
				}
				scratch.copy_from_slice(&states[i * n..(i + 1) * n]);
				transfer_guarded_at(
					ops[i],
					&slots,
					&mut scratch,
					ret_of(i)?,
					if pass == 0 { &[] } else { &demand },
				)?;
				for (k, q) in successors(f, body[i] as usize)?.into_iter().enumerate() {
					let Some(q) = q else {
						continue;
					};
					let Some(j) = index_of(&body, q) else {
						continue;
					};
					// IterNext's successors are [pc + 1 (some), none].
					let source: &[SlotState] = if is_iter && k == 1 { &pre } else { &scratch };
					let target = &mut states[j * n..(j + 1) * n];
					let changed = if reached[j] {
						let mut changed = false;
						for (t, s) in target.iter_mut().zip(source.iter()) {
							let joined = t.join(*s);
							changed |= joined != *t;
							*t = joined;
						}
						changed
					} else {
						reached[j] = true;
						target.copy_from_slice(source);
						true
					};
					if changed && !in_work[j] {
						in_work[j] = true;
						work.push(j)?;
					}
				}
			}
			transfers_used.set(transfers);
			// Live-in demands: a read that can observe the entry value fixes that slot's guard.
			for i in (0..body.len()).filter(|&i| reached[i]) {
				let refusal = typed_reads(i, &mut |slot, want| {
					let l = local(slot)?;
					if states[i * n + l].written != Written::Yes {
						match demand[l] {
							None => demand[l] = Some(want),
							Some(d) if d == want => (),
							Some(_) => {
								return Ok(Some(RegionRefusal::LiveIn { pc: body[i], slot }));
							}
						}
					}
					Ok(None)
				})?;
				if let Some(refusal) = refusal {
					return Ok(Err(refusal));
				}
			}
			if pass == 0 {
				let mut guarded_copy = false;
				for i in (0..body.len()).filter(|&i| reached[i]) {
					if let Some(src) = copy_source(ops[i]) {
						let l = local(src)?;
						if states[i * n + l].written != Written::Yes {
							let want = match self
								.static_at(body[i])
								.and_then(|ts| ts.get(src as usize))
								.copied()
							{
								Some(Ty::F64) => Scalar::F64,
								_ if collection.is_some_and(Collection::has_float)
									&& demand[l] == Some(Scalar::F64) =>
								{
									Scalar::F64
								}
								Some(Ty::MIXED_FLOAT) => {
									return Ok(Err(RegionRefusal::CopySource { pc: body[i] }));
								}
								_ => Scalar::I64,
							};
							if demand[l].is_some_and(|d| d != want) {
								return Ok(Err(RegionRefusal::CopySource { pc: body[i] }));
							}
							demand[l] = Some(want);
							guarded_copy = true;
						}
					}
				}
				if !guarded_copy {
					break;
				}
			}
		}
		if transfers > self.max_transfers.get() {
			self.max_transfers.set(transfers);
		}
		drop(work);
		drop(in_work);
		drop(pre);

		let entry_ty = |l: usize| demand[l].map_or(Ty::NON_FLOAT_TOP, Ty::of);
		let current = |s: SlotState, l: usize| match s.written {
			Written::No => entry_ty(l),
			Written::Yes => s.ty,
			Written::Maybe => entry_ty(l).join(s.ty),
		};
		// Every read must see exactly the demanded scalar type.
		for i in (0..body.len()).filter(|&i| reached[i]) {
			// A negation alone cannot turn an unknown incoming value into an integer proof.
			if let Op::Unary {
				op: Unary::Neg,
				value,
				..
			} = ops[i]
			{
				if !is_float(i)
					&& states[i * n + local(value)?].written != Written::Yes
					&& self
						.static_at(body[i])
						.and_then(|at| at.get(value as usize))
						!= Some(&Ty::I64)
				{
					return Ok(Err(RegionRefusal::Type { pc: body[i] }));
				}
			}
			let refusal = typed_reads(i, &mut |slot, want| {
				let l = local(slot)?;
				Ok((current(states[i * n + l], l) != Ty::of(want))
					.then_some(RegionRefusal::Type { pc: body[i] }))
			})?;
			if let Some(refusal) = refusal {
				return Ok(Err(refusal));
			}
		}

		// Every reached Copy has a definitely written scalar source, or a guarded
		// numeric entry source with that same joined type in the FINAL fixpoint. (The fixpoint
		// is complete here: the cutoff returned `Steps` above otherwise.)
		for i in (0..body.len()).filter(|&i| reached[i]) {
			if let Some(src) = copy_source(ops[i]) {
				let s = states[i * n + local(src)?];
				let admitted = if s.written == Written::Yes {
					matches!(s.ty, Ty::I64 | Ty::BOOL | Ty::UNIT | Ty::F64)
				} else {
					let l = local(src)?;
					matches!(demand[l], Some(Scalar::I64 | Scalar::F64))
						&& current(s, l) == entry_ty(l)
				};
				if !admitted {
					return Ok(Err(RegionRefusal::CopySource { pc: body[i] }));
				}
			}
		}

		// Nodes (reached only) and exits. B1: the caller's reached body nodes are numbered
		// first; each site's expansion follows, in site order.
		let mut node_of: BVec<'b, Option<u32>> = BVec::new(budget);
		node_of.resize(body.len(), None)?;
		let mut count = 0u32;
		for i in 0..body.len() {
			if reached[i] {
				node_of[i] = Some(count);
				count += 1;
			}
		}
		let mut total = count as usize;
		for site in sites.iter() {
			total += site.summary.nodes as usize;
		}
		if total > MAX_REGION_NODES {
			return Ok(Err(RegionRefusal::Size));
		}
		let mut exits: BVec<'b, Exit> = BVec::new(budget);
		// Exact capacity when the region inlines (computed before allocating); unchanged
		// growth otherwise.
		let mut nodes: BVec<'b, Node> = if sites.is_empty() {
			BVec::new(budget)
		} else {
			BVec::with_capacity(budget, total)?
		};
		let mut placed: BVec<'b, Site> = BVec::new(budget);
		if !sites.is_empty() {
			placed = BVec::with_capacity(budget, sites.len())?;
		}
		note_inline_charged(
			sites.charged()
				+ placed.charged()
				+ (total - count as usize) * core::mem::size_of::<Node>(),
		);
		let length_flow = if let Some(pattern) = bound {
			match pattern.flow(self, &body, &ops, &slots, header_index, transfers_used)? {
				Ok(flow) => Some((pattern, flow)),
				Err(refusal) => return Ok(Err(refusal)),
			}
		} else {
			None
		};
		let split_length = collection.is_some_and(|c| bound.is_some_and(|b| b.splits_exits(c)));
		let mut length_exits = BVec::new(budget);
		let mut ret_targets = [Target::Exit(u32::MAX); MAX_INLINE_SITES];
		let mut push_exit = |status: Status,
		                     pc: u32,
		                     at: u32,
		                     state: &[SlotState],
		                     restore: bool,
		                     replay: Option<ReplayReason>,
		                     iter_done: bool|
		 -> Result<Result<u32, RegionRefusal>, Stop> {
			let (mut definite, mut maybe, mut bools, mut dynamic) = (0u64, 0u64, 0u64, 0u64);
			let mut units = 0u64;
			let mut floats = 0u64;
			for (l, s) in state.iter().enumerate() {
				let bit = 1u64 << l;
				match s.written {
					Written::No => continue,
					Written::Yes => definite |= bit,
					Written::Maybe => maybe |= bit,
				}
				// Only a non-float mix is representable by the dynamic ABI masks.
				match s.ty {
					Ty::BOOL => bools |= bit,
					Ty::F64 => floats |= bit,
					Ty::MIXED_FLOAT => return Ok(Err(RegionRefusal::Type { pc: at })),
					Ty::UNIT => units |= bit,
					Ty::I64 => (),
					Ty::NON_FLOAT_TOP => dynamic |= bit,
					_ => return Err(invalid().into()),
				}
			}
			debug_assert!(units & bools == 0 && (units | bools) & dynamic == 0);
			debug_assert_eq!(floats & (units | bools | dynamic), 0);
			if exits.len() >= MAX_REGION_EXITS {
				return Ok(Err(RegionRefusal::Exits));
			}
			let id = exits.len() as u32;
			let mut split = None;
			let length = if let Some((pattern, flow)) = &length_flow {
				let i = index_of(&body, at as usize).ok_or_else(invalid)?;
				match pattern.exit(flow, i, at, ops[i], status) {
					length::ExitLength::Scalar => None,
					length::ExitLength::Raw(local) => Some(local),
					length::ExitLength::Joined(local) if split_length => {
						split = Some(local);
						None
					}
					length::ExitLength::Joined(_) => {
						return Ok(Err(RegionRefusal::Type { pc: at }));
					}
				}
			} else {
				None
			};
			let record = Exit {
				length,
				status,
				pc,
				fill_prefix: if PACKED {
					fill.map_or(0, |f| f.preceding(pc, status) as u8)
				} else {
					0
				},
				definite,
				maybe,
				bools,
				dynamic,
				restore,
				units,
				floats,
				replay,
				iter_done,
			};
			exits.push(record)?;
			if let Some(local) = split {
				if exits.len() == MAX_REGION_EXITS {
					return Ok(Err(RegionRefusal::Exits));
				}
				let bit = !(1u64 << local);
				length_exits.push((id, id + 1))?;
				exits.push(Exit {
					length: Some(local),
					bools: record.bools & bit,
					units: record.units & bit,
					dynamic: record.dynamic & bit,
					floats: record.floats & bit,
					..record
				})?;
			}
			Ok(Ok(id))
		};
		let mut first = count;
		for i in (0..body.len()).filter(|&i| reached[i]) {
			let pc = body[i];
			let state = &states[i * n..(i + 1) * n];
			let charged_pc = f.instructions()[pc as usize].is_charged();
			let charged = if charged_pc {
				match push_exit(Status::Fuel, pc, pc, state, false, None, false)? {
					Ok(id) => Some(id),
					Err(refusal) => return Ok(Err(refusal)),
				}
			} else {
				None
			};
			// Arithmetic first: its Retry exit sees the state before the op.
			let mut binary_node = None;
			if let Some((out, op, lhs, rhs)) = binary_parts(ops[i]) {
				if is_float(i) {
					let (out, lhs, rhs) =
						(local(out)? as u32, local(lhs)? as u32, local(rhs)? as u32);
					binary_node = Some(if COMPARE.contains(&op) {
						NodeOp::Compare {
							float: true,
							out,
							op,
							lhs,
							rhs,
						}
					} else {
						let op = match op {
							Binary::Add => FloatOp::Add,
							Binary::Mul => FloatOp::Mul,
							Binary::Sub => FloatOp::Sub,
							Binary::Div => FloatOp::Div,
							_ => return Err(invalid().into()),
						};
						NodeOp::Float { out, op, lhs, rhs }
					});
				} else if ARITH.contains(&op) {
					let r = local(rhs)?;
					// A divisor is constant only when written by an in-region literal on
					// every path; entry values never are.
					let divisor = const_divisor(op, state[r]);
					if PACKED
						&& fill.is_some()
						&& matches!(op, Binary::Div | Binary::Rem)
						&& divisor.is_none()
					{
						return Ok(Err(RegionRefusal::Op { pc }));
					}
					let retry = if divisor.is_some() {
						None
					} else {
						match push_exit(Status::Retry, pc, pc, state, charged_pc, None, false)? {
							Ok(id) => Some(id),
							Err(refusal) => return Ok(Err(refusal)),
						}
					};
					binary_node = Some(NodeOp::Arith {
						out: local(out)? as u32,
						op,
						lhs: local(lhs)? as u32,
						rhs: r as u32,
						retry,
						divisor,
					});
				}
			}
			// B1: a Call's Replay exits carry the state BEFORE the Call (the checkpoint).
			let mut replay_exits = None;
			if let Op::Call { .. } = ops[i] {
				let k = site_of(pc)?;
				let fuel_exit = match push_exit(
					Status::Replay,
					pc,
					pc,
					state,
					false,
					Some(ReplayReason::CalleeFuel),
					false,
				)? {
					Ok(id) => id,
					Err(refusal) => return Ok(Err(refusal)),
				};
				let fault_exit = if sites[k].summary.faults {
					match push_exit(
						Status::Replay,
						pc,
						pc,
						state,
						false,
						Some(ReplayReason::CalleeFault),
						false,
					)? {
						Ok(id) => Some(id),
						Err(refusal) => return Ok(Err(refusal)),
					}
				} else {
					None
				};
				replay_exits = Some((k, fuel_exit, fault_exit));
			}
			let op_retry = if matches!(ops[i], Op::Get { .. } | Op::Set { .. } | Op::Push { .. })
				|| (vector.is_some() && matches!(ops[i], Op::IterNext { .. }))
				|| (!is_float(i) && matches!(ops[i], Op::Unary { op: Unary::Neg, .. }))
			{
				match push_exit(Status::Retry, pc, pc, state, charged_pc, None, false)? {
					Ok(id) => Some(id),
					Err(refusal) => return Ok(Err(refusal)),
				}
			} else {
				None
			};
			scratch.copy_from_slice(state);
			transfer_guarded_at(ops[i], &slots, &mut scratch, ret_of(i)?, &demand)?;
			let mut target = |q: usize,
			                  from: &[SlotState],
			                  iter_done: bool|
			 -> Result<Result<Target, RegionRefusal>, Stop> {
				Ok(match index_of(&body, q) {
					Some(j) => Ok(Target::Node(node_of[j].ok_or_else(invalid)?)),
					None => {
						let q = u32::try_from(q).map_err(|_| invalid())?;
						push_exit(Status::Continue, q, pc, from, false, None, iter_done)?
							.map(Target::Exit)
					}
				})
			};
			macro_rules! target {
				($q:expr) => {
					target!($q, &scratch, false)
				};
				($q:expr, $from:expr, $done:expr) => {
					match target($q, $from, $done)? {
						Ok(t) => t,
						Err(refusal) => return Ok(Err(refusal)),
					}
				};
			}
			let fall = pc as usize + 1;
			let (op, next) = match ops[i] {
				Op::Cast { out, value, .. } => (
					NodeOp::CastI64ToF64 {
						out: local(out)? as u32,
						src: local(value)? as u32,
					},
					Some(target!(fall)),
				),
				Op::Len { out, .. } => (
					NodeOp::Length {
						out: local(out)? as u32,
					},
					Some(target!(fall)),
				),
				Op::Push { value, new } => (
					NodeOp::Push {
						new: local(new)? as u32,
						alias: if alias(value) {
							Some(local(value)? as u32)
						} else {
							None
						},
						retry: op_retry.ok_or_else(invalid)?,
					},
					Some(target!(fall)),
				),
				Op::Get { out, value, index } => (
					NodeOp::Get {
						operand: collection.ok_or_else(invalid)?.read_operand(value),
						out: local(out)? as u32,
						index: local(index)? as u32,
						ty: collection.ok_or_else(invalid)?.read_kind(value),
						retry: op_retry.ok_or_else(invalid)?,
					},
					Some(target!(fall)),
				),
				Op::Set { index, new, .. } => (
					NodeOp::Set {
						index: local(index)? as u32,
						new: local(new)? as u32,
						retry: op_retry.ok_or_else(invalid)?,
					},
					Some(target!(fall)),
				),
				Op::Literal { out, value } => {
					let (value, ty) = match value {
						Value::I64(v) => (v, Scalar::I64),
						Value::F64(v) => (v.to_bits() as i64, Scalar::F64),
						Value::Bool(b) => (i64::from(b), Scalar::Bool),
						Value::Unit => (0, Scalar::Unit),
						_ => return Err(invalid().into()),
					};
					let out = local(out)? as u32;
					(NodeOp::Literal { out, value, ty }, Some(target!(fall)))
				}
				// `put(value, Value::Unit)`: the same write as a Unit literal.
				Op::Release { value } => (
					NodeOp::Literal {
						out: local(value)? as u32,
						value: 0,
						ty: Scalar::Unit,
					},
					Some(target!(fall)),
				),
				Op::Unary {
					out,
					op: Unary::Neg,
					value,
				} => (
					NodeOp::Neg {
						retry: op_retry,
						out: local(out)? as u32,
						src: local(value)? as u32,
					},
					Some(target!(fall)),
				),
				Op::Copy { out, value } => {
					// The source's final state; the CopySource check admitted only these.
					let ty = match current(state[local(value)?], local(value)?) {
						Ty::I64 => Scalar::I64,
						Ty::F64 => Scalar::F64,
						Ty::BOOL => Scalar::Bool,
						Ty::UNIT => Scalar::Unit,
						_ => return Err(invalid().into()),
					};
					(
						NodeOp::Copy {
							out: local(out)? as u32,
							src: local(value)? as u32,
							ty,
						},
						Some(target!(fall)),
					)
				}
				Op::Jump { target } => (
					NodeOp::Jump {
						target: target!(target as usize),
					},
					None,
				),
				Op::Branch { condition, yes, no } => {
					let yes = target!(yes as usize);
					let no = target!(no as usize);
					(
						NodeOp::Branch {
							condition: local(condition)? as u32,
							yes,
							no,
						},
						None,
					)
				}
				// B1: the some edge carries the write; the none edge the state before it.
				Op::IterNext { out, none, .. } => {
					let some = target!(fall);
					let none = target!(none as usize, state, true);
					(
						if let Some(ty) = vector {
							NodeOp::VectorNext {
								out: local(out)? as u32,
								none,
								retry: op_retry.ok_or_else(invalid)?,
								ty,
							}
						} else {
							NodeOp::IterNext {
								out: local(out)? as u32,
								none,
							}
						},
						Some(some),
					)
				}
				// B1: the Enter of a site; its Ret nodes continue at the fall-through.
				Op::Call { .. } => {
					let (k, fuel_exit, fault_exit) = replay_exits.ok_or_else(invalid)?;
					let summary = sites[k].summary;
					ret_targets[k] = target!(fall);
					let enter = node_of[i].ok_or_else(invalid)?;
					placed.push(Site {
						pc,
						callee: summary.callee,
						enter,
						first,
						end: first + summary.nodes,
						fuel_exit,
						fault_exit,
						slots: summary.slots,
						parameters: summary.parameters,
						ret: summary.ret,
					})?;
					first += summary.nodes;
					(
						NodeOp::Enter {
							site: k as u32,
							slots: summary.slots,
						},
						Some(Target::Node(placed[k].first)),
					)
				}
				other => {
					let (out, op, lhs, rhs) = binary_parts(other).ok_or_else(invalid)?;
					let next = Some(target!(fall));
					match binary_node {
						Some(node) => (node, next),
						None => (
							NodeOp::Compare {
								float: false,
								out: local(out)? as u32,
								op,
								lhs: local(lhs)? as u32,
								rhs: local(rhs)? as u32,
							},
							next,
						),
					}
				}
			};
			nodes.push(Node {
				pc,
				charged,
				op,
				next,
			})?;
		}

		// B1: each site's expansion, after the caller nodes, in site order: the Args, then
		// one node per reachable callee pc (a Return becomes a Ret). The callee's typing is
		// recomputed (deterministic; the same pass as admission), its buffers freed per site.
		for (k, site) in placed.iter().enumerate() {
			let summary = sites[k].summary;
			let callee = self.code.function(summary.callee).ok_or_else(invalid)?;
			let Ok(typing) = callee_typing(callee, summary.callee, budget)? else {
				return Err(invalid().into());
			};
			if typing.summary != summary {
				return Err(invalid().into());
			}
			note_inline_charged(
				sites.charged()
					+ placed.charged()
					+ typing.charged()
					+ (total - count as usize) * core::mem::size_of::<Node>(),
			);
			let Op::Call {
				out,
				args_start,
				args_len,
				..
			} = f.operation(site.pc as usize)?
			else {
				return Err(invalid().into());
			};
			let out = local(out)? as u32;
			let args = call_args(f, args_start, args_len)?;
			let base = site.first + summary.parameters;
			// The node of each reachable callee pc.
			let mut node_at = [u32::MAX; MAX_INLINE_INSTRUCTIONS];
			let mut at = base;
			// Indexed on purpose: both tables are indexed by callee pc, and an index past
			// either is a bug that must panic, not end the loop early.
			#[allow(clippy::needless_range_loop)]
			for q in 0..callee.len() {
				if typing.reached[q] {
					node_at[q] = at;
					at += 1;
				}
			}
			if at != site.end {
				return Err(invalid().into());
			}
			let to = |q: usize| -> Result<Target, Stop> {
				match node_at.get(q) {
					Some(&j) if j != u32::MAX => Ok(Target::Node(j)),
					_ => Err(invalid().into()),
				}
			};
			let v = |slot: u32| VIRTUAL_BASE + slot;
			for (p, &slot) in args.iter().enumerate() {
				let next = if p + 1 < args.len() {
					site.first + p as u32 + 1
				} else {
					base
				};
				nodes.push(Node {
					pc: site.pc,
					charged: None,
					op: NodeOp::Arg {
						param: p as u32,
						src: local(slot)? as u32,
					},
					next: Some(Target::Node(next)),
				})?;
			}
			for q in (0..callee.len()).filter(|&q| typing.reached[q]) {
				let (op, next) = match callee.operation(q)? {
					Op::Literal { out: o, value } => {
						let (value, ty) = match value {
							Value::I64(x) => (x, Scalar::I64),
							Value::Bool(b) => (i64::from(b), Scalar::Bool),
							Value::Unit => (0, Scalar::Unit),
							_ => return Err(invalid().into()),
						};
						(
							NodeOp::Literal {
								out: v(o),
								value,
								ty,
							},
							Some(to(q + 1)?),
						)
					}
					Op::Release { value } => (
						NodeOp::Literal {
							out: v(value),
							value: 0,
							ty: Scalar::Unit,
						},
						Some(to(q + 1)?),
					),
					Op::Copy { out: o, value } => {
						let ty = match typing.state(q, value).ty {
							Ty::I64 => Scalar::I64,
							Ty::BOOL => Scalar::Bool,
							Ty::UNIT => Scalar::Unit,
							_ => return Err(invalid().into()),
						};
						(
							NodeOp::Copy {
								out: v(o),
								src: v(value),
								ty,
							},
							Some(to(q + 1)?),
						)
					}
					Op::Jump { target } => (
						NodeOp::Jump {
							target: to(target as usize)?,
						},
						None,
					),
					Op::Branch { condition, yes, no } => (
						NodeOp::Branch {
							condition: v(condition),
							yes: to(yes as usize)?,
							no: to(no as usize)?,
						},
						None,
					),
					Op::Return { value } => (
						NodeOp::Ret {
							out,
							src: v(value),
							ty: summary.ret,
						},
						Some(ret_targets[k]),
					),
					other => {
						let (o, binary, lhs, rhs) = binary_parts(other).ok_or_else(invalid)?;
						let op = if ARITH.contains(&binary) {
							let divisor = const_divisor(binary, typing.state(q, rhs));
							NodeOp::Arith {
								out: v(o),
								op: binary,
								lhs: v(lhs),
								rhs: v(rhs),
								retry: if divisor.is_some() {
									None
								} else {
									Some(site.fault_exit.ok_or_else(invalid)?)
								},
								divisor,
							}
						} else {
							NodeOp::Compare {
								float: false,
								out: v(o),
								op: binary,
								lhs: v(lhs),
								rhs: v(rhs),
							}
						};
						(op, Some(to(q + 1)?))
					}
				};
				nodes.push(Node {
					pc: site.pc,
					// The callee's single charge, at its pc 0 (C1, C2).
					charged: (q == 0).then_some(site.fuel_exit),
					op,
					next,
				})?;
			}
		}
		drop(scratch);
		if nodes.len() != total {
			return Err(invalid().into());
		}
		let mut header_node = node_of[header_index].ok_or_else(invalid)?;
		if !length_exits.is_empty() {
			let (_, flow) = length_flow.as_ref().ok_or_else(invalid)?;
			if !placed.is_empty() {
				return Err(invalid().into());
			}
			nodes = match length::split_paths(
				budget,
				&nodes,
				header_node,
				u32::from(flow.local),
				&length_exits,
			)? {
				Ok(nodes) => nodes,
				Err(refused) => return Ok(Err(refused)),
			};
			header_node = 0;
		}
		// The structural checks (`check_parts`) on the finished parts, before they are handed
		// over (an error releases every charge with the buffers).
		check_parts(&nodes, &exits, &placed, n)?;

		let mut entry: BVec<'b, EntryClass> = BVec::new(budget);
		let mut proven = 0u64;
		let static_at = self.static_at(header);
		for l in 0..n {
			let class = match demand[l] {
				Some(s) => {
					if let Some(at) = static_at {
						let want = Ty::of(s);
						if at.get(slots[l] as usize) == Some(&want) {
							proven |= 1 << l;
						}
					}
					EntryClass::Guard(s)
				}
				None => EntryClass::Scalar,
			};
			entry.push(class)?;
		}
		let tracked = exits.iter().fold(0, |m, e| m | e.dynamic);
		let callee_slots = placed.iter().map(|s| s.slots).max().unwrap_or(0);

		if collection.is_some_and(|c| c.storage == pair::Storage::Tagged && c.ty == Scalar::Bool) {
			return Ok(Err(RegionRefusal::CollectionSlot { pc: header }));
		}
		let (slots, slots_bytes) = slots.into_parts();
		let (entry, entry_bytes) = entry.into_parts();
		let (nodes, nodes_bytes) = nodes.into_parts();
		let (exits, exits_bytes) = exits.into_parts();
		let (sites, sites_bytes) = placed.into_parts();
		let region = Region {
			collection,
			fill,
			tracked,
			function,
			header,
			header_node,
			slots,
			entry,
			proven,
			nodes,
			exits,
			iter,
			callee_slots,
			sites,
		};
		Ok(Ok((
			region,
			slots_bytes + entry_bytes + nodes_bytes + exits_bytes + sites_bytes,
		)))
	}
}

// ------------------------------------------------------------------------- B1

/// The interpreter footprint of an admitted body op: every frame
/// slot the interpreter reads, writes, retains or releases for it, a Call's arguments
/// (used or not) included. The touched set, the IterSlot check and the read passes all
/// derive from it. Returns the Call's argument slots and up to three other slots.
fn footprint(f: &Function, op: Op) -> Result<(&[u32], [Option<u32>; 3]), Error> {
	Ok(match op {
		Op::Len { out, value } | Op::Cast { out, value, .. } => {
			(&[], [Some(out), Some(value), None])
		}
		Op::Get { out, value, index } => (&[], [Some(value), Some(index), Some(out)]),
		Op::Set { value, index, new } => (&[], [Some(value), Some(index), Some(new)]),
		Op::Push { value, new } => (&[], [Some(value), Some(new), None]),
		Op::Literal { out, .. } => (&[], [Some(out), None, None]),
		Op::Binary { out, lhs, rhs, .. } | Op::AssignBinary { out, lhs, rhs, .. } => {
			(&[], [Some(lhs), Some(rhs), Some(out)])
		}
		Op::Branch { condition, .. } => (&[], [Some(condition), None, None]),
		Op::Copy { out, value }
		| Op::Unary {
			op: Unary::Neg,
			out,
			value,
		} => (&[], [Some(value), Some(out), None]),
		Op::Release { value } => (&[], [Some(value), None, None]),
		Op::IterNext { out, iterator, .. } => (&[], [Some(iterator), Some(out), None]),
		Op::Call {
			out,
			args_start,
			args_len,
			..
		} => (call_args(f, args_start, args_len)?, [Some(out), None, None]),
		_ => (&[], [None, None, None]),
	})
}

/// Project the exact two-argument read onto the region analysis' indexed-read form.
/// The underlying charged instruction and source location remain the original Call.
fn packed_read(f: &Function, op: Op) -> Result<Option<Op>, Error> {
	let Op::Call {
		out,
		function: super::code::ARRAY_INDEX,
		args_start,
		args_len,
	} = op
	else {
		return Ok(None);
	};
	let &[value, index] = call_args(f, args_start, args_len)? else {
		return Err(invalid());
	};
	Ok(Some(Op::Get { out, value, index }))
}

/// A hint only: dynamic store and kind guards authorize all loads. Private
/// local bindings are copies from a constructor or another such binding.
fn packed_kind_hint(
	context: &FunctionContext<'_, '_>,
	pc: u32,
	mut slot: u32,
) -> Result<Option<Scalar>, Error> {
	let f = context.f;
	for i in (0..pc as usize).rev() {
		match f.operation(i)? {
			Op::Copy { out, value } if out == slot => slot = value,
			Op::Call {
				out,
				function,
				args_start,
				args_len,
			} if out == slot => {
				return Ok(match function {
					super::code::PACK_BOOL => Some(Scalar::Bool),
					super::code::PACK_I64 => Some(Scalar::I64),
					super::code::PACK_F64 => Some(Scalar::F64),
					super::code::FILLED_ARRAY => {
						let &[_, fill] = call_args(f, args_start, args_len)? else {
							return Err(invalid());
						};
						match context
							.static_at(i as u32)
							.and_then(|types| types.get(fill as usize))
							.copied()
						{
							Some(Ty::I64) => Some(Scalar::I64),
							Some(Ty::F64) => Some(Scalar::F64),
							Some(Ty::BOOL) => Some(Scalar::Bool),
							_ => None,
						}
					}
					_ => None,
				});
			}
			// Conversion and binding temporaries can be released after the
			// owning copy. Walking backward through that copy skips the release.
			op if write(op) == Some(slot) => return Ok(None),
			_ => {}
		}
	}
	Ok(None)
}

fn call_args(f: &Function, start: u32, len: u32) -> Result<&[u32], Error> {
	let end = start.checked_add(len).ok_or_else(invalid)?;
	f.args.get(start as usize..end as usize).ok_or_else(invalid)
}

#[cfg(test)]
std::thread_local! {
	static CHARGE_FLAGS_INSPECTED: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
	/// The most bytes the inline buffers of one header held charged at once (B1-23).
	static INLINE_CHARGED_PEAK: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// Callee charge flags read by [`callee_charge_shape`] on this thread (tests).
#[cfg(test)]
pub(crate) fn charge_flags_inspected_for_test() -> usize {
	CHARGE_FLAGS_INSPECTED.with(|c| c.get())
}

#[cfg(test)]
pub(crate) fn reset_inline_charged_for_test() {
	INLINE_CHARGED_PEAK.with(|c| c.set(0));
}

#[cfg(test)]
pub(crate) fn inline_charged_peak_for_test() -> usize {
	INLINE_CHARGED_PEAK.with(|c| c.get())
}

#[cfg(test)]
fn note_inline_charged(bytes: usize) {
	INLINE_CHARGED_PEAK.with(|c| c.set(c.get().max(bytes)));
}

#[cfg(not(test))]
fn note_inline_charged(_: usize) {}

/// C1 and C2 of the charge shape: the callee's only charge is at
/// pc 0 and pc 0 runs once per call. Reads every instruction's ACTUAL flags, the one the
/// interpreter consults (`cached_ref(p).charged`) and the encoded one; never infers them
/// from the instruction count or acyclicity.
pub(crate) fn callee_charge_shape(callee: &Function) -> Result<Result<(), InlineReason>, Error> {
	for p in 0..callee.len() {
		let cached = callee.cached_ref(p).ok_or_else(invalid)?.charged;
		let encoded = callee.instructions()[p].is_charged();

		#[cfg(test)]
		CHARGE_FLAGS_INSPECTED.with(|c| c.set(c.get() + 1));

		if cached != encoded || cached != (p == 0) {
			return Ok(Err(InlineReason::Charged {
				callee_pc: p as u32,
			}));
		}
	}

	for p in 0..callee.len() {
		if successors(callee, p)?.into_iter().flatten().any(|q| q == 0) {
			return Ok(Err(InlineReason::Pc0Reentry {
				callee_pc: p as u32,
			}));
		}
	}

	Ok(Ok(()))
}

/// The callee ops an inlined callee may contain: no call, no heap op (so no store access).
fn inlinable(op: Op) -> bool {
	match op {
		Op::Literal { value, .. } => matches!(value, Value::I64(_) | Value::Bool(_) | Value::Unit),
		Op::Binary { op, .. } | Op::AssignBinary { op, .. } => {
			ARITH.contains(&op) || COMPARE.contains(&op)
		}
		Op::Branch { .. }
		| Op::Jump { .. }
		| Op::Copy { .. }
		| Op::Release { .. }
		| Op::Return { .. } => true,
		_ => false,
	}
}

/// The identity slot list of a callee (`0..slots`), so the region transfer applies to it.
fn identity_slots(slots: u32) -> [u32; MAX_INLINE_SLOTS] {
	let mut out = [0u32; MAX_INLINE_SLOTS];
	for (i, s) in out.iter_mut().enumerate().take(slots as usize) {
		*s = i as u32;
	}
	out
}

/// One callee's typing pass (check 8 of `inline_summary`), in pc order (topological: the
/// callee is a forward DAG). `states[q * slots..]` is the state BEFORE pc `q`; budgeted.
struct CalleeTyping<'b> {
	states: BVec<'b, SlotState>,
	reached: BVec<'b, bool>,
	summary: InlineSummary,
}

impl CalleeTyping<'_> {
	fn charged(&self) -> usize {
		self.states.charged() + self.reached.charged()
	}

	fn state(&self, q: usize, slot: u32) -> SlotState {
		self.states[q * self.summary.slots as usize + slot as usize]
	}
}

/// Checks 1 to 8 of inline admission for the Call `op` at caller pc `pc`, in order;
/// the first failure is the refusal. On success, the callee's typing pass (its buffers
/// charged to `budget` before allocation).
fn inline_summary<'b>(
	code: &Code,
	f: &Function,
	pc: u32,
	op: Op,
	sites: usize,
	budget: &'b Budget,
) -> Result<Result<CalleeTyping<'b>, InlineReason>, Stop> {
	let Op::Call {
		function: g,
		args_len,
		..
	} = op
	else {
		return Err(invalid().into());
	};

	// 1. The Call itself is uncharged, by both flags.
	let cached = f.cached_ref(pc as usize).ok_or_else(invalid)?.charged;
	if cached || f.instructions()[pc as usize].is_charged() {
		return Ok(Err(InlineReason::ChargedCall));
	}

	// 2. Sites.
	if sites >= MAX_INLINE_SITES {
		return Ok(Err(InlineReason::Sites));
	}

	// Intrinsic calls cannot reach the ordinary-function lookup or summary.
	if code::reserved_intrinsic_id(g) {
		return Ok(Err(InlineReason::IntrinsicCall));
	}

	// 3. Size and slots (bound the cost of 4..8; not evidence for the fuel rule).
	let callee = code.function(g).ok_or_else(invalid)?;
	if callee.parameters != args_len {
		return Err(invalid().into());
	}
	if callee.len() > MAX_INLINE_INSTRUCTIONS {
		return Ok(Err(InlineReason::Size));
	}
	if callee.slots as usize > MAX_INLINE_SLOTS {
		return Ok(Err(InlineReason::Slots));
	}
	let len = callee.len();

	// 4. A leaf.
	for q in 0..len {
		if matches!(callee.operation(q)?, Op::Call { .. } | Op::CallValue { .. }) {
			return Ok(Err(InlineReason::NotLeaf));
		}
	}

	// 5. Inlinable ops only.
	for q in 0..len {
		if !inlinable(callee.operation(q)?) {
			return Ok(Err(InlineReason::Op {
				callee_pc: q as u32,
			}));
		}
	}

	// 6. The charge shape, from the actual flags.
	if let Err(reason) = callee_charge_shape(callee)? {
		return Ok(Err(reason));
	}

	// 7. A forward DAG.
	for q in 0..len {
		if successors(callee, q)?.into_iter().flatten().any(|t| t <= q) {
			return Ok(Err(InlineReason::Loop));
		}
	}

	// 8. The typing pass.
	callee_typing(callee, g, budget)
}

fn callee_typing<'b>(
	callee: &Function,
	g: u32,
	budget: &'b Budget,
) -> Result<Result<CalleeTyping<'b>, InlineReason>, Stop> {
	let len = callee.len();
	let k = callee.slots as usize;
	let params = callee.parameters as usize;
	let ident = identity_slots(callee.slots);
	let ident = &ident[..k];

	let mut states: BVec<'b, SlotState> = BVec::new(budget);
	states.resize(len * k, SlotState::ENTRY)?;
	let mut reached: BVec<'b, bool> = BVec::new(budget);
	reached.resize(len, false)?;
	let mut demand: BVec<'b, Option<Scalar>> = BVec::new(budget);
	demand.resize(params, None)?;
	note_inline_charged(states.charged() + reached.charged() + demand.charged());

	// The callee frame: parameters from the arguments (not written by the callee), every
	// other slot `Unit` (`reserve_frame`).
	for (slot, st) in states[..k].iter_mut().enumerate() {
		*st = if slot < params {
			SlotState::ENTRY
		} else {
			SlotState {
				written: Written::Yes,
				ty: Ty::UNIT,
				konst: Konst::Top,
			}
		};
	}
	reached[0] = true;
	let mut scratch = [SlotState::ENTRY; MAX_INLINE_SLOTS];
	for q in 0..len {
		if !reached[q] {
			continue;
		}
		scratch[..k].copy_from_slice(&states[q * k..(q + 1) * k]);
		transfer(callee.operation(q)?, ident, &mut scratch[..k])?;
		for t in successors(callee, q)?.into_iter().flatten() {
			let target = &mut states[t * k..(t + 1) * k];
			if reached[t] {
				for (a, b) in target.iter_mut().zip(scratch[..k].iter()) {
					*a = a.join(*b);
				}
			} else {
				reached[t] = true;
				target.copy_from_slice(&scratch[..k]);
			}
		}
	}

	// Parameter demands: a typed read of a slot not written on every path can see only a
	// parameter (every other slot starts written).
	for q in (0..len).filter(|&q| reached[q]) {
		for (slot, want) in reads(callee.operation(q)?, Scalar::I64)
			.into_iter()
			.flatten()
		{
			if states[q * k + slot as usize].written != Written::Yes {
				let Some(d) = demand.get_mut(slot as usize) else {
					return Err(invalid().into());
				};
				match *d {
					None => *d = Some(want),
					Some(have) if have == want => (),
					Some(_) => return Ok(Err(InlineReason::ParamConflict)),
				}
			}
		}
	}
	let entry_ty = |slot: usize| {
		demand
			.get(slot)
			.copied()
			.flatten()
			.map_or(Ty::NON_FLOAT_TOP, Ty::of)
	};
	let current = |s: SlotState, slot: usize| match s.written {
		Written::No => entry_ty(slot),
		Written::Yes => s.ty,
		Written::Maybe => entry_ty(slot).join(s.ty),
	};
	for q in (0..len).filter(|&q| reached[q]) {
		for (slot, want) in reads(callee.operation(q)?, Scalar::I64)
			.into_iter()
			.flatten()
		{
			if current(states[q * k + slot as usize], slot as usize) != Ty::of(want) {
				return Ok(Err(InlineReason::Type {
					callee_pc: q as u32,
				}));
			}
		}
	}
	let concrete = |s: SlotState| -> Option<Scalar> {
		if s.written != Written::Yes {
			return None;
		}
		match s.ty {
			Ty::I64 => Some(Scalar::I64),
			Ty::BOOL => Some(Scalar::Bool),
			Ty::UNIT => Some(Scalar::Unit),
			_ => None,
		}
	};
	for q in (0..len).filter(|&q| reached[q]) {
		if let Some(src) = copy_source(callee.operation(q)?) {
			if concrete(states[q * k + src as usize]).is_none() {
				return Ok(Err(InlineReason::CopySource {
					callee_pc: q as u32,
				}));
			}
		}
	}
	let mut ret = None;
	let mut faults = false;
	for q in (0..len).filter(|&q| reached[q]) {
		let op = callee.operation(q)?;
		if let Op::Return { value } = op {
			let Some(ty) = concrete(states[q * k + value as usize]) else {
				return Ok(Err(InlineReason::ReturnSource {
					callee_pc: q as u32,
				}));
			};
			match ret {
				None => ret = Some(ty),
				Some(have) if have == ty => (),
				Some(_) => return Ok(Err(InlineReason::ReturnType)),
			}
		}
		if let Some((_, binary, _, rhs)) = binary_parts(op) {
			if ARITH.contains(&binary)
				&& const_divisor(binary, states[q * k + rhs as usize]).is_none()
			{
				faults = true;
			}
		}
	}
	let Some(ret) = ret else {
		return Ok(Err(InlineReason::NoReturn));
	};

	let mut demands = [None; MAX_INLINE_SLOTS];
	demands[..params].copy_from_slice(&demand);
	let reached_count = reached.iter().filter(|&&r| r).count();
	Ok(Ok(CalleeTyping {
		states,
		reached,
		summary: InlineSummary {
			callee: g,
			slots: callee.slots,
			parameters: callee.parameters,
			demands,
			ret,
			faults,
			nodes: (params + reached_count) as u32,
		},
	}))
}

/// A Div/Rem divisor that is a constant written in the analyzed code on every path, outside
/// {0, -1} (entry values never are): no fault exit.
fn const_divisor(op: Binary, rhs: SlotState) -> Option<i64> {
	match (op, rhs.written, rhs.konst) {
		(Binary::Div | Binary::Rem, Written::Yes, Konst::Const(c)) if c != 0 && c != -1 => Some(c),
		_ => None,
	}
}

/// The region transfer extended to B1's body ops: IterNext's write on its some edge and a
/// Call's write of the callee's return type (`ret`).
fn transfer_at(
	op: Op,
	slots: &[u32],
	state: &mut [SlotState],
	ret: Option<Scalar>,
) -> Result<(), Error> {
	let (out, ty) = match op {
		Op::Len { out, .. } => (out, Scalar::I64),
		Op::Cast { out, .. } => (out, Scalar::F64),
		Op::IterNext { out, .. } => (out, ret.unwrap_or(Scalar::I64)),
		Op::Call { out, .. }
		| Op::Get { out, .. }
		| Op::Unary {
			out,
			op: Unary::Neg,
			..
		} => (out, ret.ok_or_else(invalid)?),
		Op::Binary { out, .. } | Op::AssignBinary { out, .. } if ret == Some(Scalar::F64) => {
			(out, Scalar::F64)
		}
		_ => return transfer(op, slots, state),
	};
	let l = slots.binary_search(&out).map_err(|_| invalid())?;
	state[l] = SlotState {
		written: Written::Yes,
		ty: Ty::of(ty),
		konst: Konst::Top,
	};
	Ok(())
}

/// Copy may read a numeric entry value only after the analysis installs its matching guard.
/// The first pass uses the original transfer; the second joins that guarded entry type
/// with any value written on other paths. Constants never flow through Copy.
fn transfer_guarded_at(
	op: Op,
	slots: &[u32],
	state: &mut [SlotState],
	ret: Option<Scalar>,
	entry: &[Option<Scalar>],
) -> Result<(), Error> {
	if let Op::Copy { out, value } = op {
		if !entry.is_empty() {
			let src = slots.binary_search(&value).map_err(|_| invalid())?;
			let previous = state[src];
			if previous.written != Written::Yes {
				let ty = entry[src].map_or(Ty::NON_FLOAT_TOP, Ty::of);
				let ty = if previous.written == Written::No {
					ty
				} else {
					ty.join(previous.ty)
				};
				let dest = slots.binary_search(&out).map_err(|_| invalid())?;
				state[dest] = SlotState {
					written: Written::Yes,
					ty,
					konst: Konst::Top,
				};
				return Ok(());
			}
		}
	}
	transfer_at(op, slots, state, ret)
}

/// The structural checks of an expansion (exactly one charged node per site, the
/// callee pc 0 node, carrying the site's CalleeFuel exit) and of virtual confinement (
/// no node between `Enter` and a `Ret` defines a caller local, a mask or `next`; every
/// expansion edge stays inside the expansion except `Ret`'s). Any violation is an analysis
/// error (interpreter fallback).
pub(crate) fn check_expansion(region: &Region) -> Result<(), Error> {
	check_parts(
		&region.nodes,
		&region.exits,
		&region.sites,
		region.slots.len(),
	)
}

fn check_parts(nodes: &[Node], exits: &[Exit], sites: &[Site], n: usize) -> Result<(), Error> {
	let n = n as u32;
	let fail = |ok: bool| if ok { Ok(()) } else { Err(invalid()) };
	let caller_end = sites.first().map_or(nodes.len() as u32, |s| s.first);
	let virt = |l: u32, slots: u32| l >= VIRTUAL_BASE && l - VIRTUAL_BASE < slots;

	// Caller nodes: caller locals only, no Arg or Ret, Enter only at a site.
	for (i, node) in nodes.iter().enumerate().take(caller_end as usize) {
		let locals: &[u32] = match node.op {
			NodeOp::Get { out, index, .. } => &[out, index][..],
			NodeOp::Set { index, new, .. } => &[index, new][..],
			NodeOp::Push { new, .. } => &[new][..],
			NodeOp::Length { out }
			| NodeOp::Literal { out, .. }
			| NodeOp::IterNext { out, .. }
			| NodeOp::VectorNext { out, .. } => &[out][..],
			NodeOp::Neg { out, src, .. }
			| NodeOp::Copy { out, src, .. }
			| NodeOp::CastI64ToF64 { out, src } => &[out, src][..],
			NodeOp::Float { out, lhs, rhs, .. }
			| NodeOp::Arith { out, lhs, rhs, .. }
			| NodeOp::Compare { out, lhs, rhs, .. } => &[out, lhs, rhs][..],
			NodeOp::Branch { condition, .. } => &[condition][..],
			NodeOp::Jump { .. } => &[][..],
			NodeOp::Enter { site, .. } => {
				let s = sites.get(site as usize).ok_or_else(invalid)?;
				fail(s.enter == i as u32 && node.charged.is_none())?;
				&[][..]
			}
			NodeOp::Arg { .. } | NodeOp::Ret { .. } => return Err(invalid()),

			#[cfg(test)]
			NodeOp::ForceReplay { .. } => &[][..],
		};
		fail(locals.iter().all(|&l| l < n))?;
	}

	let mut expected_first = caller_end;
	for (k, site) in sites.iter().enumerate() {
		fail(
			site.first == expected_first
				&& site.first <= site.end
				&& site.end as usize <= nodes.len(),
		)?;
		expected_first = site.end;
		let enter = nodes.get(site.enter as usize).ok_or_else(invalid)?;
		fail(
			enter.op
				== NodeOp::Enter {
					site: k as u32,
					slots: site.slots,
				}
				&& enter.charged.is_none(),
		)?;
		fail(site.slots as usize <= MAX_INLINE_SLOTS && site.parameters <= site.slots)?;

		// The site's exits: Replay at the Call pc, never restored, never iter_done.
		let replay_ok = |e: u32, reason: ReplayReason| {
			exits.get(e as usize).is_some_and(|x| {
				x.status == Status::Replay
					&& x.replay == Some(reason)
					&& x.pc == site.pc
					&& !x.restore
					&& !x.iter_done
			})
		};
		fail(replay_ok(site.fuel_exit, ReplayReason::CalleeFuel))?;
		if let Some(e) = site.fault_exit {
			fail(replay_ok(e, ReplayReason::CalleeFault))?;
		}
		let inside = |t: Target| matches!(t, Target::Node(j) if j >= site.first && j < site.end);
		let site_exit = |e: u32| e == site.fuel_exit || Some(e) == site.fault_exit;
		fail(enter.next == Some(Target::Node(site.first)))?;

		let mut charged = 0;
		let mut ret_target = None;
		for (i, node) in nodes[site.first as usize..site.end as usize]
			.iter()
			.enumerate()
		{
			let at_pc0 = i as u32 == site.parameters;
			if let Some(e) = node.charged {
				fail(at_pc0 && e == site.fuel_exit)?;
				charged += 1;
			}
			match node.op {
				NodeOp::Arg { param, src } => {
					fail((i as u32) < site.parameters && param == i as u32 && src < n)?;
					fail(node.next.is_some_and(inside))?;
				}
				NodeOp::Ret { out, src, .. } => {
					fail(out < n && virt(src, site.slots))?;
					// One caller target for every Ret of the site, outside the expansion.
					let next = node.next.ok_or_else(invalid)?;
					fail(!inside(next))?;
					fail(*ret_target.get_or_insert(next) == next)?;
				}
				NodeOp::Literal { out, .. } => {
					fail(virt(out, site.slots) && node.next.is_some_and(inside))?;
				}
				NodeOp::Copy { out, src, .. } => {
					fail(
						virt(out, site.slots)
							&& virt(src, site.slots)
							&& node.next.is_some_and(inside),
					)?;
				}
				NodeOp::Arith {
					out,
					lhs,
					rhs,
					retry,
					..
				} => {
					fail(virt(out, site.slots) && virt(lhs, site.slots) && virt(rhs, site.slots))?;
					fail(retry.is_none_or(site_exit) && node.next.is_some_and(inside))?;
				}
				NodeOp::Compare { out, lhs, rhs, .. } => {
					fail(virt(out, site.slots) && virt(lhs, site.slots) && virt(rhs, site.slots))?;
					fail(node.next.is_some_and(inside))?;
				}
				NodeOp::Branch { condition, yes, no } => {
					fail(
						virt(condition, site.slots)
							&& inside(yes)
							&& inside(no)
							&& node.next.is_none(),
					)?;
				}
				NodeOp::Jump { target } => fail(inside(target) && node.next.is_none())?,
				_ => return Err(invalid()),
			}
		}
		fail(charged == 1)?;

		// No node outside this expansion charges the site's CalleeFuel exit.
		for (i, node) in nodes.iter().enumerate() {
			let own = (i as u32) >= site.first && (i as u32) < site.end;
			fail(own || node.charged != Some(site.fuel_exit))?;
		}
	}
	fail(expected_first as usize == nodes.len() || sites.is_empty())?;
	Ok(())
}

#[cfg(test)]
std::thread_local! {
	/// Countdown to an injected analysis error: it fires in the analysis of the header after
	/// that many headers reached the injection point.
	static INJECT_ANALYSIS_ERROR: core::cell::Cell<Option<u32>> = const { core::cell::Cell::new(None) };
}

/// Arms an analysis error in the header analysis after `after` more headers reach the
/// injection point (`None` disarms). Tests only.
#[cfg(test)]
pub(crate) fn inject_analysis_error_for_test(after: Option<u32>) {
	INJECT_ANALYSIS_ERROR.with(|c| c.set(after));
}

#[cfg(test)]
fn take_injected_analysis_error() -> bool {
	INJECT_ANALYSIS_ERROR.with(|c| match c.get() {
		Some(0) => {
			c.set(None);
			true
		}
		Some(n) => {
			c.set(Some(n - 1));
			false
		}
		None => false,
	})
}

/// The divisor kind of a region's first fallible Div/Rem: a slot written in the region
/// only by literals of one value is that constant, anything else is a runtime divisor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DivisionKind {
	Runtime,
	Const0,
	ConstNeg1,
}

pub(crate) fn division_kind(region: &Region) -> Option<DivisionKind> {
	let rhs = region.nodes.iter().find_map(|n| match n.op {
		NodeOp::Arith {
			op: Binary::Div | Binary::Rem,
			rhs,
			retry: Some(_),
			..
		} => Some(rhs),
		_ => None,
	})?;
	// P2b: a divisor slot that is also a Copy out is a runtime divisor (no constant flows
	// through Copy), and its Unit writes (Release, Literal Unit) are not divisor values.
	if region
		.nodes
		.iter()
		.any(|n| matches!(n.op, NodeOp::Copy { out, .. } if out == rhs))
	{
		return Some(DivisionKind::Runtime);
	}
	let mut values = region.nodes.iter().filter_map(|n| match n.op {
		NodeOp::Literal { out, value, ty } if out == rhs && ty != Scalar::Unit => Some(value),
		_ => None,
	});
	let first = values.next();
	let single = first.filter(|&v| values.all(|w| w == v));
	Some(match single {
		Some(0) => DivisionKind::Const0,
		Some(-1) => DivisionKind::ConstNeg1,
		_ => DivisionKind::Runtime,
	})
}

/// Region transfer: writes set (Yes, type by op class, constant for literals). The result
/// type depends only on the op class, except for Copy, whose result is the source's type
/// when the source is written on every path and Top otherwise (monotone in the source
/// state); operand types and Copy sources are checked after the fixpoint.
fn transfer(op: Op, slots: &[u32], state: &mut [SlotState]) -> Result<(), Error> {
	let Some(out) = write(op) else {
		return Ok(());
	};
	let l = slots.binary_search(&out).map_err(|_| invalid())?;
	state[l] = match op {
		Op::Literal {
			value: Value::Unit, ..
		}
		| Op::Release { .. } => SlotState {
			written: Written::Yes,
			ty: Ty::UNIT,
			// Never a divisor constant: a Unit cannot be read by arithmetic (Type refusal).
			konst: Konst::Top,
		},
		Op::Copy { value, .. } => {
			let src = state[slots.binary_search(&value).map_err(|_| invalid())?];
			SlotState {
				written: Written::Yes,
				// Monotone: Yes keeps the source type; anything below Yes gives Top, which the
				// CopySource check after the fixpoint refuses.
				ty: if src.written == Written::Yes {
					src.ty
				} else {
					// The unguarded entry may contain any tag. The second pass
					// installs the actual numeric guard at this copy.
					Ty::MIXED_FLOAT
				},
				// No constant through Copy: the divisor rule stays "written by an in-region
				// literal on every path".
				konst: Konst::Top,
			}
		}
		Op::Literal {
			value: Value::F64(_),
			..
		} => SlotState {
			written: Written::Yes,
			ty: Ty::F64,
			konst: Konst::Top,
		},
		Op::Literal {
			value: Value::I64(v),
			..
		} => SlotState {
			written: Written::Yes,
			ty: Ty::I64,
			konst: Konst::Const(v),
		},
		Op::Literal {
			value: Value::Bool(b),
			..
		} => SlotState {
			written: Written::Yes,
			ty: Ty::BOOL,
			konst: Konst::Const(i64::from(b)),
		},
		_ => {
			let (_, op, _, _) = binary_parts(op).ok_or_else(invalid)?;
			SlotState {
				written: Written::Yes,
				ty: if COMPARE.contains(&op) {
					Ty::BOOL
				} else {
					Ty::I64
				},
				konst: Konst::Top,
			}
		}
	};
	Ok(())
}

/// Whole-function forward inference from pc 0 (parameters `Top`, other slots `Unit`), over
/// the normal successor arcs only: run-time errors end the invocation and `Try`'s error arm
/// returns from the function, so no exceptional arc reaches another program point. Unreached
/// points stay `Bottom`. Returns `None` past [`MAX_FUNCTION_INFERENCE_CELLS`]. Unbudgeted
/// (tests); production runs [`function_types_in`] under its budget.
pub(crate) fn function_types(f: &Function) -> Result<Option<Vec<Ty>>, Error> {
	let budget = Budget::unlimited();
	let types = function_types_in(f, &budget, TRANSFER_FACTOR).map_err(stop_error)?;
	Ok(types.map(|types| types.into_parts().0))
}

/// [`function_types`] with every buffer charged to `budget` before it is allocated. The
/// work list holds each pc at most once (the `in_work` bitmap). Past the transfer cutoff
/// (`factor * len * max(slots, 1)`) the inference is abandoned (`None`), as past
/// [`MAX_FUNCTION_INFERENCE_CELLS`]: it only proves guards that are still checked.
pub(crate) fn function_types_in<'b>(
	f: &Function,
	budget: &'b Budget,
	factor: usize,
) -> Result<Option<BVec<'b, Ty>>, Stop> {
	let n = f.slots as usize;
	let len = f.len();
	if len
		.checked_mul(n)
		.is_none_or(|c| c > MAX_FUNCTION_INFERENCE_CELLS)
		|| len == 0
	{
		return Ok(None);
	}
	let mut states: BVec<'b, Ty> = BVec::new(budget);
	states.resize(len * n, Ty::BOTTOM)?;
	for (s, ty) in states[..n].iter_mut().enumerate() {
		*ty = if s < f.parameters as usize {
			Ty::NON_FLOAT_TOP
		} else {
			Ty::UNIT
		};
	}
	let mut work: BVec<'b, usize> = BVec::with_capacity(budget, len)?;
	let mut in_work: BVec<'b, bool> = BVec::new(budget);
	in_work.resize(len, false)?;
	work.push(0)?;
	in_work[0] = true;
	let mut scratch: BVec<'b, Ty> = BVec::new(budget);
	scratch.resize(n, Ty::BOTTOM)?;
	let mut reached: BVec<'b, bool> = BVec::new(budget);
	reached.resize(len, false)?;
	reached[0] = true;
	let limit = cutoff(factor, len, n);
	let mut transfers = 0usize;
	while let Some(pc) = work.pop() {
		in_work[pc] = false;
		transfers += 1;
		if transfers > limit {
			return Ok(None);
		}
		scratch.copy_from_slice(&states[pc * n..(pc + 1) * n]);
		function_transfer(f.operation(pc)?, &mut scratch)?;
		for q in successors(f, pc)?.into_iter().flatten() {
			let target = &mut states[q * n..(q + 1) * n];
			let changed = join_slot_types(target, &scratch) | !reached[q];
			reached[q] = true;
			if changed && !in_work[q] {
				in_work[q] = true;
				work.push(q)?;
			}
		}
	}
	Ok(Some(states))
}

// Keep the exclusive output borrow visible to the optimizer at the vectorized loop.
#[inline(never)]
fn join_slot_types(target: &mut [Ty], incoming: &[Ty]) -> bool {
	let mut changed = false;
	for (slot, source) in target.iter_mut().zip(incoming) {
		let joined = slot.join(*source);
		changed |= joined != *slot;
		*slot = joined;
	}
	changed
}

fn function_transfer(op: Op, s: &mut [Ty]) -> Result<(), Error> {
	let get = |s: &[Ty], n: u32| s.get(n as usize).copied().ok_or_else(invalid);
	let (out, ty) = match op {
		Op::Literal { out, value } => (
			out,
			match value {
				Value::Unit => Ty::UNIT,
				Value::Bool(_) => Ty::BOOL,
				Value::I64(_) => Ty::I64,
				Value::F64(_) => Ty::F64,
				_ => Ty::NON_FLOAT_TOP,
			},
		),
		Op::Binary { out, op, lhs, rhs } | Op::AssignBinary { out, op, lhs, rhs } => {
			let left = get(s, lhs)?;
			let right = get(s, rhs)?;
			let ty = match (left, right) {
				(Ty::I64, Ty::I64) if ARITH.contains(&op) => Ty::I64,
				(Ty::I64, Ty::I64) | (Ty::F64, Ty::F64) if COMPARE.contains(&op) => Ty::BOOL,
				(Ty::F64, Ty::F64) if ARITH.contains(&op) => Ty::F64,
				(Ty::F64 | Ty::MIXED_FLOAT, _) | (_, Ty::F64 | Ty::MIXED_FLOAT) => Ty::MIXED_FLOAT,
				_ => Ty::NON_FLOAT_TOP,
			};
			(out, ty)
		}
		Op::Copy { out, value } => (out, get(s, value)?),
		Op::Release { value } => (value, Ty::UNIT),
		Op::Is { out, .. } => (out, Ty::BOOL),
		Op::Cast { out, tag, .. } => (
			out,
			match tag {
				super::value::Type::I64 => Ty::I64,
				super::value::Type::F64 => Ty::F64,
				_ => Ty::NON_FLOAT_TOP,
			},
		),
		Op::Unary { out, value, .. } => {
			let v = get(s, value)?;
			(
				out,
				if matches!(v, Ty::I64 | Ty::BOOL | Ty::F64) {
					v
				} else {
					Ty::NON_FLOAT_TOP
				},
			)
		}
		Op::Template { out, .. }
		| Op::TupleField { out, .. }
		| Op::TupleFieldGetMut { out, .. }
		| Op::Record { out, .. }
		| Op::Field { out, .. }
		| Op::FieldGetMut { out, .. }
		| Op::Variant { out, .. }
		| Op::Try { out, .. }
		| Op::CallValue { out, .. }
		| Op::Range { out, .. }
		| Op::IterStart { out, .. }
		| Op::IterNext { out, .. }
		| Op::String { out, .. }
		| Op::StringFrom { out, .. }
		| Op::Clone { out, .. }
		| Op::Call { out, .. }
		| Op::List { out, .. }
		| Op::Get { out, .. }
		| Op::Len { out, .. } => (out, Ty::NON_FLOAT_TOP),
		Op::Print { .. }
		| Op::Panic { .. }
		| Op::SetTupleField { .. }
		| Op::TupleFieldSetMut { .. }
		| Op::SetField { .. }
		| Op::FieldSetMut { .. }
		| Op::Jump { .. }
		| Op::Branch { .. }
		| Op::Return { .. }
		| Op::Set { .. }
		| Op::Push { .. }
		| Op::Drop { .. } => return Ok(()),
	};
	*s.get_mut(out as usize).ok_or_else(invalid)? = ty;
	Ok(())
}

#[cfg(test)]
mod vector_append_tests;
