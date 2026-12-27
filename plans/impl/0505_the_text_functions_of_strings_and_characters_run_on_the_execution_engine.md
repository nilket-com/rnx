# Implementation plan 0505: The text functions of strings and characters run on the execution engine

Plan: plans/adr/0505_the_text_functions_of_strings_and_characters_run_on_the_execution_engine.md.

## Steps

1. Map on the published base 155e9c99, read-only except for a pilot in
   scratch, with everything Control 1 asks for. Both reviewers accept it
   before the candidate. The map and its hash stay in scratch.
2. The candidate, one unsigned commit on the plan, with the tests in the
   repository. On nano, stopping at the first failure: formatting,
   Clippy, the naming check, the preflight and the subjects; a build of
   the gate's controller on this exact commit, the exports, the counts
   of Decision 8 and the gate; Controls 2 to 5; the guard, the final's
   controls, the core examples, the notebook, the Jupyter kernel and the
   generated projects.
3. Hand-off with the command and the result of each check, the
   differences from the map, and what was not done.
4. Review and signing. The signed commit has the reviewed tree and
   parent. The subjects, the preflight, the gate in the final's mode,
   the approvals and nano's pinned files are checked on it.
5. One complete final on nano, then Results.

## Results

Outcome: accepted. The eight text functions of strings, the eight
functions of `char`, `contains` of strings and of the six ranges,
`i64::parse`, `u64::parse` and `f64::parse` run on the execution engine:
as a method on any receiver, by their path and as a value. Three faults
of the published program are repaired. The complete final of the third
candidate passed all 115 checks; that of the second failed on a test.

### Plan, map and change

Both reviewers accepted the plan, 62e2e0e4, in its first version (Gemini
seq 60107, Fable seq 60110).

Claude wrote the map (Step 1), its pilots and the candidates, and ran
the checks. Both reviewers held the first map, 38245a03:

- Fable (seq 60117): a `ParseCharError` returned from `main` prints its
  type without the leading `::`. The user ruled that this is right; see
  "Departures".
- Gemini (seq 60120): `split_once` took the function that it was given,
  so a second use of a host function failed. It now borrows the function
  with a read lease, as the legacy VM does.

Both accepted the second map, 8f42a89a, with its five points to decide
by name (Gemini seq 60135, Fable seq 60137). The frozen results of the
legacy VM are sealed by `SHA256SUMS` 7af87387 and 79337d07, and the map
by bdf5cbf0.

**There are three candidates.** The first is the commit of the accepted
pilot, 1fb90296. Two of its checks failed:

- `rune/tools/xtask/manifests/miri.json` had the old SHA-256 of
  `heap/admission.rs`. The map says that one edited file has its hash
  recorded. The repair for Gemini's finding edited a second one after
  that search, and Claude did not search again. The second candidate,
  30dd588f, corrects these four lines and differs in nothing else.
- `cancellation_ends_pending_sleep_in_run_eval_and_session` in
  `tests/time.rs` got no first line from its child within 5 s. The same
  binary then passed 140 times. The disk had its heaviest writing of
  that hour, and all work stood still for it in 1.9% of those ten
  minutes. That fits a stall and does not prove one. On the second
  candidate the test passed in all three root sets.

Both accepted the second candidate (Fable seq 60159, Gemini seq 60161).
It was signed as 64b07f66, and its final failed; see "The failed final".
The third, e85a9b49, differs from it in `tests/repl.rs` only. Both
accepted it (Fable seq 60171, Gemini seq 60173). It was signed as
c5f6a5bd, with the same tree and parent.

The change touches 54 files, with 1,915 lines added, 717 of them the new
tests, and 552 removed.

- `function/text.rs`, `function/number.rs`, `compile/context.rs`: the
  certificates of the functions. A program is refused if another type of
  the engine has a function of the same name, now also for the four
  error types of a parse.
- `heap/text_methods.rs`, `heap/number_methods.rs`,
  `heap/parse_number.rs`: the functions.
- `lower/sorting.rs`, `heap/text_pipeline.rs`, `heap/boxed_iterator.rs`:
  `split_once` with a function. The compiler writes the loop, and the
  function has a lease of its own, `Kind::Hold`, that no script can
  reach.
- `lower/text_methods.rs`, `lower/parse_number.rs`,
  `lower/host_callables.rs`: the forms. The proof that a receiver of
  `contains` is no range is deleted.
- `tests/fixtures/settings_files.json`: 137 settings files that were
  refused have the legacy VM's result, taken from the sealed captures of
  ADR 0504. `cross`, the contract tables and `shadow.json` have the new
  functions.

### Departures

- **`parse::<i64>` and `parse::<f64>` take every receiver too.**
  Decision 1 names only `parse::<char>`. The three share one place in
  the compiler, and a proof of the receiver was all that set two of them
  apart.
- **Type names without the leading `::`.** The legacy VM prints
  `<::std::char::ParseCharError>`, and the engine prints
  `<std::char::ParseCharError>`, by a ruling of the user.
  `ParseIntError` still has the prefix, so the two differ in one
  program, until a record takes it out everywhere. That record waits
  until the legacy VM is retired. The comparisons of this record ignore
  the prefix on both sides.
- **A function that captures nothing, used in `split_once` after
  `drop(f)`,** gives a result, where the legacy VM gave an error. On the
  engine such a `drop` does nothing, and the published program does the
  same for a call, `map` and `sort_by`. 88 of the 1,052 programs written
  for this question show it.
- **`tests/repl.rs` changes,** which the plan does not name. "The failed
  final" has the reason.
- **The probe of `cross` for `to_digit` uses the radix 10,** since 1
  ends the legacy VM's own process. The frozen programs have 0 and 1.

The two differences of Decision 5 are as planned. `split_once` stops at
the first error of its function, and `to_digit(0)` and `to_digit(1)` are
ordinary errors.

### Faults repaired

All three were in the published program.

- A text method on a function or a type value, `f.trim()`, ended with an
  internal error, `store: Type`.
- A method of an option, a result or a number on `ParseIntError`,
  `ParseFloatError` or `FromUtf8Error` ended with an internal error,
  `execute: InvalidCode`.
- The certificate of the text methods did not look whether these error
  types have a method of the name.

### Controls

On the first candidate, unless another commit is named. The three differ
in no product source.

- Control 1. The map, above.
- Control 2. Each program runs in both native requests and is compared
  by exit, output and error text with its position:

| Set | Programs | Different |
| --- | --- | --- |
| frozen before the pilot | 19,895 | 136, all `to_digit(0)` or `to_digit(1)` |
| names of a script's types, bounds of ranges, receivers of `parse`, chains | 3,345 | 0 |
| `split` by its path in chains, loops and variables | 5,120 | 0 |
| an error type returned from `main` | 456 | 0 |
| `split_once` with a function | 1,052 | 88, above |

- Control 3. In the census of ADR 0504, 94 settings files that were
  refused run, each with the legacy result, and nothing else changes. Of
  the 687,095 programs of earlier records, 120 change in each native
  request, all from a refusal to a result, and each names a function of
  this record.
- Control 4. All 56 shared contracts passed, and then `wrong_arity`
  alone. `cross` passed.
- Control 5. The suites, below. The library with the `doc` feature
  passed 2,202 tests on the first candidate's commit.
- Control 6. "Departures", above.
- Control 7. The final, below.

### Cost

| Program | 155e9c99 | Candidate | Change |
| --- | --- | --- | --- |
| the program `42` | 31,483,484 | 31,506,478 | +0.0730% |
| REPL without a file | 28,807,673 | 28,827,338 | +0.0683% |
| REPL, the file of the README | 57,360,778 | 57,399,931 | +0.0683% |
| loop, `trim` | 2,817 | 2,737 | -2.8% |
| loop, `contains` | 2,853 | 2,781 | -2.5% |
| loop, `split(",")` | 15,734 | 15,688 | -0.3% |
| loop, `parse::<f64>`, the largest rise | 3,227 | 3,251 | +0.74% |

Decision 8 allows 0.2% for `42` and 1% for a loop. A loop's number is
the instructions of one step, native off. The plan did not name the
loops of the neighbors, `parse`, a number's method and `char::to_i64`.
An early pilot, within every limit of the plan, cost a number's method
10.2%, and only these loops showed it.

From 2 to 4 MiB each function grows 2.00 times as much as from 1 to 2
MiB, for characters of 1 to 4 bytes. The limit is 2.2. A text of only
sigmas, reported without a limit as Decision 8 says, costs
`to_lowercase` 46.8 and then 46.7 million instructions for each further
64 KiB, against about 520 million on the legacy VM.

### Checks, identities and gate

On the first candidate the Rune library passed 650 tests in its legacy
configuration, 2,175 with execution and serde, 2,533 native and 2,503
optimized. Polars passed 330 (2 ignored), Candle 114 (8 ignored) and
Postgres 6, each with its routing test. The guard passed 15. The corpus
(CORPUS 5d57da2c), the core examples, the notebook and the frames of the
lowering functions passed.

On the second candidate the root suites passed 845, 773 and 784, with
11, 8 and 8 ignored. The async support passed 94, the workers support 3,
and the final's controls 457 (4 ignored). The Miri manifests,
`tests/http.rs`, the generated projects and the Jupyter kernel passed.

All four identities change: the engine d281653c to 887cb654, the helper
40d3c1f1 to e0989282, the runner 5bcbbda2 to 0bb312e3 and the worker
7553a074 to 2793db61 (`checks/exports.json` 77dfad67). The helper's
image is byte-identical (7fff618d). The engine is 482066be and the
installed program 2b112c2c.

The gate, on nano, passed all 32 per-record rows against 155e9c99 and
all 32 cumulative rows (RESULT 3a451619). The largest rise of this
record is +0.073%, in `awfy_permute`, against an allowance of 0.5%. It
is in one phase of the run; no whole run rises by more than 0.053%. On
the whole runs, every cumulative row is at least 0.85% below its anchor.

### The failed final

FINAL-v1 on 64b07f66 failed after 2,810 s (RESULT 284fb63f):
`gate_5_a_waited_child_is_canceled_and_the_next_input_runs` in
`tests/repl.rs` sent Ctrl-C and got no "interrupted" within 10 s. 61
checks had passed, 52 had not started, and one was cancelled.

The test typed a line, slept 300 ms and sent Ctrl-C. After Enter, a
session first saves the line in the history file, and only then clears
the interrupt flag and starts the input. A Ctrl-C during the save is
lost. With the save blocked for 0.5 s, 0 of 10 were seen, on the
published program and on the signed one, and 10 of 10 without the block.
That the disk held up the save in the final is inferred from the disk's
pressure at that time, and was not seen.

Three tests now wait until their input runs, in place of a fixed sleep.
No time limit is raised. With rnx running in slices of 12 ms, the old
ones failed 4 of 24 times with the message of the final, and the
corrected ones never. From Enter to the running child both programs take
2 to 3 ms, so this record does not slow a session down.

### The final

One complete final on nano, FINAL-v2 on the signed c5f6a5bd, passed all
115 checks in 4,010.3 s (RESULT 68ed4ab9). It started with 194.8 GB free
by its own record and ended with 139.3 GB. Its build directory held at
most 68.8 GB, so about 126 GB were free at the lowest; that is
calculated, not read. The three programs are the ones named above.

The gate (RESULT 2fe2b5f8) passed all 32 per-record and all 32
cumulative rows, and all 64 equal those of the first candidate's gate
and of the run by hand on the signed commit in the final's mode
(3de184a3). Before the start, that commit also passed the subjects, the
preflight, the check of the approvals and the comparison of nano's
pinned files.

The user's history file is unchanged by both finals: SHA-256 24fab795,
last written on the day before them.

### Follow-ups, unnumbered

- Next: stored iterators that run script code. `split` and `split_str`
  with a delimiter that is not proven, and the two as values, wait for
  it.
- `drop` of a function that captures nothing should end its use, for
  every caller.
- Work that grows with the length of a text should be charged by that
  length (Fable).
- In a session on the engine, the trace of an error inside the function
  of `split_once` has the line "at unavailable source". `sort_by` has it
  on the published program too (Fable).
- `{:x}`, `{:X}` and `{:b}`, `chars().rev()` and the comparison
  functions by name stay refused.
- A Ctrl-C during the save of the history is lost, on the published
  program too. The interrupt flag should be cleared before the save
  (`src/repl.rs`), not after it. It belongs with the follow-up of ADR
  0502 that this save has no bound on its wait.
- Lesson: a test that sends an interrupt waits for a sign that its input
  runs.
- Lesson: search the recorded hashes of edited files again after every
  repair, not only for the first map.
- Lesson: name and measure the loops of the neighbors of a change in the
  plan.
- The open follow-ups of 0504 stay open, except its first.
