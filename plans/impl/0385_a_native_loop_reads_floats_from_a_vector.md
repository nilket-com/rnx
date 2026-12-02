# Implementation plan 0385: A native loop reads floats from a vector

Status: Proposed

Paired ADR:
../adr/0385_a_native_loop_reads_floats_from_a_vector.md.

1. Window. Add the longer timing window of Decision 8 to the
   frozen comparison, fix it by hash, measure the base on the
   published runner and send the figures. The comparison enters
   the tree in the one implementation commit.
2. The float element of Decisions 1 to 7, the gate rule of
   Decision 10, and the controls. Before hand-off run fmt,
   rune-clippy, the library tests of the region and native code,
   the gate's own tests, preflight, the comparison's parity and
   the fixed-route gate, once. The broad suites, rune-suite,
   project-suite, root-tests and cross, run once, in the final.
   Commit unsigned.
3. Review, signing, one complete final, Results.

Native setup levels v1 delta sha256: 371b3416759132f9617ee42365332f64e61e35628df00e9ca103a5c7b54664c1
