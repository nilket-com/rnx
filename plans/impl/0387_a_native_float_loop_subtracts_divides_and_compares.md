# Implementation plan 0387: A native float loop subtracts, divides and compares

Status: Proposed

Paired ADR:
../adr/0387_a_native_float_loop_subtracts_divides_and_compares.md.

1. Baseline. Write the comparison of Decision 7, fix it by hash,
   measure the base on the published runner and send the
   figures. Claude and Codex fix the limit before any candidate
   is measured. The comparison enters the tree unchanged in the
   one implementation commit.
2. The operations of Decisions 1 to 6, and the controls. Before
   hand-off run fmt, rune-clippy, the library tests of the
   region and native code, preflight, the comparison's parity
   and the fixed-route gate. The broad suites, rune-suite,
   project-suite, root-tests and cross, run once, in the final.
   Commit unsigned.
3. Review, signing, one complete final, Results.
