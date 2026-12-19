# Implementation plan 0473: Qualified Vec insert and remove reach a certified provider on the execution engine

Plan: plans/adr/0473_qualified_vec_insert_and_remove_reach_a_certified_provider_on_the_execution_engine.md.

## Steps

1. Map on the published base caf03ede, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch;
   - how the providers are certified, and what keeps a site on
     today's path when they are not;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, and the store's invariants under each call;
   - the differential's cases with their forced legacy results on the
     base, expected candidate routes and reasons, and the budget and
     interrupt cases with their pass rules;
   - the report of Decision 4;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's tests, the preflight and
     `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the final's controls, `cross` and the
     measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 4, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of each per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
