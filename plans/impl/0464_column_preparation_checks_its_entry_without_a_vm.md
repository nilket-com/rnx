# Implementation plan 0464: Column preparation checks its entry without a VM

Plan: plans/adr/0464_column_preparation_checks_its_entry_without_a_vm.md.

## Steps

1. Map on the published base b4ef5a63, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - each case's outcome through `Vm::execute`, kind and payload;
   - each reachable case's result through `Kernel::prepare` and the
     Polars adapter;
   - the byte-limit sweep;
   - the inventory's rows, constructor sites and file oracles, with
     the expected candidate sets;
   - the pinning tests and their planned changes;
   - the predicted identity changes, the naming delta and the Miri
     pins.

   The expected outcomes are frozen here, before the resolver is
   shared, by a probe that does not use it. The reviewed map and
   its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the Polars adapter's tests, the
     final's controls, `cross` and the measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 7, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of each per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
