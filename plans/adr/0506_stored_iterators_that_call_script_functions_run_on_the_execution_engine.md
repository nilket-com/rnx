# ADR 0506: Stored iterators that call script functions run on the execution engine

Status: Proposed

Base: published bf0a577a (ADR 0505).

## Problem

1. An iterator with a script function runs on the engine only as a
   direct chain, such as `v.iter().map(f).sum::<i64>()`, which the
   compiler turns into one loop. The same iterator in a variable, in a
   struct, as an argument or as a result is refused, and the program
   goes to the legacy VM. In the survey for this plan, 1,740 of 2,541
   programs were refused for that.
2. The other methods of a stored iterator are refused too, also without
   a script function: `next_back`, `nth`, `nth_back`, `rev`,
   `size_hint`, `peekable` and `peek`, and the consumers on a receiver
   that the compiler cannot prove.
3. `skip` and `take` over text run only while the compiler sees every
   use of the value.

## Decision

1. Scope. All nine adapters (`map`, `filter`, `filter_map`, `flat_map`,
   `enumerate`, `chain`, `skip`, `take`, `peekable`) and `rev` are
   values of the engine. A program may store, pass, return, capture,
   share, nest and drop them, draw from them from both ends, and call
   every method of the traits `Iterator`, `DoubleEndedIterator` and
   `ExactSizeIterator` that the engine has for a direct chain, on proven
   and on unproven receivers. `into_iter` of an iterator gives the
   iterator itself. `Option.map` and `Option.take` get a body, since
   they share their names with adapters.
2. Representation. An adapter is one entry of the store: the tuple of
   its parts, and its kind. The parts are the source, the step function,
   the element that is ready, the function or count, and for `flat_map`
   the two inner iterators. `rev` is a view of its source from the back
   and has no parts. The source and the function stay the program's own
   values: a program can still draw from the source by its own name, and
   the adapter then goes on after that element, as on the legacy VM.
3. Steps. The store never runs script code. The compiler writes one step
   function for each kind of adapter that a program makes. A draw that
   finds nothing asks if its iterator waits for a step. If so, the
   program calls the step function and draws again. A step is an
   ordinary call, with the frames, the budget and the limits of one.
4. Where the question is asked. One pass, after all functions of a
   program are written, completes every draw: each `IterNext` and each
   `next`. It runs only if one of the functions can make an adapter, and
   in every session, where an earlier entry may have made one. A call of
   `map` or `take` on a value that the compiler cannot prove counts as
   such a function. The code of any other program is byte for byte what
   it was. No place that draws can be forgotten, since the pass looks at
   the written code. The interpreter's main loop and its sliced form for
   sessions keep their source text, because an edit there was measured
   to change the speed of every loop by 3 to 8%.
5. Locks and leases.
   - While its step runs, an adapter is locked. The lock is a value in
     the frame of the step, so a return, an error, an exhausted budget
     and Ctrl-C all end it. A function that reaches its own adapter gets
     the legacy errors, such as "Cannot write the receiver: it is being
     written". It may overwrite or clear the place that holds the
     adapter, and gets the legacy error if it drops the adapter itself.
     A view made by `rev` is locked together with the adapter it reads.
     `peek` draws the element ahead under the same lock, so a step
     function cannot peek its own iterator.
   - An adapter keeps the read lease that its source has on a vector, an
     object or a string. The lease ends when the adapter is dropped, or
     when a fused adapter (`map`, `filter_map`, the parts of `chain` and
     `flat_map`) has come to its end, as on the legacy VM.
6. Comparison. `[1, 2] == it` draws from `it` on the legacy VM, so with
   an adapter it runs script code. The comparison is put into an entry
   with read leases on the containers it is in, the step runs, and the
   comparison goes on where it was. The same for `!=`. Nothing is drawn
   twice. The frames of the program wait beside the executor until the
   step has ended, then the loop is entered again. In a session, an
   exhausted budget or an error releases the waiting comparison with its
   leases, and the error has the position of the comparison in the
   program.
7. Text. `skip` and `take` over text draw by themselves, since text
   needs no script code. The check that kept such a value inside its
   function is deleted.
8. Meaning. The legacy VM decides values, output, order of calls, error
   texts and positions. Three deliberate differences:
   - No type name is printed with a leading `::`, as in every record
     since the ruling of 0503.
   - A nest of more than 64 adapters works. The legacy VM can make it,
     but every use of it ends with "Value is nested too deeply to walk,
     limit is 64": each draw and each question for a length from 65
     levels on, a comparison from 63. On the engine a draw has a frame
     for each level and ends at the limits on frames and memory. Only a
     question for a length walks the nest without frames, so `len`,
     `size_hint`, and `enumerate`, `skip` and `take` read from the back
     keep the limit of 64 and its text. A comparison has no limit of its
     own.
   - A script function stays usable after an adapter has it, as it does
     today after a direct chain. The legacy VM moves it, so a second use
     there is an error. If a program drops a function that has captures,
     the next draw of the adapter gives "Cannot read the value: it has
     been moved". A function without captures is a plain value of the
     engine, and `drop` of it changes nothing, as today. A native
     function taken as a value is moved, as today.
9. One older difference is corrected: `len` of an inclusive range that
   has ended gives the ordinary error "Panicked: could not calculate
   length of range 2..=1" with its position, as the legacy VM does, and
   not 0.
10. Not in this record, each with today's refusal at compile time:
    - An async closure as the function of an adapter. It belongs to the
      record of async callbacks.
    - `collect` into `HashMap`, `HashSet` or `VecDeque`, and the
      iterators of these three. The engine has no such values.
    - `keys` and `values` of an object, `std::iter::once` and `empty` as
      sources, and any program with a generator.
    - `split` with a delimiter that is not proven, and `split` by a
      function. The adapters make them possible and the next record of
      text takes them.
    - The functions of an adapter called by path, such as
      `std::iter::Map::next(it)`, and the adapter methods by path, such
      as `std::slice::Iter::map(it, f)`. They belong to the record of
      functions by path.
    - The comparison functions by name, such as `eq` and `cmp`, and
      `Option.and_then` on an unproven receiver.
    - A program with an iterator in which a script type defines a method
      named `next`, `len` or `iter`. That rule is older than this
      record. The other 25 names of iterator methods may be defined by a
      script type.
    - Calls that the compiler sees to be wrong in a direct chain, such
      as `map(5)`, `map()` or `sum()` without a type.

    `for_each`, `zip`, `last` and other names that the legacy VM does
    not have give "no method" when they are called, as there.
11. Cost.
    - The gate, its limits and its cumulative cap do not change. The map
      names the scored bodies that change, with the reason.
    - The program `42` is counted once per side. The record stops if it
      rises by more than 0.2%. The last count is 31,506,478.
    - The loops of 0505 are counted on both sides, with native code off
      and on. A rise over 1% stops the record.
    - The question of Decision 4 costs a constant number of instructions
      at the end of a loop. It is counted as an inner loop of 0, 1, 3,
      1,000, 4,000 and 16,000 elements that runs often, in a program
      that holds an adapter and in a session. More than 600 instructions
      for one loop at any of these lengths stops the record.
    - A stored `map` may cost at most half of the legacy VM's
      instructions for each element.
12. The tool that checks exported builds gets a table of the source
    files that a record added and removed, in place of code for one
    record. Later records add a row.

## Controls

1. The legacy answers are frozen and sealed before the pilot is
   compared: the survey of 2,541 programs, 5,087 random pipelines with
   mixed reads from both ends, 344 cases of both reviewers (seq 60205
   and 60207), 2,728 around the depth limit, 4,132 with dropped parts
   and views, and 6,000 chains written in one expression over literals,
   locals, parameters, fields and results. All run with native code off
   and on. Each difference is one of Decision 8 or a budget that the two
   sides count differently.
2. Nests of 64, 65, 1,000, 100,000 and 1,000,000 adapters are made,
   drawn from, compared, printed, measured, collected and dropped. None
   may end the process.
3. Sessions. An error, a panic or an exhausted budget in a step, at
   depth 1 and 3, and in a comparison. The next entry draws from the
   same adapter, writes its source and compares the same containers.
   Both engines give the same, except for the published session wording
   of a missing method.
4. Unchanged programs. The compiled code of every program of the replay
   corpus (687,095 programs) that cannot make an adapter is byte for
   byte that of the published engine. The number of native regions of
   the gate's programs is the same before and after.
5. A test reads the written code of programs that hold adapters and
   fails if a draw has no question after it. It is shown to fail when
   one kind of draw is left out of the pass.
6. The suites of the library (with `doc` too), of the roots and of the
   adapters, the 57 contracts, and `cross` with a witness for the new
   type name.
7. Each departure from this plan stands under "Departures" in the
   Results.
8. One complete final, after the checks of the signed commit that 0505
   had.
