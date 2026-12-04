# Implementation plan 0402: A file assigns into a packed array

Status: Proposed

Paired ADR: ../adr/0402_a_file_assigns_into_a_packed_array.md.

1. Baseline. Freeze the AXPY probe of Decision 7 by hash before
   any engine edit. On the published base 7bd2d9dc, witness the
   refusal of the packed-destination source on all three routes
   and measure the mixed baseline row on the installed runner,
   recording the runner's hash, the matching source and the
   host. Send the figures.
2. The change and its controls. One checked mutator beside
   `Array::element` in `packed_array.rs`, shared by the module's
   INDEX_SET protocol and the core Store leaf through the
   existing mutable owner API, is the suggested shape; proven
   file-local stores lower to an interpreter-only store that
   keeps ordinary Set's operand handling, kept out of native
   projections and inline summaries, with one charged store and
   no fallible result publication after the write in both
   checked executors. Existing error presentation is reused and
   non-Array dispatch is unchanged. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code if they exist, preflight,
   the comparison's parity, the corpus in both modes, and verify
   the source inventory against the base. Run the targeted
   packed_array root integration test through the
   execution-enabled configuration before hand-off. Rune-suite,
   project-suite, root-tests and cross run once, in the final.
   Commit the complete candidate unsigned, including its
   controls. Run the scored gate and the AXPY timing on the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit.
3. Review, signing, one complete final, Results.
