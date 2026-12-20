# ADR 0476: Main returning the length of a forwarded byte clone runs on the execution engine

Status: Proposed

Base: published 9ab8d0fc (ADR 0475).

## Problem

1. ADR 0475 took the second cut of row 5 of the legacy VM's
   retirement. After it, 39 of the 51 core examples select the legacy
   VM in each native request, and three of them belong to row 5.
   0475's Results placed this cut, `byte-return-checked-use`:

   ```
   fn leaf(){let x=b"ab";x.clone()} fn relay(){leaf()}
   pub fn main(args){println!("once");relay().len()}
   ```

   It prints `once` and `2` through the legacy VM with the first
   refusal `ByteStr`, in both requests (Codex's row 5 view,
   `REPORT.md` 7694a600). The same program without `relay`, with
   `leaf().len()` in `main`, refuses the same way. Lines 1153-1159
   and 4841-4847 of `tests/routing_paths.rs` pin those routes.
2. A synchronous file may already return a byte clone from `main`
   through a chain of helpers, each ending in one unconditional call
   of the next: `Returns::tail` and `Returns::seal`
   (`rune/crates/rune/src/execution/frontend/byte_returns.rs`) prove
   the chain on resolved identities and make its members internal,
   and the client renders the bytes through its byte-file route. A
   tail of `main` that calls a method on the chain's result is not a
   forwarding call, so `main` has no edge, sealing fails at its first
   lookup, and the leaf's saved refusal applies before any effect.
3. Three further pieces are missing (Codex's note, seq 55132):
   - plain `len` lowers to `Op::Len`, which on execution reads
     iterators and rejects a byte value; the byte local's length
     operation exists but reads a bound local;
   - a sealed chain marks `main` as returning bytes, which routes the
     client to the byte-file entry, whose observer accepts only bytes
     and cannot return a scalar;
   - marking `main` internal without that route leaves no entry at
     all.

## Decision

1. In a synchronous file whose resolved `main`, reexports included,
   ends in one unconditional call of the unparameterized method
   `len` with no arguments, whose receiver is a resolved call of a
   script function that starts a sealed byte return chain, the
   program runs on the execution engine. The chain
   may be the producer alone or any number of forwarding helpers,
   under every condition the sealed byte return has today: one
   producer, no cycle, each member called exactly once and only by
   its predecessor, no function value of a member, no script call of
   `main`, and no label, other `return`, `?` or `yield` in a member.
   The tail may be a final `return` or grouped, as the sealed tail
   may.

   The chain's result is admitted and charged as the sealed return's
   is, read once for its length, and released before `main` returns.
   The chain's members stay internal, so no raw call of a member is
   possible, and no byte value reaches any caller. `main` returns the
   length, with the value, type and rendering the legacy VM gives,
   through an entry that leaves the client's file route unchanged,
   and the byte-file entry is not selected. A sealed `main` is
   internal today only because it returns bytes; a scalar exposes no
   byte root, so the ordinary entry is preferred.
2. Nothing else moves. Any other consumer of a chain's result keeps
   today's route and refusal: another method, `len` with arguments,
   `len` inside an expression, a binding, an argument, a condition,
   a `len` outside `main`'s tail, and a conditional tail. A method
   named `len` on any other value, including a value of another type
   from a script call, keeps its route and result. Generic
   compilation, asynchronous files, sessions and the host keep their
   refusals, as do the other two row 5 cases. No opcode is added,
   and no fixed selector changes.
3. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic
   selection gives the forced legacy run's exit, exact output, effects
   in order and located diagnostics, in both native requests. The
   differential covers at least:
   - the example, the direct form `leaf().len()`, and chains of two
     and three helpers;
   - literal and converted leaf sources, and empty, NUL, high-byte
     and long literals;
   - a final `return`, and groups around the call and the tail;
   - a leaf that also keeps a local copy before its sealed clone;
   - effects in order before the length is read: in `main` before
     the call, in an effectful argument of the receiver call, in each
     helper, and in the leaf before its clone; and a located run-time
     failure before the value returns, such as a panic in a helper
     before its final call;
   - controls outside the cut, each keeping its base route, output
     and result with no new refusal: `len` on a script call that
     returns a non-byte value, such as a `Vec`, and name collisions,
     such as a script function or another type's method named `len`
     and a member's name reused by a method;
   - negatives, each keeping its base route, located refusal and
     output, with the fallback before any effect: each consumer of
     Decision 2, with effects after the length is read where the
     consumer is not the tail; a second caller and a function value
     of a member; a script call of `main`; and an additional or
     non-tail `return`, a label, `?`, `yield` or a cycle in a member.
     Where such a negative has no runnable legacy program, it is a
     frontend negative pinned to its first diagnostic instead.

   Where the base and the candidate refuse at different places, the
   map pins both first refusals, span and kind, and only that shift is
   allowed, with the route, output and fallback before any effect
   unchanged. Fuel halts and interrupts follow 0470's Decision 5. The
   example moves to execution with the same stdout and exit, so 38
   select the legacy VM in each request.
4. The pinned routes at lines 1153-1159 and 4841-4847 of
   `tests/routing_paths.rs` move to the positives. The generic
   refusal in the byte return tests stays, and so does the second
   caller negative. The map lists every other pinned test or fixture
   whose route changes, and each moves with a reason.
5. Tests. As in 0474 and 0475, the deciding test is a live file
   differential at ample work in `tests/routing_paths.rs`, comparing
   forced legacy with the candidate's automatic selection in both
   native requests, with one debug selection of execution per
   positive and, per negative, the base route and, except as
   Decision 3 allows, the base refusal. Execution-only tests, on fixed
   and sliced execution, show what forced legacy cannot:
   - the chain's result charged at its live length while `main`
     reads it, read once, and released before `main` returns;
   - at the leaf's clone, where the store lacks room for the copy, a
     byte limit one short fails with `StoreCapacity` at the clone's
     span before any later work, and the exact limit and one more
     succeed, on both drivers;
   - the entries: prepare and invoke refuse every member, the
     byte-file entry refuses every member and `main`, and `main`'s
     entry returns the length, admitting and releasing the chain's
     bytes on each invocation;
   - zero retained entries and bytes after every exit.

   Budget and interrupt boundaries follow 0470's Decision 5.
6. Identities and gate as in 0474's Decision 6, with the same screen
   before any gate run and the same libc provision for native-on
   setup. Any other executed difference on a scored route stops the
   record.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
8. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on 9ab8d0fc:
   - the change surface, file by file, with the lines each change
     may touch; which functions the scored programs execute, by their
     labels in the retained profiles; and how the change leaves every
     body they execute unchanged, including the function holding the
     `Op::Len` arm and the client's ordinary file entry;
   - how `main`'s terminal consumer is proved and bound to its exact
     site, which entry `main` uses and how the client's file route
     stays unchanged, and why no consumer of Decision 2 and no other
     caller is admitted;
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
   execution-only tests of Decision 5 pass on fixed and
   sliced execution, and the budget and interrupt cases pass the
   boundary rules of 0470's Decision 5. A lost success, a repeated
   effect, a changed result, an unexplained diagnostic change, an
   unintended route or a retained store entry stops the record.
3. Scope. Product changes stay within the map's change surface. Of
   the 51 core examples, 50 keep their engine, stdout and exit in
   both native requests, and the example of Problem 1 moves to
   execution with the same stdout and exit. The corpus passes its 118
   programs in each mode. The defined dynamic symbols of the engine
   image and the installed client equal 9ab8d0fc's, or the map
   predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 9ab8d0fc`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
