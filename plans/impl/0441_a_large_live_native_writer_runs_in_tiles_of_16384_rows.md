# Implementation plan 0441: A large live native writer runs in tiles of 16,384 rows

Status: Proposed

Paired ADR:
../adr/0441_a_large_live_native_writer_runs_in_tiles_of_16384_rows.md.

1. Baseline. On the published base 8d07409b, build the installed
   runner and record its hash and host. Freeze, by hash, in a
   self-contained rnx-bench follower (the stopped freezes
   92fb8d3d and 346f6761 and the harness qualification's
   balanced launcher may be reused only where they match) with
   tab-indented Python, the fused, AXPY and `cumsum` writer
   programs at the sizes of Decision 5, with checksums, pass
   counts, per-process time limit, native warmups, checksum
   reads that cover every pass window, role order, driver, band,
   limits and stop rules, because new Python cannot enter rnx,
   and wrap `perf` with `env -u PERF_BUILDID_DIR` so the runner
   keeps its native engine. Reuse the attribution's matched C
   fused and AXPY loops at 100,000,000 elements by hash, with a
   recorded compiler, flags and source hash, and the
   qualification's load-counter group; they are unscored. Run
   the three 24-round A/A sessions at 65,536 in the balanced
   design on idle strix CPU 4. Send the evidence.
2. Design note before any engine edit: the enrolled writers and
   the code that shows each runs live; where the width is chosen
   once at entry from the capacity of Decision 2, with both
   capacity boundaries and the existing refusal; the checkpoint,
   cancellation and malformed-exit behavior at the new width;
   the tests that assert the width today and how each changes;
   which pinned functions are expected to change. Send it for
   review.
3. The controls of Controls 2, 3 and 5, with their expected
   outcomes taken from the base at both widths where a test can
   force the width, frozen before the width changes. Send them
   for review.
4. Feasibility: the controls on a prototype, then one bounded
   prototype timed with the frozen installed-runner settings,
   with the unscored rows in the same session. Stop and report
   at the first that fails, with no scored gate and no final.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the Miri subsets that cover the changed
   tile code, the capture comparison of Control 4, the route
   witnesses of Control 2, preflight on the signed plan with the
   candidate changes in the worktree, the targeted packed_array
   root integration test, the ADR 0405, 0406, 0408, 0410, 0411,
   0413 to 0419, 0431 to 0436, 0438 and 0440 prefix, writer,
   tile and reduction tests, the ADR 0439 registration
   documentation tests, the standalone xtask native suite, and
   verify the source inventory against the base. Add no Python
   file to rnx. Commit the complete candidate unsigned,
   including its controls. Run the fixed-route gate on nano,
   then, after the gate passes, the corpus in both modes, and
   the frozen comparison on idle strix CPU 4 with the installed
   runner built from that commit, record the source commit and
   runner SHA-256 with both receipts, and hand in that commit
   with the command and result of every pre-hand-off check. A
   replacement unsigned candidate requires fresh scores.
6. Review, signing, one complete final on strix, Results.

