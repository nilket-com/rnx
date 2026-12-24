# ADR 0499: Byte strings are built from and converted to strings and vectors on the execution engine

Status: Proposed

Base: published 45d653f2 (ADR 0498).

## Problem

1. Since 0493 a byte string may come from a literal or a host function
   and live anywhere in a program on the engine. A program that builds
   one from nothing or from a vector, or that turns one into text, still
   goes to the legacy VM: `Bytes::new`, `Bytes::with_capacity`,
   `Bytes::from_vec` and `String::from_utf8` are refused with `Native`,
   `as_bytes` with `Method`.
2. `String::into_bytes` runs on the engine only where the compiler can
   see that its receiver is a string. For a parameter, a field, or the
   text that `fs::read` returned, it is refused with `Method`.
   `String::into_bytes(s)` and the function taken as a value are refused
   with `Native`.
3. `String::from_utf8` returns a value of a type the engine does not
   have, `std::string::FromUtf8Error`. On the legacy VM a script can
   print it with `{:?}`, match on it, store it and return it. It has no
   methods, no `==`, no `{}` and no JSON form, and each of these is an
   error that names the type.
4. The engine has an operation called `FromVec` already. It is the error
   that `b.from_vec()` gives for a byte string as the receiver, and it
   is not a constructor.

## Decision

1. Scope. Six functions: `Bytes::new`, `Bytes::with_capacity`,
   `Bytes::from_vec`, `String::from_utf8`, `String::as_bytes` and
   `String::into_bytes`. Each runs in every form the legacy VM accepts:
   as a direct call, for the two methods also as `s.as_bytes()` with any
   receiver, and as a function taken as a value. One record, since all
   six need the same check of the context and only one needs a new
   value.
2. Not in this record, each with today's refusal:
   - `extend`, `pop`, `insert`, `remove` and `reserve` on a byte string,
     and the qualified form of the other methods of `Bytes`, such as
     `Bytes::len(b)`. `Vec`, `String`, `VecDeque` and `Object` provide
     some of these names too. The records after this one give the shared
     names one dispatch at run time, instead of one more case for byte
     strings.
   - Sessions. A byte string has no representation in a binding there.
3. The check of the context. Each of the six makes a program one that
   produces byte strings or reads them, by 0492's Decision 3. Naming one
   needs the complete record of the context, and the runtime is checked
   before anything runs. Naming includes a call with a wrong number of
   arguments, a dropped call, a value never called and a branch that
   never runs, as long as it is compiled.
   - The complete record covers today only `into_bytes` among the
     providers of `String`. `as_bytes` and `from_utf8` join it, bound to
     their own registrations. In a context where one of them is missing,
     replaced or registered twice, its use is refused as today, at the
     same position and with the same text. A supplied runtime that does
     not match is an error before anything runs, and not a refusal of
     the compiler.
   - Naming means a use that resolves to one of the six standard
     providers: through a path or an alias of it, as a value, or at a
     site resolved at run time whose possible providers include one of
     the six. A script's own method of the same name is no evidence.
   - The four free functions can be written as methods too, since the
     legacy VM finds them by the type of the receiver:
     `"ab".from_utf8()` is a wrong type, `"ab".from_utf8(b"ab")`,
     `b"ab".new()` and `b"ab".with_capacity(4)` have a wrong number of
     arguments, and `b"ab".with_capacity()` is no number. None can
     succeed. The map lists these sites with their route today and the
     legacy VM's text and position. One that the engine admits has the
     same check of the context and of the runtime as the function,
     before anything runs.
   - The three functions of `String` are bound each to its own
     registration, under the method's key and under its qualified alias.
     The constructors of `Bytes` have two such keys as well. The map
     says which of them the byte record covers today, and a use through
     either key is refused when that one is missing or replaced. The
     byte record of 0492 stays complete without them, so a context that
     lacks one of the three loses only the programs that use it.
   - The scan for byte literals and the name `into_bytes` only decides
     whether the compiler collects facts about receivers. It neither
     grants nor suppresses the check of the context or of the runtime,
     nor the refusal in a session.
   - A program that runs on the engine today, such as one with
     `into_bytes` on a known string, keeps its outcome. The map pins it.
4. Receivers. `as_bytes` and `into_bytes` are resolved at run time when
   the receiver's type is not known. The compiler admits the site when
   each type that can reach it either has the certified provider or
   provably has none, as for other methods today. `String` is the only
   type of the contexts that `rnx` ships that provides either name. The
   scan of a context for other providers stays: one on another type
   vetoes the site, and a script type with a method of that name follows
   today's rule, also when its method returns something else. A receiver
   of another type gives the legacy VM's error at the call.
   - A known receiver keeps its behavior for `into_bytes`. Its path may
     change under Decision 9.
5. Meaning. The legacy VM decides, and these points are fixed here:
   - `Bytes::with_capacity` converts its argument to `usize` first and
     then allocates exactly that capacity. `Bytes::from_vec` takes its
     vector before it converts the elements in order, so every other
     name of the vector has lost it, also when an element is not a
     number or does not fit in a byte. The first bad element gives the
     error.
   - `as_bytes` reads the string and copies it. `into_bytes` takes the
     string. `String::from_utf8` reads the byte string, copies it, and
     leaves it as it was. A result never shares its content with the
     argument. `as_bytes` gives a capacity equal to the length, and so
     does `from_vec`. `into_bytes` keeps the capacity of the string, in
     every form: 42 after `String::with_capacity(42)` and one byte,
     where `as_bytes` gives 1. So it moves the buffer and never copies
     it.
   - A moved argument, and one that is in use, fail as on the legacy VM
     and before anything is allocated. `from_vec` checks an element's
     type before anything else, after it has taken the vector. So an
     element that was moved, such as a string, is "Expected number type,
     but found `std::string::String`", and never the error for a moved
     value.
6. The error value. `FromUtf8Error` becomes a value of the engine that
   is shared as on the legacy VM: two names of one error are one object.
   After `drop(e)`, `is_readable` and `is_writable` are false for every
   name, and a second `drop` is an error. `{:?}`, `type_name_of_val` and
   returning the value still work then, which differs from a
   `ParseIntError`.
   - A name that is left after a closure took the error behaves as after
     `drop(e)`: `{:?}` and `type_name_of_val` still work, by 0498's
     Decision 2.
   - `Type::of_val(e)` is the legacy VM's type value,
     `Type(0x36f7c7ffadc16225)`, equal for two errors and the same
     before and after a `drop` or a capture. The hash is not an address,
     so the tests do not mask it. The engine's `ParseIntError` is held
     as a host type with a nominal, and the map says whether this error
     can be too. If the form needs a new variant of the public `Type`,
     it has no payload, the map names it, and both reviewers decide on
     it by name. A payload would lengthen the comparison of every value,
     as the first candidate of 0498 did.
   - `==`, `!=`, `<`, `{}`, a call and `[e] == [e]`, `[e] == (0..1)` and
     `[e].cmp([e])` give the legacy VM's errors, which name the type.
     They do so after `drop(e)` or a capture too, and never report a
     moved value.
   - A host function that is given the error, alone or inside another
     value, moved or not, returns or raises what it does on the legacy
     VM. `fs::write(path, e)` returns "data must be String or Bytes",
     `fs::write(e, text)` raises the wrong type, and
     `json::stringify(e)` returns "cannot serialize
     ::std::string::FromUtf8Error (an external reference) at the value
     itself", or with the place in the outer value. For this only the
     description of the type crosses the bridge, never the error itself.
     A host function whose argument is converted to a Rust type refuses
     it.
   - `e is std::string::FromUtf8Error` stays the compile error "Missing
     item".
   - It is an entry of the store with the usual accounting. It keeps
     neither the bytes nor the position of the fault, since no script
     can reach them.
   - `{:?}` prints the type and an address,
     `<::std::string::FromUtf8Error object at 0x…>`. The address is not
     stable on the legacy VM either. The engine prints the same form,
     and the tests compare it without the address. The map says which
     address the engine prints, and that it does not reveal more than
     the one it prints for other opaque values.
   - Without an address it is `<::std::string::FromUtf8Error>`, as the
     result of `main` or as its error.
   - An embedder that reads the result of a program as a Rust
     `FromUtf8Error` gets the error it gets today for a `ParseIntError`
     of the engine. The map shows that no front end of `rnx` and no
     adapter does so. If one does, the record stops here, and the plan
     is revised.
7. Limits. Every allocation is checked against the limits of the store
   before it is made. `Bytes::with_capacity` distinguishes four errors:
   an argument that is not a `usize`, a capacity that overflows, an
   allocator that fails, and a limit of the store. The first three have
   the legacy VM's text: -1 fails to convert, a capacity over the
   largest `i64` is "Capacity overflow", and the largest `i64` is
   "Failed to allocate". The map fixes the order between them and the
   limit of the store, so that these three texts are the same with the
   default limits. Each copy is linear in the length. `from_vec`
   allocates one buffer of bytes, by the length of the vector.
8. Failure. An error in one of the six leaves the live entries of the
   store and their payload as they were before the call, except that
   `from_vec` and `into_bytes` have taken their argument where the
   legacy VM has.
9. Deleted code. A special case for `into_bytes` with a known string
   that the general path makes unnecessary is deleted, if the map shows
   that no scored path gets slower. The map names each one that stays,
   with the reason.
10. Cost.
    - The gate, its limits and its cumulative cap do not change. The map
      names the scored bodies that change, with the reason. One that
      changes without being named stops the record.
    - Startup is measured as in 0493, once per side. The record stops if
      500 times the candidate's instructions exceed 501 times the
      base's, which is 0.2%. The last count is 31,599,784 Ir.
    - The eleven small loops of 0493 run again before the gate, and a
      loop that costs over 1% more stops the record. So do the four
      loops of 0498, with its limit of 2%.
    - `as_bytes`, `into_bytes`, `from_vec` and `from_utf8` are counted
      at 1, 2 and 4 MiB on the candidate. From 2 to 4 MiB each may grow
      by at most 2.2 times its growth from 1 to 2 MiB.
11. Tests. The stock legacy binary, 6aa26391, decides, frozen before the
    edit: value, output, exit, error text and position. A frozen result
    that is a compile error is accepted only for a program that is meant
    to have one. Any other such program is rewritten before the results
    are sealed, since 108 observations of 0498 tested nothing for this
    reason. Every test of an admitted program asserts that the engine
    ran it.
    - Values: empty, one byte, NUL, bytes above 127, text of one to four
      bytes for each character, and each kind of invalid UTF-8: a lone
      continuation, a cut sequence, an overlong form, a surrogate and a
      value above the last code point.
    - `with_capacity`: 0 and positive integers of each type with
      `.capacity()` after it, in a program without a byte literal; -1,
      the largest `i64` and the largest `u64`; a float, a string and a
      boolean; and a tight limit of the store.
   - `from_vec`: integers of each type, 0, 255, 256 and -1, byte
     literals, a float, a boolean, a character, a string, a nested
     vector, a vector that contains itself, a moved element, a bad
     element at the start, in the middle and at the end, and a vector
     with other names, with a live iterator, captured by a closure and
     moved.
    - Arguments: each wrong type, wrong counts, moved values, and a
      value in use. With a live `s.chars()`, `s.as_bytes()` works and
      `s.into_bytes()` is an error. `into_bytes` takes the string from
      every name of it. `b.from_vec()` on a byte string keeps its error.
    - Forms: the free functions written as methods, beside a script type
      with its own functions of those names; direct, qualified with
      short and full paths and through an alias, and as a value, stored,
      passed, captured and never called; receivers from a literal, a
      parameter, a field, an element, a closure, a call and a host
      function; a script type with its own `as_bytes` and `into_bytes`;
      and a receiver of each builtin type that has neither.
    - The error value: every point of Decision 6 through two names,
      printed with `{:?}`, `{:#?}` and `dbg!`, alone, nested in a
      vector, an object and a tuple, matched, stored, moved, captured,
      returned from `main` as a value and as an error, through `?`,
      `unwrap`, `unwrap_or`, `is_err` and `is` with registered types,
      `clone`, compared with `==`, `!=` and `<`, alone and inside
      vectors, against a range and by `.cmp()`, with its type value,
      after a capture by a closure, held in a cycle, used as an operand,
      given to `json::stringify` and to `fs::write`, as each argument,
      alone, nested and after a `drop`.
    - Round trips: text to bytes to text and bytes to vector to bytes,
      also through the four functions of 0493 and `fs::write`.
    - Capacity: `.capacity()` of each result, from a string and a vector
      with spare room, through the known, dynamic, qualified and
      callable forms, with `is_readable` of the other name.
    - Independence: a change of the result does not reach the argument,
      and a change of the argument does not reach the result.
    - Context: each provider missing, replaced and registered twice, at
      compile and in a supplied runtime, with no byte literal in the
      program and with a counter that shows no effect.
    - Failure: a store too small for each result, and a failure injected
      in the middle of each allocation, with the store's live entries
      and payload after it.
    - Sessions: today's text and position for each of the six on the
      three front ends and in a notebook, also after an earlier effect
      in the same input.
    - Inherited programs: the 21,756 that 0496 pinned, the 305 of 0497
      and the 2,759 of 0498 keep their results. The map lists each that
      names one of the six and changes its engine.
    - Routes: every program in `tests/` and in the map of 0493 that
      names one of the six, with its engine and first refusal before and
      after. The twelve programs that 0493 left behind for `as_bytes`
      and `String::from_utf8` are among them.
    - A test that used one of the six only to get a refusal uses a
      function that is still refused instead. The map lists them.
12. Hosts. Nano builds, gates, runs the corpus and runs one complete
    final, the record's only final. The docs successor runs before
    publication.
13. Next. The method names that several types share, for every receiver.
    Then the other functions of the standard library that the engine
    lacks, by family, from a complete list. Both belong to the
    retirement of the legacy VM, before its file fallback can be
    removed.

## Controls

1. Map. Before any edit, Claude writes, on 45d653f2:
   - the frozen results and routes of Decision 11;
   - for each of the six, every place where the compiler resolves it, in
     each form, and what happens there in a file, in `rnx eval` and in a
     session;
   - every type that can reach a site of `as_bytes` or `into_bytes` with
     an unknown receiver, and the proof for each;
   - a pilot of the representation of the error value in scratch, with
     the list of scored bodies that change, the startup count and the
     small loops, so that its cost is known before the map is accepted;
   - the representation itself, and every place that must know it:
     printing, comparison, its type value, a capture, `is`, JSON, the
     bridge to the host, snapshots and the result of `main`;
   - the change surface, file by file, the scored bodies expected to
     change, the gate's declarations, the identity changes, the naming
     delta, the Miri pins, the test counts and the routes of the core
     examples;
   - every recorded hash of a file that changes, and every table,
     fixture and ignored contract whose rows or summary would change;
   - the base's startup count and its counts for the small loops.

   If a part turns out to need more than the map can show safe, the map
   says so and names the smallest part to leave out. Both reviewers
   accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 11 passes in both native
   requests. A program that leaves the engine, a refusal that moves
   outside the map's list, a result that differs from the oracle, or an
   effect that is lost or repeated stops the record.
3. Compiled code. A program that names none of the six compiles to the
   same instructions, pools, source positions and host descriptions as
   on 45d653f2, by 0491's digest.
4. Contracts. Before the hand-off, all 56 shared contracts of
   `rune-suite` pass, and then `wrong_arity` alone with nothing beside
   it.
5. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal 45d653f2's.
6. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision 45d653f2`.
7. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
