# Implementation plan 0499: Byte strings are built from and converted to strings and vectors on the execution engine

Plan: plans/adr/0499_byte_strings_are_built_from_and_converted_to_strings_and_vectors_on_the_execution_engine.md.

## Steps

1. Map on the published base 45d653f2, read-only except for a pilot in
   scratch, with everything Control 1 asks for. Both reviewers accept it
   before any edit. The map and its hash stay in scratch.
2. The change, one unsigned commit on the plan, with the gate's
   declarations if an item of its inventory changed. The comparison of
   all 40 items runs first. The order of the work inside the commit is:
   the two providers of `String` in the record of the context, the three
   constructors, `as_bytes` and `into_bytes` for every receiver, the
   error value, then `String::from_utf8`, then the deletions. No
   function is admitted in any build that is tested before its check of
   the context and the session's refusal are in it. A mistake in an
   added test's fixture is corrected without a stop if the product, the
   map and every assertion stay as strong, and the hand-off lists it. On
   nano, stopping at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight, the recorded hashes and
     `ci/commit_subjects.py --development`;
   - a build of the gate's controller on this exact commit first, then
     the exact exports, with the list of scored bodies that changed and
     the cause of each, then the small loops, the counts by size and the
     startup count of Decision 10, then the gate;
   - the differential, the compiled-code digests, the engine tests, the
     context tests, the tests of the error value, the session tests with
     the notebook's, both stack headroom tests, the frame bounds and the
     allocation comparison;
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

Outcome: accepted. `Bytes::new`, `Bytes::with_capacity`,
`Bytes::from_vec`, `String::from_utf8`, `String::as_bytes` and
`String::into_bytes` run on the execution engine in the forms that the
plan covers, and give the legacy VM's results and errors.
`FromUtf8Error` is a value of the engine. One complete final passed all
115 checks.

### Plan, map and change

Codex held the plan's first version, 24b0a87f, on JSON, associated calls
and the errors of moved values (seq 59553). Gemini accepted it (seq
59557). Both accepted the second, 4ab76cfb (Gemini seq 59565, Codex seq
59568).

Claude wrote the map (Step 1) and its pilot. Codex held the first map,
b6d3d792 (seq 59582), and Gemini accepted it with two fixes to the pilot
(seq 59585). The corrected map looks up both keys of each function and
their registration history, refuses a `String` function that was
removed, and has no address-space constant in `with_capacity`. It is
named by the SHA-256 of its `SHA256SUMS`, d1d364b4, and the captures by
theirs, 9e364b81. Gemini (seq 59609) and Codex (seq 59612) accepted it.
Codex added two controls for Step 2, which are under Controls.

Claude also wrote the candidate and ran the checks of Step 2 and Step 3.
Two candidates were dropped before review:
- 03b36dff: the stack frame of `call_missing_method` grew from 1,696 to
  1,728 bytes. The added condition is now in
  `Lower::byte_method_of_string`, cold and never inlined, and the frame
  has 1,696 bytes again.
- 5fe4088a: the embedding inventory test failed, which runs only with
  the `doc` feature. Its list of admitted `String` methods lacked
  `as_bytes` and `from_utf8`.

The third, bbf68192, adds these two names and nothing else. It was
checked from the start, and its three programs are byte-identical to
those of 5fe4088a.

The change, signed as 80f1b91d (tree af83cbbf), touches 25 Rust files,
with 1,252 lines added and 94 removed:
- `function/methods.rs` and `compile/context.rs`: the six functions by
  both of their keys, and the check of the context and of a supplied
  runtime.
- `modules/string.rs`: the original handlers of the three functions of
  `String`.
- `execution/lower/` and `execution/frontend.rs`: direct calls,
  functions as values, sites resolved at run time, and the facts about
  receivers.
- `execution/code.rs` and `execution/code/`: the checks of compiled
  code, and the dispatch at run time.
- `execution/execute/literal_bytes.rs` and
  `execution/heap/literal_bytes.rs`: the conversions.
- the other files of `execution/heap/`, and `execution/detail.rs`: the
  error value and the new error "Failed to allocate".
- `src/format/node.rs`: the name of the error when `main` returns it.
- the tests, beside this code and in `tests/routing_paths.rs`.

The map was wrong on two points. It said that no pinned table changes,
but the list of the embedding inventory does. The pilot was not tested
with `doc`. It also announced six new library tests, and there are
eight.

### What the engine still refuses

The captures are 819 programs, each with native code off and on, so
1,638 observations. All equal the legacy VM. 785 programs run on the
engine, where 33 did before. The execution engine refuses 34, as in the
map. Thirty take the legacy run path, and four are rejected by the
legacy compiler as intended:
- four that ask `.capacity()` of a receiver of unknown type;
- two that call `extend`;
- 18 that write `new` or `with_capacity` as a method;
- three that call `is_writable`, which the engine refuses for every
  value;
- `errs/ok`, `errs/and_then` and `errs/map`;
- the four that are compile errors by intent.

Sessions still refuse all six, with the text and position they had.

### Controls

On the unsigned candidate bbf68192, whose tree is the signed one.
- Control 1. The map, above.
- Control 2. Differential, in both native requests. The 1,638
  observations are above. The 15 expressions of `rnx eval` agree in both
  requests, and so do ten programs of `tests/` and the six tracked files
  that name one of the functions. Three Windows programs of `tests/`
  were not run. The runs of the ten programs and the six files with
  native code on were missing from the hand-off. They were made after
  the final, with the candidate's export, whose programs are the
  final's. The 144 session runs are as on 45d653f2. Of the 683,117
  programs of 0493 to 0498, 16 change, all from a refusal to a result,
  and each names one of the six. 0498's 54 churn programs agree with
  their sealed `match` oracles in both requests.
- Control 3. Compiled code. Of 3,341 inherited calls, 1,847 host
  descriptions and 84 supplements, four calls differ from 45d653f2. They
  are serials 1804, 1805, 1806 and 2404, which name `from_utf8`, were
  refused and are now admitted.
- Control 4. All 56 shared contracts of `rune-suite` passed, and then
  `wrong_arity` alone, with 11,032 rows in total.
- Control 5. Scope. The changed files are the map's and
  `embedding_inventory.rs`. The core examples keep their engine, stdout
  and exit. The corpus passed all 118 programs in each mode (CORPUS
  1bfb9f84). The defined dynamic symbols are equal.
- Control 6. Exclusions hold, and `ci/hygiene.py` passes on both
  revisions.
- Control 7. The final, below.

The two controls that Codex asked for:
- A script's own method does not hide a `String` function that was
  removed from the context:
  `a_script_method_does_not_hide_a_removed_string_function`.
- A changed runtime is given directly to the two validators, and not
  only through a run: `byte_functions_check_both_keys_before_effects`,
  with 96 combinations of function, form, key and change.

Each test failed when its check was taken out of the source. That was
done while the tests were written and not repeated on the last
candidate.

Six library tests on moved values and on byte strings pass under Miri.

### Cost

Startup, a file whose `main` returns 42: 31,599,784 Ir on 45d653f2 and
31,599,190 on the candidate, 594 fewer. The engine's process has 5,678
fewer and the launcher 5,084 more. The limit was 31,662,983.

The eleven loops of 0493 have a limit of 1% and the four of 0498 one of
2%, each of these four in both native requests. Two change, and the
others are equal within 0.001%:

| Loop | Limit | 45d653f2 | Candidate | Change |
| --- | --- | --- | --- | --- |
| a `move` closure that takes a vector, off and on | 2% | 6,490 | 6,493 | +0.046% |
| `time` | 1% | 14,036.222 | 14,033.722 | -0.018% |

The conversions, in Ir by the size of the input:

| Function | 1 MiB | 2 MiB | 4 MiB |
| --- | --- | --- | --- |
| `as_bytes` | 16,938,733 | 33,715,949 | 67,270,381 |
| `from_utf8` | 11,049,071 | 21,993,583 | 43,882,607 |
| `from_vec` | 31,573,516 | 63,030,796 | 125,945,356 |
| `into_bytes` | 142,488 | 142,488 | 142,488 |

For `as_bytes`, `from_utf8` and `from_vec`, the growth from 2 to 4 MiB
is 2.0 times that from 1 to 2 MiB, and the limit is 2.2. `into_bytes`
moves the buffer and stays flat.

One scored body changes, as the map says:
`rnx::format::node::diagnostic_name`, from 3,160 to 3,175 bytes, in the
engine and in the installed program. The stack headroom tests, the frame
bounds and the allocation comparison pass with their limits unchanged.

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,130
with execution and serde, 2,488 native and 2,458 optimized. The root
suites passed 838, 766 and 777, with 11, 8 and 8 ignored. The async
support passed 94, Polars 330 (2 ignored), the final's controls 449 (4
ignored) and the guard 15. The three library counts are two higher than
the map's, for the reason above, and all others are the map's. The cross
suite, notebook, measurement cases, frames and allocation checks passed,
and the compile sweep covered 42 recipes and the 25 touched Rust files.

All four identities change: the engine e34ca162 to 740568e4, the helper
b24ee100 to 1255b3b0, the runner 8ae0dcfa to 86e603e7 and the worker
603fd16b to 2a3fdb33 (`checks/exports.json` cb4c2894). The helper's
image is byte-identical (7fff618d).

The gate, on nano, passed all 32 per-record rows against 45d653f2 and
all 32 cumulative rows (RESULT faf7c9bb). In the per-record rows the
totals B and C are equal in W and in T, and so is the execution phase.
The loader applies 24 fewer relative relocations, 27,500 where it had
27,524, which are 288 instructions. With native code on they are in the
setup phase of the T rows, at both sizes, with no residual and no
growth. With native code off they are in both dispatch levels of the T
rows. The hand-off said that no row differs by an instruction. That is
true of the totals only.

The gate's controller was built on the candidate first, and on bbf68192
every step ran once and passed. On 5fe4088a the gate's first run stopped
on a directory left by an earlier run, before it had any row, and four
scripts still had paths or file lists of 0498.

### Final

Codex (seq 59626) and Gemini (seq 59629) accepted the hand-off (SHA-256
61146ec9). The signed 80f1b91d has the plan 4ab76cfb as its parent and
the plan's message for it.

One complete final on nano, FINAL-v1 on the signed 80f1b91d, started
with 178.3 GB free and passed all 115 checks in 4,051.0 s (RESULT
469d419a). Its export coverage (af7da6b9) and its three programs are
byte-identical to those of the export of bbf68192. Its
`candidate-EXPORT.json` (15dce105) differs from the candidate's
(4c7d27a9) only in provenance: the commit, the archive and the proof.
Its fixed-route gate (RESULT f60df347) passed all 32 per-record and all
32 cumulative rows, with its anchor capture 3871a447 from cache, and
every value of both tables equals the candidate's gate (faf7c9bb).

### Follow-ups, unnumbered

- Next: the method names that several types share, for every receiver.
  `extend` and `capacity` are among them.
- Byte strings in constants and sessions, and the binary round trip.
- `is_writable`, for every value.
- `rune-alloc` copies a slice element by element, and `as_bytes` costs
  16 instructions per byte for this reason.
- The open follow-ups of 0493 and 0498 stay open.
