# Implementation plan 0491: The enrolled host functions take and return byte strings on the execution engine

Plan: plans/adr/0491_the_enrolled_host_functions_take_and_return_byte_strings_on_the_execution_engine.md.

## Steps

1. Map on the published base 23ec9b51, read-only, with everything
   Control 1 asks for. Both reviewers accept it before any edit. The map
   and its hash stay in scratch.
2. The conversions of Decisions 3 to 8, one unsigned commit on the plan,
   with the gate's declarations if an item of its inventory changed. The
   comparison of all 40 items runs first. Before the commit, every added
   or changed test and the tests beside them pass on the development
   build. A mistake in an added test's fixture is then corrected without
   a stop if the product, the map and every assertion stay as strong,
   and the hand-off lists it. On nano, stopping at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight and `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each, and then the small loops of Decision 10;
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
3. On the exact unsigned candidate, on nano: Controls 3 and 4, the
   identities, the gate, the startup measurement of Decision 10 and the
   corpus. Commands and output hashes are kept for the Results. No log
   is overwritten: each step writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each gate difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.
## Results

Outcome: accepted. The 45 host functions with arguments that were
already on the execution engine take byte strings there, with the legacy
VM's result, error, position and effects, and `web::text`, `web::html`
and `web::response` return them. As planned, no file changes its engine,
since a file still cannot bring a byte string to these calls. The record
also corrects 468 results that the engine got wrong before, for moved
values and the order of errors in host arguments; all are now the legacy
VM's. Starting `rnx` costs 0.014% more instructions, against a limit of
0.2%. One complete final passed all 115 checks.

### Plan, map and change

Gemini accepted the first draft, ef38dc4a (seq 57468), and Codex held it
on four points of wording (seq 57471). Both accepted the second,
7b51acde (seq 57482 and 57484).

The map (Step 1) has the ID 04e338dc, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is 542742ed. Claude (seq 57548) and Gemini accepted it. It
lists the 59 host functions of a file position by position, and freezes
1,774 programs with their results, files and requests from the forced
legacy oracle `legacy_file_oracle_stock`, 2,345 programs of 0490 per
native request, the digests of 2,198 compiled programs, eight small
loops and the base's startup count. It names the 468 programs whose
result may change: 439 with a moved value, 18 for the order of errors in
`time::from_parts` and 11 for the type name of an iterator in the errors
of `json::stringify`.

The change, signed as 5e1535c6 (tree bec21ccb), touches 33 files besides
this document, with 1,620 lines added and 266 removed:
- `function/host.rs`, `module/module.rs` and `compile/context.rs` give
  each host binding a closed policy: text only, bytes in the last
  argument, bytes in a tree, an object first, or one of two for the web
  responses. It is part of the binding's identity. Four new registration
  methods set it, and the old ones keep their meaning.
- `execute/host_bridge.rs` and `host_bridge/shared_producer.rs` convert
  the arguments and report a byte string in a typed position with its
  type.
- `heap/owned_input.rs` copies byte strings into the tree of an
  argument, charged before each copy, and keeps a moved value as a leaf
  with its type.
- `host_bridge/dynamic.rs` admits a byte string in a result only for the
  web responses, only when the same call received one, and only as the
  body or a header value on every path that leads to it.
- `src/fs.rs`, `src/web.rs`, `src/json.rs`, `src/http.rs`,
  `src/process.rs`, `src/time.rs` and `src/host_input.rs` use the new
  methods and read the new kind of leaf.
- `src/session/` and `tests/fixtures/session_parity.json` drop the
  exceptions for moved values. Fifteen rows go from "Intentional
  difference" to "Equal", and two more change only their explanation.
- `tools/column/fixed_route_policy.json` and its row in
  `ci/data_consumers.json` declare the change to `Executor::host_call`.
  Five recorded hashes follow their files in
  `tools/verify/fixtures/census_manifest.json` and
  `tools/column/observe_morsels.rs`.

Eight test groups in the Rune library cover the bridge and always run.
They failed on the base's product code (`step2/logs/red3.log`). One more
test, `prepared_binary_arguments` in `src/host.rs`, runs the host
functions of `rnx` themselves. It needs `--cfg rnx_host_fixture`, which
adds two methods to `Store` that make and show a byte string, and which
refuses to compile without debug assertions. The final does not set it,
so this test ran only in Step 2, on the signed tree. The methods are
absent from the normal build and from all six exports. General admission
removes them, since files then supply the byte strings.

### Stops and corrections

| Attempt | Evidence | Cause | Correction |
| --- | --- | --- | --- |
| 85a4985e | STOP bc1c8eac | The map missed two files that record hashes of changed files | Five hashes, and the explanation of two session rows |
| f187080e | STOP 0ccaf51d | 27 scored symbols changed that the map did not name; then `web::response` cost 1.26% more, against 1% | The check of earlier arguments runs only when a copy fails |
| 135ea5e1 | Hand-off 907818f8 | Passed | Signed as 5e1535c6 |

The supplement for the hashes is a25ece69 (Claude seq 57598, Gemini seq
57604).

The 27 symbols are 24 in the engine and three in the installed `rnx`,
and the map had expected none. The 24 are the boundary that 0466 met and
0469 crossed back: the compiler no longer inlines the counting
allocator's `realloc` into its callers. No allocator source changed.
Claude, Codex and Gemini agreed (seq 57616, 57620 and 57622) to apply
0466's exception with its four conditions unchanged. All four hold: with
native code on, execution changes by zero in W and T at both sizes, with
zero growth, and with it off the inner counts are unchanged; the gate
passes its committed rules; the attribution leaves no residual; and all
672 pairs of caller and operation have equal counts
(`checks/callers.tsv` 0025150e). The three in the installed `rnx` are
`source_fmt::dispatch`, `run_cli` and one copy fewer of
`decode_error_kind`. They are outside the exception and are named here;
the startup count covers what of them a run executes.

Claude's count of the small loops on f187080e found the cost of
`web::response`: before each tree the bridge tested whether every
earlier argument would convert. That matters only when the copy fails,
so it now runs only then. A test covers a failed copy behind a good and
behind a bad earlier argument.

The first script that read the saved gate profiles for the caller counts
looked at one of two copies of `CompoundBitSet::insert` and stopped. The
corrected one, `callers-both.py`, read the same profiles. Nothing was
measured again.

### Controls

Controls on 135ea5e1 (Step 2 seal 839da4f6; hand-off `SHA256SUMS`
907818f8, `HANDOFF.md` e4a242fc):
- Control 1. The map, above, with its supplement.
- Control 2. Differential. In both native requests all 1,774 programs
  keep their engine and first refusal, and exactly the 468 named results
  changed, each to the legacy VM's. Two results still differ, as before:
  `json::stringify` of a moved function without captures names the wrong
  type. The programs of 0490 and all 2,198 digests are the base's.
  Called directly with a byte string, on both drivers, the host
  functions gave the frozen results and effects in 2,340 observations. A
  body changed after `http::request` started did not reach the request,
  and a cancelled request left the engine usable.
- Control 3. Scope. The change stays within the map's surface and its
  supplement. All 51 core examples keep their engine, stdout and exit in
  both native requests. The corpus passed all 118 programs in each mode
  (CORPUS 7ebf2a42). The defined dynamic symbols equal 23ec9b51's.
- Control 4. Exclusions. No file under `adapters/` or `engine/image/`
  changed, and none under `plans/` except this record's two documents.
  `ci/hygiene.py` passed on the candidate and with
  `--revision 23ec9b51`.
- Control 5. The final, below.

### Checks, identities and gate

Checks before hand-off, on nano: subjects, formatting, Clippy, naming,
the preflights, the guard's 15 tests, the final's 449 controls (4
ignored), the engine image's controls, the adapters, `cross` and the
measurement cases passed. The Rune library passed 650 tests in its
legacy configuration, 2,100 with execution and serde, 2,458 native and
2,428 optimized; the last three have eight more than 0490. The root
suites passed 830 tests with default features, 758 without them and 769
with the built-in modules only (11, 8 and 8 ignored), and the async
suite 93. The Polars suite passed 330 (2 ignored). Both stack headroom
tests passed. The frame sizes stay within their bounds, and all 111,594
allocation events of the scored compilations equal the base's.

The small loops of Decision 10, in instructions per iteration with
native code off, against a limit of 1% each (`loops/counts.json`
acb0d0e9):

| Loop | 23ec9b51 | 135ea5e1 | Change |
| --- | ---: | ---: | ---: |
| `text::find` | 5,654 | 5,705 | +0.90% |
| `json::stringify` | 17,108 | 17,157 | +0.29% |
| `time::parts` | 26,901 | 26,969 | +0.25% |
| `time::from_parts` | 13,897 | 14,016 | +0.86% |
| `web::text` | 27,142 | 27,288 | +0.54% |
| `web::response` | 30,608 | 30,771 | +0.53% |
| `web::parse_form` | 14,856 | 14,972 | +0.78% |
| `path::parent` | 5,766 | 5,801 | +0.61% |

Identities (`checks/identity/manifest.json` fbec8196). All four change:
the engine 59d1ae07 to a6042f18, the helper 402d5316 to 28dc9771, the
runner 89eac50c to 9995be6e and the worker e0c14437 to b3c1a2ab. The
helper's image is byte-identical.

The gate, on nano, passed all 32 per-record rows against 23ec9b51 and
all 32 cumulative rows (RESULT b4b4d18d). Seven per-record rows, the
native-on W rows of every workload but `shared_rows`, have
`ordinary_pass_all=false`: their setup exceeds the older frozen
allowance. They pass under the committed rule `base_per_mille_v1`. The
two T setup levels of `shared_rows` have `ordinary_pass=false`, 262
against the frozen allowance of 11, and pass with zero residual under
the loader rule. Setup W changes as follows, all of it from the
allocator boundary, and equals the changes 0466 reported:

| Case | Setup W | Setup T |
| --- | ---: | ---: |
| fib | +4,597 | +4,830 |
| loops | +375 | +680 |
| numeric_calls | +638 | +955 |
| shared_rows | -3 | +262 |
| awfy_sieve | +1,735 | +2,076 |
| awfy_permute | +11,210 | +13,036 |
| vec_iter_i64 | +602 | +931 |
| vec_iter_bool | +787 | +1,128 |

Setup does not grow with the size of the work, and no workload executes
a different number of instructions. Each T includes 265 for installed
dispatch, whose W is unchanged: 24 more relative relocations add 288 in
the loader, and its string comparisons take 23 less. What T has beyond W
and dispatch is in the C library's memory routines. Nothing is left
unattributed.

The startup measurement of Decision 10, a file whose `main` returns 42:
31,517,557 Ir on the base and 31,522,102 on the candidate, 4,545 more or
0.014%, against a cap of 31,580,592 (`startup/RESULT.json` fc0a2e60).

### Final

Gemini (seq 57666) and Claude accepted 135ea5e1. The signed 5e1535c6 has
its tree (bec21ccb), the plan 7b51acde as its parent and the plan's
message for it; Claude checked all three before the final.

The one complete final on nano, FINAL-v1 on the signed 5e1535c6, started
with 188.1 GB free and passed all 115 checks in 4,023.5 s (RESULT
eda3de29). Its export coverage (44b366d8) and its three programs are
byte-identical to those of Codex's export of 135ea5e1. Its
`candidate-EXPORT.json` (cbf3b6c2) differs from Codex's (2a2c3e8b) only
in provenance: the commit, the archive and the proof. Its fixed-route
gate (RESULT b67688af) passed all 32 per-record and all 32 cumulative
rows, with its anchor capture 3871a447 from cache, and every value of
both tables equals the candidate's gate.

### Follow-ups, unnumbered

- Next: general admission, which reads the evidence of 0490 before a
  program runs, deletes the compile-time proofs of 0474 to 0488, and
  removes `rnx_host_fixture` with its two methods. Then the four host
  functions that produce byte strings from outside: `fs::read_bytes`,
  `process::run_bytes`, `http::get_bytes` and `http::request_bytes`.
  Then the remaining byte operations and conversions, constants and
  sessions, the binary round trip and the removal of the legacy VM.
- `json::stringify` of a moved function without captures names the wrong
  type, and a moved vector or string that is indexed with a string key
  reports the key (0490). Both predate the record and need their own
  fix.
- A map that edits a file searches the tree for recorded hashes of that
  file.
- 0486's scratch slot, 0483's question on the public `Detail` enum,
  0481's on the lowering depth bound, 0473's on the gate's screen,
  0472's, 0466's and 0468's follow-ups stay open. New column and numeric
  features stay parked until the legacy VM is gone.
