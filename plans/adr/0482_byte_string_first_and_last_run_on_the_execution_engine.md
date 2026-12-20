# ADR 0482: Byte-string first and last run on the execution engine

Status: Proposed

Base: published 5bd09ae1 (ADR 0481).

## Problem

1. ADR 0481 took the third cut of the rest of row 5 of the legacy VM's
   retirement: `len()`, `capacity()` and `is_empty()` run on the
   execution engine on a proven byte local and on an immediate
   byte-string literal receiver. In each native request, 15 of the 51
   core examples select execution and 36 select the legacy VM. The
   rest of row 5 still takes byte values and their API, constants and
   sessions, the host boundary and a binary round trip off the legacy
   VM, in that order. 0481's Results put element access next, `first`
   and `last` with their `Option<u8>` results together with checked
   indexing, then checked mutations, with alias identity settled
   before general escape and computed receivers.
2. The ends still refuse on every receiver 0481 admits. This file

   ```
   pub fn main(_){println!("once");let x=b"abc";x.first()}
   ```

   prints `once` and `Some(97)` through the legacy VM with the first
   refusal `ByteStr`, in both requests; on a converted `String` the
   refusal is `Method`, and on an immediate literal receiver,
   grouped or not, `ByteStr`. An empty receiver gives `None`
   (Codex's early view, `SHA256SUMS` 8f99d777, 53 probes on
   5bd09ae1, each with the same route, refusal, exit and stdout in
   both requests).
3. Lowering reads the size queries from a proven byte slot but not
   the ends, and no private byte call builds an `Option` today. The
   parts exist: 0481's receiver proof and literal materialization,
   and the store's `Option` values. Indexing is a different problem:
   its key is evaluated around the receiver and may mutate it, and it
   fails out of bounds, on a negative or non-integer key, and returns
   new bytes for a range.

## Decision

1. Wherever 0481's size queries run on the execution engine,
   `first()` and `last()` with no arguments run there too, on the
   same receivers under the same proof: a proven byte local, including
   named clones and proven conversions, and an immediate byte-string
   literal receiver, grouped or not, with 0481's materialization,
   charge and release of the literal. Each reads the receiver's live
   bytes once and gives the legacy result: `Some` of the end byte as
   an unsigned integer, or `None` when the bytes are empty.

   The result is an ordinary `Option` value, charged as the store
   charges one today, for `Some` and `None` alike, and held as long as
   the program holds it. It keeps no reference to the receiver: a
   literal receiver is still released before evaluation continues,
   and a saved result does not change when its local changes later.
   The method is identified as the byte type's own associated
   function, never by its name alone; a script function or another
   type's method with the same name keeps its own resolution and
   result, and whether the whole program runs on execution still
   depends on all of its other constructs.

   No opcode is added. The read is a cold private call of the byte
   family, and the hot dispatch, the store and the intrinsics keep the
   bodies the scored programs execute, as Decision 6's screen shows.
   If the call extends an existing private encoding instead of
   taking a new identifier, every form is unambiguous by
   construction, one checked decoder serves both sealing and
   execution, every existing encoding keeps its bytes and meaning,
   and a malformed form is rejected before any read.
2. Nothing else is newly admitted. Each of these keeps its existing
   route and treatment, subject to Decision 3's first-refusal rule:
   indexing in every form, including ranges, assignment through an
   index and compound assignment; `get` and every other byte method;
   the ends with arguments; the ends on a computed receiver, such as a
   clone, a conversion or a call's result; a local moved into
   another; byte constructors and conversions; constants, sessions
   and the host. Every local keeps today's analysis, and 0476 to
   0481 keep their behavior; no read becomes a new consumer or seal of
   a byte return. No fixed selector changes.
3. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic
   selection gives the forced legacy run's exit, exact output, effects
   in order and located diagnostics, in both native requests. The
   differential covers at least:
   - both ends on a bound literal, a named clone and a clone of a
     clone, a conversion, including a non-ASCII one, and a clone of a
     conversion, each empty and not; on the original and a clone
     after a push to the original; and end bytes 0, 128 and 255;
   - both ends on literal receivers of decoded lengths 0 through 9
     and 4,095, 4,096 and 4,097, grouped, repeated in a loop, twice in
     one expression and discarded;
   - the result printed, matched and destructured, unwrapped,
     including an unwrap of `None` that fails as legacy does, tested
     with `is_none`, propagated with `?`, in a tuple and a condition,
     as an argument of `push` such as `x.push(x.last().unwrap())`,
     saved before a later push, with effects in order, and before a
     sealed byte return;
   - an admitted read beside a script function and beside another
     type's method named `first` that run today, each keeping its own
     result;
   - controls that already run, each keeping its route, output and
     result: 0481's size queries, a vector's `first` with its run-time
     error, a script function and another type's method named `first`
     alone, 0476's length of a sealed clone chain, a literal match
     scrutinee and 0480's returned literal;
   - negatives, each keeping its base route, located refusal and
     output, with the fallback before any effect: each form of
     Decision 2, wrong arity, and an admitted read beside a construct
     that refuses on its own. Where such a negative has no runnable
     legacy program, it is a frontend negative pinned to its first
     diagnostic instead;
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
   admitted path. Every core example keeps its route, so 36 still
   select the legacy VM in each request.
4. The differential adds its cases to `tests/routing_paths.rs`, and
   every pinned route the map finds for these programs moves with a
   reason. Frozen fixtures and corpora do not change. The C16g
   byte-string cases and their freeze stay as they are; their stock
   oracle has no automatic route. The map names the case shapes this
   record affects, such as `methods/ends`, and probes them
   separately, as equivalent files or as the same sources in their
   registered context.
5. Tests. As in 0474 to 0481, the deciding test is a live file
   differential at ample work in `tests/routing_paths.rs`, comparing
   forced legacy with the candidate's automatic selection in both
   native requests, with one debug selection of execution per
   positive and, per negative, the base route and, except as
   Decision 3 allows, the base refusal. Execution-only tests, on fixed
   and sliced execution, show what forced legacy cannot:
   - each read admits one result value, `Some` or `None`, charged as
     the store charges it; with a literal receiver the peak holds both
     the leaf and the result, and after the leaf's release only the
     result;
   - admission at the exact peak, then separate failures for the
     receiver and for the result, each one entry short and, for each
     positive charge, one byte short; the empty literal covers the
     receiver's entry failure and both of the result's failures, the
     result failing after the receiver is admitted;
   - the result keeps no reference to the receiver: releasing both
     leaves nothing, and a saved result is unchanged after its local
     grows;
   - typed results: `Some` of an unsigned integer for bytes 0, 128 and
     255, and `None`;
   - a fuel or cancellation boundary before and after the read
     releases everything already admitted on a terminal halt; resuming
     a slice paused before the read uses the same leaf without binding
     it again, and resuming one paused after the read keeps the same
     result without reading again, so a completed run binds and reads
     once;
   - a malformed private encoding is rejected before any read, and
     each existing encoding keeps its result;
   - cleanup on a run-time error, fuel exhaustion, cancellation and a
     failed sibling, and zero retained entries and bytes after every
     exit.
6. Identities and gate as in 0474's Decision 6, with the same screen
   before any gate run, including the client's entry choice, ordinary
   preparation and synchronous closure, and the same libc provision
   for native-on setup. Every setup difference is attributed afresh;
   no earlier record's difference is an allowance. Any other executed
   difference on a scored route stops the record. The debug frames of
   the recursive block lowering and of associated calls do not grow,
   every nested associated-call depth that succeeds on the base still
   succeeds, and both stack headroom tests pass before the suite.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
8. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on 5bd09ae1:
   - the change surface, file by file, with the lines each change
     may touch; which functions the scored programs execute, by their
     labels in the retained profiles; and how the change leaves every
     body they execute unchanged, including the client's ordinary
     file entry and the function that chooses the entry;
   - how the receiver and the method are proved, not by name alone;
     how the private call is encoded and checked; how the read and
     its result are charged and released; and why no form of
     Decision 2 is newly admitted;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, and both first refusals of any shifted case;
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
3. Scope. Product changes stay within the map's change surface. All
   51 core examples keep their engine, stdout and exit in both native
   requests. The corpus passes its 118 programs in each mode. The
   defined dynamic symbols of the engine image and the installed
   client equal 5bd09ae1's, or the map predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 5bd09ae1`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
