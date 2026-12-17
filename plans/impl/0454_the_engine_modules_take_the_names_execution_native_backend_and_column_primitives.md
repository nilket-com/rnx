# Implementation plan 0454: The engine modules take the names execution, native backend and column primitives

Plan:
plans/adr/0454_the_engine_modules_take_the_names_execution_native_backend_and_column_primitives.md.

## Steps

1. Inventory on the published base 24ff947d, read-only, handed
   over for review before any edit:
   - `move.tsv` and the 62 frozen hashes rechecked against the
     tree;
   - every live input outside the driver's reach, starting with
     the measurement harness imports, each with file, line and
     reason;
   - the recipe inputs the move would touch (expected: none);
   - old-name occurrences by class, with counts.
2. Design note before any edit, for review. It covers:
   - the live-fix list of Decision 2 and the `build_recipe.py`
     block rule;
   - the classes and counts of old-name occurrences Control 1
     allows after the move;
   - the Miri refresh, and how the 48 stale helpers are matched by
     helper and translated path;
   - the identity procedure, the interface each identity is
     checked at, and where its receipts live;
   - how Controls 1, 2 and 5 run from a 24ff947d checkout against
     the candidate, with the 0453 rules they carry;
   - the expected per-record gate differences, from the
     rehearsal's attribution;
   - the tests of the Controls, with their files.
3. The change, one unsigned commit on the plan: the driver run,
   the live fixes, rustfmt, the naming baseline recount, the 27
   Miri fields and the deletions of Decision 7. On nano:
   formatting, Clippy, the guard's and the tools' tests, the
   preflight, `ci/commit_subjects.py --development`, the final's
   controls and `python-list`, and the measurement cases pass.
4. Controls 1, 2 and 5 on the exact candidate, then the
   identities, the gate and the corpus on nano, with commands and
   output hashes kept for the Results.
5. Hand-off: the complete unsigned candidate with the command and
   result of every check.
6. Review, signing, one complete final on nano, Results.
