# ADR 0507: Generators are values of the execution engine

Status: Proposed

Base: published c3f8779d (ADR 0506).

## Problem

1. A generator runs on the engine only where the compiler sees every use
   of it: `for x in g()`, or a local variable that is only drawn from. A
   generator that is stored, passed, returned, captured, cloned or made
   by a closure is refused, and the program goes to the legacy VM. So
   does a program that reads a value from `yield` and also calls `next`.
   In the survey for this plan the engine refused all 2,535 programs of
   the matrix.
2. A generator that uses another one is refused too, such as
   `fn pass(s) { for x in s { yield x; } }`.
3. A program with a generator loses native code everywhere, also in
   loops that have nothing to do with it.

## Decision

1. Scope. A generator is a value. A program may store, pass, return,
   capture, share, nest, clone, print and drop it, make it by a
   function, a method or a closure, and use a generator function as a
   value. `next`, `resume` and `iter`, `for`, `extend` and comparison
   work on proven and on unproven receivers. `iter` and `for` move the
   generator, as on the legacy VM. The iterator that `iter` gives takes
   the adapters and consumers of 0506. `GeneratorState` is a value:
   patterns of any form, `==`, `.0`, `{:?}`, `is`, `clone` and its two
   constructors as functions.
2. Representation. A generator is one more kind of the stored adapter of
   0506: one entry with a list of its parts. The parts are the point
   where the body goes on, its step function, the element that is ready,
   its body, and its locals. `next` is then a draw like every other one,
   and the pass of 0506 that completes each draw covers it without a
   change. The body of a generator is compiled once, for both forms.
3. Locals. At a `yield` the locals move from the frame into the list,
   and back when the body goes on. They are not copied, and the
   list grows only at a `yield` that has more locals than any before. A
   step of a stored generator still allocates its lock, as in 0506.
4. The form that the compiler can prove stays. It has no entry of its
   own, and it is a third of the cost of a stored generator.
5. Clones. A clone copies the frame. The values in the frame are shared,
   also the iterator of a `for` loop: after `a.next()` in a generator
   over `0..3`, a clone and `a` take turns on the same loop. A counter
   in a variable is each clone's own. This is the rule of the legacy VM.
   To keep it, a `for` over a range or a direct chain keeps its position
   in an iterator if its body has a `yield`. Any other loop stays as it
   is.
6. Locks and leases. While its body runs, a generator is locked, with
   the lock of 0506. A generator that advances itself gets "Cannot write
   the receiver: it is being written". The lease of a `for` loop in the
   body is held while the generator waits, and ends with the loop or
   with the generator.
7. Native code. Only the bodies of generators are left out, since a
   resume point leads into the middle of their loops. All other
   functions of the program get native code as if there were no
   generator.
8. Meaning. The legacy VM decides values, output, order of calls, error
   texts and positions. The deliberate differences:
   - A body that reads its `yield` after `next` gets `()`. The legacy VM
     gives an internal value there that prints as `<empty>`, has no
     `clone`, and is not equal to `()`. Of the 7,315 frozen programs,
     122 differ for this. In 116 of them the legacy VM ends with an
     error; the other 6 print `()` for `<empty>`, take the arm `()` of a
     `match`, or name the type `Tuple`.
   - A body that is left by an error, a panic, a budget that runs out or
     Ctrl-C has ended. The next `next` gives `None`, `resume` gives
     "Cannot resume a generator that has completed", and the leases of
     its loops are free. This can be seen only in a session, where a
     program goes on after an error.
     The legacy VM goes on after the failed instruction, with the value
     of that instruction missing, and keeps the leases. In 60 of 120
     sessions, with seven kinds of failure, the output differs for this.
   - A budget that runs out in a body ends the entry of a session with
     "halted", as in any other function. The legacy VM reports a runtime
     error at the call that resumed the body. This is in 12 of the 60.
   - Generators nest deeper than 32. The legacy VM ends there with
     "Executions are nested too deeply, limit is 32". On the engine each
     level is an ordinary call and ends at the limits on frames and
     memory.
   - No type name is printed with a leading `::`, with two exceptions
     that hold for every type today: `type_name_of_val` and the result
     of `main`. They print it for the new types too, until the record
     that removes it everywhere.
9. Not in this record, each with today's refusal at compile time:
   - A stream that is a value. Its step may wait, so a stored stream is
     a stored future, and it belongs to the record of async values. The
     reviewers wanted streams here only if they need no new kind of
     waiting frame. The forms of a stream that run today keep running.
     An `async` block with a `yield` is such a stream.
   - The functions of a generator by path, such as `Generator::iter(g)`,
     and the comparison functions by name, such as `s.eq(t)`. They
     belong to the records of functions by path and by name.
   - In a session, a call that the compiler sees to be wrong, such as
     `g.next(1)`.
   - A `main` that yields.
10. Cost.
    - The gate, its limits and its cumulative cap do not change. The map
      names the scored bodies that change, with the reason.
    - The program `42` is counted once per side. The record stops if it
      rises by more than 0.2%. The last count is 31,538,562.
    - The loops of 0506 are counted on both sides, with native code off
      and on, and the clone of a vector of 3 and of 1,000 elements. A
      rise over 1% stops the record.
    - A proven generator may not cost more for one element than today,
      over a counter and over a range. A stored one may cost at most 1.5
      times what a proven one costs today, in a `for` over a counter.
    - No form of a generator may exhaust the default budget with fewer
      elements than on the legacy VM.
    - A million stored generators that have each been drawn from may
      take at most 600 MB. The legacy VM takes 473 MB, and the pilot
      530 MB. A session holds about 2.3 million of them and then ends
      the entry with `StoreCapacity`, the limit that the store of a
      session has today. The legacy VM has no such limit.

## Controls

1. The legacy answers are frozen and sealed: 98 edge cases, 96 cases of
   both reviewers, the matrix of 2,535 programs, 224 programs that mix
   the proven and the stored form, 1,584 programs with clones, 1,344
   with patterns on the result of `resume`, and 1,434 that change a
   source, a wrapper or the cell of a generator while it waits, runs or
   has ended, with and without a living clone. All run with native code
   off and on, and once more in a build that has the internal checks of
   the engine. Each difference is one of Decision 8, an address, a
   budget that the two sides count differently, or the lease error of an
   object that is printed while it holds a locked value. The published
   engine has that last one today, for a vector.
2. 120 sessions on both engines, with a failure of each kind in a body,
   on the release build and without a time limit that is reached.
3. A program that holds two proven and two stored generators is stopped
   at every instruction, by Ctrl-C and by its end, with native code off
   and on. Nothing may stay in the store.
4. Scale. A million stored generators, a million short ones, a nest of
   30, 1,000, 20,000 and 100,000, a recursive walk, 200,000 cycles, 300
   locals, a vector of 100,000 elements in a local, and a thousand
   clones. None may end the process, and no time or memory may grow
   faster than the count. The budget is large enough for both sides to
   finish.
5. The frozen sets of 0506 give what they gave there.
6. Unchanged programs. The compiled code of every program of the replay
   corpus without a generator is byte for byte that of the published
   engine.
7. The suites of the library (with `doc` too), of the roots and of the
   adapters, the 57 contracts, and `cross` with a witness for the new
   type names.
8. Each departure from this plan stands under "Departures" in the
   Results.
9. One complete final, after the checks of the signed commit that 0506
   had.
