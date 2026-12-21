# Implementation plan 0487: A byte string passed down a call chain runs on the execution engine

Plan: plans/adr/0487_a_byte_string_passed_down_a_call_chain_runs_on_the_execution_engine.md.

## Steps

1. Map on the published base 72c29817, read-only, handed over for review
   before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change may
     touch, which functions the scored programs execute, and how the
     change stays out of them, with no file under `src/`;
   - how the proof finds each chain over the whole file in any compile
     order, matches each call to its emitted call, argument slot and
     callee binding, finds second calls, function values, dead calls and
     cycles, specializes nothing before the chain is proven, keeps a
     refused chain's first refusal and closes helpers to direct entry;
   - how the parameter holds the caller's entry and how each entry is
     released;
   - the legacy VM's behavior for each case of Decision 3, from the
     base:
     - each error's exact message and location;
     - the exact bytes of stdout and stderr;
     - both first refusals of each shifted case;
     - the entries, owners and releases the execution-only tests of
       Decision 5 expect;
   - the differential's cases with their forced legacy results on the
     base, or for frontend negatives their first diagnostics, expected
     candidate routes and reasons, and the budget and interrupt cases
     with their pass rules;
   - every pinned test and fixture whose route changes, including
     programs that shell scripts, C tests and Python tools generate;
   - the compile-time allocation comparison of Decision 6 and its
     inputs;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, development compilation and the exact exports come first, then
   the screen of Decision 6 on those exports. Only if the screen passes
   do these run:
   - formatting, Clippy, the guard's tests, the preflight and
     `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs for
     it, the root suites, the final's controls, the engine image's
     controls, `cross` and the measurement cases.

   Both stack headroom tests and the compile-time allocation comparison
   of Decision 6 pass before the suite. A compile-only sweep of every
   configuration the final builds for a touched package, with dependency
   info, covers every touched Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 4, the
   identities, the gate and the corpus. Commands and output hashes are
   kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.
