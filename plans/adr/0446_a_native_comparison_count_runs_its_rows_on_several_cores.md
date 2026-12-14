# ADR 0446: A native comparison count runs its rows on several cores

Status: Proposed

Base: published f7c27592 (ADR 0445).

## Problem

1. ADRs 0444 and 0445 put `Array::sum()`, `Array::dot(y)` and
   the live AXPY and fused writers on several cores. The third
   kind of loop that can be split exactly is a count: a loop
   that adds one to an integer when a comparison holds. Adding
   ones gives the same total in any order, so the question is
   admission, overflow and fuel, not arithmetic order. On
   optiplex CPU 6 the installed runner built from f7c27592
   takes, in wall time per row, 1.214 ns at 1,000,000 rows,
   1.232 at 10,000,000 and 1.233 at 100,000,000 for `if x[j] < t
   { c += 1; }` over a packed `i64` array, and 1.420, 1.454 and
   1.415 for `if x[j] < y[j] { c += 1; }` over two (evidence
   REPORT.md 126b6c84, 0446 inventory). These loops are
   compute-bound on one core: they move 8 or 16 bytes per row at
   about 6.5 and 11 GB/s, far below what one core can read.
2. Callgrind on nano at f7c27592 followed the installed runner
   through these shapes. A count over a packed array whose
   condition is one comparison of an `i64` element with a scalar
   or with the same-index element of a second array, and an
   `f64` element compared with a scalar, enters
   `NativeRegion::call_pair` with read-only views and no
   destination. A count over a packed `bool` array uses its own
   prefix (`lower/count_prefix.rs`), already at about 0.10 ns
   per row, which a Rust calibration could speed up only 1.08
   times at 1,000,000 rows. An unconditional trip count runs
   scalar code. An explicit `i64` sum checks every intermediate
   addition, so `MAX + 1 − 1` fails at the first add, and the
   proof for adding ones does not cover it. A conjunction of two
   comparisons also reaches `call_pair`.
3. An unscored calibration on optiplex, std-only Rust outside
   rnx with the same loops, eight equal partitions on CPUs 0, 2,
   4, …, 14 (one logical CPU on each performance core) against
   CPU 6, spawning on each call: the scalar comparison ran 3.14
   times as fast at 1,000,000 rows, 4.17 at 10,000,000 and 3.30
   at 100,000,000; the comparison of two arrays 3.51, 2.72 and
   2.56. Rust's one-core loop is 4.0 and 3.7 times as fast as
   rnx's at 1,000,000 rows and 2.6 and 2.3 times at 100,000,000,
   so these ratios understate what eight rnx participants can
   gain while rnx stays compute-bound. At 100,000,000 rows the
   eight Rust participants reached 0.145 and 0.236 ns per row,
   about 55 and 68 GB/s; divided by rnx's one-core time that is
   0.118 and 0.167, a reference, not a bound.
4. The measurement host. ADR 0445 ran on strix, whose
   single-core timings are two-speed and needed 48 rounds and up
   to four hours per session (ADR 0445 Problems 6 and 7). The
   user granted optiplex (Intel Core i7-12700K, eight
   performance cores with two threads each, efficiency cores
   offline) for faster iteration. User-space counters were
   enabled on optiplex (`kernel.perf_event_paranoid = 2`, the
   setting strix has), so the launch wrapper's instruction
   ceiling works there on the performance-core counters; the
   offline efficiency-core cycles row duplicated the
   performance-core count and its instruction row was
   unsupported. An unscored A/A of the 0445 instrument there
   with that wrapper, eight rounds of the base against itself,
   passed every checksum and ceiling in 400 launches and gave
   half drifts of 0.200% and 0.165% for AXPY and fused on CPU 6
   at 100,000,000 rows and 0.514% and 0.109% on the eight-core
   set at 10,000,000, with every pair inside 1.02 in both
   directions on CPU 6 (counters/REPORT.md 9a4a9c80). Eight
   rounds of those four writer blocks took 11 minutes; a count
   session is costed in Decision 9.
5. Overflow and fuel. The sequential loop checks each addition
   and stops with an overflow error at the row that would exceed
   `i64::MAX`, and debits fuel per charged instruction, so a
   partial budget stops mid-scan. A parallel scan must therefore
   be admitted only when neither can happen inside the interval,
   and otherwise leave the call to today's code.

## Decision

1. Goal: in the checked engine with native code on, a native
   comparison count over a large interval may run its rows on
   several cores and leaves exactly the state its sequential run
   leaves: the count, the index, every scalar the loop writes
   including those of the last row and of the last matching row,
   the masks, the remaining fuel and every reported result. The
   loop shape is a zero-start forward scan with a strict `<`
   limit and a unit increment, whose body is one `if` on a
   comparison (`<`, `<=`, `>`, `>=`, `==` or `!=`) of one packed
   `i64` or `f64` element at the index with a loop-invariant
   scalar of the same type or with the same-index element of a
   second packed array of that type, and whose only write under
   the condition is `c += 1` on one `i64` local. Counts over
   `bool` arrays, unconditional trip counts, sums, conjunctions,
   loops with any other write and every non-native route keep
   their current code; a shape of this family that does not
   reach native code today is not added by this record.
2. Participants and budget, as ADR 0445 Decision 2: the caller
   always takes part; participants are 1 + min(helper slots
   acquired, min(the engine constant of ADR 0444,
   `std::thread::available_parallelism()`, the embedder's limit,
   the number of work units) − 1), with the embedder's limit
   read before discovery; counts share the seven helper slots of
   ADRs 0444 and 0445, never wait for one, and lose
   participants, never fail, on a failed discovery, no free slot
   or a failed thread creation. No host name, CPU list or
   per-host setting appears in production code.
3. Admission. A call takes the parallel path only when all of
   these hold before any row runs, and otherwise runs today's
   path unchanged: the shape of Decision 1, proven at compile
   time and sealed on the loaded region so that no analyzer runs
   per call; an inner scan of at least the threshold of Decision
   4, with 0 < n ≤ the length of every accessed array; a seed
   with headroom for the whole call: with P the remaining full
   scans the call can run (1 for a single scan), R = P × n
   representable and c ≤ `i64::MAX` − R, computed with checked
   arithmetic, and every private total and the checked join of
   Decision 5 fitting; remaining fuel covering the full
   completion of the call by the charges the region's proof
   states, including every false loop test, also checked (P × (n
   + 2) + 1 at the outer header for the exact two-charge nest);
   entry and charge patterns the proof does not state stay
   sequential; no pending cancellation and no armed sequential
   test seam, injection or cancellation hook; and every refusal
   the existing driver can make before generated code runs
   (types, lengths, owners, readers, room) settled once for the
   whole interval. If the loaded region spans an outer loop, the
   design note states which scan is split and proves that the
   count, index, limit and pass counter are distinct slots, that
   the pass and index increments cannot overflow, and that the
   arrays, the length and the scalar operand are invariant
   across passes, with zero remaining passes handled.
4. Threshold. The threshold counts the rows of one inner scan,
   never the total across passes. Below a fixed row count the
   scan stays sequential with no discovery and no thread;
   65,536-row intervals must stay sequential and must not slow
   down. The implementer chooses the threshold from measurement,
   at most 1,000,000 rows, and states it.
5. Work and result. Participants claim contiguous ranges
   dynamically after one initial range each; a range reserved
   for a helper that fails to start still runs exactly once.
   Each participant counts its ranges into a private total with
   its own frame and exit record and shares the read-only
   sources; nothing is published while helpers run. After every
   participant has joined, only the caller sums the totals in
   checked arithmetic, takes every other written scalar and mask
   from the last logical range and the last matching row,
   validates the exit as the sequential driver would, applies
   the state once and debits the sequential complete run's fuel.
   A call with no matching row leaves the count and every
   conditional write untouched. No thread, buffer, frame or
   record outlives the call, every helper slot returns on
   success, on a failed thread creation and on unwinding, and
   application scratch and the number of helpers are bounded,
   with both bounds in the design note.
6. Thread safety. The generated code is shared with helpers only
   through a lifetime-bound capability like ADR 0445's
   `WriterCode`, which borrows the loaded region, exposes no
   Store, VM, module or allocator, and keeps the executable code
   alive until every participant has joined; the design note
   states why the code is callable concurrently on shared
   read-only sources with private frames, for every shape
   Decision 1 admits.
7. Failures. Below admission, fuel, overflow and cancellation
   behavior is unchanged. After admission no state is visible
   until the join, but a malformed return, a failed range check
   or, in unwinding builds, a panic in any participant indicates
   invalid generated code: it is terminal, reported after every
   participant has joined through a truthful error for a count
   exit, not the packed write failure and not the
   interpreter-fallback path of `cache.rs`, with poisoning and
   no replay, with the deterministic precedence of ADR 0445 (a
   panic outside any range first, then the lowest failed range,
   then missing coverage, then final validation), and leaves the
   window and fuel as they were at admission.
8. Mechanism. The implementer's, after reading
   `region/cache.rs`, `commit.rs` `enter_pair`, the pair
   boundary, `lower/count_prefix.rs`, the exit validation and
   ADR 0445's scheduler and lease, chosen in a design note
   before any engine edit. No new engine value, payload variant,
   storage layout, language rule, ISA flag or dependency; a new
   error detail for the count exit of Decision 7 is allowed.
   Ordinary refusal before admission is unchanged.
   `rune::runtime::with_array_parallelism` governs counts too
   and its documentation says so. Any changed fixed-route pin is
   confirmed in writing as an exact pair before the gate is
   scored.
9. The comparison, frozen by hash before any engine edit in an
   rnx-bench follower, follows ADR 0445 Decision 9 except where
   stated. It runs on idle optiplex, built on strix, with native
   code on in every process: the wall-time slope per row between
   k and 4k passes of a program that runs the count over the
   whole array each pass, with expected checksums; each cell the
   median of three processes, each round running its order of
   four cells three times in succession; 24 rounds for every
   block in seeded adjacent pairs that fully reverse role and
   pass order. The roles are the installed runner built from
   f7c27592 and the prototype or candidate runner, with the same
   CPU set. The performance-core set is CPUs 0, 2, 4, …, 14.
   Inputs at 1,000,000 and 10,000,000 rows hold a frozen pattern
   for which half the rows match; at 65,536 and 100,000,000 rows
   the arrays are filled with constants for which every row
   matches, to keep process setup short. A block meets its limit
   L only if its median round ratio is at most L and at least 10
   of its 12 pair geometric means are strictly below L.
   Scored limits, for the scalar comparison `x[j] < t` and the
   two-array comparison `x[j] < y[j]` over `i64`:
   - on the performance-core set at 1,000,000 rows: each at most
     0.40;
   - on the same set at 10,000,000 and 100,000,000 rows: each at
     most 0.35;
   - on CPU 6 alone at 100,000,000 rows, and on the
     performance-core set at 65,536 rows: each at most 1.02.
   The limits are feasibility tests that leave room for rnx's
   per-range work and thread start: eight participants at rnx's
   one-core rate would measure 0.125 before overhead, and 0.35
   at 100,000,000 rows allows 0.432 and 0.495 ns per row,
   against the Rust references of Problem 3.
   Drift, as ADR 0445 Decision 9: the geometric half statistic
   decided exactly on the products of the round ratios, a cap of
   0.05 on a speedup block and 0.02 on a block limited to 1.02,
   and the cross-ratio exception for scored blocks only; the
   former half-median statistic, each role's own drift and the
   split rule of ADR 0443 are reported and never stop a session.
   Also frozen:
   - Before any timed run, the frozen scorer replays planted
     cases on 12-pair blocks: every planted case of ADR 0445
     Decision 9 that does not depend on block length, in both
     directions and with one missing process; and, in a scored
     block limited to 1.02 with synthetic 1,200 and 3,600 ms
     cells in both roles, the unperturbed block must pass
     without the exception; 150 ms added to two of three base
     long processes in both rounds of each of the first three
     pairs (a drift of 3.08% with a worst cross-ratio of 1.000)
     must pass by the cross-ratio exception; and the same block
     with 60 ms also added to two comparison long processes in
     one round of the last pair (worst cross-ratio 1.025, drift
     3.29%, median 1.000, 12 of 12 votes) must stop with drift
     as its reason.
   - First, a fresh A/A of the base runner against itself on
     optiplex for both comparisons: on the performance-core set
     at 10,000,000 rows with the median inside 0.95 to 1.05 and
     drift at most 0.08; and on CPU 6 at 100,000,000 rows and on
     the performance-core set at 65,536 rows, each with the
     median inside 0.98 to 1.02, the vote passing against 1.02
     for the ratio and for its reciprocal, and drift at most
     0.02, with no cross-ratio exception. The record stops
     before any engine edit otherwise. Pass counts are set per
     shape and size from measured process durations, starting
     from k = 100, 10 and 1 at 1,000,000, 10,000,000 and
     100,000,000 rows and about 1,024 at 65,536, and tuned for
     precision before the freeze; the follower states a
     whole-session budget of at most 45 minutes, counting every
     launch, diagnostic, preflight and warmup with measured
     input setup, before any timed run.
   - Unscored, in each prototype and candidate session, as short
     descriptive samples (one reversed pair, one process per
     cell, no votes or drift): CPU 6 alone at 10,000,000 rows,
     the 50% pattern at 100,000,000 rows on the performance-core
     set with k = 1, and all 16 logical CPUs allowed at
     10,000,000 and 100,000,000 rows; a descriptive sample that
     cannot be measured is reported unavailable. And a witness,
     apart from the timed processes, of how many participants
     counted rows in each scored shape, which must show more
     than one at 1,000,000, 10,000,000 and 100,000,000 rows on
     the performance-core set and exactly one on CPU 6 and at
     65,536 rows. An unscored sample never stops a session, but
     a failed scored preflight or witness does.
   - Every timed and diagnostic process runs through ADR 0445's
     frozen launch wrapper, which removes `PERF_BUILDID_DIR`
     inside the measured command and enforces a timeout and an
     instruction ceiling on the performance-core counters only,
     checked first in a preflight, so a gross fallback from
     native code fails instead of being timed; the ceiling does
     not exclude every fallback, which is what the witness is
     for.
   - A session that fails a limit, the drift check or the
     witness is not scored, returns to review and is never
     rerun. The complete final stays on strix.

## Controls

1. The A/A, the comparison, the limits and the unscored measures
   of Decision 9.
2. Exactness against the sequential run for every admitted
   comparison operator, element type and scalar or two-array
   form, signed zeros, infinities and NaNs in `f64` inputs and
   both ends of the `i64` range: forced participant counts from
   1 to the upper bound and beyond the number of ranges, at
   intervals around every range boundary and the threshold,
   including one partial range and fewer ranges than helpers
   under a test-only lowered threshold, with the count, the
   index, every written scalar, the masks and the remaining fuel
   compared, for no matches, all matches, a match only in the
   first row and only in the last row. A family member that is
   not native today, a conjunction, a `bool` count, an
   unconditional count and a sum stay on their current code with
   no discovery and no helper.
3. Overflow and fuel: a seed at `i64::MAX` with no match and
   with the first or the last row matching; seeds at `i64::MAX`
   − R and `i64::MAX` − R + 1, the latter with late overflow in
   the last pass and with sparse matches; a second input shorter
   than n; and a 65,536-row scan repeated past 1,000,000 total
   rows, which stays sequential; each giving the sequential
   outcome, including its overflow error and fuel; every budget
   around the full completion budget and representative smaller
   ones, each giving the sequential outcome and remaining fuel.
4. Failures: thread creation failing for the first, a middle and
   the last helper and for all of them; a panic injected in a
   helper and in the caller; a malformed return planted in the
   first, a middle and the last range and in two at once, a
   panic with a malformed return, missing coverage and a failed
   final validation, each with its deterministic terminal
   report, asserted end to end through the executor: the count
   error, actual poisoning, no replay, the window untouched and
   the admission fuel; a pending cancellation and armed test
   hooks keeping the call sequential; the embedder limit at 1,
   nested and restored after an error and after unwinding; a
   count and an ADR 0445 writer or an ADR 0444 reduction running
   concurrently and sharing the helper budget; and a process
   allowed one CPU creating no thread.
5. A Miri run of the scheduling, the partial totals and the join
   with a stand-in for the generated code, with the threshold
   lowered for the test, including a failed thread creation.
6. Every existing count, pair, selection, writer, reduction and
   embedding control keeps its outcome, every published prefix
   capture is byte-identical, and the native code of the `bool`
   count prefix and the selection loop is unchanged.
7. One complete final on strix.
