# ADR 0394: A native loop negates float vector elements

Status: Proposed

Base: published 977b6901 (ADR 0393).

## Problem

1. ADR 0393 made `total += -a[j]` over a packed float array run
   natively at 2.53, 2.59 and 2.75 times C at 256, 4,096 and
   65,536 elements. The same loop over an ordinary vector of
   floats still runs interpreted, at 108.06, 115.25 and 112.13
   times C on the same run, while the plain vector sum runs at
   about 2 times C.
2. An ordinary vector's element type is not known statically: a
   raw Get yields an untyped value. Region analysis tries the
   64-bit integer and Boolean specializations first and retries
   the region as F64 only when the instruction that refused
   carries float evidence of its own (`float_element_refusal`).
   In the plain sum that instruction is the addition, whose
   accumulator is a known float. In the negated sum it is the
   negation, at pc 31, whose operand is the untyped element; the
   float accumulator is one operation further on and is not
   consulted. The witness on 21a79a95, the base of ADR 0393 (seq
   40274) showed that an explicit F64 analysis of that header
   succeeds and emits the float negation; the region is lost
   only because F64 is never tried.
3. The element's type is already checked where it matters: entry
   verifies the vector's actual elements before running the F64
   specialization. What is missing is a reason to try it.

## Decision

1. Keep the existing retry rules. Add one retry for an ordinary
   single-receiver indexed vector region when the integer and
   Boolean attempts both report a type refusal at the same
   Unary::Neg. Within eight raw instructions on either side of
   Neg (count every instruction), trace its input back to a raw
   Get from that receiver and its result forward to a supported
   float arithmetic or comparison operation. The other operand
   must carry the static float evidence that the existing retry
   accepts at a refusing instruction, F64 or MIXED_FLOAT, before
   the operation. NON_FLOAT_TOP is insufficient. Follow only
   unambiguous scalar copies on straight-line fall-through
   edges. Stop without new evidence at a split, join, back edge,
   escape, overwrite or release of the value being traced before
   its required use, or exhaustion of the bound. A release of an
   earlier source after its last use is allowed. On a match, try
   the existing F64 specialization.
2. The evidence is only a reason to try F64. It confers no type
   on the vector, on other reads or on the negated value, and
   does not change the integer and Boolean order. The F64
   specialization, its typing and the entry check of the
   vector's elements are unchanged; the F64 entry check declines
   a vector containing any non-float element. The search runs
   only after this refusal, and no fact table is built for other
   headers.
3. Before any engine edit, witness on the published base that
   the timed vector negated sum refuses its scan header at the
   `Unary::Neg` for both integer and Boolean, and that F64 is
   not attempted. If the header already enters, withdraw. If it
   declines for a different reason, report the actual opcode and
   refusal before editing. For a negation compared with a known
   float, a comparison of two untyped reads, a script call in
   the body and a bare negation, record the attempted
   specializations and the observed outcome at the target
   header: analysis refusal, failed entry check, or successful
   entry. Identify the refusing instruction or failed guard
   where applicable.
4. Integer negation, script and host calls in an ordinary
   indexed body, iterator headers, a second collection, and a
   bare negation with no float use keep their current decisions.
   A push of a float earlier in the function is not evidence: it
   cannot show the vector's current contents.
5. No new opcode, engine value, payload variant, dependency,
   audit permission or entry. No pinned function is expected to
   change; if one must, the exact pair is confirmed in writing
   before the gate is scored. Every row keeps its ordinary
   bands. One candidate, one scored gate. A red row stops the
   record for review.
6. The comparison in `probes/packed-array/` gains a selector
   that scores the vector series of the negated-sum mode. Its
   sources and method are fixed by hash before any other edit.
   It reports at 256, 4,096 and 65,536 elements the negated sum
   over a vector with native code on, and over a packed array
   with native code off and on, each beside the same paired C
   program, first on the published base and then on the
   candidate, with the long window, the length read once and
   construction outside the scan slope. Every timed result
   equals C's as decoded bits.
7. The limit is the negated float sum over one vector, native
   on, of at most 4.0 times C at each length, scored as the
   median of six within-round scan-slope ratios from one scored
   run on the commit handed for signing, on a quiet host; a
   nonpositive slope invalidates the measurement. A miss stops
   the record for review. The packed series are controls.

## Controls

1. The vector negated sum agrees with the interpreter and with C
   at lengths 1, 7, 8, 9, 64 and 65 and at the timed lengths,
   and on separate fixtures whose elements are both zeros, both
   infinities and NaNs of either sign with a payload. Finite
   results and signed zero compare by bits and arithmetic NaNs
   by class.
2. A loop that runs past the end, one that starts below zero,
   and the negated element in a second expression such as `total
   += -a[j] * 2.5` exit as the interpreted loop does; complete
   invocations under the interpreter, the simulator and the
   native hook agree at every initial fuel through one more than
   needed.
3. Lowered IR of the timed scan contains one element load and
   one float negation; native entry and a normal exit are
   witnessed apart from the timings. A second shape, whose
   negated element reaches a different supported float
   operation, also enters with a normal exit.
4. Each of these runs the ordinary loop with no native entry and
   gives the interpreter's result, or keeps its base
   specialization: integer and Boolean vectors; a vector whose
   element beyond the touched index is not a float; a vector
   changed through an alias to contain a non-float beyond the
   touched index before entry; an overwrite or a join between
   the read and the negation, or between the negation and its
   float use; a mutation in the loop that changes an element's
   type; and a bare negation with no float use. For the join and
   overwrite controls, exclude independent float evidence and
   witness that the new retry does not fire. Exercise the search
   at its instruction limit and one instruction beyond it. A
   peer that is NON_FLOAT_TOP gives no evidence and the retry
   does not fire. A MIXED_FLOAT peer in a non-accumulating
   operation retries F64, and the entry check declines a vector
   containing a non-float element.
5. For the timed shape and for at least one shape of Control 4,
   the Results record which specializations the analyzer
   attempted on the base and on the candidate, and that the
   evidence search ran only after the negation's type refusal.
6. The vector sum of ADR 0385 and the packed sum, dot and
   negated sum of ADRs 0391 to 0393 still enter and agree.
7. All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
8. The Results record the relative relocation counts of the
   installed runner and engine image on the candidate and its
   base, and what executes on the scored rows.
9. The comparison of Decision 6, with the limit of Decision 7,
   in the Results.
10. One complete final.
