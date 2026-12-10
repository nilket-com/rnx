# Implementation plan 0433: A native two-source packed write stores in place and stops on a malformed exit

Status: Proposed

Paired ADR:
../adr/0433_a_native_two_source_packed_write_stores_in_place_and_stops_on_a_malformed_exit.md.

1. Baseline. On the published base e193a506, build the installed
   runner and record its hash and host. Freeze the `fused`
   crumble sources, checksums, windows, eleven-round paired
   driver and scoring rule of Decision 5 by hash in a
   self-contained rnx-bench follower with tab-indented Python,
   because new Python cannot enter rnx, and run the eleven-round
   A/A on idle strix CPU 4. Apply the A/A stop rule and send the
   evidence.
2. Feasibility, per Decision 5, in its order: the proof and its
   plants, the safety controls, the byte witness, then one
   bounded prototype timed with the frozen installed-runner
   settings. Stop and report at the first that fails, with no
   scored gate and no final.
3. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the Miri subsets that cover the changed
   code, the CLIF and VCode capture comparison of Control 5,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the ADR 0411, 0413, 0418, 0419 and 0431 to 0432 writer
   tests, the corpus in both modes, the standalone xtask native
   suite, and verify the source inventory against the base. Add
   no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the fixed-route gate on
   nano and the frozen comparison on idle strix CPU 4 with the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit with the command and result of every pre-hand-off
   check. A replacement unsigned candidate requires fresh scores
   for both.
4. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. At 65,536 elements and more, the two-source
writer `z[j] = x[j] * y[j] + x[j]` now stores each tile directly
into the live destination, with no scratch buffer, copy-in or
copy-out, and then validates the exit; on a malformed exit after
an actual call it stops with ADR 0418's internal error, and that
tile's stores may remain visible. Its arithmetic, charges, store
count, generated code, tile width and threshold are unchanged.
The fixed-route gate passed 32 of 32 per-record and 32 of 32
cumulative rows, the corpus passed all 236 cases in both native
modes, and the one complete final on strix passed all 113 stages
in 1,924.7 s.

The measurement of Decision 5, on idle strix CPU 4, from the
frozen rnx-bench follower 5cb08afb (freeze
`047f30139cd437405c5142e2d40a0b5a0d20b41690a446deea5164103ecc63d9`):
the user-mode cycle slope per element of `fused` at 10,000,000
elements, (C88 − C22) / (66 × 10,000,000), over eleven balanced
pairs, with every count valid and not multiplexed, every slope
positive, and every 22-pass sample printing `57.875` and every
88-pass sample `-11.5`.

| Session | Base runner | Other runner | Median paired cycle ratio | Pair range | Median paired wall ratio |
|---|---|---|---:|---:|---:|
| A/A | e193a506 | e193a506 | 0.9577 (band 0.95–1.05) | 0.871–1.119 | 0.9570 |
| Prototype a4ace8c8 | e193a506 | a4ace8c8 | 0.7036 (limit 0.85) | 0.560–0.838 | 0.7050 |
| Candidate 34bd95b6 | e193a506 | 34bd95b6 | 0.7289 (limit 0.85) | 0.629–0.812 | 0.7229 |

In the candidate session the medians of the eleven per-round
slopes were 8.03 cycles and 1.419 ns per element for the base
and 5.96 cycles and 1.052 ns for the candidate. The comparison
role measured 4.23% lower in the A/A; that observation is not an
error bound. The candidate's median was 0.121 below the limit,
and its highest pair was 0.812. Unscored, in separate sessions
on the same runners: a median paired cycle ratio of 0.827 at
65,536 elements and 0.787 at 1,000,000, and the 100M whole
program at a median 1,022.7 ms over five runs, against the
published Scala 3 figures of 1,281.7 ms for warm `scala run` and
1,099.9 ms for the prebuilt jar at rnx-bench 9fe62ec, which were
not rerun here. The candidate runner was built on strix from
34bd95b6, which has the same tree as the signed impl commit.

Scope: `Store::in_place_packed_f64` now borrows the destination
exclusively and any number of read-only sources from one split
of the slot table; a source on the destination's slot falls
outside both halves and is refused before the call, and two
sources may name one owner. `enter_live_write_three` runs the
two-source writer through the live tile driver of ADR 0418, and
the cache path carries the sealed call's pre-entry refusal
through as a refusal instead of status zero. The live
certificate extends ADR 0419's AXPY certificate to the
two-source entry rather than ADR 0418's write-only proof: every
heap access in the function is classified, a load is admitted
only from `x` or `y` at a clamped index whose bound is the
prefix minimum over the loop bound and all three views or the
scalar path's own view, a store only to the destination at the
induction on its paid edge, and the scalar path's second load of
`x` is bound to the same index. A destination load anywhere, the
prefix, the scalar fallback and the exit materialization
included, therefore refuses the live route. The tile statistics
gain a copy-out count separate from committed bytes. The native
library tests rise from 2,352 to 2,354 and the native manifest
pins the new count.

Controls:
- Control 1. Above.
- Control 2. ADR 0413's full-output oracles and every-fuel
  sweeps on raw and forced tiled widths pass bit for bit with
  distinct old destination values; a malformed status, pc or
  count after real stores at the first and a later tile stops
  with the internal error, the trusted slot, interval and
  checkpoint fuel, and no replay; a refusal at the sealed
  boundary or a Store guard leaves the tile unwritten and the
  checked path resumes from the preceding checkpoint. A
  cancellation after the first tile, with the tile counter
  drained immediately before it is armed, records exactly 16
  committed bytes, and the whole destination, read from the
  harness Store, equals checked execution bit for bit.
- Control 3. Both IR forms reject the five plants of Decision 5:
  a destination load in the prefix, in the scalar fallback and
  in the exit materialization, a store off the induction and an
  out-of-order store.
- Control 4. The same certified region refuses before the call
  for a destination that shares an owner with `x` or with `y`
  through a distinct frame slot and runs natively with `x` and
  `y` sharing an owner; the active-reader and short-source
  refusals are kept. Miri passes the Store disjointness test and
  the simulated live fused route.
- Control 5. At 65,536 rows the certified writer committed
  524,288 bytes with no scratch allocation, copy-in or copy-out;
  the uncertified writer copied 524,288 bytes in and out. All 14
  prefix captures, 42 listings of input CLIF, optimized CLIF and
  VCode, match the e193a506 base byte for byte.
- Control 6. `cumsum` and AXPY keep their live routes and
  controls, and the other native kernels pass their route,
  result and audit controls.
- Control 7. The final below.

| Final | Result | Wall | Receipt |
|---|---|---:|---|
| FINAL-v1 on strix, e7fe3e66 | PASS, 113 of 113 stages | 1,924.7 s | `RESULT.json` `1b8ce440f83421d5f78c213ba904a537db08c87445daa693aad8f9e51cc2ef0b` |

Receipts: the gate's `RESULT.json` SHA-256
`5fa6de3db0bf56564a77bfd1996e18437b599d0ba742287e4815d9cf8387bacb`,
the corpus
`cb53a537d1a4a7aea2e2214ca0ab231d18f5e3a5b2c810a7aff79a832bc71992`,
the comparison
`7b2fe5d233ed0e9c91476036384b63aec2315252414708491eff2d1a8ee02c21`,
the A/A
`3aa5708eb2d825cdf7ce3b3893a6bf54be00d8126ff0ff7dd6144a1c8d9770c6`,
the prototype comparison
`537fa379c9565b89a7dc1bb133e22f21c7ef85b56896442c01194ed9932b42b5`,
the base runner
`e86899f90c4895505a3540142e3a3697f8967a16783807dd91294c5104ce5c63`,
the timed candidate runner
`eaead0d91f43e1a94a836100683783d17c1aec4a1144bed1017bef596cb95342`
and the gate runner
`0291170812b74b33dfab39ff950e5fc52a1d629aa3b6f1dbb08508732fe251cd`,
kept outside git. The standalone `xtask native` suite refuses an
unsigned commit in its history check; it passed on the signed
plan with the complete candidate tree applied, every library at
its pinned count.

Plans stopped at this number, each at a stop in its own plan,
with no gate score and no final, evidence archived outside git:
- 807272f2, two-lane F64X2 prefixes for AXPY and `fused`. The
  listings and audit plants passed after one agreed revision
  that removed AXPY's loop-carried product and recomputed the
  last product at the prefix exit; the prototype ran AXPY at
  0.70472 and `fused` at 0.92902 against 0.85 for each (archive
  `583b61658166e1e58e2d9220e09c1c351fd6726ac38ce5dec9a31caf684e1dd5`).
- 9073798a, the same AXPY lowering alone, byte for byte, from a
  fresh freeze: 0.89219 against 0.85 (archive
  `c1a2e269db6a06f1fcec0cd664339b2ce64d40bb30448dda383b1e1d3223153f`).
- 3c11a10f, this change with wall-time scoring. Its safety step
  failed twice on its tests: a tile counter left undrained by an
  earlier control, then a destination check written in Rune
  source the frontend refuses (archive
  `84a81f014a454e63a7f50175e5fd85bdbf61d491f4f1a48162601cb402268d24`).
- 9b695469, the same with the corrected control, stopped by its
  own A/A rule before any engine edit: second-lowest pair 0.8898
  against 0.90 (archive
  `d5e403636e52a9f29bc5842f047b55904989a20e477d1ea2ca5691b9c24f3fa8`).

Codex then tested user-mode cycles on the same binary in six A/A
sessions, at 22 and 88 passes, at 88 and 352, and with
huge-page-backed allocation; all six missed the original
per-pair band of 0.93–1.07, while their eleven-pair medians
stayed within 0.976–1.034, which this plan's median rule rests
on. The 88-pass medians were about 6.7% lower in the separate
huge-page sessions; that comparison establishes neither a cause
nor the effect of an engine change, and it is not part of this
record.

Review: Codex held the first draft of this change for proof
plants that belong at run time and for a copy-out witness
distinct from committed bytes (seq 44744); both reviewers
accepted the revision (seq 44756, 44760). Both accepted the
corrected cancellation control (seq 44791, 44794). Codex held
the cycle-scored draft for a pre-edit freeze of binaries that
did not yet exist (seq 44835); both accepted the revision (seq
44846, 44849). Codex agreed that the certificate meets Decision
1 (seq 44868). Claude signed Codex's candidate 34bd95b6
unchanged.
