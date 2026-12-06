# Implementation plan 0413: A native two-source packed write runs a proven scalar prefix

Status: Proposed

Paired ADR:
../adr/0413_a_native_two_source_packed_write_runs_a_proven_scalar_prefix.md.

1. Baseline. Freeze the comparison of Decision 7 by hash before
   any engine edit, record the installed runner's hash, host,
   CPU and power settings on the published base b95c2d6b, and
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
   packed_array root integration test, the comparison's parity,
   the corpus in both modes, and verify the source inventory
   against the base. Add no Python file to rnx. Commit the
   complete candidate unsigned, including its controls. Run the
   scored gate and the paired timing on the installed runner
   built from that commit, record the source commit and runner
   SHA-256 with both receipts, and hand in that commit. A
   replacement unsigned candidate requires fresh scores for
   both.
4. Review, signing, one complete final, Results.

## Results

Outcome: accepted. The limit of Decision 7 held at both sizes:
the median paired ratio of the candidate to the base was 0.443
at 65,536 elements and 0.533 at 1,000,000, against a limit of
0.80. The fixed-route gate passed 32 of 32 per-record and 32 of
32 cumulative rows, and the one complete final passed all 109
stages.

Scope: `lower/fused_prefix.rs` recognizes the two-charge
two-source writer by its value flow: the first read of `x`, the
read of `y`, their product, the second read of `x` after the
product, the sum, the store of the sum at the induction and the
unit increment after the store, with charges only at the header
and the store. Untouched slots keep their entry values; written
slots must end as the induction, an integer one or the unit, so
a surviving F64 temporary keeps the scalar route.
`fused_prefix::emit` emits the prefix loop with `end =
umin(destination, x and y lengths, limit, floor(fuel / 2))`, one
shared guarded index for the three addresses and separate `fmul`
and `fadd`; `lower.rs` emits the handoff, which reseeds the
scalar header with the induction, the store progress, the
written mask, the integer-one and unit slots, and fuel debited
by two per row. `audit/writer_prefix.rs` extends ADR 0410's case
to three bases, with the minimum's leaves bound to each base's
own ABI length, the limit and the entry fuel. The tests in
`p2_tests/packed/write_three.rs` and `write_tiles.rs` add the
controls below; the only other change removes an obsolete
conversion in the AXPY audit plant after its minimum helper took
a slice. Nothing else in the engine changed.

Controls:
- Control 1. The comparison, below.
- Control 2. Exhaustive fuel sweeps from zero through one past
  completion compare the simulator's and the native entry's
  whole frames, exit records and masks, and the checked
  interpreter's observable state, status, pc and remaining fuel,
  around both charge sites, on singleton, odd and even fixtures,
  once on the raw entry and once through the tile driver with a
  forced two-row test tile (`TILE = 2` in `write_tiles.rs`),
  including an interior tile offered exactly its rows' fuel. In
  each, the destination's written prefix holds exactly the
  completed rows' results, its untouched suffix and both sources
  are unchanged. Separately, the CLI bit-parity checks compare
  complete outputs with scalar C at lengths around the
  1,024-element tile width (these lengths use the whole-array
  path) and around the 65,536-element tiling threshold, where
  65,536 takes the production tiled path and 65,537 exercises
  its one-row tail.
- Control 3. The audits accept the prefix before and after
  optimization and reject the seven plants of Decision 5 at both
  frozen sizes; the existing plants are still rejected.
- Control 4. Positive scalar-route witnesses: the admitted
  `(x[j] - y[j]) * factor` writer, the post-store-charge fixture
  and an exact fused value flow whose float sum survives the
  back edge and is returned at exit each still enter natively
  with no prefix on their path; the last runs every fuel to one
  past completion beside the prefixed writer. Aliases, short
  sources, an active reader and the ADR 0406 refusals keep their
  routes.
- Control 5. The AXPY and `count` prefixes and the other
  packed-region controls pass.
- Control 6. One complete final, below.

Pre-sign checks on candidate 4a3f8c2e (Codex, seq 42314): fmt,
preflight on the signed plan with the candidate changes in the
worktree, tracked-tree hygiene, the fixed-route source inventory
(files and policy unchanged from b95c2d6b), rune-clippy, the
packed-array, region, native and gap_hunt library groups, both
lowering stack-boundary tests, the root packed-array integration
test, nine Miri region-commit tests and the corpus (118 rows in
each native mode). The production lowering and audit are
identical to the measured prototype's. The candidate-bound gate
(receipt sha256
fa8f73da8bd5feeafa80ab72297e22862863d7ba58fc0a979891be4070e64847)
is the only pre-sign scored gate; the final has its own
fixed-route receipt, below.

Comparison. Decision 7, frozen in the self-contained rnx-bench
follower 406d1fb9 on fc59ca7d (manifest sha256
c5a00af55b4d52e9d87703f6d2b309a4d0a3892181249be92c7e7658a3eecb0c,
verified from an archive of the follower directory alone),
windows of 4,096 and 16,384 passes at 65,536 elements and 256
and 1,024 at 1,000,000, nano CPU 4 with turbo on, five paired
rounds, base b95c2d6b by its installed 7eb3f428 runner against
the runner built from 4a3f8c2e (sha256
3f826b3385984753aea435859a6477ba0b4f3546bc98d8edc1e4a31c4f3ce0be),
median ns per element and median paired ratio:
- 65,536 elements: 1.899 to 0.840, 0.443 (rounds 0.455, 0.440,
  0.445, 0.425, 0.443). Limit 0.80: held.
- 1,000,000 elements: 2.025 to 1.093, 0.533 (rounds 0.526,
  0.560, 0.533, 0.423, 0.627). Limit 0.80: held.
- Every slope was positive, all 80 timed checksums and the four
  native-off one-pass checks equaled scalar C's in binary64
  bits, and 54 full-output comparisons passed on singleton, odd,
  even, seam and tile-threshold lengths in both native modes.
- Context: scalar C took 0.293 and 0.524 and same-rounding SIMD
  C 0.189 and 0.429, so rnx moved from 6.5 to 2.9 times scalar C
  at 65,536 and from 3.9 to 2.1 at 1,000,000. The scratch
  prototype of Decision 5, on the same freeze, gave 0.420 and
  0.505 (seq 42306).

The final, against 0412 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,333.7 to 3,283.2 s,
  0.985 times.
- CPU-seconds, the unit's "Consumed" line: 32,612.3 to 32,829.8
  (9h 7min 9.752s), 1.007 times.
- Build bytes peak, `CLEANUP.json`: 65,111,822,336 to
  65,117,884,416. Memory peak 47.2 to 49 GiB, with no
  `memory.events` high delta. Pool 14 tokens (derived 14).
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,984
  differences. Apart from record identity, producer and context
  digests, the stderr digests of the `file-adapter-parity` error
  cases and fixed-route receipt fields of a different baseline
  commit, they are 56 native-on fixed-route counters, the
  contracts source digest of `rune-suite`, and the
  `file-adapter-parity` peak child resident set. All 56 are
  setup and total counters, each matching setup and total pair
  moving by the same count with execution steady. In the
  candidate slice, setup moved from -4,680 (`awfy_permute`) to
  +6,067 (`awfy_sieve`) instructions; the largest relative
  change is `numeric_calls`, +4,116, 0.0572% of its prior setup
  and 0.0546% of its prior total. In the baseline slice, which
  compares the two finals' respective published baselines, 0411
  (4a5bbfea, installed ecafebda) and 0412 (b95c2d6b, installed
  7eb3f428), setup moved from -2,336 to +207. Prefix recognition
  in `lower::build` and `AccessMap::of`, and the changed IR
  audit path, are plausible contributors, but the receipt does
  not attribute the change. The gate passed 32 of 32 per record
  and 32 of 32 cumulative. `rune-suite` passed 2,302, 2,050,
  634, 2,426, 6, 4, 4, 8, 2, 4, 2 and 5 in command order, by its
  receipt's `passed` counts, as for ADR 0412: the new controls
  run inside the existing `packed_write_three` worker, so no
  test was added by name.

Process. The crumble at 4a5bbfea left `fused` at 4.3 times
scalar C at 1,000,000 elements, and Codex's scoping (seq 42170)
found the 0410 pattern carried to the two-source writer. Plan
c07aa12e was accepted by Gemini (seq 42283) and held by Codex
(seq 42286), who asked for the exact value-flow binding, named
minimum leaves with separate plants and a self-contained freeze;
plan 658815ba was accepted by Codex (seq 42295) and Gemini (seq
42298). Steps 1 and 2 passed (seq 42305, 42306). Claude asked
for a positive test of the decline on a surviving float
temporary, which Control 4 now carries, and Codex handed in
4a3f8c2e (seq 42314), which Claude signed unchanged as 84721232.
In rnx-bench the measured follower 406d1fb9 is published as
0a1a431abb1f13df9adbf0dd2e8bc0710d4aaf96, with the same tree and
parent fc59ca7d; its manifest names only its own directory.

Final: FINAL-v1 ran on 8472123265689d58eb524eebf14ab433dcf277b4
and passed all 109 stages in 3,283.2 s. Comparison receipt
sha256
0c2d75f49a4fcbb423feaf7813c2640f414ddc64d520af7b9b102a0d82391fbf.
fixed-route/RESULT.json sha256
2e685457da76308f9557564d05e0b50bcd04fcf9736cf5b75e37c9f53436089c.
file-adapter-parity/RESULT.json sha256
f7de6564c2c43e95b07aa85bb7f1149a5a54ede2c532a88c3b3a78b2e84e41cc.
SCHEDULE.json sha256
c32005003d32fbac7711ad11466921cc394aad14de6c7892fdb61037ae0d0387.
RESULT.json sha256
31d0d65a0d50214a99f36c9b3b2fe400d78b06b4b4504cf7642106a36b3f9bce.
Paired timing RESULT.json sha256
86a1d72a0e5a2519666859f3fce088cbf29cb62af0fed15bb756388b6a2fba96.
