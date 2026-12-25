# ADR 0502: Vectors and byte strings are extended on the execution engine

Status: Proposed

Base: published 647d06ed (ADR 0501), whose product files are those of
cd648f60 (ADR 0500).

This plan was accepted once as 0501 (a027a5fc). Its map (8b245e8e) and
its candidate (afe914d2) were accepted too, and the signed change then
failed its final, since the gate itself refused nano's updated C
library. ADR 0501 repaired that. Nothing in the decisions below has
changed since. The map was made on cd648f60, and it stays the map of
this record.

## Problem

1. `extend` belongs to two types that the engine has, `Vec` and `Bytes`.
   The engine has no body for either, so it refuses every program that
   calls the method on one of them. The survey has 7,372 programs: 19
   kinds of receiver, 68 arguments and six forms of the call. On the
   legacy VM 906 of them succeed and 6,466 end in an error. 201 run on
   the engine, all with a receiver of a script's own type. None of the
   2,716 with a vector or a byte string does.
2. The two methods share only their name.
   - `Bytes.extend` takes a byte string and copies it.
   - `Vec.extend` takes anything that can be iterated. It holds the
     vector for writing while it asks the argument for an iterator, and
     then for each element, and it appends each one before it asks for
     the next. The argument can run closures of the script meanwhile. So
     a script can observe the held vector, and the elements that are
     there when an error ends the call.
3. The engine has both parts already. `sort_by` holds a vector for
   writing while closures run, and a `for` loop draws from every
   iterable value that the engine can represent. A chain of adapters,
   such as `[1, 2].iter().map(|x| x * 2)`, is different: the engine runs
   it only where it is written in place, as in `for x in …` or before
   `collect`, and has no value for it.
4. 0500's Results name `capacity` together with `extend`. It is a record
   of its own, see Decision 12. The engine reserves room for at most
   eight elements, so `Vec::with_capacity(10).capacity()` would be 8
   where the documentation promises at least 10. That is a question
   about how every vector grows, and has nothing in common with
   `extend`.

## Decision

1. Scope. `x.extend(y)` runs on the engine with any receiver.
   `Vec::extend(v, y)`, as a path and as a function taken as a value,
   does too. The arguments are:
   - every value that the engine can represent, one that cannot be
     iterated included, since that is an error when the call runs;
   - a chain of adapters written in place as the argument, if a `for`
     loop takes the same chain today.
2. Not in this record, each with today's refusal:
   - An argument that the engine refuses in a `for` loop too: `chain`,
     `keys`, `values`, an adapter chain that is stored or passed on, and
     a generator that is passed on.
   - A chain in place where the argument is needed as a value: with a
     receiver that can be a script's type with its own `extend`, and
     with `Vec::extend` taken as a value.
   - `Bytes::extend(b, c)` as a path or a value. All methods of a byte
     string lack that form, and it is one record for all.
   - `extend` of `HashMap`, `HashSet` and `VecDeque`, which the engine
     cannot represent, and byte strings in a session.
3. One path. A call with a receiver of unknown type goes through the
   dispatch at run time, with the rules of 0500's Decisions 4 and 5: the
   check of the context for each of the two pairs, under each key that a
   form uses; the number of arguments checked when the call runs; and no
   refusal because two types share the name. A receiver that the
   compiler knows may take a direct path to the same body.
4. The vector is held for writing by the means that `sort_by` uses, and
   not by a second kind of hold. However the call ends, by its last
   element, by an error, at a limit, or because the execution is dropped
   in the middle, the hold ends with it, and the vector has exactly the
   elements that were appended until then. An execution that stops at
   its budget and can continue keeps the hold until it continues or is
   dropped. `sort_by` does not grow the vector that it holds, so four
   points are new:
   - An empty vector and one with a single element are held too.
     `sort_by` skips the hold for them, but `v.extend(v)` is an error
     for them as well.
   - Each append while the vector is held is checked against the store's
     limit of bytes, and it changes the total of the store and the
     charge of the vector together. At every point where the call can
     end, the charge of the vector is that of its buffer.
   - The room for the element, its edge and the work list is reserved
     before the element gets its new owner. So a failure leaves the
     element with the owners it had.
   - The hold can be the last owner of the vector. The receiver can be a
     temporary, and in `o[0].extend(…)` a closure of the argument can
     empty `o`. The vector then grows on and is released with the hold.
5. The elements are drawn by the code of the `for` loop. No second list
   of the types that can be iterated is written. The map names what the
   two share.
6. Meaning. The legacy VM decides, and these points are fixed here:
   - The order: the receiver and the argument are evaluated, with their
     effects; then the receiver's type has no such method; then the
     number of arguments; then the receiver was moved or is in use; then
     the argument. A chain in place is built with the argument, with all
     the checks of building it: that the source can be read, that a
     count is a `usize`, that a function can be called. So
     `x.extend([1].iter().skip(-1))` fails on the count also where `x`
     has no such method, and with a wrong number of arguments. Building
     a chain and drawing from it are two steps, and the checks of the
     receiver come between them. Nothing is drawn before the vector is
     held.
   - The result is unit. The argument stays usable. An iterator that was
     the argument is drained afterwards.
   - An argument that cannot be iterated is "Missing protocol function
     `INTO_ITER`" with its type, and a moved one of such a type too. For
     the others the text of a moved argument depends on its type:
     "Cannot read the value: it has been moved" for a vector, a tuple,
     an object, an option and a range, and "Cannot write the value: it
     has been moved" for an iterator, which fails only when its first
     element is asked for.
   - `v.extend(v)` is "Cannot read the receiver: it is being written",
     and `v.extend(v.iter())` is "Cannot write the receiver: it is being
     read". A closure that reads, changes, clones, prints or drops `v`
     during the call fails with the error of that access, at its own
     position. It may extend another vector. A chain over `v`, such as
     `v.extend(v.iter().map(…))`, reads `v` from its building on. So it
     is the second error too, also with `take(0)`, for an empty `v` and
     through another name of `v`. `v.extend(v.clone())` works, and so
     does a closure that returns `v` itself, which puts the vector into
     itself.
   - A closure that assigns to the name `v` changes the name and not the
     vector that is extended.
   - After an error in the middle, the elements before it are in the
     vector. A caller can see them where the vector outlives the
     program's failure, as a value of the host does.
   - `Bytes.extend` accepts only a byte string. Any other argument is
     "Expected type `std::bytes::Bytes`" with the type found, a chain in
     place with the type of its outermost adapter. A moved argument is
     the same type error, unless it is a byte string: then it is "Cannot
     read the value: it has been moved". `b.extend(b)` is "Cannot read
     argument 1: it is being written". It appends all or nothing.
7. Resources.
   - Each element is charged to the budget, as in a `for` loop, so an
     endless argument such as `0..` ends when the host's budget or the
     store's limit does.
   - The vector grows as with `push`. An argument's length is not
     trusted for a reservation.
   - `Bytes.extend` copies the bytes as a block, checks the store's
     limits before it changes anything, and is charged by the length of
     the argument.
   - An element that is a reference to a shared value gains one owner,
     as with `push`. A failure leaves no entry of the store without an
     owner.
8. Beside it. `for x in a` with a moved value of a type that cannot be
   iterated says "Cannot read the value: it has been moved" on the
   engine and "Cannot iterate over" with the type on the legacy VM.
   Decision 5 shares that code, so the text is corrected here if no
   scored body changes for it. Otherwise it stays as a follow-up.
9. Native code. A native region treats the call as it treats `sort_by`.
   No new operation is compiled.
10. Cost.
    - The gate, its limits and its cumulative cap do not change. The map
      names the scored bodies that change, with the reason. One that
      changes without being named stops the record.
    - Startup is measured as in 0493, once per side. The record stops if
      500 times the candidate's instructions exceed 501 times the
      base's, which is 0.2%. The last count is 31,491,238 Ir.
    - The eleven small loops of 0493 run again before the gate, with
      their limit of 1%, and the four of 0498 with theirs of 2%.
    - Counted at 10,000, 20,000 and 40,000 elements on the candidate: a
      vector extended by a vector, by a range and by a `map` in place,
      and a byte string extended by a byte string. From the second to
      the third size each may grow by at most 2.2 times its growth from
      the first to the second.
    - The map compares the count per element with that of the loop
      `for x in y { v.push(x) }`. The method may not cost more.
    - The map gives the largest sizes that pass under the default
      budget. None may be below the legacy VM's: 1,999,987 elements of a
      range, 999,992 of a vector that `collect` built before, and
      499,995 through `map(|x| x)`. The loop with `push` reaches
      1,999,998, 999,998 and 999,999 on the engine. Far above the budget
      the legacy VM ends in an error at the call, where the engine halts
      as it does for `collect`. That difference stays.
11. Tests. The legacy binary 6aa26391 decides, frozen before the edit:
    value, output, exit, error text and position. A frozen result that
    is a compile error is accepted only for a program that is meant to
    have one. Every test of an admitted program asserts that the engine
    ran it. Every program runs in both native requests.
    - Receivers: every type that the engine represents, in a local, a
      parameter, a field, an element, a closure's capture, a constant
      and a temporary; one that loses its other owners during the call;
      a script type with its own `extend`; a site that sees several
      types in one run; and a moved receiver of each kind.
    - Arguments: every iterable value and every kind that is none, empty
      and long, moved, drained in part, with elements that are
      themselves vectors, and the receiver itself in each way of point
      6. Each adapter in place, alone and two deep, with each error of
      building it, for a vector, for a byte string, for a receiver
      without the method and with a wrong number of arguments.
    - Forms: method, path, function value stored, passed and captured,
      and wrong counts from zero to three.
    - Closures in the argument that read, change, assign, clone, print
      and drop the receiver, that call `extend` on it and on another
      vector, that return the receiver, and that fail at the first, a
      middle and the last element. `?` in a closure returns from the
      closure only: `map(|x| x?)` appends the `Err`, and
      `filter(|x| x?)` fails since it is no `bool`. A vector that
      `sort_by` holds is the argument of `extend` in the comparison.
    - Context: each of the two providers missing, replaced and
      registered twice, and a method of another type at its key, before
      and after it, under each key, at compile and in a supplied
      runtime, with a counter that shows no effect; and a host that adds
      `extend` to a type of its own.
    - Failure: a budget that ends at each element, a store too small for
      each growth, and a failure injected at each allocation, for a
      receiver with other owners and for one without. After each, the
      vector has the elements that were appended, also where one of them
      is the vector itself, it can be written again, its charge is that
      of its buffer, and the store has no entry too many.
    - Sessions and embedders: what a session runs today and will run, on
      the three front ends and in a notebook, and the list of admitted
      methods in `compile/context/embedding_inventory.rs`, with the
      `doc` feature.
    - Inherited programs: the 683,936 of 0500 and its 1,357 keep their
      results. The map lists each that names `extend` and changes its
      engine.
12. Next. `capacity`, with the rule for how much room a vector reports
    and reserves. Then the settings file, row 9 of the retirement.

## Controls

1. Map. Before any edit, Claude writes, on cd648f60:
   - the frozen results and routes of Decision 11;
   - every place where the compiler resolves `extend`, in each form, and
     what happens there in a file, in `rnx eval` and in a session;
   - how the hold of `sort_by` and the drawing of a `for` loop are used,
     with the order of the checks beside the legacy VM's, and each way
     in which the call can end;
   - which chains in place are admitted, and why no admitted one can
     need its argument as a value;
   - a pilot in scratch, with the scored bodies that change, the startup
     count, the small loops and the counts of Decision 10. The pilot
     runs the shared contracts that dispatch methods, `object_methods`,
     `object_order`, `object_keys` and `dynamic_methods`, and the `doc`
     feature;
   - the change surface, file by file, the gate's declarations, the
     identity changes, the naming delta, the Miri pins, the test counts,
     the stack frame of each function that lowers a call, and the routes
     of the core examples;
   - every recorded hash of a file that changes, and every table,
     fixture, list and ignored contract whose rows or summary would
     change.

   If a part turns out to need more than the map can show safe, the map
   says so and names the smallest part to leave out. The chains in place
   are the first candidate. Both reviewers accept the map, and the
   Results cite its hash.
2. Differential. Every case of Decision 11 passes in both native
   requests. A program that leaves the engine, a refusal that moves
   outside the map's list, a result that differs from the legacy
   binary's, or an effect that is lost or repeated stops the record.
3. Compiled code. A program that does not name `extend` compiles to the
   same instructions, pools, source positions and host descriptions as
   on cd648f60, by 0491's digest.
4. Contracts. Before the hand-off, all 56 shared contracts of
   `rune-suite` pass, and then `wrong_arity` alone with nothing beside
   it.
5. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal cd648f60's.
6. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision 647d06ed`.
7. Carried over. Every file of the accepted candidate outside `tools/`,
   `ci/` and `plans/` is the same blob here. In `tools/` and `ci/` this
   record changes two files, `tools/column/fixed_route_policy.json` and
   `ci/data_consumers.json`, with the accepted declaration for
   `enrich_error`, whose number and base are the new ones. What else
   differs there from the accepted candidate is the repair of ADR 0501,
   as published. The engine, the helper and the installed program are
   byte-identical to the accepted candidate's: 9cac3578, 7fff618d and
   4b47c954. If one of them differs, every check is run again.
8. Final. The signed commit goes through the gate in the final's mode,
   with `rnx-final approvals`, before its final. One complete final on
   nano passes, the record's only final. The Results cite its export
   identity checks and gate rows.
