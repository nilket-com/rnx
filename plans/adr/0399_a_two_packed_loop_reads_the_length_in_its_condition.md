# ADR 0399: A two-packed loop reads the length in its condition

Status: Proposed

Base: published 5f756ac8 (ADR 0398). An earlier ADR 0399, on the
final's scheduling, was withdrawn unpublished.

## Problem

1. Two packed numeric arrays enter a native region only when the
   length is read before the loop (ADR 0391). The common
   spelling, `while j < a.len()`, over two packed arrays stays
   wholly interpreted. On 7fbfc4fc, in the frozen dot sources at
   length 256 with three passes, the f64 headers 44 and 48
   refuse at `ARRAY_LEN` at pc 49, and the i64 headers 37 and 41
   at pc 42, in both the bare and the adjacent `as i64`
   spelling. Only the scalar attempt runs, and no scan enters.
   With the length hoisted, the same dot builds at the f64
   headers 47 and 51 and the i64 headers 40 and 44, and enters
   once, at the containing pass header.
2. On 5f756ac8 the condition-length proof of ADR 0396 still
   refuses a second packed receiver before it records condition
   evidence, so the packed attempt that would follow the scalar
   refusal never runs. One packed owner with the length in the
   condition enters (ADR 0396), and so do two ordinary vectors
   with the length in the condition (ADR 0397).

## Decision

1. A region may read two packed numeric arrays held in two
   receiver slots, both of kind I64 or both of kind F64, when
   its signed loop condition reads the length of one of them, `j
   < a.len()` or the same with an adjacent `as i64`. The proof
   recognizes a second `ARRAY_INDEX` receiver only inside the
   existing packed condition proof, with the bound kind taken
   from the existing packed kind hint. Each indexed read is
   recognized on its own, and any otherwise admitted expression
   over the two reads is admitted; the dot product is the
   measured workload. The rule depends on the operations and the
   receiver slots, not on names or the benchmark source.
2. The length receiver must also be indexed in the loop and
   becomes the primary operand of the existing packed-pair
   entry; its length is the length the condition reads. The
   other receiver is the second operand. The source order of the
   reads is kept even when the second operand is read first.
   Each read keeps its own bounds check against its own
   operand's length, its own Spectre clamp and its own retry pc.
   Two distinct slots may hold the same array; that is two
   shared reads of one immutable view.
3. Use the existing read-only packed-pair entry, its argument
   layout and its runtime checks on both views, the existing
   eight-byte packed audit permissions, zero scratch, and the
   U64 length-exit proof of ADR 0396. If the cut needs a new
   entry, a change to the argument layout or storage layout, or
   a new memory permission, stop and report before widening the
   plan.
4. Semantics are the interpreter's. There is no equal-length
   check: a longer second array is read only as far as the loop
   goes. A read outside either array, including a negative
   index, leaves native code at that read's pc with the state
   before the read, after committing the earlier completed
   operations, and the interpreter reports the original error
   there. Mismatched kinds or an empty array decline entry with
   the frame and fuel untouched. Checked i64 multiplication and
   addition keep their overflow exits. Float operations keep
   their order, signed zeros and NaN class; no fused
   multiply-add.
5. Across the whole natural loop, the only admitted calls are
   projected ARRAY_INDEX reads of either of the two proven
   receiver slots and the single proved ARRAY_LEN in the
   condition. The loop may not mutate any collection, overwrite,
   release or capture either owner, or read a third receiver.
   Packed Boolean pairs, a packed array paired with an ordinary
   vector, and the length of a receiver that is not indexed in
   the loop are refused. The hoisted two-packed route, the
   one-owner routes, the two-vector route and the packed Boolean
   route keep their routes.
6. Codex's boundary witnesses of seq 40793 are recorded on
   7fbfc4fc. Before any engine edit, repeat them on the frozen
   probe sources on 5f756ac8 for each timed header, both kinds
   and both spellings: the attempts, the refusing opcode and pc,
   the reason, and the region entry counters. If a bare or
   adjacent-cast in-condition scan header already enters on the
   base, withdraw. If either in-condition spelling refuses for a
   different reason, report the actual opcode and refusal before
   editing. The hoisted scan is the positive control and must
   already enter at the containing pass header.
7. If the change alters the admission of any loop other than
   two-packed reads with the length in the condition becoming
   native, report the exact shapes and confirm them in writing
   before the gate is scored.
8. No new bytecode opcode, engine value, payload variant,
   storage layout, entry or dependency, and no new memory
   permission in the IR audit. No pinned function is expected to
   change; if one must, the exact pair is confirmed in writing
   before the gate is scored. Every row keeps its ordinary
   bands. One candidate, one scored gate. A red row stops the
   record for review.
9. The comparison in `probes/packed-array/` gains a two-packed
   in-condition dot mode, and its sources and method are fixed
   by hash before any other edit. For f64 and i64 at 256, 4,096
   and 65,536 elements, it times the dot over two packed arrays
   with the length in the condition (bare spelling), the dot
   over two packed arrays with the length before the loop, and
   the ordered C dot, all Rune series with native code on and
   the same inputs, over six counterbalanced rounds with the
   long window. Integer inputs are bounded so that no checked
   operation overflows; the C float dot multiplies and adds
   separately with no fused multiply-add. Construction and
   start-up are outside the scan slope. The adjacent-cast
   spelling is checked for parity and entry, not timed. Every
   result equals C's as decoded bits, in both native modes.
   Freeze the exact pass counts (0, k and 4k, k = 2^23/n) and
   actor orders with the probe. Report actual region entries
   separately in an unscored diagnostic, on the base and the
   candidate.
10. The limits, for each of the six primary cells (two kinds,
    three lengths), as the median of six within-round scan-slope
    ratios from one scored run on the commit handed for signing,
    on a quiet host: the in-condition dot is at most 1.25 times
    the hoisted packed dot, and at most 5.0 times C for f64 and
    9.0 times C for i64. In each of the six hoisted cells, the
    candidate's hoisted packed/C may not exceed 1.15 times the
    published base's. The limits are frozen before the baseline
    and candidate measurements. A nonpositive slope invalidates
    the measurement. A miss stops the record for review.

## Controls

1. Both spellings, for each kind, agree with the interpreter and
   with C at lengths 1, 7, 8, 9, 64 and 65 and at the timed
   lengths, in both native modes, and an indexed expression
   other than the dot, such as `t += a[j] - b[j]`, enters and
   agrees, showing the admission is not specific to the dot.
2. Exits. Complete invocations under the interpreter, the
   simulator and the native hook agree in result or error,
   location, committed state and remaining fuel at every initial
   fuel from zero through one more than suffices, across the
   first read, the second read, the multiplication, the addition
   and the condition. The fixtures include a second array
   shorter than the length receiver after a safe prefix, a
   negative start, i64 overflow in the multiplication and in the
   addition, and float inputs with signed zeros, infinities and
   NaN.
3. Bound ownership. With unequal lengths, the loop bounded by
   `b.len()` while `a[j]` is read first, and the loop bounded by
   `a.len()` while `b[j]` is read first, agree with the
   interpreter in result or error, span and fuel, and the
   lowered IR takes the length from the condition's receiver as
   the primary operand. The lowered IR of each timed scan has
   two independent clamped eight-byte loads, each from its own
   operand's base under its own length check, and no scratch.
4. For each of the following, compare the result or error with
   the interpreter and record whether a region is built and
   whether it enters: the same array in both slots; mismatched
   kinds; an empty array in either slot; a longer second array;
   a write, push or call in the loop; either owner reassigned in
   the loop; a third packed array read in the loop; a packed
   Boolean pair; a packed array with an ordinary vector; and the
   length of a packed array that the loop does not index. For
   each mismatched-kind and empty-array guard case, supply the
   actual array to an already built region, in each operand
   position. Observe refusal before the native body runs, with
   the frame and fuel intact. Record source-level analysis
   refusals separately.
5. For each kind and each spelling, a native entry and a normal
   exit are witnessed apart from the timings, naming the header
   that entered. Every previously admitted loop keeps its route:
   the hoisted two-packed scans of ADR 0391, the one-owner scans
   of ADRs 0385 and 0392 to 0396, the two-vector scans of ADR
   0397 and the packed Boolean scans of ADR 0398. The Results
   record, for each timed header in each spelling, the attempts
   the analyzer made on the base and on the candidate.
6. All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
7. The Results record the relative relocation counts of the
   installed runner and engine image on the candidate and its
   base, and what executes on the scored rows.
8. The comparison of Decision 9, with the limits of Decision 10,
   in the Results.
9. One complete final.
