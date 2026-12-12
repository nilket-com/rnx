# Implementation plan 0442: The native writer pair loops fall through to the body and exit on an even bound

Status: Proposed

Paired ADR:
../adr/0442_the_native_writer_pair_loops_fall_through_to_the_body_and_exit_on_an_even_bound.md.

1. Baseline. On the published base c6df33d0, build the installed
   runner and record its hash and host. Freeze, by hash, in a
   self-contained rnx-bench follower with tab-indented Python
   (the 0441 follower and the calibration's balanced launcher
   may be reused only where they match), the fused, AXPY and
   `cumsum` writer programs at the sizes of Decision 6, with
   checksums, pass counts, per-process time limit, native
   warmups, checksum reads that cover every pass window, role
   order, driver, band, limits and stop rules, because new
   Python cannot enter rnx, and wrap `perf` with `env -u
   PERF_BUILDID_DIR` so the runner keeps its native engine. Run
   the three 24-round A/A sessions at 65,536 in the balanced
   design on idle strix CPU 4. Send the evidence.
2. Design note before any engine edit: the lowering, audits and
   machine-listing checks that change; the mechanism and how it
   meets Decision 3, with the no-wrap and handoff argument, the
   64-bit type checks on the even bound and the row, and an
   explicit check of the fall-through edge mirroring the
   existing taken-bound check; the instruction counts of Control
   2 on c6df33d0 for the two benchmark programs and the four
   `axpy_regions` fixtures; which captures and pinned functions
   are expected to change. Send it for review.
3. The controls of Controls 3, 4 and 6, with expected outcomes
   taken from c6df33d0 and frozen before the lowering changes,
   and the planted mutations of Decision 4 each shown to be
   rejected on c6df33d0 where the rule already exists. Send them
   for review.
4. Feasibility: the controls on a prototype, including the
   instruction counts of Control 2 and the guard checks and
   planted mutations of Control 4, then one bounded prototype
   timed with the frozen installed-runner settings, with the
   unscored rows in the same session. Stop and report at the
   first that fails, with no scored gate and no final.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the Miri subsets that cover the changed
   code, the capture comparison of Control 5, the listing counts
   and route witnesses of Control 2, preflight on the signed
   plan with the candidate changes in the worktree, the targeted
   packed_array root integration test, the ADR 0405, 0406, 0408,
   0410, 0411, 0413 to 0419, 0431 to 0436, 0438, 0440 and 0441
   prefix, writer, tile and reduction tests, the ADR 0439
   registration documentation tests, the standalone xtask native
   suite, and verify the source inventory against the base. Add
   no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the fixed-route gate on
   nano, then, after the gate passes, the corpus in both modes,
   and the frozen comparison on idle strix CPU 4 with the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit with the command and result of every pre-hand-off
   check. A replacement unsigned candidate requires fresh
   scores.
6. Review, signing, one complete final on strix, Results.


## Results

Outcome: accepted. The pair loops of the AXPY and two-source
fused writer prefixes now fall through from the header to the
body and leave on an even bound. At entry the loop computes
even_end = end & −2 in I64 once, outside the loop, and the
header exits to the scalar bridge on unsigned even_end ≤ row.
The same comparison selects the pair index through the
speculation guard, zero on the exit side and the row otherwise,
so the guarded bases, the selected index and the scalar
continuation under the original end are as Decision 3 states.
The lowering changed in `lower/writer_prefix.rs` and
`lower/fused_prefix.rs`, and `lower/pair_hoist.rs` now also
scans the header and admits the mask's `band`, still moving only
pure values whose operands dominate the entry terminator. The
tiles, routes, charges, ABIs and every other prefix are
unchanged.

In both benchmark programs and the four `axpy_regions` fixtures,
every successful pair now executes 13 instructions: 2 in the
header, 9 in the body and 2 in the latch, with no stack reload.

| Program or fixture | c6df33d0 header + body + latch | Reloads | Candidate header + body + latch | Reloads |
|---|---:|---:|---:|---:|
| fused, 65,536, both windows | 3 + 15 + 2 = 20 | 6 | 2 + 9 + 2 = 13 | 0 |
| AXPY, 65,536, both windows | 3 + 10 + 2 = 15 | 1 | 2 + 9 + 2 = 13 | 0 |
| `axpy_regions` literal 0.5 | 3 + 10 + 2 = 15 | 1 | 2 + 9 + 2 = 13 | 0 |
| `axpy_regions` literal +0 | 3 + 9 + 2 = 14 | 0 | 2 + 9 + 2 = 13 | 0 |
| `axpy_regions` literal −0 | 3 + 10 + 2 = 15 | 1 | 2 + 9 + 2 = 13 | 0 |
| `axpy_regions` entry coefficient | 3 + 13 + 2 = 18 | 2 | 2 + 9 + 2 = 13 | 0 |

The frozen comparison ran on idle strix CPU 4: user-mode cycles
per element from the slope between 2,048 and 8,192 passes at
65,536 elements, 128 and 512 at 1,048,576, and 4 and 16 at
100,000,000. It used the balanced design of ADR 0441: 24 rounds
per program and size in adjacent role-reversed pairs, each cell
the median of three processes. Both roles ran with native code
on: the installed runner built from c6df33d0 (092d692e) and the
one built from the candidate (b1b3ed8c).

| Program and size | Base cycles per element | Candidate cycles per element | Median candidate-over-base ratio | Range | Limit |
|---|---:|---:|---:|---:|---:|
| fused, 65,536 | 1.790 | 1.188 | 0.663 | 0.625–0.694 | 0.80 |
| AXPY, 65,536 | 1.233 | 1.135 | 0.919 | 0.899–0.965 | 0.95 |
| `cumsum`, 65,536 | 2.026 | 2.026 | 1.000 | 0.988–1.013 | 1.02 |
| fused, 1,048,576, unscored | 2.590 | 2.323 | 0.895 | 0.834–0.907 | — |
| AXPY, 1,048,576, unscored | 1.517 | 1.439 | 0.950 | 0.872–0.959 | — |
| fused, 100,000,000, unscored | 4.813 | 4.576 | 0.950 | 0.947–0.953 | — |
| AXPY, 100,000,000, unscored | 3.798 | 3.810 | 1.004 | 0.997–1.006 | — |

The limits score the median. One of the 24 AXPY rounds at
65,536, 0.965, lay above 0.95. Every fused and `cumsum` round
lay under its limit. For the seven rows above, median wall-time
ratios agreed within 0.003. The 100,000,000 rows remain
descriptive under ADR 0441's qualification. At that size the
AXPY loop did not get faster with two fewer instructions per
pair, which suggests it is now bound by memory there.

Feasibility, in the impl plan's order, before the candidate:
- The comparison was frozen by hash in an rnx-bench follower
  (fad45c0e, manifest abb50b56) on the runner rebuilt from
  c6df33d0 (092d692e). The three 24-round A/A medians were
  1.0017 for fused, 1.0002 for AXPY and 0.9999 for `cumsum`,
  inside 0.98 to 1.02.
- The design note recounted the c6df33d0 listings with the same
  frozen programs by hash. Both windows of each program had the
  same VCode, and an untimed observer saw four live 16,384-row
  calls per pass with no staging.
- The controls were frozen on the base before the lowering
  changed: 722 pair rows (`pairs.tsv`, 5830bb1a) with the 303
  forced and 267 default rows of ADR 0441 unchanged, and the
  planted mutations that apply to the old form, rejected on both
  IR forms of all five shapes.
- The prototype (6fd5d3d0) counted 13 instructions per pair with
  no reload on every program and fixture, passed every frozen
  row and plant, and, in one fresh session, measured 0.657 for
  fused, 0.920 for AXPY and 1.000 for `cumsum`.

The gate, on nano: all 32 per-record rows had the same
whole-program counts at both sizes as c6df33d0. Within them,
native-off T dispatch rose from 689,315 to 689,339 for all eight
kernels at both sizes, and native-on T setup rose by 24, because
the candidate runner has two more relative relocations (26,943
against 26,941) and its loader executes 24 more instructions
(658,729 against 658,705). Every row passed, and all 32
cumulative rows passed against the refreshed anchor e7c26b09. No
pinned function changed (`SOURCE-INVENTORY.json`,
`PAIR-CHECK.log`). The corpus passed all 118 cases with native
code off and all 118 with it on.

Controls:
- Control 1. Above.
- Control 2. The counts above, from the emitted listings,
  cross-checked against the decoded machine loop of each
  benchmark window. One compiled loop per fixture serves both
  routes: each of the four fixtures took 4 live calls and 64
  staged calls with the same listing. A separate untimed
  observer, not built into the timed binaries, saw both
  benchmark windows take four 16,384-row live calls at 65,536
  elements with no staged or copied bytes. The coefficient
  tests, including a runtime zero from a frame slot and a
  literal other than 0.5, kept their outcomes.
- Control 3. All 722 pair rows, 361 for each writer, match the
  frozen base. For each writer: lengths 0 through 9 and 65,535,
  65,536, 65,537 and 81,921 rows on default dispatch; offsets −5
  through +5 around the first, middle and last interior seams of
  81,921 rows at both widths; every fuel value from zero to 2n +
  2 for lengths 1 through 9; and, at 81,919 rows, which has an
  odd last tile with full pairs, every fuel value within two
  charges of the first, middle and last pairs and the scalar
  handoff of the first, middle and last tiles. A zero length
  refuses with Store before any call. The 303 forced and 267
  default rows of ADR 0441, covering capacity boundaries,
  partial exits, cancellation, aliases, active readers and
  malformed exits, are byte-identical.
- Control 4. On the original and the optimized IR of the fused
  writer and all four AXPY coefficient forms, each planted
  mutation is rejected:
  - a nonzero seed and a unit stride;
  - a predecessor that bypasses the guard;
  - a scalar tail bounded by the even bound;
  - a branch and selection on different conditions, swapped
    select arms and a nonzero exit index;
  - a mask of −4 and an I32 mask;
  - the unrounded end in the new comparison, and swapped
    successors;
  - a non-dominating hoist, which the verifier rejects;
  - every operand, row, short-view, scratch, handoff,
    multiply-add and coefficient mutation rejected before;
  - at the machine listing, which now requires the body as the
    header's second successor, a listing padded to each limit
    and, in the fused fixture, a planted stack reload.
- Control 5. Of the 42 published prefix captures, the 30 for
  count, `cumsum`, dot, filtered and sum at both sizes match
  their CLIF, optimized CLIF and VCode byte for byte. The 12 for
  AXPY and fused at both sizes changed and were regenerated
  (`control5/RESULT.json`).
- Control 6. Every existing refusal, malformed-exit and writer
  control kept its outcome, as did the packed suite of 37 tests.
- Control 7. The final below: 113 of 113 checks, every wait log
  indexed.

Before hand-in Codex also ran fmt, rune-clippy and the quality
and scoped development stages; the library tests with the
native, simulator and tile tests; the gap_hunt lowering tests
and both stack-boundary tests; four Miri subsets covering the
changed code; preflight on the signed plan with the candidate
tree; the root packed-array test; the prefix, writer, tile and
reduction tests of the ADRs listed in the impl plan; the ADR
0439 registration documentation tests; and the standalone xtask
native suite, whose exact count pin stays at 2,366. The new pair
controls run inside the existing wide child.

Runtime re-pin, by Claude and Codex agreement. Ubuntu's
unattended-upgrades installed gcc-16 16-20260322-1ubuntu1.1 from
resolute-security (CVE-2026-102010) on nano at 06:12:03 on
2026-12-12. That changed libgcc_s from 9d339ecb to e898b75d. The
fixed-route stage refused the first complete candidate
(7a9c830c) before any gate input, build or score. As in ADR
0428, the update was kept on both hosts rather than reverted;
the user upgraded strix to the same package. The candidate
re-pins libgcc_s in `fixed_route_policy.json`, with the
installed-setup identity moving from 0191ac80 to 01cdc708. The
old pin stays accepted only for rescoring authenticated archived
receipts, and a test holds that. The outer reference was
recaptured live on both hosts from the archived 0325 binaries,
and every pinned count came out unchanged: W 15,834 and T
860,945 native off, W 15,817 and T 860,914 native on, and the
stack query's W 360 and T 112,368. All 32 anchor cases matched
on each host, and both anchor approvals were rebound to the new
receipts. An intermediate tree (86e68838), committed before the
strix approval was rebound, ran a scored gate and the corpus on
nano, both passing. Those receipts were set aside: the hand-in
keeps only the scores of the complete candidate (3f0c7d64), and
only that candidate ran the strix comparison.

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| FINAL-v1 | 9c74b2c6 | PASS | 1,807.0 | — |

The plan (aba85a9b) was signed once. Next come the cross-session
qualification at 100,000,000 elements, then the retry of
non-temporal stores at the original 0.92 limit.
