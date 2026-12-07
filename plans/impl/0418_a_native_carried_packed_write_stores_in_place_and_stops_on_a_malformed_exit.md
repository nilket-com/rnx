# Implementation plan 0418: A native carried packed write stores in place and stops on a malformed exit

Status: Proposed

Paired ADR:
../adr/0418_a_native_carried_packed_write_stores_in_place_and_stops_on_a_malformed_exit.md.

1. Baseline. Freeze the comparison of Decision 7 by hash before
   any engine edit, record the installed runner's hash, host,
   CPU and power settings on the published base e8652cbf, and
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
2. Feasibility, per Decision 6, in its order: the safety
   controls, the byte witness, then one bounded scratch
   prototype at both sizes. Stop and report at the first that
   fails, with no scored gate and no final.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native, simulator and tile tests, the gap_hunt lowering tests
   and both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code, preflight on the signed
   plan with the candidate changes in the worktree, the targeted
   packed_array root integration test, the ADR 0410 and 0412 to
   0417 prefix tests, the comparison's parity, the corpus in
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
the median paired ratio of the candidate to the base was 0.775
at 65,536 elements and 0.719 at 1,000,000, against a limit of
0.88. The fixed-route gate passed 32 of 32 per-record and 32 of
32 cumulative rows, and the one complete final passed all 109
stages.

Withdrawn attempts at this number. Two earlier plans were
withdrawn unpublished, each at a stop in its own plan with no
final. The first, e9fb7f1e, moved `fused`'s prefix values as
F64; its scored candidate bdd35bd3 passed the gate but measured
1.0915 at 1,000,000 elements against 0.95, within that cell's
run-to-run spread (seq 42816). The second, f119fe26, skipped
only `cumsum`'s copy-in; its proof and byte witness passed and
its prototype 77bbd62e measured 0.967 and 0.915 against 0.90
(seq 42861). Codex then measured the published runner against
itself (seq 42829), attributed the tiled writers' cycles (seq
42873) and timed a diagnostic in-place runner (seq 42880), which
this plan's limit is based on. This record inherits f119fe26's
write-only audit.

Behavior change. As Decision 3 records, on this route only, a
malformed exit after an actual native call now stops the
invocation with an internal error instead of replaying from the
tile's checkpoint, and the failed tile's stores may stay
visible. Claude and Codex agreed it explicitly (seq 42892) and
Gemini accepted it (seq 42889, 42904). A refusal before
generated code runs keeps today's fallback with the tile
untouched. AXPY, `fused` and every other writer keep staging and
replay.

Scope: `audit::write_only_carried` certifies the carried writer,
before and after optimization, only if every load in the
function, fallback and exit blocks included, is based on the
frame, the exit record or the clamped source address. `lower.rs`
records the result in `Compiled`, and
`NativeRegion::write_only_destination` exposes it. `Ready` in
`region/cache.rs` routes such a region to
`commit::enter_live_write_pair`, which carries
`call_write_pair`'s `None` through as a pre-call
`Refused::Store`. On intervals of 65,536 elements or more,
`staged_tiles` keeps the entry's `views` check and the width and
capacity guard. For each tile it then borrows the live
destination tile and the source through
`Store::in_place_packed_f64`, which splits the store's slots so
that a shared owner is refused and applies the commit path's
guards: no active reader, a live payload, the generation, F64
values and the extents. It allocates no scratch and copies
nothing in or out. After the call the existing validation runs.
On this route every failure, from the exit table, progress,
mask, destination identity or apply, returns
`live_write_failure`, an `InvalidCode` error carrying
`Detail::NativePackedWriteExit` with the trusted destination
slot, the offered interval `[lo, hi)` and the tile's entry fuel.
The cache poisons the region and counts the failure once,
without `invalid()`. `Executor::invoke_args` publishes that
checkpoint fuel as the remaining work, the one changed pinned
function, confirmed as the exact pair b91104cb to f3def5fc (seq
42919). Below the tiling threshold the whole-interval path is
unchanged. The ABI and commit module comments name the
exception, `fixed_route_policy.json` records the transition, and
the tests are in `p2_tests/packed/write_tiles.rs` and
`heap/packed_array/tests.rs`. Nothing else in the engine
changed.

Controls:
- Control 1. The comparison, below.
- Control 2. ADR 0414's full-output oracles and its raw and
  tiled every-fuel sweeps, seams, suffixes and aliases pass bit
  for bit; on this route the replay expectations after a late
  refusal are replaced by the stop.
- Control 3. End-to-end native injections of a malformed pc and
  of a wrong store count, after real stores on the first and on
  the second tile, each return the ordinary `InvalidCode`
  failure with the trusted slot, interval and last checkpoint's
  fuel, decline replay, preserve the earlier tile, expose only
  the failed tile's stores, leave the later suffix untouched and
  poison the region once. A sealed-boundary refusal reaches the
  checked fallback without a native tile call, and the Store
  guards refuse before any store. `Detail`, `Error` and
  `Failure` stay 32, 88 and 272 bytes, with `Detail::None` at
  discriminant zero.
- Control 4. At both frozen sizes the proof rejects destination
  reads in the prefix, in the in-native scalar continuation and
  in the exit materialization, and the runtime refuses distinct
  slots holding the same owner. The active-reader and
  short-source controls keep their pre-call refusals. Odd fuel
  publishes exactly its validated prefix, and a retained alias
  observes the committed rows and untouched suffix.
- Control 5. The byte witness: at 65,536 and 65,537 rows
  `cumsum` allocated and staged zero scratch bytes, while AXPY,
  `fused` and a `cumsum` expression outside the carried-prefix
  proof used an 8,192-byte scratch and staged 524,288 and
  524,296 bytes. The witness also checks the committed bits and
  the whole-array path just below the threshold. All 14
  prefix-size captures match the published input CLIF, optimized
  CLIF and VCode byte for byte.
- Control 6. The other native kernels keep their routes and pass
  their controls, including AXPY's and `fused`'s replay tests.
- Control 7. One complete final, below.

Pre-sign checks on candidate 8f0bdb6c (Codex, seq 42922, 42928):
fmt, the executor parity preflight, committed-tree hygiene, the
exact source inventory, rune-clippy, the changed library, native
and tile groups, gap_hunt, both lowering stack-boundary tests,
the root packed-array integration test, the Miri commit,
IR-audit and disjoint-owner groups, and the corpus on the
gate-installed runner (236 comparisons, 118 in each native mode,
receipt sha256
978d8323f6c2706e7e35d2149ae45422ac81e5a6332852638eb2197bb186adc6).
In feasibility, two test-wiring errors were corrected without
changing production code, and both are retained in the receipts:
a sealed-refusal counter included later checked header visits,
and the byte witness first used a `cumsum` expression outside
the carried-prefix proof, which is now its staged negative. The
candidate differs from the measured prototype f8c3d012 only in
where the checkpoint fuel is published: it moved from the shared
`Failure` constructor into the native error arm after the
executor parity guard rejected the former, and the policy
declaration was added. The candidate-bound gate (receipt sha256
176e8cc2f03b4141ccb588f089b02391fd24c0e42de658d722867e2d3778f348)
is the only pre-sign scored gate; the final has its own
fixed-route receipt, below.

Comparison. Decision 7, frozen before any engine edit in the
self-contained rnx-bench follower 6b7ab650 on 5d9b148e (manifest
sha256
67a3d83d7000c3b00f550748b180c6507c0de5caacb441ef8acebc42e848c10b,
verified from the follower directory alone), binding the A/A
receipts of seq 42829 and the in-place diagnostic of seq 42880.
Because the crumble refresh ecf6ed5d was published on 5d9b148e
in the meantime, the follower is published as
5bea8652c02a1a7ca29b0eb88f87df7557bd600c on ecf6ed5d, with its
`scripts/simd_crumble/cumsum_in_place` tree identical to
6b7ab650's and no other change. The comparison used windows of
4,096 and 16,384 passes at 65,536 elements and of 256 and 1,024
at 1,000,000, nano CPU 4 with turbo on and five paired rounds.
It ran the base e8652cbf by its installed a1deaa41 runner
(sha256
c40b6b7cdba9c978e997830e1b53e488d1e4d3bc20fc08c387f48a6d90d3c993)
against the gate-installed runner built from 8f0bdb6c (sha256
0b7c2ae59a9c91817e64a4c2240aa0aabf3a2520bda7b0fff8c1cca6d1b00354).
Median ns per element and median paired ratio:
- 65,536 elements: 0.609 to 0.446, 0.775 (rounds 0.775, 0.802,
  0.710, 0.780, 0.698). Limit 0.88: held.
- 1,000,000 elements: 0.685 to 0.484, 0.719 (rounds 0.613,
  0.719, 0.704, 0.750, 0.757). Limit 0.88: held.
- Every slope was positive, all 80 timed checksums and the two
  native-off checks equaled scalar C's in binary64 bits, and all
  60 full-output comparisons passed. The single feasibility
  prototype under this plan gave 0.768 and 0.576 (seq 42913).
- Context: scalar C took 0.388 and 0.427 and the same-rounding
  SIMD-enabled C build 0.396 and 0.428, so rnx moved from 1.57
  to 1.15 times scalar C at 65,536 and from 1.60 to 1.13 at
  1,000,000.

The final, against 0417 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,661.3 to 3,304.2 s,
  0.902 times. The fixed-route gate reused the published capture
  of cumulative anchor 48fe3b15 (0.30 s versus 133.0 s for the
  prior miss), retained because the docs-successor check ran on
  0417's Results before publication; the fixed-route stage's CPU
  time fell from 2,078.9 to 873.7 s.
- CPU-seconds, the unit's "Consumed" line: 33,459.9 to 32,111.9
  (8h 55min 11.855s), 0.960 times.
- Build bytes peak, `CLEANUP.json`: 65,600,118,784 to
  65,114,947,584. Memory peak 43.7 to 47.1 GiB, with no
  `memory.events` high delta. Pool 14 tokens.
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,937
  differences. The fixed-route counter differences are 58
  native-on counters. In the candidate slice the setup counters
  moved from +3 (`fib`) to +147 (`vec_iter_i64`) instructions,
  at most 0.0015% of their prior setup. One execution counter
  changed: `awfy_permute` fell by 128,349 and 128,429
  instructions at k 1 and 5, 0.23% and 0.13% of its execution.
  `Executor::invoke_args`, the one changed pinned function, is a
  plausible contributor, but the receipt does not attribute the
  change. The baseline slice compares the two finals' baselines,
  f65e57c3 and e8652cbf, and moved from -626 to -41, repeating
  ADR 0417's own movement. No row changed `pass_all` or
  `ordinary_pass_all`. The gate passed 32 of 32 per record and
  32 of 32 cumulative.
- `rune-suite` passed 2,308, 2,050, 634, 2,437, 6, 4, 4, 8, 2,
  4, 2 and 5 in command order by its receipt's `passed` counts.
  Five test names are new in the first and fourth commands: the
  disjoint-owner store test, and the write-only proof and
  live-failure tests with their child workers, which the first
  command lists without running. The compare also records the
  contracts source digest of `rune-suite` and
  `rune-contracts-exclusive`, the cross host-path timing (20.57
  to 23.55 s), the `file-adapter-parity` peak child resident set
  (7,461,265,408 to 7,643,721,728 bytes) and the fixed-route
  baseline fields, besides identity, binding and binary digests
  that change with each candidate. The Polars oracle tally is
  unchanged at 3,749 matches.

Process. Codex's scoping of the gaps (seq 42783) led to the
`fused` attempt, and the A/A spread estimate (seq 42829) led to
the copy-in attempt; both are withdrawn as described above. The
cycle attribution (seq 42873) found no isolated change at 0.85,
and the in-place diagnostic (seq 42880) cleared it for `cumsum`
and listed what staging protects. Plan 7ef79d6a was accepted by
Gemini (seq 42889) and held by Codex (seq 42892), who agreed to
the stop and asked for the call boundary, the terminal cache
path and the failure's coordinates and fuel. Plan 78f5f95f was
accepted by Codex (seq 42901) and Gemini (seq 42904). Steps 1
and 2 passed (seq 42911, 42913). Claude confirmed the D8 pair
after reading the change (seq 42919). Codex handed in 8f0bdb6c
(seq 42928), and Claude signed it unchanged as b5267fa7.

Final: FINAL-v1 ran on b5267fa7385d4f8638e71b48f262b4349d6e28e1
and passed all 109 stages in 3,304.2 s. Comparison receipt
sha256
216c9a188c9df2c62fa3431465a020a884491bb486ec00bc3c6e4a3f3792bb5c.
fixed-route/RESULT.json sha256
c3efd6fd71bcffd96dc5a382ca7438451cb3fd3305c6e1a25492c8f1c343bb3c.
file-adapter-parity/RESULT.json sha256
e90a21e60e3b115eaee305871b40d3a1420d75efa2e11b4eb047e0bd0fb43356.
SCHEDULE.json sha256
78607ce728c287c090bc009bb8a37c4c7885a21190c2fc9c3f811dcf98faecfc.
RESULT.json sha256
69fa42ea2b82a5eed3865c1d3e49246842dbd6922ef87579942819e4932c67c8.
Paired timing RESULT.json sha256
e23342fb6d12b1a810d424b5a7fc33420be96a6554fbbc09d9e02ce11e842427.
