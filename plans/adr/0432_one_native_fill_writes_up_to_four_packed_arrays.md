# ADR 0432: One native fill writes up to four packed arrays

Status: Proposed

Base: published a90000a3 (ADR 0431).

## Problem

1. ADR 0431 runs a loop natively when it fills one packed F64
   array from the loop index. In the rnx-bench comparison with
   Scala 3 at a90000a3 (rnx-bench 51d459e, strix CPU 4), the
   100M program that fills one array this way and prints its
   last element takes a median 351.2 ms on rnx, 577.7 ms with
   `scala run` warm and 380.5 ms with a prebuilt `java -jar`.
2. The dot, axpy and fused programs of that comparison fill two
   arrays in one loop, `x[i] = ((i * 37 % 64) as f64) * 0.25 -
   8.0` and `y[i] = ((i * 11 % 32) as f64) * 0.5 - 8.0`, and
   then run a kernel over them. They take a median 9,849.3,
   9,911.9 and 10,123.8 ms, against 973.0, 1,016.9 and 1,277.7
   ms with `scala run` warm. Their timings barely moved from
   f5cead93, because ADR 0431 Decision 1 refuses a second
   destination and the two-array loop still runs in checked
   execution. These are whole-program timings; they do not split
   a program into phases.
3. The ADR 0431 fill reaches native code through the write-pair
   entry with an empty source pair, a mode the entry accepts
   only for a region sealed as a fill. A second destination does
   not fit that entry, and a second sealed entry beside it would
   keep two fill paths.

## Decision

1. The ADR 0431 fill is generalized to one to four destinations.
   The loop keeps the ADR 0431 header, index, limit and
   increment. Its body stores exactly once per iteration into
   each of one to four proven local packed F64 destinations,
   each at the index, held in distinct slots, and reads no
   packed array, a destination included. Each stored value is
   computed in that iteration, before its store, by the
   operations ADR 0431 Decision 1 admits from the index,
   literals, loop-invariant scalar locals and values computed
   earlier in the same iteration. Stores and computation may
   interleave in any order before the last store, and a value
   computed before one store may feed a later one; after the
   last store the body has only the increment. Every other shape
   keeps its current route, including five or more destinations,
   two stores to one destination in an iteration, an I64 or Bool
   destination, a read of any packed array and a value carried
   from one iteration to the next.
2. One fill writer serves every admitted count. The
   one-destination fill of ADR 0431 moves onto it, and the
   write-pair entry returns to accepting only a source that
   covers its destination: the empty source pair of ADR 0431
   Decision 4 and its `zero_source` mode are removed. The fill
   has its own sealed entry, whose destinations are exclusive
   and pairwise disjoint; the implementer chooses its calling
   convention. Before native code runs, the call is refused,
   with checked execution and every destination untouched, when
   two destination slots hold the same array by owner identity,
   or when the destinations do not all cover the rows the native
   route would write. Every destination's owner, generation,
   kind and extent is validated before the first call, and every
   destination is borrowed mutably and pairwise disjoint for the
   whole call.
3. Each operation keeps its checked meaning exactly, as in ADR
   0431 Decision 2. A fault or a fuel stop at row r leaves every
   row before r stored in every destination; at row r, exactly
   the destinations whose stores precede the stop pc in program
   order hold the new value, and every later row of every
   destination keeps its old bits. The checked path then reports
   the same error at the same span, or stops with the same fuel
   at the same instruction, as checked execution of the whole
   loop would. This holds in any tile, staged and live. For k
   destinations and a stop at tile-local row q after m of the
   row's stores, the first m destinations in bytecode store
   order have q + 1 rows and the others q, and spent fuel is
   (k+1)·q at the header and (k+1)·q + 1 + m at a fuel or fault
   stop inside the row; a terminating exit spends the comparison
   charge as today. The sealed region retains, for each
   permitted exit, its pc and m, so the check does not depend on
   analysis nodes that the production cache discards. A native
   exit is valid only when its record agrees with those rules
   and its scalar frame matches the checked loop to that point;
   the driver keeps exactly those prefixes and resumes checked
   execution at that pc with the outer fuel restored. A tile
   that is not the last advances only from a header exit. On the
   staged route every prefix is validated and every publication
   borrow is acquired before any prefix is copied, so a failure
   preparing one destination exposes no write to another;
   staging scratch is budgeted for the sum across destinations
   with checked arithmetic. An invalid record after an actual
   live call stays terminal, as in ADR 0418.
4. The route follows ADR 0431 Decision 3. The threshold is on
   the loop limit, the rows written, not on any destination's
   length: below a limit of 65,536 every destination is staged;
   at 65,536 and above every destination is written live in the
   same tiles under ADR 0418's write-only audit, and the body
   computes with the global index. The zero-source audit becomes
   a fill audit over every destination, on the original and the
   optimized IR and for staged and live calls alike: each
   destination base is accessed only by its one proved store per
   iteration at the current row, each store is bound to its
   bytecode ordinal and to its own destination's base and
   length, and every path to a fuel or fault exit, in block
   order as well as along edges, has executed exactly the stores
   that precede that exit in bytecode order. Its plants are
   those of ADR 0431 Decision 3, applied to each destination,
   plus a store through one destination base at another
   destination's proved site, a missing store to one
   destination, two valid stores swapped, two destinations' base
   and length exchanged between their store sites, a mid-row
   exit reached with an earlier store skipped, and a read of one
   destination before or after another's store in the same
   iteration.
5. Charges are unchanged from checked execution: one charge at
   the loop site and one at each store, k + 1 per iteration for
   k destinations, with the same fuel at every exit. Admission
   proves exactly those charged sites.
6. Feasibility comes first, in this order, each a stop if it
   fails. First, a frozen comparison, fixed by hash before any
   engine edit, of the dot program of Problem 2 at 100,000,000
   and 1,000,000 elements and the one-array build program of
   Problem 1 at 100,000,000, with five shuffled paired rounds on
   idle strix CPU 4 of the base a90000a3 runner against the
   candidate runner, every sample printing its expected value,
   and a fresh five-round A/A of the base against itself at all
   three. The A/A is descriptive. Second, the fill entry with
   two destinations and the fill audit admit the Problem 2 loop
   and reject the plants of Decision 4. Third, one bounded
   prototype, with the one-destination fill already moved onto
   the new entry and a native route witness for both programs at
   all three sizes, clears the limit: a median paired
   candidate-over-base wall ratio of at most 0.25 for dot at
   100,000,000 and at most 0.5 at 1,000,000, and at most 1.05
   for the one-array build program. On a stop there is no scored
   gate and no final. The Results also report the 100M dot
   candidate against Scala's 973.0 ms warm, which is not scored.
7. No new engine value, payload variant or storage layout, and
   no dependency. The fill entry replaces the empty-pair mode
   and is the only new sealed entry. Every fixed-route row keeps
   its bands, and any changed pinned function is confirmed in
   writing as an exact pair before the gate is scored. One
   candidate, one scored gate.

## Controls

1. The A/A, the comparison and the limits of Decision 6, in the
   Results.
2. A full-output oracle against checked execution, bit for bit,
   for one, two, three and four destinations: the Problem 2
   pair, formulas whose periods differ and do not divide 1,024,
   a value shared between two stores, stores in reverse source
   order, and computation interleaved between stores, at lengths
   0, 1, 1,023, 1,024, 1,025, 65,535, 65,536 and 65,537, with a
   nonzero limit below the length, and with destinations of
   unequal length, including one shorter than the limit. A
   native-route witness on both sides of a real live seam and of
   a forced staged seam.
3. Work fuel swept across every charged site of an iteration, in
   the first and a later tile and across a tile seam, staged and
   live, with two and with four destinations: at every fuel each
   destination holds exactly its paid rows, later rows keep
   distinct old values seen through a retained alias, and the
   fuel and the next instruction equal checked execution's.
4. Faults: an index-dependent integer overflow at a chosen row,
   staged and live, in the first tile, in a later tile that is
   not the last with outer fuel greater than its tile cap, and
   in the last, placed before the first store and between two
   stores, each leaving exactly the prefixes of Decision 3 and
   reporting the checked error, span and fuel, with a route
   witness that the faulting tile ran natively.
5. The plants of Decision 4 are kept as tests, and the ADR 0418
   injection controls run for the fill entry with one and with
   two destinations: malformed exits after a first and a later
   real call stop with the internal error and never replay,
   including a record whose per-destination counts or spent fuel
   break the Decision 3 rules; a refusal before the first call
   keeps the checked fallback with every destination untouched,
   and a refusal before a later live call leaves that tile
   untouched and the earlier native tiles committed. A refusal
   of the last destination during staged validation, and a
   malformed staged count, leave every original value of every
   destination.
6. Refusal witnesses: two distinct frame slots holding the same
   array owner reach the runtime boundary and keep checked
   execution with checked results, while distinct owners borrow
   disjointly and run natively; five destinations, two stores to
   one destination, a read of a destination or of another packed
   array, an I64 destination and a value carried across
   iterations keep their current routes. The write-pair entry
   given an empty source is refused at the sealed boundary
   before native code runs, for every writer.
7. The ADR 0431 controls pass on the generalized writer, the
   other native packed writers and readers keep their routes,
   results and controls, and every published prefix's CLIF and
   VCode match their captures, run before signing.
8. One complete final on strix.
