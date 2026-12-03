# Implementation plan 0396: A native loop reads the length in its condition

Status: Proposed

Paired ADR:
../adr/0396_a_native_loop_reads_the_length_in_its_condition.md.

1. Baseline. Add the matched pairs of Decision 7 to
   `probes/packed-array/` and fix their sources and method by
   hash before any other edit. On the published base a1e32809,
   repeat the witnesses of Decision 4 on the frozen sources,
   then measure both spellings of every row, recording the
   runner's hash, the matching source and the host, and send the
   figures and the classification. If a timed in-condition
   header already enters, withdraw. If one declines for a
   different reason, report the actual opcode and refusal before
   editing.
2. Length in the condition and the controls. Before hand-off run
   fmt, rune-clippy, the library tests of the code changed with
   the native and simulator tests, the gap_hunt lowering tests
   and both stack-boundary tests if lowering changed, preflight,
   the comparison's parity, the corpus in both modes, and verify
   the source inventory against the base. Rune-suite,
   project-suite, root-tests and cross run once, in the final.
   Commit the complete candidate unsigned, including its
   controls. Run the scored gate and the matched-pair timing on
   the installed runner built from that commit, record the
   source commit and runner SHA-256 with both receipts, and hand
   in that commit. A replacement unsigned candidate requires
   fresh scores for both.
3. Review, signing, one complete final, Results.
