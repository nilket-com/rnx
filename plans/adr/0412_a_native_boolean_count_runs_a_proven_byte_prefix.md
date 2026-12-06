# ADR 0412: A native Boolean count runs a proven byte prefix

Status: Proposed

Base: published 4a5bbfea (ADR 0411).

## Problem

1. In the SIMD crumble at rnx 4a5bbfea (rnx-bench 0a857293),
   `count`, a conditional increment over a packed Boolean array,
   is rnx's largest in-cache gap: 1.28 ns per element at
   1,000,000 elements against scalar C's 0.176, 7.3 times. The
   other in-cache gaps are 2.0 to 4.3 times.
2. Codex's scoping (seq 42170) measured the installed ecafebda
   runner on nano CPU 4 at 1.471 and 1.512 ns per element at
   65,536 and 1,000,000 elements, almost all of it the native
   loop body: the count region enters natively once, with no
   scratch and no tiles. Each row pays a length check and clamp,
   a byte reload, an index shift and bit test, the conditional
   increment with two overflow checks on the true path, and a
   fuel decrement. A C loop over the same bitmap layout, on
   baseline x86-64 without population-count instructions or
   SIMD, took 0.482 ns per element reading single bits and 0.073
   counting a byte at a time with portable integer operations.

## Decision

1. Only the native loop of the proven read-only conditional
   increment over a packed Boolean view with unit stride
   changes, and only when it is entered at index zero with a
   positive bound. The admitted shape, proof, entry, Rune
   source, bytecode charges, exit validation and the enclosing
   pass loop are unchanged; every other shape, a nonzero start
   and every failed guard keep the current lowering. The
   structural match is independent of the source text.
2. Before the inner loop the native code computes a whole-byte
   prefix of `floor(min(bound, logical bit length, fuel) / 8)`
   bytes, one fuel charge per row, entered only when the prefix
   is nonempty and a conservative check proves that the count
   plus all prefix rows fits a signed 64-bit integer. Each byte
   is read once, through a speculation-safe clamp of its byte
   index against that full-byte bound, with the logical bit
   length taken from the same base's existing sealed ABI
   argument; the backing store holds ceil(bit length / 8) bytes,
   validated by the existing BitSlice view, so the full-byte
   bound keeps every committed or mispredicted access inside the
   view and excludes padding bits, and the ABI's nonempty-view
   check makes byte zero a valid clamp fallback. Each byte is
   counted with portable integer operations available on the
   baseline x86-64 target, with no population-count instruction
   and no SIMD.
3. At the end of the prefix the native code restores exactly the
   state the original back edge would hold after the same rows:
   the induction, the count, the remaining fuel debited one
   charge per row, every live local, and the written, Boolean
   and unit masks, including whether the original would have
   written the count slot. It then enters the original scalar
   header, which handles the tail, a fuel stop, an overflow and
   every exit at its original pc and charge.
4. The IR audit gains one case: the byte read through a clamp
   proving its index below `floor(min(positive bound, logical
   bit length, fuel) / 8)`, with the bit length from the same
   base's sealed ABI argument, on the view's own base, dominated
   by the prefix comparison. The machine audit's deny rules are
   unchanged, and any new integer operation is admitted only
   bound to the counted byte.
5. Feasibility comes first, in this order, each a stop if it
   fails: the pinned listing of the prefix loop reads one byte
   per iteration, without a per-row fuel check or bit test; the
   audit accepts it and rejects plants (a wrong base, a wrong
   length, a missing clamp, an omitted fuel term, and the
   rounded-up physical byte length in place of the full-byte
   bound, which stays in bounds but would count padding); one
   bounded scratch prototype measured at both frozen sizes under
   the frozen protocol clears the limit of Decision 7. On a stop
   there is no scored gate and no final.
6. Out of scope: the three-array writer (`fused`), float
   reductions, `filtered`, nonzero starts, population-count or
   SIMD instructions, and the outer pass accounting.
7. The comparison freezes, before any engine edit, the SIMD
   crumble `count` sources of rnx-bench 0a857293 at 65,536 and
   1,000,000 elements, the scalar C reference and the
   same-storage bitmap C diagnostic, the checksums, the windows,
   five interleaved paired rounds and their literal order, the
   base 4a5bbfea, nano CPU 4 and its power settings. The windows
   are 32,768 and 131,072 passes at 65,536 elements and 2,048
   and 8,192 at 1,000,000, so the prototype's slope window spans
   about half a second. A first freeze reused ADR 0410's
   windows, 16 times smaller; at 1,000,000 elements two of its
   five prototype slopes were nonpositive, because the added
   rows took only 27 to 42 ms of kernel time, less than
   whole-process variation (Codex, seq 42202). That comparison
   is void and the windows were refrozen with the same sources,
   prototype runner, checksum rules and limit; the void receipt
   is kept as evidence. The scored rows are the two sources with
   native code on, on the base and on the candidate. The limit,
   at each size: the median of all paired candidate-over-base
   slope ratios is at most 0.55. Every frozen round needs a
   positive slope on both runners, an incomplete or
   checksum-failing round invalidates the comparison, and the
   median uses all predeclared pairs. Every timed count equals
   scalar C's at the same pass count. Native off, scalar C and
   the bitmap C are context.
8. No new engine value, payload variant, storage layout, sealed
   entry or dependency. Any changed pinned function is confirmed
   in writing as an exact pair before the gate is scored, and
   every fixed-route row keeps its bands. One candidate, one
   scored gate.

## Controls

1. The comparison and limit of Decision 7, in the Results.
2. The simulator and the production native path agree on every
   raw exit-record field, every live local and the masks, and
   the checked interpreter agrees with both on the observable
   state, status or error, pc and exact remaining fuel, for
   all-zero and all-one bytes, mixed bytes, lengths that end
   inside a byte with padding bits set in the backing store,
   initial fuel at 7, 8 and 9 and around the final inner and
   outer headers, a nonzero start, and a count that overflows at
   the first failing pc.
3. The audit accepts the prefix and rejects the plants of
   Decision 5, and every existing plant is still rejected.
4. The other native kernels keep their routes and pass their
   controls.
5. One complete final.
