# Implementation plan 0496: cmp orders the elements of a value by the CMP protocol

Plan: plans/adr/0496_cmp_orders_the_elements_of_a_value_by_the_cmp_protocol.md.

## Steps

1. Map on the published base f17a3559, read-only except for a pilot in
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
     7, then the gate;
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

Outcome: accepted. `.cmp()` on `()`, a tuple, a vector, an `Option`, a
`Result` or a range compares every pair of values inside by the `CMP`
protocol, as the legacy VM does, and checks its receiver and argument in
the legacy VM's order. All 5,152 programs of the surveys now have the
legacy VM's result: 38 gave an order and are now the error, and 5,114
have its error text. Startup costs 28 instructions more. One complete
final passed all 115 checks.

### Plan, map and change

Both reviewers accepted the plan's second version, 05bfb5c1 (Gemini seq
59153, Codex seq 59156). Both held the first, 656ea0a7, for the same two
reasons: `()` against a tuple has a direction, and the engine checked
the receiver and the argument in the wrong order.

The map (Step 1) has the ID dcc20863, the SHA-256 of its `SHA256SUMS`.
Gemini (seq 59168) and Claude (seq 59174) accepted it. Claude's
acceptance had three conditions: to try a single read of two strings, to
leave out changes of format only, and to delete what nothing calls.

The change, signed as 67342ffa (tree 775b714c), touches four files, with
195 lines added and 74 removed:
- `execution/heap/comparison.rs`: `.cmp()` takes the walk that
  `Vec::sort` has. A second constant parameter gives it its depth limit
  of 65 and its own rule for the receiver and the argument. Two strings
  are read once and compared at once. What the walk of `<` had only for
  `.cmp()` is gone.
- `execution/heap/method_cmp.rs` loses the reads before the walk and the
  mapping of operator names after it.
- `execution/heap/parse_number.rs` loses `ParseError::names_type`, which
  nothing calls any more. The map did not list this file. Both reviewers
  approved it before the edit (Claude seq 59185, Gemini seq 59190).
- `execution/tests/diagnostics.rs` gets one test, against the legacy VM,
  with native code off and on.

Step 2 changed the new test twice and the product never. The naming
check refused the test's first name. In 252533d7 the test then failed,
because it rendered the legacy VM's error without "argument 1". The
final candidate, 2a48d706, renders the whole error. Its exports are
byte-identical to those of 252533d7, which the gate, the loops and the
differential had measured.

### What still differs

- Two values of types that a script declares are both read before their
  types are compared, on both engines. So with a moved `B(1)` in `z`,
  `[A(1)].cmp(z)` reports the move. Decision 2 gives the order of the
  checks for the library's types only, and the map pins this case.
- `[Type::of_val(i)].cmp([Type::of_val(i)])` with an iterator `i` is an
  internal error on the engine and `Equal` on the legacy VM. It belongs
  to the record on the type of an iterator.

### Controls

On the unsigned candidate 2a48d706, whose tree is the signed one, or on
252533d7 with the same exports.
- Control 1. The map, above.
- Control 2. Differential, in both native requests: all 658,282 rows of
  the matrix and the 21,756 programs of the named and focused sets. Of
  the programs, 5,229 change to the legacy VM's result: the 5,152 of the
  surveys and 77 new ones, of which eight gave an order. The others keep
  the base's result. 9,146 of these are refusals, and nine have no
  result that the probe can compare. The 204 replies of sessions on the
  three front ends and the 56 programs run as processes, once with
  native code off and once with it on, with their exit, pass. In a
  separate sample Claude ran 3,000 new random programs as files, each
  with native code off or on, and compared output and exit status with
  the stock legacy binary. 2,999 agree, against 2,251 on f17a3559, and
  the last differs in the known text of a closure.
- Control 3. Compiled code. All 4,162 eligible digests match.
- Control 4. All 56 shared contracts of `rune-suite` passed, and then
  `wrong_arity` alone, with 11,032 rows in total.
- Control 5. Scope. The changed files are the map's three and the
  approved fourth. The core examples keep their engine, stdout and exit.
  The corpus passed all 118 programs in each mode (CORPUS 06f6f6fb). The
  defined dynamic symbols are equal.
- Control 6. Exclusions hold, and `ci/hygiene.py` passes on both
  revisions.
- Control 7. The final, below.

### Cost

Startup, a file whose `main` returns 42: 31,597,662 Ir on f17a3559 and
31,597,690 on the candidate, against a limit of 31,660,857.

The loops, in instructions per iteration with native code off, against a
limit of 10% more for the two of `.cmp()` and 1% for the others
(`counts/COMPARISON.json` ffcc4b06):

| Loop | f17a3559 | 252533d7 |
| --- | ---: | ---: |
| `==` and `<=`, `i64` | 591 | 591 |
| `==` and `<=`, String | 1,051 | 1,051 |
| `==` and `<=`, vector of 100 integers | 91,738 | 87,113 |
| `==` and `<=`, `a..b` | 4,087 | 3,975 |
| `==`, vector and vector | 45,953 | 43,644 |
| `==`, vector and tuple | 45,953 | 43,644 |
| `==`, vector and `0..100` | 46,550 | 44,241 |
| `.cmp()`, vectors of 100 integers | 46,803 | 39,881 |
| `.cmp()`, vectors of 100 strings | 55,803 | 56,681 |
| `sort` of 100 tuples | 4,349,933 | 4,384,594 |

In the map's pilot the strings cost 61,381, 9.996% more than the base.
With the single read it is 1.6%. The sort ran 1,000 and 3,000 iterations
on both sides, because 30,000 exceeded the time limit of the capture.

Of the bodies that the comparison of compiled code tracks, only
`execute::binary` changed, from 940 to 937 bytes: it no longer loads an
argument that is now constant. Both stack headroom tests and the frame
bounds pass with their limits unchanged.

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,120
with execution and serde, 2,478 native and 2,448 optimized: one more
than before in each of the last three. The root suites passed 835 tests
with default features, 763 without them and 774 with the built-in
modules only; 11, 8 and 8 are ignored. The async suite passed 94, the
Polars suite 330 (2 ignored), the final's controls 449 (4 ignored) and
the guard's tests 15. All counts equal the map's. The compile sweep
covered 42 recipes and the four touched files.

All four identities change: the engine b99e9a41 to a0e9fd32, the helper
3e2b4526 to 808aaa12, the runner 3719e77f to 26a69f76 and the worker
19bcc9ed to 92aed4ea (`checks/exports.json` 8331acd4). The helper's
image is byte-identical (7fff618d).

The gate, on nano, passed all 32 per-record rows against f17a3559 and
all 32 cumulative rows (RESULT 444e2ddd). In the per-record rows every
difference in W is zero, and so is every difference in T outside
dispatch. Dispatch costs one instruction more in T, in the `mempcpy` of
the dynamic loader. As in 0495, a first attempt used a controller built
for another checkout and stopped before it measured anything. From the
next record on the controller is built on the candidate first.

### Final

Gemini (seq 59232) and Claude (seq 59224) accepted the hand-off (seal
6ced7a47). The signed 67342ffa has the plan 05bfb5c1 as its parent and
the plan's message for it.

One complete final on nano, FINAL-v1 on the signed 67342ffa, started
with 188.0 GB free and passed all 115 checks in 4,038.4 s (RESULT
675d4a1e). Its export coverage (65474ae4) and its three programs are
byte-identical to those of Codex's export of 2a48d706. Its
`candidate-EXPORT.json` (70a13f74) differs from Codex's (2fca1f26) only
in provenance: the commit, the archive and the proof. Its fixed-route
gate (RESULT 418a746c) passed all 32 per-record and all 32 cumulative
rows, with its anchor capture 3871a447 from cache, and every value of
both tables equals the candidate's gate (444e2ddd).

### Follow-ups, unnumbered

- Next, one record each: the exit of a program whose iterator belongs to
  a cycle; the type of an iterator as a value.
- Then the constructors and conversions of byte strings, constants and
  sessions, the binary round trip and the other steps to the removal of
  the legacy VM.
- The error texts that 0494 lists and the open follow-ups of 0493 stay
  open.
