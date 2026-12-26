# ADR 0503: Capacity runs on the execution engine for every receiver

Status: Proposed

Base: published 2baa2ebd (ADR 0502).

## Problem

1. `capacity` belongs to three types that the engine has: `Vec`,
   `String` and `Bytes`. A survey has 48 programs: 13 kinds of receiver,
   each known to the compiler and as a parameter, the path and the
   function value for the three types, wrong counts, and moved, held and
   iterated receivers. 8 run on the engine: a string or a byte string
   that the compiler knows, a script's own method, and the forms of
   `String::capacity`. The other 40 are refused, among them every vector
   and every string in a parameter.
2. For what a program does to a string or a byte string step by step,
   the engine gives the legacy VM's numbers already: `new`,
   `with_capacity`, pushes, `reserve`, `reserve_exact`, `shrink_to_fit`,
   `clone` and `clear` are equal in the survey. Text that a library
   function builds is different:
   - A formatted string differs on the published engine.
     `format!("{}-{}", 1, "abc")` and the template with the same text
     have room for 8 on the legacy VM and for 5 on the engine, and
     `format!("{:>10}", 1)` for 16 and 10.
   - Others are behind the refusal of a receiver of unknown type today.
     On the legacy VM `12345.to_string()` has room for 8 with 5 bytes,
     and `"abcabc".replace("b", "xyz")` for 12 with 10.
3. Vectors differ step by step too, so admitting the method alone would
   give other numbers. Three differences are known from the code:
   - A vector grows by pushes to 1, 2, 4 and 8 elements on the engine,
     and to 4 and 8 on the legacy VM.
   - `Vec::with_capacity(n)` reserves room for at most 8. The
     documentation promises "at least the specified capacity".
   - `resize` with a plain value reserves exactly the length that is
     asked for. From 5 elements to 9 the legacy VM has 16.
4. The same limit of 8 hides an error.
   `Vec::with_capacity(1000000000000)` fails on the legacy VM with
   "Failed to allocate 16000000000000 bytes of memory", and the engine
   goes on.

## Decision

1. Scope. `x.capacity()` runs on the engine with any receiver, through
   the dispatch at run time of 0500 if the compiler does not know the
   type. `Vec::capacity(v)` runs as a path and as a function taken as a
   value. A receiver that the compiler knows to be a string or a byte
   string keeps its direct path.
2. Not in this record, each with today's refusal:
   - `Bytes::capacity(b)` and the other path forms on a byte string.
   - `HashMap`, `HashSet` and `VecDeque`, which have no value on the
     engine.
   - The direct path for a vector that the compiler proves. It is queued
     as a record of its own for all shared methods.
3. Which numbers are equal to the legacy VM's.
   - Equal: all that a program builds step by step, for each of the
     three types. That is `new`, `with_capacity`, literals, `push`,
     `insert`, `extend`, `resize`, `reserve`, `reserve_exact`,
     `shrink_to_fit`, `clone`, slices, `collect`, the conversions
     between the types, and everything that takes elements away. Each
     follows a rule of one line, Decision 4. A rule "at least" would
     leave every comparison of such a program without an expected
     result.
   - Not copied: room that only the Rust code of a legacy library
     function explains, as in `format!`, a template, `to_string`,
     `replace` and `sort`. The number there is at least the length, as
     the documentation promises. It is equal where the engine has it for
     nothing. Otherwise it is a difference, and the map lists each with
     both numbers and its reason. Such a number would bind the engine
     after the legacy VM is gone.
   - The tests pin all numbers as the engine's rules of today, not as a
     promise of the language.
4. The rules. A survey of 79 ways to make or change a vector shows them
   on the legacy VM, and two more compare the rules with the legacy VM
   at 93 lengths from 0 to 20,000: 32 ways for vectors, and 28 for
   strings, byte strings and slices.
   - Growth: the largest of a first size, twice the present room and
     what is needed. The first size is 4 for a vector and 8 for a string
     and a byte string. It holds for `push`, `insert`, `extend`,
     `resize` and `reserve`. `resize` of a vector with a value on the
     heap appends one by one, and so grows step by step.
   - A vector literal has the room that pushing its elements one by one
     gives: 4 for 3 elements, 8 for 5, 16 for 9. A string or a byte
     string from a literal has the length.
   - `clone` and a slice by a range have the length. The vectors inside
     a cloned vector are shared, and keep their room.
   - `collect` into a vector reserves the least number of elements that
     its iterator promises, but never more than 1,024, and grows from
     there. For a range, `iter`, `rev`, `map`, `enumerate`, `take` and
     `skip` the promise is the length, so 1,000 elements have 1,000 and
     5,000 have 8,192. The engine keeps the limit for its own sake: a
     promise is no measurement, and `(0..1000000000000).iter()` must not
     reserve what a script may never draw. For `filter`, `filter_map`,
     `flat_map`, `chars` and `split` it is less, and a chain adds up
     what its parts promise. `collect` into a string reserves nothing
     and grows as by pushes.
   - `pop`, `remove`, `clear` and a `resize` to fewer elements keep the
     room.
   - `with_capacity(n)` has n.
   - A conversion that hands over the buffer keeps the room, as
     `into_bytes` does. One that copies has the length, as `into_vec`
     does.
   - `sort` and `sort_by` keep the room. This is a difference by the
     second point of Decision 3. The legacy VM keeps it for the lengths
     0, 1, 3, 4 and 9 to 16, and has the length for 2, 5 to 8 and 17 to
     32, by the number of its merge passes. The engine sorts in the
     vector's own buffer, and a second one would serve only this number.
   The map extends the list to every place in the engine that makes,
   replaces or changes a vector, a string or a byte string, native code
   and results of host functions included. A place where a number of the
   first kind cannot be made equal within the record is named in the map
   with its reason, and both reviewers decide about it.
5. One rule in one place. All growth of a vector goes through the
   function that computes it today, `Growth::next` in `heap/growth.rs`,
   or one beside it for more than one element. Compiled code that
   appends uses the same function, as today.
6. Real room. The number is the room of the vector's buffer, and is
   charged as such. No number is stored beside the buffer.
7. `with_capacity(n)` reserves n elements.
   - A size that cannot be represented is "Capacity overflow", as today.
   - An allocation that fails is the legacy VM's error, "Failed to
     allocate … bytes of memory".
   - An embedder's store limit is checked first, and a reservation above
     it is the store's error, before anything is allocated. Today such a
     call succeeds with less room. This is a change for embedders that
     set a limit. The default has none, and the map shows for each way
     that rnx runs a program, a file, `eval`, a session, the worker and
     the notebook, whether it sets one.
   - The memory is reserved and not written. The instructions of
     `with_capacity(n)`, counted for three sizes, do not grow with n.
8. Results and errors, as on the legacy VM. The number is a `u64`. The
   order is that of 0500: the operands; then a type without the method;
   then the number of arguments; then a moved or held receiver. A vector
   that `sort_by` or `extend` holds is "Cannot read the receiver: it is
   being written". One that an iterator reads can be asked.
9. The check of the context. The pairs of the method with `Vec`,
   `String` and `Bytes` are bound to the registrations of the standard
   module, under the rules of 0500's Decision 5. The map names the
   evidence for each pair, and under which key.
10. Cost.
   - The growth rule was tried on a pilot of one line. No row of the
     gate rises by more than 50 instructions, in 70 million, and
     `shared_rows` falls by 0.2 to 1.4 percent.
   - A vector of 1 to 3 elements that comes from a literal or from
     pushes holds 4 places, 64 bytes, where it holds 16 to 64 today. The
     legacy VM holds as many places. The worst case is a million rows of
     one element. Its peak resident memory on nano is 221 MiB on the
     legacy VM and 162 MiB on the engine today, and 201 MiB on the pilot
     of one line, where a push makes each row.
   - The map measures that peak for rows of 1, 2 and 3 elements, by a
     literal and by pushes, on the legacy VM, on 2baa2ebd and on the
     pilot. If one of them is higher on the pilot than on the legacy VM,
     the record stops here.
   - The map measures literals, `collect`, `sort`, `clone` and `resize`
     in instructions, for short and long vectors, and the startup of the
     program `42`.
   - No limit of the gate changes.
11. Cases. The expected results are frozen before any edit, from the
    legacy binary, and each is checked to be the case that is meant.
   - The 48 programs of the survey, and the numbers after each way of
     Decision 4 for the lengths 0 to 5, 8, 9, 16, 17, 100 and 5,000.
   - Chains of adapters whose least number depends on each part:
     `filter` then `map`, `filter` then `take`, `filter` then `chain`
     with a range.
   - Strings and byte strings: each way of Decision 3 that makes or
     changes one, for the same lengths, and each function of the
     standard module that returns one, from a receiver the compiler
     knows and through a parameter.
   - `sort` and `sort_by` at the lengths around each power of two up to
     128, for a vector that is full and for one with room to spare, and
     the vector that a failed `sort_by` leaves in a session.
   - Two and three ways one after the other, such as a clone that is
     pushed to, or `with_capacity(3)` and four pushes, which gives 6.
   - Vectors that go through a function, a closure, a field, a tuple, an
     `Option` and a host function, and that two owners share.
   - Loops with native code on and off that append 0 to 5,000 numbers,
     floats and booleans, to an empty vector and to one with room. Both
     settings give the same number at each length.
   - Failure: a store limit just below and at each reservation, and a
     failure injected at each allocation. After each, the vector has its
     elements and its charge is that of its buffer.
   - Context: each provider missing, replaced and registered twice, at
     compile and in a supplied runtime.
   - Sessions, `rnx eval` and the notebook, and the list of admitted
     methods in `compile/context/embedding_inventory.rs`, with the `doc`
     feature.
   - The inherited programs keep their results. The map lists each that
     names `capacity` and changes its engine.
12. Next. The settings file, row 9 of the retirement.

## Controls

1. Map. Before any edit, Claude writes, on 2baa2ebd:
   - the frozen results and routes of Decision 11;
   - every place that makes, replaces or changes a value of the three
     types, with the number today and on the legacy VM, and the list of
     differences of Decision 3;
   - every place that resolves `capacity`, in each form, and what
     happens there in a file, in `rnx eval` and in a session;
   - the memory and instruction counts of Decision 10;
   - a pilot in scratch, with the scored bodies that change. It runs the
     contracts that dispatch methods, `object_methods`, `object_order`,
     `object_keys` and `dynamic_methods`, the `cross` suite and the
     `doc` feature;
   - the change surface, file by file, the gate's declarations, the
     identity changes, the naming delta, the Miri pins, the test counts,
     the frames of the functions that lower a call, and the routes of
     the core examples;
   - every recorded hash of a file that changes, and every table,
     fixture and test that expects a number of bytes or of places, such
     as `tests/allocation_path.rs`.

   Both reviewers accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 11 passes with native code on
   and off. A result that differs from the legacy binary's stops the
   record, unless the accepted map lists it. A listed difference has the
   number that the map gives.
3. Compiled code. A program that does not name `capacity` compiles to
   the same instructions, pools, source positions and host descriptions
   as on 2baa2ebd, by 0491's digest. If the room of a literal or of
   `collect` needs another instruction, the map says which and why, and
   the reviewers decide.
4. Tests that expect a number. A test that counts bytes or places gets
   the number that follows from the rules of Decision 4, and the map
   derives each. No limit in a test is raised to make it pass.
5. Contracts. Before the hand-off, all 56 shared contracts of
   `rune-suite` pass, and then `wrong_arity` alone with nothing beside
   it.
6. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal those of 2baa2ebd.
7. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision 2baa2ebd`.
8. Final. The signed commit goes through the gate in the final's mode,
   with `rnx-final approvals`, before its final. One complete final on
   nano passes. The Results cite its export identity checks and gate
   rows.
