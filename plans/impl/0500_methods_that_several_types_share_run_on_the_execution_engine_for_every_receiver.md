# Implementation plan 0500: Methods that several types share run on the execution engine for every receiver

Plan: plans/adr/0500_methods_that_several_types_share_run_on_the_execution_engine_for_every_receiver.md.

## Steps

1. Map on the published base 41bc5b5c, read-only except for a pilot in
   scratch, with everything Control 1 asks for. Both reviewers accept it
   before any edit. The map and its hash stay in scratch.
2. The change, one unsigned commit on the plan, with the gate's
   declarations if an item of its inventory changed. The comparison of
   all 40 items runs first. The order of the work inside the commit is:
   `VecDeque` as a type without a representation, with its three lists
   and its tests; the evidence for the three providers that have none;
   the bodies that are missing; the dispatch for the five names; then
   the deletions. No method is admitted in any build that is tested
   before its check of the context is in it. A mistake in an added
   test's fixture is corrected without a stop if the product, the map
   and every assertion stay as strong, and the hand-off lists it. On
   nano, stopping at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight, the recorded hashes and
     `ci/commit_subjects.py --development`;
   - a build of the gate's controller on this exact commit first, then
     the exact exports, with the list of scored bodies that changed and
     the cause of each, then the small loops, the counts by size and the
     startup count of Decision 10, then the gate;
   - the differential, the compiled-code digests, the engine tests, the
     context tests, the tests of the limits and of the injected
     failures, the session tests with the notebook's, both stack
     headroom tests, the frame bounds and the allocation comparison;
   - all 56 shared contracts of `rune-suite`, and then `wrong_arity`
     alone with nothing beside it;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, those with the `doc` feature first, the root
     suites, the final's controls, the engine image's controls, the
     adapters, `cross` and the measurement cases;
   - a compile-only sweep of every configuration the final builds for a
     touched package, with dependency info, that covers every touched
     Rust file.
3. On the exact unsigned candidate, on nano: Controls 3 to 6, the
   identities and the corpus, and the gate and the startup count again
   if the exports differ from those of Step 2. Commands and output
   hashes are kept for the Results. No log is overwritten: each step
   writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each gate difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.
