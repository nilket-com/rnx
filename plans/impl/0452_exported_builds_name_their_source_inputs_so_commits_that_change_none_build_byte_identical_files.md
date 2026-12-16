# Implementation plan 0452: Exported builds name their source inputs, so commits that change none build byte-identical files

Plan:
plans/adr/0452_exported_builds_name_their_source_inputs_so_commits_that_change_none_build_byte_identical_files.md.

## Steps

1. Baseline. On the published base 71a663ae, reproduce the
   inventory's exported pair once on nano with its frozen
   recipe: the base and scratch commit 323dd242, taken from the
   inventory's retained repository or recreated by its setup
   script and checked against that hash, built cold, giving the
   499 differing bytes of the installed runner and the equal
   engine image and file helper. Record every consumer of the
   identity that Problem 5 names, with its file and line, in rnx
   and in the rnx-bench followers.
2. Design note before any product edit, for review. It covers
   the version line and its aliases; the provenance states and
   their constructors; each artifact's manifest and the class of
   every entry; the framing and order of the ID; both coverage
   passes, with where the nested engine's dep-info is captured;
   the canonical form of the identity code; the digest and its
   tag; the receipt's format, location, verifier and the trust
   source of each check; the worker compatibility ID; the gate's
   development stage and how fresh, warm and shared builds carry
   the receipt, including when a reconstruction the verifier
   owns may be kept and rechecked for the same commit, recipe
   and bytes, with no warm cache validating itself; the
   swapped-wrapper negative control of
   `export-cargo-home-repro.sh`, kept apart from accepted
   exports; the carry-forward verifier and its decision receipt;
   how the next timing follower records and checks receipts,
   with historical followers left untouched; and the tests of
   the Controls with their files.
3. Controls frozen before the product changes, in a test-only
   commit on 71a663ae: the pairs, plants and faults of Controls
   1 to 4 and 9 with their expected outcomes as the accepted
   design note states them, and the outcomes of Controls 5 to 8
   recorded from the base where the base can express them.
4. The change and its controls. Develop on nano; quality and
   scoped checks, the affected library tests, the release
   metadata test and full runs of `export-repro.sh` and
   `export-cargo-home-repro.sh` pass before the gate, then the
   fixed-route gate and the corpus in both modes on nano.
   Hand-off is the complete unsigned candidate commit with the
   command and result of every check.
5. Demonstration on the candidate, on nano: each pair of Control
   1 built cold through the installed export route, compared as
   whole files, with both receipts verified as Decision 6
   states.
6. Review, signing, one complete final on nano, Results.

