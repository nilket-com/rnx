# ADR 0438: The native writer pair loops keep loop-invariant work outside the loop

Status: Proposed

Base: published 67670346 (ADR 0437).

## Problem

1. On strix CPU 4 at 10,000,000 elements, rnx's two-lane AXPY,
   `y[j] = y[j] + 0.5 * x[j]`, has a crumble slope of 0.807 ns
   per element (rnx-bench 0d832ca), while a plain C SSE2 loop
   over the same operation on the same core runs at 0.627
   (rnx-bench 8417297, a different harness); the two-lane fused
   writer runs at 0.948 against the C loop's 0.877. One core
   streams about 34 to 40 GB/s there, so AXPY is not yet at the
   memory ceiling.
2. The pinned machine listing of ADR 0435's AXPY pair loop for a
   literal coefficient spends 21 instructions per pair of rows
   where the operation needs about ten. Each iteration repeats
   work whose inputs do not change inside the loop: two `cmpq
   $0x2` and `cmovaeq` pairs that select the private scratch
   base when the view is shorter than two rows, a reload of a
   spilled base from the stack, and a RIP-relative 16-byte load
   of the splatted coefficient. ADR 0436's fused pair loop
   repeats three such selections, for its two sources and its
   destination. The lowering emits these values once, ahead of
   the loop; Cranelift's e-graph places the pure selections and
   the constant next to their uses, inside the loop. In the
   cache, at 65,536 elements, AXPY runs at 1.93 cycles per
   element, which is consistent with a loop limited by how many
   instructions the core can issue per cycle.
3. The live route crosses a tile boundary every 1,024 rows,
   9,766 times per pass at 10,000,000 elements. What a boundary
   costs has not been measured, so how much of the gap in
   Problem 1 it explains is unknown.

## Decision

1. Only the native loop bodies of the AXPY writer prefix (ADRs
   0410, 0419 and 0435, staged and in place) and the two-source
   fused writer prefix (ADRs 0413, 0433 and 0436) change. Their
   admitted shapes, proofs, sealed entries and ABIs, staging and
   tiles, charges, exit validation, operation order, Rune source
   and bytecode are unchanged, and every other route keeps its
   lowering.
2. In both pair loops, every value that does not change between
   iterations is computed once on the path into the loop and is
   not recomputed inside it: the scratch-guarded base of each
   operand, the bound and, for AXPY, the two-lane coefficient.
   On the machine listing, one pair iteration has no comparison
   against two, scratch selection, constant-pool load or
   vector-register zeroing; the pair-index clamp's
   general-register zeroing stays, and so do register copies
   that two-operand SSE2 needs to keep a loop-invariant operand
   intact. Stack reloads inside the pair loop are allowed and
   counted: with the selections gone, the pinned register
   allocator still reloads values from the frame on each pair,
   some of them values the loop does not read, up to four per
   fused pair where the published loop has three. Instead, the
   loop header and body of each new listing, counted as machine
   instructions on the taken path, are shorter than those of the
   published listing for the same entry, and the Results report
   both counts and the reloads of each. The implementer chooses
   the mechanism after reading how the pinned Cranelift places
   pure values; loop-carried block parameters that the back edge
   forwards unchanged do not survive on their own, since
   `remove_constant_phis` deletes them before the e-graph pass.
   Register spills outside the pair loop are allowed.
3. The speculation and short-view rules of ADRs 0435 and 0436
   keep their force: each guarded base is still the
   speculation-guarded selection between the operand's view and
   the private initialized two-row scratch on `end` below two,
   it dominates every wide access, and the pair offset still
   clamps to zero on the pair guard's false edge. For AXPY, the
   coefficient proof is replaced, not dropped: the certified
   coefficient, a RIP-relative load of the exact literal bytes,
   for a literal positive zero ADR 0435's verified
   register-zeroing idiom, or for an entry coefficient the
   certified entry-frame scalar loaded from its proven slot and
   splatted, is materialized once before the loop, a runtime
   zero from that slot keeping the entry form, and the value
   that reaches the multiply on the first iteration and on every
   later one is that value or a register copy of it, never
   written in between and never the previous pair's product. A
   literal positive-zero coefficient still uses no RIP-relative
   load.
4. The IR audits on the original and the optimized IR, and the
   machine-listing checks, follow the new form. Where a guarded
   base or the coefficient reaches the loop through a block
   parameter, the audit checks every incoming edge: the
   parameter's exact slot and operand role, its binding to the
   guarded selection or the splat on the entry edge, and the
   self-forward on the back edge. The machine-listing check
   keeps the exact literal displacement and bytes and the
   verified positive-zero idiom, and follows the coefficient
   register from its materialization before the loop to the
   multiply on both the entry and back edges through permitted
   copies. Every existing vector-writer check and plant keeps
   its force. New plants: where the mechanism uses block
   parameters, a base parameter whose entry argument is the
   unguarded view, a back edge that forwards a different base or
   coefficient, and a coefficient parameter not bound to the
   splat of the certified coefficient; and in every case, a
   write to the coefficient register between its materialization
   and its use, a loop that multiplies by the correct
   coefficient on the first pair but feeds the product into the
   next, and, on the machine listing, a comparison against two,
   a scratch selection, a constant-pool load or a
   vector-register zeroing inside the pair loop, and a pair loop
   no shorter than the published listing of the same entry.
5. Feasibility comes first, in this order, each a stop if it
   fails. First, a frozen comparison and scoring rule, fixed by
   hash before any engine edit with its rnx-bench follower,
   following ADR 0436's protocol: the user-mode cycle slope per
   element of the `axpy` and `fused` crumble workloads, (C(4k) −
   C(k)) / (3k × n), at 65,536 elements, scored for both, and at
   10,000,000 elements, unscored; eleven paired four-cell rounds
   per kernel and size on idle strix CPU 4 against the base
   67670346; its stop rules; and the limits: a median paired
   candidate-over-base ratio at 65,536 elements of at most 0.85
   for `axpy` and at most 0.90 for `fused`. The
   10,000,000-element session also times, unscored, a plain C
   SSE2 loop for each kernel under the same pass-count protocol,
   built with recorded compiler, flags and source hash, so the
   remaining gap is measured in one harness. An eleven-pair A/A
   of the base against itself runs first for each kernel at
   65,536 elements, and the record stops before any engine edit
   if either median lies outside 0.98 to 1.02, a band fixed now
   and narrower than either limit's distance from one. Second,
   the pinned listings of both new loops, the AXPY loop for a
   literal, a positive-zero and an entry coefficient, show the
   per-iteration content of Decision 2, and the audits reject
   the plants of Decision 4. Third, one bounded prototype,
   measured in one fresh session against the base, clears both
   limits.
6. The Results also report, unscored, an exact user-mode
   instruction count for `axpy` at 10,000,000 elements on base
   and candidate: the slope (I(4k) − I(k)) / (3k × n) over the
   frozen 10,000,000-element pass windows, the pair loop's share
   of it, weighting the retired machine instructions of the loop
   header and test, the body and the back edge on their taken
   paths by their actual visit counts, so each entry's
   terminating false test counts inside the loop, and the
   remainder per element and per 1,024-row tile. The remainder
   is everything outside the pair loop, including the runner,
   dispatch, the scalar rows and the tile boundaries, and is
   reported as that aggregate, not as a boundary cost, unless
   the implementer attributes the boundary instructions
   separately. The Results also report the 10,000,000-element
   ratios, the C-loop gap, the wall-time slopes, the `sum`,
   `dot`, `filtered sum` and `cumsum` slopes as unchanged-route
   context, and the 100M `axpy` and `fused` whole programs.
   Whether to change the tile cadence is left to a later record.
7. No new engine value, payload variant, storage layout, sealed
   entry, ISA flag or dependency. Every fixed-route row keeps
   its bands, and any changed pinned function is confirmed in
   writing as an exact pair before the gate is scored. One
   candidate, one scored gate.

## Controls

1. The A/As, the comparison, the limits and the unscored
   measures of Decisions 5 and 6, in the Results.
2. ADRs 0435 and 0436's parity matrices pass unchanged for both
   writers: bit for bit for non-NaNs and by NaN class for NaNs,
   every fuel on lengths 1 to 9 and forced small seams, the
   sampled charge neighborhoods at 1,023 to 1,025 and 65,535 to
   65,537 rows, staged and live, every coefficient form for
   AXPY, with route witnesses that the pair loop ran.
3. The plants of Decision 4 are kept as tests, and every
   existing plant is still rejected.
4. Every existing refusal and malformed-exit control keeps its
   outcome.
5. Every published prefix capture other than the AXPY and fused
   loops matches its CLIF and VCode byte for byte, run before
   signing; the AXPY and fused loops get new captures.
6. One complete final on strix.
