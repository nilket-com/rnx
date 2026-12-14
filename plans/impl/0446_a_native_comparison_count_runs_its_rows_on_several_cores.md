# Implementation plan 0446: A native comparison count runs its rows on several cores

Plan:
plans/adr/0446_a_native_comparison_count_runs_its_rows_on_several_cores.md.

## Steps

1. Baseline. On the published base f7c27592, build the installed
   runner fresh on strix, pin its SHA-256 before any timed run
   and copy it byte for byte to optiplex. Freeze the comparison
   of Decision 9 by hash in an rnx-bench follower: the scalar
   and two-array count programs at every size with their inputs
   and expected checksums, the CPU sets, the pass counts set
   from measured process durations and input setup, the
   whole-session budget of at most 45 minutes, the seeded pair
   schedule and the interleaved order within each round, the
   wall-time slope and counter group, the decision rule, the
   drift check with its geometric half statistic and cross-ratio
   exception, the launch wrapper with its timeout and
   instruction ceiling on performance-core counters, the
   per-role drift and split reports, the short descriptive
   samples, the witness and the acceptance rules. Run the
   wrapper's preflight and the planted replay of Decision 9,
   then the A/A on idle optiplex, and stop if any fails.
2. Design note before any engine edit, for review. It covers the
   compile-time proof and seal of Decision 3 and where the
   runtime checks are settled once; the headroom and fuel
   arithmetic, including an outer loop if the loaded region has
   one; the threshold of Decision 4; the range claiming, private
   frames and totals, the final-state rule of Decision 5 for the
   last row and the last matching row, and the scratch and
   helper bounds; the capability of Decision 6 and its safety
   argument for every admitted shape; the failure handling of
   Decision 7; how the budget and embedder setting are shared
   with ADRs 0444 and 0445; which pinned functions and
   fixed-route rows are expected to change and why; and how the
   witness counts participants without entering the timed
   processes.
3. Controls 2 to 5, frozen before the driver changes: expected
   outcomes of existing behavior taken from the base's
   sequential run, and those of the new paths (failed thread
   creation, panics, planted malformed returns, overflow and
   fuel at the admission bounds, the shared budget and the Miri
   control) taken from the decisions and the design note.
4. Feasibility, per Decision 9, in its order: Controls 2 to 6 on
   a prototype, then one bounded prototype session on idle
   optiplex with a runner built on strix from the prototype
   commit. Stop if the session fails Decision 9.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code, the Miri control, the
   gap_hunt lowering tests and both stack-boundary tests,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the count prefix, pair and selection tests, the ADR
   0444 reduction and embedding tests, the ADR 0445 writer
   tests, a `no_std` build and the standalone xtask native
   suite, and verify the source inventory against the base. Add
   no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the fixed-route gate on
   nano, then, after the gate passes, the corpus in both modes,
   and the frozen comparison on idle optiplex with the installed
   runner built on strix from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit with the command and result of every pre-hand-off
   check. A replacement unsigned candidate requires fresh
   scores.
6. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. On the live route with native code on, a
count of the rows of one or two packed `i64` or `f64` arrays
that satisfy one of the six comparisons, against an invariant
scalar or the second array's element in the same row, now runs
on up to eight threads, the caller included, when one scan
covers at least 1,000,000 rows, and leaves exactly the state its
sequential run leaves: the count, every final scalar, the masks,
the remaining fuel and every reported result. A count nested in
an outer pass loop runs all of its remaining passes in the same
call. Smaller scans, entries that resume inside a scan, other
loop bodies, native code off and stock Rune keep their code. The
candidate follows the design note accepted by both reviewers
(DESIGN.md 5e709b38):
- Proof (`experimental_native/lower/counts.rs`, `prove`). When
  the ordinary executable is compiled, a closed grammar matches
  the whole lowered region once: a packed read-only pair of
  `i64` or `f64` with no iterator, write, call or replay; one
  charged inner header testing `j < n`; one or two loads at `j`;
  one comparison against the second load, a literal or a guarded
  invariant; a branch guarding exactly one checked `c = c + 1`;
  the checked step of `j`; and optionally a charged outer header
  testing `pass < end` that seeds `j = 0` and steps `pass` after
  each scan. It requires distinct count, index, limit, pass and
  bound cells, keeps the count out of every predicate and bound,
  and records which cells every nonempty scan writes and which
  only a match writes. The result is a small copyable proof
  sealed into the compiled region and loaded only from that
  compilation; both IR audits and the machine audit are
  unchanged and no graph is walked per call.
- Admission (`region/commit/counts.rs`, `attempt`). The
  read-pair arm of `Ready::enter_collection` tries the count
  first and otherwise runs the existing driver unchanged. No
  cancellation may be pending and no sequential seam or hook
  armed; the scan must cover at least 1,000,000 rows, inclusive,
  checked before `unbox` and any CPU discovery; `unbox`, which
  only reads, settles every entry guard; both arrays must hold
  at least n elements; a standalone scan must start at `j = 0`,
  and a nested one at `0 <= pass < end`. With P remaining
  passes, checked arithmetic requires that P × n fits, that the
  count is at most `i64::MAX − P × n`, and that the entry fuel
  covers the exact charge, n + 1 for a standalone scan and P ×
  (n + 2) + 1 for the nest. Any refusal returns before a row
  runs, and the sequential run then reports any overflow or fuel
  exhaustion as before.
- Work and result (`counts/schedule.rs`). The row domain is cut
  into 32,768-row jobs; each job runs all P passes over its rows
  through the existing audited pair entry with its own frame, an
  exit record offering exactly its share of the charge, and the
  two input subslices. The caller takes job zero and reserves
  one job per helper; the rest are claimed from a mutex-guarded
  iterator, never held over computation. Each exit is checked
  fully before the frame is reused: the sealed exit, status,
  zero remaining fuel, written and tracked masks, canonical
  payloads, the final index and pass, and a partial count that
  is a multiple of P no larger than P times the job's rows.
  After every participant has joined, the caller takes the final
  state from the last job, the cells written only on a match
  from the highest-numbered job with a match, and the count as
  the seed plus the checked sum, then validates and applies the
  result once. Participant state is fixed-size and asserted
  within 4 KiB each and 8 KiB shared.
- Thread-safety boundary (`experimental_native/boundary.rs`).
  `CountCode<'a>` mirrors ADR 0445's `WriterCode<'a>`: it holds
  the typed pair entry of one loaded region and borrows the
  `NativeRegion`, checks frame length, a fresh record and equal
  nonempty input lengths on every call, and exposes no module,
  Store or allocator.
- Budget. Counts draw helper slots from the seven shared by ADR
  0444 reductions and ADR 0445 writers through `acquire`, never
  wait, and return every slot on success, a failed thread
  creation and unwinding;
  `rune::runtime::with_array_parallelism` limits counts too, and
  its documentation says so.
- Failures. After admission every failure is terminal: an
  `InvalidCode` error with the new `NativeCountExit` detail
  naming the count cell and a row interval, reported after the
  join in the order of Decision 7 (a panic outside any job, then
  the lowest failed job, then missing coverage, then a failed
  final validation). `cache.rs` poisons the region and counts
  the invalid exit once through a dedicated arm, without the
  interpreter fallback and without replay; nothing is written to
  the window and the admission fuel is untouched.

The grammar is narrower than the family in three ways that are
safe, because each case keeps the sequential code, and that a
later record can widen (`coverage.log`, control
`count_coverage_0446`): a literal outer bound is admitted only
when it reuses the index cell; the first load must be the
region's first operand, a property of the lowered graph, not of
the source (with `x` declared first, `x[j] < y[j]` and `y[j] <
x[j]` both seal, and only swapping the lowered operand indices
refuses); and a scalar on the left, `t < x[j]`, did not seal
while `x[j] > t` did.

The comparison of Decision 9 ran on idle optiplex, the first
record measured there, in the rnx-bench follower frozen by
manifest 471e86f7 (on rnx-bench cc4a28a; committed with this
record): the wall-time slope per row between k and 4k passes, 24
rounds per block, seeded adjacent pairs fully reversing role and
pass order, native code on in every process, through the frozen
launch wrapper with performance-core counters. Passes per
process were k = 100 at 1,000,000 rows, 24 at 10,000,000, 1 at
100,000,000 (2 on CPU 6) and 1,024 at 65,536, inside a
whole-session budget of 44 minutes against 45 allowed. The base
role is the installed runner built fresh on strix from f7c27592
(80f35fac), the prototype role the runner from 596238f8
(c5c7ee20) and the candidate role the runner from e54a8de5
(05d4ec46), whose tree is the signed commit's. Every process
printed its expected checksum.

| Block | Limit | A/A median | Prototype median | Candidate median | Pair votes (need) | Drift (cap) | Base → candidate ns per row |
|---|---:|---:|---:|---:|---:|---:|---:|
| scalar, 1,000,000, performance cores | 0.40 | — | 0.137 | 0.136 | 12/12 (10) | 1.30% (5%) | 1.178 → 0.160 |
| pair, 1,000,000, performance cores | 0.40 | — | 0.136 | 0.136 | 12/12 (10) | 0.13% (5%) | 1.358 → 0.185 |
| scalar, 10,000,000, performance cores | 0.35 | 1.001 | 0.126 | 0.126 | 12/12 (10) | 0.35% (5%) | 1.320 → 0.166 |
| pair, 10,000,000, performance cores | 0.35 | 0.999 | 0.132 | 0.132 | 12/12 (10) | 0.23% (5%) | 1.390 → 0.183 |
| scalar, 100,000,000, performance cores | 0.35 | — | 0.130 | 0.130 | 12/12 (10) | 0.42% (5%) | 1.233 → 0.160 |
| pair, 100,000,000, performance cores | 0.35 | — | 0.121 | 0.121 | 12/12 (10) | 1.14% (5%) | 1.412 → 0.171 |
| scalar, 100,000,000, CPU 6 | 1.02 | 1.000 | 1.000 | 1.000 | 12/12 (10) | 0.08% (2%) | 1.232 → 1.232 |
| pair, 100,000,000, CPU 6 | 1.02 | 1.000 | 1.000 | 1.000 | 12/12 (10) | 0.07% (2%) | 1.443 → 1.444 |
| scalar, 65,536, performance cores | 1.02 | 0.998 | 1.000 | 1.000 | 12/12 (10) | 0.02% (2%) | 1.208 → 1.206 |
| pair, 65,536, performance cores | 1.02 | 1.000 | 0.998 | 1.000 | 12/12 (10) | 0.22% (2%) | 1.412 → 1.412 |

The performance-core set is optiplex CPUs 0, 2, 4, 6, 8, 10, 12
and 14. Drift is the geometric half statistic of Decision 9.
Scalar rows compare `x[j]` with an invariant `i64`; pair rows
compare `x[j]` with `y[j]`. As ratios of the median slopes in
the last column, the candidate made the scalar and pair counts
7.38 and 7.35 times as fast at 1,000,000 rows, 7.95 and 7.58
times at 10,000,000, and 7.68 and 8.27 times at 100,000,000; the
reciprocals of the median round ratios differ from these by less
than 0.017. CPU 6 alone and the 65,536-row shapes, which stay on
one thread, stayed within 1.02. No block in any session needed
the cross-ratio exception. The witness, built apart from the
timed runner, saw eight participants at both pass counts of
every 1,000,000-, 10,000,000- and 100,000,000-row
performance-core block, and exactly one on CPU 6 and at 65,536
rows.

What the slope measures. A nest enters the region once per
process, so its one thread scope and join cancel between k and
4k passes, and the ratios above are steady-state scan rates.
Because each job runs all P passes over its 32,768 rows (256 KiB
for one array, 512 KiB for two) before the next, passes after
the first can find their rows in the core's cache: at
100,000,000 rows the candidate's logical input rate was 49.9
GB/s for the scalar count and 93.8 GB/s for the pair, against
69.0 and 68.8 GB/s for a plain parallel read and sum of 800 and
1,600 MB on the same cores (`context.txt`). These are not
memory-controller counts, the plain read is context rather than
a measured upper bound, and this record makes no claim about
DRAM bandwidth.

Unscored context on the candidate, after the session and outside
the frozen comparison: a count entered once per scan from an
interpreted outer loop, so that every scan pays thread creation
and join, gave median candidate/base ratios over four paired
rounds of 0.223 (scalar) and 0.206 (pair) at 1,000,000 rows and
0.147 and 0.142 at 10,000,000, with single rounds ranging from
0.090 to 0.403; the witness saw P = 1 and eight participants on
every entry. At 100,000,000 rows the 3,052 job claims, terminal
checks included, took 0.018% to 0.111% of summed participant
time in the untimed instrumented runs (`observe-candidate.log`).
In the session's descriptive samples, CPU 6 at 10,000,000 rows
gave 0.998 (scalar) and 0.994 (pair), and every online CPU 0.126
and 0.129 at 10,000,000 rows and 0.130 and 0.121 at 100,000,000;
the two 100,000,000-row samples with half the rows matching were
unavailable, because filling their `i64` inputs in the
interpreter exceeded the instruction ceiling (about 104 and 106
billion against 30.3 billion). The split rule found no split in
the candidate session.

Feasibility, in the impl plan's order, before the candidate:
- Step 1. The base runner was built clean on strix and copied
  byte for byte to optiplex. The planted replay through the
  frozen scorer passed every planted pass, including the
  base-only spike that passes by the cross-ratio exception, and
  stopped on every planted stop, including the 60 ms comparison
  bump that stops on drift alone (plants.log 2829ee1d). The A/A
  (RESULT 5c29aa39, 1,358.5 s) passed every bound: medians in
  the table, drifts of 0.28% and 0.14% on the performance-core
  10,000,000-row blocks (cap 8%), 0.10% and 0.01% on CPU 6 and
  0.32% and 0.19% at 65,536 rows (cap 2%), and 12 of 12 votes
  for the ratio and its reciprocal against 1.02 in all four 1.02
  blocks.
- Steps 2 and 3. DESIGN.md 5e709b38 was accepted by both
  reviewers with three additions (the measurement note above, a
  mid-scan resume that stays sequential, and the earlier-hit
  merge check); Controls 2 to 5 froze 23,760 sequential outcomes
  from the base (CONTROLS.sha256).
- Step 4. The prototype 596238f8 passed the controls, Miri, the
  shared budget and the generated-code comparison
  (STEP4-LOCAL.sha256), and its session (RESULT 26e603c3,
  1,531.1 s) passed every limit with 12 of 12 votes in every
  block and drifts of at most 0.74%. The split rule found one
  descriptive split, in the base role at 1,000,000 rows with 400
  passes.

The design note expected loader, setup and
`Ready::enter_collection` movements, and that is what the gate
showed, all inside their allowances; Codex attributed each from
ELF and Callgrind diffs of the two binaries (`deltas.log`,
`attribution/`). Dispatch grew by 501 instructions on all 16
rows of metric T: the loader's `_dl_relocate_object_no_relro`
rose by 540, 12 for each of 45 added relative relocations (40
code locations in `commit.rs`, `counts.rs`, `schedule.rs` and
`lower/counts.rs`, a net two vtable slots for the mutex's poison
error and the scoped worker, and three GOT slots for two thread
backtrace wrappers and `PadAdapter::write_char`), and `strcmp`
fell by 39. Metric W execution grew only on the native-on
`awfy_sieve` (+5 at size 5, +4 on the growth axis),
`vec_iter_i64` and `vec_iter_bool` (+40 and +32 each) and fib
(+1) rows. The first three are one `lea` per non-append entry in
`Ready::enter_collection` that the new arm's register allocation
added; none of those entries reaches the pair arm, so no
measured call enters `counts::attempt` or `enter_pair`. Fib's +1
comes from `RecursiveReady::enter` and `recursion::enter`.
Metric T execution on those rows fell (by 188, 7,783 and 189 at
size 5 on `awfy_sieve`, `vec_iter_i64` and `vec_iter_bool`)
through heap shifts in libc. Native-on setup of metric W moved
by −10 to +477 instructions in `prove`, compile, load and
`native_cells`, plus shifts in the two-instruction `memcpy`
trampoline, and metric T adds the dispatch change and heap and
`memcpy` shifts in libc (for example −52,162 on `awfy_sieve`, of
which −55,637 is heap routines).

The gate, on nano, for e54a8de5: all 32 per-record rows and all
32 cumulative rows passed, and no pinned function changed
(`SOURCE-INVENTORY.json`). The corpus passed all 118 cases with
native code off and all 118 with it on.

Controls:
- Control 1. Above.
- Control 2. `matrix_0446` compares `counts::attempt` with the
  live sequential pair call of the same loaded region: where the
  count is not admitted it checks refusal with the window
  untouched, and where it is admitted it compares the exit
  record and every region slot. It covers `i64` and `f64`,
  scalar and pair, all six comparisons, the nested and the
  standalone region, five patterns (no match, all, first only,
  last only, and mixed extremes of `i64` limits or infinities,
  signed zeros, NaN and finite values), several seeds and fuels,
  the test-only lowered threshold with job widths of 4 and
  32,768 rows, the sizes around nine job boundaries and the real
  threshold (999,999 to 1,000,001), and participant caps 1 to 8
  and above the job count. An ordinary test run covers scans of
  at most 37 rows at width 4; the full run
  (`FULL_COUNT_MATRIX`), made before hand-in, printed 23,760
  outcomes that matched the sequential outcomes frozen from the
  base (`serial.tsv`) byte for byte. With 13 rows, width 4 and a
  first-only match in the nest the count is 3 and the match-only
  cells come from an earlier job than the final one; with no
  match the count and those cells stay unwritten even with a
  zero seed. A separate planted test adds a tracked match-only
  cell to the join to distinguish it from an unconditional
  clear.
- Control 3. At 13 rows `matrix_0446` runs every fuel from zero
  to two above the exact charge and initial outer passes 0, 1
  and 3 with an end of 3 (first, partway and already finished),
  and checks refusal with the window untouched for too little
  fuel or headroom, a short second array and a nonzero starting
  index including a resume inside a scan. For a pending
  cancellation and an armed tile hook it checks refusal with no
  CPU discovery. `executor_0446` runs 33 rows with width 4 end
  to end through the executor against the sequential executor:
  seeds `i64::MAX` with no, first and last matches, `i64::MAX −
  99` and `i64::MAX − 98` (`MAX − P × n` and one above with
  three passes) with all and sparse matches, and a short second
  array, each at fuels 0, 1 and one below, at and above the
  exact charge, giving the sequential results including overflow
  at the last increment and the bounds error. A 65,536-row scan
  repeated 16 times under the real threshold, Boolean arrays, a
  step of two, a conjunction with the index, unconditional
  increments, sums, an increment of two, and comparisons against
  the limit or the count itself create no thread and run no
  discovery.
- Control 4. At 33 rows with width 4 and eight participants,
  thread creation fails for the first, a middle or the last
  helper, or for all seven, and the call still succeeds with
  seven, seven, seven and one participants. After admission, a
  panic is planted in job 0 or in job 1, a malformed return in
  job 0, 4 or 8 or in jobs 4 and 8, a panic in job 1 together
  with a malformed return in job 4, and a panic outside any job;
  missing coverage and a failed final validation are forced.
  Through the executor (`poison_0446`) each fault gives
  `NativeCountExit` for the interval of Decision 7's order, with
  the outside panic first, and one poisoning, no replay, an
  untouched window and the admission fuel. `count_0446_budget`
  and `count_0446_order` cover the nested limit, its restoration
  after an error and unwinding, a count running beside a
  reduction with at most seven helpers between them, reverse
  completion, and a process allowed one CPU or a cap of one
  creating no thread.
- Control 5. Miri ran `count_0446_join`, the scheduling and join
  with a stand-in for the generated code, a lowered threshold
  and a failed thread creation.
- Control 6. Every existing writer, tile, fill, reduction and
  embedding control kept its outcome, the generated code of all
  72 captured regions is byte-identical to the base's
  (`captures.sha256`), and the standalone xtask native count
  moves from 2,376 to 2,380 for the four new tests.
- Control 7. The final below.

Before hand-in Codex also ran the quality stage (format and
Clippy across the workspace, the adapters, the engine image and
rune-clippy) and the scoped stage (root tests, final and
engine-image controls, the cross-build, the Rune suite and the
exclusive contracts); fmt and rune-clippy; the library tests of
the changed code; the Miri control; the gap_hunt lowering tests
and both stack-boundary tests; preflight on the signed plan with
the candidate tree; the packed_array root integration test; the
count prefix, pair and selection tests; the ADR 0444 reduction
and embedding tests; the ADR 0445 writer tests; a `no_std`
build; the standalone xtask native suite; and the source
inventory against the base. Its first quality run was refused at
disk admission before any stage and passed after the scratch
caches were cleaned.

Two notes carry forward. The scalar-on-left form `t < x[j]` and
the other graph-order limits above stay sequential until a
record widens the grammar. ADR 0445's note on a writer body that
reads the induction or limit as data still stands, since this
record does not touch the writer recognizers.

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| FINAL-v1 | 8c1b181c | PASS | 1,855.7 | — |

The plan was signed once (db8658ae), after two unsigned review
rounds. Next comes the rnx-bench multi-core table.
