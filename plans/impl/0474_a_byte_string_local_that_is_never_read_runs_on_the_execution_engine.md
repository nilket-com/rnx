# Implementation plan 0474: A byte string local that is never read runs on the execution engine

Plan: plans/adr/0474_a_byte_string_local_that_is_never_read_runs_on_the_execution_engine.md.

## Steps

1. Map on the published base e5fdd132, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch and which of them the scored programs execute;
   - how an unused local becomes eligible, and the contexts of
     Decision 1;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, both first refusals of each mixed case, and the charges
     and releases the execution-only tests of Decision 5 expect;
   - the differential's cases with their forced legacy results on the
     base, expected candidate routes and reasons, and the budget and
     interrupt cases with their pass rules;
   - each consumer of Problem 4 and its planned change;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's tests, the preflight and
     `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the final's controls, `cross` and the
     measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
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

## Results

Outcome: accepted. A byte-string literal bound by `let` to a named
local that is never read now runs on the execution engine, charged
and released as a bound byte local with approved reads is. The only
shipped change is in `eligible_byte_bindings`: each analyzed block
seeds its eligible set with its own direct named byte literals before
the existing walk adds the approved reads, and the existing
forbidden-use subtraction still vetoes any local with a forbidden
use. Converted strings keep the read requirement, and the wildcard
binding still refuses. `byte-unused-local` moves from the legacy VM
to execution with the same stdout and exit, so 41 of the 51 core
examples select the legacy VM in each native request, down from 42.
Every case of the differential gives the forced legacy result, with
the two first-refusal shifts the map predicted. The record's one
complete final passed all 115 checks.

### Map and change

The map (Step 1) has the ID 546225bf, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is b11d7e2c. Gemini (seq 55012) and Claude
(seq 55017) accepted it. It confined the change to nine files, one of
them production, and froze 38 file cases per native request on
e5fdd132: 17 that the change admits, three that already run on
execution, 14 isolated negatives at their exact base spans and four
mixed cases. Today's contexts for a bound byte local carry over:
synchronous generic compilation, files with their loaded modules and
admitted asynchronous file bodies take part; the generic API still
refuses an asynchronous function first, and `Context::new()` and
sessions keep `ByteStr`.

In two of the mixed cases an unused local comes before a forbidden
one, so the base refuses at the first and the candidate at the
second. The map pinned both refusals on the base by replacing the
first initializer with a scalar of equal width:
- `literal-first-unused` moves from `ByteStr` at 38..42 to `ByteStr`
  at 49..53;
- `conversion-first-unused` moves from `ByteStr` at 49..53 to
  `Method` at 60..74.

The other two mixed cases, with the forbidden local first, keep their
base refusal. All four still fall back before any effect and print
`once` and `42`.

The change, unsigned bfb5326b (tree 5bc880b8), touches exactly the
map's nine files, with 779 lines added and 29 removed:
- `rune/crates/rune/src/execution/lower/literal_bytes.rs` (+20, -6):
  the seeding pass over the block's statements, with fallible
  insertion; `bind_local_bytes`, `block_body`, conversions and
  emission are unchanged.
- `rune/crates/rune/src/execution/heap/literal_bytes/tests.rs` (+263,
  -2): the execution-only tests, inside existing test entry points.
- `tests/routing_paths.rs` (+387) and `tests/async_execution.rs`
  (+44): the differential, the work boundary and the interrupt.
- `src/program.rs` (+19), `src/runner/execution.rs` (+18, -15) and
  `tests/installed_file.rs` (+9): three of the five consumers of
  Problem 4, each now refusing through a wildcard helper with its
  assertions intact, and showing the named form on execution where
  it checks routes.
- `src/verification/census/module_trees.rs` (+15, -6) and
  `tools/verify/fixtures/census/module-tree/wildcard-leaf.rn` (+4):
  the census keeps `refused-leaf.rn` (c33f309a) as a success case,
  `unused-local`, with its three sources retained, and a separately
  pinned wildcard leaf (cdb6130f) is now `refused-leaf`, whose
  refusal must point at the literal in `pkg/leaf.rn`. The census
  module tree has three cases instead of two.

Before the commit, a focused test run found that one session test's
input did not return its last local as the session API requires. The
fixture was corrected, the focused run passed, and no engine change
followed.

### Controls

Controls on the unsigned bfb5326b (hand-off `SHA256SUMS` 167f3757,
`HANDOFF.md` 9a84beec, `controls.json` 9a45f53e, `scope.json`
60f401ad, `routes/RESULT.json` aef0154e):
- Control 1. The map, above.
- Control 2. Differential. In each native request, all 38 cases give
  the forced legacy exit, stdout and located stderr on the
  candidate's automatic route: the 17 admissions and the three
  execution controls each print one execution selection, and the 18
  fallbacks keep their route, with the base refusal except for the
  two mixed shifts above. The admissions cover the example from a
  helper and in the main file, empty, NUL, high-byte and 4,096-byte
  literals, two locals in one block, shadowing, loop re-entry, an
  early return, `?`, a panic and asynchronous bodies. At work 12 the
  candidate halts after 11 complete lines, and at 60, 200 and 4,000
  it finishes; each run's lines extend the forced legacy run's at
  the same work and prefix it at 64 times the work. In both
  requests, a SIGINT sent once the program's pending request reaches
  the test server ends the run with one `ready` line, exit 130 and
  one interruption. On fixed and one-unit sliced execution, two
  unused locals of 2 and 3 bytes fail at the second binding with
  `StoreCapacity` under a 4-byte limit, before any later output, and
  complete under limits of 5 and 6; every exit leaves zero entries
  and bytes in the store.
- Control 3. Scope. Product changes stay within the map's nine files.
  Of the 51 core examples, 50 keep their engine, stdout and exit in
  both native requests, and `byte-unused-local` moves to execution,
  printing `once` and `42`. The corpus passed all 118 programs in
  each mode (CORPUS eb4c991d). The engine's seven, the helper's one
  and the installed client's zero defined dynamic symbols equal
  e5fdd132's (`exports.json` a1013877).
- Control 4. Exclusions. No file under `plans/` changed except this
  record's two documents. `ci/hygiene.py` passed on the candidate
  and with `--revision e5fdd132`.
- Control 5. The final, below.

### Checks, identities and gate

Checks before hand-off, on nano, on bfb5326b: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), `cross` and the 155 measurement cases passed. The Rune
library passed 650 tests in its legacy configuration, 2,074 with
execution and serde, 2,432 native and 2,402 optimized, the same counts
as 0473. The root suites passed 801, 740 and 729 tests (11, 8 and 8
ignored), two more each, and the async suite with the REPL under test
support passed 79, one more, as the map predicted. The Polars suite
passed 330 (2 ignored). The naming recount equals the committed 4,123
keys, and the Miri manifest is unchanged. The compiler's dependency
files list all eight touched Rust files across 37 recipes
(`coverage/RESULT.json` 327cf2a2).

Identities (`identity/manifest.json` 92779dae). All four change, as
the map predicted: the engine 7a60ebf4 to 0afb096f, the helper
609ff782 to a7c8c63f, the runner d1a87d26 to e0ee7f2b and the worker
2034159e to 4fff84ef. The bare helper's bytes are unchanged; its ID
follows the engine's.

Before the gate, the screen of Decision 6 passed (`logs/screen.log`
35d34ac7): all 1,583 engine and 277 installed bodies match e5fdd132's
under the approved normalizations, and the launcher's four engine-size
immediates equal 29,322,272 and 29,322,600 bytes on their sides. The
gate, on nano, passed all 32 per-record rows against e5fdd132 and all
32 cumulative rows against the anchor 48fe3b15 (RESULT e6354c62), with
the anchor's capture 3871a447 from cache and all 40 fixed selectors
unchanged. W, execution T at both sizes, growth and the native-off
inner counts are unchanged.

Native-on setup T rises by 12 in every program at both sizes, all of
it loader work (`D6.json` 301d4c60): the installed binary has one more
relative relocation, 27,372 against 27,371, and
`_dl_relocate_object_no_relro` runs 12 more instructions. The gate's
relocation phase attributes all 12 to the loader with zero residual.
For `shared_rows`, whose frozen setup level allows 11, that
attribution decides the level check at both sizes, as in 0470, 0472
and 0473. The libc routines show no difference: calls match by caller,
422,464 per side in 1,920 groups, so Decision 6's libc provision was
not needed. No row has `ordinary_pass_all=false`, and nothing is
unattributed.

### Signing and final

Gemini (seq 55027) accepted bfb5326b. The signed eb1a5348 has its
tree (5bc880b8), the plan fb06660e as its parent and the same message
bytes; Claude checked all three before the final.

The complete final on nano, FINAL-v1 on the signed eb1a5348, passed all
115 checks in 3,826.0 s (RESULT 9e2cc16c). Its export coverage
(3140608b) is byte-identical to the coverage of Codex's export of
bfb5326b. Its `candidate-EXPORT.json` (70ffa2cc) differs from Codex's
(3da55844) only in provenance: the commit, archive and proof. Every
other field is equal, the engine 0afb096f, the helper a7c8c63f and the
runner e0ee7f2b among them. Its fixed-route gate (RESULT 3d3d8cc2)
passed all 32 per-record rows against e5fdd132 and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from cache
and all 40 fixed selectors unchanged. Every W and T total, per record
and cumulative, equals the candidate's gate, and all 16 native-on
per-record rows have `ordinary_pass_all=true`. Its native-on setup T
rises by 12 in every program at both sizes, all of it loader work with
zero residual.

### Follow-ups, unnumbered

- Next, by Decision 8: row 5's next cut, a byte local's independent
  clones, `byte-discarded-clone` and `bytes-into-held-clone`. The
  row 5 view finds that each needs the clone's destination uses
  proven apart from the receiver's, with both leaves charged and the
  original allocation kept distinct; the held clone's first refusal
  is `Method` because its source is a converted string.
- The census's `unused-local` case keeps the file name
  `refused-leaf.rn`, so its pinned path and digest stay the same.
- 0473's follow-ups stay open: whether the gate should carry the
  screen and the libc provision, and `Vec` `clear` and `pop`. So do
  0472's on direct chains, held text sources, `next` and `rev`,
  0466's open decisions and 0468's follow-ups. Compensated summation
  and the 16-CPU kernel gaps stay parked.
