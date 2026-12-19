# Implementation plan 0469: Column kernels can require the core at preparation

Plan: plans/adr/0469_column_kernels_can_require_the_core_at_preparation.md.

## Steps

1. Map on the published base 1f0b911f, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file;
   - each preparation outcome, by constructor and signature class;
   - the added tests;
   - the observer pins affected;
   - the predicted identity changes, the naming delta, the Miri pins
     and the test counts.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the Polars adapter's tests, the
     final's controls and `cross`.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 4, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check, and the attribution of each per-record
   gate difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
7. After the first final failed (Problem 3): one unsigned commit on
   the amended plan, with the reviewed tree 0cacfa77 plus Decision 9
   in `tools/column/memory_live.py` and
   `tools/column/test_memory_resources.py`. On nano, these pass under
   the final's real recipe: the final's full controls, the tools'
   tests, formatting, the preflight and
   `ci/commit_subjects.py --development`. Then Control 6 runs on the
   exact candidate. If no identity input changes, the identities,
   gate and corpus of 0cacfa77 stand, and the hand-off shows this;
   otherwise they run again. Review and signing follow step 5, then
   one complete final on nano.
