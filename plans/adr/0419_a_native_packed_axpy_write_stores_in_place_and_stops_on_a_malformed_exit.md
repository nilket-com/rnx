# ADR 0419: A native packed AXPY write stores in place and stops on a malformed exit

Status: Proposed

Base: published 43740fcc (ADR 0418).

## Problem

1. In the SIMD crumble at rnx e8652cbf (rnx-bench ecf6ed5d),
   `axpy`, `y[j] = y[j] + a * x[j]` over a packed F64 source
   into a packed F64 destination, takes 2.3 times scalar C's
   time per element at 1,000,000 elements after ADR 0410's
   proven prefix. It is now the largest in-cache gap with
   `fused`, at 2.2. At 65,536 elements and more the write runs
   in staged 1,024-element tiles (ADRs 0408 and 0411), copying
   the destination's old values into a private scratch buffer
   before each tile and the validated rows back after it.
2. Codex attributed the cycles of the published runner on nano
   CPU 4 (seq 42873). AXPY's native loop exceeds scalar C's
   entire slope by about 1.1 to 1.3 cycles per row, and copy-in
   adds 0.38 and 0.92 cycles per row and copy-out 0.17 at 65,536
   and 1,000,000 elements. A diagnostic runner that stored the
   tiled writers directly into the live destination ran AXPY at
   a median 0.766 and 0.813 of the staged wall time (seq 42880).
   Five rounds of the published runner against itself resolved a
   true improvement of 0.966 and 0.842 for AXPY at the two
   sizes, conditional on the five observed pairs (seq 42829).
3. ADR 0418 took `cumsum` to 0.775 and 0.719 by storing in
   place, refusing everything that can refuse before the call
   and stopping with an internal error on a malformed exit after
   it. That route admits only writers that never read their
   destination. AXPY reads each row's old value before it stores
   the row. With the stop there is no replay, so what remains to
   establish is that a valid exit leaves exactly the paid rows
   stored and every later row holding its old value for the
   checked continuation (seq 42971).

## Decision

1. Only the tiled AXPY writer, the exact two-charge writer
   prefix of ADR 0410 with a literal or guarded invariant F64
   coefficient, changes, and only when a sealed certificate
   checked before and after optimization establishes the
   following. In the prefix and in its generated scalar path,
   each completed row performs exactly one eight-byte
   destination load and then one store, both at the current
   tile-local row, with the store on the paid edge. At a valid
   fuel exit at the store, the first uncompleted row may have
   had its one old-value load and its arithmetic, with no store
   and its computed scalar state preserved, and no later row is
   accessed; the certificate covers this exit edge too. Exit
   materialization performs no destination access. The
   certificate reuses the prefix audit's shared clamp, its
   extent and fuel bound and its induction proof, and proves the
   equivalent induction, dominance and order on the scalar
   path's separately clamped addresses. The scalar loop's limit
   is either the entry-frame load itself or a loop-header
   parameter whose two outside inputs, the initial entry and the
   prefix handoff, are that load and whose back edge passes it
   unchanged; a changed back-edge value or any other outside
   input is rejected. The general memory permission, which
   admits individually in-bounds addresses, does not establish
   this. `cumsum` keeps ADR 0418's route. `fused`, writes below
   65,536 elements and every shape the certificate does not
   admit keep the staged or checked route unchanged.
2. On that route the call receives the live destination tile and
   the source exactly as ADR 0418's does, with the same pre-call
   checks, including the runtime check that source and
   destination owners differ, and the same distinction between a
   refusal before generated code runs and an actual call. A
   valid exit, including a valid fuel exit that has read and
   computed a row and stopped at its store with that row still
   old, leaves exactly the validated rows stored and every later
   row with its old bits, and the checked continuation resumes
   from that exit's validated scalar state.
3. After an actual call, every failed validation stops the
   invocation with ADR 0418's internal error and poisons the
   region once at the previous accepted checkpoint; the failed
   tile's stores may stay visible to retained aliases. For AXPY
   a replay would read an updated `y[j]` and could add twice, so
   the stop is required, not only preferred. This extends ADR
   0418's deliberate behavior change to this one more writer and
   to nothing else.
4. The recurrence, its rounding and operand order, the charges,
   the store count, the generated arithmetic, the tile width and
   the threshold are unchanged.
5. Feasibility comes first, in this order, each a stop if it
   fails. First, a fresh five-pair A/A of the published 43740fcc
   runner against itself on the frozen sources, with the model
   of seq 42829: if its resolvable ratio at either size is at or
   below that size's limit in Decision 6, the record stops
   before any engine edit. Second, the certificate admits the
   published AXPY region at both frozen sizes and rejects plants
   of an extra destination read, a previous-row and a next-row
   destination read, a destination read after the store, a store
   before its charge, a repeated store and a destination access
   in exit materialization, on both the prefix and the scalar
   path. Third, the safety controls: end-to-end injections of a
   malformed pc and of a wrong store count after the first and
   after a later real call return the ordinary failure with the
   trusted slot, interval and checkpoint fuel, never replay, and
   leave exactly the visible writes described above; the
   paid-prefix property holds with distinct old destination
   values and retained aliases at the store and fuel edges and
   at a tile seam. Fourth, a byte witness: AXPY on this route
   allocates and copies no scratch, `fused` stages the same
   bytes as before, and a small or uncertified AXPY stays
   staged. Fifth, one bounded scratch prototype at both frozen
   sizes clears the limits of Decision 6. The first prototype,
   ce99892c, passed every earlier step, but a non-positive slope
   voided its 65,536 comparison (seq 43013). This revision adds
   the rerun rule of Decision 6 and allows one fresh five-round
   comparison of the same prototype under it; the first
   comparison's rounds are not reused. On a stop there is no
   scored gate and no final.
6. A new comparison is frozen before any engine edit, from ADR
   0410's AXPY sources at 65,536 and 1,000,000 elements, with
   the windows of seq 42829, 2,048 and 8,192 passes and 128 and
   512 passes. It also freezes scalar C and the same-rounding
   SIMD-enabled C build (`-O3 -march=native -ffp-contract=off`)
   as context, the checksums, five interleaved paired rounds and
   their literal order, the base 43740fcc, nano CPU 4 and its
   power settings, the A/A rule of Decision 5 and the receipts
   of seq 42829 and 42880, in a self-contained rnx-bench
   follower on 5bea8652. The scored rows are the source with
   native code on, on the base and on the candidate. The limits
   are a median of all paired candidate-over-base slope ratios
   of at most 0.88 at 65,536 elements and at most 0.83 at
   1,000,000, each between the in-place diagnostic's median and
   the A/A's resolvable ratio. Every frozen round needs a
   positive slope on both scored runners. A round with a
   non-positive slope on either is run once more after the fifth
   round, in the same runner order, and replaces it; a second
   non-positive slope at that size, or any incomplete or
   checksum-failing round, invalidates the comparison. The
   median uses the five completed pairs. Every timed checksum
   equals scalar C's in binary64 bits.
7. No new engine value, payload variant, storage layout, sealed
   entry or dependency; the route reuses the six-argument entry
   and ADR 0418's error detail. Any changed pinned function is
   confirmed in writing as an exact pair before the gate is
   scored, and every fixed-route row keeps its bands. One
   candidate, one scored gate.

## Controls

1. The A/A and the comparison and limits of Decisions 5 and 6,
   in the Results.
2. ADR 0410's and ADR 0411's full-output oracles and their raw
   and tiled every-fuel sweeps, seams, suffixes and aliases pass
   bit for bit, with fixtures whose old destination values are
   distinct from every computed value; on this route the replay
   expectations after a malformed result from generated code
   that ran are replaced by the stop. After a later tile's
   pre-call refusal the checked path still resumes from the
   preceding accepted checkpoint, with its fuel, without
   touching or repeating an accepted tile, and an explicit
   later-tile pre-call refusal control is kept beside the
   post-call plants.
3. The certificate plants and the safety controls of Decision 5
   are kept as tests, with the failure's detail checked.
4. The runtime refuses a destination that shares an owner with
   the source through a different slot, and the active-reader
   and short-source controls keep their pre-call refusals.
5. The byte witness and a route witness of tiled AXPY against
   the small and uncertified staged cases are kept as tests, and
   every prefix's CLIF and VCode match their published captures.
6. `cumsum` keeps ADR 0418's route and controls, and the other
   native kernels keep their routes and pass their controls,
   including `fused`'s replay tests.
7. One complete final.
