# ADR 0418: A native carried packed write stores in place and stops on a malformed exit

Status: Proposed

Base: published e8652cbf (ADR 0417).

## Problem

1. In the SIMD crumble at rnx e9be733d (rnx-bench 7e14e672),
   `cumsum`, `acc = acc + x[j]; z[j] = acc` over a packed F64
   source into a packed F64 destination, takes 1.6 times scalar
   C's time per element at 1,000,000 elements after ADR 0414's
   proven prefix. At 65,536 elements and more the write runs in
   staged 1,024-element tiles (ADRs 0408 and 0411): before each
   tile the driver copies the destination's old values into a
   private scratch buffer, the native call stores into the
   scratch, and after the call's exit is validated the driver
   copies the validated rows into the live destination.
2. Codex attributed the cycles of the published runner on nano
   CPU 4 (seq 42873). `cumsum`'s native loop is within about 0.1
   cycle per row of scalar C's entire slope, and the copy-in and
   copy-out account for about 72% and 77% of the remaining gap
   at 65,536 and 1,000,000 elements. Two earlier plans under
   this number were withdrawn unpublished: a `fused` change
   (e9fb7f1e) whose scored 1,000,000-element ratio was 1.0915
   against 0.95 (seq 42816), and a `cumsum` copy-in skip
   (f119fe26) whose prototype measured 0.967 and 0.915 against
   0.90 (seq 42861).
3. A diagnostic runner at the same source, in which the tiled
   writers' native call stores directly into the live
   destination, with no scratch and neither copy, and with
   validation, fuel and generated code unchanged, ran `cumsum`
   at a median 0.813 and 0.740 of the staged wall time, every
   one of the ten pairs below 0.85 (seq 42880). Five rounds of
   the published runner against itself resolve a true
   improvement of 0.956 and 0.927 for `cumsum`, conditional on
   the five observed pairs (seq 42829).
4. The scratch is also a transaction boundary. Owners, extents
   and capacity are checked before the call, but the exit's
   status, progress, mask and fuel are validated after it, and
   today a malformed exit discards the scratch and the checked
   interpreter replays from the tile's checkpoint (seq 42880).
   With in-place stores that replay would start from a
   destination the failed call has already changed, so it is no
   longer a recovery.

## Decision

1. Only the tiled carried F64 writer whose compile-time proof,
   the write-only audit specified by the withdrawn plan f119fe26
   and implemented in its scratch prototype 77bbd62e,
   establishes that every path of the native region that can
   store, the prefix, the in-native scalar fallback and the exit
   materialization included, never loads from the destination
   and stores only at the induction, in order from the tile's
   row zero, changes. Every other writer, including AXPY and
   `fused`, writes below 65,536 elements, and every shape the
   proof does not admit keep the staged or checked route
   unchanged.
2. On that route the native call receives the live destination's
   tile slice, borrowed through safe disjoint splitting of the
   Store's slots, instead of a scratch buffer, so the scratch
   allocation, copy-in and copy-out are retired; the existing
   width and capacity admission guard stays. Before the first
   live store of each tile the driver settles everything that
   can refuse: the pending cancellation, the frame and Store
   state, the inequality of the actual source and destination
   owners as a runtime Store check, the full extents, the
   absence of an active reader, the fuel split, the exact row
   range and the scalar handoff's prerequisites. The route
   distinguishes a refusal before generated code runs from an
   actual call: the sealed boundary's existing `None` from
   `NativeRegion::call_write_pair`, or an equivalent private
   signal, is carried through instead of being flattened into
   status zero. A refusal before the call keeps today's fallback
   with the current tile untouched.
3. After an actual call the same validation runs. A valid exit,
   including a valid fuel exit, leaves exactly the validated
   rows stored, which for this writer are the rows the call
   stored, and applies the scalar plan as today; the untouched
   suffix keeps its bits, and a retained alias of the
   destination observes them. Every later failure is terminal: a
   bad status or exit, bad progress or mask, a destination
   identity mismatch, an exit-dependent handoff check or a
   failed apply no longer replays. The invocation stops with an
   internal error, which only an engine defect can produce, and
   the failed tile may have left visible stores. This is a
   deliberate behavior change, confined to this route and agreed
   explicitly by Claude and Codex (seq 42892): a replay over a
   changed destination would hide the defect and could publish
   wrong values, and the stop makes the defect visible. It is an
   internal error with partial mutation, not the old staged
   failure contract; it does not quarantine the Store or roll
   back those bytes, and retained roots can still observe them.
4. The terminal path is the real cache and executor path. It
   poisons the region and counts the failure once, without the
   interpreter-fallback message or the debug assertion of
   today's `invalid()` path, and the caller receives an ordinary
   failure under `InvalidCode`. The failure carries the trusted
   destination frame slot and the exact offered tile interval
   `[lo, hi)`, never a coordinate taken from the invalid record,
   as an appended compact detail that keeps the existing detail
   numbering and size. Its remaining work is the fuel of the
   last accepted checkpoint, so earlier accepted tiles are
   charged and the invalid tile's untrusted fuel is not
   consumed. The blanket staged and fallback comments in the ABI
   and commit modules name this exception.
5. The recurrence, its rounding and operand order, the charges,
   the exact store count, the carried accumulator, the generated
   code, the tile width and the threshold are unchanged.
6. Feasibility comes first, in this order, each a stop if it
   fails. First, the safety controls: end-to-end native
   injections at the first and a later tile, of forged exit
   fields and counts after real stores, return the ordinary
   failure to the caller with the slot, interval and remaining
   work of Decision 4, never take the interpreter path for that
   invocation, and leave earlier valid tiles, the failed tile's
   visible writes, the untouched later suffix and the poisoned
   region as described; a refusal at the sealed boundary and at
   the Store guards leaves the tile unwritten and keeps the
   fallback; and a valid fuel exit at every fuel leaves exactly
   the oracle's rows. Second, a byte witness: no scratch bytes
   are allocated or copied for `cumsum`, and AXPY and `fused`
   stage the same bytes as before. Third, one bounded scratch
   prototype at both frozen sizes clears the limit of Decision
   7. On a stop there is no scored gate and no final.
7. A new comparison is frozen before any engine edit, from ADR
   0414's `cumsum` sources at 65,536 and 1,000,000 elements with
   their windows of 4,096 and 16,384 and of 256 and 1,024
   passes. It also freezes scalar C and the same-rounding
   SIMD-enabled C build (`-O3 -march=native -ffp-contract=off`)
   as context, the checksums, five interleaved paired rounds and
   their literal order, the base e8652cbf, nano CPU 4 and its
   power settings, and the receipts of seq 42829 and 42880 as
   the basis of the limit, in a self-contained rnx-bench
   follower on 5d9b148e. The scored rows are the source with
   native code on, on the base and on the candidate. The limit,
   at each size, is that the median of all paired
   candidate-over-base slope ratios is at most 0.88, which
   leaves room below the A/A cutoffs and above the diagnostic's
   medians for the production driver's own cost. Every frozen
   round needs a positive slope on both runners, an incomplete
   or checksum-failing round invalidates the comparison, and the
   median uses all predeclared pairs. Every timed checksum
   equals scalar C's in binary64 bits.
8. No new engine value, payload variant, storage layout, sealed
   entry or dependency; the internal error uses an existing
   error kind with its own message. Any changed pinned function
   is confirmed in writing as an exact pair before the gate is
   scored, and every fixed-route row keeps its bands. One
   candidate, one scored gate.

## Controls

1. The comparison and limit of Decision 7, in the Results.
2. ADR 0414's full-output oracles and its raw and tiled
   every-fuel sweeps, seams, suffixes and aliases pass, compared
   bit for bit, with the existing replay expectations after a
   late refusal replaced on this route by the stop of Decisions
   3 and 4.
3. The safety controls of Decision 6 are kept as tests, with the
   failure's detail checked.
4. The proof still refuses destination reads in the prefix body,
   the in-native scalar fallback and the exit materialization,
   and the runtime refuses a destination that shares an owner
   with the source through a different slot. An active reader
   and a short source keep their refusals; a retained alias of
   the destination observes the committed rows and the untouched
   suffix.
5. The byte witness of Decision 6 is kept as a test, and every
   prefix's CLIF and VCode match their published captures.
6. The other native kernels keep their routes and pass their
   controls; AXPY's and `fused`'s late-refusal replay tests pass
   unchanged.
7. One complete final.
