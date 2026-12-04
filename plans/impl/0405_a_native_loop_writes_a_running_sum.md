# Implementation plan 0405: A native loop writes a running sum

Status: Proposed

Paired ADR: ../adr/0405_a_native_loop_writes_a_running_sum.md.

1. Baseline. Freeze the timed source, the untimed full-output
   parity sources at 1,000, 4,099 and 1,000,000 elements, the
   input generator and scalar C reference, and the paired timing
   protocol of Decision 7 by hash, with the k and 4k windows,
   the round count and the literal round order, before any
   engine edit. On the published base 8e5a840c, witness the
   refusal and zero native update entries, with initializer
   entries reported separately, record the installed runner's
   hash and the host, and send the evidence. The driver and the
   frozen protocol are published in rnx-bench as a follower,
   because new Python cannot enter rnx.
2. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests if
   lowering changed, the Miri subsets that cover the changed
   code if they exist, preflight, the targeted packed_array root
   integration test, the comparison's parity, the corpus in both
   modes, and verify the source inventory against the base. Add
   no Python file to rnx. Rune-suite, project-suite, root-tests
   and cross run once, in the final. Commit the complete
   candidate unsigned, including its controls. Run the scored
   gate and the paired timing on the installed runner built from
   that commit, record the source commit and runner SHA-256 with
   both receipts, and hand in that commit. A replacement
   unsigned candidate requires fresh scores for both.
3. Review, signing, one complete final, Results.
