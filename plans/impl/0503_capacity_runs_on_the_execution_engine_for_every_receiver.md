# Implementation plan 0503: Capacity runs on the execution engine for every receiver

Plan: plans/adr/0503_capacity_runs_on_the_execution_engine_for_every_receiver.md.

## Steps

1. The map of Control 1, on 2baa2ebd, with the frozen results and the
   pilot. It is sealed and named by the SHA-256 of its `SHA256SUMS`.
   Both reviewers accept it before the candidate.
2. The change, one unsigned commit on the plan, within the map's
   surface: the rules for the room of a vector first, then the three
   pairs in the dispatch at run time and the two forms of
   `Vec::capacity`. Its tests are in the repository. On nano, stopping
   at the first failure:
   - formatting, the naming check, the preflight, Clippy, the recorded
     hashes, hygiene and `ci/commit_subjects.py --development`;
   - the differential, the digests of compiled code, the contexts, the
     limits and failures, the sessions and the embedders;
   - the library in every configuration, the root package's tests with
     and without `test-support`, Miri for the pinned tests, the frames
     and the allocations;
   - all 56 shared contracts, then `wrong_arity` alone, `cross`, the
     adapters and the corpus.
3. A build of the gate's controller on this exact commit, the exact
   exports, the gate and the startup count.
4. Hand-off with the command and result of every check. Review, then
   signing. The signed commit is checked to have the reviewed tree and
   parent. Then the gate in the final's mode, `rnx-final approvals` and
   the comparison of nano's pinned files on it.
5. One complete final on nano, then Results.
