# Implementation plan 0494: Every range compares with the six operators on the execution engine

Plan: plans/adr/0494_every_range_compares_with_the_six_operators_on_the_execution_engine.md.

## Steps

1. Map on the published base 19883cf7, read-only except for a pilot in
   scratch, with everything Control 1 asks for. Both reviewers accept it
   before any edit. The map and its hash stay in scratch.
2. The change, one unsigned commit on the plan, with the gate's
   declarations if an item of its inventory changed. The comparison of
   all 40 items runs first. A mistake in an added test's fixture is
   corrected without a stop if the product, the map and every assertion
   stay as strong, and the hand-off lists it. On nano, stopping at the
   first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight, the recorded hashes and
     `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each, then the loops and the startup count of Decision
     5, then the gate;
   - the differential, the compiled-code digests, the engine tests, the
     session tests with the notebook's, both stack headroom tests, the
     frame bounds and the allocation comparison;
   - all 56 shared contracts of `rune-suite`, and then `wrong_arity`
     alone with nothing beside it;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, the root suites, the final's controls, the
     engine image's controls, the adapters, `cross` and the measurement
     cases;
   - a compile-only sweep of every configuration the final builds for a
     touched package, with dependency info, that covers every touched
     Rust file.
3. On the exact unsigned candidate, on nano: Controls 3 to 6, the
   identities and the corpus, and the gate and the startup count again
   if the exports differ from those of Step 2. Commands and output
   hashes are kept for the Results. No log is overwritten: each step
   writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each gate difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. `a..=b`, `a..`, `..b`, `..=b` and `..` can stand on
the left of `==`, `!=`, `<`, `<=`, `>` and `>=` on the execution engine,
alone and inside other values, and give the legacy VM's result except
where they meet a defect of Decision 3. All 15,435 rows of the matrix
that differed because of such a range now have the legacy VM's result.
They are 15,215 distinct programs. The other 642,847 rows keep their
pinned observation, 139,086 of them a refusal. Startup and the four
loops cost exactly as many instructions as before. One complete final
passed all 115 checks.

### Plan, map and change

Both reviewers accepted the plan's third version, 24887928 (Codex seq
58820, Gemini seq 58821). Codex held the second, 2a6f210e: the walk now
reaches bounds that meet another known defect, and the plan had to name
those cases and their results.

The map (Step 1) has the ID 68eccfd3, the SHA-256 of its `SHA256SUMS`.
Claude (seq 58829) and Gemini (seq 58835) accepted it. The candidate
does not depart from it.

The change, signed as 8aa7b71f (tree acede86b), touches two files, with
124 lines added and one removed:
- `execution/heap/comparison.rs` loses the guard `if method` on the arm
  for the five ranges. This is the only line of the product that
  changed.
- `execution/tests/diagnostics.rs` gains two tests. They force the
  engine with native code off and on, and compare each result, error
  text and position with the legacy VM's. One case, a right operand that
  is moved and also of another type, pins both texts.

Between the candidate 8f89f8f4 and the signature nothing changed. No
check stopped, and no fixture was corrected.

### What still differs

The groups of Decision 3 are unchanged. In the first matrix they are
3,517 rows: 3,264 sequences compared with a range or an iterator on the
right, 245 error texts of an index and eight texts of a closure. In 118
focused cases one of the five ranges meets such a defect: 88 in a bound
and 30 as the right operand. Each gives what `a..b` gives with the same
operands, and both results are pinned.

The three groups that change an outcome have three causes, so each gets
a record of its own, below.

### Controls

On the unsigned candidate 8f89f8f4, whose tree is the signed one.
- Control 1. The map, above.
- Control 2. Differential, in both native requests: all 658,282 rows of
  the matrix, of which 139,086 are refused before they run, and 3,614
  focused cases. The replay evens out addresses in debug texts and, in
  the changed rows, how the result's type spells its namespace. Of the
  focused cases 3,138 take the legacy VM's result, 103 keep the base's,
  255 keep their refusal and 118 have the pinned result. All 720 replies
  of the sessions on the three front ends agree. In a separate sample of
  300 rows with a legacy result, run as files with native code off,
  Claude compared output and exit status: the candidate matches the
  stock legacy binary in all 300 and the published build in 15.
- Control 3. Compiled code. All 4,162 eligible digests match, with no
  program left out.
- Control 4. All 56 shared contracts of `rune-suite` passed, and then
  `wrong_arity` alone, with 11,032 rows in total.
- Control 5. Scope. The changed files are the map's two. The core
  examples keep their engine, stdout and exit. The corpus passed all 118
  programs in each mode (CORPUS 2e1609d4). The defined dynamic symbols
  are equal.
- Control 6. Exclusions hold, and `ci/hygiene.py` passes on both
  revisions.
- Control 7. The final, below.

### Cost

Startup, a file whose `main` returns 42: 31,597,006 Ir on 19883cf7 and
on the candidate, against a limit of 31,660,200 (`startup/RESULT.json`
e590fd9c).

The loops, in instructions per iteration, one `==` and one `<=`, with
native code off, against a limit of 1% each (`loops/counts.json`
55b334d6):

| Operands | 19883cf7 | 8f89f8f4 |
| --- | ---: | ---: |
| `i64` | 591 | 591 |
| String | 1,051 | 1,051 |
| Vector of 100 integers | 92,514 | 92,514 |
| `a..b` | 4,109 | 4,109 |

None of the bodies that the comparison of compiled code tracks changed,
in the engine or in the installed `rnx`. The stack frames and the
allocations of the scored compilations equal the base's.

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,116
with execution and serde, 2,474 native and 2,444 optimized: two more
than before in each of the last three. The root suites passed 835 tests
with default features, 763 without them and 774 with the built-in
modules only; 11, 8 and 8 are ignored. The async suite passed 94, the
Polars suite 330 (2 ignored), the final's controls 449 (4 ignored) and
the guard's tests 15. All counts equal the map's. The compile sweep
covered 42 recipes and verified both touched Rust files in the
configurations that compile them.

All four identities change (`checks/exports.json` 5c962602): the engine
154f4291 to c52ca40b, the helper f68b61d4 to a07a2103, the runner
b0977230 to ee48bb32 and the worker 006106c8 to afe14e56. The helper's
image is byte-identical (7fff618d).

The gate, on nano, passed all 32 per-record rows against 19883cf7 and
all 32 cumulative rows (RESULT 2d96371c). Every per-record difference is
zero, in W and in T, for setup, execution and dispatch.

### Final

Gemini (seq 58876) and Claude (seq 58889) accepted the hand-off (seal
4ad659fd). The signed 8aa7b71f has the plan 24887928 as its parent and
the plan's message for it.

One complete final on nano, FINAL-v1 on the signed 8aa7b71f, started
with 176.3 GB free and passed all 115 checks in 3,974.4 s (RESULT
a4ebc61d). Its export coverage (4eeb914d) and its three programs are
byte-identical to those of Codex's export. Its `candidate-EXPORT.json`
(22add274) differs from Codex's (5a33db4b) only in provenance: the
commit, the archive and the proof. Its fixed-route gate (RESULT
c48beb75) passed all 32 per-record and all 32 cumulative rows, with its
anchor capture 3871a447 from cache, and every value of both tables
equals the candidate's gate (2d96371c).

### Follow-ups, unnumbered

- Next, one record each: a vector or a tuple compared by `==` or `!=`
  with a range or an iterator on the right; `.cmp()` with elements of
  different types; the type of an iterator as a value.
- Then the constructors and conversions of byte strings, constants and
  sessions, the binary round trip and the other steps to the removal of
  the legacy VM.
- The error texts of Decision 3 and the open follow-ups of 0493 stay
  open.
