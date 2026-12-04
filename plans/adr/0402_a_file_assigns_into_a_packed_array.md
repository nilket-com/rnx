# ADR 0402: A file assigns into a packed array

Status: Proposed

Base: published 7bd2d9dc (ADR 0401).

## Problem

1. A packed array, `std::num::Array`, can be read by index but
   not written. On 7bd2d9dc a file that assigns `y[j] = v` into
   a packed array falls back from the execution core with
   Variable and then fails at the first store it reaches, in
   both native settings and under forced legacy: the Array
   module registers INDEX_GET and no INDEX_SET, and ordinary Set
   in both checked execution loops goes through `dynamic_set`,
   which handles vectors and keyed assignment and has no packed
   store (Codex's evidence of seq 40926 and 41004).
2. The SIMD crumble comparison of ADR 0401 found the
   array-writing kernels the largest gap of the primitive group:
   AXPY over a packed source and an ordinary vector destination
   took 57.6 ns per element at 1M elements, against 0.490 for
   numpy, and its update loop runs interpreted. An AXPY whose
   destination is packed cannot be written at all. Native packed
   stores need a defined write contract first: which stores are
   visible after an error or a fuel stop, to which aliases, and
   in what order.

## Decision

1. Plain indexed assignment `y[j] = rhs` is admitted for an
   existing, proven file-local `std::num::Array` and its proven
   local aliases in the default std context, for all three
   element kinds (i64, f64 and bool) through one buffer
   operation. The legacy Array INDEX_SET protocol gives the same
   plain assignment to arrays reached dynamically, including
   files that fall back for unrelated reasons. The core keeps
   the existing Array confinement across function arguments,
   returns, aggregate storage and sessions. Compound indexed
   assignment gains no new core admission in this record.
2. Rune's indexed-assignment evaluation semantics are kept,
   including single evaluation and the existing deferred
   addresses of bare locals; an effectful right-hand side can
   rebind a bare index local before the store reads it. The
   operands are evaluated under the normal assignment rules, and
   then the index conversion, the bounds and the exact element
   kind are checked before that element changes. The index uses
   the current signed and unsigned index-to-usize conversion: a
   negative or unrepresentable index fails conversion, an
   in-range index at or beyond the length reports the index and
   the length, and a wrong right-hand-side type reports the
   expected and actual types at the assignment site. For
   simultaneous errors the precedence is conversion, then
   bounds, then element type, after the ordinary operand and
   access checks. Assignment yields unit. A packed f64 keeps the
   stored bits; a Boolean write touches exactly one logical bit,
   including clearing a set bit. Length, capacity, kind and the
   Boolean tail padding do not change.
3. The store goes into the existing owner under its normal
   exclusive access checks. Aliases observe each completed store
   as soon as it happens, and a later read through any alias,
   including a shifted source and destination overlap in the
   same loop, sees it. Packing and `to_vec` still produce
   independent copies. A successful store allocates nothing,
   charges nothing, retains no scalar and creates no replacement
   owner or copy.
4. Each reached store commits once. The completed stores stay
   visible on the first right-hand-side, index, value or access
   error, on budget exhaustion and on cancellation; the failed
   store and later stores change nothing. Other right-hand-side
   effects follow ordinary evaluation. Repeated or nonmonotonic
   indices follow execution order, so the visible prefix is the
   completed operations. A loop that is not entered performs no
   store and no store validation. A store into an empty array
   errors without modifying it. Fuel is not compared across
   engines: in the core, the exact store boundary, location and
   remaining fuel are compared between the checked modes and
   sliced execution, and the forced-legacy fixture asserts its
   own completed-store boundary.
5. Native packed stores, SIMD stores and any write ABI are later
   records. The native packed projections and their input ABI do
   not change, and an update loop with a packed destination runs
   interpreted. Read-only native admissions, such as the packed
   dot, keep entering.
6. No new engine value, payload variant, storage layout, entry,
   memory permission or dependency, and no new operation visible
   to scripts. The store may lower to an internal
   interpreter-only operation or certified call, kept out of
   native projections and inline summaries. No pinned function
   is expected to change; if one must, the exact pair is
   confirmed in writing before the gate is scored. Every
   fixed-route row keeps its ordinary bands, with no performance
   allowance. One candidate, one scored gate.
7. The comparison: an AXPY probe is frozen by hash before any
   engine edit. It keeps the ADR 0401 mixed row (packed source,
   ordinary vector destination) as the baseline and adds an
   otherwise identical source with both operands packed, with
   the same inputs, initialization, pass-count method and final
   observation, measured with native code on and off. Measure
   both the mixed and packed-destination sources on the
   candidate runner under the same conditions. The 0401 Strix
   figure is historical context for that matched pair. The full
   final output is checked separately against C or the frozen
   exact values. The report states the route of the update loop
   and of the timed checksum. The packed-destination source has
   no base timing, because it refuses on the base. This record
   makes the program expressible and sets no throughput target;
   a different slope may reflect checked packed loads and stores
   or the final reduction. The published rnx-bench row stays as
   it is, and the new measurement is labeled separately.

## Controls

1. The root file harness, with native code requested on and off
   and under forced legacy, asserts route, full output, and
   error class, fields and location for: an ordinary vector
   regression; an unrelated fallback case; an escape and a
   compound assignment that pin the core admission; computed
   signed and unsigned indices; negative, non-integer, length
   and far indices; a wrong element kind; a bad index together
   with a wrong right-hand-side type; and an effectful
   right-hand side that changes the index local or fails. The
   stale packed-assignment refusal in `tests/packed_array.rs`
   and the earlier admission pins are updated explicitly. Other
   receiver types keep their behavior.
2. Alias and storage: same-index AXPY with `x == y`; the shifted
   overlap that yields `[1, 3, 9, 27]`; distinct source and
   destination; source and unpacked vector independence; exact
   i64, f64 and bool values, including signed zero and the
   existing two-rounding witness; Boolean set and clear at
   lengths 7, 8 and 9 with neighbors and tail padding preserved;
   unchanged charge and capacity; refusal during an active
   access; and the last-owner refund. A small full-output AXPY
   oracle against C or frozen exact values.
3. Prefix and fuel: an owner and an alias retained in the engine
   fixture across an invocation failure. Work fuel swept from
   zero through successful completion for a short loop derived
   from a file entry, covering the first and a later
   right-hand-side, index and value fault. Each boundary asserts
   the contents, the next or failed instruction or source span,
   the fuel and the release, including immediately before and
   after the charged store and a sliced pause and resume across
   it. Cancel the sliced invocation at pauses immediately before
   and immediately after a store and assert the exact prefix
   through the retained alias. Include a non-entered loop with a
   would-fail store in its body and a reached store into an
   empty array. A CLI-visible prefix control for fallback and
   legacy at that engine's work limits. Zero native entries for
   the update loop with native code requested, and the packed
   dot still entering natively.
4. The fixed-route per-record and cumulative gates, with no
   performance allowance.
5. The comparison of Decision 7, in the Results.
6. One complete final.
