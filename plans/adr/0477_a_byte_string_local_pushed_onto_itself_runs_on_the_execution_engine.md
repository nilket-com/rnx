# ADR 0477: A byte string local pushed onto itself runs on the execution engine

Status: Proposed

Base: published 7d77abb5 (ADR 0476).

## Problem

1. ADR 0476 took the third cut of row 5 of the legacy VM's
   retirement. After it, 38 of the 51 core examples select the legacy
   VM in each native request, and two of them belong to row 5.
   0476's Results placed this cut, `byte-push-alias`, a main file
   that prints `once` and calls this helper:

   ```
   pub fn value(){let x=b"abc";if false {x.push(x)};x.push(65);42}
   ```

   It prints `once` and `42` through the legacy VM with the first
   refusal `ByteStr`, in both requests (Codex's row 5 view,
   `REPORT.md` 7694a600). Lines 239-245 and 4833-4838 of
   `tests/routing_paths.rs` pin that route.
2. `eligible_byte_bindings`
   (`rune/crates/rune/src/execution/lower/literal_bytes.rs`) already
   approves `x.push(v)` as a read of its receiver, but walks the
   argument as an ordinary expression, so the argument `x` is an
   ordinary use and forbids the local, and `bind_local_bytes` refuses
   at the initializer. The analysis does not ask whether the branch
   runs, and the legacy VM does not fold it either.
3. Run, a self-push fails on the legacy VM: in a main file,
   `let x=b"a";x.push(x);42` exits 1 with no output and a located
   type error at the push, "Expected number type, but found
   `std::bytes::Bytes`" (Codex's row 5 boundary receipt, seq 55229).
   The execution engine already passes the same slot for both
   operands, and its store rejects a byte argument with the same
   kind of error before any change, growth or charge.

## Decision

1. In a byte local's analysis, the argument of a one-argument
   unparameterized `push` on that local is an approved read when it
   is that same local, by binding identity, possibly grouped. The
   exception covers exactly that argument edge at each such call;
   every other argument expression is walked as before, and the local
   still refuses if any forbidden use remains. A program whose byte
   local is otherwise eligible then runs on the execution engine
   whether or not the push runs. This holds for a literal source, a
   converted source and a copy bound by 0475's rule, in 0474's
   contexts: synchronous generic compilation, files with their loaded
   modules and admitted asynchronous file bodies, while the generic
   API still refuses an asynchronous function first and
   `Context::new()` and sessions keep `ByteStr`. No condition is
   folded. A self-push that runs fails as on the legacy VM: a located
   type error at the push before any change to the local, before any
   growth or charge, and before any later effect.
2. Nothing else moves. Every other argument keeps today's route: a
   forbidden one keeps its refusal, such as another byte local or a
   copy, an alias of the local, a distinct binding of the same name,
   and any expression that uses the local in a forbidden way, such as
   a block that passes it to a call; an argument that is already an
   approved read or no use of the local, such as `x.len()` or an
   integer, keeps running as today. Every other use, the capture and
   copy vetoes, the host and `byte-partial-match` keep their routes
   and refusals. No opcode is added, and no fixed selector
   changes.
3. Results are the legacy VM's. With ample work, for every program
   the differential covers, the candidate's automatic selection gives
   the forced legacy run's exit, exact output, effects in order and
   located diagnostics, in both native requests. The differential
   covers at least:
   - the example, from a helper module and in the main file;
   - literal, converted and copy locals, and empty, NUL, high-byte and
     long literals;
   - a self-push under a constant false condition, under a condition
     that is false only at run time, and in a loop that never runs,
     each followed by integer pushes and reads of the local;
   - a self-push that runs, after an effect, with no later effect,
     from each source, with a bare and a grouped argument, and one
     nested in another push's argument, `x.push({x.push(x);1})`;
   - a self-push beside `x.push(x.len())` in one body, and in an
     asynchronous file body;
   - controls that already run, each keeping its route, output and
     result: `x.push(x.len())`, an integer argument and a shadowing
     binding that leaves the local's uses approved;
   - negatives, each keeping its base route, located refusal and
     output, with the fallback before any effect: each forbidden
     argument of Decision 2, among them `x.push({let x=b"b";x})`,
     two arguments, a parameterized `push`, a capture or escape of
     the local, and a self-push beside another forbidden use.

   Where the base and the candidate refuse at different places, the
   map pins both first refusals, span and kind, and only that shift
   is allowed, with the route, output and fallback before any effect
   unchanged. Fuel halts follow 0470's Decision 5; interrupts follow
   0476: an asynchronous negative, refused by a forbidden use apart
   from any self-push, carries the live signal, and injected
   cancellation covers the admitted path. The example moves
   to execution with the same stdout and exit, so 37 select the legacy
   VM in each request.
4. The pinned routes at lines 239-245 and 4833-4838 of
   `tests/routing_paths.rs` move to the positives, and so do the byte
   library tests' self-push refusals, in files and in generic
   compilation, since both contexts take part. The map lists every
   other pinned test or fixture whose route changes, and each moves
   with a reason.
5. Tests. As in 0474 to 0476, the deciding test is a live file
   differential at ample work in `tests/routing_paths.rs`, comparing
   forced legacy with the candidate's automatic selection in both
   native requests, with one debug selection of execution per
   positive and, per negative, the base route and, except as
   Decision 3 allows, the base refusal. Execution-only tests, on fixed
   and sliced execution, show what forced legacy cannot:
   - a self-push that runs fails with the type error at the push's
     span, with the local's length, contents and charge unchanged
     and no later effect;
   - with a byte limit that leaves no room to grow, the self-push
     still fails with the type error and not `StoreCapacity`;
   - the decoded push receives the local as both operands, bare or
     through a grouped temporary;
   - zero retained entries and bytes after every exit, the error
     included.
6. Identities and gate as in 0474's Decision 6, with the same screen
   before any gate run and the same libc provision for native-on
   setup. Any other executed difference on a scored route stops the
   record.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
8. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on 7d77abb5:
   - the change surface, file by file, with the lines each change
     may touch; which functions the scored programs execute, by their
     labels in the retained profiles; and how the change leaves every
     body they execute unchanged;
   - how the self-argument is recognized, and why no argument of
     Decision 2 is;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, and both first refusals of any shifted case;
   - the store state and the diagnostic the execution-only tests of
     Decision 5 expect;
   - the differential's cases, each with its forced legacy result on
     the base, its expected candidate route and the reason, and the
     boundary cases with their pass rules;
   - every pinned test and fixture whose route changes;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   Both reviewers accept it, and the Results cite its hash.
2. Differential. At ample work, every case gives the forced legacy
   result on the candidate's automatic route in both native requests.
   Each positive has a single execution selection, each control keeps
   its route, output and result, and each negative keeps its base
   route and, except as Decision 3 allows, its base refusal. The
   execution-only tests of Decision 5 pass on fixed and sliced
   execution, and the budget and interrupt cases pass the
   boundary rules of Decision 3. A lost success, a repeated effect, a
   changed result, an unexplained diagnostic change, an unintended
   route or a retained store entry stops the record.
3. Scope. Product changes stay within the map's change surface. Of
   the 51 core examples, 50 keep their engine, stdout and exit in
   both native requests, and the example of Problem 1 moves to
   execution with the same stdout and exit. The corpus passes its 118
   programs in each mode. The defined dynamic symbols of the engine
   image and the installed client equal 7d77abb5's, or the map
   predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 7d77abb5`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
