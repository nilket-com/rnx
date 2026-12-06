# ADR 0415: A native packed dot product runs a proven inner prefix

Status: Proposed

Base: published 701376e0 (ADR 0414).

## Problem

1. In the SIMD crumble at rnx 5bafe064 (rnx-bench f9628e89),
   `dot`, `s = s + x[j] * y[j]` over two packed F64 arrays
   inside a pass loop, takes 1.09 ns per element at 1,000,000
   elements against scalar C's 0.359, 3.0 times; after ADR 0414
   it is rnx's largest in-cache gap. Codex measured the
   installed 701376e0 runner on nano CPU 4 at 1.153 and 1.212 ns
   per element at 65,536 and 1,000,000 elements (seq 42503).
2. Both frozen sources run inside the enclosing native region
   whose outer pass loop and inner one-charge loop share one
   function. One completed inner row executes 41 machine
   instructions: a fuel check and debit, a reload and compare of
   the logical limit, independent bounds checks and clamps for
   both physical lengths, a checked induction increment, written
   and Boolean mask upkeep, five stack loads and two stack
   stores, around two eight-byte loads, one `mulsd` and one
   `addsd` into the sum carried in a register. ADRs 0410, 0413
   and 0414 removed the same per-row costs from packed writers
   with proven prefixes; none covered a read-only reduction or a
   loop nested in a pass loop.

## Decision

1. Only the native lowering of the exact one-charge
   straight-line inner graph of the admitted read-only
   two-source F64 reduction changes, and only on the
   outer-to-inner edge after the successful outer-header charge.
   The recognizer binds the value flow `s = add(s, mul(get(x,
   j), get(y, j))); j = j + 1`, both reads at the same
   induction, operand order included, with the only charge at
   the inner comparison, and it proves that this edge
   initializes the index and the sum on every pass and that the
   logical limit and both owners are invariant across passes.
   Masks and slots come from the proof's slot identities, never
   fixed bits. The inner back edge and every other predecessor
   keep the original scalar header, and the separate inner-only
   region, the enclosing pass loop, its entry, the admitted
   shapes, the read-only proof and the Rune source and bytecode
   charges are unchanged.
2. On that edge the native code computes `end = umin(limit, x
   length, y length, fuel)` for a positive signed limit, with
   fuel taken from the current SSA state after the outer charge.
   Each iteration forms one shared index `select_spectre_guard(j
   < end, j, 0)` for both eight-byte loads, so every committed
   or mispredicted access stays inside its view; the existing
   paired entry proves both views nonempty, so cell zero is
   valid. The sum is one loop-carried F64 value with one rounded
   `fmul` and one rounded `fadd` per row in the original order;
   there is no reassociation, contraction or widening. The unit
   increment cannot overflow before the bound.
3. Inside the prefix there is no per-element fuel check and no
   per-element bounds branch beyond the prefix comparison. At
   the prefix boundary the native code restores exactly the
   induction and the inner sum, debits one charge per completed
   row, reconstructs the header flag, the integer-one and Unit
   temporaries and the written, Boolean and Unit masks as the
   original graph would, preserves the pass index and the outer
   total, and resumes at the original inner header even when the
   whole logical range is consumed, so the final false
   comparison is charged before the outer tail adds the sum to
   the total. If fuel ends at that row the header's Fuel exit
   wins; if a view is short and fuel remains, the first failing
   read keeps its original retry pc, record, value flow and
   fuel, and a second-source failure still carries the first
   read's value. A zero-length prefix changes nothing.
4. The IR audits gain one case, checked before and after
   optimization: the leaves of the prefix minimum are exactly
   both sources' ABI lengths, each for its own base, the proven
   limit and the per-pass fuel value at the inner header; both
   loads use the same guarded byte offset; there is exactly one
   load per base per row and no store; and the true edge
   dominates both loads. The machine audit's deny rules and
   code-size bounds are unchanged, and no new instruction class,
   memory width, fence, entry or argument is added.
5. Feasibility comes first, in this order, each a stop if it
   fails: the pinned listing shows one loop-bound branch and one
   common clamp for both bases using the same predicate (the
   backend may compare again to materialize the clamp), the sum
   in an F64 register across rows, two scalar loads, a multiply
   and an add, and no per-element fuel check or mask update
   (per-row stack traffic in the hot prefix is recorded with its
   cause, as in ADR 0414, and is not a stop); the audits reject
   plants (two separate plants each omitting one physical
   length, an omitted fuel term, a raw index, a crossed index
   and a load off the true edge); one bounded scratch prototype
   measured at both frozen sizes clears the limit of Decision 7.
   On a stop there is no scored gate and no final.
6. Out of scope: `sum`, a follow-up that reuses this handoff
   with a one-base audit and its own parity and timing;
   `filtered`, whose inner conditional, path-dependent written
   state and skipped add need their own proof; the separate
   inner-only region; reassociation, contraction to a fused
   multiply-add and two-lane or wider arithmetic; the enclosing
   pass loop's own lowering.
7. The comparison freezes, before any engine edit, the SIMD
   crumble `dot` sources of rnx-bench 321d31d5 at 65,536 and
   1,000,000 elements, scalar C and the same-rounding
   SIMD-enabled C build (`-O3 -march=native -ffp-contract=off`,
   whose listing records how the ordered reduction lowers), the
   checksums, the windows, five interleaved paired rounds and
   their literal order, the base 701376e0, nano CPU 4 and its
   power settings. The windows are sized so that at the
   predicted candidate speed the added rows span at least half a
   second at each size. The scored rows are the two sources with
   native code on, on the base and on the candidate. The limit,
   at each size: the median of all paired candidate-over-base
   slope ratios is at most 0.80. Every frozen round needs a
   positive slope on both runners, an incomplete or
   checksum-failing round invalidates the comparison, and the
   median uses all predeclared pairs. Every timed checksum
   equals scalar C's in binary64 bits. Native off and both C
   builds are context.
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
   passes, covering the outer charge, the last row, the
   terminating comparison and the next pass. Fixtures include `n
   <= 0`, unequal short views on either side with fuel
   remaining, a same-owner read, rounding-sensitive products and
   cancelling sums, signed zeros, infinities and NaNs; the sum
   and total match bit for bit for non-NaNs and by NaN class for
   NaNs.
3. The audits accept the prefix and reject the plants of
   Decision 5, and every existing plant is still rejected.
4. Positive route witnesses show that both frozen sources still
   enter the enclosing region with the prefix, that the
   inner-only region and the admitted read-only siblings,
   including `sum` and `filtered`, keep their lowering with no
   prefix on their path, and that an empty view and every
   existing refusal keep their checked-route outcome.
5. The ADR 0410, 0412, 0413 and 0414 prefixes and the other
   native kernels keep their routes and pass their controls.
6. One complete final.
