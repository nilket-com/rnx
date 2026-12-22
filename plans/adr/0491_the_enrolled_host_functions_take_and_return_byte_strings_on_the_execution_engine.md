# ADR 0491: The enrolled host functions take and return byte strings on the execution engine

Status: Proposed

Base: published 23ec9b51 (ADR 0490).

## Problem

1. 0490 gave the engine's own operations their byte semantics. A value
   of unknown type can also reach a host function, such as
   `json::stringify(x)`. Before byte strings may live anywhere, every
   host function that a file can call on the engine must do with a byte
   string what it does on the legacy VM.
2. Two surveys on 23ec9b51, by Gemini (seq 57452) and Codex (seq 57458),
   list 59 host functions of a file. Ten take no argument. The other 49
   fall into four groups:
   - 34 take only text, integers or an exact object. A byte string is a
     type error there, and the engine's bridge has no witness for it, so
     the call ends in an internal error instead.
   - Six take a byte string or text as their last argument: `fs::write`,
     `fs::write_new`, `fs::append`, `web::parse_form`, `web::text` and
     `web::html`. The engine rejects a byte string there.
   - Five take a tree of values: `json::stringify`, `process::run`,
     `http::request`, `web::response` and `time::from_parts`. The engine
     copies the tree and loses the bytes in it.
   - Four return byte strings and run only on the legacy VM:
     `fs::read_bytes`, `process::run_bytes`, `http::get_bytes` and
     `http::request_bytes`.
3. `web::text`, `web::html` and `web::response` return the body and
   headers they got, so a byte string in gives a byte string out. The
   importer of host results refuses byte strings. Text in gives text
   out.
4. Claude's probes found results that are wrong today, without any byte
   string:
   - A moved value in one of the two special kinds of argument stops the
     program with a moved read. The legacy VM hands the function a value
     it cannot read, and the function answers. `json::stringify([x])`
     with a moved vector `x` gives the error
     `cannot serialize ::std::vec::Vec (an external reference) at [0]`,
     and `time::from_parts` succeeds with a moved string in a field it
     does not know.
   - `time::from_parts(5, false)` reports the second argument, and the
     legacy VM the first. When the first is text and the second is
     wrong, the engine names the wrong one as well.
   - The error of `json::stringify` for an iterator such as
     `"a".split("")` spells the type
     `::std::string::Split<std::string::String>`, and the legacy VM
     writes `::` before the inner name too.

   A moved byte string would meet the same code. A rule for byte strings
   only would leave the wrong results in place and add a special case.

## Decision

1. Order. This record closes the 45 host functions with arguments that
   already run on the engine. It adds no host function to the engine.
   The four that return byte strings from outside stay on the legacy VM
   until general admission, because a file could use them to bring a
   byte string to operations whose evidence nothing checks yet. A later
   record enrolls them with the parts built here. Both surveys advise
   this order.
2. No program changes its engine or its first refusal. Compiled code, as
   0490 defines it, changes in one place only: the description of a host
   function that a program refers to. Instructions, identifiers,
   operands, source positions, every other pool, and the order, hashes
   and arity of the host functions stay equal. In a description only the
   reviewed data of Decisions 4, 5 and 6 may differ: the opt-in for
   bytes, the object that is converted first, and the certificate of the
   three `web` functions. The digest leaves out handler addresses, and
   each run checks that a call reaches the installed handler. Results
   change only for the programs of Decision 6, and there to the legacy
   VM's.
3. Type errors. A byte string, live or moved, in an ordinary typed
   position gives the legacy error for its type at the position of the
   call, after the conversions of the arguments before it. The bytes are
   not read. This holds for every signature the bridge accepts, an
   embedder's functions and the methods of a host type included.
4. Input.
   - The six functions with a last argument of text or bytes receive a
     copy of the bytes. Any other value is still rejected without a copy
     of its contents. An embedder's function that uses today's adapter
     for text keeps its contract: it sees a rejected value for a byte
     string, as before. The map proposes how a function opts in.
   - A tree of values carries a byte string as one leaf, with its bytes
     and its type. `json::stringify` writes it as an array of numbers,
     `process::run` accepts it as `options.input`, `http::request` as
     `options.body`, and `web::response` as the body, as a header and as
     an element of a header's vector. Every other field follows the
     function's own validation, as on the legacy VM: an error in its
     wording, or no error where it ignores the field, as
     `time::from_parts` does with a field it does not know.
   - An adapter outside `src/` that receives a tree treats a byte leaf
     as it treats any other unsupported kind today. The boundary of the
     engine image does not change.
5. Output. A host result may carry a byte string where the function's
   certificate allows it, and only the certificate of the three `web`
   functions does. The copy is independent of the argument, shared parts
   of one result stay shared as today, and any other certificate refuses
   a byte string as today. Until general admission, a byte string in a
   result is accepted only when the bridge delivered one to the function
   in the same call. The bridge enforces this:
   - The permission belongs to the binding of a function that takes
     bytes. A certificate that names a byte string is not enough by
     itself, so no function, an embedder's included, becomes a new
     source of byte strings.
   - What counts is a live byte string that was copied into the call, an
     empty one included. A moved or rejected one, or one cut off by the
     depth limit, does not count.
   - The record of it is made while the arguments are copied, is read
     only when a result holds a byte string, and ends with the call. A
     result without one is not scanned.
6. Moved values and the order of errors. These are fixed for every type
   at the root:
   - A moved value in a tree is one leaf that keeps its type and cannot
     be read. It is recognized by its tag, before any read of its
     contents. A moved value as the last argument of the six functions
     is rejected as a value that is no text and no bytes. In an ordinary
     typed position a moved value of the right type still reports the
     moved read. A value that is borrowed exclusively for the moment is
     not a moved one and keeps today's error.
   - The object of `time::from_parts` is converted before its zone, with
     a conversion of its own and no rule for other trees. A value that
     is no object, moved or not, reports the expected object. A moved
     object reports the moved read, also before a wrong zone.
   - Typed arguments are converted before a function looks at its trees,
     so `web::response(1, x, 3, #{})` with a moved `x` reports the
     content type.
   - The name of a type in the error for a value that cannot be
     serialized is the legacy VM's, for iterators and other generic
     types too. The change is local to that error.

   The map lists every program form whose result changes, with the
   engine's result today and the legacy VM's. Any other changed result
   stops the record.
7. Effects. Every conversion and every check of an argument precedes the
   effect, as on the legacy VM: no file is opened or cut short, no
   process starts and no request is sent for a rejected argument. A
   result that fails to import after the effect is an error and never a
   second call.
8. Limits. Each copy the bridge makes, of an argument into the call or
   of a result into the store, is charged before it is allocated: one
   leaf by its length, repeated aliases in a tree once for each
   occurrence, as text is today. A copy is linear in the bytes. A
   failure at any point leaves the store's counts as they were before
   the call and drops the packet. Buffers that a host function makes for
   itself, such as a request's body or the text of `json::stringify`,
   keep the function's own limits, and the map lists them.
9. Async. `http::request` takes its body before it first waits, so a
   change to the byte string after the call starts does not reach the
   request. Cancellation keeps its rules.
10. Cost.
    - The work for byte strings sits where the bridge has already found
      that an argument or a result is no scalar and no text. A
      successful conversion of an ordinary typed argument gets no test
      for a byte string. The map names the calls whose path must keep
      its instructions up to register choice, the adapter and importer
      bodies that change and are counted, and the scored bodies expected
      to change. A scored body that changes without being named stops
      the record. The error paths of Decision 6 are exempt. A check of
      small loops, as in 0490, counts calls such as `text::find`,
      `json::stringify` of a small tree and `time::parts`; it runs
      before the long suites, and a loop that costs over 1% more stops
      the record.
    - The gate, its limits and its cumulative cap do not change. The map
      lists the declarations the gate needs for the items of its
      inventory, and the size of the policy file in
      `ci/data_consumers.json`. The survey expects one, for
      `Executor::host_call`. The candidate's first check compares all 40
      items.
    - Startup is measured as in 0490, once per side. The record stops if
      500 times the candidate's instructions exceed 501 times the
      base's, which is 0.2%. The last count is 31,517,557 Ir.
11. Tests.
    - A file cannot bring a byte string to these calls yet. The deciding
      tests therefore run a helper such as
      `fn f(x) { json::stringify(x) }` on the engine with a live byte
      string, and compare it with the forced legacy oracle's frozen
      result for the same helper. The root package needs a way to make a
      byte string for such a test, which no shipped or embedded context
      may have. The map proposes one, and both reviewers decide before
      any edit.
    - Each test of a helper that the engine admits asserts that the
      ordinary host instruction ran, on fixed and on sliced execution. A
      pair of equal results from the command line proves nothing here,
      since both sides may have run on the legacy VM.
    - Cases: each of the 45 functions with a byte string in every
      position; the four that stay on the legacy VM as controls of their
      refusal; each of the six and the five with a live, an empty, a
      shared and a moved byte string, NUL, bytes above 127 and invalid
      UTF-8; every option field and header form; two wrong arguments in
      both orders; nested containers, repeated aliases, a cycle and the
      depth limit; a result changed after the call against its argument,
      and the argument against the result.
    - Effects: `fs` tests use a temporary directory and check that a
      rejected argument leaves an existing file whole. Process tests
      count one start. HTTP tests use a server on the loopback address.
    - Limits: for each copy, the last byte that fits and one under it, a
      failure in the middle of a result, and the store's counts after
      cleanup.
    - Moved values of each type in each special position, a moved object
      in the first position of `time::from_parts`, and each iterator
      type live and moved, for Decision 6.
    - Controls: an embedder's text adapter, another certificate with a
      byte string in its result, a function that returns a byte string
      without having received one, one that returns it in a position its
      certificate does not allow, and a second call after one that
      received a byte string.
    - The live differential: 0490's 2,345 programs, the helpers above
      with a number, a vector and a string in place of the byte string,
      and the forms of Decision 6.
12. Sessions, `rnx serve`, configuration and the optional adapters keep
    their engines and refusals.
13. Hosts. Nano builds, gates, runs the corpus and runs one complete
    final, the record's only final. The docs successor runs before
    publication.
14. Next. General admission, which checks the evidence of 0490 before a
    program runs and deletes the compile-time proofs. Then the four
    functions that return byte strings, the remaining byte operations
    and conversions, constants and sessions, the binary round trip and
    the removal of the legacy VM.

## Controls

1. Map. Before any edit, Codex writes, on 23ec9b51:
   - every host function of a file with its signature, its group, the
     legacy result for a byte string in each position, and the first
     point where the engine fails today;
   - the frozen legacy results of Decision 11, and the changed forms of
     Decision 6;
   - the design of the opt-in of Decision 4, the enforcement of Decision
     5 and the source of byte strings for tests, each with the
     alternatives it was chosen over;
   - the change surface, file by file, and the scored bodies expected to
     change, with the reason;
   - the gate's declarations, the identity changes, the naming delta,
     the Miri pins, the test counts and the routes of the 51 core
     examples;
   - a digest of the compiled code of every program of the differential
     that compiles, with the descriptions of its host functions apart,
     and the route, first refusal and position of every other;
   - the base's startup count and its counts for the small loops.

   Both reviewers accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 11 passes in both native
   requests. A moved route, a changed first refusal, a changed digest, a
   lost or repeated effect, or a changed result outside the map's list
   stops the record.
3. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal 23ec9b51's.
4. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision 23ec9b51`.
5. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
