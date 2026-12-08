# Implementation plan 0426: A lint fix takes minutes

Status: Proposed

Paired ADR:
../adr/0426_a_lint_fix_takes_minutes.md.

1. Before designing, read `tools/final` selection, scheduling
   and cancellation, the catalogue's format and lint recipes,
   `tools/build_identity.rs`, `tools/export-source.sh`,
   `tools/column/paired_build.py`, the fixed-route stage's reuse
   and anchor rules, and the stages that hold compiler-free
   checks. The design is the implementer's, within the
   decisions. Build quality mode (Decision 1), the scoped
   `--stages` (Decision 2), development runs on the worktree
   (Decision 3), the static phase (Decision 4), fail-fast and
   `--keep-going` (Decision 5), inner payloads without commit
   identity (Decision 6) and keyed partial reuse (Decision 7),
   and write the pre-hand-in order of Decision 8 into the
   final's usage text. Add no Python file to rnx. Before
   hand-off, follow that order: warm direct reproduction,
   quality mode green, the scoped stages the change touches, the
   final's own tests, preflight on the signed plan with the
   candidate changes in the worktree, and the controls of the
   ADR. Measure targets A, B and C of Decision 9 on nano with no
   unrelated jobs and keep their receipts. Commit the complete
   candidate unsigned, then run the gate and the corpus once on
   the installed runner built from that commit, and record the
   source commit and runner SHA-256 with each receipt. Hand in
   that commit. Start no gate or corpus run before quality mode
   and the scoped stages are green.
2. Review, signing, one complete final, Results.
