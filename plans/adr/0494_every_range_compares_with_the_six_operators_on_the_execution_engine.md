# ADR 0494: Every range compares with the six operators on the execution engine

Status: Proposed

Base: published 19883cf7 (ADR 0493).

## Problem

1. `(1..=3) == (1..=3)` is true on the legacy VM. On the engine it stops
   the program with "Cannot apply" and the name of the type,
   `std::ops::RangeInclusive`, twice. The same holds for `!=`, `<`,
   `<=`, `>` and `>=`, and for the other four ranges besides `a..b`:
   `a..`, `..b`, `..=b` and `..`. It also holds inside a vector, a
   tuple, an object, an `Option` and a `Result`.
2. This is not a refusal. The compiler admits the program, and the error
   comes when it runs, so there is no fallback. Published `rnx` fails
   valid programs here.
3. The engine can compare these ranges, and `.cmp()` does. The arm in
   `execution/heap/comparison.rs` has the guard `if method`, which came
   with 9001a1d0e2. That change was about `.cmp()`. No test, fixture or
   plan calls the operators' error intended (Gemini, seq 58770).
4. Codex's first matrix (`matrix.tsv` 9e270849, seq 58786) has 658,282
   rows, each a program of one operator on the engine's value types,
   plain or nested, or a program of the census. 139,086 are refused
   before they run, and the other 519,196 were compared with the legacy
   VM. 18,952 differ (`diff.tsv` d9b65822). In 15,435 of them the
   comparison that fails has one of the five ranges on its left: 215
   give another outcome and 15,220 another error text. The rest are
   3,264 sequences with a range or an iterator on the right, 245 error
   texts of an index and eight texts of a closure.

## Decision

1. Scope. The six operators with one of the five ranges on the left, at
   any depth of the walk. The guard goes, and the walk that compares two
   ranges of one shape serves the operators too.
2. Meaning. The legacy VM decides:
   - Two ranges of one shape compare their bounds in order, the start
     first. `..` equals `..`. Bounds compare by the rules of the
     operator and not by those of `.cmp()`: with a bound that is NaN,
     `==` is false and `<` is false, where `.cmp()` is an error.
   - A range of another shape, or a value that is no range, is an error
     that names the type it expected and the type it found, also for
     `==` and `!=`.
   - The first bounds that differ decide, and the ends are not looked at
     then. A moved, wrong or incomparable end is an error only when the
     starts are equal.
   - A range or a bound that something reads, such as a live iterator,
     can be compared, and the iterator goes on afterwards. A moved range
     on either side of one of its own shape, a moved bound that the walk
     reaches, and a nesting that is too deep are errors. Nothing is
     changed or taken by a comparison.
   - The walk now reaches bounds that it did not reach before. If two
     bounds meet a defect of Decision 3, the result is the one that the
     same bounds give in `a..b` today, and neither the old error nor the
     legacy VM's result. So `([1]..) == ((1..=1)..)` becomes the error
     about `INTO_ITER`, until its own correction. The five ranges get no
     rule of their own.
3. Not in this record. The map lists each group with its count, and each
   stays as it is:
   - A vector or a tuple on the left of `==` or `!=`, with a range or an
     iterator on the right, as in `[1, 2] == (1..=2)`. The legacy VM
     draws the elements of the right side one by one and uses up an
     iterator, so this needs a design of its own. It is the next
     correction.
   - Two texts of errors that other left operands share, byte strings
     excepted for the first. If the right operand is moved and also of
     another type, the engine names the move and the legacy VM the type.
     If a bound is being written, as inside `sort_by`, the engine says
     "the value" and the legacy VM "the receiver". Both programs fail on
     both engines.
   - `.cmp()` on sequences and ranges with elements of different types,
     as in `[1].cmp([1u64])`. The engine gives an order there and the
     legacy VM an error. This record leaves `.cmp()` as it is and does
     not take its results as a model.
   - The type of an iterator as a value: `is` with an iterator on the
     left and `std::any::Type` on the right, and a comparison of
     `Type::of_val` of an iterator. They fail on the engine and have a
     result on the legacy VM.
   - The error text of an index where a type is an `Ordering`, and the
     text that `{:?}` gives for a closure.
4. No other result changes. A program outside Decision 1 keeps its
   value, output, error text and position.
5. Cost.
   - The gate, its limits and its cumulative cap do not change. The map
     names the scored bodies that change, with the reason. One that
     changes without being named stops the record.
   - Startup is measured as in 0493, once per side. The record stops if
     500 times the candidate's instructions exceed 501 times the base's,
     which is 0.2%. The last count is 31,597,006 Ir.
   - Comparisons of integers, strings, vectors of 100 integers and
     `a..b` in a loop are counted once per side with native code off.
     One that costs over 1% more stops the record.
6. Tests. The legacy oracle's result decides, frozen before the edit.
   Where a bound meets a defect of Decision 3, the test pins two
   results, the oracle's and the engine's expected one, and the second
   is that of `a..b` with the same bounds on 19883cf7. Every test of an
   admitted program asserts that the engine ran it.
   - Each of the five ranges with each operator against itself, each
     other shape, and, where the shape has such a bound, a smaller one,
     a larger one, one that differs only in its end, and a value of each
     builtin type.
   - Bounds: `i64`, `u64` and both mixed in both directions with a
     negative one; `f64` with a negative zero and with NaN at the start,
     at the end and behind a start that decides; characters, strings,
     byte strings, vectors, objects, unit and tuples, `Ordering`, types,
     functions, and bounds of different types.
   - Order: starts that differ before an end that is wrong or moved, and
     equal starts before the same end.
   - The operator directly, in an `if`, in a `match` guard and as an
     assertion; the ranges as literals, locals, parameters, fields,
     captures and results of a call; and one name used on both sides.
   - Nested in a vector, a tuple, an object, a struct, `Some`, `Ok` and
     `Err`, two deep, and at the depth limit and one past it, for `..`
     and for a range with bounds, since their limits differ by one; and
     a vector that contains itself as a bound.
   - A moved range of each shape on each side, a range with a moved
     bound, a range and a bound with a live iterator that is used again
     after the comparison, and the two cases of Decision 3, which keep
     today's texts.
   - `.cmp()` and `sort` on the same values, and the comparison that a
     packed array's conditional sum falls back to, with the results of
     19883cf7 outside Decision 1. `partial_cmp`, `min` and `max` on a
     range keep their refusals.
   - Sessions: the same comparisons across two inputs on the three front
     ends.
   - The matrix of Problem 4 again. Every row of Decision 1 agrees with
     the legacy VM, or with the pinned result if a bound meets a defect
     of Decision 3. Every other row equals the base's.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The docs successor runs before
   publication.
8. Next. The other corrections of Decision 3 that change an outcome:
   sequences compared with a range or an iterator on the right, `.cmp()`
   with elements of different types, and `is` on an iterator. Then the
   constructors and conversions of byte strings.

## Controls

1. Map. Before any edit, Codex writes, on 19883cf7:
   - the frozen results of Decision 6, with the hash of the matrix and
     the rows it did not run;
   - the groups of Decision 3 with their counts, and each case where a
     bound of one of the five ranges meets one of them, with both
     results;
   - every caller of the comparison walk, and what changes for each;
   - the change surface, file by file, the scored bodies expected to
     change, the gate's declarations, the identity changes, the naming
     delta, the Miri pins and the test counts;
   - every recorded hash of a file that changes, and every table,
     fixture and ignored contract whose rows or summary would change;
   - the base's startup count and its counts for the loops.

   Both reviewers accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 6 passes in both native
   requests. A row outside Decision 1 that changes, or a row inside it
   that differs from the oracle and has no pinned result in the map,
   stops the record.
3. Compiled code. No program compiles differently: the instructions,
   pools, source positions and host descriptions of 0491's digest are
   those of 19883cf7 for every eligible program.
4. Contracts. Before the hand-off, all 56 shared contracts of
   `rune-suite` pass, and then `wrong_arity` alone with nothing beside
   it.
5. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal 19883cf7's.
6. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision 19883cf7`.
7. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
