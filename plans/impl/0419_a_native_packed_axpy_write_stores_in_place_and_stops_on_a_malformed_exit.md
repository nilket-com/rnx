# Implementation plan 0419: A native packed AXPY write stores in place and stops on a malformed exit

Status: Proposed

Paired ADR:
../adr/0419_a_native_packed_axpy_write_stores_in_place_and_stops_on_a_malformed_exit.md.

1. Baseline. Freeze the comparison of Decision 6 by hash before
   any engine edit, record the installed runner's hash, host,
   CPU and power settings on the published base 43740fcc, and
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
2. Feasibility, per Decision 5, in its order: the A/A, the
   certificate with its plants, the safety controls, the byte
   witness, then one bounded scratch prototype at both sizes.
   Stop and report at the first that fails, with no scored gate
   and no final.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native, simulator and tile tests, the gap_hunt lowering tests
   and both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code, preflight on the signed
   plan with the candidate changes in the worktree, the targeted
   packed_array root integration test, the ADR 0410 and 0412 to
   0418 prefix tests, the comparison's parity, the corpus in
   both modes, and verify the source inventory against the base.
   Add no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the scored gate and the
   paired timing on the installed runner built from that commit,
   record the source commit and runner SHA-256 with both
   receipts, and hand in that commit. A replacement unsigned
   candidate requires fresh scores for both.
4. Review, signing, one complete final, Results.

## Results

Outcome: accepted. The limits of Decision 6 held at both sizes:
the median paired ratio of the candidate to the base was 0.813
at 65,536 elements against 0.88, and 0.737 at 1,000,000 against
0.83. The fixed-route gate passed 32 of 32 per-record and 32 of
32 cumulative rows, and the one complete final passed all 109
stages.

Revisions of this plan. Plan caf1b46b's certificate first
refused the published AXPY region at 65,536 elements, its first
positive control (seq 43003): in the input CLIF the scalar
loop's limit reaches the header compare through a loop-header
parameter, which the certificate as built did not recognize.
Claude authorized the narrow recognition Codex proposed, with
two added plants; Gemini was told (seq 43009). The prototype
ce99892c then passed the certificate, safety and byte steps, but
in round 5 of its one comparison the candidate's 2,048-pass
window at 65,536 elements took 580 ms, against 156 to 198 ms in
the other rounds, exceeding its own 8,192-pass window of 545 ms.
The base's 8,192-pass window and scalar C's slope were also
outside their other-round ranges, while SIMD-enabled C's slope
was not. The receipt does not identify the cause. The
non-positive candidate slope voided the comparison under the
signed rule (seq 43013). Its other four rounds were 0.920,
0.798, 0.713 and 0.746, and 1,000,000 was 0.809. Under our rule
against rerunning without the user, Claude took this to the
user, who chose to re-plan and remeasure once. Plan edfba37a
writes the recognized limit form into Decision 1, records the
voided comparison in Decision 5 and adds Decision 6's rule of
one replacement pair per size; it was accepted by Codex (seq
43024) and Gemini (seq 43028). The fresh comparison of the same
prototype under it used no replacement and gave 0.823 and 0.670
(seq 43036). No round of the voided comparison was reused.

Behavior change. Decision 3 extends ADR 0418's stop to this
writer: on the certified AXPY route, a malformed exit after an
actual native call stops the invocation with ADR 0418's internal
error and poisons the region once at the previous accepted
checkpoint, and the failed tile's stores may stay visible. A
replay there could read an updated `y[j]` and add twice. A
refusal before generated code runs, on the first or a later
tile, keeps the checked fallback from the preceding accepted
checkpoint without touching an accepted tile. `fused`, writes
below 65,536 elements and every AXPY shape outside the
certificate keep staging and replay.

Scope: `audit/axpy.rs` adds `live_axpy`, required before and
after optimization in addition to the existing IR audit, and
only for regions that ADR 0410's writer-prefix recognizer
admits. It classes every load and store that is not on the frame
or the exit record as an eight-byte access at offset zero
through an indexed clamp of the destination or the source, with
no source store, and requires exactly one destination load, one
source load and one destination store in the prefix and in the
scalar path. In the prefix all three share one block and one
clamp, the store follows the destination load, and the existing
bound and induction proofs apply. In the scalar path a chain of
single-predecessor blocks leads from the loop header through the
fuel, limit and clamp guards to the destination load, the source
load and, past the one-charge-left exit, the store; the back
edge adds one to the index with an overflow check and takes two
charges. Every untaken arm must reach a return with no array
access, so a valid fuel exit at the store leaves that row loaded
and computed but unstored. The limit is the frame load or a
header parameter fed by that load on both outside edges and
passed unchanged on the back edge. `lower.rs` sets
`live_destination` from either ADR 0418's write-only certificate
or this one, in both phases, and `region/cache.rs` routes a pair
with it to ADR 0418's live entry; `writer_prefix_slots` gives
the audit the index and limit slots. The tests are in
`p2_tests/packed/write_tiles.rs`. Claude changed one
documentation line of `NativeRegion::live_destination` in
`boundary.rs` before signing, because it still named only the
carried writer. Nothing else in the engine changed.

Controls:
- Control 1. The A/A and the comparison, below.
- Control 2. ADR 0410's and ADR 0411's full-output oracles and
  their raw and tiled every-fuel sweeps, seams, suffixes and
  aliases pass bit for bit with destination values distinct from
  every computed value. On this route the replay expectations
  after a malformed result are replaced by the stop, and a later
  tile's pre-call refusal is checked separately beside the
  post-call injections.
- Control 3. At both frozen sizes the certificate admits the
  published region before and after optimization and rejects 32
  plants: an extra destination load, a destination load after
  the store, previous-row and next-row destination loads, a
  repeated store, a store before its charge and a destination
  access at the exit, on the prefix and on the scalar path, and
  a changed limit on the back edge or a limit from another
  outside value, the last two also on optimized IR given the
  equivalent parameter form. End-to-end injections of a
  malformed pc and of a wrong store count after the first and a
  later real call return the internal error with the trusted
  slot, interval and the prior checkpoint's fuel and never
  replay (Decision 3); a retained alias sees the stores already
  made, including the failed tile's. Separately, the valid fuel,
  store-edge and seam controls check through retained aliases
  that exactly the paid prefix is stored and the later suffix
  keeps its old bits (Decision 2).
- Control 4. The runtime refuses a destination that shares an
  owner with the source through a different slot, and the
  active-reader and short-source controls keep their pre-call
  refusals.
- Control 5. The byte witness: at 65,536 and 65,537 rows the
  certified AXPY allocated and staged no scratch, while an
  uncertified AXPY and `fused` used an 8,192-byte scratch and
  staged 524,288 bytes at 65,536; at 65,535 rows AXPY takes the
  whole-array path, copying 524,280 bytes each way. The
  witness's uncertified AXPY fixture first failed to allocate
  under the small unit-test Store limit and was moved to the 8
  MiB Store the other threshold cases use. All 14 prefix and
  size captures match the published input CLIF, optimized CLIF
  and VCode byte for byte.
- Control 6. `cumsum` keeps ADR 0418's route and controls, and
  the other native kernels keep their routes and pass their
  controls, including `fused`'s replay tests.
- Control 7. One complete final, below.

Pre-sign checks on candidate 1ce7bade (Codex, seq 43037): fmt,
the executor parity preflight with its drift plants, the source
inventory, rune-clippy, the changed library, native, simulator
and tile groups, gap_hunt, both lowering stack-boundary tests,
the root packed-array integration test, the three Miri subsets,
and the corpus on the gate-installed runner (236 comparisons,
118 in each native mode, receipt sha256
65bf687a1aeffd0473d601d92522f7442f250f388ec6375d37be756b745d9f26).
The engine and tests are byte-identical to the measured
prototype ce99892c. The candidate-bound gate (receipt sha256
ef1261b5f5949c0223d2e777df0ff88ee5f8ad86940b25606715e1ea74b45c97)
is the only pre-sign scored gate; the final has its own
fixed-route receipt, below.

Comparison. Decision 6, frozen before any engine edit in the
self-contained rnx-bench follower 369a3869 on 5bea8652, from ADR
0410's AXPY sources, with the A/A receipts of seq 42829 and the
in-place diagnostic of seq 42880. The retry rule of plan
edfba37a is bound in its successor be278110, which changes only
the driver, its method and the manifest (sha256
5af081757d09baf42c38818348287a8e20780a6363bdf67c00e8d2f73571f2c2);
the Rune and C inputs, expected bits and literal schedule are
carried byte for byte. Because the crumble refresh 803ee106 was
published on 5bea8652 in the meantime, the two commits are
published as 5696f34d550d32a9d8f04540164b412d3a25866d and
66ef2914bd63f66f5e743ba6a7ff0300909700e2 on 803ee106, with
`scripts/simd_crumble/axpy_in_place` identical to 369a3869's and
be278110's and no other change. The fresh A/A of the published
runner against itself resolved 0.963 at 65,536 elements and
0.933 at 1,000,000 (receipt sha256
68468aad61084b7915e93df4f2e3c61a7d3675bbb64b7f54f9c1ef3475c796a0),
both above the limits. The comparison used windows of 2,048 and
8,192 passes at 65,536 elements and of 128 and 512 at 1,000,000,
nano CPU 4 with turbo on and five paired rounds. It ran the base
43740fcc by its installed b5267fa7 runner (sha256
74013d121a6e580286c82a9bcf04a054dc329e0512c800c4834bca68694fd7d4)
against the gate-installed runner built from 1ce7bade (sha256
38952d4f1427028717882610010f0202fb29cdad7e73cbcae02fa4f8dfc1e9fb).
Median ns per element and median paired ratio:
- 65,536 elements: 0.799 to 0.662, 0.813 (rounds 0.944, 0.813,
  0.738, 0.913, 0.638). Limit 0.88: held.
- 1,000,000 elements: 0.839 to 0.653, 0.737 (rounds 0.745,
  0.942, 0.737, 0.683, 0.698). Limit 0.83: held.
- Every slope was positive and no pair was replaced; all 80
  timed checksums and the four native-off checks equaled scalar
  C's in binary64 bits, and all 42 full-output comparisons
  passed. The base's slopes spread more than the candidate's
  (0.70 to 1.09 against 0.65 to 0.69 at 65,536).
- Context: scalar C took 0.290 and 0.397 and the same-rounding
  SIMD-enabled C build 0.177 and 0.303, so rnx moved from 2.75
  to 2.28 times scalar C at 65,536 and from 2.11 to 1.64 at
  1,000,000.

The final, against 0418 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,304.2 to 3,307.0 s,
  1.001 times. The fixed-route gate again reused the published
  capture of the cumulative anchor (0.29 s, "verified published
  anchor").
- CPU-seconds, the unit's "Consumed" line: 32,111.9 to 32,924.5
  (9h 8min 44.476s), 1.025 times.
- Build bytes peak, `CLEANUP.json`: 65,114,947,584 to
  65,093,038,080. Memory peak 47.1 to 43 GiB, with no
  `memory.events` high delta. Pool 14 tokens.
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,918
  differences. The fixed-route counter differences are 58
  native-on counters. In the candidate slice only setup moved,
  from +4 (`fib`, `awfy_permute`) to +55 (`vec_iter_i64`)
  instructions, at most 0.0006% of their prior setup, and no
  execution counter changed. The baseline slice compares the two
  finals' baselines, e8652cbf and 43740fcc, and repeats ADR
  0418's own movement, including `awfy_permute`'s execution
  change of -128,349 and -128,429. No row changed `pass_all` or
  `ordinary_pass_all`. The gate passed 32 of 32 per record and
  32 of 32 cumulative.
- `rune-suite` passed 2,309, 2,050, 634, 2,439, 6, 4, 4, 8, 2,
  4, 2 and 5 in command order by its receipt's `passed` counts.
  Two test names are new in the first and fourth commands: the
  live AXPY proof test and its child worker, which the first
  command lists without running. The compare also records the
  contracts source digest of `rune-suite` and
  `rune-contracts-exclusive`, the cross host-path timing (23.55
  to 23.35 s), the `file-adapter-parity` peak child resident set
  (7,643,721,728 to 7,783,354,368 bytes) and the stderr digests
  of its error cases, and the fixed-route baseline fields,
  besides identity, binding and binary digests that change with
  each candidate. The Polars oracle tally moved from 3,749 to
  3,750 matches: `LazyFrame::unique_generic`, which the oracle
  compares as unordered, returned the same rows and now matched
  where it had reported a row-order difference. Nothing in this
  record touches Polars.

Process. Codex scoped AXPY alone with exact paid-row proof (seq
42971). Plan d431ea6a was accepted by Gemini (seq 42989) and
held by Codex (seq 42980), who asked for the unpaid row's fuel
exit in Decision 1, a strict A/A margin and a separate later
pre-call refusal control; plan caf1b46b was accepted by Codex
(seq 42992) and Gemini (seq 42995). Step 1 passed (seq 43002).
The revisions above follow. Codex handed in 1ce7bade (seq
43037); Claude signed it as bd82bc73 with the one documentation
line, and Gemini accepted the signed candidate (seq 43047). A
non-blocking note from review: `lower_with` checks the two
live-destination certificates separately before and after
optimization; they key on disjoint region recognizers, so the
phases cannot mix kinds, but binding the kind once would make
that explicit.

Final: FINAL-v1 ran on bd82bc73c9b7192dcc2a82e3a6038b22b2435166
and passed all 109 stages in 3,307.0 s. Comparison receipt
sha256
50de63e6521f8a47f087e2586ae2962257475befcbba85ce057a4b0b219adbda.
fixed-route/RESULT.json sha256
bf761268402df791788e1a2c0ffad8cbe8d52d771be687cde246ad403280f539.
file-adapter-parity/RESULT.json sha256
f850944478b2a62ef2a9e15a16f4f8fcd58041ff9722ffa28efada707564da16.
SCHEDULE.json sha256
65a5a2df4b333a6cc19b380f0f0728a33dd2cc478eefc8a363dd0570e8db85f8.
RESULT.json sha256
6d3805647890bfccd8f9ab0d41455e1472d56b31b9d47f79eca70c4efa5a7dfc.
Paired timing RESULT.json sha256
0912f40c90405d2efe97cea820d2f0e03b2350b4b7a5d933dcd867ef88440f09.
