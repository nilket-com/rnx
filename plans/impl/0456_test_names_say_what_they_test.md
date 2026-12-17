# Implementation plan 0456: Test names say what they test

Plan: plans/adr/0456_test_names_say_what_they_test.md.

## Steps

1. Rename map on the published base 0e359b8a, read-only, handed
   over for review before any edit. It lists every declaration site
   and use by file and line, with owner, kind, old name and new
   name, and a per-site replacement where one name has several
   sites. The map also lists:
   - the five moves, with their old and new paths, module
     declarations and Cargo target names;
   - the five selector entries of Decision 3, with their files and
     lines;
   - every record-numbered name that stays, with its Decision 2 or
     Decision 4 reason;
   - the touched-file STYLE fixes, by file and line, including
     STYLE-only test renames such as the one at
     `tests/repl.rs:305`;
   - the expected surviving baseline keys with their counts, by
     component;
   - the predicted target and test names that change, per test
     binary and configuration, including the REPL tests with
     `test-support`.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the five moves as Git renames, the STYLE fixes in touched files
   and the baseline recount. On nano: formatting, Clippy, the
   guard's and the tools' tests, the preflight,
   `ci/commit_subjects.py --development`, the final's controls and
   `python-list`, the affected library tests and the measurement
   cases pass. A compile-only sweep of every configuration the
   final builds for a touched package, with dependency info, covers
   every touched Rust file, and the REPL tests compile with
   `test-support` (Control 5).
3. Controls 1 to 6 on the exact candidate, then the identities,
   the gate and the corpus on nano, with commands and output
   hashes kept for the Results. Control 6 compares the actual
   listings on both sides, the REPL's with `test-support`
   included, with the map's predictions, and resolves each changed
   selector in its own binary and configuration on both sides.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check.
5. Review, signing, one complete final on nano, Results.
