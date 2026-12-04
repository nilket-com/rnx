# ADR 0403: A native loop writes a packed float array

Status: Proposed

Base: published f438b7ef (ADR 0402).

## Problem

1. ADR 0402 made `y[j] = rhs` work on packed arrays as a
   charged, checked call, ARRAY_SET, that runs interpreted. On
   the frozen probe of ADR 0402 the packed-destination AXPY
   `y[j] = y[j] + 0.5 * x[j]` over 1M elements took 78.550 ns
   per element on nano with native code requested on, against
   0.490 for numpy on strix in ADR 0401's comparison; it is the
   largest gap in the SIMD crumble primitive group.
2. On f438b7ef, packed region analysis in `region/mod.rs`
   projects ARRAY_INDEX, but its owner-use check refuses
   ARRAY_SET and records no writes for a packed pair. The pair
   entry, `enter_pair` in `region/commit.rs` and `call_pair` in
   `experimental_native/boundary.rs`, lends two shared operands,
   and the audit rejects every store through either operand. In
   ADR 0402's route witness both update loops had zero native
   entries and each final checksum had one (Codex's evidence of
   seq 41098).
3. Lending the live destination to native code is not safe as
   the entry stands: `call_pair` checks the arguments before
   entering native code, `commit::enter_pair` validates the
   returned exit, and `enter_collection` can decline and let the
   interpreter replay from its original header and entry state,
   so a malformed exit could change the destination before that
   replay.

## Decision

1. The first admitted shape is one inner counted loop in a file
   main with two proven local packed F64 bindings, an exact F64
   loop-invariant coefficient, and ordinary `y[j] = y[j] + a *
   x[j]` through the existing lowering. The checked read and
   store instructions are recognized by identity and operands.
   The proof requires one store per iteration, both reads and
   the store at the same signed index, a start of zero, one
   increment by one after the store, and a stable signed limit,
   and that the two bindings and the coefficient do not change.
   Other calls, unrelated effects, alternate exits in the body,
   indexed aliases that change the induction and an enclosing
   pass loop that resets it are not admitted. The original
   opcode, source location and charge are kept for fallback. The
   multiply and the add stay separate roundings, and signed zero
   and the existing NaN arithmetic contract are kept.
2. The destination is staged. Native code writes into one
   initialized private copy of the destination interval the loop
   covers and reads the source through a shared packed F64 view;
   Rust gets mutable access to the real destination only to
   publish the validated prefix, so the owner keeps its
   identity. This is the transaction model of the ordinary
   collection path in `commit::enter_collection`, which writes
   private scratch and validates before publishing.
3. A sealed F64 write-pair entry may reuse the six-argument
   layout, with the destination scratch base and length in the
   primary pair and the source base and length in the secondary
   pair. It is separate from the read-pair entry at compilation,
   audit, load and invocation. The writable operand has typed
   exclusive access to the scratch and the source typed shared
   access to its slice. Loads are proven against their own
   lengths, and the audit admits only 8-byte scalar stores
   dominated by the destination bound, with the existing
   clamped-address discipline. Crossed bases and lengths, source
   stores, stores through the read-only entry and unsealed
   dispatch are rejected. The scalar frame and exit-record
   permissions, the machine-code audit and the no-host,
   no-unwind boundary are unchanged, and the shared pair's store
   permission is not broadened.
4. Before allocation or entry, the two bindings must be distinct
   live handles; with owned F64 buffers that proves the
   allocations are disjoint. The same handle under two names, or
   any path without that proof, declines. Other aliases of the
   destination may stay rooted if the Store allows the write.
   Tag, lengths, signed start and limit, buffer extent,
   destination access, cancellation and fuel readiness and
   scratch room are checked before any view is exposed. The
   first cut requires a nonempty interval with the limit within
   both owners. A negative or nonzero start, an empty or
   non-entered loop, a short source or destination, another kind
   and a budget refusal take the checked route with the original
   frame, store and fuel, which handles late index errors and
   shifted or same-index overlap exactly as in ADR 0402. An
   unequal pair whose extents both cover the interval stays
   eligible.
5. Scratch uses the existing transient allocation accounting and
   Store room. The actual charged staging capacity is bounded by
   the minimum of 8 MiB, the existing snapshot ceiling, and the
   available Store room, and the loop declines when the
   allocation would exceed that limit; there is no source copy
   and no allocation at publish, and only the interval the loop
   covers is copied. The 1M probe needs 8,000,000 payload bytes.
   Larger loops take the checked route and have no native speed
   target in this record.
6. The completed prefix is proven independently of the remaining
   fuel, for example by a private progress cell advanced
   immediately after each staging store, under a sealed audit
   and checked against the exit phase and induction state: at an
   exit before the charged store the current element is
   excluded, after the store and before the increment it is
   included. The count is bound to the entry interval, the exit
   phase, the induction state, the live scalars and the exact
   charged work of the straight-line loop with checked
   arithmetic, including a zero and a final count; the progress
   cell adds no Rune work charge. The exit record and the
   destination are validated again before any owner changes. The
   staged elements and the validated scalar state are then
   published as one transaction, with no fallible operation or
   replay after the first live write. A valid Fuel exit
   publishes the prefix and resumes the first unexecuted
   instruction with the exact fuel. A valid Retry, if reachable
   in the admitted shape, publishes only completed stores and
   resumes the original faulting bytecode at its original fuel
   and span. After a valid commit, execution resumes only at the
   validated pc and scalar state, which can be the same header
   with an advanced induction variable. Replay from the original
   entry state is allowed only when neither the owner nor the
   frame was modified. A rejected native record or call leaves
   the data, frame and fuel untouched before fallback, and no
   invariant error after publication triggers a replay.
7. The loop stays scalar. SIMD blocks are a later record that
   must prove full-block fuel and commit and the exact scalar
   tail. A direct live destination view is a later record that
   must prove rejection after native return with a hard
   no-replay boundary or restoration of every changed byte. The
   staging cost is part of this record's measured result.
8. Feasibility comes first. If the six-argument layout and a
   private progress cell cannot keep the guarantees of Decisions
   3 and 6, stop at a boundary review before widening a shared
   ABI.
9. No new engine value, payload variant, storage layout, memory
   permission beyond the sealed write-pair entry of Decision 3,
   or dependency. Any changed pinned function is confirmed in
   writing as an exact pair before the gate is scored. Every
   fixed-route row keeps its ordinary setup, execution,
   per-record and cumulative bands. One candidate, one scored
   gate.
10. The comparison reuses the probe published in rnx-bench at
    f0f6a3bb, with its input generator, scalar C reference and
    checksum, and its exact source and paired timing protocol
    are frozen before implementation. The current packed update
    refusal is witnessed separately on f438b7ef, including the
    checksum entry. The fresh ADR 0402 base and the candidate,
    packed destination with native code on, are measured on nano
    in interleaved rounds at 1M elements, with common k and 4k
    windows long enough, fixed before the candidate's counts are
    seen. The 0402 mixed row, both native-off rows, same-host
    scalar C and the one-pass process times are controls and
    context. Every final element is checked separately at 1,000
    and 4,099 elements, and native execution and full parity at
    1M. The inner update and checksum entries are recorded
    separately, with the bytes copied and committed and the
    entry count; all staging cost is inside the timed update.
    The common k, the round count and the ordering are frozen
    before the implementation measurement. Every frozen round
    needs a positive slope for both runners; a missing or
    nonpositive slope invalidates the comparison, and the median
    uses all predeclared pairs. The limit: the median of the
    paired candidate-over-base slope ratios is at most 0.125, at
    least eight times faster. Same-host scalar C is descriptive.

## Controls

1. The comparison and limit of Decision 10, in the Results.
2. Scalar interpreter, simulator and installed native execution
   agree on short fixtures with a retained source, destination
   and destination alias, at every total initial fuel from zero
   through one past completion, including exits immediately
   before and after the store, after the increment, at the back
   edge and at each enclosing pass. The store is explicitly
   charged but the next instruction may be uncharged in
   production, so a Fuel exit immediately after the store and
   before the increment is witnessed with a verified test-only
   fixture that explicitly charges the next instruction if
   needed; the frozen production charge schedule is kept, and a
   naturally reachable back-edge or header Fuel exit is compared
   on it. Each case asserts the exact completed elements,
   bitwise finite and signed-zero outputs, the unchanged suffix
   and source, and the frame, fuel, next pc and any diagnostic.
   The fixtures include the two-rounding witness, NaN and
   infinity under the existing contract, and one owner longer
   than the interval. The ordinary native packed dot keeps
   entering.
3. Refusal and fallback for: same-handle aliases at the same
   index and with 0402's shifted overlap; a bad initial index; a
   short source or destination; a wrong type; an active
   destination reader; a stale or moved handle; cancellation
   before entry; scratch one byte short; an oversized loop; and
   an empty or non-entered loop. Legacy and checked output,
   error fields and span, and the exact visible alias prefix
   where the checked path stops, are compared with stock for the
   guards a source can express; the active-reader and stale or
   moved handle guards are exercised at the Store boundary
   against checked execution. The 0402 write-prefix and
   cancellation tests run unchanged.
4. Planted wrong entry capabilities and malformed exits: the
   audit rejects source stores, mismatched bases and lengths,
   unguarded, out-of-range or widened stores, and misuse of the
   read entry. Bad status, pc, fuel and masks and false prefix
   counts are injected after the scratch has changed, including
   a count in range that disagrees with the exit phase, and the
   count and the induction forged together with the reported
   charge and exit unchanged, which the validator discards with
   the scratch. Every rejected case leaves the owners, frame,
   fuel and charge unchanged before fallback. A valid exit at
   the header with an advanced induction is shown to publish the
   completed prefix. No valid resumed exit re-executes a store,
   and every path cleans up and refunds.
5. The fixed-route per-record and cumulative gates.
6. One complete final.
