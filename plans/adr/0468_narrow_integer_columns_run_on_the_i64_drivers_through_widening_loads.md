# ADR 0468: Narrow integer columns run on the I64 drivers through widening loads

Status: Proposed

Base: published 92afb7f7 (ADR 0467).

## Problem

1. 0466 made Int8, Int16, Int32, UInt8, UInt16 and UInt32 column
   inputs, read in place and widened exactly to checked I64. Its
   answers equal each case's I64 twin byte for byte, but all 24 timed
   narrow arms were slower than their twins, 6.5 to 27 times, and
   0466's Results placed this kernel record next. The user confirmed
   the order on 2026-12-18: this record, then a Python interface is
   scoped, then the legacy VM retirement series resumes.
2. Why narrow is slow. C is `rune/crates/rune/src/execution/column/`.
   - Preparation turns off every specialized path for a plan with
     any narrow input: the fast shapes (C `plan.rs:387`), the
     boolean plan and the special whole-plan drivers
     (C `plan.rs:402-406`). The flat AVX2 path and the masked F64
     path admit only fast shapes (C `flat.rs:37-51`,
     C `masked_float.rs:5-16`), so they are off too.
   - The generic block path reads a narrow operand one row at a time
     through `ColumnSlice::integer`, which matches on the width for
     every load (C `operands.rs:5-23`, C `lease.rs:208`), and a
     narrow operand skips the paired AVX2 operations
     (C `operands.rs:353-358`).
   - In 0466's timing, the I64 checked arm ran `run_flat` or the fast
     zipper and the I64 Q6 arm the predicate driver; every narrow arm
     ran the scalar generic zipper, at about 5.0 ns per row for
     checked rows at any width and 13.5 for Q6.
3. 0466 Decision 3 already allows widening per load or per block,
   never into a range-sized copy, and requires every reader of an
   input to widen the same way. A driver may accept a narrow width
   only where it reads that width and keeps the same fault evidence.

## Decision

1. Narrow plans take the drivers of their I64 twins. Preparation
   selects the fast shape, the boolean plan and the special drivers
   from the plan's computation types, as for I64, and each driver
   reads a narrow input through a widening load: per element in the
   driver, or per block into scratch bounded by the block size. The
   map chooses, driver by driver, from reading the code. No reader
   widens a range-sized copy. A driver that cannot keep a narrow
   width's answers and fault evidence stays off for that width, and
   the map says why.
2. Answers do not change. Every narrow call gives the answers 0466
   froze, whole and through ranges, in the core and in the host in
   Auto, Portable and Reference. The oracle is 0466's map
   (`SHA256SUMS` cee55a72), rerun on the candidate and compared byte
   for byte against its canonical answer bytes (zero null payload and
   padding, canonical NaNs) and its error fields:
   - core values, validity, valid rows and remaining work, or the
     same replay reason; a core fault keeps its absolute row and PC;
   - host values, validity and remaining work, or the same error with
     its call-local row, cause, source location and remaining work;
     the range origin is added exactly once for comparison;
   - Reference runs the core directly, with no attempt or replay;
     replay reasons are compared where they apply.

   Routing, the execution path, plan debug dumps and byte caps are
   not part of the equality; the map pins each narrow plan's
   preparation and execution minimums again. A case the map adds,
   which 0466 froze no row for, is compared with its I64 twin on
   92afb7f7 under the same rules.
3. Fault evidence. Where a driver detects a fault optimistically and
   rescans, the rescan reads the narrow input with the same
   widening, so the first faulting row and PC equal the twin's. A
   value under a null never faults.
4. No copy, and scratch within the byte limit. 0466's observer and
   scaling check stay: every narrow read is at its owner's address
   and stride, or within a bounded block scratch the map names, and a
   range's peak live bytes hold no range-sized widened input. A
   planted range-sized copy still trips the check. All widening
   scratch live at once is bounded by input count and the block
   size. Added heap scratch is charged to the byte limit before
   execution, on the fresh and the reuse paths; tests run each
   narrow plan at its cap and one below, and the I64-only thresholds
   stay. Any fixed stack storage is documented separately.
5. Measurement, on optiplex, with the host settings of 0466's timing
   recorded beside the samples. The 24 points of 0466 run again with
   its protocol and frozen data: A/A first, paired AB/BA, every point
   reported with ns per row, the driver taken and peak live bytes.
   Both arms carry the untimed driver, answer and no-replay witnesses,
   per call, including the mixed zipper, fast and `run_flat` calls of
   split points; the returned path alone does not name the driver. The
   goal is that every narrow arm takes its twin's driver family and
   that, at each point, the unrounded median of the 12 paired
   narrow-to-I64 interval ratios on the candidate is at most 1.5. Each
   arm's median ns per row is reported beside 0466's. The A/A and B/B
   bands stay descriptive, with no filtering or retries. A driver
   family mismatch or a ratio above 1.5 is attributed from profiles,
   and the team decides before the record continues.
6. Out of scope, as 0466 Decision 7 left them: narrow outputs,
   Float32, UInt64, per-operation narrow arithmetic, Kleene logic for
   nullable Bool, a filter feeding a reduction and native code
   generation for column plans. No change reaches the legacy VM or
   its column scalar path.
7. Identities and gate. The map predicts which identities change,
   and the candidate reproduces them independently. The gate passes
   its committed rules, including `base_per_mille_v1`, and the
   Results disclose every row with `ordinary_pass_all=false`. Each
   per-record W or T difference is attributed by phase and function
   from retained profiles before hand-off. Loader work that the
   relocation phase or matched dispatch profiles attribute with zero
   residual is reported, not a stop. A native setup difference from
   a moved inlining boundary is reported, not a stop, when all four
   conditions of 0466's exception (seq 53808) hold: execution W and
   T deltas are zero at both sizes, with growth deltas zero and the
   native-off inner counts unchanged; the gate passes its committed
   rules; the function attribution reconciles with zero residual;
   and the call counts of the operations involved match by caller.
   Any other executed difference on a scored route stops the record.
   The fixed-route recipe does not change.
8. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. Optiplex takes the timing. The
   docs successor runs before publication.
9. The Results place the next record. By the user's order, a Python
   interface is scoped next, in a repository of its own, and the
   retirement series resumes after it.

## Controls

1. Map. Before any edit, Codex writes, on 92afb7f7:
   - the change surface with file and line;
   - each driver and path: whether it admits each narrow width, how
     it widens, the scratch it adds, and how its fault rescan reads
     the input; the witness that names each timed point's driver;
   - the answer and failure matrices of 0466's map, with any case
     added for a driver that now admits a width, and the byte
     thresholds pinned again;
   - the 0465 and 0466 tools affected: observer pins, anchors and
     byte strides;
   - the timing matrix, the predicted driver of every point, and
     0466's samples it compares against;
   - the predicted identity changes, the naming delta, the Miri pins
     and any test count change in
     `rune/tools/xtask/manifests/native.json`.

   Both reviewers accept it, and the Results cite its hash.
2. Answers. Every case gives 0466's frozen answer under Decision 2,
   whole and through ranges, in each interface and host mode. Each
   added case gives its I64 twin's answer on 92afb7f7.
3. Drivers. Every timed narrow arm runs the driver the map predicts,
   by its witness. Every case where a driver now admits a narrow
   width faults, if it faults, at the twin's row and PC.
4. No copy. Decision 4, with the planted copy tripping the check and
   each narrow plan's byte limit tested at its cap and one below.
5. Measurement. Decision 5 on optiplex, with the A/A bound and every
   point reported.
6. Scope. Product changes stay within the map's change surface. The
   VM boundary of 0466's Control 3 still holds: no narrow case
   reaches the legacy VM. The 51 core examples keep their engine,
   stdout and exit in both native requests. The corpus passes its
   118 programs in each mode. The defined dynamic symbols of the
   engine image and the installed client equal 92afb7f7's, or the
   map predicts each change.
7. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 92afb7f7`.
8. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
