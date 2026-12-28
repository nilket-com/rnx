# Implementation plan 0510: A session reads a module beside it

Plan: plans/adr/0510_a_session_reads_a_module_beside_it.md.

## Steps

1. `src/session/modules.rs`: read the module files of an input and give
   each declaration as one inline module with a map to its files.
2. Positions carry the file they are in (`src/session.rs`, the frames of
   the execution session, and `origin.file` in `src/worker.rs`).
3. The rule for types that changed, by path and source, also for the types
   of inputs that failed.
4. The type of a restored value in the receiver proof, checked at entry.
5. The tests, the pinned session table and the README files.
6. The notebooks of ADR 0509 through a Jupyter client on both engines.

## Results

On strix (i9-14900K), 2026-12-27, on an unsigned commit over ADR 0507 with
the first versions of ADRs 0508 and 0509. Its `rune`, `jupyter` and `tests`
are the same trees as in this record. `src` has changed since in the
repairs that the reviews asked for, and so has the plot adapter. Nothing
was compiled there on the closing commit of ADR 0509, since the machine
stopped twice that day:

- 1,538 `execution::` tests of the engine, 458 root library tests, the
  module, REPL, worker and session tests, 33 kernel tests and the adapter
  tests of that time pass, with Clippy for the kernel and the adapter.
- A generator of a function in a module is kept in one input and drawn
  from in later ones, on both engines. It keeps its code when the module
  is entered again with another body. Beside a script method named `next`
  the execution engine refuses `kept.next()`, and the generator loses
  nothing.
- The pinned session table differs in five rows: four have the new
  wording, and `mod m {}` is no longer among the refused inputs.
- The 24 approved chart files and the poster of ADR 0508 kept their
  bytes.
- The development preflight stopped at the history check on that commit.
  A later run, with the same `src`, `rune`, `jupyter` and `tests` over ADR
  0507, passed.
- The notebooks of ADR 0509 give the stored bytes on both engines through
  a Jupyter client. A notebook that keeps a title, axes and a line of
  `chart.rn` in one cell and draws them in others gives the same picture
  on both.
- Cost of `1 + 1` over the worker's pipes, release build, median of 150:

  | Declared before | legacy | execution |
  |---|---:|---:|
  | nothing | 0.14 ms | 0.03 ms |
  | `chart.rn` (11 KB) | 1.85 ms | 1.86 ms |
  | `chart.rn` and `page.rn` (15 KB) | 2.32 ms | 2.44 ms |

On this record, over the closing commit of ADR 0509:

- All of these ran on nano. The engine's tests pass, 650 / 2,189 / 2,517
  / 2,547, and the root suites, 870 / 798 / 809, with 22 new tests in
  rnx and 2 in the engine. So do the HTTP, plot, Polars and Jupyter
  kernel stages, the 57 contracts, the image, the cross builds, Clippy
  and the naming check.
- The engine's tests, the plot, Polars and Jupyter kernel stages and the
  cross builds ran on the version before the last two repairs. These
  changed `env::command_line`, the layout steps of the final, and the
  form of one function in `src/session.rs`. Everything else ran on the
  reviewed version, and the final ran all of it.
- The gate passes. `42` takes 31,555,892 instructions, 31,545,908 before
  (+0.03%). Entering a program takes 14,500, 14,879 before.
- The test of the plot adapter for a wrong page now runs each form in a
  session of its own. ADR 0509 left this open.
- Both cells of the plot adapter's README, the first being `mod chart;`,
  ran through a Jupyter client on both engines. The plot shows with
  1,280 by 720 pixels, again when its name is entered, and after an
  edit. An edit of `chart.rn` counts from the next `mod chart;`. A
  mistake in the file is reported with its name, line and column, and
  the last good text goes on serving. An absent file is an error.

A review by the other author found five faults before this was closed.
Each has a test now:

1. With `kept` a `Hold` of an earlier input, `kept.v.next()` called the
   method of another type if this input, or a kept function, stored that
   other type in a `Hold`. The answer was wrong and nothing said so. The
   field phase is now off beside a restored script value.
2. A type in a function's body could change under the same path.
3. An empty struct could change its form, since the derived span of a
   struct leaves the closing delimiter out.
4. With `use self::A as X`, a type in a method of `impl X` has the path
   `A::f::$0::L`. Swapping the import, or a re-export in another file,
   gave that path to another type while the block stayed the same. Such
   a block is now accepted only beside the type it names. A type in a
   statement of an input, `let v = { struct L { x } ... }`, had the same
   fault without any module and is refused.
5. A failed input published no declarations, so the next one could give the
   path of its type to another. After
   `mod m { pub struct L { x } } saved.push(m::L { x: 1 }); panic!("stop")`,
   `mod m { pub struct L { y } }` was accepted, and `saved[0] is m::L` was
   true. The old value kept its own fields, so no field was read as
   another, but methods of the new type were called on it. A plain struct
   did the same on ADR 0509.

The review by another model found:

- Spaces counted as a change of a type, so a formatter that ran over
  `chart.rn` made the next `mod chart;` a refusal. That was so for
  a plain struct on ADR 0509 too. The tokens are compared now, with their
  kinds: by text alone, a literal in a template could spell the struct
  that another declaration has.
- The refusal of another declaration in the place of a function with a type
  in it said that the new one has such a type.
- The field phase was off only beside a kept struct or enum. With a kept
  `f = |h| { h.v = m::P { x: 7 } }`, the input
  `let h = m::Hold { v: m::Q { x: 1 } }; f(h); h.v.next()` called the
  `next` of `Q` on the execution engine: -7 in the place of 7.
- The other author then found the other direction, where the first repair
  did nothing: a kept closure or generator reads the field after a later
  input, or a closure from one, has changed it. The phase is off in every
  input of a session now. The first phase refused each of the programs
  that were tried on it.
- This also repairs published behavior: ADR 0509 has both faults without
  any module, in a session with `--engine=execution`. The cause is that
  the proof joins the stores of one program, while kept code runs with
  values of other inputs. Storing: with a kept `f = |h, x| { h.v = x; }`,
  the input `let h = H { v: Ok(1) }; f(h, Some(7));
  h.v.and_then(|x| Ok(x + 1))` gives `Ok(8)`, where the legacy engine
  reports an error. Reading: a generator that holds such an `h` and is
  resumed after a later input stored `Some(7)` gives `Ok(8)` too. The
  price is in Decision 8: an `and_then` on a field was accepted there if
  the proof held, and is refused now.
- The first run of the token comparison refused a formatted file: the kind
  of a number holds its place in the text. It is left out now.
- `tests/project_sources.rs` expected `rnx eval 'mod pkg;'` to be refused
  as a module. It checks now that a session never reads the file of a
  source map, beside a run that does, and that it reads the one beside it.
- A type without a place in a module's method was reported as an error of
  the text, and the same type outside of a module as refused.
- Open, and older than this record: the legacy engine cannot build a
  function with an `impl` block in its body, in a file or a session, and
  says only "Failed to build rune sources". The session goes on, but that
  function cannot be called. The execution engine runs it.

### Departures

- `src/env.rs` is outside of what the plan names. With the new module the
  compiler split the chain of iterator adapters in `env::command_line`
  differently, and the cost of entering a program rose from 14,879 to
  15,219 instructions, where 74 more are allowed. A plain loop with the
  same texts and positions takes 14,500. Measured on nano.
- `src/session/modules.rs` needs a row in `tools/identity/inputs.tsv`, and
  `tools/final/src/export.rs` a step that knows the layout without it,
  since the gate also builds an older version. Until now such a step could
  name only files of the engine.

### The final

FINAL-v1 on the signed 043c646e is the one complete final. It passed all
123 checks in 4,215.8 s (RESULT 54f93ddd). Its gate (RESULT e2268295)
gave the same 32 per-record and 32 cumulative rows as the run on the
signed commit before it. It started with 184.8 GB free by its own record
and ended with 125.9 GB. The lowest was 115.1 GB, read every 5 s; the
start less the peak of the build is 113.1 GB. The user's history file is
unchanged: SHA-256 24fab795.
