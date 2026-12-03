# Implementation plan 0392: A native loop reads one packed array

Status: Proposed

Paired ADR: ../adr/0392_a_native_loop_reads_one_packed_array.md.

1. Baseline. Add the sum mode of Decision 5 to
   `probes/packed-array/`. Fix its sources and method by hash
   before any other edit. Measure it on the published base
   d1330911, recording the runner's hash, the matching source
   and the host, and send the figures.
2. The single-site read of Decisions 1 to 4, the controls, and
   the candidate's comparison. Before hand-off run fmt,
   rune-clippy, the library tests of the code changed with the
   native and simulator tests, preflight, the comparison's
   parity and the fixed-route gate, and verify the inventory
   against the base and any exact transition confirmed under
   Decision 4. The broad suites, rune-suite, project-suite,
   root-tests and cross, run once, in the final. Run the scoped
   checks and commit the complete candidate unsigned, including
   its controls. Run the scored gate and sum timing on the
   installed runner built from that commit; record the source
   commit and runner SHA-256 with both receipts. Hand in that
   commit. A replacement unsigned candidate requires fresh
   scores for both.
3. Review, signing, one complete final, Results.
