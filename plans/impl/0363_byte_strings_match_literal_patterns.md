# Implementation plan 0363: Byte strings match literal patterns

Status: Proposed

Paired ADR: ../adr/0363_byte_strings_match_literal_patterns.md.

1. The match of Decisions 1 to 5 and the controls. Run
   rune-suite, root-tests and cross by their stage commands,
   plus fmt, Clippy and preflight, and the fixed-route gate.
   Commit unsigned.
2. Review, signing, one complete final, Results.
