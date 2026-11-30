# ADR 0373: A select drives ready held calls

Status: Proposed

Base: published c962006f (ADR 0372).

## Problem

1. select.rn, l1-00412 and l1-00413, is the smallest async
   module that still runs only on the old engine. Each entry
   holds two calls to named async functions and selects over
   them in a loop. Stock delivers each result once, keeps the
   losing future for the next select, skips completed futures,
   and when every future has completed gives unit without a
   default arm, or the default arm's value with one. l1-00412
   sums 42 and 43 and then breaks, two iterations totalling 85;
   l1-00413 adds a default of 10 twice more, four iterations
   totalling 105. Both print nothing and exit 0.
2. Since ADR 0372 a file can hold such a call and await it once.
   A select needs more: each held future must keep its identity
   across repeated selects, remember whether it has completed,
   and stay alive when it loses.
3. A general select over futures that can be pending, for
   example on a host wait inside the body, would need a pollable
   host operation, a parked child continuation beside its
   siblings on one store and budget, and a driver that
   understands wakeups. That is several new interfaces and a
   later record. Both producers in select.rn return their
   argument without suspending.

## Decision

1. A `select` whose operands are distinct held calls under ADR
   0372, each to a named script async function whose body the
   compiler proves completes on its first poll, runs on the new
   engine. The first proof admits a body that returns a
   parameter or a literal, with or without an explicit `return`,
   and nothing else; the absence of an `await` alone does not
   prove it.
2. Each held binding keeps its identity and a completed state
   across repeated selects. A selected binding is driven through
   the existing certified script call, delivers its value to its
   own arm and releases its saved arguments; a losing binding
   stays alive and keeps its arguments; a completed binding is
   skipped. When every operand has completed, the select gives
   unit, or evaluates its default arm each time it is reached.
   No tie order is promised, and no producer runs eagerly.
3. An unselected or never-selected binding is released exactly
   once on scope end, return, error, cancellation and a dropped
   slice, without running its body.
4. A producer outside the proof, including one that can await a
   host operation; duplicate or aliased operands; mixing a held
   binding's `select` with its direct `await`; and every escape
   keep a located compile-time refusal no weaker than on
   c962006f, before any effect.
5. No new opcode, general future value or driver change, and no
   protected selector change is expected. If a pending
   continuation, a pollable host operation or a driver change is
   needed, the record stops and returns with that boundary
   first.
6. l1-00412 and l1-00413 are expected to move to the new engine
   with stock's output and exit, and their gap-hunt dispositions
   change to match; any other change of route is reported before
   signing.
7. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests cover repeated selects at different sites and in
   different arm orders, a losing binding surviving to win
   later, exhaustion with and without a default, early exit and
   drop of unselected bindings without running their bodies, and
   the shared budget, on complete and sliced execution in both
   native modes, with the store empty afterwards.
2. A producer that awaits an enrolled host operation, placed as
   the first arm beside a ready second arm with and without a
   default, refuses at compile time before any effect; so do
   duplicate and aliased operands, a held binding both selected
   and awaited, and an escape. An effect before the refusal
   prints once on forced and automatic routes.
3. l1-00412 and l1-00413 run through the public CLI in both
   native modes with stock's empty output and exit 0; all 118
   public file entries otherwise keep their routes. Cross
   passes.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
