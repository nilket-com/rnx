# ADR 0365: A string becomes a local byte string

Status: Proposed

Base: published cde76356 (ADR 0364).

## Problem

1. Three legacy-only cases, l1-00177, l1-02906 and
   l1-script-00177, build a string with
   `String::with_capacity(42)`, `push_str` and `push`, print it
   with its length and capacity, call `shrink_to_fit`, then bind
   `s.into_bytes()` to a local and print it with `dbg!` beside
   its length and capacity. Everything before `into_bytes`
   already runs on the new engine; ADR 0344 Decision 5 left the
   conversion for the bytes records.
2. Stock prints, one per line, `"foo/bar"`, 7, 42, `[102, 111,
   111, 47, 98, 97, 114]`, 7 and 7, and exits 0. Without the
   shrink, the bytes keep the string's capacity of 42, and the
   string can no longer be read.
3. The byte string here does not come from a literal, and it is
   observed by `capacity()` and by `dbg!`, neither of which ADRs
   0362 to 0364 admit. `dbg!` formats inside the engine, so the
   value need not reach the host, a return or the public heap
   view.

## Decision

1. `let b = s.into_bytes();`, where `s` is a local String on the
   new engine, runs on the new engine. The bytes are the
   string's UTF-8 bytes, and their capacity is the string's
   actual backing capacity, not its length and not a constant.
   The conversion consumes the string: a later use of `s`
   behaves as in stock or keeps a located compile-time refusal.
   The store charges the bytes once: the conversion moves the
   string's charge to the byte string instead of adding a second
   one.
2. A local admitted under ADR 0362, from a literal or from
   Decision 1, may also be read by `capacity()` and passed whole
   to `dbg!` beside other arguments. `dbg!` prints it as stock
   does, as the decimal list of its bytes, within the existing
   output limits, and the local stays owned by its slot.
3. The rest of ADR 0362 Decision 2 holds: no Bytes value reaches
   a return, a call argument other than `dbg!`, an aggregate, a
   closure, another method, a session, the public heap view or
   the host. Cloning and returning a byte string, which l1-02050
   needs, is a later record. Every use outside Decisions 1 and 2
   keeps a located compile-time refusal no weaker than on
   cde76356.
4. No new opcode, and no change to string building, general
   receiver dispatch, `dbg!` for other values or the byte-free
   hot paths. The operations run on the cold route of ADRs 0359
   and 0362 to 0364. Each protected source transition is
   confirmed before signing and declared in the fixed-route
   policy.
5. l1-00177, l1-02906 and l1-script-00177 move to the new engine
   with stock's output and exit, and their gap-hunt dispositions
   change to match.
6. The record must pass the ordinary per-record and cumulative
   bands and every other check. A red row stops the record for
   review; there is no tuning loop.

## Controls

1. Tests cover conversion of an empty string, a non-ASCII
   string, a string with spare capacity, and one after
   `shrink_to_fit`, each read back through `len()`,
   `capacity()`, a match and `dbg!`; a push after the conversion
   that reuses spare capacity and one that grows; the store
   charge before and after the conversion; a `dbg!` that exceeds
   the output limit; and release on every exit of ADR 0362
   Decision 1 on fixed and sliced execution, with the store
   empty afterwards.
2. A later use of the consumed string, `into_bytes` on a
   non-local or a parameter, an unbound `s.into_bytes()`, and
   each refused use of Decision 3 refuse at compile time with a
   located message no weaker than on cde76356, or behave as
   stock; an effect before a refused use prints once on forced
   and automatic routes.
3. The three cases run on the new engine through the public CLI
   in both native modes with stock's exact stdout, empty stderr
   and exit 0. The other ByteStr cases keep their exits, output
   and refusal text. Cross passes, with ADR 0356's Bytes
   substitutions replayed.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
