# ADR 0411: A native packed write of 65,536 elements or more runs in tiles

Status: Proposed

Base: published dc5b3b7d (ADR 0410).

## Problem

1. The three native F64 writers (`axpy`, `fused` and `cumsum`)
   stage a whole interval of up to 8 MiB and copy it in and out,
   and run an interval over 8 MiB through ADR 0408's tiling
   driver, 1,024 elements at a time through an 8 KiB scratch
   tile. The SIMD crumble at dc5b3b7d shows the tiled path
   faster per element at 10,000,000 elements than the
   whole-interval path at 1,000,000, although only the
   1,000,000-element arrays fit in cache: `axpy` 1.10 against
   1.63 ns per element, `fused` 2.09 against 2.68, `cumsum` 1.55
   against 2.04. ADR 0410's phase split put the two staging
   copies at 0.604 ns per element at 1,000,000.
2. Codex's scoping (seq 42086) measured two scratch prototypes
   against the 0410 runner on nano CPU 4, five paired rounds.
   Swapping the completed scratch buffer into the destination,
   which removes the copy-out, gave 0.868 at 1,000,000 elements
   for `axpy` and 0.866 for `cumsum`. Lowering the tiling
   threshold gave 0.490 and 0.647, and 0.758 for `fused`; `axpy`
   gave 0.590 at 65,536 elements, 0.586 at 8,192 and 0.839 at
   1,000. Tiling won every paired round against the swap at
   1,000,000 and both alternatives at 65,536 and 1,000,000;
   below 65,536 it lost one round by 30% at 8,192, so the
   crossover there is unresolved. Isolated warmed copies at
   1,000,000 cost 0.267 ns per element in and 0.270 out.

## Decision

1. An interval of at least 65,536 elements runs through the ADR
   0408 tiling driver; an interval of fewer than 65,536 elements
   keeps the whole-interval path with its room and refusal
   behavior. Only the admission threshold changes. The tiling
   driver, tile width, scratch bound, writers, shapes, proofs,
   sealed entries, access maps, native lowering (ADR 0410
   included), cancellation and fuel boundaries, allocation
   accounting, exit validation, Rune source and bytecode charges
   are unchanged. An interval between 65,536 elements and 8 MiB
   takes the tiling driver's existing room, refusal and
   partial-exit behavior, as an interval over 8 MiB does today.
2. Out of scope: the buffer swap, a different tile width,
   thresholds below 65,536, other writers or element types,
   reductions and the pipeline.
3. No new engine value, payload variant, storage layout, sealed
   entry or dependency. Any changed pinned function is confirmed
   in writing as an exact pair before the gate is scored, and
   every fixed-route row keeps its bands. One candidate, one
   scored gate.
4. The comparison freezes, before any engine edit, the SIMD
   crumble sources of `axpy`, `fused` and `cumsum` at 65,536 and
   1,000,000 elements (the `axpy` pair reused by the hash of ADR
   0410's freeze), scalar C and same-rounding SIMD C, the
   checksums, the windows, five interleaved paired rounds and
   their literal order, the base dc5b3b7d, nano CPU 4 and its
   power settings. The scored rows are the six sources with
   native code on, on the base and on the candidate. The limits,
   each the median of all paired candidate-over-base slope
   ratios: `axpy` at most 0.75 at 65,536 and at 1,000,000;
   `cumsum` at most 0.85 and `fused` at most 0.90 at 1,000,000;
   `cumsum` and `fused` at most 1.05 at 65,536. Every frozen
   round needs a positive slope on both runners, an incomplete
   or checksum-failing round invalidates the comparison, and the
   median uses all predeclared pairs. Every timed observation
   checks its checksum against scalar C at the same pass count,
   and complete outputs match scalar C bit for bit on lengths
   65,535, 65,536, 65,537 and 1,000,000 in both native modes.
   `axpy` at 1,000 and 8,192 elements, native off, scalar C and
   SIMD C are context.

## Controls

1. The comparison and limits of Decision 4, in the Results.
2. The route is proven on both sides of the threshold: 65,535
   elements take the whole-interval path and 65,536 and 65,537
   take the tiles, for each writer, with 64 full tiles and the
   scratch peak at 8 KiB for a full tile.
3. The ADR 0408 controls run at the new threshold: exact outputs
   against the checked interpreter at every initial fuel around
   tile boundaries, cancellation between tiles, aliases and
   active-reader refusals, partial exits and the room behavior.
4. The ADR 0410 prefix controls still pass inside tiles.
5. One complete final.
