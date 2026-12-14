# ADR 0448: Exact-length array iterators fuse f64 map chains into one pass

Status: Proposed

Base: published 41245327 (ADR 0447).

## Problem

1. The user's direction (2026-12-11, confirmed 2026-12-14) is
   that multi-core SIMD is the default for array work, and that
   the surface for guaranteed fusion is contiguous, exact-length
   array iterators such as
   `x.iter().zip(y.iter()).map(...).sum()` and `.collect()`,
   with a defined chunked order, while ordinary loops keep
   strict source order. No such surface exists at 41245327.
2. `std::num::Array` has ten functions: `from_i64_vec`,
   `from_f64_vec`, `from_bool_vec`, `filled`, `len`, `sum`,
   `dot`, index get and set, and `to_vec`
   (`modules/num/array.rs`). It has no `iter`, and `std::iter`
   has no `zip`; `collect` cannot produce an `Array`. `for v in
   x` over an `Array` is not lowered by the checked engine and
   fails in the stock VM.
3. So an element-wise result needs `Array::filled(n, 0.0)` and
   then a `while` loop that overwrites every row. A sum of an
   expression over rows, such as the `x[j] * y[j] + 0.5 * x[j] -
   y[j]` term of the rnx-bench pipeline, has no method and must
   be an ordered loop, which no core count can speed up (ADR
   0444 Problem 2). The pipeline also selects rows and counts
   them; this record covers only the unfiltered expression.
4. The parts exist separately. ADR 0440 and 0444 define
   `x.sum()` and `x.dot(y)` by chunks of 4,096 elements, eight
   lanes per chunk seeded with -0.0, a fixed lane tree and a
   fixed merge over chunks. `packed_array::reduce::dispatch`
   runs that order sequentially or calls `parallel::attempt`,
   whose participants call the same precompiled chunk functions.
   ADR 0445 runs the native AXPY and fused writers on several
   cores with leased helpers above a threshold of 1,000,000
   rows. The checked engine lowers direct `std::iter` chains
   (`lower/iter_terminals.rs`), refuses escaping ones, and calls
   each `map` closure per element through `Op::CallValue`;
   native regions refuse `Op::CallValue` and closures.
5. Scope. This record adds the smallest family one declaration
   covers: chains over one or two packed `f64` arrays of equal
   length, with zero or more `map` stages, ending in `sum()` or
   `collect()`. `filter`, `i64` and `bool` elements, more than
   two inputs, `next` and `for` loops over the iterator belong
   to later records. Ordinary loops, `x.sum()`, `x.dot(y)`, the
   native loop recognizers and every existing `std::iter` chain
   keep their code.
6. Hosts. ADR 0428 made strix the publication host. On
   2026-12-14 the user moved Rune work off strix, which is now
   shared with another team. Builds, the fixed-route gate, the
   corpus and the complete final run on nano, whose resource and
   tool checks for a complete final passed at 41245327
   (151,152,450,560 bytes free required, 14 job slots required
   and 16 derived); timing runs on optiplex. Every timed runner
   is built on nano.

## Decision

1. Surface. `Array::iter(self)` on an `f64` array returns a new
   library type, `std::num::ArrayIter`, an exact-length iterator
   over the array. It is not a `std::iter::Iterator`: it has no
   `next`, and its `sum` does not follow `Iterator::sum`'s
   left-to-right order.
   - `zip(self, other)`: `other` is an `Array` or an `ArrayIter`
     straight from `iter()`, and the two forms are equivalent.
     Both inputs must be `f64` arrays of equal length. `zip` on
     an iterator that already has a stage or a zip, or with a
     zipped or mapped `other`, raises an error naming the rule.
   - `map(self, f)` appends a stage. The first stage receives
     x[i], or the pair `(x[i], y[i])` for a zipped iterator;
     every later stage receives the previous stage's value.
     Every stage must return an `f64`.
   - `sum(self)` returns an `f64`; `collect(self)` returns a new
     `f64` `Array` of the same length. Both are defined with no
     stage: `x.iter().sum()` and `x.iter().collect()`. A zipped
     iterator with no stage has no terminal: `sum` or `collect`
     on it raises an error naming the rule, even at length zero.
   - Each function takes the iterator by value; using a consumed
     iterator raises the error Rune gives for any moved value.
   - Errors, all raised by the library at the operation that
     violates the rule, in evaluation order: `iter()` on an
     `i64` or `bool` array, raised before any later operand is
     evaluated; the `zip` rules, raised by `zip` after its
     operand is evaluated once, including `y.iter()` on a
     non-`f64` `y`, which fails at that `iter()`; a bare pair
     terminal; and the first stage result that is not an `f64`,
     raised at once even if a later stage would convert it. An
     empty input calls no stage and returns +0.0 or an empty
     array.
2. Inputs. An iterator holds shared handles to its input arrays,
   not copies, and does not consume them, so
   `x.iter().zip(x.iter())` and repeated iterators over one
   array leave it usable. A terminal reads its inputs when it
   runs, so a stored iterator observes every edit made to its
   inputs before its terminal is called. While a terminal runs
   it holds a shared borrow of every input; a stage that writes
   an input raises the access error Rune gives for a conflicting
   borrow, as the same code would fail to compile in Rust. Array
   lengths cannot change.
3. Results. Let v[i] be the value of the last stage at row i, or
   x[i] with no stage.
   - `sum()` adds the v[i] in ADR 0444's order exactly: chunks
     of 4,096 rows, lane `i mod 8` within a chunk seeded with
     -0.0, the lane tree `((a0+a1)+(a2+a3))+((a4+a5)+(a6+a7))`,
     the merge over chunks of `packed_array/reduce.rs`, and +0.0
     for an empty array. Results are bit-identical for every
     non-NaN result, including the sign of zero, and every NaN
     result is equivalent to every other regardless of payload,
     as ADR 0440 and 0444 Decision 1 define. Thus
     `x.iter().sum()` equals `x.sum()` and
     `x.iter().zip(y.iter()).map(|(a, b)| a * b).sum()` equals
     `x.dot(y)` in that sense.
   - `collect()` returns a new array z with z[i] = v[i],
     compared element by element under the same rule; with no
     stage it copies the raw bits of x, NaN payloads included.
     It never aliases an input.
   - Every stage operation is binary64 with its own rounding;
     nothing is contracted or reassociated.
   - The library path calls each stage once per row, in row
     order.
   The result and every semantic error are the same in the
   library path and in the checked fused pass with native code
   off and on, for any number of participants, when resources
   suffice.
4. Fusion. Recognition is static; guards are dynamic.
   - Eligible chains: a direct chain in one expression rooted at
     a call of `iter()` on a statically proven `Array` operand,
     whose `zip` operand, if any, is a proven `Array` or that
     operand's `iter()`, with at least one stage after a `zip`,
     whose every stage is a closure literal with one parameter,
     a binding or, in the first stage of a zipped chain only, a
     two-binding tuple pattern, whose body is a straight-line
     expression over its parameters, `f64` literals and captured
     locals not assigned after the chain starts, using `+`, `-`,
     `*`, `/` and unary `-`, with at most four stages, 32
     operations and eight captured locals in total. A parameter
     bound to a whole pair is not eligible. A proven operand is
     one in the checked engine's existing file-local `Array`
     operand domain, including its aliases and constructors; the
     result of an eligible `collect` joins that domain, so it
     can be indexed and iterated again. A call on an operand of
     unknown provenance keeps the checked engine's existing
     handling, so no `Vec`, user type or other `iter()` is
     intercepted, and the design note shows that this handling
     never holds an `ArrayIter`.
   - Guards, in the library's evaluation order: each receiver's
     kind at its `iter()`, before any later operand is
     evaluated; the `zip` operand evaluated once, then its kind
     at its `iter()` if present, then the `zip` rules at the
     `zip`; each closure's captures evaluated once where the
     closure is created; then, at the terminal before any
     charge, whether every capture is an `f64`. A failed kind or
     `zip` guard raises the library's error at that operation.
     When a capture is not an `f64`, the checked fused pass
     evaluates the stages row by row with ordinary checked
     operations and raises, at the same row, the error the
     library raises; an empty input evaluates no stage.
   - An eligible chain runs as one pass with no call per row and
     no intermediate array, with native code off and on. If
     native code cannot be generated for it, or a capture guard
     fails, the checked fused pass runs with the same results
     and charges.
   - Every other chain, including an iterator stored in a
     variable, passed or returned, is refused by checked
     lowering at compile time, so the program runs in the stock
     VM, as an escaping `std::iter` chain does today, for entry
     points that select their engine before execution; nothing
     is replayed after a run starts. The checked engine
     therefore never holds an `ArrayIter` value, and the library
     path runs only in the stock VM. The choice is made at
     compile time and is the same with native code off and on.
5. Execution. With native code on, the fused pass is generated
   code that evaluates the stages two rows per vector with the
   existing `F64X2` path.
   - `sum` keeps the eight lanes of each 4,096-row chunk and
     merges chunk results in the fixed order. It goes parallel
     under ADR 0444's threshold of 1,048,576 rows, participant
     rule and `with_array_parallelism` limit, with participants
     running the generated chunk code.
   - `collect` allocates the destination once without a separate
     fill pass and splits its rows across cores with ADR 0445's
     helper lease, job rules and threshold; it runs on the
     caller alone when no helper is leased.
   - `rune::runtime::with_array_parallelism` and its
     documentation cover both terminals.
   - No AVX2 kernel is part of this record: Cranelift emits no
     256-bit vectors, and a precompiled kernel cannot evaluate
     an arbitrary stage expression.
6. Fuel, cancellation and failures. Stock Rune keeps its
   separate budget. Remaining fuel, exhaustion reports and state
   are compared only among the checked fused paths: native code
   off and on, one participant and several.
   - Order of checks: kinds and lengths with their error
     precedence; then, for `collect`, the checked byte size and
     the Store reservation under the byte limit; then the fuel
     check of the first chunk, whose exhaustion releases the
     reservation; then allocation, whose failure releases the
     reservation.
   - Charges: the ordinary charge of the call at entry, then one
     unit per row debited per 4,096-row chunk in row order for
     both terminals; an empty input debits nothing more. A call
     runs in parallel only if the remaining fuel covers its
     whole length, and then debits the length once on success.
     Otherwise it runs sequentially and exhausts at the first
     chunk the remaining fuel does not cover, with ADR 0444's
     report and no result; a `collect` whose fuel cannot cover
     its first chunk exhausts before allocating, as ordered
     above, and a later exhaustion releases the destination
     without exposing it.
   - Cancellation keeps its observation points; a pending
     request or an armed test hook keeps the call sequential. A
     failed spawn runs the work on fewer participants. In
     unwinding builds a panicking participant makes the call
     join every other participant, discard all partial results,
     restore the Store's bytes and entries and surface one
     deterministic error with no replay; an aborting build
     aborts as any panic does there.
7. Mechanism. The implementer's, after reading
   `modules/num/array.rs`, `packed_array/reduce.rs` and its
   parallel module, `lower/iter_terminals.rs`,
   `lower/packed_array.rs`, the ADR 0445 writer path, the
   `F64X2` writer lowering and the checked Store, chosen in a
   design note before any engine edit. The note shows how
   checked lowering refuses every chain outside Decision 4
   without changing method dispatch for any other type, and that
   no checked payload holds an `ArrayIter`. It also shows how
   generated chunk work is scheduled and audited, including odd
   tails, division, spills, unsupported lowering and the
   lifetime of generated code across joins. Fixed-route pins
   that change are confirmed in writing as exact pairs before
   the gate is scored.
8. The comparison, frozen by hash in an rnx-bench follower
   before any engine edit, follows ADR 0446 Decision 9 except
   where stated, on idle optiplex with native code on in every
   process and runners built on nano. It compares two programs
   on the same installed runner, the iterator form against
   today's form of the same work, because the iterator form does
   not exist on the base. Each cell is the median of three
   process durations; the slope per row is (wall at 4k passes −
   wall at k passes) / (3kn) and must be positive; 24 rounds
   form 12 reversed pairs; drift is the geometric half drift on
   exact products, capped at 0.02, with ADR 0446's cross-ratio
   exception for scored blocks only. A block meets its limit L
   only if its median round ratio is at most L and at least 10
   of its 12 pair geometric means are strictly below L. Each
   program enters its call once per pass, keeps any destination
   alive until it has folded a varying row into a checksum, then
   drops it.
   Scored limits, iterator form over today's form:
   - `x.iter().sum()` over `x.sum()` and
     `x.iter().zip(y.iter()).map(|(a, b)| a * b).sum()` over
     `x.dot(y)`, on CPU 4 alone at 1,000,000 rows: each at most
     1.15; on CPU 4 alone and on CPUs 0–15 at 100,000,000 rows:
     each at most 1.05;
   - `x.iter().zip(y.iter()).map(|(a, b)| a * b + a).collect()`
     over `Array::filled(n, 0.0)` followed by ADR 0445's fused
     `while` writer, both allocating each pass, on CPU 4 alone
     and on CPUs 0–15 at 100,000,000 rows: each at most 1.00;
   - `x.iter().zip(y.iter()).map(|(a, b)| a * b + 0.5 * a -
     b).sum()` over `x.dot(y)` on the same inputs and pass
     count, on CPUs 0–15 at 100,000,000 rows: at most 1.10.
   The limits are feasibility stops, not established results. At
   100,000,000 rows the reductions are near memory bandwidth
   (0.116 and 0.234 ns per row on CPUs 0–15 at aac5501e); at
   1,000,000 rows on one CPU the inputs stay in cache and
   generated `F64X2` code competes with precompiled Rust
   compiled by LLVM, so its limit is 1.15. The collect form
   skips the fill loop, but the allocator may supply zero pages
   to both forms, so no saved memory pass is assumed. The
   compound sum is a cost ceiling for different work on the same
   16 bytes per row.
   Also frozen:
   - Before any timed run, the frozen scorer replays planted
     cases, and fail-closed plants are tested. A fresh A/A on
     the base runner then launches today's programs against
     themselves in identical roles for every scored block:
     `x.sum()`, `x.dot(y)` (also the compound sum's reference at
     the same inputs and pass count) and the filled-plus-writer
     program under both collect masks. Each median must lie
     inside 0.98 to 1.02, the vote must pass against 1.02 for
     the ratio and its reciprocal, and drift must be at most
     0.02; the record stops before any engine edit otherwise.
   - Pass counts are sized on the base only, before the freeze,
     and never retuned from candidate data. Nine blocks of 24
     rounds, two roles, two pass counts and three processes are
     2,592 scored launches. The follower freezes a partition of
     the blocks into sessions of at most 45 minutes each,
     counting every launch, preflight and warmup.
   - Expected checksums are frozen for every program, the
     compound sum's against an independent reference evaluation
     of its expression.
   - A witness, apart from the timed processes and once per
     scored shape: each role took its intended route, the
     iterator programs the fused native path and today's
     programs their parallel or single-CPU reduction and writer,
     with one participant on CPU 4 and more than one on CPUs
     0–15, and a runner with native code off produced the same
     checksums.
   - Unscored descriptive samples, one reversed pair each: the
     collect form at 1,000,000 rows on CPU 4; both identity sums
     and the compound sum at 65,536 rows on CPU 4; and the
     compound sum against the ordered `while` loop of the same
     expression at 100,000,000 rows on CPUs 0–15.
   - Every timed process runs through ADR 0446's launch wrapper
     with its timeout and an instruction ceiling frozen and
     tested on planted cases before the A/A, sized with headroom
     for the generated and compound forms, which may retire more
     instructions than today's. A session that fails a limit,
     the drift check or the witness is not scored, returns to
     review and is never rerun.

## Controls

1. The A/A, the comparison, the limits, the samples and the
   witness of Decision 8.
2. Exactness of every fused chain in the checked engine with
   native code off and on against the reviewed library path in
   the stock VM: one source and two, `zip(y)` and
   `zip(y.iter())`, the same array twice, zero to four stages,
   tuple and plain parameters, literals and captured locals;
   lengths 0, 1, 2, 7, 8, 9, 4,095, 4,096 and 4,097, both sides
   of 1,000,000 and 1,048,576 rows through the executor, and job
   and chunk boundaries under a test-only lowered threshold;
   slices starting at every 8-byte offset within 32 bytes;
   signed zeros, infinities, subnormals and NaNs with varied
   payloads; forced participant counts from 1 to the upper
   bound. Results compare under Decision 3; remaining fuel,
   reports and state compare among the checked fused paths only.
3. The identities of Decision 3 on the inputs of Control 2, and
   `x.iter().collect()` copying raw bits.
4. Surface rules and errors, each with its text and precedence.
   Admitted chains whose guards fail, tested in the stock VM and
   in the checked engine with native code off and on: an `i64`
   or `bool` receiver; unequal lengths; a different element type
   in `zip`; an invalid left receiver with a `zip` operand whose
   evaluation would fail or has an effect, which is never
   evaluated, and a valid left receiver whose operand is
   evaluated once; a non-`f64` capture failing at the first row
   with the library's error and, on an empty input, calling no
   stage. Rejected shapes, each refused by checked lowering and
   tested in the stock VM, where it either raises the library's
   error or, for a parameter bound to a whole pair, runs: a
   second `zip` on either side; `zip` after a stage; a mapped or
   zipped `other`; `zip(y)` and `zip(y.iter())` alike; a bare
   pair terminal, also at length zero; a first non-`f64` stage
   result that a later stage would convert; a consumed iterator
   used again. Unknown provenance: `Vec`
   `iter().map(...).sum::<f64>()` and a user type with `iter`,
   `map` and `sum` keep their existing dispatch.
5. Inputs and refusal: `x.iter().zip(x.iter())`; edits to an
   input between building an iterator and its terminal; a stage
   that writes an input raising the access error; a stage with a
   visible effect seeing every row once in row order; an
   iterator stored, passed or returned and finished later,
   chains beyond the limits of Decision 4, and closures that
   capture a reassigned local or call a function, each refused
   by checked lowering and giving the same results in the stock
   VM; no other type's method dispatch changes.
6. Fuel, cancellation and faults among the checked fused paths:
   fuel at every chunk boundary and too small for the call; a
   pending cancellation and an armed hook; a failed spawn; an
   injected participant panic with Store bytes and entries
   restored and no destination exposed; an allocation failure
   and a byte-limit refusal with the reservation released.
7. One participant: a process allowed one CPU, the embedder
   limit at 1 and every helper slot held by a concurrent ADR
   0444 reduction each run the fused pass on the caller with no
   thread.
8. The generated code: a listing of the fused pass for one
   stage, a zipped stage and a four-stage chain, captured and
   checked like the existing prefix captures, with negative
   controls that fail on a planted per-row call and on a planted
   intermediate array; a Miri run of the library path and of the
   scheduling with the threshold lowered for the test.
9. Every existing iterator, reduction, writer, count, selection
   and embedding control keeps its outcome, every published
   prefix capture is byte-identical, a `no_std` build passes,
   and one complete final runs on nano.

