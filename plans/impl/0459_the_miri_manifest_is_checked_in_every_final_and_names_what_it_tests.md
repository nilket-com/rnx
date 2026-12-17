# Implementation plan 0459: The Miri manifest is checked in every final and names what it tests

Plan: plans/adr/0459_the_miri_manifest_is_checked_in_every_final_and_names_what_it_tests.md.

## Steps

1. Map on the published base c1a803ac, read-only, handed over for
   review before any edit. It lists:
   - each of the 98 row names and 78 group keys, old and new, with
     the selector and the test documentation or implementation each
     new name comes from;
   - the declaration and ten caller sites of
     `c13_insert_raw_fixture`, by file and line;
   - every pin to refresh. For the 48 stale rows, the source's diff
     from `3930b1cb4:rune/<fixture_source>`, with `execution/` read
     as `experimental_core/` where the path has it, to the
     predicted candidate (stat and hash), and whether each row's
     selected test changed; for rows that `miri_rows!` generates,
     the row's mapping, its case helper and its data separately;
   - the predicted manifest and its size against the 56,530 byte
     cap;
   - the sorted task order on the base and as predicted, by
     estimate and ID, with every change marked and each group's
     rows adjacent;
   - the changed RE files and the expected naming baseline.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the new manifest test and the refreshed pins. On nano:
   formatting, Clippy, the guard's and the tools' tests, the
   preflight, `ci/commit_subjects.py --development`, the final's
   controls and `python-list`, the affected library tests and the
   measurement cases pass. A compile-only sweep of every
   configuration the final builds for a touched package, with
   dependency info, covers every touched Rust file, and the pinned
   Miri configuration compiles and lists.
3. Controls 1 to 5 on the exact unsigned candidate, with the
   manifest checks, then the identities, the gate and the corpus on
   nano, with commands and output hashes kept for the Results.
   Control 3 overlays the new test on the base's manifest and
   sources, and runs its four faults in a scratch copy.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of every per-record
   gate difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. Control 6 on the signed implementation, once, on an idle nano:
   `xtask verify --suite miri` into a new output directory with
   HEAD unchanged, and the hashed table of group times.
7. One complete final on nano, then Results.
