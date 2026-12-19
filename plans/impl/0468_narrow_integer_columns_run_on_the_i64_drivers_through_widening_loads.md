# Implementation plan 0468: Narrow integer columns run on the I64 drivers through widening loads

Plan: plans/adr/0468_narrow_integer_columns_run_on_the_i64_drivers_through_widening_loads.md.

## Steps

1. Map on the published base 92afb7f7, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file;
   - each driver and path, how it widens each narrow width, its
     scratch and its fault rescan, and the driver witness;
   - 0466's answer and failure matrices, with any added cases and
     their I64 twins' answers on 92afb7f7, and the byte thresholds
     pinned again;
   - the widening scratch: its bound, and where the fresh and reuse
     paths charge it to the byte limit;
   - the 0465 and 0466 tools affected;
   - the timing matrix with each point's predicted driver;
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
