# ADR 0447: A native comparison count uses a precompiled AVX2 kernel

Status: Proposed

Base: published aac5501e (ADR 0446).

## Problem

1. After ADR 0446 the comparison count is the one array
   operation in the published multi-core table where C still
   leads (rnx-bench 03546bd, optiplex, 100,000,000 rows, every
   row matching, one entry per full scan). On CPUs 0–15, `x[j] <
   t` over a packed `i64` array takes 0.158 ns per row against
   0.117 for C with OpenMP; `x[j] < y[j]` takes 0.240 against
   0.237. On CPU 4 alone rnx takes 1.096 and 1.410 ns per row
   against 0.348 and 0.504 for one-core C with SIMD.
2. The gap is instruction work. On optiplex CPU 4 at 1,000,000
   rows, measured on the performance-core user counters as the
   difference between 32 and 8 passes, each added row costs the
   whole process 36.018, 46.017, 38.018 and 48.017 instructions
   and 5.23, 6.75, 5.65 and 7.06 cycles for the `i64` scalar,
   `i64` two-array, `f64` scalar and `f64` two-array forms. GCC
   with `-O3 -mavx2 -ffast-math` and no OpenMP, its `f64` loops
   a throughput reference for finite inputs only, retires 1.25
   to 1.50 instructions per row in 0.53 to 1.14 cycles, five or
   six instructions for every four rows, with a vector compare
   and a vector subtraction of the mask (evidence clean.tsv
   bdc72cf7, 0447 inventory). Callgrind on nano counts 36, 46,
   38 and 48 instructions in the generated loop bodies, which
   account for more than 99.9% of the added instructions
   (loops.tsv 9f59a93a). These numbers isolate instruction work;
   they do not predict a proportional speedup at 100,000,000
   rows.
3. The generated loop runs in two places: inside every ADR 0446
   job and in the sequential path. When `parallel::acquire`
   declines, because the process is allowed one CPU, the
   embedder's limit is 1 or every helper slot is taken, the call
   returns to the generated sequential loop. A kernel used only
   inside jobs would leave the one-CPU rows of Problem 1
   unchanged.
4. The engine already selects precompiled AVX2 code at run time:
   `Engine::new` in `experimental_column_primitives.rs` detects
   AVX2 once with `std::is_x86_feature_detected!`, has a forced
   scalar mode, never selects AVX2 under Miri and calls isolated
   `#[target_feature(enable = "avx2")]` functions whose
   instruction shapes `tools/column/simd_shape.py` captures and
   checks. No global ISA flag is set.
5. Scope. `x.sum()` and `x.dot(y)` measure 0.116 and 0.234 ns
   per row on CPUs 0–15 against 0.118 and 0.236 for OpenMP, and
   the AXPY and fused writers 0.347 and 0.352 against 0.354 and
   0.383, near streaming throughput on optiplex; they carry ADR
   0444's fixed reduction order and ADR 0445's alias and store
   proofs, and belong to their own records. Counts below ADR
   0446's threshold of 1,000,000 rows keep the generated loop
   here.
6. The measurement host is optiplex, as for ADR 0446, built on
   strix. Sized from the inventory's process timings, one
   session of Decision 8 at its starting pass counts, including
   preflight, warmup, witnesses and descriptive samples, fits
   well within 45 minutes.

## Decision

1. Goal: in the checked engine with native code on, every call
   that ADR 0446 admits runs every pass and counts its rows with
   a precompiled AVX2 kernel when the processor supports AVX2,
   with one participant or several, apart from any bounded final
   range that the design note gives to generated code for the
   final state, and leaves exactly the state its sequential run
   leaves: the count, the index, every scalar the loop writes
   including those of the last row and of the last matching row,
   the masks, the remaining fuel and every reported result. The
   family is ADR 0446's: a zero-start forward scan with a strict
   `<` limit and a unit increment whose body is one `if` on `<`,
   `<=`, `>`, `>=`, `==` or `!=` between one packed `i64` or
   `f64` element at the index and a loop-invariant scalar of the
   same type or the same-index element of a second packed array
   of that type, with `c += 1` on one `i64` local as the only
   conditional write, standalone or in ADR 0446's outer pass
   nest. ADR 0446's admission, threshold, participant rule,
   32,768-row jobs that run every pass, overflow headroom, fuel
   charges, failure precedence and coverage limits are
   unchanged. Shapes ADR 0446 does not admit, sums, dot
   products, writers, `bool` counts and every non-native route
   keep their current code.
2. One participant. A call that passes admission but acquires no
   helper runs the kernel on the caller alone, with no thread
   created, instead of returning to the generated sequential
   loop. Without AVX2 it returns to that loop exactly as at
   aac5501e. The participant count of ADR 0446 Decision 2 is
   unchanged. `rune::runtime::with_array_parallelism` limits
   threads, not the kernel, and its documentation says so.
3. Kernel and dispatch. Precompiled Rust in the engine, std
   only, following `Engine::new`: detection of AVX2 once per
   process, a forced portable mode for tests, safe typed-slice
   wrappers around isolated `unsafe` `#[target_feature(enable =
   "avx2")]` functions, each `unsafe` block with a safety
   comment. The kernel is compiled only on Linux x86_64 with
   native code and std and not under Miri; every other build
   keeps its existing route. On a build with the kernel, a
   processor without AVX2 and the forced portable mode run ADR
   0446's generated jobs when helpers are leased and the
   generated sequential loop otherwise, exactly as at aac5501e.
   No global ISA flag and no dependency are added, and no
   two-lane SSE path is part of this record. For every input the
   kernel decides each relation as the generated code does,
   including NaNs (every relation false except `!=`, which is
   true), signed zeros, infinities and both ends of the `i64`
   range; the design note names the instruction and predicate
   used for each relation and type.
4. Proof and state. The proof ADR 0446 seals on the loaded
   region also records the relation, the element type, the
   operand order and the second operand: a second array, which
   may be the first one again, a literal with its bits, or a
   loop-invariant slot with its guard, so that no analyzer runs
   per call. The design note states, for every admitted shape,
   how each cell the sequential run writes is obtained: from
   sealed facts, from the original frame and the input slices,
   or from bounded generated work. A count alone cannot locate
   the last matching row, so the note proves the cells written
   only by the last matching row when the final range has no
   match, and that a call with no match leaves the count and
   every conditional write untouched. Every applicable range
   check of ADR 0446 is kept, including the partial bounds and
   divisibility, coverage, masks, canonical payloads, indices
   and fuel; a check may be replaced by a proof only for a field
   that a typed kernel result lacks by construction, and any
   generated return is validated as before. The caller still
   checks full range coverage and every per-range and total
   count against the headroom, and validates and applies the
   reconstructed frame and exit record through the existing
   commit path. Fuel is debited as in ADR 0446, n + 1 for one
   scan and P(n + 2) + 1 at the outer header of the nest, and
   the overflow headroom rule is unchanged.
5. Failures. A malformed generated return, a failed range check,
   missing coverage or a failed final validation behaves as in
   ADR 0446 Decision 7. A panic in a participant running the
   kernel is terminal in the same way: the same error detail,
   the same precedence, poisoning, no replay, and the window and
   fuel as they were at admission.
6. Audit. The protected-shape audit of
   `tools/column/simd_shape.py` keeps its existing names and
   prefix for the column captures that import them, and adds a
   separate list of the new AVX2 count functions and a dispatch
   isolation check, tested in `tools/column/test_simd_shape.py`;
   it captures each new function's instruction shape and fails
   closed when it changes. These functions are absent at
   aac5501e, so their reference is the reviewed prototype
   capture, pinned for the candidate; the capture shows a vector
   compare and a vector accumulation in each kernel loop.
   Dispatch isolation is checked on the dispatch and wrapper
   functions as well: no AVX instruction is reached before
   detection. The existing audits of generated code are
   unchanged. No Python file is added to rnx. Any changed
   fixed-route pin is confirmed in writing as an exact pair
   before the gate is scored.
7. Mechanism. The implementer's, after reading
   `lower/counts.rs`, `commit/counts.rs` and its scheduler, the
   helper lease, `CountCode` in the boundary, `region/cache.rs`
   and `experimental_column_primitives.rs`, chosen in a design
   note before any engine edit. No new engine value, payload
   variant, storage layout or language rule.
8. The comparison, frozen by hash before any engine edit in an
   rnx-bench follower, follows ADR 0446 Decision 9 except where
   stated. It runs on idle optiplex, built on strix, with native
   code on in every process. Each program enters the count once
   per full scan, and the outer loop adds `j % n`, zero at exit,
   to its pass counter so that passes cannot be combined; every
   row matches. The roles are the installed runner built from
   aac5501e and the prototype or candidate runner, with the same
   CPU set. A block meets its limit L only if its median round
   ratio is at most L and at least 10 of its 12 pair geometric
   means are strictly below L.
   Scored limits:
   - on CPU 4 alone at 1,000,000 rows, for `i64` and `f64`,
     scalar and two-array: each at most 0.35;
   - on CPU 4 alone at 100,000,000 rows, for `i64` scalar and
     two-array: each at most 0.50;
   - on CPUs 0–15 at 100,000,000 rows: `i64` scalar at most 0.90
     and `i64` two-array at most 1.02.
   The limits are feasibility tests. At 1,000,000 rows the C
   cycles of Problem 2 are 0.094 to 0.166 of rnx's, so 0.35 is
   at least twice C's ratio; over 31 ranges per pass it leaves
   about 40,000 to 47,000 cycles per range beyond the C loop. At
   100,000,000 rows on CPU 4, 0.50 allows 0.548 and 0.705 ns per
   row against one-core C at 0.348 and 0.504. On CPUs 0–15, 0.90
   allows 0.142 ns per row against OpenMP at 0.117; the
   two-array count already matches OpenMP's rate and must not
   slow down.
   Drift as ADR 0446 Decision 9: a cap of 0.05 on a speedup
   block and 0.02 on the block limited to 1.02, with the
   cross-ratio exception for scored blocks only.
   Also frozen:
   - Before any timed run, the frozen scorer replays every
     planted case of ADR 0446 Decision 9 on 12-pair blocks, and
     an A/A case: a CPU 4 speedup block that passes the relaxed
     A/A test but fails the reciprocal vote or the 0.02 drift
     cap must stop the A/A.
   - First, a fresh A/A of the base runner against itself on
     optiplex for all eight scored blocks: on CPU 4 and for the
     two-array count on CPUs 0–15, each with the median inside
     0.98 to 1.02, the vote passing against 1.02 for the ratio
     and for its reciprocal, and drift at most 0.02 with no
     cross-ratio exception; for the scalar count on CPUs 0–15,
     the median inside 0.95 to 1.05 and drift at most 0.08. The
     record stops before any engine edit otherwise. Pass counts
     are set per block from measured process durations, starting
     from k = 128 at 1,000,000 rows, 2 on CPU 4 at 100,000,000
     rows, and 16 for the scalar and 12 for the two-array count
     on CPUs 0–15 at 100,000,000 rows, and tuned for precision
     before the freeze; the follower states a whole-session
     budget of at most 45 minutes, counting every launch,
     diagnostic, preflight and warmup with measured input setup,
     before any timed run.
   - Unscored, in each prototype and candidate session, as short
     descriptive samples (one reversed pair, one process per
     cell, no votes or drift): the half-matching pattern at
     1,000,000 rows on CPU 4 for both `i64` forms, 10,000,000
     rows on CPUs 0–15 for both `i64` forms, both nested forms
     at 100,000,000 rows on CPUs 0–15 and 65,536 rows on CPU 4.
     And a witness, apart from the timed processes, that in
     every scored shape the kernel counted every row of every
     pass outside any bounded final range given to generated
     code, with exactly one participant on CPU 4 and more than
     one on CPUs 0–15, and that a runner in forced portable mode
     counted them with generated code. An unscored sample never
     stops a session, but a failed scored preflight or witness
     does.
   - Every timed and diagnostic process runs through ADR 0446's
     launch wrapper with its timeout and instruction ceiling.
     The ceiling is frozen and tested on the base and on planted
     cases before the A/A, and the preflights of the prototype
     and candidate sessions check the accelerated code under
     that unchanged ceiling. The ceiling cannot tell generated
     code from the kernel; the witness, run in the exact wrapper
     environment, does.
   - A session that fails a limit, the drift check or the
     witness is not scored, returns to review and is never
     rerun. The complete final stays on strix.

## Controls

1. The A/A, the comparison, the limits, the unscored samples and
   the witness of Decision 8.
2. Exactness of the kernel against the generated sequential run
   and against forced portable mode, for every relation, both
   element types and every second operand (literal, invariant
   slot, second array, the same array twice), standalone and
   nested: no matches, all matches, a match only in the first or
   only in the last row, and mixed patterns, each where the
   relation and operands can produce it (`x[j] < x[j]` never
   matches for `i64` and `x[j] == x[j]` always does); lengths
   around every vector width, every range boundary and the
   threshold, with tails; slices starting at every 8-byte offset
   within 32 bytes; signed zeros, infinities, NaNs with varied
   payloads and both ends of the `i64` range; forced participant
   counts from 1 to the upper bound; at production thresholds
   through the executor and, for range boundaries and small
   tails, under a test-only lowered threshold, each case stating
   which; with the count, the index, every written scalar, the
   masks and the remaining fuel compared.
3. One participant: a process allowed one CPU, the embedder
   limit at 1, and every helper slot held by a concurrent ADR
   0444 reduction or ADR 0445 writer each run the kernel on the
   caller with no thread; in forced portable mode the same calls
   take today's path with no thread.
4. ADR 0446 Controls 3 and 4 keep their outcomes in kernel and
   in forced portable mode, and a panic injected in a range
   running the kernel gives the terminal report of Decision 5.
5. A Miri run of the scheduling and the join with a portable
   stand-in for the kernel, with the threshold lowered for the
   test.
6. The audit of Decision 6, with a planted change to a kernel
   function's instruction shape and a planted AVX instruction in
   a dispatch function each failing it.
7. Every existing count, pair, selection, writer, reduction and
   embedding control keeps its outcome, every published prefix
   capture is byte-identical, the native code of the `bool`
   count prefix and the selection loop is unchanged, and a
   `no_std` build passes.
8. One complete final on strix.
