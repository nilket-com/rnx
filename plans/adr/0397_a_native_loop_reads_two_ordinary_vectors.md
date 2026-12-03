# ADR 0397: A native loop reads two ordinary vectors

Status: Proposed

Base: published 7fbfc4fc (ADR 0396).

## Problem

1. A region reads at most one ordinary vector. The dot product
   `t += a[j] * b[j]` over two ordinary vectors stays
   interpreted. On 7fbfc4fc, with the length read before the
   loop, the scalar attempt refuses at the first read and the
   I64 collection attempt refuses with CollectionSlot at the
   second read (f64 at pc 43, i64 at pc 36); CollectionSlot is a
   structural refusal, so Bool and F64 are not tried. With the
   length in the condition, the scalar attempt refuses at `Len`
   (f64 at pc 39, i64 at pc 32), and the condition proof of ADR
   0396 finds a read from a second owner and gives no retry. Two
   packed arrays already enter with the length hoisted (ADR
   0391).
2. The single-vector region copies the vector into an i64
   snapshot at entry, within a scratch limit of 8 MiB. An
   ordinary vector is a list of tagged values with no packed
   numeric layout, so a second operand needs either a second
   copy or a read in place.

## Decision

1. A region may read two ordinary vectors held in two receiver
   slots when the loop only reads them and both hold elements of
   one numeric kind, I64 with I64 or F64 with F64. Each indexed
   read is recognized on its own; the dot product is the
   measured workload. The bound may be read before the loop or
   in the condition, `j < a.len()` or the same with an adjacent
   `as i64`, where `a` is one of the two receivers. The existing
   attempt order and evidence rules choose the element kind; a
   refusal of the scalar or Boolean attempt alone is not
   evidence for F64.
2. The two vectors are read in place. A dedicated sealed
   read-only entry borrows both element slices from the store
   for the synchronous call, with both owners rooted in
   unchanged frame slots. It makes no element copy, retain,
   allocation or store mutation. For each input, before any
   native read, the entry checks the handle, store and
   generation, a live vector payload, the existing access
   restrictions, and that every element carries the
   specialization's tag. The stride is the size of the engine
   value, and the payload offset is taken from the address of
   the matched numeric field relative to its value, checked to
   be the same for every element as the tags are checked.
   Alignment, offset plus eight within the stride, and the
   address span within the allocation are checked. Derive the
   pointer passed to generated code from the whole borrowed
   slice's pointer and the checked field offset. Use the matched
   field reference only to establish its offset. Keep both
   shared borrows live through the synchronous call and end them
   before scalar commit. No enum layout is assumed and no slice
   is reinterpreted as a numeric slice. Unsafe code stays in the
   native boundary. The same object in both slots is two shared
   borrows and is admitted. If this needs a change to the value
   representation or passes the store into generated code, stop
   and report before widening the plan.
3. The audits before and after optimization restrict each
   eight-byte read to its operand's numeric field, at its own
   clamped index scaled by the proven stride. They reject reads
   of tags or padding, crossed lengths or bases, wrong scaling
   or offset, stores and calls. The storage kind is explicit in
   dispatch and audit, and a vector never goes through the
   packed entry. The packed and snapshot audit contracts are
   unchanged.
4. Semantics are the interpreter's. There is no equal-length
   check: a longer right vector is read only as far as the loop
   goes. A read outside either vector, including a negative
   index, leaves native code at that read's pc with the state
   before the read, after committing the earlier completed
   operations, and the interpreter reports the error there. A
   vector with a mixed or wrong tag, mismatched kinds or an
   empty vector declines entry with the frame and fuel
   untouched. Checked i64 multiplication and addition keep their
   overflow exits. Float operations keep their order, signed
   zeros and NaN class; no fused multiply-add.
5. The admitted loop contains no call or reentry, no write
   through either slot or an alias, no overwrite, release or
   capture of either owner, no mutation of any collection and no
   third owner, over the whole natural loop. A loop over one
   vector keeps its route, including one that reads the same
   slot twice, such as `a[j] * a[j]`. Two packed arrays keep
   their route; a two-array loop with the length in the
   condition is out of scope.
6. The boundary witnesses of seq 40540 on 7fbfc4fc are this
   record's base witnesses. Before any engine edit, repeat them
   on the frozen probe sources for each timed header: the
   attempts, the refusing opcode and pc, and the reason. If a
   timed ordinary-vector header already enters, withdraw. If one
   refuses for another reason, report it before editing.
7. If the change alters the admission of any loop other than
   two-vector reads becoming native, report the exact shapes and
   confirm them in writing before the gate is scored.
8. No new bytecode opcode, engine value, payload variant or
   dependency. The only extension of the IR audit's memory
   permissions is the read-only tagged-Vec field load specified
   in Decision 3. The new entry is the dedicated read-only entry
   of Decision 2. No pinned function is expected to change; if
   one must, the exact pair is confirmed in writing before the
   gate is scored. Every row keeps its ordinary bands. One
   candidate, one scored gate. A red row stops the record for
   review.
9. The comparison in `probes/packed-array/` gains a two-vector
   dot mode, and its sources and method are fixed by hash before
   any other edit. For f64 and i64 at 256, 4,096 and 65,536
   elements, it times the dot over two ordinary vectors with the
   length before the loop and in the condition, the dot over two
   packed arrays with the length before the loop, and the
   ordered C dot, all with native code on and the same inputs,
   over six counterbalanced rounds with the long window. Integer
   inputs are bounded so that no checked operation overflows;
   the C float dot multiplies and adds separately with no fused
   multiply-add. Construction and start-up are outside the scan
   slope. The adjacent-cast spelling is checked for parity and
   entry, not timed. Every result equals C's as decoded bits, in
   both native modes. Freeze the exact pass counts (0, k and 4k,
   k = 2^23/n) and actor orders with the probe. Report entry and
   tag-validation cost separately in an unscored diagnostic that
   identifies the measurement boundary and counts actual region
   entries; report the first and a subsequent entry on the same
   inputs. If the base never enters, record that fact. A
   repeated scan inside one containing-region invocation incurs
   no second entry.
10. The limits, for each of the twelve primary cells (two kinds,
    two vector spellings, three lengths), as the median of six
    within-round scan-slope ratios from one scored run on the
    commit handed for signing, on a quiet host: the vector dot
    is at most 1.50 times the packed dot, and at most 5.0 times
    C for f64 and 9.0 times C for i64. In each of the six packed
    cells, the candidate's packed/C may not exceed 1.15 times
    the published base's. A nonpositive slope invalidates the
    measurement. A miss stops the record for review.

## Controls

1. Both vector spellings and the adjacent cast, for each kind,
   agree with the interpreter and with C at lengths 1, 7, 8, 9,
   64 and 65 and at the timed lengths, in both native modes.
2. Exits. Complete invocations under the interpreter, the
   simulator and the native hook agree in result or error,
   location, output, frame and remaining fuel at every initial
   fuel from zero through one more than suffices, across the
   left read, the right read, the multiplication, the addition
   and the condition. The fixtures include a right vector
   shorter than the left after a safe prefix, an empty right
   vector, a negative start, i64 overflow in the multiplication
   and in the addition, and float inputs with signed zeros,
   infinities and NaN.
3. The lowered IR of each timed vector scan contains two
   independent element loads, each from its own operand's
   numeric field at the proven stride, and no snapshot is used
   on this route, shown by a counter or by a successful entry
   with the scratch unavailable. For each kind and each timed
   spelling, a native entry and a normal exit are witnessed
   apart from the timings, naming the header that entered.
   Exercise the dedicated entry's pre- and post-optimization
   audit with negative IR controls for a crossed operand length,
   a wrong stride or field address, and a write through an
   operand. The ordinary and packed permissions must remain
   distinct.
4. For each of the following, compare the result or error with
   the interpreter and record whether a region is built and
   whether it enters: the same vector in both slots; two
   distinct input vectors with an additional live alias to one
   of them; a push through an alias before the loop; a mixed tag
   in the left vector, and in the right vector before and after
   the prefix the loop reads; mismatched kinds; a right vector
   longer than the left; both vectors empty and one empty; two
   reads at different indices; the right vector read first, with
   the length still taken from the left; a write, push or call
   in the loop; either owner reassigned in the loop; a third
   vector read in the loop; and `a[j] * a[j]` over one vector,
   which keeps its current route. Also bound the loop by b.len()
   with a shorter a, and compare the first failing a[j] span and
   fuel with interpretation.
5. Every previously admitted loop keeps its route: the
   single-vector scans of ADRs 0385, 0392, 0394, 0395 and 0396,
   and the packed scans of ADRs 0391 to 0393 and 0396. The
   Results record, for each timed header in each spelling, the
   attempts the analyzer made on the base and on the candidate.
6. All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
7. The Results record the relative relocation counts of the
   installed runner and engine image on the candidate and its
   base, and what executes on the scored rows.
8. The comparison of Decision 9, with the limits of Decision 10,
   in the Results.
9. One complete final.
