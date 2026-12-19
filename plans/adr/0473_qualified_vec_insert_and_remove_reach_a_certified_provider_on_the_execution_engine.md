# ADR 0473: Qualified Vec insert and remove reach a certified provider on the execution engine

Status: Proposed

Base: published caf03ede (ADR 0472).

## Problem

1. ADRs 0470 to 0472 took the first three cuts of row 4 of the
   legacy VM's retirement. After 0472, 45 of the 51 core examples
   select the legacy VM in each native request, and three of them
   belong to row 4. 0472's Decision 9 placed this cut, the qualified
   `Vec` path and token work. Each example is one line in its file:

   ```
   pub fn main(_) {let v=[10,20]; let r=Vec::insert(v,0,9);
   println!("{:?}/{:?}",r,v)}
   pub fn main(_) {let v=[10,20]; let r=Vec::remove(v,1);
   println!("{:?}/{:?}",r,v)}
   pub fn main(_) {let f=Vec::insert;
   println!("{}",std::is_readable(f))}
   ```

   They print `()/[9, 10, 20]`, `20/[10]` and `true` through the
   legacy VM with the first refusal `Native` in both requests
   (Codex's row 4 view, `REPORT.md` 41d37c3a). Lines 906-934 of
   `tests/routing_paths.rs` pin those routes.
2. A qualified call and a function value share one lookup. The call
   tries the host path at line 3020 of
   `rune/crates/rune/src/execution/lower.rs` and the value at line
   1895; both reach `host_value`
   (`rune/crates/rune/src/execution/lower/host_callables.rs:117-157`),
   which asks `host_body` and then `associated_host_body` (326-612)
   for a body. For `Vec`, that function has bodies for `sort`, `cmp`,
   `sort_by`, `len`, `push`, `clone` and `iter`, and `get` reaches
   its own provider through the object methods at 596-599. `insert`
   and `remove` reach the same lines, but the object provider of
   those names is `Object` alone
   (`rune/crates/rune/src/function/object.rs:136-144`). The lookup
   finds no body, the site resolves as a script function, and the
   frontend refuses `Native` for a registered host item without one
   (`rune/crates/rune/src/execution/frontend.rs:851-859`).
3. `get` shows how a name shared with `Object` gets a `Vec` provider.
   `VecGet` has its own ID and certificate: it is ready only once
   the `Vec` module installs `get` as a plain instance function and
   no other registration touches that name on a provider receiver
   (`object.rs:67-80` and 183-224, certified from
   `rune/crates/rune/src/compile/context.rs:2097`). It runs in its own
   helper
   (`rune/crates/rune/src/execution/execute/object_methods.rs:39-44`).
   `insert` and `remove` have no such provider. The same selector,
   `object::Method::for_receiver`, also chooses the bodies of dynamic
   method sites (`missing_methods.rs:58`, under
   `rune/crates/rune/src/execution/code/`), so a `Vec` provider is
   visible to both paths.
4. The legacy functions are at lines 454 and 483 of
   `rune/crates/rune/src/modules/vec.rs`. `remove` takes a `usize`
   index and fails `OutOfRange` unless the index is below the length;
   `insert` fails when the index is above the length. Both change
   the vector in place, so an alias sees the change, and `remove`
   returns the element itself.
5. The dot forms `v.insert(0,9)` and `v.remove(1)` refuse `Method`.
   A dot site of a name shared with `Object` needs a static proof of
   its receiver
   (`rune/crates/rune/src/execution/code/missing_methods.rs:393-420`).
   The row 4 view leaves dot dispatch to its own proof. A script
   type's own `insert` or `remove` already runs on execution, called
   directly or through a parameter, but a parameter that receives
   both such a type and a `Vec` refuses `Method`:

   ```
   struct S;impl S{fn insert(self,j,x){7}} fn go(x){x.insert(0,9)}
   pub fn main(_){(go(S),go([10,20]))}
   ```

   prints `(7, ())` through the legacy VM, and the `remove` form
   prints `(7, 20)`. A held
   `Vec::remove` value called later, `let f=Vec::remove; f(v,1)`,
   also refuses `Native` today and prints 20 through the legacy VM.

## Decision

1. `Vec`'s `insert` and `remove` get certified providers, as `get`
   has: each is ready only once the `Vec` module installs the
   function as a plain instance function and no other registration
   touches the name on a provider receiver. A provider that is not
   ready leaves the site on today's path and refusal. The `Object`
   providers and certificates of `insert` and `remove`, and their
   IDs, don't change. Registration and the qualified lookup select
   the new providers; the dynamic method selector of Problem 3 never
   returns them, so no dot site gains a `Vec` body.
2. The qualified call and the function value resolve to the same
   provider and body through `host_value`. `Vec::insert(v,i,x)`, a
   value `let f=Vec::insert` called later, and a value stored or
   passed to script code and called there behave alike.
3. Results are the legacy VM's. With ample work, for every program
   the differential covers, the candidate's automatic selection gives
   the forced legacy run's exit, exact output, effects in order and
   located diagnostics, in both native requests. The differential
   covers at least:
   - the returned value, `()` or the removed element, and the vector
     after the call, read through the binding and through an alias;
   - the index bounds: 0, the length and one past it for `insert`,
     and 0, the last index and the length for `remove`, on an empty
     and a non-empty vector;
   - a negative index and an index that is not an integer;
   - a receiver that is not a `Vec`: an object, a tuple, a string, a
     number and unit;
   - arguments with effects, printed in the legacy order;
   - a receiver or argument moved before or during the call,
     including a moved value inserted;
   - a wrong argument count, on the call and through a value;
   - an iterator over the vector, alive across the call, which fails
     `Cannot write the receiver: it is being read`;
   - the vector inserted into itself and removed again;
   - a heap element inserted and then changed through another
     handle, and a removed heap element used after the call.

   The three core examples move to execution with the same stdout
   and exit, so 42 select the legacy VM in each request.
4. Out of scope: the dot forms of Problem 5, which keep their route
   and refusal on both the static and the dynamic method paths; the
   other `Vec` instance functions whose qualified call refuses
   today, which keep theirs; and bytes. The map lists those
   functions, checking at least `capacity`, `clear`, `extend`, `pop`
   and `resize`, and reports for each whether the same provider
   mechanism would enroll it and which core examples and corpus
   programs it would move, as input for a later record. The record
   removes no capability; any proposed loss returns to the user.
5. Tests. As in 0472, the deciding test is a live file differential
   at ample work in `tests/routing_paths.rs`, comparing forced legacy
   with the candidate's automatic selection in both native requests:
   - positives, each with a single debug selection of execution:
     the cases of Decision 3 that succeed or fail at run time,
     through the qualified call and through a value, including a
     value passed to a script function and called there;
   - negatives, frozen at their base refusal and route: the dot
     forms, on a literal, a local and a parameter receiver, the same
     forms in a program where a script type defines its own
     `insert` or `remove`, a parameter that receives both such a
     type and a `Vec`, as in Problem 5, and the functions of
     Decision 4 through the qualified path;
   - unchanged execution controls: the qualified `Vec::get`,
     `Vec::push`, `Vec::len` and `Vec::is_empty`, the qualified
     `Object` `insert` and `remove`, and a script type's own
     `insert` and `remove`, called directly and through a parameter,
     which keep their route and output;
   - a missing or substituted provider, at the frontend.

   The pinned test at lines 906-934 moves to the positives. The map
   lists every other pinned test or gap-hunt fixture whose route
   changes, and each moves with a reason. A changed first refusal is
   allowed only if the map lists it and the legacy route and result
   stay the same. Budget and interrupt boundaries follow 0470's
   Decision 5.
6. Identities and gate as in 0470's Decision 7: the map predicts
   which identities change, the candidate reproduces them, the gate
   passes its committed rules, and each per-record W or T difference
   is attributed by phase and function before hand-off, with the same
   loader and inlining provisions. Any other executed difference on a
   scored route stops the record.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
8. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on caf03ede:
   - the change surface, file by file, with the lines each change
     may touch;
   - how the providers are certified, where their IDs and
     certificates live, with the ranges and bit widths they need,
     and what keeps a site on today's path when they are not;
   - the legacy VM's behavior for each case of Decision 3, from the
     base: argument conversion, bounds, error kinds and locations,
     and what an alias and a moved value see;
   - the store's invariants under each call: the write check before
     the index conversion, growth and spare capacity, a failed
     reservation that leaves the vector unchanged, and the removed
     element's references moving to the result;
   - the differential's cases, each with its forced legacy result on
     the base, its expected candidate route and the reason, and the
     boundary cases with their pass rules;
   - every pinned test and fixture whose route changes;
   - the report of Decision 4;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   Both reviewers accept it, and the Results cite its hash.
2. Differential. At ample work, every case gives the forced legacy
   result on the candidate's automatic route in both native requests.
   Each positive has a single execution selection, each negative
   keeps its base refusal and route, and the execution controls keep
   their route and output. The budget and interrupt cases pass the
   boundary rules of 0470's Decision 5. A lost success, a repeated
   effect, a changed result, an unexplained diagnostic change or an
   unintended route stops the record.
3. Scope. Product changes stay within the map's change surface. Of
   the 51 core examples, 48 keep their engine, stdout and exit in
   both native requests, and the three of Problem 1 move to execution
   with the same stdout and exit. The corpus passes its 118 programs
   in each mode. The defined dynamic symbols of the engine image and
   the installed client equal caf03ede's, or the map predicts each
   change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision caf03ede`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
