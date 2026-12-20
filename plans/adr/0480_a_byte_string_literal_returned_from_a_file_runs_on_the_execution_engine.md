# ADR 0480: A byte-string literal returned from a file runs on the execution engine

Status: Proposed

Base: published 3b6d2bb5 (ADR 0479).

## Problem

1. ADR 0479 took the first cut of the rest of row 5 of the legacy
   VM's retirement: a synchronous file may return a byte local
   directly, and with 0476 to 0478 a sealed byte return now covers a
   clone, its length, a match and the local itself. In each native
   request, 15 of the 51 core examples select execution and 36 select
   the legacy VM, none of them a byte case. The rest of row 5 still
   takes byte values and their API, constants and sessions, the host
   boundary and a binary round trip off the legacy VM, in that order.
2. The simplest byte value still refuses. This file

   ```
   pub fn main(_){println!("once");b"abc"}
   ```

   prints `once` and `b"abc"` through the legacy VM with the first
   refusal `ByteStr`, in both requests, and so do `return b"abc"`,
   grouped forms and a helper that returns the literal to `main`
   through forwarders. Binding the literal first, as in
   `let x=b"abc";x`, already runs on execution with the same output
   (Codex's early view, `SHA256SUMS` 078a46ef, 27 probes on 3b6d2bb5).
3. The sealed byte return recognizes producers that end in a clone, a
   match or a byte local, not one that ends in a byte-string literal.
   Lowering refuses a byte-string literal in any value position, so
   the literal refuses at once, before the return can be sealed. The
   operand path copies the expression before it is lowered, so it
   cannot tell the return's literal from an equal one elsewhere by
   its bytes or span. The local literal binding, its charged leaf and
   both file entries with their observers already exist.

## Decision

1. In a synchronous file, the program runs on the execution engine when
   the sealed byte return's producer, which may be the resolved `main`
   itself, ends in a byte-string literal itself: the body's tail or a
   final `return` of it, by expression identity, possibly grouped. Only
   that literal is newly admitted, and only once the return is sealed;
   every other occurrence of a byte-string literal, including one with
   the same bytes, keeps its existing treatment, subject to Decision 3's
   first-refusal rule, and every local keeps today's analysis. A failed
   proof gives the base refusal at the literal before any effect. The
   chain from `main` to the producer meets every condition the sealed
   byte return has today, with the strict seal of 0478 and 0479: no
   length consumer, labels on forwarding edges and wrong arity refuse.
   No condition is folded.

   Each time evaluation reaches the returned literal, it becomes one
   fresh leaf of its bytes, charged once at its length, as a bound
   literal is today; no clone and no second copy is made, and a
   failure or halt before it charges nothing. The successful return
   is observed once, at most the display limit together with the full
   length, shown as the legacy VM shows it, and the bytes are released
   before the entry returns, on every exit. Both file entries accept
   the program, and each accepts only the resolved `main` of the
   chain; the client keeps its entry choice. The ordinary entry
   refuses the program and every member, and no byte root reaches the
   client.

   When a seal fails with more than one producer, the first literal
   producer in lowering order gives the refusal, ahead of a direct
   local, a match and a clone, because on the base a literal refused
   while lowering and those three only at sealing.
2. Nothing else is newly admitted. Each of these keeps its existing
   route and treatment, subject to Decision 3's first-refusal rule: a
   byte-string literal in any other position, whether admitted today, as
   a bound initializer, a match scrutinee or an earlier statement, or
   refused today, as in a block, a conditional, a tuple, a call
   argument, a method receiver such as `b"abc".len()`, a comparison or a
   discarded `let _`; a `return` of a literal that is not the producer's
   tail; 0476's length and any other consumer of the result; byte
   constructors and conversions such as `std::bytes::Bytes::new()` and
   `into_bytes()`; local byte methods and indexing not admitted today;
   asynchronous files, generic compilation, checked files, sessions, a
   context without the default modules and the host. The sealed clone,
   0476's length, 0478's match and 0479's direct local keep their
   behavior. No opcode is added, and no fixed selector changes.
3. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic
   selection gives the forced legacy run's exit, exact output, effects
   in order and located diagnostics, in both native requests. The
   differential covers at least:
   - the example, `return` with and without a semicolon, grouped
     forms, and the producer in a helper module reached through one
     and two forwarding helpers and through a reexported `main`;
   - empty, NUL and high-byte literals; decoded lengths 0 through 9
     and 4,095, 4,096 and 4,097; and non-ASCII bytes written escaped
     and unescaped, each pinned separately;
   - an earlier statement `b"abc";` before the returned literal;
   - effects in order before the return, in `main`, in each helper
     and in the producer, a located run-time failure before it, and a
     live byte local beside the returned literal;
   - controls that already run, each keeping its route, output and
     result: the bound literal of 0479, a literal match scrutinee, the
     sealed clone, 0476's length, 0478's match, `b"abc";42` and
     `b'a'`;
   - negatives, each keeping its base route, located refusal and output,
     with the fallback before any effect: each form of Decision 2
     refused today, a forbidden same-content occurrence beside the
     returned literal, such as `let _=b"abc";b"abc"`, a second caller
     and a function value of a member, a script call of `main`, an
     additional `return`, a label in the producer and in a forwarder,
     `yield`, a cycle, wrong arity, `relay().len()` on a literal
     producer, and a literal producer beside a direct local, a converted
     direct local, a match or a clone, in either order, each keeping the
     earliest base refusal. Where such a negative has no runnable legacy
     program, it is a frontend negative pinned to its first diagnostic
     instead.

   Where admitting the literal exposes a construct that refuses on its
   own, in the same function or in another, so that the base and the
   candidate refuse at different places, the map pins both first
   refusals, span and kind, for each such case of the differential,
   and only that shift is allowed, with the route, output and fallback
   before any effect unchanged. As 0479's Results showed, a lowering
   refusal elsewhere in the program then comes first; the map includes
   at least one such case in another function. Fuel halts follow
   0470's Decision 5; interrupts follow 0476: an asynchronous negative
   carries the live signal, and injected cancellation covers the
   admitted path. Every core example keeps its route, so 36 still
   select the legacy VM in each request.
4. The differential adds the file positives to
   `tests/routing_paths.rs`. Any pinned route the map finds for these
   programs moves with a reason; there may be none. The byte library
   tests add the file success beside the generic refusal, which stays.
   Frozen fixtures and corpora do not change, and the C16g cases,
   which use generic compilation, keep their routes.
5. Tests. As in 0474 to 0479, the deciding test is a live file
   differential at ample work in `tests/routing_paths.rs`, comparing
   forced legacy with the candidate's automatic selection in both
   native requests, with one debug selection of execution per
   positive and, per negative, the base route and, except as
   Decision 3 allows, the base refusal. Execution-only tests, on fixed
   and sliced execution through both entries' own observation and
   release, show what forced legacy cannot:
   - each time evaluation reaches the returned literal, it is
     materialized once into a fresh leaf charged at its length, with
     no clone, read once at limits 0, 1, 4,096 and unbounded with the
     full length, and released before the entry returns; a failure or
     halt before it charges and observes nothing;
   - admission one byte below and at the store's limit, and one slot
     short for the empty literal;
   - the entries: prepare and invoke refuse the program and every
     member, both file entries refuse every member other than the
     resolved `main` and run only that `main` on each of repeated
     invocations, and both give the same result;
   - cleanup on a run-time error, fuel exhaustion, cancellation and
     an observer that returns an error or unwinds;
   - a fault that removes the proof's evidence gives the original
     refusal and no program, and the next compilation succeeds;
   - zero retained entries and bytes after every exit.
6. Identities and gate as in 0474's Decision 6, with the same screen
   before any gate run, including the client's entry choice, ordinary
   preparation and synchronous closure, and the same libc provision
   for native-on setup. Any other executed difference on a scored
   route stops the record. The debug frame of the recursive block
   lowering does not grow, and both stack headroom tests pass before
   the suite.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
8. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on 3b6d2bb5:
   - the change surface, file by file, with the lines each change
     may touch; which functions the scored programs execute, by their
     labels in the retained profiles; and how the change leaves every
     body they execute unchanged, including the client's ordinary
     file entry and the function that chooses the entry;
   - how the producer is proved and the literal admitted by identity,
     not by its bytes or span; how both file entries show the result
     and release it while the client's entry choice stays as it is;
     and why no form of Decision 2 is newly admitted;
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
   client equal 3b6d2bb5's, or the map predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 3b6d2bb5`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
