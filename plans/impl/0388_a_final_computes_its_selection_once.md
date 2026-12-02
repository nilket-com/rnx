# Implementation plan 0388: A final computes its selection once

Status: Proposed

Paired ADR: ../adr/0388_a_final_computes_its_selection_once.md.

1. In tools/final/src/selection.rs, add a recheck of a pinned
   selection that verifies only the items of Decision 2, with an
   inner form that takes the policy directory so a test can
   change a scratch copy, and a finalization that uses it and
   requires the written SELECTION.json to match. The standalone
   check_selection, finalize and finalize_with keep full
   recomputation.
2. In tools/final/src/controller.rs, route the default
   check_selection and finalize hooks, which the live controller
   inherits, to the pinned forms.
3. Add tools/final/tests/selection_recheck.rs with Controls 1
   and 2. The git stand-in runs in a child test process, since
   child::git_command resolves git through PATH, so no test
   changes the environment of its siblings.
4. Before hand-off run the final tool's controls, its format and
   Clippy checks, the Python list check and preflight, off nano.
   Commit unsigned on the signed plan.
5. Review, signing, one complete final, Results.
