# ADR 0445: The live native AXPY and fused writers run their rows on several cores

Status: Proposed

Base: published d7442315 (ADR 0444).

## Problem

1. ADR 0444 put `Array::sum()` and `Array::dot(y)` on several
   cores. The native writers that store a packed array in place
   still run on one core. On strix CPU 6 the installed runner
   built from d7442315 takes, in wall time per row, 0.272 ns for
   AXPY and 0.398 ns for the two-source fused writer at
   1,000,000 rows, 0.667 and 0.818 at 10,000,000 and 0.695 and
   0.846 at 100,000,000 (evidence REPORT.md f685a2a3, 0445
   inventory and calibration). The user's goal for this sequence
   is to win the rnx-bench comparisons, whose
   100,000,000-element AXPY and fused programs run these
   writers.
2. An unscored calibration on strix at d7442315, std-only Rust
   outside rnx, spawned its workers on each call, had the caller
   take work, gave each participant one initial chunk and let
   the rest be claimed dynamically, with chunks of at most
   16,384 rows. Against one participant on the performance-core
   set (CPUs 0 to 7 and 10 to 15), eight participants measured:
   AXPY 2.76× at 1,000,000 rows, 1.76× at 10,000,000 and 1.45×
   at 100,000,000; fused 2.98×, 1.84× and 1.70×. Seven
   participants were slightly faster than eight at 1,000,000. At
   65,536 rows on the performance-core set every
   multi-participant run was slower than one, by about 1.6 to
   5.3 times across 2, 4, 7 and 8 participants for AXPY and
   fused. With every online CPU allowed, eight participants were
   slower than on the performance-core set at every size. These
   are Rust rates without fuel, tile validation or any rnx call;
   their logical throughput is an estimate of what the hardware
   gives, not a ceiling, and not a prediction of what rnx will
   gain.
3. Which writers can be split exactly. Every certified fixed-row
   packed writer uses an F64 destination, a zero start, a strict
   `<` limit, a unit increment after the last store and the same
   index for every array access. AXPY (`y[i] = y[i] + a * x[i]`,
   through the write-pair entry) and the two-source write-only
   writer (`z[i]` from `x[i]` and `y[i]` by F64 arithmetic,
   negation, copies and invariants, through the write-three
   entry; the fused `z[i] = x[i] * y[i] + x[i]` is a subset) are
   row independent: each row reads only its own index and writes
   only its own index, with no carried value. With a fuel budget
   that covers the whole interval, 2n + 1 for these entries,
   their only early exits are fuel and a malformed return; F64
   arithmetic retries nothing. Of these, only AXPY and the exact
   fused shape run on the live route: the live audits
   (`experimental_native/lower.rs`, `audit/axpy.rs`,
   `lower/fused_prefix.rs`) admit the writer prefix and the
   exact `x`, `y`, multiply, `x`, add pattern, and every wider
   certified two-source expression, such as `(x[j] - y[j]) *
   factor`, runs staged. The fill writers of ADRs 0431 and 0432
   admit checked integer addition, subtraction, multiplication,
   negation, division and remainder, which can fault in the
   middle of an interval even with complete fuel, and their
   promise that rows before a fault are stored and later rows
   keep their old bits cannot hold if later rows were written
   first. The carried writer (`cumsum`) has a sequential
   dependency.
4. The native region is bound to its thread: `NativeRegion`
   holds a raw pointer and a non-`Sync` JIT module
   (`experimental_native/boundary.rs`), and the tile drivers own
   the Store, the VM window and the call closure exclusively.
   The generated code itself uses only its argument memory, a
   private stack and read-only constants: each call receives a
   mutable `i64` frame, a mutable exit record (fuel, status,
   exit id, resume PC, written and type masks), the destination
   slice and the source slices, each with its length. On the
   live route (ADRs 0418, 0433 and 0441), which starts at
   intervals of 65,536 rows, the destination is stored in place
   in tiles of 16,384 rows, or 1,024 when the snapshot capacity
   is tight, the driver validates each call's exit, conserves
   fuel, applies scalar writes to the VM window and keeps the
   header state as the checkpoint for the next tile.
5. ADR 0444's candidate session stopped on its drift check
   (5.82% against 5%) while every median and pair vote passed;
   the drift sat almost entirely in the sequential base runner,
   whose processes on strix run at two speeds a few percent
   apart, and it was accepted only by a recorded exception. A
   drift bound on the candidate-over-base ratio of a speedup
   block measures the base runner's speed mixture as much as the
   candidate.
6. A first signing of this record (a94de005, kept as
   refs/claude/0445-plan-stopped) stopped at its fresh A/A
   before any engine edit: on CPU 6 at 100,000,000 rows the base
   runner against itself gave a median fused ratio of 0.977,
   below 0.98, and a reciprocal vote of 9 of 12; the other five
   blocks passed. Its long-window processes followed a sawtooth,
   their wall time falling by about 150 ms from about 4,500 ms
   and jumping back about every 40 seconds, with user cycles
   tracking wall time (r 0.994) at constant instructions; the
   AXPY block showed the same pattern and passed. Each round
   took about 35.5 seconds and ran each cell's three processes
   back to back, about 13 seconds for a long cell and 4.4
   seconds for a short one, so the reversed pairs aliased
   against a period close to the round length. An unscored
   qualification (evidence REPORT.md 3d77c535) left the cause
   unattributed: 88 back-to-back long-window processes on CPU 6
   showed no such jumps, each process interval recorded 1,141
   system-wide huge-page fault allocations, no fallback and no
   direct compaction stall. Replaying the saved trace over 4,096
   starting phases, the fused block passed the A/A in 58% of
   phases as run and 99% with each round's order run three times
   in succession, and one unscored A/A of that block with the
   interleaved order gave a median of 0.996, votes of 12 of 12
   both ways and a drift of 0.25%.
7. The second signing (ed7d9095, kept as
   refs/claude/0445-plan-stopped-2) passed its A/A and stopped
   at its prototype session, which is unscored and not evidence
   for this record. Every median and vote passed; the one error
   was the drift of the CPU 6 fused 100,000,000-row block, 2.29%
   against 2% with a worst cross-ratio of 1.046, over a median
   of 0.987 and a vote of 12 of 12. In that block's long-window
   processes the prototype ranged from 4,318 to 4,457 ms, 70 of
   72 below 4,343, while the base runner, interleaved in the
   same stream, ranged from 4,325 to 4,512 ms, with 25 of its
   first 36 launches above 1.02 times its own minimum and 11 of
   its last 36; wall time tracked cycles at constant
   instructions and clock. An unscored qualification on CPU 6
   (evidence qual4/REPORT.md 7af3beda) interleaved 20 launches
   each of the base runner, a second clean build of d7442315
   with a different SHA-256 and the prototype. Both d7442315
   builds had isolated slow launches and the prototype none; the
   slow launches carried extra load-bound cycles, L1D and L2
   misses and 36,000 to 54,000 completed dTLB walks against a
   median near 7,700. No recurring sawtooth appeared, and the
   cause is unattributed. Replaying the stopped block's pairs in
   resampled runs of 1, 3 and 6 pairs (evidence
   precision/REPORT.md fe4a3dea, 20,000 draws per model), the
   half-median drift statistic would still stop in about 4% to
   11% of draws at 24 pairs, and geometric half means in under
   1%; when each half keeps drawing from its own observed
   regime, in runs of 1 and 3 pairs, about two thirds of draws
   stop with medians and one third with geometric means. These
   are conditional sensitivities on one trace, not predictions.

## Decision

1. Goal: on the live route, an AXPY or exact fused writer call
   over a large interval may run its rows on several cores, in
   the checked engine with native code on, and leaves exactly
   the state its sequential live run leaves: every stored bit,
   the remaining fuel, the loop's final scalar state and every
   reported result. The live audits are not widened, and the
   proof that admits a call must exclude the carried writer's
   pair. Wider certified two-source expressions, which run
   staged, the fill writers, the carried writer, the staged
   route, intervals below the threshold, native code off and
   stock Rune keep their current code.
2. Participants and budget. The calling thread always takes
   part. The participants of a call are 1 + min(the helper slots
   acquired, min(the engine constant of ADR 0444,
   `std::thread::available_parallelism()`, the embedder's limit,
   the number of work units) − 1), with the embedder's limit
   read before discovery. Writers and the reductions of ADR 0444
   draw helper slots from the same budget within one library
   copy, and a call never waits for a slot. A failed discovery,
   no free slot and a failed thread creation leave fewer
   participants, down to the caller alone, never an error. A
   process allowed one CPU never creates a thread. No host name,
   CPU list or per-host setting appears in production code.
3. Admission. A call takes the parallel path only when all of
   these hold before any row runs, and otherwise runs today's
   path unchanged: it is an AXPY or exact fused live call, never
   the carried writer's, and the live route is chosen for it
   under today's audits and admission guards; its interval is at
   least the threshold of Decision 4; the remaining fuel covers
   the entry's full completion budget, the proof's charges for
   the interval plus one, computed with checked arithmetic (2n +
   1 in production); no cancellation is pending and none of the
   existing sequential test seams, injection or cancellation
   hooks is armed (the new parallel controls and the witness are
   not such hooks); and every refusal the live driver can make
   before generated code runs (frame and Store state, owners,
   extents, readers, room, slot types) has been settled once for
   the whole interval.
4. Threshold. Below a fixed row count the call stays sequential,
   with no discovery and no thread; intervals of 65,536 rows
   must stay sequential and the measured 65,536-row shapes must
   not slow down. The implementer chooses the threshold from
   measurement, at most 1,000,000 rows, and states it.
5. Work and result. The interval keeps exactly the sequential
   run's tile boundaries and width. Participants claim tiles
   dynamically after one initial tile each; a tile reserved for
   a helper that fails to start still runs exactly once. Each
   call of generated code gets that participant's own frame and
   exit record, a disjoint subslice of the destination split
   once from the exclusive borrow, and the matching source
   subslices, shared read-only, with the fuel offer the
   sequential driver makes for that tile. Stores are live as
   each tile runs. Before reusing its frame, a participant runs
   the full pure checks of each tile's exit (exit site and
   status, masks, prefix, canonical cells and fuel) and keeps
   only its lowest invalid row range, so no per-tile result is
   retained. Only the caller makes the final decision, validates
   and applies the scalar state and the VM window, and conserves
   fuel, after every participant has joined. The loop's final
   scalar state, including the final header flag, the masks, the
   index and every scalar the body writes, is taken from the
   last logical tile, never the last to finish, and the
   remaining fuel is the sequential complete run's. No thread,
   buffer, frame or record outlives the call, and every helper
   slot returns on success, on a failed thread creation and on
   unwinding. Application-owned scratch and the number of
   helpers are bounded, and the design note states both bounds.
6. Thread-safety boundary. A narrowly scoped capability may call
   the sealed entry of one loaded region from helper threads for
   the duration of one call. It carries only what the call
   needs, exposes no Store, VM, module or allocator, keeps the
   executable code alive and unchanged until every participant
   has joined, and states its safety argument in the design
   note: why the generated code is callable concurrently on
   disjoint destination subslices and shared sources, and why
   that holds for every shape the live audits admit.
   `NativeRegion` itself stays bound to its thread.
7. Failures. Fuel and cancellation behavior below admission is
   unchanged. After admission, rows may already be stored when
   anything fails, so every failure is terminal, as a live write
   failure with poisoning and no replay, reported only after
   every participant has joined: a malformed return or a failed
   tile check in any participant, and, in unwinding builds, a
   panic in any participant. An aborting build aborts as any
   panic does. Precedence is deterministic: the failure in the
   tile with the lowest first row is reported, and a panic
   outside any tile ranks before every tile. The report carries
   the call's admission fuel as its checkpoint fuel. Its
   reported interval, checkpoint fuel and the set of rows
   already stored can differ from the sequential run's, as ADR
   0441 Decision 3 allows for a wider tile; the Results state
   this.
8. Mechanism. The implementer's, after reading the live tile
   driver (`region/commit/staged_tiles.rs`), the write-pair and
   write-three entries, the boundary, the exit validation and
   ADR 0444's reducer and budget, chosen in a design note before
   any engine edit. No new engine value, payload variant,
   storage layout, language rule, ISA flag or dependency. The
   embedder control of ADR 0444 governs these calls too, and its
   documentation says so; it stays the only public surface for
   parallel work. Any changed fixed-route pin is confirmed in
   writing as an exact pair before the gate is scored.
9. The comparison, frozen by hash before any engine edit in an
   rnx-bench follower, follows the instrument of ADR 0444
   Decision 9 except where stated: on idle strix, the wall-time
   slope per row between k and 4k passes of a program that runs
   the writer over the whole array each pass, with expected
   checksums; each cell the median of three processes, with each
   round running its order of four cells three times in
   succession so that a cell's three processes are spread across
   the round rather than run back to back; 48 rounds for each
   1,000,000-, 10,000,000- and 65,536-row block and each
   100,000,000-row block on CPU 6, and 24 for each
   100,000,000-row block on the performance-core set, in seeded
   adjacent pairs that fully reverse role and pass order; native
   code on in every process. The roles are the installed runner
   built from d7442315 and the prototype or candidate runner,
   with the same CPU set. A block meets its limit L only if its
   median round ratio is at most L and at least m of its pair
   geometric means are strictly below L, m = 10 of 12 and 18 of
   24.
   Scored limits:
   - on the performance-core set at 1,000,000 rows: AXPY and
     fused each at most 0.75;
   - on the same set at 10,000,000 rows: AXPY and fused each at
     most 0.70;
   - on the same set at 100,000,000 rows: AXPY at most 0.80 and
     fused at most 0.75;
   - on CPU 6 alone at 100,000,000 rows, and on the
     performance-core set at 65,536 rows: AXPY and fused each at
     most 1.02.
   The limits take the calibration of Problem 2 as an estimate
   and leave room for rnx's per-tile work: at the bandwidth
   eight Rust participants reached, rnx would measure about 0.30
   and 0.27 at 1,000,000 rows, 0.50 and 0.48 at 10,000,000 and
   0.59 and 0.52 at 100,000,000, for AXPY and fused.
   Drift. For each scored block and each A/A block, D is max/min
   − 1 of the geometric means of the round ratios of the
   complete pairs in the chronological first and second halves,
   decided exactly: with h pairs in each half and P1 and P2 the
   products of each half's 2h round ratios, taken as rationals
   of the integer durations, D exceeds a cap c exactly when
   max(P1, P2)/min(P1, P2) > (1 + c)^(2h). D above 0.05 on a
   speedup block or 0.02 on a block limited to 1.02 stops the
   session unless the block's worst observed cross-ratio, the
   largest candidate round slope over the smallest base round
   slope, is strictly below L and the block has no invalid or
   missing round, in which case no pairing of the observed
   rounds can change the decision and the drift is reported, not
   a stop. The former statistic, max/min − 1 of the half medians
   of the pair means, and each role's own drift are reported for
   every block and never stop a session. The split rule of ADR
   0443 runs on per-process wall time for every block, role and
   pass count and is reported with its cycle and off-CPU
   classification; splits do not stop a session.
   Also frozen:
   - Before any timed run, the frozen scorer replays the saved
     sessions of ADR 0444 offline with planted cases. It must
     stop on each of: comparison cells holding copies of the
     base durations multiplied by the limit plus 0.01; a passing
     median with m − 1 pair means below the limit; exactly m − 1
     pair means below L, one exactly L and the rest above, while
     the same block with the tie moved strictly below L passes;
     a drift of 6% on a speedup block whose worst cross-ratio is
     at or above L, while the same drift with a worst
     cross-ratio strictly below L passes; and a drift of 3% on a
     block limited to 1.02 under the same two conditions. Both
     directions and one missing process are exercised. Synthetic
     blocks of 1,430 and 4,330 ms cells in both roles check the
     drift statistic: with 120 ms added to two of three base
     long processes in both rounds of each of the first four
     pairs and 90 ms to two comparison long processes in the
     first round of the last pair, it must stop at 12 pairs and
     pass at 24; without the comparison spike, the cross-ratio
     exception must apply at 12; with the base spikes extended
     through the whole first half and the comparison spike kept,
     it must stop at both lengths; a uniform 3.1% slowdown of
     the comparison must stop; a single slow process in a cell
     must leave the cell median unchanged; and, in a block whose
     median and votes pass and whose worst cross-ratio is at
     least L, a product ratio exactly at (1 + c)^(2h) must pass
     while one just above it stops, in both directions.
   - First, a fresh A/A of the base runner against itself for
     both writers: on the performance-core set at 10,000,000
     rows, with the median inside 0.95 to 1.05 and drift at most
     0.08; and on CPU 6 at 100,000,000 rows and on the
     performance-core set at 65,536 rows, each with the median
     inside 0.98 to 1.02, the vote passing against 1.02 for the
     ratio and for its reciprocal, and drift at most 0.02. The
     wider band and drift bound apply only to the
     performance-core 10,000,000-row blocks: those limits keep
     margins of at least 0.17 over the estimates of the limits
     paragraph even after a 5% error. The cross-ratio exception
     does not apply to the A/A. The record stops before any
     engine edit otherwise. The pass counts on CPU 6 are chosen
     so that the shorter window is expected to take at least one
     second at base speed; that is a design target, never a
     filter. No result of a stopped session is reused.
   - Unscored, in each prototype and candidate session: CPU 6
     alone at 10,000,000 rows; every online CPU allowed at
     10,000,000 and 100,000,000 rows; and a witness, apart from
     the timed processes, of how many participants ran tiles in
     each scored shape, which must show more than one at
     1,000,000, 10,000,000 and 100,000,000 rows on the
     performance-core set and exactly one on CPU 6 and at 65,536
     rows. An unscored block never stops a session, but a failed
     witness does.
   - Every timed and diagnostic process runs through the frozen
     launch wrapper, which removes `PERF_BUILDID_DIR` inside the
     measured command and enforces a timeout and an instruction
     ceiling on every process, checked first in a preflight, so
     a run that falls back from native code fails instead of
     being timed.
   - A session that fails a limit, the drift check or the
     witness is not scored, returns to review and is never
     rerun.

## Controls

1. The A/A, the comparison, the limits and the unscored measures
   of Decision 9.
2. Exactness against the sequential live run, for AXPY and the
   exact fused writer, at both live widths: forced participant
   counts from 1 to the upper bound and beyond the number of
   tiles, at intervals around every tile boundary and the
   threshold, including a single partial tile and fewer tiles
   than helpers under a test-only lowered threshold that still
   takes the live route, a ragged last tile and a destination
   longer than the interval, with stored bits, remaining fuel,
   the final scalar state and the masks compared, and inputs
   holding signed zeros, infinities, subnormals and NaNs. A
   wider certified two-source expression stays staged and
   sequential, with no discovery and no helper.
3. Fuel: every budget around the full completion budget, 2n − 1
   through 2n + 2, and representative smaller ones, each giving
   the sequential live run's outcome, remaining fuel and stored
   rows.
4. Failures: thread creation failing for the first, a middle and
   the last helper; a panic injected in a helper and in the
   caller; a malformed return planted in the first, a middle and
   the last tile, and in two tiles at once, and a panic and a
   malformed return together, each with its deterministic
   terminal report; a pending cancellation and armed test hooks
   keeping the call sequential; the embedder limit at 1, nested
   and restored after an error and after unwinding; a writer and
   a reduction running concurrently on several threads sharing
   the helper budget; and a process allowed one CPU creating no
   thread.
5. A Miri run of the participant scheduling, the destination
   split and the join with a stand-in for the generated code,
   with the threshold lowered for the test, including a failed
   thread creation.
6. Every existing writer, tile, fill, carried, reduction and
   embedding control keeps its outcome, the fill and carried
   writers keep their native code byte for byte, and every
   published prefix capture is byte-identical.
7. One complete final on strix.
