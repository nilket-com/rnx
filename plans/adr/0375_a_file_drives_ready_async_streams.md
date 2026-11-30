# ADR 0375: A file drives ready async streams

Status: Proposed

Base: published b2faadc1 (ADR 0374).

## Problem

1. streams.rn, l1-00414 to l1-00416, runs only on the old
   engine. Each entry defines a named async function containing
   `yield`, a stream, and drives it from an async test. In
   l1-00414 two independent streams yield 1, 2, 3 and 5, 6, 7,
   and a loop selects over a fresh `next()` on each until both
   are exhausted: all six values arrive in each stream's order,
   summing to 24. In l1-00415 one stream calls a local closure
   `give` that captures `n` across its yields, returns 1 three
   times and then None, summing to 3. In l1-00416 a stream is
   resumed with `()`, 2 and 3 and observed as `Yielded(1)`,
   `Yielded(2)` and `Complete(3)`, summing to 6. Each prints
   nothing and exits 0.
2. ADRs 0368 to 0370 run synchronous generators as a private
   step with a resume point and saved slots, ADR 0372 holds a
   named async call in a local, ADR 0373 selects over ready held
   calls, and ADR 0374 lets a generator step call a local
   closure. Every stream step here reaches its next `yield` or
   completion without waiting for anything external.

## Decision

1. A call to a named script async function containing `yield`,
   bound by `let` to a proven local, is a stream on the new
   engine when the compiler proves that each of its steps
   completes without a real suspension. `stream.next().await`
   advances it once and gives `Some(item)` at a `yield`, then
   `None` at completion and on every later call.
   `stream.resume(input).await` advances it once, hands `input`
   to the preceding `yield` as in ADR 0370, and its result is
   matched in place against the resolved `GeneratorState`
   variants with their payloads.
2. A `select` whose operands are fresh `next()` operations on
   distinct streams creates each operation when the select is
   reached. The winning operation advances its stream once and
   delivers its value to its arm. A losing operation is dropped
   without advancing its stream, and the stream stays alive for
   the next select. `None` is a ready result, and when a pattern
   misses on it the other operations stay eligible. No tie order
   is promised. ADR 0373's select over ready held calls is
   unchanged.
3. A stream step may call a local closure under ADR 0374. Each
   stream's suspended values, and those of any operation, are
   released exactly once on completion, abandonment, error, hard
   fuel exhaustion, cancellation and a dropped slice; no step
   restores fuel or replays an effect.
4. A stream whose steps are not proved ready, a stream or
   operation that escapes its local, the same stream in two
   operands of one select, and every other stream form keep a
   located compile-time refusal no weaker than on b2faadc1,
   before any effect.
5. No new opcode, general future or stream value, or driver
   change, and no protected selector change is expected. If a
   pending continuation, a pollable host operation or a driver
   change is needed, the record stops and returns with that
   boundary first.
6. l1-00414 to l1-00416 are expected to move to the new engine
   with stock's output and exit, and their gap-hunt dispositions
   change to match; any other change of route is reported before
   signing.
7. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests cover a stream drained with `next().await` to repeated
   `None`; `resume(input).await` with feedback, each state
   pattern with its payload, a miss and an `else`; a select over
   two streams in which a losing operation leaves its stream in
   place and both streams keep their order; a pattern miss on
   `None`; a stream calling a capturing local closure across
   yields; and release on every exit of Decision 3, on complete
   and sliced execution in both native modes, with the store
   empty afterwards.
2. A stream that awaits an enrolled host operation, an escaping
   stream or operation, and the same stream twice in one select
   each refuse at compile time with a located message no weaker
   than on b2faadc1, and an effect before the refusal prints
   once on forced and automatic routes.
3. l1-00414 to l1-00416 run through the public CLI in both
   native modes with stock's empty output and exit 0; all 118
   public file entries otherwise keep their routes. Cross
   passes.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
