# ADR 0372: A file holds a named async call

Status: Proposed

Base: published 688f8505 (ADR 0371).

## Problem

1. Sixteen cases still run only on the old engine, in three
   async modules that each refuse as a whole. Every one of them
   keeps a future beyond the expression that creates it:
   closures.rn binds and later awaits the future of an async
   closure and passes an async callback, select.rn selects
   repeatedly over two held calls, and streams.rn drives
   persistent streams. The new engine awaits a named async call
   only at the point of the call, since ADR 0371.
2. A held future is the first step all three share. Stock
   evaluates the call's arguments when the future is created and
   runs the body only when the future is driven, so between
   creation and await the future owns its arguments and nothing
   else. Selecting over held futures, driving streams and
   calling async closures each need more, and come later.

## Decision

1. A file may bind the result of a call to a statically resolved
   named script async function to a local, do other work, and
   then await that local once. The call's arguments are
   evaluated once, left to right, when the future is created,
   and keep stock's ownership and aliasing across the
   intervening work. The body runs only when awaited, and its
   effects, failures and locations, the shared fuel and
   call-depth budget, interrupts and cleanup agree with stock,
   including an enrolled host wait inside the callee.
2. A held future that is never awaited is released exactly once
   when its local goes out of scope or its frame exits by
   return, error, cancellation or a dropped slice, without
   running its body. Cancellation before the first drive and
   during a host wait inside the callee both release everything
   once.
3. The direct await of ADR 0371 is unchanged. Aliasing, passing
   or returning a held future, a second await, an indirect
   producer, `select` and streams keep a located compile-time
   refusal no weaker than on 688f8505, before any effect.
4. No general future value, opcode or driver change is expected,
   and no protected selector change. If ownership cannot be
   bounded locally, or `Frame`, `Executor`, `prepare`,
   `invoke_args`, `call_closure`, `host_call` or the driver must
   change, the record stops and returns with the counterexample
   and the exact selector first.
5. No census case is expected to move, because each remaining
   module contains another unsupported form; a standalone public
   CLI witness shows the new behavior. Any route change is
   reported before signing.
6. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests cover a held future awaited after intervening work that
   mutates an argument's alias; argument evaluation order and
   once-only effects at creation; a body that does not start
   before the await; an inner failure keeping its location; a
   host wait inside the callee; abandonment by scope end, return
   and error without running the body; and cancellation before
   the first drive and during the host wait, on complete and
   sliced execution in both native modes, with the store empty
   afterwards.
2. Each refused form of Decision 3 refuses at compile time with
   a located message no weaker than on 688f8505, and an effect
   before it prints once on forced and automatic routes.
3. A standalone CLI witness runs on the new engine in both
   native modes with stock's output and exit. All 118 public
   file entries keep their routes and stock's streams and exits.
   Cross passes.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
