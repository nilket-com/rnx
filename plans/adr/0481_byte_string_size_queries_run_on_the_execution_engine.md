# ADR 0481: Byte-string size queries run on the execution engine

Status: Proposed

Base: published 44adae36 (ADR 0480).

## Problem

1. ADR 0480 took the second cut of the rest of row 5 of the legacy
   VM's retirement: a synchronous file's sealed byte return now covers
   a clone, its length, a match, a direct local and a byte-string
   literal. In each native request, 15 of the 51 core examples select
   execution and 36 select the legacy VM. The rest of row 5 still
   takes byte values and their API, constants and sessions, the host
   boundary and a binary round trip off the legacy VM, in that order.
   0480's Results put byte values and their API next, by family:
   nonescaping local reads such as `is_empty` first, then indexing and
   checked mutations, with alias identity settled before general
   escape.
2. The three size queries are split. On a byte local proven today, a
   bound literal, a named clone of one or a proven conversion of a
   `String`, `len()` and `capacity()` run on execution, but this file

   ```
   pub fn main(_){println!("once");let x=b"abc";x.is_empty()}
   ```

   prints `once` and `false` through the legacy VM with the first
   refusal `ByteStr`, in both requests; on a converted `String` the
   refusal is `Method`. On an immediate byte-string literal receiver,
   grouped or not, all three refuse: `b"abc".len()` and
   `b"".is_empty()` with `ByteStr`, `b"abc".capacity()` with `Method`
   (Codex's early view, `SHA256SUMS` a22504cc, 43 probes on 44adae36,
   each with the same route, refusal, exit and stdout in both
   requests).
3. Lowering reads `len` and `capacity` from a proven byte local's slot
   but does not know `is_empty`, and it refuses a byte-string literal
   in an ordinary receiver position. The parts
   exist: the literal binding with its charged leaf, the length and
   capacity reads, and a private comparison of a byte slot with
   literal bytes that yields a `Bool`.

## Decision

1. Wherever a proven byte local's `len()` and `capacity()` run on the
   execution engine today, two more forms run there too:
   - `is_empty()` with no arguments on the same proven byte locals,
     under the same proof, including named clones and proven
     conversions. It gives the legacy result for the local's live
     bytes, also after a push.
   - `len()`, `capacity()` and `is_empty()` with no arguments on an
     immediate byte-string literal receiver, possibly grouped. Each
     time evaluation reaches the call, the literal becomes one fresh
     leaf of its bytes, charged once at its length as a bound literal
     is today; nothing is folded at compile time. A failure or halt
     before the leaf exists leaves no new leaf and no byte charge.
     Once it exists, a successful read uses it once and releases it
     before evaluation continues; a terminal halt or error after it
     exists, even before the read, releases it during cleanup; and a
     paused slice may keep it until the slice resumes or is dropped,
     without binding it again.

   The method is identified as the byte type's own associated
   function, never by its name alone. A script function or a method
   of another type with the same name keeps its own resolution and
   result, and a local that shadows the byte local with another type
   is not a byte local. Whether the whole program runs on execution
   still depends on all of its other constructs.
   The result is a scalar, so it takes the ordinary path to the
   client, and an admitted read may appear wherever a scalar may
   today, such as in a tuple, a condition, a guard or an argument of
   `push`, and beside a sealed byte return of 0476 to 0480. No opcode
   is added, and the executor, the store, the intrinsics and the
   public interfaces do not change.
2. Nothing else is newly admitted. Each of these keeps its existing
   route and treatment, subject to Decision 3's first-refusal rule:
   `first`, `last`, indexing, `clear` and every other byte method; a
   size query with arguments; a size query on a computed receiver,
   such as `x.clone().is_empty()`, `s.into_bytes().is_empty()` or a
   call's result; a local moved into another, as in
   `let y=x;y.is_empty()`; byte constructors and conversions;
   constants, sessions and the host. Every local keeps today's
   analysis, and the sealed byte returns of 0476 to 0480 keep their
   behavior, including 0476's length of a sealed clone chain; no size
   query becomes a new consumer or seal of a byte return. No fixed
   selector changes.
3. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic
   selection gives the forced legacy run's exit, exact output, effects
   in order and located diagnostics, in both native requests. The
   differential covers at least:
   - `is_empty` on a bound literal, a named clone and a clone of a
     clone, and a proven conversion, each empty and not, and on the
     original and a clone after a push to the original;
   - all three queries on literal receivers: empty, NUL and high-byte
     literals, decoded lengths 0 through 9 and 4,095, 4,096 and 4,097,
     grouped forms, several reads in one expression, a read repeated
     in a loop and a discarded statement such as `b"a".len();`;
   - admitted reads in a tuple, a condition, `&&`, a guard and an
     argument of `push`, effects in order around them, a located
     run-time failure after one, and a read before a sealed byte
     return;
   - an admitted read beside a script function and beside a method of
     another type named `is_empty` that run today, each keeping its
     own result;
   - controls that already run, each keeping its route, output and
     result: a local's `len` and `capacity`, including after growth
     and after a conversion of a reserved empty `String`, a shadowing
     vector's `is_empty`, a script function and a method of another
     type named `is_empty` alone, 0476's length of a sealed clone
     chain, a literal match scrutinee and 0480's returned literal;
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
   record affects, such as `methods/len` and `methods/empty`, and
   probes them separately, as equivalent files or as the same sources
   in their registered context.
5. Tests. As in 0474 to 0480, the deciding test is a live file
   differential at ample work in `tests/routing_paths.rs`, comparing
   forced legacy with the candidate's automatic selection in both
   native requests, with one debug selection of execution per
   positive and, per negative, the base route and, except as
   Decision 3 allows, the base refusal. Execution-only tests, on fixed
   and sliced execution, show what forced legacy cannot:
   - each literal receiver read materializes one fresh leaf charged
     at its length and releases it before evaluation continues, so two
     reads in sequence fit where the store has room for one leaf;
   - a fuel or cancellation boundary between materialization and the
     read releases the leaf on a terminal halt, and a resumed slice
     reads the same leaf without binding it again;
   - admission at the store's limit and one byte short, and one slot
     short for the empty literal;
   - `is_empty` yields a `Bool` and the other two an unsigned integer,
     and the comparison it reuses rejects a malformed descriptor;
   - cleanup on a run-time error, fuel exhaustion, cancellation and a
     failed read's sibling;
   - zero retained entries and bytes after every exit.
6. Identities and gate as in 0474's Decision 6, with the same screen
   before any gate run, including the client's entry choice, ordinary
   preparation and synchronous closure, and the same libc provision
   for native-on setup. Every setup difference is attributed afresh;
   no earlier record's difference is an allowance. Any other executed
   difference on a scored route stops the record. The debug frame of
   the recursive block lowering does not grow, nested associated
   calls keep their stack headroom, and both stack headroom tests pass
   before the suite.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
8. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on 44adae36:
   - the change surface, file by file, with the lines each change
     may touch; which functions the scored programs execute, by their
     labels in the retained profiles; and how the change leaves every
     body they execute unchanged, including the client's ordinary
     file entry and the function that chooses the entry;
   - how the receiver and the method are proved, not by name alone;
     how a literal receiver is materialized, read and released; and
     why no form of Decision 2 is newly admitted;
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
   client equal 44adae36's, or the map predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 44adae36`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
