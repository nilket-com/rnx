# ADR 0498: the type of an iterator is a value like any other type

Status: Proposed

Base: published 737b9cb9 (ADR 0497).

## Problem

1. With `let i = [1, 2].iter();`,
   `println!("{:?}", std::any::Type::of_val(i))` stops on the engine
   with "primitive operation: InvalidCode". The legacy VM prints
   `Type(0xf42162e28d142851)`. `i is std::any::Type` stops with the same
   internal error, and is `false` on the legacy VM.
2. The engine has one tag, `Type::Iterator`, for iterators that have
   many types on the legacy VM. `Type::of_val` puts that tag into the
   type value (`execution/execute.rs`, the `ANY_TYPE_OF` intrinsic).
   Whatever needs the identity of the type then asks `type_hash` in
   `execution/heap/comparison.rs`, which has no answer for this tag and
   returns the error.
3. The exact type is known. `Store::diagnostic_type` finds it for every
   live iterator, and for one that `drop` moved, whose name
   `Store::invalidate` keeps in `opaque_names`. And
   `TypeName::builtin_hash` has the legacy VM's hash for it.
   `std::any::type_name_of_val(i)` uses both and is right today. Only
   the type value loses it.
4. One way of moving an iterator does lose the name. A closure with
   `move` takes its captured value by `Store::take_capture`
   (`execution/heap/taking.rs`), which leaves `Moved(Type::Iterator)`
   behind and records no name. After
   `let a = [1, 2].iter(); let b = a; let f = move || a;` the engine
   cannot tell the type of `b`. `Type::of_val(b)`,
   `type_name_of_val(b)`, `{:?}` of `b`, `b.nope()`, `b[0]` and
   `[b].cmp([b])` stop with an internal error, and the errors of `{}`
   and `b + 1` do not name the type. The legacy VM has a result or an
   error that names the type for each. After `drop(a)` the engine has
   the legacy VM's result for all of them but `of_val`, whose cause is
   Problem 2. For strings, vectors, objects, structs, options, ranges
   and byte strings the engine gives the same after a capture as after a
   `drop`.
5. A survey ran 27 programs over each of 21 expressions, on 737b9cb9 and
   on the stock legacy binary, in both native requests. The engine ran
   456 of the 567. 150 agree and 306 stop with this internal error where
   the legacy VM has a result. No other difference was found. The 306
   are 17 of the 27 programs, for each of 18 forms of iterator: over a
   vector, a tuple, `()` and an object; `split` with a string and with a
   char; `chars`; the bounded, inclusive and open ranges of `i64`, `u64`
   and `char`; and `Some` and `None`.

## Decision

1. A type value made from an iterator has the iterator's exact type. Two
   such values are equal when the legacy VM's types are equal:
   `Type::of_val` of a vector's iterator equals that of a tuple's, and
   differs from that of an object's, and the iterator of `0..3` differs
   from that of `0u64..3u64` and of `0..=3`. No two iterator types that
   the legacy VM tells apart share a value.
2. An iterator that a closure takes keeps its name for its other
   aliases, as one that `drop` moves does today: `Store::take_capture`
   records it in the same list, with the memory for it reserved before
   anything changes. Then `b` gives the same results after a capture as
   after `drop(a)`, and all those of Problem 4 are the legacy VM's.
3. Then every operation on a type value works for these as for the
   others, with the legacy VM's results: `{}` and `{:?}`, alone, with a
   format specification and inside a vector or an object; `is` and
   `is not` with `std::any::Type` on the right; `==`, `!=` and the four
   orders; `.cmp()` of sequences with such elements; `sort`; and an
   iterator that is partly used, used up, or moved. What both engines
   refuse stays refused with the same text: `.cmp()` directly on a type
   value, which has no such method, and a local on the right of `is`, as
   in `i is t`, which is "Missing item t".
4. The exact type is found where the type value is made, from
   `diagnostic_type`. The tag that an entry of the store answers with,
   `Type::Iterator`, stays one tag, since the dispatch of methods, the
   leases and the native code use it. How a type value holds the exact
   type is for the map to propose, under these conditions:
   - `type_hash` has an answer for every type value that a program can
     make. The arm that returns the error for `Type::Iterator` goes, or
     can no longer be reached from a program, and the map proves which.
   - The hashes come from the one table in `builtin_hash`. No second
     table of iterator types is added.
   - `Value` and `Type` keep their sizes.
   - What a host sees through `ValueView`, the kind and the nominal type
     of a value, does not change. If the form needs a new variant of the
     public `Type`, or another change of the public API, the map says so
     and both reviewers decide on it by name.
   - The type of an iterator is never in a compiled literal, a cached
     one or a specialization for a nominal type.
   - Only the making of a type value may get a new branch. The
     operations on numbers, strings, sequences and iterators themselves
     get none.
5. Not in this record, and unchanged:
   - What the compiler admits. `i is std::slice::Iter`, a type value as
     a key of a `HashMap`, `rev`, `map`, `take` and `keys` outside the
     admitted forms, and generators still run on the legacy VM. No
     program changes its engine.
   - A type value given to a host function.
   - The texts of errors where a type value meets another type or is
     called, except that the internal error no longer comes first.
   - `==`, `<` and a call on a moved iterator. The engine reports the
     move and the legacy VM the type, after `drop` as after a capture,
     and for a call on other moved values too. These programs fail on
     both engines. The text belongs to the open error texts that 0494
     lists.
   - A closure that captures nothing. After `drop(f)` the engine can
     still print and call `f`, and the legacy VM reports the move. This
     is a finding of this record's survey and is left for one of its
     own.
6. Tests that pin the internal error change to the legacy VM's result,
   and the map lists them. One is known: the comparison tests in
   `execution/heap/comparison.rs` have a case "invalid type hash" with
   `Type::Iterator` on both sides. If the tag can no longer be in a type
   value, the case is replaced by one with two iterator types.
7. Cost, measured. The gate, its limits and its cumulative cap do not
   change. The map names the scored bodies that change, with the reason.
   One that changes without being named stops the record. Startup is
   counted once per side, and the record stops if 500 times the
   candidate's instructions exceed 501 times the base's, which is 0.2%.
   The last count is 31,602,171 Ir. Four loops are counted on both
   sides, each with two numbers of rounds, so that the difference gives
   the cost of a round without the start:
   - `Type::of_val(1)`;
   - `==` and `<` of two type values that are not iterators, made before
     the loop;
   - `1 is i64`, a control that uses no type value;
   - a closure made with `move` that takes a vector.

   Each loop prints a result that depends on every round, and the map
   pins its source, its engine and its native code. The record stops if
   a round of one of them needs over 2% more instructions.
8. Tests. The stock legacy binary decides stdout, stderr and exit,
   frozen before the edit. It is the current one, 6aa26391, and not the
   older build that the map of 0497 used. The address in
   `<… object at 0x…>` is masked, and nothing else. Every test of an
   admitted program asserts that the engine ran it. In the repository,
   one table of programs runs with native code off and on. In the
   differential, as files:
   - The survey of Problem 5, whole: the 306 that change, the 150 that
     agree and those that the legacy VM runs.
   - Each pair of the 18 forms, compared by `==`, by `<` and by `.cmp()`
     of two vectors. So each iterator type is told apart from every
     other type.
   - Ranges with bounds of `i64` and `u64` mixed, in both orders,
     bounded and inclusive. The start decides the type. The names that
     `type_name_of_val` prints do not show it, so the hashes are
     compared.
   - Each form unused, advanced once and advanced several times, and the
     finite forms used up.
   - Each form moved by `drop` and by a closure, before `of_val` and
     after it, with sixteen operations on an alias, those of Problem 4
     among them; and the same after thousands of other iterators were
     made and moved, so that the list of names was swept and slots were
     used again.
   - The refusals of Decision 3.
   - A type value held in a struct, returned from a function, captured
     by a closure, and kept after its iterator is gone.
   - `of_val` of a type value, and `type_name_of_val` of one.
   - The same operations on the types that are not iterators, which keep
     their results.
   - Sessions: a type value made in one input and used in the next, on
     the three front ends.
9. No other result changes. The 21,756 programs that 0496 pinned and the
   305 of 0497 keep their results, except those that pin the internal
   error, which the map lists one by one.
10. Hosts. Nano builds, gates, runs the corpus and runs one complete
    final, the record's only final. The docs successor runs before
    publication.
11. Next. The constructors and conversions of byte strings.

## Controls

1. Map. Before any edit, Codex writes, on 737b9cb9:
   - the frozen results of Decision 8, with their hashes, and every
     difference that would remain, with its cause;
   - every place that makes a type value and every place that reads one,
     with what it does for an iterator today and afterwards. This covers
     the compiler's constants, the check of compiled code, the host
     bridge, the native code and sessions;
   - every use of `Type::Iterator`, and why it stays or changes;
   - every place that leaves a moved value behind, and whether the name
     of an iterator is kept there;
   - the proposed form of the type value, against the conditions of
     Decision 4;
   - the change surface, file by file, the scored bodies expected to
     change, the gate's declarations, the identity changes, the naming
     delta, the Miri pins and the test counts;
   - every recorded hash of a file that changes, and every table,
     fixture and ignored contract whose rows or summary would change;
   - the base's startup count and the four loops of Decision 7.

   A type value of an iterator whose exact type the store cannot tell
   stops the record. Both reviewers accept the map, and the Results cite
   its hash.
2. Differential. Every case of Decision 8 passes in both native
   requests, with stdout, stderr and exit.
3. Compiled code. No program compiles differently: the instructions,
   pools, source positions and host descriptions of 0491's digest are
   those of 737b9cb9 for every eligible program.
4. Contracts. Before the hand-off, all 56 shared contracts of
   `rune-suite` pass, and then `wrong_arity` alone with nothing beside
   it.
5. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal 737b9cb9's.
6. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision 737b9cb9`.
7. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
