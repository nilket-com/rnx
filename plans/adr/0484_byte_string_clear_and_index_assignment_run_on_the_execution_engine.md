# ADR 0484: Byte-string clear and index assignment run on the execution engine

Status: Proposed

Base: published 3b51e394 (ADR 0483).

## Problem

1. ADR 0483 took the fifth cut of the rest of row 5 of the legacy VM's
   retirement: `x[k]` reads one byte on the execution engine wherever
   0482's ends run, with a key built from integer literals, proven
   integer locals, groups, negation and integer arithmetic. In each
   native request, 15 of the 51 core examples select execution and 36
   select the legacy VM. The rest of row 5 still takes byte values and
   their API, constants and sessions, the host boundary and a binary
   round trip off the legacy VM, in that order. 0483's Results put
   checked mutations next, such as `clear` and assignment through an
   index, with alias identity settled before general escape and computed
   receivers.
2. `clear` and assignment through an index still refuse on every byte
   local, while an ordinary `push` already runs on the execution engine
   and 0477's `x.push(x)` fails there before it mutates, as on the
   legacy VM. This file

   ```
   pub fn main(_){println!("once");let x=b"abc";x[0]=120;x}
   ```

   prints `once` and `b"xbc"` through the legacy VM with the first
   refusal `ByteStr`, in both requests. `x.clear()` gives the unit value
   and empties the bytes but keeps their capacity: afterwards `len()`
   gives 0 and `capacity()` still 3, and a later push reuses that
   capacity. On `b""`, whose capacity is 0, a first push grows it to 8,
   and a clone of cleared bytes copies only their live length. For
   `x[k] = v` the legacy VM evaluates the key and then the value, once
   each, a fault in either located at its own span; it then converts the
   key to an index at the assignment, so a negative key fails with
   ``Failed to convert value `-1` to integer `usize` ``; then the value
   to a byte, so 256 fails with
   ``Failed to convert value `256` to integer `u8` ``, -1 likewise and a
   float or string with ``Expected number type, but found `std::f64` ``
   or its string form; and only then checks the bounds, failing with
   ``Index out of bounds, the length is `3` but the index is `3` ``, not
   the read's missing-slice error. The assignment gives the unit value.
   A key or value that pushes to the receiver is seen by the write, and
   a moved local aliases its source: after `let y=x;y[0]=120;`, `x`
   gives `b"xbc"`. On a literal receiver, `clear` refuses with `Method`
   and assignment with `ByteStr`. Compound assignment reads the byte as
   an unsigned 64-bit integer: `x[0]-=1` on 0 underflows in that type,
   and `x[0]+=1` on 255 fails converting 256 to a byte (Claude's probes
   on a development build of 0483's code and Codex's review of the first
   draft on its installed export, each with the same route, refusal,
   exit and output in both requests).
3. 0481's proof treats every write through an index and every `clear` as
   an escape, which vetoes the local. The parts the mutations need
   exist: 0481's receiver proof, 0482's cold byte call and 0483's key
   grammar and scalar proof. The vector's out-of-bounds message is the
   one assignment needs. 0483 also showed that the hooks this record
   touches lie on ordinary lowering paths: its first candidate changed a
   scored executed body through a cold handler's signature, and its
   second added one allocation to every ordinary index during
   compilation, which moved the libc allocator in a scored workload.

## Decision

1. On a proven byte local, including named clones and proven
   conversions, two mutations run on the execution engine wherever
   0483's read runs: `x.clear()` with no arguments, and `x[k] = v` as an
   assignment whose key and value each satisfy 0483's key grammar and
   its scalar proof. Each mutates the local's live bytes in place, once,
   and gives the legacy result: `clear` empties the bytes and keeps the
   capacity, and the assignment, in the legacy VM's order, gives a fault
   in the key or the value at its own span, then the key's conversion
   error at the assignment, then the value's conversion error, then the
   out-of-bounds error, raised at run time on the execution engine with
   the output before it printed once, and otherwise writes the byte.
   Both give the unit value.

   A mutation is visible to every later use of the same local, and to
   nothing else: a named clone keeps its own bytes, as do a value saved
   from the local before the mutation and a byte returned or sealed
   before it. The local stays the only owner of its bytes; no mutation
   admits a store entry or changes the bytes' charge. The receiver is
   identified by 0481's proof and the method as the byte type's own
   associated function, never by its name alone, and the assignment by
   its index destination. Whether the whole program runs on execution
   still depends on all of its other constructs.

   No opcode is added. Each mutation is a cold private call of the byte
   family, under 0483's rules for a new identifier or an extended
   private encoding. Each error reuses an existing detail whose message
   is the legacy VM's, or appends one, disclosed in the Results.
2. Nothing else is newly admitted. Each of these keeps its existing
   route and treatment, subject to Decision 3's first-refusal rule:
   compound assignment through an index, for every operator; a key or
   value outside 0483's grammar, including a read of any byte value, a
   call, a block and a constant; `clear` with arguments; a mutation of a
   byte-string literal, of a computed receiver such as a clone or a
   call's result, or through a moved local or any other alias;
   assignment to the local itself; `pop`, `extend`, `truncate` and every
   other byte method not already admitted; constants, sessions and the
   host. Every other local keeps today's analysis, and 0476 to 0483 keep
   their behavior. Vector and object index assignment keep their routes,
   lowering and errors. No fixed selector changes.
3. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic selection
   gives the forced legacy run's exit, exact output, effects in order
   and located diagnostics, in both native requests. The differential
   covers at least:
   - `clear` on a bound literal, a named clone, a clone of a clone, a
     conversion and a clone of a conversion, each empty and not,
     followed by `len`, `capacity`, `is_empty`, both ends, a read that
     fails, a second `clear` and a sealed byte return; a push after
     `clear` that reuses retained capacity, as on `b"abc"`, separately
     from a first push at zero capacity, as on `b""`, which grows it to
     8, each followed by `capacity` and a read; a clone of cleared
     bytes; and the original and a clone each cleared while the other is
     not;
   - assignment on the same receivers with each admitted key and value
     form, keys 0, the last index, the length and one past it, -1 and
     both integer maxima, and values 0, 127, 128, 255, 256, -1 and both
     integer maxima, followed by each read the record admits;
   - each precedence pair: a faulting key with a faulting value, a
     negative key with a faulting value, such as `x[-1]=1/0`, where the
     value's fault wins, a negative key with a value out of range, an
     out-of-bounds key with a value out of range, and an out-of-bounds
     key with a faulting value, on empty and nonempty bytes;
   - mutations in a loop, including a `while` counter over every index,
     in a helper, after output, beside a sibling, as the last
     expression, with effects in order, and before and after a saved
     value;
   - controls that already run, each keeping its route, output and
     result: 0477's self-push, 0481's size queries, 0482's ends, 0483's
     read, vector and object index assignment with each of their errors,
     and 0476's to 0480's byte returns;
   - negatives, each keeping its base route, located refusal and output,
     with the fallback before any effect: each form of Decision 2,
     including `x[{x.push(100);3}]=1`, `x[0]={x.push(100);120}`,
     compound assignment that overflows and underflows, `x[0]=x[1]`, an
     alias written through, and a mutation beside a construct that
     refuses on its own. Where such a negative has no runnable legacy
     program, it is a frontend negative pinned to its first diagnostic
     instead;
   - generic compilation, checked files, synchronous and asynchronous
     files, sessions and a context without the default modules, each
     pinned separately, in `main` and in a helper.

   Where admitting a mutation exposes a construct that refuses on its
   own, so that the base and the candidate refuse at different places,
   the map pins both first refusals, span and kind, for each such case
   of the differential, and only that shift is allowed, with the route,
   output and fallback before any effect unchanged. Fuel halts follow
   0470's Decision 5; interrupts follow 0476: an asynchronous negative
   carries the live signal, and injected cancellation covers the
   admitted path. The map predicts the route of each core example; one
   that moves gives its forced legacy exit and output, and the rest keep
   their routes.
4. The differential adds its cases to `tests/routing_paths.rs`, and
   every pinned route the map finds for these programs moves with a
   reason. A test that uses `clear` or an index assignment as its real
   refusal, such as the arena's `execution_bytes_refused`, keeps its
   name and selector and takes another construct that still refuses.
   Frozen fixtures and corpora do not change. The C16g byte-string cases
   and their freeze stay as they are; their stock oracle has no
   automatic route. The map names the case shapes this record affects
   and probes them separately, as equivalent files or as the same
   sources in their registered context.
5. Tests. As in 0474 to 0483, the deciding test is a live file
   differential at ample work in `tests/routing_paths.rs`, comparing
   forced legacy with the candidate's automatic selection in both native
   requests, with one debug selection of execution per positive and, per
   negative, the base route and, except as Decision 3 allows, the base
   refusal. Execution-only tests, on fixed and sliced execution, show
   what forced legacy cannot:
   - a mutation admits no store entry and leaves the local's charge
     unchanged; `clear` keeps the capacity, a later push within it
     admits nothing, and a first push at zero capacity is charged as the
     growth it is, separately;
   - the mutated bytes are the local's own: a clone made before the
     mutation keeps its bytes, and releasing both leaves nothing;
   - typed bytes 0, 128 and 255 written and read back, and each error
     with its message and location, including a faulting value over a
     negative key;
   - a fuel or cancellation boundary before and after the mutation
     releases everything on a terminal halt; resuming a slice paused
     before the mutation performs it once, and resuming one paused after
     it does not perform it again, so a completed run mutates once and a
     failed assignment writes nothing, as a test-only observation at the
     write and the clear themselves shows, since the final bytes alone
     cannot;
   - a malformed private encoding is rejected before any mutation, and
     each existing encoding keeps its result;
   - cleanup on each run-time error, fuel exhaustion, cancellation and a
     failed sibling, and zero retained entries and bytes after every
     exit.
6. Identities and gate as in 0474's Decision 6, with the same screen
   before any gate run, including the client's entry choice, ordinary
   preparation and synchronous closure, and the same libc provision for
   native-on setup. Every setup difference is attributed afresh; no
   earlier record's difference is an allowance. Any other executed
   difference on a scored route stops the record. Each hook this record
   adds on an ordinary lowering path, such as index assignment and
   associated calls, recognizes a proven byte receiver before any
   allocation, proof work or state change, and a test of compilation
   itself shows ordinary vector and object index assignment, and the
   scored workloads, allocating exactly as on 3b51e394. The debug frames
   of the recursive block lowering, of associated calls and of every
   recursive lowering function the change touches do not grow, every
   nested associated-call depth that succeeds on the base still
   succeeds, and both stack headroom tests pass before the suite.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The docs
   successor runs before publication.
8. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on 3b51e394:
   - the change surface, file by file, with the lines each change may
     touch; which functions the scored programs execute, by their labels
     in the retained profiles; and how the change leaves every body they
     execute unchanged, including the client's ordinary file entry and
     the function that chooses the entry;
   - how the receiver, the method, the assignment, the key and the value
     are proved, not by name alone, why no admitted key or value can
     reach the receiver, and why no mutation can reach another binding;
     how each private call is encoded and checked; how each error is
     raised in the legacy VM's order; and why no form of Decision 2 is
     newly admitted;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, with each error's exact message and location, and both first
     refusals of any shifted case;
   - the charges, capacities and releases the execution-only tests of
     Decision 5 expect;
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
   of Decision 3. A lost success, a repeated effect, a repeated
   mutation, a changed result, an unexplained diagnostic change, an
   unintended route or a retained store entry stops the record.
3. Scope. Product changes stay within the map's change surface. Every
   core example keeps its engine, stdout and exit in both native
   requests, except a move the map predicts, which gives its forced
   legacy stdout and exit. The corpus passes its 118 programs in each
   mode. The defined dynamic symbols of the engine image and the
   installed client equal 3b51e394's, or the map predicts each change.
4. Exclusions. No file under `plans/` changes except this record's two
   documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 3b51e394`.
5. Final. One complete final on nano passes, the record's only final.
   Its export identity checks and gate rows are cited in the Results.
