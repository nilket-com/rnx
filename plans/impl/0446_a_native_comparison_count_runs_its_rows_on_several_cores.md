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
