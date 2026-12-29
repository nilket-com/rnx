# Implementation plan 0514: Every library method runs on every receiver

Plan: plans/adr/0514_every_library_method_runs_on_every_receiver.md.

## Steps

1. A pilot on the published base, compared with the legacy VM until each
   difference is one that the plan names.
2. The candidate, one unsigned commit on the plan, with the tests in the
   repository. On nano: formatting, Clippy for the engine, rnx and the
   adapters, the naming check, the preflight and the subjects; a build
   of the gate's controller on this exact commit, the exports, the
   counts of Control 7 and the gate; the contracts with nothing beside
   them; Controls 1 to 6; the guard, the final's controls, the core
   examples, the notebook, the Jupyter kernel, the generated projects
   and each other stage of the final.
3. One hand-off for the map and the candidate together, with the command
   and the result of each check. It names what the plan decided, what
   the code decided since, and what was not done.
4. Review and signing. The signed commit has the reviewed tree and
   parent. The subjects, the preflight, the gate in the final's mode,
   the approvals and nano's pinned files are checked on it.
5. One complete final on nano, then Results.

## Results

Outcome: accepted. The complete final of the signed commit passed all
123 checks. Every method of the library runs on every type that a value
can have, but for the names in Decision 8. Of 687,095 programs of
earlier records, none that ran before gives another result.

### Departures

- **Two finals.** The step list has one. The final of the first signed
  commit, ba1635a0, failed after 2,462 s, with 54 of its 123 checks
  recorded. A script of `file-adapter-parity` demanded that a file with
  a missing method on a host value goes to the legacy VM, and the engine
  runs that file now. Behind it was a real difference, the last fault of
  the plan. The checks before the hand-off had not contained that stage.
  They contain every stage of the final now. A repaired candidate went
  through review again, and its final is the one below.
- **Host values: the evidence is narrower than Decision 4.** 44 ways to
  bring a host value to an unproven receiver are a test. Fable wrote 114
  more. 113 are refused, and in the last one the receiver is a text made
  from the value. 12 of the 113 show nothing, because a session refuses
  them with any value: the six with `async` closures, futures as
  arguments, `join`, `select` and streams, and `once`, `repeat`,
  `values`, `let else`, `mem::replace` into a vector and the assignment
  to a tuple. When a session takes futures as values, those six need the
  test.
- **No lowest reading of the disk.** The script that reads the free
  space every 5 s did not run during the second final: it does not write
  over a log, and the log of the first final was still there. The start
  script did not look at its exit. One reading by hand, 66 minutes after
  the start, gave 125.1 GB.

### Plan, map and change

Claude wrote the pilot, the map and the candidates, and ran the checks.
Fable and Gemini reviewed. The candidates:

1. ba46241c. The full run of the checks found that a script method on a
   proven receiver with a wrong count was still refused.
2. 4b37267b, with the tree of 0a0028c8 but for the text of the plan.
   Fable accepted it (seq 60719). Gemini held it (seq 60716), because
   five of six proofs that a method is missing left out the host types.
   The answer is the opposite of what Gemini asked for: such a value
   cannot get there, so the sixth proof was too strict. Random programs
   and new tests found four more faults, below. It was withdrawn.
3. 32b76f45 on plan 55fb4e67. Gemini accepted it (seq 60730) after a
   search of the front end for a missing way, Fable (seq 60734, 60743)
   after the 114 ways had run. It was signed as ba1635a0 on 497fe219,
   and its final failed.
4. 08c37e83 repaired that and four more things. It passed all checks but
   was not handed off: a check of the receiver had made each `next()` 30
   instructions slower and each `any` 60.
5. 82019279 on plan 6dad07e3, without that cost. Gemini accepted it (seq
   60764) and Fable (seq 60767). It was signed as 76dd3b5e on 0a41a047,
   with the same trees.

Without the plan commit the change touches 102 files, with 4,330 lines
added and 5,883 removed. The new source file is `function/library.rs`,
the table of bodies by name and type. The proof of the fill of `resize`
is gone.

Decided or found in the code:

- All proofs that a method is missing share one list of receivers. With
  the Polars adapter `x.map(f)`, `x.get(0)` and `x.sort()` on a
  parameter run now. Of 189 library names the plain, the Polars and the
  Candle build refuse the same five.
- The set of number methods was a `u64`, and there are more than 64 now.
  In a release build two would have shared a bit. It is a `u128`, and a
  constant assertion holds the limit.
- `Ok(1).map(f, 2)` and `Ok(1).and_then()` on a literal were still
  refused.
- The fourth fault of the plan, an `unwrap` that does not end, was found
  by random programs.
- A plain `sum()` on an iterator names the missing method.
- `any` on a function or on a type value had the fifth fault of the plan
  on main too.
- A script method `extend` with a chain and a wrong number of arguments
  was still refused in 32b76f45. Fable and Gemini had accepted that as a
  departure. It is repaired, and 11,592 such calls give the error of the
  legacy VM.

### Controls

On nano, with the engine of the signed commit, against the forced legacy
VM. "The same" leaves out the leading `::`.

- Control 1. 34,010 programs with the receiver in a local and as an
  element, and the same number with a literal receiver, also in code
  that does not run. 194 of each are refused: `split`, `split_str`,
  `of_val`, `keys` and `values`. The others differ in the text of a
  function value only, and in `to_digit(1)`, which ends the process of
  the legacy VM.
- Control 2. The numbers: 21,032 values and 108 errors are the same, and
  256 are `clamp` with bad limits. 15,554 comparisons by name are the
  same. `resize`: 7,391 programs. 1,838 call it by its path and are
  refused, and 228 differ, in the text of a function value or in a
  function used again. A failed `unwrap` or `expect`: 1,897 programs, of
  which 4 differ, below.
- Control 3. Of 1,792 programs with bad arguments for iterators none
  differs. Of 6,156 with functions 24 differ, in the counts of a closure
  that captures. Of 10,125 on options and results 692 differ, in the
  ways that the plan names. 84 with `async` functions are the same.
- Control 4. The test passes. It leaves out methods with type parameters
  and modules that are not installed by default (Fable).
- Control 5. The test takes 190 names from the library, in place of 95.
  8,784 more programs with every number of arguments: 8,181 are the
  same, and 603 are refused, all with `keys`.
- Control 6. Of 687,095 programs the outcome of 648 changes, with native
  code off and on. All 648 were refused before. 2 still are, for another
  reason. 646 run now, and 588 of them give the legacy result. The other
  58 showed another kind of error in that run, which calls `main`
  without an argument. They ran again as files and are the same. This
  control ran on 08c37e83, which differs only in the function that names
  the cost above.
- 7,057 captured programs ran as files: 6,558 are the same, 241 are
  refused, and 258 differ. Each of the 258 gives exactly the result of
  main: 255 use a moved value and 3 call a type.
- New: 19,264 calls on functions, types, generators and futures: 18,816
  are the same and 448 refused, only for the five names of Control 1.
  8,944 files that hold a host value, against the oracle of the demo
  build: 6,060 are the same and 2,884 refused, most of them for a
  closure in such a file.
- Control 7. The table below.
- Control 8. The suites and the final, below. All 56 shared contracts
  passed, and then `wrong_arity` alone.

Random programs, about 41,000 comparisons on the pilots and the signed
engine. On the last engine 14 of 14,995 differ, all in two known ways,
below.

### Cost

| Program | da5ec329 | Candidate | Change |
| --- | --- | --- | --- |
| the program `42` | 31,598,693 | 31,609,157 | +0.033% |
| REPL without a file | 28,836,412 | 28,838,837 | +0.008% |
| REPL, the file of the README | 57,398,201 | 57,402,699 | +0.008% |

The limit for `42` is 0.2%. Instructions for each round of a loop:

| Form | Before | Now |
| --- | --- | --- |
| `any` with a function that captures | 7,491 | 7,664 |
| `any` with one that does not, one call each | 4,010 | 3,971 |
| `next` on an iterator over numbers | 3,728 | 3,731 |
| `iter` through a parameter | 4,422 | 4,425 |
| script `get` through a parameter, native off | 1,636 | 2,279 |
| script method of another name, the same way | 2,165 | 2,165 |
| `resize` with a known fill | 58 | 58 |
| `sin` | refused | 1,638 |
| `eq` by name | refused | 2,332 |

The first and the fifth row are the two exceptions of Control 7. Script
methods with the names `abs`, `powf`, `max`, `clamp`, `is_nan` and `eq`
rise like `get`, by 36% to 42% with native code off. With native code on
none of the seven rises by more than 1%. No other form that ran before
rises by more than 1%.

### Checks, identities and gate

On 82019279, which has the tree of the signed commit. The Rune library
passed 650 tests in its legacy configuration, 2,201 with execution and
serde, 2,559 native, 2,529 optimized and 2,228 with `doc`. The root
suites passed 869, 797 and 808, and the async support 96. Polars passed
330, Candle 115 and Postgres 7. The plot stages, the final's controls,
the guard, the corpus, the core examples, the notebook, `tests/http.rs`,
`cross`, the generated projects and the Jupyter kernel passed. The
frames of the lowering functions passed their check. So did the 49 other
stages of the final, among them the adapters, the demos, the packages
and the production CLI.

The helper's image is byte-identical (7fff618d). The engine is bf91b9ef
and the installed program a8fd5a72.

The gate, on nano, passed all 32 per-record rows against da5ec329 and
all 32 cumulative rows. 22 of the 32 have the same count of instructions
as before. The largest rise is +0.133%, which is 69,274 instructions in
`awfy_permute` with native code off. Every cumulative row is at least
0.81% below its anchor.

### The final

FINAL-v2 on the signed 76dd3b5e is the one complete final of this
commit. It passed all 123 checks in 4,301.1 s (RESULT 01ed0ef2). It
started with 192.1 GB free by its own record and ended with 133.1 GB.
The start less the peak of the build is 119.9 GB. The lowest was not
recorded, see Departures.

The gate of the final (RESULT c103b828) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT 50199661). Before
the start, that commit also passed the subjects, the preflight, the
check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.

### Known and left, the same on main

- A budget that runs out inside `count`, `collect` or `sum` has no
  position (Fable).
- `s.push_str(s)`, and a write while a `match` or a loop holds an
  iterator of the same vector: the legacy VM reports that the value is
  in use, and the engine goes on.
- After a value inside an object was moved, a failed `unwrap` reports
  that. The legacy VM prints the object with a note.
- In the REPL a missing method is named in the words of the engine and
  not in those of rnx.

### Follow-ups, unnumbered

- The next record of library calls: the names of Decision 8 and calls by
  path.
- `select` is not looked at by the front end's check of host values.
  Nothing reaches it today, because a body with host values has no
  `select` (Gemini). The record that changes this has to add it.
- A closure in a file that holds a host value sends the file to the
  legacy VM. The record on files has to remove that.
- Lesson: every stage of the final belongs before the hand-off. The cost
  table needs a row for each path that a repair touches; the one for
  `next` was missing.
