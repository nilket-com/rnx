# Implementation plan 0421: A refused project file stops with a compile error instead of running on the old engine

Status: Proposed

Paired ADR:
../adr/0421_a_refused_project_file_stops_with_a_compile_error_instead_of_running_on_the_old_engine.md.

1. Census, per Decision 4, before any product edit, on a build
   of the published base 7b474724 in both native modes. Freeze
   the enumerated cohort, its expected outcomes and the declared
   negative controls by hash first; then run each program
   normally and with only the test observer or guard stopping
   continuation, on the same built pair, generated executable,
   inputs and flags. Tabulate the four classes, record the
   runner's hash and the inputs, and send the receipt. Stop and
   report if any unexpected lost success appears.
2. The change and its controls, per Decisions 1 to 6. Read the
   paired path, from `installed_pair` through `route_event`,
   `continue_pair` and `project_handoff`, together with the
   project manager's launch recipes, before designing; the
   design is the implementer's, within the decisions. Before
   hand-off run fmt, clippy for rnx and rune, the changed
   library tests, the route, cross and project tests that cover
   the paired path, `file-adapter-parity`, preflight on the
   signed plan with the candidate changes in the worktree, the
   corpus in both modes, and the source inventory against the
   base. Add no Python file to rnx. Commit the complete
   candidate unsigned, including its controls. Run the scored
   gate on the installed runner built from that commit, record
   the source commit and runner SHA-256 with the receipt, and
   hand in that commit. A replacement unsigned candidate
   requires a fresh gate.
3. Review, signing, one complete final, Results.
