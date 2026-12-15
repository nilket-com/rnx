# Implementation plan 0448: Exact-length array iterators fuse f64 map chains into one pass

Plan:
plans/adr/0448_exact_length_array_iterators_fuse_f64_map_chains_into_one_pass.md.

## Steps

1. Baseline. On the published base 41245327, build the installed
   runner fresh on nano, pin its SHA-256 before any timed run
   and copy it byte for byte to optiplex. Size pass counts on
   the base from measured process durations. Freeze the
   comparison of Decision 8 by hash in an rnx-bench follower:
   the programs for every scored block and sample in today's
   form and in the iterator form, their inputs and expected
   checksums with the independent reference for the compound
   sum, the CPU sets, the pass counts, the session partition
   with each session's budget of at most 45 minutes, the seeded
   pair schedule and the interleaved order within each round,
   the slope and decision rule, the drift check, the launch
   wrapper with its timeout and instruction ceiling, the
   per-role drift and split reports, the samples, the witness
   and the acceptance rules. Before the A/A, run the wrapper's
   preflight on the base and on planted cases, the planted
   replay and the fail-closed plants; then run the A/A on idle
   optiplex, and stop if any fails.
2. Design note before any engine edit, for review. It covers the
   library type, its functions and errors (Decision 1); the
   input handles and the borrow a terminal holds (Decision 2);
   the chunked order of `sum` and how the library and every
   fused path share it (Decision 3); recognition and guards, the
   eligibility limits, the checked fused pass and how the path
   choice stays identical with native code off and on (Decision
   4); the generated pass, its lanes, tail and division, and how
   it plugs into ADR 0444's dispatch and ADR 0445's lease
   without changing their rules (Decision 5); the order of
   checks, charges, cancellation and failure handling (Decision
   6); how checked lowering refuses every other chain without
   changing any other type's method dispatch (Decision 7); which
   pinned functions and fixed-route rows are expected to change;
   and how the witness observes the route and the participants
   without entering the timed processes.
3. The library path, implemented first in the stock VM with
   checked lowering refusing every `ArrayIter` chain, with
   Controls 3 to 5 on it, for review. It is the oracle of every
   later control; `x.sum()` and `x.dot(y)` on the base are the
   oracle of the identities.
4. Controls 2 and 6 to 8, frozen before the fused driver
   changes, with expected outcomes from the reviewed library
   path and, for faults and new paths, from the decisions and
   the design note.
5. Feasibility: Controls 2 to 8 on a prototype of the fused
   paths, then one run of each frozen session on idle optiplex
   with a runner built on nano from the prototype commit,
   stopping on the first failure of Decision 8.
6. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code, the Miri control, the
   gap_hunt lowering tests and both stack-boundary tests,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the iterator terminal tests, the ADR 0444 reduction and
   embedding tests, the ADR 0445 writer tests, the ADR 0446 and
   0447 count tests, a `no_std` build and the standalone xtask
   native suite, and verify the source inventory against the
   base. Add no Python file to rnx. Commit the complete
   candidate unsigned, including its controls. Run the
   fixed-route gate on nano, then, after the gate passes, the
   corpus in both modes, and one run of each frozen session of
   the comparison on idle optiplex with the installed runner
   built on nano from that commit, stopping on the first
   failure; record the source commit and runner SHA-256 with
   both receipts, and hand in that commit with the command and
   result of every pre-hand-off check. A replacement unsigned
   candidate requires fresh scores.
7. Review, signing, one complete final on nano, Results.

## Results

Outcome: accepted. `Array.iter()` now gives an exact-length
iterator over a packed `f64` array, with `zip`, `map`, `sum` and
`collect` as Decisions 1 to 3 define them. A file-local chain on
a proven array in the checked engine now runs as one fused pass,
with no callback and no intermediate array; with native code on
Linux x86-64, a nonempty input, all-`f64` captures and a loaded
kernel, that pass is generated `F64X2` code. Every sum, on every
path, adds in ADR 0444's chunk order, so the identity and dot
forms give the same bits as `x.sum()` and `x.dot(y)`, NaNs
aside. With generated code, sums from 1,048,576 rows are
eligible for ADR 0444's parallel groups and collects from
1,000,000 rows for ADR 0445's writer tiles, subject to fuel,
Store room and free helpers. Checked lowering refuses every
other chain before execution, and the stock VM runs every chain
through the library path. The candidate follows the design note
accepted by both reviewers (DESIGN.md e13a13cb):
- Library (`modules/num/array/iterator.rs`). `ArrayIter` holds
  shared handles to its inputs and a list of stages, has no
  `Iterator` protocol, and each method consumes it. Edits to an
  input stay visible until the terminal, which holds read
  borrows of both inputs through every stage call, so a stage
  that writes an input gets the access error. Each row calls the
  stages in order; the first stage of a zipped chain receives
  one tuple. Errors carry fixed texts, tested verbatim.
- Recognition (`lower/array_iter.rs`, `array_iter.rs`). Checked
  lowering admits a chain only when its root and any `zip`
  operand are proven file-local arrays, including a collected
  result, with up to four stages whose closures are literals
  using parameters, `f64` literals, captured locals, negation
  and `+`, `-`, `*`, `/`, at most 32 operations and eight
  captured bindings. It emits a guard call at each `iter()` and
  `zip`, so errors keep the library's order, then one terminal
  call whose `Site` is validated when the code is sealed. Any
  other use of the new methods is refused before execution, and
  `receiver_domain.rs` keeps `ArrayIter` out of checked values
  while script-defined methods of the same names keep their
  dispatch. The sliced engine refuses iterator sites up front.
- Checked pass (`heap/packed_array.rs`). With all-`f64`
  captures, `iter_run` uses a loaded kernel, or else evaluates
  each row from the site in the same eight-lane chunk order.
  Other captures run each row through the checked arithmetic of
  `execute::binary`, with its errors and locations. A sequential
  pass debits fuel per 4,096-row chunk; a parallel pass needs
  full fuel and debits the rows once after success. A collect
  claims Store room, checks the first chunk's fuel, reserves its
  array and publishes it only after every row is written.
- Generated pass (`experimental_native/iterator.rs`,
  `iterator/proof.rs`, `boundary.rs`, `region/cache.rs`). One
  Cranelift function per site with a fixed signature (inputs,
  rows, capture frame, output) returns the rows it completed. A
  one-input sum runs 32-row groups and a zipped sum 16-row
  groups into four `F64X2` accumulators, with an eight-row, pair
  and scalar tail; a collect runs 8-row groups with a pair and
  scalar tail. Loop-invariant guard arithmetic is computed at
  entry. Loads use a guarded index: when the rows are fewer than
  one group, the bases switch to padded capture cells and a
  collect's stores to a 64-byte stack scratch, and a
  mispredicted back edge resets the index to the start of the
  real buffer. `proof::check` compares the SSA graph before and
  after optimization with the rows the site requires. Kernels
  are built under the region cache's existing limits, keyed by
  function and position, and run only through a typed entry
  whose lifetime is bound to the loaded module.
- Shared code. `packed_array/reduce.rs` exports the lane finish
  and the chunk tree used by every path; ADR 0445's writer
  schedule is generic over its destination element; the listing
  audit allows packed `f64` division in iterator kernels only.

The comparison of Decision 8 ran on idle optiplex in the
rnx-bench follower frozen by manifest c3f7fbc9 (on rnx-bench
3b35701; committed with this record): the wall-time slope per
row between k and 4k passes, 24 rounds per block in seeded
reversed pairs, three processes per cell, native code on in
every process, through ADR 0446's launch wrapper. The A/A runs
today's form in both roles; the prototype and candidate sessions
compare two programs on one installed runner, today's form in
the base role and the iterator form in the comparison role.
Passes per process kept the sized values: k = 1,024 (sum) and
640 (dot) at 1,000,000 rows, 10 and 6 on CPU 4 and 28 and 14 on
CPUs 0–15 at 100,000,000 rows, 14 for the compound sum and 1 for
each collect. The A/A used the base runner built on nano from
41245327 (b8c3f82e), the prototype session the runner from
e8345950 (712f3be3) and the candidate session the runner from
b2651da1 (dd77c4d5), whose tree is the signed commit's. Every
process printed its expected checksum.

| Block | Limit | A/A median | Prototype median | Candidate median | Pair votes (need) | Drift (cap) | Today → iterator ns per row |
|---|---:|---:|---:|---:|---:|---:|---:|
| Sum, 1,000,000, CPU 4 | 1.15 | 0.999 | 1.017 | 1.014 | 12/12 (10) | 0.15% (2%) | 0.087 → 0.088 |
| Sum, 100,000,000, CPU 4 | 1.05 | 1.000 | 1.030 | 1.030 | 12/12 (10) | 0.26% (2%) | 0.329 → 0.339 |
| Sum, 100,000,000, CPUs 0–15 | 1.05 | 1.000 | 1.005 | 1.006 | 12/12 (10) | 0.00% (2%) | 0.117 → 0.117 |
| Dot, 1,000,000, CPU 4 | 1.15 | 1.003 | 1.004 | 0.990 | 12/12 (10) | 0.74% (2%) | 0.198 → 0.196 |
| Dot, 100,000,000, CPU 4 | 1.05 | 0.999 | 1.005 | 1.003 | 12/12 (10) | 0.02% (2%) | 0.517 → 0.519 |
| Dot, 100,000,000, CPUs 0–15 | 1.05 | 0.999 | 1.001 | 1.001 | 12/12 (10) | 0.12% (2%) | 0.235 → 0.235 |
| Collect, 100,000,000, CPU 4 | 1.00 | 1.000 | 0.753 | 0.753 | 12/12 (10) | 0.04% (2%) | 1.617 → 1.217 |
| Collect, 100,000,000, CPUs 0–15 | 1.00 | 0.999 | 0.834 | 0.830 | 12/12 (10) | 0.25% (2%) | 1.145 → 0.952 |
| Compound sum, 100,000,000, CPUs 0–15 | 1.10 | — | 0.995 | 0.995 | 12/12 (10) | 0.11% (2%) | 0.235 → 0.233 |

Sum rows compare `x.iter().sum()` with `x.sum()`; dot rows
`x.iter().zip(y.iter()).map(|(a, b)| a * b).sum()` with
`x.dot(y)`; collect rows
`x.iter().zip(y.iter()).map(|(a, b)| a * b + a).collect()` with
`Array::filled(n, 0.0)` and ADR 0445's fused `while` writer; the
compound row
`x.iter().zip(y.iter()).map(|(a, b)| a * b + 0.5 * a - b).sum()`
with `x.dot(y)`. The compound sum has no A/A of its own: its
reference is the program of the dot block on CPUs 0–15 at the
same inputs and pass count. The last column holds the median
slopes of each role. The scored candidate medians of the
reductions are within 3% of today's form, the four-operation
compound sum costs what `x.dot(y)` costs at memory bandwidth,
and a collect, which skips the fill pass, takes 0.753 of the
time on one CPU and 0.830 on all CPUs. The witness, built apart
from the timed runners, saw in every scored block one terminal
entry over all n rows, the iterator form on the generated route
and today's form on its reduction or writer, one active
participant on CPU 4 and eight on CPUs 0–15, and outputs equal
to a run with native code off.

Unscored descriptive samples in the candidate session (one
reversed pair each): the collect at 1,000,000 rows on CPU 4,
0.636; at 65,536 rows on CPU 4, the identity sum 1.069, the dot
0.941 (round ratios 1.020 and 0.861) and the compound sum
against `x.dot(y)` 1.324; and the compound sum against the
ordered `while` loop of the same expression on CPUs 0–15 at
100,000,000 rows, 0.143: the loop must add in source order,
while the fused sum uses ADR 0444's chunk order on all CPUs. The
split rule found one descriptive split, in today's role at 4,096
passes of the 1,000,000-row sum (68 and 4 of 72 processes); no
sample was filtered.

Feasibility, in the impl plan's order:
- Step 1. The base runner was built clean on nano and copied
  byte for byte to optiplex. The wrapper preflight, the planted
  replay and the fail-closed plants passed (plants.log 771823cb,
  opt-plants.log 8df4ba36), sizing used the base only
  (size.jsonl 70ed079d), and the A/A (RESULT 0ae9aadd, 1,568.2
  s) passed every bound: medians in the table, every vote 12 of
  12 in both directions, drift at most 0.35%, and no split.
- Steps 2 to 4. DESIGN.md was accepted by both reviewers. The
  library path (tree acc85749) passed Controls 3 to 5 in the
  stock VM, and the Step 4 freeze (STEP4.md 7adfbda1) recorded
  630 stock outputs and the Decision 6 fuel table before any
  fused driver change.
- Step 5, prototype 7ca380a6. Controls 2 to 8 passed. The first
  scored block, the sum at 1,000,000 rows on CPU 4, gave 1.267
  against 1.15 with 0 of 12 votes, and the session stopped
  (RESULT 8701d491). Its loop spent 22 instructions per eight
  rows, repeating invariant guard work. The user chose to fix
  the loop in a new prototype.
- Prototype 5e3d43d3 moved that work to entry: instructions per
  row fell from 2.78 to 1.78, but cycles only from 0.550 to
  0.538 against 0.437 for `x.sum()`, and the block stopped at
  1.234 with 0 of 12 votes (RESULT 5fea6147). The user chose to
  profile first. An untimed perf profile on optiplex CPU 4
  placed the gap inside the vector loop, with more loads waiting
  for data (stalls with an L2 miss outstanding rose from 0.044
  to 0.083 cycles per row), and proposed one guarded address
  group per 32 rows.
- Prototype d553aec6, with 32-row groups, passed the three sums
  and the 1,000,000-row dot (1.016, 1.029, 1.006 and 0.933, each
  12 of 12) and stopped at the 100,000,000-row dot on CPU 4,
  1.075 against 1.05 with 0 of 12 votes (RESULT 686aeb62). The
  user chose to profile that block and then build a fourth
  prototype. The profile showed fewer L1 data misses in flight
  (5.06 against 7.88) and more stalls with an L3 miss
  outstanding; a standalone assembly probe ran 16-row groups
  6.0% faster than 32-row groups at 100,000,000 rows, so zipped
  sums moved to 16-row groups.
- Prototype e8345950 passed all nine blocks with 12 of 12 votes
  (RESULT 8dce1a96, 1,852.3 s). The 1,000,000-row sum had a
  geometric half drift of 3.02%, above the 2% cap, and passed
  through ADR 0446's frozen cross-ratio exception: the slowest
  iterator slope over the fastest slope of today's form, 1.123,
  was under the 1.15 limit. Its per-role drifts were 0.08% and
  0.05%, with two descriptive splits in today's role at 1,024
  and 4,096 passes. No prototype score was carried forward.

Each stop was reported with its receipts and never rerun, and
each next prototype began only after the user's decision. The
first profile of the second prototype is excluded: it measured
the checked pass, because perf sets `PERF_BUILDID_DIR` in its
child and the region cache then disables native code, although
`--debug-engine` still reported native code as requested; the
kept profiles clear the variable inside perf.

The candidate:
- 06fb663f passed Step 6 (gate, corpus and all nine blocks) and
  was superseded in review. Three controls were ignored tests,
  and two of them read data from outside git: the stock outputs
  and the fuel table. bda0b3a5 changed test code only: the
  outputs and the table are regenerated in memory by Rust test
  code, `iterator_matrix` asserts three of the Step 4 digests
  and `iterator_all_cuts` the fourth before comparing, and all
  three tests run in the default suite (`iterator_matrix` 70.03
  s, `threshold_identities` 1.40 s, `iterator_all_cuts` 0.01 s).
- Claude and Codex agreed that scores carry forward to a
  test-only amendment only if its engine library and file helper
  are byte-identical and its runner is byte-identical after the
  revision stamp is replaced. bda0b3a5 failed that check (the
  runner was 24 bytes shorter: 26 LLVM symbol suffixes in
  `.strtab`, a subtree identifier in `.rodata` and the build
  ID), so it was scored afresh and passed. It was signed as
  047ea427.
- FINAL-v1 on 047ea427 failed in its final-controls stage on two
  defects of the final tool, not of this record: a scheduling
  test could see a token returned before the stage under test
  was evaluated, and the storage sampler stopped on a permission
  error from `/proc`. FINAL-v1 recorded no process identifier or
  state; Codex reproduced the same error on children that were
  exiting, which is consistent with the incident but not proven
  for that process. The user chose to fold both fixes into this
  record. In `tools/final`, the test waits on explicit phases
  instead of sleeping for a fixed interval, keeping its existing
  timeout and asserting that none fired, and the sampler holds
  the process directory open across both reads and accepts a
  permission error only from a task marked as exiting, besides
  zombie and vanished tasks; each fix has a test that fails on
  the old code. The candidate b2651da1 failed the same parity
  check (its runner was 24 bytes longer: `.strtab` grew by 26
  bytes, two absorbed by alignment, with a new build ID and
  symbol table), so the gate, the corpus and the candidate
  session in this section are fresh scores of b2651da1. In both
  rebuilds, replacing the revision alone could not match,
  because LLVM's symbol suffixes also changed.
- FINAL-v2 on bac1d2a6 failed in its final-controls stage on a
  different scheduling test, unchanged by this record, that
  passed in FINAL-v1 and in the earlier finals checked: it
  assumes that a stage sleeping 0.1 s ends before one sleeping
  1.0 s. Under the final's load the controller processed the
  longer stage's success before the shorter stage's failure and
  admitted a third stage with the freed token, as designed. It
  records a failure in the same step that returns the failed
  stage's tokens, then admits no further stages. Of 113 stages,
  18 never started, and package-hegel, already admitted, was
  canceled before its run phase. The user approved one exception
  to the rule against a second final on an unchanged commit:
  FINAL-v3 ran on bac1d2a6, and the next fix record replaces
  this test's sleeps, and those of a sibling test, with explicit
  phases.

The gate, on nano, for b2651da1: all 32 per-record rows and all
32 cumulative rows passed. Three pinned functions changed, as
confirmed in writing before scoring: `Executor::intrinsic`
(6855a08a to 0930f1c8) and `Executor::invoke_args` (e2062e87 to
88b13466) dispatch the iterator calls, and `binary` (9b7f3ec9 to
85bba9cb) changed only in visibility. With native code off, W
and T moved by +1 on fib, loops and numeric_calls and W by +1 on
both `Vec` programs; both moved +22 at size 1 and +106 at size 5
on shared_rows and +19 and +91 on awfy_permute, and W moved +27
and +131 on awfy_sieve. T also moved on awfy_sieve (+98,
+3,990), vec_iter_i64 (−197, −3,728) and vec_iter_bool (+429,
+3,924). With native code on, each program's setup delta was the
same at both sizes; the changes include the listing audit's new
scan, the region cache's build and libc allocation (shared_rows
−82); on fib, W and T moved by +21,152 and +21,628 in total at
both sizes. Execution changed on shared_rows (+23 and +107,
mostly in `binary`), on awfy_sieve and awfy_permute in
invocation closures and call certificates, with additional libc
changes, and on the two `Vec` programs in libc allocation
(`attribution.json`, `deltas.log`). No gate program uses
`Array.iter`. The deltas were identical to those of bda0b3a5.
The corpus passed all 118 cases with native code off and all 118
with it on.

Controls:
- Control 1. Above.
- Control 2. `iterator_matrix` regenerates the stock VM's
  results for ten chains (identity, one map with a capture, dot,
  `zip(y)`, the same array twice, the compound sum, two, three
  and four stages, and four stages at the limits of 32
  operations and eight captures) at 39 lengths: 0, 1, 2, 7, 8
  and 9, and one below, at and one above nine sizes from 1,024
  to 262,144 and both thresholds, 1,000,000 and 1,048,576. Every
  length uses a finite pattern with cancellation, signed zeros
  and a subnormal; lengths up to 4,097 also use a pattern of
  infinities, NaNs with payloads and subnormals in both inputs,
  and one whose first input is all negative zeros, for 630 rows.
  It asserts the Step 4 digests first. For each row it calls the
  checked terminal with no kernel, with the generated kernel
  and, from 4,095 to 262,145 rows, with forced participant
  counts from 1 to 8, and compares every sum bit and every
  collected element (NaNs canonical, except raw bits for the
  identity copy), the fuel charged, the active participants
  under forced counts, returned helper slots, unchanged inputs
  and live Store entries. `iterator_alignment` runs the
  generated zipped product sum and collect at 23 lengths from 1
  to 4,097 on three patterns, with each input and the output at
  four consecutive 8-byte offsets, against a per-lane reference
  with sentinels around the output.
- Control 3. `identities_and_copy` (0 to 16,385 rows) and
  `threshold_identities` (999,999 to 1,048,577) compare
  `x.iter().sum()` with `x.sum()` and the dot form with
  `x.dot(y)` in the stock VM on a finite input at those lengths
  and on fixed inputs of nine negative zeros and four
  exceptional values, also against the independent recursive
  reduction when the execution feature is built, and check that
  `x.iter().collect()` copies raw bits into an independent
  array.
- Control 4. `errors_and_precedence` tests the error constants
  verbatim; it, `extra_guards` and the route tables run each
  chain in the stock VM, checking its result or an error
  containing the expected text, and a trace of effects; admitted
  chains also run in the checked engine with native code off and
  on, with the same result and trace, and every other chain must
  be refused by checked lowering. The admitted guard cases cover
  `i64` and `bool` receivers, unequal lengths, a different `zip`
  element type, an invalid left receiver whose `zip` operand has
  an effect that never runs, a valid one whose operand runs
  once, and captured integers, which fail at the first row or at
  the operator at run time and on an empty input call no stage.
  The refused shapes include a second `zip`, `zip` after a
  stage, a mapped or zipped operand, a bare pair terminal also
  at length zero, a stage returning an integer literal, a
  consumed iterator used again and a stage that writes an input.
  One frozen guard chain ends in a bare `.collect()` returned
  from `main`: the stock assertion keeps it, checked lowering
  must refuse it, and the checked run appends `.len()` so the
  result stays private (Step 5 control scope, agreed in review).
  `unrelated_methods_keep_their_dispatch` runs a `Vec` chain and
  a user type with `iter`, `map` and `sum` in the stock VM and
  both checked modes.
- Control 5. `handles_effects_and_escaping_chains` and
  `direct_and_nested_calls` run admitted chains, among them the
  same array twice and an empty input whose stage returns a
  captured integer, in the stock VM and both checked modes.
  Edits between building an iterator and its terminal, an
  iterator passed to a function and finished later, iterators
  returned from `main`, a whole-pair binding, a reassigned
  capture, a stage that calls a function, five stages, 33
  operations, nine captures, and effects seen once per row in
  row order each give the stock VM's result and are refused by
  checked lowering.
- Control 6. `iterator_work` runs the identity sum and collect
  through the executor from 0 to 1,048,577 rows with native code
  off and on, with fuel cut at 0, 1, 4,095, 4,096, 4,097, n − 1
  and n (cuts above n skipped), cancellation at the entry charge
  and the next one, and an allocation failure for the collect.
  Fuel exhaustion stops at the terminal's location, every case
  leaves the expected remaining fuel and an empty Store, and a
  later full run charges what the first did. `iterator_all_cuts`
  replays the frozen Decision 6 table (c84b8bf9), including
  Store entry and byte refusals, through a model that calls the
  production chunk debit; `iterator_empty_collect_admission`
  refuses an empty collect one entry or one byte short in both
  modes and releases everything. `iterator_workers` forces 1 to
  8 participants at 262,145 rows with one or all spawns failing
  and caller, helper and joint panics: the result and remaining
  fuel do not change with the participant count, a panic gives
  the terminal's fixed message, and every helper slot returns.
  `iterator_malformed` plants a short row count from the
  generated entry and three writer coverage faults; each gives a
  panic error, keeps more than 490,000 of 500,000 fuel, so the
  rows were not debited in full, leaves the Store empty and is
  followed by a successful run. `iterator_dynamic` covers a
  string capture, and `iterator_forced_refusal` a kernel refused
  by the code limit, which completes in checked code.
- Control 7. `iterator_denials` runs a sum and a collect at
  1,048,577 rows with the embedder limit at 1 (an inner limit of
  8 does not raise it) and while a concurrent ADR 0444 reduction
  holds every helper slot, and, in a process allowed one CPU, a
  third time; Codex ran it pinned to CPU 4 (`one.log`). Each run
  had one active participant. Elsewhere the one-CPU case is
  skipped.
- Control 8. The twenty kernels of the ten frozen chains (each
  chain's sum and collect) were captured and audited: every main
  and remainder loop is free of stack references, and the dot
  sum spends 20 instructions per eight rows, the identity sum 10
  and the four-stage collect 42. The capture run, enabled by
  `CAPTURE_448`, also plants an indirect call in the main loop
  body, a stack store and reload, a tail guard one row too far
  and, for sums, a store of the wrong lane, and `proof::check`
  rejects each. The engine library is byte-identical between
  06fb663f and b2651da1, so these listings are the candidate's.
  Miri ran the library path (`iterator_miri_0448`), the mapped
  reduction scheduler with substitute bounds, a denied lease,
  failed spawns and unwinding, and the writer schedule over
  uninitialized output with failed spawns and unwinding.
- Control 9. Every existing iterator, reduction, writer, count,
  selection and embedding control kept its outcome; the
  published prefix captures, checked with ADR 0447's capture
  probe added to the test module for that run, are
  byte-identical; a `no_std` build passed; and the standalone
  xtask counts move from 2,381 to 2,402 native, 2,063 to 2,073
  execution-serde and 641 to 649 legacy tests.

Before hand-in Codex also ran the quality and scoped stages, fmt
and rune-clippy, the library tests of the changed code, the
gap_hunt lowering tests and both stack-boundary tests, preflight
on the signed plan with the candidate tree, the packed_array
root integration test, the ADR 0444, 0445, 0446 and 0447 tests,
and the source inventory against the base.

Notes carried forward. A complete final now runs on nano. Its
unit is given the signing agent's socket because test fixtures
that commit inherit the host's signing setting; making fixtures
disable signing is still the real fix. In both rebuilds here,
LLVM's symbol suffixes changed with the revision, so a
revision-normalized comparison could not carry scores forward;
build stamping needs its own record. Profiles under perf must
clear `PERF_BUILDID_DIR` in the child, and `--debug-engine`
should say when native code is disabled. Escaping `ArrayIter`
values and chains outside Decision 4 run only in the stock VM;
`Vec` and unrelated methods keep their existing paths.

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| FINAL-v1 | 047ea427 | FAIL | 3,232.9 | final-controls: scheduling test race; storage sampler permission error (reproduced during child exit) |
| FINAL-v2 | bac1d2a6 | FAIL | 3,306.2 | final-controls: scheduling test assumed a 0.1 s stage ends before a 1.0 s stage; 18 stages never started |
| FINAL-v3 | bac1d2a6 | PASS | 3,454.4 | — |

The plan was signed once (27a8445d), after four unsigned review
rounds. The impl was signed twice: 047ea427, superseded after
FINAL-v1, and bac1d2a6.
