# Implementation plan 0400: A Boolean vector loop reads the length in its condition

Status: Proposed

Paired ADR:
../adr/0400_a_boolean_vector_loop_reads_the_length_in_its_condition.md.

1. Baseline. Add the Boolean-vector condition mode of Decision 9
   to `probes/packed-array/` and fix its sources and method by
   hash before any other edit. On the published base 0d057f8c,
   repeat the witnesses of Decision 6 on the frozen sources,
   with decoded refusal pcs and entry counters, then measure
   every series on the installed runner, recording the runner's
   hash, the matching source and the host, and send the figures
   and the classification. If a bare in-condition scan header
   already enters on the base, withdraw. If it refuses for a
   different reason, report the actual opcode and refusal before
   editing.
2. Feasibility. Show, in a test or a scratch witness, that every
   reachable ambiguous fuel, retry and continuing exit of the
   timed bare scan can select distinct IDs using the existing
   exit descriptors, with the same status and resume pc and the
   correct length flag, within the existing limits and ABI. The
   selection must track the actual path's writes. An unwritten
   slot retains its entry value. Exercise the ID selection and
   frame restoration in the simulator and native hook, and send
   the evidence. If it cannot be done within Decision 3, stop.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the code changed with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri
   subsets that cover the native boundary if they exist for the
   changed code, preflight, the comparison's parity, the corpus
   in both modes, and verify the source inventory against the
   base. Rune-suite, project-suite, root-tests and cross run
   once, in the final. Commit the complete candidate unsigned,
   including its controls. Run the scored gate and the count
   timing on the installed runner built from that commit, record
   the source commit and runner SHA-256 with both receipts, and
   hand in that commit. A replacement unsigned candidate
   requires fresh scores for both.
4. Review, signing, one complete final, Results.
