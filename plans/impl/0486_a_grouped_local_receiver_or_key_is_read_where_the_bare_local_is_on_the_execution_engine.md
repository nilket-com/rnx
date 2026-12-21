# Implementation plan 0486: A grouped local receiver or key is read where the bare local is on the execution engine

Plan: plans/adr/0486_a_grouped_local_receiver_or_key_is_read_where_the_bare_local_is_on_the_execution_engine.md.

## Steps

1. Map on the published base 4d5d664c, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch, which functions the scored programs execute, and how
     the change stays out of them;
   - every lowering site that defers a bare local's read, receivers
     and keys alike, the packed array's own receiver and key handling,
     which of them a grouped local misses today, the read and store
     order of each after the change, and how the depth limit is kept;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, with each error's exact message and location, the exact
     bytes of stdout and stderr, and the base's execution result for
     each case that differs;
   - the differential's cases with their forced legacy results on the
     base, expected candidate routes and reasons, and the budget and
     interrupt cases with their pass rules;
   - every pinned test and fixture whose expected result changes,
     including programs that shell scripts, C tests and Python tools
     generate;
   - the compile-time allocation comparison of Decision 6 and its
     inputs;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's tests, the preflight and
     `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the final's controls, the engine image's
     controls, `cross` and the measurement cases.

   Both stack headroom tests and the compile-time allocation comparison
   of Decision 6 pass before the suite. A compile-only sweep of every
   configuration the final builds for a touched package, with
   dependency info, covers every touched Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 4, the
   identities, then the screen of Decision 6 on the exact exports,
   and only if it passes, the gate and the corpus. Commands and
   output hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of each per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
7. After the first final failed (Problem 4): one unsigned commit on
   the amended plan, with the reviewed tree f368e143 plus Decision 9
   in `tools/column/memory_live.py` and
   `tools/column/test_memory_resources.py`. On nano, these pass under
   the final's real recipe: the final's full controls, the tools'
   tests, formatting, the preflight and
   `ci/commit_subjects.py --development`. Then Control 6 runs on the
   exact candidate. If no identity input changes, the identities,
   gate and corpus of f368e143 stand, and the hand-off shows this;
   otherwise they run again. Review and signing follow step 5, then
   one complete final on nano.

## Results

Outcome: accepted. On the execution engine, a local wrapped in any
number of parentheses is now read where the bare local is read: after
the later operands, as the receiver of an index read, as the receiver of
the target of an indexed, field, tuple index or object index assignment,
and as the key of an indexed assignment, compound forms included, on
vectors, objects, tuples, script structs, tuple structs and packed
arrays. On 4d5d664c, 321 of the differential's 632 programs gave a
result other than the legacy VM's in each native request; all 321 now
give the legacy result, and no route, first refusal or core example
changes. The only product change is in
`rune/crates/rune/src/execution/lower.rs`. The record's first complete
final failed one check, the live cache fixture among the final's own
controls, when reclaim on the busy host left it short of its
precondition; the product took no part. Decision 9 repaired the fixture,
and the second complete final, on the repaired candidate, passed all 115
checks.

### Map and change

Codex's review of a withdrawn first draft of this number, which planned
byte strings nested in a file's result, found the bug with the forced
legacy oracle (seq 56196). The first draft of this plan covered grouped
receivers only; Codex and Gemini held it (seq 56218 and 56221) for
grouped keys, packed arrays, script structs and tuple structs, the depth
limit and the byte forms that already run, and both accepted the second
(seq 56233 and 56231).

The map (Step 1) has the ID df19a247, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is f6031494. Claude and Gemini accepted it. It found the cause
in `assignment_operand`, which seven lowering sites call for the
receiver of an index read, the receivers and keys of indexed
assignments, and the receivers of field and tuple assignments, simple
and compound. It passed a bare `Variable`'s slot to the consuming
instruction, so the read happened after the later operands, but lowered
every other expression, a `Group` of the same local included, through
the ordinary path, which copied the local into a scratch slot before
those operands ran. The map froze 632 programs per native request on
4d5d664c, each with its forced legacy result from the oracle
`legacy_file_oracle_stock`: 617 select execution and 15 the legacy VM.
Of the 617, 252 gave the wrong output, 42 succeeded where the legacy VM
fails and 27 failed where it succeeds, the same 321 in each request; the
other 296 and the 15 fallbacks already agreed. No ungrouped form
differed. The map found no existing test or fixture that pins a result
this record changes.

The change, unsigned a7318a84 (tree f368e143), touches four files, with
1,767 lines added and 8 removed:
- `rune/crates/rune/src/execution/lower.rs` (+43, -8):
  `assignment_operand` now asks `assignment_local` whether its operand
  is a local inside groups, walking them without recursion or allocation
  and counting each against the lowering's depth bound, so at the bound
  it returns nothing and ordinary lowering reports the same `DepthLimit`
  at the same span; `assignment_slot` then resolves the local's own slot
  for the consuming instruction. Two comments now say "the reference"
  and "a local" in place of "Stock" and "a bare local".
- `rune/crates/rune/src/execution/tests/frontend.rs` (+279): the
  execution-only tests.
- `tests/routing_paths.rs` (+1,401) and `tests/async_execution.rs`
  (+44): the differential, the work boundary and the interrupt.

One deliberate leftover stays in the lowering. For a grouped local,
`assignment_slot` still reserves the scratch slot that the old copy used
and emits a `Release` on it where the copy was. The scratch slot holds
only `()` or a leftover scalar and owns no store entry, so the `Release`
frees nothing; it keeps the slot count, the code length, the charge
positions and the compile-time allocations exactly as they were, so no
program near the engine's slot or code limit changes its route. No
opcode, private encoding, error detail, runtime or store behavior
changes.

### Controls

Controls on the unsigned a7318a84 (hand-off `SHA256SUMS` 7fa462c5,
`HANDOFF.md` 937cd256, `scope.json` af14773b, `controls.json` 8d3b01a7,
`routes/RESULT.json` 6d750b1d):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 632 programs give
  the forced legacy exit, stdout and located stderr on the candidate's
  automatic route, with one debug selection each and the base route, and
  the first refusals and positions match the map on file and generic
  compilation. The cases cross each shape, a vector, an object by index
  and by field, a tuple, a script struct, a tuple struct and a packed
  array store, with simple and compound assignment, receiver and key
  depths of zero to three groups, and a rebinding of neither, either or
  both in the key and the value, with output in both showing their
  order; read-only indexing; programs without a rebinding; loops,
  helpers, closures and asynchronous functions; moved aliases, moves in
  the value and recovery by a rebinding in the key or the value; string
  keys and shadows; string and vector ranges; a vector that becomes an
  object in the key; and `break` and `continue`. Among them, the
  compound form with both grouped, `(x)[(k)]+=...` rebinding both, gives
  `(7, 17, 1, 2)`; a packed array store with a rebound grouped key gives
  `(1, 9, 1, 9)`; a simple object assignment by field or index inserts a
  missing key, while the compound form reports the legacy missing-field
  error, both when neither object has the key and when only the original
  has it; and wrong types, shorter containers, missing reads, changed
  key types and range errors give the legacy error at its location.
  Controls keep the legacy result they already had: grouped method
  receivers, which read the receiver early, grouped field and tuple
  reads, binary operators, computed targets and keys, `{k}` and `k+0`
  among them, and the grouped byte-string read and store that already
  run. Five `ByteStr` negatives and seven `Variable` refusals of packed
  array receivers that an operand rebinds keep their routes and
  refusals. With 126 groups the read, the store and the key run on
  execution; with 127 each keeps `DepthLimit` at its recorded span. On
  fixed and sliced execution, the tests compare bare and grouped forms
  through `invoke` and `start_sliced` for results, located failures and
  cleanup, with a live alias, a sole owner replaced during the operand,
  a moved alias repaired by rebinding and retained string keys, and
  count strong references, live entries and payload bytes before and
  after: the deferred local is never retained early, every entry is
  released after every exit, and a store sized for the bare form's
  minimum succeeds for the grouped form too. Charges forced inside the
  key and the value, at fuel zero and one, with cancellation at the
  first and second charge, and with slices of one, resumed, cancelled
  and dropped, give one effect sequence on completion, only the
  completed prefix on early exit and no writes after a failure. At a
  budget of 12 work units the automatic run halts after the line `10`,
  and at 60, 200 and 4,000 it ends with the legacy result `9`, where
  4d5d664c ended with `2`; each run keeps 0470's prefix rule against
  forced legacy. The interrupt file, waiting in the value of a grouped
  object assignment with a string key, exits 130 with `ready` on stdout
  and `interrupted` on stderr in both requests and on both routes.
- Control 3. Scope. The product change stays within the map's lines of
  `lower.rs`. All 51 core examples keep their engine, stdout and exit in
  both native requests, 15 on execution and 36 on the legacy VM. The
  corpus passed all 118 programs in each mode (CORPUS e7d1a62e). The
  engine's seven, the helper's one and the installed client's zero
  defined dynamic symbols equal 4d5d664c's.
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate and
  with `--revision 4d5d664c`.
- Control 5. The finals, below.
- Control 6. The fixture, below.

Claude also checked the candidate's development build against the forced
legacy oracle built beside it, outside the differential, in both native
requests: 161 programs, the probes kept from 0484 and 0485 and this
record's own, and 12 more with shadowing, a parameter, a closure, a
loop, a moved alias with and without repair, a grouped string key under
compound assignment, a negative and an out-of-range key, a moved
`String` key and an asynchronous helper. All gave the oracle's stdout,
exit and stderr, apart from the execution engine's debug line
`rnx: result=Unit`, which two of them print with `--debug-engine`.

### Checks, identities and gate

Checks before hand-off, on nano, on a7318a84: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), the engine image's controls, the adapters, `cross` and the
measurement cases passed. The Rune library passed 650 tests in its
legacy configuration, 2,074 with execution and serde, 2,432 native and
2,402 optimized, the same counts as 0485, since the new checks extend an
existing test. The root suites passed 825 tests with default features,
753 without them and 764 with the built-in modules only (11, 8 and 8
ignored), two more each, and the async suite with the REPL under test
support passed 91, one more, as the map predicted. The Polars suite
passed 330 (2 ignored). The naming recount equals the committed 4,123
keys, and all 48 Miri pins are unchanged. The compiler's dependency
files list all four touched files across 37 recipes
(`coverage/RESULT.json` df0ab549).

Before the suite, compilation itself allocated exactly as on 4d5d664c:
on the map's 314 compilations, matched bare and grouped forms, the
assignment and read matrix, and the gate's programs at both sizes and
policies, both sides' allocation events equal the map's trace
(325d3291), 250,396 events in order, by operation and size. Both stack
headroom tests passed, none of the 25 measured lowering frames grew,
`assignment_operand` among them at 72 bytes, and the candidate returns
the base's result at all 261 nested associated-call depths that succeed
on 4d5d664c.

Identities. All four change, as the map predicted: the engine 5c116798
to 92015029, the helper 83d926c9 to edfc8194, the runner 1036bc64 to
13e03f61 and the worker 8dec169a to b6310a41. The engine export changes
from 5f3360f8 to 9f1f26db and the installed client from 51b55695 to
ee1ca736; the bare helper's bytes are unchanged at 7fff618d.

Before the gate, the screen of Decision 6 passed: all 1,584 engine and
277 installed bodies match 4d5d664c's under the approved normalizations,
and the client's entry choice, ordinary preparation and synchronous
closure, and the observer's preparation and closure, match. The screen's
first run read 0485's base hashes from its adapter and stopped before
comparing any body; with the adapter pointed at this map's hashes it
passed on the same exports, and no candidate was replaced. The gate, on
nano, passed all 32 per-record rows against 4d5d664c and all 32
cumulative rows against the anchor 48fe3b15 (RESULT 20970835), with all
40 fixed selectors unchanged (`D6.json` 6775a279).

No W, execution, growth or native-off count moves, and every inner count
is unchanged at both sizes; the 96 inner anonymous addresses move down
one page with equal counts. The one scored difference is in native-on
setup, which rises 674 T at each size of every workload, all of it in
the dynamic loader. One more relative relocation in the installed image
accounts for 12, in `_dl_relocate_object_no_relro`. The other 662 is the
loader's mapping work: the installed image's first two loadable
segments, adjacent on 4d5d664c, now have a 4,096-byte gap between them,
so `_dl_find_object_from_map` is called seven times from
`_dlfo_process_initial` instead of five, and once fewer from
`_dl_find_object_init`, with `_dlfo_sort_mappings` +320,
`_dlfo_process_initial` +230, `_dl_find_object_from_map` +119,
`_dl_find_object_init` -1 and `dl_main` -6. The dispatch profile shows
the same: dispatch W falls 6 and its subtracted stack query 6, and
dispatch T falls 1,508 and the query 2,182, because the thread attribute
query reads 51 lines instead of 52, leaving only these loader functions
after the addresses are aligned. The attribution's first reader modeled
relocation and string comparison only and stopped at
`_dl_find_object_from_map`; it was extended to the loader's mapping
functions and rerun on the same retained profiles, with no new
measurement. The native-on setup calls into string and memory routines
match by caller, 422,464 per side in 1,920 groups. No row has
`ordinary_pass_all=false`; the two native-on setup levels of
`shared_rows` have `ordinary_pass=false`, 674 against the frozen
allowance of 11, and pass on the frozen check with zero residual under
the loader rule.

### Correction to 0484 and 0485

The Results of 0484 and 0485 each say that Claude probed the candidate's
development build "against forced legacy" outside the differential, with
47 and 27 programs. They were not: the option `--engine=legacy` written
after the file is an argument to the script and selects nothing, so for
every program that selected execution the probe compared the candidate
with a second run of itself. The differentials of both records ran the
forced legacy oracle and stand. Rerun with the oracle on 4d5d664c's
code, the 46 of 0484's probes that Claude kept and all 27 of 0485's gave
the legacy result in both requests, apart from the debug line
`rnx: result=Unit` in two of them (seq 56199). The probes in these
Results ran the oracle.

### Signing, the first final and the repair

Gemini (seq 56268) and Claude accepted a7318a84. Before the final, Codex
removed this record's build output at Claude's request, leaving 200.5 GB
free. The signed cdac7e26 has its tree (f368e143), the plan 319c3906 as
its parent and the same message bytes; Claude checked all three before
the final.

The first complete final, on cdac7e26 (`RESULT.json` 7feecde0), stopped
after 89 checks and 3,473 s with one failure, `final-controls` (Problem
4). Its test of the real controller recipe ran the 252 Python controls,
and one failed: the live cache fixture in `tools/column/memory_live.py`,
which 0469's Decision 9 last changed, refused its precondition after its
512 MiB write. Raw headroom was 4,337.863 MiB before the write; 232.086
MiB of clean cache stayed charged, and raw headroom after it was
4,099.625 MiB, 3.625 MiB above the line. No product code took part. The
final was not rerun on the unchanged commit; as in 0469, the plan was
amended. Codex and Gemini diagnosed the failure (seq 56297 and 56304).
The third draft added Problem 4, Decision 9, the second final and
Control 6; Gemini accepted it (seq 56314), Codex held it for two factual
corrections (seq 56317), and both accepted the fourth (seq 56325 and
56326), signed as 77bf861a.

The repaired candidate, unsigned 2c8f57b9 (tree 29bc9675), is f368e143
with the plan's two documents and Decision 9: the fixture holds 928 MiB
of anonymous memory and writes one 1 GiB file, in
`tools/column/memory_live.py` and
`tools/column/test_memory_resources.py`. Its four implementation files
equal cdac7e26's, and all 808 identity inputs are unchanged, so the
identities, gate, attribution and corpus above carry over (`carry.json`
638fc01f). On nano, under the final's real recipe, the final's controls
passed 449 tests (4 ignored), the controller's 252 passed with the live
test, and the subjects, the preflight, formatting and the tools' tests
passed (hand-off `SHA256SUMS` e3d5b04a, `commands.tsv` 993f1fab).

Control 6 passed (`control6/RESULT.json` d3fc0655). The unit tests
replay the first final's two readings, which refuse before scoring as
recorded and admit one worker with the 160 MiB more that the repair
holds, and plant 128 MiB of retained cache, which admits one worker, and
none, which refuses before scoring. Live on nano, each case in one fresh
service under the real limits, the fixture's own file pages were dropped
after its sync to a target, and each case recorded what stayed:

| Fixture | Target MiB | Retained MiB | Raw headroom MiB | Outcome |
| --- | ---: | ---: | ---: | --- |
| Repair | 232 | 232.035 | 3,940.000 | One worker |
| Repair | 128 | 128.027 | 4,046.770 | One worker |
| Repair | 0 | 0.004 | 4,178.070 | Refused before scoring |
| 4d5d664c | 232 | 232.020 | 4,100.281 | Refused before scoring |

Both admissions then refused the separate 2.5 GiB allocation under their
own `memory.high`, and all four cases released their memory.

### Second final

Gemini (seq 56338) and Claude accepted 2c8f57b9. The signed 0ec4f71f has
its tree (29bc9675), the plan 77bf861a as its parent and the same
message bytes; Claude checked all three before the final.

The second complete final on nano, FINAL-v2 on the signed 0ec4f71f,
started with 198.8 GB free and passed all 115 checks in 3,957.7 s
(RESULT b869733b). The live cache fixture passed among the 252 Python
controls of the controller's own stage, and the test of the final's
controls that reruns that stage, the check the first final failed,
passed. The final's export coverage (d7ef8b38) is byte-identical to the
coverage of Codex's export of a7318a84. Its `candidate-EXPORT.json`
(52465060) differs from Codex's (edbc84ec) only in provenance: the
commit, archive, proof, trees and tools. Every other field is equal, the
engine 92015029, the helper edfc8194 and the runner 13e03f61 among them,
and the engine, helper and installed exports are byte-identical. Its
fixed-route gate (RESULT bd3ac7fd) passed all 32 per-record rows against
4d5d664c and all 32 cumulative rows against the anchor 48fe3b15, with
its capture 3871a447 from cache and all 40 fixed selectors unchanged.
Every W and T total, per record and cumulative, equals the candidate's
gate, and no row has `ordinary_pass_all=false`.

### Follow-ups, unnumbered

- Next: byte strings nested in a file's result, the first piece of the
  survey's cut (B), planned with Codex's and Gemini's reviews of the
  withdrawn draft (seq 56196 and 56203): only the outer result of a file
  unwraps; `Err` renders with the preview limits while a success renders
  whole; the nesting limit of 64 levels; `clone` as the one call
  admitted as a leaf, under 0485's rule for originals; no match
  returning its scrutinee as a leaf; only the standard `Some`, `Ok` and
  `Err` and anonymous objects; and the field names of script structs
  beside byte leaves. Then the rest of cut (B), cuts (C) and (D),
  constants and sessions, the host boundary and the binary round trip.
- The grouped scratch slot and its `Release` stay until a record allows
  routes to move at the engine's slot and code limits.
- 0483's question stays open: whether the public `Detail` enum should be
  marked non-exhaustive.
- 0481's follow-up stays open: the lowering depth bound should cover
  associated-call chains, so that a long chain gets a diagnostic instead
  of a stack overflow.
- 0473's follow-ups stay open: whether the gate should carry the screen
  and the libc provision, and `Vec` `clear` and `pop`. So do 0472's on
  direct chains, held text sources, `next` and `rev`, 0466's open
  decisions and 0468's follow-ups. Compensated summation and the 16-CPU
  kernel gaps stay parked.
