# Implementation plan 0430: A file makes a filled packed array

Status: Proposed

Paired ADR: ../adr/0430_a_file_makes_a_filled_packed_array.md.

1. Baseline. On the published base b08a48ad, build the installed
   runner, record its hash and host, witness that
   `std::num::Array::filled` does not resolve today, and freeze
   both Control 7 sources by hash. A preliminary base timing is
   optional. Send the evidence.
2. The change and its controls. The legacy module function sits
   beside the pack constructors in `modules/num/array.rs`, the
   engine intrinsic beside `PACK_I64`..`PACK_BOOL` in
   `experimental_core`, and its lowering in
   `lower/packed_array.rs`'s `constructor`; that is the suggested
   shape, and a better one found in the code wins. The kind of a
   statically known fill reaches `packed_kind_hint` in
   `region/mod.rs`, by kind-specific intrinsics or otherwise.
   Develop on nano with quality mode and the scoped stages green
   before any gate or corpus run (ADR 0426); the Control 7
   measurement runs on strix. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri subsets
   that cover the changed code, preflight on the signed plan with
   the candidate changes in the worktree, the targeted
   packed_array root integration test, the corpus in both modes,
   and verify the source inventory against the base. Add no Python
   file to rnx. Commit the complete candidate unsigned, including
   its controls. Run the fixed-route gate and Control 7's
   comparison on the installed runner built from that commit,
   record the source commit and runner SHA-256 with both receipts,
   and hand in that commit.
3. Review, signing, one complete final on strix, Results.
