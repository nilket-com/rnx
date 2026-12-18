# Implementation plan 0464: Column preparation checks its entry without a VM

Plan: plans/adr/0464_column_preparation_checks_its_entry_without_a_vm.md.

## Steps

1. Map on the published base b4ef5a63, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - each case's outcome through `Vm::execute`, kind and payload;
   - each reachable case's result through `Kernel::prepare` and the
     Polars adapter;
   - the byte-limit sweep;
   - the inventory's rows, constructor sites and file oracles, with
     the expected candidate sets;
   - the pinning tests and their planned changes;
   - the predicted identity changes, the naming delta and the Miri
     pins.

   The expected outcomes are frozen here, before the resolver is
   shared, by a probe that does not use it. The reviewed map and
   its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the Polars adapter's tests, the
     final's controls, `cross` and the measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 7, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of each per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. Column preparation now checks its entry without a
VM. `compile` in `src/column/prepare.rs` passes the entry's hash and
input count to the new `Unit::validate_entrypoint`, which shares one
resolver, `Unit::entry_offset`, with `Vm::set_entrypoint`. The resolver
keeps the base order: a function lookup, then `check_args` for an
offset entry and `MissingFunction` for any other kind, and on a miss
`to_item`, giving `MissingEntry` by name or `MissingEntryHash` by hash.
`set_entrypoint` resets the instruction pointer, stack and frames only
after the resolver succeeds, and its five callers did not change.
Preparation no longer imports `Vm`, constructs one or pushes dummy
arguments. All 15 reachable cases keep their default-limit results,
error text included; Control 5 lists the tight limits that changed.
The routing inventory lost its `column-preparation-validation` row and
the allowed constructor in `prepare.rs`. The gate passed with its
ordinary bands. Decision 7 stops the record on executed work beyond
the shared resolver, and the dynamic loader executed 190 more
instructions at startup. Claude and Codex agreed to accept those
instructions for this record, as described below.

The map (Step 1) has the ID f6b6d917, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is d7acc20f. Claude and Gemini accepted it
before any edit. The candidate changes exactly its seven paths (410
lines added, 80 removed). Three are product files and identity inputs:
`runtime/unit.rs` and `runtime/vm.rs` under `rune/crates/rune/src`,
and `src/column/prepare.rs`. The others are `src/column/tests.rs`,
`adapters/polars/tests/column.rs`, `src/routing_inventory.rs` and
`rune/tools/xtask/manifests/native.json`.

Controls on the candidate, unsigned 100e606f:
- Control 1. The map, above. Its probe ran base `Vm::execute` before
  any resume, for 16 cases by name and by hash. The candidate's probe,
  built from the same sources and lock, gives observations and
  resource records byte-identical to the map's.
- Control 2. A Rune test checks all 16 cases by name and by hash. The
  resolver and `set_entrypoint` give the kind and payload of base
  `execute`, and `validate_entrypoint` gives them by hash.
  `set_entrypoint` sets the frozen offsets, including 4 for the
  second function of a pair. It clears a seeded stack and frame on
  success, and on failure leaves the seeded instruction pointer, stack
  and frame unchanged. Under a zero allocation limit,
  `validate_entrypoint` gives every outcome, and the absent entry by
  name fails allocating its item.
- Control 3. Through `Kernel::prepare`, the 15 reachable cases give
  the map's result: `Cause::Stock` with the same text, `row` None and
  `remaining_work` 0 for the five failures, and the same scalar and
  refusal for the ten valid entries, including an async entry and a
  body that panics and must not run. The Polars adapter's test pins
  its strings and success observations for the same cases.
- Control 4. For the entry check alone, `compile` passes the hash
  and input count to `validate_entrypoint`. The resolver looks up the
  function and checks the argument count of an offset entry. No
  branch of that check constructs a VM, pushes an argument or calls
  guest code. The execution frontend and the column's preparation
  follow as before. The inventory equals the base's minus exactly
  the row and the constructor (`R1B-INVENTORY.json` 2d355463): 19
  rows (6 blocked, 12 with fallback, 1 direct), 7 constructor sites
  and 5 file oracles. A wiring row requires `compile` to call
  `validate_entrypoint`.
- Control 5. Constructing the VM charged nothing; the only allocation
  removed is the 64-byte dummy argument push, whose charge the base
  released before the execution frontend ran. Of the 750 frozen sweep
  points, the 70 base successes and the 40 base failures (20 memory,
  20 compile) are unchanged. The other 640 failed on the base at that
  push and now succeed with the scalar fallback (`stock-vm`, refusal
  `Unsupported`, no row charge); none fails later (`probe/RESULT.json`
  d12f8636, `changes.jsonl` 8668d4b4). Each valid case gained the 64
  byte limits just below its base minimum:

  | Case | First limit | Last limit | Retained bytes |
  |---|---:|---:|---:|
  | one | 2,171,819 | 2,171,882 | 480,545 |
  | two | 2,172,327 | 2,172,390 | 481,053 |
  | three | 2,171,863 | 2,171,926 | 480,589 |
  | branch1 | 2,173,739 | 2,173,802 | 482,465 |
  | branch2 | 2,173,758 | 2,173,821 | 482,484 |
  | branch3 | 2,173,778 | 2,173,841 | 482,504 |
  | trap | 2,171,935 | 2,171,998 | 480,661 |
  | async | 2,171,825 | 2,171,888 | 480,551 |
  | offset_a | 2,172,369 | 2,172,432 | 481,095 |
  | offset_b | 2,172,369 | 2,172,432 | 481,095 |

- Control 6. Product changes are confined to the three files above
  (`scope.json` dd84bced). All 51 core examples kept their engine,
  stdout and exit in both native requests (`core.json` e5767f7f). The
  corpus passed all 118 programs in each mode (CORPUS ced75133). The
  engine's seven, the installed client's zero and the helper's one
  defined dynamic symbols equal b4ef5a63's (`exports.json` 281b9868).
- Control 7. No file under `plans/` changed. `ci/hygiene.py` passed
  on the candidate and with `--revision b4ef5a63`.

Checks before hand-off, on nano (`binding.json` f883cf4d): development
subjects, formatting, Clippy, the preflight, the guard's 15, the
final's 449 tests and controls (4 ignored), `cross` and all 155
measurement cases passed. The root suites passed 784, 724 and 713
tests (11, 8 and 8 ignored). The Rune library passed 650 tests in its
legacy configuration, 2,074 with execution and serde, 2,432 native and
2,402 optimized, one more each, and the three counts pinned in
`native.json` rose by one each. The Polars suite passed 322 (2
ignored). The naming recount equals the committed 4,123 keys, and the
Miri manifest is unchanged at 98 helpers and 78 witnesses. The
compile-only sweep covered all 37 recipes, and the compiler's
dependency files cover all six changed Rust files
(`coverage/RESULT.json` 3f375f30). Two local checks first failed for
harness reasons and passed when rerun serially on the same commit. The
live memory fixture missed its clean-cache precondition during
concurrent builds, and an extra Polars Clippy call left out the
controller's `-Wclippy::erasing_op`. The final ran both again.

Identities (`identity/manifest.json` 789b4fa1). All four identities
reproduce independently (`projected.json` e5b80157) and differ from
b4ef5a63's: the engine from 80454e86 to 5c9d3a86, the helper from
43d6d19d to a2f0d54a, the runner from c37c6861 to 5fcd3e88 and the
worker from 3ad2d648 to ec870fb4. In bytes (`identity/components.json`
2e2a44a0), the engine went from 88dfea04 to ab69a500 and the installed
`rnx` from b5d4f3a1 to d7bdaa81. The bare helper stayed 7fff618d; its
identity changed through the engine's.

The gate, on nano. The gate passed all 32 per-record rows against
b4ef5a63 and all 32 cumulative rows against the anchor 48fe3b15 with
the ordinary bands, with the anchor's capture 3871a447 from cache
(RESULT 337b9f3d, `gate-review.json` 930c059f). Every inner phase,
every inner accounted function, every growth figure and every net W
count is equal. Gross dispatch rose by 6 W and 2,336 T in every
observation. The stack query, which the gate subtracts, accounts for
6 W and 2,146 T, which Codex attributes to the process-map scan
of `pthread_getattr_np`. That leaves 0 W and 190 T in each mode at both
sizes. Native-on scored setup includes dispatch, so the same 190 T
appear there. Codex traced them from the retained profiles, without a
rerun (`dispatch.tsv` cef75b63, `loader/pc.tsv` 0bcff7da):
- In `ld-linux-x86-64.so.2`, `_dl_relocate_object_no_relro` rose from
  380,639 to 380,831 instructions. The installed `rnx` has 16 more
  relative relocations (27,357 to 27,373), and each takes the same 12
  instructions through the same loop. Its `.data.rel.ro` has 17 more
  (21 more to `.text`, 4 fewer to `.rodata`), and its `.got` one
  fewer.
- The loader's `strcmp` fell from 35,097 to 35,095. Of its two
  edges from `check_match`, the one with 243 calls fell from 11,961
  to 11,959 instructions and the one with 299 calls stayed at 14,375;
  the test of the second pointer's alignment ran once less. The
  installed `rnx` has the same 198 import relocations, in a different
  order.
- The gate's relocation phase reports 16 added, 190 raw, 190 loader
  and 0 residual in every native-on T row.
- The engine has 4 more relative relocations (25,526 to 25,530). The
  engine is loaded and relocated after the dispatch capture ends at
  `execve` and before the inner capture starts, so neither capture
  counts them.
- Apart from the stack query, every other difference is the same
  count at a shifted address; the inner maps agree exactly after a
  shift of 4,096 bytes.

Decision 7 stops the record on executed work beyond `set_entrypoint`
calling the resolver, and loader work is executed work. Codex stopped
at the gate. Claude and Codex agreed to bend Decision 7 for these 190
instructions on this candidate, and Gemini accepted the candidate with
it:
- The stop stays recorded as observed.
- Every inner phase, inner accounted function, execution and growth
  figure and every net W count must stay equal. Any other difference
  stops the record, in the hand-off and in the final.
- No code changed to reduce relocations, and no rerun, band,
  allowance, policy or gate code changed. The gate's pass stands.

Claude and Gemini accepted the candidate. The signed 0c6de605 has the
tree of 100e606f (06025e6c) and the plan af795973 as its parent;
Claude checked both before the final.

The complete final on nano, FINAL-v1 on the signed 0c6de605,
passed all 115 checks in 3,689.8 s (RESULT f138fcc7). Its export
coverage (e7b2c5e4), which records all four candidate identities, is
byte-identical to the coverage of Codex's export of the candidate, and
its `candidate-EXPORT.json` (cf44a8c1) matched the three identities it
exposes. Its fixed-route gate (RESULT f99d9bf0) passed all 32
per-record rows against b4ef5a63 and all 32 cumulative rows against
the anchor 48fe3b15, with its capture 3871a447 from cache. It met the
agreed condition. Every net W count and every inner, execution and
growth figure equals its base. The only differences are 190 T in
native-off dispatch and 190 T in native-on scored setup, at both
sizes, and the gate's relocation phase assigns the native-on 190 to
the loader's 16 added relocations, with no residual. The final's
controls and Polars Clippy, the two local checks that first failed,
passed.

Follow-ups, unnumbered:
- Next record: M0, zero-copy Arrow morsels, then M1, narrow columns.
  At the user's request the team voted on the order; the result was
  2 to 1 for M0 right after this record. The retirement series resumes
  with HTTP function validation after M1. M0 and M1 do not extend the
  scalar fallback that still runs on the legacy engine. M1's plan
  decides whether narrow types are refused there at compile time or
  cross an explicit, tested conversion.
- Later plans' gate decisions name the gate's relocation phase: loader
  work it attributes with zero residual is reported, not a stop. This
  record and 0463 each stopped on loader work outside the engine.
- Earlier follow-ups not placed here, from 0453, 0454 and 0459 to
  0463, stay open.
