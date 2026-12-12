# Implementation plan 0440: Array sum and dot add in a fixed chunked order

Status: Proposed

Paired ADR:
../adr/0440_array_sum_and_dot_add_in_a_fixed_chunked_order.md.

1. Baseline. On the published base bb4767b2, build the installed
   runner and record its hash and host. Freeze, by hash, in a
   self-contained rnx-bench follower with tab-indented Python,
   the ordered `sum` and `dot` loop programs, the method
   programs, both sizes, checksums, pass counts, role order,
   driver, band, limits and stop rules of Decision 7, because
   new Python cannot enter rnx, and wrap `perf` with `env -u
   PERF_BUILDID_DIR` so the runner keeps its native engine.
   Build the plain C reference loops with a recorded compiler,
   flags and source hash. Run the eleven-pair A/A of each loop
   program against itself at 65,536 elements on idle strix CPU
   4. Send the evidence.
2. The scalar reference of Decision 5 and the order, error and
   fuel controls of Controls 2 to 5, with their expected
   outcomes frozen from the reference before any method exists,
   and the planted kernels of Control 2. State the charge, debit
   points and error precedence of Decision 6 first. Send them
   for review; the engine parity they check becomes executable
   in step 3.
3. Feasibility, per Decision 7, in its order: the controls on a
   prototype in stock Rune and in the checked engine with native
   code off and on, then one bounded prototype timed with the
   frozen installed-runner settings at 65,536 elements for both
   methods, with the 10,000,000-element slopes and the C
   reference loops taken in the same session and kept unscored.
   Stop and report at the first that fails, with no scored gate
   and no final.
4. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Write the method documentation of Decision 3.
   Before hand-off run fmt, rune-clippy, the library tests of
   the changed code with the native, simulator and tile tests,
   the gap_hunt lowering tests and both stack-boundary tests,
   the Miri subsets that cover the changed code, the capture
   comparison of Control 7, preflight on the signed plan with
   the candidate changes in the worktree, the targeted
   packed_array root integration test, the ADR 0410, 0413, 0415
   to 0419, 0431 to 0436 and 0438 prefix and writer tests, the
   ADR 0439 registration documentation tests, the standalone
   xtask native suite, and verify the source inventory against
   the base. Add no Python file to rnx. Commit the complete
   candidate unsigned, including its controls. Run the route
   witnesses of Control 6, the fixed-route gate on nano, then,
   after the gate passes, the corpus in both modes, and the
   frozen comparison on idle strix CPU 4 with the installed
   runner built from that commit, record the source commit and
   runner SHA-256 with both receipts, and hand in that commit
   with the command and result of every pre-hand-off check. A
   replacement unsigned candidate requires fresh scores.
5. Review, signing, one complete final on strix, Results.
