# Implementation plan 0420: A Tensor method name no longer hides scalar abs and round in a project file

Status: Proposed

Paired ADR:
../adr/0420_a_tensor_method_name_no_longer_hides_scalar_abs_and_round_in_a_project_file.md.

1. The change and its controls, per Decisions 1 to 5. Read
   `Context::install_associated`, `Lower::call_numeric_method`,
   the file-unary provider path and the opaque-flow and
   plain-ingress proofs before designing; the design is the
   implementer's, within the decisions. Before hand-off run fmt,
   clippy for rnx and rune, the changed library tests, the route
   and project tests that cover the paired path,
   `file-adapter-parity`, preflight on the signed plan with the
   candidate changes in the worktree, the corpus in both modes,
   and the source inventory against the base. Add no Python file
   to rnx. Commit the complete candidate unsigned, including its
   controls. Run the scored gate on the installed runner built
   from that commit, record the source commit and runner SHA-256
   with the receipt, and hand in that commit. A replacement
   unsigned candidate requires a fresh gate.
2. Review, signing, one complete final, Results.
