# Implementation plan 0411: A native packed write of 65,536 elements or more runs in tiles

Status: Proposed

Paired ADR:
../adr/0411_a_native_packed_write_of_65536_elements_or_more_runs_in_tiles.md.

1. Baseline. Freeze the comparison of Decision 4 by hash before
   any engine edit, record the installed runner's hash, host,
   CPU and power settings on the published base dc5b3b7d, and
   send the evidence. A follower in rnx-bench carries any new
   driver, with tab-indented Python, because new Python cannot
   enter rnx.
2. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native, simulator and tile tests, the Miri subsets that cover
   the changed code if they exist, preflight, the targeted
   packed_array root integration test, the comparison's parity,
   the corpus in both modes, and verify the source inventory
   against the base. Add no Python file to rnx. Commit the
   complete candidate unsigned, including its controls. Run the
   scored gate and the paired timing on the installed runner
   built from that commit, record the source commit and runner
   SHA-256 with both receipts, and hand in that commit. A
   replacement unsigned candidate requires fresh scores for
   both.
3. Review, signing, one complete final, Results.
