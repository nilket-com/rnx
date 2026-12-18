# Implementation plan 0462: The root suite passes in both reduced feature configurations, and the final runs them

Plan: plans/adr/0462_the_root_suite_passes_in_both_reduced_feature_configurations_and_the_final_runs_them.md.

## Steps

1. Map on the published base edfba288, read-only, handed over for
   review before any edit. It lists:
   - each of the 11 tests with each of its assertions and the
     accounting-off counterpart, and the session parity ledger's
     sites;
   - each Python fixture's checks after its old stopping point, how
     the driver passes the accounting mode, and the marker and
     driver check;
   - the two stages' names, lane, positions, prerequisites and
     selection rule, with the lane estimate, every pinned site and
     its planned change, and the witness successors;
   - the predicted identity changes, the naming delta and the Miri
     pins.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the final's controls and `python-list`, the three root
     commands of Control 2, `cross`, and the measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 6, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of any per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
