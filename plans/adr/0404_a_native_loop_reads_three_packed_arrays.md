# ADR 0404: A native loop reads three packed arrays

Status: Proposed

Base: published 14de248f (ADR 0403).

## Problem

1. SIMD crumble's pipeline group counts the rows with `s < T`
   and sums `x*y + 0.5*x - y` over them, with `s` a packed I64
   array and `x` and `y` packed F64 arrays. At rnx 14de248f on
   strix, 10,000,000 rows and about 50% selected, the rnx fused
   source took 76.3 ns per row and the rnx element source 133,
   against 1.52 for C SIMD with 1,024-row crumbs, 1.66 for
   polars streaming and 9.57 for numpy; it is the largest rnx
   gap in the table.
2. The loop never enters native code. Packed region analysis has
   two root slots, one collection-wide scalar kind and a Boolean
   that selects the second operand, so a third packed root
   refuses with CollectionSlot. Codex's witness on 14de248f (seq
   41194) shows the outer pass header and the inner
   filter-reduction header refusing at the packed root scan,
   with zero native entries, for the published fused source, for
   the same source with `x[j]` and `y[j]` read once each, and
   for the element source.
3. Rewriting the source does not close the gap. On nano, CPU 4,
   10,000,000 rows at threshold 50, reading `x[j]` and `y[j]`
   once each on a selected row moved the native-requested median
   from 84.29 to 76.39 ns per row, 11.5% in paired rounds, and
   still about 25 times scalar C's 3.08 (receipt a63a5202). The
   remaining cost is the interpreted loop.
4. Mixed kinds are a second obstacle: `float_element_ops` seeds
   every projected read as float when it is active, and `ret_of`
   projects the one collection type onto every read, so widening
   only the root count would type the I64 predicate read as F64.

## Decision

1. Admit one loop region that reads exactly three independently
   rooted, file-local packed arrays, of kinds one I64 and two
   F64 in any order of first use. In SIMD crumble `s` is the I64
   operand and `x` and `y` the F64 operands. The predicate
   operand counts toward the three even on a pass where no row
   is selected. The rule is about receiver slots and scalar
   kinds, not names, the arithmetic expression or discovery
   order. A fourth root, another kind combination, an unstable
   or escaping handle, mutation, an owner copy or overwrite in
   the region, a use of an owner outside the read receiver
   position, and packed length calls in the region are refused.
   The existing scalar proof for calls is kept.
2. The region proof for scalar control flow, live-ins, fuel and
   exits is unchanged. The three-operand capability carries
   per-slot kind evidence, and each projected ARRAY_INDEX
   records its operand index and that operand's scalar result
   type; `float_element_ops` and `ret_of` take the type from the
   selected operand. Constructor tracing selects the
   specialization; the entry guards authorize memory access. The
   new analysis is attempted only on evidence of a third packed
   root at root discovery, so unrelated CollectionSlot failures
   are not retried and existing region analyses are not redone.
3. A sealed three-read entry is added beside the existing
   six-argument read pair and 0403's write pair, separate from
   both at compilation, audit, load and invocation: the scalar
   frame and exit record, then three read-only (base, element
   count) pairs. The ordered kind tuple and the exact signature
   are bound from CLIF through both IR audits, code load and the
   Rust call. Each load uses the existing clamped-address form
   with an eight-byte scale and zero offset against its own
   length, before and after optimization. Writes are allowed
   only to the existing scalar and exit cells. Traps,
   relocations and machine calls stay rejected, no heap, owner
   or Store pointer crosses the boundary, and the accepted
   machine instructions and host-stack access are not widened.
4. Feasibility comes first. On the pinned compiler and System V
   x86-64 the third pair arrives in two incoming stack argument
   slots. Before the change, show in a focused proof that the
   generated listing accounts for the two incoming stack
   arguments, that the existing machine audit accepts it, and
   that both IR audits bind every collection load to its own
   base and length. A wrong mode or arity, a rejected listing,
   or a load not bound to its own base and length stops the
   record at a boundary review.
5. Entry rechecks three live packed owners and their exact kinds
   and lends shared views for the synchronous call; no owner
   slot enters the scalar frame. Same-kind aliases may share a
   backing array. Each span must be nonempty and addressable,
   each index uses its own bound, and the lengths may differ.
   The views are borrowed in place as in ADR 0391, with zero
   snapshot or staging bytes, so neither the snapshot ceiling
   nor 0403's 8 MiB staged-write cap limits the read lengths;
   the existing allocation, analysis, frame and fuel limits
   apply.
6. A missing, empty, wrong-kind or unavailable view declines
   entry before any loop work. A taken out-of-bounds read uses
   the existing checked Retry at the original read pc with the
   scalar prefix and fuel kept, and a read that the predicate
   skips stays skipped even when its array is shorter. The exit
   is validated before any scalar change is published; a
   malformed exit discards the scratch state and takes the
   existing replay. Native-off execution and regions that still
   refuse continue through the existing interpreter route.
7. Out of scope: packed arrays passed to user functions (the
   crumb and whole-column rows), SIMD, an inline interpreted
   ARRAY_INDEX and further writes are separate records. The
   element row is witnessed and reported but is not a target; a
   refusal from the scalar call proof stays explicit.
8. No new engine value, payload variant, storage layout or
   dependency; the one new permission is the sealed three-read
   entry of Decision 3. Any changed pinned function is confirmed
   in writing as an exact pair before the gate is scored. Every
   fixed-route row keeps its setup, execution, per-record and
   cumulative bands. One candidate, one scored gate.
9. The comparison freezes, before any engine edit, three sources
   at 10,000,000 rows and threshold 50, with the SIMD crumble
   input generator and scalar C reference: the published fused
   source, the same source reading `x[j]` and `y[j]` once each
   on a selected row (the hoisted source), and the unchanged
   element source. The paired protocol, k and 4k windows, round
   count and literal round order are frozen with them. The
   scored row is the hoisted source with native code requested
   on, on the published base and on the candidate, on nano CPU 4
   in interleaved rounds; using one source on both sides keeps
   the rewrite out of the credited speedup. Every frozen round
   needs a positive slope on both runners; a missing or
   nonpositive slope invalidates the comparison, and the median
   uses all predeclared pairs. The limit: the median paired
   candidate-over-base slope ratio is at most 0.125, at least
   eight times faster. For each fused source, an untimed witness
   of the production execution path must show native completion
   of every filter-reduction pass, including by a containing
   region, with no Retry or replay in that work. Exact scalar-C
   count and total are a separate control. The published fused
   source on and off, the element row on both revisions and
   same-host scalar C are context.

## Controls

1. The comparison and limit of Decision 9, in the Results.
2. Scalar interpreter, simulator and native execution of the
   production entry under the test harness agree on short
   fixtures at every total initial fuel from zero through one
   past completion, with nonzero prior totals and exits
   immediately before and after each read: the exact count and
   total, the frame, fuel, next pc and any diagnostic. Fixtures
   include independent short operands on a selected and on a
   rejected row, reversed receiver discovery, a same-kind alias
   pair, an all-rejected pass and an out-of-bounds Retry at each
   of the three reads. The fuel sweep witnesses actual native
   Normal, Fuel and Retry exits over the relevant fixtures, and
   the installed runner runs the full-source output comparison.
3. Refusal and fallback for a fourth packed root, a wrong kind
   combination, an invalid or stale tag, an empty view, a
   mutated or escaping owner, a packed length call, and
   cancellation before entry, each with the same output and
   diagnostic as the checked route. One- and two-receiver reads
   and 0403's staged writer keep their routes and entries.
4. Audit plants on the compiled three-read region: a wrong mode
   or arity, crossed bases and lengths, an unchecked or offset
   load and a store through each of the three bases are
   rejected, and the read-pair and write-pair entries refuse the
   three-read region and the reverse.
5. The fixed-route per-record and cumulative gates.
6. One complete final.
