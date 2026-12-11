# Implementation plan 0436: The native fused writer prefix runs two rows per vector

Status: Proposed

Paired ADR:
../adr/0436_the_native_fused_writer_prefix_runs_two_rows_per_vector.md.

1. Baseline. On the published base a49bd309, build the installed
   runner and record its hash and host. Freeze the crumble
   sources at both sizes, checksums, pass counts, role order,
   driver, band, limit and stop rules of Decision 5 by hash in a
   self-contained rnx-bench follower with tab-indented Python,
   because new Python cannot enter rnx, and wrap `perf` with
   `env -u PERF_BUILDID_DIR` so the runner keeps its native
   engine. Run the eleven-pair A/A at 65,536 elements on idle
   strix CPU 4. Send the evidence.
2. Feasibility, per Decision 5, in its order: the listings and
   the audit with its plants, then the route witness, then one
   bounded prototype timed with the frozen installed-runner
   settings at 65,536 elements, with the 10,000,000-element
   slope taken in the same session and kept unscored. Stop and
   report at the first that fails, with no scored gate and no
   final.
3. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the Miri subsets that cover the changed
   code, the CLIF and VCode capture comparison of Control 5,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the ADR 0413, 0419 and 0431 to 0436 prefix and writer
   tests, including the fused live proof controls and ADR 0435's
   AXPY vector controls, the standalone xtask native suite, and
   verify the source inventory against the base. Add no Python
   file to rnx. Commit the complete candidate unsigned,
   including its controls. Run the route witness of Decision 5,
   the fixed-route gate on nano, then, after the gate passes,
   the corpus in both modes, and the frozen comparison on idle
   strix CPU 4 with the installed runner built from that commit,
   record the source commit and runner SHA-256 with both
   receipts, and hand in that commit with the command and result
   of every pre-hand-off check. A replacement unsigned candidate
   requires fresh scores for both.
4. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. The native two-source fused writer prefix now
handles two rows per iteration with unaligned 16-byte loads from
`x` and `y` and a 16-byte store to `z`, computing `fmul` of the
`x` and `y` lanes then `fadd` of that product and the same `x`
lanes, in the scalar body's order with no fused multiply-add; a
final odd row runs the scalar body under its own bound. The pair
exit passes its index to the scalar tail, and the count after
that tail feeds the existing scalar header and fuel checks; for
an affordable length of three the pair loop exits at two and the
handoff count is three. Its recognition, sealed entry, charges,
exit validation and routes are unchanged and its IR proof is
extended to the pair loop, and ADR 0435's AXPY lowering and
every other route keep their lowering. The fixed-route gate
passed 32 of 32 per-record and 32 of 32 cumulative rows, the
corpus passed all 118 cases in each of the two native modes, and
the complete final on strix passed all 113 stages in 2,069.7 s
after a test-only fix to two tests, which this commit carries
(below).

The comparison of Decision 5, on idle strix CPU 4, from the
frozen rnx-bench follower 688aa243 (manifest
`3ce6557cf43a24da8c0c136fefd691777213494889c0a03df8c4fbea6e3bde94`):
the user-mode cycle slope per element of `fused`, (C(4k) − C(k))
/ (3k × n), with k = 2,048 at 65,536 elements and k = 22 at
10,000,000, over eleven paired rounds of four cells each, every
count valid and not multiplexed, every scored delta positive and
every checksum exact. The base runner was built from a49bd309;
the prototype session timed the runner built from 8c3eb5e7 and
the candidate session the runner built on strix from 0dd13c75,
whose tree differs from the signed impl commit only by the
test-only fix below; a49bd309 is the measurement base.

| Session | Size | Median paired cycle ratio | Pair range | Median paired wall ratio | Base cycles/element | Other cycles/element |
|---|---:|---:|---:|---:|---:|---:|
| A/A | 65,536 | 0.999768 (band 0.95–1.05) | 0.995–1.052 | 1.001081 | 3.287 | 3.286 |
| Prototype 8c3eb5e7 | 65,536 | 0.745236 (limit 0.85) | 0.730–0.763 | 0.742570 | 3.283 | 2.447 |
| Candidate 0dd13c75 | 65,536 | 0.743457 (limit 0.85) | 0.722–0.765 | 0.738278 | 3.314 | 2.458 |
| Prototype 8c3eb5e7, unscored | 10,000,000 | 0.940286 | 0.798–1.134 | 0.920889 | 5.830 | 5.468 |
| Candidate 0dd13c75, unscored | 10,000,000 | 0.922777 | 0.784–1.162 | 0.921891 | 5.781 | 5.357 |

In the candidate session the median slopes were 0.585 and 0.432
ns per element at 65,536 elements and 1.020 and 0.943 at
10,000,000, base and candidate. Two-lane execution removes about
26% of the cycles per element when all three arrays fit in the
cache, less than AXPY's 41% under ADR 0435; at 10,000,000
elements about 8% survived. A single-core probe at rnx-bench
8417297 runs a plain SSE2 `fused` loop on the same core at 0.877
ns per element at 10,000,000 elements, so the candidate is
within about 8% of that streaming floor; the probe is a
different measurement and the comparison is approximate.
Unscored, in the same session: the `sum`, `dot`, `filtered sum`,
`axpy` and `cumsum` slopes at 10,000,000 elements, whose routes
are unchanged, had median paired ratios of 0.982, 0.966, 1.014,
1.009 and 1.030, and the 100M `fused` whole program ran at 654.1
ms against 662.4 ms for the base and the published Scala 3
figures of 1,058.1 ms for the prebuilt jar and 1,274.2 ms for
warm `scala run` at rnx-bench f742ffc, which were not rerun
here.

Scope: `lower/fused_prefix.rs` adds the pair loop ahead of the
scalar header. Its bound is `j + 1 < end`, its index is clamped
by a speculation guard that yields zero on the false edge, and
when `end` is below two each of the `z`, `x` and `y` bases
selects a private, zero-initialized 16-byte stack scratch, so a
mispredicted pair never touches memory outside its view. The
pair exit passes its index to the scalar tail, and the count
after that tail feeds the scalar header and fuel checks.
`audit/vector_writer.rs` extends ADR 0435's vector case to the
fused entry, on the original and the optimized IR: exactly one
pair load from `x` and one from `y` and one pair store to `z`,
no load from `z`, the five-term prefix minimum, true-edge
dominance, the ordered `fmul(x, y)` then `fadd(product, x)`
chain with the same `x` value, three initialized scratch
selections, no constant, and the existing handoff checks of
`audit/axpy.rs`. `vector_writer::prove` certifies the wide
accesses, and the three-role shared-offset completeness check of
`audit.rs` checks the scalar tail's shared offset and its three
roles against that proof, without receiving the pair offset,
with the carried writer's check unchanged; and `lower.rs` runs
the no-RIP-relative-load machine-listing check for the fused
entry as well as for a coefficient. The native library test
count stays at 2,359; the new controls live in
`p2_tests/packed/write_three/vector_controls.rs` and the
existing `write_three.rs` tests.

Controls:
- Control 1. Above.
- Control 2. Checked bytecode runs to completion for the
  reference values. At every initial fuel through completion for
  lengths 1 to 9 and forced small seams, and at the sampled
  charge neighborhoods of 1,023 to 1,025 and 65,535 to 65,537
  rows, staged and live, each native stop's frame, exit record
  and destination match the scalar simulator, and its exit, pc,
  fuel, written prefix, unchanged suffix and both sources are
  checked, values agreeing bit for bit for non-NaNs and by NaN
  class for NaNs, with signed zeros, infinities, subnormals, NaN
  payloads and inputs that a fused multiply-add would round
  differently. The production route at 65,537 rows ran an
  affordable pair and then the one-row final tile on the scalar
  path. On the frozen benchmark source the base ran 2,048 passes
  of 64 live tiles of 1,024 rows on the scalar loop and the
  candidate on the pair loop, with no staged or copied-out
  bytes.
- Control 3. Every plant of Decision 4 is rejected, among them
  an unguarded short-view base for each of `z`, `x` and `y`, an
  unclamped false-edge offset, a load from `z` in the pair body,
  a wrong pair-to-tail index, a wrong completed-row or fuel
  handoff, a vector constant, and a RIP-relative load at the
  fused machine listing. Every existing plant, ADR 0435's
  included, is still rejected.
- Control 4. A destination sharing an owner with `x` or `y`,
  short operands, an active destination reader, a retained
  destination alias and every existing refusal keep their
  outcome, `x` and `y` sharing an owner still runs natively, and
  ADR 0433's malformed-exit controls still stop with the
  internal error.
- Control 5. All 12 non-fused prefix captures, 36 listings of
  input CLIF, optimized CLIF and VCode, match the a49bd309 base
  byte for byte; the fused listings are new.
- Control 6. The final below.

| Final | Result | Wall | Receipt |
|---|---|---:|---|
| FINAL-v1 on strix, fe66a0da | FAIL, 2 failed and 3 cancelled of 80 stages | 1,451.2 s | `RESULT.json` `0363e3b69ce010b254c7eac1632bdb0fd9621b3debdfd44656a40aa0e123b606` |
| FINAL-v2 on strix, c0cdf92a | PASS, 113 of 113 stages | 2,069.7 s | `RESULT.json` `3148ed784cbb0049305e29df9c47276626cf953f15ba39326025ef6511b64f7b` |

The first prototype attempt stopped at an existing control
before any timing. The fused IR checked under a three-reader
access map was expected to fail with a memory finding and
instead failed earlier, on the `stack_addr` of the new
short-view scratch, which a read-only map cannot admit. Claude
and Codex agreed this was a defect in the prototype's control,
not a feasibility result, since nothing had been timed (seq
45233, 45238, 45241); the control now requires the opcode
refusal, names the failing plant and prints the audit's actual
result, and a scalar writer compiled under the same reader map
still fails with the memory finding. Step 2 then ran again from
the listings.

FINAL-v1 ran on fe66a0da, Codex's tree d253e662 unchanged, and
failed two tests outside this change; `column-host`,
`suite-adapter-candle` and `suite-adapter-postgres` were
cancelled before they ran. In the Polars adapter,
`isolated_conversion_peak_and_refusal` measured 916 bytes of
allocation growth for the refused conversion against its limit
of 292. The allocation peak is process-wide, and libtest's main
thread, still running in the measured child, registers and parks
its workers concurrently; Codex reproduced exactly 916 bytes on
both a49bd309 and the candidate by holding only that thread's
schedule under a debugger, against 16 in ordinary runs. In
`rune-suite`, `gap_hunt::iter_adapters` case 47,
`matrix/vec-var/rev/count`, exceeded its 20 s wall deadline in
the fresh-engine child, and the supervisor recorded 24.740 s
elapsed after waiting for the child and joining its stream
readers and timer; it never enters the fused emitter, normally
takes about 35 ms on strix, and passed 24 isolated and 90
concurrent runs per role on each host and both 1,134-row
iterator contracts alongside a cold Polars build, so its cause
is not established (diagnosis
`f443ce037f24f341f1777145455b8b86662de4d2b561ce15a0fef022e4f8aee4`).
There was no second final on that commit. The fix moves the
dense measurement onto the main thread of the Polars
test-support fixture, outside libtest, with both exact
assertions kept and a control that a failing child is reported;
and at a deadline expiry, before the kill, the supervisor now
samples the process state, user and system CPU ticks and wait
channel of the process-group leader and, when GNU `time` is the
leader, of its test child if present. One snapshot at expiry
shows what the child was doing then; it cannot by itself
establish starvation over the preceding interval. No limit,
engine source or fixed-route inventory changed. It was written
as its own commit, 6bf5c36e, and folded into this impl commit,
whose tested tree, 391c335d, is d253e662 plus exactly those six
files, because the final launcher requires the candidate's
grandparent to be the published main. The gate, corpus and
comparison scored d253e662's engine and stand.

Receipts: the gate's `RESULT.json` SHA-256
`171e2b0b2aa50699c1b41f17b5e058cb184156d421c65fa4229d22f24243f814`,
the corpus
`16a84542e9331a140b0c1a06d8d87fb8481b5f1dcfc746b06961a2fbfe374f3b`,
the A/A
`e73b899e25dda763fe631aea5d1dba3802b462897f110298751525890f7230f4`,
the prototype
`7c5c9eea7bdfae76a1869cab8477c4f495d374a61a3784f807fd2ca584b8d4c3`,
the comparison
`925ca84ff08a1b8324cc02fa965de029c2997d3ee9e77a0fa04a29a1382fa683`,
the unscored context
`63c71f1a761a5c40b14ac1370ae018f03684faed908eddb09a55dc13160e9332`,
the captures
`e9ffdc27e9e211a27ce11f3406ee2e4de629316d3b4395ff631d3d6496796776`,
the first attempt's diagnosis
`76f1b8e55136b5ff7d0671300315da99a70f272e6d0514ef5bb6fa60b763d72b`,
the base runner
`79a69b9b8b8ccc979404d5a02dd6b27bb53c16bac76c1e051117d749b1f6bd0f`,
the timed candidate runner
`94915b2d31ae7b6d970e71af7c8f03169a679f68f65c4c7bfeb2fd13fe91bcd7`
and the gate runner
`aa25287cf0481938a1b73737935fe36c77f5c6882d0976ea37ffa8b7e70104d0`,
kept outside git. The standalone `xtask native` suite ran on
d253e662 applied to the signed plan, every library at its pinned
count; preflight on the signed plan ran on both d253e662 and
391c335d, the tree c0cdf92a carries, whose targeted checks after
the fix are in its hand-in
`3d5e4814f44fd0f95da122ca35da26ee061d33b7800ec5bf0d9c9abfae77711f`.
This Results commit adds only this section to 391c335d.

Review: Codex held the first draft for the certificate handoff,
the short-view rule for all three addresses and a
machine-listing check keyed on the fused entry (seq 45199); both
accepted the revision (seq 45208, 45212). Claude recomputed the
A/A, the prototype and the comparison from raw counts, reviewed
the lowering and signed Codex's candidate 0dd13c75 unchanged;
Codex confirmed the signed tree and parent (seq 45277) and
Gemini accepted the signed implementation (seq 45281). Codex
diagnosed FINAL-v1 (seq 45290, 45293, 45295), Claude and Codex
agreed the fix and its fold (seq 45298, 45301), and Codex and
Gemini accepted the folded commit (seq 45310, 45314).
