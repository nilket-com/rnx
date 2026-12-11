# Implementation plan 0438: The native writer pair loops keep loop-invariant work outside the loop

Status: Proposed

Paired ADR:
../adr/0438_the_native_writer_pair_loops_keep_loop_invariant_work_outside_the_loop.md.

1. Baseline. On the published base 67670346, build the installed
   runner and record its hash and host. Freeze the crumble
   sources at both sizes, checksums, pass counts, role order,
   driver, band, limit and stop rules of Decision 5 by hash in a
   self-contained rnx-bench follower with tab-indented Python,
   because new Python cannot enter rnx, and wrap `perf` with
   `env -u PERF_BUILDID_DIR` so the runner keeps its native
   engine. Build the plain C reference loops with a recorded
   compiler, flags and source hash. Run the eleven-pair A/A for
   `axpy` and for `fused` at 65,536 elements on idle strix CPU
   4. Send the evidence.
2. Feasibility, per Decision 5, in its order: the listings and
   the audit with its plants, then the route witnesses of
   Control 2, then one bounded prototype timed with the frozen
   installed-runner settings at 65,536 elements for both
   kernels, with the 10,000,000-element slopes and the C
   reference loops taken in the same session and kept unscored.
   Stop and report at the first that fails, with no scored gate
   and no final.
3. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the Miri subsets that cover the changed
   code, the CLIF and VCode capture comparison of Control 5,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the ADR 0410, 0413, 0419, 0431 to 0436 and 0438 prefix
   and writer tests, including the AXPY and fused vector
   controls of ADRs 0435 and 0436, the standalone xtask native
   suite, and verify the source inventory against the base. Add
   no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the route witnesses of
   Control 2, the fixed-route gate on nano, then, after the gate
   passes, the corpus in both modes, and the frozen comparison
   on idle strix CPU 4 with the installed runner built from that
   commit, then the exact instruction counts of Decision 6,
   record the source commit and runner SHA-256 with both
   receipts, and hand in that commit with the command and result
   of every pre-hand-off check. A replacement unsigned candidate
   requires fresh scores for both.
4. Review, signing, one complete final on strix, Results.
