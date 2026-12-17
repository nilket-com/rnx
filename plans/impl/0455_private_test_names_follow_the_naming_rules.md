# Implementation plan 0455: Private test names follow the naming rules

Plan:
plans/adr/0455_private_test_names_follow_the_naming_rules.md.

## Steps

1. Rename map on the published base 2268e3ea, read-only, handed
   over for review before any edit. It lists every declaration site
   and use by file and line, with owner, kind, old name and new
   name, and a per-site replacement where one name has several
   sites. A key can stand for several declarations: the 329
   shortlisted keys are 360 declarations. The map also lists:
   - each excluded file and owner with its reason (Decisions 1
     and 2);
   - the touched-file STYLE fixes, by file and line, including
     STYLE-only renames and diagnostics;
   - the expected surviving baseline keys with their counts, by
     component;
   - the predicted test names that change, per test binary,
     configuration and Python suite.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the STYLE fixes in touched files and the baseline recount. On
   nano: formatting, Clippy, the guard's and the tools' tests, the
   preflight, `ci/commit_subjects.py --development`, the final's
   controls and `python-list`, and the measurement cases pass.
3. Controls 1 to 4 on the exact candidate, then the identities,
   the gate and the corpus on nano, with commands and output
   hashes kept for the Results. Control 4 compares the actual
   listings with the map's predictions.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check.
5. Review, signing, one complete final on nano, Results.
