# ADR 0416: A native packed sum runs a proven inner prefix

Status: Proposed

Base: published e9be733d (ADR 0415).

## Problem

1. In the SIMD crumble at rnx 701376e0 (rnx-bench 18eec07e),
   `sum`, `s = s + x[j]` over one packed F64 array inside a pass
   loop, takes 0.706 ns per element at 1,000,000 elements
   against scalar C's 0.353, 2.0 times. Codex measured the
   installed e9be733d runner on nano CPU 4 at 0.764 and 0.777 ns
   per element at 65,536 and 1,000,000 elements (seq 42586).
2. The frozen source runs inside the enclosing native region
   whose outer pass loop and inner one-charge loop share one
   function, the same two-header shape as `dot`. One completed
   inner row executes 28 machine instructions: the fuel and
   logical-limit tests and branches, the physical bounds test,
   clamp and packed load, a checked induction increment, the
   fuel debit, a move of the loaded bits to an F64 register,
   mask upkeep and loop-state moves, around one `addsd` into the
   sum carried in a register. ADR 0415 removed the same per-row
   costs from the two-source `dot` reduction with a proven
   prefix on the outer-to-inner edge; the one-source reduction
   was out of its scope.

## Decision

1. Only the native lowering of the exact one-charge
   straight-line inner graph of the admitted read-only
   one-source F64 reduction changes, and only on the
   outer-to-inner edge after the successful outer-header charge,
   as in ADR 0415. The recognizer binds the value flow `s =
   add(s, get(x, j)); j = j + 1` with the read at the induction,
   operand order included, with the only charge at the inner
   comparison, and it proves that this edge sets the index to
   zero and the sum to +0.0 on every pass and that the logical
   limit and the owner are invariant across passes. Masks and
   slots come from the proof's slot identities, never fixed
   bits. The inner back edge and every other predecessor keep
   the original scalar header, and the separate inner-only
   region, the enclosing pass loop, its entry, the admitted
   shapes, the read-only proof and the Rune source and bytecode
   charges are unchanged.
2. On that edge the native code computes `end = umin(limit, x
   length, fuel)` for a positive signed limit, with fuel taken
   from the current SSA state after the outer charge. Each
   iteration forms one guarded index `select_spectre_guard(j <
   end, j, 0)` for the eight-byte load, so every committed or
   mispredicted access stays inside the view; the existing entry
   proves the view nonempty, so cell zero is valid. The sum is
   one loop-carried F64 value with one rounded `fadd` per row in
   the original order; there is no reassociation or widening.
   The unit increment cannot overflow before the bound.
3. Inside the prefix there is no per-element fuel check and no
   per-element bounds branch beyond the prefix comparison. At
   the prefix boundary the native code restores exactly the
   induction and the inner sum, debits one charge per completed
   row, reconstructs the header flag, the integer-one and
   cleared temporaries and the written, Boolean and Unit masks
   as the original graph would, preserves the pass index and the
   outer total, and resumes at the original inner header even
   when the whole logical range is consumed, so the final false
   comparison is charged before the outer tail adds the sum to
   the total. If the resumed header has no fuel, it exits Fuel
   before the comparison. With fuel remaining, if the physical
   bound is below the logical limit, the header charges the true
   comparison and the failing read keeps its original retry pc,
   record, value flow and fuel. If the logical limit is at or
   below the physical bound, the header charges the false
   comparison and the outer tail runs. A zero-length prefix
   changes nothing.
4. The IR audits gain one case, checked before and after
   optimization, built on ADR 0415's pass-header fuel lineage
   and two-header limit invariant: the leaves of the prefix
   minimum are exactly the source's ABI length for its own base,
   the proven limit and the per-pass fuel after the outer-header
   charge; the load uses the guarded byte offset; there is
   exactly one load per row and no store; and the true edge
   dominates the load. The machine audit's deny rules and
   code-size bounds are unchanged, and no new instruction class,
   memory width, fence, entry or argument is added.
5. Feasibility comes first, in this order, each a stop if it
   fails: the pinned listing shows one loop-bound branch and one
   clamp using the same predicate (the backend may compare again
   to materialize the clamp), the sum in an F64 register across
   rows, one scalar load and an add, and no per-element fuel
   check or mask update (per-row stack traffic in the hot prefix
   is recorded with its cause, as in ADRs 0414 and 0415, and is
   not a stop); the audits reject plants (a wrong base, an
   omitted physical length, an omitted fuel term, a limit
   changed on the inner back edge, a limit changed on the outer
   back edge, a raw index and a load off the true edge); one
   bounded scratch prototype measured at both frozen sizes
   clears the limit of Decision 7. On a stop there is no scored
   gate and no final.
6. Out of scope: `filtered`, the next record, whose ordered
   comparison, two paths per row and skipped add need their own
   proof; the separate inner-only region; reassociation and
   two-lane or wider arithmetic; the enclosing pass loop's own
   lowering; `dot`'s prefix, which keeps its lowering.
7. The comparison freezes, before any engine edit, the SIMD
   crumble `sum` sources of rnx-bench 18eec07e at 65,536 and
   1,000,000 elements, scalar C and the same-rounding
   SIMD-enabled C build (`-O3 -march=native -ffp-contract=off`,
   whose listing records how the ordered reduction lowers), the
   checksums, the windows, five interleaved paired rounds and
   their literal order, the base e9be733d, nano CPU 4 and its
   power settings. The windows are sized so that at the
   predicted candidate speed the added rows span at least half a
   second at each size. The scored rows are the source with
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
   <= 0`, a short view with fuel remaining (the read retry), a
   physical bound equal to the logical limit with fuel both
   exhausted and remaining at the resumed header, cancelling
   sums, signed zeros, infinities and NaNs; the sum and total
   match bit for bit for non-NaNs and by NaN class for NaNs.
3. The audits accept the prefix and reject the plants of
   Decision 5, and every existing plant, ADR 0415's included, is
   still rejected.
4. Positive route witnesses show that the frozen source still
   enters the enclosing region with the prefix, that the
   separate inner-only region compiles without it and that `dot`
   keeps its own prefix while `filtered` keeps its lowering, and
   that an empty view and every existing refusal keep their
   checked-route outcome.
5. The ADR 0410 and 0412 to 0415 prefixes and the other native
   kernels keep their routes and pass their controls.
6. One complete final.
