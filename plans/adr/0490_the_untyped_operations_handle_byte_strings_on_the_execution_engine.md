# ADR 0490: The untyped operations handle byte strings on the execution engine

Status: Proposed

Base: published 8a47518c (ADR 0489).

## Problem

1. 0474 to 0488 run byte strings on the execution engine only where the
   compiler proves, before the program runs, which values are byte
   strings and where they go. Those proofs fill most of
   `lower/literal_bytes.rs` and `frontend/byte_returns.rs`, about 2,600
   lines, and every other program with a byte string goes to the legacy
   VM. General admission is to replace them: a byte string may then live
   anywhere, and each operation finds out at run time what it has.
2. Admission cannot come first. A helper such as `fn f(x) { x == y }` is
   compiled for any value. Once a byte string can reach it, the
   operation must give the legacy VM's result or error, after the same
   effects. The engine never refuses at run time, so an operation
   without an answer would be a wrong result.
3. Two surveys on 8a47518c, by Gemini (seq 57256) and Codex (seq 57266,
   `SHA256SUMS` 2991ec58), and Claude's probes on the forced legacy
   oracle list what an untyped value can reach today and what is missing
   for bytes. Inside the engine these are length, push, indexed reads
   with an integer or a range, indexed writes, clone, comparison, `cmp`,
   `sort` and formatting. At the host boundary they are the functions
   that take text or a tree of values, such as `json::stringify`,
   `web::text` and `fs::write`, which accept byte strings on the legacy
   VM.
4. Many operations need nothing. A byte string has no children, so
   containers, captures, generators, async frames and release already
   hold it. Type errors, `for`, `.iter()`, `if`, casts and arithmetic
   appear to name `Bytes` correctly already, which the tests are to
   confirm. Untyped calls of `pop`, `insert`, `remove`, `extend`,
   `clear`, `capacity` and `reserve` refuse at compile time in the
   default context, and hashing refuses everywhere.

## Decision

1. Order. General admission is split into three records, each with one
   possible cause for a difference:
   - this record gives the engine's own operations their byte semantics
     and admits nothing;
   - the next closes the host functions that take or return byte
     strings;
   - the third admits byte values generally and deletes the compile-time
     proofs.

   This record changes no program's engine, first refusal or result, and
   no compiled code. Compiled code means the lowered program:
   instructions, operands, the pools they refer to and source positions,
   without process identifiers, addresses or native machine code. A
   program that does not compile has no such code and is held to its
   route and its first refusal with the position, or its front-end
   diagnostic. If the map shows that an operation cannot be answered
   without a change to compiled code, it says so with the exact
   programs, and both reviewers decide before any edit.
2. Scope. Every instruction of the engine that a value of unknown type
   can reach in a synchronous or async file today gives a byte string
   the legacy VM's result, error, position and effects, on fixed and on
   sliced execution. The map lists every instruction and marks each as
   handled here, right already, or unreachable for a byte string with
   the proof. The list starts from these groups:
   - Length and push. `len()` gives a `u64`. `push(v)` checks write
     access, then converts to `u8`, and grows as 0483's private push
     does.
   - Indexed reads. An integer gives a `u64`. The six forms of a range
     give an independent copy of the slice. A key that is no number, a
     negative index and a missing element or slice give the legacy
     errors, with the legacy order against a moved byte string, which
     depends on the key's type: `x[true]` reports the key and `x["a"]`
     the move.
   - Indexed writes. One write checks write access first, then the key,
     then the value, then the bounds. A compound write such as
     `x[i] += v` runs its operands' effects, then the indexed read, then
     the arithmetic, and only then the write, as compiled today. So on a
     moved byte string `x[-1] = 256` reports the move and `x[-1] += 256`
     the negative index; on a live one of three bytes `x[9] = 300`
     reports the value and `x[9] += 300` the missing element.
   - Clone, for the method, for `std::clone::clone` and for every nested
     clone. A copy of a tuple, an `Option` or a `Result` copies the byte
     strings in it; a copy of a vector shares its elements, as on the
     legacy VM.
   - Comparison. `==`, `!=`, `<`, `<=`, `>` and `>=`, `cmp` and the
     comparisons inside `sort`, `sort_by` callbacks and containers
     compare the bytes as unsigned numbers, in order. For a byte string
     and another type, the left operand's protocol decides the error:
     `x == [97]` expects `Bytes`, and `[97] == x` misses `INTO_ITER` on
     `Bytes`. `cmp` and `sort` use two different functions of the store
     today, and both stay.
   - Formatting. `{:?}` prints the list of numbers, also inside
     containers. `{}` fails as on the legacy VM, before the access
     check. The file result and `dbg!` print as they do today.
3. Certificates. The byte form of an operation stands for a registered
   protocol of `Bytes` and is right only where the context holds the
   original registration, so the context records that evidence. 0489's
   certificate already covers indexed reads and writes and clone. The
   map lists the protocols that comparison and formatting need, and how
   a context without the bytes module, or with another provider, behaves
   on 8a47518c. A context in which a byte string cannot exist keeps its
   programs' routes. Certifying stays free of heap allocation. The
   evidence for the five protocols `PARTIAL_EQ`, `EQ`, `PARTIAL_CMP`,
   `CMP` and `DEBUG_FMT` is kept with 0489's byte certificate, apart
   from the pairs that `cmp` on other types needs, whose mask is full
   and which stay sufficient for their routes. It tells the registration
   of a protocol from the name `cmp` that forwards to it. It is
   published only when an installation succeeds, and any later touch of
   the key, a failed installation included, closes it. A call without a
   byte string never depends on it, and no operation refuses at run time
   because of it: the record that admits byte strings checks it before
   the program runs.
4. The host boundary stays closed. No host function gains byte support
   here. The map lists each host function an untyped value can reach,
   with the legacy VM's behavior for a byte string and the engine's, as
   the input of the next record.
5. Cost on the ordinary path. The test for a byte string sits only where
   the type tests of today have failed. A read of a vector, record,
   string or tuple, and a push to a vector, run the instructions they
   run today, up to register choice.
   - Codex's prototype on 92e96eab changed seven scored bodies:
     `Store::dynamic_get`, `Store::dynamic_set` and five instances of
     `Executor::invoke_args`. It passed both bands of the gate with
     +0.1224% at worst. That shows it can be done and proves nothing for
     this candidate. The map names the scored bodies expected to change,
     and one that changes without being named stops the record.
   - The gate, its limits and its cumulative cap do not change.
   - The startup measurement of 0489 is taken again with the same
     program and method: the base once for the map, the candidate once
     after its gate. The base is 8a47518c, last counted at 31,420,451
     Ir. The record stops if 200 times the candidate's instructions
     exceed 201 times the base's, which is 0.5%. 0489 needed 23
     certified names; this record needs a few more.
6. No scale regression. Length, integer reads and writes are constant in
   the length of the byte string. Push is amortized constant. A range
   read costs its slice and a comparison the common prefix. Every copy
   is charged against the store's limits before it is allocated, and an
   operation that fails undoes its own allocations, changes and charges.
   The effects of its operands and of earlier operations stay, as do
   completed changes when a later step halts. A `sort` that fails keeps
   the rule of ADR 0345: the first error is the legacy VM's and every
   element is still there once, in no promised order. The tests include
   4,000 pushes through the ordinary instruction and repeated reads of
   one long byte string.
7. What stays. The private byte instructions, the compile-time proofs
   and the source admission of 0474 to 0488 stay as they are. Where a
   private instruction and an ordinary one do the same work, they share
   one function of the store, so that the later deletion removes a
   caller and no behavior.
8. Tests. A file cannot bring a byte string to these instructions yet,
   so the deciding tests are engine tests, tied to the legacy VM like
   this:
   - Each case is one helper in source form without a byte literal, for
     example `fn f(x) { x[1..] }`, `fn f(x, y) { x.cmp(y) }`,
     `fn g(x) { yield x; yield x; }` or `async fn f(x) { x }`. The map
     runs it on the forced legacy oracle from a `main` that passes byte
     string literals, and freezes the output, the exit and the error
     with its position. A failed file cannot show its aliases, so a
     harness on the legacy VM that keeps them, as in 0489, freezes their
     state.
   - The engine test compiles the identical helper through the ordinary
     file path, passes live byte strings as prepared roots through an
     existing entry, and asserts the frozen result and alias states on
     fixed and on sliced execution, with real suspensions for generators
     and async functions. It asserts that the ordinary instruction ran.
     The executor gets no new entry. A helper that refuses to compile is
     a route control and no engine test.
   - Cases cover each group of Decision 2 with a literal, a shared, an
     empty, a one-byte and a moved byte string, bytes above 127, every
     wrong operand, a second operand that is the same byte string, an
     operand with effects that replaces or changes the receiver, nesting
     in each container, captures, a generator that yields byte strings
     and an async function that returns one.
   - For each operation that allocates: a memory limit at the last byte
     and one under it, a halt before and after, the charge against the
     owners that remain, and a store back at its earlier count after
     cleanup.
   - With native code on, a loop compiled for numbers or vectors that
     meets a byte string leaves native code before any effect and gives
     the interpreter's result.
   - Beside the groups of Decision 2: `x.0` against `x[0]`, the missing
     method `x.get(1)`, a byte string as a key or as the right operand,
     a pattern of another type, the type functions, moved access, and a
     call of a byte string as a function.
   - A context with a missing, replaced, partly installed or conflicting
     provider of each protocol of Decision 3, and a runtime that does
     not match its context.
   - The live differential of files checks that nothing moved: 0489's
     1,691 programs, and one program per helper above with a number, a
     vector and a string in place of the byte string.
9. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The docs successor runs before
   publication.
10. Next. The host functions that take or return byte strings. Then
    general admission, which deletes the compile-time proofs. Then the
    remaining byte operations and conversions, constants and sessions,
    the binary round trip and the removal of the legacy VM.

## Controls

1. Map. Before any edit, Codex writes, on 8a47518c:
   - every instruction an untyped value can reach, for each driver, with
     the disposition of Decision 2, the source of its answer and the
     first point where a byte string fails today;
   - the frozen legacy results of Decision 8;
   - the protocols each operation stands for, their registrations and
     what a custom context can do to each;
   - the change surface, file by file, and the scored bodies expected to
     change, with the reason;
   - the host functions of Decision 4;
   - a digest of the compiled code of every program of the differential
     that compiles, and the route, first refusal and position of every
     other;
   - the startup measurement's base count, the allocations of the scored
     compilations, the identity changes, the naming delta, the Miri
     pins, the test counts and the routes of the 51 core examples.

   Both reviewers accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 8 passes in both native
   requests. A moved route, a changed first refusal, a changed result, a
   lost or repeated effect, an unexplained diagnostic or a changed
   digest stops the record.
3. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal 8a47518c's.
4. Exclusions. No file under `src/` changes, and none under `plans/`
   except this record's two documents. `ci/hygiene.py` passes on the
   candidate and with `--revision 8a47518c`.
5. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
