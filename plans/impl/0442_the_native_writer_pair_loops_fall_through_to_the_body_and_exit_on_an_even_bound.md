# Implementation plan 0442: The native writer pair loops fall through to the body and exit on an even bound

Status: Proposed

Paired ADR:
../adr/0442_the_native_writer_pair_loops_fall_through_to_the_body_and_exit_on_an_even_bound.md.

1. Baseline. On the published base c6df33d0, build the installed
   runner and record its hash and host. Freeze, by hash, in a
   self-contained rnx-bench follower with tab-indented Python
   (the 0441 follower and the calibration's balanced launcher
   may be reused only where they match), the fused, AXPY and
   `cumsum` writer programs at the sizes of Decision 6, with
   checksums, pass counts, per-process time limit, native
   warmups, checksum reads that cover every pass window, role
   order, driver, band, limits and stop rules, because new
   Python cannot enter rnx, and wrap `perf` with `env -u
   PERF_BUILDID_DIR` so the runner keeps its native engine. Run
   the three 24-round A/A sessions at 65,536 in the balanced
   design on idle strix CPU 4. Send the evidence.
2. Design note before any engine edit: the lowering, audits and
   machine-listing checks that change; the mechanism and how it
   meets Decision 3, with the no-wrap and handoff argument, the
   64-bit type checks on the even bound and the row, and an
   explicit check of the fall-through edge mirroring the
   existing taken-bound check; the instruction counts of Control
   2 on c6df33d0 for the two benchmark programs and the four
   `axpy_regions` fixtures; which captures and pinned functions
   are expected to change. Send it for review.
3. The controls of Controls 3, 4 and 6, with expected outcomes
   taken from c6df33d0 and frozen before the lowering changes,
   and the planted mutations of Decision 4 each shown to be
   rejected on c6df33d0 where the rule already exists. Send them
   for review.
4. Feasibility: the controls on a prototype, including the
   instruction counts of Control 2 and the guard checks and
   planted mutations of Control 4, then one bounded prototype
   timed with the frozen installed-runner settings, with the
   unscored rows in the same session. Stop and report at the
   first that fails, with no scored gate and no final.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the Miri subsets that cover the changed
   code, the capture comparison of Control 5, the listing counts
   and route witnesses of Control 2, preflight on the signed
   plan with the candidate changes in the worktree, the targeted
   packed_array root integration test, the ADR 0405, 0406, 0408,
   0410, 0411, 0413 to 0419, 0431 to 0436, 0438, 0440 and 0441
   prefix, writer, tile and reduction tests, the ADR 0439
   registration documentation tests, the standalone xtask native
   suite, and verify the source inventory against the base. Add
   no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the fixed-route gate on
   nano, then, after the gate passes, the corpus in both modes,
   and the frozen comparison on idle strix CPU 4 with the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit with the command and result of every pre-hand-off
   check. A replacement unsigned candidate requires fresh
   scores.
6. Review, signing, one complete final on strix, Results.

