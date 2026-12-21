# Implementation plan 0484: Byte-string clear and index assignment run on the execution engine

Plan: plans/adr/0484_byte_string_clear_and_index_assignment_run_on_the_execution_engine.md.

## Steps

1. Map on the published base 3b51e394, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how the receiver, the method, the assignment, the key and the
     value are proved, why no admitted key or value can reach the
     receiver, and how each error is raised in the legacy VM's order;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, with each error's exact message and location, both first
     refusals of each shifted case, and the charges and releases the
     execution-only tests of Decision 5 expect;
   - the differential's cases with their forced legacy results on the
     base, or for frontend negatives their first diagnostics, expected
     candidate routes and reasons, and the budget and interrupt cases
     with their pass rules;
   - every pinned test and fixture whose route changes, including
     programs that shell scripts, C tests and Python tools generate;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's tests, the preflight and
     `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the final's controls, the engine image's
     controls, `cross` and the measurement cases.

   Both stack headroom tests and the compile-time allocation comparison
   of Decision 6 pass before the suite. A compile-only sweep of every
   configuration the final builds for a touched package, with
   dependency info, covers every touched Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 4, the
   identities, then the screen of Decision 6 on the exact exports,
   and only if it passes, the gate and the corpus. Commands and
   output hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of each per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
