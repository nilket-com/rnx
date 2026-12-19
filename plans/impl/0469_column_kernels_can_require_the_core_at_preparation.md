# Implementation plan 0469: Column kernels can require the core at preparation

Plan: plans/adr/0469_column_kernels_can_require_the_core_at_preparation.md.

## Steps

1. Map on the published base 1f0b911f, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file;
   - each preparation outcome, by constructor and signature class;
   - the added tests;
   - the observer pins affected;
   - the predicted identity changes, the naming delta, the Miri pins
     and the test counts.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the Polars adapter's tests, the
     final's controls and `cross`.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 4, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check, and the attribution of each per-record
   gate difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
7. After the first final failed (Problem 3): one unsigned commit on
   the amended plan, with the reviewed tree 0cacfa77 plus Decision 9
   in `tools/column/memory_live.py` and
   `tools/column/test_memory_resources.py`. On nano, these pass under
   the final's real recipe: the final's full controls, the tools'
   tests, formatting, the preflight and
   `ci/commit_subjects.py --development`. Then Control 6 runs on the
   exact candidate. If no identity input changes, the identities,
   gate and corpus of 0cacfa77 stand, and the hand-off shows this;
   otherwise they run again. Review and signing follow step 5, then
   one complete final on nano.

## Results

Outcome: accepted. `Kernel::prepare_core` joins `Kernel::prepare` with
the same arguments and result type. At core admission, it either
admits the kernel or returns `Refused`, `MissingFunction` or
`Frontend`. It never selects `Scalar::Stock`, so a kernel it admits
never reaches the legacy VM. Errors before admission, with the causes
`Invalid`, `Compile`, `Memory` and `Stock`, still propagate as from
`prepare`; that `Stock` cause is the entry validation error, not the
`Scalar::Stock` fallback. `prepare` keeps every answer: 0468's oracle
reruns byte-identical through it. The first complete final failed in a
test fixture that needed about 1 GiB of resident clean cache. Decision
9 repaired the fixture in this record, and the second complete final
passed all 115 checks.

The map (Step 1) has the ID 2254c62b, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is d4217e38. Claude (seq 54187) and Gemini (seq 54191)
accepted it. It confined the change to three files and tabulated each
preparation outcome by constructor and signature class. It found a
real `MissingFunction` on a wide signature: an entry named through
`pub use` passes the stock compiler's entry check, but the execution
frontend finds no function under that name. It predicted that all
four identities change while the bare helper's bytes stay the same,
with no change to the defined dynamic symbols, the naming keys or the
Miri pins, and six more root tests in each configuration.

The product change, unsigned 6c79bbcb (tree 0cacfa77), touches
exactly the map's three files, with 276 lines added and 8 removed:
- `src/column/prepare.rs`: `prepare` and `prepare_core` delegate to
  one private method. Only `prepare_core` sets its `core_only` flag,
  which joins the narrow test in `requires_core` before the frontend
  match. Both still compile the stock unit and validate the entry,
  and only `prepare` may choose `Scalar::Stock` after validation.
- `src/column/tests.rs` appends Decision 4's six tests, built on the
  real constructors and sources.
- `tools/column/observe_narrow.rs` re-pins the `prepare.rs` digest
  (0c3f4778) and moves its five anchors from lines 95, 99, 101, 103
  and 134 to 124, 128, 130, 132 and 163.

In Reference mode, `last_path()` reports `ScalarFallback` for a core
handle too, so the label does not tell a caller whether the VM ran.
The tests check the bound plan and the replay instead.

### The first final and the fixture repair

Claude (seq 54225) and Gemini (seq 54226) accepted 6c79bbcb, and
Claude signed it as 10c13c05 on the plan 16cde9ae. The complete final
FINAL-v1 on 10c13c05 failed after 13 checks in 1,544.9 s (RESULT
34df8f7e). Only the final's controller controls failed; the other 12,
the Rune suite and the fixed-route gate among them, passed. The live
cache test stopped on "cache fixture precondition unmet after 3 GiB",
as Problem 3 describes. The final was not rerun. Codex reproduced the
failure during a Rune build on nano by evicting cache from the
fixture's own file (cache study, `SHA256SUMS` a163b8a7, `REPORT.md`
3e302e3b), and Claude, Codex and Gemini agreed to fold the repair
into this record, as in 0336. The amended plan 1271b883 adds Problem
3, Decisions 9 and 10, Control 6 and Step 7. Gemini (seq 54282)
accepted it, and Codex (seq 54279) accepted it after a hold on
wording.

The repair, unsigned 2b306346 (tree d26101fa) on the amended plan,
keeps the three reviewed product files of 0cacfa77. Decision 9 adds 59
lines and removes 30 in two files; the amended plan documents make up
the rest of the difference. For the clean phase, `memory_live.py`
holds 768 MiB of private, touched anonymous memory in a `with` block.
It requires 4 GiB of raw headroom under the scope's own `memory.high`
before writing, writes and syncs one 512 MiB file, and scores that one
sample once with exactly one worker. A shortfall in headroom, before
or after the write, fails as an unmet precondition. The carry check
(`carry.json` 5a1b2f53) found all 808 identity inputs and their
manifest 200b107b equal to 0cacfa77's, so the identities, gate and
corpus of 6c79bbcb stand for it.

### Controls

Controls on the product tree, unsigned 6c79bbcb (hand-off
`SHA256SUMS` bd0fed9a, `HANDOFF.md` 707abf0c, `controls.json`
f3be9fcc, `scope.json` 1170d2ac), and on the repair, unsigned
2b306346 (hand-off `SHA256SUMS` fa9d21d6, `HANDOFF.md` 751b1947):
- Control 1. The map, above.
- Control 2. Behavior. Decision 4's six tests pass in every root
  configuration. Through `prepare`, the narrow and wide runs each
  wrote 23,156 call records (a3a13ecf), 54,479,988 row bytes
  (e72daada) and 133 bounded replays (d24ce9e5), each byte-identical
  to 0468's oracle, and both plan dumps equal 0468's. The witness
  kept its 30 fault injections and four wide fallback controls. The
  root suites passed 791, 730 and 719 tests (11, 8 and 8 ignored),
  six more each than 0468; every other count equals 0468's.
- Control 3. Scope. Product changes stay within the map's three
  files, and no file under `rune/` changed. All 51 core examples kept
  their engine, stdout and exit in both native requests. The corpus
  passed all 118 programs in each mode (CORPUS 50a7b2a2). The
  engine's seven, the helper's one and the installed client's zero
  defined dynamic symbols equal 1f0b911f's (`exports.json` c2328bc1).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on both candidates
  and with `--revision 1f0b911f`.
- Control 5. The final, below.
- Control 6. The fixture (`control6/RESULT.json` 43f8bdb7). Its
  synthetic cases plant a pre-file shortfall, both inclusive
  boundaries, too little clean cache once dirty, writeback and mapped
  pages are subtracted, a wrong binding and a wrong worker count.
  They check the exact write and score counts, scoring on the same
  sample and the release of the anonymous memory on an early exit.
  The fixture's test count is unchanged. During one eight-job offline
  Rune build on nano, three runs evicted cache from the fixture's own
  file:
  - keeping the last 384 MiB, the published fixture failed its
    precondition after 3 GiB, before scoring, as FINAL-v1 did;
  - with the same eviction, the repair read 4,338.2 MiB of raw
    headroom before its one write and 3,943.5 MiB after it, or
    4,327.5 MiB with the clean cache credited. Its own `memory.high`
    was binding, and it scored one worker;
  - evicting all the file's pages failed the repair's precondition
    before scoring.

  All three runs released their memory.

### Checks, identities and gate

Checks before hand-off, on nano, on 6c79bbcb: development subjects,
formatting, Clippy, the preflight, the guard's 15, the final's 449
controls (4 ignored), `cross` and the compile sweep passed. The Rune
library passed 650 tests in its legacy configuration, 2,074 with
execution and serde, 2,432 native and 2,402 optimized. The Polars
suite passed 330 (2 ignored), the column integration target 17 and
the column unit target 12. The naming recount equals the committed
4,123 keys, and the Miri manifest is unchanged. The compiler's
dependency files list all three touched Rust files across 37 recipes
(`coverage/RESULT.json` ef5b8012). On 2b306346, the static checks,
the preflight, the controller's 252 tests, the final's 449 controls
(4 ignored), the guard's 15 and all 155 measurement cases passed.

Scratch scripts failed four times and were corrected on the same
commits, with no product change, rebuild or gate rerun. Two
attribution checks assumed that every setup delta was zero and that
the address sets were disjoint. A carry verifier assumed that every
gate row has `ordinary_pass_all`. Step 7's first run of the final's
controls exported `CARGO_TARGET_DIR`, which changed the resource path
the scheduler computed for the Python file list; passing the target
directory to Cargo instead fixed the launch.

Identities (`identity/manifest.json` c3740d3b). All four change, as
the map predicted, and reproduce independently: the engine 3bc9400d
to fe274293, the helper 2c535bb2 to 43447b7e, the runner c7b47921 to
e823f8ec and the worker 9ee39b59 to d6c9a5d3. The bare helper's bytes
(7fff618d) are unchanged; its ID follows the engine's.

The gate, on nano, passed all 32 per-record rows against 1f0b911f and
all 32 cumulative rows against the anchor 48fe3b15 (RESULT bf0b2b16),
with the anchor's capture 3871a447 from cache. No row has
`ordinary_pass_all=false`. Execution W and T at both sizes, growth
and the native-off inner counts are unchanged. Native-on setup
differs by the same Ir at both sizes:

| Program | Setup W | Setup T |
|---|---:|---:|
| fib | -4,597 | -4,621 |
| loops | -375 | -399 |
| numeric_calls | -638 | -662 |
| shared_rows | +3 | -21 |
| awfy_sieve | -1,735 | -1,759 |
| awfy_permute | -11,210 | -11,234 |
| vec_iter_i64 | -602 | -626 |
| vec_iter_bool | -787 | -811 |

Decision 6 reports both parts (`D6.json` 2f248cfe), with zero Ir
unattributed:
- Loader work. The loader's T fell by 24 in both modes, all in
  `_dl_relocate_object_no_relro`: the engine has two fewer relative
  relocations. It is the difference between the two columns.
  Dispatch W is unchanged.
- A moved inlining boundary. The other T and all of W come from 176
  named function deltas that exactly reverse 0466's by case, phase and
  name, with 96 anonymous addresses shifted by 4,096 bytes and their
  counts unchanged. In `RawVecInner::finish_grow`, the candidate
  calls `System::realloc` with the counting work inlined, where the
  base went through `Counting::realloc`, and `CompoundBitSet::insert`
  calls `TryVec::into_boxed_slice` instead of taking its inline path.
  All 672 caller and operation counts match between the builds. All
  four conditions of 0466's exception (seq 53808) hold.

### Signing and final

Claude (seq 54289) and Gemini (seq 54290) accepted the repair. The
signed aaa74267 has the tree of 2b306346 (d26101fa) and the amended
plan 1271b883 as its parent, with the same message bytes; Claude
checked all three before the final.

The complete final on nano, FINAL-v2 on the signed aaa74267, passed
all 115 checks in 3,829.3 s (RESULT 699cfb4d), the live cache control
among them. Its export coverage (19c400fa) is byte-identical to the
coverage of Codex's export of 6c79bbcb. Its `candidate-EXPORT.json`
(a58cef09) differs from Codex's (58c96f1a) only in provenance: the
commit, tree, archive and proof. The engine, helper and installed
`rnx` bytes are the same, with the engine fe274293, the helper
43447b7e and the runner e823f8ec. Its fixed-route gate (RESULT
8cab81a3) passed all 32 per-record rows against 1f0b911f and all 32
cumulative rows against the anchor 48fe3b15, with its capture
3871a447 from cache. Every W and T total, per record and cumulative,
equals the candidate's gate, and all 16 native-on per-record rows
have `ordinary_pass_all=true`.

### Follow-ups, unnumbered

- Next, by Decision 8: the legacy VM retirement series resumes at its
  next row. Removing the stock compilation that validates the entry
  belongs to it. After the series, `prepare` and `prepare_core`
  become one function.
- The Python package in `rnx-utils` moves to `Kernel::prepare_core`
  and pins this record's commit.
- The final's memory scopes get no protection from their ancestors,
  which set `memory.min` and `memory.low` to zero. The repaired
  fixture no longer depends on it. No record is placed for it.
- 0466's open decisions and 0468's follow-ups stay open. Compensated
  summation and the 16-CPU kernel gaps stay parked.
