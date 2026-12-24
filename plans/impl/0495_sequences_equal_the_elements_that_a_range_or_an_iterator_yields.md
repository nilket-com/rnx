# Implementation plan 0495: Sequences equal the elements that a range or an iterator yields

Plan: plans/adr/0495_sequences_equal_the_elements_that_a_range_or_an_iterator_yields.md.

## Steps

1. Map on the published base f0f51d8e, read-only except for a pilot in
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
     the cause of each, then the loops, the growth and the startup count
     of Decision 6, then the gate;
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

Outcome: accepted. A vector or a non-empty tuple can be compared by `==`
and `!=` with a range or an iterator on the right on the execution
engine, alone and inside other values, and gives the legacy VM's result
except where the map pins another. All 3,264 rows of the matrix with
such an operand now have the legacy VM's result. The other 655,018 rows
keep their pinned observation, 139,086 of them a refusal. Comparisons
that worked before cost the same or up to 0.9% less, and startup costs
656 instructions more. One complete final passed all 115 checks.

### Plan, map and change

Both reviewers accepted the plan's second version, 0a8704c5 (Gemini seq
58956, Codex seq 58959). Both held the first, 69ab4f60.

The map (Step 1) has the ID 0eee26ba, the SHA-256 of its `SHA256SUMS`.
Claude (seq 58969) and Gemini (seq 58979) accepted it.

The change, signed as ce22bb31 (tree 8d05ec3b), touches the map's three
files, with 1,076 lines added and 16 removed:
- `execution/heap/comparison.rs` gets a second walk that draws from the
  right operand and keeps handles and positions instead of views of the
  store. Two tests are new.
- `execution/heap/packed_array/sum_if.rs` calls the read-only walk by
  its new name.
- `execution/tests/diagnostics.rs` gets one test, against the legacy VM,
  with native code off and on.

How it departs from the map: the map had one walk for both kinds of
operand. Now the read-only walk stays as it was and runs first. Only if
an `==` or `!=` fails there with one of two errors, a missing
`INTO_ITER` or the read of a moved value, does the second walk compare
again from the root. Every other error is returned as it is. The first
walk writes nothing, so nothing is drawn twice.

Two candidates stopped in Step 2, and both reviewers accepted each
correction before it was made:
- 44a629b8, with the one walk of the map, used 38.17% more instructions
  in the vector loop and 24.77% more in the range loop. The limit is 1%.
  The two walks replaced it (Claude seq 58994, Gemini seq 59000).
- 2ac0209b had the two walks, but its cold path brought a second
  compiled copy of `arithmetic::compare` that the map did not list. The
  final candidate, da5955e2, forms the boolean itself (Gemini seq 59011,
  Claude seq 59018).

### What still differs

The map pins three groups where the engine does not follow the legacy
VM's debug build:
- Five programs with sequences 63 deep, where the innermost comparison
  ends without a pair of elements. The legacy VM reports the depth limit
  and the engine gives the result, as it does for ordinary ranges.
- One error text, for an element that is being written: "the value"
  where the legacy VM says "the receiver".
- The end of an open range. All 48 programs whose draw stands at the
  last value give "Numerical overflow".

Claude found one more defect, which 0494 has too and which needs no
comparison. If an iterator belongs to a cycle, as after
`i = [inner, 9].iter()` and `inner.push(i)`, the program runs to its end
with the right output, and then `rnx` reports `store: AccessConflict`
and exits with 1. The legacy VM exits with 0. One of the 623 focused
programs is such a program. The probe of Control 2 compares values and
not the exit of the process, so it did not show this. The defect gets a
record of its own.

### Controls

On the unsigned candidate da5955e2, whose tree is the signed one.
- Control 1. The map, above.
- Control 2. Differential, in both native requests: all 658,282 rows of
  the matrix, 623 focused programs, 48 draws at the end of an open range
  and 90 replies of sessions on the three front ends. All of it passed a
  second time in a scratch build that forces every `==` and `!=` that
  reaches `Store::compare` through the second walk, with the same
  results. The short paths for scalars and strings come before it and
  are not forced. In a separate sample Claude ran 2,375 programs as
  files, each with native code off or on, and compared output and exit
  status with the stock legacy binary: the 623 focused ones, 252 probes
  and 1,500 random ones. All 1,500 random ones agree. Eight others
  differ: seven in the three ways that the map pins, one of them a probe
  at the end of an open range, and one in the exit above.
- Control 3. Compiled code. All 4,162 eligible digests match.
- Control 4. All 56 shared contracts of `rune-suite` passed, and then
  `wrong_arity` alone, with 11,032 rows in total.
- Control 5. Scope. The changed files are the map's three. The core
  examples keep their engine, stdout and exit. The corpus passed all 118
  programs in each mode (CORPUS 1cf550da). The defined dynamic symbols
  are equal.
- Control 6. Exclusions hold, and `ci/hygiene.py` passes on both
  revisions.
- Control 7. The final, below.

### Cost

Startup, a file whose `main` returns 42: 31,597,006 Ir on f0f51d8e and
31,597,662 on the candidate, against a limit of 31,660,200
(`startup/RESULT.json` e10ee51f).

The loops, in instructions per iteration with native code off, against a
limit of 1% more each (`loop-deltas.tsv` f03af20a):

| Loop | f0f51d8e | da5955e2 |
| --- | ---: | ---: |
| `==` and `<=`, `i64` | 591 | 591 |
| `==` and `<=`, String | 1,051 | 1,051 |
| `==` and `<=`, vector of 100 integers | 92,514 | 91,738 |
| `==` and `<=`, `a..b` | 4,109 | 4,087 |
| `==`, vector and vector | 46,347 | 45,953 |
| `==`, vector and tuple | 46,347 | 45,953 |
| `==`, vector and `0..100` | 46,946 | 46,550 |

Growth from 1,000 to 2,000 and from 2,000 to 4,000 elements, in
instructions, against a limit of 2.2 for the ratio
(`growth/instructions.json` fbebb53b):

| Right operand | First step | Second step | Ratio |
| --- | ---: | ---: | ---: |
| Iterator of a vector | 741,031 | 1,482,030 | 2.00 |
| `0..=n-1` | 725,031 | 1,450,030 | 2.00 |
| Split string | 1,857,000 | 3,714,000 | 2.00 |

The comparison with a split string has one extra live entry at its peak,
at each of the three lengths (`peak/results.tsv` b999bc0e).

Of the bodies that the comparison of compiled code tracks, only
`execute::binary` changed, from 948 to 940 bytes, with 200 instead of
104 bytes of stack for the call of the cold path. The read-only walk
reserves 96 bytes less. Both stack headroom tests and the frame bounds
pass with their limits unchanged.

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,119
with execution and serde, 2,477 native and 2,447 optimized: three more
than before in each of the last three. The root suites passed 835 tests
with default features, 763 without them and 774 with the built-in
modules only; 11, 8 and 8 are ignored. The async suite passed 94, the
Polars suite 330 (2 ignored), the final's controls 449 (4 ignored) and
the guard's tests 15. All counts equal the map's. The final's controls
failed once because the shell set `CARGO_TARGET_DIR`, and passed with
the default. The compile sweep covered 42 recipes and the three touched
files.

All four identities change: the engine c52ca40b to b99e9a41, the helper
a07a2103 to 3e2b4526, the runner ee48bb32 to 3719e77f and the worker
afe14e56 to 19bcc9ed (`checks/exports.json` 242d7bc7). The helper's
image is byte-identical (7fff618d).

The gate, on nano, passed all 32 per-record rows against f0f51d8e and
all 32 cumulative rows (RESULT b052a23b). Every difference in W is zero,
and so is every difference in T outside dispatch. Dispatch costs 11
instructions more in T, all in the dynamic loader and libc. A first
attempt used a controller built for another checkout and stopped before
it measured anything.

### Final

Gemini (seq 59070) and Claude (seq 59076) accepted the hand-off (seal
1976b032). The signed ce22bb31 has the plan 0a8704c5 as its parent and
the plan's message for it.

One complete final on nano, FINAL-v1 on the signed ce22bb31, started
with 237.6 GB free and passed all 115 checks in 3,926.8 s (RESULT
bdf69c60). Its export coverage (b436fbbe) and its three programs are
byte-identical to those of Codex's export. Its `candidate-EXPORT.json`
(00b580c6) differs from Codex's (0c0a8d23) only in provenance: the
commit, the archive and the proof. Its fixed-route gate (RESULT
71861b68) passed all 32 per-record and all 32 cumulative rows, with its
anchor capture 3871a447 from cache, and every value of both tables
equals the candidate's gate (b052a23b).

### Follow-ups, unnumbered

- Next, one record each: `.cmp()` with elements of different types; the
  type of an iterator as a value; the exit of a program whose iterator
  belongs to a cycle. From then on the harness compares the exit of the
  process too.
- Then the constructors and conversions of byte strings, constants and
  sessions, the binary round trip and the other steps to the removal of
  the legacy VM.
- The error texts that 0494 lists and the open follow-ups of 0493 stay
  open.
