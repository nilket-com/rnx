# ADR 0383: A file builds sort options

Status: Proposed

Base: published 1361b827 (ADR 0382).

## Problem

1. With file fallback disabled, demos/candle/model.rn stops at
   line 11, `scored.sort(["score"],
   polars::SortMultipleOptions::new().with_order_descending(true))?`,
   as OpaqueReceiver. Lines 6 to 10 already run on the new
   engine.
2. The line is three calls. `polars::SortMultipleOptions::new()`
   takes nothing and returns an options value.
   `with_order_descending(true)` borrows the options, takes a
   boolean and returns new options. `sort` borrows a frame,
   takes a list of names and the options, and returns a frame or
   an error. All three are generated stock registrations with no
   checked file handler and no linked provider operation.
3. Codex's boundary report on a first plan for the whole line
   found that the sort needs two things the options do not. Its
   arguments mix a names list with a second native, and its
   error is a Polars error value that a catch can inspect, not
   text. That plan was withdrawn before any code. This record
   takes the two options calls, and the next takes the sort.
4. The options value is the first enrolled native that is a
   small plain value and not a frame, a block, a tensor or a
   model. Stock's builder clones its receiver and returns a new
   value. Until the sort is enrolled, a file can build an
   options value but cannot read one.

## Decision

1. In a checked synchronous file main,
   `polars::SortMultipleOptions::new()` and
   `with_order_descending(flag)` on a proven options value with
   a boolean run on the new engine. Each returns the options
   value stock returns. Neither can fail.
2. The builder borrows its receiver, which stays usable. Each
   call returns a new owned value with its own owner and its own
   charge, released exactly once on every exit: normal end,
   early return, `?`, a later run-time error, a fuel halt and
   cancellation. An options value is accepted bound to a local,
   chained, and as a temporary that is discarded. The Results
   state what the charge covers.
3. The registrations are generic in the type they name, so a
   later constructor or builder of the same shape needs no new
   engine path. This record enrolls only these two calls. The
   other options methods keep their routes. Stock's
   registrations and their behavior outside checked file mains
   are unchanged, and the enrolled calls keep their meaning.
   Sessions, unproven receivers or arguments and other argument
   counts keep their existing routes. An absent or inconsistent
   provider declaration fails closed, and existing packages and
   images keep working.
4. No new opcode, engine value or payload variant, driver change
   or protected source transition is expected, and no
   per-operation generic descriptor is added to the stock
   runner. The linked provider may gain a kind for the options
   value. If more is needed, the record stops and returns with
   that boundary first.
5. The file-adapter-parity stage gains the comparisons of
   Control 2, and its expected case list gains their names. Its
   model case follows the model's first refusal if that changes.
6. No public file entry changes route. With file fallback
   disabled, model.rn still stops on line 11, now at the sort;
   the kind and span of its refusal are reported in the Results.
7. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check, including the adapter stages. A red row stops the
   record for review; there is no tuning loop.

## Controls

1. Because a file cannot yet read an options value, tests below
   the file compare the values the checked handlers and the
   linked provider build with stock's, field by field: the
   default, descending true, descending false, and a chain that
   sets it twice.
2. A file that prints, builds options into a local, chains the
   builder, builds a temporary and discards it, and prints again
   gives stock's output and exit in both native modes, through
   the file provider and the linked image.
3. Counting tests cover release of each options value and
   continued use of the receiver on each exit of Decision 2,
   with options held in a local and built as a discarded
   temporary, a cap rejection after the value was made, and each
   order of release, with the store and the provider's counters
   empty afterwards.
4. Each route of Decision 3 keeps its outcome, including another
   options method, a flag that is not a boolean and a wrong
   argument count, with an effect before a refusal printed once.
   All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
5. The Results record what executes on the scored rows and the
   relative relocation counts of the installed runner and the
   engine image, measured from the candidate and its base.
6. One complete final, in which the file-adapter-parity stage
   passes with the new cases listed in its receipt.
