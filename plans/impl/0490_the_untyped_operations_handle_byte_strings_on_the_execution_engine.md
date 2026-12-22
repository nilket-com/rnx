# Implementation plan 0490: The untyped operations handle byte strings on the execution engine

Plan: plans/adr/0490_the_untyped_operations_handle_byte_strings_on_the_execution_engine.md.

## Steps

1. Map on the published base 8a47518c, read-only, with everything
   Control 1 asks for. Both reviewers accept it before any edit. The map
   and its hash stay in scratch.
2. The operations of Decision 2 and their certificates, one unsigned
   commit on the plan. Before the commit, every added or changed test
   and the tests beside them pass on the development build. A mistake in
   an added test's fixture is then corrected without a stop if the
   product, the map and every assertion stay as strong, and the hand-off
   lists it. On nano, stopping at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight and `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each;
   - the differential, the compiled-code digests, the engine tests, the
     context tests, both stack headroom tests, the frame bounds and the
     allocation comparison;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, the root suites, the final's controls, the
     engine image's controls, the adapters, `cross` and the measurement
     cases;
   - a compile-only sweep of every configuration the final builds for a
     touched package, with dependency info, that covers every touched
     Rust file.
3. On the exact unsigned candidate, on nano: Controls 3 and 4, the
   identities, the gate, the startup measurement of Decision 5 and the
   corpus. Commands and output hashes are kept for the Results. No log
   is overwritten: each step writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each gate difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.
