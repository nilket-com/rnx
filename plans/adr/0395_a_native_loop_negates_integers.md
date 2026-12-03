# ADR 0395: A native loop negates integers

Status: Proposed

Base: published 2cbaa821 (ADR 0394).

## Problem

1. A region's `Unary::Neg` is analyzed only as a float
   operation: it asks for a float operand, produces F64 and
   emits a float negation. An integer negation therefore refuses
   every native specialization, so a loop such as `total +=
   -a[j]` over an ordinary vector of integers runs interpreted,
   while the plain integer vector sum runs at 4.69, 4.31 and
   4.26 times C at 256, 4,096 and 65,536 elements (ADR 0392).
   Scalar integer loops and packed integer arrays refuse the
   same way; ADR 0393 tests the packed refusal.
2. The interpreter already negates integers with `checked_neg`:
   negating `i64::MIN` is an overflow error at the negation.
   Native code must keep that error, its location and the state
   at which it is reported.

## Decision

1. Integer negation becomes a supported region operation. In a
   region specialization where the operand is statically a
   64-bit integer, `Unary::Neg` produces a 64-bit integer and is
   emitted as a checked negation that leaves native code through
   the existing overflow exit at the negation's pc, with the
   slots and fuel as they were before the operation. The rule
   depends only on the operand's static type, not on the
   container, the variable names or the benchmark source. It
   applies equally to scalar regions, packed integer arrays and
   the integer specialization of an ordinary vector.
2. Do not rewrite an addition of a negated value into a
   subtraction or fold the negation into its use. `total += -x`
   must report the negation's overflow when `x` is `i64::MIN`,
   even where `total - x` would be representable.
3. Float negation, its typing, and the integer, Boolean and F64
   order of the ordinary vector's attempts are unchanged.
   Admitting integer negation must not take a loop from the F64
   specialization it gets on 2cbaa821. In particular the negated
   float sums of ADRs 0393 and 0394, the comparison with a float
   literal and the MIXED_FLOAT-peer case of ADR 0394 keep their
   routes. If admitting the negation moves the integer attempt's
   refusal of such a loop off the negation, restate the
   condition of the ADR 0394 retry so that it still fires, with
   the same bounds and evidence standard, and record the change
   in the Results.
4. Before any engine edit, witness on the published base the
   refusal of the timed integer header: the specializations
   attempted, the refusing opcode and pc, and the reason.
   Witness the same for a scalar integer negation and a packed
   integer negation. If the timed header already enters,
   withdraw. If it refuses for a reason other than the negation,
   report the opcode and refusal before editing.
5. If the change alters the admission of any loop other than
   integer negations becoming native, report the exact shapes
   and confirm them in writing before the gate is scored.
6. No new opcode, engine value, payload variant, dependency,
   audit permission or entry. No pinned function is expected to
   change; if one must, the exact pair is confirmed in writing
   before the gate is scored. Every row keeps its ordinary
   bands. One candidate, one scored gate. A red row stops the
   record for review.
7. The comparison in `probes/packed-array/` gains an integer
   negated-sum mode, and its sources and method are fixed by
   hash before any other edit. The loop adds each negated
   element to an integer total that starts at integer zero, with
   the length read once. It reports at 256, 4,096 and 65,536
   elements the integer negated sum over an ordinary vector with
   native code on, the same over a packed integer array with
   native code off and on, and the plain integer vector sum with
   native code on, each beside the paired C program, first on
   the published base and then on the candidate, with the long
   window and construction outside the scan slope. Element
   values are bounded so that no timed operation overflows.
   Every timed result equals C's as signed integer bits.
8. The limit is the integer negated sum over one vector, native
   on, of at most 6.0 times C at each length, scored as the
   median of six within-round scan-slope ratios from one scored
   run on the commit handed for signing, on a quiet host; a
   nonpositive slope invalidates the measurement. A miss stops
   the record for review. The other series are controls.

## Controls

1. The vector integer negated sum agrees with the interpreter
   and with C at lengths 1, 7, 8, 9, 64 and 65 and at the timed
   lengths.
2. Overflow and exits. For the vector, a scalar loop and a
   packed array, complete invocations under the interpreter, the
   simulator and the native hook agree in result or error, error
   location and output at every initial fuel through one more
   than needed, for an integer operand at MIN on the first
   iteration and after a safe prefix, MIN+1, MAX, zero, a
   representable negation whose following addition overflows,
   and total = -1 with operand MIN. For the two indexed forms,
   also cover a read past the end and a negative starting index.
   The overflow cases report the negation's pc, or the
   addition's where the addition overflows. For each short
   fixture sweep fuel from zero through one more than suffices
   for its value or non-fuel error. At the first sufficient fuel
   for each arithmetic fault, check that the interpreter,
   simulator and native hook report the same failing pc.
3. Lowered IR of the timed scan contains one element load and
   one checked negation with an overflow exit; native entry and
   a normal exit are witnessed apart from the timings. A scalar
   integer negation and a packed integer negation each enter
   with a normal exit.
4. For each of the following, compare the result or error with
   the interpreter and identify the target scan header
   separately from any construction loop. A failed element guard
   prevents entry; an empty scan agrees at zero iterations. For
   mutation inside the loop, record its base refusal or guarded
   behavior and preserve it. The cases are: an empty vector; a
   vector mixing integers and floats; a vector of Booleans; a
   vector changed through an alias to contain a non-integer
   beyond the touched index before entry; a mutation in the loop
   that changes an element's type.
5. The float routes of Decision 3 still enter and agree, as do
   the vector sum of ADR 0385 and the packed sum, dot and
   negated sum of ADRs 0391 to 0393. For 0394's bare -a[j] and
   -a[j]*x with an unknown peer, check separately whether a
   region was built and whether it entered on float input.
   Preserve the lack of an F64 retry without positive float
   evidence. Report any new guarded integer specialization on
   these shapes under D5 before scoring. For the timed integer
   shape and for the ADR 0394 timed float shape, the Results
   record which specializations the analyzer attempted on the
   base and on the candidate.
6. All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
7. The Results record the relative relocation counts of the
   installed runner and engine image on the candidate and its
   base, and what executes on the scored rows.
8. The comparison of Decision 7, with the limit of Decision 8,
   in the Results.
9. One complete final.
