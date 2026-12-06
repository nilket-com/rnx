# Implementation plan 0410: A native packed write runs a proven scalar prefix

Status: Proposed

Paired ADR:
../adr/0410_a_native_packed_write_runs_a_proven_scalar_prefix.md.

1. Baseline. Confirm or redo the freeze of Decision 7 by hash
   before any engine edit, record the installed runner's hash,
   host, CPU and power settings on the published base 0c645519,
   and measure the phase split of Decision 5: whole invocation,
   repeated native entry into allocated scratch, and the staging
   and write-back copies, on the same warmed inputs. Send the
   evidence. A follower in rnx-bench carries any new driver,
   with tab-indented Python, because new Python cannot enter
   rnx.
2. Feasibility, per Decision 5, in its order: the pinned listing
   of the prefix loop, the audit with its plants, then one
   bounded scratch prototype at both sizes. Stop and report at
   the first that fails, with no scored gate and no final.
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
