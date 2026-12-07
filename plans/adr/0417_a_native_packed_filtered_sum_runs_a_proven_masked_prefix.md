# ADR 0417: A native packed filtered sum runs a proven masked prefix

Status: Proposed

Base: published f65e57c3 (ADR 0416).

## Problem

1. In the SIMD crumble at rnx e9be733d (rnx-bench 7e14e672),
   `filtered`, `if x[j] > 0.0 { s = s + x[j] }` over one packed
   F64 array inside a pass loop, takes 1.00 ns per element at
   1,000,000 elements against scalar C's 0.353, 2.8 times, the
   largest remaining in-cache gap. On nano CPU 4 the installed
   f65e57c3 runner takes 1.17 and 1.26 ns per element at 65,536
   and 1,000,000 elements (seq 42701).
2. The frozen source runs inside the enclosing native region
   whose outer pass loop and inner one-charge loop share one
   function, the two-header shape of `dot` and `sum`. Both inner
   arms execute 33 machine instructions per row around one
   `addsd` on the kept arm.
3. A first attempt at this record, a branched prefix, passed its
   listing and audit but missed the limit at 65,536 elements,
   0.830 against 0.80, and was withdrawn unpublished (seq
   42702). Its per-row branch misses were negligible on the
   frozen input, about 0.02 per 1,000 rows, while it retired 59%
   fewer instructions than the base but saved only 16% of the
   cycles (seq 42712). Its listing reloads the source base from
   the stack and stores it back on every row, a loop-carried
   dependency through memory.

## Decision

1. Only the native lowering of the exact one-charge inner graph
   of the admitted read-only one-source F64 filtered reduction
   changes, and only on the outer-to-inner edge after the
   successful outer-header charge, as in ADRs 0415 and 0416. The
   recognizer binds the exact 23-node region by value flow: the
   read at the induction, an F64 +0.0 threshold, the ordered
   greater-than comparison of the element against it and its
   branch, `s = add(s, element)` on the true edge only, both
   source arms joining at the common increment `j = j + 1`, with
   the only charges at the outer and inner headers, and it
   proves that this edge sets the index to zero and the sum to
   +0.0 on every pass, that nothing else writes the sum inside
   the inner loop, and that the logical limit and the owner are
   invariant across passes. Masks and slots come from the
   proof's slot identities, never fixed bits. The inner back
   edge and every other predecessor keep the original scalar
   header, and the separate inner-only region, the enclosing
   pass loop, its entry, the admitted shapes, the read-only
   proof and the Rune source and bytecode charges are unchanged.
2. On that edge the native code computes `end = umin(limit, x
   length, fuel)` for a positive signed limit, with fuel taken
   from the current SSA state after the outer charge. Each
   iteration forms one guarded index `select_spectre_guard(j <
   end, j, 0)` for the eight-byte load. The existing paired
   entry proves the primary view is nonempty, so the guarded
   fallback index zero is valid. Each row then selects the
   loaded element's bits when the ordered comparison `element >
   +0.0` holds and all-zero bits otherwise, and adds the
   selected F64 value to the sum with one ordered rounded
   `fadd`. This equals the source route bit for bit on every
   row: the sum starts each pass at +0.0 and only ever receives
   values the ordered comparison admits, positive finite values
   and +infinity, so it is always +0.0, positive finite or
   +infinity, never -0.0 or NaN, and adding +0.0 to any such
   value leaves its bits unchanged; a rejected element, NaN
   included, never enters the arithmetic. The selection uses
   scalar integer selection on the element's bits; no vector
   instruction or wider memory access is used. There is no
   reassociation or widening, and the unit increment cannot
   overflow before the bound.
3. Inside the prefix there is no per-element fuel check, no
   per-element bounds branch beyond the prefix comparison and no
   predicate branch. At the prefix boundary the native code
   restores exactly the induction and the inner sum, debits one
   charge per processed row, kept or skipped, reconstructs the
   header flag, the integer-one slot, the cleared element slot,
   the F64 +0.0 threshold slot and the written, Boolean and Unit
   masks as the original graph would after either arm, preserves
   the pass index and the outer total, and resumes at the
   original inner header even when the whole logical range is
   consumed. If the resumed header has no fuel, it exits Fuel
   before the comparison. With fuel remaining, if the physical
   bound is below the logical limit, the header charges the true
   comparison and the failing read keeps its original retry pc,
   record, value flow and fuel. If the logical limit is at or
   below the physical bound, the header charges the false
   comparison and the outer tail runs. A zero-length prefix
   changes nothing.
4. The IR audits gain one case, checked before and after
   optimization, built on ADR 0416's one-base binding,
   pass-header fuel lineage and two-header limit invariant: the
   leaves of the prefix minimum are exactly the source's primary
   ABI length, the proven limit and the per-pass fuel after the
   outer-header charge; the load uses the guarded byte offset
   from the primary base; there is exactly one load per row and
   no store; the true edge of the bound dominates the load. The
   prefix's sum enters from the unique incoming edge as the
   exact F64 +0.0 seed, and the one ordered `fadd` is the only
   value passed to the sum on the back edge. The ordered
   greater-than compares the F64 value of that load with +0.0
   and controls the selection, whose true arm is that same
   load's bits and whose false arm is all-zero bits. The add's
   operands are the incoming sum and the selected value, in that
   order. Both the index and the sum take the single unit
   increment and back edge. The machine audit's deny rules and
   code-size bounds are unchanged, and no new instruction class,
   memory width, fence, entry or argument is added.
5. Feasibility comes first, in this order, each a stop if it
   fails: the pinned listing shows one loop-bound branch and one
   clamp using the same predicate, the sum in an F64 register
   across rows, one scalar load, the ordered comparison, a
   conditional select without a predicate branch, one add per
   row, and no per-element fuel check or mask update (per-row
   stack traffic in the hot prefix is recorded with its cause,
   as in ADRs 0414 to 0416, and is not a stop); the audits
   reject plants (ADR 0416's seven access plants on this shape;
   an unordered and a reversed comparison; a -0.0 seed; a false
   arm of nonzero or -0.0 bits; swapped select arms; a select
   arm or add operand taken from the wrong value; a wrong
   back-edge increment); one bounded scratch prototype measured
   at both frozen sizes clears the limit of Decision 7. On a
   stop there is no scored gate and no final.
6. Out of scope: the separate inner-only region; vector
   selection and packed masks (`andpd`) or any wider load, which
   need their own listing and audit; regions whose sum seed is
   not proven +0.0, which keep the scalar route; the enclosing
   pass loop's own lowering; the `dot` and `sum` prefixes, which
   keep their lowering. The masked prefix has no data-dependent
   branch, but no speed is claimed for inputs other than the
   frozen one.
7. The comparison is the one frozen before any engine edit for
   the withdrawn attempt (manifest sha256
   66257741aacc2b75b0dc667999fa78d6f890fa928276972257c0bd37fef44831):
   the SIMD crumble `filtered` sources at 65,536 and 1,000,000
   elements on their existing period-64 input, scalar C and the
   same-rounding SIMD-enabled C build (`-O3 -march=native
   -ffp-contract=off`), the checksums, the windows of 4,096 and
   24,576 passes at 65,536 elements and 256 and 1,536 at
   1,000,000, five interleaved paired rounds and their literal
   order, the base f65e57c3, nano CPU 4 and its power settings.
   Its follower directory is committed unchanged on rnx-bench
   7e14e672. The scored rows are the source with native code on,
   on the base and on the candidate. The limit, at each size:
   the median of all paired candidate-over-base slope ratios is
   at most 0.80. Every frozen round needs a positive slope on
   both runners, an incomplete or checksum-failing round
   invalidates the comparison, and the median uses all
   predeclared pairs. Every timed checksum equals scalar C's in
   binary64 bits. Native off and both C builds are context. The
   unscored scoping run of the masked form on this freeze (0.554
   and 0.519, seq 42712) is context, not the feasibility
   measurement.
8. No new engine value, payload variant, storage layout, sealed
   entry or dependency. Any changed pinned function is confirmed
   in writing as an exact pair before the gate is scored, and
   every fixed-route row keeps its bands. One candidate, one
   scored gate.

## Controls

1. The comparison and limit of Decision 7, in the Results.
2. The simulator and the production native path agree on every
   raw exit-record field, live local and mask, and the checked
   interpreter agrees with both on the observable state, status
   or error, pc and exact remaining fuel, at every initial fuel
   from zero through one past completion over at least two outer
   passes, covering the outer charge, kept and skipped rows, the
   last row, the terminating comparison and the next pass.
   Fixtures include `n <= 0`, all-skip, all-keep and mixed
   views, a short view with fuel remaining (the read retry), a
   physical bound equal to the logical limit with fuel both
   exhausted and remaining at the resumed header, both signed
   zeros, quiet and signaling NaNs, infinities, the smallest
   positive subnormal, a sum that overflows to +infinity and the
   rounding-sensitive sequence 2^53, 1, 1; the sum and total
   match bit for bit. A branch-and-skip C reference checks the
   edge cases, and a standalone witness shows that a -0.0 seed
   would distinguish the masked and branched forms, which is why
   that seed stays outside admission.
3. The audits accept the prefix and reject the plants of
   Decision 5, and every existing plant, ADRs 0415's and 0416's
   included, is still rejected. Handoff mutants that debit only
   kept rows or omit the threshold slot's write fail the raw
   parity controls.
4. Positive route witnesses show that the frozen source still
   enters the enclosing region with the prefix, that the
   separate inner-only region and a variant seeded with -0.0
   compile without it, that `dot` and `sum` keep their own
   prefixes, and that an empty view and every existing refusal
   keep their checked-route outcome.
5. The ADR 0410 and 0412 to 0416 prefixes and the other native
   kernels keep their routes and pass their controls.
6. One complete final.
