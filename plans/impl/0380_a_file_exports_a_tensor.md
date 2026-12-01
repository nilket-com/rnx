# Implementation plan 0380: A file exports a tensor

Status: Proposed

Paired ADR: ../adr/0380_a_file_exports_a_tensor.md.

1. The tensor export of Decisions 1 to 5, and the controls. Run
   rune-suite, rune-clippy, project-suite, root-tests and cross
   by their stage commands, the adapter stages the change
   touches, plus fmt, Clippy and preflight, and the fixed-route
   gate. Commit unsigned.
2. Review, signing, one complete final, Results.
