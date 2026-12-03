# ADR 0396: A native loop reads the length in its condition

Status: Proposed

Base: published a1e32809 (ADR 0395).

## Problem

1. The 0385 vector scan uses a literal loop bound. The later sum
   probes read the length before the scan. The common spelling,
   `while j < a.len()`, keeps the loop interpreted. On a1e32809
   the scalar attempt refuses at the length read before any
   collection attempt: at `Len` for an ordinary vector (pc 26 in
   the 0385 f64 sum, pc 23 in the 0392 i64 sum) and at the
   one-argument `ARRAY_LEN` intrinsic call for a packed array
   (pc 32 in the 0393 negated sum). The ordinary dispatch tries
   a collection only after a refusing Get, Set or Push, and the
   packed dispatch only after a refusing `ARRAY_INDEX`; the
   length read comes first, so neither runs. The same holds with
   an explicit `as i64` after the length.
2. `len()` returns a U64 on both owners. A signed comparison
   with an I64 index converts the right operand, and a negative
   index still enters the body and faults at the read. The
   region's scalar exits cannot express a U64.

## Decision

1. A length read in the loop condition becomes a supported
   region operation when the receiver is the single owner of the
   loop's indexed reads, an ordinary vector or a packed numeric
   array. When the scalar attempt refuses at a length read whose
   receiver is the same frame slot as an indexed read in the
   same loop, the existing collection attempts run for that
   owner in their existing order and with their existing entry
   checks. In the native code the length is the logical length
   the entry check already validates, read once per entry and
   held for that invocation. It covers `j < a.len()` and the
   same comparison with an `as i64` directly after the length
   read. The rule depends on the operations and the receiver
   slot, not on names or the benchmark source.
2. The receiver must be stable over the whole admitted loop,
   including nested loops and every edge. Within the loop its
   only uses are the recognized length read and indexed reads.
   For the packed owner these uses are the exact ARRAY_LEN and
   ARRAY_INDEX intrinsics with their validated argument lists.
   Passing the receiver to any other call refuses this path.
   Refuse the loop if the receiver slot is overwritten or
   released, if the receiver is passed, stored or captured, if
   the loop contains any collection mutation (Set included, as a
   deliberate conservative cut), or if it contains an effectful
   or reentrant call. An alias that exists before entry is
   harmless because nothing in the loop can mutate through it. A
   mutation before entry is seen by the fresh view at that
   entry.
3. The comparison keeps its signed semantics. Any projection of
   the U64 length is confined to the proved comparison. At every
   observable exit, the real U64 value is reconstructed or the
   temporary is proved dead. Fuel charge points, errors,
   locations and frame state are unchanged at every exit. If
   this needs a general unsigned region type or changes the fuel
   or exit contract, stop and report before widening the plan.
4. The boundary witnesses of seq 40484 on a1e32809 are this
   record's base witnesses. Before any engine edit, repeat them
   on the frozen probe sources for each timed in-condition
   header: the attempts, the refusing opcode and pc, and the
   reason. If a timed header already enters, withdraw. If one
   refuses for another reason, report it before editing.
5. Loops that read the length before the loop keep their routes,
   attempts and attempt order. The new path is tried only after
   the specific length refusal and with same-owner indexed-read
   evidence. If the change alters the admission of any other
   loop, report the exact shapes and confirm them in writing
   before the gate is scored.
6. No new opcode, engine value, payload variant, dependency,
   audit permission or entry. No pinned function is expected to
   change; if one must, the exact pair is confirmed in writing
   before the gate is scored. Every row keeps its ordinary
   bands. One candidate, one scored gate. A red row stops the
   record for review.
7. The comparison in `probes/packed-array/` gains matched pairs,
   and their sources and method are fixed by hash before any
   other edit. Each pair has one scan in two spellings that
   differ only in the bound: `j < a.len()` against an explicit
   `let n = a.len() as i64` before the loop. The construction,
   scan body, bounded inputs and pass windows are identical.
   There are three primary rows, each with native code on: the
   plain f64 sum over one ordinary vector, the plain i64 sum
   over one ordinary vector, and the negated f64 sum over one
   packed array. The plain f64 sum over one packed array is a
   correctness control. Each row is paired with the existing
   ordered C sum of the same kind and, for the negated row, the
   same negation. Lengths are 256, 4,096 and 65,536. Measure
   first on the published base and then on the candidate, with
   the two Rune spellings and C interleaved over six
   counterbalanced rounds, and with construction and start-up
   outside the scan slope. Every timed result equals C's: float
   results as decoded bits, integer results as signed integer
   bits.
8. The limit, per primary row at each length: the median of six
   within-round ratios of the in-condition ns/element to the
   hoisted ns/element is at most 1.25. It is scored from one
   scored run on the commit handed for signing, on a quiet host.
   A nonpositive slope invalidates the measurement. A miss stops
   the record for review. For each of the nine primary cells,
   compute hoisted/C on each revision as the median of the six
   within-round hoisted/C slope ratios. If the candidate value
   exceeds 1.15 times the published-base value, stop for review.
   Report both spellings' ratios to C. The plain packed f64
   correctness control is unscored.

## Controls

1. Both spellings of each primary row and the correctness
   control agree with the interpreter and with C at lengths 1,
   7, 8, 9, 64 and 65 and at the timed lengths, in both native
   modes.
2. Exits. For an ordinary vector and a packed array, in both
   spellings with the length in the condition, complete
   invocations under the interpreter, the simulator and the
   native hook agree in result or error, location, output and
   remaining fuel at every initial fuel from zero through one
   more than suffices. The fixtures include a normal scan, a
   read one past the end after a safe prefix (for example `a[j +
   1]`), and a start at -1, which enters the body and faults at
   the read. Sweep fuel across the length read, the cast and the
   comparison. If a length temporary can be observed after an
   exit, observe its U64 tag.
3. The lowered IR of each timed in-condition scan takes its
   bound from the entry view, with no call for the length, and
   contains one element load. For each primary row, separately
   witness a native entry and a normal exit on both the base and
   candidate for the explicitly hoisted control, and on the
   candidate for both the bare and adjacent-cast condition.
   Identify the containing pass header and the inner scan header
   separately, and name the header that actually entered.
4. For each of the following, compare the result or error with
   the interpreter, identify the scan header separately from any
   construction loop, and record whether a region is built and
   whether it enters: a push through an alias before the loop,
   which the entry must reflect; a push, pop or clear in the
   loop, directly and through an alias; a Set in the loop; the
   receiver reassigned in the loop; the receiver passed to a
   function in the loop; the length of one vector with reads
   from another; an empty vector; a vector mixing integers and
   floats; a packed array of Booleans.
5. Keep the existing routes of the 0385 literal-bound vector sum
   and the previously admitted hoisted scans, including the 0392
   vector sum, the packed scans of ADRs 0391 to 0393 and the
   negated scans of ADRs 0394 and 0395. The Results record, for
   each timed header in both spellings, the attempts the
   analyzer made on the base and on the candidate.
6. All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
7. The Results record the relative relocation counts of the
   installed runner and engine image on the candidate and its
   base, and what executes on the scored rows.
8. The comparison of Decision 7, with the limit of Decision 8,
   in the Results.
9. One complete final.
