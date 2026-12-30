# Implementation plan 0517: Maps, sets and deques on the engine

Plan: plans/adr/0517_maps_sets_and_deques_on_the_engine.md.

## Steps

1. Start with main at 431341bf. Put the frozen contract repair first.
   Run the 19 contracts with six jobs. Save build time and run time
   separately. Keep the received and expected records for each row
   that fails. Check the live legacy VM before changing an expectation.
   Report an execution error separately and keep the failing case.
   A run writes `COMPLETED` at its end, so a stopped run has none.
   Include the repairs in the implementation of this record.
2. Add the three containers, eight iterators and `std::ops::hash`.
   Check the library registrations, ownership, leases, depth and
   capacity limits. Exercise wrapping and drawing through a method,
   a direct path and a held path. Check the diagnostic for moved
   values and the spelling of every type name in object markers.
3. Run the frozen contracts again on the candidate. Run `cross` with
   the five added host samples. A missing sample must name the path
   and type. Keep the planted wrong answers in the comparison even
   when the legacy VM happens to report no mixed-key errors.
4. Run Controls 1 to 5 with the native backend both off and on.
   Keep the programs, seeds, results and errors. Reduce an unexplained
   difference to a program and add it to the tests. Repeat the checks
   affected by each repair.
5. Prepare the plan and an unsigned implementation on it. Check
   formatting, names, Clippy, the inventory, preflight and subjects.
   Build the controller on that commit. Check its exports and run
   Control 7 before the long checks. Stop on a cost over the limit.
6. Run the gate, contracts and full native suite separately. Include
   the Polars and Candle builds in the controls. Check all other
   stages of the final. Save the commit, command and receipt for each
   check. Identify any evidence from an earlier tree.
7. Hand the plan and implementation to the reviewers together. List
   decisions made since the plan, differences and outstanding checks.
   After acceptance, sign the reviewed tree on the reviewed parent.
   Recheck the subjects, preflight, gate in the final's mode, approvals
   and pinned files. Run one complete final alone on nano. Write the
   results in this document.
