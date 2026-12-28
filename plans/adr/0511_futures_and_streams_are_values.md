# ADR 0511: Futures and streams are values of the execution engine

Status: Proposed

Base: published 40f885d7 (ADR 0510).

## Problem

1. A future runs on the engine only where the compiler sees its one
   `.await`. A future that is stored, passed, returned, captured or
   awaited under a second name is refused, and the program goes to the
   legacy VM. So does every `async` block in a file, and an `async`
   closure that is stored or called under a second name.
2. `join` is refused in every form. `select` runs only where the
   compiler can prove that no branch waits.
3. A stream runs only on a local variable, and only if its body never
   waits for the host.
4. A wait for the host stops the whole program. So two calls that wait
   cannot take turns.

## Decision

1. Scope, for programs in files. A future and a stream are values. A
   program may store, pass, return, capture, nest, print and drop them,
   and make them by a function, a block, a closure or a function used as
   a value. The operand of `.await`, of `join` and of a branch of
   `select` may be any expression that gives a future, or for `join` a
   vector or a tuple of them. `next`, `resume` and `clone` of a stream
   work on proven and on unproven receivers.
2. A future that has not started is a call: a function and its
   arguments. `.await` takes the call out of the future and enters it as
   an ordinary call. The body of an `async` function is compiled once
   and needs no points where it can go on.
3. A future that waits inside a `join`, a `select` or a stream owns a
   stack: its frames and their slots, moved out of the executor. The
   stack is an ordinary tuple of the store. The limits of the store
   count it, and the release of the store frees it, without a new kind
   of payload and without recursion.
4. A switch moves the values of a stack between the store and the
   executor. It costs as much as the frames of the child have slots. In
   return a stack has no owner outside of the store, and its memory
   counts toward the limit of the session.
5. There is no second limit on frames. Each stack ends at the limit of
   the executor, and all stacks together at the memory of the store.
6. Order. `join` starts its futures in written order, and `select` polls
   its branches in written order. After that a future goes on when its
   wait has ended. The plan promises the order of polls. It does not
   promise which of two real timers ends first.
7. A host function that waits starts its work and gives a future back.
   The arguments are checked and copied at the call. The engine blocks
   in one place only, when no future can go on, and Ctrl-C is seen
   there.
8. `select` holds its futures and does not take them. A loser with a
   name goes on later where it stopped; a loser without a name ends
   after the arm. A future that has given its result is skipped. If all
   have ended, the default arm runs, or the result is `()`.
9. A stream owns the stack of its step. `next()` points at the step and
   locks the stream until it ends or is dropped. A `next()` that is
   dropped while it waits leaves the step with the stream, and the next
   one goes on with it.
10. One way out. An error, a panic, the budget, Ctrl-C and a `drop` all
    release the first stack, and with it its lists and their children.
    Nothing stays in the store.
11. No wait can be below Rust code. The interpreter is entered where a
    run or a slice starts, and where a comparison goes on after the step
    of an adapter; no operation enters it. `.await` and `select` compile
    only in an `async` body, and such a body starts only by `.await`,
    `join`, `select` or the step of a stream. So a comparison function,
    the step of an adapter and a `Display` function are never on a stack
    that is moved.
12. The proofs that are no longer needed go: the one for `async`
    closures as arguments, the one for a `select` that never waits, and
    the last part of the one for streams. A closure in a local that is
    only called and awaited keeps its direct call, and so does
    `f(x).await`. A stream on a local keeps its form without an entry.
13. Meaning. The legacy VM decides values, output, order of calls, error
    texts and positions. The deliberate differences:
    - After a waiting `next()` has been dropped, the legacy VM loses the
      result of the wait, and the body fails with "Type `empty` is not
      supported as try operand". On the engine the body goes on. If such
      a step is continued by `resume(v)`, `v` is not read.
    - A `clone` of a stream while one of its steps waits is an error,
      "Cannot clone a stream while one of its steps waits". The legacy
      VM copies the frames.
    - As ADR 0507 decided for generators, a body that reads its `yield`
      after `next` gets `()`. The legacy VM gives an internal value that
      prints as `<empty>`.
    - `join` and `select` nest deeper than 32.
    - Two operands of a `join` or `select` that are lists themselves and
      wait make the legacy VM leave the outer list before it starts the
      operands after them. What stands beside that list runs first. The
      engine starts all operands of a list in one turn.
    - A budget that runs out inside of a `join` or `select` gives the
      text of every other function, "halted: N work units exceeded",
      without a position, as a budget that runs out elsewhere on both
      engines. Here the legacy VM says "Exhausted the budget it was
      given" and names the position of the `join` or `select`.
    - No type name is printed with a leading `::`, with the exceptions
      of ADR 0507.
    - An `async` closure keeps two differences that every closure has on
      the published engine: a wrong number of arguments is counted
      without the captured values, and a closure can be read after a
      call that the legacy VM treats as a move.
14. A repair beside it: in a run by slices, a call with a wrong number
    of arguments gets the kind of its text. It was filed as a wrong
    type.
15. Not in this record, each with today's refusal at compile time: a
    future or a stream as a value in a session or in the settings file,
    the functions `next` and `resume` of a stream by path, and a `main`
    that yields.
16. Cost.
    - The gate, its limits and its cumulative cap do not change.
    - The program `42` is counted once per side. The record stops if it
      rises by more than 0.2%. The base takes 31,545,908, the pilot
      31,590,144 (+0.14%).
    - A loop without an `.await` inside of an `async` function costs
      what it costs today, with native code off and on. A rise over 1%
      stops the record.
    - `f(x).await` may not cost more than today. A step of a stream on a
      local may cost 2% more. The pilot measured 5,953 before and 6,042
      after; the shared comparison of values now reads a future too.
    - No program of the scale control may take longer than on the legacy
      VM, or end where the legacy VM does not.

## Controls

1. The legacy answers are frozen and sealed: 1,939 programs, with the 41
   that the tests of the published engine expect to be refused. All run
   with native code off and on, and once more in a build with the
   internal checks. Each difference is one of Decision 13. For 16
   programs the legacy answer holds an address and changes with each
   run; there only the address may differ.
2. The same under load, with other programs on every processor.
3. A program with waiting stacks in a list, a `select` and a stream is
   stopped at every instruction, by cancelling and by its end. Nothing
   may stay in the store. Every allocation of such a program fails once,
   with the same result.
4. Ctrl-C ends a program within a second while all its futures wait. A
   side effect that would follow a cancelled wait does not come.
5. Scale: 1,000 chains of 1,000 calls in a `join`, 100,000 futures in a
   vector, a chain of 100,000, 100,000 rounds of a `select` with a named
   future, nested lists 100,000 deep, 200,000 steps of a stored stream.
6. A program for each way from Rust to a script function (Decision 11),
   and the compile error for an `.await` in each.
7. Unchanged programs. The compiled code of every program of the replay
   corpus without `async` is byte for byte that of the published engine.
8. The suites of the library (with `doc` too), of the roots and of the
   adapters, the contracts, and `cross` with a witness for the new type
   name.
9. Each departure from this plan stands under "Departures" in the
   Results.
10. One complete final, after the checks of the signed commit that ADR
    0507 had.
