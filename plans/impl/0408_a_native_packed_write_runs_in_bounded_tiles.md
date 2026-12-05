# Implementation plan 0408: A native packed write runs in bounded tiles

Status: Proposed

Paired ADR:
../adr/0408_a_native_packed_write_runs_in_bounded_tiles.md.

1. Baseline. Freeze the three 10,000,000-element sources, the
   scalar C reference, the checksums, the windows, the round
   count and the literal round order of Decision 9 by hash
   before any engine edit. On the published base 34a57162
   witness zero native update entries for the three sources,
   with initializer entries reported separately, record the
   installed runner's hash, the host, CPU and power settings,
   and send the evidence. The driver and the frozen protocol are
   published in rnx-bench as a follower, because new Python
   cannot enter rnx.
2. Feasibility, per Decision 3: AXPY first, then the carried and
   two-source seams, on the existing sealed ABI with the
   unchanged audits. If it cannot be done within Decisions 1 to
   4, stop and report. Then the bounded width sweep of Decision
   9, with its rule stated before the sweep and the chosen width
   frozen before the scored runs.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code if they exist, preflight,
   the targeted packed_array root integration test, the
   comparison's parity, the corpus in both modes, and verify the
   source inventory against the base. Add no Python file to rnx.
   Rune-suite, project-suite, root-tests and cross run once, in
   the final. Commit the complete candidate unsigned, including
   its controls. Run the scored gate and the paired timing on
   the installed runner built from that commit, record the
   source commit and runner SHA-256 with both receipts, and hand
   in that commit. A replacement unsigned candidate requires
   fresh scores for both.
4. Review, signing, one complete final, Results.
