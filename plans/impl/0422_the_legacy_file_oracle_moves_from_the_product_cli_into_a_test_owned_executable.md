# Implementation plan 0422: The legacy file oracle moves from the product CLI into a test-owned executable

Status: Proposed

Paired ADR:
../adr/0422_the_legacy_file_oracle_moves_from_the_product_cli_into_a_test_owned_executable.md.

1. The oracle, the calibration and the caller migration, per
   Decisions 1 to 5. Read the callers named in Problem 1 and the
   final's stage definitions before designing; the design is the
   implementer's, within the decisions. Before hand-off run fmt,
   clippy for rnx and rune, the changed library tests, the
   route, cross and project tests, `file-adapter-parity`,
   preflight on the signed plan with the candidate changes in
   the worktree, the corpus in both modes, and the source
   inventory against the base. Add no Python file to rnx. Commit
   the complete candidate unsigned, including its controls. Run
   the scored gate on the installed runner built from that
   commit, record the source commit and runner SHA-256 with the
   receipt, and hand in that commit. A replacement unsigned
   candidate requires a fresh gate.
2. Review, signing, one complete final, Results.
