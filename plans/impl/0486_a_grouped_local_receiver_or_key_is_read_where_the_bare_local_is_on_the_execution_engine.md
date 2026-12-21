# Implementation plan 0486: A grouped local receiver or key is read where the bare local is on the execution engine

Plan: plans/adr/0486_a_grouped_local_receiver_or_key_is_read_where_the_bare_local_is_on_the_execution_engine.md.

## Steps

1. Map on the published base 4d5d664c, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - every lowering site that defers a bare local's read, receivers
     and keys alike, the packed array's own receiver and key handling,
     which of them a grouped local misses today, the read and store
     order of each after the change, and how the depth limit is kept;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, with each error's exact message and location, the exact
     bytes of stdout and stderr, and the base's execution result for
     each case that differs;
   - the differential's cases with their forced legacy results on the
     base, expected candidate routes and reasons, and the budget and
     interrupt cases with their pass rules;
   - every pinned test and fixture whose expected result changes,
     including programs that shell scripts, C tests and Python tools
     generate;
   - the compile-time allocation comparison of Decision 6 and its
     inputs;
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
7. After the first final failed (Problem 4): one unsigned commit on
   the amended plan, with the reviewed tree f368e143 plus Decision 9
   in `tools/column/memory_live.py` and
   `tools/column/test_memory_resources.py`. On nano, these pass under
   the final's real recipe: the final's full controls, the tools'
   tests, formatting, the preflight and
   `ci/commit_subjects.py --development`. Then Control 6 runs on the
   exact candidate. If no identity input changes, the identities,
   gate and corpus of f368e143 stand, and the hand-off shows this;
   otherwise they run again. Review and signing follow step 5, then
   one complete final on nano.
