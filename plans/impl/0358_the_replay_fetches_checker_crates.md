# Implementation plan 0358: The replay fetches checker crates

Status: Proposed

Paired ADR: ../adr/0358_the_replay_fetches_checker_crates.md.

1. The fetch of Decisions 1 and 2 and the controls. Run
   final-controls by its stage command, plus fmt, Clippy and
   preflight, and Control 3. Commit unsigned.
2. Review, signing, one complete final, Results.
