# Implementation plan 0417: A native packed filtered sum runs a proven masked prefix

Status: Proposed

Paired ADR:
../adr/0417_a_native_packed_filtered_sum_runs_a_proven_masked_prefix.md.

1. Baseline. The comparison of Decision 7 is the freeze made
   before any engine edit for the withdrawn attempt. Commit its
   follower directory unchanged as a self-contained rnx-bench
   follower on 7e14e672, run `ci/hygiene.py` and the manifest
   verification from the follower tree, confirm the manifest
   hash, and record the installed runner's hash, host, CPU and
   power settings on the published base f65e57c3, reusing the
   withdrawn attempt's baseline replay only if the runner, host
   and settings are unchanged. Add no Python file to rnx.
2. Feasibility, per Decision 5, in its order: the pinned
   listing, the audit with its plants, then one bounded scratch
   prototype at both sizes. Stop and report at the first that
   fails, with no scored gate and no final.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native, simulator and tile tests, the gap_hunt lowering tests
   and both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code, preflight on the signed
   plan with the candidate changes in the worktree, the targeted
   packed_array root integration test, the ADR 0410 and 0412 to
   0416 prefix tests, the comparison's parity, the corpus in
   both modes, and verify the source inventory against the base.
   Add no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the scored gate and the
   paired timing on the installed runner built from that commit,
   record the source commit and runner SHA-256 with both
   receipts, and hand in that commit. A replacement unsigned
   candidate requires fresh scores for both.
4. Review, signing, one complete final, Results.

## Results

Outcome: accepted. The limit of Decision 7 held at both sizes:
the median paired ratio of the candidate to the base was 0.546
at 65,536 elements and 0.532 at 1,000,000, against a limit of
0.80. The fixed-route gate passed 32 of 32 per-record and 32 of
32 cumulative rows, and the one complete final passed all 109
stages.

Withdrawn attempt. The first plan at this number, cca6a309, kept
the predicate as a branch and the add on its true edge. It
passed its listing and its eleven plants, and its single
prototype missed the limit at 65,536 elements, 0.830, while
passing at 1,000,000, 0.789 (seq 42702). Under its Decision 5
that stopped it with no gate and no final, and it was withdrawn
unpublished. Codex's attribution and the masked scope (seq
42712) are summarized in Problem 3 and Decision 7.

Base reload. The prefix body reloads the source base from its
entry spill on every row and, unlike the withdrawn attempt,
stores nothing back. Under Decision 5 this is recorded, not a
stop.

Scope: `lower/filtered_prefix.rs` recognizes the exact 23-node
region of the admitted read-only one-source F64 filtered
reduction, requiring literal all-zero bits, +0.0, for both the
per-pass sum seed and the threshold, nine distinct slots, so
that within the inner loop only the kept add writes the sum, and
the predicate slot overwritten by the integer one on both arms.
Its `add_masked` emits `fcmp gt` of the loaded lane against
+0.0, an I64 `select` of the lane's bits or zero, a bitcast back
and one `fadd(sum, selected)`. ADR 0415's `dot_prefix::emit` now
takes a `Reduction` kind (`Dot`, `Sum` or `Filtered` with its
threshold slot) and uses `add_masked` only for `Filtered`, so
`dot` and `sum` emit the same IR as before. `lower.rs` selects
`dot`, then `sum`, then `filtered`, and the shared handoff also
defines the threshold slot as F64 +0.0 for `filtered`.
`audit/filtered_prefix.rs` reuses ADR 0416's one-base `bound`
and the unique-start `induction` check, and binds the +0.0 seed
on the loop head's unique incoming edge, the `fadd` as the only
back-edge sum with operands in order, the ordered `fcmp gt` of
that same load's value against +0.0, the select's arms (that
load's bits and integer zero), one load, no store and one `fadd`
per row. `audit.rs` wires the case into the IR audit,
`audit/sum_prefix.rs` exposes `bound` and splits its access
plants out for reuse, and the tests are in
`p2_tests/packed/filtered_prefix.rs`. Nothing else in the engine
changed. On both frozen sizes of ADRs 0415 and 0416, the `dot`
and `sum` input and optimized CLIF and VCode match their
published captures.

Controls:
- Control 1. The comparison, below.
- Control 2. Exhaustive fuel sweeps from zero through one past
  completion over two outer passes compare the simulator's and
  the native entry's raw frames, exit records and masks with
  each other, and both with the checked interpreter's observable
  state, status, pc and remaining fuel, covering the outer
  charge, kept and skipped rows, the last row, the terminating
  comparison and the next pass, on `n <= 0`, all-skip, all-keep
  and mixed views. A short view with fuel remaining keeps the
  failing read's retry pc and exact fuel, and a view whose
  length equals the logical limit is swept with fuel both
  exhausted and remaining at the resumed header. Fixtures
  include both signed zeros, quiet and signaling NaNs,
  infinities, the smallest positive subnormal, a sum that
  overflows to +infinity and the sequence 2^53, 1, 1; float
  results match bit for bit. A separate branch-and-skip C
  reference passed 16,384 edge-triplet checks across four
  rounding directions and reproduced the -0.0-seed
  counterexample under round-to-nearest.
- Control 3. The audits accept the prefix before and after
  optimization and reject fourteen plants at both frozen sizes:
  a wrong base, an omitted physical length, an omitted fuel
  term, a limit changed on the inner back edge, a limit changed
  on the outer back edge, a raw index, a load off the true edge,
  an unordered comparison, a reversed comparison, a -0.0 seed, a
  false arm with -0.0 bits, swapped select arms, a true select
  arm taken from the index instead of the lane bits and a wrong
  back-edge increment; the existing plants, ADRs 0415's and
  0416's included, are still rejected. The handoff mutants that
  debit only kept rows and that omit the threshold slot's write
  each fail the raw parity control at its intended assertion.
- Control 4. Instruction-pointer samples of the candidate runner
  on both frozen sources land in the masked prefix. The
  -0.0-seeded variant of the region and the separate inner-only
  region compile without the prefix, a `>= 0.0` predicate is not
  admitted, `dot` and `sum` keep their own prefixes, and an
  empty view and the existing refusals keep their checked-route
  outcome.
- Control 5. The AXPY, `count`, `fused`, `cumsum`, `dot` and
  `sum` prefixes and the other packed-region controls pass.
- Control 6. One complete final, below.

Pre-sign checks on candidate a6c12729 (Codex, seq 42733): fmt,
tracked-tree hygiene, preflight on the signed plan, the
fixed-route source inventory, rune-clippy, the targeted library
and native controls, gap_hunt, both lowering stack-boundary
tests, the root packed-array integration test, nine Miri
region-commit tests, one Miri IR audit test and the corpus (118
rows in each native mode, receipt sha256
ba84af6991556aa60853aa8aef86b8ca78caf5c2664af017755f5e4e4ef2b9ec).
The production lowering and audit are identical to the measured
prototype's. The candidate-bound gate (receipt sha256
39d05f5a454f3cb971d3b01851226a48bed339c22408ac84e35db7e19b505ee4)
is the only pre-sign scored gate; the final has its own
fixed-route receipt, below.

Comparison. Decision 7, frozen before any engine edit in the
withdrawn attempt's follower 35a24dc2 and committed unchanged as
the self-contained rnx-bench follower fe4c607e on 7e14e672,
published as 5d9b148ef7c17b8c2b59efb3167873f8195c3f43 with the
same tree and parent (manifest sha256
66257741aacc2b75b0dc667999fa78d6f890fa928276972257c0bd37fef44831,
verified from the follower directory alone), windows of 4,096
and 24,576 passes at 65,536 elements and 256 and 1,536 at
1,000,000, nano CPU 4 with turbo on, five paired rounds, base
f65e57c3 by its installed 84cffb06 runner (sha256
770d5f9188f0361842a92bd9362cc4de02d75ab2df2480c7e0ca2b0dfd86ac12)
against the runner built from a6c12729 (sha256
71a30c7efdc7dd0a7819d0d8e43be2c574475eb59c5252da2481ce6448f9b89a),
median ns per element and median paired ratio:
- 65,536 elements: 1.189 to 0.649, 0.546 (rounds 0.564, 0.546,
  0.537, 0.555, 0.517). Limit 0.80: held.
- 1,000,000 elements: 1.202 to 0.646, 0.532 (rounds 0.565,
  0.449, 0.567, 0.532, 0.532). Limit 0.80: held.
- Every slope was positive, all 80 timed checksums and the four
  native-off one-pass checks equaled scalar C's in binary64
  bits, and all 36 parity checks passed. The single feasibility
  prototype under this plan gave 0.532 and 0.519 (seq 42732).
- Context: scalar C took 0.409 and 0.405 and the same-rounding
  SIMD-enabled C build 0.400 and 0.396, its listing masking
  lanes with an ordered packed comparison and then adding each
  lane in order with scalar adds, so rnx moved from 2.9 to 1.6
  times scalar C at 65,536 and from 3.0 to 1.6 at 1,000,000.

The final, against 0416 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,236.5 to 3,661.3 s,
  1.131 times. The fixed-route stage took 561.9 s against 242.4
  s: its anchor cache recorded the published baseline as absent,
  so it built that baseline from f65e57c3's source, the anchor
  alone taking 133.0 s, and several other stages also ran
  longer. The anchor was absent because Claude did not run the
  docs-successor check on 0416's Results before publishing them;
  see Process.
- CPU-seconds, the unit's "Consumed" line: 32,866.3 to 33,459.9
  (9h 17min 39.883s), 1.018 times.
- Build bytes peak, `CLEANUP.json`: 65,095,598,080 to
  65,600,118,784. Memory peak 46 to 43.7 GiB, with no
  `memory.events` high delta. Pool 14 tokens (derived 15).
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,975
  differences. The fixed-route counter differences are 56
  native-on setup and corresponding total counters, each pair
  moving by the same count with execution steady. In the
  candidate slice every setup counter fell, from -626
  (`awfy_permute`) to -41 (`loops`) instructions; the largest
  relative change is `numeric_calls`, -109, 0.0015% of its prior
  setup. The baseline slice compares the two finals' baselines,
  0415's installed 268753b8 and f65e57c3 built from source, and
  repeats ADR 0416's own movement, +357 to +1,484. Five
  native-on rows, `loops`, `numeric_calls`, `awfy_sieve`,
  `vec_iter_i64` and `vec_iter_bool`, moved from false to true
  for `ordinary_pass_all`, and none moved the other way. The
  gate passed 32 of 32 per record and 32 of 32 cumulative.
- The compare also records the two new test names in
  `rune-suite`, whose `passed` counts in command order are
  2,305, 2,050, 634, 2,432, 6, 4, 4, 8, 2, 4, 2 and 5 by its
  receipt (`packed_filtered_prefix` and its child worker added
  to the first and fourth commands); the contracts source digest
  of `rune-suite` and `rune-contracts-exclusive`; the
  fixed-route anchor and baseline fields above; the cross
  host-path timing (20.44 to 20.57 s); and the
  `file-adapter-parity` peak child resident set, besides
  identity, binding and binary digests that change with each
  candidate. The Polars oracle tally is unchanged at 3,749
  matches.

Process. The crumble at e9be733d left `filtered` at 2.8 times
scalar C at 1,000,000 elements, the largest in-cache gap, and
Codex's scoping (seq 42673) proposed the branched prefix. Its
plan a13e2c8f was held by Codex for the fallback-index
precondition and the operand bindings (seq 42682), and cca6a309
was accepted by Codex (seq 42691) and Gemini (seq 42694); it
stopped at feasibility as described above. Codex then measured
the attribution and scoped the masked form (seq 42712). Plan
c6acb81e was accepted by Codex (seq 42721) and Gemini (seq
42724). Steps 1 and 2 passed (seq 42731, 42732). Codex handed in
a6c12729 (seq 42733), Gemini accepted it (seq 42740), and Claude
signed it unchanged as a1deaa41. ADR 0416 was published without
its docs-successor check, which can only run before publication;
both reviewers had confirmed by hand that f65e57c3 differs from
the tested 84cffb06 only in the implementation record. That
check runs on this record's Results before publication.

Final: FINAL-v1 ran on a1deaa415e45628e3a0b700536d0149b6952764f
and passed all 109 stages in 3,661.3 s. Comparison receipt
sha256
2ae53bd605c93d511c6ad2f20f4773cae9a8c42233cc335167e1c30a4e6c5b4a.
fixed-route/RESULT.json sha256
6e7676c9d014bc3849d2fb99f6740a3996aa1b561c34de1c6c534551c38f6415.
file-adapter-parity/RESULT.json sha256
8c853320fc7d25088efee029920b7e7688553554454f0f5cf93e5bbdc0d099b6.
SCHEDULE.json sha256
9c91958d2a5ec9ed48b5ab9e880b2c275c2a845be7a0304a01be91a7c8533d53.
RESULT.json sha256
93da22cfc48e111783a36bbfc28299255aa1059042edc9f6a8318c8fa7ace5ed.
Paired timing RESULT.json sha256
c39a6a7836666ce3c9b905aa50e059f2e1d8c4f3c50cfcbcac625788a5e4d559.
