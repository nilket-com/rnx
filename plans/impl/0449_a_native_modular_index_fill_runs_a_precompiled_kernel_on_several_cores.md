# Implementation plan 0449: A native modular index fill runs a precompiled kernel on several cores

Plan:
plans/adr/0449_a_native_modular_index_fill_runs_a_precompiled_kernel_on_several_cores.md.

## Steps

1. Baseline. On the published base 7600dcd2, build the installed
   runner fresh on nano, pin its SHA-256 before any timed run
   and copy it byte for byte to optiplex. Size pass counts on
   the base from measured process durations. Freeze the
   comparison of Decision 9 by hash in an rnx-bench follower:
   the fill programs for every scored block and sample, their
   inputs and expected checksums with the independent evaluation
   of the formulas, the CPU sets, the pass counts with the wall
   time a role at each limit adds, the session partition with
   each session's budget of at most 45 minutes, the seeded pair
   schedule and the interleaved order within each round, the
   slope and decision rule, the drift check, the launch wrapper
   with its timeout and instruction ceiling, the throttle
   counter records, the per-role drift and split reports, the
   samples with the C reference, the witness and the acceptance
   rules. Before the A/A, run the wrapper's preflight on the
   base and on planted cases, the planted replay and the
   fail-closed plants; then run the A/A on idle optiplex, and
   stop if any fails.
2. Design note before any engine edit, for review. It covers
   recognition of the family and the fields the sealed proof
   records (Decision 2); the guards, where each is checked and
   why a passing guard makes every residue exact (Decision 3);
   the kernel in both variants, the residue computation from a
   job's first row, alignment and tails, how `+ B`, `- B` and an
   absent S or B keep today's results under Decision 4's rule
   including signed zeros, direct stores below 65,536 rows,
   detection and the forced portable mode (Decision 4); the
   participants, job size, split and lease, and the bounds on
   helpers and scratch (Decision 5); the fuel and cancellation
   preconditions and the source of every cell of the final state
   (Decision 6); failure handling (Decision 7); the audit, its
   independently reviewed prototype reference and the functions
   it covers, which pinned functions and fixed-route rows are
   expected to change (Decision 8); and how the witness observes
   the kernel, its variant and the participants without entering
   the timed processes.
3. Controls 2 to 8, frozen before the driver changes: expected
   outcomes from the base's sequential route with native code
   off and on, and, for the new paths (one participant, forced
   portable mode, injected failures, the audit and the Miri
   control), from the decisions and the design note.
4. Feasibility: Controls 2 to 8 on a prototype, then one run of
   each frozen session on idle optiplex with a runner built on
   nano from the prototype commit, stopping on the first failure
   of Decision 9.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the AVX2 variant and
   in forced portable mode, the Miri control, the
   protected-shape audit, the gap_hunt lowering tests and both
   stack-boundary tests, preflight on the signed plan with the
   candidate changes in the worktree, the targeted packed_array
   root integration test, the index fill tests, the ADR 0444
   reduction and embedding tests, the ADR 0445 writer tests, the
   ADR 0446 and 0447 count tests, the ADR 0448 iterator tests, a
   `no_std` build and the standalone xtask native suite, and
   verify the source inventory against the base. Add no Python
   file to rnx. Commit the complete candidate unsigned,
   including its controls. Run the fixed-route gate on nano,
   then, after the gate passes, the corpus in both modes, and
   one run of each frozen session of the comparison on idle
   optiplex with the installed runner built on nano from that
   commit, stopping on the first failure; record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit with the command and result of every pre-hand-off
   check. A replacement unsigned candidate requires fresh
   scores.
6. Review, signing, one complete final on nano, Results.
