# Implementation plan 0370: A generator resumes and collects

Status: Proposed

Paired ADR: ../adr/0370_a_generator_resumes_and_collects.md.

1. `resume`, its `GeneratorState` patterns and
   `iter().collect()` of Decisions 1 to 7, and the controls. Run
   rune-suite, rune-clippy, project-suite, root-tests and cross
   by their stage commands, plus fmt, Clippy and preflight, and
   the fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.
