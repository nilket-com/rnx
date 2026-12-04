# ADR 0405: A native loop writes a running sum

Status: Proposed

Base: published 8e5a840c (ADR 0404).

## Problem

1. SIMD crumble's `cumsum` kernel runs `acc += x[j]; c[j] = acc;
   j += 1` over a packed F64 source `x` and a packed F64
   destination `c`, with `acc` reset to zero before each pass.
   At rnx 8e5a840c on strix and 1,000,000 elements it took 50.4
   ns per element, against 1.55 for numpy and 0.364 for scalar
   C; it is the slowest rnx primitive cell after `fused` at
   69.3.
2. The update loop never enters native code. Codex's witness on
   8e5a840c (seq 41287) shows the inner loop header and the
   enclosing pass header refusing with CollectionSlot at the
   charged ARRAY_SET `c[j] = acc`, at every size. The ADR 0403
   writer admits only the dataflow `y[j] = y[j] + a * x[j]`:
   substituting that body admits the inner loop on the
   write-pair entry, and adding a destination read while keeping
   the accumulator still refuses.
3. The obstacle is the carried scalar. A Fuel exit at the
   charged store has already updated `acc` and computed the
   stored value, but has written only the elements of completed
   iterations, so the scalar continuation and the published
   prefix must be proven separately at each exit.

## Decision

1. The admitted shape is one flat counted loop in a file main
   with two proven local packed F64 bindings, a source and a
   distinct destination, and one loop-carried F64 local. The
   checked read and store instructions are recognized by
   identity and operands. The proof requires a start of zero,
   one increment by one after the store, a stable signed limit,
   one unconditional ARRAY_SET to the fixed destination at the
   induction index, one read of the fixed source at the same
   index, and straight-line scalar arithmetic using already
   admitted F64 region operations, with every operand and result
   proved F64, over the source element, the carried local and
   loop-invariant F64 locals. The carried local is updated once
   per iteration, before the store, and the stored value is a
   value of that iteration. A second admitted expression, such
   as `acc += scale * x[j]; c[j] = acc` with a loop-invariant
   F64 `scale`, is a positive control, so the proof is not a
   matcher for one source. The packed proof adds no arithmetic
   lowering. The destination is not read in the loop. Other
   calls, unrelated effects, alternate exits in the body,
   indexed aliases that change the induction and an enclosing
   pass loop are not admitted; the enclosing pass loop stays
   outside the region. The ADR 0403 AXPY shape keeps its proof
   and route. The original opcode, source location and charge
   are kept for fallback.
2. The loop reuses the ADR 0403 sealed F64 write-pair ABI,
   staging and entry guards; the continuation validation is
   extended by Decision 3. The destination interval is staged in
   one initialized private copy, the source is a shared packed
   F64 view, and the carried local lives in the scalar frame.
   The audit's store permission, the 8 MiB staging cap, the
   snapshot ceiling and the Store room accounting are unchanged.
   A same-handle source and destination, and every other guard
   failure of ADR 0403 Decision 4, decline before invoking
   native code and take the checked route with the original
   frame, store and fuel.
3. The scalar continuation and the store progress are proven
   independently for each charged exit, from the exit site and
   from the prefix count. At a Fuel exit on the store, including
   at index zero, the carried local and the stored value hold
   the current iteration's values and exactly the elements of
   the completed iterations are written. At a Fuel exit on the
   header only completed iterations have effects. The validator
   derives the expected scalar writes from the exit site and the
   expected progress from the prefix separately, and discards a
   record that disagrees with either independently derived
   expectation. Only the validated prefix and the exact scalar
   continuation are published, as one transaction, under ADR
   0403 Decision 6, with resumption at the original charged pc
   and replay from the entry state only when neither the owner
   nor the frame changed.
4. Every admitted F64 operation retains its source order and
   rounding, including signed zero and the existing NaN
   contract. Cumsum performs one addition per element.
   Reassociation, contraction and SIMD are outside this record.
5. Out of scope: the primitive `fused` update, which needs two
   shared sources beside the staged destination; loops whose
   destination interval exceeds the staging cap, including the
   10,000,000-element cells, which take the checked route; SIMD;
   a direct live destination view; inline interpreted
   ARRAY_INDEX; packed arrays passed to user functions; and
   native scalar calls.
6. No new engine value, payload variant, storage layout, memory
   permission, entry or dependency. Any changed pinned function
   is confirmed in writing as an exact pair before the gate is
   scored. Every fixed-route row keeps its setup, execution,
   per-record and cumulative bands. One candidate, one scored
   gate.
7. The comparison freezes, before any engine edit, the SIMD
   crumble `cumsum` source at 1,000,000 elements as generated by
   rnx-bench e14c1c2, with its input generator, scalar C
   reference and last-lane checksum, separate untimed
   full-output parity sources at 1,000, 4,099 and 1,000,000
   elements, the paired protocol, the k and 4k windows, the
   round count and the literal round order. The scored row is
   the source with native code requested on, on the published
   base and on the candidate, on nano CPU 4 in interleaved
   rounds. Every frozen round needs a positive slope on both
   runners; a missing or nonpositive slope invalidates the
   comparison, and the median uses all predeclared pairs. The
   limit: the median paired candidate-over-base slope ratio is
   at most 0.125, at least eight times faster. Every timed k and
   4k observation checks its checksum against scalar C at the
   same pass count. The complete final output array matches
   scalar C at 1,000, 4,099 and 1,000,000 elements in both
   modes. An untimed witness of the production execution path
   must show the update region entering natively once per pass
   with no Retry or replay in the sufficient-fuel run, and
   records the staged and committed bytes of the update,
   reported separately from the initializer; all staging cost
   stays inside the timed update. The 10,000,000-element source
   is a fallback control: zero native update entries and exact
   parity with the reference. Native code off, the primitive
   `fused` row, same-host scalar C and the one-pass process
   times are context.

## Controls

1. The comparison and limit of Decision 7, in the Results.
2. Scalar interpreter, simulator and native execution of the
   production entry under the test harness agree on short
   fixtures at every total initial fuel from zero through one
   past completion, sweeping the unchanged production charges
   through the store and the next reachable charged header, and
   using the verified ADR 0403 test-only next-instruction charge
   to witness the state after the store and before the
   increment; effects after the increment and at the back edge
   are covered at the next charged header: the exact written
   prefix, bitwise outputs including signed zero, the unchanged
   suffix and source, the carried local, the frame, fuel, next
   pc and any diagnostic. Fixtures include a nonzero initial
   carried value, a destination longer than the interval, a
   retained destination alias whose visible prefix is checked,
   NaN and infinity under the existing contract, a sum whose
   result depends on the order of additions, and the positive
   control of Decision 1. The fuel sweep witnesses actual native
   Normal and Fuel exits, including a Fuel exit at the store at
   index zero.
3. Refusal and fallback, each with the same output and
   diagnostic as the checked route: a same-handle source and
   destination, a destination read in the loop, a second carried
   local, a conditional store, an empty interval, a short source
   or destination, a wrong kind, an active destination reader, a
   stale or moved handle, cancellation before entry, scratch one
   byte short and an oversized loop. The ADR 0403 AXPY tests,
   the ADR 0404 three-read tests and the ADR 0402 write-prefix
   and cancellation tests pass with their routes and entries.
4. Malformed exits injected after the scratch and the scalar
   frame changed: a missing or extra carried or stored-value
   write in the scalar written mask at the charged store,
   including at index zero; a false prefix; a jointly forged
   induction and prefix with the charge and exit unchanged; and
   bad status, pc, fuel, tags and masks. Each is discarded with
   the scratch and leaves the owners, frame, fuel and charge
   unchanged before fallback. No valid resumed exit re-executes
   a store or an addition. Honest carried and stored values are
   checked against the scalar interpreter by Control 2; runtime
   validation proves write presence and progress and uses the
   sealed arithmetic result.
5. The fixed-route per-record and cumulative gates.
6. One complete final.
