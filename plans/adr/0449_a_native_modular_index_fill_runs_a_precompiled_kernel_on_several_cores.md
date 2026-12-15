# ADR 0449: A native modular index fill runs a precompiled kernel on several cores

Status: Proposed

Base: published 7600dcd2 (ADR 0448 and its test fix).

## Problem

1. The `f64` inputs of the rnx-bench DuckDB showdown, the
   multi-core suites, the ADR 0445 writer fixtures and the Scala
   comparison are written by a fill loop over arrays from
   `Array::filled(n, 0.0)`. The showdown rungs write
   `x[i] = ((i * 37 % 8) as f64) * 0.5 - 2.0`, most of them with
   `y[i] = ((i * 11 % 32) as f64) * 0.5 - 8.0`; the other
   fixtures write `x[i] = ((i * 37 % 64) as f64) * 0.25 - 8.0`,
   alone or with the same `y`. On optiplex CPU 4 at 7600dcd2, a
   fresh process that fills the 100,000,000-row pair once takes
   466.67 ms, 162.56 ms with no fill pass, and each added pass
   300.47 ms, 3.005 ns per row; on CPUs 0–15 it takes 3.024 ns
   per row, because the fill runs on one core. The `x`-only fill
   takes 1.773 and 1.772 ns per row (0449 inventory, score.log
   baf59ff1). The published showdown slopes exclude this fixed
   cost; whole-process times do not.
2. The gap is per-row work. With GCC 15.2.0 and the showdown's
   flags `-O3 -march=native -ffp-contract=off -fopenmp`, C
   writes a pair row at 100,000,000 rows in 0.882 ns on one core
   without vectors, 0.710 ns on one core with AVX2 and 0.359 ns
   with eight threads, and an `x`-only row in 0.487, 0.489 and
   0.161 ns (reference.c dcfec923). The generated loop runs 85
   instructions per pair row and 53 per `x`-only row in its
   listings, and 86.35 and 54.30 are measured per row on the
   user counters. The pair listing shows two checked
   multiplications, a signed remainder correction, scalar
   conversions, separate charge and bounds branches, clamped
   addresses, stack traffic and a checked induction step
   (listing.tsv cccf0de5).
3. Today's route. The native fill route
   (`region/write_pair/fill.rs`, `region/commit/fill.rs`) admits
   a zero-start forward loop with a strict `<` limit, a unit
   increment after the last store, no array reads and one to
   four same-index stores to distinct packed `f64` arrays. It
   runs serially: below 65,536 rows it stages the whole loop and
   commits it, and from 65,536 rows it stores in 1,024-row live
   tiles. ADR 0445's parallel path admits only the pair and
   three-array writers (`region/cache.rs`), so fills stay on one
   core.
4. Why rows cannot simply be split. Rune's `i64` arithmetic is
   checked: `i * 37` may overflow before the remainder is taken,
   and a fault after j earlier stores of a row leaves exactly
   those j stores. Signed `%` follows the dividend, so a bit
   mask equals it only for a nonnegative product. At 100,000,000
   rows `37 * i` reaches 3,699,999,963 and exceeds `i32::MAX`
   from row 58,040,099, so 32-bit lanes need a proof about the
   full product.
5. Conversion. Cranelift 0.135.5 lowers an `I64X2` to `F64X2`
   conversion to two scalar `cvtsi2sdq`, while an `I32X4`
   widened to `F64X2` becomes one `cvtdq2pd` (probe.log
   546e2ee7). A residue below 2^31 converts exactly from a
   32-bit lane. The fill expression has four parameters, the
   multiplier, the modulus, the scale and the bias, so a
   precompiled function can evaluate every admitted loop. ADR
   0448 Decision 5 excluded a kernel because a precompiled
   function cannot evaluate an arbitrary stage expression; ADR
   0447 already selects precompiled AVX2 code at run time.
6. Scope. This record takes the smallest family that covers
   the indexed `f64` benchmark inputs: one or two stores of the
   modular form. It does not widen today's admission: at
   7600dcd2 a loop bounded by `x.len()`, or by a local copied
   from it, does not enter the fill route and stays outside.
   Three or four stores, row locals and arithmetic shared
   between stores, moduli that are not powers of two, signed and
   affine forms, plain casts of the index, `i64` destinations
   and `Vec` push builders belong to later records. The zero
   fill of `Array::filled` itself, most of the 162.56 ms above,
   is separate.
7. Hosts. Builds, the fixed-route gate, the corpus and the
   complete final run on nano, where a complete final passed at
   7600dcd2; timing runs on idle optiplex with runners built on
   nano. The DuckDB showdown found host-wide slow periods on
   optiplex (rnx-bench def7dca); the rnx-bench harness at
   8715c67 records throttle counters around each launch, and the
   inventory's 208 calibration launches saw no increase.

## Decision

1. Goal: in the checked engine with native code on, every loop
   that today's native fill route admits, that matches the
   family of Decision 2 and passes the guards of Decision 3,
   writes every row with a precompiled kernel, on one
   participant or several, and leaves exactly the state today's
   sequential route leaves: every stored value under Decision
   4's rule, the index, the final header flag, every scalar the
   loop writes, the masks, the remaining fuel and every reported
   result. Every other loop, including every loop the route
   admits outside the family, keeps its current code.
2. Family. Recognition is static. The loop has one or two
   stores, each `d[i] = v` with v of the form
   `((i * A % M) as f64) * S - B`, written in the store itself,
   where:
   - `i * A` may be written `A * i`, and `i` alone means A = 1;
     A is a positive `i64` literal;
   - M is an `i64` literal power of two from 1 to 2^31;
   - the multiplication by S is optional, with S on either side;
     the final term is optional and may be `- B` or `+ B`; S and
     B are `f64` literals or loop-invariant locals;
   - two stores may share a formula or differ, and their
     destinations are distinct, as today.
   The loop has no other statement than the stores and the
   increment. The sealed proof records each store's A, M, the
   operation order, and each S and B as literal bits or an
   invariant slot, so no analyzer runs per call. No program,
   benchmark name, modulus or coefficient is special-cased.
3. Guards. Guards are dynamic, checked once at entry before any
   row runs: the limit n is at least 1; for each store,
   A × (n − 1) ≤ `i64::MAX`, computed with checked arithmetic;
   every invariant S and B holds an `f64`; and every check
   today's route makes before any store (frame and Store state,
   owners, extents covering n rows, readers, room, slot types
   and, below 65,536 rows, the staging capacity) passes for the
   whole loop. Then every product i × A for 0 ≤ i < n lies in
   [0, A(n − 1)], so `%` equals the low bits of the product and
   every residue converts exactly. Any failed guard runs today's
   route unchanged, which raises at the same row and store what
   it raises today. A guard failure is never an error of its
   own. With A = 37 the guard holds for every n up to
   249,280,325,320,399,347.
4. Kernel and dispatch. Precompiled Rust in the engine, std
   only, following ADR 0447 Decision 3: AVX2 is detected once
   per process and never selected under Miri; safe typed-slice
   wrappers call isolated `unsafe`
   `#[target_feature(enable = "avx2")]` functions, each `unsafe`
   block with a safety comment. A portable variant with no
   target feature runs on processors without AVX2, in the forced
   portable test mode and under Miri. Both variants evaluate,
   for every row, the binary64 conversion of the residue, then
   the multiplication and the addition or subtraction in source
   order, each rounded on its own, with nothing contracted or
   reassociated. Every non-NaN result is bit-identical to
   today's, including the sign of zero, and every NaN result is
   a NaN: the existing NaN contract, which ADR 0431 Decision 2
   keeps. Cells the loop does not write keep their raw bits. The
   kernel stores into the destinations directly at every
   length, with no staging. It is compiled where the native fill
   route exists. No global ISA flag and no dependency are added.
5. Participants. Below ADR 0445's threshold, when no helper is
   leased, in a process allowed one CPU or under an embedder
   limit of 1, the kernel runs on the caller with no thread. At
   or above the threshold the call leases helpers from the
   shared budget of ADR 0445 Decision 2 and splits every
   destination once from its exclusive borrow at the same rows
   into disjoint jobs, one initial job per participant and the
   rest claimed dynamically; a job reserved for a helper that
   fails to start still runs exactly once. The design note
   states the job size and the bounds on helpers and scratch.
   `rune::runtime::with_array_parallelism` covers the fill and
   its documentation says so. No thread, buffer or job outlives
   the call.
6. Fuel and state. Charges are today's, (D + 1)n + 1 for D
   stores, computed with checked arithmetic. The kernel runs
   only when the remaining fuel covers the whole loop, no
   cancellation is pending and none of the existing sequential
   test seams, injection or cancellation hooks is armed, and the
   call then debits the fuel once; otherwise today's route runs
   unchanged, so every exhaustion and cancellation happens where
   and as it does today. The design note states for every cell
   the sequential run writes whether it comes from sealed facts
   and n or from bounded generated work, including the final
   header flag.
7. Failures. Behavior before admission is unchanged. A helper
   that fails to start is not a failure: its reserved job runs
   once on another participant. After admission rows may
   already be stored, so a failed validation and, in unwinding
   builds, a panic in any participant are terminal as in ADR
   0445 Decision 7: poisoning, no replay, reported after every
   participant has joined, the lowest failing row first and a
   panic outside any job before every job, with the admission
   fuel as checkpoint fuel. This also covers loops below 65,536
   rows, whose writes today's route stages. The guards rule out
   arithmetic faults inside the kernel.
8. Audit and mechanism. `tools/column/simd_shape.py` keeps its
   column and ADR 0447 names and checks, and adds a separate
   list of the new fill functions of both variants and their
   dispatch. It captures each function's instruction shape and
   fails closed when it changes. These functions are absent at
   7600dcd2, so their reference is the prototype capture,
   reviewed independently and pinned for the candidate. Each
   AVX2 kernel loop body shows a packed conversion from 32-bit
   lanes, the packed operations its form evaluates and no fused
   multiply-add; scalar tails are exempt. The portable variant
   and the dispatch contain no AVX instruction; the portable
   variant need not be vectorized and has no speed limit. No
   Python file is added to rnx. The mechanism is the
   implementer's, after reading the fill route, the live tile
   driver, ADR 0445's scheduler and helper lease, and ADR 0447's
   dispatch, chosen in a design note before any engine edit. No
   new engine value, payload variant, storage layout or language
   rule. Fixed-route instruction-count pins that change are
   confirmed in writing as exact pairs before the gate is
   scored.
9. The comparison, frozen by hash in an rnx-bench follower
   before any engine edit, follows ADR 0448 Decision 8 except
   where stated: idle optiplex, native code on in every process,
   runners built on nano, each cell the median of three process
   durations, the slope per row (wall at 4k passes − wall at k
   passes) / (3kn), which must be positive, 24 rounds as 12
   reversed pairs, and drift capped at 0.02 with ADR 0446's
   cross-ratio exception for scored blocks only. A block meets
   its limit L only if its median round ratio is at most L and
   at least 10 of its 12 pair geometric means are strictly below
   L. The roles are the base runner built from 7600dcd2 and the
   prototype or candidate runner, on the same program. Each
   program allocates its arrays once, runs the fill loop once
   per pass and folds one varying row of every destination into
   a checksum each pass. The forms are the showdown pair (`x`
   with M = 8 and `y`) and the `x`-only kernel fill (M = 64).
   Scored limits, candidate over base:
   - on CPU 4 alone at 10,000,000 and 100,000,000 rows, both
     forms: each at most 0.40;
   - on CPUs 0–15 at 10,000,000 and 100,000,000 rows, both
     forms: each at most 0.15.
   The limits are feasibility stops. At the inventory's base
   rates for 100,000,000 rows, 0.40 on CPU 4 allows 1.202 and
   0.709 ns per row against one-core C at 0.882 and 0.487, and
   0.15 on CPUs 0–15 allows 0.454 and 0.266 against eight-thread
   C at 0.359 and 0.161.
   Also frozen:
   - Before the frozen A/A or any comparison run, the frozen
     scorer replays planted cases and fail-closed plants are
     tested. A fresh A/A of the base runner against itself then
     covers all eight scored blocks: each median inside 0.98 to
     1.02, the vote passing against 1.02 for the ratio and its
     reciprocal, and drift at most 0.02. The record stops before
     any engine edit otherwise.
   - Pass counts are sized on the base only, before the freeze,
     and never retuned from candidate data; the follower states
     the wall time that 4k − k passes add for a role at each
     limit, and partitions the blocks into sessions of at most
     45 minutes, counting every launch, preflight and warmup.
   - Expected checksums are frozen for every program against an
     independent evaluation of its formulas.
   - Every launch records the throttle counters of its allowed
     CPUs before and after, as rnx-bench 8715c67 does; increases
     are reported, and never drop or rerun a sample.
   - A witness, apart from the timed processes, runs one pass of
     each scored form, size and CPU set: the base took today's
     serial fill route; the candidate ran the kernel over every
     row and job of that pass, with its AVX2 variant on
     optiplex, one participant on CPU 4 and more than one on
     CPUs 0–15. One pass of each form and size in forced
     portable mode and one with native code off produce the
     same checksums.
   - Unscored descriptive samples, one reversed pair each: both
     forms at 65,536 and 1,000,000 rows on CPU 4 and on CPUs
     0–15, and the fresh-process time of the pair at 100,000,000
     rows with zero passes and with one pass on both CPU sets,
     as direct medians rather than slopes; the inventory's C
     reference is reported beside them as context.
   - Every timed process runs through ADR 0446's launch wrapper
     with its timeout and an instruction ceiling frozen and
     tested on planted cases before the A/A. Counter launches
     run `perf ... -- env -u PERF_BUILDID_DIR`, and a small
     negative control shows that plain perf turns native code
     off. A session that fails a limit, the drift check or the
     witness is not scored, returns to review and is never
     rerun.

## Controls

1. The A/A, the comparison, the limits, the samples and the
   witness of Decision 9.
2. Exactness against today's sequential route with native code
   off and on, for the kernel in both variants: one store and
   two, equal and distinct formulas, each optional part present
   and absent, both operand orders, A = 1, 11, 37 and values
   near the guard, M = 1, 2, 8, 64 and 2^31; S and B as literals
   and as invariants, including non-dyadic values, signed zeros
   (`-0.0` times a positive residue with no B among them),
   subnormals, infinities and NaNs with varied payloads; lengths
   0 to 9, around every vector width and job boundary, 65,535 to
   65,537, both sides of the threshold and 1,000,000 through the
   executor; job seams that do not align with any period under
   a test-only lowered threshold; destinations starting at every
   8-byte offset within 32 bytes; forced participant counts from
   1 to the upper bound. Stored values under Decision 4's rule,
   the index, the header flag, every scalar, the masks and the
   remaining fuel are compared.
3. Guards: n of 0 and negative; with small n, the largest A for
   which A × (n − 1) fits `i64`, and that A plus one, where
   today's route faults at the last row after its earlier
   stores; two stores whose first fits and whose second
   overflows at the last row, where today's route stores the
   first and then faults; a product crossing `i32::MAX` inside a
   small array, such as A = 1,000,003 from row 2,148; a
   non-`f64` invariant S or B raising today's error at the same
   row; a short destination, an aliased pair, a stale handle, a
   reader of a destination and a refused staging capacity, each
   taking today's route with today's outcome.
4. Outside the family, each keeping today's route, outcome and
   listing: M of 0, −1, 3, 97, 2^32 and a variable modulus; A of
   0, negative or variable; `(i - 3) % 8`, an affine product,
   shifts, division and a plain cast; three and four stores; row
   locals and arithmetic shared between stores; reads, calls and
   carried values; overflow after each possible earlier store.
5. Fuel, below and at the threshold: the exact whole-loop budget
   running the kernel; one unit less, and every store and header
   seam of the first rows and of the last row including the
   final false header, each taking today's route with today's
   outcome; a pending cancellation and an armed hook keeping
   today's route; every report and diagnostic.
6. One participant: a process allowed one CPU, the embedder
   limit at 1 and every helper slot held by a concurrent ADR
   0444 reduction or ADR 0445 writer each run the kernel on the
   caller with no thread; the forced portable mode does the same
   with the portable variant.
7. Failures: a failed spawn, whose reserved job runs once and
   gives the successful result; reversed completion; and,
   terminal with Decision 7's report, a malformed job result and
   a panic injected in the caller, in a helper and in two jobs
   at once, above and below 65,536 rows; a Miri run of the
   portable kernel and of the scheduling with the threshold
   lowered for the test.
8. The audit of Decision 8, with a planted change to a kernel
   function's instruction shape, a planted fused multiply-add
   and a planted AVX instruction in the dispatch and in the
   portable variant each failing it.
9. Every existing fill, writer, reduction, count, iterator,
   selection and embedding control keeps its outcome. Existing
   fill controls that assert today's route and tile counts,
   including those for the benchmark shapes, run under a
   test-only seam that forces today's route and keep their
   checks; the same shapes also run unforced through the
   executor and must reach the kernel. Every published prefix
   capture is byte-identical, a `no_std` build passes, and one
   complete final runs on nano.
