# Implementation plan 0465: Borrowed Arrow morsels run on a prepared column without a copy

Plan: plans/adr/0465_borrowed_arrow_morsels_run_on_a_prepared_column_without_a_copy.md.

## Steps

1. Map on the published base 8920e1ad, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - each measured shape's admission and driver;
   - whether `PreparedColumn` is `Send` and `Sync`;
   - the layout and answer matrix, frozen from the existing whole
     call;
   - the failure matrix;
   - the no-copy witnesses, the planted copies and any hook they
     need;
   - the timing matrix and its A/A protocol;
   - the predicted identity changes, the naming delta, the Miri pins
     and the test counts.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the Polars adapter's tests, the
     final's controls, `cross` and the measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate: Controls 1 to 4, 6 and 7 on
   nano, then the identities, the gate and the corpus; Control 5 on
   optiplex. Commands and output hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check, the timing report and the attribution of
   each per-record gate difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
