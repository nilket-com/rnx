# Implementation plan 0443: A selected update in a native loop is computed on every row and kept by a select

Plan:
plans/adr/0443_a_selected_update_in_a_native_loop_is_computed_on_every_row_and_kept_by_a_select.md.

## Steps

1. Baseline. On the published base ae5e5175, build the installed
   runner and freeze the comparison of Decision 7 by hash in an
   rnx-bench follower: the programs at both selectivities and
   sizes with their expected checksums, the C loops and their
   build record, the order, the counter group, the split rule
   with its negative and positive controls, and the acceptance
   rules. Run the A/A on idle strix CPU 4 and stop if it fails.
2. Re-witness on main which region does the work of both
   pipeline forms, outer pass region or inner loop, with the old
   ADR 0404 witness as the starting point.
3. Design note before any engine edit: the admission proof of
   Decision 2 and where it sits, the converted lowering and how
   the select keeps Decision 3, how the count keeps Decision 4,
   how short arm loads keep Decision 5, which audits and
   captures change, the expected instructions per row of
   Decision 8, and which pinned functions are expected to
   change. Send it for review.
4. Controls 2 to 4 with their expected outcomes taken from the
   base, frozen before the lowering changes. Send them for
   review.
5. Feasibility, per Decision 7, in its order: Controls 2 to 5 on
   a prototype, then one bounded prototype session on idle
   strix. Stop if a limit fails.
6. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the capture comparison of Control 5,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the ADR 0404, 0405, 0406, 0408, 0410, 0411, 0413 to
   0419, 0431 to 0436, 0438, 0440, 0441 and 0442 prefix, writer,
   tile, read-three and reduction tests, the ADR 0439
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
7. Review, signing, one complete final on strix, Results.
