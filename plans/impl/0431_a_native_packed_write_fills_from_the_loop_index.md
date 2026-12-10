# Implementation plan 0431: A native packed write fills from the loop index

Status: Proposed

Paired ADR:
../adr/0431_a_native_packed_write_fills_from_the_loop_index.md.

1. Baseline. On the published base f5cead93, build the installed
   runner and record its hash and host. Freeze the two sources of
   Decision 6 by hash, write them and the paired driver into a
   self-contained rnx-bench follower with tab-indented Python,
   because new Python cannot enter rnx, and run the A/A on idle
   strix CPU 4. Send the evidence.
2. Feasibility, per Decision 6, in its order: the empty source
   pair and the audit with its plants, then one bounded prototype
   at both sizes. Stop and report at the first that fails, with no
   scored gate and no final.
3. The change and its controls. Develop on nano with quality mode
   and the scoped stages green before any gate or corpus run (ADR
   0426). Before hand-off run fmt, rune-clippy, the library tests
   of the changed code with the native, simulator and tile tests,
   the gap_hunt lowering tests and both stack-boundary tests if
   lowering changed, the Miri subsets that cover the changed code,
   preflight on the signed plan with the candidate changes in the
   worktree, the targeted packed_array root integration test, the
   ADR 0410 and 0412 to 0419 prefix and writer tests, the corpus
   in both modes, and verify the source inventory against the
   base. Add no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the fixed-route gate on
   nano and the frozen comparison on strix CPU 4 with the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in that
   commit. A replacement unsigned candidate requires fresh scores
   for both.
4. Review, signing, one complete final on strix, Results.
