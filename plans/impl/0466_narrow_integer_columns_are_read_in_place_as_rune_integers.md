# Implementation plan 0466: Narrow integer columns are read in place as Rune integers

Plan: plans/adr/0466_narrow_integer_columns_are_read_in_place_as_rune_integers.md.

## Steps

1. Map on the published base a0dacecb, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file;
   - the preparation barrier and every path to `Scalar::Stock`;
   - the drivers that admit each narrow width and their witness;
   - the answer matrix, frozen from the I64 run on the same values;
   - the failure matrix;
   - the 0465 tools affected;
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
3. On the exact unsigned candidate: Controls 1 to 5, 7 and 8 on
   nano, then the identities, the gate and the corpus; Control 6 on
   optiplex. Commands and output hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check, the timing report and the attribution of
   each per-record gate difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
