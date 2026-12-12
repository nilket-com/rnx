# Implementation plan 0441: A large live native writer runs in tiles of 16,384 rows

Status: Proposed

Paired ADR:
../adr/0441_a_large_live_native_writer_runs_in_tiles_of_16384_rows.md.

1. Baseline. On the published base 8d07409b, build the installed
   runner and record its hash and host. Freeze, by hash, in a
   self-contained rnx-bench follower (the stopped freezes
   92fb8d3d and 346f6761 and the harness qualification's
   balanced launcher may be reused only where they match) with
   tab-indented Python, the fused, AXPY and `cumsum` writer
   programs at the sizes of Decision 5, with checksums, pass
   counts, per-process time limit, native warmups, checksum
   reads that cover every pass window, role order, driver, band,
   limits and stop rules, because new Python cannot enter rnx,
   and wrap `perf` with `env -u PERF_BUILDID_DIR` so the runner
   keeps its native engine. Reuse the attribution's matched C
   fused and AXPY loops at 100,000,000 elements by hash, with a
   recorded compiler, flags and source hash, and the
   qualification's load-counter group; they are unscored. Run
   the three 24-round A/A sessions at 65,536 in the balanced
   design on idle strix CPU 4. Send the evidence.
2. Design note before any engine edit: the enrolled writers and
   the code that shows each runs live; where the width is chosen
   once at entry from the capacity of Decision 2, with both
   capacity boundaries and the existing refusal; the checkpoint,
   cancellation and malformed-exit behavior at the new width;
   the tests that assert the width today and how each changes;
   which pinned functions are expected to change. Send it for
   review.
3. The controls of Controls 2, 3 and 5, with their expected
   outcomes taken from the base at both widths where a test can
   force the width, frozen before the width changes. Send them
   for review.
4. Feasibility: the controls on a prototype, then one bounded
   prototype timed with the frozen installed-runner settings,
   with the unscored rows in the same session. Stop and report
   at the first that fails, with no scored gate and no final.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the Miri subsets that cover the changed
   tile code, the capture comparison of Control 4, the route
   witnesses of Control 2, preflight on the signed plan with the
   candidate changes in the worktree, the targeted packed_array
   root integration test, the ADR 0405, 0406, 0408, 0410, 0411,
   0413 to 0419, 0431 to 0436, 0438 and 0440 prefix, writer,
   tile and reduction tests, the ADR 0439 registration
   documentation tests, the standalone xtask native suite, and
   verify the source inventory against the base. Add no Python
   file to rnx. Commit the complete candidate unsigned,
   including its controls. Run the fixed-route gate on nano,
   then, after the gate passes, the corpus in both modes, and
   the frozen comparison on idle strix CPU 4 with the installed
   runner built from that commit, record the source commit and
   runner SHA-256 with both receipts, and hand in that commit
   with the command and result of every pre-hand-off check. A
   replacement unsigned candidate requires fresh scores.
6. Review, signing, one complete final on strix, Results.


## Results

Outcome: accepted. On the live route the carried, AXPY and
two-source fused writers run an interval of at least 65,536 rows
in tiles of 16,384 rows when the entry capacity, min(the
collection's scratch bytes, 8 MiB, the store's native snapshot
room), is at least 131,072 bytes, and in tiles of 1,024 rows
from 8,192 through 131,071 bytes; below 8,192 the existing
refusal stands. The width is chosen once at entry in
`region/commit/staged_tiles.rs`, the only production file that
changed. The staged route, the fill writer, intervals below
65,536 rows and every other route keep their widths, and the
native code is unchanged. At 65,536 rows a full-fuel call now
takes 4 native calls and 3 seams instead of 64 and 63.

The frozen comparison, on idle strix CPU 4, user-mode cycles per
element from the slope between 2,048 and 8,192 passes at 65,536
elements, 128 and 512 at 1,048,576, and 4 and 16 at 100,000,000,
in the balanced design of Decision 5: 24 rounds per program and
size in adjacent role-reversed pairs, each cell the median of
three processes. Both roles ran with native code on: the
installed runner built from 8d07409b (1f9c4b95) and the one
built from the candidate (ee526005).

| Program and size | Base cycles per element | Candidate cycles per element | Median candidate-over-base ratio | Range | Limit |
|---|---:|---:|---:|---:|---:|
| fused, 65,536 | 2.010 | 1.786 | 0.888 | 0.809–0.938 | 0.93 |
| AXPY, 65,536 | 1.459 | 1.236 | 0.846 | 0.827–0.879 | 0.89 |
| `cumsum`, 65,536 | 2.216 | 2.026 | 0.914 | 0.903–0.916 | 0.96 |
| fused, 1,048,576, unscored | 2.557 | 2.361 | 0.923 | 0.917–0.932 | — |
| AXPY, 1,048,576, unscored | 1.896 | 1.711 | 0.899 | 0.882–0.993 | — |
| fused, 100,000,000, unscored | 5.227 | 4.812 | 0.921 | 0.919–0.925 | — |
| AXPY, 100,000,000, unscored | 3.993 | 3.800 | 0.951 | 0.945–0.958 | — |

The limits score the median. One of the 24 fused rounds at
65,536, 0.938, lay above 0.93; every AXPY and `cumsum` round lay
under its limit. For the seven rows above, median wall-time
ratios agreed within 0.001. At 100,000,000 elements, unscored,
the candidate took 1.139 times the cycles of the matched C fused
loop and 1.126 times those of the matched C AXPY loop, while the
base runner's cycles in the same session were 1.237 and 1.183
times C's (5.227 over 4.226, and 3.993 over 3.374); the
100,000,000 rows remain descriptive because the qualification of
Problem 5 found no control for which of two speeds a process
runs at.

Feasibility, in the impl plan's order, before the candidate:
- The comparison was frozen by hash in the rnx-bench follower
  (9f407278, manifest 187693fb) on the runner rebuilt from
  8d07409b (1f9c4b95), with the matched C references (d1f0c25d).
  The three 24-round A/A medians were 1.0006 for fused, 0.9988
  for AXPY and 1.0001 for `cumsum`, inside 0.98 to 1.02.
- The design note confirmed the enrolled shapes from the code:
  certified pair and three-array writers dispatch through the
  live entry with LIVE true; uncertified writers, the simulator,
  fill and the reductions do not. It also confirmed that the
  fuel offer per tile is computed in checked u64 and that only
  three existing tests assert the default width.
- The controls were frozen on the base at both forced widths
  before the width changed: 303 rows (`base.tsv`, e15a73b9), and
  267 rows (`default.tsv`, 168b64a0) that the default path must
  reproduce with only the key rewritten. The 36 route rows vary
  capacity across the boundaries of Control 2. The other 231
  default rows use 131,072 bytes for wide and 65,536 for narrow.
- The prototype (3b744d14) reproduced every frozen row and, in
  one fresh session, measured 0.883 for fused, 0.842 for AXPY
  and 0.914 for `cumsum`.

The gate, on nano: all 32 per-record rows matched 8d07409b
exactly, since no gate kernel writes a live interval of 65,536
rows or more. All 32 cumulative rows passed against the anchor
48fe3b15. No pinned function changed (`SOURCE-INVENTORY.json`,
`PAIR-CHECK.log`). The corpus passed all 118 cases with native
code off and all 118 with it on.

Controls:
- Control 1. Above.
- Control 2. For each of carried, AXPY and fused, with no width
  forced: 65,535 rows need 524,280 bytes, take the
  whole-interval path at that capacity and refuse at 524,279
  with no write. At 65,536 rows a capacity of 8,191 bytes
  refuses, 8,192, 8,193 and 131,071 take 64 tiles of 1,024 rows
  with 63 seams, and 131,072 and 131,073 take 4 tiles of 16,384
  rows with 3 seams, all with zero staged and copied bytes.
  65,537 rows take a fifth tile of one row, and 81,919, 81,920
  and 81,921 take last tiles of 16,383, 16,384 and 1 rows. A
  forced 1,024 keeps precedence: the AXPY matrix takes 4 calls
  at 65,536 by default and 64 forced, and the fused matrix at
  65,537 takes 5 by default and 65 forced. The staged route and
  the fill writer keep 1,024. A separate untimed observer, not
  built into the timed binaries, saw the same widths
  (`WITNESS.json`).
- Control 3. At both widths and on the default path, complete
  outputs match the checked interpreter. Each of the forced and
  automatic sets covers 189 fuel stops (99 narrow, 90 wide), at
  the charges and completion around the first, middle and last
  rows of the first, middle and last tiles and every value
  within two charges of the first, middle and last seams, and 18
  test-only seam cancellations, across three writers. The error
  and remaining work match the checked run. Visible writes match
  the corresponding prefix of the full checked output, with the
  suffix unchanged. A first wide tile offered 32,767, 32,768 and
  32,769 units of fuel receives offers of [32767], [32768] and
  [32768, 1], so the larger offer is not narrowed. Pending
  cancellation, active readers and source-destination overlap
  refuse before any call. A corrupted second exit after stores
  ends in InvalidCode with poisoning, two calls, one committed
  tile and no replay; it reports [1024, 2048) with 997,903 units
  of checkpoint fuel and 2,048 visible writes at 1,024 rows, and
  [16384, 32768) with 967,183 and 32,768 at 16,384 rows.
- Control 4. All 42 published prefix captures match their CLIF
  and VCode byte for byte, built from 8d07409b and from the
  candidate.
- Control 5. Every existing refusal, malformed-exit and writer
  control kept its outcome. The threshold child asserts the new
  live width and the unchanged staged width. The AXPY and fused
  vector matrices check both default and forced narrow calls.
- Control 6. The final below: 113 of 113 checks, every wait log
  indexed.

What a wider tile changes, as Decision 3 states: production
checks pending cancellation at region entry and does not poll
between native tiles, so this record changes no production
cancellation behavior. The test-only seam hook now fires after
up to 16,384 rows on the wide path. For a malformed live exit,
the reported interval, the remaining checkpoint fuel and the
number of visible writes depend on the width, as Control 3
records.

Before hand-in Codex also ran fmt, rune-clippy and the quality
and scoped development stages; the library tests with the
native, simulator and tile tests; the gap_hunt lowering tests
and both stack-boundary tests; four Miri subsets covering the
changed tile code; preflight on the signed plan with the
candidate tree; the root packed-array test; the prefix, writer,
tile and reduction tests of the ADRs listed in the impl plan;
the ADR 0439 registration documentation tests; and the
standalone xtask native suite, whose exact count pin rose by
one, to 2,366, for the new tile test. The first quality
admission was refused for disk space before formatting; removing
old development Cargo caches cleared it, and the stage then
passed.

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| FINAL-v1 | 9670b573 | PASS | 1,792.3 | — |

Plan history. ADR 0441 was first signed for non-temporal stores
(4844d039, kept as refs/claude/0441-nt-plan-stopped). It stopped
at feasibility: its fused prototype measured 0.977 at
100,000,000 elements against a 0.92 limit, because rnx was not
at the memory ceiling. On 2026-12-12 the user chose to diagnose
that gap first. An unscored attribution found that the work
around each 1,024-row tile accounted for 44% of the fused gap to
C and 31% of the AXPY gap, and the residual gaps were consistent
with standalone pair-loop measurements. This record's first plan
(2a6c07bd, refs/claude/0441-tiles-plan-stopped) scored at
100,000,000 elements and stopped at its AXPY A/A, 1.0757. An
unscored qualification then found two process speeds at that
size in rnx and C alike. The second plan (b14b9cd6,
refs/claude/0441-tiles-v3-plan-stopped) scored at 65,536
elements and stopped at its fused A/A, 1.0300, with
byte-identical runners. A harness qualification found no
reproducible role effect; nine fresh sessions, three of them in
a balanced design, passed on all three programs. This plan
(25bd75c5) adopted the balanced design with 24 rounds. The tile
plans kept the 0.98–1.02 A/A band. The two plans scored at
65,536 kept the same limits. The generated pair loop and the
retry of non-temporal stores at the original 0.92 limit follow
in later records.
