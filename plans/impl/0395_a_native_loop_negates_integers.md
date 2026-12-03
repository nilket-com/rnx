# Implementation plan 0395: A native loop negates integers

Status: Proposed

Paired ADR: ../adr/0395_a_native_loop_negates_integers.md.

1. Baseline. Add the integer negated-sum mode of Decision 7 to
   `probes/packed-array/` and fix its sources and method by hash
   before any other edit. On the published base 2cbaa821, record
   the witnesses of Decision 4, then measure the mode, recording
   the runner's hash, the matching source and the host, and send
   the figures and the classification. If the target header
   already enters, withdraw. If it declines for a different
   reason, report the actual opcode and refusal before editing.
2. Checked integer negation and the controls. Before hand-off
   run fmt, rune-clippy, the library tests of the code changed
   with the native and simulator tests, the gap_hunt lowering
   tests and both stack-boundary tests if lowering changed,
   preflight, the comparison's parity, the corpus in both modes,
   and verify the source inventory against the base. Rune-suite,
   project-suite, root-tests and cross run once, in the final.
   Commit the complete candidate unsigned, including its
   controls. Run the scored gate and the integer negated-sum
   timing on the installed runner built from that commit, record
   the source commit and runner SHA-256 with both receipts, and
   hand in that commit. A replacement unsigned candidate
   requires fresh scores for both.
3. Review, signing, one complete final, Results.
