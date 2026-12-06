# Implementation plan 0412: A native Boolean count runs a proven byte prefix

Status: Proposed

Paired ADR:
../adr/0412_a_native_boolean_count_runs_a_proven_byte_prefix.md.

1. Baseline. Freeze the comparison of Decision 7 by hash before
   any engine edit, record the installed runner's hash, host,
   CPU and power settings on the published base 4a5bbfea, and
   send the evidence. A follower in rnx-bench carries any new
   driver, with tab-indented Python, tabs for continuation lines
   and tab-indented generated JSON, and passes `ci/hygiene.py`,
   because new Python cannot enter rnx.
2. Feasibility, per Decision 5, in its order: the pinned
   listing, the audit with its plants, then one bounded scratch
   prototype at both sizes. After the void first timing, the
   listing and audit results stand, and the same prototype
   runner is timed again under the refrozen windows of Decision
   7. Stop and report at the first that fails, with no scored
   gate and no final.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code if they exist, preflight,
   the targeted packed_array root integration test, the
   comparison's parity, the corpus in both modes, and verify the
   source inventory against the base. Add no Python file to rnx.
   Commit the complete candidate unsigned, including its
   controls. Run the scored gate and the paired timing on the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit. A replacement unsigned candidate requires fresh
   scores for both.
4. Review, signing, one complete final, Results.
