# Implementation plan 0505: The text functions of strings and characters run on the execution engine

Plan: plans/adr/0505_the_text_functions_of_strings_and_characters_run_on_the_execution_engine.md.

## Steps

1. Map on the published base 155e9c99, read-only except for a pilot in
   scratch, with everything Control 1 asks for. Both reviewers accept it
   before the candidate. The map and its hash stay in scratch.
2. The candidate, one unsigned commit on the plan, with the tests in the
   repository. On nano, stopping at the first failure: formatting,
   Clippy, the naming check, the preflight and the subjects; a build of
   the gate's controller on this exact commit, the exports, the counts
   of Decision 8 and the gate; Controls 2 to 5; the guard, the final's
   controls, the core examples, the notebook, the Jupyter kernel and the
   generated projects.
3. Hand-off with the command and the result of each check, the
   differences from the map, and what was not done.
4. Review and signing. The signed commit has the reviewed tree and
   parent. The subjects, the preflight, the gate in the final's mode,
   the approvals and nano's pinned files are checked on it.
5. One complete final on nano, then Results.
