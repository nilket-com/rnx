# ADR 0488: Byte strings nested in a file's result run on the execution engine

Status: Proposed

Base: published 92e96eab (ADR 0487).

## Problem

1. On the execution engine a byte value reaches a file's result only as
   the whole result. 0475 to 0480 seal a return chain for it, and 0476
   lets the same path carry an integer. The client then takes a separate
   path: `Program::needs_file_observer` selects `prepare_file_result`,
   which hands the client a borrowed prefix of the bytes, and
   `src/format/execution.rs` has its own `file_result` and `file_bytes`
   to print it. A byte value inside a tuple, vector, object, `Some`,
   `Ok` or `Err` refuses with `ByteStr`, or with `Method` when it comes
   from a conversion, and the program runs on the legacy VM.
2. The ordinary result path, `show_view` in `src/runner/execution.rs`,
   already does all that a nested result needs: it unwraps an outer
   `Ok`, prints an outer `Err` to stderr with the preview limits and
   exits 1, prints nothing for a unit result, uses the field names of
   script structs, and enforces the depth and size limits. It lacks one
   thing. `ValueView::kind` reports a live byte value as `Opaque`, so
   `Node::shape` prints its type name in place of its bytes. The legacy
   side of the same function has the byte form already, `Shape::Bytes`.
3. Claude's probes with the forced legacy oracle
   `legacy_file_oracle_stock`, built from 0487's code, give the legacy
   text in both native requests. Each of these programs falls back
   today:
   - `let x=b"a";let y=x;y.push(0);(x,Some(y),[x])` prints
     `(b"a\x00", Some(b"a\x00"), [b"a\x00"])`: live bytes, printed at
     each place they occur. `(x,x.push(98),x.len())` prints
     `(b"ab", (), 2)`.
   - `Ok(x)` with `x=b"ab"` prints `b"ab"`. `Ok(Err((x,)))` with
     `x=b"a"` prints `Err((b"a",))` and exits 0. `Err(Ok((x,)))` prints
     `error: Ok((b"a",))` to stderr and exits 1. `Err(b"ab")` prints
     `error: b"ab"`.
   - A value of 5,001 bytes prints whole in `Ok(x)` and is cut by the
     preview limit in `Err(x)`.
   - `b"x"` inside 63 tuples prints. Inside 64 the run exits 1 with
     `error: the value cannot be shown:` and the reason
     `the value is nested deeper than 64 levels`. Inside nine tuples in
     `Err` it prints `…(1 items)` at the preview's depth limit.
   - `#{b: x, a: 1}` prints `{"a": 1, "b": b"a"}`, and
     `(x, P { code: 7 })` prints `(b"a", P {code: 7})`.
4. This work was planned once before, on 72c29817, and parked
   unpublished (plan 4afd5cc2). Its candidates put a second renderer
   beside the ordinary one, refused an outer `Err`, and stopped on a
   screen that required every compiled body of the client to stay
   identical. They never reached the gate. On 21 December 2026 Codex
   ported the second candidate to 92e96eab and measured it with the
   gate's own capture (REPORT.md f37fa933). All 32 per-record and 32
   cumulative rows pass the unchanged policy, with every execution and
   growth difference zero, so a change under `src/` needs no record on
   the client's codegen units first.
5. The same day Claude, Codex and Gemini settled how the rest of row 5
   of the legacy VM's retirement is done: the engine recognizes a byte
   value by its tag at run time, where the ordinary type tests fail,
   instead of proving at compile time where byte values flow (Codex's
   REPORT.md a870fcd9 and 55d3a1f9, Gemini's seq 56779). Such a program
   can return bytes inside any value, and by the time the engine finds
   them the program's effects have happened, so it cannot fall back. The
   result path must therefore print a byte value wherever it occurs
   before that work can admit programs. This record builds that path.

## Decision

1. The file runner prints every file result through one path, the
   ordinary one. A live byte value anywhere in the result prints as the
   legacy VM prints it, from its live bytes when the run ends:
   - The byte value is recognized at run time, in the branch where the
     ordinary result printer has already found an opaque value. There is
     no list of byte positions from the compiler and no second walk over
     the result.
   - Its bytes come from an access that checks the stored payload and
     borrows it. It returns at most the limit's prefix and the full
     length. The printer borrows them too: no copy is made before the
     text is written.
   - Unwrapping of an outer `Ok`, an outer `Err`, the unit result, the
     limits, styling, field names, shared and cyclic values and the
     depth error are the ordinary path's, unchanged. The same bytes in
     several places print at each. A moved byte value keeps its type
     name, as on the legacy VM.
   - The second printer goes away: `FileResult`, `PreparedByteFile`,
     `file_result`, `file_bytes` and the methods that serve only them,
     unless the map finds a caller outside tests.
   - A sealed file entry stays in the Rune library, since anyone who
     embeds the library can compile a file and call its public
     functions. It prepares only the certified `main` of the file, may
     bypass the entry refusal only for it, and runs the ordinary
     prepared call and drivers inside itself. It never hands out the
     result's root, the ordinary prepared call or a sliced call. It
     lends the caller a view of the result for the length of one
     callback.
   - The right to read bytes belongs to that view and the children
     reached through it. `ValueView::kind` still reports `Opaque`, and
     the byte access refuses on every other view, those of sessions,
     domains and generic results included. There is no key or flag that
     a caller can apply to another view. The generic entry, the host
     entry, checked files, sessions and helpers' direct entries refuse
     as today.
   - The result's root is held by a guard from the moment the run
     completes, before any step that can fail, so it is released once on
     success, on a printing error, on an unwinding printer, on an error
     at the end of the lifecycle and when the result is dropped unread.
     A normal release still reports its failure.
   - The runner ends the lifecycle, renders the whole text, releases the
     root and then prints. Nothing reaches stdout before a successful
     release. The order of the text on stdout and stderr, the single
     debug selection and the text of each failure a program can reach
     stay as they are; the map lists the failures no program can reach.
2. In a synchronous file, the program runs on the execution engine when
   the producer of 0476's sealed return chain, which may be the resolved
   `main` itself, ends in a result tree that holds at least one byte
   leaf:
   - A result tree is the body's tail, or its final `return`, of one of
     these, possibly grouped: a tuple literal, a vector literal, an
     anonymous object literal, or a call of `Some`, `Ok` or `Err` that
     resolves to the standard item. Its elements may be such trees, to
     any depth. An outer `Err` is included.
   - A resolved `Some`, `Ok` or `Err` at such a place is not a call of
     0487's chain. Today 0487's search takes every call with one
     argument except `dbg` as a possible chain, so `Some(x)` could count
     as a second chain and hide a real one before it. The search skips
     the standard constructors at these places only; 0476's table of
     forwarded calls and every unrelated first refusal stay as they are.
   - A byte leaf is one of these, possibly grouped: a byte-string
     literal; a proven byte local of 0476 to 0487, by any name of its
     share, one bound by a named clone or by a conversion included; or
     `n.clone()`, where `n` names an original under 0485's rule.
   - Every other leaf is an expression that already runs on execution.
     Elements run in order, and a later element's change to the bytes
     shows in an earlier leaf of the same bytes, as on the legacy VM.

   This rule is only an admission rule. The printer does not depend on
   it, so the record that admits byte values at run time can delete it.
   It reuses the rule the parked map reviewed, and adds nothing beyond
   this list.
3. Nothing else is newly admitted. Each of these keeps its route and,
   subject to Decision 4's first-refusal rule, its refusal: a tree bound
   to a local, consumed, passed on or read back, such as
   `let t=(x,1);t`, `(x,1).0` and `h().len()`; a tree in a branch, a
   loop or a nested block; as a leaf, a parameter of 0487's helpers, a
   `match` that returns its scrutinee, a clone of a named clone, a
   conversion or any other call; a script struct or tuple struct literal
   that holds bytes; a call of a user item named `Some`, `Ok` or `Err`,
   which keeps its route, a success included: `fn Some(a){a.len()}`
   called as `Some(b"abc")` already runs on execution under 0487 and
   prints `3`; bytes in a container anywhere else, captured or assigned;
   asynchronous files, generic compilation, checked files, sessions, a
   context without the default modules, constants and the host. Results
   without bytes keep their routes and output. The whole-result forms of
   0475 to 0480 and 0487 keep theirs.
4. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic selection
   gives the forced legacy run's exit, exact stdout and stderr, effects
   in order and located diagnostics, in both native requests. It covers
   at least:
   - each tree kind alone and nested one to three deep, with each
     admitted leaf, beside numbers, strings, vectors, objects, `()`,
     `None`, a script struct and a tuple struct without bytes;
   - two distinct byte locals; the same bytes at several leaves and
     through each name of a share; a share beside its clone; a push
     within and beyond the capacity, `clear` and an indexed write in a
     later element; and a run-time error in a later element, which
     prints no result;
   - an outer `Err` for every one of these shapes, bare bytes included,
     with the exact stderr and exit 1; `Ok(Err(...))` and
     `Err(Ok(...))`;
   - every byte value from 0 to 255, each escape, empty bytes,
     one-element tuples, object key order; values of 4,095, 4,096, 4,097
     and 5,001 bytes in `Ok`, in `Err` and in a tuple in each; many
     leaves that together pass the preview's total limit; depths 63 and
     64 bare and in `Ok`; and depths 8, 9 and 10 in `Err`;
   - each standard constructor, over a literal and over a bare local,
     after a statement call of 0487: `fn f(a){a.push(98);}` with
     `let x=b"a";f(x);Some(x)` prints `Some(b"ab")`, and
     `let y=x;f(y);(x,y)` prints both leaves with the change. With
     `fn f(a){a}`, `f(x);Err(x)` stays on the legacy VM, since a
     returned parameter needs a tail call, and so does a parameter
     inside a tree;
   - a cycle beside bytes: `let v=[];v.push(v);(v,b"a")` prints
     `([<cycle>], b"a")`;
   - styled output, bare and nested, compared with the legacy VM's
     styled output;
   - the producer as `main` and as a helper forwarded through one and
     two helpers, by tail and by final `return`, grouped and not;
   - controls that already run, each keeping its route and output: the
     whole-result forms of 0475 to 0480 and 0487, with literals, empty
     bytes and 5,001 bytes, their integer results, and the same trees
     without bytes;
   - negatives, each keeping its base route, located refusal and output:
     each form of Decision 3;
   - the files equivalent to C16g's byte-string cases whose results nest
     bytes.

   Where admitting a tree exposes a construct that refuses on its own,
   the map pins both first refusals, with span and kind, and only that
   shift is allowed. Fuel halts follow 0470's Decision 5 and interrupts
   0476. Pinned routes the map finds move in `tests/routing_paths.rs`,
   each with a reason. Frozen fixtures and corpora do not change.
5. Tests. The deciding test is the live file differential of Decision 4,
   with one debug selection per run. Execution-only tests, on fixed and
   sliced execution, show what it cannot:
   - every leaf of the same bytes gives the same store entry, and
     nothing is copied before printing;
   - after a result is printed, bare, in `Ok` and in `Err`, after a
     depth error, an unwinding printer, a failed end of the lifecycle
     and a result dropped unread, the store is back to its count before
     the call, the arguments' own entries counted apart, for every
     result without a cycle. A cycle keeps its entries until the store
     closes, as the heap documents, and leaves none after that;
   - a fuel or cancellation halt before, between and after the elements
     releases everything once, and a resumed slice runs each element
     once;
   - on both drivers, a helper, a guessed function ID, the generic entry
     and the host entry still refuse a `main` that returns bytes; the
     file entry gives out no root and no resumable call; and the byte
     access refuses on an ordinary view, on a session's and on a view of
     another result.

   Tests of the removed observer that check a rule still in force move
   to the new path. The hand-off lists each one with where it went, and
   none is dropped without a reason.
6. Identities and the gate. The gate, its limits and its cumulative cap
   do not change. The screen that required identical compiled bodies is
   replaced for this record:
   - The map names the scored bodies expected to change. Any other
     scored body whose compiled code differs on the exact exports is
     listed and attributed before the gate runs. A difference alone does
     not stop the record.
   - Every executed difference on a scored row is attributed. The byte
     test sits only inside the branch where the printer already found an
     opaque value, so ranges, iterators and host values may meet it and
     nothing else does. A new check on any other value stops the record.
   - The parked port added 53 W to installed dispatch, 50 in argument
     collection and 3 moves in `run_cli`, and left 21 W under the
     allowance of the native-off rows. If the candidate exceeds that
     allowance, the record stops for its cause; the limit does not move.
   - Rendering lies outside the gate's window, so it gets one
     measurement, frozen in the map before any edit. The program builds
     the vector of the integers 0 to 99,999 in a loop and returns it. It
     runs from the exact release images of the base and the candidate on
     nano, with `--color=never`, `--native=off` and one budget that lets
     it finish. The measure is one Callgrind run each: total Ir, callees
     and libraries included, from the entry to the return of the single
     top-level call of `rnx::format::execution::render`. The VM, the
     building of the vector, the write to stdout and the teardown are
     outside it, and recursive calls are not summed. The record stops if
     the call is absent or ambiguous, if the route, exit or stdout
     differs from the map's, or if 100 times the candidate's count
     exceeds 101 times the base's.
   - Each hook on an ordinary lowering path recognizes a tree with a
     byte leaf before any allocation or state change. A test of
     compilation shows the scored workloads and ordinary tails of
     tuples, vectors, objects, options and results allocating exactly as
     on 92e96eab.
   - The debug frames of the recursive lowering and printing functions
     the change touches do not grow, every depth that lowers or prints
     on the base still does, and both stack headroom tests pass before
     the suites.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The docs
   successor runs before publication.
8. Next. The method tables that let `Bytes` be a receiver without moving
   any existing method's route come next, as Gemini mapped them (seq
   56803). Then the run-time operations and general admission: `len`,
   reads, writes and push dispatch on a byte value where the ordinary
   type tests fail, byte values may live in containers, captures and
   mixed helpers, and the compile-time proofs of 0474 to 0488 are
   deleted as they fall out of use. No codegen record is planned.

## Controls

1. Map. Before any edit, Codex writes, on 92e96eab:
   - the change surface, file by file, with the lines each change may
     touch, and what is deleted;
   - every caller of the observer path and of `ViewKind`,
     `needs_file_observer` and `returns_file_bytes`, tests,
     `engine/image` and the adapters included, and what each becomes;
   - how the sealed file entry keeps each rule of Decision 1 on both
     drivers, in the ordinary file route's order of validation; where
     the guard takes the root and each path that releases it; and how
     the byte right is bound to one view;
   - how the standard constructors are told from 0487's calls, and every
     first refusal that could move;
   - every place where the whole-result forms print differently through
     the ordinary path, if any: limits, styling, the debug line, the
     order of the lifecycle's end and the output, and the text of each
     failure;
   - the admission rule against the parked map (0851fb4f), with each
     difference, the outer `Err` first;
   - the legacy result of every case of Decision 4 from the oracle, both
     first refusals of each shifted case, every pinned route that
     changes, and the budget and interrupt cases with their pass rules;
   - the scored bodies expected to change, the allocation comparison's
     inputs, the routes of the 51 core examples, the identity changes,
     the naming delta, the Miri pins and the test counts.

   Both reviewers accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 4 passes in both native
   requests, and the execution-only tests of Decision 5 pass. A lost
   success, a changed result, a repeated or lost effect, an unintended
   route, an unexplained diagnostic, a double release or a retained
   entry stops the record.
3. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests,
   except a move the map predicts. The corpus passes its 118 programs in
   each mode. The defined dynamic symbols equal 92e96eab's, or the map
   predicts each change.
4. Exclusions. No file under `plans/` changes except this record's two
   documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 92e96eab`.
5. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
