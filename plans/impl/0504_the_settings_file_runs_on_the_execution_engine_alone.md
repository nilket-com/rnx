# Implementation plan 0504: The settings file runs on the execution engine alone

Plan: plans/adr/0504_the_settings_file_runs_on_the_execution_engine_alone.md.

## Steps

1. The map of Control 1, on ac45fc78, with the frozen results and the
   pilot. It is sealed and named by the SHA-256 of its `SHA256SUMS`.
   Both reviewers accept it before the candidate.
2. The change, one unsigned commit on the plan, within the map's
   surface: the texts from the engine's diagnostics first, then the
   warnings for refused forms, then the removal of the legacy path. Its
   tests are in the repository. On nano, stopping at the first failure:
   - formatting, the naming check, the preflight, Clippy, the recorded
     hashes, hygiene and `ci/commit_subjects.py --development`;
   - the differential, the trap and the REPL of Control 4;
   - the library in every configuration, and the root package's tests
     with and without `test-support`;
   - all 56 shared contracts, then `wrong_arity` alone, `cross`, the
     adapters and the corpus.
3. A build of the gate's controller on this exact commit, the exact
   exports, the gate and the startup count.
4. Hand-off with the command and result of every check. Review, then
   signing. The signed commit is checked to have the reviewed tree and
   parent. Then the gate in the final's mode, `rnx-final approvals` and
   the comparison of nano's pinned files on it.
5. One complete final on nano, then Results.
