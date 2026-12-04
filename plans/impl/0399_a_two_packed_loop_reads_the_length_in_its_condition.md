# Implementation plan 0399: A two-packed loop reads the length in its condition

Status: Proposed

Paired ADR:
../adr/0399_a_two_packed_loop_reads_the_length_in_its_condition.md.

1. Baseline. Add the two-packed in-condition dot mode of
   Decision 9 to `probes/packed-array/` and fix its sources and
   method by hash before any other edit. On the published base
   5f756ac8, repeat the witnesses of Decision 6 on the frozen
   sources, with decoded refusal pcs and execution counters,
   then measure every series on the installed runner, recording
   the runner's hash, the matching source and the host, and send
   the figures and the classification. If a bare or
   adjacent-cast in-condition scan header already enters on the
   base, withdraw. If either in-condition spelling refuses for a
   different reason, report the actual opcode and refusal before
   editing. The hoisted scan is the positive control and must
   already enter at the containing pass header.
2. Two packed reads with the length in the condition, and the
   controls. Before hand-off run fmt, rune-clippy, the library
   tests of the code changed with the native and simulator
   tests, the gap_hunt lowering tests and both stack-boundary
   tests if lowering changed, the Miri subsets that cover the
   native boundary if they exist for the changed code,
   preflight, the comparison's parity, the corpus in both modes,
   and verify the source inventory against the base. Rune-suite,
   project-suite, root-tests and cross run once, in the final.
   Commit the complete candidate unsigned, including its
   controls. Run the scored gate and the dot timing on the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit. A replacement unsigned candidate requires fresh
   scores for both.
3. Review, signing, one complete final, Results.
