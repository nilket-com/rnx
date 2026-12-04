# ADR 0400: A Boolean vector loop reads the length in its condition

Status: Proposed

Base: published 0d057f8c (ADR 0399).

## Problem

1. A loop over an ordinary vector of Booleans with the bare
   length in its condition, `while j < v.len()`, stays
   interpreted. The same loop with the length read before it, or
   with an adjacent `as i64` in the condition, enters through
   the Bool attempt and the entry snapshot that copies each
   Boolean to an eight-byte scratch cell (ADRs 0396 and 0398).
   On 0d057f8c, in Codex's witness of seq 40859 over nine
   Boolean elements, the one-scan bare form at header 13 refuses
   the scalar attempt at the `Len` at pc 14 (Op), the I64
   attempt at the branch at pc 19 (Type) and the Bool attempt at
   the copy at pc 13 (Type). In the three-pass form the
   containing header 13 refuses at pc 18, 23 and 17 in the same
   way, and the inner header 17 refuses CollectionInner. Nothing
   enters. Packed Boolean arrays enter with both bound
   spellings.
2. The Bool refusal comes from the exit proof at a fuel exit. In
   the three-pass fixture, slot 9 holds the raw U64 from the
   `Len` at pc 18, and on the true arm the I64 increment literal
   at pc 24 overwrites it. At the next fuel exit at pc 17 the
   slot's join is the original value, the raw length or the
   other write. One static length flag on the exit cannot say
   which tag to restore on both paths. The adjacent cast
   consumes the raw length in its own slot, so it does not meet
   this join.

## Decision

1. A region may read one ordinary vector of Booleans in one
   receiver slot with the bare length of that receiver in its
   signed loop condition, `j < v.len()`, through the existing
   read-only entry snapshot and the existing Bool type evidence.
   The rule depends on the operations, the receiver slot and the
   proven write paths, not on names or the benchmark source.
2. Every exit restores the frame the interpreter would have.
   Where a slot that can hold the raw U64 length is overwritten
   on some paths before an exit, each proven path reaches that
   exit's resume pc through an existing exit whose descriptor
   records, for that path, whether the slot holds the raw length
   or another write. The write mask, the U64 and I64 tags,
   spans, fuel and commit behavior are exact on every path. Do
   not coerce the length slot, assume the last write, or elide
   the slot because a benchmark does not read it.
3. Feasibility comes first. Before the rest of the change, show
   that distinct proven paths can select existing exit
   identifiers with the same resume pc and the correct existing
   length and no-length descriptors, within the current exit
   limits and ABI. If this needs a wider exit representation, a
   bytecode change, a weaker proof, a new memory permission, a
   new entry or a change to the snapshot, stop and report the
   evidence before widening the plan.
4. Semantics are the interpreter's. A read outside the vector,
   including a negative index, leaves native code at that read's
   pc with the state before the read, after committing the
   earlier completed operations, and the interpreter reports the
   original error there. Per-operation fuel and checked addition
   with its overflow exit are kept. A vector with non-Boolean
   elements or a snapshot exceeding the available budget
   declines entry with its frame and fuel untouched and falls
   through to the interpreter. Preserve the existing
   empty-snapshot semantics: its logical length is zero, with
   one initialized scratch sentinel, and no indexed read can
   succeed.
5. Across the whole natural loop the admitted operations on the
   receiver are its indexed reads and the bare length in the
   condition. Calls, mutation of any collection, writes through
   any slot, overwrite, release or capture of the owner, and a
   second indexed receiver stay excluded. The hoisted and
   adjacent-cast Boolean routes, the numeric and packed routes,
   and the two-owner routes keep their routes.
6. Codex's witnesses of seq 40859 on 0d057f8c are this record's
   base witnesses. Before any engine edit, freeze the probe
   sources, with no unused hoisted bound in the bare programs,
   and repeat the witnesses on them for each timed header: the
   attempts, the refusing opcode and pc, the reason and the
   entry counters. If a bare in-condition scan header already
   enters on the base, withdraw. If it refuses for a different
   reason, report the actual opcode and refusal before editing.
   The hoisted scan is the positive control and must already
   enter.
7. If the change alters the admission of any loop other than the
   bare Boolean-vector condition becoming native, report the
   exact shapes and confirm them in writing before the gate is
   scored.
8. No new bytecode opcode, engine value, payload variant,
   storage layout, entry, memory permission or dependency. No
   pinned function is expected to change; if one must, the exact
   pair is confirmed in writing before the gate is scored. Every
   row keeps its ordinary bands. One candidate, one scored gate.
   A red row stops the record for review.
9. The comparison in `probes/packed-array/` gains a
   Boolean-vector condition mode, and its sources and method are
   fixed by hash before any other edit. For 256, 4,096 and
   65,536 elements, on the existing Boolean input `i % 3 == 0`,
   it times the count `if v[j] { t += 1; }` over an ordinary
   vector of Booleans with the bare length in the condition and
   with the length read before the loop, against the existing
   ordered byte-Boolean C count, all Rune series with native
   code on, over six counterbalanced rounds with the long
   window, with 0, k and 4k passes, k = 2^23/n. Construction and
   start-up are outside the scan slope. The adjacent-cast
   spelling and the packed Boolean count are admission and
   stability controls, checked for parity and entry, not timed.
   Every result equals C's, in both native modes. Report, in an
   unscored diagnostic that counts actual region entries, the
   entry acquisition cost and the behavior over short passes, so
   the cost of copying the snapshot is visible.
10. The limits, for each of the three lengths, as the median of
    six within-round scan-slope ratios from one scored run on
    the commit handed for signing, on a quiet host: the
    bare-condition count is at most 1.25 times the hoisted count
    and at most 6.0 times the byte-Boolean C count. In each
    cell, the candidate's hoisted/C may not exceed 1.15 times
    the base's, measured in step 1 on the frozen probe. The
    limits are frozen before the baseline and candidate
    measurements. A nonpositive slope invalidates the
    measurement. A miss stops the record for review.

## Controls

1. Both bound spellings and the adjacent cast agree with the
   interpreter and with C at lengths 0, 1, 7, 8, 9, 63, 64 and
   65 and at the timed lengths, in both native modes, with all
   true, all false, alternating and the timed input. A different
   Boolean branch using the same indexed read, such as `if v[j]
   { t += 2; } else { t += 1; }`, enters and agrees.
2. The mixed join, directly. For a fuel exit after a true
   iteration that wrote the I64 value into the length slot,
   after a false iteration that left the raw U64 length, and at
   initial entry before the length has been read, the frame
   after the exit, including the slot's tag, equals the
   interpreter's. One fixture makes the raw length and the I64
   value the same bits, so a check of values alone cannot pass.
3. Exits. Complete invocations under the interpreter, the
   simulator and the native hook agree in result or error,
   location, committed state and remaining fuel at every initial
   fuel from zero through one more than suffices. The fixtures
   include a normal count, a read one past the end after a safe
   prefix, a start at -1 and an addition overflow with the count
   starting near the i64 maximum.
4. For each of the following, compare the result or error with
   the interpreter and record whether a region is built and
   whether it enters: a vector mixing Booleans and integers; an
   all-integer vector; an empty vector; an alias of the owner
   before the loop; the owner reassigned in the loop; a write,
   push or call in the loop; a second Boolean vector read in the
   loop; and a vector larger than the snapshot budget, which
   falls through to the interpreter with the frame and fuel
   untouched.
5. For the bare spelling, a native entry and a normal exit are
   witnessed apart from the timings, naming the header that
   entered. Every previously admitted loop keeps its route: the
   hoisted and cast Boolean snapshots, the single-vector numeric
   scans of ADRs 0385 and 0392 to 0396, the packed scans of ADRs
   0391 to 0393, 0396 and 0399, the two-vector scans of ADR 0397
   and the packed Boolean scans of ADR 0398. The Results record,
   for each timed header in each spelling, the attempts the
   analyzer made on the base and on the candidate.
6. All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
7. The Results record the relative relocation counts of the
   installed runner and engine image on the candidate and its
   base, and what executes on the scored rows.
8. The comparison of Decision 9, with the limits of Decision 10,
   in the Results.
9. One complete final.
