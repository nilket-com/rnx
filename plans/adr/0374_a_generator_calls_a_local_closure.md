# ADR 0374: A generator calls a local closure

Status: Proposed

Base: published 1a9aa097 (ADR 0373).

## Problem

1. Fourteen cases still run only on the old engine: closures.rn,
   l1-00280 to l1-00290, and streams.rn, l1-00414 to l1-00416.
   Each stream in streams.rn reaches its next yield or
   completion without waiting for anything external, so a later
   record can admit them the way ADR 0373 admitted ready calls.
2. One stream, in l1-00415, calls a local closure `give` that
   captures `n`, before and after its yields. The new engine's
   generator check refuses any indirect call from a generator
   step, independently of async. A measurement on the 0373
   build, which turned the producers into synchronous
   generators, removed the stream awaits and stood in an ordered
   choice for `select`, still routed all three entries to the
   old engine as Yield; replacing only the three calls to `give`
   with its body admitted all six runs. This is a separate
   blocker and comes first.

## Decision

1. A generator step may call a local synchronous closure that
   the compiler proves is defined in the same body, is never
   reassigned and cannot reach the generator itself, before or
   after a `yield`. The closure's captures keep their values
   across each suspension, under ADR 0368's ownership rules, and
   are released exactly once on every exit.
2. A call to an unknown target, a closure that can re-enter the
   generator, a closure that escapes or is reassigned, and every
   other indirect call from a generator step keep a located
   compile-time refusal no weaker than on 1a9aa097, before any
   effect. The existing limits and escape checks are unchanged.
3. No new opcode, payload or driver change, and no protected
   selector change is expected. If one is needed, the record
   stops and returns with that boundary first.
4. No census case is expected to move, because each remaining
   entry compiles a whole async module that still contains other
   unsupported forms; a standalone public CLI witness shows the
   new behavior. Any route change is reported before signing.
5. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests cover a generator that calls a local closure capturing
   a value before its first `yield`, between yields and after
   its last; a captured value that the closure reads after
   several suspensions; and release of the captures on
   completion, abandonment, error, hard fuel exhaustion,
   cancellation and a dropped slice, on complete and sliced
   execution in both native modes, with the store empty
   afterwards.
2. A call to an unknown target and to a closure that can
   re-enter the generator each refuse at compile time with a
   located message no weaker than on 1a9aa097, and an effect
   before the refusal prints once on forced and automatic
   routes.
3. A standalone CLI witness, a generator yielding three values
   through a capturing local closure, runs on the new engine in
   both native modes with stock's output and exit. All 118
   public file entries keep their routes and stock's streams and
   exits. Cross passes.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
