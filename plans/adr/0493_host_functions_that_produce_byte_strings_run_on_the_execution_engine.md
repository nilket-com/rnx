# ADR 0493: Host functions that produce byte strings run on the execution engine

Status: Proposed

Base: published ab499936 (ADR 0492).

## Problem

1. Since 0492 a byte string may live anywhere in a program on the
   engine. Four host functions bring one in from outside, and a file
   that names one still goes to the legacy VM: `fs::read_bytes`,
   `process::run_bytes`, `http::get_bytes` and `http::request_bytes`.
2. 0491 left them out, because nothing checked then that the operations
   a byte string would meet have the engine's semantics. 0492 makes that
   check, but only where a program has a byte literal or a known
   `into_bytes`. A program that reads its bytes from a file has neither,
   and would run unchecked.
3. The bridge lets a result carry a byte string only for the three `web`
   functions, only when the call received one, and only at positions
   that are written into the importer by hand. A certificate cannot say
   that `body` holds a byte string and `status` does not, since an
   object has one node for all its fields.
4. Sessions have no refusal of their own for the four. They refuse them
   because nobody has enrolled them. Enrolled for files, they would be
   admitted in sessions, where a byte string has no representation in a
   binding.
5. Codex surveyed the routes, results and limits (seq 58440, report
   `3311b27f`), and Gemini the tests, data and texts that depend on the
   refusal (seq 58437). In Codex's compile-only pilot, 380 of the 404
   generated host-path programs compile once the four are enrolled. Of
   the other 24, 16 are refused next with `Method` and eight with
   `AwaitRequired`.

## Decision

1. Scope. The four functions are enrolled together, for every compile
   without a session envelope. The two HTTP functions are enrolled as
   `http::get` and `http::request` are: for an immediate `.await` in a
   file with an asynchronous `main`. One record, since the two pairs
   share the certificate, the check of the context and the session's
   refusal, and the HTTP pair adds no way to wait that its text siblings
   lack. Inside the commit the synchronous pair comes first.
2. A byte source is declared, not listed. A host function is a byte
   source if its certificate has a byte string among its nodes and it is
   installed as a producer. The certificate states the exact shape of
   the result. Any other function keeps today's rule: a byte string in
   its result is an error of the host's contract.
   - The survey prefers four closed cases bound to the names, so that no
     embedder can add a fifth. This record does not follow it. 0491
     closed the door because the program's operations were unchecked,
     and Decision 4 checks them for every source. A function that an
     embedder declares as a source is then as safe as one of the four,
     and the legacy VM lets it return bytes today. A list of names would
     be one more special case to delete later.
   - The declaration belongs to the installed handler and is bound to
     its allocation, which the bridge compares before a call. It cannot
     be changed after the installation. A name, a hash, a signature or a
     certificate alone gives no permission.
   - No adapter under `adapters/` becomes a source in this record.
3. Certificates. The certificate gets one new kind of node, an object
   with a fixed set of named fields, each with its own node. One new
   walk follows the certificate of a source.
   - The results are `Ok(Bytes)` for `fs::read_bytes`; an object with
     `code` (integer or unit), the five flags `timed_out`, `cancelled`,
     `truncated`, `cut_short` and `unreadable`, and byte strings in both
     `stdout` and `stderr` for `process::run_bytes`; and an object with
     `status`, `url`, `headers` and a byte string in `body` for the two
     HTTP functions. Every error is `Err(String)`.
   - The result of a source is walked on every call, also when no byte
     string is in it, so a missing field, an extra one or one of another
     type, a scalar included, is an error of the contract. The walk
     precedes every new entry in the store. A part shared by two
     positions must satisfy both.
   - The two HTTP functions are awaited, and their output reaches the
     bridge without a type. The walk checks the outer `Result` and the
     string in `Err` for them as well.
   - A certificate is checked once, when it is installed: an index out
     of range, a field named twice, a cycle of unions that produces
     nothing and more nodes than a fixed bound are rejected. The
     function is then not enrolled. The map gives the bound, and shows
     that the walk is linear in the result for every certificate that
     passes.
   - The three `web` functions keep their certificate, their check of
     positions and their rule that a byte string is returned only when
     the call received one. The new walk does not touch them. Moving
     them to it would change the description of a host function in
     programs that name none of the four, and would refuse a response
     without a `status`, which the bridge accepts today. Sessions and
     contexts without the complete record also need the rule.
4. The check of the context. Naming a byte source makes a program one
   that produces byte strings, by 0492's Decision 3. It needs the
   complete record of its context, and it is checked against a supplied
   runtime before anything runs, whatever the store or the arguments
   hold.
   - Naming includes a call with any number of arguments, a call whose
     result is dropped, a function taken as a value and never called,
     and a call in a branch that never runs, as long as it is compiled.
   - Without the complete record the program is refused as today:
     `Native`, at today's position, with today's text, for each of these
     forms and before the compiler looks for a way to wait. Only the
     missing record gives this refusal. A failed allocation stays one,
     and the literal and `into_bytes` keep theirs. No context that `rnx`
     ships is one of them.
   - The mark on the store is set where the importer makes the byte
     string, as today. It is too late to serve as this check.
5. Sessions. A byte source is refused in a session as today: before any
   effect, at the same position and with the same text, for a call, a
   dropped call, a function taken as a value and an awaited call. The
   compiler does it where it resolves the function, under the session
   envelope, before it looks for a way to wait, so that no advice about
   `.await` replaces the text. A scan of the source is not an option,
   since it would change which refusal comes first. Notebooks and the
   three front ends keep their remedies.
6. What this record does not move, each with today's refusal or the next
   one in its program:
   - An `rnx eval` whose input needs the asynchronous wrapper goes to
     the legacy VM, for any function. A synchronous one with
     `fs::read_bytes` or `process::run_bytes` runs on the engine if
     nothing else in it is refused.
   - An HTTP call that is not awaited at once, and an HTTP function
     taken as a value, are refused as `http::get` is there.
   - `as_bytes` on a string and `String::from_utf8`, which twelve
     programs of `tests/` need next to `process::run_bytes`, stay
     refused. They belong to the next record.
   - `rnx serve` has its own VM. Configuration has no application
     modules, so these names do not exist there and both engines report
     that.
7. Effects and failure. The arguments are converted and checked before
   the effect, with the code and the errors of the text siblings. The
   effect happens at most once. A result that does not fit the store or
   breaks the certificate is an error at the call, after the effect, and
   never a second call or a run on the legacy VM. Its live entries and
   their payload are then as before the call. The mark on the store may
   stay set.
   - A process that was started is finished or killed and reaped before
     the result is imported, as in `process::run`. Interrupt, deadline
     and cancellation keep the rules of the siblings, and the packets of
     the arguments are dropped before a wait.
8. Limits. The functions keep their own limits: 8 MiB for a file, 2 MiB
   for each pipe of a process with the rest drained and reported, and
   for HTTP 8 MiB by default and 64 MiB at most. The engine copies each
   byte string into its store while the function's copy is alive, as it
   does for text. At a full import the two copies hold 16 MiB for a
   file, 8 MiB for a process, and 16 MiB or at most 128 MiB for HTTP.
   Spare capacity, chunks, the request and other fields come on top. The
   copy is linear. The room for it is checked before it is made, and the
   capacity it got is accounted after. These payloads fit a fresh store
   of a file or of `rnx eval`, which sets no byte limit below the
   address space.
9. Deleted code: the two inventory classes that hold only these four
   functions, `Undeclared` and `AsyncBytes`, and the registration form
   in `src/fs.rs` that only `read_bytes` uses. The inventory gets the
   fact that sessions refuse a byte source, and the reasons in
   `host_wait_reason` stay until sessions admit byte strings.
10. Cost.
    - The work for a source sits behind the test that a result is
      neither a scalar nor text, or behind the declaration in its
      binding. A call of any other host function, the `web` functions
      included, gets no walk and keeps its path up to register choice.
      The map names the scored bodies that change, with the reason, and
      one that changes without being named stops the record.
    - The gate, its limits and its cumulative cap do not change. The
      survey expects one item of the gate's inventory to change,
      `Executor::host_call`. The map lists its declaration in
      `tools/column/fixed_route_policy.json`, with the size of that file
      in `ci/data_consumers.json`.
    - Startup is measured as in 0492, once per side. The record stops if
      500 times the candidate's instructions exceed 501 times the
      base's, which is 0.2%. The last count is 31,575,522 Ir.
    - 0491's eight small loops and 0492's three run again before the
      long suites. A loop that costs over 1% more stops the record.
11. Tests. The legacy oracle's result decides, frozen before the edit:
    value, output, exit, error text and position. Every test of an
    admitted program asserts that the engine ran it.
    - Routes: the 839 observations of the survey, keyed by mode and case
      from its `before.jsonl`, with the expected route, first refusal
      and position of each before and after. They include the 404
      generated host-path programs. An observation that only compiles or
      is refused is compared at that point and is not run. Apart from
      these, every program in `tests/` that names one of the four, as it
      stands in the tree, with its executed result.
    - Results: an empty byte string, NUL, bytes above 127 and invalid
      UTF-8 from each function; a process with a zero and a nonzero
      exit, a timeout, a cancellation, a truncated pipe and a launch
      that fails; HTTP with a status of 404, `HEAD`, a body at the limit
      and over it, a short body, and a header that is not ASCII. HTTP
      uses a server on the loopback address, files a temporary
      directory.
    - Flow: each result through the operations of 0490 and 0492, into
      `fs::write`, `web::response` and `json::stringify`, into the
      `input` and `body` options, across an await, and moved, shared,
      captured and dropped.
    - Arguments: each wrong type in each position, wrong counts, two
      wrong arguments, and moved values, compared with the text siblings
      and the oracle, with no effect.
    - Context: each provider of 0492's record missing, replaced and
      added, at compile and in a supplied runtime. The program holds no
      byte literal, the store has no mark, and a counter shows no
      effect. The forms of naming in Decision 4 each have a case.
    - Certificates: a source with a missing field, an extra field, a
      field of another type, a byte string in `Err`, in `status` and in
      a header, and a shared part that is right in one position and
      wrong in another; an ordinary function that returns a byte string;
      a source declared by an embedder, which works; each certificate
      that Decision 3 rejects; and the `web` tests of today, unchanged.
    - Identity: an ordinary registration with the name of a source, one
      with a copy of its certificate, and a runtime that supplies
      another handler to a program compiled for the first one, declared
      as a source or not. Each is refused before an effect. A copy of
      the certificate on a function that is itself declared as a source,
      in its own complete context, works.
    - Failure after the effect, with one effect counted, the error at
      the call, and the store's live entries and payload after it: a
      store too small for the result, which is found before anything is
      built, and, apart from it, a failure injected in the middle of the
      building.
    - Async: a stall before the headers and in the middle of the body,
      an interrupt against a deadline, and a cancelled task, each with
      the server's count of requests.
    - Sessions: today's text and position for every form of Decision 5
      on the three front ends and in a notebook, also after an earlier
      effect in the same input. The six rows of
      `tests/fixtures/session_parity.json` stay. Their witness for the
      two synchronous functions compiles as a file today and must go
      through a session.
    - A test that used one of the four only to get a refusal uses a
      function that is not enrolled instead. The map lists them.
12. Hosts. Nano builds, gates, runs the corpus and runs one complete
    final, the record's only final. The docs successor runs before
    publication.
13. Next. `as_bytes`, `String::from_utf8` and the remaining byte methods
    and conversions, then constants and sessions, the binary round trip
    and the removal of the legacy VM.

## Controls

1. Map. Before any edit, Codex writes, on ab499936:
   - the frozen results and routes of Decision 11, and the counted
     effects;
   - the declaration of a source, the new node of the certificate, the
     check at installation and the walk, with the bounds in time and
     scratch;
   - every place where the compiler resolves a host function, with what
     it does for a source in a file and in a session, and every entry
     that checks the runtime;
   - the change surface, file by file, the scored bodies expected to
     change, the gate's declarations, the identity changes, the naming
     delta, the Miri pins, the test counts and the routes of the 51 core
     examples;
   - every recorded hash of a file that changes, `src/fs.rs` in
     `tools/verify/fixtures/census_manifest.json` included, and every
     table, fixture and ignored contract whose rows or summary would
     change;
   - the base's startup count and its counts for the small loops.

   If a part turns out to need more than the map can show safe, the map
   says so and names the smallest part to leave out. Both reviewers
   accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 11 passes in both native
   requests. A program that leaves the engine, a refusal that moves
   outside the map's list, a result that differs from the oracle, or an
   effect that is lost or repeated stops the record.
3. Compiled code. A program that names none of the four compiles to the
   same instructions, pools, source positions and host descriptions as
   on ab499936, by 0491's digest.
4. Contracts. Before the hand-off, all 56 shared contracts of
   `rune-suite` pass, and then `wrong_arity` alone with nothing beside
   it.
5. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal ab499936's.
6. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision ab499936`.
7. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
