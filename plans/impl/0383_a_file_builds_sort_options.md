# Implementation plan 0383: A file builds sort options

Status: Proposed

Paired ADR: ../adr/0383_a_file_builds_sort_options.md.

1. The two options calls of Decisions 1 to 6, and the controls.
   Run rune-suite, rune-clippy, project-suite, root-tests, cross
   and file-adapter-parity by their stage commands, the adapter
   and image stages the change touches, plus fmt, Clippy and
   preflight, and the fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.
