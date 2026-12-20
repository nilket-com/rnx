# ADR 0478: A byte match returning an integer or the matched local runs on the execution engine

Status: Proposed

Base: published e8ad4089 (ADR 0477).

## Problem

1. ADR 0477 took the fourth cut of row 5 of the legacy VM's
   retirement. After it, 37 of the 51 core examples select the legacy
   VM in each native request, and one of them belongs to row 5.
   0477's Results placed this cut, `byte-partial-match`, a main file
   that prints `once` and returns the result of this helper:

   ```
   pub fn value(){let x=b"abc";match x {b"abc"=>42,_=>x}}
   ```

   It prints `once` and `42` through the legacy VM with the first
   refusal `ByteStr`, in both requests (Codex's row 5 view,
   `REPORT.md` 7694a600). The map lists the tests and fixtures that
   pin that route.
2. The analysis already admits a match on a byte local with literal
   byte patterns, and the match itself runs on execution: the
   scrutinee is an approved read, and every arm writes one result
   slot. The wildcard's body `x` is not a read but an escape of the
   local, so the local is forbidden, and `bind_local_bytes` refuses
   at its initializer.
3. Returning the local is a byte return, and two pieces are missing
   (Codex's note, seq 55306):
   - the sealed byte return
     (`rune/crates/rune/src/execution/frontend/byte_returns.rs`)
     recognizes a producer that ends in a clone; a match that returns
     either an integer or the local itself is not one;
   - the byte-file entry's observer accepts only bytes, so an integer
     result would fail, and the ordinary entry must not hand a byte
     root to the client.

   On the legacy VM, the same function in `main` prints `once` and
   `42` when the first arm matches, `once` and `b"abc"` against
   `b"xyz"`, and `once` and `b"abcd"` after `x.push(100)`, each with
   exit 0.

## Decision

1. In a synchronous file, the program runs on the execution engine
   when the sealed byte return's producer, which may be the resolved
   `main` itself, ends in a match on a byte local with:
   - one or more arms, each with an unguarded literal byte pattern
     and an integer literal body;
   - then a last arm, an unguarded wildcard whose body is that same
     local, by binding identity, possibly grouped.

   An integer literal is a signed or unsigned integer literal in the
   HIR, possibly grouped, decided for each arm independently: a
   negative literal, a byte character such as `b'A'` and a suffixed
   integer are integer literals, and the result keeps the literal's
   kind and value.

   The local may be bound by a literal, a conversion or 0475's copy
   rule, and earlier approved reads and legal pushes stay. The
   wildcard's body is exempt from the forbidden uses only at that site
   and only once the return is sealed; every other use of the local
   keeps today's analysis. A failed proof gives the base refusal at the
   local's original initializer, before any effect: for a copy, at the
   literal or conversion it was copied from, `ByteStr` or `Method`, not
   at the copy. The chain from `main` to the producer meets every
   condition the sealed byte return has today: one producer, no cycle,
   each member called exactly once and only by its predecessor, no
   function value of a member, no script call of `main`, and no label,
   other `return`, `?` or `yield` in a member. No condition is folded.

   When a literal arm matches, the program's result is its integer;
   otherwise it is the local's bytes at their live contents. Either
   result is shown as the legacy VM shows it. The bytes are read once,
   at most the display limit together with the full length, and
   released before the entry returns, on every exit. No byte root
   reaches the client: the ordinary entry and the bytes-only entry
   refuse these programs and every member, and they run only through
   an entry that shows either result to an observer and releases it
   before returning.
2. Nothing else moves. Each of these keeps today's route and
   refusal: a match whose only arm is the wildcard, such as
   `match x {_=>x}`; a guard on any arm; a binding or other
   non-literal pattern; a wildcard that is not the last arm; a
   literal arm whose
   body is not an integer literal, including one that reads the local;
   a wildcard body other than the local, such as a copy, another
   local, a block or a method call; a match that is not the
   producer's tail; 0476's `len` and any other consumer of this
   result; asynchronous files, generic compilation, sessions and the
   host. A byte match that already runs keeps its route and result.
   The sealed clone return, 0476's length and the bytes-only API keep
   their behavior. No opcode is added, and no fixed selector changes.
3. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic
   selection gives the forced legacy run's exit, exact output, effects
   in order and located diagnostics, in both native requests. The
   differential covers at least:
   - the example, the direct form in `main`, and chains of one and
     two forwarding helpers;
   - each result: the first arm, a later arm and no arm matching,
     with several literal arms, and an outcome that depends on the
     run-time arguments;
   - integer literals of each kind, among them `-42`, an unsigned
     literal above `i64::MAX`, `b'A'`, a suffixed integer, a grouped
     integer and arms of different kinds;
   - literal, converted and copy locals, and empty, NUL, high-byte
     and long literals, the long one beyond the display limit;
   - a legal push before the match that changes which arm matches;
   - effects in order before the match, in `main`, in each helper and
     in the producer, and a located run-time failure before the
     match;
   - controls that already run, each keeping its route, output and
     result, such as a byte match whose arms all return integers;
   - negatives, each keeping its base route, located refusal and
     output, with the fallback before any effect: each form of
     Decision 2, a second caller and a function value of a member,
     a script call of `main`, an additional `return`, a forbidden
     use of the local elsewhere in the producer, and a failed proof on
     a copy and on a converted source. Where such a negative
     has no runnable legacy program, it is a frontend negative pinned
     to its first diagnostic instead.

   Where provisionally admitting the local's initializer exposes a
   construct that refuses on its own, so that the base and the candidate
   refuse at different places, the map pins both first refusals, span
   and kind, and only that shift is allowed, with the route, output and
   fallback before any effect unchanged. Fuel halts follow 0470's
   Decision 5; interrupts follow 0476: an asynchronous negative carries
   the live signal, and injected cancellation covers the admitted path.
   The example moves to execution with the same stdout and exit, so 36
   select the legacy VM in each request.
4. The pinned routes of the example in `tests/routing_paths.rs` move
   to the positives, and the byte library tests split the file
   success from the generic refusal, which stays. The map lists
   every pinned test or fixture whose route changes, and each moves
   with a reason.
5. Tests. As in 0474 to 0477, the deciding test is a live file
   differential at ample work in `tests/routing_paths.rs`, comparing
   forced legacy with the candidate's automatic selection in both
   native requests, with one debug selection of execution per
   positive and, per negative, the base route and, except as
   Decision 3 allows, the base refusal. Execution-only tests, on fixed
   and sliced execution, show what forced legacy cannot:
   - each result through the new entry: the integer, and the bytes
     read once at most the display limit with the full length, with
     the local released before the entry returns;
   - the entries: prepare and invoke refuse the program and every
     member, the bytes-only entry refuses them, and the new entry
     runs `main` on each of repeated invocations;
   - cleanup on both results, a run-time error, fuel exhaustion,
     cancellation and an observer that unwinds, with fixed and sliced
     execution both going through the entry's own observation and
     release;
   - zero retained entries and bytes after every exit.
6. Identities and gate as in 0474's Decision 6, with the same screen
   before any gate run and the same libc provision for native-on
   setup. Any other executed difference on a scored route stops the
   record.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
8. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on e8ad4089:
   - the change surface, file by file, with the lines each change
     may touch; which functions the scored programs execute, by their
     labels in the retained profiles; and how the change leaves every
     body they execute unchanged, including the client's ordinary
     file entry and the function that chooses the entry;
   - how the producer is proved and the wildcard's body exempted,
     which entry runs the program, how its observer shows each
     result and releases the bytes, and why no form of Decision 2 is
     admitted;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, and both first refusals of any shifted case;
   - the charges and releases the execution-only tests of Decision 5
     expect;
   - the differential's cases, each with its forced legacy result on
     the base, or for a frontend negative its first diagnostic, its
     expected candidate route and the reason, and the boundary cases
     with their pass rules;
   - every pinned test and fixture whose route changes;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   Both reviewers accept it, and the Results cite its hash.
2. Differential. At ample work, every runnable case gives the forced
   legacy result on the candidate's automatic route in both native
   requests. Each positive has a single execution selection, each
   control keeps its route, output and result, each negative keeps its
   base route and, except as Decision 3 allows, its base refusal, and
   each frontend negative gives its pinned first diagnostic. The
   execution-only tests of Decision 5 pass on fixed and sliced
   execution, and the budget and interrupt cases pass the boundary
   rules of Decision 3. A lost success, a repeated effect, a changed
   result, an unexplained diagnostic change, an unintended route or a
   retained store entry stops the record.
3. Scope. Product changes stay within the map's change surface. Of
   the 51 core examples, 50 keep their engine, stdout and exit in
   both native requests, and the example of Problem 1 moves to
   execution with the same stdout and exit. The corpus passes its 118
   programs in each mode. The defined dynamic symbols of the engine
   image and the installed client equal e8ad4089's, or the map
   predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision e8ad4089`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
