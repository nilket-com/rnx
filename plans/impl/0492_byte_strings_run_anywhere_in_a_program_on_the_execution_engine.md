# Implementation plan 0492: Byte strings run anywhere in a program on the execution engine

Plan: plans/adr/0492_byte_strings_run_anywhere_in_a_program_on_the_execution_engine.md.

## Steps

1. Map on the published base 52fcceb6, read-only except for a pilot in
   scratch, with everything Control 1 asks for. Both reviewers accept it
   before any edit. The map and its hash stay in scratch.
2. The change, one unsigned commit on the plan, with the gate's
   declarations if an item of its inventory changed. The comparison of
   all 40 items runs first. The order of the work inside the commit is:
   the evidence and the check of values that cross, the general literal,
   pattern and known receiver, then the deletions. Admission is not
   enabled in any build that is tested before the first part is
   complete. A mistake in an added test's fixture is corrected without a
   stop if the product, the map and every assertion stay as strong, and
   the hand-off lists it. On nano, stopping at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight, the recorded hashes and
     `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each, and then the small loops of Decision 11;
   - the differential, the compiled-code digests, the engine tests, the
     context tests, the tests of the host functions with their effects,
     both stack headroom tests, the frame bounds and the allocation
     comparison;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, the root suites, the final's controls, the
     engine image's controls, the adapters, `cross` and the measurement
     cases;
   - a compile-only sweep of every configuration the final builds for a
     touched package, with dependency info, that covers every touched
     Rust file.
3. On the exact unsigned candidate, on nano: Controls 3 to 6, the
   identities, the gate, the startup measurement of Decision 11 and the
   corpus. Commands and output hashes are kept for the Results. No log
   is overwritten: each step writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each gate difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. A program may use byte strings anywhere on the
execution engine, in every compile without a session envelope. Of the
9,433 programs of the map, 1,494 move from the legacy VM to the engine,
in both native requests, each with the legacy VM's result, output and
error. None leaves it. The compile-time proofs of 0474 to 0488 are
deleted. Starting `rnx` costs 0.17% more instructions, against a limit
of 0.2%. The first complete final failed on two stale entries in test
data. After their correction a second one, on a new commit, passed all
115 checks.

### Plan, map and change

The plan went through four versions. Both reviewers accepted the third,
ebd3135f (Gemini seq 57737, Codex seq 57740), and the fourth, 51bb1aac
(Gemini seq 57797, Codex seq 57800), which added the check of the outer
value of `rnx eval`.

The map (Step 1) has the ID 44100e74, the SHA-256 of its `SHA256SUMS`.
An addendum, d76546a2, froze the tables for `rnx eval` and
configuration, and a supplement, bda5b3d1, the outer values (Claude seq
57808, Gemini seq 57812).

The change, signed as 7c003fd4 (tree 62cdc07c), touches 69 files, with
3,209 lines added and 10,082 removed. Files with "test" in their path
account for 1,521 and 6,336 of these:
- `function/methods.rs`, `compile/context.rs` and `module/module.rs`
  make and compare the evidence: which provider answers each byte
  operation. Programs and runtimes carry it.
- `execute.rs`, `heap/view.rs` and `heap/literal_bytes.rs` check it
  before a program runs, and search the arguments only on a store that
  has held a byte string.
- `lower.rs`, `lower/patterns.rs` and the new `lower/string_builder.rs`
  compile a byte literal, a byte pattern and the known receivers of
  Decision 6.
- `heap/indexing.rs` corrects the errors for moved keys and moved
  receivers.
- `src/runner/execution.rs`, `src/format/execution.rs`,
  `src/program.rs`, `src/config.rs`, `src/host.rs` and
  `src/session/one_shot.rs` show byte strings through the one renderer.
  `src/config.rs` and `src/host.rs` also gain tests.
- `frontend/byte_returns.rs` (1,403 lines), `lower/literal_bytes.rs`
  (1,216 lines), five private instructions, the sealed file observer and
  0491's `rnx_host_fixture` are gone.
- `tools/final/src/export.rs` accepts older commits with the two deleted
  files, and only those. `tools/column/fixed_route_policy.json` declares
  `invoke_checked` and `fixed_intrinsic`.

### Results that change

Two kinds of errors on the engine now equal the legacy VM's, as Decision
8 plans: indexing with a moved string reports the moved key first, and
indexing a moved vector or string with a string key reports the moved
value instead of the key's type. The map's `D8.tsv` lists the programs.

`rnx eval` of a value that is not a valid pair with an object now fails,
as on the legacy VM. Five programs that printed 2 and exited 0 now exit
1:
- `return (1,2);`
- `return (b"ab".len(),2);`
- `return (#{},2,1);`
- `return [1,2];`
- `let x=#{}; let y=x; drop(y); return (x,2);`

One known difference stays: `json::stringify` of a moved function
without captures names another type than the legacy VM. It predates this
record.

### Stops and corrections

No limit was changed. Each stop kept its own directory and seal.

| Candidate | Evidence | Cause | Correction |
| --- | --- | --- | --- |
| c77db51f | e583c2de | A missing error conversion, and a helper left without callers | Both fixed before the first export |
| Step 2b | 0aac88c2 | The export tool refused 52fcceb6, which still has the two deleted files | A strict rule for older layouts, 8df4df6e |
| 9faf217e | 0e135fb9 | 60 scored symbols changed that the map did not name | All 60 named in three classes, 6e365e2e |
| 9faf217e | a4b827e3 | The map predicted the wrong engine for 12 programs with `reserve` | The 12 rows and one test, 9e366ed8 |
| Step 2d | 311128b7 | A test fixture without the default modules; also a scan of all expressions for each closure | The fixture's context; the scan removed |
| 25a11ce7 | 283b1520 | Old expectations in tests; the evidence reserved memory for 36 unused entries | Expectations updated; memory reserved only for entries expected present |
| d2463e5b | 80824b65 | 2,000 closures cost 3.45% more to compile, against 3% | Byte literals are searched once per item, 80c9c832 |
| d2463e5b | 66d71ab7 | The predicted number of root tests was one too low in each configuration | The prediction; the tests passed |
| 01d3f6df | 1ebf53e6 | The allocation and frame comparisons expected exact equality | Replaced by exact expected differences, below |
| 01d3f6df | ab77b7bc | A list write cost one instruction more | Two attempts failed (f0838f53, stop b4d6256c; an uncommitted pilot, 33d033fb); the third reuses the list's length, 9c0e0397 |
| ac124f6a | Gate 12a9cfd9 | Passed the measurements | Eleven test rows added: ebe3d5af |
| ebe3d5af | FINAL-v1 | Two stale entries in test data | c9d5d3cc, signed as 7c003fd4 |

Two of these were Claude's mistakes: the ruling that placed the search
for byte literals in the walk of each closure, and the first correction
of the list write, which compiled to the same instructions.

Departures from the plan, each agreed by all three:
- Control 6 excludes `adapters/` and `engine/image/`. Two test files
  there changed: `adapters/polars/tests/column.rs`, whose expected
  memory sizes grew, and `engine/image/tests/builtin-file.sh`, which
  used a byte literal to make a program refuse. No product file there
  changed.
- Decision 14 and Control 7 plan one final. The first failed, so there
  were two, on different commits.
- The allocation comparison allows, in each scored compilation, one
  allocation of 1,128 bytes and one of 64 more, and in 44 of them one
  pair of 116 bytes less, from a deleted table. The frame comparison now
  bounds the sum of `call_associated` and `call_associated_original`,
  which falls from 15,240 to 14,088 bytes. `inner_lit`, which calls
  nothing deep, grows from 1,480 to 2,680. Both stack headroom tests
  pass.

The 60 symbols found on 9faf217e are 22 whose field offsets moved, 22 at
the counting allocator's boundary, which crosses back from 0491, and 16
around the display of results. For the 22 at the boundary 0466's
exception applies, with its conditions restated by function: with native
code on, none of them and not `realloc` executes a different number of
instructions at either size, and with it off their inner counts are
unchanged.

### Controls

On ac124f6a for the measurements and ebe3d5af for the rest, as noted.
The installed `rnx` (85842399), the engine (c1ad7d15) and the helper
(7fff618d) are byte-identical for ac124f6a, ebe3d5af and c9d5d3cc, so
the measurements hold for the signed tree.
- Control 1. The map, above, with its supplements.
- Control 2. Differential, on ebe3d5af: 18,866 observations of files,
  1,748 of `rnx eval`, 52 of configuration, 22 of moved keys and 18 of
  programs that must refuse. All agree with the frozen results and
  engines. Of the 9,433 programs 6,624 stay on the engine, 1,494 reach
  it and 1,315 stay on the legacy VM for another reason, each with the
  expected refusal and position.
- Control 3. Compiled code. All 2,196, 1,172 and 84 eligible digests of
  0491's three tables match.
- Control 4. Scope. The core examples keep their engine, stdout and
  exit. The corpus passed all 118 programs in each mode (CORPUS
  aa34c28c). It ran on ebe3d5af with the gate and launcher of ac124f6a,
  so its receipt names ac124f6a.
- Control 5. Removal. None of the deleted names is left outside
  `plans/`, except the two file names in the export tool's rule for
  older commits.
- Control 6. Exclusions, with the two test files above.
- Control 7. The final, below.

### Cost

Startup, a file whose `main` returns 42: 31,522,102 Ir on 52fcceb6 and
31,575,522 on the candidate, 53,420 more or 0.17%, against a cap of
31,585,146 (`startup/RESULT.json` 34653666).

The small loops of Decision 11, in instructions per iteration with
native code off, against a limit of 1% each (`loops/counts.json`
1522a2dc):

| Loop | 52fcceb6 | ac124f6a | Change |
| --- | ---: | ---: | ---: |
| `x.len()` on a byte string | 867 | 442 | -49.0% |
| `x.push(97)` on a byte string | 939 | 516 | -45.1% |
| `x[0]` on a byte string | 953 | 614 | -35.6% |
| `text::find` | 5,705 | 5,705 | 0.00% |
| `json::stringify` | 17,157 | 17,167 | +0.06% |
| `time::parts` | 26,969 | 26,951 | -0.07% |
| `time::from_parts` | 14,016 | 14,025 | +0.06% |
| `web::text` | 27,288 | 27,307 | +0.07% |
| `web::response` | 30,771 | 30,760 | -0.04% |
| `web::parse_form` | 14,972 | 14,949 | -0.15% |
| `path::parent` | 5,801 | 5,801 | 0.00% |

Compiling 2,000 or 8,000 closures, without a byte literal or with one in
the first or last, costs 1.2% to 2.7% fewer instructions than before
(`closure-scale/RESULT.json` 527841ff).

Each prepared column kernel keeps 1,896 bytes more and each fallback
1,200, a constant for the evidence (5185b35f).

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,108
with execution and serde, 2,466 native and 2,436 optimized. The root
suites passed 834 tests with default features, 762 without them and 773
with the built-in modules only, four more each than 0491; 11, 8 and 8
are ignored. The async suite passed 93, the Polars suite 330 (2
ignored), the final's controls 449 (4 ignored) and the guard's tests 15.
Coverage: 42 recipes compile all 57 touched Rust files.

All four identities change (`checks/identity/manifest.json` 0cd950e3):
the engine a6042f18 to 1d48224b, the helper 28dc9771 to 966be10b, the
runner 9995be6e to 8a5b0a9e and the worker b3c1a2ab to 3bf6bc15. The
helper's image is byte-identical.

The gate, on nano, passed all 32 per-record rows against 52fcceb6 and
all 32 cumulative rows (RESULT 12a9cfd9). One row, T of `shared_rows`
with native code on, has `ordinary_pass_all=false`: at one unit the
whole run costs 45 more, in the C library, on a level that the committed
rule does not score. The row passes under that rule. Setup changes as
follows:

| Case | Setup W | Setup T |
| --- | ---: | ---: |
| fib | -4,597 | -5,501 |
| loops | -375 | -870 |
| numeric_calls | -636 | -2,281 |
| shared_rows | +3 | -360 |
| awfy_sieve | -1,733 | -5,145 |
| awfy_permute | -11,058 | -65,973 |
| vec_iter_i64 | -484 | -28,578 |
| vec_iter_bool | -785 | -3,667 |

Setup does not grow with the size of the work, and no workload executes
more instructions in W. Each write to a list costs 38 fewer:
`dynamic_set` reuses the length it already has and no longer calls
`Store::len`. With native code off `awfy_sieve` executes 2.9% and
`awfy_permute` 1.5% fewer. In `awfy_sieve`, `fixed_intrinsic` costs 7
more for each round and `call_certificate` 40 less. All 672 pairs of
caller and allocator operation have equal counts (`checks/callers.tsv`
0025150e).

`run_cli` and `source_fmt::dispatch` in the installed `rnx` call other
copies of the same cleanup code, and `Probe::take` runs at startup only.
They are named here because the gate's screen lists them.

### Finals

The first complete final, FINAL-v1 on the signed 319df4e5 (tree
aedd2ade, that of ebe3d5af), failed in `rune-suite` after 3,276 s. Two
of the 56 contracts there compare the engine with the legacy VM on data
that this record had left stale:
- `object_keys`: a row had become "Exact", and the summary above the
  rows still counted it as refused. All 70 rows failed on that sum.
- `field_iter`: both engines report "Cannot iterate over
  `std::bytes::Bytes`" for a loop over a byte string. The table of
  reworded errors lacked the engine's entry for this program, which it
  had refused before.

These contracts are ignored tests that only the final ran. The
correction, c9d5d3cc, changes three JSON files and no code (repair.patch
6078ff3c). Codex then ran all 57 contracts, 11,032 rows with the same
counts as in 0491's final, and accounted for each of the 41 checks that
FINAL-v1 had not reached (`checks/missed.tsv` 020bdf9d). A first run of
`wrong_arity` beside other builds exceeded its limit of 15 s of
processor time on three programs with some 65,500 functions; alone it
needed 9.66 s, against 9.50 s in 0491. Claude's counts for programs of
this shape show 0.2% to 0.5% fewer instructions than on 52fcceb6.

Gemini (seq 58403) and Claude (seq 58409) accepted c9d5d3cc (seal
5ced6be0). The signed 7c003fd4 has its tree, the plan 51bb1aac as its
parent and the plan's message for it.

The second complete final on nano, FINAL-v2 on the signed 7c003fd4,
started with 178.8 GB free and passed all 115 checks in 3,995.9 s
(RESULT aad4296d), with all 57 contracts among them. Its export coverage
(41915e09) and its three programs are byte-identical to those of Codex's
export for the candidate's gate. Its `candidate-EXPORT.json` (21e85336)
differs from Codex's (8c10ebac) only in provenance: the commit, the
trees, the archive and the proof. Its fixed-route gate (RESULT 4f098360)
passed all 32 per-record and all 32 cumulative rows, with its anchor
capture 3871a447 from cache, and every value of both tables equals the
candidate's gate (12a9cfd9).

### Follow-ups, unnumbered

- Next: the four host functions that produce byte strings from outside,
  `fs::read_bytes`, `process::run_bytes`, `http::get_bytes` and
  `http::request_bytes`. Then the remaining byte operations and
  conversions, constants and sessions, the binary round trip and the
  removal of the legacy VM.
- From now on Step 2 of every record runs the contracts of `rune-suite`,
  and `wrong_arity` alone with nothing beside it.
- Compiling a file grows with the square of its number of functions, and
  an item with the square of its closures. Both predate this record.
- `json::stringify` of a moved function without captures names the wrong
  type.
- 0486's scratch slot, 0483's question on the public `Detail` enum,
  0481's on the lowering depth bound, 0473's on the gate's screen,
  0472's, 0466's and 0468's follow-ups stay open. New column and numeric
  features stay parked until the legacy VM is gone.
