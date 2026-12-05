# ADR 0408: A native packed write runs in bounded tiles

Status: Proposed

Base: published 34a57162 (ADR 0407).

## Problem

1. SIMD crumble at rnx cf4de5d1 on strix (rnx-bench 55c4d6b7)
   runs the three packed F64 writers natively at 1,000,000
   elements: `axpy` at 2.36 ns per element, primitive `fused` at
   2.22 and `cumsum` at 1.91. At 10,000,000 elements the same
   sources take 63.9, 72.9 and 51.6, 27 to 33 times slower,
   because the update loops never enter native code.
2. All three writers stage their destination interval through
   one private copy, `enter_staged_write` in `region/commit.rs`,
   and the staging refuses an interval over 8 MiB, 1,048,576 F64
   elements (`commit.rs`, the cap check before staging). The ADR
   0403 write pair (`axpy`), the ADR 0405 carried writer
   (`cumsum`) and the ADR 0406 two-source writer (`fused`) share
   that path. A 10,000,000-element destination is 80 MB.
3. The cap bounds memory, not correctness. The verified loops
   use the induction variable and its limit only for the loop
   condition, for indexing at the induction index and for the
   unit increment (`write_pair.rs`, `carried.rs`), so an
   interval can in principle be split into contiguous tiles that
   run the same verified code over slices.

## Decision

1. The three existing F64 writers keep their admitted shapes,
   proofs, sealed entries and access maps. An interval of at
   most 8 MiB keeps its current whole-interval path, including
   its room and refusal behavior. An interval over 8 MiB runs
   through one tiling driver shared by the three writers. Other
   loop shapes, destination and source aliasing, direct live
   stores, SIMD, lookups, appends and pipeline fusion are out of
   scope. There is no new engine value, payload variant, storage
   layout, sealed entry or dependency. Any changed pinned
   function is confirmed in writing as an exact pair before the
   gate is scored, and every fixed-route row keeps its bands.
   One candidate, one scored gate.
2. The driver splits the logical interval [lo, hi) into
   contiguous tiles of T elements, the last one shorter. For
   each tile it gives the existing sealed entry same-offset
   shared F64 source slices, a private destination slice, a
   scratch induction value of zero and a scratch limit of the
   tile's length. The guest limit stays the original limit.
   Before publishing a tile it checks the exit identity, masks,
   tile-relative index, an independent store count, the exit
   phase and the exact fuel debit, then restores the logical
   index lo + j in the committed frame. Cumsum's F64 accumulator
   and every other written scalar cell carry exactly from tile
   to tile, including a value already computed at a real Fuel
   stop before its store.
3. Feasibility comes first. Before the change, show on the
   existing sealed ABI and generated writes that rebasing the
   induction and limit cells preserves every other live-out:
   AXPY first, then a carried seam and a two-source seam. If the
   existing proof cannot establish the rebase, or the unchanged
   IR and machine audits fail, the record stops for a boundary
   review before widening the ABI, the audits or dispatch.
4. Fuel. An interior tile runs with the smaller of the real fuel
   and the exact bytecode charges of the whole tile. With enough
   real fuel it must return the existing validated
   Fuel-at-header record after exactly the tile's stores, before
   the charge of the next real header; the driver treats that as
   an internal tile boundary and keeps the real fuel minus the
   actual charges. When the real fuel equals the tile's charges,
   it is consumed and the genuine Fuel exit at that header is
   reported. The last tile runs with the real fuel, so its final
   false header and charge occur exactly once.
5. Entry and memory. Before tile one the driver preflights the
   whole logical interval and every current owner, type, length,
   lease and Store guard. Native code receives only checked
   slice views and charged scratch. One exact reusable F64
   buffer per invocation is reserved before execution, sized for
   the chosen tile and bounded by the smallest of 8 MiB, the
   collection snapshot ceiling and `native_snapshot_room`. The
   active slice is reinitialized for every tile, the tail
   included. There are no source copies and no allocation at
   publish. Immediately before committing [lo, lo + count) the
   driver rechecks the destination's identity, mutable access
   and interval with checked ranges, and commits that range
   together with the certified scalar state. Copied, committed
   and peak charged bytes are reported separately, the scratch
   is charged and released once, and Store owner bytes and edges
   stay intact.
6. Failure. A refusal at tile one returns with nothing changed.
   A later refused or malformed tile drops its private changes
   and returns to the checked route at that tile's entry
   checkpoint: the original header, the absolute index, the real
   fuel and the carried state, keeping the earlier commits. The
   outcome is a committed prefix, native retry of that
   checkpoint is disarmed, and the existing invariant-error path
   after a live write is kept. Execution never restarts from
   index zero after a tile has committed.
7. Cancellation stays with the checked charged instruction.
   Production has no mid-invocation cancellation (the public
   request takes `&mut Executor`), so a pending request still
   refuses native entry and reaches the checked charge, and no
   asynchronous cancellation API or polling is added. A
   test-only boundary stop shows that a hand-off between tiles
   observes the earlier commits and leaves the next tile
   untouched, with cancellation first and true Fuel handled at
   the exact pc.
8. Aliases. A retained alias that observes the single live
   destination sees the committed prefix at a halt, including
   earlier tiles and any validated partial tile, with the suffix
   unchanged. A source that names the destination handle in
   either position is still refused before tile one, even from a
   different receiver slot. Two read-only source slots may name
   one array. Source and Store borrows stay scoped to the
   synchronous call, and distinct source and destination owners
   are required, because an earlier tile is published before the
   next tile borrows its inputs. A short operand whose first bad
   index lies after a tile boundary fails the full-extent
   preflight with zero native updates, and the checked route
   owns the original diagnostic, span and prefix.
9. Before the scored runs, a bounded sweep at 128, 1,024 and
   8,192 F64 elements (1, 8 and 64 KiB of destination scratch)
   chooses one tile width for all three writers by a rule stated
   before the sweep: the smallest width within pilot noise of
   the best worst-case relative slope across the three, with no
   per-kernel tuning. The comparison freezes, before any engine
   edit, the exact 10,000,000-element primitive `axpy`, `fused`
   and `cumsum` sources of rnx-bench 55c4d6b7, the same scalar C
   reference (`-O2`, no vectorization or contraction), the base
   34a57162, the host, CPU and power settings, the checksums,
   the k and 4k windows, five interleaved paired rounds and
   their literal order. The windows are sized for these rows so
   the interpreted and C runs finish and every base and
   candidate slope is positive, and the staging cost stays
   inside the slope. The scored rows are the three sources with
   native code requested on, on the base and on the candidate,
   measured on nano CPU 4 with paired native-off controls and
   scalar C on the same quiet pinned core; strix figures rank
   the work and are not a denominator. The limit, for each
   writer independently: the median of all paired
   candidate-over-base slope ratios is at most 0.125, at least
   eight times faster. Every timed k and 4k observation checks
   its checksum against scalar C at the same pass count, and
   complete outputs are compared on separate boundary-size
   fixtures in both modes. An untimed witness at 10,000,000
   elements counts the initializer and the update separately,
   and shows ceil(10,000,000 / T) update tile calls per pass,
   every element committed exactly once and zero checked replay
   and true Fuel under sufficient fuel; it reports the charged
   peak, the staged and published bytes and the tail. Candidate
   over native off, candidate over scalar C, one-pass process
   times and the existing 1,000,000-element routes are context.
   A later record can set a bar against scalar C once the copy
   cost is measured.

## Controls

1. The comparison and limits of Decision 9, in the Results.
2. With a small test tile, every initial fuel from zero through
   one past completion is swept on multi-tile fixtures for all
   three writers, each with a nonempty short tail: just before,
   at and after an interior boundary, at the last false header,
   and the existing charged-after-store fixture. The checked
   interpreter, the simulator and the production native path
   agree on the exact pc, real fuel, masks and frame, absolute
   index, carried value, complete outputs, sources, retained
   alias and diagnostics. Values compare bit for bit for
   non-NaNs and by NaN class for NaNs. Real native tile entries
   are witnessed.
3. Refusal and fallback with the checked route's outcome: a
   source naming the destination in either position with a
   different receiver slot, an active destination reader, a
   shifted or other access, a short operand whose first bad
   index is after a tile boundary, the exact memory room and one
   byte short, and the 8 MiB edge pair on the old path.
4. After one good tile and real stores in the next scratch tile,
   a torn record is injected: a false independent count, a
   forged index and count, and fuel, pc and mask faults. The
   earlier prefix persists, the torn slice publishes zero bytes,
   and the checked continuation executes no already committed
   update. A torn record at tile one changes nothing. Accounting
   is checked on pass, error and refusal.
5. Both IR audits and the machine audit accept the unchanged
   entries over tile slices and reject their existing plants.
6. The test-only boundary stop of Decision 7.
7. One complete final.
