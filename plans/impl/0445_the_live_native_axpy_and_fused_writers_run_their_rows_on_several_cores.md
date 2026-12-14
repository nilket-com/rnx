# Implementation plan 0445: The live native AXPY and fused writers run their rows on several cores

Plan:
plans/adr/0445_the_live_native_axpy_and_fused_writers_run_their_rows_on_several_cores.md.

## Steps

1. Baseline. On the published base d7442315, build the installed
   runner fresh and pin its SHA-256 before any timed run, and
   freeze the comparison of Decision 9 by hash in an rnx-bench
   follower: the AXPY and fused programs at every size with
   their expected checksums, the CPU sets, the pass counts (with
   the 1,000,000-row performance-core windows long enough to
   stay well above process launch noise at eight participants),
   the seeded pair schedule and the interleaved order within
   each round, the wall-time slope and counter group, the
   decision rule, the drift check with its geometric half
   statistic and cross-ratio exception, the launch wrapper with
   its timeout and instruction ceiling, the per-role drift and
   split reports, and the acceptance rules. Run the planted
   replay of Decision 9, then the A/A on idle strix, and stop if
   either fails.
2. Design note before any engine edit, for review. The note
   accepted under the second signing (DESIGN.md 3a8e05db)
   carries forward by hash, with both Gemini notes, unless a
   change is needed, which returns it to review. It covers the
   admission of Decision 3 and where it is settled once; the
   threshold of Decision 4; the tile claiming, frames, exit
   records, destination split and final-state rule of Decision
   5, with the scratch and helper bounds; the capability of
   Decision 6 and its safety argument for every shape the live
   audits admit; the failure handling of Decision 7, including
   the deterministic terminal report; how the budget and
   embedder setting of ADR 0444 are shared; which pinned
   functions and fixed-route rows are expected to change and
   why; and how the witness counts participants without entering
   the timed processes.
3. Controls 2 to 5, frozen before the driver changes; the
   controls frozen under the second signing (CONTROLS.sha256
   53563074) carry forward by hash if unchanged: expected
   outcomes of existing behavior taken from the base's
   sequential live run, and those of the new paths (failed
   thread creation, panics, planted malformed returns, the
   shared budget and the Miri control) taken from the decisions
   and the design note.
4. Feasibility, per Decision 9, in its order: Controls 2 to 6 on
   a prototype, which may be the prototype of the second signing
   (625335e4), then one fresh bounded prototype session on idle
   strix; no result of the stopped session is reused. Stop if
   the session fails Decision 9.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code, the Miri control, the
   gap_hunt lowering tests and both stack-boundary tests,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the writer, tile, fill, carried and prefix tests of
   ADRs 0418, 0431 to 0436, 0441 and 0442, the ADR 0444
   reduction and embedding tests, the poisoning and no-replay
   control of Step 3 (poison.rs 8f1fb00f), a `no_std` build, the
   standalone xtask native suite, and verify the source
   inventory against the base. Add no Python file to rnx. Commit
   the complete candidate unsigned, including its controls. Run
   the fixed-route gate on nano, then, after the gate passes,
   the corpus in both modes, and the frozen comparison on idle
   strix with the installed runner built from that commit,
   record the source commit and runner SHA-256 with both
   receipts, and hand in that commit with the command and result
   of every pre-hand-off check. A replacement unsigned candidate
   requires fresh scores.
6. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. On the live route with native code on, an
AXPY or exact fused writer call over at least 1,000,000 rows now
runs its tiles on up to eight threads, the caller included, and
leaves exactly the state its sequential live run leaves: every
stored bit, the remaining fuel, the final scalar state, the
masks and every reported result. Smaller intervals, the carried
and fill writers, wider certified two-source expressions, the
staged route, native code off and stock Rune keep their code.
The design note accepted under the second signing (DESIGN.md
3a8e05db, with both Gemini notes) carried forward by hash and
the candidate follows it:
- Admission (`region/commit/writers.rs`, `attempt`). The call
  must be a `WritePair` or `WriteThree` live call whose loaded
  region carries the sealed `independent` bit, the result of
  `audit::axpy::live` intersected across both IR audits at
  compile time, so no analyzer runs per call. The bytecode
  recognizers keep the induction and the limit out of every
  stored value, and the two-source recognizer admits no carried
  float state; the carried writer's region reaches `WritePair`
  but has no old-destination load, so `live` refuses it and
  `writer_code` returns nothing. The interval must be at least
  1,000,000 rows, inclusive; the index must start at zero; no
  cancellation may be pending and no sequential seam, injection
  or cancellation hook armed; `unbox`, the destination and
  source staging and the exclusive borrow
  (`in_place_packed_f64`, which cannot hand out the destination
  as a source) settle every refusal once for the whole interval;
  and the entry fuel must cover `charges(n) + 1` with checked
  arithmetic, where `WritePair::charges` is exactly 2n once
  `charges(1) == 2`. Any refusal returns before a row runs and
  the existing driver runs the call unchanged.
- Work and result (`writers/schedule.rs`). The interval keeps
  the sequential live tile width, chosen by the existing
  `writer_width::<true>`. The caller takes tile zero and
  reserves one tile per helper; the rest are claimed from a
  mutex-guarded iterator, never held over computation. Each tile
  runs the generated code on its own frame and exit record, its
  disjoint destination subslice and the shared source subslices,
  with the sequential driver's offer for that tile, and checks
  the exit fully (site, status, masks, prefix, canonical cells
  and fuel) before the frame is reused. After every participant
  has joined, the caller takes the final scalar state from the
  last logical tile, rebases only the induction cell, and
  validates and applies it once. Participant state is fixed-size
  arrays, asserted within 4 KiB each, with no allocation that
  grows with the tile count.
- Thread-safety boundary (`experimental_native/boundary.rs`).
  `WriterCode<'a>` holds the typed entry of one loaded region
  and borrows the `NativeRegion`, so the executable memory
  cannot be freed while a helper runs it; it exposes no module,
  Store or allocator, keeps the safe call's length, arity and
  record checks, and `NativeRegion` stays bound to its thread.
- Budget. Writers draw helper slots from the seven of ADR 0444
  through a shared `acquire`, never wait, and return every slot
  on success, on a failed thread creation and on unwinding.
  `rune::runtime::with_array_parallelism` limits writers as well
  as reductions, and its documentation says so.
- Failures. After admission every failure is terminal, a live
  write failure with poisoning and no replay, reported after the
  join in the order of the design note: a panic outside any tile
  reports the whole interval; otherwise the failed tile with the
  lowest first row; then missing coverage or a missing or
  duplicate last result; then a failed final validation. As
  Decision 7 allows, the reported interval is the parallel
  tile's, the checkpoint fuel is the call's admission fuel, and
  the rows already stored can include later tiles than the
  sequential run would have reached.

The comparison of Decision 9 ran on idle strix in the rnx-bench
follower frozen by manifest e6e5248b (on rnx-bench 048ffb3;
committed with this record): the wall-time slope per row between
k and 4k passes, each round running its four-cell order three
times, 48 rounds per block, except 24 at 100,000,000 rows on the
performance-core and all-CPU masks, seeded adjacent pairs fully
reversing role and pass order, native code on in every process,
through the frozen launch wrapper. The base role is the
installed runner built fresh from d7442315 (45313906), the
prototype role the runner from 625335e4 (a0b66172) and the
candidate role the runner from 5d9fce7a (aeeb5efe), whose tree
is the signed commit's. Every process printed its expected
checksum.

| Block | Limit | A/A median | Prototype median | Candidate median | Pair votes (need) | Drift (cap) | Base → candidate ns per row |
|---|---:|---:|---:|---:|---:|---:|---:|
| AXPY, 1,000,000, performance cores | 0.75 | — | 0.485 | 0.484 | 24/24 (18) | 0.59% (5%) | 0.238 → 0.115 |
| fused, 1,000,000, performance cores | 0.75 | — | 0.376 | 0.381 | 24/24 (18) | 0.86% (5%) | 0.354 → 0.134 |
| AXPY, 10,000,000, performance cores | 0.70 | 1.003 | 0.543 | 0.543 | 24/24 (18) | 0.90% (5%) | 0.632 → 0.344 |
| fused, 10,000,000, performance cores | 0.70 | 0.999 | 0.486 | 0.485 | 24/24 (18) | 0.37% (5%) | 0.777 → 0.378 |
| AXPY, 100,000,000, performance cores | 0.80 | — | 0.616 | 0.613 | 12/12 (10) | 0.16% (5%) | 0.673 → 0.414 |
| fused, 100,000,000, performance cores | 0.75 | — | 0.512 | 0.514 | 12/12 (10) | 0.34% (5%) | 0.804 → 0.414 |
| AXPY, 100,000,000, CPU 6 | 1.02 | 1.002 | 0.995 | 0.993 | 24/24 (18) | 0.01% (2%) | 0.676 → 0.671 |
| fused, 100,000,000, CPU 6 | 1.02 | 1.004 | 0.997 | 0.995 | 24/24 (18) | 1.10% (2%) | 0.808 → 0.805 |
| AXPY, 65,536, performance cores | 1.02 | 1.000 | 1.001 | 1.001 | 24/24 (18) | 0.27% (2%) | 0.200 → 0.200 |
| fused, 65,536, performance cores | 1.02 | 1.001 | 0.999 | 0.993 | 24/24 (18) | 0.23% (2%) | 0.208 → 0.207 |

The performance-core set is strix CPUs 0 to 7 and 10 to 15.
Drift is the geometric half statistic of Decision 9. As ratios
of the median slopes in the last column, the candidate made AXPY
2.07 and fused 2.64 times as fast at 1,000,000 rows, 1.84 and
2.06 times at 10,000,000, and 1.63 and 1.94 times at
100,000,000, where both writers moved about 58 GB/s counting 24
bytes per row, against 36 and 30 GB/s on one core. The
reciprocals of the median round ratios in the table differ from
these by less than 0.016 (fused at 1,000,000 rows: 2.63). CPU 6
alone and the 65,536-row shapes, which stay on one thread,
stayed within 1.02. No candidate block needed the cross-ratio
exception. The witness, built apart from the timed runner, saw
eight participants run tiles at both pass counts of every
1,000,000-, 10,000,000- and 100,000,000-row performance-core
block, and exactly one on CPU 6, where the cap was one, and at
65,536 rows.

Unscored, in the candidate session: on CPU 6 at 10,000,000 rows
the median ratios were 1.006 for AXPY and 1.004 for fused; with
every online CPU allowed they were 0.732 and 0.732 at 10,000,000
rows and 0.646 and 0.599 at 100,000,000, slower than the
performance-core set, so the cap of eight holds for writers too.
The split rule found two splits in 64 groups, both in the base
role (fused at 1,000,000 rows with 1,024 passes, and fused at
10,000,000 rows with every CPU allowed and 16 passes).

Feasibility, in the impl plan's order, before the candidate:
- Step 1. The planted replay through the frozen scorer stopped
  on every planted case and passed every planted pass
  (plants.log 847b69cf). The fresh A/A (RESULT 21a1d5b5) passed
  every bound: medians in the table, drifts of 0.32% and 1.85%
  on the performance-core 10,000,000-row blocks (cap 8%), 0.29%
  and 0.67% on CPU 6 and 0.13% and 0.08% at 65,536 rows (cap
  2%), and votes for the ratio and its reciprocal against 1.02
  of 23 and 23 (AXPY) and 24 and 23 (fused) on CPU 6, and 24 and
  23 (AXPY) and 22 and 24 (fused) at 65,536 rows, each of 24
  with 18 needed.
- Steps 2 and 3. DESIGN.md 3a8e05db and CONTROLS.sha256 53563074
  carried forward by hash (carry.log), and the poisoning and
  no-replay control poison.rs 8f1fb00f was added under Step 5.
- Step 4. The prototype 625335e4 passed the controls, Miri and
  the generated-code comparison again (STEP4-LOCAL.sha256
  28aefdc1), and its fresh session (RESULT 0cd1498b) passed
  every limit and vote. One block used the cross-ratio
  exception: fused at 1,000,000 rows drifted 5.72% against 5%,
  with a worst cross-ratio of 0.447 below its limit of 0.75 and
  no invalid round, so by Decision 9 the drift was reported, not
  a stop.

The design note expected no fixed-route row to change; three
kinds did, all inside their allowances, and Codex attributed
each from ELF and Callgrind diffs of the two binaries. Dispatch
grew by 372 instructions on all 16 rows of metric T, all in the
loader's `_dl_relocate_object_no_relro`, for 31 added relative
relocations in each binary: 22 code locations in `commit.rs`,
`writers.rs` and `schedule.rs`, six vtable slots (four for the
mutex's poison error, two for the worker closure) and three GOT
slots (the thread packet's drop and two backtrace wrappers).
Execution grew only on the native-on `awfy_sieve` (+30 at size
5, +24 on the growth axis) and `vec_iter_i64` and
`vec_iter_bool` rows (+170 and +136 each), all in
`Ready::enter_collection`: a saved and restored register costs
two instructions per region entry and the new `live_destination`
test two more per live entry, and every measured live entry in
those three rows takes the false branch there, before the writer
checks or any discovery. Native-on setup moved by 9 to 36
instructions of metric W in compile, load and cache glue, and
metric T adds the dispatch change and small shifts in `memcmp`,
`strncmp` and `memcpy`.

The gate, on nano, for 5d9fce7a: all 32 per-record rows and all
32 cumulative rows passed, and no pinned function changed
(`SOURCE-INVENTORY.json`). The corpus passed all 118 cases with
native code off and all 118 with it on.

Controls:
- Control 1. Above.
- Control 2. `parallel_writer_0445` compares AXPY, fused and an
  AXPY with an invariant coefficient against the sequential live
  run at both live widths, 1,024 and 16,384, with requested
  participant caps 1 through 8, limited by the tile count, at 1
  to 3 and 65,535 to 65,537 rows and at, one below and one above
  every multiple of the width up to 9, under the test-only
  lowered threshold, and at 999,999 rows, which stays sequential
  under the real threshold, and 1,000,000 and 1,000,001, which
  run in parallel under it, with a destination three rows longer
  than the interval and inputs holding signed zeros, subnormals,
  both infinities and a NaN payload. For one participant,
  999,999 rows or insufficient fuel the test checks that the
  call is refused. For admitted calls it compares the
  destination and source bits, the exit including fuel and
  status, the masks and every region slot with a separate
  sequential reference. `failures_0445` shows the carried writer
  and the wider expression `(x[j] - y[j]) * acc` taking no
  parallel path, with no discovery.
- Control 3. At 65,537 and 1,000,001 rows the same test runs
  every fuel 0, 1, 2, 2w − 1, 2w, 2w + 1, 2n − 1, 2n, 2n + 1 and
  2n + 2 for both widths: below the full budget it checks
  refusal, and at and above it it checks equivalence with the
  sequential reference whenever at least two participants are
  available.
- Control 4. `failures_0445`: thread creation failing for the
  first, a middle and the last helper and for all seven, with
  the caller completing the work; a malformed return planted in
  the first, a middle and the last tile and in two tiles at
  once, eleven kinds of malformed exit, missing coverage and
  duplicate or missing last results, a failed final validation,
  and in unwinding builds panics in the caller, in helpers,
  together with a malformed tile and outside any tile, each
  giving the deterministic report with the call's admission
  fuel; a pending cancellation, a forced tile width of three
  rows and the embedder limit at 1, each keeping the call
  sequential with no discovery; every helper slot returned each
  time. `writer_0445_budget` runs a writer and a reduction
  concurrently on two threads in both orders, holding four and
  three helpers, with a third call then running alone, and the
  embedder limit at 3, nested at 6 and at 1, restored after an
  error and after unwinding and not inherited by a new thread.
  `writer_0445_order` keeps the lower failed tile over a later
  panic and checks reverse completion. A process allowed one CPU
  creates no thread: the CPU 6 witness above.
- Control 5. Miri ran `writer_0445_join`, the scheduling, the
  destination split and the join with a stand-in for the
  generated code, including a failed thread creation.
- Control 6. Every existing writer, tile, fill, carried,
  reduction and embedding control kept its outcome, the
  generated code of every captured region is byte-identical to
  the base's (`captures.sha256`), and the standalone xtask
  native count moves from 2,372 to 2,376 for the new tests.
- Control 7. The final below.

Before hand-in Codex also ran the quality stage (format and
Clippy across the workspace, the adapters, the engine image and
rune-clippy) and the scoped stage (root tests, final and
engine-image controls, the cross-build, the Rune suite and the
exclusive contracts); fmt and rune-clippy; the library tests of
the changed code; the Miri control; the gap_hunt lowering tests
and both stack-boundary tests; preflight on the signed plan with
the candidate tree; the packed_array root integration test; the
writer, tile, fill, carried and prefix tests of ADRs 0418, 0431
to 0436, 0441 and 0442; the ADR 0444 reduction and embedding
tests; the poisoning control; a `no_std` build; the standalone
xtask native suite; and the source inventory against the base.

One review note carries forward. No test plants a body that
reads the induction or the limit as data and shows the parallel
path refusing it; the exclusion rests on the recognizers and the
sealed audit, which the review traced in the source. The next
record that touches the writer recognizers adds that plant.

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| FINAL-v1 | 5030185a | PASS | 1,819.6 | — |

The plan was signed four times. The first (a94de005) stopped at
its A/A on the 40-second sawtooth of Problem 6, and the second
(ed7d9095) at its prototype session on the slow base launches of
Problem 7; both are kept as refs/claude/0445-plan-stopped and
-stopped-2. The third (ef77cafe) failed the commit subject check
because its ADR was 401 lines long and was never used; three
passages were shortened without changing the plan, and the
fourth (fa1ad139) carried the record. Next come integer counts.
