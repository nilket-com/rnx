# Implementation plan 0495: Sequences equal the elements that a range or an iterator yields

Plan: plans/adr/0495_sequences_equal_the_elements_that_a_range_or_an_iterator_yields.md.

## Steps

1. Map on the published base f0f51d8e, read-only except for a pilot in
   scratch, with everything Control 1 asks for. Both reviewers accept it
   before any edit. The map and its hash stay in scratch.
2. The change, one unsigned commit on the plan, with the gate's
   declarations if an item of its inventory changed. The comparison of
   all 40 items runs first. A mistake in an added test's fixture is
   corrected without a stop if the product, the map and every assertion
   stay as strong, and the hand-off lists it. On nano, stopping at the
   first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight, the recorded hashes and
     `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each, then the loops, the growth and the startup count
     of Decision 6, then the gate;
   - the differential, the compiled-code digests, the engine tests, the
     session tests with the notebook's, both stack headroom tests, the
     frame bounds and the allocation comparison;
   - all 56 shared contracts of `rune-suite`, and then `wrong_arity`
     alone with nothing beside it;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, the root suites, the final's controls, the
     engine image's controls, the adapters, `cross` and the measurement
     cases;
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
