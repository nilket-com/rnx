# ADR 0371: A file awaits a named async function

Status: Proposed

Base: published 1db94a0f (ADR 0370).

## Problem

1. Forty-three cases still run only on the old engine, all
   async. Forty-two come from five shared modules whose first
   refusal is AsyncFunction, so every entry of a module waits
   for the module's hardest form. The forty-third, census-0212,
   is a generated wrapper whose async main awaits the module
   entry, which awaits a script main, which awaits
   `time::sleep(1)`.
2. In three of those modules the async use is simple:
   diverging.rn (l1-00296 to l1-00305) has two callers that
   directly await a nested named helper with early returns, and
   general.rn (l1-00319 to l1-00334) has one that awaits a named
   arithmetic helper. Sessions already admit exactly this under
   ADR 0273: an awaited call resolved by identity becomes an
   ordinary certified iterative call, its frames keep the
   continuation, and ADR 0299's runtime loan lets the host drive
   a pending host future. Files do not.
3. The other two modules hold futures, select over them, drive
   streams or call async closures (l1-00280 to l1-00290,
   l1-00412 to l1-00416). They need pending state with its own
   ownership, wakeup and cancellation, which is a later
   boundary.

## Decision

1. A file module may declare ordinary named async functions and
   directly `await` a call to one that resolves statically,
   including nested calls and an already-enrolled host wait
   inside the callee. Arguments are evaluated once, left to
   right; errors keep the inner location; earlier effects happen
   once; one hard fuel and call-depth budget spans all calls and
   slices.
2. Entry selection stays with the actual public root `main`. A
   synchronous `main` may coexist with unused async declarations
   and keeps its synchronous path, with no implicit await and no
   right to drive a future. A private root `main` stays
   ineligible. Every body in the module is still validated in
   full: an unsupported body is not admitted because the chosen
   entry never calls it.
3. An async root runs sliced and interpreted in both native
   modes; a synchronous root keeps its existing mode.
4. A bare or unawaited async call, a returned, stored or
   indirectly called future, a call to the wrong target, async
   blocks and closures, streams and `select` keep a located
   compile-time refusal no weaker than on 1db94a0f, before any
   effect.
5. No new future value, opcode or driver change, and no
   protected selector change is expected. If `Frame`, `prepare`,
   `invoke_args`, `host_call`, `fixed_intrinsic` or the driver
   must change, the record stops and returns with that evidence
   first.
6. diverging.rn (ten entries), general.rn (sixteen) and
   census-0212 are expected to move to the new engine with
   stock's output and exit; closures.rn, select.rn and
   streams.rn keep their fallback. A second refusal found inside
   a moving module is reported before signing, not bypassed and
   not silently taken into scope.
7. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests cover nested awaited calls with argument order, early
   returns and inner error locations; a readiness-signalled
   interrupt during a nested pending host wait and during a
   CPU-only loop; the precedence of a settled return over a late
   error; and release on completion, failure, cancellation and a
   dropped slice, in both native modes, with the store empty
   afterwards.
2. Each refused form of Decision 4 refuses at compile time with
   a located message no weaker than on 1db94a0f, and an effect
   before it prints once on forced and automatic routes. A
   synchronous `main` beside unused async functions keeps its
   synchronous route and output.
3. All 118 public file entries replay in both native modes with
   stock's streams and exit; the moved entries run on the new
   engine and the others keep their routes. The bare ADR 0299
   witness and its wrong-argument diagnostic keep their
   behavior. Cross passes.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
