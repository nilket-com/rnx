# Implementation plan 0416: A native packed sum runs a proven inner prefix

Status: Proposed

Paired ADR:
../adr/0416_a_native_packed_sum_runs_a_proven_inner_prefix.md.

1. Baseline. Freeze the comparison of Decision 7 by hash before
   any engine edit, record the installed runner's hash, host,
   CPU and power settings on the published base e9be733d, and
   send the evidence. A follower in rnx-bench carries any new
   driver, with tab-indented Python, tabs for continuation lines
   and tab-indented generated JSON, and passes `ci/hygiene.py`,
   because new Python cannot enter rnx. The freeze replays from
   its own committed files: the generated Rune inputs and the C
   sources it times are committed in the follower, a source
   generator's identity is kept only as freeze-time provenance,
   and the driver reads no file of the parent harness at replay
   time. Run the manifest verification from the follower tree
   before hand-in.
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
   0415 prefix tests, the comparison's parity, the corpus in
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
the median paired ratio of the candidate to the base was 0.486
at 65,536 elements and 0.491 at 1,000,000, against a limit of
0.80. The fixed-route gate passed 32 of 32 per-record and 32 of
32 cumulative rows, and the one complete final passed all 109
stages.

Base reload. Cranelift's x86-64 register allocator spills the
source base at entry and the prefix body reloads it on every
row; the reload feeds only the load address, the optimized IR
uses the ABI base directly, and there is no per-row stack store.
Under Decision 5 this is recorded, not a stop.

Scope: `lower/sum_prefix.rs` recognizes the exact 19-node region
of the admitted read-only one-source F64 reduction: an outer
pass loop over a literal bound whose body seeds the sum with
+0.0 and the induction with zero, then the inner loop `s =
add(s, get(x, j)); j = j + 1` with the read at the induction and
the read's slot cleared and reused for the integer one, the
outer `total = add(total, s)`, the pass increment and the
clearing of the induction and sum, with charges only at the
outer and inner headers. The existing packed entry passes the
single owner through both operand roles of its paired ABI, so
the recognizer requires the second operand to be the same slot
and the prefix uses only the primary base and length. The limit,
pass index and total must be entry-guarded slots distinct from
every temporary. ADR 0415's `dot_prefix::emit` now takes the
second source as optional: with it, the emitted IR is unchanged;
without it, `end = umin(x length, limit, fuel)` and the row adds
the loaded element instead of a product. `lower.rs` selects the
`dot` proof first and the `sum` proof otherwise, and the handoff
is ADR 0415's, defining only the slots the proof names, so the
`sum` handoff defines no cleared temporary.
`audit/sum_prefix.rs` binds the minimum's leaves to the primary
ABI length, the limit through ADR 0415's two-header cycle and
the per-pass fuel after the outer-header charge, and requires
the guarded offset from the primary ABI base for exactly one
load, no store, the true edge dominating the load and the unit
induction. `audit.rs` wires the case into the IR audit,
`audit/dot_prefix.rs` makes three of its helpers visible to it
and splits out the requested-bound check it reuses, and
`lower/dot_prefix.rs` shares three node matchers with the new
recognizer, and the tests are in
`p2_tests/packed/sum_prefix.rs`. Nothing else in the engine
changed. On both ADR 0415 frozen sizes, the `dot` input and
optimized CLIF, VCode and machine bytes are byte-identical
between e9be733d and the candidate (seq 42633, receipt sha256
1f42468f30a10b7889a62170cae8027f4d6ae860543536eacd15f223664cd596),
and both builds reject all eight ADR 0415 plants.

Controls:
- Control 1. The comparison, below.
- Control 2. Exhaustive fuel sweeps from zero through one past
  completion over two outer passes compare the simulator's and
  the native entry's raw frames, exit records and masks with
  each other, and both with the checked interpreter's observable
  state, status, pc and remaining fuel, covering the outer
  charge, the last inner row, the terminating comparison and the
  next pass, at `n` of -1, 0, 1 and 4 on the raw entry and also
  5 through the checked interpreter. A view whose length equals
  the logical limit is swept with fuel both exhausted and
  remaining at the resumed header; a short view with fuel
  remaining keeps the failing read's retry pc and exact fuel.
  Fixtures include the rounding-sensitive cancelling sequence
  2^53, 1, -2^53, signed zeros, infinities and a NaN. Float
  comparisons preserve bits for non-NaNs and compare NaNs by
  class.
- Control 3. The audits accept the prefix before and after
  optimization and reject seven plants at both frozen sizes: a
  wrong base, an omitted physical length, an omitted fuel term,
  a limit changed on the inner back edge, a limit changed on the
  outer back edge, a raw index and a load off the true edge; the
  existing plants, ADR 0415's included, are still rejected.
- Control 4. Instruction-pointer samples of the candidate runner
  on both frozen sources land in the prefix's packed load. The
  separate inner-only region compiles without the prefix, `dot`
  keeps its own prefix, and `filtered` still enters its native
  route without one; an empty view and the existing refusals
  keep their checked-route outcome.
- Control 5. The AXPY, `count`, `fused`, `cumsum` and `dot`
  prefixes and the other packed-region controls pass.
- Control 6. One complete final, below.

Pre-sign checks on candidate 95cbea9a (Codex, seq 42619): fmt,
preflight, tracked-tree hygiene, the fixed-route source
inventory, rune-clippy, the packed-array, region, native and
gap_hunt library groups, the ADR 0410 and 0412 to 0415 prefix
controls, both lowering stack-boundary tests, the root
packed-array integration test, nine Miri region-commit tests,
the Miri IR audit test and the corpus (118 rows in each native
mode, receipt sha256
2628306d0b2d3c6757f112bf23b35d2c6749f8b26b917c19df3ab83774babe06).
The production lowering and audit are identical to the measured
prototype's. The candidate-bound gate (receipt sha256
6ed578aec2b2f53e12052f17dcc8fe8b78b54195986dc5a50d9f2d82272045b7)
is the only pre-sign scored gate; the final has its own
fixed-route receipt, below.

Comparison. Decision 7, frozen in the self-contained rnx-bench
follower f9c17a56 on 18eec07e, published as
46972004ce10f5c026bf2f026e3e95a19a4bf0bb with the same tree and
parent (manifest sha256
f9e9c69b5750aacd26e163c73414d73e5fe284d3464709d924beb142ff090ee2,
verified from the follower directory alone), windows of 4,096
and 24,576 passes at 65,536 elements and 256 and 1,536 at
1,000,000, sized so that the added rows span 0.59 and 0.56 s at
0.44 ns per element, nano CPU 4 with turbo on, five paired
rounds, base e9be733d by its installed 268753b8 runner (sha256
e127e8ce11528f9040cda8db75eb964e641222ad3ec2f87f78a45bdfe4f5627b)
against the runner built from 95cbea9a (sha256
5acc8607865eab89e42cbf6bd437eca479018a1dda89e19ecdc44b7cbaf99427),
median ns per element and median paired ratio:
- 65,536 elements: 0.846 to 0.401, 0.486 (rounds 0.410, 0.507,
  0.485, 0.510, 0.486). Limit 0.80: held.
- 1,000,000 elements: 0.799 to 0.392, 0.491 (rounds 0.577,
  0.485, 0.491, 0.459, 0.514). Limit 0.80: held.
- Every slope was positive, all 80 timed checksums and the four
  native-off one-pass checks equaled scalar C's in binary64
  bits, and all 36 parity checks passed. The scratch prototype
  on the same freeze gave 0.489 and 0.497 (seq 42618).
- Context: scalar C took 0.381 and 0.402 and the same-rounding
  SIMD-enabled C build 0.383 and 0.387, its listing keeping four
  ordered scalar `vaddsd` per group into one accumulator, so rnx
  moved from 2.2 to 1.05 times scalar C at 65,536 and from 2.0
  to 0.98 at 1,000,000. Scalar C's own slopes at 1,000,000
  spread from 0.361 to 0.424, so the last ratio is parity within
  that spread, not a lead.

The final, against 0415 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,267.1 to 3,236.5 s,
  0.991 times.
- CPU-seconds, the unit's "Consumed" line: 32,340.8 to 32,866.3
  (9h 7min 46.302s), 1.016 times.
- Build bytes peak, `CLEANUP.json`: 65,074,880,512 to
  65,095,598,080. Memory peak 47.9 to 46 GiB, with no
  `memory.events` high delta. Pool 14 tokens (derived 15).
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,981
  differences. The fixed-route counter differences are 56
  native-on setup and corresponding total counters, each pair
  moving by the same count with execution steady. In the
  candidate slice every setup counter rose, from +357 (`loops`)
  to +1,484 (`awfy_permute`) instructions; the largest relative
  change is `vec_iter_i64`, +1,091, 0.0108% of its prior setup.
  The baseline slice compares the two finals' published
  baselines, 0414 (701376e0, installed 2a8d960a) and 0415
  (e9be733d, installed 268753b8), and repeats ADR 0415's own
  movement, +558 to +5,248. Two native-on rows, `fib` and
  `awfy_permute`, moved from false to true for
  `ordinary_pass_all`, and none moved the other way. Prefix
  recognition in `lower::build` is a plausible contributor to
  the setup rise, but the receipt does not attribute it. The
  gate passed 32 of 32 per record and 32 of 32 cumulative.
- The compare also records the two new test names in
  `rune-suite`, whose `passed` counts in command order are
  2,304, 2,050, 634, 2,430, 6, 4, 4, 8, 2, 4, 2 and 5 by its
  receipt (`packed_sum_prefix` and its child worker added to the
  first and fourth commands); the contracts source digest of
  `rune-suite` and `rune-contracts-exclusive`; the Polars oracle
  case `polars_lazy__frame__lazyframe__unique`, which moved from
  `match` back to `row_order_differs` (3,750 to 3,749 matches),
  as it read in the 0412, 0413 and 0414 finals, since Polars'
  `unique` does not keep row order; the cross host-path timing
  (25.25 to 20.44 s); and the `file-adapter-parity` peak child
  resident set, besides identity, binding and binary digests
  that change with each candidate.

Process. The crumble at 701376e0 left `sum` at 2.0 times scalar
C at 1,000,000 elements, and Codex's scoping (seq 42586)
recommended it ahead of `filtered`, which needs its own record.
Plan 921738a9 was accepted by Gemini (seq 42598) and held by
Codex (seq 42595), who asked Decision 3 to distinguish fuel
exhaustion, a strictly short view's read retry and the charged
terminating comparison, and Control 2 to sweep equal bounds with
fuel both exhausted and remaining; plan 33ab495a was accepted by
Codex (seq 42607) and Gemini (seq 42610). Steps 1 and 2 passed
(seq 42617, 42618). Codex handed in 95cbea9a (seq 42619), Gemini
accepted it (seq 42630), Claude asked for and checked the `dot`
listing comparison above, and Claude signed the candidate
unchanged as 84cffb06.

Final: FINAL-v1 ran on 84cffb063045921df1e57b764d30c3bdd827132d
and passed all 109 stages in 3,236.5 s. Comparison receipt
sha256
e287c318fcc7b6198e14ec958de956285b84a9030a27bdf05242fc8d190d462b.
fixed-route/RESULT.json sha256
a37895ad6c5eebee4a228593e5aac314838a5dc8ff63489adc1023626a63cc39.
file-adapter-parity/RESULT.json sha256
d1c93c371fdc0dc399860d4728cc4ac41614b3445356adcf7c71d5afda6977d0.
SCHEDULE.json sha256
1ab70b3106a5bf5cf055498571ff876da098224b0114b7c70dcbe5899aafa52a.
RESULT.json sha256
2dc2c9d0ea5a5bb8fe637c16f3c2b2df05e4b5c794a78c1a433384f30eaa8c1a.
Paired timing RESULT.json sha256
e8c70b5988c4f82b1de45e0e0df2b6b4454ee2f6dbf58d1def60773cecb77752.
