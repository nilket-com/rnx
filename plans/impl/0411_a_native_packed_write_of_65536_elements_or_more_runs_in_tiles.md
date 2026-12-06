# Implementation plan 0411: A native packed write of 65,536 elements or more runs in tiles

Status: Proposed

Paired ADR:
../adr/0411_a_native_packed_write_of_65536_elements_or_more_runs_in_tiles.md.

1. Baseline. Freeze the comparison of Decision 4 by hash before
   any engine edit, record the installed runner's hash, host,
   CPU and power settings on the published base dc5b3b7d, and
   send the evidence. A follower in rnx-bench carries any new
   driver, with tab-indented Python, because new Python cannot
   enter rnx.
2. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native, simulator and tile tests, the Miri subsets that cover
   the changed code if they exist, preflight, the targeted
   packed_array root integration test, the comparison's parity,
   the corpus in both modes, and verify the source inventory
   against the base. Add no Python file to rnx. Commit the
   complete candidate unsigned, including its controls. Run the
   scored gate and the paired timing on the installed runner
   built from that commit, record the source commit and runner
   SHA-256 with both receipts, and hand in that commit. A
   replacement unsigned candidate requires fresh scores for
   both.
3. Review, signing, one complete final, Results.

## Results

Outcome: accepted. Every limit of Decision 4 held: `axpy` took
0.587 of the base at 65,536 elements and 0.532 at 1,000,000,
`cumsum` 0.634 and `fused` 0.767 at 1,000,000, and at 65,536
`cumsum` and `fused` improved to 0.719 and 0.724 against the
no-regression limit of 1.05. The fixed-route gate passed 32 of
32 per-record and 32 of 32 cumulative rows, and the one complete
final passed all 109 stages.

Scope: `staged_tiles::applies` admits an interval of at least
65,536 elements to the ADR 0408 tiling driver, where it admitted
only an interval over 1,048,576; its unit test checks 65,535,
65,536 and the old edge. Nothing else in the engine changed.
`write_tiles.rs` adds `packed_write_tile_threshold` and its
child worker.

Controls:
- Control 1. The comparison, below.
- Control 2. The frozen-source route witness (receipt sha256
  4e83df30247221e71017632b17bf84f04aae2320f22c1a92b25f51704d3caf8a)
  found, for each writer, whole-interval staging at 65,535
  elements, 64 full tiles at 65,536 and 64 full tiles with a
  one-element tail at 65,537; both tiled sizes peaked at 8,192
  bytes of scratch and released it.
- Control 3. The new threshold test asserts the expected output,
  the exact remaining fuel and the commits directly at the
  production cutoff, with fuel stops on both sides of the first
  and last tile seams, cancellation after the first tile, a
  retained alias seeing the committed array, the active-reader
  refusal and exact room at the threshold. The existing ADR 0408
  small-tile tests, which compare native and simulator execution
  with the checked interpreter, still pass.
- Control 4. The ADR 0410 prefix runs inside tiles, and its
  controls pass.
- Control 5. One complete final, below.

Pre-sign checks on candidate b550d0b0 (Codex, seq 42107): fmt,
preflight, the fixed-route source inventory (byte-identical to
the base), the packed-array, region, native and gap library
groups, the root packed-array integration test, candidate-bound
rune-clippy, the Miri region-commit subset and the corpus (118
rows in each native mode). A first gate attempt used a cached
controller built from the 0410 checkout, selected the 0410 pair
and stopped before scoring; it produced no 0411 score, and the
candidate-bound gate (receipt sha256
c5ae04388b67e456e48f14c7955b693470d90f179a75cfcc6d12e4bbf4a87f28)
is the only scored gate.

Comparison. Decision 4, frozen in rnx-bench (freeze sha256
9ded0ee8cbedf3f44119c9c1c730c14b690f7388e0f860203c362a665fe4ae95,
the `axpy` pair verified against ADR 0410's freeze), nano CPU 4
with turbo on, five paired rounds, base dc5b3b7d by its
installed c1b7646e runner against the runner built from b550d0b0
(sha256
294f5700585062b4cb4baccaebfb36a5b7cd0b13322f1069abb01a25712ea8d8),
median ns per element and median paired ratio:
- `axpy` 65,536: 1.352 to 0.765, 0.587 (rounds 0.659, 0.587,
  0.364, 0.643, 0.408). Limit 0.75: held.
- `axpy` 1,000,000: 1.648 to 0.926, 0.532 (rounds 0.510, 0.397,
  0.532, 0.799, 0.714). Limit 0.75: held.
- `fused` 65,536: 2.368 to 1.814, 0.724 (rounds 0.846, 0.724,
  1.012, 0.570, 0.428). Limit 1.05: held.
- `fused` 1,000,000: 2.612 to 2.004, 0.767 (rounds 0.767, 0.680,
  0.592, 0.807, 1.031). Limit 0.90: held.
- `cumsum` 65,536: 1.850 to 1.293, 0.719 (rounds 0.617, 0.729,
  0.726, 0.719, 0.179). Limit 1.05: held.
- `cumsum` 1,000,000: 2.137 to 1.396, 0.634 (rounds 0.634,
  0.625, 0.710, 0.592, 1.169). Limit 0.85: held.
- Every slope was positive, every timed checksum matched scalar
  C, and 72 full-output comparisons matched bit for bit at
  65,535, 65,536, 65,537 and 1,000,000 elements in both native
  modes.
- Context: `axpy` at 1,000 and 8,192 elements, below the
  threshold, read 1.017 and 0.961. Scalar C took 0.298 and 0.356
  on `axpy`, so rnx moved from 4.5 to 2.6 times scalar C at
  65,536 and from 4.6 to 2.6 at 1,000,000.

The individual rounds spread widely: one `fused` and one
`cumsum` round at 1,000,000 elements lost to the base (1.031 and
1.169), and one `cumsum` round at 65,536 read 0.179. The medians
clear their limits with at least 0.13 to spare at 1,000,000 and
0.33 at 65,536 for the no-regression cells. Codex's scoping
prototypes (seq 42086), run on a separate occasion with the same
protocol, gave 0.590 and 0.490 for `axpy`, 0.647 for `cumsum`
and 0.758 for `fused`.

The final, against 0410 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,366.5 to 3,370.5 s,
  1.001 times.
- CPU-seconds, the unit's "Consumed" line: 32,334.4 to 32,680.3
  (9h 4min 40.311s), 1.011 times.
- Build bytes peak, `CLEANUP.json`: 65,067,130,880 to
  65,071,964,160. Memory peak 45.5 to 46.2 GiB, with no
  `memory.events` high delta. Pool 14 tokens (derived 15, capped
  to 14).
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,502
  differences. Apart from record identity, producer and context
  digests and fixed-route receipt fields of a different baseline
  commit, they are 28 fixed-route counts in the native-on rows
  (at most 0.018% of a row's total; the gate passed 32 of 32 per
  record and 32 of 32 cumulative with a verified published
  anchor), the contracts source digest of `rune-suite` and
  `rune-contracts-exclusive`, the `file-adapter-parity` peak
  child resident set, and `rune-suite`'s added tests: commands 0
  and 3 each discovered `packed_write_tile_threshold` and its
  ignored child worker, so their passed counts rose by one and
  two and their ignored sets gained the worker. `rune-suite`
  passed 2,301, 2,050, 634, 2,424, 6, 4, 4, 8, 2, 4, 2 and 5 in
  command order, by its receipt's `passed` counts. ADR 0410's
  Results gave the first command as 2,392, the sum of every
  result line in that command's log; its receipt count was
  2,300, as in ADR 0409.

Process. The crumble at dc5b3b7d showed the tiled path faster at
10,000,000 elements than the whole-interval path at 1,000,000
for all three writers (Gemini). Codex had proposed a buffer
swap; Claude asked for both to be measured, and Codex's scoping
(seq 42086) found that at 1,000,000 elements tiling beat the
swap in all five paired rounds for both `axpy` and `cumsum`; the
scoping `fused` run compared tiling only with the base and lost
one round, and the smaller sizes also had losing rounds. Plan
37756793 was accepted by Codex (seq 42095) and Gemini (seq
42098). Codex passed Step 1 (seq 42105) and the route witness
(seq 42106) and handed in b550d0b0 (seq 42107), which Claude
signed unchanged as ecafebda. The rnx-bench follower 25b91bf9
carries three continuation lines aligned with spaces and two
JSON files written with `indent=2`; they are inside the freeze
hash that the scored timing binds, so they were accepted as
written rather than reformatted and rerun.

Final: FINAL-v1 ran on ecafebdac1dc3dabd2a5e33830b13b2cf5318459
and passed all 109 stages in 3,370.5 s. Comparison receipt
sha256
8b1be567b20d1b14a0eef66912b536540fd66ff99a52c5c5285ab87b91474e11.
fixed-route/RESULT.json sha256
542d6fe7cc7cdf6424a6e416e7126934b8545aac5dd54fc78fc0b933ab754562.
file-adapter-parity/RESULT.json sha256
4f1df4b2b3cffd1bd04b6dc616a63f94c7767ddb998b824154caf2770f7f7439.
SCHEDULE.json sha256
76e8987f34126b616134f95d1350b472ce128775348169b5fbcd03e9ff181b5b.
RESULT.json sha256
9e44361a61cfe32d830419fe6d85dc9e8dfe2ae5c8b61b77fc48eeb5579c4394.
Paired timing RESULT.json sha256
1667b7f7db48e8842f27cbac58930b4093189f4f58fc85a3f4605403d9257672.
