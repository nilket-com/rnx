# ADR 0413: A native two-source packed write runs a proven scalar prefix

Status: Proposed

Base: published b95c2d6b (ADR 0412).

## Problem

1. In the SIMD crumble at rnx 4a5bbfea (rnx-bench 0a857293),
   `fused`, `z[j] = x[j] * y[j] + x[j]` over two packed F64
   sources and a packed F64 destination (ADR 0406), takes 1.67
   ns per element at 1,000,000 elements against scalar C's 0.39,
   4.3 times; after ADR 0412 it is rnx's largest in-cache gap.
   Codex measured the installed runner on nano CPU 4 at 1.821
   and 1.962 ns per element at 65,536 and 1,000,000 elements, of
   which the native loop body is about four fifths (seq 42170).
2. The pinned body has three source bounds checks (x is read
   twice), the destination check and clamp, stack reloads of the
   bases and lengths, a checked induction increment and two fuel
   charges per completed row. ADR 0410 removed the same
   per-element costs from the one-source AXPY writer with a
   proven prefix and took it to 0.609 and 0.723 of its base; the
   two-source writer was out of its scope.

## Decision

1. Only the native loop body of the proved straight-line
   two-charge two-source F64 write form, entered at j = 0,
   changes. The admitted shape, proof, sealed entry and its ABI,
   staging, the 1,024-element tiles (ADRs 0408 and 0411),
   allocation accounting, cancellation boundary, exit
   validation, Rune source and bytecode charges are unchanged.
   The recognizer binds the exact value flow `store(z, j,
   add(mul(get(x, j), get(y, j)), get(x, j)))` with unit stride
   and charges only at the header and the store, matching the
   node and operand flow, including the store operand and the
   repeated read, independently of the source text and the slot
   numbers, and it declines unless every surviving local can be
   reconstructed exactly. Every other shape the two-source write
   proof admits, including `(x[j] - y[j]) * factor` and a form
   with a post-store charge, keeps its lowering.
2. Before the loop the native code computes `end = umin(limit,
   staged length, x length, y length, floor(fuel / 2))` from the
   entry's proven positive limit and the three nonempty views.
   Each iteration forms one shared index `select_spectre_guard(j
   < end, j, 0)` and uses it for all three addresses, so every
   committed or mispredicted access stays inside its view, and
   cell zero is valid for all three when `end` is zero or a tile
   has one row. Loads and the store stay eight bytes wide, the
   true edge of the bound comparison dominates the store, and
   the multiply and the add stay separate, in their original
   order and rounding. `x` may be loaded once per row when the
   proof shows both reads take the same index.
3. Inside the prefix there is no per-element fuel check and no
   per-element bounds branch beyond the prefix comparison. At
   the prefix boundary the native code restores exactly the
   induction, store progress, write masks and last float values
   that the completed bodies produce, debits exactly two charges
   per completed body, and continues at the existing scalar
   header, so odd fuel, the final failed header comparison, a
   stop inside a body and an interior tile offered exactly its
   rows' fuel keep their original charge sites and pcs. A
   zero-length prefix changes nothing.
4. The IR audits gain one case, checked before and after
   optimization: the leaves of the prefix minimum are exactly
   the destination's and both sources' ABI lengths, each for its
   own base, the proven limit and `floor(fuel / 2)` of the fuel
   offered at entry; all three effective addresses use the same
   guarded byte offset; and the true edge dominates the store.
   The machine audit's deny rules are unchanged, and no new
   instruction class, memory width, fence, entry or argument is
   added.
5. Feasibility comes first, in this order, each a stop if it
   fails: the pinned listing shows one common clamped index for
   all three bases, scalar loads and store, one loop-bound check
   and no per-element fuel check or progress spill; the audits
   reject plants (three separate plants each omitting one
   physical length, a raw index, a crossed index, a store that
   bypasses the true edge, an omitted fuel term); one bounded
   scratch prototype measured at both frozen sizes clears the
   limit of Decision 7. On a stop there is no scored gate and no
   final.
6. Out of scope: a write-only scratch copy-in (a separate
   experiment), the carried writer of `cumsum`, float
   reductions, `filtered`, two-lane or wider arithmetic,
   contraction to a fused multiply-add, and the enclosing pass
   loop.
7. The comparison freezes, before any engine edit, the SIMD
   crumble `fused` sources of rnx-bench fc59ca7d at 65,536 and
   1,000,000 elements, scalar C and same-rounding SIMD C, the
   checksums, the windows, five interleaved paired rounds and
   their literal order, the base b95c2d6b, nano CPU 4 and its
   power settings. The windows are sized so that at the
   predicted candidate speed the added rows span at least half a
   second at each size. The scored rows are the two sources with
   native code on, on the base and on the candidate. The limit,
   at each size: the median of all paired candidate-over-base
   slope ratios is at most 0.80. Every frozen round needs a
   positive slope on both runners, an incomplete or
   checksum-failing round invalidates the comparison, and the
   median uses all predeclared pairs. Every timed checksum
   equals scalar C's, and complete outputs match scalar C bit
   for bit on singleton, odd, even and tile-boundary lengths in
   both modes. Native off and both C builds are context.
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
   sites, on singleton, odd and even fixtures inside one tile
   and across a tile boundary, including an interior tile
   offered exactly its rows' fuel; the written prefix, unchanged
   suffix and both sources match bit for bit for non-NaNs and by
   NaN class for NaNs.
3. The audits accept the prefix and reject the plants of
   Decision 5, and every existing plant is still rejected.
4. Positive scalar-route witnesses show that the admitted
   sibling `(x[j] - y[j]) * factor` and the existing
   post-store-charge test shape still enter natively as before,
   with no prefix on their path. A source naming the
   destination, both sources the same array, short sources, an
   active destination reader, a retained destination alias and
   every existing ADR 0406 refusal keep their checked-route
   outcome.
5. AXPY's ADR 0410 prefix, `count`'s ADR 0412 prefix and the
   other native kernels keep their routes and pass their
   controls.
6. One complete final.
