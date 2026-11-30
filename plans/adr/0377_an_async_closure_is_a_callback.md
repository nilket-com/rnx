# ADR 0377: An async closure is a callback

Status: Proposed

Base: published 2f00b640 (ADR 0376).

## Problem

1. closures.rn, l1-00280 to l1-00290, is still the last public
   file that runs only on the old engine. ADR 0376 ran the
   immediately called capture-free async closure of l1-00289,
   but the file still falls back with CallClosure at closures.rn
   145:19, the async closure of l1-00288.
2. l1-00288 passes the capturing closure `async |n| n + value`
   to a file-local async function `foo(cb)`, whose only use of
   `cb` is `cb(1).await`, and awaits `foo(...)` directly. The
   closure value crosses one call boundary, carries its capture,
   and is called and awaited inside the callee.
3. The new engine already passes capturing synchronous closures
   as callbacks, l1-00280, and ADR 0376 keeps an async closure's
   function private to a proven call and await. Neither lets an
   async closure value reach a parameter.
4. Once l1-00288 runs, the file's only remaining blocker is
   l1-00290's stream, which ADR 0378 is to take.

## Decision

1. An async closure literal, capturing or not, passed directly
   as an argument to a file-local async function runs on the new
   engine when the compiler proves three things for every call
   that reaches that function: the corresponding parameter is
   used only as the callee of calls whose results are awaited at
   once; the closure value cannot escape the callee or the call;
   and the closure body completes without a real suspension.
   Captures are taken at the literal, the callback's arguments
   at its call, and its body runs at that await, under the
   existing script call, frame, fuel and unwinding rules.
2. The closure value stays confined to the proven call: it never
   reaches a store, return, aggregate, capture, a further call,
   a session, the public heap view or the host, and the callee
   cannot be entered from the host with a value the proof did
   not cover.
3. The closure value, its captures and every held value are
   released exactly once on completion, error, hard fuel
   exhaustion, cancellation and a dropped slice; no effect is
   replayed and no fuel restored.
4. A body not proved ready, a parameter used other than as an
   immediately awaited callee, an async closure stored before it
   is passed, passed to a host or synchronous function, or
   passed through a further call, and every other async closure
   form keep a located compile-time refusal no weaker than on
   2f00b640, before any effect. ADR 0376's held call keeps its
   behavior.
5. No new opcode, general future value or driver change, and no
   protected selector change is expected. If a pending
   continuation, a pollable host operation or a driver change is
   needed, the record stops and returns with that boundary
   first.
6. No public entry is expected to change route, because
   closures.rn still contains l1-00290's stream. All eleven
   entries keep their route; their first refusal moves from
   closures.rn 145:19 to l1-00290's shape, and its exact kind
   and location are reported before signing. Any route change is
   reported before signing.
7. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests cover l1-00288's shape run alone, with stock's result;
   a callback called more than once and one never called;
   captures taken at the literal and a body effect that runs
   only at the callee's await; and release on every exit of
   Decision 3, on complete and sliced execution in both native
   modes, with the store empty afterwards.
2. A callback body that awaits an enrolled host operation, a
   callback stored before it is passed, returned or stored by
   the callee, passed on to a further call or to a host
   function, and called without an immediate await each refuse
   at compile time with a located message no weaker than on
   2f00b640, and an effect before the refusal prints once on
   forced and automatic routes.
3. All 118 public file entries keep their routes, outputs and
   exits through the public CLI in both native modes, and every
   first refusal other than closures.rn's is unchanged. Cross
   passes.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
