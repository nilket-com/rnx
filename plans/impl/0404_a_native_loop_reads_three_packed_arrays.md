# Implementation plan 0404: A native loop reads three packed arrays

Status: Proposed

Paired ADR:
../adr/0404_a_native_loop_reads_three_packed_arrays.md.

1. Baseline. Freeze the three sources, the input generator and
   scalar C reference, and the paired timing protocol of
   Decision 9 by hash, with the k and 4k windows, the round
   count and the literal round order, before any engine edit. On
   the published base 14de248f, witness the refusal and zero
   native entries of the three sources, record the installed
   runner's hash and the host, and send the evidence. The driver
   and the frozen protocol are published in rnx-bench as a
   follower, because new Python cannot enter rnx.
2. Feasibility. Show in a focused test or scratch witness that a
   sealed three-read entry on the pinned compiler and System V
   x86-64 passes both IR audits and the existing machine audit
   with the third pair in incoming stack slots, that the listing
   accounts for the two incoming stack arguments and that both
   IR audits bind every collection load to its own base and
   length, and that the audit rejects the planted cases of
   Control 4. If it cannot be done within Decision 4, stop and
   report.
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
