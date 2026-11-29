# ADR 0362: A local byte string has a length

Status: Proposed

Base: published 397975ac (ADR 0361).

## Problem

1. ADR 0359 made a discarded byte-string literal materialize and
   release a Bytes value. No Bytes value reaches a script slot,
   so no byte-string case runs on the new engine yet.
2. The smallest case that needs one more step is l1-02049, `let
   x = b"ab"; x.len()`, which returns 2. It binds the literal to
   a local and asks only its length.
3. Bytes is still outside receiver dispatch, the public heap
   view, sessions and the host. Once a Bytes value sits in a
   slot, every way that slot can be read is a way the value
   could reach code that has never seen one.
4. A first candidate for this record, on fc1ac579, failed its
   final on one cumulative native-on setup row whose cost
   depended on where the image placed its code and data. ADR
   0360 made the native audit's cost independent of addresses,
   and ADR 0361 made the image independent of the Cargo home, so
   a pre-sign screen and the final now measure the same bytes.

## Decision

1. A byte-string literal bound by `let` to a local runs on the
   new engine when the compiler proves that the local is read at
   least once and that every read is a `len()` call on it.
   `len()` returns the number of bytes. The value is released on
   every exit from its scope: normal end, early return, `?`, a
   run-time error, a fuel halt and cancellation, on fixed and
   sliced execution.
2. Every other use of such a local, including a binding never
   read, keeps a located compile-time refusal no weaker than
   today's, as does every other use of a byte-string literal. No
   Bytes value reaches a call argument, a return, an aggregate,
   a closure, a pattern, another method, a session, the public
   heap view or the host.
3. No new opcode, and no change to dynamic push, indexing or
   general receiver dispatch. Any check the new path adds runs
   off the existing hot push and dispatch paths. Each protected
   source transition is confirmed before signing and declared in
   the fixed-route policy.
4. l1-02049 moves to the new engine and its gap-hunt disposition
   changes to match. No other case is expected to move.
5. The record must pass the ordinary per-record and cumulative
   bands and every other check. A red row stops the record for
   review; there is no tuning loop.

## Controls

1. Tests cover the length of empty, short and non-UTF-8
   literals, repeated evaluation, and release on each exit of
   Decision 1, on fixed and sliced execution, with the store
   empty afterwards.
2. Each refused use of Decision 2 refuses at compile time with a
   located message no weaker than on 397975ac. An effect before
   a refused use prints once on forced and automatic routes.
3. l1-02049 returns 2 on the new engine through the public CLI
   in both native modes. The other twelve cases and the eleven
   ByteStr changed-error cases keep their exits, output and
   refusal text. Cross passes, with ADR 0356's Bytes
   substitutions replayed.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
