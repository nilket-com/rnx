# ADR 0443: A selected update in a native loop is computed on every row and kept by a select

Status: Proposed

Base: published ae5e5175 (ADR 0442).

## Problem

1. The rnx-bench filtered pipeline counts the rows with `s[j] <
   t` and sums `x[j]*y[j] + 0.5*x[j] - y[j]` over them, with `s`
   a packed I64 array and `x` and `y` packed F64 arrays. rnx
   runs it as native code at 1.67 ns per row with about 5% of
   rows selected and 4.52 with about 50%, at 10,000,000 rows,
   against 1.66 for polars lazy and 2.8 for a branching C loop
   at 50% (rnx-bench, 2026-12-07). The likely cause at 50% is
   branch misprediction: the predicate is unpredictable, and
   every wrong guess discards the work in flight. This is a
   hypothesis; the comparison of Decision 7 counts retired
   branch mispredictions to test it.
2. The region proof admits the loop through its three packed
   reads (region/read_three.rs), and the lowering turns the
   predicate into a conditional branch
   (experimental_native/lower.rs, NodeOp::Branch), with the
   selected update and the checked count on the taken arm.
3. The filtered sum of ADR 0417 is already branch-free: it
   selects each lane or +0.0 before adding, which is exact only
   because its lanes are positive and its seed is +0.0. The
   pipeline's total is a carried F64 of any value, including a
   signaling NaN, which adding any neutral value would quiet.
   The neutral-add form does not transfer.
4. Four-wide vectors are not the next step. The pinned Cranelift
   0.135.5 rejects F64X4, and the native writers at 65,536 to
   10,000,000 rows are within 12% of C built with
   `-march=native`, or faster (rnx-bench, 2026-12-12). The user
   chose this record after the non-temporal store plan stopped,
   with its plan and prototype kept as
   refs/claude/0443-nt-plan-stopped and
   refs/claude/0443-nt-prototype-stopped.

## Decision

1. Goal: a native loop whose data-dependent branch guards a
   selected update runs that update's arithmetic on every row
   and keeps its result by a select, so the converted hot path
   has no branch that selects rows. Exact exceptional exits, a
   guard that sends the loop to the existing branching code, and
   that code itself stay. Every observable result stays bit for
   bit what the branching loop gives.
2. Which loops. A branch of the region graph is converted when
   its taken arm has a single entry, joins at the branch's other
   target, is straight-line with no internal branch or jump,
   ending at most in one unconditional jump to that join, has no
   charged node, and has no reachable exit other than Decision
   4's checked count: each load's retry edge must be proven
   unreachable on the converted rows and stays on the branching
   path of Decision 5. Its nodes may be: separate F64 multiply,
   add and subtract under the default masked floating-point
   state; I64 compares; literals, copies and unit clears; loads
   proven in bounds for that row; and checked I64 increments by
   the constant 1, which the converted loop performs as a
   checked add of the predicate's 0 or 1. Every value the arm
   reads is either live at the branch or defined earlier in the
   arm, so the arm's sequence can run on a rejected row, and the
   select keeps every slot the arm writes, including
   temporaries, with its value, its type masks and its written
   mask. The arm may not call, store, divide, or fault on a
   rejected row. The witnesses are the pipeline as published and
   its hoisted form, which binds `x[j]` and `y[j]` once. The
   proof decides enrollment; nothing names a benchmark. Filtered
   dot with a count and other shapes enroll only if the same
   proof admits them, each with its own positive and negative
   controls.
3. Exactness of a selected F64 update. The new value is the
   arm's own expression, computed in the arm's own order, and
   the select keeps either its bits or the old bits: no neutral
   add, no reassociation, no swapped operands and no fused
   multiply-add. A rejected row leaves the total's bits, its
   slot, its type masks and its written mask exactly as they
   were, including a signaling NaN, when no row has been
   selected and when a rejected row follows a selected one.
4. Exactness of the count. A checked add of the predicate's 0 or
   1 overflows exactly when a selected row meets the maximum,
   and then exits as today: at the count's instruction, in the
   arm's own node order, with every update before the count
   committed, the count and every later update unchanged, and
   the same fuel and temporaries. A rejected row at the maximum
   succeeds. A rejected row does not write the count where the
   branching loop would not. Instead of a checked add on every
   row, the implementer may prove headroom with a guard before
   the converted loop and send a loop without headroom to the
   existing branching code; an unchecked count without that
   proof is refused.
5. Loads. The predicate's own load stays mandatory and keeps its
   fault. A load the arm alone needs may be shorter than the
   predicate's array: a rejected row past its end succeeds, and
   a selected row past its end takes the original first failing
   access with exact state. The implementer may run a proven
   common-length prefix branch-free and the remainder with the
   existing branching code. Each load stays clamped to its own
   array and bound, and loads the original makes before the
   predicate keep their order.
6. Mechanism. The implementer's, after reading the region graph,
   the lowering and the audits, chosen in a design note before
   any engine edit. It may change only the lowering of an
   admitted branch, the audits and captures that pin that
   lowering, and their controls. No new engine value, payload
   variant, storage layout, public API, language rule or
   fixed-route pin, and ordinary loops whose branches the proof
   does not admit keep their code byte for byte.
7. The comparison, frozen by hash before any engine edit in an
   rnx-bench follower, uses the protocol of ADR 0441 and of the
   record that shelved non-temporal stores: on idle strix CPU 4,
   24 balanced rounds in adjacent role-reversed pairs, each cell
   the median of three processes, the user-mode cycle slope per
   row between k and 4k passes, the counter group of that record
   on every process, with retired branch mispredictions added,
   and its split rule: within each session, scored program, pass
   window and binary, with the two roles of the A/A pooled, two
   speeds are found when the largest adjacent gap that leaves at
   least max(3, ceil(1% of the group)) processes on each side is
   at least 2% and the medians on either side differ by at least
   4%. Only the scored programs can stop a session. Scored at
   1,000,000 rows, and only there: the published pipeline at
   about 5% and about 50% selected, by the installed runner
   built from ae5e5175 and by the prototype or candidate runner,
   native code on, with expected checksums. The A/A of the base
   runner against itself on both scored programs runs first, and
   the record stops before any engine edit if either median lies
   outside 0.98 to 1.02 or the split rule finds two speeds. The
   limits, each a median paired candidate-over-base ratio: 50%
   at most 0.50, and 5% at most 1.02. Unscored, in each
   prototype and candidate session: the hoisted pipeline at both
   selectivities and the published pipeline at 10,000,000 rows,
   and plain C loops with a branch and with a select, built with
   a recorded compiler, the same strict floating-point flags and
   source hash, with the branch and the select verified in their
   generated code. A session in which the split rule finds two
   speeds is not scored, returns to review, and is never rerun.
   The order is: the A/A, then Controls 2 to 5 on a prototype,
   then one bounded prototype session clears both limits before
   the candidate.
8. Code shape. The design note states the expected instructions
   per row of the converted loop, and the Results report the
   measured counts for both scored programs on both runners.

## Controls

1. The A/A, the comparison, the limits and the unscored measures
   of Decision 7.
2. Exactness, on short arrays and over several passes at both
   selectivities and at none and all selected, against the
   branching loop of the base: total bits including a signaling
   NaN `0x7ff0000000000001` and quiet NaN payloads carried in
   from a prior load, an argument and a previous pass,
   infinities, subnormals and both zeros as total and as inputs;
   count; slots, type masks and written masks when no row is
   selected and when a rejected row follows a selected one; and
   the program's output.
3. Stops, against the base, comparing raw state, status,
   instruction and fuel: an exhaustive fuel sweep on a short
   input, and fuel at the first, middle and last rows of the
   first, middle and last passes; rows on both sides of any seam
   between the converted prefix and the branching remainder;
   count overflow on a selected row at the maximum, a rejected
   row at the maximum succeeding, and the headroom guard if
   used; index and pass overflow only where reachable, with
   near-maximum controls, otherwise a stated reason they cannot
   occur; cancellation where the drivers observe it; a short
   `s`; and short `x` or `y`, including both short on the same
   selected row, with rejected rows past the end succeeding and
   a selected row past the end failing at the original access
   with exact state. The existing three-read controls, including
   the alias, short-view and load-order cases and the deliberate
   refusals, keep their outcomes.
4. Proof boundary: planted arms with a call, a store, a
   division, an unproven load, a charged node, a nested branch,
   an internal exit, an unproven reachable load retry, a fused
   multiply-add, a reordered expression, a neutral add in place
   of the select, a count incremented by 2, and an unproven
   unchecked count are each refused or rejected by the audit,
   and a loop with an inadmissible arm keeps its branch. A route
   witness shows that the converted path processes the timed
   rows of both forms at both selectivities.
5. Captures: before and after listings of both pipeline forms,
   the converted path verified in optimized CLIF and VCode with
   no branch choosing rows inside it, only proven exceptional
   exits and loop and guard control, and native completion
   witnessed independently of the requested mode. Every other
   published prefix capture matches its CLIF and VCode byte for
   byte.
6. Every existing refusal, filtered-sum and writer control keeps
   its outcome.
7. One complete final on strix.
