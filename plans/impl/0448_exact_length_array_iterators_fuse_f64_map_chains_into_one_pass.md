# Implementation plan 0448: Exact-length array iterators fuse f64 map chains into one pass

Plan:
plans/adr/0448_exact_length_array_iterators_fuse_f64_map_chains_into_one_pass.md.

## Steps

1. Baseline. On the published base 41245327, build the installed
   runner fresh on nano, pin its SHA-256 before any timed run
   and copy it byte for byte to optiplex. Size pass counts on
   the base from measured process durations. Freeze the
   comparison of Decision 8 by hash in an rnx-bench follower:
   the programs for every scored block and sample in today's
   form and in the iterator form, their inputs and expected
   checksums with the independent reference for the compound
   sum, the CPU sets, the pass counts, the session partition
   with each session's budget of at most 45 minutes, the seeded
   pair schedule and the interleaved order within each round,
   the slope and decision rule, the drift check, the launch
   wrapper with its timeout and instruction ceiling, the
   per-role drift and split reports, the samples, the witness
   and the acceptance rules. Before the A/A, run the wrapper's
   preflight on the base and on planted cases, the planted
   replay and the fail-closed plants; then run the A/A on idle
   optiplex, and stop if any fails.
2. Design note before any engine edit, for review. It covers the
   library type, its functions and errors (Decision 1); the
   input handles and the borrow a terminal holds (Decision 2);
   the chunked order of `sum` and how the library and every
   fused path share it (Decision 3); recognition and guards, the
   eligibility limits, the checked fused pass and how the path
   choice stays identical with native code off and on (Decision
   4); the generated pass, its lanes, tail and division, and how
   it plugs into ADR 0444's dispatch and ADR 0445's lease
   without changing their rules (Decision 5); the order of
   checks, charges, cancellation and failure handling (Decision
   6); how checked lowering refuses every other chain without
   changing any other type's method dispatch (Decision 7); which
   pinned functions and fixed-route rows are expected to change;
   and how the witness observes the route and the participants
   without entering the timed processes.
3. The library path, implemented first in the stock VM with
   checked lowering refusing every `ArrayIter` chain, with
   Controls 3 to 5 on it, for review. It is the oracle of every
   later control; `x.sum()` and `x.dot(y)` on the base are the
   oracle of the identities.
4. Controls 2 and 6 to 8, frozen before the fused driver
   changes, with expected outcomes from the reviewed library
   path and, for faults and new paths, from the decisions and
   the design note.
5. Feasibility: Controls 2 to 8 on a prototype of the fused
   paths, then one run of each frozen session on idle optiplex
   with a runner built on nano from the prototype commit,
   stopping on the first failure of Decision 8.
6. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code, the Miri control, the
   gap_hunt lowering tests and both stack-boundary tests,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the iterator terminal tests, the ADR 0444 reduction and
   embedding tests, the ADR 0445 writer tests, the ADR 0446 and
   0447 count tests, a `no_std` build and the standalone xtask
   native suite, and verify the source inventory against the
   base. Add no Python file to rnx. Commit the complete
   candidate unsigned, including its controls. Run the
   fixed-route gate on nano, then, after the gate passes, the
   corpus in both modes, and one run of each frozen session of
   the comparison on idle optiplex with the installed runner
   built on nano from that commit, stopping on the first
   failure; record the source commit and runner SHA-256 with
   both receipts, and hand in that commit with the command and
   result of every pre-hand-off check. A replacement unsigned
   candidate requires fresh scores.
7. Review, signing, one complete final on nano, Results.

