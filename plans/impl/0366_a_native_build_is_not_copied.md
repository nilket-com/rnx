# Implementation plan 0366: A native build is not copied

Status: Proposed

Paired ADR: ../adr/0366_a_native_build_is_not_copied.md.

1. The build and checkout change of Decisions 1 to 4 and the
   controls. Run rune-suite, root-tests and cross by their stage
   commands, plus fmt, Clippy and preflight, and the fixed-route
   gate. Commit unsigned.
2. Review, signing, one complete final, Results.
