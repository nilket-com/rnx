# Implementation plan 0432: One native fill writes up to four packed arrays

Status: Proposed

Paired ADR:
../adr/0432_one_native_fill_writes_up_to_four_packed_arrays.md.

1. Baseline. On the published base a90000a3, build the installed
   runner and record its hash and host. Freeze the three
   programs of Decision 6 by hash, write them and the paired
   driver into a self-contained rnx-bench follower with
   tab-indented Python, because new Python cannot enter rnx, and
   run the A/A on idle strix CPU 4. Send the evidence.
2. Feasibility, per Decision 6, in its order: the fill entry
   with two destinations and the fill audit with its plants,
   then one bounded prototype that already moves the
   one-destination fill onto the new entry, timed with the
   frozen installed-runner settings. Stop and report at the
   first that fails, with no scored gate and no final.
3. The change and its controls. Remove the empty source pair and
   its `zero_source` mode, and split the fill capability from
   the write-pair capability. Develop on nano with quality mode
   and the scoped stages green before any gate or corpus run
   (ADR 0426). Before hand-off run fmt, rune-clippy, the library
   tests of the changed code with the native, simulator and tile
   tests, the gap_hunt lowering tests and both stack-boundary
   tests if lowering changed, the Miri subsets that cover the
   changed code, the CLIF and VCode capture comparison of
   Control 7, preflight on the signed plan with the candidate
   changes in the worktree, the targeted packed_array root
   integration test, the ADR 0410 and 0412 to 0419 and 0431
   prefix and writer tests, the corpus in both modes, and verify
   the source inventory against the base. Add no Python file to
   rnx. Commit the complete candidate unsigned, including its
   controls. Run the fixed-route gate on nano and the frozen
   comparison on strix CPU 4 with the installed runner built
   from that commit, record the source commit and runner SHA-256
   with both receipts, and hand in that commit with the command
   and result of every pre-hand-off check. A replacement
   unsigned candidate requires fresh scores for both.
4. Review, signing, one complete final on strix, Results.
