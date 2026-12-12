# ADR 0441: A large live native writer runs in tiles of 16,384 rows

Status: Proposed

Base: published 8d07409b (ADR 0440).

## Problem

1. On one strix P-core at 100,000,000 elements, rnx's two-source
   fused writer takes 5.443 cycles per element and plain C SSE2
   with ordinary stores 4.444; AXPY takes 4.392 against 3.619. C
   was faster in every one of eleven paired rounds. These are
   the medians of the unscored attribution of 2026-12-12
   (evidence REPORT.md adf2bb64, SHA256SUMS 211855fd), measured
   with the same arrays, passes, checks and arithmetic on both
   sides.
2. The native writers run an interval of 65,536 rows or more in
   tiles of 1,024 rows (ADRs 0408 and 0411). At 100,000,000
   elements that is 97,657 tiles per pass. The measured
   instructions outside the pair loop, including dispatch,
   runner and tile work, average about 1,290 per tile for fused
   and 1,245 for AXPY; these are aggregate residuals, not a
   count of the tile work alone. A throwaway runner that only
   widened the tiles saved a median 0.425 cycles per element on
   fused and 0.198 on AXPY at 16,384 rows, paired ratios of
   0.920 and 0.952 against the unmodified runner in the same
   rounds; 65,536 rows saved only 0.028 and 0.009 more. Breaking
   a plain C loop into calls of 1,024 rows cost nothing
   measurable, so the cost is the work at each boundary, not the
   boundary itself.
3. The width of 1,024 rows dates from ADR 0408, when every tile
   was staged through an 8 KiB scratch tile. Since ADRs 0418,
   0419 and 0433 the carried, AXPY and fused writers store in
   place on the live route, so no scratch tile is allocated
   there. Fill has a separate driver. It also writes directly at
   65,536 rows and above, and keeps its existing width.
4. At a width of 65,536 the remaining measured gaps of 0.559 and
   0.416 cycles per element were consistent with standalone
   reproductions of the generated pair loops, with their stack
   reloads, clamped indexing and loop shape. A later record
   addresses them without weakening the address-safety proof.
   ADR 0441's first plan, non-temporal stores
   (refs/claude/0441-nt-plan-stopped), stopped at 0.977 against
   its 0.92 limit; the user ruled on 2026-12-12 to fix this gap
   at its source first and then retry that design.
5. The first signed tile plan
   (refs/claude/0441-tiles-plan-stopped, 2a6c07bd) scored at
   100,000,000 elements and stopped at its A/A: AXPY 1.0757,
   outside 0.98 to 1.02. An unscored qualification (evidence
   REPORT.md 34fe2063, SHA256SUMS 54c605c9) reanalyzed the
   earlier attribution and found that separate processes at
   100,000,000 ran at one of two speeds, in rnx and in plain C
   alike, tracking L1 load misses (r 0.998 and 0.999 for AXPY at
   16 passes); its fresh probes were all fast, and no control
   for which speed appears was found. At 65,536 elements the
   same protocol gave A/A medians of 1.0009 fused and 0.9994
   AXPY. An unscored calibration there (evidence REPORT.md
   d3333656, SHA256SUMS 1650a98c), the throwaway 16,384-row
   runner against the unmodified one, gave median paired ratios
   of 0.891 fused (0.844 to 0.898), 0.843 AXPY (0.839 to 0.848)
   and 0.916 `cumsum` (0.905 to 0.920). At 65,536 elements the
   live tiles drop from 64 to 4. The second signed tile plan
   (refs/claude/0441-tiles-v3-plan-stopped, b14b9cd6) scored at
   65,536 and stopped at its fused A/A, 1.0300, with
   byte-identical runners on both sides. A harness qualification
   (evidence REPORT.md b1f27fa8, SHA256SUMS d99fa7a7) found no
   reproducible role, label or position effect: nine fresh
   sessions passed on all three programs, fused 0.986 to 1.010.
   Fused rounds vary most, a standard deviation of about 2.3%
   per paired round against 1% for AXPY and 0.3% for `cumsum`;
   the stopped session's slow processes concentrated in one
   role.

## Decision

1. Goal: every certified shape entering through the live pair or
   three-array entry, the carried, AXPY and two-source fused
   writers, runs an interval of at least 65,536 rows in tiles of
   16,384 rows, so the work around each tile is paid 16 times
   less often. Every stored value, every fuel stop and its
   remaining fuel, every reported error and every refusal is
   exactly what it is today, except for the checkpoint and
   malformed-exit effects of Decision 3.
2. Scope and width. For an eligible live call the width is
   chosen once at entry from capacity = min(the collection's
   scratch bytes, 8 MiB, the store's native snapshot room): at
   131,072 bytes or more, 16,384 rows; from 8,192 through
   131,071, 1,024 rows; below 8,192, the existing refusal. This
   is an admission guard; the live route allocates no scratch.
   Frame and slot room checks and fuel accounting are unchanged,
   and low fuel can stop inside a wide tile. The staged route,
   the fill writer and every other caller of the shared width
   helper keep 1,024 rows when tiled, as do intervals below
   65,536 rows, the reductions and every other route. A width
   forced by a test keeps precedence. The design note confirms
   the enrolled shapes from the code.
3. What a wider tile changes, stated and tested. Production
   checks pending cancellation at region entry, and there is no
   fresh cancellation poll between native tiles. The test-only
   seam hook forces replay and cancellation at a checkpoint, now
   after up to 16,384 rows on the wide path; earlier rows remain
   stored and later rows unchanged. This record promises no
   production cancellation latency and adds no polling. A
   malformed exit on the live route stays terminal with
   InvalidCode, poisoning and no replay, while the reported
   interval, the remaining checkpoint fuel and the number of
   visible writes can all differ with the width. The Results
   state both.
4. The mechanism is the implementer's, after reading the tile
   driver (`region/commit/staged_tiles.rs`), the capacity and
   snapshot room, the fuel offer per tile, the checkpoints and
   the exit validation. The width is a fixed constant, the same
   on every host.
5. The comparison, frozen by hash before any engine edit in an
   rnx-bench follower: on idle strix CPU 4, the user-mode cycle
   slope per element, (C(4k) − C(k)) / (3k × n), of the fused,
   AXPY and `cumsum` writer programs at 65,536 elements, scored,
   each run by the installed runner built from 8d07409b and by
   the candidate runner, native code on, with expected
   checksums. Fused and AXPY at 1,048,576 and 100,000,000
   elements and the matched C fused and AXPY references at
   100,000,000 are timed unscored in the same session, the
   100,000,000 rows with the qualification's L1 and L2 load
   counters, without filtering on them. The design is the
   qualification's balanced one: two roles with equal-length
   install paths and distinct equal-length cache roots, 24
   rounds per program and size in adjacent role-reversed pairs
   with each cell in each position equally often, each cell the
   median of three consecutive processes, every order and
   acceptance rule frozen before measurement and no sample
   discarded. A 24-round A/A of the base runner against itself
   on each scored program, in that design, and the record stops
   before any engine edit if any median lies outside 0.98 to
   1.02. The limits, each a median paired candidate-over-base
   ratio at 65,536: fused at most 0.93, AXPY at most 0.89 and
   `cumsum` at most 0.96. Then one bounded prototype, measured
   in one fresh session, clears every limit before the
   candidate.
6. No new engine value, payload variant, storage layout, sealed
   entry, lowering change or dependency. Every fixed-route row
   keeps its bands, and any changed pinned function is confirmed
   in writing as an exact pair before the gate is scored. One
   candidate, one scored gate.

## Controls

1. The A/A, the comparison, the limits and the unscored measures
   of Decision 5, in the Results.
2. The route on both sides of every boundary, for each enrolled
   writer: 65,535 rows take the whole-interval path; 65,536 rows
   take four full 16,384-row tiles and 65,537 a fifth tile of
   one row; 81,920 and one row on either side take the wide
   tiles with the correct last tile; capacity on both sides of
   131,072 and of 8,192 bytes takes 16,384 rows, 1,024 rows and
   the existing refusal; low fuel stops inside a wide tile; the
   staged route and the fill writer keep 1,024 rows when tiled;
   a test-forced width keeps precedence, so a writer matrix
   asserts 4 calls at 65,536 by default and 64 with a forced
   1,024. Shown by test statistics and by separate untimed
   observers, never in the timed binaries.
3. The ADR 0408, 0411, 0418, 0419 and 0433 controls at the new
   width: exact outputs against the checked interpreter at every
   fuel around the first, a middle and the last seam and at the
   first, middle and last row of the first, a middle and the
   last tile; cancellation at entry and at the test-only seam
   checkpoints; aliases and active-reader refusals; partial
   exits; and a malformed live exit in a middle tile with
   terminal InvalidCode, poisoning and no replay, recording its
   reported interval, remaining checkpoint fuel and visible
   writes at both widths.
4. Every published prefix capture matches its CLIF and VCode
   byte for byte, since the native code does not change.
5. Every existing refusal, malformed-exit and writer control
   keeps its outcome, except where a test asserts the tile width
   itself; each such change is listed in the design note and in
   the Results.
6. One complete final on strix.

