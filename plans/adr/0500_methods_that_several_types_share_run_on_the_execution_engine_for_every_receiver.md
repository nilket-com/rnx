# ADR 0500: Methods that several types share run on the execution engine for every receiver

Status: Proposed

Base: published 41bc5b5c (ADR 0499).

## Problem

1. Five method names belong to more than one type: `pop` (vectors and
   byte strings), `clear` (vectors, objects, byte strings and strings),
   `insert` and `remove` (vectors, objects and byte strings) and
   `reserve` (byte strings and strings). The engine runs few of these
   calls. A survey of 225 programs, the five names on seven kinds of
   receiver in up to seven forms, has 42 that run on the engine. 25 of
   those call a method of a script's own type. `[1, 2, 3].pop()` on a
   local vector is refused, and so is every one of the five on a
   parameter that holds a builtin value.
2. The refusals have three causes.
   - A body is missing. The engine has none for `pop` and `clear` of a
     vector, for `clear` of an object, and for `pop`, `insert` and
     `remove` of a byte string.
   - A body exists but is offered only to a receiver whose type the
     compiler knows: `insert` and `remove` of an object, `clear` of a
     string and of a byte string. `insert` and `remove` of a vector
     exist only as `Vec::insert(v, …)`.
   - `VecDeque` provides `insert`, `remove` and `reserve` in the default
     context. The engine has no deque, so a call with an unknown
     receiver is refused although no program on the engine can hold one.
     `reserve` has both of its bodies and is refused for this reason
     alone.
3. The dispatch at run time itself needs no change. `dynamic_method`
   admits a site only when each type that can reach it has a certified
   body or provably has no such method. It looks for a native method
   first, then for the script's method, and then gives the legacy VM's
   error for a missing method. It checks the number of arguments when
   the call runs.

## Decision

1. Scope. The fourteen pairs of a name and a type in point 1 of the
   Problem run on the engine in the method form, `x.pop()`, with any
   receiver. The nine pairs of vectors, objects and strings also run as
   a path, `Vec::pop(v)`, and as a function taken as a value. Six of
   them do so today, and `pop` and `clear` of a vector and `clear` of an
   object are added.
2. Not in this record, each with today's refusal:
   - `extend`. For a vector it takes anything that can be iterated,
     while the vector is being written, so it needs rules of its own for
     aliases, for errors in the middle and for the budget.
   - `capacity` with an unknown receiver. A vector of the engine does
     not have the legacy VM's capacity.
   - The path form of the methods of a byte string, such as
     `Bytes::pop(b)`. All of its methods lack it, and it is one record
     for all.
   - A value of `VecDeque`, `HashMap` or `HashSet`, and `collect` into
     one.
   - Byte strings in a session.
3. `VecDeque` is a type without a representation, as `HashMap` and
   `HashSet` are.
   - It joins `RESERVED` and `UNREPRESENTED` in
     `execution/receiver_domain.rs`, so no script type of another
     context can take its hash. It also joins the list of types that a
     host cannot enroll as its own, in `function/host/opaque.rs`, where
     it is missing today.
   - The map shows for each way a value enters the engine that it cannot
     be a deque: a constructor, `collect`, a result or an argument of a
     host function, a value kept between programs, a constant and an
     enrolled host type. If one can, the record stops here.
   - The exclusion holds for every method name, as it does for the two
     hash collections. So a host that adds its own `get` to `VecDeque`
     no longer causes a refusal of `x.get(0)`.
     `collection_get_vec_deque_protocol_is_not_a_named_provider` asserts
     that refusal today. It is changed to assert the admission, and a
     second assertion beside it keeps the refusal for a `get` that a
     host adds to a type that a value can have.
   - A later record that adds a deque to the engine removes the
     exclusion first. The comment in `receiver_domain.rs` says so
     already.
4. One path. A call of one of the five with a receiver of unknown type
   goes through the dispatch at run time. The refusals before it, for a
   name that types share and for a wrong number of arguments, are
   deleted for these names. The number of arguments is then checked when
   the call runs, after the operands and after the receiver's type has
   been found to have the method.
   - A call whose receiver the compiler knows keeps its direct path
     where it has one, for a call with the right number of arguments.
     With a wrong number it takes the dispatch.
   - A method of the same name on a script's type changes nothing for
     the builtin types. Today it withdraws the body of a string, which
     must not happen for `clear` and `reserve`.
   - A field that holds a function is no method: `#{pop: || 5}.pop()` is
     a missing method.
5. The check of the context. Each of the fourteen pairs is bound to the
   registration of the standard module, as the methods are that the
   engine has today. In a context where it is missing, replaced or
   registered twice, the site is refused, and a supplied runtime that
   differs is an error before anything runs. The map names the record
   that holds the evidence for each pair. `pop` and `clear` of a vector
   and `clear` of an object have none yet.
   - A method is registered under two keys, that of the qualified name
     and that of the method, one after the other, and an installation
     can fail between them. For the nine pairs with a path form the map
     names the key that the method, the path and the function value each
     use. A conflict at either key, or an installation that stopped
     after the first, refuses every use that depends on that key, and a
     supplied runtime is compared under the same keys. The map says for
     each pair whether a use depends on one key or on both, and why that
     is enough.
   - None of the five produces a byte string. So a program without one
     needs only the registration of the method itself on `Bytes`, and
     not the complete byte record of 0492: `[1, 2].pop()` runs in a
     context where another method of `Bytes` was replaced, and in one
     without the module of byte strings.
   - A registration without evidence on a type that a value can have
     refuses the site. A type that provably has no such method does not,
     and gives the error for a missing method.
6. Meaning. The legacy VM decides, and these points are fixed here:
   - The order in the dispatch, for every receiver: the operands are
     evaluated, with their effects; then the receiver's type has no such
     method; then the number of arguments. The type is found for a moved
     receiver too.
   - The order in the body of a builtin type, after that: the receiver
     was moved, or is in use; the arguments from left to right, each
     one's type and range; the bounds. This is no rule for a script's
     own method, which runs with a moved receiver and fails only where
     it reads it. So `v.insert(9, 256)` on a byte string of three is the
     error for 256, and a moved string without a method `pop` is "no
     method `pop`" and not a moved value.
   - Results. `pop` gives an `Option`. `insert` gives the previous value
     as an `Option` for an object and unit for the other two. `remove`
     gives an `Option` for an object, and the element itself or "Index
     out of bounds" for the other two. `clear` and `reserve` give unit.
   - `insert` accepts an index equal to the length. It stores a moved
     value in a vector or an object without an error, since it does not
     read it. For a byte string the value is converted, and a moved
     vector there is "Expected number type, but found `std::vec::Vec`".
   - While an iterator reads the receiver, also inside `for`, each of
     the fourteen bodies is "Cannot write the receiver: it is being
     read", also when it would change nothing. A missing method and a
     wrong count come first, and a script's own method is not affected.
   - The receiver is read before the arguments.
     `v.insert({ v = [7]; 0 }, 1)` changes the first vector, as another
     name of it shows. `v.remove(v.pop().unwrap())` finds the vector
     after `pop`. `v.insert(0, v)` makes a cycle.
   - Every name of the value sees the change. A constant is copied at
     each use, so the change to it is lost.
   - `clear` keeps the capacity of a string and of a byte string.
     `reserve` on a string and on a byte string has the errors it has
     today.
   - A byte is stored as a byte. The value that `pop` and `remove` of a
     byte string give has the type that indexing gives.
7. Resources.
   - `pop` and `remove` move the element out without a second reference.
     `clear` releases the elements in the order of the legacy VM, which
     a script can observe only through what stays reachable, and without
     recursion: a vector that is nested 100,000 deep is cleared, and so
     is one that contains itself.
   - An `Option` is an entry of the store, `None` too. So `pop`, and
     `insert` and `remove` of an object, can fail at the limit of
     entries although the receiver does not grow. The result is admitted
     before the receiver changes, as `insert` and `remove` of an object
     do today.
   - `insert` is checked against the limits of the store before anything
     changes. A failure of any of the five leaves the receiver, the
     store's live entries and its payload as they were. What `clear`,
     `pop` and `remove` free is credited to the store.
   - To take the last element and to form the result costs `pop` a
     constant amount. If the script drops that result, the release of a
     nested value costs what it holds. `clear` costs an amount linear in
     what it releases. `insert` and `remove` move the elements after the
     index, as on the legacy VM.
   - Each call takes its share of the budget as the methods of today do.
     The map gives the figure for `clear`, whose work depends on its
     size, and compares it with `Object.insert` over an existing value.
8. Native code. A native region treats a call of one of the five as it
   treats a call of any other certified method of a builtin type today.
   The map says what that is. No new operation is compiled.
9. Deleted code. The refusals of Decision 4 and `single_provider_name`,
   if no other name needs it. The map names each special case that
   stays, with the reason.
10. Cost.
    - The gate, its limits and its cumulative cap do not change. The map
      names the scored bodies that change, with the reason. One that
      changes without being named stops the record.
    - Startup is measured as in 0493, once per side. The record stops if
      500 times the candidate's instructions exceed 501 times the
      base's, which is 0.2%. The last count is 31,599,190 Ir.
    - The eleven small loops of 0493 run again before the gate, with
      their limit of 1%, and the four of 0498 with theirs of 2%.
    - Counted at 10,000, 20,000 and 40,000 elements on the candidate:
      emptying a vector and a byte string with `pop`, and `clear` of a
      vector of small vectors and of an object. From the second to the
      third size each may grow by at most 2.2 times its growth from the
      first to the second.
11. Tests. The stock legacy binary, 6aa26391, decides, frozen before the
    edit: value, output, exit, error text and position. A frozen result
    that is a compile error is accepted only for a program that is meant
    to have one. Every test of an admitted program asserts that the
    engine ran it. Every program runs in both native requests, those of
    `tests/` and the tracked files too.
    - Receivers: every type that the engine represents, in a local, a
      parameter, a field, an element, a tuple, an `Option`, a closure's
      capture, a constant, and as the result of a call and of a host
      function; and a site that sees several types in one run, with a
      script type among them.
    - Arguments: each wrong type for each position, wrong counts from
      zero to four, -1, the largest `i64` and `u64`, 255 and 256, moved
      values, the receiver itself, and arguments that write the
      receiver's name or call another of the five on it.
    - State: empty, one element, the length and one more, moved,
      captured by a closure, held by a live iterator of each kind, in a
      cycle, with other names, nested 100,000 deep.
    - Forms: method, path, value, and value stored, passed, captured and
      never called; the same names as methods, fields and free functions
      of a script; and the path form with a wrong receiver.
    - Objects: insertion over an existing key, removal from the middle
      with the order of the rest, and both sides of the size at which
      the engine adds an index.
    - Script methods: a script type's own method of each name, with a
      moved receiver that the body does not read, and with one whose
      field it reads.
    - Context: each of the fourteen providers missing, replaced and
      registered twice, under each of its keys alone and with an
      installation that stops between the two, at compile and in a
      supplied runtime, with a counter that shows no effect; a host that
      adds one of the names to a builtin type without it, to a type of
      its own and to `VecDeque`; a host that enrolls `VecDeque` as its
      own type, which is refused.
    - Failure: a store too small for each growth; a store at its limit
      of entries, for `pop` of a vector and of a byte string and for
      `insert` and `remove` of an object, each with an empty receiver,
      with one that has elements, and with a key that is there and one
      that is not; and a failure injected at each allocation, with the
      receiver, the live entries and the payload after it.
    - Sessions: each of the five on the three front ends and in a
      notebook. The default context provides all five names for byte
      strings, which a session refuses. The map says for each builtin
      receiver which calls run in a session today, which will, and with
      which position the others are refused.
    - Embedders: the documentation inventory of
      `compile/context/embedding_inventory.rs`, whose list of admitted
      methods changes. The pilot is tested with the `doc` feature, which
      0499's was not.
    - Inherited programs: the 683,117 that 0499 compared and its 819
      keep their results. The map lists each that names one of the five
      and changes its engine.
    - A test that used one of the five only to get a refusal uses a
      method that is still refused instead. The map lists them.
12. Hosts. Nano builds, gates, runs the corpus and runs one complete
    final, the record's only final. The docs successor runs before
    publication.
13. Next. `extend` for vectors and byte strings. Then the settings file,
    which is row 9 of the retirement and can lose its legacy VM before
    the larger rows, and the other functions of the standard library
    that the engine lacks, by family.

## Controls

1. Map. Before any edit, Claude writes, on 41bc5b5c:
   - the frozen results and routes of Decision 11;
   - for each of the five names, every place where the compiler resolves
     it, in each form, and what happens there in a file, in `rnx eval`
     and in a session;
   - for each pair, the body on the engine, the evidence for its
     provider, and the order of its checks beside the legacy VM's;
   - the proof of Decision 3, way by way;
   - a pilot in scratch, with the list of scored bodies that change, the
     startup count, the small loops and the counts by size, so that the
     cost is known before the map is accepted;
   - the change surface, file by file, the gate's declarations, the
     identity changes, the naming delta, the Miri pins, the test counts,
     the stack frame of each function that lowers a call, and the routes
     of the core examples;
   - every recorded hash of a file that changes, and every table,
     fixture, list and ignored contract whose rows or summary would
     change.

   If a part turns out to need more than the map can show safe, the map
   says so and names the smallest part to leave out. Both reviewers
   accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 11 passes in both native
   requests. A program that leaves the engine, a refusal that moves
   outside the map's list, a result that differs from the oracle, or an
   effect that is lost or repeated stops the record.
3. Compiled code. A program that names none of the five compiles to the
   same instructions, pools, source positions and host descriptions as
   on 41bc5b5c, by 0491's digest. The map lists the programs whose
   digest changes only because `VecDeque` no longer counts.
4. Contracts. Before the hand-off, all 56 shared contracts of
   `rune-suite` pass, and then `wrong_arity` alone with nothing beside
   it.
5. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal 41bc5b5c's.
6. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision 41bc5b5c`.
7. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
