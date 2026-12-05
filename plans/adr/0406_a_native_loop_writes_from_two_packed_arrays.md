# ADR 0406: A native loop writes from two packed arrays

Status: Proposed

Base: published 5608b335 (ADR 0405).

## Problem

1. SIMD crumble's primitive `fused` kernel runs `z[j] = x[j] *
   y[j] + x[j]; j += 1` over two packed F64 sources `x` and `y`
   and a packed F64 destination `z`. At rnx 8e5a840c on strix
   and 1,000,000 elements it took 69.3 ns per element, against
   0.752 for numpy and 0.390 for scalar C. After ADR 0405 it is
   the slowest rnx primitive cell.
2. The update loop never enters native code. Codex's witness at
   8e5a840c (seq 41287), and source inspection of the same
   admission restriction at 5608b335 (seq 41359), show the inner
   loop header refusing with CollectionSlot at the charged
   ARRAY_SET, and the enclosing pass header refusing at the
   checksum read `z[pass % n]`. The writer lookup admits a
   destination that is also read beside one source (ADR 0403) or
   one distinct source with a carried local (ADR 0405). `fused`
   reads two F64 roots and writes a third, write-only one.
3. No existing entry fits. The ADR 0403 write-pair entry passes
   a staged destination and one shared source. The ADR 0404
   three-read entry passes three read-only views. A staged
   destination beside two shared sources needs its own sealed
   entry, with bounds, alias and commit checks for all three
   owners.

## Decision

1. The admitted shape is one flat counted loop in a file main
   with three proven local packed F64 bindings in distinct
   receiver slots: two sources and a distinct destination. The
   checked read and store instructions are recognized by
   identity and operands. The proof requires a start of zero,
   one increment by one after the store, a stable signed limit,
   one unconditional ARRAY_SET to the fixed destination at the
   induction index, and reads of the two fixed sources at that
   index. Each source may be read more than once. The stored
   value is computed in that iteration by straight-line scalar
   arithmetic using already admitted F64 region operations, with
   every operand and result proved F64, over the source
   elements, F64 literals and loop-invariant F64 locals. The
   induction variable is the only loop-carried mutable local. An
   F64 scalar read before definition in the current iteration
   must be a proved loop invariant. The ADR 0405 carried writer
   stays one-source. A second admitted expression, such as `z[j]
   = (x[j] - y[j]) * scale` with a loop-invariant F64 `scale`,
   is a positive control, so the proof is not a matcher for one
   source. The packed proof adds no arithmetic lowering. The
   destination is not read in the loop. Other calls, unrelated
   effects, alternate exits in the body and indexed aliases that
   change the induction are not admitted, and the enclosing pass
   loop stays outside the region. The ADR 0403 and ADR 0405
   shapes keep their proofs and routes. The original opcode,
   source location and charge are kept for fallback.
2. A sealed two-source write entry is added beside the ADR 0403
   write pair and the ADR 0404 three-read entry, separate from
   both at compilation, audit, load and invocation. Its
   arguments are the scalar frame and exit record, the staged
   destination scratch (base, element count) and two shared F64
   source pairs (base, element count). On the pinned compiler
   and System V x86-64 the third pair arrives in the two
   incoming stack argument slots, as in ADR 0404. The exact
   signature and access map are bound from CLIF through both IR
   audits, code load and the Rust call. Each source load uses
   the existing clamped eight-byte form at offset zero against
   its own base and length. The destination pair has store
   permission only. Loads are allowed only from the two source
   pairs, each clamped against its own length. The destination
   store retains ADR 0403's dominating bounds guard in addition
   to its clamped address. Other stores are allowed only to the
   existing scalar and exit cells. Traps, relocations and
   machine calls stay rejected, no heap, owner or Store pointer
   crosses the boundary, and the accepted machine instructions
   and host-stack access are not widened. The other entries
   refuse this region, and this entry refuses every other
   region.
3. Feasibility comes first. Before the change, show in a focused
   proof that the generated listing accounts for the incoming
   stack arguments, that the unchanged machine audit accepts it,
   that both IR audits bind each source load to its own base and
   length and the store to the destination alone, and that they
   reject the plants of Control 5. The accepted artifact
   contains the actual staged store and loads from both source
   pairs, and passes the unchanged machine audit and both IR
   checkpoints. A wrong mode or arity, a rejected listing, or a
   load or store not bound to its own owner stops the record at
   a boundary review.
4. Entry rechecks three live packed F64 operands, their lengths
   against the interval, the staging cap and the room before
   invoking native code. The destination interval is staged in
   one initialized private copy under the ADR 0403 staging, 8
   MiB cap, snapshot ceiling and Store room accounting. The two
   sources are shared views lent for the synchronous call, and
   they may name the same live array. A source that names the
   destination, an active destination reader, a stale or moved
   handle, a wrong kind, a short operand, an empty interval,
   pending cancellation and insufficient room decline before
   invoking native code and take the checked route with the
   original frame, store and fuel.
5. Exits reuse the ADR 0403 validation. The expected scalar
   writes come from the exit site and the expected progress from
   the staged-store count, independently. At a Fuel exit on the
   store, including at index zero, the stored value of the
   current iteration is computed and exactly the elements of the
   completed iterations are written. At a Fuel exit on the
   header only completed iterations have effects. A record that
   disagrees with either expectation is discarded with the
   scratch. Only the validated prefix and the exact scalar
   continuation are published, as one transaction, under ADR
   0403 Decision 6, with resumption at the original charged pc
   and replay from the entry state only when neither an owner
   nor the frame changed.
6. Every admitted F64 operation retains its source order and
   separate rounding, including signed zero and the existing NaN
   contract. `fused` performs one multiplication and one
   addition per element, each rounded; contraction to a fused
   multiply-add, reassociation and SIMD are outside this record.
7. Out of scope: a carried local beside two sources; a third
   source; loops whose destination interval exceeds the staging
   cap, including the 10,000,000-element cells, which take the
   checked route; the enclosing pass loop and its checksum read;
   SIMD; a direct live destination view; inline interpreted
   ARRAY_INDEX; packed arrays passed to user functions; and
   native scalar calls.
8. No new engine value, payload variant, storage layout or
   dependency; the one new permission is the sealed two-source
   write entry of Decision 2. Any changed pinned function is
   confirmed in writing as an exact pair before the gate is
   scored. Every fixed-route row keeps its setup, execution,
   per-record and cumulative bands. One candidate, one scored
   gate.
9. The comparison freezes, before any engine edit, the SIMD
   crumble `fused` source at 1,000,000 elements as generated by
   rnx-bench 80243b8, with its input generator, scalar C
   reference and per-pass checksum, separate untimed full-output
   parity sources at 1,000, 4,099 and 1,000,000 elements, the
   paired protocol, the k and 4k windows, the round count and
   the literal round order. The scored row is the source with
   native code requested on, on the published base and on the
   candidate, on nano CPU 4 in interleaved rounds. Every frozen
   round needs a positive slope on both runners; a missing or
   nonpositive slope invalidates the comparison, and the median
   uses all predeclared pairs. The limit: the median paired
   candidate-over-base slope ratio is at most 0.125, at least
   eight times faster. Every timed k and 4k observation checks
   its checksum against scalar C at the same pass count. The
   complete final output array matches scalar C at 1,000, 4,099
   and 1,000,000 elements in both modes. An untimed witness of
   the production execution path must show the update region
   entering natively once per pass with one Continue exit per
   pass and zero Fuel, Retry or replay exits from the update in
   the sufficient-fuel run, and records the staged and committed
   bytes of the update, reported separately from the
   initializer; all staging cost stays inside the timed update.
   The 10,000,000-element source is a fallback control: zero
   native update entries and checksum parity with the reference
   on the checked update route. The scored source is the same
   primitive on both sides, distinct from the already-native
   pipeline `fused` source. Native code off, the `cumsum` row,
   same-host scalar C and the one-pass process times are
   context.

## Controls

1. The comparison and limit of Decision 9, in the Results.
2. Scalar interpreter, simulator and native execution of the
   production entry under the test harness agree on short
   fixtures at every total initial fuel from zero through one
   past completion. The sweep runs the unchanged production
   charges through the store and the next reachable charged
   header, and uses the verified ADR 0403 test-only
   next-instruction charge to witness the state after the store
   and before the increment; effects after the increment and at
   the back edge are covered at the next charged header. The
   whole checked, simulator and native invocation compares the
   observable outcome, remaining fuel and any diagnostic. The
   direct entry compares the exact frame, next pc, written
   prefix, unchanged suffix and both sources. Values compare bit
   for bit for non-NaNs, including signed zero, and by NaN class
   for NaNs. Fixtures include two independent sources, two
   source receiver slots holding the same runtime handle, a
   source read twice, sources longer than the interval and of
   different lengths, a destination longer than the interval, a
   retained destination alias whose visible prefix is checked,
   NaN and infinity under the existing contract, a multiply and
   add whose operands are asserted to give a different scalar
   result under a fused multiply-add, and the positive control
   of Decision 1. The fuel sweep witnesses actual native
   Continue and Fuel exits, including a Fuel exit at the store
   at index zero.
3. Refusal and fallback, each with the same outcome as the
   checked route: a destination read in the loop, a carried
   local, a conditional store, a third source, and a source that
   names the destination in either position, with distinct
   receiver slots so the runtime owner guard is exercised. The
   entry declines, with the checked route's outcome, for an
   empty interval; a short operand in each of the three
   positions, with at least one valid iteration, zero native
   entries, and the checked error, span and committed prefix
   compared through a retained destination alias; a wrong kind
   in each position, an active destination reader, a stale or
   moved handle, cancellation before entry, scratch one byte
   short and an oversized loop. The ADR 0403 AXPY tests, the ADR
   0404 three-read tests, the ADR 0405 carried-write tests and
   the ADR 0402 write-prefix and cancellation tests pass with
   their routes and entries.
4. Malformed exits are injected after native computation in
   private state. Plant a missing stored-value write at the
   charged store, including at index zero, and an unexpected
   scalar write, such as the induction write at the first store.
   For a later store exit, witness an actual write to scratch
   before planting the malformed record. Also plant a false
   prefix; a jointly forged induction and prefix with the charge
   and exit unchanged; and bad status, pc, fuel, exit, tags and
   masks. Each is discarded with the scratch and leaves the
   owners, frame, fuel and charge unchanged before fallback. No
   valid resumed exit re-executes a store. Honest stored values
   are checked by Control 2; runtime validation proves write
   presence and progress and uses the sealed arithmetic result.
5. Audit plants on copies of the lowered two-source write IR:
   for each source load, a bound to each other length, an
   unchecked index, a nonzero offset and a store through that
   load's address; a destination load; a destination store
   without the dominating guard; a destination store bounded by
   each source length; and the signature with one argument
   fewer. The IR audit rejects every plant. The call boundary
   refuses a mode mismatch in both directions, including the
   same-arity ADR 0404 read triple called through the new write
   entry. A compiled two-source write region is refused by the
   write-pair, three-read and collection entries, and its scalar
   entry is the rejecting stub. A write-pair region and a
   three-read region each fail the IR audit under the two-source
   access map, and the two-source IR fails under theirs.
6. The fixed-route per-record and cumulative gates.
7. One complete final.
