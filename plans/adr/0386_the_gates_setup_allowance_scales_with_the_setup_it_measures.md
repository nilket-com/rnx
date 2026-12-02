# ADR 0386: The gate's setup allowance scales with the setup it measures

Status: Proposed

Base: published fd75cf0f (ADR 0385).

## Problem

1. The fixed-route gate scores each native-on row's setup phase
   against a frozen allowance. Many allowances are tens of
   instructions: 37 on several W rows, 11 on shared_rows T,
   against setups of tens of thousands to millions of
   instructions. They were frozen from the spread of an analysis
   that did not change.
2. Three records in a row have met them. ADR 0385 passed only by
   a rule bound to itself, written into its plan before
   measurement and approved by the user. A record that admits
   float subtraction, division, negation and comparison failed
   seven setup rows with execution, growth and the cumulative
   rows passing. After a repair that removed every added call it
   still spent 96 to 1,103 instructions more in setup, in the
   analysis of headers that now knows more operations, on every
   scored program.
3. Allowances that small mean the region analysis cannot learn
   anything new unless it also gets cheaper by chance. The
   user's standing view is that start-up cost is not a goal in
   itself, though it is not irrelevant; execution is the goal.

## Decision

1. For every record, the setup phase of a native-on per-record
   row at each of the two sizes is held to the gate's per-record
   limit of 5 per mille applied to that row's own setup on the
   base, W and T rows separately, in place of its frozen
   allowance. This is the rule ADR 0385 used for itself, now
   general. The independent loader budget, setup growth,
   execution and its growth, the native-off rows and the
   cumulative rows keep their present rules.
2. The rule is chosen here, before any calibration is collected.
   Calibration tests it and does not tune it: if it fails a test
   below, the record stops for review and no other rule is tried
   in this record.
3. Calibration, specified and committed before it is collected:
   the machine and build recipe, the ordinary workloads of the
   gate, and two disjoint sets of harmless perturbations at the
   published base, a training set and a reserve. A harmless
   perturbation changes only code that does not execute on the
   scored paths, or the link layout; for each, the executed
   paths, the call counts and the outputs are verified
   unchanged. Every native-on row is measured at both sizes. The
   rule must pass every harmless perturbation of both sets.
4. Plants the rule must catch, withheld until the training set
   has been scored: a fixed amount of added setup work in a
   workload that no feature touches, sized at twice the rule's
   cap for that row; a setup regression that grows with size;
   and an execution regression. Each must be caught by the axis
   it belongs to, and a calibration too noisy to catch a plant
   fails the record.
5. The candidate of any earlier record plays no part: none of
   their figures set or test the rule. Records held by the old
   allowances are judged again under the new rule only after
   this record publishes, each on its own gate run.
6. The receipt keeps both the frozen allowance and the new cap
   for every setup level, and both verdicts, so a reader sees
   what the old rule would have said. The policy's own digest
   changes and the gate refuses an older policy for a base that
   has this one.
7. Nothing in the product changes. The record touches the gate's
   policy, its scorer and its tests, and the calibration.

## Controls

1. Tests of the scorer show that a setup change at the cap
   passes and one instruction over it fails, at both sizes, for
   W and T rows; that the loader budget, setup growth, execution
   and the cumulative rows fail as before when they exceed their
   limits; and that native-off rows are scored as before.
2. The committed calibration of Decision 3, its training and
   reserve results and the plants of Decision 4, with every
   result in the Results.
3. Every published final's gate receipt that is kept is scored
   again under the new rule from its saved profiles, and the
   Results list any verdict that changes.
4. One complete final.
