# Implementation plan 0450: Independent native writers of one or two packed sources run live on several cores

Plan:
plans/adr/0450_independent_native_writers_of_one_or_two_packed_sources_run_live_on_several_cores.md.

## Steps

1. Baseline. On the published base 95b1db74, build the installed
   runner fresh on nano, pin its SHA-256 before any timed run
   and copy it byte for byte to optiplex. Size pass counts on
   the base from measured process durations. Freeze the
   comparison of Decision 9 by hash in an rnx-bench follower,
   signed before any score cites it: the AXPY, compound and
   Horner programs for every scored block and sample, the
   original showdown programs for the witness and the samples,
   their inputs and expected checksums with the independent
   evaluation of the formulas, the CPU sets, the pass counts
   with the wall time a role at each limit adds, the session
   partition with each session's budget of at most 45 minutes,
   the seeded pair schedule and the interleaved order within
   each round, the slope and decision rule, the drift check, the
   launch wrapper with its timeout and instruction ceiling for
   each role and form and the longer timeout for untimed runs,
   the throttle counter records, the per-role drift and split
   reports, the samples with the C reference, the witness and
   the acceptance rules. Before the A/A, run the wrapper's
   preflight on the base and on planted cases, the planted
   replay and the fail-closed plants; then run the A/A on idle
   optiplex, and stop if any fails.
2. Design note before any engine edit, for review. It covers the
   independent classification, the fields it seals, how it
   refuses carries, mutable entry reads, destination reads and
   foreign indexes, and the precedence of the existing AXPY,
   fused and carried proofs and why they and the one-source
   carried admission are unchanged (Decisions 1 and 2); the
   scalar live audit, every property it proves, how it matches
   value dependencies in optimized code, the blocks it covers
   and the route a loop keeps when it fails (Decision 3);
   admission, the threshold, the tiles, the participants,
   whether writers with tracked or dynamic state take the
   parallel path, and the bounds on helpers and scratch
   (Decision 4); the thread-safety argument for every admitted
   shape and the floating-point environment (Decision 5); the
   fuel and cancellation preconditions and the source of every
   cell of the final state (Decision 6); failure handling
   (Decision 7); which existing tests change and why, and which
   pinned functions and fixed-route rows are expected to change
   (Decision 8); and how the witness observes the route and the
   participants without entering the timed processes.
3. Controls 2 to 6, frozen before the driver changes: expected
   outcomes from the checked engine with native code off and
   from the base's sequential live run where one exists, and,
   for the new paths (forced participants, injected failures,
   the audit plants and the Miri control), from the decisions
   and the design note.
4. Feasibility: Controls 2 to 6 on a prototype, then one run of
   each frozen session on idle optiplex with a runner built on
   nano from the prototype commit, stopping on the first failure
   of Decision 9.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code, the Miri control, the
   audit plants, the gap_hunt lowering tests and both
   stack-boundary tests, preflight on the signed plan with the
   candidate changes in the worktree, the targeted packed_array
   root integration test, the ADR 0444 reduction and embedding
   tests, the ADR 0445 writer tests, the ADR 0446 and 0447 count
   tests, the ADR 0448 iterator tests, the ADR 0449 fill tests,
   a `no_std` build and the standalone xtask native suite, and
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

