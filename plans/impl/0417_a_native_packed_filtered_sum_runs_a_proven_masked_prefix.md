# Implementation plan 0417: A native packed filtered sum runs a proven masked prefix

Status: Proposed

Paired ADR:
../adr/0417_a_native_packed_filtered_sum_runs_a_proven_masked_prefix.md.

1. Baseline. The comparison of Decision 7 is the freeze made
   before any engine edit for the withdrawn attempt. Commit its
   follower directory unchanged as a self-contained rnx-bench
   follower on 7e14e672, run `ci/hygiene.py` and the manifest
   verification from the follower tree, confirm the manifest
   hash, and record the installed runner's hash, host, CPU and
   power settings on the published base f65e57c3, reusing the
   withdrawn attempt's baseline replay only if the runner, host
   and settings are unchanged. Add no Python file to rnx.
2. Feasibility, per Decision 5, in its order: the pinned
   listing, the audit with its plants, then one bounded scratch
   prototype at both sizes. Stop and report at the first that
   fails, with no scored gate and no final.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native, simulator and tile tests, the gap_hunt lowering tests
   and both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code, preflight on the signed
   plan with the candidate changes in the worktree, the targeted
   packed_array root integration test, the ADR 0410 and 0412 to
   0416 prefix tests, the comparison's parity, the corpus in
   both modes, and verify the source inventory against the base.
   Add no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the scored gate and the
   paired timing on the installed runner built from that commit,
   record the source commit and runner SHA-256 with both
   receipts, and hand in that commit. A replacement unsigned
   candidate requires fresh scores for both.
4. Review, signing, one complete final, Results.
