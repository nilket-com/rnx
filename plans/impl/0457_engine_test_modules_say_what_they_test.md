# Implementation plan 0457: Engine test modules say what they test

Plan: plans/adr/0457_engine_test_modules_say_what_they_test.md.

## Steps

1. Rename map on the published base 6d8878c6, read-only, handed
   over for review before any edit. It lists every move with its
   old and new module path and its declaration site, and every
   declaration site and use by file and line, with owner, kind, old
   name and new name, and a per-site replacement where one name has
   several sites. The map also lists:
   - every formatted worker prefix with each assembled worker name,
     old and new, per configuration, the external `read_three`
     worker included;
   - every `include_str!` in a moved file with its target path and
     the target's hash on the base and, as predicted, on the
     candidate;
   - the two `session_collection_miri.json` entries;
   - every short code kept in the boundary files, with its Decision
     5 reason;
   - the touched-file STYLE fixes, by file and line;
   - the expected surviving baseline keys with their counts, by
     component;
   - the RE files whose contents change;
   - the predicted target and test names that change, per test
     binary and configuration.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the moves as Git renames, the STYLE fixes in touched files and
   the baseline recount. On nano: formatting, Clippy, the guard's
   and the tools' tests, the preflight,
   `ci/commit_subjects.py --development`, the final's controls and
   `python-list`, the affected library tests and the measurement
   cases pass. A compile-only sweep of every configuration the
   final builds for a touched package, with dependency info, covers
   every touched Rust file (Control 5).
3. Controls 1 to 6 on the exact candidate, then the identities,
   the gate and the corpus on nano, with commands and output hashes
   kept for the Results. Control 6 compares the actual listings on
   both sides with the map's predictions and resolves each of the
   113 changed ignored workers, as its parent assembles it or by
   its full path, in its own binary and configuration on both
   sides.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check, and the attribution of every per-record
   gate difference.
5. Review, signing, one complete final on nano, Results.
