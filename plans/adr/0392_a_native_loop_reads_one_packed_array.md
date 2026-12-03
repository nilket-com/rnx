# ADR 0392: A native loop reads one packed array

Status: Proposed

Base: published d1330911 (ADR 0391).

## Problem

1. ADR 0391 made a native region read two packed arrays in
   place. Its float dot product runs at 3.00, 2.95 and 3.25
   times C at 256, 4,096 and 65,536 elements.
2. The same region refuses a loop with a single read site. An
   indexed sum, `sum += a[i]`, over one packed array still runs
   interpreted. ADR 0389 measured it at 36.7 to 43.7 ns an
   element with native code on, against 0.20 to 0.42 ns for C.
   The analysis counts read sites, not arrays: two sites on one
   array are admitted already, and one site is filtered out.
3. The simplest loop over one sequence of numbers should not be
   slower than a loop over two.

## Decision

1. A native region admits a loop with one or more read sites on
   one or two packed arrays of 64-bit integers or 64-bit floats.
   Everything ADR 0391 decided about the operands, entry,
   failures, fuel, float semantics, the sealed read-only entry
   and the IR audit applies unchanged. A single array is passed
   as the same view in both operand positions of that entry, so
   no new entry, signature or audit permission is added.
2. The measured loop is the indexed sum: `n = a.len() as i64`
   once, `i` and the typed accumulator at zero, and `sum +=
   a[i]; i += 1` while `i < n`.
3. Boolean arrays are not part of this record. Their bits are
   packed, so reading one needs its own audited byte load, bit
   selection and logical-length check; that is a later record
   with its own bar.
4. No new opcode, engine value, payload variant, dependency or
   audit permission. No pinned function is expected to change;
   if one must, the exact pair is confirmed in writing before
   the gate is scored. Every row keeps its ordinary bands. One
   candidate, one scored gate. A red row stops the record for
   review.
5. The comparison in `probes/packed-array/` gains a sum mode
   over one packed array beside the existing dot mode. Its
   sources and method are fixed by hash before any other edit.
   It reports, for both element types at 256, 4,096 and 65,536
   elements, the sum over a packed array with native code off
   and on and over a vector with native code on, each beside C,
   first on the published base and then on the candidate. The
   sum template reads the array or vector length once before the
   scans and uses that bound. All six series use the frozen long
   window, with construction outside the scan slope, and the
   same paired C sum on base and candidate. Every timed result
   equals C's as decoded bits, and native entry is witnessed
   apart from the timings.
6. The limit is a float sum over one packed array, native on, of
   at most 4.0 times C at each of the three lengths. It is
   scored as the median of six within-round native over C
   scan-slope ratios, separately at each length, from one scored
   run on the commit handed for signing, on a quiet host; a
   nonpositive slope invalidates the measurement. A miss stops
   the record for review. The integer figures are reported
   beside their C program and are not held to a limit.

## Controls

1. For each element type the native sum, the interpreted one and
   C agree, exactly for integers and under ADR 0391's Decision 5
   for floats, at lengths 1, 7, 8, 9, 64, 65 and the three timed
   lengths, including signed zeros, infinities and a NaN.
2. A loop that runs past the end, one that starts below zero,
   and an integer overflow after a valid prefix fail as the
   interpreted loop does, with the same kind, fields, span and
   earlier effects.
3. Complete invocations under the interpreter, the simulator and
   the native hook agree at every initial fuel through one more
   than needed for the small fixtures, as in ADR 0391's Control
   3.
4. For each numeric element type, inspect the lowered IR of the
   timed template's scan: its single source read emits exactly
   one array-element load, guarded by the first operand's
   length, and no load from the second operand. Separately
   witness native entry and a normal exit for the sum and a
   second single-site expression such as `sum += a[i] * x`. An
   empty array and a boolean array run the ordinary loop. The
   two-array cases of ADR 0391 still enter natively and agree.
5. All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
6. The Results record what executes on the scored rows and the
   relative relocation counts of the installed runner and of the
   engine image on the candidate and its base.
7. The comparison of Decision 5, with its figures and the limit
   of Decision 6 in the Results.
8. One complete final.
