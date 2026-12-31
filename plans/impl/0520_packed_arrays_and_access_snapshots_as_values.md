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

## Results

All numbers of this section come from the reviewed candidate or from the
signed commit, whose tree is the same.

### Programs and library

The 348 programs of the corpus ran on the plain, Polars and Candle
builds with native code off and on. All ran on the engine, 178 with a
value and 170 with an error, and none differs from the forced VM. With a
host value held in a local, 283 run on the engine with Polars and 0 with
Candle; the others fall back, and none differs.

`cross` compared 232,185 probes with no unexpected difference. The
library has 1,881 of 1,887 paths on the engine. The 22 planned ones are
new, and none was lost. The six that remain are those the plan names.

6,500 random programs, from two seeds, passed arrays through helpers,
closures, lists, tuples, objects, zips and maps. All ran on the engine.
3,219 gave a value and 3,281 an error, and none differs from the forced
VM in status, output or message.

3,500 more also called methods that an array's iterator lacks. 5 of them
differ, all at a `sort_by`. In 2 the list is being read and only the
words of the error differ. In 3 a finished chain with `rev` came before.
The legacy VM then keeps a lease in a register and refuses the sort, and
the engine runs it. ADR 0516 names this difference. On a plain list 0519
gives the same answers in both cases.

6,134 generated programs put chains of adapters and consumers on arrays,
lists and ranges, direct, held in a variable and through helpers. 67 of
them name an item that does not exist and fail to compile on both. The
other 6,067 ran on the engine, and 15 differ. In 12 of them one function
value is used twice, which decision 5 of the plan allows. In 3 a
`HashSet` prints in another order.

The review ran about 6,200 programs of its own. 12 of them differ. 8
have a function with the parameter pattern `(x, _)`, which fails on the
legacy VM and runs on the engine. That fault belongs to the legacy VM. 3
use a function again after `map`, as decision 5 allows. 1 prints the
length of a debug text, which lacks the leading `::` of a type name on
the engine.

The 57 shared contracts, the 19 frozen contracts, the large sum and dot
matrix, fuel at every chunk boundary and the length probe pass.

In the length probe the largest ratio of the nine scored cells is 1.179,
with a limit of 1.25. The plain packed row is a control without a limit.
It reads 1.268, and 1.260 on the base.

### Costs

| Case | Against | Change | Limit |
| --- | --- | ---: | ---: |
| startup of `42`, 31,490,281 instructions | 0519 | +0.0403% | 0.2% |
| worst program, shared_rows | 0517 | +0.1420% | 0.5% |
| worst loop, any, one call each | 0517 | +0.2904% | 2% |
| direct sum of 4,096 | 0517 | 0 | 2% |

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record the counts change by -0.5336% to +0.1514% against ADR 0519. Every
cumulative row is at least 0.91% below its anchor.

FINAL-v1 on the signed 539f1724 is the one complete final. It passed all
123 checks in 4,473.3 s (RESULT d8f64171). It started with 183.8 GB free
by its own record and ended with 124.7 GB. The lowest was 113.3 GB, read
every 5 s; the start less the peak of the build, 72.3 GB, is 111.5 GB.

The gate of the final (RESULT 31fc9312) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT 0006caaf). Before
the start, that commit also passed the subjects, the preflight, the
check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.
