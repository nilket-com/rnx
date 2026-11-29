# ADR 0367: A script returns a byte string clone

Status: Proposed

Base: published 3939a06d (a test fix after ADR 0366).

## Problem

1. One legacy-only Bytes case, l1-02050, binds `b"ab"` to a
   local and returns `x.clone()` from `main`. Stock prints
   `b"ab"` and exits 0. Its call reaches the file's main through
   more than one script frame, each returning the value
   unchanged.
2. ADRs 0362 to 0365 keep every Bytes value inside the local
   that owns it. A return is the first use that leaves the
   frame, so the per-local proof alone no longer decides where
   the value goes, and the generic run-time paths cannot stand
   in for one: generic `len` on a heap Bytes value returns a
   Type error where stock succeeds.
3. The file renderer reads the result through the public heap
   view, where Bytes is only Opaque(Bytes): enough for a type
   name, not for stock's `b"ab"`.
4. A first candidate for this record, on 8b3cb263, failed one
   per-record row, shared_rows native-on T setup, by one
   instruction. The whole residual was an existing 272-byte copy
   whose cost depended on stack alignment. ADR 0366 removed that
   copy. A second candidate, on 88878249, failed its final only
   on a project test whose wall-clock bound depended on load;
   the fix on 3939a06d made that test observe the behavior
   instead. This record is screened again on its base.

## Decision

1. `clone()` on a local admitted under ADR 0362 gives an
   independent byte string with stock's contents and capacity:
   stock clones through `to_vec`, so the capacity is the length,
   whatever spare capacity the source had. A clone counts as a
   read of the local.
2. A clone may be the value of a function's return. A
   compile-time proof, made before any script effect, follows
   that result by resolved script function identity: every
   caller that can receive it must return it again unchanged,
   until the file's synchronous main hands it to the renderer.
   Forwarding adds no copy, and ordinary return cleanup leaves
   the clone alive. A caller that inspects, stores, passes or
   discards the value, or a dynamic call whose destination is
   unknown, keeps a located compile-time refusal. The proof is
   conservative on ambiguous paths.
3. A function that can produce or forward such a value is
   internal: no generic invocation, session or host entry can
   call it and receive the value, and none can feed the value
   back as an argument.
4. The file renderer reads a rooted byte string through a
   bounded, read-only observation, within its existing limits,
   and prints stock's escaped byte literal; `dbg!` keeps its
   decimal list. No mutable access, no host conversion and no
   public heap-view change for any other consumer.
5. Returning the local itself, `let x=b"ab"; x`, stays refused:
   it would hand over the original allocation and its spare
   capacity, which is a different step. Every use outside
   Decisions 1 to 4 keeps a located compile-time refusal no
   weaker than on 3939a06d.
6. No new opcode, and no change to general receiver dispatch,
   generic return or call paths, or the byte-free hot paths. The
   operations run on the cold route of ADRs 0359 and 0362 to
   0365. Each protected source transition is confirmed before
   signing and declared in the fixed-route policy.
7. l1-02050 moves to the new engine with stock's output and
   exit, and its gap-hunt disposition changes to match. Any
   other case that moves is reported before signing.
8. The record must pass the ordinary per-record and cumulative
   bands and every other check. A red row stops the record for
   review; there is no tuning loop.

## Controls

1. Tests cover a clone of a literal, of a pushed local with
   spare capacity and of an empty one, each with capacity equal
   to its length; independence of the clone from later pushes on
   the source; forwarding through renamed functions with no
   added copy; and release of the clone and the source on every
   exit of ADR 0362 Decision 1 on fixed and sliced execution,
   with the store empty afterwards.
2. A second caller that inspects, stores, passes or discards the
   returned clone, a dynamic call to a forwarder, an attempt to
   call a forwarder from the host or a session, and the bare
   return of Decision 5 each refuse at compile time with a
   located message no weaker than on 3939a06d, before an earlier
   effect prints; the effect prints once on forced and automatic
   routes.
3. l1-02050 runs on the new engine through the public CLI in
   both native modes with stock's exact stdout, empty stderr and
   exit 0, and a byte string that needs escaping renders as
   stock renders it. The other ByteStr cases keep their exits,
   output and refusal text. Cross passes, with ADR 0356's Bytes
   substitutions replayed.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
