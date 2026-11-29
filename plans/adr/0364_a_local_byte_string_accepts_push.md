# ADR 0364: A local byte string accepts push

Status: Proposed

Base: published e2bf78bc (ADR 0363).

## Problem

1. Two legacy-only cases, l1-02051 and l1-02053, bind a
   byte-string literal to a local and call `push` on it, the
   second with an argument whose evaluation prints. Each is
   refused as ByteStr at the initializer and runs only through
   the fallback.
2. `push` changes the value in place and returns unit, so the
   value itself still need not leave its local. What it adds is
   a mutation: the argument must become one byte under stock's
   rules, and the growth must be charged like any other heap
   growth.

## Decision

1. A local admitted under ADR 0362 may also be the receiver of
   `push(value)`. The argument is evaluated once, in source
   order, and is converted to a byte under stock's rules; a
   value stock refuses fails at run time with stock's error
   kind. The byte is appended, the growth is charged against the
   store's limits, and the call gives unit.
2. A `push` receiver counts as a read beside `len()` and a match
   scrutinee. The argument is walked like any other expression:
   an admitted read inside it, such as `x.push(x.len())`, stays
   admitted, and any other use disqualifies the local, so
   `x.push(x)` keeps its refusal.
3. Every other use keeps a located compile-time refusal no
   weaker than today's, and ADR 0362 Decision 2 is otherwise
   unchanged: no Bytes value reaches a call argument, a return,
   an aggregate, a closure, another method, a session, the
   public heap view or the host.
4. No new opcode, and no change to dynamic push, indexing,
   general receiver dispatch or the byte-free hot paths. The
   operation runs on the cold route of ADRs 0359, 0362 and 0363.
   Each protected source transition is confirmed before signing
   and declared in the fixed-route policy.
5. l1-02051 and l1-02053 move to the new engine and their
   gap-hunt dispositions change to match. No other case is
   expected to move.
6. The record must pass the ordinary per-record and cumulative
   bands and every other check. A red row stops the record for
   review; there is no tuning loop.

## Controls

1. Tests cover pushes onto empty, short and non-UTF-8 literals,
   repeated pushes read back through `len()` and a later match,
   the boundary byte values, each argument stock refuses, an
   argument with an effect evaluated once, growth that exceeds
   the store limit, and release on every exit of ADR 0362
   Decision 1 on fixed and sliced execution, with the store
   empty afterwards.
2. Each refused use of Decision 3 refuses at compile time with a
   located message no weaker than on e2bf78bc, and an effect
   before a refused use prints once on forced and automatic
   routes.
3. l1-02051 and l1-02053 run on the new engine through the
   public CLI in both native modes with stock's output and exit;
   the effect in l1-02053 prints once. The other ByteStr cases
   keep their exits, output and refusal text. Cross passes, with
   ADR 0356's Bytes substitutions replayed.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
