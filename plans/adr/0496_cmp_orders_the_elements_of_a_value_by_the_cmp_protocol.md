# ADR 0496: cmp orders the elements of a value by the CMP protocol

Status: Proposed

Base: published f17a3559 (ADR 0495).

## Problem

1. `[1].cmp([1u64])` gives `Equal` on the engine. The legacy VM stops
   with "Cannot apply `CMP` to `i64` and `u64`". The engine gives an
   order, which a program can act on, where there is none.
2. The cause: `.cmp()` on a vector, a tuple, an `Option`, a `Result` or
   a range walks into the value with the rules of `<`
   (`method_compare_order` in `execution/heap/comparison.rs`). The
   legacy VM applies the protocol `CMP` to each pair of elements
   (`runtime/value.rs`, `cmp_with`), and `CMP` does not convert between
   types.
3. The engine has the right rules already. `Vec::sort` compares through
   `protocol_cmp`, which runs the same walk with its `TOTAL` parameter
   on and follows `CMP` for each pair.
4. Codex's surveys hold 5,152 distinct programs that differ, all with
   such a receiver. In 38 the engine gives an order and the legacy VM an
   error. In 5,114 both give an error and the text differs, as in
   "Cannot apply `<`" for "Cannot apply `CMP`".
5. The receiver and its argument have a second defect. The engine reads
   both before it checks the type of the argument. With `a = [1]`,
   `b = "x"` and `drop(b)`, `a.cmp(b)` reports the moved value, and the
   legacy VM the wrong type. And for a value that is being written, as
   inside `sort_by`, the engine says "the value" where the legacy VM
   says "the receiver" or "argument 1".

## Decision

1. Scope. The method `cmp`, called on a value of one of the types `()`,
   tuple, `Vec`, `Option`, `Result` and the six ranges, by every call
   that reaches `method_cmp`.
2. Meaning. Every pair of values below the receiver and its argument is
   compared as `CMP` compares it on the legacy VM:
   - Two values of the same inline type have their order. NaN is the
     error of a float comparison that is illegal. Different inline
     types, an integer with an unsigned integer too, are the error
     "Cannot apply `CMP`".
   - A value on the heap on the left decides by its type, as in
     `Vec::sort` today. If the type has `CMP`, the left is read first,
     then the type of the right is checked, and only a right of the
     wanted type is read. So a moved left comes before a wrong type, and
     a wrong type before a moved right. A wrong type is "Expected type",
     and a type without `CMP` is "Cannot apply `CMP`".
   - `()` and a tuple have a direction. `[(1, 2)].cmp([()])` is
     `Greater`, because a tuple on the left takes `()` as an empty
     tuple. `[()].cmp([(1, 2)])` is "Cannot apply `CMP`", because `()`
     on the left takes only `()`.
   - A pair that decides ends the walk. A later pair of different types
     is not looked at, so `[1, 1].cmp([2, 1u64])` is `Less`.
3. The receiver and its argument follow the rule for a heap value on the
   left, with the same order of the checks and the same texts, "Cannot
   read the receiver" and "Cannot read argument 1" for a value that is
   being written. The one exception is `()` as the receiver: it stands
   for an empty tuple here, so `().cmp((1, 2))` is `Less` and
   `().cmp("x")` is "Expected type `std::tuple::Tuple`". Everything else
   that works today at this level, a moved receiver, a moved argument of
   the right type and `(1, 2).cmp(())`, agrees with the legacy VM and
   stays.
4. The depth limit stays 65 for `.cmp()` and 64 for `Vec::sort`. The
   limit becomes a matter of the caller and not of the rules, and both
   ends are pinned.
5. Design. One set of rules: `.cmp()` takes the walk that `Vec::sort`
   has. No third walk and no copy of the rules is added. What the walk
   of `<` had only for `.cmp()` is removed if nothing else reaches it,
   together with the mapping of operator names in `method_cmp`.
6. Not in this record, and unchanged:
   - The six operators, the conditional sum of a packed array,
     `Vec::sort` and `sort_by`.
   - `.cmp()` directly on a number, a string or a byte string, and on
     types that have no such method. The first keeps its conversion of
     the argument, so `1.cmp(1u64)` stays `Equal`, as on the legacy VM.
   - What the compiler admits. No program changes its engine.
   - The type of an iterator as a value, and the exit of a program whose
     iterator belongs to a cycle. Each is a record of its own.
7. Cost, measured.
   - The gate, its limits and its cumulative cap do not change. The map
     names the scored bodies that change, with the reason. One that
     changes without being named stops the record.
   - Startup once per side. The record stops if 500 times the
     candidate's instructions exceed 501 times the base's, which is
     0.2%. The last count is 31,597,662 Ir.
   - The seven loops of 0495, once per side with native code off. One
     that costs over 1% more stops the record.
   - Three new loops, measured in the same way: `.cmp()` of two equal
     vectors of 100 integers, `.cmp()` of two equal vectors of 100
     strings, and `sort` of a vector of 100 tuples of two integers, made
     anew for each iteration in one fixed order. The sort stays within
     1%. For `.cmp()` the types of each pair are now checked, and over
     10% more stops the record.
   - The map builds the pilot in scratch and gives its counts for the
     three new loops beside the base's, with the hash of the pilot's
     patch and of each input and its result. If the pilot is well below
     10%, the reviewers write a lower limit into their acceptance of the
     map.
8. Tests. The legacy oracle's result decides, frozen before the edit.
   Every test of an admitted program asserts that the engine ran it.
   - The grid: each type of element that a program can build, on the
     left and on the right, inside a vector, a tuple, `Some`, `Ok` and
     `Err`, and as the bound of a range.
   - A pair of different types before and behind a pair that decides,
     and behind equal pairs; two levels down; and values of different
     lengths.
   - NaN, integers at both ends of `i64` and `u64`, enum variants,
     structs of the same and of another type, and values with fields.
   - `()` with `()` and with a filled tuple, in all four places: as the
     receiver, as the argument, and inside on the left and on the right.
   - Depths 63 to 66 for `.cmp()` and for `sort`.
   - Receivers and arguments that are moved or being written, on either
     side and on both, each with the right type and with a wrong one,
     for every type of receiver; and the same for elements.
   - The method called with a dot and by its path, on literals, locals,
     fields and results, and in a closure that `sort_by` calls.
   - Sessions: an error in one input and the same values used in the
     next, on the three front ends.
   - The 5,152 programs take the legacy VM's result. The other rows of
     those surveys and of the main matrix keep the base's.
   - The harness compares the exit of the process too, and not only the
     values.
9. No other result changes. A program outside Decision 1 keeps its
   value, output, error text and position.
10. Hosts. Nano builds, gates, runs the corpus and runs one complete
    final, the record's only final. The docs successor runs before
    publication.
11. Next. The exit of a program whose iterator belongs to a cycle, then
    the type of an iterator as a value, then the constructors and
    conversions of byte strings.

## Controls

1. Map. Before any edit, Codex writes, on f17a3559:
   - the frozen results of Decision 8, with their hashes and the rows it
     did not run, and every difference that would remain, with its
     cause;
   - every caller of the walk, with its rules and its depth limit before
     and after;
   - the change surface, file by file, what is deleted, the scored
     bodies expected to change, with `execute::binary` named either way,
     the gate's declarations, the identity changes, the naming delta,
     the Miri pins and the test counts;
   - every recorded hash of a file that changes, and every table,
     fixture and ignored contract whose rows or summary would change;
   - the base's startup count, its counts for the ten loops, and the
     pilot of Decision 7.

   Both reviewers accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 8 passes in both native
   requests. A row outside Decision 1 that changes, or a row inside it
   that differs from the oracle and has no pinned result in the map,
   stops the record.
3. Compiled code. No program compiles differently: the instructions,
   pools, source positions and host descriptions of 0491's digest are
   those of f17a3559 for every eligible program.
4. Contracts. Before the hand-off, all 56 shared contracts of
   `rune-suite` pass, and then `wrong_arity` alone with nothing beside
   it.
5. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal f17a3559's.
6. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision f17a3559`.
7. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
