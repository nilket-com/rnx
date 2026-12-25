# Implementation plan 0502: Vectors and byte strings are extended on the execution engine

Plan: plans/adr/0502_vectors_and_byte_strings_are_extended_on_the_execution_engine.md.

## Steps

1. The map is the accepted one, 8b245e8e, on cd648f60. The product files
   of the published base are the same.
2. The change, one unsigned commit on the plan: the files of the
   accepted candidate afe914d2 without the refresh of the gate, which
   ADR 0501 published. The path and the baseline of the declaration for
   `enrich_error` and the list in `ci/data_consumers.json` name this
   record. On nano, stopping at the first failure:
   - the comparison of every blob with the accepted candidate, Control
     7;
   - formatting, the naming check, the preflight, the recorded hashes,
     hygiene and `ci/commit_subjects.py --development`;
   - a build of the gate's controller on this exact commit, the exact
     exports and their comparison, then the gate, whose rows equal the
     accepted candidate's.
   The other checks of the accepted candidate count for this one as long
   as Control 7 holds: the differential, the digests of compiled code,
   the tests of the engine, the contexts, the limits and the sessions,
   the frames, the allocations, the 56 shared contracts, the library in
   every configuration, `cross`, the adapters and the corpus.
3. Hand-off with the command and result of every check, those that were
   carried over marked as such.
4. Review and signing. The signed commit is checked to have the reviewed
   tree and parent. Then the gate in the final's mode and
   `rnx-final approvals` on it.
5. One complete final on nano, then Results.

## Results

Outcome: accepted. `x.extend(y)` runs on the execution engine for every
receiver, and so does `Vec::extend`, with each argument that a `for`
loop on the engine takes. They give the legacy VM's results and errors,
but for the differences listed below. The record had two complete finals
on two commits. The first failed in a test that waited for the disk, and
the second, on a commit that changes four test files, passed all 115
checks.

### Plan, map and change

The work was done under the number 0501. Gemini held that plan's first
version, 42ef7bfb (seq 59767), and Fable accepted it with six points for
the map (seq 59770). Both accepted the second, a027a5fc (Fable seq
59777, Gemini seq 59780).

Claude wrote the map (Step 1) and its pilot, 1c8bf3af. The map is named
by the SHA-256 of its `SHA256SUMS`, 8b245e8e, and the captures by
theirs, eb12f23b. Gemini accepted it (seq 59811), and Fable with
corrections to the list of what stays different (seq 59814).

Claude also wrote the candidates and ran the checks. The first,
68d6f961, failed one suite, `cross`. The suite calls every host function
with one value of each type name and compares the engine with the legacy
VM. This record gives seven iterators a type name, `Map`, `Filter`,
`FilterMap`, `FlatMap`, `Enumerate`, `Chain` and `Rev`, and the suite
had no value for them. Control 1 asks the map for every table that would
change, and the map did not list this one. A first correction, 34231607,
stopped at a panic of the legacy VM, see below. The third candidate,
afe914d2, adds the seven values and gives `extend` with an endless
argument the small budget that `collect` has there: 10 lines in two
files that only this suite compiles. Its three programs are
byte-identical to those of the first. Both reviewers accepted it (Gemini
seq 59827, Fable seq 59830).

Its signed commit, 38334ca7, failed its final in the gate's own code,
which looked for the origin of the new approval in the wrong record. ADR
0501 is the repair, with the gate's refresh for nano's updated C
library. `extend` was not part of the failure.

This record is the same change on 0501. Both accepted its plan, ce5ea64e
(Gemini seq 59909, Fable seq 59911), and then the second version,
6bad5f13 (Fable seq 59919, Gemini seq 59921). The first said in Control
7 that nine files of 0501's repair were unchanged, and they are not.

The candidate a02bfad7 was accepted (Gemini seq 59929, Fable seq 59932)
and signed as 4c413ea0. Its final failed, see "The first final". The
second candidate, 58b534b8, adds seven lines to four test files, on the
same plan. A supplement to the map (`SHA256SUMS` 3e135c02,
`SUPPLEMENT.md` 7c6501d6) adds these files to the change surface. Both
accepted the supplement, the candidate and a final on it (Gemini seq
59947, Fable seq 59950).

The change, signed as 5819d4f9, touches 44 files, 40 of them Rust, with
1,351 lines added and 96 removed.

- `execution/heap/`: the hold on the vector, which `sort_by` now shares,
  the append while it is held, and the body for byte strings.
- `execution/lower/` and `execution/frontend.rs`: the dispatch at run
  time, the path form, and the chains in place, which are drawn by the
  code of the `for` loop.
- `execution/execute.rs` and `execution/detail.rs`: the errors of a held
  vector and the seven type names.
- `execution/code.rs`, `execution/code/`, `function/` and
  `compile/context.rs`: the checks of compiled code and the evidence for
  the two pairs of a method and a type.
- `RNX_HISTORY` in `tests/async_execution.rs`, `tests/commands.rs`,
  `tests/fs.rs` and `tests/http.rs`.
- The tests, their data, the list of the embedding inventory, 10 hashes
  of the Miri manifest, and the declaration of `enrich_error` for the
  gate.

### Behavior that changes

- An endless range of characters as the argument, such as
  `v.extend('a'..)`, made the program panic ("overflow in
  `Step::forward`"), since the legacy VM ran it: the range ends before
  the budget does. It is the error "Numerical overflow" at the call now,
  as in a `for` loop and in `collect` on the engine.
- Texts of programs without `extend`. Of 194 programs in which a
  comparison of `sort_by` uses the vector that is sorted, or a moved
  value is iterated, 153 get another text. 152 of them now equal the
  legacy VM in exit, output and error. The other one, `[1] == [v]` with
  a held `v`, differed before and still does.

### What stays different from the legacy VM

| Kind | Legacy VM | Engine |
| --- | --- | --- |
| a pattern on a held vector | Cannot read the value | Cannot read the receiver |
| an index by a range on a held vector | Cannot read the receiver | Cannot read the value |
| a comparison with a held vector inside a tuple, a vector or an object | Cannot apply `==` | Cannot read the receiver |
| `collect` of a `chain` whose second iterator was moved | Cannot read the value | Cannot write the value |
| an endless range of characters as the argument | panics | Numerical overflow |

The first four are differences of the published engine too, in programs
without `extend`. A program that names `extend` and has one of the first
three ran on the legacy VM until now, and gets the engine's text from
this record on.

Of the 1,802 captured programs 139 are still refused, as in the map:
stored chains, an `extend` of a script or of a host, and iterators that
the engine refuses without `extend` too. So `c = s.chars().skip(1)` runs
in a `for` loop, and `v.extend(c)` is refused.

`Bytes.extend` costs one unit of the budget at any length, as
`extend_str` does. Decision 7 says "charged by the length of the
argument". That holds for the bytes that count against the store's
limit, and not for the budget. This bends the plan, and both reviewers
accepted it with the map.

### Controls

Two candidates were measured. Everything that this section, the next one
and the counts of tests name was measured under the number 0501, on
68d6f961 or afe914d2, and is carried over by Control 7. What was run
again on this record's own candidate, a02bfad7, is under "Checks,
identities and gate". The tool that ran the suites on afe914d2 was built
without 0501's repair, which touches the origin of approvals, one hook
of the controller and one field of a receipt, and no stage.
- Control 1. The map, above, with the omission named there.
- Control 2. Differential, in both native requests. The 1,802 captured
  programs have no difference. Of the 685,293 programs of 0493 to 0500,
  11 change, all from a refusal to a result, each names `extend`, and
  all 11 equal the legacy VM. The 27 expressions of `rnx eval` have no
  difference. Of 534 results in sessions, 300 equal the legacy VM that
  did not before, and 204 still do. 24 differ in the session's own words
  for a missing method, and 6 are the refusal of a byte literal, all as
  before.
- Control 3. Compiled code. Of 3,341 inherited calls, 1,847 host
  descriptions and 84 supplements, 61 calls go from a refusal to
  compiled code, one error moves by the one instruction before it, and
  three absence lists and five digests change. Each of these names
  `extend`.
- Control 4. All 56 shared contracts of `rune-suite` passed, and then
  `wrong_arity` alone, with 11,084 rows in total. No row changed.
- Control 5. Scope. The product files are the map's. The core examples
  keep their engine, stdout and exit. The corpus passed all 118 programs
  in each mode (CORPUS b6444fca). The defined dynamic symbols are equal.
- Control 6. Exclusions hold, and `ci/hygiene.py` passes on both
  revisions, run again on a02bfad7.
- Control 7. Carried over, with one departure that both reviewers
  accepted: the four test files above change. Every other file outside
  `tools/`, `ci/` and `plans/` is the same blob as in afe914d2. In
  `tools/` and `ci/` this record changes the policy and
  `ci/data_consumers.json`, and what else differs there from afe914d2 is
  0501's repair, in nine files. The three programs are byte-identical:
  9cac3578, 7fff618d and 4b47c954.
- Control 8. The finals, below. The plan says "the record's only final".
  There were two, each the only one of its commit, as in 0480 and 0492.

`cross` compares 31,330 programs, 57 kinds of value at each position of
the arguments of 1,887 host functions, with nothing unexpected. 0500 had
50 kinds and 31,227 programs.

18 library tests pass under Miri: the 10 whose hash changes, six of
`mutation_tests` and two of `shared_method_tests`.
`an_interrupted_extend_gives_the_vector_back`, which stops the call at
every unit of every limit, takes too long there and passes in the
library suites.

### Cost

Startup, a file whose `main` returns 42: 31,489,036 Ir on cd648f60,
whose program is the one of 647d06ed, and 31,498,584 on the candidate,
9,548 more (+0.030%). The limit is 0.2%.

The eleven loops of 0493 have a limit of 1% and the four of 0498 one of
2%, each of these four in both native requests. 0498's are equal. Of
0493's, `time` takes 14,032.722 where it took 14,037.222 (-0.032%), and
`push` of a byte string 518.855 where it took 516.855 (+0.387%). On
41bc5b5c, before 0500, it took 515.857, so the two records together add
0.58%. The other nine are equal.

An element costs less than in the loop `for x in y { v.push(x) }`, in Ir
at 40,000 elements:

| Extended by | `extend` | The loop | Growth |
| --- | --- | --- | --- |
| a vector | 554.9 | 649.7 | 2.00 |
| a range | 434.9 | 529.8 | 2.00 |
| `map` in place | 1,150.7 | 1,245.2 | 2.00 |
| a byte string by a byte string | 19.2 | | 2.00 |

The growth is that from the second to the third size over that from the
first to the second, and the limit is 2.2. Under the default budget the
largest arguments are 1,999,997 elements of a range, 999,998 of a vector
and 999,999 through `map`, and none is below the legacy VM's.

No scored body changes, in the engine or in the installed program. The
stack headroom tests and the frame bounds pass with their limits
unchanged, and the allocation table equals 0500's.

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,156
with execution and serde, 2,514 native and 2,484 optimized. The root
suites passed 842, 770 and 781, with 11, 8 and 8 ignored. The async
support passed 94, and Polars 330 (2 ignored). The notebook, measurement
cases, frames and allocation checks passed. The compile sweep covered 42
recipes and every touched Rust file.

Run again on a02bfad7, on nano: the comparison of all blobs, the final's
controls (457, with 4 ignored), the guard (15), formatting, naming, the
preflight, the subjects, hygiene, the exports and the gate. The controls
are among them because 0501's code and this record's policy had not run
together.

Run on 58b534b8, on nano: the subjects, naming, the preflight, hygiene
on both revisions, formatting, the Clippy stage, and the exports, which
are byte-identical to those of a02bfad7. The root package's 249 test
programs in five configurations passed. So did four of the five checks
that the first final had not started. The fifth,
`rune-contracts-exclusive`, is `wrong_arity`, which stands by Control 7.

All four identities change: the engine f93226ab to f18945e6, the helper
a4146d44 to 953447b4, the runner 06a64f4e to 0887eefa and the worker
e7d4b78f to ac8987ee (`checks/exports.json` 674d3264). The helper's
image is byte-identical (7fff618d).

The gate, on nano, passed all 32 per-record rows against 647d06ed and
all 32 cumulative rows (RESULT d9fe9308). All 64 rows equal those of the
accepted candidate's gate, 4d86f819. Seven per-record rows are not zero,
all totals with native code on: `fib`, `loops`, `numeric_calls`,
`awfy_sieve`, `awfy_permute`, `vec_iter_i64` and `vec_iter_bool`. Each
takes 16 more at both sizes. All of it is in `memcmp` of the C library
during the setup of native code, which takes another path when an
address moves, as 0453 found. `enrich_error`, one of the 40 items of the
gate's inventory, changes by a declared transition.

These steps were repeated, none for a fault in the product:
- `cross` and the final of 38334ca7, as told above.
- The digests and the dependency check still expected 0500's values.
- The final's controls on a02bfad7 stopped at one test that reads
  `CARGO_TARGET_DIR`, which the script had set.

### The first final

FINAL-v1 on the signed 4c413ea0 failed after 3,596.7 s (RESULT
9742c267). Of the 110 checks that it recorded, 109 passed.
`async-test-support` failed in one of its 67 tests,
`declaring_an_async_function_does_not_make_the_input_that_declares_it_async`:
the session needed 4.532 s from SIGINT to its exit, and the limit is 4
s. That commit got no second final.

What the final's own samples show (STORAGE 48f16215): the stage waited
1.695 s and 2.405 s for the disk in the two samples of 5 s around the
failure, and about 2 ms in each for a processor. The disk wrote 1,466
MiB in those 10 s. They do not show which file the stage waited for.

What the reproduction shows: the test started the session without
`RNX_HISTORY`, so the session saved its history to the state directory
of the user between two inputs, within the time that the test measures.
Under a disk load made for it, that save waited for up to 33 s, and the
three tests that measure this time failed in 7 of 234 runs. With
`RNX_HISTORY=/dev/null` none of 912 failed under the same load. On an
idle disk 647d06ed and 4c413ea0 take the same time, 0.303 to 0.304 s, of
which 0.3 s is a pause in the test. So `extend` has no part in it.

The four files are those of the root package whose tests started a
session that saves to the user's history. Other tests set the variable
already. No limit and no assertion changed.

### The second final

One complete final on nano, FINAL-v2 on the signed 5819d4f9, passed all
115 checks in 4,017.5 s (RESULT f82bfccd). It includes
`async-test-support` and the five checks that the first final had not
started. It started with 178.6 GB free by its own record and ended with
123.1 GB. The three programs are the ones of Control 7.

The gate (RESULT 51ebf593) passed all 32 per-record and all 32
cumulative rows, and all 64 equal those of the run by hand on the same
commit in the final's mode (a0642a2b). Before the start, that commit
also passed the subjects, the preflight, the check of the approvals and
the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795
before and after, last written before the start.

### Follow-ups, unnumbered

- Next: `capacity`. Then the settings file, row 9 of the retirement.
- `sort_by` stops when its first comparison fails, and the legacy VM
  goes on comparing. The error is the same, and what the later
  comparisons do is lost. The published engine has this too.
- The texts of the first four kinds in the table above.
- Map lesson: a record that adds a type name or a host function runs
  `cross` on the pilot.
- `Bytes::extend(b, c)` and the other path forms on a byte string, byte
  strings in constants and sessions, and the binary round trip.
- `tests/http.rs` runs in no stage of a final, since only
  `async_execution` is built with `test-support` in the root package.
  Its 11 tests pass by hand.
- A session saves its history after each input and before it runs it,
  with nothing to bound the wait. On a disk that stands still, the
  session stands still too.
- The open follow-ups of 0493, 0498, 0499 and 0500 stay open.
