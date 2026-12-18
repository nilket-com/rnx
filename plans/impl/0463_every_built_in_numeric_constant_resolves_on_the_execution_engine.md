# Implementation plan 0463: Every built-in numeric constant resolves on the execution engine

Plan: plans/adr/0463_every_built_in_numeric_constant_resolves_on_the_execution_engine.md.

## Steps

1. Map on the published base ae2a19fe, read-only, handed over for
   review before any edit. It lists:
   - each of the 34 constants with its module, registered type and
     value, and whether execution admits it;
   - each constant's route in the six positions of Control 1, a
     method receiver among them, in a file under both native
     requests, in a fresh `eval` and in an execution REPL, with
     value, exit and diagnostic;
   - every pinned refusal or route the change moves, the three
     assertions of Problem 3 included, and its planned change;
   - where Decision 3's enumeration test reads the registered
     constants, since the context's own tables are private;
   - the predicted identity changes, the naming delta and the Miri
     pins.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the final's controls, `cross` and the
     measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 7, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of any per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. All 34 built-in numeric constants of `i64`, `u64`,
`f64` and `f64::consts` now resolve on the execution engine. `CONSTANTS`
grew from 10 to 34 entries, each with the type and value the default
context registers: `u64::MIN` as `U64(0)`, the four exponent limits as
signed `I64` (-1021, 1024, -307 and 308) and the 19 values of
`f64::consts` as bits. Certification and the resolver did not change. As
direct values, method receivers and format arguments, the 24 newly
admitted constants used to fall back to the legacy engine in files and
in a fresh `eval`, and the execution REPL refused them. All three forms
now run on execution in a file under both native requests, in a fresh
`eval` and in an execution REPL, with the forced legacy reference's
output and exit. Of the 51 core examples, `pub fn main(_){u64::MIN}` and
`pub fn main(_){f64::consts::PI}` moved to execution in both native
requests, and the other 49 kept their engine. As Decision 7 expected,
all four identities changed. The gate passed with its ordinary bands.
Decision 7 also requires each per-record row to equal its base: the W
rows did, and each T row was one instruction higher, executed in the
dynamic loader at startup. Claude and Codex agreed to accept that
instruction for this record only, as described below.

The map (Step 1) has the ID af624383, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is 0dbaa8a8. Claude and Gemini accepted it
before any edit. The candidate changes exactly its three paths
(223 lines added, 7 removed): `function/number.rs`,
`compile/context/numeric_tests.rs` and
`execution/frontend/number_method_tests.rs`, all under
`rune/crates/rune/src`. Only the first is an identity input.

Controls on the candidate, unsigned bfa38072:
- Control 1. The map, above.
- Control 2. `certified_number_items` is a test-only method of
  `Context` in `numeric_tests.rs`, which compiles only under
  `cfg(all(test, feature = "execution"))`. It walks the context's
  `Const` metadata under the four modules, checks each hash, reads
  each value with its type, rejects duplicates and requires the 34
  to equal `CONSTANTS`, floats by bits. A constant registered there
  without a table entry fails it. The 34 registrations equal the
  map's byte for byte (`scope.json` b82c2b9c).
- Control 3. Each of the 34 compiles on execution in the default
  context. `constant()` returns `None` for `u64::UNLISTED`. In fresh
  contexts that keep the metadata, `u64::MIN` with its value
  removed, `u64::MIN` holding `Signed(0)` and `PI` with its lowest
  bit flipped are each refused with `UnresolvedConstant`. So is a
  `u64::UNLISTED` installed by a test module, while `u64::MAX`
  still compiles there. `u64::ABSENT` and `f64::consts::ABSENT` keep
  their `FrontendDiagnostic`.
- Control 4. In each of the direct, receiver and format positions,
  in a file with native off and on, in `eval` and in the REPL,
  exactly the 24 changed route, all to execution with the legacy
  reference's stdout and exit (`routes/RESULT.json` 2ed5630e). Const
  items and const functions keep all 34 successes on legacy in files
  and `eval`, and their REPL diagnostics. Eight integer patterns run
  on execution and 26 float patterns still fail, as on the base.
  Every other route matches the base, diagnostics included. No
  receiver outside the table is newly proven.
- Control 5. All 51 core examples ran in both native requests with
  their historical stdout and exit (`core.json`, 102 rows). Only
  `native-constant-u64-min` (`0`) and `native-constant-pi`
  (`3.141592653589793`) changed engine, both to execution in both
  requests.
- Control 6. No changed line is outside `rune/crates/rune/src`. The
  corpus passed all 118 programs in each mode (CORPUS 3930c95d). The
  engine's seven, the helper's one and the installed client's zero
  defined dynamic symbols equal ae2a19fe's (`exports.json`
  5d26af1a).
- Control 7. No file under `plans/` changed. `ci/hygiene.py` passed
  on the candidate and with `--revision ae2a19fe`.

Checks before hand-off, on nano (`binding.json` 4a79d64a): development
subjects, formatting, Clippy on the root and in four Rune feature sets,
the preflight, the guard's 15, the final's 449 tests and controls (4
ignored), `python-list` and all 155 measurement cases passed. The naming
recount equals the committed baseline of 4,123 keys, and
`naming.exceptions.tsv` stays empty. The Miri manifest is unchanged at
98 helpers and 78 witnesses, checked by validation only. The root suites
passed 784, 724 and 713 tests (11, 8 and 8 ignored), and the Rune
library passed 649 tests in its legacy configuration, 2,073 with
execution and serde, 2,431 native and 2,401 optimized. The compile-only
sweep covered the configurations behind all 16 Rune recipes, one shared
library build for six doctest selections among them, and the compiler's
dependency files cover all three changed paths (`coverage/RESULT.json`
9cee460e). The first `cross` run was killed with status 137 while
compiling dependencies, before any test ran and without a compiler
diagnostic. Its cause is unconfirmed. The same candidate then passed the
full `cross` stage with four jobs instead of six (`cross/RESULT.json`
e21b4a98), and the final ran `cross` again.

Identities (`identity/manifest.json` 6218d3ff).
`function/number.rs` is the only changed identity input. All four
identities reproduce independently (`projected.json` 0e9010b7) and
differ from ae2a19fe's: the engine from 08cf34b3 to 80454e86, the
helper from 7cc3e32c to 43d6d19d, the runner from 9b5cf15c to
c37c6861 and the worker from 15826834 to 3ad2d648. In bytes
(`identity/components.json` afe6cf9f), the engine went from 1b6b2c68
to 88dfea04 and the installed `rnx` from 715b4c32 to b5d4f3a1. The
bare helper stayed 7fff618d; its identity changed through the
engine's.

The gate, on nano. The gate passed all 32 per-record rows against
ae2a19fe and all 32 cumulative rows against the anchor 48fe3b15 with
the ordinary bands, with the anchor's capture 3871a447 from cache
(RESULT 2278b728). Decision 7's equality did not hold
(`gate-review.json` 6c0a3702). Net dispatch T differed in all 32
observations, 8 kernels in 2 modes at 2 sizes. Of the 32 per-record
rows, 8 kernels in 2 modes for 2 metrics, the 16 W rows were equal
and the 16 T rows differed at both sizes. Every inner phase, every
inner accounted function and every growth figure is equal. Gross
dispatch rose by 6 W and 2,203 T in every observation. The stack
query, which the gate subtracts, accounts for 6 W and 2,202 T: it
reads 51 lines of the process map instead of 50. That leaves 0 W and
1 T. Native-on scored setup includes dispatch, so the same
instruction appears there as 1 T. Codex traced the instruction from the
retained profiles, without a rerun (`dispatch.tsv` 6cbfd449,
`residual.json` b91ebe5d). The only difference left in either mode
is in the dynamic loader, `ld-linux-x86-64.so.2`. Its `mempcpy`
rose from 308 to 309 self instructions in each mode. Its three calls
from `_dl_allocate_tls_init`, which copy the binary's thread-local
template, account for the whole increase, from 190 to 191
instructions. That template's address moved by 0x480 bytes, at the same
size and alignment, and a branch in `mempcpy` that tests the source
and destination addresses changed direction. Apart from the stack
query, every other difference is the same count at a shifted
address.

Claude and Codex agreed to bend Decision 7 for this instruction and
this record only, and Gemini accepted the candidate with it:
- The equality failure stays recorded as observed.
- Every scored W count, every inner phase, every inner accounted
  function and every growth figure must stay equal. Any other
  difference stops the record, in the hand-off and in the final.
- No padding, rerun, band, allowance, policy or gate code changed,
  and the gate's pass stands.

Claude and Gemini accepted the candidate. The signed 36d2e485 has
the tree of bfa38072 (dad895ea) and the plan caaa9bef as its parent;
Claude checked both before the final.

The complete final on nano, FINAL-v1 on the signed 36d2e485,
passed all 115 checks in 3,720.2 s (RESULT a615028a). Its export
coverage (55b392af) is byte-identical to the coverage of Codex's
export of the candidate. It reproduced all four candidate
identities, and its `candidate-EXPORT.json` (057a54bb) matched the
three identities it exposes. Its fixed-route gate (RESULT 2f558e03)
passed all 32 per-record rows against ae2a19fe and all 32 cumulative
rows against the anchor 48fe3b15, with its capture 3871a447 from
cache. It met the agreed condition. Every scored W count and every
execution and growth figure equals its base. The only differences
are 1 T in native-off dispatch and 1 T in native-on scored setup, at
both sizes. The gate's own setup accounting assigns that native-on
instruction to the loader, with no residual.

Follow-ups, unnumbered:
- Next record: column entry validation, the second of the series.
  It shares a side-effect-free entry check with
  `Vm::set_entrypoint` and compares the two for absent, non-offset,
  wrong-arity and valid entries, with no validation VM. The order
  after its successor, HTTP function validation, is not placed here.
- Not placed: subtracting the loader's thread-local setup from
  dispatch, as the gate subtracts the stack query, if layout moves
  it again; the cause of the first `cross` run's status 137.
- Earlier follow-ups not placed here, from 0453, 0454 and 0459 to
  0462, stay open.
