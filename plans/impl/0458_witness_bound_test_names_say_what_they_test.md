# Implementation plan 0458: Witness-bound test names say what they test

Plan: plans/adr/0458_witness_bound_test_names_say_what_they_test.md.

## Steps

1. Rename map on the published base e5f23f1c, read-only, handed
   over for review before any edit, in 0457's format. It lists
   every move with its old and new module or file path, every
   declaration site and use by file and line, with owner, kind, old
   name and new name, and a per-site replacement where one name has
   several sites. The map also lists:
   - every `#[path]`, `include!` and `include_str!` path in or to a
     moved file, with its target's hash on the base and, as
     predicted, on the candidate;
   - the two `native.json` values and the 26 `ci/data_consumers.json`
     consumer paths, old and new;
   - the Miri includes in `execution/tests/mod.rs` and the
     `cfg`-dependent references in `cmp_ordering/control_stock.rs`;
   - the witness's three slots and the contract's translation, with
     each fault its tests show;
   - every code kept in a touched file, with its Decision 3 or 8
     reason, and the STYLE fixes in touched files;
   - the expected surviving baseline keys with their counts, by
     component;
   - the RE files whose contents change;
   - the predicted target and test names that change, per test
     binary and configuration, with the Miri listing and the
     `embedding-inventory-doc` library, and the exact sets the two
     `native.json` selectors choose.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the moves as Git renames, the contract change, the STYLE fixes
   in touched files and the baseline recount. On nano: formatting,
   Clippy, the guard's and the tools' tests, the preflight,
   `ci/commit_subjects.py --development`, the final's controls and
   `python-list`, the affected library tests and the measurement
   cases pass. A compile-only sweep of every configuration the
   final builds for a touched package, with dependency info, covers
   every touched Rust file, and the pinned Miri configuration
   compiles and lists (Control 5).
3. Controls 1 to 7 on the exact candidate, then the identities,
   the gate and the corpus on nano, with commands and output hashes
   kept for the Results. Control 6 compares the actual listings on
   both sides with the map's predictions, resolves the two
   `native.json` selections as exact sets on both sides, and lists
   the standalone ignored collector by its exact path without
   running it. Control 7 runs the contract with each of its seven
   faults inside the existing test.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check, and the attribution of every per-record
   gate difference.
5. Review, signing, one complete final on nano, Results.
