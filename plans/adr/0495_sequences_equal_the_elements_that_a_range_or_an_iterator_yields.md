# ADR 0495: Sequences equal the elements that a range or an iterator yields

Status: Proposed

Base: published f0f51d8e (ADR 0494).

## Problem

1. `[1, 2] == (1..=2)` is true on the legacy VM. On the engine it stops
   the program with "Missing protocol function `INTO_ITER`". The same
   holds for `!=`, for a tuple on the left, for iterators such as
   `[1, 2].iter()` on the right, and inside other values.
2. This is not a refusal. The compiler admits the program and the error
   comes when it runs, so there is no fallback. Published `rnx` fails
   valid programs here.
3. The legacy VM turns the right operand into an iterator and draws one
   element for each element on the left (`runtime/vec.rs`,
   `partial_eq_with`). The engine looks at the right operand through a
   read-only view (`iterable_view` in `execution/heap/comparison.rs`).
   The view knows vectors, tuples, objects, options and `a..b`, and has
   no cursor that could advance.
4. Codex's first matrix (`matrix.tsv` 9e270849) has 3,264 such rows, 192
   for each of 17 types on the right: `a..=b`, `a..`, and the iterators
   of a vector, an option, an object, `a..b`, `a..=b` and `a..` (each
   with `i64`, `u64` and `char`), the characters of a string, and a
   string split at a character or at a string. In 384 rows the outcome
   differs and in 2,880 the error text.

## Decision

1. Scope. `==` and `!=` with a vector or a tuple other than `()` on the
   left and one of the 17 types on the right, at any depth of the walk
   and through every caller of the operators' walk.
2. Meaning. The legacy VM decides:
   - The elements of the left are taken in order. For each, one element
     is drawn on the right. If there is none, or the two differ, the
     result is decided and nothing more is drawn. After the last element
     of the left one more is drawn, and the two are equal if there is
     none. So `[] == i` takes one element from `i`.
   - Two elements are compared for equality under both operators,
     completely and with everything in them, before the next is drawn.
     `!=` negates the result of the whole comparison once. An error from
     an element names the operator that the source has, where the legacy
     VM does, and keeps the site of the whole comparison.
   - An iterator on the right is advanced, and stays advanced after the
     comparison, whether it gave a result or an error. The next use of
     it, also in the same comparison, goes on from there: with
     `i = [1, 1].iter()`, `[[1], [1]] == [i, i]` is false.
   - The iterator is written only while it is drawn from, and is free
     again before the drawn element is compared. So an iterator that is
     reached again inside its own element goes on: with `inner = []`,
     `i = [inner, 9].iter()` and then `inner.push(i)`, `[[[9]]] == i` is
     true.
   - A range on the right is not changed, and can be compared again.
   - A moved operand is an error only if the walk reaches it: "Cannot
     write the value: it has been moved" for an iterator and "Cannot
     read the value: it has been moved" for a range.
3. The end of an open range. A draw from `a..`, or from an iterator over
   it, that stands at the last value of `i64`, `u64` or `char` is the
   error "Numerical overflow", as in a loop on the engine today. It
   yields and takes nothing, and the draws before it stand. This
   includes the draw after the last element of the left, so
   `[] == (MAX..)` is the error too. The legacy VM has no one answer:
   its debug build panics, and its release build goes on from the
   smallest number for the two integer types and panics for `char`. The
   map pins the debug result, the release result where there is one, and
   the engine's. `..=MAX` ends without an error, as on both engines in a
   loop.
4. Design limits.
   - The elements of the right are never collected. The memory of a
     comparison does not grow with the length of the right operand, and
     a comparison with an endless range draws at most one element more
     than the left has.
   - Every drawn element that is a heap value is owned until its
     comparison is decided, whether the draw created it, as for a part
     of a split string or an entry of an object, retained it, as for an
     element of a vector, or took it over, as for an option. So is a
     cursor made for a range. This holds while a draw further inside
     runs, and for the last draw, whose element is compared with
     nothing. Each is released on every way out: a result, an early
     decision, an error, and an allocation that is refused after a draw
     succeeded.
   - No borrowed view of the store lives across a draw. The operands
     stay alive and keep their leases.
   - The kind of the right operand is decided on its exact payload
     before anything reads it. The pipelines and the guards that
     `sort_by` uses are not taken for one of the 17 types.
   - The forms that work today keep their read-only path, without a new
     allocation. `.cmp()`, `sort` and the conditional sum of a packed
     array stay on it. The last borrows the array while it compares and
     has a number on one side, so it cannot meet a draw.
5. Not in this record, and unchanged:
   - `()` on the left, the four ordering operators, and a range or an
     iterator on the left. They already agree with the legacy VM.
   - The pipelines with `map`, `filter`, `rev`, `skip` and `take`. What
     the compiler admits of them does not change, and none becomes an
     operand of this comparison. So no code of a script runs inside one.
   - `.cmp()` with elements of different types, and the type of an
     iterator as a value. Each is a record of its own.
   - The error texts that 0494 lists. An element that is being written,
     as inside `sort_by`, keeps "the value" where the legacy VM says
     "the receiver".
   - The depth limit of empty sequences. Two empty vectors 63 deep are
     equal on the engine and too deep on the legacy VM. An empty
     sequence against one of the 17 types follows the engine's rule for
     `[] == (2..1)` today. The map pins both results.
6. Cost, measured.
   - The gate, its limits and its cumulative cap do not change. The map
     names the scored bodies that change, with the reason. One that
     changes without being named stops the record.
   - Startup once per side. The record stops if 500 times the
     candidate's instructions exceed 501 times the base's, which is
     0.2%. The last count is 31,597,006 Ir.
   - The four loops of 0494, and one loop each that compares by `==`
     alone a vector of 100 integers with an equal vector, tuple and
     `0..100`, once per side with native code off. One that costs over
     1% more stops the record.
   - Growth, on the candidate only, with native code off, after the
     loops and before the gate: a sequence of 1,000, 2,000 and 4,000
     elements against an iterator over an equal vector, against
     `0..=n-1`, and against a string split into as many parts. Each
     comparison has a new cursor, gives true and runs on the engine, and
     the making of the operands is not counted. In each of the three
     families the step from 2,000 to 4,000 costs at most 2.2 times the
     step from 1,000 to 2,000. The highest number of live entries during
     the split comparison does not grow with its length.
7. Tests. The legacy oracle's result decides, frozen before the edit.
   Every test of an admitted program asserts that the engine ran it.
   - Each of the 17 types on the right of a vector and of a tuple, with
     `==` and `!=`, in every shape the type has: equal, shorter, longer,
     empty on either side, different at the first, a middle and the last
     element, and with an element of another type. A tuple on the left
     is never empty, and an open range never ends.
   - After each comparison with an iterator, what the iterator yields
     next: after equality, a difference, an end on either side, and, in
     a session, an error.
   - One iterator twice in one comparison, in two comparisons, reached
     again inside its own element, as an element on the left, over the
     vector that is the left operand, and as both bounds of a range.
   - Nested in a vector, a tuple, an object, a struct, `Some`, `Ok` and
     `Err` and in a range's bound, before and behind an element that
     decides; at the depth limit and one past it, with an empty and a
     filled innermost sequence.
   - Ranges with `i64`, `u64` and `char` at both ends of their type,
     reversed, with `i64` and `u64` mixed, over the gap in `char`, and
     with bounds that cannot be iterated; the draws of Decision 3 as the
     first, a later and the last draw.
   - A moved iterator, one that is reached and one that is not, and the
     same for a range; an iterator over a vector whose element is being
     written; and the source after its iterator is used up by a
     comparison, which stays borrowed.
   - The operator in an `if`, a `match` guard, `assert_eq!` and a loop;
     the operands as literals, locals, fields, captures and results of a
     call.
   - Every kind of draw of Decision 4, again with each allocation
     refused in turn: the store ends with no live entry and balanced
     counts, and the iterator stands where the draws left it.
   - Sessions: an iterator bound in one input and compared in two later
     ones, on the three front ends.
   - The whole first matrix. The rows of Decision 1 take the legacy VM's
     result and every other row keeps the base's.
   - 0494's pinned cases with such a bound, as in
     `([1]..) == ((1..=1)..)`. There are 16, eight with a range and
     eight with an iterator, and they change to the legacy VM's result.
8. No other result changes. A program outside Decision 1 keeps its
   value, output, error text and position.
9. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The docs successor runs before
   publication.
10. Next. `.cmp()` with elements of different types, then the type of an
    iterator as a value, then the constructors and conversions of byte
    strings.

## Controls

1. Map. Before any edit, Codex writes, on f0f51d8e:
   - the frozen results of Decision 7, with the hash of the matrix and
     the rows it did not run, and both results where Decision 3 pins
     two;
   - every caller of the comparison walk, whether it can reach a draw
     and holds a borrow of the store, and what changes for each;
   - for each kind of draw, who owns the element and where it is
     released on each way out;
   - the change surface, file by file, the scored bodies expected to
     change, with `execute::binary` and `Store::iterator_next` named
     either way, the gate's declarations, the identity changes, the
     naming delta, the Miri pins and the test counts;
   - every recorded hash of a file that changes, and every table,
     fixture and ignored contract whose rows or summary would change;
   - the base's startup count and its counts for the loops.

   Both reviewers accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 7 passes in both native
   requests. A row outside Decision 1 that changes, or a row inside it
   that differs from the oracle and has no pinned result in the map,
   stops the record.
3. Compiled code. No program compiles differently: the instructions,
   pools, source positions and host descriptions of 0491's digest are
   those of f0f51d8e for every eligible program.
4. Contracts. Before the hand-off, all 56 shared contracts of
   `rune-suite` pass, and then `wrong_arity` alone with nothing beside
   it.
5. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal f0f51d8e's.
6. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision f0f51d8e`.
7. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
