# Implementation plan 0397: A native loop reads two ordinary vectors

Status: Proposed

Paired ADR:
../adr/0397_a_native_loop_reads_two_ordinary_vectors.md.

1. Baseline. Add the two-vector dot mode of Decision 9 to
   `probes/packed-array/` and fix its sources and method by hash
   before any other edit. On the published base 7fbfc4fc, repeat
   the witnesses of Decision 6 on the frozen sources, then
   measure every series, recording the runner's hash, the
   matching source and the host, and send the figures and the
   classification. If a timed ordinary-vector header already
   enters, withdraw. If one declines for a different reason,
   report the actual opcode and refusal before editing.
2. Two vectors read in place and the controls. Before hand-off
   run fmt, rune-clippy, the library tests of the code changed
   with the native and simulator tests, the gap_hunt lowering
   tests and both stack-boundary tests if lowering changed, the
   Miri subsets that cover the native boundary if they exist for
   the changed code, preflight, the comparison's parity, the
   corpus in both modes, and verify the source inventory against
   the base. Rune-suite, project-suite, root-tests and cross run
   once, in the final. Commit the complete candidate unsigned,
   including its controls. Run the scored gate and the dot
   timing on the installed runner built from that commit, record
   the source commit and runner SHA-256 with both receipts, and
   hand in that commit. A replacement unsigned candidate
   requires fresh scores for both.
3. Review, signing, one complete final, Results.
