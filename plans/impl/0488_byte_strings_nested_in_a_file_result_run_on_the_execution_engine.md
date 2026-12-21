# Implementation plan 0488: Byte strings nested in a file's result run on the execution engine

Plan: plans/adr/0488_byte_strings_nested_in_a_file_result_run_on_the_execution_engine.md.

## Steps

1. Map on the published base 92e96eab, read-only, with everything
   Control 1 asks for. Both reviewers accept it before any edit. The map
   and its hash stay in scratch.
2. One printing path, one unsigned commit on the plan: the map applied,
   the removals of Decision 1 included. On nano, in this order, stopping
   at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight and `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each that the map did not name;
   - the differential, the execution-only tests, both stack headroom
     tests, the frame bounds and the allocation comparison;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, the root suites, the final's controls, the
     engine image's controls, the adapters, `cross` and the measurement
     cases;
   - a compile-only sweep of every configuration the final builds for a
     touched package, with dependency info, that covers every touched
     Rust file.
3. On the exact unsigned candidate, on nano: Controls 3 and 4, the
   identities, the gate, the printing measurement of Decision 6 and the
   corpus. Commands and output hashes are kept for the Results. No log
   is overwritten: each step writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check, the attribution of each gate difference and the list
   of moved tests.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.
