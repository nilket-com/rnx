# ADR 0466: Narrow integer columns are read in place as Rune integers

Status: Proposed

Base: published a0dacecb (ADR 0465).

## Problem

1. The roadmap's next step is M1, narrow typed columns: Arrow
   columns of every integer and floating width, with Arrow validity
   bitmaps, on the prepared column. The team vote recorded in 0464's
   Results placed M1 after M0 (0465) and before the legacy VM
   retirement series resumes. All three ballots set one boundary:
   M1 must not extend the column scalar fallback that runs on the
   legacy VM, and M1's plan decides whether narrow types are refused
   at preparation or cross an explicit, tested conversion.
2. What exists, from Codex's read-only early view on a0dacecb
   (`SHA256SUMS` 74f9eef0, `REPORT.md` a35daa46). C is
   `rune/crates/rune/src/execution/column/`.
   - The column core takes only I64, F64 and packed Bool inputs and
     outputs (C `mod.rs:20-50`, C `lease.rs:165-248`). Every plan
     node has one computation type, binary operands must agree, and
     integer literals are I64 (C `plan.rs:94-243`).
   - The script surface rejects any other spelling before
     preparation (`adapters/polars/src/column/script.rs:13-55`), and
     the Polars adapter checks each Series' exact dtype against the
     signature when a prepared kernel is applied
     (`adapters/polars/src/column.rs:58-98`). So no narrow column
     reaches either scalar engine today.
   - Host preparation (`src/column/prepare.rs:69-130`) returns the
     execution engine's scalar path, `Scalar::Core`, only when the
     graph admits the function. Once the ordinary unit builds and its
     entry validates, a graph refusal, a missing function or an
     execution frontend failure falls through to `Scalar::Stock`,
     which runs the legacy VM on every valid row
     (`src/column/scalar.rs:154,202-251`). At run time a refused
     attempt replays once on the stored scalar path; cancellation
     ends the call instead (`src/column.rs:210-341`).
3. So adding a narrow `ColumnType` that the graph refuses would hand
   that column to the legacy VM: the one outcome the vote excluded.
4. The integer widths whose every value is exactly a Rune integer
   (I64) are Int8, Int16, Int32, UInt8, UInt16 and UInt32. UInt64 is
   not: values above `i64::MAX` have no I64 form. Float32 is
   representable in F64, but binary32 arithmetic rounds differently,
   so its contract is a separate decision. A narrow output adds a
   checked conversion with its own error. Kleene logic for nullable
   Bool and a filter feeding a reduction each change semantics, not
   storage (early view sections 3 and 4).

## Decision

1. This record enrolls the six integer widths of Problem 4 as
   inputs, as one family. Each value becomes a Rune integer by exact
   widening, sign extension for Int8, Int16 and Int32 and zero
   extension for UInt8, UInt16 and UInt32. Plans compute with
   today's checked I64 semantics. A narrow column is a storage
   width, not a new computation type: `x * 2 + y` on Int32 inputs
   `i32::MAX` and `-i32::MAX` succeeds, and a UInt32 subtraction
   below zero gives a negative integer. Narrow inputs mix with I64,
   F64 and Bool inputs, and choose among I64, F64 and Bool outputs,
   exactly as I64 inputs do today. Only a narrow output is refused.
2. The legacy VM boundary, the vote's question. Both proposals
   apply, each where it fits:
   - Refusal at preparation. A signature that names a narrow type,
     as any input or as the output, prepares only if the execution
     engine admits its graph. Every other outcome, a graph refusal
     for any reason including memory, a missing function or a
     frontend failure, is a preparation error, before the
     `Scalar::Stock` return, that keeps the refusal reason. A narrow
     output is refused in this record.
   - A tested conversion inside the execution engine. An admitted
     narrow plan binds `Scalar::Core` for its lifetime. Reference
     mode and every replay run that path with the same widening.
   - No narrow arm is added to the legacy VM's argument or return
     conversion. Wide signatures keep today's routes, and a known
     wide graph the core refuses still falls back, as a control.
3. Inputs are read in place. Narrow values and validity are
   borrowed from the Arrow owner and widened per load or per block,
   never into a range-sized copy. Every reader of an input uses the
   same widening: the drivers, the masked and zipper paths, the
   fault recheck and the scalar path. Fast and special drivers stay
   gated on physical storage. A driver accepts a narrow width only
   where the map shows it reads that width and keeps the same fault
   evidence; every other narrow plan takes the generic path. Plans
   whose physical input widths differ never alias: any plan identity
   or cache key includes the physical signature.
4. Answers, with enough memory and matched work. Each narrow case
   is prepared twice from the same function: as given, and as its
   I64 twin, with every narrow input replaced by an I64 input
   holding the same values and the other inputs, masks and chunk
   splits unchanged. The twin is the oracle.
   - Core, whole and through 0465's range caller: equal values,
     validity, valid rows and remaining work on completion, or an
     equal replay reason and, for an arithmetic fault, the same
     absolute row and PC. A failed range keeps 0465's ledger.
   - Host, whole and on equally clipped inputs, in Auto, Portable
     and Reference: equal public values, validity and remaining
     work, or an equal error with its row, cause and location. One
     forced replay per shape, from the original budget, shows one
     attempt and one replay on `Scalar::Core`.
   - An expression that overflows I64 on widened inputs faults at
     the twin's row and PC; a value under a null never faults.

   Byte thresholds are not part of the equality: a narrow plan may
   take a different driver with different scratch. The map pins
   them for each narrow plan.
5. Hosts. The Polars adapter borrows each `PrimitiveArray` of the
   six types directly, with no cast or rechunk, keeping offsets and
   validity. The script surface gains the six spellings behind the
   same preparation rule. Neither rnx nor Rune takes an Arrow crate
   dependency.
6. Measurement, on optiplex. The same expressions run on narrow and
   on I64 columns holding the same values, with 0465's protocol:
   A/A first, paired AB/BA, every point reported. Shapes: checked
   `x * 2 + y` on Int32, Int16 and UInt8 against I64; Q6's predicate
   with an integer quantity, `(d >= 0.05) & (d <= 0.07) & (q < 24)`,
   F64 discount and Int32 quantity against I64 quantity; single and
   fragmented, at 16,384 and 65,536 rows and whole. Each point
   reports ns per row, the driver taken and peak live bytes. Both
   arms carry 0465's untimed driver, answer and no-replay witnesses,
   and the map freezes both arms' data from the same values at
   matching range widths. No speed target applies. If a narrow width
   runs slower than I64 beyond the A/A band, the Results place a
   kernel record.
7. Out of scope, each with its open decision listed in the Results:
   narrow outputs, Float32, UInt64, per-operation narrow arithmetic,
   Kleene logic for nullable Bool, a filter feeding a reduction and
   native code generation for column plans.
8. Identities and gate. The map predicts which identities change
   and the candidate reproduces them independently. The gate passes
   with its ordinary bands. Each per-record W or T difference is
   attributed by phase and function from retained profiles before
   hand-off. Loader work that the gate's relocation phase attributes
   with zero residual is reported, not a stop. Any other executed
   difference on a scored route stops the record. The fixed-route
   recipe does not change.
9. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. Optiplex takes the timing. The
   docs successor runs before publication.
10. The Results place the next record. By the vote, the retirement
    series resumes with HTTP function validation; the Results say
    whether any part of Decision 7 must come first.

## Controls

1. Map. Before any edit, Codex writes, on a0dacecb:
   - the change surface with file and line: leases, graph input
     nodes, drivers, operands, masks, recheck, the scalar path, host
     views and modes, the Polars dtype tables and the script
     spellings;
   - the preparation barrier: every way a narrow signature can reach
     `Scalar::Stock` today or after the change, and the error each
     gets, including empty batches, unused inputs, mixed signatures
     and a narrow output alone;
   - which drivers admit each narrow width and why, and the witness
     that names each timed case's driver;
   - the answer matrix: each width's minimum, maximum, zero, one and
     minus one where defined; mixed widths in one plan; offsets 0 to
     7 for values and validity; tails 0, 1, 7, 8, 63, 64, 65, 1,023,
     1,024 and 1,025; empty and uneven chunks; nulls over poison
     values; overflow on widened inputs with competing PCs; each case
     with its I64 twin and its rows frozen from the twin;
   - the failure matrix, each case with its own pinned outcome: work
     at and one below each threshold; byte limits at and one below
     the preparation and execution minimums of each narrow plan;
     cancellation at entry, during mask building and during
     execution; graph refusal at first preparation, and a bounded
     re-preparation refusal on an admitted handle;
   - the 0465 tools affected: observer pins and anchors, byte
     strides and output sizes;
   - the timing matrix and its A/A protocol;
   - the predicted identity changes, the naming delta, the Miri pins
     and any test count change in
     `rune/tools/xtask/manifests/native.json`.

   Both reviewers accept it, and the Results cite its hash.
2. Answers. Every case of the answer matrix gives the map's result
   under Decision 4, whole and through ranges, in each interface and
   host mode it names.
3. VM boundary. Every narrow case the core refuses, and every narrow
   output, fails at preparation with its reason, from Rust and from
   a script. A witness at the column scalar path's legacy branch
   (`src/column/scalar.rs:148-155,202-251`), in the joined worker,
   counts zero constructions and zero calls across every narrow
   test, empty and all-null batches included, through both `apply`
   and `apply_reusing`. Every admitted narrow handle holds
   `Scalar::Core`. The same witness counts the wide fallback
   control's construction and calls.
4. Failure. Every case of the failure matrix runs and gives its own
   pinned outcome. Cancellation ends the call without a replay. A
   bounded re-preparation refusal on an admitted narrow handle
   replays on `Scalar::Core`. No case publishes a partial result,
   debits work twice or reaches the legacy VM.
5. No copy. The observer, made width-aware, finds every narrow read
   at its owner's address and stride. A range's peak live bytes hold
   no range-sized widened input, and a planted widened copy trips the
   check.
6. Measurement. Decision 6 on optiplex, with the A/A bound and every
   point reported.
7. Scope. Product changes stay within the map's change surface. The
   51 core examples keep their engine, stdout and exit in both native
   requests. The corpus passes its 118 programs in each mode. The
   defined dynamic symbols of the engine image and the installed
   client equal a0dacecb's, or the map predicts each change.
8. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision a0dacecb`.
9. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
