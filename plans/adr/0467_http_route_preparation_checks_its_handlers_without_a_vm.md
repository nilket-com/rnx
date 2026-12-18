# ADR 0467: HTTP route preparation checks its handlers without a VM

Status: Proposed

Base: published ee932846 (ADR 0466).

## Problem

1. The retirement of the legacy VM resumes here, at row 3, as the
   vote recorded in 0464's Results and 0466's Decision 10 set. Seven
   product sites still construct that VM
   (`src/routing_inventory.rs:925-933`). The HTTP function check is
   the smallest left: it builds a VM only to look a function up, and
   never runs it.
2. `Program::http_function` (`src/server.rs:197-218`) takes an item
   path and returns the handler's argument count, `None` when no
   compiled function has that name, or a preparation error. Four
   guards run before the lookup, the debug-info prerequisite and
   three signature checks:
   - no debug info is an error, "compiled function metadata is
     unavailable";
   - a hash absent from `debug.functions` is `Ok(None)`;
   - arguments that are not `DebugArgs::Named`, as for a tuple
     struct constructor, are an error, "NAME is not a compiled Rune
     function";
   - a hash absent from `debug.functions_rev` is an error, "NAME has
     no compiled function entry";
   - then it constructs `Vm::without_runtime` over the unit, which
     allocates an empty runtime context with `Arc::try_new`
     (`rune/crates/rune/src/runtime/vm.rs:203-205`), and calls
     `lookup_function`. Either failure is an error, "cannot resolve
     NAME: ERROR". The allocation can fail regardless of the
     compiled source;
   - otherwise it returns the debug argument count.
   `lookup_function` (`vm.rs:376-381`) resolves through
   `lookup_function_by_hash` (`vm.rs:2225-2263`). That returns a
   `Function` for an offset function without checking the count, a
   constructor for a unit or tuple struct with its RTTI, and with no
   unit entry tries the context, which is empty here, giving
   `MissingContextFunction`. The compiler writes a named function,
   an associated function included, under its item path hash into
   the unit's functions, `debug.functions` and `functions_rev`; an
   instance method also gets a separate dispatch hash
   (`rune/crates/rune/src/compile/unit_builder.rs:829-877`). A
   re-export copies the target's unit entry under the alias hash
   without its debug signature (`unit_builder.rs:123-138`).
3. Route preparation calls it four ways
   (`src/http_server/routes.rs`): each route handler must give
   `Some(1)` (line 210); each of the three hooks `not_found`,
   `method_not_allowed` and `bad_request` must give `None` or
   `Some(1)` (line 228); `routes` must give `None` or `Some(0)`
   (line 257); and a compiled `main` beside `routes` logs
   "main is unused" (line 282). Startup errors are located at the
   `routes` function by `http_route_error` (`server.rs:219-251`),
   which gives no location when the `routes` function has no
   annotated instruction. Only a successful check of `main` logs; a
   failed one is ignored. Startup runs a valid `routes` through
   `prepare_with` and `call.run`, and that code may call other
   functions.
4. Since 0464, `Unit::validate_entrypoint`
   (`rune/crates/rune/src/runtime/unit.rs:261-264`) checks an entry
   by hash and argument count with no VM: `MissingEntryHash` on a
   miss, `MissingFunction` for an entry that is not an offset
   function, `BadArgumentCount` on a count mismatch. Column
   preparation already uses it.
5. The routing inventory allows the constructor
   `("src/server.rs", "http_function")`
   (`src/routing_inventory.rs:930`); it has no row of its own. After
   0464 the inventory has 19 rows (6 blocked, 12 with fallback, 1
   direct), 7 constructor sites and 5 file oracles.
6. One test pins the check (`src/http_server/routes.rs:396-410`):
   counts for five valid functions, `None` for a missing name and a
   context function, and an error, without its text, for a tuple
   struct.
7. `src/server.rs` and `src/http_server/routes.rs` are R identity
   inputs (`tools/identity/inputs.tsv:743` and `:716`). Editing only
   R files changes the runner's identity alone.

## Decision

1. `http_function` checks the handler through
   `Unit::validate_entrypoint` with the hash and the debug argument
   count, in place of `Vm::without_runtime` and `lookup_function`.
   The four guards before it keep their order, outcomes and text. It
   returns the same count, and on failure the same "cannot resolve
   NAME: ERROR" form, with the resolver's error.
2. Outcomes stay the same. With enough memory, for every case of
   the map, the candidate gives the base's result: the count,
   `None`, or the error with its text and source location where one
   exists, through `http_function` and through each of the four
   route preparation uses. The map shows, from compiled source,
   which cases reach the lookup at all. A case that reaches it and
   changes its result or text on the candidate stops the record for
   a decision. An unreachable arm is reported with the reason it is
   unreachable. The base's failure to allocate the runtime context
   goes away on purpose; the Results report it as removed. No
   allocation sweep is added.
3. Validation itself executes nothing. Successful startup still runs
   `routes`, as today. The tests use `routes` bodies that return for
   successful startup, panicking bodies in every function the check
   must never invoke, and a panicking zero-argument `routes` where it
   shows that the check alone does not run it. Constructors have no
   body to instrument.
4. The routing inventory drops the allowed constructor of
   `http_function`, and a positive wiring check requires
   `http_function` to call the unit's method. Every row, every other
   constructor site and every file oracle is unchanged: 19 rows (6
   blocked, 12 with fallback, 1 direct), 6 constructor sites and 5
   file oracles.
5. Tests pin the outcomes exactly against the frozen base surface:
   each case's result and text from `http_function`, and each route
   preparation path's startup error, with its location where one
   exists, or its success and log events, including a `main` whose
   check fails and is ignored. The existing test keeps its
   assertions.
6. Rune does not change. `src/server.rs` keeps its other VM in
   `execute` (`server.rs:329`), the server rows (15 and later) and
   the other constructor sites keep theirs, and the HTTP server
   still invokes handlers on the legacy VM.
7. Identities and gate. The map predicts which identities change,
   expected the runner's alone, and the candidate reproduces them
   independently. The gate passes its committed rules, including
   `base_per_mille_v1`, and the Results disclose every row with
   `ordinary_pass_all=false`. Each per-record W or T difference is
   attributed by phase and function
   from retained profiles before hand-off. Loader work that the
   relocation phase or matched dispatch profiles attribute with zero
   residual is reported, not a stop. A native setup difference from
   a moved inlining boundary is reported, not a stop, when all four
   conditions of 0466's exception (seq 53808) hold: execution W and
   T deltas are zero at both sizes, with growth deltas zero and the
   native-off inner counts unchanged; the gate passes its committed
   rules; the function attribution reconciles with zero residual;
   and the call counts of the operations involved match by caller.
   Any other executed difference on a scored route stops the record.
   The fixed-route recipe does not change.
8. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
9. The Results place the next record. 0466's Results placed the
   narrow column kernel record after this one; the Results say
   whether that still holds.

## Controls

1. Map. Before any edit, Codex writes, on ee932846:
   - the change surface, file by file, with the lines each change
     may touch;
   - the case matrix, each case classified by its base result and
     text from `http_function`: missing names (plain, nested, a
     context function); unit, tuple and named-field structs, an enum
     variant, a constant and a module; functions of each arity from
     0 to 3, sync and async, top-level and nested; a kept associated
     function and an instance method by item path, with `self`
     counted where present; a public re-export and its target; and
     any other compiled item kind the map finds;
   - for each case, which of the four guards or the lookup decides
     it, and for the lookup, whether any compiled source can reach
     its failure; for each HTTP-addressable entry that passes the
     guards, that the debug argument count equals the unit's; and
     for generated closures and async blocks, whose counts can
     differ (`rune/crates/rune/src/compile/compile.rs:636-696`),
     why the check can or cannot reach them;
   - each route preparation path with each relevant case: a route
     handler, each hook, `routes` and `main`, with the startup error,
     its location and the log events;
   - the inventory before and after, the predicted identity changes,
     the naming delta and the test count changes.

   Both reviewers accept it, and the Results cite its hash.
2. Answers. Every case gives the map's base result and text, through
   `http_function` and through route preparation.
3. No VM. The inventory's constructor scan finds no VM in
   `http_function`, and its wiring check finds the unit's method.
   No function the check must never invoke runs during
   preparation.
4. Scope. Product changes stay within the map's change surface. The
   51 core examples keep their engine, stdout and exit in both
   native requests. The corpus passes its 118 programs in each mode.
   The defined dynamic symbols of the engine image and the installed
   client equal ee932846's, or the map predicts each change.
5. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision ee932846`.
6. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
