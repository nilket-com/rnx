# Implementation plan 0437: The strix final's timed waits are not starved by disk writeback

Status: Proposed

Paired ADR:
../adr/0437_the_strix_finals_timed_waits_are_not_starved_by_disk_writeback.md.

1. Measurement. On nano, add the per-stage cgroups, the storage
   series and the timed-wait records of Decisions 2 and 3, with
   the controls of Controls 2 and 4, quality mode and the scoped
   stages green first (ADR 0426). Add no Python file to rnx.
   Send the change and its controls.
2. Diagnostic run. After review, run the complete final once on
   strix with the measurement applied to the published base
   f2577eba, as a diagnostic, not a publication. Send its stage
   table of interval write bytes and pressure, the storage
   series, the stages writing during each latency rise, and the
   comparable window and quantity proposed under Decision 4.
   Stop and report if the run cannot attribute the writes or
   shows no stall.
3. On the mitigation branch, the fix of Decision 5, chosen from
   step 2 and agreed in writing before it is built, with the
   memory accounting of Decision 6 and the controls of Controls
   3 and 5; on the agreed measurement-only branch, step 1's
   change alone, with Controls 2, 4 and 5. Before hand-off run
   fmt, Clippy, the `tools/final` tests, preflight on the signed
   plan with the candidate changes in the worktree and the
   scoped stages. Commit the candidate unsigned and hand it in
   with the command and result of every check.
4. Review, signing, one complete final on strix, Results.
