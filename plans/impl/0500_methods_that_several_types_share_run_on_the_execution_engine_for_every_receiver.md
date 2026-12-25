# Implementation plan 0500: Methods that several types share run on the execution engine for every receiver

Plan: plans/adr/0500_methods_that_several_types_share_run_on_the_execution_engine_for_every_receiver.md.

## Steps

1. Map on the published base 41bc5b5c, read-only except for a pilot in
   scratch, with everything Control 1 asks for. Both reviewers accept it
   before any edit. The map and its hash stay in scratch.
2. The change, one unsigned commit on the plan, with the gate's
   declarations if an item of its inventory changed. The comparison of
   all 40 items runs first. The order of the work inside the commit is:
   `VecDeque` as a type without a representation, with its three lists
   and its tests; the evidence for the three providers that have none;
   the bodies that are missing; the dispatch for the five names; then
   the deletions. No method is admitted in any build that is tested
   before its check of the context is in it. A mistake in an added
   test's fixture is corrected without a stop if the product, the map
   and every assertion stay as strong, and the hand-off lists it. On
   nano, stopping at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight, the recorded hashes and
     `ci/commit_subjects.py --development`;
   - a build of the gate's controller on this exact commit first, then
     the exact exports, with the list of scored bodies that changed and
     the cause of each, then the small loops, the counts by size and the
     startup count of Decision 10, then the gate;
   - the differential, the compiled-code digests, the engine tests, the
     context tests, the tests of the limits and of the injected
     failures, the session tests with the notebook's, both stack
     headroom tests, the frame bounds and the allocation comparison;
   - all 56 shared contracts of `rune-suite`, and then `wrong_arity`
     alone with nothing beside it;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, those with the `doc` feature first, the root
     suites, the final's controls, the engine image's controls, the
     adapters, `cross` and the measurement cases;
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

Outcome: accepted. `pop`, `clear`, `insert`, `remove` and `reserve` run
on the execution engine for every receiver, in the forms that the plan
covers, and give the legacy VM's results and errors. A site no longer
needs a receiver whose type the compiler knows. One complete final
passed all 115 checks.

### Plan, map and change

Codex held the plan's first version, da2452e5 (seq 59688), and Gemini
accepted it with three points for the map (seq 59692). Both accepted the
second, 255a370a (Codex seq 59700, Gemini seq 59704). After that Fable
took Codex's place as a reviewer.

Claude wrote the map (Step 1) and its pilot. The map is named by the
SHA-256 of its `SHA256SUMS`, 19045ab2, and the captures by theirs,
c0a65d22. Gemini accepted it (seq 59730), and Fable did with two
conditions for the candidate (seq 59728):
- A type of a host can be made whose method has the same key as one of
  the builtin methods. If it is registered after the standard modules,
  the installation fails, and every use of that method must then be
  refused. The pilot had lost this for the vector's methods.
- `String::with_capacity` and `reserve_exact` need a committed test for
  their corrected error text.

Claude also wrote the candidate and ran the checks of Step 2 and Step 3.
The first candidate, fbffd421, was dropped: four of the 56 shared
contracts failed, `object_methods`, `object_order`, `object_keys` and
`dynamic_methods`. 31 of their rows recorded a refusal that this record
removes. Control 1 asks the map for every ignored contract whose rows
change, and the map did not list them, because the pilot was not run
through these contracts. The second candidate, 97918d98, changes these
rows and no product file, and its three programs are byte-identical to
those of the first. Of the 31 rows:
- 27 now equal the whole observation of the live legacy run.
- 4 rows of `object_methods`, 140, 141, 146 and 228, have the class
  `Intentional-D1`, which that contract already uses for a missing
  method. The engine's error names the method and the legacy VM's does
  not.

Two notes in the summaries of `object_methods` and `object_keys` said
that such receivers are refused. They are corrected.

The change, signed as 622a21df (tree 31b82933), touches 45 files, 37 of
them Rust, with 2,010 lines added and 735 removed. 21 are product files:
- `function/object.rs`, `function/methods.rs`,
  `function/string_builder.rs` and `compile/context.rs`: the evidence
  for the fourteen pairs of a method and a type, and what closes it.
- `execution/receiver_domain.rs` and `function/host/opaque.rs`:
  `VecDeque` as a type without a representation.
- `execution/lower/`, `execution/lower.rs` and `execution/frontend.rs`:
  the dispatch at run time, and the check of the context for the forms
  that ran before.
- `execution/code.rs` and `execution/code/`: the checks of compiled code
  and the absence lists.
- `execution/heap/`, `execution/heap.rs` and `execution/execute/`: the
  bodies.

The rest are tests, their data, the list of the embedding inventory and
the hashes of the Miri manifest.

The candidate differs from the map in these points, all listed in the
hand-off:
- All fourteen pairs are refused after a conflicting registration, and
  not only the seven that Fable named. `Object.insert` and
  `Object.remove` had this gap on 41bc5b5c too, so this record also
  changes what the published engine does there.
- It has 18 new library tests, where the map announced 17.
- The shared contracts check 11,084 rows, where 0499 had 11,032.
  `shadow-3` and `shadow-7` have 26 more each, for programs with a
  function of their own named `remove` or `insert`. They ran on the
  legacy VM before, and now run on the engine with the same result.

### Corrected beside the five names

`String::with_capacity`, `reserve` and `reserve_exact` with a size that
no allocator can give failed with "reserve: Allocation". They now have
the legacy VM's text, "Failed to allocate N bytes of memory". The size
at which each error begins does not move.

### What the engine still refuses

The captures are 1,357 programs, each with native code off and on, so
2,714 observations. All equal the legacy VM. 1,202 programs run on the
engine, where 188 did before. 155 are still refused, as in the map:
- the path and value forms on `Bytes`;
- programs that use `VecDeque`, `HashMap` or `HashSet`;
- those that store an iterator of `rev`, `map`, `enumerate`, `keys` or
  `values`, which are refused without any of the five names too;
- the programs that are compile errors by intent.

`extend`, and `capacity` with an unknown receiver, stay refused as the
plan says. So does a byte string in a session.

### Controls

On the unsigned candidate, whose tree is the signed one. The gate, Miri,
the compiled code, the frames, the corpus and the programs of Control 2
were measured on fbffd421, whose product files are the same.
- Control 1. The map, above, with the omission named there.
- Control 2. Differential, in both native requests. The 2,714
  observations are above. The 25 expressions of `rnx eval`, the four
  programs of `tests/` that name one of the five, the three tracked
  files and 144 programs that Fable wrote have no difference. Of the
  683,936 programs of 0493 to 0499, 42 change, all from a refusal to a
  result, and each names one of the five. The sessions are as in the
  map.
- Control 3. Compiled code. Of 3,341 inherited calls, 1,847 host
  descriptions and 84 supplements, 326 calls change their route: 324
  from a refusal to compiled code, and two that are still refused, now
  at `capacity`. Four errors move by the one instruction before them,
  and 15 absence lists and 24 digests change. Each of these names one of
  the five. 197 more programs change only because their absence list
  loses `VecDeque`.
- Control 4. All 56 shared contracts of `rune-suite` passed, and then
  `wrong_arity` alone, with 11,084 rows in total.
- Control 5. Scope. The product files are the map's. The core examples
  keep their engine, stdout and exit. The corpus passed all 118 programs
  in each mode (CORPUS ee93fa5f). The defined dynamic symbols are equal.
- Control 6. Exclusions hold, and `ci/hygiene.py` passes on both
  revisions.
- Control 7. The final, below.

16 library tests pass under Miri: the 11 whose hash changes, and five of
the new ones. One of these makes each allocation and each limit fail in
turn, for all fourteen bodies, and finds the receiver and the store as
they were.

### Cost

Startup, a file whose `main` returns 42: 31,599,190 Ir on 41bc5b5c and
31,491,238 on the candidate, 107,952 fewer (-0.34%). The limit was
31,662,388. The evidence of the context was looked up for every
associated function that a module installs, and now only for those of
three types.

The eleven loops of 0493 have a limit of 1% and the four of 0498 one of
2%, each of these four in both native requests. 0498's are equal. Of
0493's these change by more than 0.02%:

| Loop | 41bc5b5c | Candidate | Change |
| --- | --- | --- | --- |
| `web::text` | 27,249.334 | 27,316.334 | +0.246% |
| `web::parse_form` | 15,011 | 15,042 | +0.207% |
| `push` of a byte string | 515.857 | 516.855 | +0.193% |
| `web::response` | 30,752.333 | 30,789.333 | +0.120% |
| `time` | 14,033.722 | 14,037.222 | +0.025% |

In the three of `web` the compiler places the constructor and the drop
of an object or a vector elsewhere. Their source does not change.

The new operations, in Ir by the number of elements:

| Operation | 10,000 | 20,000 | 40,000 | Growth |
| --- | --- | --- | --- | --- |
| a vector emptied with `pop` | 36,364,604 | 72,559,604 | 144,949,604 | 2.00 |
| a byte string emptied with `pop` | 36,871,872 | 73,571,914 | 146,972,085 | 2.00 |
| `clear` of a vector of vectors | 227,208 | 337,392 | 557,392 | 2.00 |
| `clear` of an object | 142,581 | 170,845 | 227,331 | 2.00 |

The growth is that from the second to the third size over that from the
first to the second, and the limit is 2.2. One turn of the loop with
`pop` costs about 3,600 Ir, since the method is looked up at run time. A
direct path for a receiver that is proven to be a vector is a later
record.

No scored body changes, in the engine or in the installed program. The
stack headroom tests and the frame bounds pass with their limits
unchanged. In the allocation comparison eight rows get smaller and none
larger: `awfy_sieve` takes 1,744 bytes where it took 1,760, and
`awfy_permute` 3,488 where it took 3,520. That is `VecDeque` in the
absence lists.

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,148
with execution and serde, 2,506 native and 2,476 optimized. The root
suites passed 840, 768 and 779, with 11, 8 and 8 ignored. The async
support passed 94, Polars 330 (2 ignored), the final's controls 449 (4
ignored) and the guard 15. The cross suite, notebook, measurement cases,
frames and allocation checks passed, and the compile sweep covered 42
recipes and the 37 touched Rust files.

All four identities change: the engine 740568e4 to f93226ab, the helper
1255b3b0 to a4146d44, the runner 86e603e7 to 06a64f4e and the worker
2a3fdb33 to e7d4b78f (`checks/exports.json` fe87e37f). The helper's
image is byte-identical (7fff618d).

The gate, on nano, passed all 32 per-record rows against 41bc5b5c and
all 32 cumulative rows (RESULT a8c5e630). Three per-record rows differ
in their totals, all of `awfy_permute`:

| Row | Size 1 | Size 5 |
| --- | --- | --- |
| native off, T | +86 | -138,538 |
| native on, W | -738 | -738 |
| native on, T | +207,863 | +210,251 |

In the last one the setup phase takes 279,161 more, 0.15% of it. That is
over the frozen allowance of 213,276, so `ordinary_pass_all` is false.
It is inside 0.5% of the published level, 912,119, and the row passes by
the standing rule `base_per_mille_v1`. The cause is the allocator of the
C library. The calls are the same, 20,756 of `malloc`, 7,852 of
`realloc` and 20,715 of `free`, but `malloc` takes its slow path 4,308
times where it took it 2,108 times, because the shorter absence list
falls into another size class.

These steps were repeated, none for a fault in the product:
- The first root run failed in
  `same_device_process_fixture_preserves_the_producer_inode` with "Text
  file busy", see the follow-ups. It passed when its scratch was on the
  disk of the build, as in the final.
- The digests, the allocation comparison and the row count of the
  contracts still expected 0499's values.
- For 97918d98 every suite, contract and precheck ran again.

### Final

Gemini (seq 59743) and Fable (seq 59746) accepted the hand-off (SHA-256
abe275eb). The signed 622a21df has the plan 255a370a as its parent and
the plan's message for it.

One complete final on nano, FINAL-v1 on the signed 622a21df, started
with 185.1 GB free and passed all 115 checks in 4,029.6 s (RESULT
22fc7b82). Its export coverage (72e5a75c) and its three programs are
byte-identical to those of the export of 97918d98. Its
`candidate-EXPORT.json` (b6e66161) differs from the candidate's
(eb0b3fb4) only in provenance: the commit, the archive and the proof.
Its fixed-route gate (RESULT c2a4b16e) passed all 32 per-record and all
32 cumulative rows, with its anchor capture 3871a447 from cache, and
every value of both tables equals the candidate's gate (a8c5e630).

### Follow-ups, unnumbered

- Next: `extend` for vectors and byte strings, and `capacity`. Then the
  settings file, row 9 of the retirement.
- A direct path for the five names when the compiler proves a vector.
  Its place is after the retirement.
- The path form of the methods of a byte string, such as
  `Bytes::pop(b)`.
- Byte strings in constants and sessions, and the binary round trip.
- `same_device_process_fixture_preserves_the_producer_inode` copies its
  own program when its scratch is on another mount and runs the copy at
  once. If another thread of the test starts a process at that moment,
  the run fails with "Text file busy".
- Map lesson: a pilot that admits method names runs the shared contracts
  that dispatch methods.
- The open follow-ups of 0493, 0498 and 0499 stay open.
