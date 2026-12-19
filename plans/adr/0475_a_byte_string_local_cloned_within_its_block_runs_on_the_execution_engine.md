# ADR 0475: A byte string local cloned within its block runs on the execution engine

Status: Proposed

Base: published ee7b1b3a (ADR 0474).

## Problem

1. ADR 0474 took the first cut of row 5 of the legacy VM's
   retirement. After it, 41 of the 51 core examples select the legacy
   VM in each native request, and five of them belong to row 5.
   0474's Results placed this cut: a byte local's independent clones.
   Each example is a main file that prints `once` and calls a helper
   module:

   ```
   pub fn value(){let x=b"abc";x.clone();42}
   pub fn value(){let s="abc";let x=s.into_bytes();
   let copy=x.clone();42}
   ```

   Both print `once` and `42` through the legacy VM, the first with
   the first refusal `ByteStr` (`byte-discarded-clone`) and the second
   with `Method` (`bytes-into-held-clone`), in both requests (Codex's
   row 5 view, `REPORT.md` 7694a600). Lines 225-252 of
   `tests/routing_paths.rs` pin those routes.
2. `eligible_byte_bindings`
   (`rune/crates/rune/src/execution/lower/literal_bytes.rs`) exempts
   a `clone()` receiver only at `clone_tail`, the tail that forwards a
   copy to a sealed file return. Anywhere else the walk visits the
   receiver as an ordinary variable and marks it forbidden, so
   `bind_local_bytes` refuses at the initializer: `ByteStr` at the
   literal, or `Method` at an `into_bytes` conversion, before the clone
   is lowered.
3. The execution engine already copies a byte local:
   `Store::clone_local_bytes`
   (`rune/crates/rune/src/execution/heap/literal_bytes.rs:96-106`)
   admits a distinct leaf and copies the live slice. The lowering arm
   that emits `CLONE_LOCAL_BYTES`
   (`rune/crates/rune/src/execution/lower.rs:3089-3091`) also records
   every clone as a return producer
   (`rune/crates/rune/src/execution/frontend.rs:916-917`), which the
   sealed file-return proof then checks. A clone that stays in its
   block is not a return producer.
4. A converted source also leaves its moved `String` in the store
   (`rune/crates/rune/src/execution/heap/taking.rs`), so the number of
   live entries and the bytes they hold differ.

## Decision

1. A zero-argument `clone()` of a byte local runs on the execution
   engine in two positions in the block that declares the local:
   - as an expression statement, `x.clone();`, whose copy is
     released at once;
   - as the whole initializer of a `let` that binds a named local,
     `let copy=x.clone();`, whose copy is then a byte local in its
     own right, eligible under the rule for any bound byte local:
     never read, or read only in approved ways.

   The clone is an approved read of its receiver. The copy is a
   distinct live store entry with its own handle and contents, and
   changing one never changes the other; its payload charge equals
   its live length, zero for an empty copy, which needs no backing
   allocation. If the bound copy has a forbidden use, the clone is
   not approved and its receiver refuses as today, so a forbidden use
   anywhere along a chain of copies, as in
   `let c=x.clone();let d=c.clone();` with `d` returned, vetoes every
   clone back to the original, which refuses at its initializer:
   `ByteStr` for a literal, `Method` for a conversion. A local clone
   is not a return producer. The sealed file-return clone keeps its
   route and checks, with the original as its only receiver: in
   `let c=x.clone();x.clone()` the tail is the producer and `c` a
   local copy, while a bound copy as the tail's receiver, as in
   `let c=x.clone();c.clone()`, keeps the original refused at its
   initializer.
2. Nothing else moves. A clone in any other position keeps today's
   route and refusal: as an argument, in a chain such as
   `x.clone().len()`, as a block tail other than the sealed return,
   a bound copy as the sealed tail's receiver, returned, bound to a
   wildcard, in a nested block or closure, or with arguments. The
   other three row 5 cases, conversions themselves, constants,
   patterns, sessions and the host keep theirs. The contexts are
   0474's. No opcode is added, and no fixed selector changes.
3. Results are the legacy VM's. With ample work, for every program
   the differential covers, the candidate's automatic selection gives
   the forced legacy run's exit, exact output, effects in order and
   located diagnostics, in both native requests. The differential
   covers at least:
   - both examples, from a helper module and in the main file;
   - literal and converted sources, and empty, NUL, high-byte and
     long literals;
   - a bound copy never read, and read by each approved read;
   - a push into the copy, then the source's length and contents,
     and the reverse;
   - two clones of one source, and a clone of a bound copy read by
     an approved read, as in `let d=c.clone();d.len()`;
   - shadowing, loop re-entry, early return, `?` and a run-time
     error after the clone;
   - a local clone and the sealed file-return clone in one function,
     `let c=x.clone();x.clone()`;
   - negatives, each keeping its base route, located refusal and
     output, with the fallback before any effect: each position of
     Decision 2, among them `let c=x.clone();c.clone()` at the
     sealed tail, from a literal and from a conversion; a bound copy
     with a forbidden use: an alias, a return, an aggregate, a
     reassignment, a call argument, a closure or async capture and an
     indirect call; and a forbidden use of a copy's copy, which refuses
     at the original's initializer;
   - mixed cases in which an eligible clone sits beside a forbidden
     use elsewhere; as in 0474, where the base and the candidate
     refuse at different places, the map pins both first refusals,
     span and kind, and only that shift is allowed, with the route,
     output and fallback before any effect unchanged.

   Fuel halts and interrupts follow 0470's Decision 5. The two
   examples move to execution with the same stdout and exit, so 39
   select the legacy VM in each request.
4. The pinned routes at lines 225-252 of `tests/routing_paths.rs`
   move to the positives; the returned-copy and tail negatives in the
   byte return tests stay. The map lists every other pinned test or
   fixture whose route changes, and each moves with a reason.
5. Tests. As in 0474, the deciding test is a live file differential
   at ample work in `tests/routing_paths.rs`, comparing forced legacy
   with the candidate's automatic selection in both native requests,
   with one debug selection of execution per positive and, per
   negative, the base route and, except in the mixed cases of
   Decision 3, the base refusal. Execution-only tests, on fixed and
   sliced execution, show what forced legacy cannot:
   - distinct entries and handles, a copy that holds the source's
     live bytes without its spare capacity, independent mutation, and
     a payload charge equal to the live length, zero when empty;
   - the live entries and bytes of source and copy together, counted
     apart for a converted source;
   - at a non-empty clone, with room for every entry, a byte limit
     one short fails with `StoreCapacity` before any later effect,
     also for a statement clone, and the exact limit and one more
     succeed; at an empty clone, an entry limit one short fails the
     same way and the exact limit succeeds;
   - a statement copy released at once and a bound copy at the end
     of its scope, and zero retained entries and bytes after every
     exit.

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

1. Map. Before any edit, Codex writes, on ee7b1b3a:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - how a clone site is approved, how its destination is checked,
     and why no position of Decision 2 and no forbidden use is;
   - how a local clone stays out of the return producers while the
     sealed file return keeps its checks;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, and both first refusals of each mixed case;
   - the charges and releases the execution-only tests of Decision 5
     expect;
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
   Each positive has a single execution selection and each negative
   keeps its base route and, except in the mixed cases of Decision 3,
   its base refusal. The execution-only tests of Decision 5 pass on
   fixed and sliced execution, and the budget and interrupt cases
   pass the boundary rules of 0470's Decision 5. A lost success, a
   repeated effect, a changed result, an unexplained diagnostic
   change, an unintended route or a retained store entry stops the
   record.
3. Scope. Product changes stay within the map's change surface. Of
   the 51 core examples, 49 keep their engine, stdout and exit in
   both native requests, and the two of Problem 1 move to execution
   with the same stdout and exit. The corpus passes its 118 programs
   in each mode. The defined dynamic symbols of the engine image and
   the installed client equal ee7b1b3a's, or the map predicts each
   change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision ee7b1b3a`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
