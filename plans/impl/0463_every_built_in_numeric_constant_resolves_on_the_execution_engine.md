# Implementation plan 0463: Every built-in numeric constant resolves on the execution engine

Plan: plans/adr/0463_every_built_in_numeric_constant_resolves_on_the_execution_engine.md.

## Steps

1. Map on the published base ae2a19fe, read-only, handed over for
   review before any edit. It lists:
   - each of the 34 constants with its module, registered type and
     value, and whether execution admits it;
   - each constant's route in the six positions of Control 1, a
     method receiver among them, in a file under both native
     requests, in a fresh `eval` and in an execution REPL, with
     value, exit and diagnostic;
   - every pinned refusal or route the change moves, the three
     assertions of Problem 3 included, and its planned change;
   - where Decision 3's enumeration test reads the registered
     constants, since the context's own tables are private;
   - the predicted identity changes, the naming delta and the Miri
     pins.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the final's controls, `cross` and the
     measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 7, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of any per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
