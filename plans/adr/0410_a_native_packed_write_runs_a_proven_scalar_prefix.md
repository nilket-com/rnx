# ADR 0410: A native packed write runs a proven scalar prefix

Status: Proposed

Base: published 0c645519 (ADR 0409).

## Problem

1. SIMD crumble at rnx e7b03791 (rnx-bench 1e0942d0) runs every
   primitive kernel natively, yet in cache rnx takes 2.0 to 7.3
   times scalar C per element. In the most recent paired run on
   nano (Codex, seq 41979) the ADR 0403 AXPY writer took 2.205
   and 2.473 ns per element at 65,536 and 1,000,000 elements,
   against scalar C's 0.364 and 0.434 in the same receipt.
2. A withdrawn attempt at this number (two-lane AXPY, archived)
   found that an audited two-lane lowering which kept every
   per-element bounds and clamp cost ran at 0.978 and 1.052
   times the base; it does not show whether lane width matters
   once those costs are gone. Codex's count of the published
   listings (seq 41986) puts operand bounds and clamping at 12
   of 48 instructions per AXPY iteration (25%), the logical
   header and fuel at 7 (15%), stack loads and stores of the
   limit, bases and lengths at 5 (10%) and the element loads,
   store and arithmetic at 5 (10%). Each iteration compares and
   branches for each load and store, then compares again and
   moves conditionally to clamp each address. Fuel and progress
   already live in registers. These are instruction shares, not
   shares of the measured slope, which also contains staging and
   publication copies.

## Decision

1. The admitted shape, proof, sealed write-pair entry and its
   ABI, staging, tiles (ADR 0408), allocation accounting,
   cancellation boundary, exit validation, Rune source and
   bytecode charges of AXPY are unchanged. Only the native loop
   body changes, and only for the proved straight-line
   two-charge subset of the staged F64 write-pair form entered
   at j = 0: the header and the sole store are the only charged
   sites, and the unit increment cannot overflow before the
   bound. Every other shape the write-pair proof admits,
   including the form with a post-store charge
   (`WritePair::after_store_charge`) and the carried writer of
   `cumsum`, keeps the current scalar lowering. The structural
   match is independent of the source text.
2. Before the loop the native code computes a prefix bound `end
   = umin(limit, dst_len, src_len, floor(fuel / charge))`, where
   `charge` is the two charges of one completed body, from the
   entry's proven positive signed limit and the two nonempty
   views. The loop runs while `j < end`. Each iteration forms
   one shared index `select_spectre_guard(j < end, j, 0)` and
   uses it for both operand addresses; both loads and the store
   stay eight bytes wide, and the true edge of the bound
   comparison dominates the store. Because the minimum includes
   both physical lengths and the clamp is data-dependent, both
   addresses stay in bounds when the entry branch or a loop
   branch is mispredicted; cell zero is valid for both operands
   even when `end` is zero or a tile has one row. The scalar
   arithmetic keeps its original order and rounding.
3. Inside the prefix there is no per-element fuel check and no
   per-element bounds branch beyond the prefix comparison. At
   the prefix boundary the native code reconstructs the exact
   induction, store progress, write masks and last float values
   that the completed bodies produce, debits exactly the charges
   of the completed bodies, and continues at the existing scalar
   header with that state, so odd fuel, the final failed header
   comparison, a stop inside a body and an interior tile offered
   exactly the fuel for its rows keep their original charge
   sites and pcs. A zero-length prefix changes nothing. The
   existing validators (`WritePair::prefix` and
   `commit::validate`) independently check the induction and
   progress against the exit and fuel, and the masks and scalar
   tags; they accept the float payload bits native code
   supplies, so the differential comparison of Control 2 is what
   establishes the exported float values and the written
   elements.
4. The IR audits gain one case: the prefix minimum derived from
   both physical lengths, the limit and the fuel term, the
   common clamped index on both bases, and the true edge
   dominating the store, checked before and after optimization.
   An entry branch alone does not establish it. The machine
   listing audit is unchanged. No new instruction class, memory
   width, fence, padding, entry or argument is added.
5. Feasibility comes first. Step 1 measures, on the same warmed
   inputs and separately, the whole invocation, a repeated
   native entry into already allocated scratch and the staging
   and write-back copies, to locate the loop's share of the
   slope. Then the pinned listing of the new loop must show one
   common clamped index for both bases, scalar loads and store,
   one loop-bound check and no per-element fuel check or
   progress spill, and the audits must reject plants: a minimum
   that omits either physical length, a raw or crossed index,
   and a store that bypasses the true edge. Then one bounded
   scratch prototype runs at both frozen sizes under the frozen
   protocol; if either size misses the limit of Decision 7, the
   record stops with no scored gate and no final.
6. Out of scope: read-only reductions such as dot and sum, whose
   enclosing region and running sum keep their routes and serve
   as a codegen and regression control; two-lane or wider
   arithmetic; a general register allocator change; a separate
   fuel rewrite elsewhere; the enclosing pass loop.
7. The comparison freezes, before any engine edit, the SIMD
   crumble `axpy` sources of rnx-bench 1e0942d0 at 65,536 and
   1,000,000 elements, scalar C (`-O2`, no vectorization or
   contraction) and same-rounding SIMD C (`-O3 -march=native
   -ffp-contract=off`), the checksums, the windows, five
   interleaved paired rounds and their literal order, the base
   0c645519, nano CPU 4 and its power settings; the input hashes
   and round schedule of the withdrawn attempt's freeze
   (manifest sha256
   c464b996956e0f295cf3b1a1fae203da2ebbde1e3842e2a5a3942023be4a6b1b)
   are reused unchanged, and the new measurement receipt binds
   this plan and this record's limit, not the archived driver's.
   The scored rows are the two sources with native code
   requested on, on the base and on the candidate. The limit,
   for each size independently: the median of all paired
   candidate-over-base slope ratios is at most 0.80. Every
   frozen round needs a positive slope on both runners, an
   incomplete or checksum-failing round invalidates the
   comparison, and the median uses all predeclared pairs. Every
   timed observation checks its checksum against scalar C at the
   same pass count, and complete outputs match scalar C bit for
   bit on singleton, odd, even and tile-boundary lengths in both
   modes. Native off, scalar C, same-rounding SIMD C, the phase
   split of Decision 5 and the dot control are context.
8. No new engine value, payload variant, storage layout, sealed
   entry or dependency. Any changed pinned function is confirmed
   in writing as an exact pair before the gate is scored, and
   every fixed-route row keeps its bands. One candidate, one
   scored gate.

## Controls

1. The comparison and limits of Decision 7, in the Results.
2. The checked interpreter, the simulator and the production
   native path agree at every initial fuel from zero through one
   past completion, around both charge sites, on singleton, odd
   and even fixtures inside one tile and across a tile boundary,
   including an interior tile offered exactly its rows' fuel:
   the exit, pc, remaining fuel, frame, store-progress cell,
   write masks, written prefix, unchanged suffix and both
   sources, bit for bit for non-NaNs and by NaN class for NaNs.
   Fixtures include a literal and a nonliteral loop-invariant
   coefficient.
3. The audits accept the new listing and reject the plants of
   Decision 5, and every existing plant is still rejected.
4. Short operands, an operand naming the destination, an active
   destination reader, a retained destination alias and every
   existing ADR 0403 refusal keep their checked-route outcome.
5. Dot and the other native kernels keep their routes and pass
   their existing parity controls.
6. One complete final.
