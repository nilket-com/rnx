# ADR 0363: Byte strings match literal patterns

Status: Proposed

Base: published aed4a26f (ADR 0362).

## Problem

1. Nine legacy-only entry points, l1-00371 to l1-00379, compile
   one shared module whose `test_match_primitives` matches a
   byte-string literal against byte-string literal patterns.
   Each is refused as ByteStr at the scrutinee and runs only
   through the fallback.
2. Comparing two literals while lowering would move those nine
   cases, but a match on a Bytes value held in a 0362 local
   would stay refused, and the folding would be deleted once
   Bytes matching is real. The comparison belongs at run time,
   where any later Bytes value can reuse it.

## Decision

1. A `match` whose scrutinee is a byte-string literal, or a
   local admitted under ADR 0362, runs on the new engine when
   every arm is an unbound byte-string literal pattern or a
   wildcard, with or without a guard. Each literal arm compares
   the scrutinee's bytes with the pattern's bytes at run time,
   by length and content. Arms are tried in order; a false guard
   continues to the next arm; a match with no arm taken gives
   unit, as on stock.
2. A match scrutinee read counts as a read of a 0362 local
   beside `len()`. The match neither binds nor moves the value,
   and every guard and arm body, including arms never taken, is
   still checked for other uses of the local.
3. Every other pattern on a Bytes scrutinee, and every other use
   of a byte-string literal or local, keeps a located
   compile-time refusal no weaker than today's. Decision 2 of
   ADR 0362 is otherwise unchanged: no Bytes value reaches a
   call argument, a return, an aggregate, a closure, another
   method, a session, the public heap view or the host.
4. No new opcode and no change to general equality, receiver
   dispatch or the byte-free hot paths. The comparison runs on
   the cold route ADR 0359 and ADR 0362 use. Each protected
   source transition is confirmed before signing and declared in
   the fixed-route policy.
5. l1-00371 to l1-00379 move to the new engine and their
   gap-hunt dispositions change to match. l1-00066, the same
   module without `main`, keeps exit 1 and its missing-main
   diagnostic. No other case is expected to move.
6. The record must pass the ordinary per-record and cumulative
   bands and every other check. A red row stops the record for
   review; there is no tuning loop.

## Controls

1. Tests cover equal and unequal contents and lengths, empty,
   NUL and non-UTF-8 bytes, a literal and a local scrutinee, a
   local read only by the match, a local matched and then read
   by `len()`, guard effects and fallthrough after a false
   guard, a match with no arm taken, resource limits, and
   release of the scrutinee on every exit of ADR 0362 Decision 1
   on fixed and sliced execution, with the store empty
   afterwards. A test pins that the comparison is emitted at run
   time for both scrutinee forms.
2. Each refused use of Decision 3, including an escaping use in
   an arm never taken, refuses at compile time with a located
   message no weaker than on aed4a26f. An effect before a
   refused use prints once on forced and automatic routes.
3. l1-00371 to l1-00379 run on the new engine through the public
   CLI in both native modes with stock's output and exit.
   l1-00066 and the other changed-error ByteStr cases keep their
   exits, output and refusal text. Cross passes, with ADR 0356's
   Bytes substitutions replayed.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
