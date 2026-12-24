# ADR 0497: a program that leaves an iterator in a cycle exits cleanly

Status: Proposed

Base: published 48ae4905 (ADR 0496).

## Problem

1. A `main` of `let inner = [];`, `let i = [inner, 9].iter();`,
   `inner.push(i);` and `println!("x");` prints `x`, and then the engine
   adds "error: store: AccessConflict" and exits with 1. The legacy VM
   exits with 0.
2. Values are freed by counting references, so a cycle stays until the
   store closes. An iterator holds a read lease on its source, and an
   iterator that a cycle keeps alive keeps its lease. `Store::close` in
   `execution/heap.rs` refuses to close while any entry has a lease.
3. The iterator need not be a part of the cycle. With
   `p = s.split(",")`, `l.push(p)` and `l.push(l)` the cycle is `l`
   alone, and the program fails in the same way.
4. A program that fails by itself gets the line too: `Err("bad")` prints
   "error: bad" and then the second error.
5. The refusal protects nothing. In a program, every lease that can
   still be there when `close` is called belongs to an entry of the same
   store: an iterator over a vector, a tuple or an object, a string
   iterator with a source, or the guard of a sort. Closing frees all
   entries at once. It follows no edge between them, so an entry cannot
   reach another one that is gone. Two leases have no such entry, and
   neither can meet `close` in a program:
   - `Vec::resize` marks its receiver as exclusive while the elements
     are on the Rust stack (`execution/heap/vec_resize.rs`). It holds
     the store by `&mut` for that time and gives the lease back before
     it returns, with an error too.
   - The token of `Store::begin_iter`, which only tests call.
6. A value that something outside the store still roots does not stop
   the closing either. It is freed, and its root is refused afterwards
   as a root of a closed store.

## Decision

1. `Store::close` closes a store whatever leases its entries have. The
   check is deleted, not narrowed, and the documentation of `close` says
   so. Closing frees every entry, disposes of every host value and
   reports the first error of a host value, as it does today for a store
   without leases. Closing twice stays a no-op.
2. Counting the leases that entries hold on each other, and refusing
   only the others, was considered. It would add a walk over all entries
   to every exit, to find a lease that no program can have by then.
3. Everything else about leases stays: what they refuse while the
   program runs, their texts, the release of an iterator, and the
   refusal to free the last reference of an entry that has a lease.
4. Not in this record, and unchanged:
   - Cycles are still freed only when the store closes.
   - What the compiler admits. No program changes its engine.
   - The release of queued roots in `ProgramDomain::close`, which runs
     before `Store::close` and can report an error of its own.
   - `begin_iter`, `next` and `end_iter`, which tests use to make a
     lease.
   - The type of an iterator as a value, which is the next record.
5. Three tests assert the refusal. The ones in
   `execution/tests/values.rs` and `execution/heap/sorting_tests.rs` go
   on after it with the open store: the iteration to its end, the
   release of the guard, the restored child and a second abort. These
   assertions stay, on a store that is not closed, and a separate store
   is closed with the lease in place. The one in
   `execution/heap/native.rs` closes its store with the live iterator,
   and its assertions on the stale snapshot stay. Each of the three
   closings asserts that no entry and no byte is left, that a second
   `close` is a no-op, and that a value, root or token of the store is
   refused afterwards. The map names any other test that relied on the
   refusal to find a lease that was not given back, and what finds it
   now.
6. Cost, measured. The gate, its limits and its cumulative cap do not
   change. The map names the scored bodies that change, with the reason.
   One that changes without being named stops the record. Startup is
   counted once per side, and the record stops if 500 times the
   candidate's instructions exceed 501 times the base's, which is 0.2%.
   The last count is 31,597,690 Ir. No loop runs the code that changes,
   so none is measured.
7. Tests. The legacy oracle decides the output and the exit of the
   process, frozen before the edit. Every test of an admitted program
   asserts that the engine ran it. In the repository, one table of
   programs runs with native code off and on. In the differential, as
   files:
   - Each kind of iterator that a program can build, over each kind of
     source it takes, in three places: in the cycle, held by a value of
     the cycle, and beside a cycle that does not hold it.
   - The iterator unused, partly used and used up.
   - Cycles through a vector, a tuple, an object, a struct, `Some` and a
     closure's captured value, where the engine runs them; two iterators
     that hold each other's source; and one source with several
     iterators.
   - `main` that returns `()`, a number, `Ok`, `Err` and the iterator
     itself, and one that stops with an error, also inside the closure
     of `sort_by`.
   - A host value in the cycle, whose destructor runs exactly once; and
     in the library's tests one whose destructor fails, whose error
     `close` still reports.
   - Sessions: such a cycle in one input and more inputs after it, up to
     the end of the session, on the three front ends. And a reset of the
     session with the lease still there, which reports no error and
     after which the next input runs.
8. No other result changes. A program without a leftover lease keeps its
   output, its error text and its exit.
9. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The docs successor runs before
   publication.
10. Next. The type of an iterator as a value, then the constructors and
    conversions of byte strings.

## Controls

1. Map. Before any edit, Codex writes, on 48ae4905:
   - the frozen results of Decision 7, with their hashes, and every
     difference that would remain, with its cause;
   - every place that takes or gives back a lease, with the entry that
     holds it, as the proof of Problem 5. For `Vec::resize` it shows
     that nothing which runs in that window, the disposal of a host
     value included, can reach the store, and that every way out gives
     the lease back;
   - every caller of `Store::close`, a session's end and its reset too,
     with what it does with an error;
   - the change surface, file by file, the scored bodies expected to
     change, the gate's declarations, the identity changes, the naming
     delta, the Miri pins and the test counts;
   - every recorded hash of a file that changes, and every table,
     fixture and ignored contract whose rows or summary would change;
   - the base's startup count.

   A lease that a program can still have when `close` is called, and
   that no entry of the store holds, stops the record. Both reviewers
   accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 7 passes in both native
   requests, with stdout, stderr and exit. The 21,756 programs that 0496
   pinned keep their results.
3. Compiled code. No program compiles differently: the instructions,
   pools, source positions and host descriptions of 0491's digest are
   those of 48ae4905 for every eligible program.
4. Memory. The changed library tests and one that closes a store with
   every kind of lease pass under the final's Miri configuration, or the
   map says why one cannot run there.
5. Contracts. Before the hand-off, all 56 shared contracts of
   `rune-suite` pass, and then `wrong_arity` alone with nothing beside
   it.
6. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal 48ae4905's.
7. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision 48ae4905`.
8. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
