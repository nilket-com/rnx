# ADR 0483: Byte-string indexing by integer key runs on the execution engine

Status: Proposed

Base: published 89149301 (ADR 0482).

## Problem

1. ADR 0482 took the fourth cut of the rest of row 5 of the legacy
   VM's retirement: `first()` and `last()` run on the execution engine
   wherever 0481's size queries do, on a proven byte local and on an
   immediate byte-string literal receiver. In each native request, 15
   of the 51 core examples select execution and 36 select the legacy
   VM. The rest of row 5 still takes byte values and their API,
   constants and sessions, the host boundary and a binary round trip
   off the legacy VM, in that order. 0482's Results put checked
   indexing next, proven integer keys first, then checked mutations
   such as `clear`, with alias identity settled before general escape
   and computed receivers.
2. Indexing still refuses on every receiver 0482 admits. This file

   ```
   pub fn main(_){println!("once");let x=b"abc";x[1]}
   ```

   prints `once` and `98` through the legacy VM with the first refusal
   `ByteStr`, in both requests; on a converted `String` the refusal is
   `Method`. The key is evaluated once, and a fault in it, such as a
   division by zero, is located at the key. Its value is then converted
   to an index at the index expression, even on empty bytes: a negative
   key fails there with the conversion error
   ``Failed to convert value `-1` to integer `usize` ``, a float key
   with ``Expected number type, but found `std::f64` `` and a string key
   with its string form. Only a converted key at or past the live
   length, such as `0` on empty bytes or the largest unsigned key, fails
   with `Panicked: missing bytes slice`. A range key returns new bytes,
   and a key that pushes to the receiver, as in `x[{x.push(100);3}]`, is
   seen by the read and gives `100` (Claude's probes and Codex's review
   of the first draft, on a development build of 0482's code, each with
   the same route, refusal, exit and output in both requests).
3. Lowering already indexes a vector on the execution engine, and
   0471 proves an indexed number vector's integer keys with the
   lowering's scalar proof. The vector's conversion errors match the
   legacy VM's for bytes, but its out-of-bounds error does not, as
   ``Index out of bounds, the length is `2` but the index is `5` ``
   against `Panicked: missing bytes slice` shows, so a byte read cannot
   borrow the vector's read. Typing alone does not keep a key away from
   the receiver either: the scalar proof types an unlabeled block by its
   tail, so `{x.push(100);3}` is an integer to it. The other parts
   exist: 0481's receiver proof and literal materialization, 0482's
   cold byte read, and the scalar proof.

## Decision

1. Wherever 0482's ends run on the execution engine, `x[k]` reads one
   byte, on the same receivers under the same proof: a proven byte
   local, including named clones and proven conversions, and an
   immediate byte-string literal receiver, grouped or not, with
   0481's materialization, charge and release of the literal.

   The key is admitted only when it is built entirely from integer
   literals, suffixed or not, locals the existing scalar proof types as
   integers, groups, negation and integer arithmetic, and that proof,
   the one 0471 applies to the key of an indexed number vector, types
   the whole key as a signed or unsigned 64-bit integer. No call,
   block, assignment, await or other form appears anywhere in an
   admitted key, at any depth, so its evaluation cannot reach the
   receiver, and whether it runs before or after the receiver is read
   cannot change the result. Typing alone is not enough, since the
   proof types a block by its tail and a numeric method without
   regard to its arguments' effects. The map shows the grammar, the
   local proof it reuses and which local forms it covers.

   Each read evaluates the key once and reads the receiver's live
   bytes once, and gives the legacy result, raised at run time on the
   execution engine with the output before it printed once: a fault
   in the key at the key's own span; otherwise the checked conversion
   of the key at the index, even on empty bytes, so that a negative
   key gives the conversion error; otherwise, for a converted key at
   or past the live length, the largest unsigned key included, the
   missing-slice error; and otherwise the byte, an unsigned 64-bit
   integer as the legacy VM gives it. The result is a scalar and
   keeps no reference to the receiver; a literal receiver is still
   released before evaluation continues, on success and on error.
   The receiver is identified by 0481's proof and the operation by
   the index expression itself, never by a name; whether the whole
   program runs on execution still depends on all of its other
   constructs.

   No opcode is added. The read is a cold private call of the byte
   family, and the hot dispatch, the store and the intrinsics keep the
   bodies the scored programs execute, as Decision 6's screen shows.
   Whether the call takes a new private identifier or extends an
   existing private encoding, every form is unambiguous by
   construction, one checked decoder serves both sealing and
   execution, every existing encoding keeps its bytes and meaning,
   and a malformed form is rejected before any read.
2. Nothing else is newly admitted. Each of these keeps its existing
   route and treatment, subject to Decision 3's first-refusal rule:
   range keys in every form; keys the scalar proof does not type as an
   integer, such as floats, strings and other values; keys with any form
   Decision 1 does not admit at any depth, such as function and method
   calls, pure numeric methods included, blocks, constants, assignments
   and awaits, as in `x[{x.push(100);3}]`; assignment through an index
   and compound assignment; indexing a computed receiver, such as a
   clone, a conversion or a call's result; a local moved into another;
   `get` and every other byte method not already admitted; byte
   constructors and conversions; constants, sessions and the host. Every
   local keeps today's analysis, and 0476 to 0482 keep their behavior;
   no read becomes a new consumer or seal of a byte return. Vector
   indexing keeps its route, its read and its errors. No fixed selector
   changes.
3. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic
   selection gives the forced legacy run's exit, exact output, effects
   in order and located diagnostics, in both native requests. The
   differential covers at least:
   - reads on a bound literal, a named clone and a clone of a clone, a
     conversion, including a non-ASCII one, and a clone of a
     conversion; on the original and a clone after a push to the
     original; and bytes 0, 128 and 255;
   - literal receivers of decoded lengths 1 through 9 and 4,095,
     4,096 and 4,097, grouped, read at the first, the middle and the
     last index, repeated in a loop, twice in one expression and
     discarded;
   - empty bytes, as a literal and as a bound local, with the keys
     `-1`, `0` and `1/0`;
   - each admitted key form, a grouped literal, a proven integer
     local, negation and arithmetic, and the loop variable of an
     integer range if the map admits it, with keys 0, the last index,
     the length, the length plus one, -1, the largest signed key and,
     for unsigned keys, the largest unsigned key, and a key whose own
     evaluation fails in admitted arithmetic, such as an overflow or a
     division by zero, on a bound and on a literal receiver;
   - the result printed, compared, used in arithmetic, matched, in a
     tuple and a condition, as an argument of `push` such as
     `x.push(x[0])`, saved before a later push, with effects in order,
     and before a sealed byte return;
   - each error, empty bytes included, after printed output, inside a
     helper, beside a sibling that has run, and as the last
     expression, each with the legacy VM's exit, output and located
     error;
   - controls that already run, each keeping its route, output and
     result: 0481's size queries and 0482's ends, vector indexing
     with each of its errors, a literal match scrutinee, 0476's length
     of a sealed clone chain and 0480's returned literal;
   - negatives, each keeping its base route, located refusal and
     output, with the fallback before any effect: each form of
     Decision 2, including `x[{x.push(100);3}]` and the nested
     `x[(0).max({x.push(100);3})]` and `x[1+{x.push(100);2}]`, which
     give `100` on the legacy VM for `x=b"abc"`, and an admitted read
     beside a construct that refuses on its own. Where such a negative
     has no runnable legacy program, it is a frontend negative pinned
     to its first diagnostic instead;
   - generic compilation, checked files, synchronous and asynchronous
     files, sessions and a context without the default modules, each
     pinned separately, in `main` and in a helper.

   Where admitting a read exposes a construct that refuses on its own,
   so that the base and the candidate refuse at different places, the
   map pins both first refusals, span and kind, for each such case of
   the differential, and only that shift is allowed, with the route,
   output and fallback before any effect unchanged. Fuel halts follow
   0470's Decision 5; interrupts follow 0476: an asynchronous negative
   carries the live signal, and injected cancellation covers the
   admitted path. The map predicts the route of each core example; one
   that moves gives its forced legacy exit and output, and the rest
   keep their routes.
4. The differential adds its cases to `tests/routing_paths.rs`, and
   every pinned route the map finds for these programs moves with a
   reason. Frozen fixtures and corpora do not change. The C16g
   byte-string cases and their freeze stay as they are; their stock
   oracle has no automatic route. The map names the case shapes this
   record affects and probes them separately, as equivalent files or
   as the same sources in their registered context.
5. Tests. As in 0474 to 0482, the deciding test is a live file
   differential at ample work in `tests/routing_paths.rs`, comparing
   forced legacy with the candidate's automatic selection in both
   native requests, with one debug selection of execution per
   positive and, per negative, the base route and, except as
   Decision 3 allows, the base refusal. Execution-only tests, on fixed
   and sliced execution, show what forced legacy cannot:
   - a read admits no store entry of its own; with a literal receiver
     the peak holds the leaf alone, and after the leaf's release
     nothing remains of the read;
   - admission at the exact peak, then a failure one entry short and,
     for each positive charge, one byte short; the empty literal
     covers the entry failure and, once admitted, the key's fault, the
     conversion error and the missing-slice error, each releasing the
     leaf;
   - typed results for bytes 0, 128 and 255, and each error with its
     message and location;
   - a fuel or cancellation boundary before and after the read
     releases everything already admitted on a terminal halt; resuming
     a slice paused before the read uses the same leaf without binding
     it again, and resuming one paused after the read keeps the same
     result without reading again, so a completed run binds and reads
     once;
   - a malformed private encoding is rejected before any read, and
     each existing encoding keeps its result;
   - cleanup on each run-time error, fuel exhaustion, cancellation and
     a failed sibling, and zero retained entries and bytes after every
     exit.
6. Identities and gate as in 0474's Decision 6, with the same screen
   before any gate run, including the client's entry choice, ordinary
   preparation and synchronous closure, and the same libc provision
   for native-on setup. Every setup difference is attributed afresh;
   no earlier record's difference is an allowance. Any other executed
   difference on a scored route stops the record. The debug frames of
   the recursive block lowering, of associated calls and of every
   recursive lowering function the change touches do not grow, every
   nested associated-call depth that succeeds on the base still
   succeeds, and both stack headroom tests pass before the suite.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
8. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on 89149301:
   - the change surface, file by file, with the lines each change
     may touch; which functions the scored programs execute, by their
     labels in the retained profiles; and how the change leaves every
     body they execute unchanged, including the client's ordinary
     file entry and the function that chooses the entry;
   - how the receiver, the index and the key are proved, not by name
     alone, and why no admitted key can reach the receiver; how the
     private call is encoded and checked; how the read is charged and
     released on success and on each error; and why no form of
     Decision 2 is newly admitted;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, with each error's exact message and location, and both
     first refusals of any shifted case;
   - the charges and releases the execution-only tests of Decision 5
     expect;
   - the differential's cases, each with its forced legacy result on
     the base, or for a frontend negative its first diagnostic, its
     expected candidate route and the reason, and the boundary cases
     with their pass rules;
   - every pinned test and fixture whose route changes, searching
     Rust tests and fixtures, `.rn` files and the programs that shell
     scripts, C tests and Python tools generate;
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
3. Scope. Product changes stay within the map's change surface. Every
   core example keeps its engine, stdout and exit in both native
   requests, except a move the map predicts, which gives its forced
   legacy stdout and exit. The corpus passes its 118 programs in each
   mode. The defined dynamic symbols of the engine image and the
   installed client equal 89149301's, or the map predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 89149301`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
