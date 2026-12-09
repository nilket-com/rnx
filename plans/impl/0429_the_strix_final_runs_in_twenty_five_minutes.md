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
