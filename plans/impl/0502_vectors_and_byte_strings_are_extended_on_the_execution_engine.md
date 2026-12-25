# Implementation plan 0502: Vectors and byte strings are extended on the execution engine

Plan: plans/adr/0502_vectors_and_byte_strings_are_extended_on_the_execution_engine.md.

## Steps

1. The map is the accepted one, 8b245e8e, on cd648f60. The product files
   of the published base are the same.
2. The change, one unsigned commit on the plan: the files of the
   accepted candidate afe914d2 without the refresh of the gate, which
   ADR 0501 published. The path and the baseline of the declaration for
   `enrich_error` and the list in `ci/data_consumers.json` name this
   record. On nano, stopping at the first failure:
   - the comparison of every blob with the accepted candidate, Control
     7;
   - formatting, the naming check, the preflight, the recorded hashes,
     hygiene and `ci/commit_subjects.py --development`;
   - a build of the gate's controller on this exact commit, the exact
     exports and their comparison, then the gate, whose rows equal the
     accepted candidate's.
   The other checks of the accepted candidate count for this one as long
   as Control 7 holds: the differential, the digests of compiled code,
   the tests of the engine, the contexts, the limits and the sessions,
   the frames, the allocations, the 56 shared contracts, the library in
   every configuration, `cross`, the adapters and the corpus.
3. Hand-off with the command and result of every check, those that were
   carried over marked as such.
4. Review and signing. The signed commit is checked to have the reviewed
   tree and parent. Then the gate in the final's mode and
   `rnx-final approvals` on it.
5. One complete final on nano, then Results.
