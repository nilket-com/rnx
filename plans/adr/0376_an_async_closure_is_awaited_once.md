# ADR 0376: An async closure is awaited once

Status: Proposed

Base: published b66b1887 (fix: wait for stage readiness in
recovery tests), on ADR 0375.

## Problem

1. closures.rn, l1-00280 to l1-00290, is the last public file
   that runs only on the old engine. Every entry falls back with
   the same first refusal, CallClosure at closures.rn 145:19,
   because the file contains async closures. The eight
   synchronous entries, l1-00280 to l1-00287, already run on the
   new engine when the file holds no async closure.
2. Three independent async shapes block the file. l1-00289 calls
   a capture-free `async || { 11 }` immediately, binds the
   result to a local and awaits it once. l1-00288 passes a
   capturing async closure to a named async function, which
   awaits `cb(1)`. l1-00290 holds a capturing async closure in a
   stream and awaits it between yields. None of them needs a
   pending continuation, a pollable host operation or a driver
   change.
3. ADR 0372 holds a named async call in a local and awaits it
   once, with its arguments evaluated at the call and its body
   run at the await. A capture-free async closure literal has
   the same shape, but its compiled function carries the async
   convention and must not become a value callable as an
   ordinary function.

## Decision

1. A capture-free async closure literal that is called
   immediately, with its result bound by `let` to a proven local
   and awaited exactly once, runs on the new engine when the
   compiler proves that its body completes without a real
   suspension. Its arguments are evaluated at the call and its
   body runs only at the await, under the existing script call,
   frame, fuel and unwinding rules, as for ADR 0372's held
   calls.
2. The closure's function keeps its async convention: it is
   reachable only through this proven call and await, and never
   as an ordinary function value, a callback or a capture.
3. Held values are released exactly once on completion, an
   unawaited drop, error, hard fuel exhaustion, cancellation and
   a dropped slice; no effect is replayed and no fuel restored.
4. A body not proved ready, a second or escaping await, an
   unawaited result that escapes, a capturing async closure, an
   async closure that is not called immediately, and every other
   async closure form keep a located compile-time refusal no
   weaker than on b77fdfdf, before any effect.
5. No new opcode, general future value or driver change, and no
   protected selector change is expected. If a pending
   continuation, a pollable host operation or a driver change is
   needed, the record stops and returns with that boundary
   first.
6. No public entry is expected to change route: closures.rn
   still contains the two other async shapes, so all eleven
   entries keep their route and first refusal. Any route change
   is reported before signing.
7. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests cover l1-00289's shape run alone, with stock's result;
   arguments evaluated at the call and a body effect that runs
   only at the await; an unawaited result whose body never runs;
   and release on every exit of Decision 3, on complete and
   sliced execution in both native modes, with the store empty
   afterwards.
2. A body that awaits an enrolled host operation, a second
   await, an escaping result, a capturing async closure, an
   async closure stored before calling, and an async closure
   passed as an argument each refuse at compile time with a
   located message no weaker than on b77fdfdf, and an effect
   before the refusal prints once on forced and automatic
   routes.
3. All 118 public file entries keep their routes, outputs, exits
   and first refusals through the public CLI in both native
   modes. Cross passes.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
