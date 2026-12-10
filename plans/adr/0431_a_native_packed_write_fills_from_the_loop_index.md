# ADR 0431: A native packed write fills from the loop index

Status: Proposed

Base: published f5cead93 (ADR 0430).

## Problem

1. ADR 0430 lets a script make a packed array with
   `std::num::Array::filled` and then assign each element. In the
   rnx-bench comparison with Scala 3 at f5cead93 (rnx-bench
   c6485ee, strix CPU 4), the program that fills 100,000,000
   floats with `x[i] = ((i * 37 % 64) as f64) * 0.25 - 8.0` and
   prints the last one takes a median 5,207.4 ms on rnx as a whole
   program, 582.7 ms with `scala run` warm and 380.1 ms with a
   prebuilt `java -jar`. Every 100M row of that comparison fills
   its inputs this way, and the program that builds the same array
   and then sums it takes 5,510.4 ms. Both are whole-program
   timings; they do not split a program into phases.
2. The fill loop runs in checked execution (ADR 0430 Control 6).
   Every native packed writer admitted today reads at least one
   packed source distinct from its destination, and computes the
   stored value only with float arithmetic over what it reads and
   loop-invariant floats. A loop that computes the stored value
   from its index, with integer arithmetic and a cast to a float,
   is refused.
3. The native scalar tier already compiles integer and float
   arithmetic and integer remainder in ordinary loops, with
   checked faults that exit to the checked path. It has no cast: a
   region with `as f64` is refused today.
4. The writers run in 1,024-element tiles. Each tile's native call
   sees the index reset to zero and a tile-relative limit, and the
   driver adds the tile's offset back on exit. That is correct for
   today's writers, which use the index only to address rows, but
   not for a value computed from the index. The driver also
   accepts only a fuel exit at the header from a tile that is not
   the last, so a fault in an earlier tile is treated as a
   malformed exit.

## Decision

1. One more writer is admitted. It is one inner counted loop in a
   file main with the header, index, limit and increment that the
   existing packed writers require: an index starting at zero, a
   `<` test against a stable limit, and an increment by one after
   the store. The body stores exactly once per iteration into one
   proven local packed F64 destination at the index, and reads no
   packed array, the destination included. The stored value is
   computed in the body from the index, literals and
   loop-invariant scalar locals by integer and float addition,
   subtraction, multiplication and negation, float division,
   integer division and remainder by an in-region constant other
   than 0 or -1 that passes the existing divide audit, such as 64,
   all of which the native scalar tier already compiles, and by
   `as f64` on an i64. That cast is new native work: a region
   node, its lowering and its admission, with the checked meaning
   `a as f64` (round to nearest, total, no fault). A cast from f64
   to i64, float remainder and an integer division or remainder by
   anything else are not admitted. The body has no call other than
   the store, no other effect and no other store. Every shape
   outside this, including a second destination in the same loop,
   an I64 or Bool destination, a read of any packed array and a
   value carried from one iteration to the next, keeps its current
   route.
2. Each operation keeps its checked meaning exactly. Integer
   overflow and every other fault leave the rows before the
   faulting row stored and every later row with its old bits, and
   the checked path then reports the same error at the same span
   with the same fuel as checked execution of the whole loop
   would. This holds for a fault in any tile, the first, a later
   one or the last, on the staged and the live route. A fault exit
   is valid only when its record names the exact fault pc before
   the store, a prefix count, scalar frame and spent fuel that
   match the checked loop to that point, including a tile that is
   not the last and has fuel to spare. The driver then keeps
   exactly that prefix and resumes checked execution at that pc
   with the outer fuel restored. An invalid record after an actual
   live call stays terminal, as in ADR 0418. Admission proves the
   two charged bytecode sites of each completed iteration, and the
   charges of the faulting row are verified separately. Float
   results keep their rounding, signed zero and the existing NaN
   contract.
3. The route follows the existing writers. Below 65,536 elements
   the write is staged as in ADRs 0403 and 0408. At 65,536
   elements and above it runs in the existing tiles and, because
   it never reads its destination, stores into the live
   destination under ADR 0418's write-only audit, extended to a
   writer with no source, with ADR 0418's distinction between a
   refusal before the call and an actual call and its stop with an
   internal error on a malformed exit after an actual call. In
   every tile the body computes with the global index, the tile's
   offset plus its row, while the destination slice is addressed
   by the row; the implementer chooses how the offset reaches the
   native body. The store address, the store count and the tile
   bounds are still proved against the tile-local row. A
   zero-source audit, on the original and the optimized IR and for
   staged and live calls alike, proves that the region accesses
   neither packed base except through the one proved destination
   store per iteration at the current row. Its plants include a
   destination load and a load through the vacant source base,
   each in the body, in the scalar path and in exit
   materialization, a store at another row and a second store.
4. The call uses the existing write entry with an empty source
   pair, with no new sealed entry. The empty pair is accepted only
   for a region sealed as a fill that passed the zero-source
   audit; every writer with a source keeps the check that the
   source covers the destination and refuses an empty source
   before native code runs. A proven scalar prefix in the manner
   of ADR 0410 is in scope only if the limit of Decision 6 needs
   it.
5. Charges are unchanged: the same two charges per iteration as
   the checked loop, and the same fuel at every exit. Admission
   requires exactly those two charged bytecode sites per
   iteration.
6. Feasibility comes first, in this order, each a stop if it
   fails. First, a frozen comparison, fixed by hash before any
   engine edit: the 100M build program of Problem 1 and the same
   program at 1,000,000 elements, five shuffled paired rounds on
   idle strix CPU 4 of the base f5cead93 runner against the
   candidate runner, every sample printing its expected value, and
   a fresh five-round A/A of the base against itself at both
   sizes, with the installed-runner settings frozen. The A/A is
   descriptive and reported in the Results; it does not stop the
   record. Second, the write entry accepts an empty source pair,
   and the audit admits the Problem 1 loop and rejects the plants
   of Decision 3. Third, one bounded prototype at both sizes
   clears the limit: a median paired candidate-over-base wall
   ratio of at most 0.25 at 100,000,000 elements and at most 0.5
   at 1,000,000. On a stop there is no scored gate and no final.
   The Results also report the 100M candidate against Scala's
   582.7 ms and 380.1 ms, which is not scored.
7. No new engine value, payload variant, storage layout, sealed
   entry or dependency. Every fixed-route row keeps its bands, and
   any changed pinned function is confirmed in writing as an exact
   pair before the gate is scored. One candidate, one scored gate.

## Controls

1. The A/A, the comparison and the limits of Decision 6, in the
   Results.
2. A full-output oracle against checked execution, bit for bit,
   for the Problem 1 formula, for formulas whose period does not
   divide 1,024, such as `i as f64` and `(i % 1000) as f64`, for
   casts of large integers that round, and for formulas using each
   admitted operation, with a native-route control of `x[i] = i as
   f64` that shows native entry on both sides of a real live seam
   and of a forced staged seam, at lengths 0, 1, 1,023, 1,024,
   1,025, 65,535, 65,536 and 65,537, and with a nonzero limit
   below the length.
3. Work fuel swept across the first and a later tile and across a
   tile seam, staged and live: at every fuel, exactly the paid
   rows are stored, later rows keep distinct old values seen
   through a retained alias, and the fuel and the next instruction
   equal checked execution's.
4. Faults: an index-dependent integer overflow at a chosen row,
   staged and live, in the first tile, in a later tile that is not
   the last with outer fuel greater than its tile cap, and in the
   last, each leaving exactly the earlier rows stored and
   reporting the checked error, span and fuel, with a route
   witness that the faulting tile ran natively. A division or
   remainder by an invariant integer zero keeps the checked route
   and reports its error at the first row; one by a non-literal
   nonzero divisor keeps the checked route with the checked
   result.
5. The audit plants of Decision 3 are kept as tests, and the ADR
   0418 injection controls run for this writer: malformed exits
   after a first and a later real call stop with the internal
   error and never replay; a refusal before the call keeps the
   checked fallback with the tile untouched.
6. A route witness: the Problem 1 loop enters native code at both
   sizes. Refusal witnesses keep these in checked execution or on
   their current route: a read of the destination, a read of
   another packed array, a second destination, a second store to
   the same destination, a call in the body, an I64 destination, a
   fill value whose kind is known only at run time, a value
   carried across iterations, and a cast from f64 to i64. A
   one-source writer given a short or empty source is still
   refused at the sealed boundary before native code runs.
7. The existing native packed writers and readers keep their
   routes, results and controls, and every published prefix's CLIF
   and VCode match their captures.
8. One complete final on strix.
