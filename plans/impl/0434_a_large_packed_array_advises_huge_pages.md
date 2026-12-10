# Implementation plan 0434: A large packed array advises huge pages

Status: Proposed

Paired ADR:
../adr/0434_a_large_packed_array_advises_huge_pages.md.

1. Carry-over. Verify, by hash, the frozen comparison, witness
   procedure and A/A receipt of Decision 3 from the first plan,
   and the base 300f59af installed runner, and change none of
   them. Add no new A/A.
2. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   packed-array library and root integration tests, the column
   huge-page tests, the Miri subset and the build checks of
   Control 3 (recording the non-Linux target triple and its
   check command), the implementation of Control 4's import
   comparison, the CLIF and VCode capture comparison, preflight
   on the signed plan with the candidate changes in the
   worktree, the standalone xtask native suite, and verify the
   source inventory against the base. Add no Python file to rnx.
   Commit the complete candidate unsigned, including its
   controls.
3. Scoring, in the order of Decision 3: the witness on strix
   with the same installed candidate runner as the later timing;
   the import comparison of Control 4 on the exact base and
   candidate launcher and engine library that the gate will use,
   recording all four artifact hashes and verifying them against
   the gate receipt; the fixed-route gate on nano; then the
   corpus in both modes and the fresh comparison on idle strix
   CPU 4 with the installed runner built from that commit, bound
   before its first observation. Stop and report at the first
   failure. Hand in the commit with the command and result of
   every check and the source commit and runner SHA-256 with
   every receipt.
4. Review, signing, one complete final on strix, Results.
