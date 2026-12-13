# ADR 0444: Array sum and dot reduce their chunks on several cores

Status: Proposed

Base: published 7bb75d49 (ADR 0443).

## Problem

1. Every rnx engine path runs a program on one core. On strix
   the native writers and reductions at 10,000,000 elements and
   above are close to what one core can stream from memory, so
   further single-core work buys little at those sizes. The
   user's goal for this sequence is to win the rnx-bench
   comparisons, and the user's motivation for rnx is
   gigabyte-scale analytics.
2. Ordinary loops keep bit-exact source order in every engine.
   An ordered floating-point accumulation is a serial chain, so
   the `sum`, `dot`, filtered-sum and `cumsum` loops and the
   selected total of ADR 0443 cannot be split across cores
   without changing results. Work that can be split exactly is:
   `Array::sum()` and `Array::dot(y)` of ADR 0440, whose order
   of additions is defined by chunks of 4,096 elements and a
   fixed tree over the chunks, independent of the number of
   cores by design (its Decision 2); element-wise writers over a
   proven row range; and integer counts under a headroom guard.
   This record takes the first. The native writers and counts
   follow as separate records, and a multi-core rnx-bench table
   after them.
3. An unscored calibration on strix at 7bb75d49, std-only Rust
   outside rnx with the 0440 chunk functions unchanged, spawned
   its workers on each call and had the calling thread take work
   too. With seven participants allowed on the seven online
   performance cores, it measured, against one core: `sum` 2.95×
   and `dot` 2.04× at 10,000,000 elements; 2.25× and 1.81× at
   100,000,000, where the input bandwidth leveled off near 60
   GB/s; and 1.92× and 2.90× at 1,000,000. A supplementary run
   with both roles allowed exactly the performance-core CPUs 0
   to 7 and 10 to 15 gave time ratios, with eight participants
   including the caller, of 0.341 for `sum` and 0.492 for `dot`
   at 10,000,000 elements and 0.448 and 0.555 at 100,000,000.
   With every online CPU allowed, eight participants measured
   2.3× and 1.6× at 10,000,000. Beyond eight participants the
   gains generally flattened or reversed; the allowed CPUs
   changed with the width, so this does not isolate the
   efficiency cores. At 65,536 elements, forcing four or eight
   participants made `sum` and `dot` about 6 to 28 times slower
   than one core.
4. A first signing of this record (9cbe6e51, kept as
   refs/claude/0444-plan-stopped) stopped at its A/A before any
   engine edit: the base runner against itself on the
   performance-core set at 10,000,000 elements gave a median
   `dot` ratio of 0.972, outside 0.98 to 1.02, with no split.
   The long-window cycle counts have a high cluster and a
   scattered fast tail, with similar variation in task clock and
   wall time, consistent with the previously observed
   out-of-cache variation on strix (rnx-bench, 2026-12-06),
   which has no rootless control. In simulations based on this
   session, independently drawing processes from pooled
   same-window samples put at least one of the four 24-round
   medians outside ±2% about one time in eight. Resampling
   adjacent role-reversed pairs together gave a wider interval
   for performance-core `dot`: at 48 rounds its central 95%
   range was 0.971 to 1.030, compared with 0.993 to 1.007 for
   `dot` on CPU 4. These estimates cover the median check alone.
5. A second signing (ee859ec2, kept as
   refs/claude/0444-plan-stopped-2) stopped at its fresh A/A:
   every median lay inside its band, but the wall-time split
   rule found two speeds in `dot` on CPU 4. 25 processes pinned
   to CPU 4 each lost 14 to 16 ms off the CPU with normal cycle
   counts, at a fixed 23.04-second cadence regardless of round
   or role. A rootless probe with a C spinner pinned to CPUs 4,
   6 and 12 showed that the CPU 4 spinner's scheduler wait grew
   by the combined runtime of that CPU's two kernel workers,
   while the largest waits on CPUs 6 and 12 in 100 ms windows
   were 0.012 and 0.086 ms. Performance-core processes, which
   can migrate, lost at most 5.5 ms. The workers' cause is not
   identified, and no host setting is changed.
6. A third signing (971c798d, kept as
   refs/claude/0444-plan-stopped-3) stopped at its fresh A/A
   with every median inside its band. The split rule found two
   speeds in both serial blocks on CPU 6. 24 CPU 6 processes
   lost 12 to 17 ms off the CPU, so choosing a CPU that was
   quiet during the short probe did not prevent similar delays
   in the longer run. In short `sum`, nine processes took about
   1,007 Mcycles against 1,077 for the rest, which is the
   10,000,000-element fast tail of Problem 4 in cycles. In
   earlier CPU 4 runs of other 100,000,000-element rnx programs,
   replaying the wall-time split rule on recorded process times
   including launcher overhead gave zero splits in 44 groups.
   The 14 same-binary 24-round wall-ratio medians ranged from
   0.9990 to 1.0014. There, a hit of at most 17 ms is under 2%
   of a process of a second or more.
7. A fourth signing (d141f8db, kept as
   refs/claude/0444-plan-stopped-4) passed its A/A, its design
   note and frozen controls, and a prototype's controls, then
   stopped in the prototype session: the split rule found two
   speeds in `sum` on CPU 6 at 100,000,000 elements and in `dot`
   on the performance-core set at 65,536 elements, in both
   runners. Across those six splits the faster side had about 5
   to 12% fewer median cycles, essentially unchanged median
   instructions and similar off-CPU time within each runner.
   Both shapes use the serial arithmetic kernels, including an
   in-cache shape that reads two arrays. The rate varied between
   sessions; a short probe did not reproduce a stable process
   position for the fast processes and cannot rule out carryover
   between processes. Single-threaded processes on strix are
   thus a mixture of speeds that a rule finding any second speed
   stops on even when both roles share it, while a test of equal
   fast counts between roles misses most planted imbalances in
   simulation. The stopped session is not scored and no result
   of it is reused. Its data, together with the A/A sessions,
   sized the decision rule of Decision 9, which bounds each
   comparison directly by its paired rounds.
8. ADR 0440's Decision 4 promises that a successful reduction
   uses no heap allocation. Threads, their stacks and a buffer
   of partial results allocate, so a parallel call needs that
   promise amended.

## Decision

1. Goal: a call of `sum()` or `dot(y)` on a large `f64` array
   may reduce its chunks on several cores, in stock Rune and in
   the checked engine with native code off and on, and returns
   exactly the result ADR 0440's order defines, bit for bit with
   NaNs equivalent as there, whatever the number of
   participants, including one. Smaller calls, other methods and
   every ordinary loop keep their current code.
2. Participants. The calling thread always takes part, and
   helpers are capped. For a nonempty call that attempts
   parallel work, the participants are 1 + min(the helper slots
   acquired, min(an engine constant,
   `std::thread::available_parallelism()`, the embedder's limit
   of Decision 6, the number of work units) − 1). The engine
   constant is chosen from the calibration.
   `available_parallelism` honors the process's CPU affinity on
   Linux. Helper slots come from a budget shared by all
   concurrent calls within one engine instance or library copy;
   a call never waits for a slot but takes what is free, and
   returns every slot it took on success, on a failed thread
   creation and on unwinding. An empty call, a failed discovery
   and a failed thread creation leave fewer participants, down
   to the caller alone, never an error. A process allowed one
   CPU never creates a thread. No host name, CPU list or
   per-host setting appears in production code.
3. Work and order. Participants claim aligned power-of-two
   groups of complete chunks dynamically, so faster and slower
   cores share the work, reduce each group with the existing
   chunk functions and the fixed tree, and the caller combines
   the group results by the same tree, left before right, so the
   result equals the sequential one. The implementer chooses the
   group size and states how the final incomplete group and the
   right fringe of the tree fold.
4. Size threshold. Below a fixed element count the call stays on
   the calling thread with no discovery and no thread, so arrays
   up to and including 1,000,000 elements may stay sequential,
   and the measured path at 65,536 elements must not slow down.
   The implementer chooses the threshold from measurement and
   states it.
5. Lifetimes and allocation. No thread, pool or buffer outlives
   the call that made it. Amending ADR 0440's Decision 4: the
   direct sequential path taken below the threshold, when
   parallel work is disabled and in builds without `std` still
   allocates nothing. A call that attempts parallel work may
   allocate during setup even if only the caller ends up
   running, because discovery and a failed thread creation can
   allocate; its application-owned scratch and its number of
   helpers are bounded, and the design note states both bounds
   separately from the operating system's and the standard
   library's own overhead. A worker receives only borrowed
   `&[f64]` inputs and its own disjoint output, never a virtual
   machine, a store, a value, a dynamic borrow guard, an
   allocator allowance or a budget, and the types shared across
   threads are asserted `Send` and `Sync` at compile time. In
   builds without the `std` feature every call stays sequential.
6. Embedding. An embedder can limit the participants of calls
   made on its behalf, with a nonzero limit and 1 meaning
   sequential, through a setting scoped to the calling thread
   for a dynamic extent. It nests by taking the smaller limit,
   is restored on every exit, including unwinding, does not
   propagate implicitly to other threads, and both stock Rune
   and the checked engine honor it. Affinity alone is not that
   control. The design note names the setting and where it
   lives. It is the only new public surface this record adds.
7. Fuel, cancellation and failures. Validation and its error
   precedence come first and stay as they are. In the checked
   engine a call runs in parallel only if the remaining fuel
   covers its whole length; it then debits the length once on
   success. Otherwise the existing sequential path runs with its
   per-chunk debits, so every exhaustion point is unchanged.
   Stock Rune keeps its separate budget. Cancellation keeps its
   current observation points; a pending cancellation request or
   an armed test cancellation hook keeps the call sequential. In
   unwinding builds, a participant that panics makes the call
   join every other participant, discard all partial results and
   surface one deterministic error through the existing
   channels, with no fuel debited for the failed reduction
   beyond the ordinary charge of the call, and no partial result
   is ever published. An aborting build aborts the process as
   any panic does there.
8. Mechanism. The implementer's, after reading
   `packed_array/reduce.rs`, both callers and the embedding
   surfaces, chosen in a design note before any engine edit. No
   new engine value, payload variant, storage layout, language
   rule, ISA flag or dependency, the native code generator does
   not change, and any changed fixed-route pin is confirmed in
   writing as an exact pair before the gate is scored.
9. The comparison, frozen by hash before any engine edit in an
   rnx-bench follower, follows the balanced protocol of ADR 0441
   on per-process wall time, because the cycle counter adds the
   cycles of every thread: on idle strix, the wall-time slope
   per element between k and 4k passes of a program that adds
   `x.sum()` or `x.dot(y)` to a total each pass, with expected
   checksums, each cell the median of three processes, 48 rounds
   for each 10,000,000-element and 65,536-element block and 24
   for each 100,000,000-element block. Rounds come in adjacent
   pairs, each the full reversal of the other's role and pass
   order; which order of a pair runs first is drawn from a seed,
   the order families stay balanced, and seed and schedule are
   frozen before the run. Cycles, instructions and task clock
   are recorded on every process, child threads included and
   both processor types separately where the CPU set spans both,
   as diagnostics only. A nonpositive wall-time difference makes
   the round invalid, with no retry, and the follower freezes
   how invalid rounds count. Every process runs with native code
   on. The two roles are the installed runner built from
   7bb75d49 and the prototype or candidate runner, each run with
   the same CPU set. Each scored block yields a paired
   candidate-over-base ratio per round and, per pair, the
   geometric mean of its two round ratios. A block meets its
   limit L only if both hold:
   - (a) its median round ratio is at most L;
   - (b) at least m of its pair means are strictly below L, with
     m = 10 of 12 pairs and m = 18 of 24 pairs. At a true ratio
     exactly L with independent fair signs, a block passes this
     vote with probability 79/4096 or 190051/16777216.
   Scored limits:
   - on the performance-core CPU set (strix CPUs 0 to 7 and 10
     to 15), at 10,000,000 elements: `sum` at most 0.50 and
     `dot` at most 0.67;
   - on the same set at 100,000,000 elements: `sum` at most 0.60
     and `dot` at most 0.70;
   - on CPU 6 alone at 100,000,000 elements, and on the
     performance-core set at 65,536 elements: each of `sum` and
     `dot` at most 1.02.
   A drift check compares the medians of the complete pair means
   in the chronological first and second halves of each scored
   block, D = max/min − 1. It stops the session if D exceeds
   0.02 on a block limited to 1.02 or 0.05 on a speedup block.
   Splits are no longer a stop. The split rule of ADR 0443 still
   runs on per-process wall time for every block, role and pass
   count and is reported with each split's cycle and off-CPU
   classification, as are order, replicate and time.
   Also frozen:
   - Before any timed run, the frozen scorer replays the saved
     A/A and prototype sessions offline with planted cases. It
     must stop on each of: a block whose comparison cells hold
     copies of the base durations multiplied by its limit plus
     0.01; a block with a passing median but m − 1 pair means
     below the limit; a block with exactly m − 1 pair means
     below L, one exactly L and the rest above, with passing
     median and drift, while the same block with the tie moved
     strictly below L must pass; and a drift of 3% on a block
     limited to 1.02 or 6% on a speedup block, with passing
     votes. Both directions and one missing process are
     exercised.
   - First, a fresh A/A of the base runner against itself for
     both methods: on the performance-core set at 10,000,000
     elements, with the median inside 0.95 to 1.05 and drift at
     most 0.08; and on CPU 6 at 100,000,000 elements and on the
     performance-core set at 65,536 elements, each with the
     median inside 0.98 to 1.02, the vote of (b) passing against
     1.02 for the ratio and for its reciprocal, and drift at
     most 0.02. The record stops before any engine edit
     otherwise. The wider band and drift bound apply only to the
     performance-core speedup blocks, and their reason is stated
     here before any run: those limits leave margins of more
     than 0.14 for both 10,000,000-element blocks over the
     calibration of Problem 3 even after a 5% error (0.341 ×
     1.05 = 0.358 against 0.50, 0.492 × 1.05 = 0.517 against
     0.67), while every limit of 1.02 is checked by a block
     whose A/A meets the 1.02 vote both ways. The pass counts on
     CPU 6 are chosen so that the shorter window is expected to
     take at least one second at base speed; that is a design
     target, never a filter. No result of a stopped session is
     reused.
   - Unscored, in each prototype and candidate session:
     1,000,000 elements on the performance-core set; CPU 6 alone
     at 10,000,000 elements; every online CPU allowed at
     10,000,000 and 100,000,000 elements; the calibration's
     std-only Rust reducer, as context and not a bound, at the
     sizes, sets and widths and with the repetitions the
     follower freezes, outside the balanced-round design, which
     applies to the rnx roles; and a witness, apart from the
     timed processes, of how many participants did work in each
     scored shape, which must show more than one at 10,000,000
     and 100,000,000 elements on the performance-core set and
     exactly one on CPU 6 and at 65,536 elements. An unscored
     block never stops a session, but a failed witness does.
   - A session that fails a limit, the drift check or the
     witness is not scored, returns to review and is never
     rerun.

## Controls

1. The A/A, the comparison, the limits and the unscored measures
   of Decision 9.
2. Exactness against the scalar reference of ADR 0440, in stock
   Rune and the checked engine with native code off and on:
   forced participant counts from 1 to the upper bound and
   beyond the number of work units, at lengths around every
   chunk, group and threshold boundary including ragged tails
   and a single incomplete group, `x.dot(x)`, signed zeros,
   infinities, subnormals, cancellation-sensitive values and NaN
   inputs.
3. Fuel, against the sequential path: every fuel value around
   the whole-length boundary and per-chunk debits below it, with
   outcome, remaining fuel and observable state compared.
4. Failures: thread creation failing for the first, a middle and
   the last helper; a panic injected in a helper and in the
   caller; an armed cancellation hook; the embedder limit at 1,
   nested and restored after an error and after unwinding;
   concurrent calls from several threads sharing the helper
   budget; and a process allowed one CPU creating no thread.
5. A Miri run of a forced two-participant small shape with the
   threshold lowered for the test, including an aliased `dot`, a
   ragged tail, a failed thread creation and the join.
6. Every existing reduction, packed-array and embedding control
   keeps its outcome, and the existing `sum`, `dot` and filtered
   loops keep their native code byte for byte.
7. One complete final on strix.
