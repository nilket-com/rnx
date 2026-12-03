# Implementation plan 0391: A native loop reads two packed arrays

Status: Proposed

Paired ADR:
../adr/0391_a_native_loop_reads_two_packed_arrays.md.

1. Baseline. Extend `probes/packed-array/` with the dot mode of
   Decision 8: a two-input Rune template and a C dot product
   with contraction off and both inputs observed. Fix its
   sources and method by hash before any other edit. Measure it
   on the published base a706dbdf, recording the runner's hash,
   the matching source and the host, and send the figures.
2. The two-array read of Decisions 1 to 7, the controls, and the
   candidate's comparison. Before hand-off run fmt, rune-clippy,
   the library tests of the code changed (including the lowering
   gap tests and both stack-boundary tests, since lowering
   changes), the native and simulator tests, preflight, the
   comparison's parity and the fixed-route gate, and verify the
   inventory against the base and any exact transition confirmed
   under Decision 7. The broad suites, rune-suite,
   project-suite, root-tests and cross, run once, in the final.
   Commit unsigned.
3. Review, signing, one complete final, Results.
