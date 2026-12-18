# ADR 0465: Borrowed Arrow morsels run on a prepared column without a copy

Status: Proposed

Base: published 8920e1ad (ADR 0464).

## Problem

1. The roadmap's next step is M0, zero-copy Arrow morsels: a
   database executor runs one prepared column plan over successive
   row ranges ("morsels") of Arrow-chunked columns without copying
   them. The team vote recorded in 0464's Results placed M0 right
   after 0464. The roadmap gives M0 no new engine feature. The
   database side's own M0 work, its dependency bump and its
   comparison against its Arrow compute expressions on TPC-H Q1 and
   Q6, lives in that repository and is not part of this record.
2. What exists, from Codex's read-only early view on 8920e1ad
   (`SHA256SUMS` 8fd91184, `REPORT.md` e50d62df). C is
   `rune/crates/rune/src/execution/column/`.
   - `PreparedColumn` (C `mod.rs:57-137`) is an immutable plan bound
     to a compiled function, over I64, F64 and packed Bool with one
     to three inputs. Its byte limit is fixed when it is prepared
     (C `mod.rs:100-113`).
   - Inputs are borrowed: a `Column` is a list of `ColumnChunk`s,
     each a typed slice with an optional `BitSlice` validity at any
     bit offset (C `lease.rs:5-248`), built by checked constructors.
   - `PreparedColumn::execute(&self, …)` (C `run.rs:173-186`) runs
     one call: it intersects the masks, reserves exact work,
     allocates the output and validity for the call's rows and
     returns one owned `ColumnResult`, with the remaining work, or a
     `Replay` with its reason and, only for an arithmetic fault, the
     first fault's row and PC (C `run.rs:76-97`). A replay carries
     no output and no remainder.
   - The Polars adapter (`adapters/polars/src/column.rs:58-219`)
     already borrows every chunk's values and validity and moves the
     computed buffers into Arrow.
3. So a caller holding Arrow owners can already run a morsel: clip
   each input's values and validity at the owner to the range, build
   borrowed chunks, call `execute` with a byte limit fixed at
   preparation, which applies to each call, carry `remaining_work`
   into the next range, stop on a replay and add the range's start
   to a fault's row. Nothing
   proves that this path copies no payload, that its answers equal
   the whole call's at every layout, that one plan serves concurrent
   ranges, or what it costs per row. A database built on it would
   rest on an untested assumption.
4. Three boundaries differ: a physical Arrow chunk, the engine's
   internal block of at most 1,024 rows, and a caller's range. One
   range may span many blocks and cross chunk ends at different rows
   in each input.

## Decision

1. No product change. The supported way to run morsels is the
   existing API used as Problem 3 describes. This record proves it,
   pins it with tests and measures it. A checked range entry in the
   core, which would add a per-call byte allowance that tightens the
   plan's limit and slicing of an already built `Column`, is placed
   only if the database side needs one.
2. The tests drive real Arrow owners through the Polars adapter's
   `polars-arrow` with a per-range caller written as a test helper,
   not a product API. One plan is shared across threads for
   concurrent ranges, each worker with its own disjoint share of the
   work allowance. The helper clips chunks and bitmaps at the
   owner with checked arithmetic and refuses an overrun even when it
   fits in a bitmap's padding.
3. Answers. For every logical row, a range's value and validity equal
   the existing whole call's on the same inputs: exact integers and
   Bool, zero payload and padding at nulls, F64 bits for non-NaN
   values (signed zero included) and NaN classification.
   - A successful tiling gives the whole call's answers and debits
     the same total work. Concurrent ranges debit the sum of their
     actual debits.
   - With enough work and memory and no cancellation, ranges run in
     ascending order stop at the whole call's first arithmetic fault,
     at the same absolute row and PC.
   - A failed range publishes nothing and debits nothing, and the
     earlier successful ranges stay committed. Refusals are pinned
     separately and need not match the whole call's: with work for
     the first range only and an overflow in it, the whole call
     refuses for work before running, while the ranges fault.
4. No copy, proven three ways:
   - Owner identity: at the core's first read of each nonempty
     borrowed source span, before mask intersection or word
     extraction, the address and offset equal the owner's span,
     values and validity separately, Bool included; a bitmap is
     compared by absolute bit position. A skipped span is checked
     through its descriptor at entry. The result's buffers keep their
     identity through the handoff to Arrow. Bounded block scratch,
     the initialized output and its derived mask are allowed.
     Materializing an input payload or joining results is not.
   - Scaling: peak live bytes are measured above the resident owners
     and plan. At a fixed range length and the same touched layout,
     masks and descriptor count, they stay constant as the parent
     column grows, under a frozen bound that a full extra copy of
     one input exceeds. At a fixed total, range size and chunk count
     vary to separate descriptor growth from payload growth. Each
     range's result is drained and dropped before the next runs.
   - Planted copies: a numeric clone, a bitmap repack and a
     concatenation after computation each trip at least one of
     these witnesses.

   A witness that needs a hook in the core compiles only into test or
   measurement builds, changes no product behavior, and the map
   predicts its identity consequences. Allocation counts come from a
   counting build or a separate pass, since the process exposes only
   live and peak bytes (`src/lib.rs:58-65`), and no witness runs
   inside a timed interval.
5. Measurement, on optiplex. Per-range calls are timed against one
   whole call on the same owners. Both intervals include clipping,
   descriptors, `execute` and the transfer of the result to its
   Arrow owner, and each range's result is drained before the next.
   Shapes, as admitted today: TPC-H Q1 pricing
   `p * (1.0 - d) * (1.0 + t)` and Q6's `p * d` on F64, Q6's
   predicate spelled `(d >= 0.05) & (d <= 0.07) & (q < 24.0)` (the
   short-circuit `&&` is not admitted), checked I64 `x * 2 + y`, F64
   `x + y` flat and with offsets and masks, and Bool `!x`. Ranges of
   1,024, 16,384 and 65,536 rows plus a short last range at a fixed
   total, single-chunk and fragmented inputs separately. A paired
   A/A run sets the noise bound first. Every point reports ns per
   row, calls, allocations, bytes allocated, peak live bytes and the
   executed path. Timed cases must be admitted, take the intended
   driver, shown by a witness the map names since `ColumnResult`'s
   path alone does not tell drivers apart, answer correctly and not
   replay. The record sets no speed
   target; the numbers anchor M1's.
6. Out of scope: a range entry, expression admission, types or widths
   beyond today, a scheduler, a public Polars method, a
   foreign-pointer ABI and output reuse.
7. Identities and gate. The map predicts which identities change, if
   any, and the candidate reproduces them independently. The gate
   passes with its ordinary bands. Each per-record difference in W
   or T is attributed by phase and function from retained profiles
   before hand-off. Loader work that the gate's relocation phase
   attributes with zero residual is reported, not a stop. Any other
   executed difference on a scored route stops the record. The
   fixed-route recipe does not change.
8. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. Optiplex takes the timing. The
   docs successor runs before publication.
9. The Results place the next record and state the morsel recipe the
   database side can rely on.

## Controls

1. Map. Before any edit, Codex writes, on 8920e1ad:
   - for each measured shape, whether the plan admits it today and
     which driver it takes, single-chunk and fragmented, with and
     without masks;
   - whether `PreparedColumn` is `Send` and `Sync`, from the type;
   - the layout and answer matrix: offsets 0 to 7 for values and
     masks independently, all-null, explicit all-valid and absent
     masks, nulls masking an overflow, poison values in null lanes,
     empty and uneven chunks, tails 0, 1, 7, 8, 63, 64, 65, 1,023,
     1,024 and 1,025 and range width plus and minus one, with each
     row's expected result frozen from the existing whole call;
   - the failure matrix of Control 4 with each expected outcome and
     the phase that decides each byte threshold;
   - the witnesses and planted copies of Decision 4, any hook they
     need with its off-by-default feature wiring, the frozen peak
     bound and how allocations are counted;
   - the timing matrix, its A/A protocol and the witness that names
     each timed case's driver;
   - the predicted identity changes, the naming delta, the Miri pins
     and any test count change in
     `rune/tools/xtask/manifests/native.json`.

   Both reviewers accept it, and the Results cite its hash.
2. Answers. Every case of the layout matrix gives the map's result
   per range, through ranges that tile the column and through
   concurrent ranges on one shared plan, with the work and fault
   rules of Decision 3.
3. No copy. The witnesses of Decision 4 pass, and each planted copy
   trips at least one of them.
4. Failure. Each case gives the map's outcome: range overrun; too
   little work at each range; two faults on either side of a range
   boundary; cancellation during mask building and during execution;
   and byte limits at and one byte below the minimum feasible
   preparation and execution thresholds, each with a separately
   prepared plan. The map names the phase that decides each
   threshold, including boundaries `execute` cannot reach. No case
   publishes a partial result, reports a stale success, debits work
   twice or runs the scalar fallback.
5. Measurement. Decision 5 on optiplex, with the A/A bound and every
   point reported.
6. Scope. No product line changes, except a witness hook under
   Decision 4. Every other changed line is in a test, a test helper,
   a fixture, a measurement tool or test counts. The 51 core examples
   keep their engine, stdout and exit in both native requests. The
   corpus passes its 118 programs in each mode. The defined dynamic
   symbols of the engine image and the installed client equal
   8920e1ad's.
7. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 8920e1ad`.
8. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
