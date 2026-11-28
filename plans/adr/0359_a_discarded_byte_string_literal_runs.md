# ADR 0359: A discarded byte-string literal runs

Status: Proposed

Base: published b87c5a25 (ADR 0358).

## Problem

1. ADR 0357 added the Bytes payload with nothing that produces
   it. Thirteen byte-string cases still succeed only on the old
   core: nine share a test module whose runtime literal pattern
   matches Bytes by content, and four use one Bytes operation
   each (`len`, `clone`, `push`, and `push` with an effectful
   argument). Every one of them needs a runtime byte-string
   literal first.
2. Today the new engine refuses every runtime byte-string
   literal with the located ByteStr refusal. A constructor that
   only accepts the syntax would prove nothing about
   materialization, accounting or release.
3. Bytes is still outside receiver dispatch, and the public heap
   view shows it as opaque. A Bytes value that reached a call,
   an aggregate, a closure, a return, a session or the host
   would meet code that has never seen one.

## Decision

1. A byte-string literal in statement position, whose value is
   discarded, runs on the new engine. Each evaluation
   materializes a fresh Bytes payload holding the literal's
   exact bytes, including NUL and 0xff, charges its actual
   capacity to the budget, and releases it. A literal accepted
   without materializing does not meet this decision.
2. Every other use of a byte-string literal keeps a located
   compile-time refusal no weaker than today's: value-producing
   uses, runtime literal patterns, and constant evaluation. No
   Bytes value escapes the statement that made it.
3. No new opcode, and no change to dynamic push, indexing or
   receiver dispatch. Any check the new path adds runs off the
   existing hot push and dispatch paths.
4. No case is expected to move. The heap comment that says
   production has no constructor, and the routing inventory's
   Bytes description, are updated to match.
5. ADR 0355's accepted layout drift does not apply, because a
   production constructor is not representation-only. The record
   must pass the ordinary per-record and cumulative bands and
   every other check. A red row stops the record for review;
   there is no tuning loop.

## Controls

1. Tests cover the exact bytes, repeated evaluation, budget
   exhaustion, a malformed descriptor and release, on fixed and
   sliced execution.
2. A value-producing literal, a pattern and a constant each
   refuse at compile time with a located message. An effect
   before a refused literal prints once on both forced and
   automatic routes.
3. The gap-hunt dispositions keep the 13 cases on the old core,
   and the ByteStr diagnostic rows do not regress. Cross passes,
   with ADR 0356's Bytes substitutions replayed.
4. The Results record what executes on the scored rows, measured
   from the candidate and its base.
5. One complete final.
