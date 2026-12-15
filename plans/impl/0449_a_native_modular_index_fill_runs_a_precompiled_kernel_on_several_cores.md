# Implementation plan 0449: A native modular index fill runs a precompiled kernel on several cores

Plan:
plans/adr/0449_a_native_modular_index_fill_runs_a_precompiled_kernel_on_several_cores.md.

## Steps

1. Baseline. On the published base 7600dcd2, build the installed
   runner fresh on nano, pin its SHA-256 before any timed run
   and copy it byte for byte to optiplex. Size pass counts on
   the base from measured process durations. Freeze the
   comparison of Decision 9 by hash in an rnx-bench follower:
   the fill programs for every scored block and sample, their
   inputs and expected checksums with the independent evaluation
   of the formulas, the CPU sets, the pass counts with the wall
   time a role at each limit adds, the session partition with
   each session's budget of at most 45 minutes, the seeded pair
   schedule and the interleaved order within each round, the
   slope and decision rule, the drift check, the launch wrapper
   with its timeout and instruction ceiling, the throttle
   counter records, the per-role drift and split reports, the
   samples with the C reference, the witness and the acceptance
   rules. Before the A/A, run the wrapper's preflight on the
   base and on planted cases, the planted replay and the
   fail-closed plants; then run the A/A on idle optiplex, and
   stop if any fails.
2. Design note before any engine edit, for review. It covers
   recognition of the family and the fields the sealed proof
   records (Decision 2); the guards, where each is checked and
   why a passing guard makes every residue exact (Decision 3);
   the kernel in both variants, the residue computation from a
   job's first row, alignment and tails, how `+ B`, `- B` and an
   absent S or B keep today's results under Decision 4's rule
   including signed zeros, direct stores below 65,536 rows,
   detection and the forced portable mode (Decision 4); the
   participants, job size, split and lease, and the bounds on
   helpers and scratch (Decision 5); the fuel and cancellation
   preconditions and the source of every cell of the final state
   (Decision 6); failure handling (Decision 7); the audit, its
   independently reviewed prototype reference and the functions
   it covers, which pinned functions and fixed-route rows are
   expected to change (Decision 8); and how the witness observes
   the kernel, its variant and the participants without entering
   the timed processes.
3. Controls 2 to 8, frozen before the driver changes: expected
   outcomes from the base's sequential route with native code
   off and on, and, for the new paths (one participant, forced
   portable mode, injected failures, the audit and the Miri
   control), from the decisions and the design note.
4. Feasibility: Controls 2 to 8 on a prototype, then one run of
   each frozen session on idle optiplex with a runner built on
   nano from the prototype commit, stopping on the first failure
   of Decision 9.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the AVX2 variant and
   in forced portable mode, the Miri control, the
   protected-shape audit, the gap_hunt lowering tests and both
   stack-boundary tests, preflight on the signed plan with the
   candidate changes in the worktree, the targeted packed_array
   root integration test, the index fill tests, the ADR 0444
   reduction and embedding tests, the ADR 0445 writer tests, the
   ADR 0446 and 0447 count tests, the ADR 0448 iterator tests, a
   `no_std` build and the standalone xtask native suite, and
   verify the source inventory against the base. Add no Python
   file to rnx. Commit the complete candidate unsigned,
   including its controls. Run the fixed-route gate on nano,
   then, after the gate passes, the corpus in both modes, and
   one run of each frozen session of the comparison on idle
   optiplex with the installed runner built on nano from that
   commit, stopping on the first failure; record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit with the command and result of every pre-hand-off
   check. A replacement unsigned candidate requires fresh
   scores.
6. Review, signing, one complete final on nano, Results.

## Results

Outcome: accepted. In the checked engine with native code on
Linux x86-64, a loop that today's native fill route admits and
whose one or two stores have the form
`d[i] = ((i * A % M) as f64) * S - B` of Decision 2 now writes
its rows with a precompiled kernel when every guard of Decision
3 passes. From 1,000,000 rows the caller and up to seven helpers
each take 16,384-row jobs. Every stored value, the index, the
final header flag, every scalar the loop writes, the masks, the
remaining fuel and every reported result equal those of today's
sequential route under Decision 4's rule. Every other loop, and
every loop whose guards miss, keeps its current code. A loop
bounded by `x.len()` or by an argument is not admitted by
today's fill route and stays outside this record. The candidate
follows the design note accepted by both reviewers (DESIGN.md
fb430291) with the sequential pair amendment of Step 4
(94cfd163):
- Recognition (`fill_kernel/proof.rs`). When the region cache
  loads a region with a fill, `prove` checks the generated
  function statically: one or two stores, A a positive `i64`
  literal, or 1 when the index stands alone, M a power-of-two
  literal in [1, 2^31], S and B `f64` literals or loop-invariant
  `f64` locals read from unmodified entry slots, and each
  store's arithmetic consumed once from operand spans inside the
  store's own expression, which rejects binding the stored value
  or any intermediate to a local inside the loop body. The
  sealed proof is kept on the loaded `NativeRegion`.
- Admission (`commit/fill.rs`, `commit/fill/modular.rs`). The
  existing Fill entry runs its common checks first, including
  `Store::fill_packed_f64` on every destination and the capacity
  floor, so their refusals are unchanged. The new path then
  requires that A × (n − 1) fits in `i64` for each store, that S
  and B hold `f64` values and that the initial fuel F is at
  least (D + 1)n + 1 for D stores. Below 65,536 rows it reserves
  the original staging scratch and releases it before any row is
  written. A miss runs today's route on the original inputs.
- Final state. Before any lease, job or helper, one private call
  of the generated Fill at row n − 1 on one-element sinks,
  offered F − (D + 1)(n − 1) fuel, reconstructs the final scalar
  frame. Its status, exit, program counter, masks, progress
  cells, index, condition and remaining fuel must all match the
  sealed exit; otherwise, or on a panic, the invocation ends as
  a malformed final exit with no row written.
- Kernel (`boundary/fill_kernel.rs`). Once per invocation the
  caller selects a kernel from the process's cached AVX2
  detection, and only `select` can build an AVX2 `Kernel`. The
  AVX2 variant seeds four lanes with the low 32 bits of (row +
  lane) × A, masks with M − 1, converts with `vcvtdq2pd`,
  multiplies by S, subtracts B and stores four doubles
  unaligned, advancing the lanes by 4A in wrapping arithmetic; a
  tail of at most three rows uses the scalar formula at its
  global row. The two-destination variant fills all of a job's
  `x` rows, tail included, and then all of its `y` rows from the
  same global row. The portable variant uses no AVX and is the
  fallback on machines without AVX2. The arithmetic is a fixed
  multiply and then a subtract, never fused, under three
  normalizations: an absent S multiplies by 1.0, an absent B
  subtracts +0.0, and `+ B` subtracts B with its sign bit
  flipped, so non-NaN results, signed zeros included, are
  bit-identical to today's route, and NaN results match by class
  (ADR 0431 Decision 2).
- Jobs (`commit/writers/schedule.rs`,
  `packed_array/reduce/parallel.rs`). ADR 0445's job scheduler
  became generic over the job's payload, so one job owns both
  destinations' rows. Below 1,000,000 rows the caller runs every
  job alone; otherwise it takes ADR 0445's lease, sharing the
  seven helper slots with reductions, writers and counts. A
  failed job, an unwinding helper or a mismatched completion
  ends the invocation as a terminal failure under ADR 0445
  Decision 7, reporting the lowest failed job interval with the
  original checkpoint fuel; after all jobs, the exit is
  validated and published as before.
- Audit (`tools/column/simd_shape.py`). Six non-inlined fill
  functions are captured and compared in full against the
  reviewed reference: `select`, `dispatch`, both portable
  variants and both AVX2 variants. The AVX2 one-destination
  function must contain one packed loop and the two-destination
  function two distinct, non-overlapping packed loops, each with
  its own mask, conversion, lane advance, multiply, subtract and
  store; contraction is rejected everywhere and AVX in the
  portable functions and `dispatch`.

The comparison of Decision 9 ran on idle optiplex in the
rnx-bench follower frozen by manifest 2b78ffef (rnx-bench
e091e6b5 on 8715c67, committed with this record; measured as the
unsigned fa566a5e, which has the same tree): the wall-time slope
per row between k and 4k passes, 24 rounds per block in seeded
reversed pairs with interleaved cells, three processes per cell,
through ADR 0446's launch wrapper. Each program fills its arrays
once per pass and folds one varying row of each destination into
a checksum; the `x`-only form uses M = 64 and the pair form `x`
with M = 8 and `y` with M = 32. Passes per process: k = 12 for
`x` and 8 for the pair at 10,000,000 rows, 2 and 1 at
100,000,000 rows. Every session used the base runner built clean
on nano from 7600dcd2 (4b89d8f5): against itself in the A/A,
against the prototype runners from a5c6a274 (45c5a667) and
f217e919 (c753f9f0), and against the candidate runner from
13cae06c (198144c6), whose tree is the signed commit's. Every
process printed its expected checksum and no throttle counter
increased.

| Block | Limit | A/A median | Interleaved prototype | Sequential prototype | Candidate median | Candidate votes (need) | Drift (cap) | Base → candidate ns per row | C |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `x`, 10,000,000, CPU 4 | 0.40 | 1.000 | 0.240 | 0.240 | 0.245 | 12/12 (10) | 0.09% (2%) | 1.773 → 0.433 | 0.437 |
| `x`, 100,000,000, CPU 4 | 0.40 | 1.000 | 0.268 | 0.270 | 0.269 | 12/12 (10) | 0.02% (2%) | 1.774 → 0.478 | 0.489 |
| Pair, 10,000,000, CPU 4 | 0.40 | 1.001 | 0.257 | 0.290 | 0.292 | 12/12 (10) | 0.01% (2%) | 3.013 → 0.881 | 0.694 |
| Pair, 100,000,000, CPU 4 | 0.40 | 1.001 | 0.267 | 0.307 | 0.306 | 12/12 (10) | 0.19% (2%) | 3.014 → 0.923 | 0.710 |
| `x`, 10,000,000, CPUs 0–15 | 0.15 | 1.000 | 0.083 | 0.083 | 0.083 | 12/12 (10) | 0.04% (2%) | 1.773 → 0.148 | 0.142 |
| `x`, 100,000,000, CPUs 0–15 | 0.15 | 1.000 | 0.092 | 0.092 | 0.092 | 12/12 (10) | 0.19% (2%) | 1.774 → 0.163 | 0.161 |
| Pair, 10,000,000, CPUs 0–15 | 0.15 | 1.000 | 0.140 | 0.105 | 0.105 | 12/12 (10) | 0.02% (2%) | 3.018 → 0.316 | 0.333 |
| Pair, 100,000,000, CPUs 0–15 | 0.15 | 1.001 | 0.161 | 0.108 | 0.108 | 12/12 (10) | 0.03% (2%) | 3.017 → 0.328 | 0.359 |

The prototype columns are the stopped interleaved session and
the passing sequential session of Step 4; only the candidate is
scored. The C column is the inventory's reference in ns per row,
one thread on CPU 4 and eight on CPUs 0–15, as context. Pair
rows count both stores of a row. On all CPUs the pair now runs
at 0.328 ns per row against 0.359 for C; on CPU 4 it runs at
0.923 against 0.710, slower than the interleaved prototype's
0.803: writing one destination after the other is slower on one
core and faster on eight. The witness, built apart from the
timed runners, saw in every scored block today's serial route on
the base and the kernel over every job on the candidate, AVX2
with one participant on CPU 4 and eight on CPUs 0–15, the caller
alone in forced portable mode, and checksums equal to a run with
native code off.

Unscored descriptive samples in the candidate session, one
reversed pair each, median ratios: `x` at 65,536 rows 0.094 on
CPU 4 and 0.096 on CPUs 0–15, at 1,000,000 rows 0.116 and 0.061;
the pair at 65,536 rows 0.113 and 0.103, at 1,000,000 rows 0.135
and 0.046. A fresh process for the 100,000,000-row pair took
162.7 ms with zero passes and 256.4 ms with one on CPU 4 (base
162.7 and 467.3), and 163.7 and 198.2 ms on CPUs 0–15 (base
163.4 and 467.5), as direct medians. The split rule found no
split; no sample was filtered.

Feasibility, in the impl plan's order:
- Step 1. The base runner was built clean on nano and copied
  byte for byte to optiplex. The wrapper preflight, the planted
  replay and the fail-closed plants passed, sizing used the base
  only, and the A/A (RESULT 8fbafe57, 1,809.2 s) passed every
  bound: medians in the table, every vote 12 of 12 in both
  directions, drift at most 0.183%, no throttle event.
- Steps 2 and 3. DESIGN.md e192ab51 was accepted by both
  reviewers, Claude's with two clarifications that Codex folded
  in as fb430291 and Gemini accepted again: a failure of the
  private call stops before any job, and a right-hand side bound
  inside the loop body is refused. Controls 2 to 8 were frozen
  test-only at 8071aaf8 before any driver change, with the
  expected outputs from the base's sequential route.
- Step 4, prototype a5c6a274. Controls 2 to 8 passed and the
  AVX2 capture (b1f48d64) was reviewed and approved as the
  reference. The first session stopped at its witness before any
  timed launch: the forced portable runs on CPUs 0–15 had eight
  participants, because the observer set the participant limit
  in the launcher process, which does not carry across exec into
  the installed runner. Decision 9 forbids rerunning a session
  that fails its witness; Claude and Codex agreed to bend that
  rule for this cause only: the limit moved into the observer's
  installed image, with no change to the timed runners, and one
  fresh witness and session ran with the same manifest, runners
  and checker. That witness passed. The session then stopped on
  the pair at 100,000,000 rows on CPUs 0–15, 0.161 against 0.15
  with 0 of 12 votes (RESULT 2785336b); the other seven blocks
  met their limits. Both stops were reported with their
  receipts, and the stopped timing session was not repeated.
- Diagnosis. One observer run on nano found both destinations of
  a 100,000,000-row fill starting 16 bytes past a 64-byte
  boundary; the arrays' addresses on optiplex were not measured.
  Unscored C runs on optiplex with eight workers at 100,000,000
  rows (stream/REPORT.md b2b191c0) reproduced the stop's timing,
  though they cannot show its hardware cause: interleaved pair
  stores took 0.359 ns per row from page-aligned arrays and
  0.485 at a 16-byte offset, while writing one destination and
  then the other within each job took 0.322 and 0.326. The user
  approved a design amendment and one further prototype session
  under the same limits.
- Amendment and prototype f217e919. DESIGN.md 94cfd163, accepted
  by both reviewers, keeps every decision and replaces only the
  AVX2 pair loop with two sequential one-destination loops per
  job; it adds a direct test of every pair of destination
  offsets {0, 8, 16, 24} modulo 32 and tails on both
  destinations, refusal of unequal lengths before any write, an
  unwind planted between the two destinations on the caller and
  on a helper, and a negative audit plant for the interleaved
  shape. Its capture (109436b1) matched b1f48d64 in five
  functions and was reviewed and approved by both reviewers. One
  fresh witness passed and the session passed all eight blocks
  with 12 of 12 votes (RESULT 1120a6a2); its medians are in the
  table.

The candidate 13cae06c differs from f217e919 in formatting,
documentation, test placement and lint edits in tests, in
restricting the unused `fill::enter` wrapper and its re-export
to test builds, and in the native suite's expected count (2,402
to 2,410). Before hand-off, format, strict Clippy, preflight on
the signed plan, the library tests of the changed code with the
AVX2 variant and in forced portable mode, the Miri control, the
audit, the gap_hunt and stack-boundary tests, the packed_array,
index fill, reduction, writer, count and iterator tests, the
`no_std` build and the standalone native suite passed, the
frozen oracle and listings matched in both modes, and the source
inventory showed no route change against the base. Twice a setup
step stopped before scoring: a listing export whose output
directory had not been created, after which only that test was
run again with the same binary, and the development runner's
disk admission, which refused 0.78 GiB short before any check
ran; Codex then reclaimed only its own Cargo targets. Both
recoveries were agreed between Claude and Codex.

The gate, on nano, for 13cae06c: all 32 per-record rows and all
32 cumulative rows passed, and all 40 pins (30 methods, 8
functions and 2 structs) were unchanged. With native code off
every row was unchanged. With native code on, each program's
change was the same at both sizes and all in setup, with
execution unchanged: W moved by +14 to +79, in
`region::cache::build` (+9 to +27), `NativeRegion::load` (0 to
+6), the push of a loaded region (0 to +38) and
`fill_kernel::proof::prove` (0 to +10), and T by −73 to +115,
adding libc's `__strncmp_avx2` and
`__memcpy_avx_unaligned_erms`, whose combined change ranged from
−102 on awfy_permute to +36. The corpus passed all 118 cases in
each mode. The one complete final on nano, FINAL-v1 on the
signed 8535428f, passed all 113 checks in 3,445.8 s.
