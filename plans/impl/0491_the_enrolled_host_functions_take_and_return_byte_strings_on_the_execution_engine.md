# Implementation plan 0491: The enrolled host functions take and return byte strings on the execution engine

Plan: plans/adr/0491_the_enrolled_host_functions_take_and_return_byte_strings_on_the_execution_engine.md.

## Steps

1. Map on the published base 23ec9b51, read-only, with everything
   Control 1 asks for. Both reviewers accept it before any edit. The map
   and its hash stay in scratch.
2. The conversions of Decisions 3 to 8, one unsigned commit on the plan,
   with the gate's declarations if an item of its inventory changed. The
   comparison of all 40 items runs first. Before the commit, every added
   or changed test and the tests beside them pass on the development
   build. A mistake in an added test's fixture is then corrected without
   a stop if the product, the map and every assertion stay as strong,
   and the hand-off lists it. On nano, stopping at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight and `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each, and then the small loops of Decision 10;
   - the differential, the compiled-code digests, the engine tests, the
     context tests, the tests of the host functions with their effects,
     both stack headroom tests, the frame bounds and the allocation
     comparison;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, the root suites, the final's controls, the
     engine image's controls, the adapters, `cross` and the measurement
     cases;
   - a compile-only sweep of every configuration the final builds for a
     touched package, with dependency info, that covers every touched
     Rust file.
3. On the exact unsigned candidate, on nano: Controls 3 and 4, the
   identities, the gate, the startup measurement of Decision 10 and the
   corpus. Commands and output hashes are kept for the Results. No log
   is overwritten: each step writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each gate difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.
