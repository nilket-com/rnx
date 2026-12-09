# Implementation plan 0429: The strix final runs in twenty-five minutes

Status: Proposed

Paired ADR:
../adr/0429_the_strix_final_runs_in_twenty_five_minutes.md.

1. Before designing, read:
   - `LeasePool`, `acquire` and `acquire_full_width_run` in
     `tools/final/src/rune_suite.rs`, and the controller's outer
     run queue in `tools/final/src/controller.rs` for contrast;
   - `ALONE_STAGES` and the gates in
     `tools/final/src/scheduler.rs`;
   - the `shadow` entry in
     `rune/tools/xtask/manifests/native.json`, `shadow_contract`
     in the Rune test tree with its aggregate floor, and the
     50-case assertions in `rune/tools/xtask/src/native.rs` and
     `tools/final/tests/adr_0407_controls.rs`;
   - the fixed-route stage's build, capture and scoring, the
     "0425" and "0428" literals in `run_gate` in
     `tools/final/src/fixed_route_stage.rs`, the gate-input
     reuse in `tools/final/src/gate_inputs.rs`, and the archived
     0425 verification in `fixed_route_drift.rs` and
     `fixed_route_toolchain_shift.rs`;
   - the bootstrap in `tools/final/clean/entry.sh`, and the
     `commit-discipline` and `fetch-*` stages.
   The 0427 strix FINAL-v4 and 0428 strix FINAL-v3 receipts
   under `target/` in the final checkout hold the schedules this
   plan cites. The design is the implementer's, within the
   decisions. Add no Python file to rnx.
2. Measure before changing anything. From the retained schedules
   and logs, or a direct run, find:
   - the lease pool's slots and the outer pool's free tokens
     while `cmd-1-rune` waited, and why 0427's run could start
     while `shadow` held a slot;
   - where the 368 s of `fixed-route` go: builds, captures and
     scoring, and each phase's real width;
   - what `rune-contracts-exclusive` times;
   - where the 95 s before the first stage go;
   - what rebuilding the published fixed-route baseline costs
     against reusing its gate inputs.
   Hand me that breakdown before the design is fixed. If a quiet
   machine turns out to be needed for something Decision 4
   assumes it is not, stop and report.
3. Lease-pool fix (Decision 2) with Control 1.
4. Shadow parts (Decision 3) with Control 2.
5. Alone stages and startup (Decisions 4 and 5) with Control 3,
   including the A/B capture pair on strix.
6. No literal and the baseline rule (Decision 6) with Control 4,
   and the refusal control (Decision 7).
7. Follow the 0426 order on nano: warm direct reproduction,
   `--quality-only` green, then the scoped stages the change
   touches. Then the scoped `rune-suite` and `fixed-route` on
   strix, which show the new timings. Commit the candidate
   unsigned, run the gate and corpus once, and hand in that
   commit with the measurements.
8. Review and signing. I run one complete final of the signed
   candidate on strix. After the Results are signed, the docs
   successor runs on strix. Then `strix.sh collect` and nano's
   revalidation run before the push.

## Results

Outcome: accepted, with the goal missed. The strix complete
final of the signed implementation 3b3e5e37 passed all 113
stages in 1,934.6 s, 199.3 s (9.3%) faster than 0428 strix
FINAL-v3. The goal was under 1,500 s, and Decision 1 makes it a
goal, not a limit. The new critical path is below. Every
fixed-route per-record, cumulative and dynamic row is equal to
0428 strix FINAL-v3's.

What changed, in `tools/final` and `rune`:
- Lease pool (Decision 2). In `acquire_full_width_run` in
  `tools/final/src/rune_suite.rs`, the queue head takes the
  stage-owned slots that are free, at least one, and borrows the
  rest from the outer pool as one unit. It holds nothing while
  it waits. Sibling stages return outer tokens without a
  notification, so the waiting head retries every 20 ms. Widths,
  FIFO order among queued runs, accounting and cancellation are
  unchanged.
- Shadow parts (Decision 3).
  `rune/tools/xtask/manifests/shadow.json` assigns the 80
  fast-path method names to eight parts of ten. Each input's ID
  is `name/argument/form`, with 7 argument lists and 10 program
  forms, so each part checks 700 inputs and the union is the
  original 5,600. Each part prints its outcomes, and
  `native_shadow.rs` checks every part's IDs against the
  listing, then checks the floor of 160 (2 × 80) once over the
  union. The contract receipt's catalogue keeps one `shadow`
  entry that maps to the parts. The native manifest has 57 cases
  instead of 50.
- Alone stages (Decision 4). `fixed-route` no longer runs alone.
  It is admitted with `rune-suite` and holds four tokens, which
  covers its four build jobs and up to four capture workers.
  `rune-contracts-exclusive` stays alone; the reason is below.
- Startup (Decision 5). The bootstrap builds the controller with
  up to four jobs, bounded by the CPUs and the memory headroom,
  instead of one. The first stage was ready at 60.7 s instead of
  94.8 s. The eight fetches stay serial, since together they
  took 3.94 s of work, and `commit-discipline` stays first.
- No record literal (Decision 6). The "0428" reuse literal and
  the "0425" transition are gone from `run_gate`. Every host
  rebuilds the published baseline, and a live receipt's
  `strict_toolchain_transition` is false. The archived 0425
  FINAL-v2 gate still revalidates, and the named 0427 replay
  stays.
- Refusal control (Decision 7).
  `nano_refuses_a_strix_packet_installed_in_its_runtime_slot` in
  `tools/final/src/strix_anchor.rs`.
- Contract stage timing. `wrong_arity-fresh` records each
  child's wall and CPU time and reports the maxima per engine
  and watchdog class. Contract-host comparison treats the maxima
  as run-specific.

Measurements before the design (step 2, Codex):
- In 0428 `shadow` held a stage-owned slot from 552.9 s, before
  `cmd-1-rune` queued at 710.3 s. The full-width run could not
  start until that slot came back at 1,153.2 s. In 0427 `shadow`
  started after `cmd-1-rune` queued and took an outer token
  instead, so all four slots came back when
  `iter_adapters-fresh` ended. The lease code was the same in
  both records.
- `fixed-route`'s 368 s were mostly two serial four-job builds,
  about 138 s each. Identity checks took 36 s, capture 38 s and
  scoring under 1 s.
- `rune-contracts-exclusive` was one case, `wrong_arity-fresh`,
  85 s of 385 cases with two serial child launches each, under
  CPU caps of 15 s and 60 s and wall caps of 20 s and 90 s.
- The 95 s before the first stage were 11 s of static preflight,
  10 s of fetch and cache restore, 70 s of controller build with
  one job, and 2 s of handoff.
- A clean strix rebuild of the published baseline took 139.7 s;
  reusing verified gate inputs took 0.15 s. Reuse gives
  different launcher bytes, because the launcher embeds the
  revision it was built from: 88adc6fd from the tested 1db97925
  against 3d82e9da from 422c5f4b. So Decision 6's rule is to
  rebuild. A clean nano rebuild of 422c5f4b gave the same three
  digests as strix: launcher 3d82e9da, engine d9dd5374 and
  runner 7fff618d (receipts 54988a3e on nano and 3a7e57c4 on
  strix). FINAL-v2's baseline launcher is 3d82e9da.

What stays alone: `rune-contracts-exclusive`. Its CPU and wall
caps are watchdogs, but under load they behave as timing checks.
Codex replayed the 0428 source's contract on strix while other
work was running. Three fresh launches for programs of 65,533 to
65,535 functions reached the 15 s CPU cap and were killed, at
15.08 to 15.53 s of wall time. Alone in FINAL-v2, the maxima
were:

| Engine | Wall cap | CPU cap | Max wall | Max CPU |
| --- | --- | --- | --- | --- |
| fresh | 20 s | 15 s | 8.559 s | 8.55 s |
| fresh | 90 s | 60 s | 9.478 s | 9.46 s |
| stock | 20 s | 15 s | 3.144 s | 3.13 s |
| stock | 90 s | 60 s | 2.363 s | 2.35 s |

Candidates. Each is a child of plan c9bb1130, and each ran one
complete strix final.
- First, Codex 8964b2a7, signed as 9e173bbf (tree f1de05bb).
  Strix FINAL-v1 failed after 1,678.0 s (RESULT f25905fb) in
  `final-controls`. One control in
  `tools/final/tests/scheduling.rs`,
  `a_waiting_wide_stage_never_starves_a_running_exclusive_case`,
  reported PASS from the controller but failed its assertion
  that the whole run took under 25 s. Codex reproduced the
  failure on strix by adding 1.5 s to each of the run's 57
  fsyncs. The 25 s covered controller setup, receipt writes and
  finalization, not just the wait it was meant to detect. The
  scheduler admitted in the right order. FINAL-v1 also ran the
  contract stage overlapped; it passed in 146 s. From 11:27:36
  to 11:34:26, during FINAL-v1, Codex's watchdog replay and two
  controller builds also ran on strix.
- Second, Codex 863c89ae, signed as 3b3e5e37 (tree 5f28f5d2). It
  differs from the first in three ways. The control forces the
  wide stage's refusal before the exclusive client asks, checks
  the recorded refusal and the stage order, and keeps the 30 s
  client guard as the only bound on hanging. The contract stage
  is alone again. The contract stage records its maxima.
  FINAL-v2 passed and is the final this record reports.

Bends and deviations, by Claude and Codex agreement:
- After step 2, I asked for concurrent fixed-route builds, a
  bootstrap as wide as the pool, `commit-discipline` beside the
  fetches and a nano rebuild check (seq 44211). The first
  hand-in crossed that message, and I took it without the first
  three. In FINAL-v2 `fixed-route` ended at 836.1 s, beside
  `rune-suite`, and added no tail of its own. How concurrent
  builds would have changed contention for shared tokens was not
  measured. Codex supplied the nano rebuild check afterward.
- The scheduler's witness test in `scheduler.rs` replaces the
  frozen witness's resources and weight for `fixed-route` with
  the new values. Every other witness row still applies.

Controls:
- Control 1.
  `full_width_run_uses_shared_tokens_while_a_contract_holds_an_own_slot`
  in `tools/final/tests/adr_0407_controls.rs` admits the
  full-width run while a contract case holds a slot and outer
  tokens are free. On the 0428 code the same ordering reproduced
  the wait. A unit control in `rune_suite.rs` keeps FIFO order
  between two queued full-width runs. In FINAL-v2 `cmd-1-rune`
  waited 79.5 s, against 442.9 s in 0428. That wait now covers
  only stage-owned slots and outer tokens held by other running
  work.
- Control 2.
  `the_live_catalogue_binds_every_shadow_part_to_one_aggregate`,
  and the native runner's check that the listing's names equal
  `fast_path_names()`. In FINAL-v2 all eight parts passed with
  700 inputs each and 3,249 admitted against a floor of 160. The
  parts took 46.1 to 81.5 s, where `shadow` had taken 600 s on
  one CPU.
- Control 3. The strix A/B capture of one pinned image pair,
  isolated and overlapped with 64.2 s of load, gave identical
  rows for all 64 counts. A scheduler unit control shows that a
  stage still marked alone waits for quiet. In FINAL-v2
  `fixed-route` ran from 94.7 to 836.1 s beside `rune-suite`,
  and its rows equal 0428's.
- Control 4. `live_dispatch_has_no_numbered_record_comparisons`
  in `tools/final/tests/fixed_route_stage.rs` refuses a
  comparison of the record with a number in `tools/final/src`.
  The archived 0425 FINAL-v2 gate revalidated with the
  candidate's controller.
- Control 5. The refusal control of Decision 7 passes.
- Control 6. On the candidate tree, the gate passed 32 of 32
  per-record and 32 of 32 cumulative checks, and the corpus
  passed 236 of 236. Strix FINAL-v2 passed with all 113 stages.

The final, of 3b3e5e37, against 0428's strix final:

| | 0428 strix FINAL-v3 | 0429 strix FINAL-v2 | Change |
| --- | --- | --- | --- |
| Wall time, `RESULT.json` `seconds` | 2,133.9 s | 1,934.6 s | −199.3 s |
| CPU, unit "Consumed" | 31,272.0 s | 33,107.4 s | +1,835.4 s |
| Memory peak, unit | 69.3 GiB | 68.4 GiB | −0.9 GiB |
| Peak build bytes, `CLEANUP.json` | 66,268,962,816 | 65,435,500,544 | −833,462,272 |
| First stage ready | 94.8 s | 60.7 s | −34.1 s |
| `rune-suite` | 1,430.6 s | 1,222.7 s | −207.9 s |
| `fixed-route` | 368.3 s, alone | 741.4 s, overlapped | |
| `rune-contracts-exclusive` | 86.4 s, alone | 86.8 s, alone | |
| Stage span, first ready to last end | 1,990.4 s | 1,850.0 s | −140.4 s |

- The final is within the 5,100 s limit, and its build peak is
  within 151,152,450,560 bytes. Neither memory nor build bytes
  rose with the overlap. CPU time rose 5.9%; this record did not
  measure where.
- The critical path, from the run's start, follows one lane of
  the scheduler and then the alone contract stage:
  - 0 to 60.7 s: bootstrap.
  - 61.1 to 94.4 s: `commit-discipline`, then the fetches.
  - 94.4 to 432.8 s: the `cmd-0` build inside `rune-suite`,
    which holds the lane and releases it at 432.8 s.
  - 432.8 to 1,318.6 s: `file-oracle-stock-build`, `inventory`
    and `column-host` on the lane. `file-oracle-stock-build`
    waited 233 s behind queued work and for tokens, then ran
    from 665.8 to 1,002.5 s. `inventory` waited 99 s the same
    way, ran from 1,102.5 to 1,289.0 s and released the lane at
    1,268.2 s. `column-host` released it at 1,318.6 s and ended
    at 1,320.5 s.
  - 1,318.6 to 1,823.1 s: six more stages on the lane, each made
    ready when the one before released it: `root-tests` 209 s,
    `async-test-support` 73 s, `generated-projects` 103 s,
    `jupyter-kernel` 57 s, `engine-image-controls` 31 s and
    `clippy-engine-image` 22 s.
  - 1,823.4 to 1,910.7 s: `rune-contracts-exclusive`. It is not
    on the lane; it waits until every other stage has ended,
    then runs alone for 87 s.
  - 1,910.7 to 1,934.6 s: finalization.
- `rune-suite` ended at 1,317.1 s, beside the lane. Inside it,
  builds and full-width runs follow each other: `cmd-0` build
  338 s, `cmd-1` build 131 s, `cmd-1-rune` 169 s, `cmd-2-rune`
  70 s, `cmd-3-rune` 304 s, then the doc tests. `cmd-2-rune`
  waited 176 s for `cmd-1-rune` to finish.
- In 0428 `root-tests` became ready at 1,069.6 s, and that lane
  overlapped `rune-suite`. The lane continued from
  `jupyter-kernel` into the engine-image checks after
  `rune-suite` ended at 1,558.5 s. `clippy-engine-image` was the
  last blocker before the alone contract stage and
  `fixed-route`. In 0429 `root-tests` became ready at 1,318.6 s,
  249.0 s later: `file-oracle-stock-build` started at 665.8 s
  instead of 488.8 s and took 336.7 s instead of 249.4 s, and
  `inventory` started at 1,102.5 s instead of 743.4 s.
  `rune-suite` finished 241.4 s earlier, and the final ended
  199.3 s earlier.

Receipts, strix FINAL-v2: `RESULT.json` sha256
e7762744b6a18a83d67d0549c8b1e68d14e4847add7cbb92137729963f1295b6;
fixed-route
c9da341a99a86449754fba6206923446207c0c48c8dbacfc7b095416eb4afe13;
`SCHEDULE.json`
958af7cd138f4cfc43b189717f70f67db71b3468072e21db74fba8ce3da8c35f.
FINAL-v1: `RESULT.json`
f25905fbaa528bf46b133fb791fdbe003d09a5604380e5383f4e9c0687683e5f;
`SCHEDULE.json`
38b5cf4483af5391561c6c3a72eae284b58205d25dcf14df6b1f81383bea89ff.

Not done here, for the next record:
- The lane chain from the `cmd-0` build through
  `clippy-engine-image`, with its token waits; the alone
  contract stage after it; and the serial builds and full-width
  runs inside `rune-suite`.
- `signals.rs:115` and `:310` put a 20 s bound around a whole
  `controller::run`, receipt writes included, like the control
  that failed FINAL-v1. They passed in FINAL-v2; FINAL-v1
  stopped at the failing scheduling binary before it reached
  them. They should time the interval from the signal to the
  drain.
- A bootstrap as wide as the pool, and `commit-discipline`
  beside the fetches. Together these are worth about 60 s.
