# Implementation plan 0511: Futures and streams are values of the execution engine

Plan: plans/adr/0511_futures_and_streams_are_values.md.

## Steps

1. A pilot on the published base, compared with the sealed answers of
   Control 1 until each difference is one that the plan names.
2. The candidate, one unsigned commit on the plan, with the tests in the
   repository. On nano: formatting, Clippy for the engine, rnx and the
   adapters, the naming check, the preflight and the subjects; a build
   of the gate's controller on this exact commit, the exports, the
   counts of Decision 16 and the gate; the contracts with nothing beside
   them; Controls 1 to 8; the guard, the final's controls, the core
   examples, the notebook, the Jupyter kernel and the generated
   projects.
3. One hand-off for the map and the candidate together, with the command
   and the result of each check. It names what the plan decided, what
   the code decided since, and what was not done.
4. Review and signing. The signed commit has the reviewed tree and
   parent. The subjects, the preflight, the gate in the final's mode,
   the approvals and nano's pinned files are checked on it.
5. One complete final on nano, then Results.

## Results

Outcome: accepted. The complete final of the signed commit passed all
123 checks. Futures and streams are values of the execution engine. They
can be stored, passed, returned, captured, joined and selected, and each
one that waits has a stack of its own. Of 687,095 programs of earlier
records, none that ran before gives another result.

### Plan, map and change

Both reviewers answered six questions on the design (Fable seq 60426,
Gemini seq 60429). After reading the executor Claude changed the form of
a future: a call before it starts, a stack while it waits. Fable named
three holes in it (seq 60452): who owns the stack of a stream, a wait
below Rust code, and native code. The first two are Decisions 9 and 11.
For the third, a native region cannot hold a wait. The plan, the map and
the candidate had one review together.

Claude wrote the pilots, the map and the candidates, and ran the checks.
The candidates:

1. Two trial pairs, dcb5bba8 and 98016a67. The first lacked the layout
   step for the new files in the export of the final, and the declared
   changes of the gate's inventory.
2. 07c523a4 on ADR 0509. Random programs had found that a failure in a
   step of the library at the bottom of a stack had no source position.
   It has the repair. Both accepted it (Gemini seq 60593, Fable seq
   60607).
3. 1929b23c, the same change on ADR 0510. The rebase changed five files
   and no source of the engine. Both accepted it (Gemini seq 60627,
   Fable seq 60630).
4. ceb3d854, with the same tree. Its plan commit also adds this
   document. Both accepted it (Gemini seq 60638, Fable seq 60641). It
   was signed as 853f86f9, with the same tree. "Departures" has the
   reason.

Without the plan commit the change touches 76 files, with 3,487 lines
added and 1,340 removed.

- `execute/waits.rs`: which stack runs next, and the one place that
  blocks.
- `heap/waits.rs`: the lists, and the moves of a stack between the store
  and the executor.
- `heap/streams.rs`: a stream and the step that it has started.
- `lower/held.rs`: the written functions that wait.
- `code/ready_select.rs` is gone, and with it the proofs of Decision 12.
- `src/time.rs`, `src/http.rs`: the five host functions that wait start
  a future.
- `tests/futures.rs`: Control 3.

Decided in the code:

- A future that has moved can still be read for its type. So every
  operation other than `.await` words its error by the type, as the
  legacy VM does. This is on the slow path only.
- `async {1}` was the example of a refused program in the tests of rnx,
  the image control and the census. It is
  `std::collections::HashMap::new()` now.
- Five items of the gate's inventory change and are declared in
  `fixed_route_policy.json`: `Executor`, `return_failure`, `intrinsic`,
  `invoke_args` and `host_call`. The map counted four.

### Departures

- **The pair was signed twice.** The first pair had this document in its
  second commit only. The subject check wants it in the plan commit, but
  on an unsigned pair it stops at the missing signature, before that
  rule. The signed pair was refused at once. It was never pushed, and no
  gate or final ran on it. A script now runs all other subject rules on
  an unsigned pair.
- **The base of Decision 16.** It gives the counts of `42` on ADR 0509.
  The table below has those on ADR 0510.
- **Controls after the final.** Controls 1, 2 and 4 to 7 had passed on
  07c523a4 or on an earlier build. They were repeated on the signed
  commit after the final, on nano, with the results below.

### Controls

On the signed commit. The installed program and the engine of the checks
are byte for byte those that the final built.

- Control 1. Of 1,939 frozen programs (SHA256SUMS d1702217) 1,861 give
  the legacy answer, 16 give it but for an address, 33 are refused and
  29 differ. The counts are the same with native code off and on, and in
  a build with the internal checks, off and on; but for addresses so is
  every output. The 29: a waiting `next()` that was dropped (6), a clone
  of a stream while a step waits (4), the text of the budget (2),
  `<empty>` (1), and the two differences of closures (16). Each is in
  Decision 13. Of the 33 refused programs the legacy VM ends 31 with an
  error too.
- Control 2. With 28 other busy processes the counts are the same. One
  program printed in another order: one of the 6 above, which waits for
  two real timers. Decision 6 leaves that order open.
- Control 3. Two tests of the library: 14 bodies are stopped at every
  instruction, by cancelling and by their end, and each allocation fails
  once. Nothing stays in the store.
- Control 4. Seven programs, native code off and on. Each ends at once
  with exit code 130, and no side effect of a cancelled wait comes.
- Control 5. The table below. No program takes longer than on the legacy
  VM. The most memory is 172 MB, where the legacy VM takes 177.
- Control 6. 296 programs for 37 ways. Eleven of the ways do not exist
  in the library. All 111 programs with an `.await` or a `select`
  outside of an `async` body give the same compile error on both. No
  form with a future is refused where the plain one runs.
- Control 7. Of 687,095 programs 6 change, with native code off and on
  and in the comparison of compiled code. All 6 were refused before. Of
  the 3,678 program files of the repository 2,946 compile to the same
  code, 710 are refused on both sides, and 22 differ, each with `async`.
- Control 8. The suites, below. All 56 shared contracts passed, and then
  `wrong_arity` alone. `cross` passed with samples of a future and of a
  stream.
- Control 9. "Departures", above.
- Control 10. The final, below.

Random programs: about 57,000 with both engines while the record was
written, and 6,000 new ones on the signed commit. Of these the legacy VM
gives 75 a second result of its own, so they are not compared, and 387
are refused with the same error on both. 16 first differed. 11 have an
outcome in common when each side runs 25 times, so only the order of
timers differs. The other 5 are items of Decision 13: 2 the dropped
`next()`, 3 the operands after two waiting lists.

Seconds of a whole run, native code on, on nano:

| Program | Legacy VM | Engine |
| --- | --- | --- |
| 1,000 chains of 1,000 calls in a `join` | 2.62 | 0.16 |
| 100,000 futures in a vector, each with a wait | 15.43 | 0.31 |
| a chain of 100,000 calls | 0.34 | 0.05 |
| a `join` in a `join`, 100,000 deep | stops | 0.31 |
| a `select` in a `select`, 20,000 deep | stops | 0.10 |
| 100,000 rounds of a `select` with a named future | 0.62 | 0.21 |
| 200,000 steps of a stored stream | 1.05 | 0.42 |
| 200,000 steps of a stream in a local | 1.03 | 0.09 |
| a loop with two `time::sleep(0)`, 3,000 rounds | 3.31 | 3.14 |

The last row answers a note of Fable: such a round takes about 1 ms on
both, which is one step of the timer.

### Cost

| Program | 40f885d7 | Candidate | Change |
| --- | --- | --- | --- |
| the program `42` | 31,555,892 | 31,598,693 | +0.136% |
| REPL without a file | 28,851,631 | 28,836,412 | -0.053% |
| REPL, the file of the README | 57,444,751 | 57,398,201 | -0.081% |

The limit for `42` is 0.2%. Instructions for each element or round, the
same with native code off and on:

| Form | Before | Now |
| --- | --- | --- |
| a loop in an `async` function | 347 | 347 |
| a vector in an `async` function | 871 | 871 |
| `f(x).await` in a loop | 869 | 869 |
| a future in a local, awaited once | 875 | 875 |
| a step of a stream in a local | 5,953 | 6,042 |
| an `async` block | refused | 748 |
| a future through a call | refused | 9,116 |
| a future in a `join` | refused | 13,299 |
| a step of a stream through a call | refused | 32,470 |

The stream in a local rises by 1.5%, with a limit of 2%.

### Checks, identities and gate

On 1929b23c, which has the tree of the signed commit. The Rune library
passed 650 tests in its legacy configuration, 2,191 with execution and
serde, 2,549 native, 2,519 optimized and 2,218 with `doc`. The root
suites passed 868, 796 and 807, the async support 96 and the workers
support 3. Two root tests are gone with the proof that they tested.
Polars passed 330, Candle 115 and Postgres 7. The plot stages, the
final's controls, the guard, the corpus, the core examples, the
notebook, `tests/http.rs`, the generated projects and the Jupyter kernel
passed. No lowering function has a larger frame than in ADR 0507.

The helper's image is byte-identical (7fff618d). The engine is 48f4d0bf
and the installed program 07e612d8.

The gate, on nano, passed all 32 per-record rows against 40f885d7 and
all 32 cumulative rows (RESULT e0a09b81). The largest rise of a whole
run is +0.090%, which is 71,093 instructions in the shorter run of `fib`
with native code on. The per-record part closest to its limit is the
setup of the same program, 71,689 of the 238,735 instructions that it is
allowed. On the whole runs, every cumulative row is at least 0.81% below
its anchor.

### The final

FINAL-v1 on the signed 853f86f9 is the one complete final. It passed all
123 checks in 4,200.4 s (RESULT 570fb999). It started with 187.2 GB free
by its own record and ended with 128.2 GB. The lowest was 116.9 GB, read
every 5 s; the start less the peak of the build is 115.1 GB.

The gate of the final (RESULT 5d033c69) passed all 32 per-record and all
32 cumulative rows. All 64 equal those of the gate on 1929b23c and of
the run by hand on the signed commit in the final's mode (b8cbf876).
Before the start, that commit also passed the subjects, the preflight,
the check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.

### Follow-ups, unnumbered

- Futures and streams as values in a session and in the settings file.
  They are refused there at compile time, as before.
- A pattern `Some(x)` or `None` compares in general and allocates; one
  for a result does not. The same way for an option would make each step
  of a `while let` cheaper.
- A tree argument of a host function is copied whole before the function
  can refuse it, about 108 bytes for each element (Fable).
- The timing of async programs on optiplex.
- Lesson: a check that stops at the first failure hides the next one. An
  expected failure needs a run of the rest without it.
- The open follow-ups of ADR 0507 stay open.
