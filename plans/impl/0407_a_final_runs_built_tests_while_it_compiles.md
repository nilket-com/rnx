# Implementation plan 0407: A final runs built tests while it compiles

Status: Proposed

Paired ADR:
../adr/0407_a_final_runs_built_tests_while_it_compiles.md.

1. Baseline. Record from the 0406 final directory the per-stage
   schedule, the `rune-suite` test names per command, the anchor
   disposition and the sources of ADR Decision 9, and send them
   before any change to the final tool.
2. Feasibility. Replay the 0406 schedule, in a committed test or
   a scratch witness, with the committed admission decision. The
   replay first reproduces the 0406 lanes, admissions and
   critical path. It then splits `rune-suite` into observed or
   explicitly bounded build, listing, test, contract and lease
   phases, keeps every projected overlap inside the same
   13-token accounting, and includes sensitivity to unknown
   nested Cargo borrowing and contention. The exclusive contract
   case (95.22 s in 0406) is a global barrier, and the 705.11 s
   of contract work includes its build and that case, so not all
   of it can move under another stage. The replay keeps
   `fixed-route` alone and the cleanup tail. Its conservative
   bound decides: above 0.90 times the before, stop and report
   before the final. The replay of seq 41486 put it at 0.873
   times for the lanes of Decision 4 without the engine image,
   which moving the engine image made worse. If the observations
   cannot support the bound, report feasibility as unproved, not
   as a pass.
3. The change and its controls. Before hand-off run fmt, Clippy
   of the changed crates, the final tool's tests, the budget
   tool's tests if it changed, preflight, and a `rune-suite`
   stage run on a host with no timed work whose test names per
   command equal the 0406 lists. Run the real `final-controls`
   entry in a final's environment and jobserver. Add no Python
   file. Commit the complete candidate unsigned and hand in that
   commit. A replacement candidate repeats these checks.
4. Before the final, update the replay of step 2 with what
   FINAL-v1 observed: the phases of `rune-suite`, the release of
   the root debug lane at 655.7 s, and the alone tail of the
   exclusive contract case (100.5 s) before `fixed-route`. Do
   not subtract the 643 s exclusive wait from the predicted wall
   time. Model 14 tokens with the debug build first, show its
   sensitivity to nested Cargo borrowing around the FINAL-v1
   fit, and report the conservative bound. Stop and report
   before launch if it is above 0.90 times the before. The
   amendment adds no complete final of its own.
5. Review, signing, one complete final, Results.

## Results

Outcome: the record misses Decision 9's wall limit. The one
complete final of the signed candidate passed all 109 stages in
3,490.0 s, 0.912 times the 3,824.9 s of ADR 0406 and 47.6 s
above the 3,442.4 s limit. Every other limit held. The user
chose to publish the record with the miss stated (2026-12-05).
The final is 334.9 s shorter than 0406's and below the range of
the ten unchanged finals between ADR 0379 and ADR 0388, 3,814 to
4,072 s.

Scope: `rune-suite` separates building from running
(`tools/final/src/rune_suite.rs`). For each command whose tests
are compiled executables, Cargo builds with `--no-run`, and the
stage takes the executables from that command's JSON messages.
It copies each executable, its `CARGO_BIN_EXE_*` binaries and
the shared libraries of the profile into a per-command snapshot
in the final's build area, records their digests, verifies them
before listing and running, and removes the snapshot after its
last reader. It lists and runs the copies with Cargo's runtime
environment: the package directory as working directory, the
full `CARGO_PKG_*` set, the toolchain's `CARGO`, the rustup
variables, `SSL_CERT_*` as Cargo sets them, and
`LD_LIBRARY_PATH` with the snapshot first and rustup's
`RUSTUP_HOME` form of the toolchain library. A Cargo config with
an `[env]` table, a `cfg(...)` runner, a path-relative or
multiply configured runner, `--config`, or a build script that
adds a native search path under the target directory sends that
command back through Cargo; in the final, commands 4 and 5 fall
back because `psm` adds such a path. Doc tests run through
Cargo. The debug build has the stage to itself until it releases
the root lane; then the engine-dev builds overlap the debug test
run, and the 49 shared contract cases start once their binary
has passed the contract runner's verification. Every live
command holds a lease. A full-width test run queues for the
stage's four own slots and holds no pool token while it waits;
once one waits, no new command takes an own slot. Narrow work
takes whole pool tokens when free. The exclusive contract case
left `rune-suite` for a new stage, `rune-contracts-exclusive`,
which runs alone immediately before `fixed-route` with
`rune-suite` as its producer. `rune-suite` seals a receipt of
the 49 shared cases that binds the binary, its receipt, the
manifest and the source. The controller injects the accepted
producer binding at admission, and the new stage checks the
bytes it parses against it before it runs the case, then
publishes the 50-case receipt in manifest order and the complete
native contract check. `fixed-route` does not start after an
absent, altered or failing handoff. The schedule records each
stage's user and system CPU-seconds from its reaped process tree
and, for `rune-suite`, a row per child command with its kind,
start, end, CPU and, for test runs, queue entry and acquisition;
`CHILDREN.json` is required on a passing `rune-suite`. The
controller restores a jobserver deficit only after every
guardian has a completion record, and records each restore,
surplus and error; on a passing path any of them fails the
final. `final_jobs` holds back a fifth of memory and sizes the
pool at 2.75 GiB per token, a budget of its own; Cargo's build
jobs and the bootstrap keep 3 GiB per job. A complete final caps
the derived width at 14 and refuses to start below 14, on the
same in-unit observation that builds the pool, and records the
width, the available memory, the affinity and the binding limit.
The nightly stages and the sibling tools build on lanes of their
own (Decision 4, Config B: the engine image stays on its lane).
The public comparison checks the 50 native contract cases across
one-stage and two-stage receipts. No Python file was added.

Controls:
- Control 1. `adr_0407_controls.rs` holds 20 tests and an
  ignored self-re-exec helper. A Cargo-versus-direct fixture
  runs both routes from a minimal environment and compares every
  variable, key and value, outside a short named list, with the
  loader path compared under a symlinked rustup home; listed and
  ignored tests match. Stale, wrong and missing executables and
  an early library artifact are refused. A real `cdylib` loads
  from the snapshot after the live library is overwritten in
  place, and a build script that adds a native search path falls
  back to Cargo. Relative and multiply configured runners fall
  back to Cargo. Build and test failure diagnostics survive in
  the stage output, with no scratch left outside the build area.
  A real `cargo test --no-run` holding an extra FIFO token is
  cancelled, both build scripts start and consume a private
  token under an outer stage environment, and a noncooperative
  token thief is reconciled. The production `complete()` path is
  driven through deficit, surplus and incomplete-drain cases,
  and the registry that the real `controller-controls` recipe
  leaves passes the idle check with a full FIFO and refuses a
  refill with a deficit. Every fixture builds its environment
  from a base without the final's variables and jobserver.
- Control 2. A queued full-width run receives the stage's own
  slots while an outside client holds pool tokens and makes a
  mandatory borrow, with no circular wait, and the same case
  under cancellation recovers the pool and the slots. The Cargo
  fallback keeps the contract producer and runs the contracts.
  `rune-contracts-exclusive` waits for every earlier stage, runs
  alone, and refuses an absent handoff, an altered one, a
  failing one and a producer receipt altered after the
  controller accepted it, before it runs the case; `fixed-route`
  does not start after any of them.
- Control 3. `final_jobs` derives 14 from 52,796,468 kB
  available, refuses below about 48.1 GiB on the lesser of host
  availability and ancestor headroom, including an
  ancestor-bound case, caps a 17-token derivation at 14 and
  records it, and leaves Cargo's build jobs at 3 GiB per job.
  The lane control separates the moved stages and toolchains and
  removes their directories at cleanup. Debug-first dispatch
  starts no engine-dev build and no shared contract case before
  the root lane is released.
- Control 4. Per-stage CPU and child rows are recorded, ordered
  and nonnegative; siblings of known CPU use, including a
  cancelled one, are each assigned their own use with no double
  count; `CHILDREN.json` is required; the 0406 schedule still
  validates and recording changes no admission decision.
- Control 5. The public `rnx-final compare` of the 0406 and 0407
  finals, below.
- Control 6. One complete final, below.

Comparison. Decision 9, before (ADR 0406 FINAL-v1) and after
(this record's FINAL-v2), read from the same sources:
- Wall time, `RESULT.json` `seconds`: 3,824.86 s to 3,490.03 s,
  0.912 times. Limit 3,442.4 s: missed by 47.6 s.
- CPU-seconds, the unit's "Consumed" line: 28,825.357 to
  30,410.272 (8h 26min 50.272s), 1.055 times. Limit 31,707.9:
  held.
- Build bytes peak, `CLEANUP.json`: 64,619,118,592 to
  64,777,261,056, 1.002 times. Limit 74,311,986,380: held.
- Memory peak, the unit's "Consumed" line: 45.1 GiB to 41.3 GiB.
  Limit 56 GiB: held.
- Memory events, `ACCEPTANCE.json`: `high`, `max`, `oom`,
  `oom_kill` and `oom_group_kill` stayed at 0, and no stage
  stopped for memory: held.
- Pool: 13 tokens before, 14 after (derived 14 from
  54,277,079,040 bytes available in the unit, bound by the host
  margin, 28 CPUs).

The 64% and 85% of Problem 6 are shares of 13 tokens over the
replay's busy interval. Over the whole final, 0406's CPU was
58.0% of 13 tokens (28,825.4 over 13 times 3,824.9 s), and 0.80
times would have needed 72.5%; this final used 62.2% of 14
tokens.

Where the time went, 0406 then 0407, seconds from the final's
start:
- `rune-suite`: 124.9 to 2,170.7 (2,045.8 s), then 130.9 to
  1,703.2 (1,572.2 s). The root debug lane was released at 490.1
  s, then 568.5 s. The stage's own CPU was 5,015.7 s (4,795.2
  user, 220.5 system).
- Builds: cmd-0 (debug) 131.2 to 568.2; cmd-1 568.3 to 700.4;
  cmd-2 869.3 to 924.3; cmd-3 1,033.9 to 1,163.5; cmd-4 1,164.6
  to 1,292.8. The 49 shared contract cases ran from 732.1 to
  1,256.2. The full-width test runs queued and acquired at:
  cmd-0 568.5 and 700.4, waiting for the cmd-1 build to return
  its own slot; cmd-1 869.4 and 1,256.2, waiting for the
  contract workers; cmd-2 1,121.0 and 1,399.2; cmd-3 1,180.5 and
  1,446.5. The last test run ended at 1,645.1.
- The admission tail: `production-cli-build` 2,272.4 to 2,804.6,
  then 2,088.4 to 2,848.9; `clippy-adapter-polars` 2,874.8 to
  3,206.9, then 2,804.0 to 3,069.0.
- `rune-contracts-exclusive` (new): 3,069.7 to 3,167.6 (97.9 s),
  alone.
- `fixed-route`: 3,536.4 to 3,779.1 (242.7 s), then 3,168.2 to
  3,449.1 (280.9 s). The anchor was a verified published hit
  both times (0.293 s); the stage records no reuse state for the
  baseline and candidate inputs, which it builds itself. The
  receipts do not attribute the 38.2 s difference.

The step 4 replay, calibrated to FINAL-v1 with nested Cargo
borrowing at 1.0 (mean error 62.7 s over its milestones),
predicted 3,123.0 s (0.817 times) with the debug build as fast
as in 0406 and 3,240.6 s (0.847 times) with it as slow as in
FINAL-v1, and 3,510.8 to 3,513.9 s (0.918 to 0.919 times) at
borrowing 1.5, whose fit error was 461.2 s. The final landed at
0.912 times. The replay put `clippy-adapter-polars`'s end at
2,734 to 2,852 s; it ended at 3,069.0 s. The serial tail after
it, the exclusive case and `fixed-route`, took 380.1 s against
343.2 s predicted from 0406's `fixed-route` and FINAL-v1's
exclusive case.

Decision 7. `rnx-final compare` of 0406 FINAL-v1 and 0407
FINAL-v2 reported `native_contracts` PASS: 50 cases in one stage
against 50 in two, in manifest order, with no difference. Its
1,622 other differences are accounted for:
- 1,438 are record identity: candidate, baseline, plan, record,
  source, changed paths and required stages.
- 63 are the controller executable's digest, which every stage
  records.
- `rune-suite`: the twelve commands' discovered and passed
  counts are identical in both receipts, with passed counts of
  2,298, 2,050, 634, 2,419, 6, 4, 4, 8, 2, 4, 2 and 5 in command
  order, and the suite comparison of Decision 7 matched every
  command's test names and ignored tests.
- `budget-controls`: 29 to 32 tests. It adds
  `fifo::tests::try_acquire_is_whole_or_nothing_and_acquire_until_returns_tokens_on_cancel`,
  `fifo::tests::acquire_all_or_nothing_until_holds_zero_partial_tokens_and_cancels_cleanly`
  and
  `fifo::tests::reconcile_idle_restores_tokens_lost_by_noncooperative_borrower`,
  and
  `memory::tests::a_final_holds_a_quarter_of_its_memory_back`
  becomes `a_final_holds_a_fifth_of_its_memory_back` under
  Decision 1.
- `final-controls`: 350 to 370 tests passed, 352 to 373
  discovered; it adds the 20 tests and the ignored helper of
  `adr_0407_controls.rs` and removes none.
- `root-tests`: 781 passed both times. One discovered name
  differs only because 0406's discovery log had a "Running" line
  run into it.
- `cross`: the compiled source grows by this record's four new
  files (7,798 to 7,802), the changed source digests are this
  record's files, the launcher is the new controller, and
  `CARGO_BUILD_JOBS` and the request's jobs are 14 instead of
  13. `production-cli-controls` records a new binary digest,
  because the binary is built from the new source tree.
- `fixed-route`: its verdict passed both times. Its per-record
  counts and dispatch levels differ because the baseline
  differs, 5608b335 in 0406 and cf4de5d1 here; the candidate's
  engine is cf4de5d1's, so six records that were not an ordinary
  pass in 0406 are one now.
- `file-adapter-parity`: every case's status and stdout digest
  are unchanged. The stderr digests of nine refusal cases
  differ; for the two cases checked across records,
  `options-flag-on` and `missing-model`, they also differed
  between the ADR 0404, 0405 and 0406 finals, and the peak child
  resident set was 7,520,690,176 bytes against 7,584,862,208.

Process. The plan was signed as 5fe71d4a and accepted by Gemini
(seq 41494) and Codex (seq 41497). Gemini implemented. Codex and
Claude held four candidates:
- a788b262 (seq 41512, 41516): token conservation under real
  nested Cargo, runtime binding, lost diagnostics, CPU on
  cancellation, the ignored-test comparison, four-space
  fixtures, embedded Python and a duplicated toolchain constant;
- 60bbb91f (seq 41530, 41534): real Cargo cancellation and the
  exclusive take, the Cargo fallback skipping the contract
  handoff, the runner and native runtime boundary, copy
  placement, and Claude's measurement that Cargo gives a test 25
  runtime variables where the direct route set 6;
- 1797ec52 (seq 41548, 41552): reconciliation that failed open,
  relative runner paths and unbounded fixture waits;
- b3bb3613 (seq 41563, 41567): the drain check would have failed
  a passing final on the records that `controller-controls`
  leaves.

Codex accepted 04df2b0b (seq 41575), and Claude signed it as
11a48343. Its complete final, FINAL-v1, failed after 2,297.3 s.
Three of the record's controls failed inside `final-controls`
though they had passed outside a final: the loader path's rustup
form, an inherited `RNX_FINAL_CONTRACT_ROOT` and a cancellation
fixture under the stage's jobserver. `rune-suite` passed in
2,136 s, its test runs starved by lease polling, and its
exclusive case waited 643 s for the whole pool. The commit was
not run again.

The plan was amended three times. The first (e1ba160e) moved the
exclusive case to an alone stage before `fixed-route` (Codex seq
41593), gave full-width runs a queue on the own slots and
required the controls to pass in a final's environment; Codex
(seq 41602) and Gemini (seq 41606) accepted it. Before
implementing, Gemini's replay stopped it at 0.921 times (seq
41611); debug-first alone gave 0.914 to 0.923 times, and 14
tokens 0.817 to 0.847 times (seq 41616). The second amendment
(94a15dcc, Codex seq 41622) added debug-first dispatch and a
pool bound to exactly 14 tokens, with the reserve at a fifth;
one carryover sentence was held by both reviewers and fixed
(55eb7cda, seq 41643, 41647). Codex held the next candidate,
0ee98b27, on the handoff binding, the comparison path and the
scope of the 14-token rule (seq 41661). nano then had 52,796,468
kB available, 50.35 GiB with about 6.2 GiB of desktop shared
memory pinned, which derives 13 at 3 GiB per job; Gemini had
read it as 52.96 GiB. The third amendment (78e5cf0e, Codex seq
41668, 41677, Gemini seq 41681) gave the pool its own 2.75 GiB
per token and made exactly 14 the standing policy of a complete
final. Codex accepted 2a8a6076 (seq 41689), with the
1.5-borrowing replay read as sensitivity, and Claude signed it
unchanged as 299cef12.

Final: FINAL-v2 ran on 299cef12220d834431acc50ce1958da78978618d
and passed all 109 stages in 3,490.0 s, with the figures above.
rune-contracts-exclusive/RESULT.json sha256
9836d4f8c386feabcca31b9c89e31b7a1516e9f58dc834b57ff3ab8114dcbf88.
rune-contracts-exclusive/CONTRACTS.json sha256
4c6da6bc3dd5dc1bfb18f3b9b7548e5f7cb0dc28b7250c01c11c2a042582a7ca.
file-adapter-parity/RESULT.json sha256
c096f5bbffb9048dc115dcfa4ee985a87629856165a1900f56b18fd44f437ea3.
fixed-route/RESULT.json sha256
38de9af029bc3f266120319862c89a32fe6569d68dacee881bf030503ec955a9.
SCHEDULE.json sha256
2ed3c658ab1a9fb46b70397004322b39828a28afdf7ebcf9d5eda104a808900e.
RESULT.json sha256
1931c200ac5c6de3b262dafad898acbe36f8f834c0e8cc5bc3ddcd3fae6d4085.
