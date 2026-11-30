# Implementation plan 0372: A file holds a named async call

Status: Proposed

Paired ADR: ../adr/0372_a_file_holds_a_named_async_call.md.

1. The held future, its single await and its release of
   Decisions 1 to 5, and the controls. Run rune-suite,
   rune-clippy, project-suite, root-tests and cross by their
   stage commands, plus fmt, Clippy and preflight, and the
   fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.
