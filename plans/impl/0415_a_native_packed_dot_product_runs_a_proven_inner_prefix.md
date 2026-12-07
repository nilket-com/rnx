# Implementation plan 0415: A native packed dot product runs a proven inner prefix

Status: Proposed

Paired ADR:
../adr/0415_a_native_packed_dot_product_runs_a_proven_inner_prefix.md.

1. Baseline. Freeze the comparison of Decision 7 by hash before
   any engine edit, record the installed runner's hash, host,
   CPU and power settings on the published base 701376e0, and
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
   packed_array root integration test, the ADR 0410, 0412, 0413
   and 0414 prefix tests, the comparison's parity, the corpus in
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
the median paired ratio of the candidate to the base was 0.405
at 65,536 elements and 0.324 at 1,000,000, against a limit of
0.80. The fixed-route gate passed 32 of 32 per-record and 32 of
32 cumulative rows, and the one complete final passed all 109
stages.

Audit repair. The first IR audit refused the prefix's first `x`
load because it could not prove the logical limit (seq 42523):
the unoptimized IR carries the invariant logical limit from the
frame load into the outer header's parameter, forwards it to the
inner header's parameter on both entry edges, back to itself on
the inner back edge and back to the outer parameter on the outer
back edge, while the existing invariant check expected an outer
parameter forwarded directly to itself. Claude read this as the
case Decision 4 requires, since binding the proven limit in a
two-header region has to follow it through both headers, and
approved Codex's repair without a plan amendment; Gemini agreed
(seq 42533). The audit now accepts exactly that two-parameter
cycle anchored at the frame load and checks every incoming edge
of both headers, and two plants that change the limit on the
inner and on the outer back edge are rejected beside the six of
Decision 5. The pinned listings are byte-identical before and
after the repair.

Base reloads. Cranelift's x86-64 register allocator spills both
source bases at entry and the prefix body reloads both on every
row; the reloads feed only the two load addresses, the optimized
IR uses the ABI bases directly, and there is no per-row stack
store. Under Decision 5 this is recorded, not a stop.

Scope: `lower/dot_prefix.rs` recognizes the exact 22-node region
of the admitted read-only two-source F64 reduction: an outer
pass loop over a literal bound whose body seeds the sum with
+0.0 and the induction with zero, then the inner loop `s =
add(s, mul(get(x, j), get(y, j))); j = j + 1` with both reads at
the induction and the product's slot reused for the integer one,
the clearing of both read temporaries, the outer `total =
add(total, s)`, the pass increment and the clearing of the
induction and sum, with charges only at the outer and inner
headers. The limit, pass index and total must be entry-guarded
slots distinct from every temporary. On the edge from the
induction seed to the inner header, outside the fuel-folded
copy, `dot_prefix::emit` emits the prefix loop with `end =
umin(x and y lengths, limit, fuel)`, where fuel is the per-pass
SSA value after the outer charge, one shared guarded index for
both eight-byte loads and an ordered `fmul` then `fadd` on an
F64 block parameter. `lower.rs` emits the handoff through the
existing slot definitions, which keep the written, Boolean and
Unit masks: the induction, the sum, the true header flag, the
integer one and the two cleared temporaries, with fuel debited
by one per row, and then jumps to the original inner header.
`audit/dot_prefix.rs` binds the minimum's leaves to both ABI
lengths, the limit through the two-header cycle above and the
per-pass fuel after the outer-header charge, and requires the
same guarded offset for exactly two loads, no store, the true
edge dominating both and the unit induction. `audit.rs` wires
the case into the IR audit, `audit/writer_prefix.rs` makes five
of its helpers visible to it, and the tests are in
`p2_tests/packed/dot_prefix.rs`. Nothing else in the engine
changed.

Controls:
- Control 1. The comparison, below.
- Control 2. Exhaustive fuel sweeps from zero through one past
  completion over two outer passes compare the simulator's and
  the native entry's raw frames, exit records and masks with
  each other, and both with the checked interpreter's observable
  state, status, pc and remaining fuel, covering the outer
  charge, the last inner row, the terminating comparison and the
  next pass, at `n` of -1, 0, 1 and 4. Fixtures include equal
  and unequal short views on either side with fuel remaining,
  where the first failing read keeps its retry pc and a failure
  of the second source still carries the first read's value, a
  same-owner read, rounding-sensitive products and cancelling
  sums (2^53 and 1 ± ε), signed zeros, infinities and a NaN.
  Float comparisons preserve bits for non-NaNs and compare NaNs
  by class.
- Control 3. The audits accept the prefix before and after
  optimization and reject eight plants at both frozen sizes: an
  omitted x length, an omitted y length, an omitted fuel term, a
  limit changed on the inner back edge, a limit changed on the
  outer back edge, a raw index, a crossed index and a load off
  the true edge; the existing plants are still rejected.
- Control 4. Instruction-pointer samples of the candidate runner
  on both frozen sources land in the prefix. The separate
  inner-only region compiles without the prefix, and `sum` and
  `filtered` still enter their native routes without it; an
  empty view and the existing refusals keep their checked-route
  outcome.
- Control 5. The AXPY, `count`, `fused` and `cumsum` prefixes
  and the other packed-region controls pass.
- Control 6. One complete final, below.

Pre-sign checks on candidate e7d8ba9b (Codex, seq 42537): fmt,
preflight on the signed plan with the candidate changes in the
worktree, tracked-tree hygiene, the fixed-route source
inventory, rune-clippy, the packed-array, region, native and
gap_hunt library groups, both lowering stack-boundary tests, the
root packed-array integration test, nine Miri region-commit
tests and the corpus (118 rows in each native mode, receipt
sha256
7fb2245a7c633428806e1d360c1203db3b09e4d3a4e18942a576a981e32df03d).
The production lowering and audit are identical to the measured
prototype's. The candidate-bound gate (receipt sha256
1806b4f3b27b898aae20e36f187e005f7e3fae17745e716724565e70701c4268)
is the only pre-sign scored gate; the final has its own
fixed-route receipt, below.

Comparison. Decision 7, frozen in the self-contained rnx-bench
follower 15e55c14 on 321d31d5, published as
17b63d101366ecedb27559e423100a25bb8621dd with the same tree and
parent (manifest sha256
63df442e748342cd5bf8f223654e491c5234b7fcf159d7e73352fb2045458449,
verified from the follower directory alone), windows of 4,096
and 24,576 passes at 65,536 elements and 256 and 1,024 at
1,000,000, sized so that the added rows span 0.82 and 0.52 s at
the fast end of the projection, nano CPU 4 with turbo on, five
paired rounds, base 701376e0 by its installed 2a8d960a runner
(sha256
600065b8c25c9c35403d4f31e832137b60fe88bb83b97a2b440375c221c25e55)
against the runner built from e7d8ba9b (sha256
1559cb3da780c8f25040153828a19d7f9a56ab0d1e2772ca66b7d1bde13378ad),
median ns per element and median paired ratio:
- 65,536 elements: 1.279 to 0.517, 0.405 (rounds 0.400, 0.415,
  0.314, 0.408, 0.405). Limit 0.80: held.
- 1,000,000 elements: 1.398 to 0.452, 0.324 (rounds 0.472,
  0.318, 0.375, 0.324, 0.279). Limit 0.80: held. The base's
  slopes here spread from 1.175 to 1.716 ns per element, wider
  than in the prototype run on the same freeze, which gave 1.234
  to 0.473 and 0.411 at this size and 0.393 at 65,536 (seq
  42536).
- Every slope was positive, all 80 timed checksums and the four
  native-off one-pass checks equaled scalar C's in binary64
  bits, and all 36 three-pass parity checks passed.
- Context: scalar C took 0.411 and 0.442 and the same-rounding
  SIMD-enabled C build 0.401 and 0.426, its listing widening the
  multiplies but keeping the ordered additions scalar, so rnx
  moved from 3.1 to 1.26 times scalar C at 65,536 and from 3.2
  to 1.02 at 1,000,000.

The final, against 0414 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,379.6 to 3,267.1 s,
  0.967 times.
- CPU-seconds, the unit's "Consumed" line: 32,631.6 to 32,340.8
  (8h 59min 0.824s), 0.991 times.
- Build bytes peak, `CLEANUP.json`: 65,122,111,488 to
  65,074,880,512. Memory peak 45.4 to 47.9 GiB, with no
  `memory.events` high delta. Pool 14 tokens (derived 14).
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,966
  differences. The fixed-route counter differences are 56
  native-on setup and corresponding total counters, each pair
  moving by the same count with execution steady. In the
  candidate slice every setup counter rose, from +558 (`loops`)
  to +5,248 (`awfy_permute`) instructions; the largest relative
  change is `vec_iter_i64`, +1,582, 0.0157% of its prior setup.
  The baseline slice compares the two finals' published
  baselines, 0413 (5bafe064, installed 84721232) and 0414
  (701376e0, installed 2a8d960a), and repeats ADR 0414's own
  movement, -502 to -90. Seven native-on rows (`fib`, `loops`,
  `numeric_calls`, `awfy_sieve`, `awfy_permute`, `vec_iter_i64`
  and `vec_iter_bool`) moved from true to false for
  `ordinary_pass_all`: they passed under the bounded setup
  policy, not the ordinary rule. Prefix recognition in
  `lower::build` and `AccessMap::of` is a plausible contributor,
  but the receipt does not attribute the change. The gate passed
  32 of 32 per record and 32 of 32 cumulative.
- The compare also records the two new test names in
  `rune-suite`, whose `passed` counts in command order are
  2,303, 2,050, 634, 2,428, 6, 4, 4, 8, 2, 4, 2 and 5 by its
  receipt (`packed_dot_prefix` and its child worker added to the
  first and fourth commands); the contracts source digest of
  `rune-suite` and `rune-contracts-exclusive`; one Polars oracle
  case that moved from `row_order_differs` to `match` (3,749 to
  3,750 matches); the cross host-path timing (24.44 to 25.25 s);
  and the `file-adapter-parity` peak child resident set, besides
  identity, binding and binary digests that change with each
  candidate.

Process. The crumble at 5bafe064 left `dot` at 3.0 times scalar
C at 1,000,000 elements, and after ADR 0414 Codex's scoping (seq
42503) recommended it, with `sum` as a later follow-up and
`filtered` separate. Plan d7f744d2 was accepted by Codex (seq
42512), who bound the per-pass seed and lengthened the
65,536-element window, and by Gemini (seq 42515). Step 1 passed
(seq 42522). Step 2 passed the listing and stopped at the audit
(seq 42523), resumed with the repair above, and passed the audit
and the prototype (seq 42536). Codex handed in e7d8ba9b (seq
42537), Claude and Gemini (seq 42543) accepted it, and Claude
signed it unchanged as 268753b8.

Final: FINAL-v1 ran on 268753b81217714ecc5860775cc85d52ce40d8b1
and passed all 109 stages in 3,267.1 s. Comparison receipt
sha256
c2fd8d088179731c820d652339f994eda5b2d6c85185f8b649e973294683a900.
fixed-route/RESULT.json sha256
6071496442dc3fc7aaa45cc71d8740be13953b46cf4b51a41292fa23dd6fc8de.
file-adapter-parity/RESULT.json sha256
811b282454e30fa15d69cdb331dc524a72449265b6dab28c99d167a7719af138.
SCHEDULE.json sha256
b33f0834dcfbdb5886c0c4e3dd8e56bcc38f78db0c18d0579f97c092f7260f8b.
RESULT.json sha256
d95268e05ee749ad68715232d288d1a389113b88c0d6f8261acd031f0ad813ce.
Paired timing RESULT.json sha256
955a18f9f50d1c9ca9e94d7233e1fb902608cc23a9ccb10b4bb3ee885ca34406.
