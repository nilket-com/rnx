# Implementation plan 0375: A file drives ready async streams

Status: Proposed

Paired ADR: ../adr/0375_a_file_drives_ready_async_streams.md.

1. The ready stream, its `next()` and `resume()` operations and
   the select over fresh `next()` operations of Decisions 1 to
   6, and the controls. Run rune-suite, rune-clippy,
   project-suite, root-tests and cross by their stage commands,
   plus fmt, Clippy and preflight, and the fixed-route gate.
   Commit unsigned.
2. Review, signing, one complete final, Results.
