# Implementation plan 0439: Builds without the doc feature carry no registration documentation

Status: Proposed

Paired ADR:
../adr/0439_builds_without_the_doc_feature_carry_no_registration_documentation.md.

1. Baseline. On the published base 8c6c2eac, record the
   installed rnx ELF hash, its relative relocation count and the
   census of Problem 2 by emitter, and the doc-enabled
   documentation lines and argument names of every registration
   in Rune's own modules, as the reference for Control 2.
2. Read the registration macros and every consumer of their
   documentation and argument-name fields, and list the emitters
   in scope under Decision 3 before changing code. Send the
   list.
3. The change, with the tests of Controls 2 to 4, including the
   external test crate.
4. Feasibility per Decision 5: the unscored ELF census of the
   candidate and the reading of the gate's bands. Stop and
   report at the first that fails.
5. Before hand-off run fmt, rune-clippy, the library tests for
   rune-macros, and for rune with and without `rune/doc`, the
   documentation and language-server tests, preflight on the
   signed plan with the candidate changes in the worktree, and
   the standalone xtask native suite, and verify the source
   inventory against the base. Add no Python file to rnx. Commit
   the complete candidate unsigned. Run the fixed-route gate on
   nano, then, after it passes, the corpus in both modes, and
   hand in that commit with the command and result of every
   check. A replacement unsigned candidate requires fresh
   scores.
6. Review, signing, one complete final on strix, Results.
