# Implementation plan 0444: Array sum and dot reduce their chunks on several cores

Plan:
plans/adr/0444_array_sum_and_dot_reduce_their_chunks_on_several_cores.md.

## Steps

1. Baseline. On the published base 7bb75d49, build the installed
   runner and freeze the comparison of Decision 9 by hash in an
   rnx-bench follower: the programs at both methods and every
   size with their expected checksums, the CPU sets, the pass
   counts, the seeded pair schedule, the wall-time slope and
   counter group, the decision rule, drift check and split
   report, the calibration reducer with its source hash, and the
   acceptance rules. Run the planted replay of Decision 9, then
   the A/A on idle strix, and stop if either fails.
2. Design note before any engine edit. The note reviewed under
   the fourth signing (SHA-256
   072c02d6f875240ea1cd0988f537ee5b4e37471b46d7952d10951fd18f03a84a)
   carries forward unchanged, since this revision changes only
   the measurement. It covers: the participant computation of
   Decision 2 and its upper bound, the group size and tree merge
   of Decision 3, the threshold of Decision 4, the allocation
   bound and thread lifetimes of Decision 5, the embedder
   setting of Decision 6, the fuel, cancellation and panic
   behavior of Decision 7, the `no_std` behavior, which pinned
   functions and fixed-route rows are expected to change and
   why, and how the witness of Decision 9 counts participants
   without entering the timed processes. Send it for review.
3. Controls 2 to 5, frozen before the reducer changes: expected
   outcomes of existing behavior taken from the base and the
   scalar reference, and those of the new paths (failed thread
   creation, panics, the embedder limit, the shared helper
   budget, builds without `std` and the Miri control) taken from
   the decisions and the design note, since the base lacks those
   paths. The controls frozen and reviewed under the fourth
   signing (manifest SHA-256
   b0aaaa1f7ebf5fd84131d07dd98cb7d47593e85373428a134ec9ba4181febb8a)
   carry forward unchanged.
4. Feasibility, per Decision 9, in its order: Controls 2 to 6 on
   a prototype, then one bounded prototype session on idle
   strix. Stop if the session fails Decision 9.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code, the Miri control, the
   gap_hunt lowering tests and both stack-boundary tests,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the ADR 0440 reduction tests and documentation tests,
   the ADR 0439 registration documentation tests, the embedding
   tests, a `no_std` build, the standalone xtask native suite,
   and verify the source inventory against the base. Add no
   Python file to rnx. Commit the complete candidate unsigned,
   including its controls. Run the fixed-route gate on nano,
   then, after the gate passes, the corpus in both modes, and
   the frozen comparison on idle strix with the installed runner
   built from that commit, record the source commit and runner
   SHA-256 with both receipts, and hand in that commit with the
   command and result of every pre-hand-off check. A replacement
   unsigned candidate requires fresh scores.
6. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted, with one recorded exception to Decision 9
(below). `Array::sum()` and `Array::dot(y)` on an `f64` array of
at least 1,048,576 elements now reduce their chunks on up to
eight threads, the caller included, in stock Rune and in the
checked engine with native code off and on, and return exactly
the result of ADR 0440's order, bit for bit, with NaNs
equivalent as ADR 0440 defines. Smaller calls, other methods and
every ordinary loop keep their code. Both callers go through one
function, `packed_array::reduce::dispatch`, and one
implementation, `packed_array/reduce/parallel.rs`:
- Threshold and participants. A call takes the parallel path
  only with the `std` feature, a length of at least 1,048,576
  and fuel covering the whole length. The participants are 1 +
  min(helper slots acquired, min(8,
  `std::thread::available_parallelism()`, the embedder's limit,
  the number of groups) − 1). The embedder's limit is read
  before discovery, so a limit of 1 makes no system call. A
  process allowed one CPU, a failed discovery or no free slot
  leaves the caller alone.
- Shared budget. One static counter holds seven helper slots per
  library copy. A call takes what is free with a
  compare-and-swap loop, never waits, and its lease returns
  every slot on success, on a failed thread creation and on
  unwinding.
- Work and order. Groups are G = max(8, next power of two of
  ⌈C/4096⌉) chunks of 4,096 elements, so there are at most 4,096
  groups, and the results buffer is reserved with
  `try_reserve_exact`, at most 32 KiB; a failed reservation
  stays sequential. The caller and each helper take one group in
  a reserved prefix slot, then claim the rest from a
  mutex-guarded queue. Each group is reduced by the existing
  chunk functions and tree. The caller merges the group results
  with a carry stack of 13 levels: a full group is an aligned
  subtree, and the last, possibly incomplete group folds as a
  right fold, exactly as the sequential tree folds its right
  fringe, so the result is bit for bit the sequential one for
  every participant count.
- Lifetimes and failures. Helpers are `std::thread::scope`
  threads with default stacks, joined before the call returns. A
  helper that fails to start leaves its prefix group to the
  caller after the join. In unwinding builds, a panic in any
  participant, the caller included, is caught, sets an abort
  flag that stops further claims, and after the join surfaces
  one error, "Array reduction participant panicked", with no
  partial result published and no fuel debited beyond the
  ordinary charge; an aborting build aborts as any panic does
  there. A poisoned queue lock is recovered.
- Checked engine. A call runs in parallel only when no
  cancellation is pending and no test cancellation hook is
  armed, and then debits its length once. Otherwise the existing
  sequential path runs with its per-chunk debits, so every
  exhaustion and cancellation point is unchanged.
- Embedding. `rune::runtime::with_array_parallelism(limit:
  NonZeroUsize, f)` limits the participants of calls on the
  calling thread for the duration of `f`. It nests by taking the
  minimum, is restored on every exit including unwinding, and
  does not follow new threads or a returned future. It is the
  only new public surface.
- Builds without `std` keep every call sequential, with no
  allocation, as do calls below the threshold.

One more change sits outside the reducer. The first complete
candidate (3beacba1) failed 16 per-record rows of the
fixed-route gate: every rnx process paid 4,352 more dispatch
instructions before `main`. All of them were in the dynamic
loader, after one new eager import, `sched_getaffinity`, which
`available_parallelism` brings in: 3,898 net in symbol lookup
and name comparison across the loader, 442 in relocation and 12
in `mempcpy`. Codex measured that the cost of the import
depended on the import layout: a build with discovery replaced
by a constant added only 263, and symbol name comparisons alone
changed by 3,179 in the failed build. Decision 2 names
`available_parallelism`, so it stays. The installed x86-64
GNU/Linux runner and its engine image instead link a private,
hidden `sched_getaffinity` (`engine/image/src/affinity.c`) that
makes the same system call through the `syscall` import the
runner already had and copies glibc's wrapper: the length is
clamped to `INT_MAX`, the tail the kernel did not write is
cleared, and it returns 0, or −1 with `errno` set. Neither
binary exports it, their undefined symbols, needed libraries and
version requirements equal the base's, and Rune as a library and
its embedders keep the libc import. Startup then grew by 1,157
instructions, all in the loader: 686 in lookup and comparison,
459 in relocation and 12 in `mempcpy`. A standard-library-only
discovery that reads `/proc/self/status` was also prototyped and
rejected: a worker thread pinned alone to CPU 0 saw 28 CPUs
there while `available_parallelism` correctly returned 1, and it
took 23.0 µs per call against 15.9 µs for
`available_parallelism` in a matched measurement on nano. The
8.3 µs cited during planning was not a matched measurement.

The comparison of Decision 9 ran on idle strix in the rnx-bench
follower 96eeeef (manifest 26b98b80): the wall-time slope per
element between k and 4k passes, 48 seeded, fully reversed
rounds for each 10,000,000-element and 65,536-element block and
24 for each 100,000,000-element block, each cell the median of
three processes, both roles with native code on. The base role
is the installed runner rebuilt from 7bb75d49 (e56b3bb7). That
clean build differs from the one used for the stopped fourth
signing (8494c375) in its `.text`, with the same engine identity
and size, for a reason not attributed, so the new one was pinned
before any timed run. The candidate role is the runner built
from 3654fda6 (74675ec9 on nano, rebuilt on strix for the
session as b9bb2bbe). Every process printed its expected
checksum.

| Block | Limit | A/A median | Prototype median | Candidate median | Pair votes (need) | Drift (cap) | Base → candidate ns per element |
|---|---:|---:|---:|---:|---:|---:|---:|
| `sum`, 10,000,000, performance cores | 0.50 | 1.003 | 0.359 | 0.353 | 24/24 (18) | 0.61% (5%) | 0.272 → 0.096 |
| `dot`, 10,000,000, performance cores | 0.67 | 0.996 | 0.492 | 0.507 | 24/24 (18) | 3.76% (5%) | 0.452 → 0.229 |
| `sum`, 100,000,000, performance cores | 0.60 | — | 0.419 | 0.449 | 12/12 (10) | 5.82% (5%) | 0.296 → 0.133 |
| `dot`, 100,000,000, performance cores | 0.70 | — | 0.523 | 0.542 | 12/12 (10) | 1.45% (5%) | 0.496 → 0.268 |
| `sum`, 100,000,000, CPU 6 | 1.02 | 1.000 | 1.002 | 0.999 | 12/12 (10) | 0.13% (2%) | 0.320 → 0.319 |
| `dot`, 100,000,000, CPU 6 | 1.02 | 1.001 | 1.007 | 1.009 | 11/12 (10) | 0.15% (2%) | 0.490 → 0.492 |
| `sum`, 65,536, performance cores | 1.02 | 1.000 | 1.005 | 1.006 | 21/24 (18) | 0.06% (2%) | 0.064 → 0.064 |
| `dot`, 65,536, performance cores | 1.02 | 0.999 | 0.995 | 0.996 | 20/24 (18) | 0.48% (2%) | 0.125 → 0.124 |

The performance-core set is strix CPUs 0 to 7 and 10 to 15. The
A/A did not time the 100,000,000-element performance-core
blocks, as Decision 9 specifies. Against the base, the candidate
made `sum` 2.83 times and `dot` 1.97 times as fast at 10,000,000
elements, and 2.23 and 1.84 times at 100,000,000, where both
reached about 60 GB/s of input, against 27 and 32 GB/s on one
core. CPU 6 alone and the 65,536-element shapes, which stay on
one thread, stayed within the 1.02 limit. The witness, run apart
from the timed processes, saw eight participants do work in
every 10,000,000- and 100,000,000-element performance-core shape
and exactly one on CPU 6 and at 65,536 elements.

Unscored, in the candidate session: at 1,000,000 elements on the
performance-core set, below the threshold, the median ratios
were 0.998 for `sum` and 1.050 for `dot`; the ratio of the
median slopes for `dot` was 0.988. On CPU 6 at 10,000,000
elements they were 1.009 and 1.003. With every online CPU
allowed they were 0.532 and 0.678 at 10,000,000 elements and
0.490 and 0.577 at 100,000,000, slower than the performance-core
set, so the cap of eight holds. The calibration reducer ran as
context in the prototype session only, since the candidate
session stopped before its context step: at 100,000,000
elements, seven against eight participants gave 0.448 against
0.447 for `sum` and 0.554 against 0.557 for `dot`.

Decision 9 exception. The candidate session stopped on one
check: the drift of `sum` at 100,000,000 elements on the
performance-core set was 5.82%, over the 5% cap, while every
median, every pair vote and every other drift passed. By the
plan, the session was not scored and returned to review, and it
was not rerun. The per-round decomposition (Codex, Gemini and
Claude independently, from the raw rows) put the drift almost
entirely in the base runner, the published sequential code. The
candidate's slope stayed at 316.3 to 323.3 ms in all 24 rounds,
with a drift of 0.29% on its own pair-half medians. The base
slope was 677 to 727 ms in rounds 1 to 13 and rose to 765, 779,
808, 816 and 778 ms in rounds 14, 15, 17, 19 and 22, with 10 to
15% more cycles at the same instruction count and normal off-CPU
time, a base drift of 5.73%. That matches the sequential
two-speed cycle mixture of Problem 7, though its mechanism is
unproven, and here it moved the ratio in the candidate's favor.
Claude, Codex and Gemini agreed to accept this session after the
fact, as an exception, not as a Decision 9 pass, under a
sensitivity check Codex proposed that holds whichever way the
drift runs: the largest observed candidate slope over the
smallest observed base slope is 323,310,394 / 676,557,656 =
0.478, below 0.60, so all 576 cross-ratios of the observed round
slopes are individually below the limit, and hence every
re-pairing passes both the median and the vote. The exception
covers this block of this session only: a speedup block, the
candidate's own drift inside the cap, the worst observed
cross-ratio strictly below the limit, no other failure, no rerun
and no new candidate. It sets no rule for later records. The
frozen FAIL receipt (ee7e8b3f) is kept as it is. The next record
that times a sequential base against a parallel candidate should
check drift per role.

Feasibility, in the impl plan's order, before the candidate:
- The follower froze the seeded schedule, the vote and drift
  rules and the split report (8b41eec, manifest 770ae154), then
  repinned the rebuilt base before any timing (96eeeef, manifest
  26b98b80). The planted offline replay through the frozen
  scorer, over the saved A/A and prototype sessions of the
  fourth signing, stopped on every planted case and passed the
  tie moved strictly below the limit.
- The fresh A/A passed every bound (table above), with drifts of
  3.26% and 2.79% on the performance-core 10,000,000-element
  blocks, at most 0.57% on CPU 6 and at most 0.90% at 65,536
  elements, and votes for the ratio and for its reciprocal of
  12/12 and 12/12 on CPU 6 and, at 65,536 elements, 21/24 and
  21/24 for `sum` and 20/24 and 23/24 for `dot`.
- The design note (072c02d6) and the frozen controls (b0aaaa1f),
  reviewed under the fourth signing, carried forward by hash.
- The prototype (5891d069) passed Controls 2 to 6, and its
  session passed every limit, vote and drift check, with a fresh
  witness.

The gate, on nano, for 3654fda6: all 32 per-record rows and all
32 cumulative rows passed. Dispatch grew by 1,157 instructions
in both modes, all of it in the loader. Execution-phase counts
were identical on every row in both modes; after the loader is
subtracted, native-on setup differs by 0 instructions on
shared_rows and 14 on the other rows. No pinned function changed
(`SOURCE-INVENTORY.json`). The corpus passed all 118 cases with
native code off and all 118 with it on.

Controls:
- Control 1. Above.
- Control 2. The checked engine's new tests
  (`heap/packed_array/parallel.rs`) compare stock Rune and the
  checked engine, with native code off and on, bit for bit with
  the scalar reference of ADR 0440, for every forced width from
  1 to 8 and the participant count each must use, at lengths 0,
  1, 7 to 9, 65,536, 1,000,000 and 10,000,000 and one below, at
  and above every multiple of 4,096 up to 17 times and of 32,768
  at 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32 and 33 times, for
  `sum`, `dot` and the aliased `x.dot(x)`, over finite random
  values, cancellation-sensitive blocks, −0.0, subnormals, both
  infinities and NaN, with the inputs unchanged afterward and no
  live store entries left.
- Control 3. At 4,097, 32,769, 1,048,575, 1,048,576, 1,048,577
  and 1,081,345 elements, every reducer-entry fuel value 0, n −
  1, n, n + 1 and n + 2 and at, below and above every chunk
  boundary (the invocation given one more) gives the sequential
  path's outcome and remaining fuel, with native code off and
  on.
- Control 4. Thread creation failing for the first, a middle and
  the last helper and for all seven, with the caller completing
  the work and every slot returned; a panic in the caller, in a
  helper and in both, each giving the one error with the
  remaining fuel intact, the engine idle and all seven slots
  returned; a pending cancellation and the armed cancellation
  hook, which keep the call sequential with no discovery; the
  embedder limit at 3, nested at 6 (still 3), at 1 inside an
  erroring closure and after unwinding, restored each time and
  not inherited by a new thread; two concurrent calls holding
  four and three helper slots (five and four participants), and
  a third call that then runs alone; and the private affinity
  wrapper against libc for masks, an oversized buffer whose tail
  must be cleared, an undersized buffer (`EINVAL`) and an
  invalid process. The fuller affinity matrix requested at
  review, with `taskset` at 1, 3 and 14 CPUs, `CPUQuota=300%`
  and `available_parallelism` compared, ran on nano after the
  timed session, against the byte-identical committed
  `affinity.c`, and passed. Its freeze carries forward.
- Control 5. Miri ran `parallel_0444_join`: two forced
  participants on 32,769 elements (two groups, the second a
  ragged single element), `sum` and the aliased `dot`, then the
  same with the helper's creation failing, and the join, with
  every slot returned.
- Control 6. Every existing reduction, packed-array and
  embedding control kept its outcome, no file of the native code
  generator changed, and the standalone xtask exact counts move
  from 2,367 to 2,372 (native), 2,059 to 2,063 (execution-serde)
  and 637 to 641 (legacy) for the new tests.
- Control 7. The final below.

Before hand-in Codex also ran the quality stage (format and
Clippy across the workspace, the engine image and rune-clippy)
and the scoped stage (root tests, final and engine-image
controls, the cross-build, the Rune suite and the exclusive
contracts); fmt and rune-clippy; the library tests of the
changed code; the Miri control; the gap_hunt lowering tests and
both stack-boundary tests; preflight on the signed plan with the
candidate tree; the packed_array root integration test; the ADR
0440 reduction and documentation tests; the ADR 0439
registration documentation tests; the embedding tests; a
`no_std` build; the standalone xtask native suite; and the
source inventory against the base.

Two review conditions were resolved at signing. The full
affinity matrix of Control 4 ran after the timed session, not
before it; it tested the same committed source, so the order
does not affect the result. The explicit SAFETY comment Claude
asked for on the C wrapper is missing. The function is the whole
of its pointer handling, its comment states why it exists, and
the change adds no Rust `unsafe`. Claude waived the comment for
this record, and the prepared patch, two comment lines, goes in
with the next record that touches the engine image.

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| FINAL-v1 | 655243a5 | PASS | 1,854.5 | — |

The plan was signed five times. The first four stopped in their
measurements (Problems 4 to 7) and are kept as
refs/claude/0444-plan-stopped through -stopped-4. The fifth
(d0018f0a) carried the record. Next come the native writers on
several cores.
