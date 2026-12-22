# Implementation plan 0488: Byte strings nested in a file's result run on the execution engine

Plan: plans/adr/0488_byte_strings_nested_in_a_file_result_run_on_the_execution_engine.md.

## Steps

1. Map on the published base 92e96eab, read-only, with everything
   Control 1 asks for. Both reviewers accept it before any edit. The map
   and its hash stay in scratch.
2. One printing path, one unsigned commit on the plan: the map applied,
   the removals of Decision 1 included. On nano, in this order, stopping
   at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight and `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each that the map did not name;
   - the differential, the execution-only tests, both stack headroom
     tests, the frame bounds and the allocation comparison;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, the root suites, the final's controls, the
     engine image's controls, the adapters, `cross` and the measurement
     cases;
   - a compile-only sweep of every configuration the final builds for a
     touched package, with dependency info, that covers every touched
     Rust file.
3. On the exact unsigned candidate, on nano: Controls 3 and 4, the
   identities, the gate, the printing measurement of Decision 6 and the
   corpus. Commands and output hashes are kept for the Results. No log
   is overwritten: each step writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check, the attribution of each gate difference and the list
   of moved tests.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. A synchronous file whose result nests byte strings in
tuples, vectors, objects, `Some`, `Ok` or `Err` now runs on the
execution engine, an outer `Err` included. Every file result prints
through the one ordinary printer, which recognizes a live byte value at
run time and borrows its bytes. The second printer for whole byte
results is deleted. Of the map's 769 programs, 466 move from the legacy
VM to execution in each native request, and every program gives the
forced legacy result. No core example moves. One complete final passed
all 115 checks.

### Plan, map and change

Gemini and Codex held the first draft, dab141d8 (seq 56823 and 56826).
The result's root had no guard against an unwinding printer, the draft
would have let a program that embeds the library keep a result holding
bytes, a standard constructor could be taken for a call of 0487's chain,
and the rendering measurement was not specific. Both accepted the
second, b537e162 (seq 56836 and 56838).

The map (Step 1) has the ID bfe23215, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is c0392948. Gemini and Claude accepted it (seq 56850 and
56856). It froze 769 programs per native request on 92e96eab with their
forced legacy results from the oracle `legacy_file_oracle_stock`: 466 to
move, 231 controls that already run on execution and 72 that stay on the
legacy VM. It predicted two shifted first refusals, 15 pinned routes
that move and no core example that does.

The change, unsigned d892409c (tree ce108518), touches the 16 files the
map names, with 2,649 lines added and 480 removed:
- `src/runner/execution.rs`, `src/format.rs`, `src/format/node.rs` and
  `src/format/execution.rs` hold the one path. The runner ends the
  lifecycle, renders the whole text, releases the root and then prints.
  A guard holds the root from completion. The test for bytes sits only
  where the printer has already found an opaque value.
- `rune/crates/rune/src/execution/execute/literal_bytes.rs` and
  `heap/view.rs` hold the sealed entry. It runs only the certified
  `main` and lends one view for one callback. `ValueView::byte_prefix`
  refuses on every other view. `FileResult`, `PreparedByteFile`,
  `file_result`, `file_bytes` and the methods that served them are gone.
- `frontend/byte_returns.rs`, `frontend.rs`, `lower.rs` and
  `lower/literal_bytes.rs` hold the admission rule of Decision 2, which
  the record for general admission is to delete.
- Five test files hold the tests. `checks/migrations.tsv` lists where
  each check of the removed observer went. No test file has fewer
  assertions than before.

### Stops and corrections

Six attempts stopped before the accepted candidate. The seal is the
SHA-256 of each `STOP.sha256`:

| Attempt | Seal | Cause | Correction |
| --- | --- | --- | --- |
| Step 2, uncommitted | e7134759 | A test kept one `unwrap` too many | Test only |
| Step 2b, uncommitted | b9b73977 | Claude's review found a lost route: a script's own method named `into_bytes` whose value went into a tree fell back to the legacy VM | A method name no longer decides. Only a proven byte binding or a literal in the tree can refuse. Ten cases added |
| Step 2c, 6a045625 | 5bcb42c9 | Clippy, a needless cast in a test | Test only |
| Step 2d, 21cede78 | 20b3e803 | The naming check, a test that spelled out the command line | The shared test helper |
| Step 2e, aa2d9741 | f277b2c3 | The debug frame of `Node::shape` grew from 6,136 to 6,664 bytes | Code moved to helpers that do not recurse |
| Step 3, 8bd03c10 | 5e415dc8 | Rendering cost 1.18% more, above Decision 6's 1% | A separate borrowed form for bytes in `Shape` |

The map had missed the `into_bytes` case, and so had its reviewers. The
wrong route never changed a result. Step 2b also carried Codex's own
finding that the byte test ran for moved values, types and orderings,
which Decision 6 forbids; it now runs for opaque values only.

The rendering stop came after a passing gate. No byte test ran on that
input: the new form of `Shape` made the compiler save registers around
each value. The limit was kept, 8bd03c10 was retired unsigned, and the
checks started again on a new commit.

### Controls

Controls on d892409c (Step 2 seal 480e7595; hand-off `SHA256SUMS`
a94918fe, `HANDOFF.md` 044665eb):
- Control 1. The map, above.
- Control 2. Differential (`probe/differential.json` 4cf25f2a). In each
  native request, all 769 programs give the forced legacy exit, stdout
  and stderr on the candidate's automatic route and match the map's
  routes, and all 1,554 predicted front-end results match. The two
  predicted shifts are the only ones, from `ByteStr` to `AsyncBlock` and
  from `ByteStr` to `FormatSpec`. The budget and interrupt cases passed
  (`probe/boundary.json` cbb60a0b). On fixed and sliced execution, the
  tests show one store entry behind every leaf of the same bytes, a view
  that borrows the stored bytes, and a store back at its earlier count
  after success, a depth error, an unwinding observer, a result dropped
  unread and a halt before, between and after the elements. A cycle's
  entries stay until the store closes and are gone after that. An
  ordinary view refuses the byte access.
- Control 3. Scope. All 51 core examples keep their engine, stdout and
  exit in both native requests, 15 on execution and 36 on the legacy VM
  (`step3/core.tsv` cddfe698). The corpus passed all 118 programs in
  each mode (CORPUS ee805ae3). The defined dynamic symbols equal
  92e96eab's.
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate and
  with `--revision 92e96eab`.
- Control 5. The final, below.

Claude also ran 111 more programs against the forced legacy oracle built
beside the candidate, in both native requests, and Codex 24 at the
preview's depth limit. All gave the oracle's stdout, stderr and exit,
and no program that runs on execution on 92e96eab lost its route.

### Checks, identities and gate

Checks before hand-off, on nano, on d892409c: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), the engine image's controls, the adapters, `cross` and the 155
measurement cases passed. The Rune library passed 650 tests in its
legacy configuration, 2,074 with execution and serde, 2,432 native and
2,402 optimized, the same counts as 0487, since the new checks extend
existing tests. The root suites passed 829 tests with default features,
757 without them and 768 with the built-in modules only (11, 8 and 8
ignored), two more each, and the async suite passed 93, one more, all as
the map predicted. The Polars suite passed 330 (2 ignored). The naming
recount equals the committed 4,123 keys, and no Miri pin changes. The
compiler's dependency files list all 16 touched files across 37 recipes
(`coverage/RESULT.json` d40ef042).

Both stack headroom tests and the depth sweep passed. In debug builds
the frame of `Node::shape` is 5,592 bytes against 6,136 on the base, and
that of `Renderer::node` 1,992 against 2,200. The allocations of the
map's compilations equal the base's event for event (ac5875ef). On
programs of 4,000 elements, a byte-free chain of names took 41.9 ms
against 41.6 in development builds, and 4,000 pushes to one byte string,
the slowest case, 678 against 614.

Identities (`checks/identity/manifest.json` 85441e56). All four change,
as the map predicted: the engine b27ae346 to 3c094e88, the helper
a6413ab7 to 8cc4c2ad, the runner e183a12e to 23cbd7ac and the worker
ce5abce2 to 337b83dd. The scored bodies are the base's, except that one
ordinary function, `run_sync`'s instance in the runner, has a new
closure number with identical normalized instructions. The six changes
the parked port had made to the installed client did not occur.

The gate, on nano, passed all 32 per-record rows against 92e96eab and
all 32 cumulative rows (RESULT 41ee25b6). No row has
`ordinary_pass_all=false`; the two native-on setup levels of
`shared_rows` have `ordinary_pass=false`, 185 against the frozen
allowance of 11, and pass on the frozen check with zero residual under
the loader rule. No W, execution or growth count moves, and installed
dispatch W stays at 14,880 on the native-off rows, with all 74 of its
allowance left. Installed dispatch T rises 185 net: 11 more relative
relocations in the installed image add 132 and the loader's string
comparisons 53. Native-on setup T moves between -1,577 and +54, all of
it in the C library's memory and string routines, with equal calls.
Nothing is left unattributed (`checks/gate-attribution.json` c16cb028).

Rendering a vector of 100,000 integers costs 59,504,843 Ir against
59,404,834, 0.168% more, against a limit of 1% (`checks/render.json`
70b2882e). It is one more instruction for each integer, 61 against 60.
Before the commit Codex had read that path as 60 from the disassembly
and corrected it at hand-off.

### Final

Gemini (seq 57009) and Claude accepted d892409c. The signed 6922227a has
its tree (ce108518), the plan b537e162 as its parent and the plan's
message for it; Claude checked all three before the final.

The one complete final on nano, FINAL-v1 on the signed 6922227a, started
with 251.1 GB free and passed all 115 checks in 3,956.9 s (RESULT
7fe022b1). Its export coverage (2fa28e01) is byte-identical to that of
Codex's export of d892409c. Its `candidate-EXPORT.json` (4f1b55fd)
differs from Codex's (daee0cdb) only in provenance: the commit, the
archive and the proof. The engine, helper and installed exports are
byte-identical. Its fixed-route gate (RESULT 11a0df9e) passed all 32
per-record and all 32 cumulative rows, with its anchor capture 3871a447
from cache, and every value of both tables equals the candidate's gate.

### Follow-ups, unnumbered

- Next: the method tables that let `Bytes` be a receiver without moving
  an existing method's route (Gemini, seq 56803). Then the run-time
  operations with general admission, which deletes the admission rule of
  this record and the compile-time proofs of 0474 to 0487 as they fall
  out of use. Then the remaining byte operations and conversions,
  constants and sessions, the host boundary, the binary round trip and
  the removal of the legacy VM.
- No record on the codegen policy of the client's root crate is needed.
  This record changed four files under `src/` and passed the gate, so
  0487's follow-up on it is closed.
- 0486's scratch slot, 0483's question on the public `Detail` enum,
  0481's on the lowering depth bound, 0473's on the gate's screen,
  0472's, 0466's and 0468's follow-ups stay open. New column and numeric
  features stay parked until the legacy VM is gone.
