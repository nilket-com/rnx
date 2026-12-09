# ADR 0429: The strix final runs in twenty-five minutes

Status: Proposed

Base: published 422c5f4b (ADR 0428).

## Problem

1. Since ADR 0428, each record runs one complete final, on
   strix. Its FINAL-v3 took 2,133.9 s of wall time and 31,272 s
   of CPU time. Strix has 30 usable CPUs, so it was about half
   busy. Its schedule (`SCHEDULE.json`, times from the run's
   start):
   - 0 to 95 s: bootstrap, before any stage.
   - 95 to 128 s: `commit-discipline`, then the eight `fetch-*`
     stages, one at a time.
   - 128 to 1,559 s: `rune-suite`, the long pole. The other
     stages of this window ended by 1,572 s.
   - 1,559 to 1,629 s: `rune-clippy`, `engine-image-controls`
     and `clippy-engine-image`.
   - 1,629 to 1,717 s: `rune-contracts-exclusive`, alone, for 87
     s.
   - 1,717 to 2,085 s: `fixed-route` alone for 368 s, using
     about 1,122 CPU-seconds, about three CPUs on average.
   - 2,085 to 2,134 s: finalization.
2. Inside `rune-suite`, the `shadow` contract case
   (`experimental_core::tests::gap_hunt::static_methods::shadow_contract`,
   manifest weight 361) is one test that ran 600 s on one CPU,
   from 552 to 1,153 s.
3. `rune-suite` took 1,430.6 s on strix in 0428 against 1,246.9
   s in 0427, and on nano 1,973.1 s against 1,736.4 s. The wait
   is in the suite's own lease pool in
   `tools/final/src/rune_suite.rs`, not in the controller's
   outer queue. Contract cases take one stage-owned slot each
   through `LeasePool::acquire(1)`. A library test run asks for
   the full width, and `acquire_full_width_run` waits until
   every stage-owned slot is free, without borrowing idle tokens
   from the outer pool. In 0428 strix FINAL-v3, `cmd-1-rune` was
   listed at 710 s and acquired its slots at 1,153 s, about 22
   microseconds after `shadow` returned. The three library test
   runs, 342 s together, then ran in series after it. In 0427
   the same run also waited behind a contract case,
   `iter_adapters-fresh`, until 781 s, then ran while `shadow`
   was running. Step 2 explains the difference.
4. The final tests record numbers. `run_gate` in
   `tools/final/src/fixed_route_stage.rs` skips gate-input reuse
   when the record is "0428", and it still carries ADR 0425's
   toolchain transition, keyed on the record "0425". ADR 0428
   also left the refreshed nano anchor binding without a
   committed refusal control. Codex showed the refusal live in
   review, with receipt 5017dd7f.

## Decision

1. Goal: the strix complete final finishes in under 1,500 s,
   with the same 113 stages and the same checks. Only the
   `shadow` split of Decision 3 changes the contract-case
   inventory, as that decision states. The goal is not a limit.
   A final that passes above 1,500 s publishes, and the Results
   show the new critical path. The 5,100 s limit and the
   build-byte limit in `plans/impl/0338-final-limits.json` stay.
   The Results report any rise in memory peak or build bytes
   from the added overlap.
2. A full-width library test run no longer waits for an
   unrelated one-slot contract case. The fix is in the suite's
   lease pool. It tells stage-owned slots from shared tokens
   available in the outer pool, and it can cover a full-width
   run's width while an unrelated contract case still holds a
   slot. The declared widths, FIFO priority for queued work,
   token accounting and cancellation stay as they are. Weights
   are not tuned to fit this one schedule.
3. `shadow` runs in parts. Its work is split into independent
   contract cases that run in parallel on the pool:
   - Every generated input gets a stable ID, and each part names
     the IDs it checks. The union of the parts is exactly the
     original input set, with none lost or duplicated.
   - Each input keeps the original treatment: an admitted input
     is checked as admitted, and a refused input as refused,
     with the same expected results.
   - The aggregate invariant stays: across all parts, the
     admitted count is at least `2 * fast_path_names().len()`.
     It is checked once, over the union, by a final step that
     reads every part's result.
   - The manifest lists the parts. The contract receipt keeps
     one logical `shadow` entry that maps to its parts and
     carries the aggregate result. The 50-case assertions in
     `rune/tools/xtask/src/native.rs` and
     `tools/final/tests/adr_0407_controls.rs` change to the new
     count with that mapping.
4. The two alone stages give up what does not need a quiet
   machine.
   - For `fixed-route` and `rune-contracts-exclusive`, the
     implementer establishes which checks depend on a quiet
     machine. Exact Valgrind instruction counts under the fixed
     meter do not.
   - Work that does not need quiet, such as builds, preparation
     and independent count captures, runs in parallel inside the
     stage or before it, on the shared pool.
   - Only checks that measure time stay alone. Whatever stays
     alone is named in the Results, with the reason.
   - An overlapped phase takes a lease in the shared pool that
     covers its real width. Today `fixed-route` has a one-token
     stage weight, while its paired builds request four jobs and
     its vector capture can run four workers.
   - Overlap must not change a count. This is proved by an A/B
     pair on strix: the same pinned baseline and candidate image
     descriptors are captured once isolated and once
     deliberately overlapped with other load, the overlap is
     shown by timestamps, and the count rows are identical. The
     numbered gate keeps its provenance, its bands and its
     anchor.
5. Startup. The implementer measures the 95 s before the first
   stage and the 33 s of serial `commit-discipline` and
   `fetch-*` stages, and removes waits that no check needs.
   Running the eight fetches together is one candidate. Each
   check still runs once, from the same clean clone.
6. No record literal. Live dispatch does not test the current
   record's number. The "0428" reuse literal goes, and so does
   the "0425" exception in `run_gate`. Read-only verification of
   archived receipts stays: the 0425 FINAL-v2 strict-transition
   gate is still recomputed and bound by
   `fixed_route_drift::revalidate_receipt` and
   `fixed_route_toolchain_shift`, and the named 0427 replay mode
   stays. One rule chooses the fixed-route baseline for every
   record. It either always rebuilds the published baseline or
   reuses verified gate inputs. Reused inputs carry the commit
   that built each binary, and the receipt names it. The rule
   gives the same baseline bytes on any host that runs it, so a
   later requalification under ADR 0427 Decision 4 is not
   affected by a host-local reuse. The implementer chooses the
   rule from the step 2 measurement and states its cost.
7. A committed unit control shows that nano's refreshed anchor
   binding refuses a strix capture installed in nano's slot, as
   Codex's live check did.

Out of scope:
- the stage set, and the checks and their expected results,
  apart from the `shadow` split's inventory change;
- the bands, the anchor, the pinned runtime and the comparison
  contract;
- the nano dev loop's own speed;
- splitting stages across hosts.

One complete final of the signed candidate runs on strix. The
Results report its wall time, CPU time, memory peak and build
bytes against 0428 strix FINAL-v3: 2,133.9 s, 31,272.0 s, 69.3
GiB and 66,268,962,816 bytes. They also report the new critical
path, stage by stage.

## Controls

1. Lease pool. A unit control drives the real full-width path
   through `LeasePool` while an unrelated one-slot contract case
   holds a slot and shared tokens are free. The run is admitted
   at once. The same control fails on the 0428 code. Other
   controls keep FIFO order for queued work, token accounting
   and cancellation.
2. Shadow parts. A committed listing maps every stable input ID
   to one part, with the union equal to the original input set.
   Every part passes, the aggregate floor check passes, and the
   receipt's logical `shadow` entry maps to the parts.
3. Alone stages. The A/B pair of Decision 4 shows identical
   count rows with the overlap visible in timestamps. Unit
   controls show that each overlapped phase's lease covers its
   width and that a stage still marked alone waits for quiet.
4. No literal. A check refuses a comparison of the current
   record with a literal in `tools/final/src`. The archived 0425
   FINAL-v2 gate still revalidates. Unit controls cover the
   baseline rule's paths. If it reuses, a mismatched identity
   rebuilds, and the receipt names the commit that built each
   reused binary.
5. The refreshed-binding refusal of Decision 7.
6. The gate and corpus on the candidate pass, and the strix
   complete final passes with all 113 stages.
