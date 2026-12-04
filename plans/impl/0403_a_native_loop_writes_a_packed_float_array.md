# Implementation plan 0403: A native loop writes a packed float array

Status: Proposed

Paired ADR:
../adr/0403_a_native_loop_writes_a_packed_float_array.md.

1. Baseline. Freeze the exact probe source and paired timing
   protocol of Decision 10 by hash, with the common k and 4k
   windows, the round count and the ordering, before any engine
   edit. On the published base f438b7ef, witness the packed
   update refusal and the checksum entry, record the installed
   runner's hash, the matching source and the host, and send the
   evidence.
2. Feasibility. Show, in a test or a scratch witness, that the
   sealed write-pair entry on the six-argument layout and a
   private progress cell keep the guarantees of Decisions 3 and
   6: the audit admits only dominated destination stores and
   rejects the planted cases of Control 4, and the completed
   prefix is exact at a Fuel exit before and after the store,
   the latter with the test-only charged fixture of Control 2.
   If it cannot be done within Decision 8, stop and report.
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
