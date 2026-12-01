# ADR 0378: A stream awaits an async closure

Status: Proposed

Base: published fa0fa483 (ADR 0377).

## Problem

1. closures.rn, l1-00280 to l1-00290, holds the last eleven
   public entries that run only on the old engine. After ADR
   0377 every one of them falls back with CallClosure at
   closures.rn 164:26, in l1-00290.
2. l1-00290's stream producer `send_requests` binds the
   capturing closure `async |url, n| { Ok(input + n) }` to the
   local `do_request`, and before each `yield` awaits
   `do_request(url, 2)`. The file drains the stream with `while
   let Some(input) = requests.next().await`.
3. Two steps are missing. A stream producer runs under ADR
   0375's synchronous file await policy, which refuses every
   await in a producer step, even of a named script async
   function whose body is ready. And no let-bound async closure
   runs on the new engine: ADR 0376 admits only an immediately
   called literal, and ADR 0377 only a literal passed directly
   to a callee.
4. ADR 0374 already lets a generator step call a local
   synchronous closure whose captures survive each suspension.

## Decision

1. A stream producer step may await a call to a file-local
   script async target whose body is proved ready, either a
   named async function or a closure admitted by Decision 2. The
   awaited call runs to completion within the step as a nested
   script call, and the producer never suspends at that await.
   An await that could wait on a host operation still refuses
   before any effect.
2. An async closure literal, capturing or not, bound by `let` to
   a local in a file-async function or a stream producer runs on
   the new engine when the compiler proves that the local is
   never reassigned, that every use of it is the callee of a
   call awaited at once, and that the closure body completes
   without a real suspension. Captures are taken at the literal,
   the arguments at each call and the body runs at each await.
   In a producer the captures keep their values across each
   `yield` under ADR 0368's ownership rules, as in ADR 0374.
3. The closure value stays confined to its local: it never
   reaches a store, return, `yield`, aggregate, another
   closure's captures, a further call, a session, the public
   heap view or the host.
4. The closure value, its captures and every held value are
   released exactly once on completion, a stream dropped before
   exhaustion, error, hard fuel exhaustion, cancellation and a
   dropped slice; no effect is replayed and no fuel restored.
5. A reassigned, aliased, escaping or unawaited local async
   closure, a body not proved ready, a producer await of a host
   operation, directly or through a closure, and every other
   async closure form keep a located compile-time refusal no
   weaker than on fa0fa483, before any effect. ADR 0376's held
   call and ADR 0377's callback keep their behavior, and the
   gap-hunt capture case `async/refused`, whose synchronous
   `main` aliases an async closure, stays refused.
6. No new opcode, general future value or driver change, and no
   protected selector change is expected. If a pending
   continuation, a pollable host operation or a driver change is
   needed, the record stops and returns with that boundary
   first.
7. l1-00280 to l1-00290 are expected to move to the new engine
   in both native modes, leaving no public file entry that runs
   only on the old engine. If any of the eleven stays, its first
   refusal is reported before signing. Every disposition,
   inventory or pin that names these entries changes to match.
   No other entry is expected to move.
8. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests cover l1-00290's shape run alone, with stock's result;
   a capture whose outer local is rebound after the literal,
   read across several yields; a producer step awaiting a ready
   named async function; a local async closure awaited more than
   once in a file-async function; a stream dropped before
   exhaustion; and release on every exit of Decision 4, on
   complete and sliced execution in both native modes, with the
   store empty afterwards.
2. A producer step awaiting a host operation, directly or
   through a local closure, and a local async closure that is
   reassigned, aliased, yielded, returned, captured by another
   closure, passed to a call or called without an immediate
   await each refuse at compile time with a located message no
   weaker than on fa0fa483, and an effect before the refusal
   prints once on forced and automatic routes.
3. l1-00280 to l1-00290 run on the new engine through the public
   CLI in both native modes with stock's output and exit. The
   other 107 public file entries keep their routes, outputs and
   exits. Cross passes.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
