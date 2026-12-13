# Implementation plan 0444: Array sum and dot reduce their chunks on several cores

Plan:
plans/adr/0444_array_sum_and_dot_reduce_their_chunks_on_several_cores.md.

## Steps

1. Baseline. On the published base 7bb75d49, build the installed
   runner and freeze the comparison of Decision 9 by hash in an
   rnx-bench follower: the programs at both methods and every
   size with their expected checksums, the CPU sets, the pass
   counts, the seeded pair schedule, the wall-time slope and
   counter group, the decision rule, drift check and split
   report, the calibration reducer with its source hash, and the
   acceptance rules. Run the planted replay of Decision 9, then
   the A/A on idle strix, and stop if either fails.
2. Design note before any engine edit. The note reviewed under
   the fourth signing (SHA-256
   072c02d6f875240ea1cd0988f537ee5b4e37471b46d7952d10951fd18f03a84a)
   carries forward unchanged, since this revision changes only
   the measurement. It covers: the participant computation of
   Decision 2 and its upper bound, the group size and tree merge
   of Decision 3, the threshold of Decision 4, the allocation
   bound and thread lifetimes of Decision 5, the embedder
   setting of Decision 6, the fuel, cancellation and panic
   behavior of Decision 7, the `no_std` behavior, which pinned
   functions and fixed-route rows are expected to change and
   why, and how the witness of Decision 9 counts participants
   without entering the timed processes. Send it for review.
3. Controls 2 to 5, frozen before the reducer changes: expected
   outcomes of existing behavior taken from the base and the
   scalar reference, and those of the new paths (failed thread
   creation, panics, the embedder limit, the shared helper
   budget, builds without `std` and the Miri control) taken from
   the decisions and the design note, since the base lacks those
   paths. The controls frozen and reviewed under the fourth
   signing (manifest SHA-256
   b0aaaa1f7ebf5fd84131d07dd98cb7d47593e85373428a134ec9ba4181febb8a)
   carry forward unchanged.
4. Feasibility, per Decision 9, in its order: Controls 2 to 6 on
   a prototype, then one bounded prototype session on idle
   strix. Stop if the session fails Decision 9.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code, the Miri control, the
   gap_hunt lowering tests and both stack-boundary tests,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the ADR 0440 reduction tests and documentation tests,
   the ADR 0439 registration documentation tests, the embedding
   tests, a `no_std` build, the standalone xtask native suite,
   and verify the source inventory against the base. Add no
   Python file to rnx. Commit the complete candidate unsigned,
   including its controls. Run the fixed-route gate on nano,
   then, after the gate passes, the corpus in both modes, and
   the frozen comparison on idle strix with the installed runner
   built from that commit, record the source commit and runner
   SHA-256 with both receipts, and hand in that commit with the
   command and result of every pre-hand-off check. A replacement
   unsigned candidate requires fresh scores.
6. Review, signing, one complete final on strix, Results.
