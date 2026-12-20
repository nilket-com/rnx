# ADR 0479: A byte local returned directly from a file runs on the execution engine

Status: Proposed

Base: published 58428ad2 (ADR 0478).

## Problem

1. ADR 0478 finished row 5's six examples of the legacy VM's
   retirement. In each native request, 15 of the 51 core examples
   now select execution and 36 select the legacy VM: 14 generators or
   streams, 20 asynchronous or selection programs and two admission
   or diagnostic cases, none of them a byte case (Codex's view, seq
   55429). The rest of row 5 takes byte strings off the legacy VM
   everywhere they still need it, in four parts in dependency order:
   byte values and their API, constants and sessions, the host
   boundary, and a binary round trip through both engines as the exit
   test. No remaining cut moves a core example.
2. The smallest first cut is a file that returns a byte local
   directly:

   ```
   pub fn main(_){println!("once");let x=b"abc";x}
   ```

   It prints `once` and `b"abc"` through the legacy VM with the first
   refusal `ByteStr`, in both requests, and so does `return x`. The
   same bytes returned by 0478's match, on a miss, run on execution.
   Tests in `tests/routing_paths.rs` and the byte library tests pin
   these routes; the map lists them.
3. The analysis treats the tail `x` as an escape of the local, so the
   local is forbidden and `bind_local_bytes` refuses at its
   initializer. The sealed byte return
   (`rune/crates/rune/src/execution/frontend/byte_returns.rs`)
   recognizes producers that end in a clone or in 0478's match, not
   one that ends in the local itself. The bytes-only file entry and
   its observer already show a byte result and release it.

## Decision

1. In a synchronous file, the program runs on the execution engine when
   the sealed byte return's producer, which may be the resolved `main`
   itself, ends in a byte local itself: the body's tail or a final
   `return` of that local, by binding identity, possibly grouped. The
   local may be bound by a literal, a conversion or 0475's copy rule,
   and earlier approved reads and legal pushes stay. Only the returned
   binding is exempt, only at that tail site and only once the return is
   sealed; every other use of it keeps today's analysis, and every other
   local passes its ordinary checks unchanged, so a program may hold
   other byte locals beside it. A copy returns its own charged leaf,
   including any push after the copy. A failed proof gives the base
   refusal at the local's original initializer before any effect: for a
   copy, at the literal or conversion it was copied from. The chain from
   `main` to the producer meets every condition the sealed byte return
   has today. No condition is folded.

   The result is the local's bytes at their live contents, the same
   handle with no copy and no new charge, shown as the legacy VM shows
   it. The successful return is observed once, at most the display
   limit together with the full length, and the bytes are released
   before the entry returns, on every exit. Both file entries accept
   the program, the bytes-only entry and 0478's entry for either
   result, and each accepts only the resolved `main` of the chain; the
   client keeps its entry choice and calls 0478's entry as today. The
   ordinary entry refuses the program and every member, and no byte
   root reaches the client.
2. Nothing else moves. Each of these keeps today's route and
   refusal: a match whose only arm is the wildcard; the local inside
   any expression other than groups, such as a block, a method call,
   a tuple or a call argument; a `return` of the local that is not
   the producer's tail; returning an alias of the local; a forbidden
   use of the returned local or of any other local, which no other
   binding can justify; a capture; 0476's `len` and any
   other consumer of the result; asynchronous files, generic
   compilation, sessions and the host. The sealed clone, 0476's
   length and 0478's match keep their behavior. No opcode is added,
   and no fixed selector changes.
3. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic
   selection gives the forced legacy run's exit, exact output, effects
   in order and located diagnostics, in both native requests. The
   differential covers at least:
   - the example, `return x`, grouped forms, and the producer in a
     helper module reached through one and two forwarding helpers and
     through a reexported `main`;
   - literal, converted and copied locals, a copy of a copy, and
     empty, NUL, high-byte and 4,097-byte literals;
   - legal pushes before the return, including NUL and `0xff`, and a
     push on a copy after it was made;
   - two independent byte locals, returning either, and a scalar
     shadow of the same name beside the returned local;
   - effects in order before the return, in `main`, in each helper
     and in the producer, and a located run-time failure before it;
   - controls that already run, each keeping its route, output and
     result: the sealed clone, 0476's length, 0478's match and a
     scalar tail;
   - negatives, each keeping its base route, located refusal and output,
     with the fallback before any effect: each form of Decision 2, a
     second caller and a function value of a member, a script call of
     `main`, an additional `return`, a label in a forwarder, a cycle,
     wrong arity, a forbidden use of a sibling local, `leaf().len()` on
     a direct producer, a direct producer beside a sealed clone or a
     0478 match in either order, and a failed proof on a copy and on a
     converted source, each keeping the earliest base refusal. Where
     such a negative has no runnable legacy program, it is a frontend
     negative pinned to its first diagnostic instead.

   Where provisionally admitting the local's initializer exposes a
   construct that refuses on its own, so that the base and the
   candidate refuse at different places, the map pins both first
   refusals, span and kind, and only that shift is allowed, with the
   route, output and fallback before any effect unchanged. Fuel halts
   follow 0470's Decision 5; interrupts follow 0476: an asynchronous
   negative carries the live signal, and injected cancellation covers
   the admitted path. Every core example keeps its route, so 36 still
   select the legacy VM in each request.
4. The pinned routes of these programs in `tests/routing_paths.rs`
   move to the positives, and the byte library tests split the file
   success from the generic refusal, which stays. The map lists every
   pinned test or fixture whose route changes, and each moves with a
   reason.
5. Tests. As in 0474 to 0478, the deciding test is a live file
   differential at ample work in `tests/routing_paths.rs`, comparing
   forced legacy with the candidate's automatic selection in both
   native requests, with one debug selection of execution per
   positive and, per negative, the base route and, except as
   Decision 3 allows, the base refusal. Execution-only tests, on fixed
   and sliced execution through the entry's own observation and
   release, show what forced legacy cannot:
   - the returned bytes are the local's own handle, charged once at
     its capacity, read once at limits 0, 1, 4,096 and unbounded with
     the full length, and released before the entry returns;
   - the entries: prepare and invoke refuse the program and every
     member, both file entries refuse every member and run `main` on
     each of repeated invocations, and both give the same result;
   - cleanup on a run-time error, fuel exhaustion, cancellation and
     an observer that unwinds;
   - zero retained entries and bytes after every exit.
6. Identities and gate as in 0474's Decision 6, with the same screen
   before any gate run, including the client's entry choice, ordinary
   preparation and synchronous closure, and the same libc provision
   for native-on setup. Any other executed difference on a scored
   route stops the record.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
8. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on 58428ad2:
   - the change surface, file by file, with the lines each change
     may touch; which functions the scored programs execute, by their
     labels in the retained profiles; and how the change leaves every
     body they execute unchanged, including the client's ordinary
     file entry and the function that chooses the entry;
   - how the producer is proved and the tail exempted, how both file
     entries show the result and release it while the client's entry
     choice stays as it is, and why no form of Decision 2 is admitted;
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
3. Scope. Product changes stay within the map's change surface. All
   51 core examples keep their engine, stdout and exit in both native
   requests. The corpus passes its 118 programs in each mode. The
   defined dynamic symbols of the engine image and the installed
   client equal 58428ad2's, or the map predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 58428ad2`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
