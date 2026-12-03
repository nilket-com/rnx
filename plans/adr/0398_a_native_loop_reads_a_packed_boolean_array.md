# ADR 0398: A native loop reads a packed Boolean array

Status: Proposed

Base: published a360539c (ADR 0397).

## Problem

1. A loop that reads a packed Boolean array stays interpreted.
   On a360539c, counting the true values of
   `std::num::Array::from_bool_vec(values)` with the length read
   before the loop, `if a[j] { t += 1; }`, the scalar attempt
   refuses at `ARRAY_INDEX` (Inline, IntrinsicCall) and no
   packed attempt follows, because the packed kind hint
   recognizes only `PACK_I64` and `PACK_F64`. With the length in
   the condition the scalar attempt refuses at `ARRAY_LEN`. The
   same count over an ordinary vector of Booleans with the
   length read before the loop already enters, through the Bool
   attempt and the entry snapshot that copies each Boolean to an
   eight-byte scratch cell. With the length in the condition the
   ordinary vector's Bool attempt refuses at the condition's
   copy.
2. The packed array stores Booleans one to a bit, `ceil(n / 8)`
   live bytes, bit 0 of byte 0 first, with the unused high bits
   of the last byte zero, next to its logical element count. The
   packed numeric view returns nothing for this kind, and the
   one-packed entry and audit permit only eight-byte loads.

## Decision

1. A region may read one packed Boolean array in one receiver
   slot when the loop only reads it, with the bound read before
   the loop as a signed length. The count is the measured
   workload; the loop body uses the ordinary branch and checked
   addition, with no count-specific recognition or population
   count. Recognize `PACK_BOOL` in the single-owner proof. The
   existing attempt order and evidence rules are otherwise
   unchanged.
2. Read in place. A sealed read-only view, borrowed from the
   store for the synchronous call with the owner rooted in an
   unchanged frame slot, yields the initialized bytes and the
   logical bit count, checked against the live owner's
   generation and payload. The view carries logical length n in
   bits and checks that the initialized slice length is
   n.div_ceil(8). The existing length argument carries n. Bounds
   checks, the retry decision, and the Spectre clamp use n
   before conversion to a byte index. It makes no copy, retain,
   allocation or store mutation, and the scratch requirement on
   this route is zero. Use the existing one-packed entry and
   argument layout; if a separate entry or a change to the
   argument layout is needed, report it before widening the
   plan. Unsafe code stays in the native boundary. An empty
   array declines entry with the frame and fuel untouched.
3. Each read guards the signed index against the logical bit
   count, clamps it before any address is computed, loads
   exactly one byte at the clamped index shifted right by three,
   and extracts the bit by shift and mask. No read touches a
   byte past `ceil(n / 8)`, and no padding bit of a live last
   byte is observed as an element. The audits before and after
   optimization admit this one-byte load only from the bound
   base, with that guard and clamp, and reject an unguarded or
   unclamped load, a wrong base or length, a wrong width and any
   store through a collection operand or any generated call. The
   eight-byte packed permissions are unchanged and distinct.
4. Semantics are the interpreter's. A read outside the logical
   length, including a negative index, leaves native code at
   that read's pc with the state before the read, after
   committing the earlier completed operations, and the
   interpreter reports the original `ARRAY_INDEX` error there.
   Bool slot tags, the logical length, per-operation fuel and
   checked addition with its overflow exit are kept.
5. The admitted loop contains no call other than the packed read
   and length, no write through the slot or an alias, no
   overwrite, release or capture of the owner, no mutation of
   any collection and no second owner. The ordinary vector of
   Booleans keeps its snapshot route. Packed numeric arrays keep
   their routes. The length in the condition over a packed
   Boolean array is out of scope and has no speed limit. An
   in-condition packed Boolean read may enter only through the
   existing condition-length proof. If it enters, exercise the
   fuel sweep, fault location and committed state on that
   spelling; otherwise record the refusal.
6. Codex's boundary witnesses of seq 40596 on a360539c are this
   record's base witnesses. Before any engine edit, repeat them
   on the frozen probe sources for each timed header: the
   attempts, the refusing opcode and pc, and the reason. If a
   timed packed Boolean header already enters, withdraw. If one
   refuses for another reason, report it before editing.
7. If the change alters the admission of any loop other than
   packed Boolean reads becoming native, report the exact shapes
   and confirm them in writing before the gate is scored.
8. No new bytecode opcode, engine value, payload variant,
   storage layout or dependency. The only extension of the IR
   audit's memory permissions is the one-byte packed Boolean
   load of Decision 3. No pinned function is expected to change;
   if one must, the exact pair is confirmed in writing before
   the gate is scored. Every row keeps its ordinary bands. One
   candidate, one scored gate. A red row stops the record for
   review.
9. The comparison in `probes/packed-array/` gains a packed
   Boolean count mode, and its sources and method are fixed by
   hash before any other edit. For 256, 4,096 and 65,536
   elements, with the existing Boolean input `i % 3 == 0`, it
   times the hoisted count over a packed Boolean array, the
   hoisted count over an ordinary vector of Booleans, a C count
   reading the same bitmap one bit at a time in order with
   vectorization disabled for that loop, and the existing C
   count over byte Booleans, all Rune series with native code
   on, over six counterbalanced rounds with the long window. It
   also times the packed f64 and i64 hoisted sums of ADR 0392
   against their C sums as stability controls. Construction and
   start-up are outside the scan slope. Every result equals C's,
   in both native modes. Freeze the exact pass counts (0, k and
   4k, k = 2^23/n) and actor orders with the probe, and record
   whether the C compiler vectorized each of the other C loops.
   Keep the bitmap compiler flags scoped to the bitmap count.
   Verify from the compiled loop that it scans the bitmap on
   each pass, one bit at a time, without vectorization or a
   popcount reduction. Report the entry cost separately in an
   unscored diagnostic that counts actual region entries, for
   the packed view on the candidate and for the ordinary
   vector's snapshot on both commits.
10. The limits, for each of the three lengths, as the median of
    six within-round scan-slope ratios from one scored run on
    the commit handed for signing, on a quiet host: the packed
    Boolean count with native code on is at most 1.25 times the
    ordinary vector count with native code on, and at most 8.0
    times the scalar bitmap C count. In each of the three
    ordinary-vector Boolean cells, the ratio of the ordinary
    vector count with native code on to the byte-Boolean C
    count, and in each of the six packed numeric cells, the
    ratio of the packed sum to its existing same-kind C sum, may
    not exceed on the candidate 1.15 times the published base's
    same ratio. The 1.25, 8.0 and 1.15 limits are frozen before
    the baseline and candidate measurements. Wherever it is
    reported, the 8.0 limit is labeled as relative to scalar
    bitmap C. A nonpositive slope invalidates the measurement. A
    miss stops the record for review.

## Controls

1. The hoisted packed count agrees with the interpreter and with
   C at lengths 0, 1, 7, 8, 9, 63, 64 and 65 and at the timed
   lengths, in both native modes, with all true, all false,
   alternating, only the first and only the last bit true, and
   the timed input.
2. Exits. Complete invocations under the interpreter, the
   simulator and the native hook agree in result or error,
   location and remaining fuel at every initial fuel from zero
   through one more than suffices. The fixtures include a read
   one past the logical end after a safe prefix, with a
   partially filled final byte so that the offending bit is
   physically addressable, a negative start, and the addition's
   overflow exit with the count starting near the i64 maximum.
3. The lowered IR of the timed scan has one one-byte load from
   the bound base at the clamped index shifted by three,
   followed by the bit extraction, and the region uses no
   scratch. A native entry and a normal exit are witnessed apart
   from the timings, naming the header that entered. Exercise
   the pre- and post-optimization audit with negative IR
   controls for an unguarded load, an address without the clamp
   that keeps the ordinary branch guard, a wrong base or length,
   an eight-byte load of the Boolean storage, a one-byte load of
   a numeric packed array, and a store.
4. For each of the following, compare the result or error with
   the interpreter and record whether a region is built and
   whether it enters: an empty array; an actual numeric Array
   supplied to an already built Bool entry, which must refuse at
   the guard with the frame and fuel unchanged; an alias of the
   owner before the loop; a write, push or call in the loop; the
   owner reassigned in the loop; a second owner read in the loop
   from a distinct receiver slot, including one that aliases the
   first; and the length in the condition.
5. Every previously admitted loop keeps its route: the
   single-vector scans of ADRs 0385 and 0392 to 0396, the
   ordinary Boolean snapshot scan, the packed scans of ADRs 0391
   to 0393 and 0396, and the two-vector scans of ADR 0397. The
   Results record, for each timed header, the attempts the
   analyzer made on the base and on the candidate.
6. All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
7. The Results record the relative relocation counts of the
   installed runner and engine image on the candidate and its
   base, and what executes on the scored rows.
8. The comparison of Decision 9, with the limits of Decision 10,
   in the Results.
9. One complete final.
