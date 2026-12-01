# ADR 0380: A file exports a tensor

Status: Proposed

Base: published a391dff9 (ADR 0379).

## Problem

1. With file fallback disabled, demos/candle/model.rn stops at
   line 10, `y.to_dense(["score"])?`, as OpaqueReceiver. Lines 6
   to 9 already run on the new engine: the frame is read,
   exported, turned into a tensor, and scored by the loaded
   model.
2. The compiler already proves that `y` is a Candle tensor,
   because the enrolled `Mlp.forward` declares its success type.
   What is missing is the method: `Tensor.to_dense(names)` is an
   ordinary stock registration with no checked file handler and
   no linked provider operation. Line 7's `df.to_dense(names,
   dtype)` is a different, enrolled method on a frame.
3. No enrolled file call has this shape yet: a borrowed native
   receiver, one script value as its argument, and an owned
   native result. The frame calls later in the same demo and in
   the other trial workloads need more enrollments; those are
   later records.

## Decision

1. In a checked synchronous file main, `to_dense(names)` on a
   proven Candle tensor runs on the new engine. On success it
   returns the same dense block as stock: the same names,
   element type, shape and values in the same order. On failure
   it returns stock's `Err` with the same text, chosen with
   stock's precedence among competing failures.
2. The tensor is borrowed and stays usable. Only the names cross
   as bounded metadata. The result is an independently owned
   block with one owner and one charge, released exactly once on
   every exit: normal end, early return, `?`, a later run-time
   error, a fuel halt and cancellation. Invalid names are
   refused before any large export, under stock's limits.
3. Stock's registration and its behavior outside checked file
   mains are unchanged. A frame's `to_dense(names, dtype)` and
   `Mlp.forward` keep their meaning. Sessions, unproven
   receivers and other argument counts keep their existing
   routes. An absent or inconsistent provider declaration fails
   closed, and existing packages and images keep working.
4. No new opcode, value or payload variant, driver change or
   protected source transition is expected, and no per-operation
   generic descriptor is added to the stock runner. If one is
   needed, the record stops and returns with that boundary
   first.
5. No public file entry changes route. With file fallback
   disabled, model.rn is expected to stop next at
   `df.with_dense(...)` on the same line; its actual next
   refusal is reported in the Results.
6. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check, including the adapter stages. A red row stops the
   record for review; there is no tuning loop.

## Controls

1. Tests compare the block with stock for the real model, `(64,
   1)` named `score` as f32, and for asymmetric f32 and f64
   tensors with several named columns, checking every cell, in
   both native modes and through the file provider and the
   linked image.
2. Bad, empty, mixed, duplicate, overlong and over-limit names,
   a wrong rank, shape or count, an unsupported element type, a
   non-finite value and competing failures each give stock's
   caught error and stock's propagated diagnostic, location and
   preceding output.
3. Tests cover release of the block and continued use of the
   tensor on each exit of Decision 2, a conversion failure, a
   cap rejection after the provider made the block, and either
   owner dropped first, with the store and the provider's
   counters empty afterwards.
4. Each route of Decision 3 keeps its outcome, with an effect
   before a refusal printed once. All 118 public file entries
   keep their routes, outputs and exits in both native modes.
   Cross passes.
5. The Results record what executes on the scored rows and the
   relative relocation counts of the installed runner and the
   engine image, measured from the candidate and its base.
6. One complete final.
