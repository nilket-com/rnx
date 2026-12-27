# Implementation plan 0507: Generators are values of the execution engine

Plan: plans/adr/0507_generators_are_values_of_the_execution_engine.md.

## Steps

1. A pilot on the published base c3f8779d, compared with the sealed
   answers of Control 1 until each difference is one that the plan
   names.
2. The candidate, one unsigned commit on the plan, with the tests in the
   repository. On nano, stopping at the first failure: formatting,
   Clippy, the naming check, the preflight and the subjects; a build of
   the gate's controller on this exact commit, the exports, the counts
   of Decision 10 and the gate; Controls 1 to 7; the guard, the final's
   controls, the core examples, the notebook, the Jupyter kernel and the
   generated projects.
3. One hand-off for the map and the candidate together, with the command
   and the result of each check. It names what the plan decided, what
   the code decided since, and what was not done.
4. Review and signing. The signed commit has the reviewed tree and
   parent. The subjects, the preflight, the gate in the final's mode,
   the approvals and nano's pinned files are checked on it.
5. One complete final on nano, then Results.

## Results

Outcome: accepted. The complete final of the signed commit passed all
115 checks. A generator is a value of the execution engine. It can be
stored, passed, returned, captured, cloned and compared, and a generator
can use another one. The engine runs all 2,535 programs of the survey's
matrix, which it refused before, and none of the 687,095 programs of
earlier records that ran before gives another result.

### Plan, map and change

Both reviewers answered three questions on the design before the plan
(Fable seq 60311, Gemini seq 60313) and accepted it (Gemini seq 60321,
Fable seq 60323). Claude then found two wrong numbers for memory in it:
the programs that gave them had stopped at the default budget. The
corrected plan, fdd254e7, raises that limit from 400 to 600 MB; both
accepted it (Gemini seq 60331, Fable seq 60333). As in 0506, the map and
the candidate had one review together. Claude wrote the pilots, the map
and the candidates, and ran the checks.

Five candidates came before the signed commit:

1. The first, a94cf6b9, passed the preflight. It was replaced for the
   reason text of one table row.
2. The gate refused the second, 0fb9fb2e: `awfy_permute` cost 0.61% more
   with native code off. The type of a boxed iterator now lies beside
   its box, and with that the compiler no longer inlined `Payload::tag`.
   The function is inlined by an attribute now, and the rise is 0.04%.
3. The third, b2e36185, failed two checks. The controls of the engine
   image used a stored generator as their example of a refused program,
   and `Lower::call` had a frame that was 16 bytes larger.
4. The fourth, 7c1c843c, was handed off. Gemini held it (seq 60341) for
   two defects; see "Found by the review".
5. The fifth, d73cdc96, has the repairs. Both accepted it (Fable seq
   60362 and 60370, Gemini seq 60373). It was signed as 107f3dde, with
   the same tree and parent.

The change touches 56 files, with 1,485 lines added and 559 removed.

- `heap/held.rs`: the parts of a generator, and the operations that move
  its locals out of the frame and back.
- `lower/generators.rs`: which generators are proven, and the stop and
  the start of a body.
- `lower/held.rs`: the written functions: the step, `resume`, and the
  function that makes a generator.
- `code/generators.rs`: what is left of the proof that only one
  generator runs at a time. Only streams need it.
- `execute.rs`: `held_call` and `generator_frame`.
- `region/cache.rs`, `region/hook.rs`: native code leaves out the bodies
  of generators and no longer the whole program.

Decided in the code:

- `resume` of a proven generator takes any pattern, and gives its state
  as a value outside a pattern. Before, only `Yielded` and `Complete`
  with a name or `_` inside were accepted, and the plan had not named
  this.
- The refusal that remains names "async streams and a top-level yield"
  in a session and in a settings file, where it said "generators and
  yield".
- The operations of an adapter left `Executor::intrinsic` for
  `held_call`. This is the one item of the gate's inventory that
  changes, declared in `fixed_route_policy.json`.

### Found by the review

Both by Gemini, on candidate 4:

- `clone` of a `GeneratorState` copied the value inside, as the clone of
  an option does. On the legacy VM the copy shares it. So
  `s.clone().0.push(2)` did not show in `s`, and a state that holds a
  range could not be cloned.
- `resume` of a generator that had moved ended with the internal error
  `store: InvalidCode`. So did `peek` of a moved `Peekable`, already in
  0506. Both now say "Cannot write the value: it has been moved".

Neither Claude's frozen sets nor Fable's 4,953 programs had held them:
they cloned a state and printed both, but did not change the value
through the copy, and they used a moved generator with `next` alone. A
new set, `moved`, has 8,854 programs: 26 kinds of iterators, generators
and states, moved in 8 ways and used in 34; and clones of a state with
18 kinds of values. Candidate 4 gave another result than the legacy VM
in 761 of them and another error text in 268, the signed commit in 167
and 192. Each of these 359 is something that the published engine does
with other values too: 132 print the address of a function, 82 run an
endless iterator into the budget, 92 give another text for a value that
has moved, 31 drop a function without captures or print an object that
holds a moved value, and 22 call a method on a function value.

### Departures

- **A session stops earlier than Decision 10 says.** It names 2.3
  million generators and `StoreCapacity`. That holds for one single
  entry. With entries of ordinary size the ceiling of live bytes comes
  first, on both engines (Fable): at 1,040,000 generators here and at
  1,220,000 on the legacy VM. `:reset` frees the session.
- **The check of the loops did not check.** In Step 2 of 0506 and in the
  first two runs of this record, a search read the file that it wrote,
  and reported nothing. The numbers themselves were read by hand each
  time, and all are within the limit. The search is repaired.
- **One control of the final failed once in Step 2.** On the third
  candidate `test_live_cache_and_anonymous_with_high_binding` ran beside
  six builds. It reads how much file cache the system keeps. Alone it
  passed, on the fourth and on the fifth candidate, and it runs first
  and alone now.

The differences of Decision 8 are as planned.

### Controls

On the fifth candidate, unless another commit is named.

- Control 1. Each program runs with native code off and on. The two
  differ only in printed addresses. All of them also ran in a build of
  the signed tree with the engine's internal checks on, after the final,
  with the same counts (SHA256SUMS 8fb9db91):

| Set | Programs | Same | Different | Another text | Refused |
| --- | --- | --- | --- | --- | --- |
| edge cases | 98 | 70 | 1 | 0 | 27 |
| cases of the reviewers | 96 | 70 | 11 | 3 | 12 |
| the matrix | 2,535 | 2,423 | 112 | 0 | 0 |
| proven and stored forms mixed | 224 | 215 | 0 | 0 | 9 |
| clones | 1,584 | 1,584 | 0 | 0 | 0 |
| patterns on the result of `resume` | 1,344 | 1,344 | 0 | 0 | 0 |
| leases | 1,434 | 1,432 | 2 | 0 | 0 |
| moved values and copies of states | 8,854 | 8,495 | 167 | 192 | 0 |

  Every difference in the first seven sets is one that Decision 8 or
  Control 1 names. The legacy VM runs 17 of the refused programs: 15 use
  a stream, one calls `Generator::iter(g)` and one `s.eq(t)`. Of the
  7,267 programs of these seven sets that run here, 6 print a leading
  `::`, all through the two exceptions of Decision 8. Of Fable's own
  sets, 4,144 programs that change what a generator has leased show no
  difference, and 809 that combine generators with the adapters of 0506
  show 84, each one of Decision 8.

- Control 2. 63 of the 120 sessions differ: 60 for a failure in a body,
  3 for the published wording of an error.
- Control 3. A test stops the program at every instruction, by Ctrl-C
  and by its end. Nothing stays in the store.
- Control 4. All 14 programs end with a value here. The legacy VM ends
  two with its limit of 32 nested generators.
- Control 5. The nine frozen sets of 0506 give the published engine's
  output, byte for byte. 21 of their programs had stopped at the default
  budget. With a larger one 12 of them end: 6 the same, and 6 where the
  legacy VM stops at its depth of 64, as 0506 names.
- Control 6. Of 687,095 programs 40 change, all of them refused before.
  Of the 3,663 program files of the repository 2,937 compile to the same
  code, 696 are refused on both sides, and 30 differ, each with a
  `yield`.
- Control 7. The suites, below. All 56 shared contracts passed, and then
  `wrong_arity` alone. `cross` passed with a witness for each of the
  three new type names.
- Control 8. "Departures", above.
- Control 9. The final, below.

### Cost

| Program | c3f8779d | Candidate | Change |
| --- | --- | --- | --- |
| the program `42` | 31,538,562 | 31,545,375 | +0.022% |
| REPL without a file | 28,815,098 | 28,814,278 | -0.003% |
| REPL, the file of the README | 57,374,153 | 57,375,782 | +0.003% |

The worst of the loops of 0506 rises by 0.37%, with a limit of 1%.

Instructions for each element, native code off:

| Form | Legacy VM | Proven, before | Proven, now | Stored |
| --- | --- | --- | --- | --- |
| `for` over a counter | 26,013 | 5,620 | 2,531 | 7,940 |
| `for` over a range | 32,281 | 6,259 | 2,503 | 7,912 |
| `while let` with `next` | 30,479 | 8,732 | 5,627 | 12,490 |
| `resume` | 33,632 | 6,234 | 3,145 | 7,706 |
| `map` and `sum` | 46,949 | none | none | 8,982 |
| `collect` | 17,847 | none | 2,827 | 8,236 |

A stored `for` costs 1.41 times what a proven one cost before, with a
limit of 1.5. Within the default budget each of 12 forms gives 1.5 to 9
times as many elements as on the legacy VM. In a program that holds a
stored generator, a short `for` over a vector pays 307 instructions
more, and a `while let` with `next` 542 for each draw. This is the
question of 0506.

A million stored generators that have been drawn from take 543 MB with a
loop and a counter in the body, with a limit of 600, and 485 MB on the
legacy VM. Each further local that waits takes 16 bytes. With two or
more of them the engine takes less than the legacy VM.

### Checks, identities and gate

On the fifth candidate the Rune library passed 650 tests in its legacy
configuration, 2,186 with execution and serde, 2,544 native, 2,514
optimized and 2,213 with `doc`. The root suites passed 845, 773 and 784,
the async support 94 and the workers support 3. Polars passed 330,
Candle 115 and Postgres 7. The final's controls, the guard, the corpus
(CORPUS ccc00682), the core examples, the notebook, `tests/http.rs`, the
generated projects and the Jupyter kernel passed. No lowering function
has a larger frame than in 0506.

The helper's image is byte-identical (7fff618d). The engine is 458b7b44
and the installed program a4649bae (`checks/exports.json` a64a39bc).

The gate, on nano, passed all 32 per-record rows against c3f8779d and
all 32 cumulative rows (RESULT 2e0f0694). The largest rise of a whole
run is +0.073%, which is 50,015 instructions in the longer run of
`awfy_sieve` with native code off. The per-record part closest to its
limit uses 782 of the 3,485 instructions that it is allowed. On the
whole runs, every cumulative row is at least 0.81% below its anchor.

### The final

FINAL-v1 on the signed 107f3dde is the one complete final. It passed all
115 checks in 4,255.2 s (RESULT 0a6b55ae). It started with 237.5 GB free
by its own record and ended with 182.0 GB. The lowest was 170.8 GB, read
every 5 s; the start less the peak of the build is 169.0 GB. The three
programs are the ones named above.

The gate of the final (RESULT a84839d5) passed all 32 per-record and all
32 cumulative rows. All 64 equal those of the fifth candidate's gate and
of the run by hand on the signed commit in the final's mode (9287e4ef).
Before the start, that commit also passed the subjects, the preflight,
the check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.

### Follow-ups, unnumbered

- One entry in the store for a generator in place of two.
- The question of 0506 only for a value that can be an adapter.
- The legacy VM prints a lease error, or that a value has moved, into an
  object that it prints. The engine ends with the error.
- Texts for values that have moved: "Cannot read" for "Cannot write" in
  `next_back`, `nth_back` and `rev`; the move where the legacy VM names
  the types of `==` or the missing method.
- A method call on a function value prints `store: Type`.
- The functions of a generator by path, and the comparison functions by
  name.
- Lesson: a program that stops at the budget gives no result. Two such
  programs compared as equal, and twice hid what they were meant to
  show. The scripts name them now.
- Lesson: a copy is tested by changing it (Fable), and a set is written
  for each new type as a value: moved, cloned in every wrapper,
  compared. The gate's own programs run on each pilot now, in 20
  seconds.
- The open follow-ups of 0506 stay open.
