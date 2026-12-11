# ADR 0436: The native fused writer prefix runs two rows per vector

Status: Proposed

Base: published a49bd309 (ADR 0435).

## Problem

1. In the rnx-bench comparison with Scala 3 at f684fa70
   (rnx-bench f742ffc, strix CPU 4), the steady-state crumble
   slope at 10,000,000 elements for rnx's two-source fused
   writer, `z[j] = x[j] * y[j] + x[j]`, is 1.018 ns per element,
   against 0.952 for Scala's C2 JIT. ADR 0435's unscored context
   measured the same loop at 1.008 to 1.022 on the base and the
   candidate of that record, whose fused route it left
   unchanged.
2. The loop runs a proven scalar prefix (ADR 0413) and, at
   65,536 elements and more, stores in place on the live route
   (ADR 0433): one clamped index per row, one eight-byte load
   from each source, `fmul` of the `x` and `y` values then
   `fadd` of that product and the same `x` value, one eight-byte
   store, and no fuel or bounds exit inside the loop. ADR 0435
   gave the AXPY prefix a two-lane loop and an audit case for
   16-byte F64X2 accesses that it admits for the AXPY entry
   only; the fused prefix still handles one row per iteration,
   and both audits refuse a wide access in it.
3. A signed plan at ADR number 0433 (807272f2, not published)
   vectorized both prefixes and stopped at feasibility. Its
   prototype ran fused at a median paired slope ratio of 0.92902
   at 10,000,000 elements against a limit of 0.85, while the
   two-source writer still staged every row through scratch and
   copied it back (archive sha256
   583b61658166e1e58e2d9220e09c1c351fd6726ac38ce5dec9a31caf684e1dd5).
   ADR 0433 has since removed those copies on the live route,
   and ADR 0435 showed the cache-resident measurement separating
   two-lane execution from streaming: AXPY ran at 0.593 at
   65,536 elements and 0.837, unscored, at 10,000,000.

## Decision

1. Only the native loop body of the two-source fused writer
   prefix (ADRs 0413 and 0433, staged and in place) changes. Its
   admitted shape, proof, sealed entry and ABI, staging and
   tiles, charges, exit validation, Rune source and bytecode are
   unchanged. The AXPY prefix keeps ADR 0435's lowering, and the
   carried writer, the fill writer, the reductions and every
   other route keep their current lowering.
2. Inside the prefix bound `end` that the existing code
   computes, the minimum of the limit, the fuel term and the
   three physical views of `x`, `y` and `z`, the loop handles
   two rows per iteration from j = 0 in steps of two while `j +
   2 <= end`, without wrap: one clamped pair index addresses a
   16-byte load from each source and a 16-byte store to the
   destination, and lane i is row `j + i`. Every 16-byte access
   stays inside its physical view on every path, including a
   mispredicted branch into the pair body on a view shorter than
   two rows, such as the one-row final tile of a 65,537-element
   array: as in ADR 0435, when `end` is below two each of the
   `z`, `x` and `y` addresses selects a private initialized
   two-row scratch view, and the shared pair offset clamps to
   zero on the pair guard's false edge; both proofs hold
   together for all three roles. The pair body has exactly two
   pair loads, one from `x` and one from `y`, and one pair store
   to `z`, and no load from `z`. The vector accesses make no
   alignment promise. Each lane computes exactly the scalar
   body: `fmul` of the `x` and `y` lanes in that operand order,
   then `fadd` of the product and the same `x` lanes, with no
   fused multiply-add and no reassociation, so every stored bit
   matches the scalar prefix for non-NaNs, NaNs keep their class
   under the existing contract, and signed zeros, infinities and
   subnormals are exact. A final odd row runs the existing
   scalar body under its own scalar bound.
3. The prefix boundary is unchanged: it reconstructs the
   induction, store progress and write masks the completed rows
   produce, debits exactly their charges and continues at the
   scalar header. The pair exit feeds its completed row index
   into the scalar tail, and the row count after the tail is the
   count that the existing header and fuel checks consume. The
   scalar fallback and its exit guards are kept. The fused
   prefix has no surviving F64 temporary, and the loop carries
   only the row index.
4. The IR audits, including the live writer audit of ADRs 0419
   and 0433, extend ADR 0435's vector case to the fused entry,
   on the original and the optimized IR: a 16-byte F64X2 load is
   admitted only from `x` or `y` and a 16-byte store only to
   `z`, each at the clamped pair index, with zero start, step
   two and no wrap, the pair bound derived from the full prefix
   minimum over all three views, the actual true edge dominating
   every wide access, and the scalar tail under its own bound.
   The audit checks the ordered def-use chain: the `fmul`
   operands are bound to the `x` and `y` pair loads in that
   order, the `fadd` operands to that product and an `x` pair
   load at the same index, and the store to the `fadd` result.
   The pair loop is bound to the existing live certificate's
   handoff: frame index zero and a positive limit at prefix
   entry, the scalar header's index equal to the certified
   prefix count, fuel equal to the initial fuel minus twice that
   count, and the fallback row's guarded repeated `x` load and
   its store-charge order. The new certificate satisfies the
   existing three-role shared-offset completeness check for the
   fused entry, and the carried writer's check stays in force.
   The fused prefix has no constant operand, so any vector
   constant or RIP-relative load in it is refused, on the IR and
   in a machine-listing check keyed on the admitted fused entry
   itself, not on the presence of a coefficient. ADR 0435's AXPY
   rules, its literal and entry coefficient checks included, and
   every other entry's behavior are unchanged. The existing
   malformed fused plants keep their intended tail, pair or
   fallback insertion sites. Plants: a vector access at an
   unclamped index, a pair bound of `j < end`, a minimum that
   omits any of the three views, the limit or the fuel term, a
   wide access not dominated by the true edge, an unguarded
   short-view base for each of `z`, `x` and `y`, an unclamped
   pair offset on the false edge, an aligned promise on a vector
   access, a fused multiply-add, swapped `fmul` or `fadd`
   operands, an `fadd` of `y` instead of `x`, an `x` load at a
   different index, a wide store to a source, a load from `z` in
   the pair body, a wrong pair-to-tail index, a wrong
   completed-row or fuel handoff, a vector constant in the fused
   prefix, a RIP-relative load in the fused machine listing, and
   a vector access outside the AXPY and fused prefixes.
5. Feasibility comes first, in this order, each a stop if it
   fails. First, a frozen comparison and scoring rule, fixed by
   hash before any engine edit and recorded with its rnx-bench
   follower: the user-mode cycle slope per element of the
   `fused` crumble workload, (C(4k) − C(k)) / (3k × n), at
   65,536 elements, scored, and at 10,000,000 elements,
   unscored, with `k` and `4k` pass counts per size sized so the
   difference dominates setup and counter noise, exact checksums
   for every run, counts valid and not multiplexed, and
   `PERF_BUILDID_DIR` cleared both before `perf` and inside its
   child; eleven paired rounds on idle strix CPU 4, each
   measuring all four role and window cells in a frozen balanced
   order with both roles' caches warmed equally; both roles'
   4k-minus-k cycle deltas positive in every scored round, where
   a missing or invalid count or a nonpositive scored delta
   stops the session and no pair is dropped; the base a49bd309
   revision and its installed-runner SHA-256, the build recipe,
   the driver, the band and the stop rules; and the limit: a
   median paired candidate-over-base ratio of at most 0.85 at
   65,536 elements. The expected route at 65,536 elements is the
   live in-place route, 64 tiles of 1,024 rows with no staged or
   copied-out bytes; a frozen untimed witness on the benchmark
   source itself shows, for each role, the live scalar prefix on
   the base and the live two-lane prefix on the prototype and
   the candidate, with no scratch copy. Each later comparison is
   bound to its own candidate revision and installed-runner
   SHA-256 before its first observation and records both roles
   and every individual ratio. An eleven-pair A/A of the base
   against itself runs first at 65,536 elements, and the record
   stops before any engine edit if its median paired ratio lies
   outside 0.95 to 1.05. Second, the pinned listings of the new
   loop show one clamped index per pair, unaligned 16-byte loads
   and store, two-lane multiply and add, no per-element fuel or
   bounds exit, no loop-carried vector and no constant load, and
   the audits reject the plants of Decision 4. Third, one
   bounded prototype, measured in one fresh session against the
   base, clears the limit at 65,536 elements. On a stop there is
   no scored gate and no final. The Results also report,
   unscored, the 10,000,000-element ratio as the streaming
   measure, the wall-time slopes at both sizes, `sum`, `dot`,
   `filtered sum`, `axpy` and `cumsum` slopes as unchanged-route
   context, and the 100M `fused` whole program against Scala's
   published numbers.
6. No new engine value, payload variant, storage layout, sealed
   entry, ISA flag or dependency. Every fixed-route row keeps
   its bands, and any changed pinned function is confirmed in
   writing as an exact pair before the gate is scored. One
   candidate, one scored gate.

## Controls

1. The A/A, the comparison, the limit and the unscored streaming
   measure of Decision 5, in the Results.
2. The production native path agrees with checked execution, bit
   for bit for non-NaNs and by NaN class for NaNs, with a route
   witness that the pair loop ran wherever a full affordable
   pair exists, including an affordable pair followed by the
   one-row final tile on the production route, and that the
   scalar or no-row path ran where none does, so parity cannot
   pass by checked fallback. Every initial fuel from zero
   through one past completion is run on lengths 1 to 9 and on
   forced staged seams of small width. At 1,023, 1,024, 1,025,
   65,535, 65,536 and 65,537, staged and live, fuel is sampled
   at exact charge neighborhoods: the first and second lane,
   even and odd stops, a full interior tile cap, the
   staged-to-live transition, the one-row final tile and the
   final header. Each run compares the exit, pc, remaining fuel,
   frame, store progress, write masks, written prefix, unchanged
   suffix and both sources. Inputs include signed zeros,
   infinities, subnormals, NaNs with payloads and values whose
   fused multiply-add would round differently.
3. The plants of Decision 4 are kept as tests, and every
   existing plant, ADR 0435's included, is still rejected.
4. A destination sharing an owner with `x` or `y`, short
   operands, an active destination reader, a retained
   destination alias and every existing refusal keep their
   outcome; `x` and `y` sharing an owner still runs natively;
   and ADR 0433's malformed-exit controls still stop with the
   internal error.
5. The other native writers and readers, AXPY's two-lane route
   included, keep their routes, results and controls, and every
   published prefix capture other than the fused loop matches
   its CLIF and VCode byte for byte, run before signing; the
   fused loop gets new captures.
6. One complete final on strix.
