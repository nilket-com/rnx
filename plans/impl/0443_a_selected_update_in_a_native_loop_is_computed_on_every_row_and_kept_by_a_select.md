# Implementation plan 0443: A selected update in a native loop is computed on every row and kept by a select

Plan:
plans/adr/0443_a_selected_update_in_a_native_loop_is_computed_on_every_row_and_kept_by_a_select.md.

## Steps

1. Baseline. On the published base ae5e5175, build the installed
   runner and freeze the comparison of Decision 7 by hash in an
   rnx-bench follower: the programs at both selectivities and
   sizes with their expected checksums, the C loops and their
   build record, the order, the counter group, the split rule
   with its negative and positive controls, and the acceptance
   rules. Run the A/A on idle strix CPU 4 and stop if it fails.
2. Re-witness on main which region does the work of both
   pipeline forms, outer pass region or inner loop, with the old
   ADR 0404 witness as the starting point.
3. Design note before any engine edit: the admission proof of
   Decision 2 and where it sits, the converted lowering and how
   the select keeps Decision 3, how the count keeps Decision 4,
   how short arm loads keep Decision 5, which audits and
   captures change, the expected instructions per row of
   Decision 8, and which pinned functions are expected to
   change. Send it for review.
4. Controls 2 to 4 with their expected outcomes taken from the
   base, frozen before the lowering changes. Send them for
   review.
5. Feasibility, per Decision 7, in its order: Controls 2 to 5 on
   a prototype, then one bounded prototype session on idle
   strix. Stop if a limit fails.
6. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the capture comparison of Control 5,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the ADR 0404, 0405, 0406, 0408, 0410, 0411, 0413 to
   0419, 0431 to 0436, 0438, 0440, 0441 and 0442 prefix, writer,
   tile, read-three and reduction tests, the ADR 0439
   registration documentation tests, the standalone xtask native
   suite, and verify the source inventory against the base. Add
   no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the fixed-route gate on
   nano, then, after the gate passes, the corpus in both modes,
   and the frozen comparison on idle strix CPU 4 with the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit with the command and result of every pre-hand-off
   check. A replacement unsigned candidate requires fresh
   scores.
7. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. In a packed three-read pass loop whose arm
adds an F64 expression to a carried total and counts the row,
the converted loop computes the arm on every row and keeps the
result with a bit mask, so the only conditional edge left in the
loop is its unsigned exit test. The proof (`lower/selection.rs`)
admits the outer pass region of a ReadThree loop: a signed `s[j]
< t` predicate on the I64 array, and a single-entry,
straight-line, uncharged arm that joins at the branch's other
target. The arm adds an ordered tree of separate F64 multiply,
add and subtract over `x[j]`, `y[j]`, F64 literals and invariant
F64 live-ins to the total, then makes one checked +1 increment
of a count. At each pass, after the row index is set to zero,
the loop takes E = unsigned min(n, remaining fuel, len_s, len_x,
len_y). It enters the converted prefix only when n > 0, E ≠ 0
and count ≤ I64_MAX − E. Otherwise it runs the existing
branching code unchanged. Inside the prefix, every row clamps
its index once through the speculation guard against E, loads s,
x and y, and computes the candidate as old + T in the source's
own order. The new total is bor(band(candidate, m),
band_not(old, m)) with m = bitcast_f64(−zext(keep)). The count
adds zext(keep) to a delta that is added to the count once,
after the loop. The last selected row is carried, and the arm's
temporaries are rebuilt once at the end of the prefix from that
row, through the same guard, with no branch. The loop then
resumes at the inner row-loop header (j < n) with the row index
at E and the fuel debited by E. Short arrays, fuel exhaustion,
retries and the rows after E therefore all run on the original
path. The audit (`audit/selection.rs`) proves each converted
load is clamped against the min chain over the three ABI
lengths, and matches the lowered expression tree, its operand
order and the mask select to the source nodes. A machine check
admits exactly one block with the two masks and the `orpd`,
whose only conditional edge is the exit test. Nothing else in
the engine changed: no new value, payload, layout, API, language
rule or fixed-route pin, and every other published prefix
capture is byte-identical.

Decision 4's headroom guard was used, so the converted loop has
no per-row overflow exit: a pass without headroom runs the
branching code, which exits at the count's instruction as
before. Decision 2 allows a wider arm than the proof admits: it
admits no I64 comparison in the arm, no count other than one +1
after the total, and no load at an index other than the row's
own. Decision 5's shorter arm loads are handled by running the
common-length prefix branch-free and the remainder with the
existing branching code, as that decision allows. Division, a
count incremented by 2, calls, stores, `x[j+1]`, a nested
branch, a break and an inner loop keep their branch.

Instructions per row, from the counter slopes of the comparison
below. The design note's revised estimate was 31 to 35 per
converted row.

| Program, 1,000,000 rows | ae5e5175 instructions per row | Candidate instructions per row | Candidate loop listing |
|---|---:|---:|---:|
| published pipeline, about 50% selected | 56.46 | 36.00 | 36, 2 stack loads |
| published pipeline, about 5% selected | 36.26 | 36.00 | 36, 2 stack loads |
| hoisted pipeline, about 50% selected, unscored | 52.96 | 35.00 | 35, 1 stack load |
| hoisted pipeline, about 5% selected, unscored | 35.01 | 35.00 | 35, 1 stack load |

The frozen comparison ran on idle strix CPU 4, in the follower
fdb9d281 (manifest 0baa631e): user-mode cycles per row from the
slope between 64 and 256 passes at 1,000,000 rows, and between 8
and 32 at 10,000,000. It used the balanced design of ADR 0441,
with 24 rounds per program in adjacent role-reversed pairs, each
cell the median of three processes. Both rnx roles ran with
native code on: the installed runner built from ae5e5175
(ae7ad70c) and the one built from the candidate (d5184199).
Every process printed its expected checksum.

| Program and size | Base cycles per row | Candidate cycles per row | Median candidate-over-base ratio | Range | Branch misses per row, base → candidate | Limit |
|---|---:|---:|---:|---:|---:|---:|
| published, 50%, 1,000,000 | 24.76 | 6.03 | 0.243 | 0.241–0.248 | 0.501 → 0.000 | 0.50 |
| published, 5%, 1,000,000 | 7.46 | 6.02 | 0.808 | 0.794–0.817 | 0.052 → 0.000 | 1.02 |
| hoisted, 50%, 1,000,000, unscored | 24.85 | 6.03 | 0.243 | 0.240–0.245 | 0.501 → 0.000 | — |
| hoisted, 5%, 1,000,000, unscored | 7.79 | 6.04 | 0.775 | 0.764–0.781 | 0.052 → 0.000 | — |
| published, 50%, 10,000,000, unscored | 24.84 | 6.91 | 0.278 | 0.273–0.284 | 0.500 → 0.000 | — |
| published, 5%, 10,000,000, unscored | 9.12 | 6.88 | 0.753 | 0.728–0.800 | 0.052 → 0.000 | — |

Every round of both scored programs lay under its limit. In wall
time the published pipeline at 1,000,000 rows went from 4.36 to
1.06 ns per row at 50% and from 1.31 to 1.06 at 5%. At
10,000,000 rows it went from 4.38 to 1.22 at 50% and from 1.61
to 1.21 at 5%. The converted loop had nearly identical costs at
the two measured selectivities for each size, and the hypothesis
of the problem statement holds: the base lost about half a
mispredicted branch per row at 50%, and the candidate's
estimated branch misses per row round to zero.

The unscored C loops, built from the frozen source (reference
2afc82f2) with the recorded compiler and strict floating-point
flags, measured the select form against the branch form. The
branch form's loop uses `jge` and the select form's uses
`cmovl`, both verified in the generated code.

| C program and size | Branch cycles per row | Select cycles per row | Select-over-branch ratio |
|---|---:|---:|---:|
| 50%, 1,000,000 | 14.55 | 8.55 | 0.588 |
| 5%, 1,000,000 | 3.53 | 8.55 | 2.424 |
| 50%, 10,000,000 | 15.46 | 8.75 | 0.566 |
| 5%, 10,000,000 | 6.14 | 8.75 | 1.425 |

The converted rnx loop, at 6.03 cycles per row, is faster than
the C select loop at 8.55. The C branch loop stays faster at 5%
selected, where its branch is predictable and it skips the arm.

The split rule of Decision 7 found no two speeds in any rnx
group of the prototype or the candidate session: in the
candidate session, the largest eligible gap in the eight scored
groups was 0.45% and the largest separation 1.63%. Applied to
every block, the frozen detector also flags all eight C groups
of both sessions, with gaps of about 34% to 139%. The C branch
and select loops are one binary (2afc82f2), so its group pools
the two forms, and the two speeds it finds are the two loops.
Those blocks are unscored and cannot stop a session, so neither
session stopped.

Feasibility, in the impl plan's order, before the candidate:
- The comparison was frozen by hash in the rnx-bench follower
  fdb9d281 (manifest 0baa631e) on the runner rebuilt from
  ae5e5175 (ae7ad70c). The two 24-round A/A medians were 0.9993
  for 50% selected and 1.0015 for 5%, inside 0.98 to 1.02, with
  the largest eligible gap 0.31%.
- The re-witness on main found that both pipeline forms run as
  the outer ReadThree pass region, entering its header once per
  process. The base listings executed 34 instructions on a
  rejected row and 79 on a selected one for the published form,
  and 33 and 73 for the hoisted one.
- The design note, with its revision for the arm proof and the
  total recurrence, chose the bounded prefix and the
  floating-point mask select. A direct F64 `select` was ruled
  out because Cranelift lowers it to the x64 `XmmCmove` pseudo,
  which emits a conditional jump (`x64/inst/emit.rs`).
- The controls were frozen on the base before the lowering
  changed: 8,148 branching observations across six arm shapes
  (`raw.tsv`), 544 whole-program observations of the two
  pipeline forms (`end.tsv`), and the arm descriptors and
  planted programs with their expected decisions (`arms.tsv`).
- The prototype (8a976fb1) passed Controls 2 to 5 and, in one
  session, measured 0.244 at 50% and 0.804 at 5%.

The gate, on nano: all 32 per-record rows passed, and all 32
cumulative rows passed against the anchor revision 48fe3b15
(capture key e7c26b09). Every native-off row had the same
whole-program counts as ae5e5175. Fourteen native-on rows, for
seven kernels, fell by a constant at both sizes, by 253 to 2,218
instructions. All of it is native setup, mostly fewer self
instructions in the region audit (`audit::ir`), partly offset by
`AccessMap::of` and the new proof, and on T by small `memcpy`
and `memcmp` shifts. Execution and loader counts are identical
on every row (`attribute6.py`). No pinned function changed
(`SOURCE-INVENTORY.json`, `PAIR-CHECK.log`). The corpus passed
all 118 cases with native code off and all 118 with it on.

Controls:
- Control 1. Above.
- Control 2. The new packed selection test compares the full raw
  buffer, exit record, status, instruction and fuel against the
  simulator of the branching loop, for the published and hoisted
  forms and two other admitted arms. Thresholds 0, 5, 50 and 100
  cover none, some and all rows selected, and misses after hits.
  Totals and inputs include the signaling NaN
  0x7ff0000000000001, quiet NaN payloads of both signs, both
  infinities, subnormals of both signs and both zeros, as a
  seed, as `x` and `y` lanes and carried from a prior pass. A
  20-row case selects exactly 0, 1, 10 and 20 rows per pass. The
  prototype also reproduced the frozen Step 4 observations
  exactly, and for all twelve timed programs its CLIF, optimized
  CLIF, VCode and bytes are identical to the candidate's.
- Control 3. Every fuel value from 0 to 23 on the five-row input
  at each threshold, covering every header and the seam between
  the prefix and the branching remainder. Short `s`, short `x`,
  short `y`, both short, and a one-row prefix, each at every
  fuel value. Counts of i64::MIN, −1 and i64::MAX − 5, i64::MAX
  − 4, i64::MAX − 1 and i64::MAX, so the headroom guard falls on
  both sides, a selected row at the maximum retries at the
  count's instruction and a rejected row at the maximum
  succeeds. Limits of −1, 0, 1, i64::MAX − 1 and i64::MAX,
  incoming passes up to i64::MAX, and an alias of `x` and `y`.
  The row index starts at zero and increments only below n, and
  the pass only below its bound, so neither can overflow. The
  existing three-read controls, with their alias, short-view,
  load-order, cancellation and refusal cases, keep their
  outcomes.
- Control 4. Division and a count incremented by 2 keep the
  branch. A call and a store fail region admission. An offset
  load, a nested branch, an internal break and an extra charged
  loop reach ReadThree and are refused by the proof, as are a
  charged arm node and an arm load with the predicate's retry.
  Reassociation in the source is admitted as written, and
  changing it during lowering fails the audit. On the original
  and the optimized IR, each of 21 planted mutations passes the
  Cranelift verifier and is rejected by the audit: a dropped
  fuel, `s`, `x` or `y` bound, a missing headroom guard, a wrong
  clamp index, an unclamped address, a mismatched last-hit
  index, a wrong base, a wrong stride, a wrong count, a count
  incremented by 2, swapped operands, reassociation, a fused
  multiply-add, a reversed mask, a stale total, a neutral add in
  place of the select, a direct F64 select, the predicate
  driving the loop edge and a short fuel debit. The machine
  check rejects a planted `XmmCmove`-style hidden jump. On the
  prototype, an untimed observer separate from the timed
  binaries saw the converted prefix process every timed row of
  both forms at both selectivities.
- Control 5. Before and after listings of both pipeline forms at
  every timed size and pass count show the converted loop with
  `jae` as its only conditional edge. The 16 published prefix
  captures, 64 files covering seven other prefix kinds at 65,536
  and 1,000,000 rows plus one- and two-destination fill, match
  their CLIF, optimized CLIF, VCode and bytes exactly
  (`candidate-prefixes.receipt`). Native completion was
  witnessed apart from the requested mode.
- Control 6. Every existing refusal, filtered-sum and writer
  control kept its outcome.
- Control 7. The final below: 113 of 113 checks, every wait log
  indexed.

Before hand-in Codex also ran fmt, rune-clippy and the quality
and scoped development stages; the library tests with the
native, simulator and tile tests; the gap_hunt lowering tests
and both stack-boundary tests; preflight on the signed plan with
the candidate tree; the root packed-array test; the prefix,
writer, tile, read-three and reduction tests of the ADRs listed
in the impl plan; the ADR 0439 registration documentation tests;
the standalone xtask native suite, whose exact count pin moves
from 2,366 to 2,367 for the new test; and the source inventory
against the base, with no pinned function changed. An earlier
candidate (d59e4a46) stopped at the quality stage's disk
admission before any check ran. It was not scored, and only the
complete candidate (b95a3013) ran the gate, the corpus and the
strix comparison.

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| FINAL-v1 | de02df31 | PASS | 1,813.8 | — |

The plan (2ff318e2) was signed once. Next comes multi-core
execution.
