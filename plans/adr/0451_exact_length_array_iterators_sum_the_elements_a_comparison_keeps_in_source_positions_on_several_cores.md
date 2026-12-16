# ADR 0451: Exact-length array iterators sum the elements a comparison keeps, in source positions, on several cores

Status: Proposed

Base: published a173bbe4 (ADR 0450).

## Problem

1. In the published DuckDB showdown (rnx-bench def7dca, idle
   optiplex, 100,000,000 rows), the positive-only sum,
   `if a > 0.0 { s += a; }` in a while loop, takes rnx 0.735 ns
   per row on CPUs 0–15 against DuckDB's
   `SELECT sum(a) FROM inputs WHERE a>0` at 0.161, whose three
   rounds were 0.160, 0.844 and 0.161; on CPU 4 rnx led, 0.737
   against 1.325. In that showdown rnx also lost out-of-place
   AXPY on CPUs 0–15, which ADR 0450 addressed. In the refreshed
   showdown at a173bbe4 (optiplex, 16 December 2026, freeze
   f21e32fa), the loop takes 0.738 ns per row at 100,000,000
   rows on CPUs 0–15 against DuckDB's 0.160, and 0.739 against
   1.327 on CPU 4. DuckDB's median leads in 5 of the 24 kernel
   cells: this filtered sum on CPUs 0–15 at both sizes, and
   three cells whose rnx medians come from rounds taken during
   host-wide slow periods that slowed every lane, DuckDB
   included: AXPY at 100,000,000 rows on CPUs 0–15 and the dot
   kernel on CPU 4 at both sizes. The remaining rnx round in
   each of those three cells ran 0.466, 0.502 and 0.527 ns per
   row, against DuckDB's medians of 0.683, 1.303 and 1.305.
2. Routes at a173bbe4 (inventory REPORT.md e2ab6dbf, nano). The
   loop compiles to ADR 0417's certified positive-only masked
   prefix inside one native pair call and runs on one
   participant even with sixteen CPUs available. Ordinary while
   loops keep strict source order, so that loop is never split.
   A threshold of -0.0, 1.0, a captured `t` or NaN takes the
   general pair at 1.1 to 1.7 ns per row on nano, and
   `a.is_nan()` dispatches a method and runs in the stock VM.
   The exact-length iterator of ADR 0448 has `zip`, `map`, `sum`
   and `collect` and no predicate: `x.iter().filter(...)` fails
   with no method, and
   `x.iter().map(|a| if a > 0.0 { a } else { 0.0 }).sum()` runs
   in the stock VM with a closure call per row, about 146 ns per
   row. The unfiltered `x.iter().sum()` runs generated F64X2
   code on eight participants at 0.097 ns per row at 100,000,000
   rows on nano's CPUs 0–15, and an eight-thread C masked sum in
   the same chunk order takes 0.112. Nano was under load for
   these runs (98 of 532 launches had throttle events), so its
   rates are descriptive only.
3. Order. ADRs 0440, 0444 and 0448 fix the floating-point
   reduction by source position: 4,096-row chunks, lane
   `i mod 8`, a fixed lane tree and a fixed merge. A filter that
   compacts its survivors before summing can move later
   survivors to another lane or chunk and so change the
   rounding: [2^53, 0, 1, 1] with `> 0.0` sums to 2^53 + 2 when
   rows keep their positions and to 2^53 when survivors are
   compacted, and the ordered loop also gives 2^53. On 16
   December 2026 the user chose a consuming terminal that keeps
   positions, `x.iter().sum_if(|a| a > 0.0)`. `ArrayIter` stays
   exact-length, and `filter` is left for a later compacting
   adapter whose sum equals the sum of what it collects.
4. Per-row work. The masked pass shares the plain sum's one
   streaming read per input row and adds a compare and a select
   on every row, rejected rows included. On nano the masked C
   reference costs 0.015 ns per row more than the unfiltered
   iterator at 100,000,000 rows on CPUs 0–15. On optiplex the
   refreshed showdown's `x.sum()` kernel takes 0.117 ns per row
   at 100,000,000 rows on CPUs 0–15 and 0.329 on CPU 4.
5. Scope. This record defines `sum_if` on every `ArrayIter` in
   the library and fuses one family: a direct iterator over one
   packed `f64` array whose predicate is one comparison with a
   literal or a captured `f64`. With a mapped or a
   zipped-then-mapped receiver, several comparisons, `&&` or
   `||`, a method predicate such as `is_nan` or a general
   closure, `sum_if` runs in the stock VM in this record. A
   compacting `filter`, predicate counts and integer or Boolean
   arrays are outside it. Ordinary loops, `Array::sum`,
   `Array::dot` and the existing terminals keep their routes and
   code.
6. Hosts. Builds, the fixed-route gate, the corpus and the
   complete final run on nano; timing runs on idle optiplex with
   runners built on nano, and every launch records the throttle
   counters of its allowed CPUs, as in ADR 0450.

## Decision

1. Surface. `ArrayIter::sum_if(self, p)` is a consuming terminal
   that returns an `f64`. Let v[i] be the value of the last
   stage at row i, or x[i] with no stage, as in ADR 0448
   Decision 3. The library calls `p(v[i])` once per row in row
   order. A zipped iterator with no stage has no terminal, as
   ADR 0448 Decision 1 states for `sum`: `sum_if` on it raises
   the bare-pair error, even at length zero. A predicate result
   that is not a `bool` raises an error naming the rule at that
   row, and an error raised by the predicate propagates at its
   row; no later row is examined. An empty input calls no stage
   and no predicate and returns +0.0. ADR 0448 Decisions 1 and 2
   apply unchanged to the receiver, its inputs and borrows: a
   predicate that writes an input raises the access error Rune
   gives for a conflicting borrow.
2. Result. Row i is kept when `p(v[i])` returns true. `sum_if`
   uses `sum`'s chunks, lanes, lane tree and merge from ADR 0448
   Decision 3 over every row: a kept row adds v[i] to its lane,
   a rejected row leaves its lane unchanged, and a chunk with no
   kept row still takes its place in the merge with its -0.0
   lanes. The empty rule applies once, to the final result: if
   no row is kept the result is +0.0; otherwise it is the tree's
   result, including the sign of a zero. Under ADR 0440's
   rounding x + (-0.0) is x bit for bit for every non-NaN x and
   a NaN for a NaN x, so whenever some row is kept the result
   equals that of `sum()` on the same receiver with the stage
   `|v| if p(v) { v } else { -0.0 }` appended. The ADR 0440 and
   0444 result rule applies: every non-NaN result is
   bit-identical, including the sign of zero, and every NaN
   result is equivalent to every other. Thus `sum_if(|_| true)`
   equals `sum()`, and:

| Input | Predicate | `sum_if` | Compact, then sum | Ordered loop from +0.0 |
|---|---|---:|---:|---:|
| [2^53, 0, 1, 1] | `a > 0.0` | 2^53 + 2 | 2^53 | 2^53 |
| [-0.0, -1.0] | `a >= 0.0` | -0.0 | -0.0 | +0.0 |
| [-1.0, -1.0] | `a > 0.0` | +0.0 | +0.0 | +0.0 |

3. Fusion. Recognition is static; guards are dynamic; ADR 0448
   Decision 4 applies with these changes. An eligible `sum_if`
   chain is a direct chain in one expression,
   `x.iter().sum_if(p)`, rooted at a call of `iter()` on a
   statically proven `Array` operand, with no `zip` and no
   stage, whose `p` is a closure literal with one parameter
   binding and whose body is exactly one comparison, `<`, `<=`,
   `>`, `>=`, `==` or `!=`, between that parameter and either an
   `f64` literal, signed zero included, or one captured local
   not assigned after the chain starts, in either operand order.
   Guards keep the library's order: the receiver's kind at
   `iter()`, the capture evaluated once where the closure is
   created, then at the terminal, after the call's ordinary
   charge and before any row is debited, whether the capture is
   an `f64`. When it is not, the checked pass evaluates the
   predicate sequentially, row by row, with ordinary checked
   operations in the source's operand order, even when fuel
   would allow parallel execution, giving the library's result
   or raising its error at the same row; an empty input
   evaluates no comparison. ADR 0448's handling of an armed
   cancellation hook and of operands of unknown type applies
   unchanged. Every other `sum_if` chain, and every chain ADR
   0448 refuses, is refused by checked lowering at compile time,
   so the program runs in the stock VM; the choice is made at
   compile time and is the same with native code off and on.
4. Execution. An eligible chain runs as one pass with no call
   per row and no intermediate array. With native code off the
   checked pass evaluates it row by row with the result of
   Decision 2. With native code on, the pass runs code whose
   choice the design note justifies with measurements: generated
   F64X2 code from ADR 0448's terminal, extended by a compare
   and a select, or a precompiled kernel per comparison with a
   portable path and ADR 0449's CPU dispatch. Either evaluates
   the comparison with IEEE ordered and unordered semantics and
   adds a kept value or -0.0 to its lane. If native code cannot
   be produced, the checked pass runs with the same results and
   charges. The chosen path carries its own evidence: generated
   code is proved before and after optimization as ADR 0448's
   terminal is, covering the comparison's direction and
   unordered cases, the tails and the kept flag, and a planted
   wrong lane, missing guard or per-row call is refused; a
   precompiled kernel is checked bit for bit on its portable and
   feature-gated paths, through its dispatch and with portable
   execution forced, as in ADR 0449. Parallel execution follows
   ADR 0444 and 0448 Decision 5: the threshold of 1,048,576
   rows, the participant rule, `with_array_parallelism` and the
   shared helper lease, with the fixed groups merged in order.
   Each group also reports whether it kept a row, and those
   flags are combined once per group so that the empty rule of
   Decision 2 holds for any number of participants.
5. Fuel, cancellation and failures. ADR 0448 Decision 6 applies
   to `sum_if` as to `sum`: the ordinary charge of the call at
   entry, then one unit per input row, kept or not, debited per
   4,096-row chunk in row order, fully rejected chunks included;
   parallel execution only when the remaining fuel covers the
   whole length and no cancellation is pending, with the length
   debited once on success; otherwise sequential chunks that
   exhaust at the first chunk the fuel does not cover, with ADR
   0444's report and no result. A helper that fails to start, a
   panic and a lease or allocation that is not granted behave as
   for `sum`. Stock Rune keeps its separate budget; remaining
   fuel and exhaustion reports are compared among the checked
   paths.
6. Thread-safety boundary. ADR 0444's statement for the mapped
   reduction is restated for the new code in the design note:
   participants read shared immutable slices, write only their
   own group results and flags, and run no VM state or user
   closure.
7. Unchanged. The ordered while loop keeps ADR 0417's prefix,
   its strict source order and its native code byte for byte.
   `Array::sum`, `Array::dot`, `ArrayIter::sum` and `collect`,
   the writers, fills and counts keep their routes, outcomes and
   listings, and the published prefix captures and listings that
   the design note names stay byte-identical under each
   capture's own comparison.
8. Mechanism. The implementer's, after reading
   `modules/num/array/iterator.rs`,
   `experimental_core/lower/array_iter.rs`,
   `experimental_core/array_iter.rs`,
   `experimental_core/heap/packed_array.rs`,
   `experimental_core/execute/packed_array.rs`,
   `experimental_native/iterator.rs` and its `proof.rs`,
   `experimental_native/boundary.rs`, `packed_array/reduce.rs`
   and its `parallel.rs`, and ADR 0449's kernel dispatch, chosen
   in a design note before any engine edit. `ArrayIter` gains
   one method and its documentation. No new engine value,
   payload variant, storage layout, language rule or dependency.
   Fixed-route instruction-count pins that change are confirmed
   in writing as exact pairs before the gate is scored.
9. The comparison, frozen by hash in an rnx-bench follower
   before any engine edit, follows ADR 0450 Decision 9 except
   where stated. The base role runs the runner built clean from
   a173bbe4 on the showdown's positive-only kernel program, byte
   for byte from its generator; the prototype and candidate
   roles run their runner on the same program with the timed
   statement replaced by
   `total += x.iter().sum_if(|a| a > 0.0);`. The input is the
   showdown's kernel input,
   `((i * 37 % 64) as f64) * 0.25 - 8.0`, which keeps 31 of
   every 64 rows; each pass adds 19,375,000 at 10,000,000 rows
   and 193,750,000 at 100,000,000, exact in every order.
   Scored limits, candidate over base:
   - CPU 4 at 10,000,000 and 100,000,000 rows: each at most
     0.70;
   - CPUs 0–15 at 10,000,000 rows: at most 0.22;
   - CPUs 0–15 at 100,000,000 rows: at most 0.20.
   Against the refreshed base medians (0.732 and 0.739 on CPU 4,
   0.730 and 0.738 on CPUs 0–15), the limits allow at most 0.513
   and 0.518 ns per row on CPU 4, 2.56 to 2.75 times faster than
   DuckDB there and 1.57 to 1.68 times the refreshed `x.sum()`
   kernel; at most 0.161 at 10,000,000 rows on CPUs 0–15, 1.25
   times faster than DuckDB's 0.201 and 1.63 times `x.sum()`'s
   0.0988; and at most 0.148 at 100,000,000 rows, 1.08 times
   faster than DuckDB's 0.160 and 1.26 times `x.sum()`'s 0.117.
   Applied to the refreshed base medians, each limit gives a
   time below DuckDB's corresponding median and above the
   unfiltered kernel's. The score measures speedup against the
   live base, and the same-session DuckDB comparison is reported
   separately.
   Also frozen:
   - The planted replay, the fail-closed plants and a fresh A/A
     of the base runner's ordered loop against itself over all
     four scored blocks, with each median inside 0.98 to 1.02,
     the vote passing against 1.02 for the ratio and its
     reciprocal, and drift at most 0.02. The record stops before
     any engine edit otherwise.
   - Pass counts sized on the base only, before the freeze, and
     never retuned from candidate data, with sessions of at most
     45 minutes counting every launch, preflight and warmup.
   - Expected checksums for every program against an independent
     evaluation of its formula.
   - A witness, apart from the timed processes, with its
     observer protocol frozen before any engine edit and any
     implementation-specific observer patch pinned before
     timing, takes its evidence from the terminal's own events,
     apart from initialization and ADR 0449's fill: route,
     completion, participants and the kept flag. For each scored
     size and CPU set, the base ran ADR 0417's prefix on one
     participant, and the prototype and the candidate each ran
     one fused `sum_if` pass per pass of the loop on the chosen
     native path, with no call per row and no intermediate
     array, on one participant on CPU 4 and more than one on
     CPUs 0–15. On the prototype and the candidate, the ordered
     loop program keeps ADR 0417's route, and the sample
     predicates below run fused with their kept status recorded,
     so a predicate that never matches cannot pass by its zero
     checksum. The witness pass counts and the native-off runs
     are frozen; every witness checksum and one pass of each
     program with native code off give the frozen expected
     checksum.
   - Unscored descriptive samples, one reversed pair each, at
     100,000,000 rows on CPU 4 and on CPUs 0–15, with the role
     pair of each frozen: the base's ordered loop with a
     comparison against the candidate's `sum_if` with the same
     comparison, for `a > -0.0`, `a >= 1.0`, `a == -0.0` and
     `a > t` with a captured `t` frozen at 1.0; and base against
     candidate on the same program for `x.iter().sum()`,
     `x.sum()` and the ordered `a > 0.0` loop. DuckDB's showdown
     query runs in the same session as context only, with its
     own uncompressed input check and its CLI's `.timer` real
     field; it is not scored and is outside rnx's ceilings,
     fallbacks and slope rule. A descriptive sample that cannot
     be taken is reported and is never a stop.
   - ADR 0446's launch wrapper for every timed process, with
     frozen timeouts and instruction ceilings that reject a
     planted fallback to the stock VM. A session that fails a
     limit, the drift check or the witness is not scored,
     returns to review and is never rerun.

## Controls

1. The A/A, the comparison, the limits, the samples and the
   witness of Decision 9.
2. Results, bit for bit under Decision 2's rule, for eligible
   forms among the library, the checked pass with native code
   off and on, and one and many participants: the three rows of
   Decision 2's table; all, none, sparse, dense and irregular
   matches; a predicate true on every row of finite data against
   `sum()`; a selected -0.0 as the only kept row, with fully
   rejected groups around it; lengths 0, 1, every vector tail
   and both sides of 8, 32, 4,096, 32,768 and 1,048,576; ragged
   final groups and chunks with no kept row between kept ones;
   subnormals, infinities, quiet and signaling NaNs from raw
   bits and both zeros as elements and captures, and as source
   literals where Rune can write them; and every comparison in
   both operand orders. The library alone checks
   `sum_if(|_| true)` against `sum()` and Decision 2's
   equivalence with the appended `-0.0` stage on the same
   receiver.
3. Errors at the library's operation and row: a non-`bool`
   predicate result, an error inside the predicate, a bare pair
   terminal at lengths 0 and 1, a moved iterator, a predicate
   writing an input, and `iter()` on `i64` and `bool` arrays.
   Non-`f64` captures of `i64`, `bool` and heap values under all
   six comparisons give the library's result or error at the
   same row on the checked path, sequentially, with no
   comparison on an empty input.
4. Fuel: budgets around the call charge, the length and every
   chunk edge, each giving the same outcome, remaining fuel and
   report on every checked path; the capture check before any
   row is debited; short fuel excluding parallel execution; a
   pending cancellation and ADR 0448's armed cancellation hook;
   `with_array_parallelism` at 1, nested and restored after an
   error and after unwinding.
5. Failures: a helper failing to start in the first, a middle
   and the last helper slot, whose reserved groups and kept
   flags are recovered exactly once, giving the successful
   result, including when the only kept row lies in such a
   group; a panic in a helper, and separately in the caller; a
   lease or allocation not granted; a Miri run of the scheduling
   and the flag combination with a stand-in for the native code.
6. Outside the family, each refused at compile time and running
   in the stock VM with the library's result: a mapped and a
   zipped-then-mapped receiver, two comparisons joined by `&&`,
   `a.is_nan()`, `a != a`, a named constant such as `f64::NAN`
   as the operand, a method call or block in the predicate, a
   captured local assigned after the chain starts and an
   iterator stored in a variable.
7. Every existing iterator, reduction, writer, fill, count and
   embedding control keeps its outcome; Decision 7's loop and
   terminals keep the captures and listings the design note
   names, under each capture's comparison; the new path's
   evidence of Decision 4 passes; a `no_std` build passes; and
   one complete final runs on nano.

