# ADR 0440: Array sum and dot add in a fixed chunked order

Status: Proposed

Base: published bb4767b2 (ADR 0439).

## Problem

1. `std::num::Array` has no reduction method. It offers
   `from_i64_vec`, `from_f64_vec`, `from_bool_vec`, `filled`,
   `len`, `to_vec` and indexed reads and writes, so a program
   that sums an `f64` array or takes the dot product of two
   writes a `while` loop.
2. Such a loop must add in source order. Floating-point addition
   is not associative, and regrouping can change more than the
   last bit when values cancel: `[1e16, 1.0, -1e16, 1.0]` sums
   to 1.0 left to right and to 0.0 when added in pairs. rnx
   keeps ordinary loops bit-exact in source order in every
   engine, and ADRs 0415, 0416 and 0417 compile the `dot`, `sum`
   and filtered-sum loops to a scalar native prefix that keeps
   that order. Each addition waits for the one before it, so the
   ordered accumulator forms a serial dependency chain.
3. On 2026-12-11 the user ruled that faster reductions come as
   explicit library methods, `Array::sum()` and `Array::dot(y)`,
   with no hardware-specific names, whose result is defined by a
   documented, fixed order of additions. The same order must
   hold in stock Rune, in the checked engine, in native code
   using SSE2, and later with AVX2, AVX-512 and several cores,
   so every path returns the same bits. Ordinary loops keep
   strict source order. Contiguous, exact-length array iterators
   are the user's longer-term surface for fusion; they are not
   part of this record.
4. This design was first signed as ADR 0439 on 8c6c2eac and
   stopped at its fixed-route gate: its documentation lines
   added startup relocations that the cumulative setup limit
   rejected. ADR 0439 then removed documentation metadata from
   builds without the `doc` feature, so this record proceeds
   unchanged on that base, with every measurement taken afresh.

## Decision

1. Goal: `Array` gains `sum()` and `dot(y)` for arrays of `f64`.
   Their result is defined by the order of Decision 2. On
   success, stock Rune and the checked engine with native code
   off and on agree bit for bit, except that all NaNs compare
   equal. Fuel follows Decision 6. They run several independent
   SSE2 additions at once, through a shared Rust kernel or a
   native lowering (Decision 5), so at cache-resident sizes they
   are much faster than the ordered loops they can replace.
2. The order. Let W = 8 and C = 4,096. Every operation rounds to
   binary64, to nearest with ties to even, with gradual
   underflow. The elements are split into consecutive chunks of
   C elements, the last chunk holding the remainder; only
   non-empty chunks are formed. Within a chunk, element j of the
   chunk is added to accumulator j mod W; each accumulator
   starts at −0.0 and adds its elements in increasing index
   order. A chunk's result combines its eight accumulators as
   ((a0 + a1) + (a2 + a3)) + ((a4 + a5) + (a6 + a7)). The chunk
   results are then combined by a fixed binary tree over their
   indices: a run of chunk results of length m > 1 is split into
   its first 2^k results and the rest, where 2^k is the largest
   power of two below m, each half is combined the same way, and
   the two are added, left first; a run of one chunk result is
   that result. An empty array's sum and an empty pair's dot are
   +0.0; otherwise the result is the tree's result. `dot(y)`
   forms each product x[i] × y[i] as its own rounded multiply,
   with no fused multiply-add, and adds the products in the same
   order. Any NaN result compares equal to any other NaN; every
   other result matches bit for bit. The order does not depend
   on the host, the vector width or the number of cores: four
   two-lane, two four-lane or one eight-lane vector register
   hold the eight accumulators, and chunks can be reduced in
   parallel and combined by the same tree.
3. The contract is public and documented. Each method's
   documentation states the order of Decision 2, that it can
   differ from a left-to-right loop by more than the last bit
   when values cancel, with the example of Problem 2 for `sum`
   and the same values against four 1.0 multipliers for `dot`,
   and that a program needing source order writes the loop. The
   ordinary `while` loops and their native routes do not change:
   ADRs 0415 to 0417's ordered prefixes, the carried running sum
   and the writers keep their lowering.
4. Kinds and errors. `sum()` and `dot(y)` accept `f64` arrays. A
   call checks the receiver's kind, then the argument's type and
   kind, then that the lengths are equal, and the first failure
   raises an error naming the method and the reason, the same
   method and reason in every mode. For a non-array `y`, the
   method receives the argument as a Rune value, so the
   receiver's kind is checked first and the error names `dot`.
   `x.dot(x)` is allowed. A successful reduction uses no heap
   allocation and does not change its arguments. The checked
   engine's tests run the supported calls in its execution mode,
   with witnesses that it did; a use the checked engine cannot
   prove keeps the existing stock fallback before any effect,
   verified separately, so a fallback cannot pass for parity.
5. One definition of the order. The implementer chooses the
   mechanism after reading how stock Rune declares `Array`
   instance methods, how the checked engine recognizes `len` and
   `to_vec`, and how native code calls precompiled Rust; for
   example, one Rust kernel shared by every path, or a checked
   implementation and a native lowering proven equal by the
   controls. Either way, the repository holds one scalar
   reference implementation of Decision 2, written for clarity,
   which the tests compare every path against. Native code is
   SSE2 only, with no CPU feature detection, as before; AVX2 and
   AVX-512 are later records that reuse this contract.
6. Fuel and charges. The checked engine charges a call work in
   proportion to its length. For each fuel, native code off and
   on agree on the outcome, the remaining fuel and the
   observable state, including exhaustion before or during a
   call. Stock Rune keeps its own VM budget, which is a separate
   counter, so its fuel point is not compared. The implementer
   states the charge, its debit points and the error precedence
   before writing the fuel controls, and the Results repeat
   them.
7. Feasibility comes first, each a stop if it fails. First, a
   frozen comparison and scoring rule, fixed by hash before any
   engine edit, in an rnx-bench follower: on idle strix CPU 4,
   the user-mode cycle slope per element, (C(4k) − C(k)) / (3k ×
   n), of a program calling `x.sum()` against the published
   ordered `while`-loop sum of the same array, and of `x.dot(y)`
   against the ordered `dot` loop, both roles run by the same
   prototype or candidate installed runner with native code on,
   with expected results derived separately from each order, at
   65,536 elements, scored, and at 10,000,000 elements,
   unscored; eleven paired four-cell rounds per kernel and size;
   an eleven-pair A/A of each loop program against itself at
   65,536 elements on the runner built from bb4767b2, and the
   record stops before any engine edit if either A/A median lies
   outside 0.98 to 1.02. The limits: a median paired
   method-over-loop ratio at 65,536 elements of at most 0.50 for
   `sum` and at most 0.50 for `dot`. The 10,000,000-element
   session also times, unscored, a plain C SSE2 loop in the same
   order for each kernel, built with recorded compiler, flags
   and source hash. Second, the scalar reference and the
   controls of Decision 2 pass on a prototype in every mode.
   Third, one bounded prototype, measured in one fresh session,
   clears both limits.
8. No new engine value, payload variant, storage layout, ISA
   flag or dependency. Every fixed-route row keeps its bands,
   and any changed pinned function is confirmed in writing as an
   exact pair before the gate is scored. One candidate, one
   scored gate.

## Controls

1. The A/A, the comparison, the limits and the unscored measures
   of Decision 7, in the Results, with the charge of Decision 6.
2. Order: for every length from 0 to 64, for every length within
   W + 1 of mC for m = 1 to 7, which covers partial chunks,
   every lane remainder and the tree shapes of one to eight
   chunks including uneven splits at three, five, six and seven
   chunks, and at 2^16 + 3 and 10,000,000, over seeded random
   values and over arrays built to cancel, with −0.0, +0.0,
   infinities of both signs and subnormals placed at the first,
   last, chunk-boundary and lane-boundary positions where those
   positions exist, and separately with NaNs there, `sum()` and
   `dot(y)` in stock Rune and in the checked engine with native
   code off and on equal the scalar reference under Decision 1's
   rule. Finite fixtures discriminate the order: four chunks
   whose first elements are 1e16, 1.0, −1e16 and 1.0, zeros
   elsewhere, which a left-to-right combination of chunk results
   gets wrong where three chunks cannot; an array of −0.0, which
   exposes a +0.0 seed; a `dot` with product −1 at index 0 and
   (1 + 2^−27) × (1 − 2^−27) at index 8, zeros elsewhere, which
   exposes a fused multiply-add; cancellation across a lane
   boundary; and an uneven tree. A planted kernel that adds the
   chunk results left to right, seeds an accumulator with +0.0,
   uses a fused multiply-add for `dot` or pairs the accumulators
   in another order fails.
3. The example of Problem 2 returns the values the documentation
   states, for the method and for the loop.
4. Errors: each case of Decision 4 raises the same method and
   reason in every mode in Decision 4's order, and `x.dot(x)`
   equals the reference with a witness that the checked engine
   executed it.
5. Fuel: at every fuel from 0 through the cost of a short call,
   and at sampled fuels around the cost of calls of C − 1, C and
   C + 1 elements, the checked engine with native code off and
   on agree on the outcome, the remaining fuel and the
   observable state.
6. Route witnesses show that the 65,536-element benchmark runs
   took the vector reduction path for both methods, not the
   scalar reference or an interpreter loop, and the ordered
   native prefix for both loop comparators, so neither side of
   the comparison is a slow fallback.
7. Every published prefix capture, including the ordered `sum`,
   `dot` and filtered-sum loops, `cumsum` and the AXPY and fused
   writers, matches its CLIF and VCode byte for byte, run before
   signing.
8. Every existing refusal and malformed-exit control keeps its
   outcome.
9. One complete final on strix.
