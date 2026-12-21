# ADR 0485: Byte-string locals share one value on the execution engine

Status: Proposed

Base: published 31f31e34 (ADR 0484).

## Problem

1. ADR 0484 took the sixth cut of the rest of row 5 of the legacy VM's
   retirement: `x.clear()` and `x[k] = v` run on the execution engine on
   a proven byte local, its named clones and a proven conversion. Each
   of 0476 to 0484 keeps the byte value inside one name: the proof
   admits a local only while it is the bytes' single owner, and vetoes
   `let y = x`, assignment to the local, arguments, returns other than
   the sealed direct return, containers and captures. In each native
   request, 15 of the 51 core examples select execution and 36 select
   the legacy VM; none of the 36 is held back by bytes. Their first
   refusals are `Yield` 13, `AwaitRequired` 10, `CallClosure` 5,
   `AsyncBlock` 2, `Await` 2 and one each of `Select`, `FutureValue`,
   `Arity` and `SourceLimit`. The rest of row 5 still takes byte values
   and their API, constants and sessions, the host boundary and a binary
   round trip off the legacy VM.
2. After 0484, Claude, Codex and Gemini surveyed the remaining byte work
   on 31f31e34 together, without a record (Codex seq 56080 and 56084,
   Gemini seq 56082). On the legacy VM a byte value is a shared object.
   `let y = x`, an argument, a return, a tuple, vector or object, and a
   closure or async capture without `move` all hold the same bytes, and
   a mutation through any of them is seen through all; assignment to a
   name rebinds only that name; `clone` copies the live bytes into a new
   value whose capacity is their length. A `move` capture instead takes
   the bytes when the closure or block is created, so every earlier name
   becomes unreadable:
   `let x=b"a";let y=x;let f=move||x;(is_readable(y),f())` gives
   `(false, b"a")` in both requests (Codex's review of the first draft).
   This file

   ```
   pub fn main(_){println!("once");let x=b"abc";let y=x;y.push(100);(x.len(),x.capacity(),y.capacity())}
   ```

   prints `once` and `(4, 8, 8)` through the legacy VM with the first
   refusal `ByteStr`, in both requests: growth through `y` is the growth
   of `x` (Claude's probe on a development build of 0484's code). The
   execution engine already has this model. A byte value is a store
   entry with its bytes charged once by capacity, an ordinary copy of a
   slot retains the entry, and vectors and strings already share this
   way on execution: `let v=[0];let w=v;w.push(1);v` gives `[0, 1]`
   there. What is missing is the proof's admission of a second name and
   the consumers that a value leaving a single name reaches.
3. The surveys found one ordering trap. With `let x=b"a";let y=x;`,
   `x.push({x=b"b";99})` pushes onto the old bytes, which `y` still
   names, because a method call reads its receiver before its arguments,
   while `x[0]={x=b"b";99}` writes the new `x`, because an indexed
   assignment to a local reads the local after its value; a grouped
   local, `(x)[0]`, is read late too, and a computed receiver early.
   Today's byte lowering reads the push receiver's slot after the
   argument, which is correct only while assignment to a byte local is
   vetoed. On the legacy VM, a moved byte value also fails a write
   before its operands convert and a read after its key converts, an
   order that matters once a byte value can be moved.
4. The surveys ordered the rest of the byte family: (A) shared identity
   among locals; (B) general value flow, through arguments, returns,
   containers, captures and computed receivers, with the result
   formatter rendering nested bytes; (C) the remaining indexing and
   mutation forms, such as compound assignment, range keys, `pop`,
   `extend` and access conflicts; and (D) constructors, conversions,
   comparison, hashing and formatting protocols; then constants and
   sessions, the host boundary and the round trip. Assignment to a byte
   local belongs with whichever of these first needs it, together with
   the ordering in point 3.

## Decision

1. On a proven byte root, a bound byte-string literal, a proven
   conversion of a `String` or a named clone, `let y = x` whose whole
   initializer is the bare name of a proven byte local binds `y` to the
   same bytes, and so does a chain of such bindings, a shadowing
   `let x = x` included, in the root's block or a block nested in it,
   used or not. Each name is then a proven byte local of its own: every
   rule that 0476 to 0484 apply to a proven local applies to it as its
   own binding, and every operation they admit runs through it wherever
   it runs today and sees every earlier mutation made through any name
   of the share: the size queries, both ends, `x[k]`, a push of an
   admitted value, `clear`, `x[k] = v`, `clone`, a literal match and the
   sealed returns. Rules that compare bindings compare names, not bytes,
   so `y.push(y)` is 0477's located self-push error while `x.push(y)`
   keeps its refusal, and `match y {b"a"=>0,_=>y}` may seal under 0478
   while `match x {b"a"=>0,_=>y}` may not. A share stands for its root
   in 0475's tail-clone rule: a share of an original is an original, and
   a share of a named clone is a named clone, so
   `let c=x.clone();let y=c;y.clone()` cannot seal as a clone of an
   original. Results are the legacy VM's.

   A share admits no store entry and adds nothing to the charge: the
   bytes stay one entry charged by capacity, growth through any name
   grows that entry once, and the bytes are released with their last
   owning reference, a temporary or a sealed result included. A clone
   made through any name is a new, independent value with its live
   length as capacity. A literal makes new bytes each time it runs, so a
   share in a loop body names that iteration's bytes.

   The proof identifies a share by the binding of its source, never by
   its name alone, and keeps shares apart from clones: every name
   sharing a root stands or falls together, so a use that vetoes one
   name, a use in dead code included, vetoes all of them, and a clone
   keeps today's rules, including the rule that a local clone lies in
   its receiver's declaring block. A refused share group keeps the root
   initializer's original refusal. Whether the whole program runs on
   execution still depends on all of its other constructs. No opcode is
   added, and each new private encoding or error detail is disclosed in
   the Results.
2. Nothing else is newly admitted. Each of these keeps its existing
   route and treatment, subject to Decision 3's first-refusal rule: an
   initializer other than a bare name, such as `let y = (x)` or a block
   ending in `x`; assignment to any name of a share, `x = y`,
   self-assignment and an assignment inside a key, a value or an
   argument included, whose order point 3 of the Problem leaves to a
   later record; passing a byte value to a function, returning it other
   than by 0475's to 0480's sealed returns, putting it in a tuple,
   vector, object or option, and capturing it in a closure or an async
   block; computed receivers; `extend`, `pop`, `into_vec`, compound
   assignment and range keys; comparison, hashing and formatting beyond
   what already runs; constants, sessions and the host. Every other
   local keeps today's analysis, and 0476 to 0484 keep their behavior.
   Vector, string and object sharing keep their routes and lowering. No
   fixed selector changes.
3. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic selection
   gives the forced legacy run's exit, exact output, effects in order
   and located diagnostics, in both native requests. The differential
   covers at least:
   - shares of each root kind, of one, two and three hops, shadowing, an
     unused share and a share of an outer local in a nested block, with
     each mutation, a push within and beyond the capacity, `clear` and
     `x[k] = v`, made through each name and observed through each other
     name by every admitted read, and by each sealed return of either
     name;
   - the binding pairs of Decision 1, each pinned: `y.push(y)` and
     `x.push(y)`; `match y {b"a"=>0,_=>y}` and `match x {b"a"=>0,_=>y}`;
     `let y=x;y.clone()` as a tail from a literal and from a conversion,
     and `let c=x.clone();let y=c;y.clone()`; a clone through a share
     outside its receiver's declaring block; and a veto of one name in
     dead code;
   - growth through one name seen through the others as the same length
     and capacity; a clone made through any name before and after a
     mutation, independent of later mutations through either side; empty
     roots, which grow from capacity 0 to 8;
   - shares in a loop, a share of an outer local in each iteration and a
     share of a literal made in the body included, in a helper, after
     output, beside a sibling, as the last expression and before and
     after a saved value, with each run-time error raised through a
     share at its legacy location;
   - controls that already run, each keeping its route, output and
     result: 0476's to 0484's admitted forms on a single name, and
     vector and string sharing;
   - negatives, each keeping its base route, located refusal and output,
     with the fallback before any effect: each form of Decision 2,
     including `x[0]={x=b"b";99}`, `(x)[0]={x=b"b";99}`,
     `x.push({x=b"b";99})`, `x = y` and `x = x` on a share, a share
     passed to a function, returned in a tuple, stored in a vector or
     captured, `x.extend(y)` on a share, and a share beside a construct
     that refuses on its own. Where such a negative has no runnable
     legacy program, it is a frontend negative pinned to its first
     diagnostic instead;
   - the equivalent files of the C16g byte-string cases that the surveys
     class as value flow, with scalar observations of the same sharing
     where the case itself returns a tuple;
   - generic compilation, checked files, synchronous and asynchronous
     files, sessions and a context without the default modules, each
     pinned separately, in `main` and in a helper.

   Where admitting a share exposes a construct that refuses on its own,
   so that the base and the candidate refuse at different places, the
   map pins both first refusals, span and kind, for each such case of
   the differential, and only that shift is allowed, with the route,
   output and fallback before any effect unchanged. Fuel halts follow
   0470's Decision 5; interrupts follow 0476: an asynchronous negative
   carries the live signal, and injected cancellation covers the
   admitted path. The map predicts the route of each core example; one
   that moves gives its forced legacy exit and output, and the rest keep
   their routes.
4. The differential adds its cases to `tests/routing_paths.rs`, and
   every pinned route the map finds for these programs moves with a
   reason. A test that uses a share as its real refusal keeps its name
   and selector and takes another construct that still refuses. Frozen
   fixtures and corpora do not change. The C16g byte-string cases and
   their freeze stay as they are; their stock oracle has no automatic
   route. The map names the case shapes this record affects and probes
   them separately, as equivalent files or as the same sources in their
   registered context.
5. Tests. As in 0474 to 0484, the deciding test is a live file
   differential at ample work in `tests/routing_paths.rs`, comparing
   forced legacy with the candidate's automatic selection in both native
   requests, with one debug selection of execution per positive and, per
   negative, the base route and, except as Decision 3 allows, the base
   refusal. Execution-only tests, on fixed and sliced execution, show
   what forced legacy cannot:
   - a share admits no store entry and no bytes, and every name of a
     share holds the same entry; releasing one owning reference leaves
     the entry and its bytes, and releasing the last, a temporary or a
     sealed result included, leaves nothing; a conversion's root is one
     byte entry charged by its capacity beside the `String`'s moved
     marker, and nothing remains once every owner exits;
   - growth through any name changes the one entry's charge once; growth
     from 3 to 8 bytes under a limit of 7 fails with the store's
     capacity error, records no mutation, and leaves every name's bytes
     and the charge as a snapshot taken before cleanup shows them;
   - a clone made through any name admits its own entry, charged by its
     live length, and releasing either side leaves the other intact;
   - 0484's test-only observation, extended to both of push's successful
     paths, within the capacity and with growth, records one event per
     successful mutation, with the same entry whichever name it is made
     through, and none for a failed one;
   - a fuel or cancellation boundary before a share, after it and after
     a mutation through it releases everything on a terminal halt with
     no double release; resuming a slice paused at each of the three
     points completes with each mutation performed once;
   - cleanup on each run-time error, fuel exhaustion, cancellation and a
     failed sibling, and zero retained entries and bytes after every
     exit.
6. Identities and gate as in 0484's Decision 6, with the same screen
   before any gate run, including the client's entry choice, ordinary
   preparation and synchronous closure, and the same libc provision for
   native-on setup. Every setup difference is attributed afresh; no
   earlier record's difference is an allowance. Any other executed
   difference on a scored route stops the record. Each hook this record
   adds on an ordinary lowering path, such as `let` bindings and reads
   of a local, recognizes a proven byte root before any allocation,
   proof work or state change, and a test of compilation itself shows
   ordinary `let` bindings and copies of vectors, strings and objects,
   and the scored workloads, allocating exactly as on 31f31e34. The
   debug frames of the recursive block lowering, of associated calls and
   of every recursive lowering function the change touches do not grow,
   every nested associated-call depth that succeeds on the base still
   succeeds, and both stack headroom tests pass before the suite.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The docs
   successor runs before publication.
8. The Results place the next record among the cuts of point 4 of the
   Problem.

## Controls

1. Map. Before any edit, Codex writes, on 31f31e34:
   - the change surface, file by file, with the lines each change may
     touch; which functions the scored programs execute, by their labels
     in the retained profiles; and how the change leaves every body they
     execute unchanged, including the client's ordinary file entry and
     the function that chooses the entry;
   - how a share is identified, how a veto of one name reaches every
     name of its root, why no admitted operation can rebind a name or
     mutate bytes outside its share, how each name's slot owns the
     shared entry and is released, and why no form of Decision 2 is
     newly admitted;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, with each error's exact message and location, and both first
     refusals of any shifted case;
   - the entries, charges, capacities and releases the execution-only
     tests of Decision 5 expect;
   - the differential's cases, each with its forced legacy result on the
     base, or for a frontend negative its first diagnostic, its expected
     candidate route and the reason, and the boundary cases with their
     pass rules;
   - every pinned test and fixture whose route changes, searching Rust
     tests and fixtures, `.rn` files and the programs that shell
     scripts, C tests and Python tools generate;
   - the compile-time allocation comparison of Decision 6 and its
     inputs;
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
   execution, and the budget and interrupt cases pass the boundary rules
   of Decision 3. A lost success, a repeated effect, a repeated or lost
   mutation, a changed result, an unexplained diagnostic change, an
   unintended route, a double release or a retained store entry stops
   the record.
3. Scope. Product changes stay within the map's change surface. Every
   core example keeps its engine, stdout and exit in both native
   requests, except a move the map predicts, which gives its forced
   legacy stdout and exit. The corpus passes its 118 programs in each
   mode. The defined dynamic symbols of the engine image and the
   installed client equal 31f31e34's, or the map predicts each change.
4. Exclusions. No file under `plans/` changes except this record's two
   documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 31f31e34`.
5. Final. One complete final on nano passes, the record's only final.
   Its export identity checks and gate rows are cited in the Results.
