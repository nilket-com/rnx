# Implementation plan 0376: An async closure is awaited once

Status: Proposed

Paired ADR: ../adr/0376_an_async_closure_is_awaited_once.md.

1. The immediately called async closure of Decisions 1 to 6, and
   the controls. Run rune-suite, rune-clippy, project-suite,
   root-tests and cross by their stage commands, plus fmt,
   Clippy and preflight, and the fixed-route gate. Commit
   unsigned.
2. Review, signing, one complete final, Results.
