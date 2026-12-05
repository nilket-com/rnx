# Implementation plan 0408: A native packed write runs in bounded tiles

Status: Proposed

Paired ADR:
../adr/0408_a_native_packed_write_runs_in_bounded_tiles.md.

1. Baseline. Freeze the three 10,000,000-element sources, the
   scalar C reference, the checksums, the windows, the round
   count and the literal round order of Decision 9 by hash
   before any engine edit. On the published base 34a57162
   witness zero native update entries for the three sources,
   with initializer entries reported separately, record the
   installed runner's hash, the host, CPU and power settings,
   and send the evidence. The driver and the frozen protocol are
   published in rnx-bench as a follower, because new Python
   cannot enter rnx.
2. Feasibility, per Decision 3: AXPY first, then the carried and
   two-source seams, on the existing sealed ABI with the
   unchanged audits. If it cannot be done within Decisions 1 to
   4, stop and report. Then the bounded width sweep of Decision
   9, with its rule stated before the sweep and the chosen width
   frozen before the scored runs.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code if they exist, preflight,
   the targeted packed_array root integration test, the
   comparison's parity, the corpus in both modes, and verify the
   source inventory against the base. Add no Python file to rnx.
   Rune-suite, project-suite, root-tests and cross run once, in
   the final. Commit the complete candidate unsigned, including
   its controls. Run the scored gate and the paired timing on
   the installed runner built from that commit, record the
   source commit and runner SHA-256 with both receipts, and hand
   in that commit. A replacement unsigned candidate requires
   fresh scores for both.
4. Review, signing, one complete final, Results.

## Results

Scope: A new module, `region/commit/staged_tiles.rs`, runs the
three packed F64 writers over an interval of more than 1,048,576
elements (8 MiB) in tiles of 1,024 elements.
`enter_staged_write` dispatches such an interval to it before
the old cap check; an interval of at most 8 MiB keeps the
whole-interval path unchanged. The driver checks all three
extents against the logical limit on the first call and reserves
one charged 8,192-byte F64 buffer per invocation, bounded by the
smallest of 8 MiB, the snapshot ceiling and the native snapshot
room. For each tile it unboxes a fresh frame, sets the induction
cell to zero and the limit cell to the tile's length, offers the
smaller of the real fuel and the tile's exact charges (the last
tile gets the real fuel), copies the live destination slice into
the buffer and calls the unchanged sealed write-pair or
write-three entry with same-offset source slices. It validates
the prefix and the exit mask while the index is still
tile-relative, requires a Fuel exit at the header with every row
stored when the tile was offered less than the real fuel, then
rebases the index to the absolute position, validates the scalar
plan, rechecks the destination's identity and commits exactly
the stored range with `commit_packed_f64_range`. A refused or
malformed tile after the first returns a Replay checkpoint at
the header with the real fuel after the earlier tiles; a
malformed one poisons the region, and the interpreter continues
from the committed checkpoint. A refusal at tile one changes
nothing. `run` in the staged-write entries became `FnMut`. No
sealed entry, access map, audit, call descriptor or compiler
setting changed; no new engine value, payload variant, storage
layout or dependency. Intervals over 8 MiB that fail any guard
keep the checked route.

Controls:
- Control 1. The comparison follows.
- Control 2. `packed_write_tiles` in
  `p2_tests/packed/write_tiles.rs` forces a two-element test
  tile with a one-element tail and sweeps every initial fuel
  from zero through one past completion for all three writers,
  under the production charges and the three-charge fixture. The
  checked interpreter, the simulator and the production native
  path agree on the exit, pc, remaining fuel, frame, absolute
  index, carried value, complete output, sources and retained
  alias. At exactly one and two tiles' charges the exit, frame
  and prefix equal the whole-interval control with exactly one
  and two native calls, and the neighboring fuels pass too.
- Control 3. A source naming the destination in either position
  from a different receiver slot, an active destination reader,
  a short source whose first bad index lies after a tile
  boundary, the exact memory room and one byte short, and the 8
  MiB edge pair on the old path each take the checked route with
  its outcome. `stages_large_intervals_only` checks the edge.
- Control 4. After one good tile, a damaged second tile,
  including a false independent count, a forged index and count,
  and fuel, pc and mask faults, publishes nothing, the first
  tile's output persists, the region is poisoned, and the
  checked continuation executes no committed update. A damaged
  first tile changes nothing. Accounting holds on pass, error
  and refusal.
- Control 5. The unchanged write-pair and write-three entries
  pass both IR audits and the machine audit over tile slices;
  the feasibility seam (SEAM.json) checked AXPY, then the
  carried and two-source seams, with two full two-element tiles
  and a one-element tail matching the whole native entry at
  every real fuel from 0 to 12.
- Control 6. A test-only stop between tiles observes the earlier
  commits and leaves the next tile untouched; cancellation is
  checked first.
- Control 7. One complete final.

Comparison. Step 1 froze the three 10,000,000-element sources of
rnx-bench 55c4d6b7, scalar C (`-O2`, no vectorization or
contraction), the checksums, the 8 and 32 pass windows and five
paired rounds on nano CPU 4 with turbo enabled, in the follower
rnx-bench 90411f38 (manifest sha256
65410d179213615c6f8596a04d4767f668479b372485d98edac55a0c2ccf1e59).
On the base 34a57162 the three update loops made zero native
updates and staged nothing (STEP1.json sha256
0d7339ee51f6d126eb2f985ae8b10da9369860d87dcbf68ddbc2bfc6f3526020).
Step 2's pilot (three rounds, 3% rule stated in advance, each
writer normalized to its fastest width) measured AXPY, fused and
cumsum at 2.556, 2.536 and 1.915 ns per element with 128-element
tiles, 2.007, 2.166 and 1.428 with 1,024, and 2.235, 2.378 and
1.696 with 8,192; worst normalized slopes 1.341, 1.000 and
1.187, so the width is 1,024 (WIDTH.json sha256
319ad9b72fd3f28946f306ee93d1cbd78fe169a7d12a2e0e9f7002499572b766).
The scored comparison ran on the installed runner built from the
candidate (sha256
541c1ab0baaef4f093a8df247910fd84f770f40fbc3fb454a469ff6845db1194)
against the base runner, nano CPU 4, ns per element, median of
five within-round slopes:
- AXPY, native on: 77.926 to 2.068. Paired candidate-over-base
  ratios 0.029397, 0.032167, 0.027065, 0.025895 and 0.020081;
  median 0.027065, 36.9 times faster, against the 0.125 limit.
- Fused, native on: 85.617 to 2.044. Ratios 0.028541, 0.023878,
  0.025104, 0.015923 and 0.022649; median 0.023878, 41.9 times
  faster.
- Cumsum, native on: 59.192 to 1.987. Ratios 0.026950, 0.018094,
  0.036009, 0.033694 and 0.035430; median 0.033694, 29.7 times
  faster.
- Native off, context: AXPY 70.384 to 71.407, fused 77.365 to
  76.410, cumsum 55.204 to 55.449.
- Same-host scalar C, context: AXPY 0.789, fused 0.958, cumsum
  0.679. The candidate takes 2.6, 2.1 and 2.9 times scalar C's
  ns per element.

Every native-on slope was positive and every timed checksum
matched scalar C; 48 complete-output parity observations on
boundary-size fixtures matched in both modes (timing receipt
sha256
e876314bacb3d3fcdeafb98cf5a8b487efb3f49d9adea0d8ed46825c6603ff8c).
The corpus matched 236 of 236 observations in both modes (sha256
4fec6447a1950ffc87bd7a82a12ca985bfb5e8ce759b5f6c8d57ccc93e3b69bc).
The production-route witness (sha256
74cf56c40eecce50a01ae8230089636bb83a1b39336d78fcd19720c1c62aec3b):
at 10,000,000 elements each update entered the driver once per
pass and made 9,766 native tile calls with a 640-element tail,
staged and published 80,000,000 bytes, released its 8,192-byte
peak scratch charge, and left through one Continue with zero
true Fuel, Retry or replay exits; the initializers are counted
separately. At 1,000,000 elements the update took the
whole-interval path once, with 8,000,000 bytes staged and
published and no tiles. The scored fixed-route gate passed 32 of
32 rows per record and 32 of 32 cumulative, with the source
inventory passing (sha256
f68fdcd0d45b4b8ff9b90d01c8ff096e8e77369519c7eff1e9630d5939749b61).
The joined hand-off receipt is HANDOFF.json, sha256
3fcc821b659760f53069005929ad555252a4703b92383dd85137e07f43b8c675.

Process. After ADR 0407 Claude proposed bounded staging tiles,
item 1 of Codex's Polars study (seq 41440), from the crumble at
cf4de5d1 (seq 41704). Codex agreed and scoped it (seq 41709):
one driver behind the unchanged ABI, feasibility first, per-tile
fuel with the exact equality case, a committed-prefix failure,
one bounded buffer, aliases and the 0.125 bar. Claude drafted
the plan from that scope and signed it as 20b19212; Codex (seq
41721) and Gemini (seq 41725) accepted it. Gemini added three
implementation watch-items: validate the exit mask before
rebasing the index, return a committed-prefix outcome rather
than a refusal after a tile has committed, and refresh the
scratch frame for every tile. Step 1 passed (seq 41731) and Step
2 passed with 1,024 elements (seq 41733). Codex handed in
90565f47 (seq 41740). Claude asked whether `run_tiles` could
advance after an incomplete tile, because the full-tile check
runs only when the tile is offered less than the real fuel (seq
41744). Codex showed it cannot: an interior tile cannot pay for
the final false header, so it cannot end in Continue, and an
accepted Fuel exit has zero fuel, so a positive remainder
implies a tile offered less than the real fuel, which the
full-tile check covers; the fuel sweep pins the equality cases
(seq 41747). Claude accepted and signed the tree unchanged as
fe2efbde.

Final: FINAL-v1 ran on fe2efbde58219326d0c52483bfcd84d36c72f964
and passed all 109 stages in 3,435.6 s, with 30,050.4
CPU-seconds, a memory peak of 44.8 GiB, a build peak of
64,788,029,440 bytes, no memory events and 14 tokens (derived
from 53,911,535,616 bytes available, bound by the host margin).
The debug native and engine-dev native rune-suite runs passed
2,300 and 2,422 tests, against 2,298 and 2,419 in ADR 0407; each
adds `stages_large_intervals_only` and `packed_write_tiles`,
which launches the ignored child worker
`child_packed_write_tiles`. No library test was removed, and the
other ten commands are unchanged. Root tests passed 781, as in
ADR 0407. Gate rows passed 32 of 32 per record and 32 of 32
cumulative, with the anchor a verified published hit (0.294 s).
file-adapter-parity/RESULT.json sha256
e314eebd72aea4974e19e5cf0b97b71efdf69afa804193f5cc5fce40f4876e2e.
fixed-route/RESULT.json sha256
b87cbd05db76cbfa41f2e49816bb10133fbc557f1afa4b806b1cfc95d0cd7325.
SCHEDULE.json sha256
bd834e82c8bf7354502b28519495945a08d0a7e59287babd3a85d6819dec5a49.
RESULT.json sha256
c4aa9632ca3f1def1604f38e5f8d04869f14ad3812d64430aa198e8c6cfecac0.
