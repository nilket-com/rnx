# ADR 0489: Bytes is a method receiver on the execution engine

Status: Proposed

Base: published 5c604854 (ADR 0488).

## Problem

1. The execution engine compiles a method call on a receiver of unknown
   type by proving, before the program runs, what every possible
   receiver does with the name. `RECEIVERS` in `function/methods.rs`
   lists the possible built-in receivers. `Bytes` is not in it.
   `execution/receiver_domain.rs` lists it in `UNREPRESENTED` instead,
   as a type no value of an untyped receiver can have, and its comment
   says that adding a representation must first remove that exclusion
   and deal with every affected provider.
2. The record that admits byte values at run time makes that exclusion
   false: a byte string can then reach any untyped call. This record
   removes it first, on its own, so that a changed route has one
   possible cause.
3. Adding `Bytes` to the list and doing nothing else would send programs
   that never use a byte string back to the legacy VM. `Bytes` directly
   registers 20 names that a method call can find: 17 instance methods
   and the constructors `new`, `with_capacity` and `from_vec`, which are
   also stored under the receiver's hash. A name that any listed
   receiver provides without a certified adapter refuses the whole call.
   Claude and Gemini ran untyped calls of these names on a number, a
   vector, a string and script types with methods of that name, with
   0487's code, which 0488 did not change here:
   - Nine names run on execution today and would refuse: `is_empty`,
     `reserve_exact`, `shrink_to_fit`, `first`, `last`, `as_vec`,
     `into_vec`, `extend_str` and `from_vec`. For the last six, no other
     possible receiver has the method, so the call today is a proven
     missing method, such as ``no method `first` on `std::i64` ``, or a
     script's own method.
   - Nine already refuse with `Method`, because another type of the
     context provides the name without an adapter: `reserve`, `clear`,
     `capacity`, `pop`, `extend`, `insert`, `remove`, `new` and
     `with_capacity`. For `reserve` that type is `VecDeque`, so a
     context that has the strings and bytes modules without it runs an
     untyped `reserve` on execution.
   - `len()` and `push(v)`, with those argument counts and no script
     method of the name, compile to their own instructions, which test
     the receiver at run time and use no such proof.
   - A call with type parameters, such as `x.first::<i64>()`, looks up
     another key, which nothing registers. For those last six names it
     runs today as a missing method, but the check that lets it do so
     asks about the plain name, so listing `Bytes` would refuse it.
   - A script's own method runs on execution under every one of the
     names while the compiler can tell the receiver's type. When two
     script types share the name and the receiver is unknown, it runs
     for `is_empty` and the last six of the nine, and refuses with
     `Method` for the others.
   - Beside the 20, `Bytes` gets names from its traits: `clone`, `eq`,
     `ne`, `partial_cmp`, `lt`, `le`, `gt`, `ge`, `cmp`, `min` and
     `max`. In the default context an untyped call of each on a number
     already refuses with `Method`, except `clone`, which has its own
     instruction, and `cmp`, whose proof names its closing receivers and
     does not count `Bytes`.
4. No byte value can reach such a call yet: 0474 to 0488 admit byte
   strings only where their use is proven. The adapters this record adds
   are therefore reached by engine tests and by no program. That is
   deliberate. Their first programs come with the next record, which can
   then change admission alone.

## Decision

1. `Bytes` becomes a listed receiver:
   - It joins `RECEIVERS` and leaves `UNREPRESENTED`. `HashMap`,
     `HashSet` and the array iterator stay excluded.
   - Its hash stays reserved. No script or host type may take it, as a
     type or as an enum's parent. The list of reserved hashes is
     separated from the list of excluded receivers, and nominal
     admission uses the first.
   - The host still cannot pass a byte value in, and `Bytes` still
     cannot be enrolled as an opaque host type.
2. The context certifies the standard provider of `Bytes`, as it does
   for `Object`, `String` and the variants. The certificate covers the
   20 names of Problem 3 and the protocols `INDEX_GET`, `INDEX_SET` and
   `CLONE`, which the next record needs:
   - A method is certified only when the standard bytes module
     registered it in its present form, as a plain instance function or
     a plain constructor. Any other registration of the same name closes
     it, and an untyped call whose proof relies on that provider refuses
     before the program runs. `len()` and `push(v)` keep their
     instructions and use no such proof.
   - An adapter is chosen from this certificate and never from the
     presence of the default modules.
   - A runtime that does not hold the handler certified at compile time
     is refused, as for the other providers.
3. The nine names at risk get adapters, and an untyped call of one of
   them proves every listed receiver, `Bytes` included. A missing method
   keeps its text, its position and its place after the arguments'
   effects. Each adapter behaves as the legacy VM's method does on a
   byte string:

| Method | Result | Receiver |
| --- | --- | --- |
| `is_empty()` | whether the length is 0 | read |
| `first()`, `last()` | `Some` of the byte, or `None` when empty | read |
| `as_vec()` | a new vector of the bytes, as `u64` values, with capacity equal to its length | read |
| `into_vec()` | the same vector | taken: every other name of the bytes then reads a moved value |
| `extend_str(s)` | `()`, after appending the UTF-8 bytes of `s` | written |
| `reserve_exact(n)` | `()`. If there is room for `n` more nothing changes, otherwise the capacity becomes the length plus `n` | written |
| `shrink_to_fit()` | `()`, with capacity equal to the length | written |
| `from_vec()` | always the error that a vector was expected and bytes were found, moved or not | not accessed |

   - An untyped `is_empty()` with no script method of the name keeps its
     present instruction and its refusal of a wrong argument count with
     `Arity`. Its byte case goes into the cold function that instruction
     already calls, and the general length function does not change. The
     other adapters, and `is_empty` beside a script method, use the
     dynamic call.
   - `reserve` gets the same adapter as `reserve_exact` with the legacy
     VM's growth, for the contexts of Problem 3 where the call runs
     today.
   - The adapters of `String` for `reserve`, `reserve_exact` and
     `shrink_to_fit` stay limited to files without a script method of
     the name, as today, so those routes do not move.
   - The argument count is checked first. Then, apart from `from_vec`,
     the receiver's access is checked before an argument's type, and an
     argument's type before its access. `extend_str(1)` and
     `reserve_exact(-1)` on a moved byte string both report the moved
     receiver.
   - Capacities are the legacy VM's, since a script can read them. From
     `b"abc"`, `reserve_exact(1)` gives 4 and `extend_str("d")` gives 8.
     After `reserve(50)` the capacity is 53, and `reserve_exact(1)`
     leaves it.
   - Memory is charged by capacity. A call that fails a limit or a
     conversion leaves the bytes, the capacity, the charge and every
     name of the value as they were.
   - A wrong argument count, a wrong argument type, a negative or
     oversized count and a moved receiver each give the legacy VM's text
     and position.
4. No route moves and nothing is newly admitted:
   - In the standard file context, every program keeps its engine, its
     first refusal with span and kind, its output, exit and diagnostics.
     The nine refusing names of Problem 3 keep refusing in the default
     context. Apart from `reserve`, no adapter is written for them, nor
     for `len` and `push`, whose byte forms belong to the next record.
   - A byte string still refuses wherever it refuses today. The proofs
     of 0474 to 0488 and their private instructions stay as they are.
   - A program that contains none of the nine names, nor `reserve`,
     compiles to the same instructions, operands, constants and native
     choices as on 5c604854. So does a program whose only calls of these
     names have a receiver proven to be a script type with its own
     method. Where a program also makes an untyped call of the name,
     function numbers may shift, and the map lists what may.
   - A call with type parameters keeps its present proof under its own
     key. It is never sent to a plain adapter.
   - In a custom context, an untyped call may newly refuse only where
     `Bytes` provides the name, directly or through a trait, and the
     provider lacks the certificate of Decision 2 or an adapter. An
     example is `x.pop()` in a context with the bytes module and without
     `Vec`, `String` and `VecDeque`: it runs today as a missing method
     and will refuse. A refusal there is safe, since it comes before the
     program runs. Every other call keeps its route. The map lists the
     contexts the tests build, the smallest with bytes among them, with
     the route of each of the 20 names and the trait names before and
     after.
   - Limits move only where the program's tables grow. An untyped call
     of one of the nine names, or of `reserve`, adds its adapter
     functions, their table entries and the longer code and argument
     lists of the dynamic call, and every absence proof of an untyped
     name covers one more receiver. These count against the code budget
     and the function limit, so a program at either limit can refuse and
     run on the legacy VM. The dynamic call may not widen a frame: where
     a missing call of today becomes one, it reuses scratch slots so
     that the function's slot count stays as on 5c604854, and a program
     that fits a tight slot limit still does. If the map shows that a
     slot cannot be reused, it says so with the exact growth, and both
     reviewers decide before any edit. The map gives the growth for each
     kind of call from the tables' real capacities, and the tests cover
     both sides of each limit. A program with no such proof grows by
     nothing. A missing call of one of the names may also run a few more
     instructions before it reports, which only a run cut off by its
     budget can show. A successful `is_empty` runs the same instructions
     as today.
5. Tests. The deciding tests are two:
   - A live differential against the forced legacy oracle, in both
     native requests, of programs without a live byte string at the
     call. For each of the 20 names it covers every kind of receiver a
     value can have; a literal, a local, a parameter, a captured and a
     computed receiver; a script struct, tuple struct and enum with and
     without a method of the name, called with a receiver of proven and
     of unknown type; two and three script types that share the name;
     arguments with effects; wrong argument counts; a field that holds a
     function under the name; a call with type parameters; and the name
     in a loop, with the loops that run as native code today listed
     apart from those that only request it.
   - An engine test of each adapter, on fixed and sliced execution, that
     stores a live byte value, exports it as a root and passes it to the
     ordinary prepared call of a compiled untyped function. The executor
     gets no new entry, not even for tests. The map freezes the legacy
     VM's result, state, capacity and error for each case, and the test
     asserts them. It covers empty, one-byte and full-capacity bytes, a
     shared value, every wrong argument of Decision 3, a moved receiver,
     a memory limit at the last byte and one byte under it, a halt
     before and after the call, and a store back at its earlier count.

   Tests of the context cover each certified name with a second
   provider, a missing provider and a replaced handler, a context
   without `VecDeque` and the smallest context with bytes. A control
   runs a missing call of each of the names at the exact slot limit it
   needs on the base. The tests that pin the receiver count and the
   excluded types change as Decision 1 says, and no other pinned count
   may change without a line in the map.
6. The gate and startup:
   - The gate, its limits and its cumulative cap do not change. No
     scored body is expected to change. Any that does is listed with its
     cause before the gate runs, and every executed difference on a
     scored row is attributed.
   - The adapters enter through the cold call route the byte
     instructions use. No test for bytes is added to an instruction's
     ordinary path or to the scored method lookup.
   - Certifying more methods is work at every start of `rnx`, and the
     gate does not isolate it. It gets one measurement, frozen in the
     map before any edit: a file whose `main` returns 42, run from the
     exact release images of the base and the candidate on nano with
     `--color=never` and `--native=off`, in one cleared and frozen
     environment, one Callgrind run each, whole process, every program
     it starts included. The base is counted once, for the map, and the
     candidate once, after its gate, with the caches in the same
     recorded state. The map freezes the paths, the environment, stdout,
     the exit and the route. The record stops if 100 times the
     candidate's instructions exceed 101 times the base's. The Results
     give both numbers.
   - Compilation of the scored workloads allocates as on 5c604854,
     except for the table of the context's certificate if the map
     predicts it.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The docs successor runs before
   publication.
8. Next. The run-time operations and general admission: `len`, `push`,
   clone and indexed reads and writes test for a byte value where the
   ordinary type tests fail, byte values may live in containers,
   captures and mixed helpers, and the compile-time proofs of 0474 to
   0488 are deleted as they fall out of use.

## Controls

1. Map. Before any edit, Codex writes, on 5c604854:
   - the change surface, file by file, and every reader of `RECEIVERS`,
     `UNREPRESENTED`, `method_closed` and the provider tables, with what
     each does once `Bytes` is listed;
   - for each of the 20 names and the trait names, each lowering path a
     call can take, its proof before and after, and why its route stays;
   - every registration the certificate reads, and what a custom context
     can do to each;
   - the adapters' private identifiers, with proof that none collides,
     and the scored bodies expected to change, if any;
   - the legacy result of every case of Decision 5 from the oracle, and
     the base's route, first refusal and position for each program of
     the differential;
   - the compiled code of the base for the programs of Decision 4 that
     must not change, as a digest per program;
   - the startup measurement's program, commands and base count;
   - the identity changes, the naming delta, the Miri pins, the test
     counts and the routes of the 51 core examples.

   Both reviewers accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 5 passes in both native
   requests, and the engine tests pass. A moved route, a changed first
   refusal, a changed result, a lost or repeated effect, an unexplained
   diagnostic or a changed digest stops the record.
3. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal 5c604854's.
4. Exclusions. No file under `src/` changes, and none under `plans/`
   except this record's two documents. `ci/hygiene.py` passes on the
   candidate and with `--revision 5c604854`.
5. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
