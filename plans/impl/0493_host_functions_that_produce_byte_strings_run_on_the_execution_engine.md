# Implementation plan 0493: Host functions that produce byte strings run on the execution engine

Plan: plans/adr/0493_host_functions_that_produce_byte_strings_run_on_the_execution_engine.md.

## Steps

1. Map on the published base ab499936, read-only except for a pilot in
   scratch, with everything Control 1 asks for. Both reviewers accept it
   before any edit. The map and its hash stay in scratch.
2. The change, one unsigned commit on the plan, with the gate's
   declarations if an item of its inventory changed. The comparison of
   all 40 items runs first. The order of the work inside the commit is:
   the certificate with its check and its walk, the declaration of a
   source with the check of the context and the session's refusal, then
   `fs::read_bytes` and `process::run_bytes`, then the two HTTP
   functions, then the deletions. No source is enrolled in any build
   that is tested before its check of the context and the session's
   refusal are in it. A mistake in an added test's fixture is corrected
   without a stop if the product, the map and every assertion stay as
   strong, and the hand-off lists it. On nano, stopping at the first
   failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight, the recorded hashes and
     `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each, then the small loops and the startup count of
     Decision 10, then the gate;
   - the differential, the compiled-code digests, the engine tests, the
     context tests, the tests of the host functions with their effects,
     the session tests with the notebook's, both stack headroom tests,
     the frame bounds and the allocation comparison;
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

Outcome: accepted. `fs::read_bytes`, `process::run_bytes`,
`http::get_bytes` and `http::request_bytes` run on the execution engine
in files, the two HTTP functions when they are awaited at the call. The
first two also run there in synchronous `rnx eval`. Of the map's 991
programs and inputs, the engine's compiler now accepts 505 that it
refused, 490 files and 15 synchronous evals, and refuses none that it
accepted. Sessions refuse the four with the same text at the same
position. Starting `rnx` costs 0.07% more instructions, against a limit
of 0.2%. One complete final passed all 115 checks.

### Plan, map and change

Both reviewers accepted the plan's second version, 9bd996f3 (Codex seq
58465, Gemini seq 58468). The first, 26e2b8ff, would have changed the
three `web` functions, among four smaller points of Codex's.

The map (Step 1) has the ID c370392a, the SHA-256 of its `SHA256SUMS`.
Gemini (seq 58488) and Claude (seq 58494) accepted it. One prediction
was corrected before the exports: the helper's identity changes too,
since it follows from the engine's (114c73a3). The helper's binary does
not change.

The change, signed as 7e2ae690 (tree 81f656c3), touches 20 files, with
1,078 lines added and 98 removed:
- `function/host.rs` gains the node for an object with named fields, the
  check of a certificate when it is installed, and the policy of a
  source, with or without tree arguments.
- `module/module.rs` gains three ways to declare a source: synchronous,
  with tree arguments, and awaited. Embedders can use them. The root of
  a source's certificate is always `Result(ok, String)`.
- `lower.rs` and `lower/host_callables.rs` check the context and refuse
  in a session, before the advice to wait and the count of arguments.
- `execute/host_bridge.rs` and its `dynamic.rs` walk the result of a
  source on every call, before anything enters the store.
- `src/fs.rs`, `src/process.rs` and `src/http.rs` declare the four.
- `src/routing_inventory.rs` loses the classes `Undeclared` and
  `AsyncBytes`, and `src/fs.rs` the registration form that only
  `read_bytes` used.
- The other files are tests, the gate's declaration of
  `Executor::host_call`, the size of the file that holds it, and the
  recorded hash of `src/fs.rs`.

Between the candidate and the signature nothing changed.

### What still goes to the legacy VM

Of the 593 programs and inputs whose first answer changes, 88 are still
refused, now for the next reason in them: 52 use an HTTP function
without awaiting it at the call (36) or as a value (16), 8 pass
`time::sleep(0)` as an argument without awaiting it, 16 use `skip` or
`take` on the characters of a string, 10 `as_bytes` and 2
`String::from_utf8`. Asynchronous `rnx eval` stays there for any
function.

### Stops and corrections

No limit and no line of the candidate changed. Each stop kept its own
directory and seal.

| Evidence | Cause | Outcome |
| --- | --- | --- |
| 19c8116b | A scratch script compared the lint receipts with 0492's base | The base corrected (d4126a55), all 19 receipts agree; two more scripts had the same base |
| 4459f89e | 31 compiled function bodies differed, 18 of them not named by the map | Accepted by name, and measured, below |
| a3dae5d6 | The gate's setup lacked a pinned loader cache | No score existed; a second setup met the inputs of the first (75094fe6); the third run is the gate |
| 5910738f | A script expected another name for the legacy route | The comparison was dropped, below |
| 6667678d | Four debug stack frames grew by 352 bytes | Accepted as exact values, below |

The 31 bodies are 30 that changed and one new one from Tokio. Their
sources did not change. Of the code that renders values there are 21: 18
have other registers, stack slots or labels, and three, implementations
of formatting traits, are the same code in one copy more or fewer. Two
in the installed `rnx` have other labels or slots, two of the standard
library have another offset for thread-local data, and six of Tokio and
of `rnx`'s use of it are inlined differently. Gemini (seq 58550) and
Claude (seq 58545) accepted the list for these exports, on the condition
that the bodies the gate does not run are measured. They are in the
table of Cost. `run_sync` of the installed `rnx` and the Tokio functions
it calls are not reached when a file runs, because the launcher replaces
itself with the engine first.

The comparison that was dropped set a program with `http::get_bytes` on
the base against the candidate. The base runs it on the legacy VM, so
the ratio would have compared two engines. The cost of the walk was
counted instead.

The four debug frames are `call`, `await_host`, `inner_fn` and
`host_value`, which call the new check. Nested 128 deep, they take
45,056 bytes more, 2.1% of the 2 MiB stack. In the exported engine the
frames of these four are equal on both sides. Both stack headroom tests
pass, and an awaited `http::get_bytes` nested in its own argument
compiles to a depth of 127 and is refused at 128, in a debug build with
90% of that stack.

### Controls

On the unsigned candidate d6153618, whose tree is the signed one.
- Control 1. The map, above.
- Control 2. Differential: 1,190 observations of the compiler's route,
  and 320 of effects, 160 cases in each of the two native requests,
  agree with the frozen results, engines and counts of effects. The
  programs of `tests/` passed with their own assertions. The four
  Windows programs were only compiled. The tests of a cancelled request
  count the requests at the server and do not show how much of a body
  the client had read.
- Control 3. Compiled code. All 4,114 eligible digests match. The 48
  programs left out name one of the four.
- Control 4. All 56 shared contracts of `rune-suite` passed, and then
  `wrong_arity` alone, with 11,032 rows in total.
- Control 5. Scope. The changed files are the map's 20. The core
  examples keep their engine, stdout and exit. The corpus passed all 118
  programs in each mode (CORPUS c5d493cf). The defined dynamic symbols
  are equal.
- Control 6. Exclusions hold, and `ci/hygiene.py` passes on both
  revisions.
- Control 7. The final, below.

### Cost

Startup, a file whose `main` returns 42: 31,575,522 Ir on ab499936 and
31,597,006 on the candidate, 21,484 more or 0.07%, against a limit of
31,638,673 (`startup/RESULT.json` cd42bd44).

The small loops, in instructions per iteration with native code off,
against a limit of 1% each (`loops/counts.json` 43a1836b):

| Loop | ab499936 | d6153618 | Change |
| --- | ---: | ---: | ---: |
| `x.len()` on a byte string | 442 | 442 | 0.00% |
| `x.push(97)` on a byte string | 516 | 516 | 0.00% |
| `x[0]` on a byte string | 614 | 614 | 0.00% |
| `text::find` | 5,705 | 5,699 | -0.11% |
| `json::stringify` | 17,167 | 17,176 | +0.05% |
| `time::parts` | 26,951 | 27,021 | +0.26% |
| `time::from_parts` | 14,025 | 14,042 | +0.12% |
| `web::text` | 27,307 | 27,249 | -0.21% |
| `web::response` | 30,760 | 30,752 | -0.02% |
| `web::parse_form` | 14,949 | 15,011 | +0.41% |
| `path::parent` | 5,801 | 5,795 | -0.10% |

Whole runs that the gate does not have, against a limit of 1% each
(`extras/`):

| Run | Change |
| --- | ---: |
| A synchronous file | +0.07% |
| An asynchronous file | +0.07% |
| `rnx eval` of a nested value | -0.05% |
| `rnx eval` of an error | +0.04% |
| A file with 8,000 functions that each call a host function | +0.04% |

The check of an HTTP response with 20, 40 and 80 headers, with 49
instructions of setup in each, costs 10,803, 19,532 and 37,426
instructions, 468 to 540 for each header and 8% to 9% of the import.
From 40 to 80 headers it grows 2.05 times as much as from 20 to 40,
within the limit of 2.2 and consistent with linear growth over these
sizes (`headers.sha256` bddd36c3).

The allocations of the scored compilations are byte-identical to 0492's.

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,114
with execution and serde, 2,472 native and 2,442 optimized. The root
suites passed 835 tests with default features, 763 without them and 774
with the built-in modules only; 11, 8 and 8 are ignored. The async suite
passed 94, the Polars suite 330 (2 ignored), the final's controls 449 (4
ignored) and the guard's tests 15. All 17 counts equal the map's.
Coverage: 42 recipes compile all 17 touched Rust files.

All four identities change (`checks/identity/manifest.json` bd089d8e):
the engine 1d48224b to 154f4291, the helper 966be10b to f68b61d4, the
runner 8a5b0a9e to b0977230 and the worker 3bf6bc15 to 006106c8. The
helper's image is byte-identical (7fff618d).

The gate, on nano, passed all 32 per-record rows against ab499936 and
all 32 cumulative rows (RESULT 1efe6c92). No function of rnx executes a
different number of instructions, and the execution phase of every
workload is unchanged in W. Setup with native code on changes as
follows:

| Case | Setup W | Setup T |
| --- | ---: | ---: |
| fib | 0 | +1,391 |
| loops | 0 | +1,387 |
| numeric_calls | 0 | +750 |
| shared_rows | 0 | +885 |
| awfy_sieve | -2 | +3,761 |
| awfy_permute | 0 | +907 |
| vec_iter_i64 | -40 | +18,539 |
| vec_iter_bool | +116 | -102 |

- In W the difference is two instructions for each call from the C
  library's `realloc` to its `memcpy`, and the number of such calls
  depends on where blocks lie in the heap.
- In T, 1,019 of each is the loader: 960 for 80 more relative
  relocations and 59 in its `strcmp`. The rest is the C library's
  allocator and its copying and clearing of memory.
- T of `awfy_permute` executes 138,640 more instructions with native
  code off at five units, 0.05%, and 69,248 more with it on. All are in
  the C library's `memcmp`, which takes a longer path when its test for
  a page boundary fires. The number of calls is equal.
- T of `shared_rows` with native code on has `ordinary_pass=false` for
  its setup: 885 more, 0.11%. It passes under the committed rules for
  setup, 4,107 for the level and 3,327 for the loader.

### Final

Gemini (seq 58669) and Claude (seq 58676) accepted the hand-off (seal
5afb51ed). The signed 7e2ae690 has the plan 9bd996f3 as its parent and
the plan's message for it.

One complete final on nano, FINAL-v1 on the signed 7e2ae690, started
with 179.5 GB free and passed all 115 checks in 4,022.7 s (RESULT
60d89981). Its export coverage (a21468ac) and its three programs are
byte-identical to those of Codex's export for the candidate's gate. Its
`candidate-EXPORT.json` (1a6b6f70) differs from Codex's (cd31dac3) only
in provenance: the commit, the archive and the proof. Its fixed-route
gate (RESULT 3e55841a) passed all 32 per-record and all 32 cumulative
rows, with its anchor capture 3871a447 from cache, and every value of
both tables equals the candidate's gate (1efe6c92).

### Follow-ups, unnumbered

- Next: `as_bytes`, `String::from_utf8` and the remaining byte methods
  and conversions. Then constants and sessions, the binary round trip
  and the removal of the legacy VM.
- Compiling a file grows with the square of its number of functions, and
  an item with the square of its closures. Both predate this record.
- `json::stringify` of a moved function without captures names the wrong
  type.
- 0486's scratch slot, 0483's question on the public `Detail` enum,
  0481's on the lowering depth bound, 0473's on the gate's screen,
  0472's, 0466's and 0468's follow-ups stay open. New column and numeric
  features stay parked until the legacy VM is gone.
