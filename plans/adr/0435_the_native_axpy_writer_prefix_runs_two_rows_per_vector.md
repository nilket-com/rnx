# ADR 0435: The native AXPY writer prefix runs two rows per vector

Status: Proposed

Base: published f684fa70 (ADR 0434).

## Problem

1. In the rnx-bench comparison with Scala 3 at f684fa70
   (rnx-bench f742ffc, strix CPU 4), the steady-state crumble
   slope at 10,000,000 elements for rnx's in-place AXPY, `y[j] =
   y[j] + 0.5 * x[j]`, is 0.946 ns per element, against 0.795
   for Scala's C2 JIT. At that size each operand is 80 MB,
   larger than the 36 MB last-level cache; a row moves 24 useful
   bytes, about 25.4 GB/s at 0.946 ns, and memory bandwidth
   pressure is a hypothesis for part of the gap, not a measured
   ceiling. At 65,536 elements both operands, 1 MiB together,
   fit in the cache.
2. The loop already runs a proven scalar prefix (ADRs 0410 and
   0419): one clamped index per row, eight-byte loads and store,
   scalar `fmul` and `fadd`, and no fuel or bounds exit inside
   the loop, writing in place on the live route. The prefix
   handles one row per iteration. The pinned Cranelift 0.135.5
   offers 128-bit vectors on x86-64, whose baseline SSE2 has
   two-lane F64 multiply and add with the same per-lane rounding
   as the scalar instructions. The native audits admit only
   whole eight-byte I64 accesses and scalar F64 arithmetic, so a
   16-byte access or a vector operation is refused today.
3. Two signed plans at ADR number 0433, not published, tried
   this change and stopped at feasibility, both scored on the
   10,000,000-element slope against a limit of 0.85. The first,
   807272f2, vectorized both the AXPY and the two-source fused
   prefixes; its prototype ran AXPY at a median paired slope
   ratio of 0.70472 and fused at 0.92902, after one agreed
   corrective revision that recomputes the product at the
   handoff instead of carrying a zero-initialized product vector
   (archive sha256
   583b61658166e1e58e2d9220e09c1c351fd6726ac38ce5dec9a31caf684e1dd5).
   The second, 9073798a, ran the same AXPY lowering, byte for
   byte, from a fresh freeze at 0.89219 (archive sha256
   c1a2e269db6a06f1fcec0cd664339b2ce64d40bb30448dda383b1e1d3223153f).
   Those two results alone do not establish what caused their
   spread. Since then ADR 0433 moved the two-source writer in
   place and ADR 0434 backs large packed arrays with huge pages,
   and the measurement protocol moved to eleven paired rounds
   scored on the median with an A/A qualification. This plan
   scores the cache-resident size and carries the streaming size
   unscored, to separate how much two-lane execution helps when
   the operands fit in cache from how much of that survives at
   10,000,000 elements.
4. A first signing of this plan (93d43ebe, unpublished) required
   the RIP-relative constant load for every literal coefficient.
   Its A/A passed at a median 1.000428 (receipt
   `6f605bb140757fe5b1e9edbf4697846609d0be9987e2ead3c0a9e57770454200`),
   and its prototype b2113d29, with the literal 0.5, matched the
   parked listings byte for byte and ran at a median 0.596417 at
   65,536 elements, 0.938101 unscored at 10,000,000 (receipts
   `868b278f06b2e8d7c8e9c6edf1bd1dfecd6222639daa09b5c75831c64c1617b6`
   and
   `30a99730c05e6c203e492e9408a269072b14f20052f0ca79e17bec3ca30d24b5`).
   Before any gate, its candidate 4b0a48e5 passed both IR proofs
   for the literal 0.0 and then refused to load the region
   (`writer constant pool`), while the base f684fa70 admits the
   same source natively: Cranelift lowers an all-zero `vconst`
   by zeroing a register, with no constant-pool load. That
   refusal would remove an admitted route, against Decision 1.

## Decision

1. Only the native loop body of the AXPY writer prefix (ADRs
   0410 and 0419, staged and in place) changes. Its admitted
   shape, proof, sealed entry and ABI, staging and tiles,
   charges, exit validation, Rune source and bytecode are
   unchanged. The two-source fused writer, the carried writer,
   the fill writer, the reductions and every other route keep
   their current lowering.
2. Inside the prefix bound `end` that the existing code
   computes, the minimum of the limit, the fuel term and both
   physical views, the loop handles two rows per iteration from
   j = 0 in steps of two while `j + 2 <= end`, without wrap: one
   clamped pair index addresses a 16-byte load from each operand
   and a 16-byte store to the destination, and lane i is row `j
   + i`. Every 16-byte access stays inside its physical view on
   every path, including a mispredicted branch into the pair
   body on a view shorter than two rows, such as the one-row
   final tile of a 65,537-element array; the implementer either
   proves the clamp's fallback two-row safe on the false edge,
   places a speculation barrier on the pair loop's entry edge,
   or routes shorter views through an audited speculation-safe
   bypass. The vector accesses make no alignment promise: slices
   and tile offsets guarantee only eight-byte alignment. Each
   lane computes exactly the scalar body: the same operations in
   the same order on the same operands, `fmul` then `fadd` with
   no fused multiply-add and no reassociation, so every stored
   bit matches the scalar prefix for non-NaNs, NaNs keep their
   class under the existing contract, and signed zeros,
   infinities and subnormals are exact. A final odd row runs the
   existing scalar body under its own scalar bound.
3. The prefix boundary is unchanged: it reconstructs the
   induction, store progress, write masks and last float values
   the completed rows produce, debits exactly their charges and
   continues at the scalar header. The loop carries only the row
   index. AXPY's product, its only computed F64 live-out, is
   computed at the handoff from the last completed row of the
   read-only source and the same coefficient, bit for bit the
   product that row computed, with the existing
   literal-coefficient write-back and no-row path kept.
4. The IR audits, including the live writer audit of ADRs 0419
   and 0433, gain one case, on the original and the optimized
   IR, for the AXPY entry only: in this prefix a 16-byte F64X2
   load or store is admitted only at the clamped pair index,
   with zero start, step two and no wrap, the pair bound derived
   from the full prefix minimum, the actual true edge dominating
   every wide access, and the scalar tail under its own bound.
   The audit checks the ordered def-use chain, not only the
   opcodes: each lane-wise `fmul` and `fadd` operand is bound to
   its clamped load or to the coefficient, the vector store to
   the add result, and the handoff product to the last completed
   row's source load and the coefficient. The coefficient is
   checked by stage. With a literal coefficient, the original IR
   has the scalar literal feeding one `splat` to F64X2 and no
   vector constant; the optimized IR has exactly one 16-byte
   constant, both lanes equal to the literal's bits, whose
   `vconst` feeds the multiply; the VCode listing has exactly
   one RIP-relative load of it, feeding the multiply, except for
   a literal whose 64 bits are all zero, positive zero only,
   which Cranelift 0.135.5 lowers without the constant pool: its
   VCode has no RIP-relative load, and the coefficient operand
   of the pair loop's single vector multiply is a vector
   register zeroed in that loop's block by combining it with
   itself, with no other write to it before the multiply.
   Zeroing elsewhere, the scalar copies of the literal and
   general-register self-combinations included, is outside this
   rule. Negative zero has its sign bit set and keeps the
   RIP-relative form. With an entry coefficient, no stage has a
   vector constant or a RIP-relative load. A missing or an extra
   constant or load at any stage is refused. Every other access
   keeps the eight-byte rule. The certificate that ADR 0433
   shares between AXPY and the two-source fused writer keeps its
   fused proof unchanged, with its positive and negative
   controls on the original and the optimized IR. Plants: a
   vector access at an unclamped index, a pair bound of `j <
   end`, a minimum that omits either physical view, the limit or
   the fuel term, a wide access not dominated by the true edge,
   a wide access on a short view without the safe fallback or
   bypass, an aligned promise on a vector access, a fused
   multiply-add, swapped operands, a second vector constant, a
   missing constant or constant load, a constant whose lanes
   differ from the literal, a positive-zero literal with a
   constant-pool load or with no zeroing instruction, a nonzero
   literal lowered by zeroing, a pair-loop zeroing that does not
   feed the multiply or is overwritten before it, a handoff
   product from the wrong row or operand, and a vector access
   outside this prefix, the fused prefix included.
5. Feasibility comes first, in this order, each a stop if it
   fails. The frozen comparison, the A/A and the feasibility
   evidence of Problem 4 carry over unchanged, under the
   identity of the first signing; the replacement candidate gets
   the route witness, a scored gate and a fresh comparison.
   First, a frozen comparison and scoring rule, fixed by hash
   before any engine edit and recorded with its rnx-bench
   follower: the user-mode cycle slope per element of the `axpy`
   crumble workload at 65,536 elements, (C(4k) − C(k)) / (3k ×
   65,536), with `k` and `4k` pass counts sized so the
   difference dominates setup and counter noise, exact checksums
   for every run, counts valid and not multiplexed, and
   `PERF_BUILDID_DIR` cleared both before `perf` and inside its
   child; eleven paired rounds on idle strix CPU 4, each
   measuring all four role and window cells in a frozen balanced
   order with both roles' caches warmed equally; both roles'
   4k-minus-k cycle deltas positive in every scored round, where
   a missing or invalid count or a nonpositive scored delta
   stops the session and no pair is dropped; the base f684fa70
   revision and its installed-runner SHA-256, the build recipe,
   the driver, the band and the stop rules, and the limit: a
   median paired candidate-over-base ratio of at most 0.85. The
   expected route at 65,536 elements is the live in-place route,
   64 tiles of 1,024 rows with no staged or copied-out bytes; a
   frozen untimed witness on the benchmark source itself shows,
   for each role, the live scalar prefix on the base and the
   live two-lane prefix on the prototype and the candidate, with
   no scratch copy, because the engine banner does not
   distinguish them. The same driver, frozen with it, measures
   the 10,000,000-element slope. Each later comparison is bound
   to its own candidate revision and installed-runner SHA-256
   before its first observation and records both roles and every
   individual ratio. An eleven-pair A/A of the base against
   itself runs first at 65,536 elements, and the record stops
   before any engine edit if its median paired ratio lies
   outside 0.95 to 1.05. Second, the pinned listings of the new
   loop, with a literal and an entry coefficient, show one
   clamped index per pair, unaligned 16-byte loads and store,
   two-lane multiply and add, no per-element fuel or bounds exit
   and no loop-carried vector, and the audits reject the plants
   of Decision 4. Third, one bounded prototype, measured in one
   fresh session against the base, clears the limit at 65,536
   elements. On a stop there is no scored gate and no final. The
   Results also report, unscored, the 10,000,000-element slope
   ratio as the streaming measure, the wall-time slopes at both
   sizes, `sum`, `dot`, `filtered sum`, `fused` and `cumsum`
   slopes as unchanged-route context, and the 100M `axpy` whole
   program against Scala's published numbers.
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
   pair exists and that the scalar or no-row path ran where none
   does, so parity cannot pass by checked fallback; the
   simulator models the existing scalar handoff. Every initial
   fuel from zero through one past completion is run on lengths
   1 to 9 and on forced staged seams of small width. At 1,023,
   1,024, 1,025, 65,535, 65,536 and 65,537, staged and live,
   fuel is sampled at exact charge neighborhoods: the first and
   second lane, even and odd stops, a full interior tile cap,
   the staged-to-live transition, the one-row final tile and the
   final header. Each run compares the exit, pc, remaining fuel,
   frame, store progress, write masks, written prefix, unchanged
   suffix and source. Inputs include signed zeros, infinities,
   subnormals, NaNs with payloads and values whose fused
   multiply-add would round differently, with literal
   coefficients 0.5, positive zero and negative zero and a
   nonliteral coefficient; each literal also runs the route
   witness.
3. The plants of Decision 4 are kept as tests, and every
   existing plant is still rejected.
4. Short operands, an operand naming the destination, an active
   destination reader, a retained destination alias and every
   existing refusal keep their outcome, and the malformed-exit
   controls of ADR 0419 still stop with the internal error.
5. The other native writers and readers, the fused writer
   included, keep their routes, results and controls, and every
   published prefix capture other than the AXPY loop matches its
   CLIF and VCode byte for byte, run before signing; the AXPY
   loop gets new captures.
6. One complete final on strix.
