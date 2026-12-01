# ADR 0382: A file appends a block to a frame

Status: Proposed

Base: published 545933d8 (ADR 0381).

## Problem

1. With file fallback disabled, demos/candle/model.rn stops at
   line 10, `df.with_dense(y.to_dense(["score"])?)?`, as
   OpaqueReceiver. Lines 6 to 9 and the inner `y.to_dense`
   already run on the new engine.
2. The compiler already proves that `df` is a Polars frame, from
   the enrolled `read_csv`, and that the argument is a dense
   block, from the enrolled export. What is missing is the
   method: `DataFrame.with_dense(block)` is an ordinary stock
   registration with no checked file handler and no linked
   provider operation.
3. The nearest enrolled shape is the one `Mlp.forward` uses: it
   borrows a receiver and a second native and returns a value of
   the second native's type. `with_dense` returns the receiver's
   type instead. It is also the first enrolled call that makes a
   frame from a frame; until now a frame enters a file only from
   `read_csv`. Stock builds the result by stacking the block's
   columns beside the receiver's, so the two frames share column
   data.
4. ADR 0381 made the final compare the linked image with stock.
   This is the first enrollment since, so its comparisons belong
   in that stage. The stage's model case also names the model's
   first refusal, which this record moves.

## Decision

1. In a checked synchronous file main, `with_dense(block)` on a
   proven Polars frame, given a proven dense block, runs on the
   new engine. On success it returns the same frame as stock:
   the receiver's columns followed by the block's, with the same
   names, types, height and values. On failure it returns
   stock's `Err` with the same text, for a height that differs
   and for a name already in the frame, chosen with stock's
   precedence when both apply.
2. The frame and the block are borrowed and stay usable. A block
   from a frame's export and a block from a tensor's export are
   both accepted, as f32 and as f64, bound to a local or passed
   as a temporary. The result is an owned frame with one owner
   and one charge, released exactly once on every exit: normal
   end, early return, `?`, a later run-time error, a fuel halt
   and cancellation. Releasing the receiver, the block and the
   result in any order is sound. The Results state what the
   result's charge covers, given the column data it shares with
   the receiver.
3. The registration is generic in the receiver, argument and
   result types, so a later method of this shape needs no new
   engine path. Stock's registration and its behavior outside
   checked file mains are unchanged, and `Mlp.forward` and the
   other enrolled calls keep their meaning. Sessions, unproven
   receivers or arguments and other argument counts keep their
   existing routes. An absent or inconsistent provider
   declaration fails closed, and existing packages and images
   keep working.
4. No new opcode, value or payload variant, driver change or
   protected source transition is expected, and no per-operation
   generic descriptor is added to the stock runner. If one is
   needed, the record stops and returns with that boundary
   first.
5. The file-adapter-parity stage gains the comparisons of
   Controls 1 and 2, and its expected case list gains their
   names. Its model case follows the model's new first refusal.
6. No public file entry changes route. With file fallback
   disabled, model.rn is expected to stop next on line 11, at
   the sort or at the options value built for it; its actual
   next refusal is reported in the Results.
7. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check, including the adapter stages. A red row stops the
   record for review; there is no tuning loop.

## Controls

1. Tests compare the resulting frame with stock for the real
   model, 64 rows with columns `id`, `a`, `b`, `c` and `score`,
   and for f32 and f64 blocks of several columns taken from a
   frame's export and from a tensor's export, checking every
   cell, in both native modes and through the file provider and
   the linked image.
2. A block of another height, a block with a name already in the
   frame, and both together each give stock's caught error and
   stock's propagated diagnostic, location and preceding output.
3. Tests cover release of the result and continued use of the
   frame and the block on each exit of Decision 2, a temporary
   block, a cap rejection after the provider made the frame, and
   each order of release, with the store and the provider's
   counters empty afterwards.
4. Each route of Decision 3 keeps its outcome, with an effect
   before a refusal printed once. All 118 public file entries
   keep their routes, outputs and exits in both native modes.
   Cross passes.
5. The Results record what executes on the scored rows and the
   relative relocation counts of the installed runner and the
   engine image, measured from the candidate and its base.
6. One complete final, in which the file-adapter-parity stage
   passes with the new cases listed in its receipt.
