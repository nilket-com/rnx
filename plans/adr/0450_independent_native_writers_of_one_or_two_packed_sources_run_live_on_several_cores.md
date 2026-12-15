# ADR 0450: Independent native writers of one or two packed sources run live on several cores

Status: Proposed

Base: published 95b1db74 (ADR 0449).

## Problem

1. In the published DuckDB showdown (rnx-bench def7dca, idle
   optiplex, CPUs 0–15, 100,000,000 rows), out-of-place AXPY,
   `z[idx] = y[idx] + 0.5 * x[idx]`, takes 2.235 ns per row
   against DuckDB's 0.681, while the exact fused writer
   `z[idx] = x[idx] * y[idx] + x[idx]` takes 0.352. The fusion
   ladder's while-loop form, which binds `let a = x[idx];`,
   often `let b = y[idx];`, and stores one or more stages into
   `z`, takes 3.1 to 3.2 ns per row for compound (4 operations),
   3.6 to 18.7 for four (8), 202 to 243 for Horner (16) and
   about 317 for limits (32), against DuckDB's 0.30 to 6.7. The
   ladder's iterator form (ADR 0448) is a separate route.
2. Routes. At 95b1db74 a witness of the showdown's programs
   (inventory REPORT.md d434665f, 48 cells) finds out-of-place
   AXPY, the dot collect, compound and four running as staged
   three-array writers on one core, the exact fused writer
   running live with eight participants on CPUs 0–15, and Horner
   and limits interpreted. The live audits
   (`experimental_native/audit/axpy.rs`,
   `experimental_native/lower/fused_prefix.rs`) admit only the
   in-place AXPY and the exact fused body; every other certified
   two-source body fails the body matcher and runs staged, as
   ADR 0445 Decision 1 kept it. Horner and limits read one
   indexed source, never read the destination and carry nothing
   across rows, but `region/write_pair/carried.rs` admits a
   one-source writer only if it reads a mutable entry slot, so
   even `z[i] = x[i]` is refused and the loop is interpreted.
   Both fit the region limits: 43 and 58 loop instructions and
   28 and 30 slots, against 1,024 and 64; with a second source
   read, the same arithmetic compiles staged.
3. Why these writers can be split. ADR 0445 Problem 3 holds for
   every body in this family: each row reads only its own index
   of read-only sources, writes only its own index of the
   destination and carries no value, and with fuel covering the
   whole interval its only early exits are fuel and a malformed
   return. The certified writer grammar
   (`region/write_pair/carried.rs`, `region/mod.rs`) admits
   `f64` literals, typed entry invariants, current-row reads,
   copies, unary minus and `+`, `-`, `*` and `/`. F64 division
   lowers to `divsd`, which, with floating-point exceptions
   masked, gives infinities and NaNs and never traps. No integer
   division, conversion or call belongs to the grammar.
4. Per-row work. Unscored, on idle optiplex with a runner built
   clean from 95b1db74 (medians of five paired slopes, inventory
   slopes.tsv): out-of-place AXPY takes 2.183 and 2.223 ns per
   row on CPU 4 at 10,000,000 and 100,000,000 rows and 2.187 and
   2.209 on CPUs 0–15; compound writing into a reused `z` takes
   2.377 and 2.365 at 100,000,000 rows. C with GCC 15.2.0 and
   the showdown's flags
   `-O3 -march=native -ffp-contract=off -fopenmp` writes an AXPY
   row in 0.793 ns on one thread and 0.357 on eight. The
   generated AXPY row is scalar: two clamped loads, a multiply
   and an add, a clamped store, charge and bounds branches and a
   checked increment (listings/axpy-kernel.rn.txt). The listing
   suggests that this code, more than staging, sets the one-core
   rate, so the gain this record seeks is participants.
5. Scope. The ladder's original collect ending allocates `z` on
   every pass; for compound at 100,000,000 rows on CPUs 0–15
   that adds about 0.78 ns per row over the reused form, and the
   sum ending, with its reduction, about 0.87; the other rungs
   were not measured. Output construction, vector code for these
   writers, carried writers, in-place writers other than the
   audited AXPY, three or more sources and more than one output
   belong to later records.
6. Hosts. Builds, the fixed-route gate, the corpus and the
   complete final run on nano, where ADR 0449's complete final
   passed; timing runs on idle optiplex with runners built on
   nano, and every launch records the throttle counters of its
   allowed CPUs, as in ADR 0449.

## Decision

1. Goal: in the checked engine with native code on, a loop that
   passes the certified writer route's existing header,
   eligibility, room and size guards (`region/write_pair.rs`: a
   zero start, a strict `<` limit, one store at the index and a
   unit increment after it) and whose body is in the independent
   grammar of Decision 2 runs on the live route and, from ADR
   0445's threshold, on several cores. The call leaves exactly
   the state the checked engine leaves with native code off:
   every stored value under the NaN contract of ADR 0431
   Decision 2, the index, the final header flag, every scalar
   the body writes, the masks, the remaining fuel and every
   reported result; a loop that runs live today also leaves
   exactly its sequential live state. Every other loop keeps its
   current code. The audited in-place AXPY, the exact fused
   writer and the carried writer keep their proofs and their
   native code byte for byte.
2. Classification. Recognition is static and positive, from the
   checked header, origins and typed nodes. The independent
   grammar is normative: between the header and the increment
   the body reads one or two distinct source slots holding
   packed `f64` arrays, each only at the index and possibly more
   than once in a row; computes with `f64` literals, scalar data
   live-ins, copies, unary minus and binary or
   compound-assignment `+`, `-`, `*` and `/`; contains only the
   Unit and release bookkeeping the checked code emits; stores
   exactly one `f64` value defined in the row into one packed
   `f64` destination at the index; and has exactly the checked
   engine's two charged sites per row. Every source read and all
   of its `f64` computation precede the store. It never reads
   the destination, has no branch, defines every row-local value
   before use and uses the index and limit only for control,
   addressing and the increment. Every scalar data live-in the
   body reads, which excludes the induction, the header flag and
   the destination's contents, is never written in the loop,
   including through a copy. A sealed independent classification
   records the arity, the destination, the ordered source slots,
   the induction and limit slots and those live-ins. The
   two-source case is the existing three-array class; the
   one-source case is a new admission, and the one-source
   carried admission still requires its carry. Precedence: a
   loop that the in-place AXPY or exact fused proof admits keeps
   that proof and its vector code and needs no new proof; a
   carried writer is never in the independent class; and
   independence is never inferred from a missing carried prefix,
   a write-only destination or the arity. Region limits on
   instructions, slots, nodes and code size are unchanged.
3. Live audit. Before a loop of the independent class runs live,
   a scalar audit of its generated code, before and after
   optimization and in every block including exit and retry
   paths, proves: each source load and the store use the same
   index with their own base and length, clamped before the
   address is formed under a dominating bounds check; the
   destination is never loaded; every complete, charged row
   makes exactly one store and an incomplete path none, the
   reported progress equals the stores made and no row is
   retried after its store; only the private frame and exit
   record, the destination tile, the sources, private stack
   spills and immutable code-local constants are touched, with
   no write to a source or constant and no escaping pointer; and
   the stored value has the source's ordered value dependencies
   and operand order, also where an exit materializes it.
   Optimized sharing, sinking and rematerialization that
   preserve values and operand order are allowed; literal
   instruction order and count are not required. Calls, trap
   sites and relocations stay excluded by the machine-code audit
   and the existing listing scan, and Cranelift stays trusted as
   `experimental_native/boundary.rs` states. When the new audit
   fails, the loop keeps its previous route: the staged writer
   for the existing two-source class and the interpreter for a
   newly admitted one-source loop. Code that fails the ordinary
   safety audit never runs.
4. Admission and work. ADR 0445 Decisions 2, 4, 5 and 7 apply
   unchanged: the participants and the shared helper budget, the
   threshold, the tiles with their dynamic claim, the final
   state taken from the last logical tile and the terminal
   failures. ADR 0445 Decision 3 applies with its eligibility
   clause, which names only the AXPY and exact fused calls,
   replaced by: the call is an in-place AXPY or exact fused call
   under its existing proofs, or an independent call whose audit
   passed. Its other guards stay. A live call that the parallel
   path does not admit runs the sequential live driver on the
   caller, and below 65,536 rows the driver stages the whole
   interval, as today.
5. Thread-safety boundary. ADR 0445 Decision 6 is restated for
   every admitted shape in the design note: the generated code
   is callable concurrently on disjoint destination tiles and
   shared read-only sources because Decision 3's audit proves
   that it touches only its private frame and exit record, its
   exclusive tile, the shared sources, private stack spills and
   immutable constants. Two source slots may hold the same
   array. A destination aliasing a source, an active reader of
   the destination, a stale generation, a wrong owner or type
   and a short extent are refused before any work. The supported
   caller precondition is Rust's default floating-point
   environment, round to nearest with every exception masked and
   no flush to zero, which the engine already assumes and which
   scoped helpers inherit unchanged
   (`experimental_native/boundary.rs`); with it, `divsd` gives
   IEEE infinities and NaNs for zero divisors, and no admitted
   operation calls out. No claim is made for unmasked or other
   host modes, or for the sticky exception flags.
6. Fuel and state. Charges are the checked engine's, 2n + 1 for
   these loops, at its charged sites. A call takes the parallel
   path only when the remaining fuel covers the whole interval,
   no cancellation is pending and none of the existing
   sequential test seams, injection or cancellation hooks is
   armed. Short fuel excludes parallel execution: an otherwise
   eligible tiled live call then runs sequentially, smaller
   intervals keep staging and refused entries keep the checked
   fallback, and exhaustion happens at the checked engine's
   charged site. Production checks a pending cancellation at
   entry; only the test seam hook forces cancellation, at a
   checkpoint of the selected tile width (ADR 0441 Decision 3).
   A pending cancellation or an armed charge hook takes the path
   it takes today, which may bypass native code. The design note
   states for every cell the loop writes where its final value
   comes from, including the final header flag and dead
   temporaries.
7. Failures. Behavior before admission is unchanged. A helper
   that fails to start is not a failure: its reserved tile runs
   once on another participant. After parallel admission rows
   may already be stored, so a malformed exit, a failed tile
   check and, in unwinding builds, a panic in any participant
   are terminal as in ADR 0445 Decision 7, with the lowest
   failing range first, a panic outside any tile before every
   tile and the admission fuel as checkpoint fuel. On the
   sequential live driver a malformed tile is reported as that
   driver reports it today, at the tile's checkpoint, and below
   65,536 rows the staged driver validates as today.
8. Mechanism. The implementer's, after reading
   `region/write_pair.rs`, `region/write_pair/carried.rs`,
   `region/cache.rs`, `region/commit/writers.rs`,
   `region/commit/staged_tiles.rs`,
   `experimental_native/lower.rs`,
   `experimental_native/audit.rs` and its `axpy.rs`,
   `listing.rs`, `lower/fused_prefix.rs` and
   `lower/writer_prefix.rs`, and ADR 0445's scheduler, chosen in
   a design note before any engine edit. The new route is
   scalar. No new engine value, payload variant, storage layout,
   language rule, ISA flag or dependency. The existing
   multi-core test that expects a subtraction writer to stay
   sequential is updated, and a genuinely ineligible fixture
   takes its place. Fixed-route instruction-count pins that
   change are confirmed in writing as exact pairs before the
   gate is scored.
9. The comparison, frozen by hash in an rnx-bench follower
   before any engine edit, follows ADR 0449 Decision 9 except
   where stated. The roles are the base runner built from
   95b1db74 and the prototype or candidate runner, on the same
   program. Each program allocates its arrays once, `z`
   included, runs the writer once per pass and folds one varying
   row of `z` into a checksum each pass. The forms are AXPY with
   the showdown's kernel inputs, and compound and Horner with
   the ladder's inputs and its while-loop bodies; Horner reads
   one source.
   Scored limits, candidate over base:
   - AXPY on CPUs 0–15 at 10,000,000 and 100,000,000 rows: each
     at most 0.25;
   - compound on CPUs 0–15 at 100,000,000 rows: at most 0.28;
   - AXPY on CPU 4 at 10,000,000 and 100,000,000 rows and
     compound on CPU 4 at 100,000,000 rows: each at most 1.02;
   - Horner at 4,000,000 rows: at most 0.05 on CPU 4 and at most
     0.01 on CPUs 0–15.
   At the inventory's base rates for 100,000,000 rows, 0.25
   allows 0.552 ns per row for AXPY against eight-thread C at
   0.357 and DuckDB's published 0.681, and 0.28 allows 0.662 for
   compound. The CPU 4 limits for AXPY and compound bound a
   slowdown only. Horner's base is the interpreter, whose rate
   the sizing measures; its limits allow a native row at one
   twentieth and one hundredth of it.
   Also frozen:
   - Before the A/A or any comparison run, the frozen scorer
     replays planted cases and the fail-closed plants are
     tested. A fresh A/A of the base runner against itself
     covers all eight scored blocks: each median inside 0.98 to
     1.02, the vote passing against 1.02 for the ratio and its
     reciprocal, and drift at most 0.02. The record stops before
     any engine edit otherwise.
   - Pass counts are sized on the base only, before the freeze,
     and never retuned from candidate data; the follower states
     the wall time that 4k − k passes add for a role at each
     limit, and partitions the blocks into sessions of at most
     45 minutes, counting every launch, preflight and warmup.
   - Expected checksums are frozen for every program against an
     independent evaluation of its formula.
   - A witness, apart from the timed processes and in sessions
     of its own within the same budget, tags the events of the
     writer under test apart from ADR 0449's fill events and
     observes the route of every tile and the participants that
     ran. For each scored form, size and CPU set, the base took
     the staged writer for AXPY and compound and the interpreter
     for Horner, and the candidate ran the live writer over
     every tile, with one participant on CPU 4 and more than one
     on CPUs 0–15. For each original while-loop writer program
     of the showdown's "rnx today" lane, compound, four, Horner
     and limits with both endings and dot with its collect
     ending, and for the AXPY, fused and cumulative-sum kernels,
     at 10,000,000 and 100,000,000 rows on both CPU sets, each
     independent writer loop of the candidate ran live over
     every tile, with one participant on CPU 4 and more than one
     on CPUs 0–15, the fused writer kept its parallel route and
     participants, and the cumulative sum kept its carried live
     route with one participant on either set. The witness runs
     one pass of each form, size and CPU set. Every witness
     checksum equals the frozen expected checksum for its size
     and pass count, and one pass of each program with native
     code off, at 10,000,000 rows and at Horner's 4,000,000,
     gives the frozen expected checksum for its size and pass
     count.
   - Unscored descriptive samples, one reversed pair each: the
     original showdown writer programs above on CPU 4 and on
     CPUs 0–15, at 100,000,000 rows except Horner and limits at
     10,000,000, and AXPY at 65,536 and 1,000,000 rows on both
     CPU sets; the inventory's C reference is reported beside
     them as context.
   - Every timed process runs through ADR 0446's launch wrapper.
     Its timeout and instruction ceiling are frozen for each
     role and form, so that the interpreted base runs of Horner
     and limits, in the A/A and in the samples, fit them, while
     a planted gross fallback to the interpreter is rejected for
     every form expected to run native code; both are tested on
     planted cases before the A/A. The witness, not the ceiling,
     proves the route, coverage and participants. Untimed
     witness and native-off runs have their own, longer frozen
     timeout. A descriptive sample that cannot be taken is
     reported and is never a stop. A session that fails a limit,
     the drift check or the witness is not scored, returns to
     review and is never rerun.

## Controls

1. The A/A, the comparison, the limits, the samples and the
   witness of Decision 9.
2. Exactness against the checked engine with native code off
   and, where a loop is eligible for it, against the sequential
   live run, for one source and two: every operation of the
   grammar, unary minus, copies, invariants as literals and
   entry slots, repeated same-row reads, two source slots
   holding the same array, row locals and both operand orders;
   inputs holding signed zeros, infinities, subnormals, NaNs
   with varied payloads and division by both zeros; lengths 0 to
   9, around every tile boundary, 65,535 to 65,537, both sides
   of the threshold and 1,000,000 through the executor; forced
   participant counts from 1 to the upper bound and beyond the
   number of tiles under a test-only lowered threshold, tight
   room with 1,024-row tiles, a ragged last tile and a
   destination longer than the interval. Stored values under the
   NaN contract, the index, the header flag, every scalar, the
   masks and the remaining fuel are compared.
3. Fuel: every nonnegative budget from 2n − 1 through 2n + 2 and
   representative smaller ones, each giving the checked engine's
   outcome, remaining fuel and stored rows, with short fuel
   excluding parallel execution; the test seam hook forcing
   cancellation at a checkpoint of the selected tile width; a
   pending cancellation and an armed charge hook taking today's
   path.
4. Outside the family, each keeping today's route, outcome and
   listing: a carried value such as a running sum or product; a
   mutable entry read, including one later overwritten or unused
   in the stored value; a read of the destination other than the
   audited AXPY; a third source; a shifted or foreign index; two
   stores; a branch or a call in the body. Refused before any
   work, with today's outcome: a destination aliasing a source,
   an active reader of the destination, a stale generation, a
   wrong type, and swapped and short extents. A newly admitted
   one-source loop whose code fails the new audit keeps the
   interpreter, and a two-source one keeps the staged writer.
5. Failures: thread creation failing for the first, a middle and
   the last helper, whose reserved tile runs once and gives the
   successful result; and, terminal with Decision 7's report, a
   panic in a helper and in the caller and a malformed exit in
   the first, a middle and the last tile, in two tiles at once
   and together with a panic; on the sequential live driver, a
   malformed tile reported at its checkpoint. The embedder limit
   at 1, nested and restored after an error and after unwinding;
   a writer and a reduction sharing the helper budget on several
   threads; a process allowed one CPU creating no thread; a Miri
   run of the scheduling, the split and the join with a stand-in
   for the generated code.
6. The audit of Decision 3, at both stages of the generated
   code, with planted changes each refused: a destination load,
   a load or store at another index or base, a missing bounds
   check, a missing or duplicate store, a bypassed charge, a
   call, a write to a source, an escaping pointer and a changed
   value dependency or operand order; and optimized code that
   shares, sinks or rematerializes values without changing them,
   such as the existing AXPY's sunk multiply and add and a
   division duplicated on disjoint paths, accepted.
7. Every existing writer, tile, fill, carried, reduction, count,
   iterator and embedding control keeps its outcome, except
   routing assertions that Decision 8 updates; the audited AXPY,
   the exact fused and the carried writers keep their native
   code byte for byte; every published prefix capture is
   byte-identical; a `no_std` build passes; and one complete
   final runs on nano.

