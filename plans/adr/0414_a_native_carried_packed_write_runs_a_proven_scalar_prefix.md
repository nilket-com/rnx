# ADR 0414: A native carried packed write runs a proven scalar prefix

Status: Proposed

Base: published 5bafe064 (ADR 0413).

## Problem

1. In the SIMD crumble at rnx 5bafe064 (rnx-bench f9628e89),
   `cumsum`, `acc = acc + x[j]; z[j] = acc` over a packed F64
   source into a packed F64 destination, takes 1.17 ns per
   element at 1,000,000 elements against scalar C's 0.358, 3.3
   times; after ADR 0413 it is rnx's largest in-cache gap, ahead
   of `dot` at 3.0. Codex measured the installed runner on nano
   CPU 4 at 1.305 and 1.426 ns per element at 65,536 and
   1,000,000 elements; in a separately instrumented build the
   native tile call dominated, at about 83% and 75% of the
   slope, with copy-in at 0.103 and 0.196 and copy-out including
   commit at 0.049 and 0.071 ns per row measured as separate
   medians (seq 42393).
2. The pinned body surrounds its one dependent add and staged
   store with the source and destination bounds checks and
   clamps, a destination-base spill and reload, a checked
   induction increment, fuel work for two charges and a separate
   store-progress increment. ADRs 0410 and 0413 removed the same
   per-row costs from the one- and two-source writers with a
   proven prefix and took them to 0.609 and 0.723, and 0.443 and
   0.533, of their bases; both excluded this writer, whose
   accumulator is carried from row to row and from tile to tile.

## Decision

1. Only the native loop body of the proved straight-line
   two-charge carried F64 write form, entered at j = 0, changes.
   The admitted shape, the ADR 0405 proof, sealed entry and its
   ABI, staging, the 1,024-element tiles (ADRs 0408 and 0411),
   allocation accounting, cancellation boundary, exit
   validation, Rune source and bytecode charges are unchanged.
   The recognizer binds the exact value flow `acc = add(acc,
   get(x, j)); store(z, j, acc); j = j + 1` with unit stride and
   charges only at the header and the store, matching the node
   and operand flow, operand order included, independently of
   the source text and slot numbers, and it declines unless
   every surviving local can be reconstructed exactly. Every
   other shape the carried write proof admits, including a
   coefficient, a post-store charge and other admitted siblings,
   keeps its lowering.
2. Before the loop the native code computes `end = umin(limit,
   staged length, x length, floor(fuel / 2))` from the entry's
   proven positive limit and the two nonempty views. Each
   iteration forms one shared index `select_spectre_guard(j <
   end, j, 0)` and uses it for the source load and the staged
   store, so every committed or mispredicted access stays inside
   its view, and cell zero is valid for both when `end` is zero
   or a tile has one row. The load and store stay eight bytes
   wide and the true edge of the bound comparison dominates the
   store. The accumulator is one loop-carried F64 value seeded
   from the entry frame on every tile, and each row performs
   exactly one rounded `fadd` with the original operand order;
   there is no reassociation, contraction or widening.
3. Inside the prefix there is no per-element fuel check and no
   per-element bounds branch beyond the prefix comparison. At
   the prefix boundary the native code restores exactly the
   accumulator, induction, store progress, write masks and other
   written values that the completed bodies produce, debits
   exactly two charges per completed body, and continues at the
   existing scalar header. Odd fuel, where the header can charge
   the next row and advance the accumulator before the store
   stops, the final failed header comparison, a stop inside a
   body and an interior tile offered exactly its rows' fuel keep
   their original charge sites, pcs and exit records, and a full
   interior tile carries the accumulator into the next. A
   zero-length prefix changes nothing.
4. The IR audits gain one case, checked before and after
   optimization: the leaves of the prefix minimum are exactly
   the destination's and the source's ABI lengths, each for its
   own base, the proven limit and `floor(fuel / 2)` of the fuel
   offered at entry; both effective addresses use the same
   guarded byte offset; there is exactly one source load and one
   store per row; and the true edge dominates the store. The
   machine audit's deny rules are unchanged, and no new
   instruction class, memory width, fence, entry or argument is
   added.
5. Feasibility comes first, in this order, each a stop if it
   fails: the pinned listing shows one loop-bound branch and one
   common clamp for both bases using the same predicate (the
   backend may compare the same operands again to materialize
   the clamp), the accumulator in an F64 register across rows, a
   scalar load, add and store, and no per-element fuel check or
   progress update (per-row base stack traffic in the hot prefix
   is recorded with its cause and removed if the prefix's own
   lowering can remove it, but it is not a stop: it stays off
   the accumulator's dependency chain, and the prototype timing
   decides; amended after the first listing reloaded the
   destination base from the stack on every row); the audits
   reject plants (two separate plants each omitting one physical
   length, an omitted fuel term, a raw index, a crossed index
   and a store that bypasses the true edge); one bounded scratch
   prototype measured at both frozen sizes clears the limit of
   Decision 7. On a stop there is no scored gate and no final.
6. Out of scope: `dot`, `sum` and other read-only reductions,
   whose enclosing regions and inner charges have a separate
   state proof; copy-in and copy-out; `filtered`; two-lane or
   wider arithmetic; reassociation; contraction to a fused
   multiply-add; the enclosing pass loop.
7. The comparison freezes, before any engine edit, the SIMD
   crumble `cumsum` sources of rnx-bench f9628e89 at 65,536 and
   1,000,000 elements, scalar C and the same-rounding
   SIMD-enabled C build (`-O3 -march=native -ffp-contract=off`,
   whose listing records how the ordered recurrence actually
   lowers), the checksums, the windows, five interleaved paired
   rounds and their literal order, the base 5bafe064, nano CPU 4
   and its power settings. The windows are sized so that at the
   predicted candidate speed the added rows span at least half a
   second at each size. The scored rows are the two sources with
   native code on, on the base and on the candidate. The limit,
   at each size: the median of all paired candidate-over-base
   slope ratios is at most 0.80. Every frozen round needs a
   positive slope on both runners, an incomplete or
   checksum-failing round invalidates the comparison, and the
   median uses all predeclared pairs. Every timed checksum
   equals scalar C's, and complete outputs match scalar C bit
   for bit on singleton, odd, even and tile-boundary lengths and
   at 65,535 to 65,537 in both modes. Native off and both C
   builds are context.
8. No new engine value, payload variant, storage layout, sealed
   entry or dependency. Any changed pinned function is confirmed
   in writing as an exact pair before the gate is scored, and
   every fixed-route row keeps its bands. One candidate, one
   scored gate.

## Controls

1. The comparison and limit of Decision 7, in the Results.
2. The simulator and the production native path agree on every
   raw exit-record field, live local and mask, and the checked
   interpreter agrees with both on the observable state, status
   or error, pc and exact remaining fuel, at every initial fuel
   from zero through one past completion, around both charge
   sites, on singleton, odd and even fixtures on the raw entry
   and through the tile driver with a forced small tile,
   including a nonzero accumulator carried across a tile seam
   and an interior tile offered exactly its rows' fuel. Fixtures
   include order-sensitive values whose sum changes under
   reassociation, signed zeros, infinities and NaNs; the written
   prefix, unchanged suffix and source match bit for bit for
   non-NaNs and by NaN class for NaNs.
3. The audits accept the prefix and reject the plants of
   Decision 5, and every existing plant is still rejected.
4. Positive scalar-route witnesses show that the admitted
   carried siblings, including the existing post-store-charge
   test shape, still enter natively as before, with no prefix on
   their path. A source naming the destination, a short source,
   an active destination reader, a retained destination alias
   and every existing ADR 0405 refusal keep their checked-route
   outcome.
5. The ADR 0410, 0412 and 0413 prefixes and the other native
   kernels keep their routes and pass their controls.
6. One complete final.
