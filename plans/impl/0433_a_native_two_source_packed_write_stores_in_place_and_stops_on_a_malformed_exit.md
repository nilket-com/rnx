# Implementation plan 0433: A native two-source packed write stores in place and stops on a malformed exit

Status: Proposed

Paired ADR:
../adr/0433_a_native_two_source_packed_write_stores_in_place_and_stops_on_a_malformed_exit.md.

1. Baseline. On the published base e193a506, build the installed
   runner and record its hash and host. Freeze the `fused`
   crumble sources, checksums, windows, eleven-round paired
   driver and scoring rule of Decision 5 by hash in a
   self-contained rnx-bench follower with tab-indented Python,
   because new Python cannot enter rnx, and run the eleven-round
   A/A on idle strix CPU 4. Apply the A/A stop rule and send the
   evidence.
2. Feasibility, per Decision 5, in its order: the proof and its
   plants, the safety controls, the byte witness, then one
   bounded prototype timed with the frozen installed-runner
   settings. Stop and report at the first that fails, with no
   scored gate and no final.
3. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the Miri subsets that cover the changed
   code, the CLIF and VCode capture comparison of Control 5,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the ADR 0411, 0413, 0418, 0419 and 0431 to 0432 writer
   tests, the corpus in both modes, the standalone xtask native
   suite, and verify the source inventory against the base. Add
   no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the fixed-route gate on
   nano and the frozen comparison on idle strix CPU 4 with the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit with the command and result of every pre-hand-off
   check. A replacement unsigned candidate requires fresh scores
   for both.
4. Review, signing, one complete final on strix, Results.
