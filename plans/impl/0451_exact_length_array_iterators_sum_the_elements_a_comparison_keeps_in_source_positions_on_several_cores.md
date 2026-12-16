# Implementation plan 0451: Exact-length array iterators sum the elements a comparison keeps, in source positions, on several cores

Plan:
plans/adr/0451_exact_length_array_iterators_sum_the_elements_a_comparison_keeps_in_source_positions_on_several_cores.md.

## Steps

1. Baseline. On the published base a173bbe4, build the installed
   runner fresh on nano, pin its SHA-256 before any timed run
   and copy it byte for byte to optiplex. Size pass counts on
   the base from measured process durations. Freeze the
   comparison of Decision 9 by hash in an rnx-bench follower,
   signed before any score cites it: the base and `sum_if`
   programs, the sample programs and the DuckDB query, their
   inputs and expected checksums with the independent evaluation
   of the formulas, the CPU sets, the pass counts with the wall
   time a role at each limit adds, the session partition with
   each session's budget of at most 45 minutes, the seeded pair
   schedule and the interleaved order within each round, the
   slope and decision rule, the drift check, the launch wrapper
   with its timeouts and instruction ceilings and the longer
   timeout for untimed runs, the throttle counter records, the
   per-role drift and split reports, the witness's observer
   protocol, its pass counts and the native-off runs, the role
   pair of each sample, and the acceptance rules. Before the
   A/A, run the wrapper's preflight on the base and on planted
   cases, the planted replay and the fail-closed plants; then
   run the A/A on idle optiplex, and stop if any fails.
2. Design note before any engine edit, for review, with
   measurements of scratch stand-ins outside the engine where
   they decide the native path. It covers the library method and
   its error order; the eligible grammar, the guards and the
   compile-time refusals; the native choice between generated
   F64X2 code and a precompiled kernel per comparison, with
   measurements on nano and the listings or disassembly; how a
   kept value or -0.0 reaches its lane, the empty rule's
   per-group flag and its combination; the charges, cancellation
   and failure paths; the thread-safety statement of Decision 6;
   the evidence of Decision 4 for the chosen path; the captures
   and listings that must stay byte-identical, with their
   comparison; and the tests of the Controls with their files.
3. Controls frozen before the engine changes, in a test-only
   commit on a173bbe4: the expected `sum_if` results for
   Controls 2 and 3 from an independent evaluator, including the
   three rows of Decision 2's table, since the base has no
   `sum_if`; the routes, captures and listings of Decision 7
   recorded from the base; and the expected outcomes of the new
   path's evidence and faults as the accepted design note states
   them.
4. Feasibility: the frozen controls on a prototype, which must
   pass before any timing, then one run of Decision 9's
   comparison, with every candidate obligation applied to the
   prototype, on idle optiplex with the prototype runner, scored
   by the frozen rule. The record stops for review if a limit
   fails.
5. The change and its controls. Develop on nano; quality and
   scoped checks, the affected library tests, the Miri control
   and the standalone native suite pass before the gate, then
   the fixed-route gate and the corpus in both modes on nano,
   then each frozen candidate session of Decision 9 once on idle
   optiplex, on the complete unsigned candidate commit with its
   commit and runner hashes, stopping at the first required
   failure. Hand-off is that commit with the command and result
   of every check. A replacement candidate requires fresh
   scores.
6. Review, signing, one complete final on nano, Results.

## Results

Outcome: accepted. `ArrayIter` now has the consuming terminal
`sum_if(p)` of Decision 1, which sums the values whose predicate
call returns true in `sum`'s source-position tree and applies
the empty rule once to the final result. In the checked engine a
direct chain `x.iter().sum_if(|a| a OP t)` that Decision 3 makes
eligible now runs as one pass with no call per row and no
intermediate array. Here x is a statically proven `Array` under
ADR 0448's eligibility, OP is one of the six comparisons, and t
is an `f64` literal or one captured local not assigned after the
chain starts, in either operand order. With native code on Linux
x86-64, an admitted terminal with a nonempty input and an `f64`
threshold runs a precompiled kernel per comparison. The kernel
is AVX2 when the processor reports it and portable otherwise,
and runs on the caller and, from 1,048,576 rows, up to seven
helpers. A capture that is not an `f64`, an empty input or a
refused admission selects the sequential checked pass, and an
empty input evaluates no comparison. Before this record
`ArrayIter` had no filtered terminal, and the showdown's
filtered sum, an ordered while loop with an `if`, ran on ADR
0417's prefix on one core, as it still does. Across the checked
paths the frozen fuel cases agreed on outcomes, remaining fuel
and exhaustion reports. For the value and comparison-error
cases, results agreed with the stock VM under Decision 2's rule,
bit for bit for every non-NaN and by class for NaNs, and
comparison errors occurred at the same row. Stock Rune uses a
separate budget, and an injected participant panic has no
counterpart with native code off or in the stock VM. Every other
`sum_if` chain is refused by checked lowering at compile time
and runs in the stock VM. The candidate follows the design note
accepted by both reviewers (DESIGN.md b3e0d5bc):
- Library (`modules/num/array/iterator.rs`). The method borrows
  the inputs for reading through the last call, runs the stages
  and then the predicate once per row in row order, and raises
  "ArrayIter.sum_if predicate must return a bool" for a
  non-`bool` result. The visitor's callback is now fallible, so
  an error stops at its row. A bare zipped pair raises the
  existing pair error before any borrow, also at length zero.
- Recognition (`lower/array_iter.rs`, `array_iter.rs`,
  `experimental_native/iterator.rs`). A separate recognizer
  checks Decision 3's closed grammar on the closure's HIR, so a
  named constant such as `f64::NAN`, arithmetic, a logical
  operator or a method call is refused. It reuses ADR 0448's
  array operand proof and its assignment scan, which starts at
  the outermost enclosing loop and so covers back edges. A
  recognized chain becomes a terminal whose nodes are the source
  value, the literal or the capture, and one comparison with the
  source's operand order. The comparison is a closed type of six
  variants, so the kernels and the checked pass match it
  exhaustively. The generated iterator builder refuses this
  terminal.
- Execution (`heap/packed_array.rs`,
  `heap/packed_array/sum_if.rs`, `region/cache.rs`). An admitted
  terminal gets a precompiled entry keyed by function and
  terminal position, which reserves its metadata with no mapped
  bytes and compiles no module. At the terminal, after the
  call's ordinary charge and before any row is debited, the
  native pass is chosen only when the terminal was admitted, the
  input is not empty and the threshold is an `f64`. Otherwise
  the sequential checked pass runs: it debits each chunk before
  evaluating it, compares two `f64` values directly and any
  other pair through the engine's ordinary comparison in the
  source's operand order, and stops at the first row that fails.
- Kernels (`experimental_native/boundary/sum_if.rs`). The
  selector orients the comparison as x OP t, swapping `<` with
  `>` and `<=` with `>=` for a reversed operand order. It
  chooses an AVX2 leaf only where the processor reports AVX2 and
  a test has not forced portable execution. Each of the twelve
  leaves takes one chunk of at most 4,096 rows. It keeps row j
  of each full eight-row block in lane j, compares with the
  ordered predicate or, for `!=`, the unordered one, and adds
  either the value or -0.0. It records whether any row was kept,
  adds the last zero to seven rows in their own lanes, and
  finishes with ADR 0440's lane tree. The AVX2 leaves hold lanes
  0–3 and 4–7 in two vectors and OR their masks separately.
- Parallel work (`heap/packed_array/sum_if.rs`,
  `packed_array/reduce/parallel.rs`). From 1,048,576 rows, the
  pass uses ADR 0444's mapped reduction and its layout, now
  visible to the crate, when the remaining fuel covers the whole
  length and ADR 0448's eligibility holds. It reserves one kept
  flag per group fallibly. Each group stores its flag once, and
  the caller combines the flags only after the reduction has
  joined every participant. On the parallel path the length is
  debited once on success, and a participant failure reports ADR
  0444's error with no length debit and no replay. If the flags
  cannot be reserved, or the mapped reduction declines before
  any work, the native pass runs its chunks sequentially,
  debiting each chunk before running it and catching a panic per
  chunk.
- Tests. The library tests (`iterator/tests/sum_if.rs`,
  `terminal_0451.rs`), the checked matrix
  (`tests/matrix/filtered_0451.rs`) and the kernel tests
  (`boundary/sum_if/tests.rs`) cover the frozen values, errors,
  fuel, routes, faults and both dispatch choices. The native
  suite's expected count moves from 2,413 to 2,431.

The comparison of Decision 9 ran on idle optiplex in the
rnx-bench follower frozen by manifest f8bf445e (rnx-bench
509f5394 on 3967dc1, committed with this record). It measured
the wall-time slope per row between k and 4k passes, 24 rounds
per block in seeded reversed pairs, through ADR 0446's launch
wrapper. The base runs the showdown's positive-only kernel
program with its ordered `if` loop. The prototype and candidate
run the same program with the timed statement
`total += x.iter().sum_if(|a| a > 0.0);`. Passes per process,
sized on the base only: k = 40 at 10,000,000 rows and 4 at
100,000,000. Every session used the base runner built clean on
nano from a173bbe4 (b1d840ae): against itself in the A/A,
against the prototype runner from afc40fed5 (944833b1) and
against the candidate runner from 751ed1ef (7c1ffc02), whose
tree matches the signed implementation. Every process printed
its expected checksum and no scored launch had a throttle event.

| Block | Limit | A/A median | Prototype median | Candidate median | Candidate votes (need) | Drift (cap) | Base → candidate ns per row | DuckDB ns per row |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 10,000,000, CPU 4 | 0.70 | 1.001 | 0.473 | 0.468 | 12/12 (10) | 0.03% (2%) | 0.733 → 0.343 | 1.315 |
| 100,000,000, CPU 4 | 0.70 | 1.000 | 0.491 | 0.490 | 12/12 (10) | 0.63% (2%) | 0.739 → 0.362 | 1.323 |
| 10,000,000, CPUs 0–15 | 0.22 | 0.999 | 0.134 | 0.134 | 12/12 (10) | 0.05% (2%) | 0.733 → 0.098 | 0.200 |
| 100,000,000, CPUs 0–15 | 0.20 | 1.000 | 0.154 | 0.154 | 12/12 (10) | 0.24% (2%) | 0.739 → 0.114 | 0.161 |

The prototype column is Step 4's session; only the candidate is
scored. The DuckDB column is the showdown query in the
candidate's descriptive session, timed by its CLI's `.timer`
real field, as context only. On CPUs 0–15 at 100,000,000 rows
the filtered sum now takes 0.114 ns per row against DuckDB's
0.161. The refreshed showdown's unfiltered `x.sum()`, measured
in a different session, took 0.117 (Problem 4). On CPU 4 it
takes 0.343 and 0.362, against DuckDB's 1.315 and 1.323. The
witness (18e13527), built apart from the timed runners, saw ADR
0417's prefix with one participant on the base in every scored
block. On the candidate it saw the AVX2 kernel with one
participant on CPU 4 and eight on CPUs 0–15 for the scored
program and for every sample predicate. It saw ADR 0417's prefix
with one participant for the ordered loop on both CPU sets.
Every witness checksum and every run with native code off gave
the frozen expected checksum.

Unscored descriptive samples in the candidate session, one
reversed pair each at 100,000,000 rows, median ratios on CPU 4
and on CPUs 0–15:
- Base ordered loop against candidate `sum_if` with the same
  comparison: `a > -0.0` 0.291 and 0.091, `a >= 1.0` 0.280 and
  0.089, `a == -0.0` 0.277 and 0.087, and `a > t` with a
  captured `t` 0.283 and 0.090.
- Base against candidate on the same program: `x.iter().sum()`
  0.997 and 1.019, `x.sum()` 0.999 and 0.999, and the ordered
  `a > 0.0` loop 0.998 and 1.007.

The witness recorded a kept row for each sample predicate,
including `a == -0.0`, whose checksum is zero. The split rule
found no split in the scored part. The witness, scored and
sample parts had no thermal flag, and no observation was
filtered.

During this record a separate frequency trace, taken for the
rnx-bench DuckDB showdown refresh on optiplex, found that a
16-thread DuckDB run at 100,000,000 rows can hold CPUs 0–15 at
their 800 MHz minimum for about 47 seconds, which the throttle
counters do not record. In the Step 4 and Step 5 leases every
rnx launch preceded the DuckDB samples. Within each lease,
block, role and pass count, no scored or descriptive rnx
launch's wall time exceeded 1.21 times the fastest, or 1.29
including preflight and warmup launches. The DuckDB query at
100,000,000 rows on CPUs 0–15 took 16 to 17 ms in both sessions.

Feasibility, in the impl plan's order:
- Step 1. The base runner was built clean on nano and copied
  byte for byte to optiplex. The follower was signed as
  509f5394, with the tree of Codex's 61ebe370, before any score
  cited it. The wrapper preflight, the planted replay and the
  fail-closed plants passed. The A/A (RESULT c69a7921, 951.3 s)
  passed every bound: medians in the table, every vote 12 of 12
  in both directions, the largest drift 0.955% and no throttle
  event. Its all-CPU 100,000,000-row four-pass comparison-role
  timings split 69 to 3 at a 15.4% median separation, all
  retained. Its base medians, 0.733, 0.739, 0.733 and 0.740 ns
  per row in the table's block order, were within 0.004 of the
  refreshed medians the limits were derived from (0.732, 0.739,
  0.730 and 0.738).
- Step 2. DESIGN.md b3e0d5bc was accepted by both reviewers.
  Stand-ins on nano, outside the engine, compared generated
  F64X2 loops over 8 and 32 rows with the portable and AVX2
  kernels. The 32-row generated loop was fastest at 10,000,000
  rows on one CPU, 0.351 ns per row against 0.398 for AVX2. With
  eight participants at 100,000,000 rows AVX2 was fastest, 0.117
  against 0.127 for the 8-row loop and 0.126 for the 32-row
  loop. The precompiled choice also avoided extending the
  generated terminal's proof to vector masks and a separate kept
  result. A later unscored check on nano put AVX2 at 1.045 times
  the production `x.sum()` chunk's time with eight participants
  at 100,000,000 rows. Scaled to the plan's optiplex `x.sum()`
  figure of 0.117, that gave 0.122 ns per row, 17.4% below that
  block's limit applied to the A/A base (20.2% and then 13.2%
  from the session's first and second halves).
- Step 3. The controls were frozen test-only at 68f4b010 before
  any engine change (STEP3.md 66f5f5f0, frozen.sha256 8bca69f6).
  They hold an independent evaluator's 2,462 value cases,
  including the plan's holes, negative-zero and all-rejected
  cases. They also hold the base VM's first-row errors for 36
  mixed captures, 9 checked and 26 stock route expectations,
  16,225 fuel cases at terminal entry and 9 fault cases. The
  base's captures complete the 516-entry manifest: the published
  72 prefix, 100 iterator, 52 fill and 27 independent writer
  files byte for byte, plus 88 header decisions and 264
  artifacts from the 22 frozen ordered programs. The pinned base
  binary also gave 14 linked symbol shapes.
- Step 4, prototype afc40fed5. The frozen controls passed, as
  did the exhaustive fuel sweep with native code off, native
  code on, forced portable and denied region admission. The Miri
  control and the disassembly audit passed, and all 516 frozen
  entries and 14 shapes matched. Two faults in scratch tooling
  were corrected without a rerun of any measurement. A wrapper
  reran an ignored probe without its inputs after the captures
  had passed, and the audit first counted the vectorized tail's
  comparisons with the main loop's. The single lease passed
  (scored 4bb7815f, witness 62e0b0fd). Its first offline replay
  compared the raw witness records with the enriched rows. The
  frozen witness writes each event before deriving its route and
  participants, the only added fields. The corrected replay
  rebuilds them from the processes' standard error and passed.

The candidate 751ed1ef differs from the prototype only in the
closed comparison type, a refusal test for an arithmetic
predicate, formatting, test-only boxing of large test errors for
strict Clippy, and the native suite's expected count. Before
hand-off the following passed:
- Format, strict Clippy, preflight on the signed plan and the
  Miri control.
- The affected library tests and the historical iterator,
  reduction, writer, count and fill tests of ADRs 0444 to 0450.
  The extracted reduction, writer and count rows and the fill
  oracle matched their references under each one's comparison.
- The gap_hunt and stack-boundary tests, the packed_array root
  test, the embedding tests and the `no_std` build.
- The quality (52) and scoped (7) checks and the standalone
  native suite.

All 516 frozen entries and the 14 release symbol shapes matched.
The disassembly audit followed the capability flag through both
jump tables to all twelve leaves. The candidate session passed
all four blocks; its scored and sample parts took 656.2 and
177.0 seconds.

The gate, on nano, for 751ed1ef: all 32 per-record rows and all
32 cumulative rows passed. The policy and both source files of
the 40 pinned entries were unchanged, and no pin changed. With
native code off, levels changed by +2 to +70,844 instructions in
W and -104 to +70,844 in T at size one, by +10 to +300,100 at
size five, and growth by +8 to +229,256. The largest per-record
size-five and growth increases were both about 0.245%, on fib.
Every native-off change in rnx functions was in the
`RecursiveProgram` instance of `Executor::invoke_args`'s
closure. Dispatch was unchanged in W and rose 179 in T. With
native code on, setup growth was zero. Setup changed by -32 to
+1 in W and by -249 to +18,126 in T, including 179 loader
instructions for 15 more relative relocations. Execution growth
was -4 to +636 in W and -4 to +1,838 in T. The rnx-function
changes were in `region::cache::build` at setup and, at
execution, in instances of `Executor::invoke_args`'s closure:
the `RecursiveProgram` instance and, for awfy_permute, the
`MethodProgram` instance (+18,748 and +18,792). T's largest
residual, +17,947 on awfy_permute, came mostly from libc's
`_int_malloc` and `unlink_chunk`. These counts do not show why
the closure instances changed. The corpus passed all 118 cases
in each mode. The one complete final on nano, FINAL-v1 on the
signed 33912d0a, passed all 113 checks in 3,519.1 s.

