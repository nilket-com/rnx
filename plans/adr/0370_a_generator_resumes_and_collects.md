# ADR 0370: A generator resumes and collects

Status: Proposed

Base: published 5624ca29 (ADR 0369).

## Problem

1. Three legacy-only cases remain that use generators, l1-00335
   to l1-00337. They share one module, which the new engine
   refuses as a whole. Between them they resume a generator with
   values and test its `GeneratorState`, collect the rest of a
   generator through `iter().collect()`, and call `next()` in a
   `while let`, which ADR 0369 admitted. Each prints nothing on
   stdout or stderr and exits 0.
2. Stock's behavior, measured on the forced old engine:
   `resume(input)` hands `input` to the `yield` expression that
   suspended the generator. The first call's argument is
   evaluated but reaches no `yield`, so on the measured witness
   `resume(77)`, `resume(4)` and `resume(())` give `Yielded(1)`,
   `Yielded(4)` and `Complete(9)`. A `resume` after completion
   fails with the located error "Cannot resume a generator that
   has completed", while `next()` keeps returning `None`.
   `iter().collect::<Vec<_>>()` takes over the remaining cursor:
   after `next()` has yielded 1 from a generator of 1 and 2, the
   collected vector is `[2]`, and using the consumed handle
   afterwards gives stock's moved-value error.

## Decision

1. A local generator under ADR 0369 may also be advanced with
   `resume(input)`. Each call advances the same cursor once,
   hands `input` to the preceding `yield` expression, and gives
   `GeneratorState::Yielded(item)` at a `yield` or
   `GeneratorState::Complete(value)` when the body returns. A
   `resume` after completion fails with stock's error and
   location. Implicit advancement keeps ADR 0369's rule, so a
   `yield` whose value is used may be observed only through
   `resume`.
2. The result of `resume` may be matched immediately against the
   resolved `std::ops::generator::GeneratorState` variants,
   `Yielded` and `Complete`, with real payload binding and
   stock's hit, miss and `else` behavior. The state need not be
   a first-class value: user-created states, user variants of
   the same name, storing or displaying a state, and other
   patterns keep their refusal.
3. `iter()` on a local generator or on a generator call,
   followed immediately by `collect::<Vec<_>>()`, consumes the
   handle and gathers its remaining yielded items into a vector
   under the existing limits, ignoring the body's return value.
   A use of the consumed handle afterwards fails as stock's
   moved value. Other iterator adapters, and methods that only
   share a name, keep their refusal.
4. ADR 0368 Decision 2 holds for every advancement: suspended
   values are released exactly once on every exit, a script
   `yield` stays distinct from a soft slice, and no advancement
   restores fuel or replays an effect. Programs containing a
   generator step stay interpreted under native-on.
5. Every other generator form keeps a located compile-time
   refusal no weaker than on 5624ca29, before any effect.
6. No new general payload or hot dispatcher change. The target
   is no protected selector change; if an intrinsic or variant
   dispatch is needed, its selector is named, confirmed before
   signing and declared in the fixed-route policy. If a
   first-class generator or state value is needed, the record
   stops and returns with that boundary first.
7. l1-00335 to l1-00337 move to the new engine with stock's
   output and exit, and their gap-hunt dispositions change to
   match; any other case that moves is reported before signing.
8. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests cover the resume sequence of Problem 2, including the
   ignored first argument and the completed value; `resume`
   after completion; `next()` and `resume` on the same handle;
   each `GeneratorState` pattern with its payload, a miss and an
   `else`; partial consumption followed by `collect`; collecting
   an empty and a long generator, the latter at the store limit;
   and release on every exit of ADR 0368 Decision 2, on complete
   and sliced execution in both native modes, with the store
   empty afterwards.
2. A user variant named `Yielded`, a stored or displayed state,
   a use of a consumed handle, another iterator adapter, and
   each other refused form refuse at compile time with a located
   message no weaker than on 5624ca29, or fail at run time
   exactly as stock does where stock fails at run time; an
   effect before a compile-time refusal prints once on forced
   and automatic routes.
3. l1-00335 to l1-00337 run through the public CLI in both
   native modes with stock's empty output and exit 0, and the
   five cases of ADR 0368 keep theirs. Cross passes.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
