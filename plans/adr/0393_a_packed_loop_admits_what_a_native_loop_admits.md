# ADR 0393: A packed loop admits what a native loop admits

Status: Proposed

Base: published 21a79a95 (ADR 0392).

## Problem

1. ADR 0392 made a native region read one packed array in place;
   the float sum runs at 2.06, 2.02 and 2.04 times C at 256,
   4,096 and 65,536 elements.
2. A region that reads a packed array is admitted in two steps.
   A packed prefilter finds the reads and confines their owners,
   and it also refuses every operation outside a fixed list. The
   shared analysis then types and admits the region like any
   other. The two lists have drifted apart. Float negation,
   `Unary::Neg`, is admitted, typed and lowered by the shared
   analysis since ADR 0387, but the prefilter's list has no
   unary operation, so `total += -a[j]` over a packed array runs
   interpreted. Codex's boundary report (seq 40228) identifies
   this from the code; it is not yet witnessed on a runner.
3. A second list kept beside the first will drift again with
   each operation added to native regions. Admission should be
   decided in one place.

## Decision

1. The packed prefilter finds the packed reads, records the one
   or two owners and confines each owner to the receiver of a
   read, as now. Only the recognized ARRAY_INDEX call supplies a
   packed element read. Raw Get, Set, Push and IterNext retain
   their refusal in a packed region. For scalar computation and
   bounded scalar script calls, the shared analysis decides
   admission and typing. Every admitted operation accounts for
   all source and destination slots when checking owner
   confinement.
2. Before any engine edit, witness on the published base that
   the timed negated-sum template is refused by the packed
   prefilter at its `Unary::Neg`, and that the matching plain
   sum enters. If the target header already enters, withdraw. If
   it declines for a different reason, report the actual opcode
   and refusal before editing.
3. Also before any engine edit, list each operation kind that
   the shared analysis admits and the packed prefilter refuses
   on the base, with the code that admits it. Each kind on that
   list that can occur in a packed region on the candidate gets
   a control under Control 4. A kind that cannot be made to
   enter is reported, with the reason.
4. Integer negation is not part of this record: the shared
   analysis does not admit it, and this record changes no typing
   rule. Owner confinement, entry, failures, fuel, float
   semantics, the sealed read-only entry and the IR audit of
   ADRs 0391 and 0392 apply unchanged.
5. No new opcode, engine value, payload variant, dependency,
   audit permission or entry. No pinned function is expected to
   change; if one must, the exact pair is confirmed in writing
   before the gate is scored. Every row keeps its ordinary
   bands. One candidate, one scored gate. A red row stops the
   record for review.
6. The comparison in `probes/packed-array/` gains a negated-sum
   mode, `total += -a[j]` over 64-bit floats, beside the sum and
   dot modes. Its sources and method are fixed by hash before
   any other edit. It reports at 256, 4,096 and 65,536 elements
   the negated sum over a packed array with native code off and
   on and over a vector with native code on, each beside the
   same paired C program, first on the published base and then
   on the candidate, with the long window, the length read once
   and construction outside the scan slope. Every timed result
   equals C's as decoded bits.
7. The limit is the negated float sum over one packed array,
   native on, of at most 4.0 times C at each length, scored as
   the median of six within-round scan-slope ratios from one
   scored run on the commit handed for signing, on a quiet host;
   a nonpositive slope invalidates the measurement. A miss stops
   the record for review.

## Controls

1. The negated sum agrees with the interpreter and with C at
   lengths 1, 7, 8, 9, 64 and 65 and at the timed lengths, and
   on separate fixtures whose elements are both zeros, both
   infinities and NaNs of either sign with a payload. For the
   ordered sum, compare finite results and signed zero by bits
   and arithmetic NaNs by class. Separately observe the negated
   element before addition on a witnessed packed native path;
   compare its bits with the input bits XOR the f64 sign bit,
   including both zeros, infinities and signed NaNs with
   payloads.
2. A loop that runs past the end, one that starts below zero,
   and a negated element in a second expression such as `total
   += -a[j] * x` exit as the interpreted loop does; complete
   invocations under the interpreter, the simulator and the
   native hook agree at every initial fuel through one more than
   needed.
3. Lowered IR of the timed scan contains one element load
   guarded by the first operand's length and one float negation;
   native entry and a normal exit are witnessed apart from the
   timings.
4. Each operation kind listed under Decision 3 that can enter is
   witnessed entering a packed region natively, with interpreter
   agreement; integer negation, mixed integer and float
   operands, a host call, an owner used other than as a
   receiver, an empty array and a boolean array still run the
   ordinary loop with no native entry. Classify Unary::Neg,
   Call, Get, Set, Push and IterNext, distinguishing projected
   packed reads from raw bytecode. For a scalar script leaf
   admitted by the existing inline summary, witness packed
   native entry and a normal exit; compare interpreter,
   simulator and native outcomes through callee-fuel replay and
   a callee fault, and verify refusal with insufficient frame or
   slot room. Check raw collection operations on a distinct
   receiver, an iterator header, and negation using a packed
   owner as source or destination all decline the packed region.
   Check the target header independently of other loops in the
   file.
5. The sum and dot cases of ADRs 0391 and 0392 still enter and
   agree.
6. All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
7. The Results record the relative relocation counts of the
   installed runner and engine image on the candidate and its
   base, and what executes on the scored rows.
8. The comparison of Decision 6, with the limit of Decision 7,
   in the Results.
9. One complete final.
