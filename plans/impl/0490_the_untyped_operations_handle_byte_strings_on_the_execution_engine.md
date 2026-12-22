# Implementation plan 0490: The untyped operations handle byte strings on the execution engine

Plan: plans/adr/0490_the_untyped_operations_handle_byte_strings_on_the_execution_engine.md.

## Steps

1. Map on the published base 8a47518c, read-only, with everything
   Control 1 asks for. Both reviewers accept it before any edit. The map
   and its hash stay in scratch.
2. The operations of Decision 2 and their certificates, one unsigned
   commit on the plan. Before the commit, every added or changed test
   and the tests beside them pass on the development build. A mistake in
   an added test's fixture is then corrected without a stop if the
   product, the map and every assertion stay as strong, and the hand-off
   lists it. On nano, stopping at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight and `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each;
   - the differential, the compiled-code digests, the engine tests, the
     context tests, both stack headroom tests, the frame bounds and the
     allocation comparison;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, the root suites, the final's controls, the
     engine image's controls, the adapters, `cross` and the measurement
     cases;
   - a compile-only sweep of every configuration the final builds for a
     touched package, with dependency info, that covers every touched
     Rust file.
3. On the exact unsigned candidate, on nano: Controls 3 and 4, the
   identities, the gate, the startup measurement of Decision 5 and the
   corpus. Commands and output hashes are kept for the Results. No log
   is overwritten: each step writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each gate difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. The engine's own operations now handle byte strings:
length, push, indexed reads with an integer or a range, indexed writes,
clone, comparison, sorting and formatting give the legacy VM's result,
error, position and effects on fixed and on sliced execution. As
planned, no file changes its engine, since a file still cannot bring a
byte string to these operations. Starting `rnx` costs 0.31% more
instructions, against a limit of 0.5%. One complete final passed all 115
checks.

### Plan, map and change

Codex held the first draft, be250ba3 (seq 57274), on the order of a
compound write, the errors of a moved read, the scope of a rollback and
the meaning of compiled code. Codex and Gemini accepted the second,
cff1ab5d (seq 57286 and 57290).

The map (Step 1) has the ID 8d28b113, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is f23010b5. Claude and Gemini accepted it (seq 57298 and
57302). It marks 39 instructions in both drivers and freezes 278 cases
with their results from the forced legacy oracle
`legacy_file_oracle_stock`. Of these, 263 compile as helpers and are
engine tests, and 15 refuse and are route controls. It also freezes
2,345 programs per native request on 8a47518c, the digests of 2,198
compiled programs, and the base's startup count. Three more cases with a
byte string as the argument of a string's operation were frozen at
Claude's request (3578762b).

The change, signed as ff0529b4 (tree cafd000b), touches 15 files besides
this document, with 1,329 lines added and 39 removed:
- `heap/literal_bytes.rs` holds the byte forms of push, integer reads,
  writes, range reads and copies. The private byte instructions share
  them where the work is the same.
- `heap/indexing.rs`, `cloning.rs`, `comparison.rs`, `method_cmp.rs`,
  `formatting.rs` and `iter_terminals.rs` reach them after the type
  tests of today have failed.
- `execute.rs` and `execute/sliced.rs` let a clone and a push accept a
  byte string.
- `compile/context.rs` and `function/methods.rs` record the evidence for
  the five protocols and for the name `cmp`, in six bits. Nothing reads
  them for a route yet.
- `execution/heap/literal_bytes/tests.rs` holds ten tests. Two more, for
  the evidence, are in `compile/context.rs`.
- `tools/column/fixed_route_policy.json` and its row in
  `ci/data_consumers.json` declare the change to `invoke_args`,
  explained below.

### Stops and corrections

| Attempt | Evidence | Cause | Correction |
| --- | --- | --- | --- |
| 7b693e53 | STOP 7a5d700f | Reading the assembly showed that a range read of a vector or a string had moved out of line, against Decision 5 | `heap/ranges.rs` restored, a cold routine for byte ranges |
| c8df892b | STOP 147be03b | The gate refused to start, since the source change to `Executor::invoke_args` was not declared | One declaration, no change to Rust code |
| c4f93f2b | Hand-off 7c8752d8 | Passed | Signed as ff0529b4 |

Every automated check had passed on 7b693e53. Claude then counted
instructions in small loops, with native code off. A range read cost 38
to 62 more per iteration, or 1.5% to 1.9%. On c8df892b the three range
reads, the integer read and write and three clones cost three more each,
and a push one less. This check of nine loops now runs before the long
suites (`step2b/logs/range.log`).

The gate keeps an inventory of 40 source items, and a planned change to
one must be declared with its old and new hash (ADR 0346). The map
missed this, and so did both reviewers. The supplement (6335c219; Claude
seq 57392, Gemini seq 57397) adds one entry, for
`Executor::invoke_args`, and raises the recorded size of the policy file
from 29,665 to 30,202 bytes, as 0448 did. No band, allowance or cap
changed. The controller compared all 40 items, accepted the one that
changed, and refused the same declaration with one wrong digit. The
refusal came before any measurement, so the gate has measured this
record once before the final. The six exported images of c4f93f2b equal
those of c8df892b, whose Rust results therefore stand.

Before the first commit, the development build corrected two
expectations in the added tests, the wrapper of a clone's result and the
instruction behind `{:?}`, two parameter names and some lints. It also
caught one product mistake, a clone that read the value once where the
code beside it reads it twice.

### Controls

Controls on c8df892b (Step 2 seal d4b4ed9c) and c4f93f2b (Step 2 seal
5ee939f9; hand-off `SHA256SUMS` 7c8752d8, `HANDOFF.md` 897622f9):
- Control 1. The map, above, without the declaration for the gate.
- Control 2. Differential. All 2,345 programs in each native request
  keep the base's engine, first refusal and result, and all 2,198
  digests are the base's. The 263 helpers give the frozen results on
  both drivers; the async ones run on the sliced driver only, which they
  need.
- Control 3. Scope. The change stays within the map's surface and its
  supplement. All 51 core examples keep their engine, stdout and exit in
  both native requests. The corpus passed all 118 programs in each mode
  (CORPUS c3190280). The defined dynamic symbols equal 8a47518c's.
- Control 4. Exclusions. No file under `src/` changed, and none under
  `plans/` except this record's two documents. `ci/hygiene.py` passed on
  the candidate and with `--revision 8a47518c`.
- Control 5. The final, below.

Of the 263 results in the test table, 250 equal the frozen output as
printed. The other 13 differ only in the layer that prints. A file
prints the type of an `Ordering` where the test sees its value (seven
cases). The command line rewords the message for a missing method
(five). A file result unwraps an outer `Ok` (one).

Claude also ran 1,468 programs in both native requests on the release
builds of the base and the candidate, against the forced legacy oracle.
Engine and first refusal equal the base's in every case. Apart from
printed addresses and random hashes, the results are the oracle's, with
one exception that the base shares: a moved vector or string that is
indexed with a string key reports the type of the key, and the legacy VM
reports the move. The differential froze the same two cases.

### Checks, identities and gate

Checks before hand-off, on nano: subjects, formatting, Clippy, naming,
the preflights, the guard's 15 tests, the final's 449 controls (4
ignored), the engine image's controls, the adapters, `cross` and the 155
measurement cases passed. The Rune library passed 650 tests in its
legacy configuration, 2,092 with execution and serde, 2,450 native and
2,420 optimized; the last three have 12 more than 0489. The root suites
passed 830 tests with default features, 758 without them and 769 with
the built-in modules only (11, 8 and 8 ignored), and the async suite 93.
The Polars suite passed 330 (2 ignored). Both stack headroom tests
passed. The six frame sizes and all 111,594 allocation events of the
scored compilations equal the base's.

Identities (`checks/identity/manifest.json` 79cc5373). All four change:
the engine 3ef05c31 to 59d1ae07, the helper a222ec86 to 402d5316, the
runner ea0384ed to 89eac50c and the worker c1915d48 to e0c14437. The
helper's image is byte-identical. Of the 1,274 scored bodies, eight
changed, and the map names all eight: five instances of
`Executor::invoke_args`, `Store::clone_leaf`, `Store::dynamic_get` and
`Store::dynamic_set`. The three others it named did not change.

The gate, on nano, passed all 32 per-record rows against 8a47518c and
all 32 cumulative rows (RESULT 5d8a04cd). No row has
`ordinary_pass_all=false`; the two native-on setup levels of
`shared_rows` have `ordinary_pass=false`, 44 against the frozen
allowance of 11, and pass on the frozen check with zero residual under
the loader rule. Every execution difference comes from the instructions
of `invoke_args` itself, with equal calls. With native code off, `fib`
rises most, by 35,423 instructions or 0.12%, and four of the eight
workloads fall. With native code on, no workload executes more.
Installed dispatch W stays at 14,880 on the native-off rows, with all 74
of its allowance left. Installed dispatch T rises 44 net: six more
relative relocations add 72, and the loader's string comparisons take 28
less. Native-on setup T falls by 16 besides, on seven workloads, in the
C library's memory comparison. Nothing is left unattributed
(`checks/gate-attribution.json` fb3d1943).

The startup measurement of Decision 5, a file whose `main` returns 42:
31,420,451 Ir on the base and 31,517,557 on the candidate, 97,106 more
or 0.31%, against a cap of 31,577,553 (`startup/RESULT.json` 9405bd5f).
The launcher takes 3,727 of the difference and the engine 93,379.

### Final

Gemini (seq 57423) and Claude accepted c4f93f2b. The signed ff0529b4 has
its tree (cafd000b), the plan cff1ab5d as its parent and the plan's
message for it; Claude checked all three before the final.

The one complete final on nano, FINAL-v1 on the signed ff0529b4, started
with 177.5 GB free and passed all 115 checks in 3,973.8 s (RESULT
e0942dd5). Its export coverage (3dcc3177) is byte-identical to that of
Codex's export of c4f93f2b. Its `candidate-EXPORT.json` (c9528167)
differs from Codex's (da271571) only in provenance: the commit, the
archive and the proof. Its fixed-route gate (RESULT 7e5fe657) passed all
32 per-record and all 32 cumulative rows, with its anchor capture
3871a447 from cache, and every value of both tables equals the
candidate's gate.

### Follow-ups, unnumbered

- Next: the host functions that take or return byte strings. Then
  general admission, which reads the evidence recorded here before a
  program runs and deletes the compile-time proofs of 0474 to 0488. Then
  the remaining byte operations and conversions, constants and sessions,
  the binary round trip and the removal of the legacy VM.
- A moved vector or string that is indexed with a string key reports the
  key and not the move. This predates the record and needs its own fix.
- A map that edits an item in the gate's inventory lists the declaration
  it needs.
- 0486's scratch slot, 0483's question on the public `Detail` enum,
  0481's on the lowering depth bound, 0473's on the gate's screen,
  0472's, 0466's and 0468's follow-ups stay open. New column and numeric
  features stay parked until the legacy VM is gone.
