# Implementation plan 0492: Byte strings run anywhere in a program on the execution engine

Plan: plans/adr/0492_byte_strings_run_anywhere_in_a_program_on_the_execution_engine.md.

## Steps

1. Map on the published base 52fcceb6, read-only except for a pilot in
   scratch, with everything Control 1 asks for. Both reviewers accept it
   before any edit. The map and its hash stay in scratch.
2. The change, one unsigned commit on the plan, with the gate's
   declarations if an item of its inventory changed. The comparison of
   all 40 items runs first. The order of the work inside the commit is:
   the evidence and the check of values that cross, the general literal,
   pattern and known receiver, then the deletions. Admission is not
   enabled in any build that is tested before the first part is
   complete. A mistake in an added test's fixture is corrected without a
   stop if the product, the map and every assertion stay as strong, and
   the hand-off lists it. On nano, stopping at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight, the recorded hashes and
     `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each, and then the small loops of Decision 11;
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
3. On the exact unsigned candidate, on nano: Controls 3 to 6, the
   identities, the gate, the startup measurement of Decision 11 and the
   corpus. Commands and output hashes are kept for the Results. No log
   is overwritten: each step writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each gate difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.
