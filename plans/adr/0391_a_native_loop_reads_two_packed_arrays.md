# ADR 0391: A native loop reads two packed arrays

Status: Proposed

Base: published a706dbdf (ADR 0390).

## Problem

1. The premise of the language is numerics as fast as C with
   nothing imported. A native region reads at most one vector,
   through a copy whose elements are validated at each entry,
   and ADR 0385 measured an indexed float sum over one vector at
   2.00 to 2.13 times C. A loop over two sequences, a dot
   product among them, stays interpreted.
2. ADR 0389 added the packed array: an immutable typed buffer of
   64-bit integers, 64-bit floats or booleans, kept by the new
   engine's compiler in a private local slot that only the array
   operations and a binding-to-binding copy can read. Its reads
   are interpreted. Its Results measured an indexed sum over one
   packed array at 36.7 to 44.0 ns an element in both native
   modes, against 0.20 to 0.42 ns for C, as the reference for
   this record.
3. A packed array is immutable once published, and its private
   slot proves where every reference to it comes from. A native
   region can therefore read it in place: no copy at entry, no
   per-element check of type, no write back.

## Decision

1. In a plain file on the new engine, a native region admits a
   loop whose body reads two packed arrays by index with the
   loop counter, both of 64-bit integers or both of 64-bit
   floats, and combines the two elements with the scalar
   arithmetic native regions already admit. The dot product is
   the measured case. The loads are recognized one at a time,
   not as a dot-product pattern, so other expressions of the
   same shape are admitted by the same rule. Booleans, mixed
   element types, more than two arrays and any other array
   operation inside the region are not part of this record.
2. The measured loop computes `n = a.len() as i64` once, starts
   `i` and the typed accumulator at zero, and advances `i` by
   one while `i < n`. No equal-length precondition is imposed: a
   longer second array contributes only its prefix, a shorter
   one fails at the first missing element after the earlier
   iterations have run, and an empty first array gives zero.
3. Each array is read in place from the store's own buffer. At
   entry the region resolves both handles once and checks their
   element types against those it was compiled for. During the
   region neither handle is copied, retained, released or
   written per element, and no other code runs that could change
   them. Both receivers are loop-invariant, are not written,
   released or converted in the region, and are not scalar
   results of the region. Two aliases of one array are allowed.
   A check that fails at entry runs the ordinary interpreted
   loop with no state changed. If either array is empty, the
   region is not entered and the interpreted loop runs.
4. Every load is checked against its own array's length. A
   failing read fails exactly as the interpreted read of ADR
   0389 does at that element: a negative index fails in
   converting the index, an index at or past the end fails with
   the index and the length of the array that ran out, and the
   failure points at the same source span. Iterations before the
   failure take effect exactly as interpreted, as does a checked
   integer overflow of the multiply or the add. On a failing
   load or checked arithmetic operation the region commits
   earlier completed instructions and retries the faulting
   instruction in the interpreter, at its original pc with its
   pre-charge fuel. At every fuel boundary near entry, near a
   failure and at the end, the native run, the simulator and the
   interpreter agree.
5. Loads and copies preserve all f64 bits. Multiply and add
   execute separately in source order, with no contraction and
   no reassociation. Non-NaN arithmetic results agree bit for
   bit, including signed zero. Arithmetic NaNs agree by class
   under ADRs 0235 and 0384.
6. The native code receives each array as a read-only base and
   length through a separately sealed entry, beside the existing
   scalar and collection entries. Safe Rust holds both shared
   slices across the synchronous call and ends those borrows
   before commit. The IR audit, before and after optimization,
   permits only an eight-byte load from that operand's base with
   its own length and Spectre-clamped index, including the
   existing verified constant-zero address form on nonempty
   storage. It rejects stores to either operand, aliased or not,
   and crossed base and length pairs. The existing machine-code
   audit also runs.
7. No new opcode, engine value, payload variant, dependency or
   audit permission beyond the read-only operand of Decision 6.
   No function the fixed-route gate pins is expected to change.
   If one must, the exact pair is confirmed in writing before
   the gate is scored, as in ADR 0389. Every row keeps its
   ordinary per-record and cumulative bands. One candidate, one
   scored gate: a red row stops the record for review.
8. The comparison in `probes/packed-array/` gains a dot mode: a
   Rune file over two arrays and the matching C program. Its
   sources and method are fixed by hash before any other edit.
   It reports, for 64-bit integers and 64-bit floats at 256,
   4,096 and 65,536 elements, the dot product over two packed
   arrays with native code off and on and over two vectors with
   native code on, each beside C, first on the published base
   and then on the candidate. The arrays are built outside the
   timed scans. Every timed result equals C's as decoded bits.
   Native entry is witnessed apart from the timings.
9. The limit is a float dot product over two packed arrays,
   native on, of at most 4.0 times C at each of the three
   lengths, from one scored run on the commit handed for
   signing, on a quiet host. The median of six within-round
   native over C scan-slope ratios is scored separately at each
   length, using the frozen long window; a nonpositive slope
   invalidates the measurement. A miss stops the record for
   review. The integer figures are reported beside their C
   program and are not held to a limit. The Results claim
   nothing about other loops.

## Controls

1. For each element type, the native dot product, the
   interpreted one and C agree under Decision 5 for floats and
   exactly for integers, at lengths 1, 7, 8, 9, 64, 65 and the
   three timed lengths. Inputs cover distinct arrays, one array
   with itself, a longer second array, signed zeros, infinities,
   a NaN and one input that distinguishes a separate multiply
   and add from a fused one. The timed inputs are finite and
   their outputs bit-exact.
2. A shorter second array, an index past the end of either array
   from a loop that runs too far, and a negative index from a
   loop that starts below zero each fail as the interpreted loop
   fails, with the same kind, fields and span. Earlier
   iterations take effect identically. A checked integer
   overflow after a valid prefix does the same.
3. Independent complete invocations run under the interpreter,
   the simulator and the native hook with each initial fuel from
   zero through one more than needed for the small fixtures.
   Their slots, types, remaining fuel, and exit or error
   position are compared. Native entry is witnessed on failing
   as well as successful nonempty cases.
4. An empty array, mismatched element types, and arrays packed
   from booleans run the ordinary loop with the interpreter's
   result. Regions that write or release an array receiver,
   convert an array, call a host function or read a third array
   are not admitted natively and give the interpreter's results.
5. IR-audit tests refuse a load not checked against its own
   operand, a store through either operand, and crossed base and
   length.
6. A witness shows that the timed nonempty loops entered native
   code with both loads and finished there. Both loads and a
   normal native exit are also witnessed for a second
   expression, such as `sum += a[i] - b[i]`, and for two local
   names that alias one array. At the native boundary the two
   views are verified to point at the arrays' actual buffers.
   All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
7. The Results record what executes on the scored rows and the
   relative relocation counts of the installed runner and of the
   engine image on the candidate and its base.
8. The comparison of Decision 8, with its figures and the limit
   of Decision 9 in the Results.
9. One complete final.
