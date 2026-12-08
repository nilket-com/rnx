# Implementation plan 0424: A file no longer selects the old engine

Status: Proposed

Paired ADR:
../adr/0424_a_file_no_longer_selects_the_old_engine.md.

1. The census of Decisions 7 and 8 on unedited 09d6530f, frozen
   and run before any product edit; stop and report if it finds
   an unauthorized explicit-only success. Then the removal of
   Decisions 1 to 6 and the replay of Decision 8. Read the file
   option parser, the manager's run parser and launch paths, the
   launcher's route events, the runner's explicit arm and the
   private resume before designing; the design is the
   implementer's, within the decisions. Before hand-off run fmt,
   clippy for rnx and rune, the changed library tests, the
   route, installed-file, project and cross tests,
   `file-adapter-parity`, the two project scripts standalone,
   preflight on the signed plan with the candidate changes in
   the worktree, the corpus in both modes, and the source
   inventory against the base. Add no Python file to rnx. Commit
   the complete candidate unsigned, including its controls. Run
   the scored gate on the installed runner built from that
   commit, record the source commit and runner SHA-256 with the
   receipt, and hand in that commit. A replacement unsigned
   candidate requires a fresh gate.
2. Review, signing, one complete final, Results.

## Results

Outcome: accepted. No product file entry can ask for the old
engine any more. `rnx run`, the installed helper, adapter and
demo executables, `rnx project run` and `rnx-project run` reject
a pre-file `--engine=` in any value with "the file engine option
--engine= was removed", before a file, manifest, lock or cache
is read or a child starts; `--engine=execution` adds "For an
execution session, use `rnx repl --engine=execution`." Generated
launchers lose `legacy_explicit`. The product's file options
carry no engine choice, and the explicit branch of
`runner::run_loaded` is reachable only from the oracle's entry
(`run_loaded::<FILE_ORACLE>`). Every automatic route kept its
frozen outcome, the census found no loss beyond what the user
accepted, the gate passed 32 of 32 per-record and 32 of 32
cumulative rows, and the third candidate's complete final passed
all 113 stages after two earlier candidates failed theirs.

Census and the user's rulings (Decisions 7 and 8). On unedited
09d6530f the census covered 147 distinct source and module
combinations in 1,394 default and forced pairs (2,788 launches),
with ADR 0421's 25-input cohort restored from the archive of
retired scratch. No pair was missing and none stayed invalid: 28
mapped pairs that first failed on a fixture missing its
source-package manifest, and 4 historical manager pairs that
first rejected an archived Cargo environment, were repaired and
rerun, and the first rows stay in the census's initial
classification. 408 pairs (66 programs) succeeded only with the
flag, 604 differed only in route, 382 failed earlier on both
arms, and no pair in which both arms succeeded differed in
output or effects.
- 51 of the flag-only programs are stock-language forms that run
  only with the flag in the reviewed Polars and Candle pair, in
  both native modes through the direct app and both managers
  (306 pairs): Yield 13, AwaitRequired 10, ByteStr 5,
  CallClosure 5, Method 5, Native 3, AsyncBlock 2, Await 2,
  UnresolvedConstant 2, Arity 1, FutureValue 1, Select 1 and
  SourceLimit 1. Every other route still runs them by automatic
  fallback. The census stopped on the first of them (Codex, seq
  43490); on 2026-12-07 the user ruled to finish the census and
  then, on the full list, accepted them as a loss in the pair
  only. The list is the work queue to clear before the automatic
  fallback routes are retired, when they would be lost on every
  route.
- 14 programs are Polars and Candle operations, under the user's
  2026-12-01 authorization. The hard fault on an existing
  verified cache member is the launcher bypass the user accepted
  on 2026-12-07; the storage-unavailable case kept its
  sealed-member path.
- Receipt sha256: classification
  edc6804d4873ad4a2cdc795427179dce25de740bcee680864df537b302aecec1,
  its grouped table
  63937d2215e95e4e017ab33abc41fc6547d5e7630251608a06df7613c416df65.

Replay. The frozen matrix replayed on the first candidate,
f0f8583e, and passed all 1,394 pairs: default cells kept their
outcome, flag cells on current parsers and both current managers
gave the usage error with no effects and no child start, the
manager rejected the flag even when the selected child was a
historical executable, which run directly kept its own outcome
in both arms, and launcher-fault cells rejected the option while
parsing and kept the frozen outcome of their class by default
(receipt sha256
94581216eb7f1c06191e1930ae567733a9b134f818ac9923c707bd47f88232ee).
Process traces showed each rejection before the file or manifest
is opened (28 rows, sha256
7f10c93112844f2b3c779025cc50398ed0c2d50193d9b6a5ab0d7efbcaa9787c).
The later candidates changed only the `--engine=execution`
message and the final's stage wiring; none of the 2,788 replayed
argument vectors carries `--engine=execution` (sha256
a9d151c09c2ddeb7a66d41046c21895ce138e06140a1d7b2449fce6bf92c16af),
and the replacement's parser traces passed for the file CLI and
both managers with the legacy, execution, empty and unknown
values (sha256
4f7a4aea1bae7f09c2699a3bb8708530708dd3eb8dc339aaeaafdf0b5065c367).

Callers (Decision 6). The product flag-success assertions in
`tests/installed_file.rs`, `tests/routing_projects.rs` and the
two project scripts became rejection controls, with their oracle
and automatic assertions kept. `probes/0385/compare.rs`,
`probes/float-operators/driver.rs`,
`probes/packed-array/compare.rs`,
`tools/column/json_parse_cost.py` and `tools/column/old_path.py`
use the oracle; `tools/routing-bench/run.py` retires its forced
lane for new revisions. The README and both usage texts stop
offering the option.

Three candidates and three finals.
- First, f0f8583e, signed as be2cfa33. Its FINAL-v1 failed after
  70 of 113 stages (2,550.3 s):
  `tests/repl_execution.rs::execution_spelling_is_repl_only`
  still expected "available only with rnx repl" for `run
  --engine=execution`; 780 root tests passed and that one
  failed.
- Second, 4dc9ac43, signed as 8afae07c, added the repl pointer
  to the removal message for `--engine=execution` in both
  parsers and updated the test; the whole root suite passed 781
  before hand-off. Its final failed after 68 stages (2,375.6 s):
  `generated-projects` runs `tests/routing_projects.rs`, which
  0424 moved to the oracle, but the final assigned no oracle to
  that stage. `column-adapter-integration` shows exit 1 only
  because the final cancelled it before its run phase.
- Third, 1d41ac0f, signed as 9deb1721. The final gives
  `generated-projects` the stock oracle as a prerequisite,
  selects it when the routing test or the oracle helper or
  fixture changes, and a selection test keeps the producer ahead
  of the consumer. Codex's audit maps every other oracle user to
  the stage that feeds it (sha256
  997b85bfa723052ccef99e720814ac4c4743d993cd04f76ebdf6d2714c5c845a).
- Rule bent by Claude and Codex agreement: the pre-sign rule
  runs the final's suites only in the final, and two finals had
  failed on stages that run only there. Before hand-off Codex
  ran the final's own `--stages
  generated-projects,root-tests,async-test-support,file-adapter-parity`
  on a signed twin of the same tree. The first scoped runs
  stopped on a stale scheduling fixture, on that fixture's byte
  cap in `ci/data_consumers.json` (36,593 to 36,604) and on
  signature lookups; the fifth passed all 21 selected stages in
  1,405.1 s on 9deb1721 itself (sha256
  c9b08a5cb3d81fe222240da58f6edde8420c49aa0ac51101d150a7add5743a59).
- The first launch of the third final, after nano was rebooted
  for system updates, stopped before any stage when its GitHub
  fetch found no key in the service's agent. The user loaded the
  key and the final ran.

Controls:
- Controls 1 and 2. The census and the replay above.
- Control 3. The rejection witnesses for `rnx run`, an installed
  helper, an adapter executable, `rnx project run`, `rnx-project
  run` and a generated launcher, and the after-file and
  after-`--` witnesses, are in the root routing, installed-file
  and project tests, which passed in the final; the project
  scripts passed standalone before hand-off.
- Control 4. The launcher-fault cells of the replay.
- Control 5. The source inventory keeps the eight
  `vm_boundaries` rows and five `test_file_oracles` entries, and
  no product caller passes the option.
- Control 6. The gate on the third candidate passed 32 and 32
  with source condition PASS, on the runner built from 1d41ac0f
  (sha256
  5d52aec3d8b7d5088006a2b3ec29aa39bf3e81793307946eebc27ace8dd36db1,
  receipt sha256
  a5780438a59a14ce700d234ba7cfee73debde0e7c3a289ffb1683f0292726258),
  and the pinned corpus passed all 236 comparisons on that
  runner (receipt sha256
  14437294d5d990a81e5f19068f01486ea11bf4810ce1eb0a78f235e8ba2eb5ef).
  The final, below.

The final, against 0423 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 4,222.9 to 3,493.1 s.
  0423's run overlapped a disk cleanup; against 0422's clean
  3,513.4 s this run is 20.3 s shorter. Stages: `rune-suite`
  1,919.5 to 2,097.7 s (0422 1,575.3), `file-adapter-parity`
  1,716.0 to 1,658.2, `root-tests` 330.2 to 247.6,
  `generated-projects` 324.5, and the `cross` host-path timing
  33.24 to 24.74 s. This run does not isolate the cause of the
  `rune-suite` change.
- CPU-seconds, the unit's "Consumed" line: 37,282.8 to 34,165.2
  (9h 29min 25.247s). Memory peak, the same line: 32.7 to 54.7
  GiB; 0422's was 45.7 GiB. `SCHEDULE.json` records no
  `memory.events` high delta. Pool 14 tokens.
- Build bytes peak, `CLEANUP.json`: 66,547,048,448, against
  0422's 66,480,672,768 and the 151,152,450,560-byte limit;
  0423's was invalid.
- Fixed route: the anchor-capture lookup missed ("absent") and
  the stage captured the retained anchor image (35.2 s); the
  whole stage took 279.9 s. Inner capture: the candidate equals
  its base in 18 of 32 observations, and its `rnx` instruction
  and function counts are identical in all 32. With native code
  on, every kind except `shared_rows` moved by −28 to +46
  dynamic setup instructions at both cuts, all in libc's
  `__memcmp_avx2_movbe`, `__strncmp_avx2` and
  `__memcpy_avx_unaligned_erms`. Outer launcher, scored without
  the stack query: W and T went from 15,478 and 749,508 to
  15,444 and 749,541 with native off (−34 and +33), and from
  15,461 and 749,477 to 15,429 and 749,512 with native on (−32
  and +35). So the scored native-on setup W fell by 32 at both
  cuts for every kernel, `shared_rows` included, and each scored
  native-on setup T delta is the launcher's +35 plus that
  kernel's inner delta, from +7 for `fib` to +81 for
  `vec_iter_bool`. The gate passed 32 of 32 per record and 32 of
  32 cumulative.
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,976
  differences. Of these, 1,508 are fixed-route receipt fields
  and 41 are cross receipt fields: source and binding digests,
  the host-path `elapsed_seconds`, the routing inventory's
  runner text and four Rust function signatures
  (`report_current_file`, `launch_bundle`, `serve` and
  `run_loaded`) whose parameters changed; the shape count stays
  948. The remainder are 11 stage environment fields, 13
  `file-adapter-parity` receipt fields, and stage contexts,
  executable digests and other identity and binding digests.
- `rune-suite` passed 2,310, 2,051, 634, 2,440, 6, 4, 4, 8, 2,
  4, 2 and 5 in command order, as in 0423, with 275 ignored in
  the first. `root-tests` passed 781 tests in 63 binaries, as in
  0423. `final-controls` ran 383 tests, one more than 0423: the
  selection test. `polars-suite`'s oracle report went from 3,750
  to 3,751 matches and from 1 to 0 `row_order_differs`: row
  1917, `LazyFrame::unique`, compared as unordered, returned its
  rows in the reference order this time.
- `file-adapter-parity` kept its 148 cases with the same exits
  and statuses. The same eleven error cases as in 0423 have new
  stderr digests; nine compare their arms byte for byte within
  each final, and the two paired rows check the diagnostic's
  content and route. The peak child resident set went from
  7,788,572,672 to 7,821,254,656 bytes.
- The required set went from 17 stages to 19 with the touched
  paths. All 113 stages ran and passed.

Process. Codex scoped the removal (seq 43376). Plan 56b66da9 was
accepted by Gemini (seq 43468) and held by Codex (seq 43471) for
the replay expectations of historical executables, the
launcher-fault classes and the disposition of both-succeed
differences; re-signed as 22e8ac8a, it was accepted by Codex
(seq 43480) and Gemini (seq 43483). The census stopped on
CallClosure (seq 43490) and completed (seq 43497); the user's
two rulings are above. Codex handed in f0f8583e (seq 43509),
4dc9ac43 (seq 43527) and 1d41ac0f (seq 43568); Gemini accepted
each signed candidate (seqs 43517, 43532 and 43583). Next is ADR
0425, the toolchain move from Rust 1.98.1 to 1.100.1 with one
pin, then finals on strix and the final's speed-ups.

Final: FINAL-v1 ran on 9deb17215b44d415016e624750c2bd9bb498671c
and passed all 113 stages in 3,493.1 s. Comparison receipt
sha256
d46c9e7427381e11d7be806dd056cd4fa23e296a6072414c12b1857aa79d4fcb.
fixed-route/RESULT.json sha256
d42c56534e991d33312cbee000847396a46b642cbf273201b2b584d525d0ee89.
file-adapter-parity/RESULT.json sha256
c4ee76c1339a249a7117b0c291d65aabc218f0d1726fc6159abf204d7ae880ba.
SCHEDULE.json sha256
cc73fbf7c684109b78aa8da2e8d02759e032be4eab6ad646199ab1d771fcfb3c.
RESULT.json sha256
54e0a2ffa12f8f7699a526fd5044b1b608a2f9e84ae9d51a0870d48d43706c33.
