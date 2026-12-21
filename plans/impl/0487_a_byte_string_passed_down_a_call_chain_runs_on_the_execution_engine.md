# Implementation plan 0487: A byte string passed down a call chain runs on the execution engine

Plan: plans/adr/0487_a_byte_string_passed_down_a_call_chain_runs_on_the_execution_engine.md.

## Steps

1. Map on the published base 72c29817, read-only, handed over for review
   before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change may
     touch, which functions the scored programs execute, and how the
     change stays out of them, with no file under `src/`;
   - how the proof finds each chain over the whole file in any compile
     order, matches each call to its emitted call, argument slot and
     callee binding, finds second calls, function values, dead calls and
     cycles, specializes nothing before the chain is proven, keeps a
     refused chain's first refusal and closes helpers to direct entry;
   - how the parameter holds the caller's entry and how each entry is
     released;
   - the legacy VM's behavior for each case of Decision 3, from the
     base:
     - each error's exact message and location;
     - the exact bytes of stdout and stderr;
     - both first refusals of each shifted case;
     - the entries, owners and releases the execution-only tests of
       Decision 5 expect;
   - the differential's cases with their forced legacy results on the
     base, or for frontend negatives their first diagnostics, expected
     candidate routes and reasons, and the budget and interrupt cases
     with their pass rules;
   - every pinned test and fixture whose route changes, including
     programs that shell scripts, C tests and Python tools generate;
   - the compile-time allocation comparison of Decision 6 and its
     inputs;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, development compilation and the exact exports come first, then
   the screen of Decision 6 on those exports. Only if the screen passes
   do these run:
   - formatting, Clippy, the guard's tests, the preflight and
     `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs for
     it, the root suites, the final's controls, the engine image's
     controls, `cross` and the measurement cases.

   Both stack headroom tests and the compile-time allocation comparison
   of Decision 6 pass before the suite. A compile-only sweep of every
   configuration the final builds for a touched package, with dependency
   info, covers every touched Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 4, the
   identities, the gate and the corpus. Commands and output hashes are
   kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. In a synchronous file, a byte-string literal or a
proven byte local passed down one chain of script helpers now runs on
the execution engine. The last helper may read the length, read an
index, push, or return the bytes as the file's result. The parameter
names the caller's bytes, as on the legacy VM: nothing is copied, and
the caller sees every push. Of the differential's 299 programs, 163 move
from the legacy VM to execution in each native request, and every
program gives the forced legacy result. No core example moves. One
complete final passed all 115 checks.

### Plan, map and change

Codex's survey (`REPORT.md` 715e2af0, seq 56517 and 56524) and Gemini's
(seq 56514) scoped the record. Gemini and Codex held the first draft
(seq 56537 and 56540) for a missing rule on alternate returns, a loose
definition of an integer literal and factual errors. Both accepted the
second, 76484063 (seq 56549 and 56552).

The map (Step 1) has the ID a148d1ec, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is cd6014d0. Gemini and Claude accepted it (seq 56567 and
56574). It froze 299 programs per native request on 72c29817 with their
forced legacy results from the oracle `legacy_file_oracle_stock`: 163 to
move, 16 controls that already run on execution and 120 that stay on the
legacy VM. It predicted two shifted first refusals, five pinned routes
that move and no core example that does.

The change, unsigned 127f0702 (tree f7a93550), touches the 11 files the
map names, with 3,441 lines added and 38 removed, and no file under
`src/`:
- `rune/crates/rune/src/execution/frontend/byte_returns.rs` (+901) holds
  the proof. It records each possible chain while the functions compile,
  in any order. When the file is complete it walks the chain from
  `main`, matches each call, argument slot and use of the parameter to
  the emitted code, and checks every emitted call in the file for a
  caller it does not know. Only then does it replace the helper's
  generic length, read and push with the byte forms. If any step fails,
  the program keeps its first refusal and nothing is specialized.
- `rune/crates/rune/src/execution/lower.rs` and `lower/literal_bytes.rs`
  report the emitted sites to the proof. `frontend.rs`, `code.rs`,
  `compile/compile.rs`, `function/methods.rs` and `indexing/index2.rs`
  carry the hooks, which do nothing in a file with no byte string.
- `tests/routing_paths.rs`, `tests/async_execution.rs` and
  `heap/literal_bytes/tests/returns.rs` hold the tests.

There is no new opcode, private encoding or error detail: the byte forms
are those of 0474 to 0485. A helper that pushes reserves one more slot,
for the push's unit result.

### Seven candidates

Six candidates stopped in Step 2, before any gate, and each was replaced
by one commit on the same plan and map. None changed a prediction. The
seal is the SHA-256 of each `STOP.sha256`:

| Candidate | Seal | Cause | Replacement |
| --- | --- | --- | --- |
| 4f3fcd11 | 1562cfe3 | `- 1`, with a space, was not taken as an integer literal | Skip the space after one minus |
| a1f7579a | 64a6f22d | The proof refused a push of a negated literal used as a value | Accept the unit write before the release |
| 3e832901 | daa7fb42 | A test's fuel bound was wrong | Test only |
| b401bff4 | 298305b2 | A test missed the debug line `rnx: result=Unit` | Test only |
| 10d48b58 | 46c1c1f2 | Clippy, `unused_unit` | One line |
| cec6e6a4 | 16728da9 | The naming check refused three local names | Rename only |

The first two were errors in the proof that refused programs the plan
admits. Neither gave a wrong result.

### Controls

Controls on 127f0702 (Step 2 seal 73717e5b; hand-off `SHA256SUMS`
24c9c708, `HANDOFF.md` d1526880):
- Control 1. The map, above.
- Control 2. Differential (`routes/RESULT.json` ff2d0396). In each
  native request, all 299 programs give the forced legacy exit, stdout
  and stderr on the candidate's automatic route, with one selection
  each, and match the map's routes, first refusals and positions. The
  two predicted shifts are the only ones: in one program from `ByteStr`
  at 102..108 to `FormatSpec` at 24..28, in the other from `ByteStr` at
  50..54 to `AsyncBlock` at 56..66. A budget of 12 halts after a prefix
  of the output, and 60, 200 and 4,000 complete. The interrupted
  asynchronous negative exits 130 after `ready`, with no second run. On
  fixed and sliced execution, the tests show one store entry shared by
  the caller's names and every parameter, one growth from 3 to 8 bytes
  charged once, and no entry or byte left after success, a run-time
  error, a frame, slot or store limit, a fuel or cancellation halt at
  each charge, a dropped slice or an unwinding observer. A helper
  refuses direct, guessed and sliced entry. Thirteen planted faults in
  the recorded proof each refuse compilation at the literal.
- Control 3. Scope (`scope.json` b468a5eb, `controls.json` 7f69f3ff).
  All 51 core examples keep their engine, stdout and exit in both native
  requests, 15 on execution and 36 on the legacy VM. The corpus passed
  all 118 programs in each mode (CORPUS c9492d7c). The defined dynamic
  symbols equal 72c29817's.
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate and
  with `--revision 72c29817`.
- Control 5. The final, below.

Claude also ran 56 more programs against the forced legacy oracle built
beside the candidate, in both native requests, with shadowed names,
closures, modules, a re-exported `main`, recursion, format
specifications, 1,000 pushes in one helper and second callers. All gave
the oracle's stdout, exit and stderr, apart from the debug line
`rnx: result=Unit` in one.

One log was lost. Step 3 reused a file name and overwrote
`logs/controls.log`, the Step 2 transcript of one test lane (3c68f818),
so the Step 2 seal no longer verifies for that file. Gemini and Claude
had each verified the whole seal before that. The lane's recorded pass
survives in `logs/suite-controls.log`, the other 412 entries verify, and
the `xtask` tests, whose detailed output only that log held, passed
again on the clean candidate (`logs/step3-xtask.log` bd625978). Codex
disclosed it at hand-off, and Gemini and Claude accepted it.

### Checks, identities and gate

Checks before hand-off, on nano, on 127f0702: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), the engine image's controls, the adapters, `cross` and the
measurement cases passed. The Rune library passed 650 tests in its
legacy configuration, 2,074 with execution and serde, 2,432 native and
2,402 optimized, the same counts as 0486, since the new checks extend
existing tests. The root suites passed 827 tests with default features,
755 without them and 766 with the built-in modules only (11, 8 and 8
ignored), two more each, and the async suite passed 92, one more, all as
the map predicted. The Polars suite passed 330 (2 ignored). The naming
recount equals the committed 4,123 keys, and all 48 Miri pins are
unchanged. The compiler's dependency files list all 11 touched files
across 37 recipes (`coverage/RESULT.json` 74a32b28). Both stack headroom
tests, the frame bounds and the nested associated-call depths passed.

Identities (`identity/manifest.json` 9128b943). All four change, as the
map predicted: the engine 92015029 to b27ae346, the helper edfc8194 to
a6413ab7, the runner 13e03f61 to e183a12e and the worker b6310a41 to
ce5abce2. The engine export changes from 9f1f26db to fba62201 and the
installed client from ee1ca736 to d7156c95; the bare helper's bytes are
unchanged at 7fff618d.

The screen of Decision 6 passed before the gate: all 1,584 engine and
277 installed bodies match 72c29817's under the approved normalizations.
The gate, on nano, passed all 32 per-record rows against 72c29817 and
all 32 cumulative rows against the anchor 48fe3b15 (RESULT 4f558331,
`D6.json` 66458b6c), with no row failing its ordinary limits.

No W, execution, growth or native-off count moves. The one scored
difference is in native-on setup, which falls 386 T at each size of
every workload, all of it in the dynamic loader. Twenty-three more
relative relocations in the installed image add 276. The loader's
mapping work falls 662, because the 4,096-byte gap between the image's
first two loadable segments, which 0486 opened, is closed again. The
libc provision was not needed, and nothing is left unattributed.

The gate does not measure compilation, so it says nothing about the cost
of the compile-time hooks; its profiles hold no compiler function at
all. The evidence for the hooks is the allocation comparison: on the
map's 108 compilations, the gate's programs among them, allocations
equal 72c29817's event for event (9c2945ab).

### Final

Gemini (seq 56748) and Claude accepted 127f0702. The signed 0a531c0e has
its tree (f7a93550), the plan 76484063 as its parent and the plan's
message for it; Claude checked all three before the final.

The one complete final on nano, FINAL-v1 on the signed 0a531c0e, started
with 299.8 GB free and passed all 115 checks in 4,238.6 s (RESULT
eda3b094). Its export coverage (89ebf1ec) is byte-identical to that of
Codex's export of 127f0702. Its `candidate-EXPORT.json` (8b0bb8da)
differs from Codex's (ae15dd88) only in provenance: the commit, the
archive and the proof. The engine, helper and installed exports are
byte-identical. Its fixed-route gate (RESULT 4bbd0f25) passed all 32
per-record and all 32 cumulative rows, with its anchor capture 3871a447
from cache, and every value of both tables equals the candidate's gate.

### Follow-ups, unnumbered

- Next: the rest of the survey's cut (B), in pieces: more than one
  parameter; `clear` and indexed writes in a helper; conversions and
  clones as arguments; an alias in a helper; binding a returned value;
  containers, captures and computed receivers; and assignment to a byte
  name under the legacy VM's order rules. Then cuts (C) and (D).
- A record on the codegen policy of the client's root crate comes before
  any record that changes a file under `src/`: bytes nested in a file's
  result, constants and sessions, and the host boundary. It moves ahead
  of the rest of cut (B) if one of those pieces needs such a change. The
  binary round trip follows, then the removal of the legacy VM.
- 0486's scratch slot and `Release` for a grouped local stay until a
  record allows routes to move at the engine's slot and code limits.
- 0483's question on the public `Detail` enum, 0481's on the lowering
  depth bound for associated-call chains, 0473's on the gate's screen
  and `Vec` `clear` and `pop`, 0472's, 0466's and 0468's follow-ups stay
  open. New column and numeric features stay parked until the legacy VM
  is gone.
