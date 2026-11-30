# ADR 0369: A local generator advances with next

Status: Proposed

Base: published 00822c4c (ADR 0368).

## Problem

1. The published new-engine generator disagrees with stock. A
   generator whose `yield` is used as a value, as in `let sent =
   yield 1; yield sent;`, receives unit when a `for` loop
   advances it, while stock gives it the empty value. Under a
   `dbg!` of each item the new engine prints `1` then `()` and
   stock prints `1` then nothing. Both exit 0, so the difference
   is silent. Implicit advancement in stock passes the empty
   value, and an explicit `resume(())` passes a real unit.
2. The last three generator cases, l1-00335 to l1-00337, share a
   module that the new engine refuses as a whole. Between them
   they call `next()` on a stored generator in a `while let`,
   `resume` it with values and match its `GeneratorState`, and
   collect the rest of a generator through `iter().collect()`.
   That is three contracts, so they land in two records: this
   one adds the generator held in a local and advanced with
   `next()`, and the next adds `resume`, its state and
   `collect`. Because the module refuses together, none of the
   three moves here.

## Decision

1. Implicit advancement, by a `for` loop or by `next()`, gives a
   preceding `yield` expression stock's value, or the program
   refuses at compile time before any effect when a generator
   can observe that value. A conservative rule is acceptable,
   and no general empty value is introduced for this alone. The
   five cases ADR 0368 moved keep running.
2. A call to a directly resolved script generator bound by `let`
   to a proven local may be advanced repeatedly with `next()`,
   including as the condition of `while let Some(item)`. Each
   invocation has one cursor, which owns the suspended values
   between calls. `next()` returns `Some(item)` for each
   `yield`, discards the body's return value at completion, and
   returns `None` on every later call. Two generators are
   independent; an alias, if admitted, advances the same cursor.
3. ADR 0368 Decision 2 holds for this handle: its values are
   released exactly once on completion, abandonment, error, hard
   fuel exhaustion, cancellation and an abandoned slice; a
   script `yield` stays distinct from a soft slice; `next()`
   neither restores fuel nor replays an effect.
4. Programs containing a generator step stay interpreted under
   native-on, through every entry path.
5. Out of scope, each keeping a located compile-time refusal no
   weaker than on 00822c4c before any effect: `resume`,
   `GeneratorState`, `iter()` and `collect()`; returning,
   passing or storing the handle in a container; closures and
   providers; nested or reentrant driving; and a `for` loop over
   a stored generator, unless it matches stock's consuming
   iteration and moved receiver. No internal state of the handle
   is observable by script.
6. No new opcode, general payload or hot dispatcher change; the
   target is no protected selector change. Any that is needed is
   named, confirmed before signing and declared in the
   fixed-route policy. If a new general representation is
   needed, the record stops and returns with that boundary
   first.
7. l1-00335 to l1-00337 keep their fallback, and no other case
   is expected to change route; any change is reported before
   signing.
8. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. `let sent = yield 1; yield sent;` driven by a `for` loop and
   by `next()` prints stock's output or refuses at compile time
   with a located message before any effect, and a negative
   distinguishes a `yield` used as a value from an ordinary
   yielded item. The five cases ADR 0368 moved replay with
   stock's output in both native modes.
2. Tests cover independent and interleaved local generators, a
   generator abandoned before its first step, a `break` after a
   `yield`, an empty producer, an early return, a producer error
   after an effect, repeated `None` after completion, and
   release at hard fuel exhaustion, cancellation and an
   abandoned slice, on complete and sliced execution in both
   native modes, with the store empty afterwards.
3. Each refused form of Decision 5 refuses at compile time with
   a located message no weaker than on 00822c4c, and an effect
   before it prints once on forced and automatic routes.
4. The public CLI corpus replays in both native modes with
   l1-00335 to l1-00337 on fallback and every other route
   unchanged. Cross passes.
5. The Results record what executes on the scored rows, measured
   from the candidate and its base.
6. One complete final.
