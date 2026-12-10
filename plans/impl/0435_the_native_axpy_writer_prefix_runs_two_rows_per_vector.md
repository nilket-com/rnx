# Implementation plan 0435: The native AXPY writer prefix runs two rows per vector

Status: Proposed

Paired ADR:
../adr/0435_the_native_axpy_writer_prefix_runs_two_rows_per_vector.md.

1. Carry-over. Verify, by hash, the freeze, the base runner, the
   A/A and the feasibility evidence of the first signing named
   in Problem 4, and change none of them. Run no new A/A or
   prototype.
2. The zero literal. Implement the positive-zero case of
   Decision 4 with its plants, and confirm on the exact base and
   the candidate that the literal 0.0 source loads natively on
   both, with the zeroing form on the candidate.
3. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the Miri subsets that cover the changed
   code, the CLIF and VCode capture comparison of Control 5,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the ADR 0410, 0413, 0419 and 0431 to 0433 prefix and
   writer tests, including the fused live proof controls, the
   standalone xtask native suite, and verify the source
   inventory against the base. Add no Python file to rnx. Commit
   the complete candidate unsigned, including its controls. Run
   the route witness of Decision 5, the fixed-route gate on
   nano, then, after the gate passes, the corpus in both modes,
   and the frozen comparison on idle strix CPU 4 with the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit with the command and result of every pre-hand-off
   check. A replacement unsigned candidate requires fresh scores
   for both.
4. Review, signing, one complete final on strix, Results.
