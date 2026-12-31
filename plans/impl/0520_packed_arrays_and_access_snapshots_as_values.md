# Implementation plan 0520: Packed arrays and access snapshots as values

Plan: plans/adr/0520_packed_arrays_and_access_snapshots_as_values.md.

## Steps

1. Save the programs of Control 7 and the engine that ran each of them
   on 0517. Use the forced legacy VM to establish the state, clone and
   text protocols of a snapshot, wrong counts and transfer errors.
2. Add Array and Snapshot to RESERVED. Move ArrayIter into its
   represented prefix. Add all three to the receiver table and to the
   tests of name collisions, methods and admission before an ordinary
   value exists. Keep the present host and domain entry checks.
3. Add the checked bodies, stored paths and dynamic calls. Keep direct
   packing and reductions as they are. Keep the checks for collections
   and arrays behind the list lookup. Cover assignment through aliases,
   moves and the publication of complete buffers. Decide whether a
   chain can be fused, its right input included, before any part of it
   is emitted. A chain that cannot takes the ordinary methods.
4. Retain inputs and stages in the store and trace them on entry,
   collection and release. Lower visits as charged calls that can be
   resumed. Exercise cleanup on every exit. Add the copied snapshot and
   the method spelling of `Type::of_val`. Let both executors use one
   seed for the free hash function, and keep each table's own seed. Add
   the three numeric conversions and the missing deque receiver.
5. Give the fixtures that need a refused program a constant call, since
   the conversions they used now run. The constant function prints an
   empty string, because the compiler evaluates it even in a dead
   branch.
6. Run the library, `cross`, the cost table against 0517 and the 19
   frozen contracts. Compare the 28 absent paths of 0517 by full name.
   Check the 22 additions and account for each remaining refusal.
7. Prepare the plan and an unsigned implementation on it. Check
   formatting, names, Clippy, the inventory, preflight and subjects.
   Run the gate, contracts and every stage of the final, the Polars and
   Candle builds included. Save the commit and receipt of each check.
   Identify any evidence from an earlier tree.
8. Hand the plan and implementation to the reviewers together. After
   acceptance, sign the reviewed trees on the reviewed parent. Recheck
   the subjects, preflight, gate in the final's mode, approvals and
   pinned files. Run one complete final alone on nano. Write the
   results in this document.

## What the pilot showed

Three error reports differed from the legacy VM and were repaired.

- The VM takes the left iterator before it converts the right operand.
  In `i.zip(i)` the second take sees a moved value. An iterator that is
  already mapped or zipped is reported first.
- `Array::iter(1)` first asks for an Any object, and only then for an
  Array. Inline values and script records fail at the first step.
- A stage of the wrong result type is reported at the consuming call,
  while an operation that fails inside a closure keeps its own place.

Nine more findings changed the source.

- A comparison refused the storage of an array before it had read the
  type, so 206 of the comparisons in `cross` lost the type name.
- A constant function that prints a line does so at compile time, even
  at a runtime budget of one. Hence the empty print of step 5.
- `a.iter().zip(b.iter().map(f).collect()).map(g).sum()` was refused if
  `f` was a closure that cannot be fused. Such a chain now runs through
  the ordinary methods as a whole, and evaluates each input once.
- After `let f = move || a;` a direct use of the array `a` compiled. It
  is now the error "Variable moved", as for every other variable.
- `a.dot(b)` with a moved `b` gives the library's message, that dot
  requires an Array argument. The error of a moved receiver or input
  names the argument, as the library's does.
- The calls on a proven array have a function of their own in the
  compiler. The frame that every nested method call holds is smaller
  than on 0519: 6,672 bytes in place of 7,216.
- A chain such as `x.iter().take(0).count()` is lowered to a loop. It
  gave 0 for an array `x`, whose iterator has no `take`. The loop now
  tests once for an array's iterator. It then reports the first method
  that is missing, after the arguments of that method. A `map` takes
  the iterator before those arguments are evaluated. `for` and
  `extend` report that they cannot iterate. A chain on a list, range or
  text that is written out has no such test.
- `Vec::extend(d, x.iter().map(f))` with a deque `d` appended to it. It
  now fails with the type that was expected, as the VM does. This was
  so on 0519 as well.
- A snapshot of a list during its own `sort_by` showed the list as
  moved. A sort only holds it for writing.

### Snapshots of the forms of a value

Both executors give these answers, and a test repeats them.

| Value | `std::mem::snapshot` |
| --- | --- |
| a closure, with or without captures | `Some(Snapshot(--000000))` |
| a named function | `Some(Snapshot(--000000))` |
| `(1,2)` | `Some(Snapshot(--000000))` |
| `()` | `None` |
| `i64` | `None` |

### Programs from files

The corpus holds 348 programs, 178 with a value and 170 with an error.
The counts are those of each native mode, and both modes agree. Every
status, output and diagnostic equals that of the forced legacy VM of the
same build. An answer from the legacy VM shows nothing about the engine,
so the table counts the programs that ran on each.

| Build and programs | Engine | Legacy VM |
| --- | ---: | ---: |
| 0517, plain | 29 | 319 |
| this change, plain | 348 | 0 |
| with Polars | 348 | 0 |
| with Candle | 348 | 0 |
| with Polars, a host value held in a local | 283 | 65 |
| with Candle, a host value held in a local | 0 | 348 |
| with Polars or Candle, the host value in a list | 0 | 348 |

The 65 programs with Polars have a closure in `main`, and the other 283
have none. The limit in the plan explains this. All programs with a
Candle tensor are refused at `candle::Tensor::zeros`, before a packed
operation. Both belong to the bridge for host values.

Departure: the plan does not name
`tools/final/tests/selection_recheck.rs`. A test there wrote a program
and started it at once. While it was open for writing, a child of
another test could inherit the descriptor, and the start then failed
with "Text file busy". This happened once in the checks of this record.
A process of its own now writes the program.
