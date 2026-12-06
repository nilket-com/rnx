# Implementation plan 0412: A native Boolean count runs a proven byte prefix

Status: Proposed

Paired ADR:
../adr/0412_a_native_boolean_count_runs_a_proven_byte_prefix.md.

1. Baseline. Freeze the comparison of Decision 7 by hash before
   any engine edit, record the installed runner's hash, host,
   CPU and power settings on the published base 4a5bbfea, and
   send the evidence. A follower in rnx-bench carries any new
   driver, with tab-indented Python, tabs for continuation lines
   and tab-indented generated JSON, and passes `ci/hygiene.py`,
   because new Python cannot enter rnx.
2. Feasibility, per Decision 5, in its order: the pinned
   listing, the audit with its plants, then one bounded scratch
   prototype at both sizes. After the void first timing, the
   listing and audit results stand, and the same prototype
   runner is timed again under the refrozen windows of Decision
   7. Stop and report at the first that fails, with no scored
   gate and no final.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code if they exist, preflight,
   the targeted packed_array root integration test, the
   comparison's parity, the corpus in both modes, and verify the
   source inventory against the base. Add no Python file to rnx.
   Commit the complete candidate unsigned, including its
   controls. Run the scored gate and the paired timing on the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit. A replacement unsigned candidate requires fresh
   scores for both.
4. Review, signing, one complete final, Results.

## Results

Outcome: accepted. The limit of Decision 7 held at both sizes:
the median paired ratio of the candidate to the base was 0.065
at 65,536 elements and 0.068 at 1,000,000, against a limit of
0.55. The fixed-route gate passed 32 of 32 per-record and 32 of
32 cumulative rows, and the one complete final passed all 109
stages.

Scope: `lower/count_prefix.rs` matches the two-header packed
Boolean conditional count node by node and, at the inner header
of the non-fast copy, runs the byte prefix before the header's
charge, then restores the induction and the condition and
temporary slots, with their masks, through the shared `define`
closure, which moved out of the per-node loop unchanged, and
writes the count and the true branch's literal slot only when at
least one prefix bit is set; the fuel is debited directly in its
SSA variable. `audit/count_prefix.rs` accepts exactly one
additional `uload8.i64` in a matched region, beside the scalar
path's existing `uload8.i32`, and only through a
`select_spectre_guard` index below `floor(umin(bound, bit
length, fuel) / 8)`, with the bound loaded from its frame slot,
the bit length from the view's sealed argument and the fuel from
the scalar header's zero test, and the counted value matched as
the software population count. `packed_array.rs` adds a
test-only constructor for a view with set padding bits. Nothing
else in the engine changed.

Controls:
- Control 1. The comparison, below.
- Control 2. The new differential in
  `p2_tests/packed/count_prefix.rs` compares every raw
  exit-record field, the written live slots and the masks of the
  simulator and the native entry, and the observable state,
  status or error, pc and exact remaining fuel of the checked
  interpreter with both, over all-zero, all-one and mixed bytes,
  lengths that end inside a byte with the padding bits of the
  backing store set, initial fuel around both pass boundaries, a
  nonzero start, a count that overflows and an out-of-bounds
  retry.
- Control 3. The audit accepts the prefix before and after
  optimization and rejects the five plants of Decision 5: a
  wrong base, a wrong length, a missing clamp, an omitted fuel
  term and the rounded-up physical byte length. The existing
  plants are still rejected.
- Control 4. The other native kernels keep their routes; the
  packed-array, region, native and gap_hunt library groups, both
  lowering stack-boundary tests and the root packed-array
  integration test pass.
- Control 5. One complete final, below.

Pre-sign checks on candidate b800479e (Codex, seq 42235): fmt,
tracked-tree hygiene, the fixed-route source inventory
(unchanged from 4a5bbfea), preflight on the signed plan with the
candidate changes in the worktree, rune-clippy, the library
groups of Control 4, nine Miri region-commit tests and the
corpus (118 rows in each native mode). The production lowering
and audit files are byte-identical to the measured prototype's.
The candidate-bound gate (receipt sha256
bcab3dc2f7b8a5b5414612e90caa6ddf1828e3427bb0345ca22a38d982301f00)
is the only pre-sign scored gate; the final has its own
fixed-route receipt, below.

Comparison. Decision 7, frozen in rnx-bench (manifest sha256
6e8e078ee7b3cd69416cf57b0a5d2afa263d2b68eef8d5eb1edf631cf38d2103,
measured at follower 0d00a6b5 and published as 2eb0ec96 with the
same tree), nano CPU 4 with turbo on, five paired rounds, base
4a5bbfea by its installed ecafebda runner against the runner
built from b800479e (sha256
3ae6dac1cc6bae5711c995ecc4b230e31c35f4db038f0aca3718033c4cebcb4e),
median ns per element and median paired ratio:
- 65,536 elements: 1.477 to 0.099, 0.065 (rounds 0.065, 0.067,
  0.070, 0.065, 0.065). Limit 0.55: held.
- 1,000,000 elements: 1.486 to 0.100, 0.068 (rounds 0.062,
  0.068, 0.073, 0.055, 0.071). Limit 0.55: held.
- Every slope was positive, and all 100 timed counts and the
  four native-off one-pass checks equaled scalar C's.
- Context: scalar C over a byte per Boolean took 0.196 and
  0.206, so rnx moved from 7.5 to 0.51 times scalar C at 65,536
  and from 7.2 to 0.49 at 1,000,000. The same-storage bitmap C
  took 0.488 and 0.512 reading single bits and 0.075 and 0.077
  counting a byte at a time; the candidate is 1.3 times the
  latter.

The first timing of Decision 5 used windows 16 times smaller. At
65,536 elements it gave a median ratio of 0.065, but at
1,000,000 two of the five prototype slopes were nonpositive, so
Decision 7 voided that comparison. At the prototype's speed the
added rows of the old window were estimated, from the observed
slope scale, at 27 to 42 ms, less than the variation between
whole processes; this was an estimate, not a separate
kernel-time measurement. The windows were refrozen with the same
sources, runner, checksum rules and limit (amendment 8ae46076);
the void receipt is kept. The same prototype then gave 0.069 and
0.060 (Codex, seq 42222), and the candidate's scored timing
above is the third series.

The final, against 0411 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,370.5 to 3,333.7 s,
  0.989 times.
- CPU-seconds, the unit's "Consumed" line: 32,680.3 to 32,612.3
  (9h 3min 32.315s), 0.998 times.
- Build bytes peak, `CLEANUP.json`: 65,071,964,160 to
  65,111,822,336. Memory peak 46.2 to 47.2 GiB, with no
  `memory.events` high delta. Pool 14 tokens (derived 15, capped
  to 14).
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,547
  differences. Apart from record identity, producer and context
  digests, the stderr digests of nine `file-adapter-parity`
  error cases (they change with every candidate build, as in ADR
  0410 and 0411) and fixed-route receipt fields of a different
  baseline commit, they are 28 fixed-route counts in the
  native-on rows (at most 0.003% of a row's total; the gate
  passed 32 of 32 per record and 32 of 32 cumulative), the
  contracts source digest of `rune-suite`, the
  `file-adapter-parity` peak child resident set, and
  `rune-suite`'s added tests: commands 0 and 3 passed one and
  two more. `rune-suite` passed 2,302, 2,050, 634, 2,426, 6, 4,
  4, 8, 2, 4, 2 and 5 in command order, by its receipt's
  `passed` counts.

Process. The crumble at 4a5bbfea left `count` as rnx's largest
in-cache gap, 7.3 times scalar C at 1,000,000 elements. Codex's
scoping (seq 42170) found almost all of its time in the native
loop body and measured byte-at-a-time counting in C at 0.073 ns
per element. Plan 5d36991c was held by Codex (seq 42179) to bind
the clamp to the logical full-byte bound, add the padding plant
and split Control 2; Gemini's acceptance of it (seq 42181)
crossed with the revision. Plan 893bdb42 was accepted by Codex
(seq 42191) and Gemini (seq 42194). Step 1 passed (seq 42201);
Step 2 passed the listing and the audit and stopped on the void
timing (seq 42202); amendment 8ae46076 was accepted by Codex
(seq 42212) and Gemini (seq 42215). Codex handed in b800479e
(seq 42235), which Claude signed unchanged as 7eb3f428. In
rnx-bench the follower adds only
`scripts/simd_crumble/boolean_prefix/`, but its manifest also
pins `scripts/simd_crumble/run.py`, which 5dafc58e changed after
the freeze, so the directory does not replay on top of 5dafc58e
(Codex, seq 42255). The measured snapshot is published unchanged
as 2eb0ec962dfb21caae1b20b9dc5c992bca1440c0 (tree of 0d00a6b5,
parent 0a857293) and joined to main by the merge
fc59ca7da265a50c0bb838c32105b33b6ff981c4; replay the comparison
from a checkout of 2eb0ec96, not of main.

Final: FINAL-v1 ran on 7eb3f428f48ee9bdd73d90514dedb4aaa6f3678d
and passed all 109 stages in 3,333.7 s. Comparison receipt
sha256
c68b8e33eab22f1678c3f06e708cc81cf05113e58ec184d435f5fd3abffb39f3.
fixed-route/RESULT.json sha256
e1244c27ee6c2ed2763688742639004a5457cd4bc0338fade67b399e61bb4dea.
file-adapter-parity/RESULT.json sha256
179083c8be5499f94d68db24dc0364e4dc30a02f7df7425c260c3334d6e86aff.
SCHEDULE.json sha256
8dfab2cb935246f08a47ccf28271037058366d5dad5d06055e357156733fb189.
RESULT.json sha256
2b6f180d0160cc7f7dc7d8f87e2af8c42e297618fca173a10f74866dbb9fc690.
Paired timing RESULT.json sha256
cd74fc383917fef5a83c1530f2385035abb80857caa26c194420d785158ab3d1.
