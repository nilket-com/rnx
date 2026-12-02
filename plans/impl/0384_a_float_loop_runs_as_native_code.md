# Implementation plan 0384: A float loop runs as native code

Status: Proposed

Paired ADR: ../adr/0384_a_float_loop_runs_as_native_code.md.

1. Baseline. Write the comparison of Decision 7 and fix its
   files by hash, with the method of Decision 8. Measure the
   base with it and send the figures. Claude and Codex fix the
   threshold before any candidate is measured. The comparison
   enters the tree unchanged in the one implementation commit.
2. The native float region of Decisions 1 to 6, and the
   controls. Run rune-suite, rune-clippy, project-suite,
   root-tests and cross by their stage commands, plus fmt,
   Clippy and preflight, and the fixed-route gate. Commit
   unsigned.
3. Review, signing, one complete final, Results.
