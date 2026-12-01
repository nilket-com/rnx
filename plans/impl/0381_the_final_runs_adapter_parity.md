# Implementation plan 0381: The final runs adapter parity

Status: Proposed

Paired ADR: ../adr/0381_the_final_runs_adapter_parity.md.

1. The stage, the script repairs and the new cases of Decisions
   1 to 5, and the controls. Run final-controls, root-tests and
   the image, provider and adapter stages the change touches by
   their stage commands, plus fmt, Clippy and preflight. Run the
   new stage by its stage command on the frozen candidate.
   Commit unsigned.
2. Review, signing, one complete final, Results.
