# Implementation plan 0409: A test stage compiles on one token and runs on four

Status: Proposed

Paired ADR:
../adr/0409_a_test_stage_compiles_on_one_token_and_runs_on_four.md.

1. Baseline. From 0408 FINAL-v1 record the per-stage schedule,
   the exact commands, lanes and test inventories of the 13
   two-phase stages and the four moved stages, and the excess
   reservation of Decision 6, and send them before any change to
   the final tool.
2. Replay and freeze. Replay the exact bundle on 0408 FINAL-v1
   and 0407 FINAL-v2 with nested borrowing at 1.0 and 1.5 and
   observed nested demand: queue-to-grant delays of each run,
   the last producer reaching the alone barrier, wall, CPU,
   build bytes and memory. Freeze the admission order of
   Decision 5 and the stage list from it. If a queued run can
   still be held pending through the critical tail, stop and
   report the bounded priority or drain policy before coding it.
3. The change and its controls. Before hand-off run fmt, Clippy
   of the changed crates, the final tool's tests, the budget
   tool's tests if it changed, preflight, a run of the real
   `final-controls` entry in a final's environment and
   jobserver, and a scoped run of the 13 two-phase stages and
   the four moved stages on a host with no timed work whose test
   names and counts equal 0408 FINAL-v1. Add no Python file.
   Commit the complete candidate unsigned and hand in that
   commit. A replacement candidate repeats these checks.
4. Review, signing, one complete final, Results.
