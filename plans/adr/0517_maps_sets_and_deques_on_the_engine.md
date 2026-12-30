# ADR 0517: Maps, sets and deques on the engine

Status: Proposed

Base: main at 431341bf (ADR 0516).

## Problem

On main the execution engine runs `[1, 1, 2].iter().collect::<Vec>()`.
Changing the target to `HashSet` sends the whole program to the
legacy VM. A map, a deque or a call of `std::ops::hash` does the same.
These are the collection refusals listed in Decision 10 of ADR 0516.

There are three containers and eight types of iterator. A map has
`Iter`, `Keys` and `Values`. A set has `Iter`, `Difference`,
`Intersection` and `Union`. A deque has `Iter`. Together these eleven
types have 221 pairs of receiver and method name. A function that
calls `x.keys()` may receive either an object or a map. Both must work
without knowing the receiver when the function is compiled.

ADR 0516 lets an adapter path keep any value until a draw asks for a
protocol. Its default size hint needs no access to the value. The
eight new iterator types need the same rules.

On main, printing an object with a moved field fails. The legacy VM
prints an error in place of the field and goes on. A set with a moved
key needs the same behavior.

## Decision

1. Give the three containers and their eight iterators values of their
   own. They can be returned, stored, captured, printed and tested with
   `is`. A method, its path and the path held as a function use the
   same library registration. Check the count when the call runs.
   Retain the checks on a replacement method and on host values.
2. An alias sees a write. A clone of a table has its own slots and
   keeps the same keys and values. Taking a vector to make a deque
   moves the vector only after the deque can be admitted. Account for
   the capacity, including vacant places, under the existing limits.
3. Maps and sets use the library's hash and total equality for keys.
   A script method named `hash` or `eq` cannot replace either
   protocol. Each table has a seed. A clone keeps the seed and order.
   The free function `std::ops::hash` uses one seed per process.
   A vector and a tuple with the same elements give the same hash,
   and so do text and bytes with the same content.
   Equality of hashes alone never establishes equality of keys.
   Hashing and comparing a key during table equality count the
   enclosing values toward the same depth limit.
4. An iterator keeps its source alive and holds a read lease. A set
   operation can hold two. An extension holds a write lease through
   calls of the program. A failed call, cancellation or exhaustion of
   the budget releases the leases it acquired. Writes already made
   remain visible. Keep charging the draws of an iterator.
5. Admit the three targets of `collect` on the library iterators.
   Admit typed `collect`, `sum` and `product` by path on the eight
   added iterators. A moved iterator that must give a size hint fails
   on the read before the first write.
6. Use the wrapping paths of ADR 0516. For example,
   `std::collections::hash_map::Iter::map(1, f)` keeps the integer.
   Drawing from the result reports missing `NEXT` on the integer.
   The default `size_hint` of a union gives `(0, None)` even for a
   moved argument. An iterator with its own hint keeps its checks.
7. A set prints a failed key in place. An object does the same for a
   field. Discard any partial text of that child before writing the
   error. Preserve the other children. Use the same type name for
   live and moved values in all three debug forms. A map, deque or
   vector still propagates a read failure. A stale handle or an output
   limit still stops the operation.
8. Packed arrays, their iterators, `std::mem::snapshot` and
   `x.of_val()` remain for a separate record.
9. Keep the built-in receiver list constant. Check native methods
   against the functions installed at their associated hashes.
   Remove the unused second index of native names built at startup.
   Keep the separate index of script names and its failure checks.
10. Repair the six frozen contracts that fail on the published base.
    In `len`, `host`, `scalar-methods` and `output`, compare calls
    with extra or missing arguments with the live legacy VM. Check
    the error and any effects before the call. In `patterns` compare
    the constant tuple case with the live VM. In `s0` use the 65
    scripts in the repository and verify each digest. Keep all 19
    contracts and their row counts. Allow independent contracts to
    run together within a chosen limit.

## Deliberate differences

- Object markers omit the leading separator on type names. This
  includes `dbg!` of an object with a moved vector.
- For unlike keys with different full hashes, the legacy VM can fail
  on equality when seven hash bits match and otherwise finds no key,
  while the execution engine always finds no key.
- A map or set keeps each key's insertion hash through growth and
  cloning. Changing a key can leave it unreachable. The legacy VM
  hashes stored keys again on growth, so it can find a changed key
  or fail on a moved one. Equality still looks up the left keys in
  the right table using their current values.
- After `q.iter().rev().collect::<Vec>()`, the legacy VM can retain a
  temporary in a register. A following `q.pop_front()` then fails.
  Reusing the register for an unrelated binding can make it succeed.
  The engine releases the temporary when the call ends. Admit the
  following call. An iterator still held by the program keeps its
  lease. This is the same distinction as for a vector in ADR 0516.
- The two machines charge different units of work. With a small budget
  the prefix of writes, the error text or completion can differ.
  Keep the existing limits and report those cases separately.
- The differences of ADR 0516 for text appended to itself, function
  values, type names and other calls still apply, except for the
  text of an object with a moved field.

## Controls

1. Run 4,248 collection programs, 520 stateful and function cases,
   711 further cases and 74 controls with the native backend both off
   and on. Require the execution engine. Compare values, errors and
   effects with the forced legacy VM. For mixed keys with distinct
   hashes, check the expected engine answer independently of the
   seed. In the pilot, 5,489 of 5,553 agreed, 55 differed on the
   temporary and nine on the small budget.
2. For each temporary require the read lease error on the legacy VM,
   the same output up to that error and the full answer of the legacy
   control with unrelated bindings. Also keep an explicit iterator
   live and require the conflict. Exercise both deque ends and a
   vector. Check partial writes and cleanup on interruption.
3. For all 221 pairs run six forms, including a direct call, a held
   path and a callback. Compare all 1,326 programs and 490 probes of
   wrapping, drawing and hints. Include wrong counts, wrong types,
   moved receivers, typed terminals and the free comparisons. Mix the
   types into random programs and retain each failing seed.
4. Compare all keys and pairs independent of table order. Within one
   table compare iteration, its clone and printed order. Across
   processes check variation. Check repeated hashes in one process,
   vector against tuple, booleans, NaN and moved keys. Compare errors
   and relations across processes, never the numerical seed.
   Ask a set of one key for each of 25 keys, all 625 pairs. Include
   text against bytes and `0` against eight zero bytes, which have
   the same hash and must fail in every process.
   Check changed and moved keys before and after growth, on a clone
   and in map equality in both directions.
   In `cross`, keep every mixed-key call. Count a difference as
   `map key type` only for a map or set lookup with unlike key types.
   Require the exact legacy error at the call and the precise miss
   value on the execution engine. For the script struct and the float,
   check the failed `EQ` operation and both operand types. For string,
   bytes, tuple, vector, option and result, check the conversion error
   and both types. For example, with integer key
   1, `contains_key(b"probe")` must return `false` and `get(b"probe")`
   must return `None`. Check the resulting table after insertion or
   extension. Reject a planted hit, a wrong error site and a wrong
   type. The count varies with the seed. Equal full hashes, including
   those of `1` and `1u64`, still require the ordinary comparison.
   For the mixed integer iterator feeding a set use `[2,2u64]` so
   that equality must run on both machines.
   Compare nested keys at and past the depth limit, including when
   one operand is an iterator. Check moved bytes in a set and moved
   fields in objects. Mask object addresses on both sides. Remove
   leading `::` from legacy marker names only. Count cases where
   that is the only difference and reject any prefixed engine name.
5. Check the registry with documentation enabled. The pilot admits
   all 1,550 registrations on 39 held iterator types. Exercise the
   limits, release every owner on failure and keep a closure callable
   through a collection after its original root is gone.
   Require explicit samples for host paths. Check Bytes, Generator,
   GeneratorState, Future and Stream as fixed arguments as well as
   substitutions. Keep negative controls for types supplied only by
   a host or harness. Report a missing sample with its type and path.
6. Run the 19 frozen contracts on the parent and on the collections
   candidate. Compare newly admitted rows with the live legacy VM.
   Check argument counts and effects in the method, host, scalar and
   print cases. Compare the constant tuple pattern by value and site.
   Check the S0 scripts against the pinned export. Keep its inventory
   and account for differences separately.
7. Keep the earlier controls, including the host boundary. Compare
   instruction counts before the long checks. Startup of `42` may
   rise by at most 0.2% and each program of the gate by at most
   0.5%. The 2% limit for each loop of ADR 0514 also applies to
   `rev()` over a list, `rev()` over a range and `rev().rev()` over
   a range. Measure all three with the native backend off and on.
