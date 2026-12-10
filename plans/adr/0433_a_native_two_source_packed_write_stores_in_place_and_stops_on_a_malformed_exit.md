# ADR 0433: A native two-source packed write stores in place and stops on a malformed exit

Status: Proposed

Base: published e193a506 (fix: the native manifest's observed
library pass counts), the first commit after ADR 0432's
71040580; its engine source is identical to 71040580.

## Problem

1. In the rnx-bench comparison with Scala 3 at 71040580
   (rnx-bench 9fe62ec, strix CPU 4), the steady-state crumble
   slope at 10,000,000 elements for rnx's two-source writer
   `fused`, `z[j] = x[j] * y[j] + x[j]`, is 1.503 ns per
   element, against 0.933 for Scala's C2 JIT. It is the largest
   remaining gap in that table.
2. At 65,536 elements and more the writer runs in staged
   1,024-element tiles (ADRs 0411 and 0413): before each tile
   the driver copies the destination's old values into a private
   scratch buffer, the native call stores into the scratch, and
   after the exit is validated the driver copies the validated
   rows back (`enter_write_three`). ADRs 0418 and 0419 retired
   that staging for `cumsum` and AXPY by storing into the live
   destination and stopping with an internal error on a
   malformed exit. `fused` kept staging.
3. Codex's cycle attribution of the published runner at e8652cbf
   on nano CPU 4 (seq 42873) found copy-in at 0.44 and 1.10
   cycles per row and copy-out at 0.24 and 0.19 for `fused` at
   65,536 and 1,000,000 elements. A diagnostic runner at the
   same source that stored every tiled writer into the live
   destination, with validation, fuel and generated code
   unchanged, ran `fused` at a median 0.868 and 0.738 of the
   staged wall time at those sizes, and 0.830 and 0.697 of its
   user cycles (seq 42880). It is an end-to-end diagnostic with
   a different host-side layout, not a candidate.
4. `fused` never reads its destination: each row loads `x[j]`
   and `y[j]` and stores `z[j]`. It is therefore a write-only
   writer in the sense of ADR 0418, with two sources instead of
   one. Two plans under this number were stopped at feasibility,
   unpublished: a two-lane vector prefix for AXPY and `fused`
   (807272f2), whose prototype ran `fused` at 0.92902 against
   0.85, and the same AXPY lowering alone (9073798a), which ran
   at 0.89219 against 0.85 after 0.70472 in the first session.
   Their evidence is archived (sha256
   583b61658166e1e58e2d9220e09c1c351fd6726ac38ce5dec9a31caf684e1dd5
   and
   c1a2e269db6a06f1fcec0cd664339b2ce64d40bb30448dda383b1e1d3223153f).
5. Two plans for this change stopped unpublished. The first
   (3c11a10f) stopped in its safety step with the route's proof,
   plants, Store guards and malformed-exit controls passing: its
   cancellation control read 56 committed bytes against 16,
   because the preceding shared-source control's five committed
   rows stayed in the thread-local tile counter, which only the
   staged route's branch of the test had drained; one agreed
   test-only correction drained the counter and read exactly 16,
   but its added destination comparison was written in Rune
   source that the frontend refuses, so it never ran (archive
   sha256
   84a81f014a454e63a7f50175e5fd85bdbf61d491f4f1a48162601cb402268d24).
   The second (9b695469) stopped before any engine edit: its
   wall-time A/A had median 1.0329 and second-lowest pair 0.8898
   against a required 0.90 (archive sha256
   d5e403636e52a9f29bc5842f047b55904989a20e477d1ea2ca5691b9c24f3fa8).
6. Codex then measured the same e193a506 binary against itself
   with user-mode cycles on strix CPU 4. In the default `fused`
   protocol, 22 and 88 passes at 10,000,000 elements, two
   eleven-pair sessions had medians 0.997842 and 0.975779 with
   single pairs from 0.873 to 1.152; 88 and 352 passes gave
   1.033686 and 0.997349, and huge-page-backed allocation gave
   1.024633 and 0.996406, with single pairs still beyond 0.93 to
   1.07 in every session. Single-pair excursions persisted with
   longer windows and with huge pages, but the score is the
   eleven-pair median, and the medians stayed within 0.976 to
   1.034. These sessions support testing a 15% reduction
   prospectively on the median; they do not establish a
   false-pass rate near the limit, and the in-place diagnostic
   of Problem 3 is an estimate, not evidence for a candidate.

## Decision

1. Only the tiled two-source F64 writer of ADR 0413 changes, and
   only when the compile-time write-only proof of ADR 0418,
   extended to two sources, establishes that every path of the
   native region that can store, the prefix, the in-native
   scalar fallback and the exit materialization included, never
   loads from the destination and stores only at the induction,
   in order from the tile's row zero. AXPY and `cumsum` keep
   their routes; writes below 65,536 elements and every shape
   the proof does not admit keep the staged or checked route
   unchanged.
2. On that route the native call receives the live destination's
   tile slice and both source slices, borrowed through safe
   disjoint splitting of the Store's slots, instead of a scratch
   buffer, so the scratch allocation, copy-in and copy-out are
   retired; the existing width and capacity admission guard
   stays. Before the first live store of each tile the driver
   settles everything that can refuse, as ADR 0418 does: the
   pending cancellation, the frame and Store state, the
   inequality of the destination's owner and each source's owner
   as a runtime Store check, the full extents of all three
   views, the absence of an active reader, the fuel split, the
   exact row range and the scalar handoff's prerequisites. The
   two sources may share an owner with each other. A refusal
   before generated code runs is distinguished from an actual
   call, with the sealed boundary's pre-entry `None` carried
   through the live route instead of being flattened into status
   zero as the cache path does for this writer today, and keeps
   today's fallback with the current tile untouched.
3. After an actual call the same validation runs. A valid exit,
   including a valid fuel exit, leaves exactly the validated
   rows stored, the untouched suffix keeps its bits, and a
   retained alias of the destination observes them. Every later
   failure stops the invocation with ADR 0418's internal error,
   its trusted slot, tile interval and last accepted checkpoint
   fuel, and poisons the region once; the failed tile's stores
   may stay visible. This extends ADR 0418's deliberate behavior
   change to this one more writer and to nothing else.
4. The arithmetic, its rounding and operand order, the charges,
   the exact store count, the generated code, the tile width and
   the threshold are unchanged.
5. Feasibility comes first, in this order, each a stop if it
   fails. First, a frozen comparison and scoring rule, fixed by
   hash before any engine edit: the user-mode cycle slope per
   element of `fused` at 10,000,000 elements, (C88 - C22) / (66
   x 10,000,000) from `perf stat` user-mode core cycles over the
   22- and 88-pass sources and exact checksums of the follower
   workload, with wall time recorded alongside, the
   production-default allocator, the base revision and its
   installed-runner SHA-256, the build recipe, the workloads and
   driver, eleven balanced paired rounds and their order, the
   bands and the stop rules, on idle strix CPU 4. Each later
   comparison is bound to its own candidate source revision and
   installed-runner SHA-256 before its first timed observation,
   and its receipt records both roles. Every count must be valid
   and not multiplexed, every slope positive and every checksum
   exact, and the receipt keeps every individual ratio. A fresh
   eleven-pair A/A of the base e193a506 runner against itself
   runs first; the record stops before any engine edit if its
   median paired ratio lies outside 0.95 to 1.05. Second, the
   proof, on the original and the optimized IR, admits the
   published `fused` region and rejects plants of a destination
   load in the prefix, in the scalar fallback and in the exit
   materialization, a store off the induction and an
   out-of-order store. Third, the safety controls: the same
   certified region refuses before the call when the destination
   shares an owner with `x` or with `y` through a distinct frame
   slot, and admits `x` and `y` sharing an owner with a distinct
   destination; end-to-end injections of a malformed status, pc
   and store count after real stores at the first and a later
   tile return the ordinary failure with the trusted slot,
   interval and checkpoint fuel, never replay, and leave exactly
   the visible writes of Decision 3; a refusal at the sealed
   boundary and at each Store guard leaves the tile unwritten
   and keeps the fallback; a cancellation after the first tile,
   with the tile counter drained immediately before cancellation
   is armed, records exactly that tile's committed bytes, and
   the whole destination afterwards, read from the test
   harness's Store rather than through Rune source, equals
   checked execution bit for bit, the written rows and the
   untouched suffix with its old bits included; and a valid fuel
   exit at every fuel of a small forced tile width leaves
   exactly the oracle's rows. Every control that reads the tile
   counter drains it first. Fourth, a byte witness that counts
   scratch allocation, copy-in and the actual
   scratch-to-destination copy-out separately from the existing
   committed-row counter, which stays positive on both routes:
   `fused` on this route allocates no scratch and has zero
   copy-in and zero copy-out, and below the threshold or when
   uncertified it allocates, copies in and copies out the same
   bytes as before. Fifth, one bounded prototype, measured in
   one fresh session of eleven pairs against the base, clears
   the limit: a measured median of the eleven paired
   candidate-over-base cycle slope ratios of at most 0.85. Every
   round needs a positive slope on both runners, and an
   incomplete or checksum-failing round invalidates the
   comparison. On a stop there is no scored gate and no final.
   The Results also report, unscored, `fused` at 65,536 and
   1,000,000 elements and the 100M `fused` whole program against
   Scala's published numbers.
6. No new engine value, payload variant, storage layout, sealed
   entry or dependency; the failure reuses ADR 0418's error
   detail. Any changed pinned function is confirmed in writing
   as an exact pair before the gate is scored, and every
   fixed-route row keeps its bands. One candidate, one scored
   gate.

## Controls

1. The A/A, the comparison and the limit of Decision 5, in the
   Results.
2. ADR 0413's full-output oracles and its raw and tiled
   every-fuel sweeps, seams, suffixes and aliases pass bit for
   bit, with fixtures whose old destination values are distinct
   from every computed value; on this route the replay
   expectations after a malformed result from generated code
   that ran are replaced by the stop. After a later tile's
   pre-call refusal the checked path resumes from the preceding
   accepted checkpoint, with its fuel, without touching or
   repeating an accepted tile.
3. The proof plants and the safety controls of Decision 5 are
   kept as tests, with the failure's detail checked.
4. The runtime refuses a destination that shares an owner with
   either source through a different slot, sources sharing an
   owner with each other are admitted, and the active-reader and
   short-source controls keep their pre-call refusals.
5. The byte witness, with its separate copy-out count, and a
   route witness of tiled `fused` against the small and
   uncertified staged cases are kept as tests, and every
   prefix's CLIF and VCode match their published captures.
6. `cumsum` and AXPY keep ADRs 0418 and 0419's routes and
   controls, and the other native kernels keep their routes and
   pass their controls.
7. One complete final on strix.
