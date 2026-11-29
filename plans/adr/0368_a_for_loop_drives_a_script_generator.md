# ADR 0368: A for loop drives a script generator

Status: Proposed

Base: published 29a20849 (ADR 0367).

## Problem

1. Fifty-one cases still run only on the old engine. Eight use
   synchronous generators and forty-three use async. Five of the
   eight, l1-00258 to l1-00262, share one module whose `foo`
   contains `yield`. The module refuses as Yield before any of
   its tests runs, though only l1-00261 drives the generator: it
   calls a nested `foo()`, iterates its two values with `for`
   and checks their sum. The other three, l1-00335 to l1-00337,
   share a module that collects generators through `iter()`,
   resumes one with a value and calls `next()` in a `while let`.
   Each of the eight prints nothing on stdout or stderr and
   exits 0.
2. The new engine has no way to suspend a function. A frame
   records its function, the caller's position, its own
   position, its slot base and its return destination, while the
   values themselves sit in the executor's shared slots, so a
   copied frame cannot own them. A sliced invocation borrows the
   executor, the program and the store exclusively, so it cannot
   be handed to a caller running on the same executor.
3. Async will need the same guarantees for live locals and
   cancellation, but awaiting also needs readiness and wakeup.
   Synchronous iteration does not depend on async, so generators
   come first.

## Decision

1. A call to a directly resolved script function that contains
   `yield`, consumed by a local `for` loop, runs on the new
   engine. Creating the generator runs nothing. Each iteration
   resumes the body until its next `yield`, whose value becomes
   the loop's item, and the loop ends when the body returns. The
   body's live locals and arguments keep their values across
   each `yield`, and producer and consumer effects interleave in
   source order.
2. Each suspended body owns its live values exactly once, and
   they are released exactly once on completion, on a `break` or
   `return` out of the loop that abandons the generator, on an
   error, on hard fuel exhaustion, on cancellation and on an
   abandoned slice. Suspended state is bounded by the existing
   limits. A program `yield` hands a value to the script
   consumer; a soft slice limit hands control to the driver.
   Neither restores hard fuel or replays an effect, and errors
   keep their locations, on complete and sliced execution.
3. Generator code is interpreted when native code is on. Native
   entry and region compilation stay away from a suspended body
   until they can preserve its continuation.
4. Generator values do not escape this loop. Storing, returning,
   passing or calling methods on one, `iter()`, `collect()`,
   `next()`, `resume()` with a value, `GeneratorState`,
   generator closures, nested or recursive driving, and every
   other form keep a located compile-time refusal no weaker than
   on 29a20849, before any effect. Recognizing particular
   literal yields, or skipping uncalled bodies, is not this
   record.
5. No shared hot state or new general payload. If the design
   needs one, the record stops and returns with that boundary
   first. Each protected selector whose contents change is
   named, confirmed before signing and declared in the
   fixed-route policy; there is no blanket transition.
6. l1-00258 to l1-00262 are expected to move to the new engine
   with stock's output and exit, and their gap-hunt dispositions
   change to match; any other case that moves is reported before
   signing. l1-00335 to l1-00337 keep their fallback.
7. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests cover a live local changing across a `yield`;
   interleaved producer and consumer effects; a generator that
   is created but never iterated running nothing; a `break` that
   leaves the body's later effects unexecuted; two independent
   invocations of one generator function; a generator with no
   `yield` reached; and release of every live value on each exit
   of Decision 2 on complete and sliced execution, in both
   native modes, with the store empty afterwards.
2. Each refused form of Decision 4 refuses at compile time with
   a located message no weaker than on 29a20849, and an effect
   before it prints once on forced and automatic routes.
3. The moved cases run through the public CLI in both native
   modes with stock's empty output and exit 0, and the other
   generator and async cases keep their fallback. Cross passes.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
