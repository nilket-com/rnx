# Implementation plan 0414: A native carried packed write runs a proven scalar prefix

Status: Proposed

Paired ADR:
../adr/0414_a_native_carried_packed_write_runs_a_proven_scalar_prefix.md.

1. Baseline. Freeze the comparison of Decision 7 by hash before
   any engine edit, record the installed runner's hash, host,
   CPU and power settings on the published base 5bafe064, and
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
   packed_array root integration test, the ADR 0410, 0412 and
   0413 prefix tests, the comparison's parity, the corpus in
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
the median paired ratio of the candidate to the base was 0.443
at 65,536 elements and 0.457 at 1,000,000, against a limit of
0.80. The fixed-route gate passed 32 of 32 per-record and 32 of
32 cumulative rows, and the one complete final passed all 109
stages.

Amendment. The first pinned listing failed one item of Decision
5 as first signed (plan f37ca765): the hot prefix reloaded the
destination base from the stack on every row (seq 42425), so the
record stopped there, with no audit, prototype, gate or final.
That item was a proxy: the loop's only carried dependency is the
`addsd` into the accumulator register, and the reload feeds only
the store address. Claude proposed recording the reload with its
cause instead of stopping on it, with the prototype timing
deciding; Codex (seq 42434) and Gemini (seq 42437) accepted the
amended plan 900ba8c1, and feasibility resumed from the audit.
The first listing and its stop receipt are kept with the
evidence.

Base reload. Cranelift's x86-64 register allocator spills the
incoming destination base at entry and reuses that register for
the prefix bound, and the prefix body reloads the base for the
staged store; the optimized IR has no load of the pointer. A
counterfactual that moved the entry tests into a separate
preheader passed both audits but kept the reload, so the
original audited lowering stands. The reload remains in the
candidate.

Scope: `lower/carried_prefix.rs` recognizes the two-charge
carried writer by its value flow: the read of `x` at the
induction, the add of that element to the accumulator with the
accumulator as the left operand, the store of the accumulator at
the induction and the unit increment after the store, with
charges only at the header and the store. The accumulator,
induction and limit must be entry-guarded slots, and the
element's slot must be overwritten by an integer one or the unit
before the back edge, so no F64 temporary survives.
`carried_prefix::emit` emits the prefix loop with `end =
umin(destination and x lengths, limit, floor(fuel / 2))`, one
shared guarded index for both addresses and one `fadd` per row
on an F64 block parameter seeded from the entry frame on every
tile; `lower.rs` emits the handoff, which reseeds the scalar
header with the induction, the accumulator, the store progress,
the written mask, the integer-one and unit slots, and fuel
debited by two per row. `audit/writer_prefix.rs` generalizes ADR
0413's shared-offset case to two bases, with the minimum's
leaves bound to each base's own ABI length, the limit and the
entry fuel, and exactly one load and one store. The tests in
`p2_tests/packed/write_pair.rs` and `write_tiles.rs` add the
controls below. Nothing else in the engine changed.

Controls:
- Control 1. The comparison, below.
- Control 2. Exhaustive fuel sweeps from zero through one past
  completion compare the simulator's and the native entry's raw
  frames, exit records, masks and accumulator bits with each
  other, and both with the checked interpreter's observable
  state, status, pc and remaining fuel, around both charge
  sites, at lengths 1, 4 and 5 on the raw entry, with a nonzero
  initial accumulator, and through the tile driver with a forced
  two-row test tile, including an interior tile offered exactly
  its rows' fuel and a singleton tail. Odd fuel, which advances
  the accumulator before the store stops, is checked explicitly.
  Fixtures include order-sensitive values (2^53, 1, -2^53, 1)
  whose sum changes under reassociation, signed zeros,
  infinities and a NaN; the destination's written prefix holds
  exactly the completed rows' results, and its untouched suffix
  and the source are unchanged. Float comparisons preserve bits
  for non-NaNs and compare NaNs by class. Separately, the CLI
  bit-parity checks compare complete outputs with scalar C at 1,
  2, 9, 1,023 to 1,025 (the whole-array path), 65,535 to 65,537
  (where 65,536 takes the production tiled path and 65,537 its
  one-row tail) and 1,000,000.
- Control 3. The audits accept the prefix before and after
  optimization and reject the six plants of Decision 5 at both
  frozen sizes (an omitted destination length, an omitted source
  length, an omitted fuel term, a raw index, a crossed index and
  a store that bypasses the true edge); the existing plants are
  still rejected.
- Control 4. Positive scalar-route witnesses: a coefficient
  writer (`acc += scale * x[j]`), the store of `acc + -0.0`,
  which keeps the accumulator distinct from the stored value,
  and the carried writer with an added post-store test charge
  (three charges per row) each still enter natively with no
  prefix on their path; the last runs the tile fuel sweep beside
  the prefixed writer. Aliases, short sources, an active reader
  and the ADR 0405 refusals keep their routes.
- Control 5. The AXPY, `count` and `fused` prefixes and the
  other packed-region controls pass.
- Control 6. One complete final, below.

Pre-sign checks on candidate 3648026b (Codex, seq 42445): fmt,
preflight on the signed plan with the candidate changes in the
worktree, tracked-tree hygiene, the fixed-route source
inventory, rune-clippy, the packed-array, region, native and
gap_hunt library groups, both lowering stack-boundary tests, the
root packed-array integration test, nine Miri region-commit
tests and the corpus (118 rows in each native mode, receipt
sha256
018694a6bec41478de4d73e6507427fa200f61ccc18872dc74f0d61a8ac7edb9).
The production lowering and audit are identical to the measured
prototype's. The candidate-bound gate (receipt sha256
0d113162410034824416405efb7b13831e832de55f03cde3291c8f6bad20ad3b)
is the only pre-sign scored gate; the final has its own
fixed-route receipt, below.

Comparison. Decision 7, frozen in the self-contained rnx-bench
follower on f9628e89 and published as
321d31d5fffbd6a75ec595b6fa306c39a8c6a7ed (manifest sha256
2c9f6a8bf94dead794241ecb426b365566fd64d5766a43efed6f0a192ee984c1,
verified from the follower directory alone). The Step 1 snapshot
5c3cf375 (manifest
4236408b77ba5debd95beb437ffe3d3f6c5ea55a52ea6037a2c7d9c991c6ee96)
was rebound to the amended plan; only the plan constant in
`paired.py` and its manifest line changed, and every input,
reference, schedule and window is byte-identical (seq 42462).
Windows of 4,096 and 16,384 passes at 65,536 elements and 256
and 1,024 at 1,000,000, nano CPU 4 with turbo on, five paired
rounds, base 5bafe064 by its installed 84721232 runner (sha256
926ec0e290a214a08a853a6f32b050e3523bc4e0a3e759b2b1c0e864bcf58364)
against the runner built from 3648026b (sha256
7e1bb124c076395b52afef95e6b762201f265b8cdebaa217c27b847f61ab958a),
median ns per element and median paired ratio:
- 65,536 elements: 1.332 to 0.588, 0.443 (rounds 0.515, 0.443,
  0.433, 0.453, 0.390). Limit 0.80: held.
- 1,000,000 elements: 1.467 to 0.670, 0.457 (rounds 0.430,
  0.462, 0.535, 0.448, 0.457). Limit 0.80: held.
- Every slope was positive, all 80 timed checksums and the four
  native-off one-pass checks equaled scalar C's in binary64
  bits, and all 60 full-output checks passed across the base and
  candidate in both native modes and the two C builds.
- Context: scalar C took 0.406 and 0.435 and the same-rounding
  SIMD-enabled C build 0.399 and 0.432, its listing keeping the
  ordered recurrence scalar, so rnx moved from 3.3 to 1.45 times
  scalar C at 65,536 and from 3.4 to 1.54 at 1,000,000. The
  scratch prototype of Decision 5, on the same freeze, gave
  0.457 and 0.479 (seq 42444).

The final, against 0413 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,283.2 to 3,379.6 s,
  1.029 times.
- CPU-seconds, the unit's "Consumed" line: 32,829.8 to 32,631.6
  (9h 3min 51.608s), 0.994 times.
- Build bytes peak, `CLEANUP.json`: 65,117,884,416 to
  65,122,111,488. Memory peak 49 to 45.4 GiB, with no
  `memory.events` high delta. Pool 14 tokens (derived 14).
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,956
  differences. The fixed-route counter differences are 56
  native-on setup and corresponding total counters, each pair
  moving by the same count with execution steady, and five
  per-record rows moved from false to true for
  `ordinary_pass_all`. The contracts source digest changed in
  both `rune-suite` and `rune-contracts-exclusive`, and the
  compare also records the cross host-path timing (23.11 to
  24.44 s), the `file-adapter-parity` peak child resident set,
  besides identity, binding and binary digests that change with
  each candidate. In the candidate slice every setup counter
  fell, from -502 (`awfy_permute`) to -90 (`loops`)
  instructions; the largest relative change is `numeric_calls`,
  -206, 0.0029% of its prior setup. The baseline slice compares
  the two finals' published baselines, 0412 (b95c2d6b, installed
  7eb3f428) and 0413 (5bafe064, installed 84721232), and repeats
  ADR 0413's own movement, -4,680 to +6,067. The five rows are
  the native-on `loops`, `numeric_calls`, `awfy_sieve`,
  `vec_iter_i64` and `vec_iter_bool` rows, which in 0413's final
  passed only under the bounded setup policy and now pass by the
  ordinary rule. The gate passed 32 of 32 per record and 32 of
  32 cumulative. `rune-suite` passed 2,302, 2,050, 634, 2,426,
  6, 4, 4, 8, 2, 4, 2 and 5 in command order, by its receipt's
  `passed` counts, as for ADR 0413: the new controls run inside
  existing workers, so no test was added by name.

Process. The crumble at 5bafe064 left `cumsum` at 3.3 times
scalar C at 1,000,000 elements, rnx's largest in-cache gap, and
Codex's scoping (seq 42393) recommended it before `dot`. Plan
aa33f4e2 was accepted by Gemini (seq 42405) and held by Codex
(seq 42402), who asked to state the phase shares as separate
medians, to name the SIMD-enabled C build without requiring the
recurrence to vectorize, and to allow the clamp's repeated
compare; plan f37ca765 was accepted by Codex (seq 42414) and
Gemini (seq 42417). Step 1 passed (seq 42424). Step 2 stopped at
the listing (seq 42425) and resumed under the amendment above
(plan 900ba8c1); the audits, the attribution of the reload and
the prototype passed (seq 42444). Codex handed in 3648026b (seq
42445), Claude and Gemini (seq 42451) accepted it, and Claude
signed it unchanged as 2a8d960a. In rnx-bench the measured
follower 5e2b89d0 is published as
321d31d5fffbd6a75ec595b6fa306c39a8c6a7ed, with the same tree and
parent f9628e89.

Final: FINAL-v1 ran on 2a8d960a19b7d5bd5858d7d52ae2b7a15eb5b283
and passed all 109 stages in 3,379.6 s. Comparison receipt
sha256
69f9c6b28af3c6fc6e88bddaace96bf3554bae3d1f0131d136518dfbfcd8bfc3.
fixed-route/RESULT.json sha256
a51d462426e648fd75bcdbb32cd623802b8672e4834b6206dec60406fa8c7171.
file-adapter-parity/RESULT.json sha256
a06f6c4366b1580fe2a2ebdb7a52ba4be86143e6d993653ec6fb7e963fc0a3eb.
SCHEDULE.json sha256
be4c97f88020122af1e42607f06c9fa79bf397a0b9313a043ef1fe730b5077f8.
RESULT.json sha256
54641d0a8aa4d1b07ad0b345ca202d75d4ae4c554e08427c43fe3cd4f912c03e.
Paired timing RESULT.json sha256
59be460d426cdb4ce4ad751603ca9641e4b2925ab944e73554af726842c1afbd.
